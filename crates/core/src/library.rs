//! Everything the notes say, kept in memory to be searched.
//!
//! It is a copy, read from the files when the folder is opened and thrown away
//! with the window. Nothing about it is ever written to disk.

use crate::fold::{self, Accents, Query, fold};
use crate::formatted::marks_in;
use crate::links::{self, Link, Move, Names};
use crate::store::{self, NoteEntry};
use std::collections::{BTreeMap, HashMap};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::SystemTime;

/// Beyond this a file is hardly a note, and only its name is searched.
const LONGEST: u64 = 32 * 1024 * 1024;
/// How far apart words may be and still count as said together, in bytes.
const NEAR: usize = 160;
/// How much of a note is shown around what was found, in characters.
const BEFORE: usize = 32;
const AROUND: usize = 200;

/// A note on screen whose text is ahead of its file.
pub type Ahead = (PathBuf, Arc<str>);

/// One note, as searching sees it.
#[derive(Debug)]
struct Page {
    entry: NoteEntry,
    title: Folded,
    /// The folder and the title, for finding a note by both.
    place: String,
    text: Folded,
    tags: Vec<String>,
    links: Vec<Link>,
    /// False if only its name can be searched.
    read: bool,
}

#[derive(Debug, Default)]
pub(crate) struct Folded {
    pub(crate) plain: String,
    /// With accents, if it has any.
    exact: Option<String>,
}

impl Folded {
    pub(crate) fn new(text: &str) -> Self {
        let plain = fold(text, Accents::Ignored);
        let exact = (!text.is_ascii())
            .then(|| fold(text, Accents::Kept))
            .filter(|exact| *exact != plain);
        Self { plain, exact }
    }

    fn has_exactly(&self, wanted: &str) -> bool {
        self.exact.as_ref().unwrap_or(&self.plain).contains(wanted)
    }
}

impl Page {
    fn new(entry: NoteEntry, text: Option<&str>) -> Self {
        Self {
            title: Folded::new(&entry.title),
            place: fold(
                &format!("{}/{}", entry.folder, entry.title),
                Accents::Ignored,
            ),
            text: text.map(Folded::new).unwrap_or_default(),
            tags: text.map(tags).unwrap_or_default(),
            links: text.map(links::links).unwrap_or_default(),
            read: text.is_some(),
            entry,
        }
    }

    fn load(entry: NoteEntry) -> Self {
        let text = (!entry.elsewhere && entry.len <= LONGEST)
            .then(|| store::load(&entry.path).ok())
            .flatten();
        match text {
            Some(contents) => Self::new(entry, Some(&contents.text.to_string())),
            None => Self::new(entry, None),
        }
    }
}

/// A note that was found. The best come first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    pub path: PathBuf,
    pub title: String,
    pub folder: String,
    pub modified: SystemTime,
    /// What to show in heavier letters in the title.
    pub in_title: Vec<Range<usize>>,
    pub snippet: Option<Snippet>,
}

/// The words around what was found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snippet {
    pub text: String,
    pub found: Vec<Range<usize>>,
    /// Where in the note's text the first of it is.
    pub at: Range<usize>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    pub hits: Vec<Hit>,
    /// How many there are, of which `hits` are the first.
    pub total: usize,
}

/// Cheap to copy, so searching never holds anything up.
#[derive(Clone, Debug, Default)]
pub struct Library {
    pages: Arc<Vec<Arc<Page>>>,
}

impl Library {
    /// Reads the notes that are new or have changed, and forgets those that are
    /// gone.
    pub fn refreshed(&self, notes: &[NoteEntry]) -> Self {
        let known: HashMap<&Path, &Arc<Page>> = self
            .pages
            .iter()
            .map(|page| (page.entry.path.as_path(), page))
            .collect();
        let pages = in_parallel(notes, |entry| match known.get(entry.path.as_path()) {
            Some(page) if page.entry == *entry => (*page).clone(),
            _ => Arc::new(Page::load(entry.clone())),
        });
        Self {
            pages: Arc::new(pages),
        }
    }

