//! Which notes are open, in the tabs of one page or of two side by side. Only
//! names and their order: the notes themselves are the window's.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const LEFT: usize = 0;
pub const RIGHT: usize = 1;

/// A note is in one tab of a page at most, and can be on both pages. With one
/// page, it is the left one.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Open {
    tabs: [Vec<PathBuf>; 2],
    /// The notes of each page that show their Markdown. None if nobody said.
    markdown: Option<[Vec<PathBuf>; 2]>,
    /// Which tab of each page is the one that shows.
    on: [usize; 2],
    /// The page that is written on.
    at: usize,
    /// Tells the pages apart when one of them comes, goes or changes sides.
    #[serde(skip)]
    pages: [usize; 2],
}

impl Default for Open {
    fn default() -> Self {
        Self {
            tabs: Default::default(),
            markdown: None,
            on: [0, 0],
            at: LEFT,
            pages: [0, 1],
        }
    }
}

/// Where a note opens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Spot {
    /// In place of the one that is written on.
    Here,
    /// In a tab of its own, after that one.
    Tab,
    /// On the other page, which may not be there yet.
    Beside,
    /// On the page of this side. With one page there are two then.
    Side(usize),
    /// In the row of tabs on this side, before the one that is there now.
    Row(usize, usize),
    /// In the tab it has on this side.
    There(usize),
}

impl Open {
    pub fn only(note: PathBuf) -> Self {
        let mut open = Self::default();
        open.tabs[LEFT].push(note);
        open
    }

    pub fn is_empty(&self) -> bool {
        self.tabs[LEFT].is_empty()
    }

    /// Whether the same notes are open in the same places.
    pub fn has_the_tabs_of(&self, other: &Self) -> bool {
        self.tabs == other.tabs
    }

    pub fn is_two(&self) -> bool {
        !self.tabs[RIGHT].is_empty()
    }

    /// Whether there is anything to choose between.
    pub fn is_many(&self) -> bool {
        self.is_two() || self.tabs[LEFT].len() > 1
    }

    pub fn at(&self) -> usize {
        self.at
    }

    pub fn tabs(&self, side: usize) -> &[PathBuf] {
        &self.tabs[side]
    }

    /// Which tab of a page shows.
    pub fn on(&self, side: usize) -> usize {
        self.on[side]
    }

    /// The note on a page.
    pub fn shown(&self, side: usize) -> Option<&Path> {
        self.tabs[side].get(self.on[side]).map(PathBuf::as_path)
    }

    /// The note that is written in.
    pub fn current(&self) -> Option<&Path> {
        self.shown(self.at)
    }

    /// Where a note is, on the page that is written on before the other.
    pub fn find(&self, note: &Path) -> Option<(usize, usize)> {
        let at = self.at.min(RIGHT);
        [at, 1 - at]
            .into_iter()
            .find_map(|side| Some((side, self.place_on(side, note)?)))
    }

    /// Which tab of this page has the note.
    pub fn place_on(&self, side: usize, note: &Path) -> Option<usize> {
        self.tabs[side].iter().position(|it| it == note)
    }

    pub fn has(&self, note: &Path) -> bool {
        self.find(note).is_some()
    }

    /// Which side the page that was on this one is on in `now`, if it is there.
    pub fn side_in(&self, side: usize, now: &Self) -> Option<usize> {
        [LEFT, RIGHT]
            .into_iter()
            .find(|to| !now.tabs[*to].is_empty() && now.pages[*to] == self.pages[side])
    }

    // Markdown, or the words as they are meant to look, for each tab.

    fn shows_markdown(&self, side: usize, note: &Path) -> bool {
        let markdown = self.markdown.as_ref();
        markdown.is_some_and(|notes| notes[side].iter().any(|it| it == note))
    }

    /// Whether the tab that shows on this page is in Markdown.
    pub fn is_markdown(&self, side: usize) -> bool {
        self.shown(side)
            .is_some_and(|note| self.shows_markdown(side, note))
    }

    /// For the tab that is written in.
    pub fn set_markdown(&mut self, on: bool) {
        if let Some(note) = self.current().map(Path::to_owned) {
            self.mark(self.at, &note, on);
        }
    }

    fn mark(&mut self, side: usize, note: &Path, on: bool) {
        let notes = &mut self.markdown.get_or_insert_default()[side];
        notes.retain(|it| it != note);
        if on {
            notes.push(note.to_owned());
        }
    }

