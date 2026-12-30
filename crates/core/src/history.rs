//! What notes used to say. One file for each note, away from the notes, that new
//! versions are added to the end of. Why it is like this: docs/HISTORY.md.
//!
//! Everything here blocks. When a version is made is up to the `keeper`.

use crate::diff;
use crate::library::in_parallel;
use crate::store::{self, NoteEntry};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write as _};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

const FIRST_LINE: &str = "notanib history 1";
const MARK: &str = "\n=== ";
/// So that damage, and finding one version, stay small.
const WHOLE_EVERY: usize = 32;
/// Anything longer is hardly a note.
pub const LONGEST: usize = 8 * 1024 * 1024;
/// Room left for everything else on the disk, notes first.
const LEAVE_FREE: u64 = 200 * 1024 * 1024;

/// What made this a version.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// How the note was before notanib changed it.
    Before,
    /// It was written here.
    Written,
    /// Another program wrote it.
    Elsewhere,
    /// The writer chose another version over it.
    SetAside,
}

impl Why {
    const ALL: [Self; 4] = [Self::Before, Self::Written, Self::Elsewhere, Self::SetAside];

    fn word(self) -> &'static str {
        match self {
            Self::Before => "before",
            Self::Written => "written",
            Self::Elsewhere => "elsewhere",
            Self::SetAside => "aside",
        }
    }
}

/// One version of a note. No two of a note have the same time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Version {
    pub at: SystemTime,
    pub why: Why,
}

/// Names the versions of one note, wherever that note is now.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Id(String);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Here,
    /// Put in the trash here.
    Trashed(SystemTime),
    /// Its file was gone when we looked.
    Missing(SystemTime),
}

impl State {
    pub fn gone_since(self) -> Option<SystemTime> {
        match self {
            Self::Here => None,
            Self::Trashed(at) | Self::Missing(at) => Some(at),
        }
    }
}

/// A note that has versions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kept {
    pub id: Id,
    /// Where the note is, or was.
    pub note: PathBuf,
    pub state: State,
}

/// How much is kept.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Totals {
    pub notes: usize,
    pub versions: usize,
    /// Of these, the notes that were deleted.
    pub gone_notes: usize,
    pub gone_versions: usize,
    /// In bytes on the disk.
    pub size: u64,
}

fn millis(at: SystemTime) -> u64 {
    let since = at.duration_since(SystemTime::UNIX_EPOCH);
    since.map_or(0, |since| since.as_millis() as u64)
}

fn time(millis: u64) -> SystemTime {
    // A damaged number must not be able to overflow.
    SystemTime::UNIX_EPOCH + Duration::from_millis(millis.min(1 << 50))
}

/// FNV-1a. It finds accidents, and stays the same between versions of the app.
fn sum(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |sum, byte| {
        (sum ^ u64::from(*byte)).wrapping_mul(0x100_0000_01b3)
    })
}

/// The start of a file: whose versions these are.
fn head(note: &Path, state: State) -> Option<String> {
    let path = note.to_str()?.replace('\\', "\\\\").replace('\n', "\\n");
    let state = match state {
        State::Here => "here".to_owned(),
        State::Trashed(at) => format!("trashed {}", millis(at)),
        State::Missing(at) => format!("missing {}", millis(at)),
    };
    Some(format!("{FIRST_LINE}\n{path}\n{state}"))
}

fn read_head(text: &[u8]) -> Option<(PathBuf, State, usize)> {
    let mut lines = text.splitn(4, |byte| *byte == b'\n');
    let mut line = || std::str::from_utf8(lines.next()?).ok();
    let (first, path, state) = (line()?, line()?, line()?);
    if first != FIRST_LINE {
        return None;
    }
    let len = first.len() + path.len() + state.len() + 2;
    let mut plain = String::with_capacity(path.len());
    let mut letters = path.chars();
    while let Some(c) = letters.next() {
        plain.push(match c {
            '\\' if letters.next()? == 'n' => '\n',
            c => c,
        });
    }
    let state = match state.split_once(' ') {
        None if state == "here" => State::Here,
        Some(("trashed", at)) => State::Trashed(time(at.parse().ok()?)),
        Some(("missing", at)) => State::Missing(time(at.parse().ok()?)),
        _ => return None,
    };
    Some((PathBuf::from(plain), state, len))
}

#[derive(Clone, Debug)]
struct Record {
    at: u64,
    why: Why,
    /// The sum of the text it was made from, unless it holds the whole text.
    from: Option<u64>,
    /// The sum of the text it stands for.
    to: u64,
    body: Range<usize>,
}

/// Paragraphs that were in one version and not in the next.
pub(crate) struct Change<'a> {
    /// The last version that had them.
    pub had: SystemTime,
    pub until: SystemTime,
    /// Where they start in that version.
    pub from: usize,
    pub went: &'a str,
    pub came: &'a str,
}

/// A whole file, read.
#[derive(Debug)]
pub struct Log {
    bytes: Vec<u8>,
    note: PathBuf,
    state: State,
    /// Only those that can be read, the oldest first.
    records: Vec<Record>,
    /// Something in it couldn't be read.
    pub damaged: bool,
}

impl Log {
    pub fn read(path: &Path) -> io::Result<Self> {
        let bytes = fs::read(path)?;
        let Some((note, state, len)) = read_head(&bytes) else {
            return Err(io::ErrorKind::InvalidData.into());
        };
        let mut log = Self {
            bytes,
            note,
            state,
            records: Vec::new(),
            damaged: false,
        };
        let mut at = len;
        let mut now = None;
        while at < log.bytes.len() {
            let Some(record) = log.record_at(at) else {
                log.damaged = true;
                now = None;
                match find(&log.bytes, at + 1) {
                    Some(next) => at = next,
                    None => break,
                }
                continue;
            };
            at = record.body.end;
            if record.from.is_some() && record.from != now {
                log.damaged = true;
                now = None;
                continue;
            }
            now = Some(record.to);
            log.records.push(record);
        }
        Ok(log)
    }

    fn record_at(&self, at: usize) -> Option<Record> {
        let rest = self.bytes[at..].strip_prefix(MARK.as_bytes())?;
        let line = &rest[..rest.iter().take(200).position(|byte| *byte == b'\n')?];
        let start = at + MARK.len() + line.len() + 1;
        let mut words = std::str::from_utf8(line).ok()?.split(' ');
        let mut word = || words.next();
        let hex = |word: &str| u64::from_str_radix(word, 16).ok();
        let record = Record {
            at: word()?.parse().ok()?,
            why: {
                let word = word()?;
                *Why::ALL.iter().find(|why| why.word() == word)?
            },
            from: match word()? {
                "whole" => None,
                from => Some(hex(from)?),
            },
            to: hex(word()?)?,
            body: start..start.checked_add(word()?.parse().ok()?)?,
        };
        let body = self.bytes.get(record.body.clone())?;
        (sum(body) == hex(word()?)? && std::str::from_utf8(body).is_ok()).then_some(record)
    }

