//! Decides when a note as it is becomes a [version](crate::history), and makes
//! it one on a thread of its own, so that nothing ever waits for it. When and
//! why: docs/HISTORY.md.

use crate::diff;
use crate::history::{History, Why};
use crate::store::NoteEntry;
use crop::Rope;
use std::collections::HashMap;
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant, SystemTime};

/// This long without a change makes a version.
const QUIET: Duration = Duration::from_secs(2 * 60);
/// And writing on and on makes one this often.
const STEADY: Duration = Duration::from_secs(10 * 60);
/// This many letters gone are worth a version of the text before.
const A_LOSS: usize = 40;
const RETRY: Duration = Duration::from_secs(60);
const DAY: Duration = Duration::from_secs(24 * 60 * 60);
/// Waiting to be written while the disk refuses. More would only fill memory.
const MOST_OWED: usize = 20;

/// How long what was replaced or deleted can be brought back.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Keep {
    /// Nothing new is kept. What there is stays until it is deleted.
    Off,
    Month,
    HalfYear,
    #[default]
    Year,
    Forever,
}

impl Keep {
    /// How long there can be a choice of.
    pub const ALL: [Self; 4] = [Self::Month, Self::HalfYear, Self::Year, Self::Forever];

    pub fn key(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Month => "month",
            Self::HalfYear => "half-year",
            Self::Year => "year",
            Self::Forever => "forever",
        }
    }

    /// What was replaced before this is deleted.
    pub fn before(self, today: SystemTime) -> Option<SystemTime> {
        today.checked_sub(self.time()?)
    }

    fn time(self) -> Option<Duration> {
        match self {
            Self::Off | Self::Forever => None,
            Self::Month => Some(DAY * 31),
            Self::HalfYear => Some(DAY * 183),
            Self::Year => Some(DAY * 366),
        }
    }
}

type Work = Box<dyn FnOnce(&mut Drafts) + Send>;

enum Told {
    Do(Work),
    Finish(Sender<()>),
}

/// Where versions are sent. Every call returns at once.
#[derive(Clone, Debug)]
pub struct Keeper(Sender<Told>);

impl std::fmt::Debug for Told {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Told")
    }
}

impl Keeper {
    pub fn start(folder: &Path, keep: Keep) -> Self {
        let (sender, receiver) = mpsc::channel();
        let folder = folder.to_owned();
        let thread = std::thread::Builder::new().name("versions".into());
        // Without the thread there are no versions, and everything else works.
        let _ = thread.spawn(move || {
            let mut keep = keep;
            // A mistake in one note must not end the versions of all of them.
            loop {
                let mut drafts = Drafts::new(History::new(&folder), keep);
                let end = AssertUnwindSafe(|| work(&mut drafts, &receiver));
                if catch_unwind(end).is_ok() {
                    return;
                }
                keep = drafts.keep;
            }
        });
        Self(sender)
    }

    fn tell(&self, work: impl FnOnce(&mut Drafts) + Send + 'static) {
        let _ = self.0.send(Told::Do(Box::new(work)));
    }

    /// The note was saved, and said this before.
    pub fn saved(&self, note: &Path, before: &Rope, after: &Rope) {
        let (note, before, after) = (note.to_owned(), before.clone(), after.clone());
        let at = SystemTime::now();
        self.tell(move |drafts| drafts.saved(&note, &before, &after, at, Instant::now()));
    }

    /// Another program changed it. `aside` is what the writer had that wasn't
    /// saved, and gave up for this.
    pub fn changed(&self, note: &Path, before: &Rope, aside: Option<&Rope>, after: &Rope) {
        let (note, before, after) = (note.to_owned(), before.clone(), after.clone());
        let (aside, at) = (aside.cloned(), SystemTime::now());
        self.tell(move |drafts| {
            drafts.changed(&note, &before, aside.as_ref(), &after, at);
        });
    }

    /// Makes a version of the note as it was last saved, if it isn't one yet.
    pub fn settle(&self, note: &Path) {
        let note = note.to_owned();
        self.tell(move |drafts| drafts.settle(&note));
    }

