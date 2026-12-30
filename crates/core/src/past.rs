//! Searching what notes used to say. In memory only, and only of what is no
//! longer in its note: docs/HISTORY.md, *Search through time*.

use crate::diff;
use crate::fold::Query;
use crate::history::{History, Id, Kept, Log, State};
use crate::library::{Folded, Rank, Snippet, Wanted, in_parallel};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

/// A paragraph that went.
#[derive(Debug)]
struct Passage {
    had: SystemTime,
    until: SystemTime,
    from: usize,
    text: String,
    folded: Folded,
    /// What came in its place. If that has the words too, they weren't lost here.
    came: Arc<Folded>,
}

#[derive(Debug)]
struct Page {
    kept: Kept,
    file: PathBuf,
    stamp: Option<(u64, SystemTime)>,
    passages: Vec<Passage>,
}

/// A passage that was found. The best come first, and then the latest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PastHit {
    pub id: Id,
    /// Where the note is, or was.
    pub note: PathBuf,
    pub state: State,
    /// The last version that had it.
    pub version: SystemTime,
    /// When it was gone.
    pub until: SystemTime,
    /// The whole paragraph, and where it starts in that version.
    pub passage: String,
    pub from: usize,
    pub snippet: Snippet,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PastFound {
    pub hits: Vec<PastHit>,
    /// How many there are, of which `hits` are the first.
    pub total: usize,
}

/// Which files there are to look through. The history says, and reading them can
/// be done elsewhere.
pub fn files(history: &mut History, roots: &[PathBuf]) -> Vec<(Kept, PathBuf)> {
    let kept: Vec<Kept> = history.all().to_vec();
    let ours = kept
        .into_iter()
        .filter(|kept| roots.iter().any(|root| kept.note.starts_with(root)));
    ours.map(|kept| {
        let file = history.file(&kept.id);
        (kept, file)
    })
    .collect()
}

/// Cheap to copy.
#[derive(Clone, Debug, Default)]
pub struct Past {
    pages: Arc<Vec<Arc<Page>>>,
}

fn stamp(file: &Path) -> Option<(u64, SystemTime)> {
    let metadata = fs::metadata(file).ok()?;
    Some((metadata.len(), metadata.modified().ok()?))
}

impl Page {
    fn read(kept: Kept, file: PathBuf) -> Self {
        let stamp = stamp(&file);
        let passages = Log::read(&file).map_or(Vec::new(), |log| passages(&log, kept.state));
        Self {
            kept,
            file,
            stamp,
            passages,
        }
    }
}

fn passages(log: &Log, state: State) -> Vec<Passage> {
    let mut all: Vec<Passage> = Vec::new();
    let mut add = |had, until, from: usize, went: &str, came: &Arc<Folded>| {
        for part in diff::paragraphs(went) {
            let text = went[part.clone()].trim_end();
            let folded = Folded::new(text);
            // Written on, as most paragraphs are while they are written.
            if folded.plain.trim().is_empty() || came.plain.contains(&folded.plain) {
                continue;
            }
            all.push(Passage {
                had,
                until,
                from: from + part.start,
                text: text.to_owned(),
                folded,
                came: came.clone(),
            });
        }
    };
    log.changes(|it| {
        let came = Arc::new(Folded::new(it.came));
        add(it.had, it.until, it.from, it.went, &came);
    });
    let last = log.last();
    if let (Some(since), Some((version, text))) = (state.gone_since(), &last) {
        add(version.at, since, 0, text, &Arc::default());
    }
    // It may have been put back, or moved to another place in the note.
    let now = match state {
        State::Here => last.map(|(_, text)| Folded::new(&text)),
        _ => None,
    };
    if let Some(now) = now {
        all.retain(|passage| !now.plain.contains(&passage.folded.plain));
    }
    // Only the last time that the same words went.
    let mut seen = HashSet::new();
    let mut last_time: Vec<bool> = all
        .iter()
        .rev()
        .map(|passage| seen.insert(passage.folded.plain.as_str()))
        .collect();
    all.retain(|_| last_time.pop().unwrap_or(true));
    all
}