    fn body(&self, record: &Record) -> &str {
        std::str::from_utf8(&self.bytes[record.body.clone()]).expect("checked when read")
    }

    pub fn note(&self) -> &Path {
        &self.note
    }

    pub fn state(&self) -> State {
        self.state
    }

    /// The oldest first.
    pub fn versions(&self) -> impl DoubleEndedIterator<Item = Version> + ExactSizeIterator {
        self.records.iter().map(|record| Version {
            at: time(record.at),
            why: record.why,
        })
    }

    /// Goes through the versions, from the oldest, until told to stop.
    pub fn each(&self, mut see: impl FnMut(Version, &str) -> bool) {
        let mut text = String::new();
        for (record, version) in self.records.iter().zip(self.versions()) {
            let body = self.body(record);
            text = match record.from {
                None => body.to_owned(),
                // The sums say that it fits. This is for a mistake of ours.
                Some(_) => match change(&text, body) {
                    Some(text) => text,
                    None => return,
                },
            };
            if !see(version, &text) {
                return;
            }
        }
    }

    pub fn text(&self, at: SystemTime) -> Option<String> {
        // From the last whole one before it.
        let wanted = self.records.iter().position(|it| time(it.at) == at)?;
        let whole = |it: &Record| it.from.is_none();
        let first = self.records[..=wanted].iter().rposition(whole)?;
        let mut text = String::new();
        for record in &self.records[first..=wanted] {
            let body = self.body(record);
            text = match record.from {
                None => body.to_owned(),
                Some(_) => change(&text, body)?,
            };
        }
        Some(text)
    }

    /// In how many versions a paragraph is, with exactly these words.
    pub fn having(&self, passage: &str) -> usize {
        let mut count = 0;
        self.each(|_, text| {
            count += usize::from(without(text, passage).is_some());
            true
        });
        count
    }

    /// How many versions were replaced, or went with their note, before this.
    fn older_than(&self, before: SystemTime) -> usize {
        let ends = self.versions().skip(1).map(|version| Some(version.at));
        let ends = ends.chain([self.state.gone_since()]);
        ends.filter(|end| end.is_some_and(|end| end < before))
            .count()
            .min(self.records.len())
    }

    /// Every change from one version to the next, in order: which paragraphs
    /// went, and what came in their place.
    pub(crate) fn changes(&self, mut see: impl FnMut(Change<'_>)) {
        let mut text = String::new();
        let mut last: Option<Version> = None;
        for (record, version) in self.records.iter().zip(self.versions()) {
            let body = self.body(record);
            let mut tell = |from: usize, went: Range<usize>, came: &str| {
                if let Some(last) = last
                    && !went.is_empty()
                {
                    see(Change {
                        had: last.at,
                        until: version.at,
                        from,
                        went: &text[went],
                        came,
                    });
                }
            };
            let new = match record.from {
                None => {
                    for it in diff::by_paragraph(&text, body) {
                        tell(it.old.start, it.old.clone(), &body[it.new]);
                    }
                    body.to_owned()
                }
                Some(_) => {
                    let Some(new) = change(&text, body) else {
                        return;
                    };
                    let mut at = 0;
                    for (keep, drop, added) in parts(body).flatten() {
                        let from = at + keep;
                        at = from + drop;
                        tell(from, from..at, added);
                    }
                    new
                }
            };
            text = new;
            last = Some(version);
        }
    }

    pub fn last(&self) -> Option<(Version, String)> {
        let version = self.versions().next_back()?;
        Some((version, self.text(version.at)?))
    }
}

/// A text without a paragraph, if it has it.
fn without(text: &str, passage: &str) -> Option<String> {
    let passage = passage.trim();
    let mut left = String::with_capacity(text.len());
    for paragraph in diff::paragraphs(text) {
        let paragraph = &text[paragraph];
        if passage.is_empty() || paragraph.trim() != passage {
            left += paragraph;
        }
    }
    (left.len() < text.len()).then_some(left)
}

fn find(bytes: &[u8], from: usize) -> Option<usize> {
    let mark = MARK.as_bytes();
    let found = bytes.get(from..)?.windows(mark.len());
    Some(from + found.into_iter().position(|it| it == mark)?)
}

/// Says how to make `new` out of `old`: what to keep, what to drop and what to
/// add, in order.
fn describe(old: &str, new: &str) -> String {
    let mut out = String::new();
    let mut at = 0;
    for it in diff::by_paragraph(old, new) {
        let _ = writeln!(out, "keep {}", it.old.start - at);
        let _ = writeln!(out, "drop {}", it.old.len());
        let _ = writeln!(out, "add {}", it.new.len());
        out += &new[it.new.clone()];
        at = it.old.end;
    }
    out
}

/// The parts of a description: how much to keep, how much to drop, what to add.
fn parts(body: &str) -> impl Iterator<Item = Option<(usize, usize, &str)>> {
    let mut rest = body;
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let mut number = |name: &str| -> Option<usize> {
            let (line, after) = rest.split_once('\n')?;
            rest = after;
            line.strip_prefix(name)?.strip_prefix(' ')?.parse().ok()
        };
        let numbers = (|| Some((number("keep")?, number("drop")?, number("add")?)))();
        let part = numbers.and_then(|(keep, drop, add)| {
            let added = rest.get(..add)?;
            rest = &rest[add..];
            Some((keep, drop, added))
        });
        if part.is_none() {
            rest = "";
        }
        Some(part)
    })
}

fn change(old: &str, body: &str) -> Option<String> {
    let mut new = String::with_capacity(old.len() + body.len());
    let mut at = 0_usize;
    for part in parts(body) {
        let (keep, drop, added) = part?;
        let to = at.checked_add(keep)?;
        new += old.get(at..to)?;
        new += added;
        at = to.checked_add(drop)?;
    }
    new += old.get(at..)?;
    Some(new)
}

/// What was last written to a file, so it needn't be read for the next version.
#[derive(Debug)]
struct Last {
    at: u64,
    text: String,
    sum: u64,
    since_whole: usize,
    /// How long the file was then. Anything else means someone else wrote.
    len: u64,
}

/// The folder where versions are kept.
#[derive(Debug)]
pub struct History {
    folder: PathBuf,
    kept: Vec<Kept>,
    /// The folder's own date when `kept` was read.
    read: Option<SystemTime>,
    last: HashMap<Id, Last>,
    /// Pretends that the disk is full, for tests.
    #[cfg(test)]
    full: bool,
}