    /// Makes a version of this, whatever the note says.
    pub fn keep(&self, note: &Path, text: &Rope, why: Why) {
        let (note, text, at) = (note.to_owned(), text.clone(), SystemTime::now());
        self.tell(move |drafts| drafts.keep(&note, &text, why, at));
    }

    /// The same, and does something once it is one. Not if the disk refuses.
    pub fn keep_then(
        &self,
        note: &Path,
        text: &Rope,
        why: Why,
        then: impl FnOnce() + Send + 'static,
    ) {
        let (note, text, at) = (note.to_owned(), text.clone(), SystemTime::now());
        self.tell(move |drafts| {
            drafts.keep(&note, &text, why, at);
            let kept = drafts.drafts.get(&note);
            if kept.is_none_or(|draft| draft.owed.is_empty()) {
                then();
            }
        });
    }

    pub fn renamed(&self, from: &Path, to: &Path) {
        let (from, to, at) = (from.to_owned(), to.to_owned(), SystemTime::now());
        self.tell(move |drafts| drafts.renamed(&from, &to, at));
    }

    pub fn trashed(&self, note: &Path) {
        let (note, at) = (note.to_owned(), SystemTime::now());
        self.tell(move |drafts| {
            drafts.settle(&note);
            let done = drafts.history.trashed(&note, at);
            drafts.note(done);
        });
    }

    pub fn put_back(&self, note: &Path) {
        let note = note.to_owned();
        self.tell(move |drafts| {
            let done = drafts.history.put_back(&note);
            drafts.note(done);
        });
    }

    /// The notes there are in a folder now. `away` are the folders of notes that
    /// can't be reached. Nothing in those is gone.
    pub fn listed(&self, root: &Path, notes: &[NoteEntry], away: &[PathBuf]) {
        let (root, notes, at) = (root.to_owned(), notes.to_vec(), SystemTime::now());
        let away = away.to_vec();
        self.tell(move |drafts| drafts.listed(&root, &notes, &away, at));
    }

    /// A whole folder of notes is at another place now.
    pub fn folder_moved(&self, from: &Path, to: &Path) {
        let (from, to, at) = (from.to_owned(), to.to_owned(), SystemTime::now());
        self.tell(move |drafts| {
            let notes = drafts.history.all().iter();
            let notes: Vec<_> = notes
                .filter(|kept| !matches!(kept.state, crate::history::State::Trashed(_)))
                .map(|kept| kept.note.clone())
                .collect();
            for was in notes {
                let Ok(inside) = was.strip_prefix(&from) else {
                    continue;
                };
                let now = to.join(inside);
                if now.is_file() && drafts.history.of(&now).is_none() {
                    if drafts.history.of(&was).is_none() {
                        // It was missing for a while.
                        let done = drafts.history.put_back(&was);
                        drafts.note(done);
                    }
                    drafts.renamed(&was, &now, at);
                }
            }
        });
    }

    pub fn set_keep(&self, keep: Keep) {
        self.tell(move |drafts| {
            if drafts.keep != keep {
                drafts.keep = keep;
                drafts.cleaned = None;
            }
        });
    }

    /// Does something with the versions once everything before it is done, such
    /// as deleting one. What isn't a version yet becomes one first.
    pub fn ask<R: Send + 'static>(
        &self,
        what: impl FnOnce(&mut History) -> R + Send + 'static,
    ) -> Receiver<R> {
        let (sender, receiver) = mpsc::channel();
        self.tell(move |drafts| {
            drafts.settle_all();
            let _ = sender.send(what(&mut drafts.history));
        });
        receiver
    }

    /// For when the app goes: makes versions of what isn't one yet. False if it
    /// takes longer than this. Then the next change to the note does it.
    pub fn finish(&self, within: Duration) -> bool {
        let (sender, receiver) = mpsc::channel();
        self.0.send(Told::Finish(sender)).is_ok() && receiver.recv_timeout(within).is_ok()
    }
}