    /// For every tab, where nothing was said about them yet.
    pub fn or_markdown(&mut self, on: bool) {
        if self.markdown.is_none() && !self.is_empty() {
            let all = if on {
                self.tabs.clone()
            } else {
                Default::default()
            };
            self.markdown = Some(all);
        }
    }

    // Opening, moving and closing.

    /// Opens a note, or goes to it where it is open already. Only beside, or on
    /// a page that is named, it opens a second time.
    pub fn open(&mut self, note: &Path, spot: Spot) {
        let known = self.find(note);
        let (at, after) = (self.at, self.on[self.at] + 1);
        // As it is where it is open, or as the one that is written in.
        let markdown = match known {
            Some((side, _)) => self.shows_markdown(side, note),
            None => self.is_markdown(at),
        };
        let was = self.clone();
        match (spot, known) {
            (Spot::Here | Spot::Tab, Some(place)) => self.show(place),
            (Spot::Here, None) => match self.tabs[at].get_mut(self.on[at]) {
                Some(tab) => *tab = note.to_owned(),
                None => self.put(note, at, 0),
            },
            (Spot::Tab, None) => self.put(note, at, after),
            (Spot::Beside, _) if !self.is_two() => self.divide(note, RIGHT),
            (Spot::Beside, _) => self.open_on(1 - at, note, self.on[1 - at] + 1),
            (Spot::Side(side), _) if !self.is_two() => self.divide(note, side),
            (Spot::Side(side) | Spot::There(side), _) => {
                self.open_on(side, note, self.tabs[side].len());
            }
            (Spot::Row(side, before), _) => self.put(note, side, before),
        }
        let had = |side: &usize| {
            was.place_on(*side, note).is_some() && was.side_in(*side, self) == Some(self.at)
        };
        if was.markdown.is_some() && ![LEFT, RIGHT].iter().any(had) {
            self.mark(self.at, note, markdown);
        }
        self.tidy();
    }

    /// Takes a tab from its page to another place.
    pub fn move_tab(&mut self, from: usize, note: &Path, spot: Spot) {
        let Some(ix) = self.place_on(from, note) else {
            return self.open(note, spot);
        };
        let markdown = self.shows_markdown(from, note);
        match spot {
            Spot::Side(side) if !self.is_two() => {
                self.take(from, ix);
                self.divide(note, side);
            }
            Spot::Side(side) if side != from => {
                self.take(from, ix);
                self.open_on(side, note, self.tabs[side].len());
            }
            Spot::Row(side, before) if side != from => {
                self.take(from, ix);
                self.put(note, side, before);
            }
            _ => return self.open(note, spot),
        }
        if self.markdown.is_some() {
            self.mark(self.at, note, markdown);
        }
        self.tidy();
    }

    /// Goes to the tab it has there, or puts it in a new one.
    fn open_on(&mut self, side: usize, note: &Path, before: usize) {
        match self.place_on(side, note) {
            Some(ix) => self.show((side, ix)),
            None => self.put(note, side, before),
        }
    }

    fn show(&mut self, (side, ix): (usize, usize)) {
        self.at = side;
        self.on[side] = ix;
    }

    /// Into the tabs of a page, from where it is among them.
    fn put(&mut self, note: &Path, side: usize, before: usize) {
        let mut before = before;
        if let Some(ix) = self.place_on(side, note) {
            before -= usize::from(ix < before);
            self.take(side, ix);
        }
        let before = before.min(self.tabs[side].len());
        self.tabs[side].insert(before, note.to_owned());
        self.show((side, before));
    }

    /// One page becomes two, with this note alone on the new one.
    fn divide(&mut self, note: &Path, side: usize) {
        if side == LEFT {
            self.swap();
        }
        self.tabs[side] = vec![note.to_owned()];
        self.pages[side] = self.pages[1 - side] + 1;
        self.show((side, 0));
    }

    fn swap(&mut self) {
        self.tabs.swap(LEFT, RIGHT);
        self.on.swap(LEFT, RIGHT);
        self.pages.swap(LEFT, RIGHT);
        if let Some(notes) = &mut self.markdown {
            notes.swap(LEFT, RIGHT);
        }
    }

    /// The one after it takes its place, or else the one before.
    fn take(&mut self, side: usize, ix: usize) {
        self.tabs[side].remove(ix);
        let on = self.on[side];
        let last = self.tabs[side].len().saturating_sub(1);
        self.on[side] = if on > ix { on - 1 } else { on }.min(last);
    }