impl History {
    pub fn new(folder: &Path) -> Self {
        Self {
            folder: folder.to_owned(),
            kept: Vec::new(),
            read: None,
            last: HashMap::new(),
            #[cfg(test)]
            full: false,
        }
    }

    /// Reading it needs no turn: a file is only added to, or replaced whole.
    pub fn file(&self, id: &Id) -> PathBuf {
        self.folder.join(&id.0)
    }

    /// Every note that has versions, here or gone, in any folder.
    pub fn all(&mut self) -> &[Kept] {
        let date = self.date();
        if date.is_none() || date != self.read {
            self.read = date;
            self.kept = self.look();
        }
        &self.kept
    }

    fn date(&self) -> Option<SystemTime> {
        fs::metadata(&self.folder).and_then(|it| it.modified()).ok()
    }

    /// Does something to the folder in our turn. If what is known about it was
    /// right before, it is right after, without reading every file again.
    fn known<R>(
        &mut self,
        id: &Id,
        after: Option<(&Path, State)>,
        act: impl FnOnce(&Self) -> io::Result<R>,
    ) -> io::Result<R> {
        let right = self.read.is_some() && self.read == self.date();
        self.read = None;
        let done = act(self)?;
        if right {
            self.kept.retain(|kept| kept.id != *id);
            if let Some((note, state)) = after {
                let at = self.kept.partition_point(|kept| kept.id < *id);
                let (id, note) = (id.clone(), note.to_owned());
                self.kept.insert(at, Kept { id, note, state });
            }
            self.read = self.date();
        }
        Ok(done)
    }