impl Past {
    /// Reads the files that are new or have changed.
    pub fn refreshed(&self, files: &[(Kept, PathBuf)]) -> Self {
        let known: HashMap<&Path, &Arc<Page>> = self
            .pages
            .iter()
            .map(|page| (page.file.as_path(), page))
            .collect();
        let pages = in_parallel(files, |(kept, file)| match known.get(file.as_path()) {
            Some(page) if page.kept == *kept && page.stamp == stamp(file) => (*page).clone(),
            _ => Arc::new(Page::read(kept.clone(), file.clone())),
        });
        Self {
            pages: Arc::new(pages),
        }
    }

    pub fn search(&self, query: &Query, limit: usize) -> PastFound {
        let wanted = Wanted::new(query);
        if query.is_empty() || query.text.is_empty() {
            return PastFound::default();
        }
        let found = in_parallel(&self.pages, |page| {
            let passages = page.passages.iter().enumerate();
            let found = passages.filter_map(|(ix, passage)| {
                let rank = wanted.rank_passage(&passage.folded)?;
                // A phrase that was broken up is gone, even if its words stayed.
                let stayed = wanted.rank_passage(&passage.came);
                let stayed = stayed.is_some_and(|stayed| stayed.is_phrase() || !rank.is_phrase());
                (!stayed).then_some((rank, ix))
            });
            found.collect::<Vec<(Rank, usize)>>()
        });
        let pages = found.into_iter().zip(self.pages.iter());
        let mut found: Vec<_> = pages
            .flat_map(|(found, page)| {
                let each = found.into_iter();
                each.map(move |(rank, ix)| (rank, &page.passages[ix], page))
            })
            .collect();
        let total = found.len();
        type One<'a> = (Rank, &'a Passage, &'a Arc<Page>);
        let order = |(rank, a, page): &One<'_>, (other, b, than): &One<'_>| {
            other
                .cmp(rank)
                .then_with(|| b.until.cmp(&a.until))
                .then_with(|| page.kept.id.cmp(&than.kept.id))
                .then_with(|| a.from.cmp(&b.from))
        };
        if found.len() > limit {
            found.select_nth_unstable_by(limit, order);
            found.truncate(limit);
        }
        found.sort_by(order);
        let hits = found.into_iter().filter_map(|(_, passage, page)| {
            Some(PastHit {
                id: page.kept.id.clone(),
                note: page.kept.note.clone(),
                state: page.kept.state,
                version: passage.had,
                until: passage.until,
                passage: passage.text.clone(),
                from: passage.from,
                snippet: wanted.snippet(&passage.text)?,
            })
        });
        PastFound {
            hits: hits.collect(),
            total,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::Why;
    use std::time::Duration;

    struct Desk {
        _dir: tempfile::TempDir,
        root: PathBuf,
        history: History,
        past: Past,
    }

    fn at(minute: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000 + minute * 60)
    }

    impl Desk {
        fn new(notes: &[(&str, &[&str])]) -> Self {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path().join("notes");
            let history = History::new(&dir.path().join("history"));
            let mut desk = Self {
                _dir: dir,
                root,
                history,
                past: Past::default(),
            };
            for (name, texts) in notes {
                for (minute, text) in texts.iter().enumerate() {
                    desk.add(name, text, minute as u64);
                }
            }
            desk
        }

        fn add(&mut self, name: &str, text: &str, minute: u64) {
            let note = self.root.join(name);
            self.history
                .add(&note, text, Why::Written, at(minute))
                .unwrap();
        }

        fn found(&mut self, query: &str) -> Vec<PastHit> {
            let files = files(&mut self.history, std::slice::from_ref(&self.root));
            self.past = self.past.refreshed(&files);
            let found = self.past.search(&Query::new(query), 20);
            assert_eq!(found.total, found.hits.len());
            for hit in &found.hits {
                let text = self.history.read(&hit.id).unwrap().text(hit.version);
                assert!(text.unwrap()[hit.from..].starts_with(&hit.passage));
            }
            found.hits
        }

        fn passages(&mut self, query: &str) -> Vec<String> {
            let hits = self.found(query).into_iter();
            hits.map(|hit| hit.passage).collect()
        }
    }

    const PLEASURE: &str = "It is about the pleasure of writing by hand.";

    #[test]
    fn a_deleted_sentence_is_found_once() {
        let one = format!("# Pens\n\n{PLEASURE}\n");
        let two = format!("# Pens and ink\n\n{PLEASURE}\n");
        let three = format!("# Pens and ink\n\n{PLEASURE}\n\nMore.\n");
        let versions = [&one, &two, &three, "# Pens and ink\n\nMore.\n"];
        let mut desk = Desk::new(&[("a.md", &versions), ("b.md", &[PLEASURE])]);
        let found = desk.found("the pleasure of writing");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].passage, PLEASURE);
        assert_eq!((found[0].version, found[0].until), (at(2), at(3)));
        let snippet = &found[0].snippet;
        assert_eq!(
            &snippet.text[snippet.found[0].clone()],
            "the pleasure of writing"
        );
        // Without its capitals, its accents, or all of its words.
        assert_eq!(desk.passages("PLEASURE hand").len(), 1);
        assert_eq!(desk.passages("pleasure pencil").len(), 0);
        assert_eq!(desk.passages("").len(), 0);
        // What is still there isn't lost.
        assert_eq!(desk.passages("ink").len(), 0);