    /// With some notes as they are on screen, ahead of their files.
    pub fn with(&self, ahead: &[Ahead]) -> Self {
        if ahead.is_empty() {
            return self.clone();
        }
        let mut pages = (*self.pages).clone();
        for (path, text) in ahead {
            if let Some(page) = pages.iter_mut().find(|page| page.entry.path == *path) {
                let entry = NoteEntry {
                    // So that the file is read again once it is saved.
                    len: u64::MAX,
                    ..page.entry.clone()
                };
                *page = Arc::new(Page::new(entry, Some(text)));
            }
        }
        Self {
            pages: Arc::new(pages),
        }
    }

    /// How many notes could only be searched by name: they aren't on this
    /// computer, can't be read, or aren't text.
    pub fn unread(&self) -> usize {
        self.pages.iter().filter(|page| !page.read).count()
    }

    pub fn has_tags(&self) -> bool {
        self.pages.iter().any(|page| !page.tags.is_empty())
    }

    /// Every tag, as first written, and how many notes have it. A tag inside
    /// another, as in `#work/ideas`, counts for both.
    pub fn tags(&self) -> Vec<(String, usize)> {
        let mut found: BTreeMap<String, (String, usize)> = BTreeMap::new();
        for page in self.pages.iter() {
            let mut mine: Vec<&str> = page.tags.iter().flat_map(|tag| levels(tag)).collect();
            mine.sort_unstable_by_key(|tag| tag.to_lowercase());
            mine.dedup_by_key(|tag| tag.to_lowercase());
            for tag in mine {
                let (_, count) = found
                    .entry(tag.to_lowercase())
                    .or_insert_with(|| (tag.to_owned(), 0));
                *count += 1;
            }
        }
        found.into_values().collect()
    }

    /// The notes with a tag, or one inside it.
    pub fn tagged(&self, tag: &str) -> Vec<PathBuf> {
        let tag = tag.to_lowercase();
        let has = |page: &&Arc<Page>| {
            let mut mine = page.tags.iter().flat_map(|tag| levels(tag));
            mine.any(|mine| mine.to_lowercase() == tag)
        };
        let pages = self.pages.iter().filter(has);
        pages.map(|page| page.entry.path.clone()).collect()
    }

    /// The notes by what links call them.
    pub fn names(&self, roots: &[impl AsRef<Path>]) -> Names {
        Names::new(
            roots,
            self.pages.iter().map(|page| page.entry.path.as_path()),
        )
    }

    /// The notes with links to this one, most recently changed first, and where
    /// in each the links are.
    pub fn linking_to(&self, note: &Path, names: &Names) -> Vec<(NoteEntry, Vec<Range<usize>>)> {
        let found = in_parallel(&self.pages, |page| {
            let from = &page.entry.path;
            let to_it = page.links.iter().filter(|link| {
                !link.is_definition && from != note && names.note(from, link) == Some(note)
            });
            to_it.map(|link| link.range.clone()).collect::<Vec<_>>()
        });
        let mut found: Vec<_> = self
            .pages
            .iter()
            .zip(found)
            .filter(|(_, links)| !links.is_empty())
            .map(|(page, links)| (page.entry.clone(), links))
            .collect();
        found.sort_by(|(a, _), (b, _)| b.modified.cmp(&a.modified).then(a.path.cmp(&b.path)));
        found
    }

    /// The notes, by their paths before it, in which a move leaves a link wrong.
    pub fn wrong_after(&self, moved: &Move) -> Vec<PathBuf> {
        let wrong = in_parallel(&self.pages, |page| {
            let from = &page.entry.path;
            page.links
                .iter()
                .any(|link| link.written.is_some() && moved.anew(from, link).is_some())
        });
        let wrong = self.pages.iter().zip(wrong).filter(|(_, wrong)| *wrong);
        wrong.map(|(page, _)| page.entry.path.clone()).collect()
    }