fn work(drafts: &mut Drafts, receiver: &Receiver<Told>) {
    loop {
        let wait = drafts.due(Instant::now());
        match receiver.recv_timeout(wait) {
            Ok(Told::Do(work)) => work(drafts),
            Ok(Told::Finish(done)) => {
                drafts.settle_all();
                let _ = done.send(());
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        drafts.tick(Instant::now(), SystemTime::now());
    }
}

struct Owed {
    text: String,
    why: Why,
    at: SystemTime,
}

/// A note that is being written.
struct Draft {
    /// As it was last saved.
    latest: String,
    saved: SystemTime,
    /// An earlier text, to notice words that go a few at a time.
    base: String,
    /// When it was first and last changed since the last version.
    open: Option<(Instant, Instant)>,
    /// Versions that aren't written yet.
    owed: Vec<Owed>,
}

struct Drafts {
    history: History,
    keep: Keep,
    drafts: HashMap<PathBuf, Draft>,
    /// Every note's date and size when it was last listed.
    seen: HashMap<PathBuf, (SystemTime, u64)>,
    cleaned: Option<Instant>,
    refused: Option<Instant>,
}

impl Drafts {
    fn new(history: History, keep: Keep) -> Self {
        Self {
            history,
            keep,
            drafts: HashMap::new(),
            seen: HashMap::new(),
            cleaned: None,
            refused: None,
        }
    }

    fn note(&mut self, done: io::Result<()>) {
        if done.is_err() {
            self.refused = Some(Instant::now());
        }
    }

    fn draft(&mut self, note: &Path, text: &str, at: SystemTime) -> &mut Draft {
        self.drafts.entry(note.to_owned()).or_insert_with(|| Draft {
            latest: text.to_owned(),
            saved: at,
            base: text.to_owned(),
            open: None,
            owed: Vec::new(),
        })
    }

    fn owe(&mut self, note: &Path, text: String, why: Why, at: SystemTime) {
        // A note that starts out empty has nothing to go back to.
        if text.trim().is_empty()
            && self.drafts.get(note).is_none_or(|it| it.owed.is_empty())
            && self.history.of(note).is_none()
        {
            return;
        }
        let draft = self.draft(note, &text, at);
        if draft.owed.len() >= MOST_OWED {
            // The oldest is the one before any change, so it stays.
            draft.owed.remove(1);
        }
        draft.owed.push(Owed { text, why, at });
        self.pay(note);
    }

    /// Writes the versions that wait, in their order.
    fn pay(&mut self, note: &Path) {
        let Some(draft) = self.drafts.get_mut(note) else {
            return;
        };
        while let Some(owed) = draft.owed.first() {
            let done = self.history.add(note, &owed.text, owed.why, owed.at);
            if done.is_err() {
                self.refused = Some(Instant::now());
                return;
            }
            draft.owed.remove(0);
        }
        if draft.open.is_none() {
            self.drafts.remove(note);
        }
    }

    fn saved(&mut self, note: &Path, before: &Rope, after: &Rope, at: SystemTime, now: Instant) {
        if self.keep == Keep::Off {
            return;
        }
        let (before, after) = (before.to_string(), after.to_string());
        let known = self.drafts.get(note).map(|draft| draft.latest == before);
        if known != Some(true) {
            self.settle(note);
            let done = self.history.look_for(note, at);
            self.note(done);
            let why = match self.history.of(note) {
                None => Why::Before,
                Some(_) => Why::Elsewhere,
            };
            self.owe(note, before.clone(), why, at);
        }
        let draft = self.draft(note, &before, at);
        let lost = if diff::lost(&draft.latest, &after) >= A_LOSS {
            Some((draft.latest.clone(), draft.saved))
        } else if diff::lost(&draft.base, &after) >= A_LOSS {
            Some((draft.base.clone(), draft.saved))
        } else {
            None
        };
        // Once more was written than a little, that counts from now on.
        let lose = diff::lost(&draft.base, &after);
        if lost.is_some() || lose == 0 || diff::lost(&after, &draft.base) >= A_LOSS {
            draft.base.clone_from(&after);
        }
        draft.latest = after;
        draft.saved = at;
        let first = draft.open.map_or(now, |(first, _)| first);
        draft.open = Some((first, now));
        if let Some((text, at)) = lost {
            self.owe(note, text, Why::Written, at);
        }
    }

    fn changed(
        &mut self,
        note: &Path,
        before: &Rope,
        aside: Option<&Rope>,
        after: &Rope,
        at: SystemTime,
    ) {
        if self.keep == Keep::Off {
            return;
        }
        self.settle(note);
        let why = match self.history.of(note) {
            None => Why::Before,
            Some(_) => Why::Written,
        };
        self.owe(note, before.to_string(), why, at);
        if let Some(aside) = aside {
            self.owe(note, aside.to_string(), Why::SetAside, at);
        }
        self.owe(note, after.to_string(), Why::Elsewhere, at);
    }

    fn keep(&mut self, note: &Path, text: &Rope, why: Why, at: SystemTime) {
        if self.keep == Keep::Off {
            return;
        }
        self.settle(note);
        self.owe(note, text.to_string(), why, at);
    }

    fn renamed(&mut self, from: &Path, to: &Path, at: SystemTime) {
        self.settle(from);
        if let Some(draft) = self.drafts.remove(from) {
            self.drafts.insert(to.to_owned(), draft);
        }
        if let Some(seen) = self.seen.remove(from) {
            self.seen.insert(to.to_owned(), seen);
        }
        let done = self.history.renamed(from, to, at);
        self.note(done);
    }

    /// Looks for what other programs did to notes that aren't open.
    fn listed(&mut self, root: &Path, notes: &[NoteEntry], away: &[PathBuf], at: SystemTime) {
        let seen = &self.seen;
        let is_new = |note: &NoteEntry| !seen.contains_key(&note.path);
        let done = self.history.compare(root, notes, is_new, away, at);
        self.note(done);
        let mut kept = HashMap::new();
        for it in self.history.all() {
            if it.state.gone_since().is_none() && it.note.starts_with(root) {
                kept.insert(it.note.clone(), it.id.clone());
            }
        }
        for note in notes {
            let now = (note.modified, note.len);
            let new = self.seen.insert(note.path.clone(), now) != Some(now);
            let Some(id) = kept.get(&note.path) else {
                continue;
            };
            if !new || note.elsewhere || self.keep == Keep::Off {
                continue;
            }
            // While it is written here, its own saves say what changed.
            if self.drafts.contains_key(&note.path) {
                continue;
            }
            let last = self.history.read(id).ok().and_then(|log| log.last());
            let Some((_, last)) = last else { continue };
            if let Ok(file) = crate::store::load(&note.path)
                && file.text != last.as_str()
            {
                self.owe(
                    &note.path,
                    file.text.to_string(),
                    Why::Elsewhere,
                    note.modified,
                );
            }
        }
    }

    /// Makes a version of a note as it is now.
    fn settle(&mut self, note: &Path) {
        let Some(draft) = self.drafts.get_mut(note) else {
            return;
        };
        if draft.open.take().is_some() {
            let (text, at) = (draft.latest.clone(), draft.saved);
            self.owe(note, text, Why::Written, at);
        }
        self.pay(note);
    }

    fn settle_all(&mut self) {
        let notes: Vec<PathBuf> = self.drafts.keys().cloned().collect();
        for note in notes {
            self.settle(&note);
        }
    }

    fn ends((first, last): (Instant, Instant)) -> Instant {
        (first + STEADY).min(last + QUIET)
    }

    /// How long until there is something to do.
    fn due(&self, now: Instant) -> Duration {
        let open = self.drafts.values().filter_map(|draft| draft.open);
        let mut next = open.map(Self::ends).min();
        if self.drafts.values().any(|draft| !draft.owed.is_empty()) {
            let again = self.refused.unwrap_or(now) + RETRY;
            next = Some(next.map_or(again, |next| next.min(again)));
        }
        let clean = self.cleaned.map_or(now, |cleaned| cleaned + DAY);
        next.map_or(clean, |next| next.min(clean))
            .saturating_duration_since(now)
    }

    fn tick(&mut self, now: Instant, today: SystemTime) {
        let ready = |draft: &Draft| draft.open.is_some_and(|open| Self::ends(open) <= now);
        let ready: Vec<PathBuf> = self
            .drafts
            .iter()
            .filter(|(_, draft)| ready(draft))
            .map(|(note, _)| note.clone())
            .collect();
        for note in ready {
            self.settle(&note);
        }
        if self.refused.is_none_or(|refused| refused + RETRY <= now) {
            let owing = self.drafts.iter().filter(|(_, it)| !it.owed.is_empty());
            let owing: Vec<PathBuf> = owing.map(|(note, _)| note.clone()).collect();
            for note in owing {
                self.pay(&note);
            }
        }
        if self.cleaned.is_none_or(|cleaned| cleaned + DAY <= now) {
            self.cleaned = Some(now);
            if let Some(before) = self.keep.before(today) {
                let done = self.history.forget_before(before);
                self.note(done);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::store;
    use std::fs;

    struct Desk {
        dir: tempfile::TempDir,
        drafts: Drafts,
        now: Instant,
        today: SystemTime,
        text: String,
    }

    const LONG: &str = "A sentence that is long enough to be missed by someone who wrote it.";

    impl Desk {
        fn new(text: &str) -> Self {
            let dir = tempfile::tempdir().unwrap();
            fs::write(dir.path().join("a.md"), text).unwrap();
            let history = History::new(&dir.path().join("history"));
            Self {
                drafts: Drafts::new(history, Keep::Year),
                now: Instant::now(),
                today: SystemTime::now(),
                text: text.to_owned(),
                dir,
            }
        }

        fn note(&self) -> PathBuf {
            self.dir.path().join("a.md")
        }

        fn wait(&mut self, seconds: u64) {
            let time = Duration::from_secs(seconds);
            self.now += time;
            self.today += time;
            self.drafts.tick(self.now, self.today);
        }

        fn save(&mut self, text: &str) {
            let (before, after) = (Rope::from(self.text.as_str()), Rope::from(text));
            self.drafts
                .saved(&self.note(), &before, &after, self.today, self.now);
            fs::write(self.note(), text).unwrap();
            self.text = text.to_owned();
        }

        fn versions(&mut self) -> Vec<String> {
            let Some(id) = self.drafts.history.of(&self.note()) else {
                return Vec::new();
            };
            let mut all = Vec::new();
            let log = self.drafts.history.read(&id).unwrap();
            log.each(|_, text| {
                all.push(text.to_owned());
                true
            });
            all
        }
    }

    #[test]
    fn a_mistake_in_one_does_not_end_all_of_them() {
        let dir = tempfile::tempdir().unwrap();
        let keeper = Keeper::start(&dir.path().join("history"), Keep::Year);
        let note = dir.path().join("a.md");
        // Without the words of the panic among those of the tests.
        let failed = keeper.ask(|_| std::panic::resume_unwind(Box::new(())));
        assert!(failed.recv().is_err());
        keeper.saved(&note, &Rope::from("before"), &Rope::from("after"));
        let there = keeper.ask(move |history| history.of(&note).is_some());
        assert_eq!(there.recv(), Ok(true));
    }

    #[test]
    fn what_another_program_did_before_a_save_is_kept() {
        let mut desk = Desk::new("start");
        desk.save("start here");
        desk.wait(200);
        // It wrote in the file, and that was read just before the next save.
        desk.text = "theirs".to_owned();
        desk.save("theirs and mine");
        desk.wait(200);
        let versions = desk.versions();
        assert_eq!(
            versions,
            ["start", "start here", "theirs", "theirs and mine"]
        );
    }

    #[test]
    fn what_another_program_did_while_it_was_written_is_kept() {
        let mut desk = Desk::new("start");
        desk.save("start here");
        desk.text = "theirs".to_owned();
        desk.save("theirs and mine");
        desk.wait(200);
        let versions = desk.versions();
        assert!(versions.contains(&"theirs".to_owned()), "{versions:?}");
    }

    #[test]
    fn of_many_that_wait_the_first_is_not_dropped() {
        let mut desk = Desk::new("the first");
        desk.drafts.history.pretend_full(true);
        for number in 0..MOST_OWED + 5 {
            let (note, text) = (desk.note(), format!("version {number}"));
            desk.drafts.owe(&note, text, Why::Written, desk.today);
        }
        desk.drafts.history.pretend_full(false);
        let note = desk.note();
        desk.drafts.pay(&note);
        let versions = desk.versions();
        assert_eq!(versions.len(), MOST_OWED);
        assert_eq!(versions[0], "version 0");
        assert_eq!(
            versions[MOST_OWED - 1],
            format!("version {}", MOST_OWED + 4)
        );
    }

    #[test]
    fn writing_makes_a_version_after_a_pause() {
        let mut desk = Desk::new("start");
        desk.save("start o");
        assert_eq!(desk.versions(), ["start"]);
        desk.wait(5);
        desk.save("start on");
        desk.wait(100);
        assert_eq!(desk.versions(), ["start"]);
        desk.wait(20);
        assert_eq!(desk.versions(), ["start", "start on"]);
        assert!(desk.drafts.drafts.is_empty());
        desk.wait(10_000);
        assert_eq!(desk.versions().len(), 2);
    }

    #[test]
    fn writing_on_and_on_makes_one_now_and_then() {
        let mut desk = Desk::new("");
        let mut text = String::new();
        for _ in 0..(60 * 60 / 5) {
            text += "word ";
            desk.save(&text);
            desk.wait(5);
        }
        // Not one of the empty note there was.
        let versions = desk.versions();
        assert!((5..=7).contains(&versions.len()), "{}", versions.len());
        assert!(!versions[0].is_empty());
    }

    #[test]
    fn what_is_deleted_was_kept_first() {
        let mut desk = Desk::new("start\n");
        let whole = format!("start\n\n{LONG}\n");
        desk.save(&whole);
        desk.wait(3);
        desk.save("start\n");
        assert_eq!(desk.versions(), ["start\n", whole.as_str()]);
    }

    #[test]
    fn what_goes_letter_by_letter_was_kept_too() {
        let mut desk = Desk::new("start\n");
        let mut text = format!("start\n\n{LONG}");
        desk.save(&text);
        while text.len() > 10 {
            text.truncate(text.len() - 4);
            desk.wait(2);
            desk.save(&text);
        }
        desk.drafts.settle_all();
        assert!(desk.versions().iter().any(|text| text.contains(LONG)));
    }

    #[test]
    fn what_goes_is_kept_as_it_was_at_the_very_last() {
        let mut desk = Desk::new("start\n");
        let text = format!("start\n\n{LONG}");
        desk.save(&text);
        desk.wait(2);
        let last = text.replace("long", "remarkably good");
        desk.save(&last);
        desk.wait(2);
        desk.save("start\n");
        assert!(desk.versions().contains(&last), "{:?}", desk.versions());
    }

    /// Such as clearing the only other copy of them.
    #[test]
    fn nothing_is_done_before_the_words_are_a_version() {
        let dir = tempfile::tempdir().unwrap();
        let keeper = Keeper::start(&dir.path().join("history"), Keep::Year);
        let note = dir.path().join("a.md");
        let copy = dir.path().join("copy");
        for full in [true, false] {
            fs::write(&copy, "words").unwrap();
            let set = keeper.ask(move |history| history.pretend_full(full));
            set.recv().unwrap();
            let gone = copy.clone();
            let clear = move || fs::remove_file(gone).unwrap();
            keeper.keep_then(&note, &Rope::from("words"), Why::SetAside, clear);
            keeper.ask(|_| ()).recv().unwrap();
            assert_eq!(copy.exists(), full);
        }
    }

    #[test]
    fn small_changes_and_styles_are_not_a_loss() {
        let mut desk = Desk::new("");
        desk.save(LONG);
        desk.wait(2);
        desk.save(&format!("**{LONG}**"));
        desk.wait(2);
        desk.save(&LONG.replace("long", "good"));
        assert_eq!(desk.versions(), [""; 0]);
    }

    #[test]
    fn what_others_write_is_kept() {
        let mut desk = Desk::new("start");
        desk.save("mine");
        desk.wait(1);
        let note = desk.note();
        let (mine, theirs) = (Rope::from("mine"), Rope::from("theirs"));
        let aside = Rope::from("not saved");
        desk.drafts
            .changed(&note, &mine, Some(&aside), &theirs, desk.today);
        let versions = ["start", "mine", "not saved", "theirs"];
        assert_eq!(desk.versions(), versions);

        // While it was closed.
        let list = |desk: &mut Desk| {
            let root = desk.dir.path().to_owned();
            let notes = store::scan(&root).unwrap();
            desk.drafts.listed(&root, &notes, &[], desk.today);
        };
        fs::write(&note, "theirs again").unwrap();
        list(&mut desk);
        list(&mut desk);
        assert_eq!(desk.versions().len(), 5);

        // A note that was never written in here has none.
        let other = desk.dir.path().join("b.md");
        fs::write(&other, "b").unwrap();
        list(&mut desk);
        assert_eq!(desk.drafts.history.of(&other), None);
    }

    #[test]
    fn a_name_can_change_while_writing() {
        let mut desk = Desk::new("start");
        desk.save("start more");
        let (from, to) = (desk.note(), desk.dir.path().join("b.md"));
        desk.drafts.renamed(&from, &to, desk.today);
        assert_eq!(desk.drafts.history.of(&from), None);
        let id = desk.drafts.history.of(&to).unwrap();
        assert_eq!(desk.drafts.history.read(&id).unwrap().versions().len(), 2);
    }

    #[test]
    fn versions_follow_a_whole_folder() {
        let dir = tempfile::tempdir().unwrap();
        let (was, now) = (dir.path().join("was"), dir.path().join("now"));
        fs::create_dir(&was).unwrap();
        fs::write(was.join("a.md"), "two").unwrap();
        let keeper = Keeper::start(&dir.path().join("history"), Keep::Year);
        keeper.saved(&was.join("a.md"), &Rope::from("one"), &Rope::from("two"));
        assert!(keeper.finish(Duration::from_secs(20)));
        fs::rename(&was, &now).unwrap();
        // Changed on the way, so what it says doesn't tell.
        fs::write(now.join("a.md"), "three").unwrap();
        keeper.folder_moved(&was, &now);
        let note = now.join("a.md");
        let there = keeper.ask(move |history| history.of(&note).is_some());
        assert!(there.recv().unwrap());
    }

    #[test]
    fn a_refusing_disk_is_tried_again() {
        let mut desk = Desk::new("start");
        let folder = desk.dir.path().join("history");
        fs::write(&folder, "in the way").unwrap();
        desk.save("start more");
        desk.wait(200);
        assert!(desk.drafts.due(desk.now) <= RETRY);
        fs::remove_file(&folder).unwrap();
        desk.wait(100);
        assert_eq!(desk.versions(), ["start", "start more"]);
        assert!(desk.drafts.drafts.is_empty());
    }

    #[test]
    fn off_keeps_nothing_new() {
        let mut desk = Desk::new("start");
        desk.drafts.keep = Keep::Off;
        desk.save("more");
        desk.wait(1000);
        assert_eq!(desk.versions(), [""; 0]);
    }

    #[test]
    fn old_ones_go_by_themselves() {
        let mut desk = Desk::new("one");
        desk.save("two");
        desk.wait(200);
        assert_eq!(desk.versions().len(), 2);
        let year = 366 * 24 * 60 * 60;
        desk.wait(year - 1000);
        assert_eq!(desk.versions().len(), 2);
        desk.wait(2 * 24 * 60 * 60);
        assert_eq!(desk.versions(), ["two"]);
    }

    #[test]
    fn the_thread_does_all_of_it() {
        let dir = tempfile::tempdir().unwrap();
        let note = dir.path().join("a.md");
        let keeper = Keeper::start(&dir.path().join("history"), Keep::Year);
        keeper.saved(&note, &Rope::from("one"), &Rope::from("two"));
        assert!(keeper.finish(Duration::from_secs(20)));
        let count = keeper.ask(move |history| {
            let id = history.of(&note).unwrap();
            history.read(&id).unwrap().versions().len()
        });
        assert_eq!(count.recv().unwrap(), 2);
    }
}
