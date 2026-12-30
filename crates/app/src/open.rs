//! Which notes are open, in the tabs of one page or of two side by side. Only
//! names and their order: the notes themselves are the window's.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const LEFT: usize = 0;
pub const RIGHT: usize = 1;

/// A note is in one tab at most, on whichever page. With one page, it is the
/// left one.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Open {
    tabs: [Vec<PathBuf>; 2],
    /// Which tab of each page is the one that shows.
    on: [usize; 2],
    /// The page that is written on.
    at: usize,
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

    pub fn find(&self, note: &Path) -> Option<(usize, usize)> {
        [LEFT, RIGHT].into_iter().find_map(|side| {
            let ix = self.tabs[side].iter().position(|it| it == note)?;
            Some((side, ix))
        })
    }

    pub fn has(&self, note: &Path) -> bool {
        self.find(note).is_some()
    }

    /// Opens a note, or goes to it where it is open already.
    pub fn open(&mut self, note: &Path, spot: Spot) {
        let known = self.find(note);
        let (at, after) = (self.at, self.on[self.at] + 1);
        match (spot, known) {
            (Spot::Here | Spot::Tab, Some(place)) => self.show(place),
            // It is beside this one.
            (Spot::Beside, Some(place)) if place.0 != at => self.show(place),
            (Spot::Here, None) => match self.tabs[at].get_mut(self.on[at]) {
                Some(tab) => *tab = note.to_owned(),
                None => self.put(note, at, 0),
            },
            (Spot::Tab, None) => self.put(note, at, after),
            (Spot::Beside, _) if self.is_two() => self.put(note, 1 - at, self.on[1 - at] + 1),
            (Spot::Beside, _) => self.divide(note, RIGHT),
            (Spot::Side(side), _) if self.is_two() => {
                self.put(note, side, self.tabs[side].len());
            }
            (Spot::Side(side), _) => self.divide(note, side),
            (Spot::Row(side, before), _) => self.put(note, side, before),
        }
        self.tidy();
    }

    fn show(&mut self, (side, ix): (usize, usize)) {
        self.at = side;
        self.on[side] = ix;
    }

    /// Into the tabs of a page, from wherever it is.
    fn put(&mut self, note: &Path, side: usize, before: usize) {
        let mut before = before;
        if let Some((was, ix)) = self.find(note) {
            before -= usize::from(was == side && ix < before);
            self.take(was, ix);
        }
        let before = before.min(self.tabs[side].len());
        self.tabs[side].insert(before, note.to_owned());
        self.show((side, before));
    }

    /// One page becomes two, with this note alone on the new one.
    fn divide(&mut self, note: &Path, side: usize) {
        if let Some((was, ix)) = self.find(note) {
            self.take(was, ix);
        }
        let rest = std::mem::take(&mut self.tabs[LEFT]);
        self.on[1 - side] = self.on[LEFT];
        self.tabs[1 - side] = rest;
        self.tabs[side] = vec![note.to_owned()];
        self.show((side, 0));
    }

    /// The one after it takes its place, or else the one before.
    fn take(&mut self, side: usize, ix: usize) {
        self.tabs[side].remove(ix);
        let on = self.on[side];
        let last = self.tabs[side].len().saturating_sub(1);
        self.on[side] = if on > ix { on - 1 } else { on }.min(last);
    }

    /// Takes a note out of its tab. Its page goes with the last one.
    pub fn close(&mut self, note: &Path) -> bool {
        let Some((side, ix)) = self.find(note) else {
            return false;
        };
        self.take(side, ix);
        self.tidy();
        true
    }

    /// The same for one that isn't on screen.
    pub fn close_unseen(&mut self, note: &Path) {
        if ![LEFT, RIGHT]
            .into_iter()
            .any(|side| self.shown(side) == Some(note))
        {
            self.close(note);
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
        for tab in self.tabs.iter_mut().flatten() {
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

    /// Leaves out what isn't there any more.
    pub fn keep(&mut self, is_there: impl Fn(&Path) -> bool) {
        let gone: Vec<PathBuf> = self.tabs.iter().flatten().cloned().collect();
        for note in gone.iter().filter(|note| !is_there(note)) {
            self.close(note);
        }
        self.tidy();
    }

    /// Whatever the file said, or was done: no note twice, and no gap on the left.
    fn tidy(&mut self) {
        let mut known: Vec<PathBuf> = Vec::new();
        for (side, tabs) in self.tabs.iter_mut().enumerate() {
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
        }
        self.at = self.at.min(RIGHT);
        if self.tabs[LEFT].is_empty() {
            self.tabs.swap(LEFT, RIGHT);
            self.on.swap(LEFT, RIGHT);
        }
        if !self.is_two() {
            self.at = LEFT;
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
    fn a_note_is_never_open_twice() {
        use Spot::{Beside, Here, Row, Side, Tab};
        let two = [("a", Here), ("b", Tab), ("c", Beside)];
        let then = |more: (&'static str, Spot)| says(&after(&[two[0], two[1], two[2], more]));
        assert_eq!(says(&after(&two)), "a [b] | *[c]");
        assert_eq!(then(("a", Here)), "*[a] b | [c]");
        assert_eq!(then(("a", Tab)), "*[a] b | [c]");
        assert_eq!(then(("b", Beside)), "*a [b] | [c]");
        // From one page to the other, and with it the last of its page.
        assert_eq!(then(("b", Side(RIGHT))), "[a] | *c [b]");
        assert_eq!(then(("c", Row(LEFT, 1))), "a [c] b");
        // Within its row.
        assert_eq!(then(("a", Row(LEFT, 2))), "*b [a] | [c]");
        // Nothing would be beside it.
        assert_eq!(says(&after(&[("a", Here), ("a", Beside)])), "[a]");
        assert_eq!(
            says(&after(&[("a", Here), ("b", Tab), ("b", Side(LEFT))])),
            "*[b] | [a]"
        );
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
        assert_eq!(read("tabs = [[\"a\"], [\"a\"]]"), "[a]");
        assert_eq!(read(""), "");
    }
}