    /// Closes one tab. Its page goes with the last one.
    pub fn close_tab(&mut self, side: usize, note: &Path) {
        if let Some(ix) = self.place_on(side, note) {
            self.take(side, ix);
            self.tidy();
        }
    }

    /// Takes a note out of every tab it has.
    pub fn close(&mut self, note: &Path) -> bool {
        let was = self.has(note);
        while let Some((side, _)) = self.find(note) {
            self.close_tab(side, note);
        }
        was
    }

    /// The same, but for tabs that show.
    pub fn close_unseen(&mut self, note: &Path) {
        for side in [RIGHT, LEFT] {
            if self.shown(side) != Some(note) {
                self.close_tab(side, note);
            }
        }
    }

    /// Closes a whole page.
    pub fn close_page(&mut self, side: usize) {
        self.tabs[side].clear();
        self.tidy();
    }

    pub fn renamed(&mut self, from: &Path, to: &Path) {
        // Another tab may have had the new name before.
        if from != to && self.has(from) {
            self.close(to);
        }
        let markdown = self.markdown.iter_mut().flatten().flatten();
        for tab in self.tabs.iter_mut().flatten().chain(markdown) {
            if tab == from {
                *tab = to.to_owned();
            }
        }
    }

    /// Whether there is a page there to write on.
    pub fn turn(&mut self, side: usize) -> bool {
        let there = !self.tabs[side].is_empty();
        if there {
            self.at = side;
        }
        there
    }

    /// To the next tab of the page, round from the last to the first.
    pub fn step(&mut self, by: isize) {
        let count = self.tabs[self.at].len().max(1) as isize;
        let on = &mut self.on[self.at];
        *on = (*on as isize + by).rem_euclid(count) as usize;
    }

    /// Closes every note in a folder.
    pub fn leave(&mut self, folder: &Path) {
        self.keep(|note| !note.starts_with(folder));
    }

    /// A whole folder has another place now.
    pub fn folder_moved(&mut self, from: &Path, to: &Path) {
        let notes: Vec<PathBuf> = self.tabs.iter().flatten().cloned().collect();
        for note in notes {
            if let Ok(inside) = note.strip_prefix(from) {
                self.renamed(&note, &to.join(inside));
            }
        }
    }

    /// Every note that has a tab, once for each.
    pub fn all(&self) -> Vec<PathBuf> {
        self.tabs.iter().flatten().cloned().collect()
    }

    /// Leaves out what isn't there any more.
    pub fn keep(&mut self, is_there: impl Fn(&Path) -> bool) {
        for note in self.all().iter().filter(|note| !is_there(note)) {
            self.close(note);
        }
        self.tidy();
    }