    /// Finds notes by name and by what they say. All the words have to be there,
    /// and best is where they are there as they were typed.
    ///
    /// `ahead` are the notes on screen whose text is ahead of their files.
    pub fn search(&self, query: &Query, limit: usize, ahead: &[Ahead]) -> Found {
        if query.is_empty() {
            return Found::default();
        }
        let wanted = Wanted::new(query);
        if wanted.text.is_empty() {
            return Found::default();
        }
        let ranks = in_parallel(&self.pages, |page| wanted.rank(page));
        let mut found: Vec<(Rank, &Arc<Page>)> = ranks
            .into_iter()
            .zip(self.pages.iter())
            .filter_map(|(rank, page)| Some((rank?, page)))
            .collect();
        let total = found.len();
        let order = |(rank, page): &(Rank, &Arc<Page>), (other, than): &(Rank, &Arc<Page>)| {
            other
                .cmp(rank)
                .then_with(|| than.entry.modified.cmp(&page.entry.modified))
                .then_with(|| page.entry.path.cmp(&than.entry.path))
        };
        if found.len() > limit {
            found.select_nth_unstable_by(limit, order);
            found.truncate(limit);
        }
        found.sort_by(order);
        let hits = in_parallel(&found, |(_, page)| {
            let entry = &page.entry;
            let live = ahead.iter().find(|(path, _)| *path == entry.path);
            let snippet = match live {
                Some((_, text)) => wanted.snippet(text),
                None if page.read && wanted.is_in(&page.text.plain) => store::load(&entry.path)
                    .ok()
                    .and_then(|contents| wanted.snippet(&contents.text.to_string())),
                None => None,
            };
            Hit {
                path: entry.path.clone(),
                title: entry.title.clone(),
                folder: entry.folder.clone(),
                modified: entry.modified,
                in_title: wanted.places(&entry.title),
                snippet,
            }
        });
        Found { hits, total }
    }
}

/// How well a note answers, worst first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum How {
    /// The words are there, far apart.
    Scattered,
    /// The words are there, close together.
    Together,
    /// As typed, inside longer words.
    Within,
    /// As typed, from the start of a word.
    Phrase,
    /// As typed, whole words.
    Words,
    InTitle,
    TitleWord,
    TitleStart,
    Title,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Rank {
    how: How,
    /// With the same accents as were typed.
    exact: bool,
}

impl Rank {
    pub(crate) fn is_phrase(self) -> bool {
        self.how >= How::Within
    }
}

pub(crate) struct Wanted<'a> {
    text: &'a str,
    exact: Option<&'a str>,
    /// The longest first, since it is in the fewest notes.
    words: Vec<&'a str>,
}

impl<'a> Wanted<'a> {
    pub(crate) fn new(query: &'a Query) -> Self {
        let mut words: Vec<_> = query.text.split(' ').filter(|w| !w.is_empty()).collect();
        words.sort_by_key(|word| std::cmp::Reverse(word.len()));
        words.dedup();
        Self {
            text: &query.text,
            exact: query.exact.as_deref(),
            words,
        }
    }

    fn rank(&self, page: &Page) -> Option<Rank> {
        let (title, text) = (page.title.plain.as_str(), page.text.plain.as_str());
        let how = self.in_title(title, &page.place).or_else(|| {
            self.as_typed(text).or_else(|| {
                let there = |word: &&str| text.contains(*word) || title.contains(*word);
                if self.words.len() < 2 || !self.words.iter().all(there) {
                    return None;
                }
                Some(match self.nearby(text) {
                    Some(_) => How::Together,
                    None => How::Scattered,
                })
            })
        })?;
        let exact = self
            .exact
            .is_none_or(|exact| page.title.has_exactly(exact) || page.text.has_exactly(exact));
        Some(Rank { how, exact })
    }

    /// Whether the whole of it is there, and how well.
    fn as_typed(&self, text: &str) -> Option<How> {
        let mut how = None;
        // One in the middle of a word is no reason to stop looking.
        for (at, _) in text.match_indices(self.text).take(64) {
            let starts = !joins(text[..at].chars().next_back(), self.text.chars().next());
            let rest = &text[at + self.text.len()..];
            let ends = !joins(self.text.chars().next_back(), rest.chars().next());
            how = how.max(Some(match (starts, ends) {
                (true, true) => How::Words,
                (true, false) => How::Phrase,
                _ => How::Within,
            }));
            if how == Some(How::Words) {
                break;
            }
        }
        how
    }

    /// For one passage, where all the words are close together anyway.
    pub(crate) fn rank_passage(&self, text: &Folded) -> Option<Rank> {
        let all = || {
            let there = self.words.iter().all(|word| text.plain.contains(word));
            (self.words.len() > 1 && there).then_some(How::Together)
        };
        let how = self.as_typed(&text.plain).or_else(all)?;
        let exact = self.exact.is_none_or(|exact| text.has_exactly(exact));
        Some(Rank { how, exact })
    }