    fn look(&self) -> Vec<Kept> {
        let Ok(entries) = fs::read_dir(&self.folder) else {
            return Vec::new();
        };
        let mut kept = Vec::new();
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.ends_with(".txt") || name.starts_with('.') {
                continue;
            }
            let mut start = Vec::new();
            let file = File::open(entry.path());
            let read = file.and_then(|file| file.take(16 * 1024).read_to_end(&mut start));
            if read.is_ok()
                && let Some((note, state, _)) = read_head(&start)
            {
                kept.push(Kept {
                    id: Id(name),
                    note,
                    state,
                });
            }
        }
        kept.sort_by(|a, b| a.id.cmp(&b.id));
        kept
    }

    #[cfg(test)]
    pub fn pretend_full(&mut self, full: bool) {
        self.full = full;
    }

    /// The versions of the note that is there now.
    pub fn of(&mut self, note: &Path) -> Option<Id> {
        let here = |kept: &&Kept| kept.state == State::Here && kept.note == note;
        self.all().iter().find(here).map(|kept| kept.id.clone())
    }

    pub fn read(&self, id: &Id) -> io::Result<Log> {
        Log::read(&self.file(id))
    }

    /// How much room all of it takes.
    pub fn size(&self) -> u64 {
        let entries = fs::read_dir(&self.folder).into_iter().flatten().flatten();
        entries
            .filter_map(|entry| entry.metadata().ok())
            .map(|it| it.len())
            .sum()
    }

    /// Two copies of the app take turns.
    fn take_turn(&self) -> io::Result<File> {
        // Only this one folder. Without the one around it something is wrong,
        // and it isn't for us to make another.
        #[cfg_attr(not(unix), expect(unused_mut))]
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        match builder.create(&self.folder) {
            Err(error) if error.kind() != io::ErrorKind::AlreadyExists => return Err(error),
            _ => {}
        }
        let path = self.folder.join(".lock");
        // Windows locks only what is open for reading or for writing anywhere, and
        // adding to the end is neither.
        let lock = private().read(true).append(true).create(true).open(path)?;
        lock.lock()?;
        Ok(lock)
    }

    fn has_room(&self) -> bool {
        #[cfg(test)]
        if self.full {
            return false;
        }
        #[cfg(unix)]
        if let Ok(disk) = rustix::fs::statvfs(&self.folder) {
            return disk.f_bavail.saturating_mul(disk.f_frsize) > LEAVE_FREE;
        }
        #[cfg(windows)]
        if let Ok(free) = crate::windows::free_space(&self.folder) {
            return free > LEAVE_FREE;
        }
        true
    }

    /// Adds a version, unless it says the same as the last one.
    pub fn add(&mut self, note: &Path, text: &str, why: Why, at: SystemTime) -> io::Result<bool> {
        if text.len() > LONGEST || note.to_str().is_none() {
            return Ok(false);
        }
        let _turn = self.take_turn()?;
        let id = self.of(note);
        if let Some(id) = &id {
            self.remember(id);
        }
        let sum = sum(text.as_bytes());
        let last = id.as_ref().and_then(|id| self.last.get(id));
        if last.is_some_and(|last| last.sum == sum && last.text == text) {
            return Ok(false);
        }
        if !self.has_room() {
            return Err(io::ErrorKind::StorageFull.into());
        }
        // The clock may have been set back.
        let at = millis(at).max(last.map_or(0, |last| last.at + 1));
        let (record, whole) = record(last, text, sum, why, at);
        let write = |path: PathBuf, new: bool, text: &str| {
            let mut file = private().append(true).create_new(new).open(path)?;
            file.write_all(text.as_bytes())?;
            file.sync_data()?;
            Ok(file.metadata()?.len())
        };
        let (id, len) = match id {
            Some(id) => {
                let len = write(self.file(&id), false, &record)?;
                (id, len)
            }
            None => {
                let id = Id(new_name());
                let text = head(note, State::Here).unwrap_or_default() + &record;
                let after = Some((note, State::Here));
                let len = self.known(&id, after, |this| write(this.file(&id), true, &text))?;
                (id, len)
            }
        };
        let since_whole = match self.last.get(&id) {
            Some(last) if !whole => last.since_whole + 1,
            _ => 0,
        };
        if self.last.len() > 8 {
            self.last.clear();
        }
        self.last.insert(
            id,
            Last {
                at,
                text: text.to_owned(),
                sum,
                since_whole,
                len,
            },
        );
        Ok(true)
    }

    /// Reads what was last added, unless it is known.
    fn remember(&mut self, id: &Id) {
        let len = fs::metadata(self.file(id)).map_or(0, |it| it.len());
        if self.last.get(id).is_some_and(|last| last.len == len) {
            return;
        }
        self.last.remove(id);
        let Ok(log) = self.read(id) else { return };
        let Some((_, text)) = log.last() else { return };
        let whole = |record: &Record| record.from.is_none();
        let since = log.records.iter().rev().position(whole).unwrap_or(0);
        self.last.insert(
            id.clone(),
            Last {
                at: log.records.last().map_or(0, |it| it.at),
                sum: sum(text.as_bytes()),
                text,
                // After damage the next one stands by itself.
                since_whole: if log.damaged { WHOLE_EVERY } else { since },
                len,
            },
        );
    }

    /// Writes a file again, with what `keep` makes of each version. With none of
    /// them left the file goes too.
    fn write_again(
        &mut self,
        id: &Id,
        note: &Path,
        state: State,
        keep: impl for<'a> Fn(SystemTime, &'a str) -> Option<Cow<'a, str>>,
    ) -> io::Result<()> {
        let log = self.read(id)?;
        self.last.remove(id);
        let Some(mut out) = head(note, state) else {
            return Err(io::ErrorKind::InvalidInput.into());
        };
        let mut last: Option<Last> = None;
        log.each(|version, text| {
            let Some(text) = keep(version.at, text) else {
                return true;
            };
            let text = text.as_ref();
            let sum = sum(text.as_bytes());
            if last.as_ref().is_some_and(|last| last.sum == sum) {
                return true;
            }
            let at = millis(version.at);
            let (record, whole) = record(last.as_ref(), text, sum, version.why, at);
            out += &record;
            let since = last.as_ref().map_or(0, |last| last.since_whole + 1);
            last = Some(Last {
                at,
                text: text.to_owned(),
                sum,
                since_whole: if whole { 0 } else { since },
                len: 0,
            });
            true
        });
        let after = last.is_some().then_some((note, state));
        self.known(id, after, |this| {
            let path = this.file(id);
            if after.is_none() {
                return fs::remove_file(path);
            }
            let temporary = path.with_extension("tmp");
            let mut file = private()
                .write(true)
                .create(true)
                .truncate(true)
                .open(&temporary)?;
            file.write_all(out.as_bytes())?;
            file.sync_all()?;
            fs::rename(&temporary, path)
        })
    }

    fn put(&mut self, id: &Id, note: &Path, state: State) -> io::Result<()> {
        self.write_again(id, note, state, |_, text| Some(text.into()))
    }

    /// The note has another name or place now, and its versions go along.
    pub fn renamed(&mut self, from: &Path, to: &Path, at: SystemTime) -> io::Result<()> {
        let Some(id) = self.of(from) else {
            return Ok(());
        };
        let _turn = self.take_turn()?;
        // Of a note that was there before this one.
        if let Some(older) = self.of(to) {
            self.put(&older, to, State::Missing(at))?;
        }
        self.put(&id, to, State::Here)
    }

    pub fn trashed(&mut self, note: &Path, at: SystemTime) -> io::Result<()> {
        let Some(id) = self.of(note) else {
            return Ok(());
        };
        let _turn = self.take_turn()?;
        self.put(&id, note, State::Trashed(at))
    }

    /// The note came back out of the trash.
    pub fn put_back(&mut self, note: &Path) -> io::Result<()> {
        if self.of(note).is_some() {
            return Ok(());
        }
        let gone = self.all().iter().filter(|kept| kept.note == note);
        let newest = gone.max_by_key(|kept| kept.state.gone_since());
        let Some(id) = newest.map(|kept| kept.id.clone()) else {
            return Ok(());
        };
        let _turn = self.take_turn()?;
        self.put(&id, note, State::Here)
    }

    /// A note that was gone is here again, maybe in another place.
    pub fn restored(&mut self, id: &Id, to: &Path) -> io::Result<()> {
        if self.of(to).is_some() {
            return Ok(());
        }
        let _turn = self.take_turn()?;
        self.put(id, to, State::Here)
    }

    /// The note's file is there again after it was missing for a while. One that
    /// was away for longer than a day is only the same if it says the same.
    fn is_back(&self, old: &Kept, at: SystemTime) -> bool {
        const A_WHILE: Duration = Duration::from_secs(24 * 60 * 60);
        if let State::Missing(since) = old.state
            && at.duration_since(since).is_ok_and(|away| away < A_WHILE)
        {
            return true;
        }
        let last = self.read(&old.id).ok().and_then(|log| log.last());
        last.is_some_and(|(_, text)| says(&old.note, &text))
    }

    /// Finds the versions of a note that was gone and is here again.
    pub fn look_for(&mut self, note: &Path, at: SystemTime) -> io::Result<()> {
        if self.of(note).is_some() {
            return Ok(());
        }
        let gone = self.all().iter().filter(|kept| kept.note == note);
        let mut gone: Vec<Kept> = gone.cloned().collect();
        gone.sort_by_key(|kept| std::cmp::Reverse(kept.state.gone_since()));
        if let Some(old) = gone.iter().find(|old| self.is_back(old, at)) {
            let _turn = self.take_turn()?;
            self.put(&old.id, note, State::Here)?;
        }
        Ok(())
    }

    /// On most disks a note with other capitals in its name is still found by the
    /// old one, so it never looks gone.
    fn follow_capitals(&mut self, root: &Path, notes: &[NoteEntry]) -> io::Result<()> {
        let listed: HashSet<&Path> = notes.iter().map(|note| note.path.as_path()).collect();
        let unlisted: Vec<Kept> = self
            .all()
            .iter()
            .filter(|kept| kept.state == State::Here && kept.note.starts_with(root))
            .filter(|kept| !listed.contains(kept.note.as_path()))
            .cloned()
            .collect();
        if unlisted.is_empty() {
            return Ok(());
        }
        let small = |path: &Path| path.to_string_lossy().to_lowercase();
        let by_letters: HashMap<String, &Path> =
            listed.iter().map(|path| (small(path), *path)).collect();
        for old in unlisted {
            if let Some(now) = by_letters.get(&small(&old.note))
                && self.of(now).is_none()
                && old.note.symlink_metadata().is_ok()
            {
                let _turn = self.take_turn()?;
                self.put(&old.id, now, State::Here)?;
            }
        }
        Ok(())
    }

    /// Compares with the notes there are in a folder. Finds those that another
    /// program renamed, moved, threw away or brought back. `is_new` says which
    /// of the notes weren't there the last time. `away` are other folders that
    /// can't be reached now, so nothing can be said about what is in them.
    pub fn compare(
        &mut self,
        root: &Path,
        notes: &[NoteEntry],
        is_new: impl Fn(&NoteEntry) -> bool,
        away: &[PathBuf],
        at: SystemTime,
    ) -> io::Result<()> {
        if !root.is_dir() {
            // It went right after it was listed.
            return Ok(());
        }
        let is_gone = |path: &Path| {
            let found = path.symlink_metadata();
            found.is_err_and(|error| error.kind() == io::ErrorKind::NotFound)
        };
        self.follow_capitals(root, notes)?;
        let kept: Vec<Kept> = self.all().to_vec();
        for old in &kept {
            if old.state != State::Here && old.note.starts_with(root) && !is_gone(&old.note) {
                self.look_for(&old.note, at)?;
            }
        }
        for lost in &kept {
            let ours = lost.note.starts_with(root);
            let just_now = lost.state == State::Here;
            let is_away = away.iter().any(|away| lost.note.starts_with(away));
            if is_away || matches!(lost.state, State::Trashed(_)) || !is_gone(&lost.note) {
                continue;
            }
            // From another folder of notes it has to have the name too. That is
            // what it looks like when the whole folder was moved.
            let name = lost.note.file_name();
            let could_be = |note: &&NoteEntry| {
                (is_new(note) || (just_now && ours))
                    && (ours || note.path.file_name() == name)
                    && !note.elsewhere
            };
            let mut same: Vec<&NoteEntry> = notes.iter().filter(could_be).collect();
            if !same.is_empty() {
                let last = self.read(&lost.id).ok().and_then(|log| log.last());
                let text = last.map(|(_, text)| text).unwrap_or_default();
                same.retain(|note| {
                    is_as_long(note.len, &text)
                        && !text.trim().is_empty()
                        && self.of(&note.path).is_none()
                        && says(&note.path, &text)
                });
            }
            if same.len() > 1 {
                same.retain(|note| note.path.file_name() == name);
            }
            match same[..] {
                [found] => {
                    let _turn = self.take_turn()?;
                    self.put(&lost.id, &found.path, State::Here)?;
                }
                _ if just_now && ours => {
                    let _turn = self.take_turn()?;
                    self.put(&lost.id, &lost.note, State::Missing(at))?;
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Deletes what was replaced, or went with its note, before this.
    pub fn forget_before(&mut self, before: SystemTime) -> io::Result<()> {
        for kept in self.all().to_vec() {
            let Ok(log) = self.read(&kept.id) else {
                continue;
            };
            let old = log.older_than(before);
            if old > 0 {
                let from = log.versions().nth(old).map(|version| version.at);
                let _turn = self.take_turn()?;
                self.write_again(&kept.id, &kept.note, kept.state, |at, text| {
                    from.is_some_and(|from| at >= from).then(|| text.into())
                })?;
            }
        }
        Ok(())
    }

    /// Deletes one version for good.
    pub fn forget(&mut self, id: &Id, at: SystemTime) -> io::Result<()> {
        let _turn = self.take_turn()?;
        let log = self.read(id)?;
        self.write_again(id, &log.note, log.state, |it, text| {
            (it != at).then(|| text.into())
        })
    }

    /// Deletes a paragraph for good from every version of a note that has it
    /// with exactly these words. A version with nothing else goes too.
    pub fn forget_passage(&mut self, id: &Id, passage: &str) -> io::Result<()> {
        let _turn = self.take_turn()?;
        let log = self.read(id)?;
        self.write_again(id, &log.note, log.state, |_, text| {
            match without(text, passage) {
                Some(left) => (!left.trim().is_empty()).then(|| left.into()),
                None => Some(text.into()),
            }
        })
    }

    /// Deletes all versions of a note for good.
    pub fn forget_note(&mut self, id: &Id) -> io::Result<()> {
        let _turn = self.take_turn()?;
        self.last.remove(id);
        self.read = None;
        fs::remove_file(self.file(id))
    }

    /// Deletes all versions of the notes that are gone, for good.
    pub fn forget_gone(&mut self) -> io::Result<()> {
        for kept in self.all().to_vec() {
            if kept.state != State::Here {
                self.forget_note(&kept.id)?;
            }
        }
        Ok(())
    }

    fn logs<R: Send>(&mut self, see: impl Fn(&Log) -> R + Sync) -> Vec<R> {
        let ids: Vec<Id> = self.all().iter().map(|it| it.id.clone()).collect();
        let files: Vec<PathBuf> = ids.iter().map(|id| self.file(id)).collect();
        let seen = in_parallel(&files, |file| Log::read(file).ok().map(|log| see(&log)));
        seen.into_iter().flatten().collect()
    }

    pub fn totals(&mut self) -> Totals {
        let mut totals = Totals {
            size: self.size(),
            ..Totals::default()
        };
        for (gone, versions) in self.logs(|log| (log.state != State::Here, log.records.len())) {
            totals.notes += 1;
            totals.versions += versions;
            if gone {
                totals.gone_notes += 1;
                totals.gone_versions += versions;
            }
        }
        totals
    }

    /// How many versions `forget_before` would delete.
    pub fn older_than(&mut self, before: SystemTime) -> usize {
        self.logs(|log| log.older_than(before)).into_iter().sum()
    }

    /// Deletes every version of every note for good.
    pub fn forget_all(&mut self) -> io::Result<()> {
        let _turn = self.take_turn()?;
        self.last.clear();
        self.read = None;
        for entry in fs::read_dir(&self.folder)?.flatten() {
            let path = entry.path();
            // Nothing but what is ours, whatever someone put there.
            let ours = path
                .extension()
                .is_some_and(|it| it == "txt" || it == "tmp");
            if ours && is_name(&entry.file_name().to_string_lossy()) {
                fs::remove_file(path)?;
            }
        }
        Ok(())
    }
}

/// With or without a mark at the start of the file.
fn is_as_long(len: u64, text: &str) -> bool {
    len == text.len() as u64 || len == text.len() as u64 + 3
}

fn says(note: &Path, text: &str) -> bool {
    fs::metadata(note).is_ok_and(|it| is_as_long(it.len(), text))
        && store::load(note).is_ok_and(|file| file.text == text)
}

/// One version as it is written, and whether it stands by itself.
fn record(last: Option<&Last>, text: &str, to: u64, why: Why, at: u64) -> (String, bool) {
    let change = last
        .filter(|last| last.since_whole + 1 < WHOLE_EVERY)
        .map(|last| (last, describe(&last.text, text)))
        .filter(|(last, body)| {
            body.len() < text.len() / 2 + 64 && change(&last.text, body).as_deref() == Some(text)
        });
    let (from, body) = match &change {
        Some((last, body)) => (format!("{:016x}", last.sum), body.as_str()),
        None => ("whole".to_owned(), text),
    };
    let head = format!(
        "{MARK}{at} {} {from} {to:016x} {} {:016x}\n",
        why.word(),
        body.len(),
        sum(body.as_bytes())
    );
    (head + body, change.is_none())
}

/// Files that only this person's account can read.
fn private() -> OpenOptions {
    #[cfg_attr(not(unix), expect(unused_mut))]
    let mut options = OpenOptions::new();
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options
}

fn new_name() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let next = NEXT.fetch_add(1, Ordering::Relaxed);
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    let now = now.map_or(0, |now| now.as_nanos() as u64);
    format!("{now:016x}-{:x}-{next:x}.txt", std::process::id())
}

fn is_name(name: &str) -> bool {
    let name = name.trim_end_matches(".txt").trim_end_matches(".tmp");
    let parts: Vec<&str> = name.split('-').collect();
    parts.len() == 3
        && parts[0].len() == 16
        && parts
            .iter()
            .all(|part| u64::from_str_radix(part, 16).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn at(minute: u64) -> SystemTime {
        time(1_800_000_000_000 + minute * 60_000)
    }

    struct Desk {
        dir: tempfile::TempDir,
        history: History,
    }

    impl Desk {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            fs::create_dir(dir.path().join("notes")).unwrap();
            let history = History::new(&dir.path().join("history"));
            Self { dir, history }
        }

        fn note(&self, name: &str) -> PathBuf {
            self.dir.path().join("notes").join(name)
        }

        fn add(&mut self, name: &str, texts: &[&str]) -> PathBuf {
            let note = self.note(name);
            for (minute, text) in texts.iter().enumerate() {
                let minute = at(minute as u64);
                assert!(self.history.add(&note, text, Why::Written, minute).unwrap());
            }
            note
        }

        fn texts(&mut self, note: &Path) -> Vec<String> {
            let Some(id) = self.history.of(note) else {
                return Vec::new();
            };
            texts(&self.history.read(&id).unwrap())
        }

        fn compare(&mut self, minute: u64) {
            let root = self.dir.path().join("notes");
            let notes = store::scan(&root).unwrap();
            self.history
                .compare(&root, &notes, |_| true, &[], at(minute))
                .unwrap();
        }

        fn only_file(&self) -> PathBuf {
            let files = fs::read_dir(self.dir.path().join("history")).unwrap();
            let files = files.flatten().map(|entry| entry.path());
            let files: Vec<_> = files
                .filter(|path| path.extension().is_some_and(|it| it == "txt"))
                .collect();
            assert_eq!(files.len(), 1);
            files[0].clone()
        }
    }

    fn texts(log: &Log) -> Vec<String> {
        let mut all = Vec::new();
        log.each(|version, text| {
            assert_eq!(log.text(version.at).as_deref(), Some(text));
            all.push(text.to_owned());
            true
        });
        assert_eq!(all.len(), log.versions().len());
        all
    }

    #[test]
    fn versions_come_back_as_they_were() {
        let mut desk = Desk::new();
        let all = [
            "",
            "một\n\nhai\n",
            "một\r\nba\n",
            "=== 1\n=== ",
            "một\n\nhai\n",
        ];
        let note = desk.add("a.md", &all);
        assert_eq!(desk.texts(&note), all);
        // The same again is no version.
        let again = desk.history.add(&note, all[4], Why::Written, at(9));
        assert!(!again.unwrap());
        // Another run of the app goes on from there.
        desk.history = History::new(&desk.dir.path().join("history"));
        // Even if the clock was set back.
        let more = desk.history.add(&note, "more", Why::Elsewhere, at(0));
        assert!(more.unwrap());
        assert_eq!(desk.texts(&note).len(), 6);
        assert_eq!(desk.texts(&desk.note("other.md")), [""; 0]);
    }

    #[test]
    fn a_small_change_takes_little_room() {
        let mut desk = Desk::new();
        let mut text = "A paragraph of some length, as they are.\n\n".repeat(500);
        let note = desk.note("a.md");
        for minute in 0..200 {
            text += "One more line.\n\n";
            desk.history
                .add(&note, &text, Why::Written, at(minute))
                .unwrap();
        }
        assert_eq!(desk.texts(&note).len(), 200);
        assert!(desk.history.size() < 9 * text.len() as u64);
    }

    #[cfg(unix)]
    #[test]
    fn only_their_writer_can_read_them() {
        use std::os::unix::fs::PermissionsExt;
        let mut desk = Desk::new();
        desk.add("a.md", &["one"]);
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&desk.only_file()), 0o600);
        assert_eq!(mode(&desk.dir.path().join("history")), 0o700);
    }

    #[test]
    fn damage_costs_only_what_it_hit() {
        let mut desk = Desk::new();
        let all: Vec<String> = (0..80)
            .map(|n| format!("Always the same.\n\n{}\n", "word ".repeat(n)))
            .collect();
        let all: Vec<&str> = all.iter().map(String::as_str).collect();
        let note = desk.add("a.md", &all);
        let file = desk.only_file();
        let whole = fs::read(&file).unwrap();

        // The end is missing, as after a crash.
        fs::write(&file, &whole[..whole.len() - 5]).unwrap();
        assert_eq!(desk.texts(&note), all[..79]);
        desk.history
            .add(&note, "after", Why::Written, at(100))
            .unwrap();
        let texts = desk.texts(&note);
        assert_eq!(texts.len(), 80);
        assert_eq!(texts[79], "after");

        // Something in the middle was spoiled.
        let mut spoiled = whole.clone();
        let middle = whole.len() / 2;
        spoiled[middle..middle + 40].fill(0xff);
        fs::write(&file, &spoiled).unwrap();
        let id = desk.history.of(&note).unwrap();
        assert!(desk.history.read(&id).unwrap().damaged);
        let texts = desk.texts(&note);
        assert!(texts.len() > 40, "{}", texts.len());
        assert!(texts.iter().all(|text| all.contains(&text.as_str())));
        assert_eq!(texts.last().unwrap(), all[79]);

        // Not ours, or from a later notanib: left alone, and a new one is begun.
        fs::write(&file, "notanib history 2\nwhat follows").unwrap();
        desk.history = History::new(&desk.dir.path().join("history"));
        assert_eq!(desk.history.of(&note), None);
        desk.history.add(&note, "new", Why::Before, at(0)).unwrap();
        assert_eq!(desk.texts(&note), ["new"]);
        assert!(fs::read_to_string(&file).unwrap().ends_with("what follows"));
    }

    #[test]
    fn damage_never_costs_all_that_came_after() {
        let mut desk = Desk::new();
        let long = "The same words in every version of it. ".repeat(20);
        let all: Vec<String> = (0..100).map(|n| format!("{long}\n\n{n}\n")).collect();
        let all: Vec<&str> = all.iter().map(String::as_str).collect();
        let note = desk.add("a.md", &all);
        let file = desk.only_file();
        let mut bytes = fs::read(&file).unwrap();
        let second = find(&bytes, find(&bytes, 0).unwrap() + 1).unwrap();
        bytes[second + 2..second + 6].fill(b'?');
        fs::write(&file, &bytes).unwrap();
        desk.history = History::new(&desk.dir.path().join("history"));
        let left = desk.texts(&note);
        assert!(left.len() > 50, "{}", left.len());
        assert_eq!(left.last().unwrap(), all[99]);
    }

    #[test]
    fn versions_never_go_to_a_note_that_only_looks_like_it() {
        let mut desk = Desk::new();
        let empty = desk.add("empty.md", &["words of mine", ""]);
        let alike = desk.add("alike.md", &["other words", "alike"]);
        // Two that have its name as well don't settle it.
        let twins = ["one.md", "two.md", "x/alike.md", "y/alike.md"];
        fs::write(desk.note("new.md"), "").unwrap();
        for name in twins {
            let note = desk.note(name);
            fs::create_dir_all(note.parent().unwrap()).unwrap();
            fs::write(note, "alike").unwrap();
        }
        desk.compare(5);
        for name in twins.into_iter().chain(["new.md"]) {
            assert_eq!(desk.texts(&desk.note(name)), [""; 0], "{name}");
        }
        for (note, first) in [(empty, "words of mine"), (alike, "other words")] {
            let gone = desk.history.all().iter().find(|kept| kept.note == note);
            let id = gone.unwrap().id.clone();
            assert_eq!(texts(&desk.history.read(&id).unwrap())[0], first);
        }
    }

    #[test]
    fn they_go_along_with_a_note() {
        let mut desk = Desk::new();
        let one = desk.add("one.md", &["a", "b"]);
        let two = desk.note("T\\wo\nlines.md");
        desk.history.renamed(&one, &two, at(5)).unwrap();
        assert_eq!(desk.texts(&one), [""; 0]);
        assert_eq!(desk.texts(&two), ["a", "b"]);
        // A new note with the old name starts from nothing.
        desk.add("one.md", &["c"]);
        assert_eq!(desk.texts(&one), ["c"]);
        assert_eq!(desk.texts(&two), ["a", "b"]);
    }

    #[test]
    fn the_trash_and_back() {
        let mut desk = Desk::new();
        let note = desk.add("a.md", &["a", "b"]);
        desk.history.trashed(&note, at(5)).unwrap();
        assert_eq!(desk.history.of(&note), None);
        assert_eq!(desk.history.all()[0].state, State::Trashed(at(5)));
        desk.history.put_back(&note).unwrap();
        assert_eq!(desk.texts(&note), ["a", "b"]);

        // Another note with that name isn't the one in the trash.
        desk.history.trashed(&note, at(6)).unwrap();
        fs::write(&note, "something else").unwrap();
        desk.compare(7);
        assert_eq!(desk.history.of(&note), None);
        // The Finder put it back.
        fs::write(&note, "b").unwrap();
        desk.compare(8);
        assert_eq!(desk.texts(&note), ["a", "b"]);
    }

    #[test]
    fn of_two_with_one_name_in_the_trash_the_last_comes_back() {
        let mut desk = Desk::new();
        let note = desk.add("a.md", &["the first"]);
        desk.history.trashed(&note, at(1)).unwrap();
        desk.add("a.md", &["the second"]);
        desk.history.trashed(&note, at(2)).unwrap();
        desk.history.put_back(&note).unwrap();
        assert_eq!(desk.texts(&note), ["the second"]);
    }

    #[test]
    fn a_name_that_had_versions_keeps_them_apart() {
        let mut desk = Desk::new();
        let old = desk.add("b.md", &["old one"]);
        let note = desk.add("a.md", &["a", "b"]);
        desk.history.renamed(&note, &old, at(5)).unwrap();
        assert_eq!(desk.texts(&old), ["a", "b"]);
        let states: Vec<_> = desk.history.all().iter().map(|it| it.state).collect();
        assert_eq!(states.len(), 2);
        assert!(states.contains(&State::Missing(at(5))) && states.contains(&State::Here));
    }

    #[test]
    fn follows_a_change_of_capitals() {
        let mut desk = Desk::new();
        let note = desk.add("a note.md", &["a", "b"]);
        // Too short to be known by its words.
        fs::write(&note, "b").unwrap();
        let now = desk.note("A Note.md");
        fs::rename(&note, &now).unwrap();
        desk.compare(5);
        assert_eq!(desk.texts(&now), ["a", "b"]);
        assert_eq!(desk.history.of(&note), None);
    }

    #[test]
    fn finds_a_note_that_was_moved_by_another_program() {
        let mut desk = Desk::new();
        let one = desk.add("one.md", &["first words", "last words"]);
        let two = desk.add("two.md", &["other", "alike"]);
        fs::create_dir(desk.note("in")).unwrap();
        fs::write(desk.note("in/new name.md"), "last words").unwrap();
        // Two that say the same, and one of them has the name.
        fs::write(desk.note("in/two.md"), "alike").unwrap();
        fs::write(desk.note("in/copy.md"), "alike").unwrap();
        desk.compare(5);
        assert_eq!(desk.texts(&one), [""; 0]);
        assert_eq!(desk.texts(&two), [""; 0]);
        let moved = desk.note("in/new name.md");
        assert_eq!(desk.texts(&moved), ["first words", "last words"]);
        assert_eq!(desk.texts(&desk.note("in/two.md")), ["other", "alike"]);

        // The whole folder has another name.
        let (old, new) = (desk.dir.path().join("notes"), desk.dir.path().join("mine"));
        fs::rename(&old, &new).unwrap();
        let notes = store::scan(&new).unwrap();
        desk.history
            .compare(&new, &notes, |_| true, &[], at(5))
            .unwrap();
        assert_eq!(desk.texts(&new.join("in/new name.md")).len(), 2);
        fs::rename(&new, &old).unwrap();
        desk.compare(5);

        // Gone, and nothing is like it.
        fs::remove_file(&moved).unwrap();
        desk.compare(6);
        assert_eq!(desk.history.of(&moved), None);
        // It was only away for a moment.
        fs::write(&moved, "changed too").unwrap();
        desk.compare(7);
        assert_eq!(desk.texts(&moved).len(), 2);
        // Another one with that name, much later.
        fs::remove_file(&moved).unwrap();
        desk.compare(8);
        fs::write(&moved, "a new note").unwrap();
        desk.compare(8 + 60 * 24 * 2);
        assert_eq!(desk.history.of(&moved), None);
    }

    #[test]
    fn nothing_is_gone_while_its_folder_is_away() {
        let mut desk = Desk::new();
        let note = desk.add("one.md", &["first", "last"]);
        let (here, away) = (desk.dir.path().join("notes"), desk.dir.path().join("away"));
        fs::rename(&here, &away).unwrap();
        // It can't be listed at all.
        desk.history
            .compare(&here, &[], |_| true, &[], at(5))
            .unwrap();
        assert_eq!(desk.texts(&note).len(), 2);
        // Another folder has a copy of it, and doesn't get its versions.
        let other = desk.dir.path().join("other");
        fs::create_dir(&other).unwrap();
        fs::write(other.join("one.md"), "last").unwrap();
        let notes = store::scan(&other).unwrap();
        desk.history
            .compare(&other, &notes, |_| true, std::slice::from_ref(&here), at(6))
            .unwrap();
        assert_eq!(desk.texts(&note).len(), 2);
        assert_eq!(desk.history.of(&other.join("one.md")), None);
    }

    #[test]
    fn old_ones_go_when_they_were_replaced_long_ago() {
        let mut desk = Desk::new();
        let here = desk.add("here.md", &["a", "b", "c"]);
        let gone = desk.add("gone.md", &["x", "y"]);
        desk.history.trashed(&gone, at(50)).unwrap();
        desk.history.forget_before(at(0)).unwrap();
        assert_eq!(desk.texts(&here).len(), 3);
        // "a" stood until minute 1, and "b" until minute 2.
        desk.history.forget_before(at(2)).unwrap();
        assert_eq!(desk.texts(&here), ["b", "c"]);
        // What a note says now stays, however old.
        desk.history.forget_before(at(49)).unwrap();
        assert_eq!(desk.texts(&here), ["c"]);
        assert_eq!(desk.history.all().len(), 2);
        desk.history.forget_before(at(51)).unwrap();
        assert_eq!(desk.history.all().len(), 1);
        desk.history.put_back(&gone).unwrap();
        assert_eq!(desk.texts(&gone), [""; 0]);
    }

    #[test]
    fn a_passage_goes_from_every_version() {
        let mut desk = Desk::new();
        let note = desk.add(
            "a.md",
            &[
                "My secret.",
                "One.\n\nMy secret.\n\nTwo.\n",
                "One.\n\nMy secret.\n\nTwo, and more.\n\nMy secret.\n",
                "One.\n\nMy secret is safe.\n",
            ],
        );
        let id = desk.history.of(&note).unwrap();
        assert_eq!(desk.history.read(&id).unwrap().having("My secret."), 3);
        assert_eq!(desk.history.read(&id).unwrap().having("  "), 0);
        desk.history.forget_passage(&id, "My secret.\n").unwrap();
        // What says something else stays, even if it starts the same.
        let left = [
            "One.\n\nTwo.\n",
            "One.\n\nTwo, and more.\n\n",
            "One.\n\nMy secret is safe.\n",
        ];
        assert_eq!(desk.texts(&note), left);
        let file = fs::read_to_string(desk.only_file()).unwrap();
        assert!(!file.contains("My secret."));
        assert!(!desk.history.read(&id).unwrap().damaged);
        // With nothing else in any of them, the note has no versions.
        let note = desk.add("b.md", &["Only this.", "Only this.\n"]);
        let id = desk.history.of(&note).unwrap();
        desk.history.forget_passage(&id, "Only this.").unwrap();
        assert_eq!(desk.history.of(&note), None);
    }

    #[test]
    fn says_how_much_there_is_and_what_would_go() {
        let mut desk = Desk::new();
        assert_eq!(desk.history.totals(), Totals::default());
        desk.add("here.md", &["a", "b", "c"]);
        let gone = desk.add("gone.md", &["x", "y"]);
        desk.history.trashed(&gone, at(50)).unwrap();
        let totals = desk.history.totals();
        assert!(totals.size > 0);
        let counts = (
            totals.notes,
            totals.versions,
            totals.gone_notes,
            totals.gone_versions,
        );
        assert_eq!(counts, (2, 5, 1, 2));
        for minute in [0, 1, 2, 49, 51] {
            let before = desk.history.totals().versions;
            let old = desk.history.older_than(at(minute));
            desk.history.forget_before(at(minute)).unwrap();
            assert_eq!(desk.history.totals().versions, before - old);
        }
        let gone = desk.add("gone too.md", &["x", "y"]);
        desk.history.trashed(&gone, at(50)).unwrap();
        desk.history.forget_gone().unwrap();
        assert_eq!(desk.history.totals().gone_notes, 0);
        assert_eq!(desk.history.totals().notes, 1);
    }

    #[test]
    fn deleting_leaves_nothing_behind() {
        let mut desk = Desk::new();
        let note = desk.add("a.md", &["one\n\n", "one\n\nsecret\n\n", "one\n\ntwo\n\n"]);
        let id = desk.history.of(&note).unwrap();
        desk.history.forget(&id, at(1)).unwrap();
        assert_eq!(desk.texts(&note), ["one\n\n", "one\n\ntwo\n\n"]);
        let file = desk.only_file();
        assert!(!fs::read_to_string(&file).unwrap().contains("secret"));
        // And it goes on from there.
        desk.history
            .add(&note, "three", Why::Written, at(9))
            .unwrap();
        assert_eq!(desk.texts(&note).len(), 3);
        desk.history.forget_note(&id).unwrap();
        assert!(!file.exists());

        desk.add("b.md", &["b"]);
        let folder = desk.dir.path().join("history");
        fs::write(folder.join("a letter.txt"), "not ours").unwrap();
        desk.history.forget_all().unwrap();
        assert!(desk.history.all().is_empty());
        assert!(folder.join("a letter.txt").exists());
    }

    #[test]
    fn a_full_disk_is_left_alone() {
        let mut desk = Desk::new();
        let note = desk.add("a.md", &["a"]);
        desk.history.full = true;
        assert!(desk.history.add(&note, "b", Why::Written, at(3)).is_err());
        assert_eq!(desk.texts(&note), ["a"]);
    }

    #[test]
    fn two_at_once_take_turns() {
        let mut desk = Desk::new();
        let note = desk.add("a.md", &["start"]);
        std::thread::scope(|scope| {
            for who in 0..4 {
                let folder = desk.dir.path().join("history");
                let note = note.clone();
                scope.spawn(move || {
                    let mut history = History::new(&folder);
                    for n in 0..25 {
                        let text = format!("start\n\n{who}: {n}");
                        history.add(&note, &text, Why::Written, at(n)).unwrap();
                    }
                });
            }
        });
        assert_eq!(desk.texts(&note).len(), 101);
    }

    proptest! {
        #[test]
        fn any_file_can_be_read(bytes in proptest::collection::vec(any::<u8>(), 0..300)) {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("a.txt");
            let mut whole = format!("{FIRST_LINE}\n/a.md\nhere{MARK}").into_bytes();
            whole.extend(bytes);
            fs::write(&path, &whole).unwrap();
            texts(&Log::read(&path).unwrap());
        }

        #[test]
        fn a_change_makes_the_new_text(old in "([a-c -]|\n|đ){0,40}", new in "([a-c -]|\n|đ){0,40}") {
            prop_assert_eq!(change(&old, &describe(&old, &new)), Some(new));
        }

        #[test]
        fn no_change_can_break_anything(old in ".{0,20}", body in "(keep|drop|add) [0-9]{1,20}\n.{0,9}") {
            change(&old, &body);
        }
    }
}