    /// Whatever the file said, or was done: no note twice on a page, and no gap
    /// on the left.
    fn tidy(&mut self) {
        for (side, tabs) in self.tabs.iter_mut().enumerate() {
            let mut known: Vec<PathBuf> = Vec::new();
            let on = tabs.get(self.on[side]).cloned();
            tabs.retain(|note| {
                let new = !known.contains(note);
                if new {
                    known.push(note.clone());
                }
                new
            });
            let on = tabs.iter().position(|note| Some(note) == on.as_ref());
            self.on[side] = on.unwrap_or(0);
            if let Some(notes) = &mut self.markdown {
                notes[side].retain(|note| tabs.contains(note));
            }
        }
        self.at = self.at.min(RIGHT);
        if self.tabs[LEFT].is_empty() {
            self.swap();
        }
        if !self.is_two() {
            self.at = LEFT;
        }
        if self.is_empty() {
            self.markdown = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As in "a [b] | *[c] d": the pages, what shows on each, and where the
    /// writer is.
    fn says(open: &Open) -> String {
        let pages = [LEFT, RIGHT]
            .into_iter()
            .filter(|side| !open.tabs(*side).is_empty());
        let pages = pages.map(|side| {
            let tabs = open.tabs(side).iter().enumerate().map(|(ix, note)| {
                if ix == open.on(side) {
                    format!("[{}]", note.display())
                } else {
                    note.display().to_string()
                }
            });
            let star = if open.is_two() && side == open.at() {
                "*"
            } else {
                ""
            };
            format!("{star}{}", tabs.collect::<Vec<_>>().join(" "))
        });
        pages.collect::<Vec<_>>().join(" | ")
    }

    fn after(steps: &[(&str, Spot)]) -> Open {
        let mut open = Open::default();
        for (note, spot) in steps {
            open.open(Path::new(note), *spot);
        }
        open
    }

    #[test]
    fn a_note_opens_where_it_was_asked_to() {
        use Spot::{Beside, Here, Row, Side, Tab};
        assert_eq!(says(&after(&[("a", Here), ("b", Here)])), "[b]");
        assert_eq!(says(&after(&[("a", Here), ("b", Tab)])), "a [b]");
        assert_eq!(says(&after(&[("a", Here), ("b", Beside)])), "[a] | *[b]");
        assert_eq!(
            says(&after(&[("a", Here), ("b", Side(LEFT))])),
            "*[b] | [a]"
        );
        let two = [("a", Here), ("b", Beside)];
        let more = |more: (&'static str, Spot)| says(&after(&[two[0], two[1], more]));
        assert_eq!(more(("c", Here)), "[a] | *[c]");
        assert_eq!(more(("c", Beside)), "*a [c] | [b]");
        assert_eq!(more(("c", Side(RIGHT))), "[a] | *b [c]");
        assert_eq!(more(("c", Row(LEFT, 0))), "*[c] a | [b]");
    }

    #[test]
    fn a_note_is_on_a_page_once() {
        use Spot::{Beside, Here, Row, Side, Tab, There};
        let two = [("a", Here), ("b", Tab), ("c", Beside)];
        let then = |more: (&'static str, Spot)| says(&after(&[two[0], two[1], two[2], more]));
        assert_eq!(says(&after(&two)), "a [b] | *[c]");
        // Asked for by its name, it is only gone to.
        assert_eq!(then(("a", Here)), "*[a] b | [c]");
        assert_eq!(then(("a", Tab)), "*[a] b | [c]");
        // Beside, or on a side, it is there too.
        assert_eq!(then(("c", Beside)), "*a b [c] | [c]");
        assert_eq!(then(("b", Beside)), "*a [b] | [c]");
        assert_eq!(then(("b", Side(RIGHT))), "a [b] | *c [b]");
        assert_eq!(then(("c", Row(LEFT, 1))), "*a [c] b | [c]");
        assert_eq!(then(("c", Side(RIGHT))), "a [b] | *[c]");
        // Within its row it moves.
        assert_eq!(then(("a", Row(LEFT, 2))), "*b [a] | [c]");
        assert_eq!(says(&after(&[("a", Here), ("a", Beside)])), "[a] | *[a]");
        let left = [("a", Here), ("b", Tab), ("b", Side(LEFT))];
        assert_eq!(says(&after(&left)), "*[b] | a [b]");
        // Then the page that is written on comes first.
        let mut both = after(&[("a", Here), ("a", Beside), ("b", Tab), ("a", Here)]);
        assert_eq!(says(&both), "[a] | *[a] b");
        both.open(Path::new("b"), Here);
        both.open(Path::new("a"), There(LEFT));
        assert_eq!(says(&both), "*[a] | a [b]");
        both.close_tab(RIGHT, Path::new("a"));
        assert_eq!(says(&both), "*[a] | [b]");
    }

    #[test]
    fn a_tab_moves() {
        use Spot::{Beside, Here, Row, Side, Tab};
        let moved = |from: usize, note: &str, spot: Spot| {
            let mut open = after(&[("a", Here), ("b", Tab), ("c", Beside)]);
            open.move_tab(from, Path::new(note), spot);
            says(&open)
        };
        assert_eq!(moved(LEFT, "b", Side(RIGHT)), "[a] | *c [b]");
        assert_eq!(moved(LEFT, "a", Row(RIGHT, 0)), "[b] | *[a] c");
        assert_eq!(moved(LEFT, "a", Row(LEFT, 2)), "*b [a] | [c]");
        // The last of its page.
        assert_eq!(moved(RIGHT, "c", Side(LEFT)), "a b [c]");
        assert_eq!(moved(RIGHT, "c", Row(LEFT, 1)), "a [c] b");
        let mut one = after(&[("a", Here), ("b", Tab)]);
        one.move_tab(LEFT, Path::new("b"), Side(LEFT));
        assert_eq!(says(&one), "*[b] | [a]");
        // Where it is already, there is one of it then.
        let mut twice = after(&[("a", Here), ("a", Beside), ("b", Tab)]);
        twice.move_tab(LEFT, Path::new("a"), Side(RIGHT));
        assert_eq!(says(&twice), "[a] b");
    }

    #[test]
    fn each_tab_has_its_own_markdown() {
        use Spot::{Beside, Here, Row, Side, Tab};
        let mut open = Open::only("a".into());
        open.or_markdown(true);
        let on = |open: &Open| [LEFT, RIGHT].map(|side| open.is_markdown(side));
        assert_eq!(on(&open), [true, false]);
        // Beside itself it starts the same, and is changed alone.
        open.open(Path::new("a"), Beside);
        assert_eq!(on(&open), [true, true]);
        open.set_markdown(false);
        assert_eq!(on(&open), [true, false]);
        // A new tab is like the one before it, and so is another note in it.
        open.open(Path::new("b"), Tab);
        assert_eq!(on(&open), [true, false]);
        open.set_markdown(true);
        open.open(Path::new("c"), Here);
        assert_eq!(on(&open), [true, true]);
        open.open(Path::new("a"), Here);
        assert_eq!(on(&open), [true, false]);
        // It goes along with a tab, a new name, and the page.
        open.renamed(Path::new("a"), Path::new("x"));
        assert_eq!(on(&open), [true, false]);
        open.move_tab(RIGHT, Path::new("c"), Row(LEFT, 0));
        assert_eq!(says(&open), "*[c] x | [x]");
        assert_eq!(on(&open), [true, false]);
        open.close_page(LEFT);
        assert_eq!(on(&open), [false, false]);
        open.open(Path::new("y"), Side(LEFT));
        open.set_markdown(true);
        assert_eq!(on(&open), [true, false]);
        // And it is there the next time.
        let again: Open = toml::from_str(&toml::to_string(&open).unwrap()).unwrap();
        assert_eq!(on(&again), [true, false]);
        assert_eq!(says(&again), "*[y] | [x]");
    }

    #[test]
    fn pages_are_told_apart() {
        use Spot::{Beside, Here, Side};
        let was = after(&[("a", Here), ("a", Beside)]);
        let mut left = was.clone();
        left.close_page(RIGHT);
        assert_eq!(was.side_in(LEFT, &left), Some(LEFT));
        assert_eq!(was.side_in(RIGHT, &left), None);
        let mut right = was.clone();
        right.close_page(LEFT);
        assert_eq!(was.side_in(LEFT, &right), None);
        assert_eq!(was.side_in(RIGHT, &right), Some(LEFT));
        let one = after(&[("a", Here)]);
        let mut two = one.clone();
        two.open(Path::new("b"), Side(LEFT));
        assert_eq!(one.side_in(LEFT, &two), Some(RIGHT));
    }

    #[test]
    fn closing_the_last_note_closes_its_page() {
        use Spot::{Beside, Here, Tab};
        let mut open = after(&[("a", Here), ("b", Beside), ("c", Tab), ("d", Tab)]);
        assert_eq!(says(&open), "[a] | *b c [d]");
        open.close(Path::new("d"));
        assert_eq!(says(&open), "[a] | *b [c]");
        open.close(Path::new("b"));
        assert_eq!(says(&open), "[a] | *[c]");
        let mut left = open.clone();
        left.close(Path::new("a"));
        assert_eq!(says(&left), "[c]");
        assert_eq!(left.at(), LEFT);
        open.close_page(RIGHT);
        assert_eq!(says(&open), "[a]");
        open.close(Path::new("a"));
        assert!(open.is_empty() && open.current().is_none());
    }

    #[test]
    fn tabs_go_round_and_names_change() {
        use Spot::{Here, Tab};
        let mut open = after(&[("a", Here), ("b", Tab), ("c", Tab)]);
        open.step(1);
        assert_eq!(says(&open), "[a] b c");
        open.step(-1);
        assert_eq!(says(&open), "a b [c]");
        open.renamed(Path::new("b"), Path::new("x"));
        assert_eq!(says(&open), "a x [c]");
        open.renamed(Path::new("c"), Path::new("a"));
        assert_eq!(says(&open), "x [a]");
    }

    #[test]
    fn a_damaged_file_opens_what_it_can() {
        let read = |text: &str| {
            let mut open: Open = toml::from_str(text).unwrap();
            open.keep(|note| note != Path::new("gone"));
            says(&open)
        };
        let text = "tabs = [[\"gone\"], [\"a\", \"a\", \"b\"]]\non = [4, 2]\nat = 9";
        assert_eq!(read(text), "a [b]");
        assert_eq!(read("tabs = [[\"a\"], [\"a\"]]"), "*[a] | [a]");
        assert_eq!(read(""), "");
    }
}