        // It was put back.
        desk.add("a.md", &format!("Elsewhere in it.\n\n{PLEASURE}\n"), 9);
        assert_eq!(desk.passages("the pleasure of writing").len(), 0);
    }

    #[test]
    fn writing_a_paragraph_leaves_nothing_to_find() {
        let versions = [
            "Bút",
            "Bút máy và",
            "Bút máy và giấy",
            "Bút máy, giấy và mực",
        ];
        let mut desk = Desk::new(&[("a.md", &versions)]);
        assert_eq!(desk.passages("bút máy"), [""; 0]);
        // But a phrase that was changed can be.
        assert_eq!(desk.passages("may va giay"), ["Bút máy và giấy"]);
        assert_eq!(desk.passages("giay va"), [""; 0]);
    }

    #[test]
    fn all_of_a_note_that_is_gone_is_found() {
        let mut desk = Desk::new(&[("a.md", &["one\n\ntwo pens\n"])]);
        assert_eq!(desk.passages("pens"), [""; 0]);
        let note = desk.root.join("a.md");
        desk.history.trashed(&note, at(7)).unwrap();
        let found = desk.found("pens");
        assert_eq!(found[0].passage, "two pens");
        assert_eq!(found[0].until, at(7));
        assert_eq!(found[0].state, State::Trashed(at(7)));
        // And nothing of what was deleted for good.
        desk.history.forget_all().unwrap();
        assert_eq!(desk.passages("pens"), [""; 0]);
    }

    #[test]
    fn the_best_and_the_latest_come_first() {
        let mut desk = Desk::new(&[
            ("a.md", &["of writing, a pleasure", "x"]),
            ("b.md", &["the pleasure of writing", "x"]),
        ]);
        desk.add("c.md", "the pleasure of writing it", 5);
        desk.add("c.md", "x", 6);
        assert_eq!(
            desk.passages("pleasure of writing"),
            [
                "the pleasure of writing it",
                "the pleasure of writing",
                "of writing, a pleasure"
            ]
        );
        let found = desk.past.search(&Query::new("writing"), 1);
        assert_eq!((found.hits.len(), found.total), (1, 3));
    }
}