    fn in_title(&self, title: &str, place: &str) -> Option<How> {
        if title == self.text {
            return Some(How::Title);
        }
        if title.starts_with(self.text) {
            return Some(How::TitleStart);
        }
        let starts = |word: &str| {
            title
                .match_indices(word)
                .any(|(at, _)| !joins(title[..at].chars().next_back(), word.chars().next()))
        };
        if self.words.iter().all(|word| starts(word)) || initials(title).starts_with(self.text) {
            return Some(How::TitleWord);
        }
        let all = self.words.iter().all(|word| place.contains(word));
        let some = self.words.iter().any(|word| title.contains(word));
        (all && some).then_some(How::InTitle)
    }

    /// Where the words are close together: the place of the longest one there.
    fn nearby(&self, text: &str) -> Option<usize> {
        let (first, others) = self.words.split_first()?;
        text.match_indices(first).take(256).find_map(|(at, _)| {
            let from = floor(text, at.saturating_sub(NEAR));
            let to = floor(text, (at + first.len() + NEAR).min(text.len()));
            let around = &text[from..to];
            others
                .iter()
                .all(|word| around.contains(word))
                .then_some(at)
        })
    }

    fn is_in(&self, text: &str) -> bool {
        text.contains(self.text) || self.words.iter().any(|word| text.contains(word))
    }

    /// The whole of it in a text if it is there, or else its words.
    fn places(&self, text: &str) -> Vec<Range<usize>> {
        let mut found = Vec::new();
        if let Some(exact) = self.exact {
            found = fold::find(text, exact, Accents::Kept);
        }
        if found.is_empty() {
            found = fold::find(text, self.text, Accents::Ignored);
        }
        if found.is_empty() {
            for word in &self.words {
                found.extend(fold::find(text, word, Accents::Ignored));
            }
            found.sort_by_key(|range| (range.start, std::cmp::Reverse(range.end)));
            let mut end = 0;
            found.retain(|range| {
                let apart = range.start >= end;
                end = end.max(range.end);
                apart
            });
        }
        found
    }

    pub(crate) fn snippet(&self, text: &str) -> Option<Snippet> {
        let places = self.places(text);
        // Whole words first, then where the most of them are close together.
        let whole = |range: &Range<usize>| {
            let before = text[..range.start].chars().next_back();
            let after = text[range.end..].chars().next();
            let found = &text[range.clone()];
            !joins(before, found.chars().next()) && !joins(found.chars().next_back(), after)
        };
        let score = |ix: usize| {
            let range = &places[ix];
            let close = places[ix..]
                .iter()
                .take_while(|other| other.start < range.end + NEAR)
                .map(|range| fold(&text[range.clone()], Accents::Ignored));
            let mut close: Vec<String> = close.take(16).collect();
            close.sort_unstable();
            close.dedup();
            // A heading says less than the words under it, and is often the title.
            let line = text[..range.start].rfind('\n').map_or(0, |at| at + 1);
            (close.len(), !text[line..].starts_with('#'), whole(range))
        };
        let best = (0..places.len().min(512))
            .rev()
            .max_by_key(|ix| score(*ix))?;
        let at = places[best].clone();
        let mut from = at.start;
        for (count, (ix, c)) in text[..at.start].char_indices().rev().enumerate() {
            if c == '\n' || count == BEFORE * 2 {
                break;
            }
            // From the start of a word, unless there is none for a while.
            if count < BEFORE
                && text[..ix]
                    .chars()
                    .next_back()
                    .is_none_or(char::is_whitespace)
            {
                from = ix;
            }
        }
        let mut snippet = Snippet {
            text: String::new(),
            found: Vec::new(),
            at: at.clone(),
        };
        // Marks aren't what a note says, unless they are what was looked for.
        let line = text[..from].rfind('\n').map_or(0, |at| at + 1);
        let line = if from - line > 4096 { from } else { line };
        let long = text[at.end..].char_indices().nth(AROUND * 4);
        let piece = &text[line..long.map_or(text.len(), |(ix, _)| at.end + ix)];
        let hidden: Vec<_> = marks_in(piece)
            .into_iter()
            .map(|gone| (line + gone.range.start..line + gone.range.end, gone.show))
            .filter(|(mark, _)| {
                !places
                    .iter()
                    .any(|place| mark.start <= place.start && place.end <= mark.end)
            })
            .collect();
        let mut hidden = hidden.into_iter().peekable();
        if text[..from].chars().next_back().is_none_or(|c| c == '\n') {
            // The marks of a heading or a list aren't what it says.
            let words = text[from..at.start].trim_start_matches(['#', '-', '+', '>', ' ', '\t']);
            from = at.start - words.len();
        } else {
            snippet.text.push('\u{2026}');
        }
        let mut places = places[best..].iter().peekable();
        let mut opened = None;
        for (count, (ix, c)) in text[from..].char_indices().enumerate() {
            let ix = from + ix;
            if places.peek().is_some_and(|range| range.end <= ix) {
                places.next();
                let end = snippet.text.trim_end().len();
                snippet.found.extend(opened.take().map(|start| start..end));
            }
            if count >= AROUND && opened.is_none() || count >= AROUND * 4 {
                snippet.text.push('\u{2026}');
                break;
            }
            while hidden.next_if(|(mark, _)| mark.end <= ix).is_some() {}
            if let Some((mark, show)) = hidden.peek()
                && mark.contains(&ix)
            {
                if ix == mark.start && !(show == " " && snippet.text.ends_with(' ')) {
                    snippet.text += show;
                }
                continue;
            }
            if c.is_whitespace() {
                if !snippet.text.is_empty() && !snippet.text.ends_with(' ') {
                    snippet.text.push(' ');
                }
                continue;
            }
            if places.peek().is_some_and(|range| range.contains(&ix)) {
                opened.get_or_insert(snippet.text.len());
            }
            snippet.text.push(c);
        }
        let end = snippet.text.trim_end().len();
        snippet.text.truncate(end);
        snippet.found.extend(opened.map(|start| start..end));
        Some(snippet)
    }
}

/// Whether two letters beside each other are in one word.
fn joins(before: Option<char>, after: Option<char>) -> bool {
    let letter = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    letter(before) && letter(after)
}

fn initials(title: &str) -> String {
    let words = title.split(|c: char| !c.is_alphanumeric());
    let first: String = words.filter_map(|word| word.chars().next()).collect();
    // One letter is the start of a word already, and says little.
    if first.chars().count() > 1 {
        first
    } else {
        String::new()
    }
}

fn floor(text: &str, mut at: usize) -> usize {
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

/// `work/ideas` is in `work` too.
fn levels(tag: &str) -> impl Iterator<Item = &str> {
    tag.match_indices('/')
        .map(|(at, _)| &tag[..at])
        .chain([tag])
}

/// The tags in a note: `#` and a word, as in `#ideas` or `#work/ideas`. Not in
/// code, not a number, and not a colour such as `#dda8a8`.
pub fn tags(text: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let mut fence: Option<&str> = None;
    for line in text.lines() {
        let start = line.trim_start();
        let mark = ["```", "~~~"].into_iter().find(|m| start.starts_with(m));
        match (fence, mark) {
            (Some(open), Some(mark)) if open == mark => {
                fence = None;
                continue;
            }
            (Some(_), _) => continue,
            (None, Some(mark)) => {
                fence = Some(mark);
                continue;
            }
            _ => {}
        }
        if !line.contains('#') {
            continue;
        }
        let mut code = false;
        let mut before = ' ';
        for (at, c) in line.char_indices() {
            if c == '`' {
                code = !code;
            }
            if c == '#'
                && !code
                && !line[..at].ends_with("](")
                && (before.is_whitespace() || matches!(before, '(' | ','))
            {
                let rest = &line[at + 1..];
                let letter = |c: char| c.is_alphanumeric() || matches!(c, '-' | '_' | '/');
                let end = rest.find(|c| !letter(c) && !accent(c));
                let tag = rest[..end.unwrap_or(rest.len())].trim_end_matches(['/', '-', '_']);
                let ends = !rest[tag.len()..].starts_with('#');
                if ends && is_tag(tag) && !found.iter().any(|known| known == tag) {
                    found.push(tag.to_owned());
                }
            }
            before = c;
        }
    }
    found
}

fn accent(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}')
}

fn is_tag(tag: &str) -> bool {
    let colour = matches!(tag.len(), 3 | 6 | 8)
        && tag.chars().all(|c| c.is_ascii_hexdigit())
        && tag.contains(|c: char| c.is_ascii_digit());
    !colour
        && tag.contains(char::is_alphabetic)
        && !tag.starts_with(['/', '-'])
        && !tag.contains("//")
}

/// Does something for each of many, on every core.
pub(crate) fn in_parallel<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    const AT_ONCE: usize = 32;
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let threads = threads.min(items.len().div_ceil(AT_ONCE));
    if threads <= 1 {
        return items.iter().map(work).collect();
    }
    let next = AtomicUsize::new(0);
    let take = || {
        let mut done = Vec::new();
        loop {
            let from = next.fetch_add(AT_ONCE, Ordering::Relaxed);
            if from >= items.len() {
                return done;
            }
            let part = &items[from..(from + AT_ONCE).min(items.len())];
            done.push((from, part.iter().map(&work).collect::<Vec<R>>()));
        }
    };
    let mut parts: Vec<(usize, Vec<R>)> = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..threads).map(|_| scope.spawn(take)).collect();
        let done = threads.into_iter().map(|thread| thread.join());
        done.flat_map(|done| done.unwrap_or_else(|panic| std::panic::resume_unwind(panic)))
            .collect()
    });
    parts.sort_unstable_by_key(|(from, _)| *from);
    parts.into_iter().flat_map(|(_, part)| part).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::Duration;

    struct Desk {
        dir: tempfile::TempDir,
        library: Library,
    }

    impl Desk {
        /// The first is the newest.
        fn new(notes: &[(&str, &str)]) -> Self {
            let dir = tempfile::tempdir().unwrap();
            for (age, (name, text)) in notes.iter().enumerate() {
                let path = dir.path().join(name);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(&path, text).unwrap();
                let modified = SystemTime::now() - Duration::from_secs(60 * age as u64);
                let file = fs::File::options().write(true).open(&path).unwrap();
                file.set_modified(modified).unwrap();
            }
            let mut desk = Self {
                dir,
                library: Library::default(),
            };
            desk.refresh();
            desk
        }

        fn refresh(&mut self) {
            let notes = store::scan(self.dir.path()).unwrap();
            self.library = self.library.refreshed(&notes);
        }

        fn hits(&self, query: &str) -> Vec<Hit> {
            self.library.search(&Query::new(query), 50, &[]).hits
        }

        fn titles(&self, query: &str) -> Vec<String> {
            self.hits(query).into_iter().map(|hit| hit.title).collect()
        }
    }

    #[test]
    fn a_remembered_phrase_finds_its_note() {
        let desk = Desk::new(&[
            ("new.md", "Nothing here."),
            (
                "old.md",
                "# Boat\n\nMột chiếc thuyền *giấy*\ntrôi qua đêm, rất đẹp.\n",
            ),
        ]);
        for query in ["thuyen giay troi", "THUYỀN GIẤY", "dep", "giay dem"] {
            assert_eq!(desk.titles(query), ["old"], "{query}");
        }
        let snippet = desk.hits("giay troi").remove(0).snippet.unwrap();
        assert_eq!(snippet.text, "Một chiếc thuyền giấy trôi qua đêm, rất đẹp.");
        assert_eq!(&snippet.text[snippet.found[0].clone()], "giấy trôi");
        assert!(desk.titles("thuyen xanh").is_empty());
        assert!(desk.titles("  ").is_empty());
    }

    #[test]
    fn the_best_come_first() {
        let desk = Desk::new(&[
            ("far.md", &format!("rain {} coat", "word ".repeat(100))),
            ("near.md", "a coat for the rain"),
            ("inside.md", "a brain coating"),
            ("phrase.md", "my rain coat"),
            ("Old rain coat.md", ""),
            ("Rain coat list.md", ""),
            ("rain coat.md", ""),
        ]);
        assert_eq!(
            desk.titles("rain coat"),
            [
                "rain coat",
                "Rain coat list",
                "Old rain coat",
                "phrase",
                "inside",
                "near",
                "far"
            ]
        );
        // The same as typed, accents and all, before the rest; then the newest.
        let desk = Desk::new(&[("a.md", "ma"), ("b.md", "má"), ("c.md", "ma")]);
        assert_eq!(desk.titles("má"), ["b", "a", "c"]);
        assert_eq!(desk.titles("ma"), ["a", "b", "c"]);
    }

    #[test]
    fn a_name_can_be_shortened_or_given_with_its_folder() {
        let desk = Desk::new(&[
            ("work/Meeting notes.md", ""),
            ("home/Meeting notes.md", ""),
            ("Kế hoạch năm.md", ""),
        ]);
        assert_eq!(desk.titles("mee no").len(), 2);
        assert_eq!(desk.titles("mn").len(), 2);
        assert_eq!(desk.titles("khn"), ["Kế hoạch năm"]);
        let hits = desk.hits("home meeting");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].folder, "home");
    }

    #[test]
    fn keeps_up_with_the_files() {
        let mut desk = Desk::new(&[("a.md", "first"), ("b.md", "second")]);
        let path = desk.dir.path().join("a.md");
        fs::write(&path, "changed words").unwrap();
        fs::remove_file(desk.dir.path().join("b.md")).unwrap();
        fs::write(desk.dir.path().join("c.md"), [0xff, 0xfe]).unwrap();
        desk.refresh();
        assert_eq!(desk.titles("changed"), ["a"]);
        assert!(desk.titles("first").is_empty() && desk.titles("second").is_empty());
        assert_eq!(desk.library.unread(), 1);
        // What is on screen counts before it is saved, and until then only.
        let open = [(path, Arc::from("unsaved line"))];
        let ahead = desk.library.with(&open);
        let found = ahead.search(&Query::new("unsaved"), 9, &open);
        assert_eq!(found.hits[0].snippet.as_ref().unwrap().at, 0..7);
        let notes = store::scan(desk.dir.path()).unwrap();
        let back = ahead.refreshed(&notes);
        assert_eq!(back.search(&Query::new("unsaved"), 9, &[]).total, 0);
    }

    #[test]
    fn a_snippet_has_words_and_not_marks() {
        let desk = Desk::new(&[(
            "a.md",
            "- [ ] Ask **Mai** about the tide\n- [x] See [the letters](https://example.com/sea)\n\n> `ebb`\n",
        )]);
        let snippet = desk.hits("tide").remove(0).snippet.unwrap();
        assert_eq!(snippet.text, "Ask Mai about the tide See the letters ebb");
        assert_eq!(&snippet.text[snippet.found[0].clone()], "tide");
        // An address that was looked for is there to see.
        let snippet = desk.hits("example").remove(0).snippet.unwrap();
        assert_eq!(&snippet.text[snippet.found[0].clone()], "example");
    }

    #[test]
    fn a_snippet_is_cut_between_letters() {
        let long = format!("{} needle {}", "chữ ".repeat(400), "ẵ".repeat(3000));
        let desk = Desk::new(&[("a.md", &long)]);
        let snippet = desk.hits("needle").remove(0).snippet.unwrap();
        assert!(snippet.text.starts_with("\u{2026}chữ"), "{}", snippet.text);
        assert!(snippet.text.ends_with('\u{2026}'));
        assert!(snippet.text.chars().count() < 260);
        assert_eq!(&snippet.text[snippet.found[0].clone()], "needle");
        assert_eq!(&long[snippet.at], "needle");
    }

    #[test]
    fn tags_are_plain_words() {
        let text = "# Title\n#ideas, (#work/meetings) #nhật-ký #2024 #dda8a8 a#b\n\
            `#code` [x](#part) ## no\n```\n#fenced\n```\n#ideas #a/ ##x #x# #facade";
        assert_eq!(
            tags(text),
            ["ideas", "work/meetings", "nhật-ký", "a", "facade"]
        );
        let desk = Desk::new(&[
            ("a.md", "#Work #work/ideas"),
            ("b.md", "#work"),
            ("c.md", "none"),
        ]);
        let tags: Vec<_> = desk.library.tags();
        assert_eq!(tags.len(), 2);
        assert_eq!((tags[0].1, tags[1].0.as_str()), (2, "work/ideas"));
        assert_eq!(desk.library.tagged("WORK").len(), 2);
        assert_eq!(desk.library.tagged("work/ideas").len(), 1);
    }
}
