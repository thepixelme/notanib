//! Writing and formatting without touching Markdown by hand.
//!
//! Every function here answers with one [`Change`]: a single replacement, no
//! wider than it has to be. That makes each of them one step to undo, and leaves
//! every byte it doesn't name alone. Nothing here runs unless the writer does
//! something.
//!
//! For styles inside a line, the words are read as letters that each have some
//! styles, changed, and written back with the marks they had. A line that
//! doesn't survive that untouched is edited as plain text instead.

use crate::buffer::Selection;
use crate::formatted::{LineKind, LineView, Mark, Page, marker};
use crate::links::Form;
use crate::markdown::{BoxKind, Kind, Role, highlight};
use crate::{Buffer, Rope};
use std::ops::Range;

/// The verifier reads this much around a change, and no more.
const CONTEXT: usize = 64 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub range: Range<usize>,
    pub text: String,
    pub selection: Selection,
    /// Where typed text went, once the change is made.
    pub landed: Range<usize>,
    /// The styles the next letter should have, if not those of its place.
    pub style: Option<Vec<Kind>>,
}

impl Change {
    pub(crate) fn plain(range: Range<usize>, text: &str) -> Self {
        let landed = range.start..range.start + text.len();
        Self {
            range,
            text: text.to_owned(),
            selection: Selection::caret(landed.end),
            landed,
            style: None,
        }
    }

    /// Changes nothing, and puts the caret somewhere.
    pub(crate) fn caret(at: usize) -> Self {
        Self::plain(at..at, "")
    }

    pub fn is_empty(&self) -> bool {
        self.range.is_empty() && self.text.is_empty()
    }

    /// Leaves out what is the same before and after.
    fn trimmed(mut self, buffer: &Buffer) -> Self {
        let old = buffer.slice(self.range.clone()).into_owned();
        let same = |(a, b): &(char, char)| a == b;
        let front: usize = old
            .chars()
            .zip(self.text.chars())
            .take_while(same)
            .map(|(c, _)| c.len_utf8())
            .sum();
        let back: usize = old[front..]
            .chars()
            .rev()
            .zip(self.text[front..].chars().rev())
            .take_while(same)
            .map(|(c, _)| c.len_utf8())
            .sum();
        self.range = self.range.start + front..self.range.end - back;
        self.text = self.text[front..self.text.len() - back].to_owned();
        self
    }
}

/// What a line can be made into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Block {
    Text,
    Heading(u8),
    Bullets,
    Numbers,
    Tasks,
    Quote,
    /// A quote that stands out, and says why.
    Box(BoxKind),
    Code,
}

// Letters and their styles.

#[derive(Clone, Debug)]
struct Ink {
    kind: Kind,
    open: String,
    close: String,
    fresh: bool,
}

impl Ink {
    /// Whether its marks can stand beside a space, and be told from what is
    /// next to them. A pair of stars can't.
    fn is_exact(&self) -> bool {
        matches!(self.kind, Kind::Code | Kind::Link) || self.open.starts_with('<')
    }

    fn fresh(kind: Kind) -> Self {
        let mark = match kind {
            Kind::Strong => "**",
            Kind::Emphasis => "*",
            Kind::Strike => "~~",
            Kind::Code => "`",
            Kind::Link => "",
            Kind::Underline => "<u>",
            Kind::Highlight => "<mark>",
            Kind::Raised => "<sup>",
            Kind::Lowered => "<sub>",
            Kind::Keys => "<kbd>",
        };
        Self {
            kind,
            open: mark.to_owned(),
            close: mark.replace('<', "</"),
            fresh: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sort {
    Letter,
    /// A letter with a backslash before it.
    Escaped,
    /// The end of a line. Shown, but no style starts or ends on it.
    Break,
    /// Marks of a line, or a line that is all marks. Not shown.
    Hidden,
}

#[derive(Clone, Debug)]
struct Atom {
    text: String,
    /// Where it was. Typed ones have an empty range.
    was: Range<usize>,
    sort: Sort,
    inks: Vec<usize>,
    /// What is on the page instead, if it isn't the text.
    shown: Option<String>,
}

impl Atom {
    fn is_blank(&self) -> bool {
        self.text.chars().all(char::is_whitespace)
    }

    fn is_letter(&self) -> bool {
        matches!(self.sort, Sort::Letter | Sort::Escaped)
    }

    fn is_punctuation(&self) -> bool {
        let mut chars = self.text.chars();
        chars.next_back().is_some_and(|c| !c.is_alphanumeric())
    }
}

/// Some lines as letters.
struct Region {
    range: Range<usize>,
    atoms: Vec<Atom>,
    inks: Vec<Ink>,
}

impl Region {
    /// The lines from one to another. Those strictly between `first` and `last`
    /// can be left out when they are about to go.
    fn read(page: Page, mut first: usize, mut last: usize, all: bool) -> Self {
        let buffer = page.buffer;
        let gap = (!all && last > first + 1).then_some((first, last));
        let mut ids = Vec::new();
        // Styles can go on over the end of a line, so take all of them.
        loop {
            let range = buffer.line_range(first).start..buffer.line_range(last).end;
            ids.clear();
            ids.extend(page.pairs_over(range.clone()));
            let pairs = ids.iter().map(|id: &usize| &page.marks.pairs[*id]);
            let start = pairs.clone().map(|p| p.open.start).min();
            let end = pairs.map(|p| p.close.end).max();
            let from = buffer.line_of(start.unwrap_or(range.start)).min(first);
            let to = buffer.line_of(end.unwrap_or(range.end)).max(last);
            if (from, to) == (first, last) {
                break;
            }
            (first, last) = (from, to);
        }
        let mut region = Self {
            range: buffer.line_range(first).start..buffer.line_range(last).end,
            atoms: Vec::new(),
            inks: ids
                .iter()
                .map(|id| {
                    let pair = &page.marks.pairs[*id];
                    let mark = |mark: &Range<usize>| {
                        // Not on a letter's edge, if the note is yet to be read again.
                        let start = buffer.snap(mark.start);
                        let end = buffer.snap(mark.end).max(start);
                        buffer.slice(start..end).into_owned()
                    };
                    Ink {
                        kind: pair.kind,
                        open: mark(&pair.open),
                        close: mark(&pair.close),
                        fresh: false,
                    }
                })
                .collect(),
        };
        let inks_at = |at: usize| -> Vec<usize> {
            (0..ids.len())
                .filter(|ink| {
                    let pair = &page.marks.pairs[ids[*ink]];
                    pair.open.end <= at && at < pair.close.start
                })
                .collect()
        };
        let mut number = first;
        while number <= last {
            if let Some((before, after)) = gap
                && number == before + 1
            {
                let was = buffer.line_start(number)..buffer.line_start(after);
                region.push(String::new(), was, Sort::Hidden, Vec::new());
                number = after;
            }
            let view = page.line(number);
            region.read_line(page, &view, &inks_at);
            if number < last {
                let was = view.range.end..buffer.line_start(number + 1);
                let text = buffer.slice(was.clone()).into_owned();
                region.push(text, was.clone(), Sort::Break, inks_at(was.start));
            }
            number += 1;
        }
        region
    }

    fn read_line(&mut self, page: Page, view: &LineView, inks_at: &dyn Fn(usize) -> Vec<usize>) {
        let text = page.buffer.slice(view.range.clone());
        let start = view.range.start;
        if view.is_whole() {
            let range = view.range.clone();
            return self.push(text.into_owned(), range, Sort::Hidden, Vec::new());
        }
        if !view.lead.is_empty() {
            let lead = text[..view.lead.end - start].to_owned();
            self.push(lead, view.lead.clone(), Sort::Hidden, inks_at(start));
        }
        let mut at = view.lead.end;
        let mut cuts = view.cuts.iter().peekable();
        while at < view.range.end {
            let mut from = at;
            let mut sort = Sort::Letter;
            if let Some(cut) = cuts.next_if(|cut| cut.range.start <= at) {
                let mark = text[cut.range.start - start..cut.range.end - start].to_owned();
                at = cut.range.end;
                let (sort_of, inks) = match cut.role {
                    Role::Open(_) | Role::Close(_) => continue,
                    Role::Sign => (Sort::Letter, inks_at(cut.range.start)),
                    Role::Alone => (Sort::Hidden, inks_at(cut.range.start)),
                    Role::Bar => (Sort::Hidden, Vec::new()),
                    Role::Escape => (Sort::Escaped, Vec::new()),
                };
                if sort_of != Sort::Escaped {
                    self.push(mark, cut.range.clone(), sort_of, inks);
                    // One in a template is told apart by the page, not by Markdown.
                    if cut.style() != crate::markdown::Style::FIELD
                        && let Some(atom) = self.atoms.last_mut()
                    {
                        atom.shown = Some(cut.show().to_owned());
                    }
                    continue;
                }
                from = cut.range.start;
                sort = Sort::Escaped;
            }
            let len = text[at - start..].chars().next().map_or(1, char::len_utf8);
            let was = from..at + len;
            let letter = text[from - start..at + len - start].to_owned();
            self.push(letter, was, sort, inks_at(at));
            at += len;
        }
    }

    fn push(&mut self, text: String, was: Range<usize>, sort: Sort, inks: Vec<usize>) {
        self.atoms.push(Atom {
            text,
            was,
            sort,
            inks,
            shown: None,
        });
    }

    fn ink(&mut self, ink: Ink) -> usize {
        self.inks.push(ink);
        self.inks.len() - 1
    }

    fn has(&self, atom: usize, kind: Kind) -> Option<usize> {
        let inks = &self.atoms[atom].inks;
        inks.iter().copied().find(|i| self.inks[*i].kind == kind)
    }

    fn kinds(&self, atom: usize) -> Vec<Kind> {
        let inks = &self.atoms[atom].inks;
        inks.iter().map(|ink| self.inks[*ink].kind).collect()
    }

    /// The atoms that were in `range`.
    fn within(&self, range: &Range<usize>) -> Range<usize> {
        let start = self.atoms.partition_point(|a| a.was.start < range.start);
        let end = self.atoms.partition_point(|a| a.was.end <= range.end);
        start..end.max(start)
    }

    /// Makes the styles something Markdown can say: side by side they are one,
    /// inside one another in one order, and never against a space.
    fn tidy(&mut self) {
        for ix in 1..self.atoms.len() {
            for ink in self.atoms[ix].inks.clone() {
                let kind = self.inks[ink].kind;
                if self.inks[ink].is_exact() {
                    continue;
                }
                let Some(before) = self.has(ix - 1, kind).filter(|before| *before != ink) else {
                    continue;
                };
                for atom in &mut self.atoms[ix..] {
                    for other in &mut atom.inks {
                        if *other == ink {
                            *other = before;
                        }
                    }
                }
            }
        }
        let mut reach: Vec<Option<(usize, usize)>> = vec![None; self.inks.len()];
        for (ix, atom) in self.atoms.iter().enumerate() {
            for ink in &atom.inks {
                let reach = reach[*ink].get_or_insert((ix, ix));
                reach.1 = ix;
            }
        }
        let inks = &self.inks;
        for atom in &mut self.atoms {
            // The wider one goes around the other. Code is letter for letter,
            // so nothing goes inside it.
            atom.inks.sort_by_key(|ink| {
                let (start, end) = reach[*ink].unwrap_or_default();
                let code = inks[*ink].kind == Kind::Code;
                (code, start, std::cmp::Reverse(end))
            });
            atom.inks.dedup();
        }
        self.strip(|atom| !atom.is_letter() || atom.is_blank());
    }

    /// Takes styles off the letters at their edges that `off` says can't be.
    fn strip(&mut self, off: impl Fn(&Atom) -> bool) {
        loop {
            let mut wrong = Vec::new();
            for (ix, atom) in self.atoms.iter().enumerate() {
                let Some(ink) = atom.inks.last().copied() else {
                    continue;
                };
                let exact = self.inks[ink].is_exact() && atom.sort != Sort::Break;
                if exact || !off(atom) {
                    continue;
                }
                // It is written on without a break only if all around it is too.
                let on = |ix: Option<usize>| {
                    ix.and_then(|ix| self.atoms.get(ix))
                        .is_some_and(|other| other.inks.starts_with(&atom.inks))
                };
                if !on(ix.checked_sub(1)) || !on(Some(ix + 1)) {
                    wrong.push(ix);
                }
            }
            if wrong.is_empty() {
                return;
            }
            for ix in wrong {
                self.atoms[ix].inks.pop();
            }
        }
    }

    /// The text, and where each atom is in it.
    fn write(&self) -> (String, Vec<Range<usize>>) {
        let mut text = String::new();
        let mut places = Vec::with_capacity(self.atoms.len());
        let mut open: Vec<usize> = Vec::new();
        for atom in &self.atoms {
            let same = open.iter().zip(&atom.inks).take_while(|(a, b)| a == b);
            let same = same.count();
            for ink in open.drain(same..).rev() {
                text += &self.inks[ink].close;
            }
            for ink in &atom.inks[same..] {
                text += &self.inks[*ink].open;
                open.push(*ink);
            }
            let start = text.len();
            text += &atom.text;
            places.push(start..text.len());
        }
        for ink in open.into_iter().rev() {
            text += &self.inks[ink].close;
        }
        (text, places)
    }

    fn shown(&self) -> String {
        let mut out = String::new();
        for atom in &self.atoms {
            if let Some(shown) = &atom.shown {
                out += shown;
                continue;
            }
            match atom.sort {
                Sort::Letter => out += &atom.text,
                Sort::Escaped => out.extend(atom.text.chars().next_back()),
                Sort::Break => out.push('\n'),
                Sort::Hidden => {}
            }
        }
        out
    }

    /// Whether the text would be read back as these letters, with no mark left
    /// showing and none taken for one.
    fn reads_back(&self, page: Page, text: &str) -> bool {
        let buffer = page.buffer;
        let first = page.context(buffer.line_of(self.range.start));
        let start = buffer.line_start(first);
        if self.range.end - start + text.len() > CONTEXT {
            return true;
        }
        let before = buffer.slice(start..self.range.start);
        let mut whole = format!("{before}{text}");
        let count = whole.bytes().filter(|b| *b == b'\n').count() + 1;
        page.add_foot(&mut whole);
        let marks = highlight(&whole);
        let changed = Buffer::new(Rope::from(whole));
        let page = Page {
            buffer: &changed,
            marks: &marks,
            fields: false,
        };
        let lines = changed.line_of(before.len())..count;
        let lines: Vec<_> = lines.map(|number| page.shown(number)).collect();
        lines.join("\n") == self.shown()
    }

    /// Writes the lines back, trying other marks if the first can't be read.
    /// Answers with the text, and where the atoms are in the note.
    fn settle(
        mut self,
        page: Page,
        strict: bool,
    ) -> (Range<usize>, String, Self, Vec<Range<usize>>) {
        self.tidy();
        let (text, places) = self.write();
        let start = self.range.start;
        let done = |region: Self, text: String, places: Vec<Range<usize>>| {
            let places = places
                .into_iter()
                .map(|place| start + place.start..start + place.end)
                .collect();
            (region.range.clone(), text, region, places)
        };
        if !strict || self.reads_back(page, &text) {
            return done(self, text, places);
        }
        for (other, trim) in [(true, false), (false, true), (true, true)] {
            let mut region = Self {
                range: self.range.clone(),
                atoms: self.atoms.clone(),
                inks: self.inks.clone(),
            };
            if other {
                for ink in &mut region.inks {
                    if ink.kind == Kind::Emphasis && ink.fresh {
                        ink.open = "_".into();
                        ink.close = "_".into();
                    }
                }
            }
            if trim {
                region.strip(|atom| atom.is_punctuation());
            }
            let (text, places) = region.write();
            if region.reads_back(page, &text) {
                return done(region, text, places);
            }
        }
        done(self, text, places)
    }
}

fn is_mark(c: char) -> bool {
    matches!(
        c,
        '*' | '_' | '`' | '~' | '[' | ']' | '(' | ')' | '<' | '>' | '\\' | '#' | '|' | '!'
    )
}

/// A link in the text, which may go to another note.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteLink {
    /// All of it.
    pub range: Range<usize>,
    pub words: Range<usize>,
    pub address: String,
    pub form: Form,
}

impl Page<'_> {
    /// The pairs with a part of them in `range`, in the order of the text.
    pub(crate) fn pairs_over(&self, range: Range<usize>) -> Vec<usize> {
        let pairs = &self.marks.pairs;
        let after = pairs.partition_point(|pair| pair.open.start < range.end);
        // Styles that go on for very long aren't looked for.
        let far = range.start.saturating_sub(CONTEXT);
        let first = pairs.partition_point(|pair| pair.open.start < far);
        (first..after)
            .filter(|ix| pairs[*ix].close.end > range.start)
            .collect()
    }

    /// The line to start reading from to know what line `number` is.
    fn context(&self, number: usize) -> usize {
        let at = self.buffer.line_range(number).start;
        let mut number = number;
        if let Some(mut item) = self.marks.item_at(at) {
            while let Some(parent) = self.marks.items[item].parent {
                item = parent;
            }
            number = self.buffer.line_of(self.marks.items[item].range.start);
        }
        while number > 0 && !self.buffer.line_text(number - 1).trim().is_empty() {
            number -= 1;
        }
        number
    }

    /// Puts after some lines what they may speak of: where links go, and the
    /// footnotes.
    fn add_foot(&self, text: &mut String) {
        let definitions = self.marks.definitions.iter().cloned();
        for line in definitions {
            if text.len() > CONTEXT {
                break;
            }
            let end = self.buffer.snap(line.end);
            let start = self.buffer.snap(line.start).min(end);
            *text += "\n\n";
            *text += &self.buffer.slice(start..end);
        }
        for note in self.marks.notes.iter().take(1000) {
            *text += &format!("\n\n[^{}]: x", note.name);
        }
    }

    /// The styles a letter typed at `at` would have.
    pub fn kinds_at(&self, at: usize) -> Vec<Kind> {
        self.pairs_over(at.saturating_sub(1)..at + 1)
            .into_iter()
            .map(|ix| &self.marks.pairs[ix])
            .filter(|pair| pair.open.end <= at && at <= pair.close.start)
            .filter(|pair| pair.kind != Kind::Link || at < pair.close.start)
            .map(|pair| pair.kind)
            .collect()
    }

    /// The styles all of the selected words have.
    pub fn kinds_over(&self, range: Range<usize>) -> Vec<Kind> {
        if range.is_empty() {
            return self.kinds_at(range.start);
        }
        let first = self.buffer.line_of(range.start);
        // Enough to say what a long selection is like.
        let last = self.buffer.line_of(range.end).min(first + 50);
        let region = Region::read(*self, first, last, true);
        let mut common: Option<Vec<Kind>> = None;
        for ix in region.within(&range) {
            let atom = &region.atoms[ix];
            if !atom.is_letter() || atom.is_blank() {
                continue;
            }
            let kinds = region.kinds(ix);
            match &mut common {
                Some(common) => common.retain(|kind| kinds.contains(kind)),
                None => common = Some(kinds),
            }
        }
        common.unwrap_or_default()
    }

    /// Where typing goes, for a caret that may be among marks.
    fn place(&self, at: usize) -> usize {
        let view = self.line(self.buffer.line_of(at));
        if view.is_whole() {
            return view.range.end;
        }
        let mut at = at.max(view.lead.end);
        if let Some(cell) = view.cell_at(at) {
            at = at.clamp(view.cells[cell].start, view.cells[cell].room);
        }
        let inside = |range: &Range<usize>| range.start < at && at < range.end;
        view.cuts
            .iter()
            .filter(|cut| cut.role != Role::Bar)
            .find(|cut| inside(&cut.range))
            .map_or(at, |cut| cut.range.start)
    }

    /// Puts `text` over `range` in the formatted view, where marks aren't seen:
    /// none is left without its other half, or beside a space that would make
    /// it show.
    pub fn write(&self, range: Range<usize>, text: &str, style: Option<&[Kind]>) -> Change {
        let buffer = self.buffer;
        let mut range = range;
        if range.is_empty() {
            let view = self.line(buffer.line_of(range.start));
            if view.is_whole() && !text.is_empty() {
                // There are no words here to add to, so they get a line.
                // Right under a table, words would be a row of it.
                let table = self.is_table(buffer.line_of(range.start));
                let ending = buffer.line_ending().as_str().repeat(1 + usize::from(table));
                let mut change =
                    Change::plain(view.range.end..view.range.end, &format!("{ending}{text}"));
                change.landed.start += ending.len();
                return change;
            }
            let at = self.place(range.start);
            range = at..at;
        }
        if let Some(change) = self
            .write_in_table(&range, text, style)
            .or_else(|| self.under_words(&range, text))
            .or_else(|| self.over_fences(&range, text))
        {
            return change;
        }
        let first = buffer.line_of(range.start);
        let last = buffer.line_of(range.end);
        if first == last && style.is_none() && !text.contains('\n') {
            let view = self.line(first);
            let words = buffer.slice(view.body..view.range.end);
            let blank = words.len() - words.trim_start_matches(' ').len();
            let before = range.is_empty() && range.start <= view.body + blank;
            if text == " "
                && before
                && blank >= 3
                && view.kind == LineKind::Words
                && view.depth == 0
            {
                // One more, and the line would turn into code.
                return Change::caret(range.start);
            }
            let touches =
                |hidden: Range<usize>| hidden.start <= range.end && hidden.end >= range.start;
            let clear = range.start >= view.lead.end;
            let mut marks = view.cuts.iter().filter(|cut| cut.role != Role::Sign);
            if clear && !marks.any(|cut| touches(cut.range.clone())) {
                return Change::plain(range, text);
            }
        }
        self.write_styled(range.clone(), text, style)
            .unwrap_or_else(|| Change::plain(range, text))
    }

    /// What a few letters would do to the lines around them, that someone who
    /// doesn't see any marks can't know.
    fn under_words(&self, range: &Range<usize>, text: &str) -> Option<Change> {
        let buffer = self.buffer;
        let number = buffer.line_of(range.start);
        let view = self.line(number);
        let ending = buffer.line_ending().as_str();
        let line = buffer.slice(view.range.clone());
        if let Some(under) = &view.under
            && text.is_empty()
            && range.start <= view.lead.end
            && range.end == view.range.end
            && under.start == view.range.end
            && self
                .under(view.mark_at)
                .is_some_and(|it| it.heading.start == view.mark_at)
        {
            // A heading without words has nothing to be drawn under.
            return Some(Change::plain(range.start..under.end, ""));
        }
        if !range.is_empty() || number == 0 || text.is_empty() || text.contains('\n') {
            return None;
        }
        let quotes = line[..view.body - view.range.start].to_owned();
        let apart = |words: &str| {
            let quote = quotes.trim_end();
            let mut change = Change::plain(
                view.range.clone(),
                &format!("{quote}{ending}{quotes}{words}"),
            );
            change.landed.start = change.landed.end - text.len();
            Some(change)
        };
        let body = &line[view.body - view.range.start..];
        if line.trim().is_empty() && self.is_table(number - 1) && !text.starts_with('|') {
            // It would be the next row of the table.
            return apart(&format!("{body}{text}"));
        }
        // Three of them are a line, and under a line of words they would make it
        // a heading instead. Whoever wants that has the menu.
        let words = format!("{body}{text}");
        if range.start == view.range.end && text == "-" && words.trim() == "---" {
            let start = buffer.line_start(self.context(number));
            if view.range.start - start < CONTEXT {
                let before = buffer.slice(start..view.body);
                let marks = highlight(&format!("{before}{words}"));
                let line = view.range.start - start;
                if marks.unders.iter().any(|under| under.line.start == line) {
                    return apart(&words);
                }
            }
        }
        None
    }

    pub(crate) fn write_styled(
        &self,
        range: Range<usize>,
        text: &str,
        style: Option<&[Kind]>,
    ) -> Option<Change> {
        let buffer = self.buffer;
        let first = buffer.line_of(range.start);
        let last = buffer.line_of(range.end);
        let mut region = Region::read(*self, first, last, false);
        if last <= first + 1 && region.write().0 != buffer.slice(region.range.clone()) {
            return None;
        }
        let gone = region.within(&range);
        let cut = |atom: &Atom| {
            let inside = |at: usize| atom.was.start < at && at < atom.was.end;
            inside(range.start) || inside(range.end)
        };
        if region.atoms.iter().any(cut) {
            return None;
        }
        let wanted = |region: &Region, ix: usize| -> Vec<usize> {
            let mut inks = region.atoms[ix].inks.clone();
            inks.retain(|ink| region.inks[*ink].kind != Kind::Link);
            inks
        };
        let first_gone = gone.clone().find(|ix| region.atoms[*ix].is_letter());
        let lost = first_gone.map(|ix| region.kinds(ix));
        let natural: Vec<usize> = match first_gone {
            Some(ix) => region.atoms[ix].inks.clone(),
            None => {
                let pairs = self.pairs_over(region.range.clone());
                (0..pairs.len())
                    .filter(|ink| {
                        let pair = &self.marks.pairs[pairs[*ink]];
                        let end = match pair.kind {
                            Kind::Link => pair.close.start - 1,
                            _ => pair.close.start,
                        };
                        pair.open.end <= range.start && range.start <= end
                    })
                    .collect()
            }
        };
        region.atoms.drain(gone.clone());
        let at = gone.start;
        let inks = match style {
            None => natural,
            Some(style) => {
                let mut inks: Vec<usize> = natural
                    .into_iter()
                    .filter(|ink| region.inks[*ink].kind == Kind::Link)
                    .collect();
                for kind in style.iter().copied().filter(|kind| *kind != Kind::Link) {
                    // Go on with the words before, over the space between.
                    let words = region.atoms[..at]
                        .iter()
                        .rposition(|atom| !atom.is_letter() || !atom.is_blank());
                    let before = words.and_then(|ix| region.has(ix, kind));
                    if let (Some(ink), Some(words)) = (before, words) {
                        for atom in &mut region.atoms[words + 1..at] {
                            if !atom.inks.contains(&ink) {
                                atom.inks.push(ink);
                            }
                        }
                        inks.push(ink);
                    } else {
                        inks.push(region.ink(Ink::fresh(kind)));
                    }
                }
                inks
            }
        };
        let after = range.end;
        let mut typed = Vec::new();
        for line in text.split_inclusive('\n') {
            let words = line.trim_end_matches(['\n', '\r']);
            typed.extend(words.chars().map(|c| (c.to_string(), Sort::Letter)));
            if words.len() < line.len() {
                typed.push((line[words.len()..].to_owned(), Sort::Break));
            }
        }
        let count = typed.len();
        // A new line starts without the styles of the one it came from.
        let mut broken = false;
        let typed = typed.into_iter().map(|(text, sort)| Atom {
            text,
            was: after..after,
            inks: if sort == Sort::Letter && !broken {
                inks.clone()
            } else {
                broken = true;
                Vec::new()
            },
            sort,
            shown: None,
        });
        region.atoms.splice(at..at, typed);
        let wants: Vec<Kind> = match count {
            0 => Vec::new(),
            _ => wanted(&region, at + count - 1)
                .into_iter()
                .map(|ink| region.inks[ink].kind)
                .collect(),
        };
        // Marks typed by hand are for the parser to make sense of.
        let strict = !text.contains(is_mark) && !text.contains('\n');
        let (range, text, region, places) = region.settle(*self, strict);
        let end = range.start + text.len();
        let place = |ix: usize| places.get(ix).cloned().unwrap_or(end..end);
        let landed = if count > 0 {
            place(at).start..place(at + count - 1).end
        } else {
            // Beside the letter before, or where the line starts.
            let caret = match at.checked_sub(1).map(|ix| (&region.atoms[ix], place(ix))) {
                Some((atom, place)) if atom.is_letter() => place.end,
                Some((_, place)) if place.end == end || at == region.atoms.len() => place.end,
                Some((_, before)) => {
                    // The line's first letter may have a mark in front.
                    before.end
                }
                None => range.start,
            };
            caret..caret
        };
        let has = |ix: usize| region.kinds(ix);
        let style = if count > 0 {
            let last = at + count - 1;
            let carries = region.atoms[last].is_letter() && has(last).len() < wants.len();
            carries.then_some(wants)
        } else {
            // The last of a style went. It is still what is being written in.
            let kinds: Vec<Kind> = lost
                .unwrap_or_default()
                .into_iter()
                .filter(|kind| *kind != Kind::Link)
                .collect();
            let left = at.checked_sub(1).map(has).unwrap_or_default();
            let one_line = first == last;
            (one_line && kinds.iter().any(|kind| !left.contains(kind))).then_some(kinds)
        };
        let change = Change {
            range,
            text,
            selection: Selection::caret(landed.end),
            landed,
            style,
        };
        Some(change.trimmed(buffer))
    }

    /// Text over part of a block of code and part of what is around it. A fence
    /// can't stay without the other.
    fn over_fences(&self, range: &Range<usize>, text: &str) -> Option<Change> {
        let fences = &self.marks.fences;
        let near = fences.partition_point(|fence| match &fence.close {
            Some(close) => close.end <= range.start,
            None => fence.open.end <= range.start,
        });
        let ending = self.buffer.line_ending().as_str();
        let last = fences.partition_point(|fence| fence.open.start < range.end);
        let near = fences.get(near..last)?;
        let first = near.first()?;
        let last = near.last()?;
        let covers = |mark: &Range<usize>| range.start < mark.end && mark.start < range.end;
        let (mut start, mut end) = (range.start, range.end);
        let mut front = String::new();
        let mut back = String::new();
        if let Some(close) = &first.close
            && covers(close)
            && !covers(&first.open)
        {
            // What was before the end of the code is still code.
            let close = self.buffer.slice(close.clone()).into_owned();
            let rest = self.place_after(range.end);
            front = format!("{ending}{close}");
            if rest || !text.is_empty() {
                front += ending;
            }
        }
        let mut change = None;
        if let Some(close) = &last.close
            && covers(&last.open)
            && !covers(close)
        {
            // The rest of the code is let out of it.
            let line = self.buffer.line_of(close.start);
            back = self
                .buffer
                .slice(range.end..self.buffer.line_range(line - 1).end.max(range.end))
                .into_owned();
            end = close.end;
            change = Some(());
        }
        if front.is_empty() && change.is_none() {
            return None;
        }
        // Whole lines were chosen, so the code before keeps its own ending.
        if !front.is_empty() && self.buffer.line_start(self.buffer.line_of(start)) == start {
            start = start.max(first.open.end);
        }
        let mut change = Change::plain(start..end, &format!("{front}{text}{back}"));
        change.landed = start + front.len()..start + front.len() + text.len();
        change.selection = Selection::caret(change.landed.end);
        Some(change)
    }

    fn place_after(&self, at: usize) -> bool {
        at < self.buffer.line_range(self.buffer.line_of(at)).end
    }

    /// Part of a note as Markdown that stands by itself: a style that starts or
    /// ends outside it has both its marks.
    pub fn markdown(&self, range: Range<usize>) -> String {
        let first = self.buffer.line_of(range.start);
        let last = self.buffer.line_of(range.end);
        let mut region = Region::read(*self, first, last, true);
        let chosen = region.within(&range);
        region.atoms = region.atoms.drain(chosen).collect();
        region.tidy();
        region.write().0
    }

    // Styles.

    /// Gives the selected words a style, or takes it off if all of them have
    /// it. None if there are no words.
    pub fn toggle(&self, selection: Selection, kind: Kind) -> Option<Change> {
        self.restyle(selection, Ink::fresh(kind), None)
    }

    /// Makes the selected words a link, or changes where one goes. An empty
    /// address leaves only the words.
    pub fn link(&self, selection: Selection, address: &str) -> Option<Change> {
        let address = address.trim();
        let target = target(address);
        let ink = Ink {
            kind: Kind::Link,
            open: "[".into(),
            close: format!("]({target})"),
            fresh: true,
        };
        if let Some((range, _)) = self.link_at(selection) {
            let whole = Selection {
                anchor: range.start,
                head: range.end,
            };
            let mut change = self.restyle(whole, ink, Some(!address.is_empty()))?;
            if selection.is_empty() {
                change.selection = Selection::caret(change.selection.range().end);
            }
            return Some(change);
        }
        if address.is_empty() {
            return None;
        }
        if let Some(change) = self.restyle(selection, ink, Some(true)) {
            return Some(change);
        }
        let at = self.place(selection.head);
        let words = address.replace(['[', ']'], "");
        Some(Change::plain(at..at, &format!("[{words}]({target})")))
    }

    /// The words of the link at the caret or over the selection, and where it
    /// goes.
    pub fn link_at(&self, selection: Selection) -> Option<(Range<usize>, &str)> {
        let range = selection.range();
        self.pairs_over(range.start.saturating_sub(1)..range.end + 1)
            .into_iter()
            .map(|ix| &self.marks.pairs[ix])
            .find(|pair| {
                pair.kind == Kind::Link
                    && pair.open.start <= range.start
                    && range.end <= pair.close.end
            })
            .map(|pair| (pair.open.end..pair.close.start, pair.address.as_str()))
            .or_else(|| {
                // One without marks around it.
                let addresses = &self.marks.addresses;
                let ix = addresses.partition_point(|it| it.range.end < range.end);
                let address = addresses.get(ix)?;
                (address.range.start <= range.start && range.end <= address.range.end)
                    .then(|| (address.range.clone(), address.to.as_str()))
            })
    }

    /// The links with marks around them in a part of the text.
    pub fn links_over(&self, range: Range<usize>) -> Vec<NoteLink> {
        let pairs = self.pairs_over(range).into_iter();
        let link = |ix: usize| {
            let pair = &self.marks.pairs[ix];
            let brackets = pair.open.len() > 1
                && self.buffer.slice(pair.open.start..pair.open.start + 2) == "[[";
            (pair.kind == Kind::Link).then(|| NoteLink {
                range: pair.open.start..pair.close.end,
                words: pair.open.end..pair.close.start,
                address: pair.address.clone(),
                form: if brackets {
                    Form::Brackets
                } else {
                    Form::Markdown
                },
            })
        };
        pairs.filter_map(link).collect()
    }

    fn restyle(&self, selection: Selection, ink: Ink, on: Option<bool>) -> Option<Change> {
        let kind = ink.kind;
        let mut range = selection.range();
        if range.is_empty() {
            range = self.word_around(self.place(range.start))?;
        }
        let first = self.buffer.line_of(range.start);
        let last = self.buffer.line_of(range.end);
        let mut region = Region::read(*self, first, last, true);
        if region.write().0 != self.buffer.slice(region.range.clone()) {
            return None;
        }
        let mut chosen = region.within(&range);
        // Part of a word in code can only be styled along with the rest.
        if !matches!(kind, Kind::Code | Kind::Link) {
            let code = |ix: usize| region.has(ix, Kind::Code);
            while chosen.start > 0
                && chosen.start < region.atoms.len()
                && code(chosen.start).is_some()
                && code(chosen.start) == code(chosen.start - 1)
            {
                chosen.start -= 1;
            }
            while chosen.end > 0
                && chosen.end < region.atoms.len()
                && code(chosen.end).is_some()
                && code(chosen.end) == code(chosen.end - 1)
            {
                chosen.end += 1;
            }
        }
        let is_word = |atom: &Atom| atom.is_letter() && !atom.is_blank();
        let words: Vec<usize> = chosen
            .clone()
            .filter(|ix| is_word(&region.atoms[*ix]))
            .collect();
        let (from, to) = (*words.first()?, *words.last()?);
        let on = on.unwrap_or_else(|| words.iter().any(|ix| region.has(*ix, kind).is_none()));
        for ix in from..=to {
            let inks = region.inks.clone();
            region.atoms[ix].inks.retain(|ink| inks[*ink].kind != kind);
        }
        if on {
            let mut ink = ink;
            if kind == Kind::Code {
                ink = code_around(&region.atoms[from..=to], ink);
            }
            // Each line has its own, since no style goes from one item of a
            // list to the next.
            let mut current = None;
            for ix in from..=to {
                if !region.atoms[ix].is_letter() {
                    current = None;
                    continue;
                }
                let id = *current.get_or_insert_with(|| {
                    region.inks.push(ink.clone());
                    region.inks.len() - 1
                });
                region.atoms[ix].inks.push(id);
                if kind == Kind::Code && region.atoms[ix].sort == Sort::Escaped {
                    region.atoms[ix].text.remove(0);
                    region.atoms[ix].sort = Sort::Letter;
                }
            }
        }
        let plain = kind == Kind::Code && !on;
        let escape = plain && {
            let mut copy = Region {
                range: region.range.clone(),
                atoms: region.atoms.clone(),
                inks: region.inks.clone(),
            };
            copy.tidy();
            !copy.reads_back(*self, &copy.write().0)
        };
        if escape {
            for atom in &mut region.atoms[from..=to] {
                if atom.sort == Sort::Letter && atom.text.contains(is_mark) {
                    atom.text.insert(0, '\\');
                    atom.sort = Sort::Escaped;
                }
            }
        }
        let (range, text, _, places) = region.settle(*self, true);
        let chosen = places[from].start..places[to].end;
        let selection = if selection.is_empty() {
            // The caret stays by the letter it was at.
            let letter = self.place(selection.head) - self.letter_start(from, first, last)?;
            Selection::caret((chosen.start + letter).min(chosen.end))
        } else if selection.is_reversed() {
            Selection {
                anchor: chosen.end,
                head: chosen.start,
            }
        } else {
            Selection {
                anchor: chosen.start,
                head: chosen.end,
            }
        };
        let change = Change {
            range,
            text,
            selection,
            landed: chosen,
            style: None,
        };
        Some(change.trimmed(self.buffer))
    }

    fn letter_start(&self, atom: usize, first: usize, last: usize) -> Option<usize> {
        let region = Region::read(*self, first, last, true);
        region.atoms.get(atom).map(|atom| atom.was.start)
    }

    /// The word with `at` inside it, and not only beside it.
    fn word_around(&self, at: usize) -> Option<Range<usize>> {
        let word = self.buffer.word_at(at);
        let text = self.buffer.slice(word.clone());
        let is_word = text.chars().any(char::is_alphanumeric);
        (is_word && word.start < at && at < word.end).then_some(word)
    }

    // Lines.

    fn lines(&self, selection: Selection) -> std::ops::RangeInclusive<usize> {
        let range = selection.range();
        let first = self.buffer.line_of(range.start);
        let last = self.buffer.line_of(range.end);
        // A selection up to the start of a line has nothing of that line.
        if last > first && self.buffer.line_start(last) == range.end {
            first..=last - 1
        } else {
            first..=last
        }
    }

    /// What the line at `at` is.
    pub fn block_at(&self, at: usize) -> Block {
        let view = self.line(self.buffer.line_of(at));
        match (view.kind, view.mark) {
            (LineKind::Code | LineKind::Opening(_) | LineKind::Closing, _) => Block::Code,
            (_, Mark::Heading(level)) => Block::Heading(level),
            (_, Mark::Bullet) => Block::Bullets,
            (_, Mark::Number(_)) => Block::Numbers,
            (_, Mark::Task(_)) => Block::Tasks,
            (_, Mark::None | Mark::Note(_)) => match view.boxed {
                Some(kind) => Block::Box(kind),
                None if view.quote > 0 => Block::Quote,
                None => Block::Text,
            },
        }
    }

    /// Makes the selected lines into something, or into text again if that is
    /// what they are.
    pub fn set_block(&self, selection: Selection, block: Block) -> Change {
        let mut change = self.turn_into(selection, block);
        let line = self.buffer.line_of(selection.head);
        // It would stand against the table, and some would be a row of it.
        if self.buffer.line_range(line).is_empty()
            && line
                .checked_sub(1)
                .is_some_and(|above| self.is_table(above))
            && !change.text.is_empty()
        {
            let ending = self.buffer.line_ending().as_str();
            change.text.insert_str(0, ending);
            change.selection.anchor += ending.len();
            change.selection.head += ending.len();
            change.landed.start += ending.len();
            change.landed.end += ending.len();
        }
        change
    }

    fn turn_into(&self, selection: Selection, block: Block) -> Change {
        match (block, self.block_at(selection.head)) {
            // Text is what is left when they are taken off.
            (Block::Text, Block::Quote | Block::Box(_)) => return self.quote(selection, None),
            (Block::Box(kind), _) => return self.boxed(selection, kind),
            (Block::Text, Block::Code) => return self.code(selection),
            _ => {}
        }
        match block {
            Block::Quote => self.quote(selection, None),
            Block::Code => self.code(selection),
            _ => self.mark_lines(selection, block),
        }
    }

    fn mark_lines(&self, selection: Selection, block: Block) -> Change {
        let buffer = self.buffer;
        let lines = self.lines(selection);
        let one = lines.start() == lines.end();
        let views: Vec<(usize, LineView)> = lines
            .clone()
            .map(|number| (number, self.line(number)))
            .filter(|(number, view)| {
                view.kind == LineKind::Words
                    && !matches!(view.mark, Mark::Note(_))
                    && (one || !buffer.line_text(*number).trim().is_empty())
            })
            .collect();
        let is = |view: &LineView| match block {
            Block::Heading(level) => view.mark == Mark::Heading(level),
            Block::Bullets => view.mark == Mark::Bullet,
            Block::Numbers => matches!(view.mark, Mark::Number(_)),
            Block::Tasks => matches!(view.mark, Mark::Task(_)),
            _ => false,
        };
        let block = if views.iter().all(|(_, view)| is(view)) {
            Block::Text
        } else {
            block
        };
        let listed = matches!(block, Block::Bullets | Block::Numbers | Block::Tasks);
        let mut edits = Edits::new(self);
        let mut deeper: Vec<(usize, usize)> = Vec::new();
        // The line under a heading that is becoming something else.
        let mut under: Option<Range<usize>> = None;
        let mut counts: Vec<(usize, u64)> = Vec::new();
        for (number, view) in &views {
            if let Some(line) = under.take_if(|line| line.start < view.range.start) {
                edits.push(line, String::new());
            }
            under.clone_from(&view.under);
            let text = buffer.slice(view.range.clone());
            let quotes = &text[..view.body - view.range.start];
            let width = view.lead.end.saturating_sub(view.mark_at);
            let indent = view.mark_at - view.body;
            let new = match block {
                Block::Heading(level) => format!("{} ", "#".repeat(level.into())),
                Block::Bullets => format!("{} ", self.bullet_before(*number)),
                Block::Tasks => format!("{} [ ] ", self.bullet_before(*number)),
                Block::Numbers => {
                    counts.retain(|(at, _)| *at <= indent);
                    let count = match counts.last() {
                        Some((at, count)) if *at == indent => count + 1,
                        _ => self.number_before(*number, view),
                    };
                    counts.retain(|(at, _)| *at < indent);
                    counts.push((indent, count));
                    format!("{count}. ")
                }
                _ => String::new(),
            };
            let from = if listed && view.lead.end > view.body {
                view.mark_at
            } else {
                view.body
            };
            let before = number.checked_sub(1).map(|number| self.line(number));
            let runs_on = before.is_some_and(|before| {
                let text = buffer.slice(before.range.clone());
                before.depth > 0 && !text.trim().is_empty() && before.quote == view.quote
            });
            if block == Block::Text && runs_on && number == lines.start() && view.depth > 0 {
                // Under an item, a line of words is part of it.
                let ending = buffer.line_ending().as_str();
                edits.push(view.range.start..view.range.start, {
                    format!("{}{ending}", quotes.trim_end())
                });
            }
            let extra: usize = deeper
                .iter()
                .filter(|(end, _)| view.range.start < *end)
                .map(|(_, by)| by)
                .sum();
            if listed && extra > 0 {
                edits.push(view.body..view.body, " ".repeat(extra));
            }
            // What is in the item has to stay in it when its mark gets wider.
            let mark = match block {
                Block::Tasks => 2,
                _ => new.len(),
            };
            let was = match view.mark {
                Mark::Task(_) => marker(&text[view.mark_at - view.range.start..])
                    .map_or(width, |(_, len)| len + 1),
                _ => width,
            };
            if listed
                && view.mark.is_list()
                && mark > was
                && let Some(item) = self.marks.item_at(view.mark_at)
            {
                let end = self.marks.items[item].range.end;
                deeper.push((end, mark - was));
            }
            edits.push(from..view.lead.end, new);
        }
        if let Some(line) = under {
            edits.push(line, String::new());
        }
        // And what wasn't chosen, but is in one that was.
        if let Some((last, _)) = views.last()
            && let Some(end) = deeper.iter().map(|(end, _)| *end).max()
        {
            let mut number = last + 1;
            while number < buffer.line_count() && buffer.line_start(number) < end {
                let view = self.line(number);
                let extra: usize = deeper
                    .iter()
                    .filter(|(end, _)| view.range.start < *end)
                    .map(|(_, by)| by)
                    .sum();
                if !buffer.line_text(number).trim().is_empty() {
                    edits.push(view.body..view.body, " ".repeat(extra));
                }
                number += 1;
            }
        }
        if listed && let Some((last, view)) = views.last() {
            self.part_from_next(*last, view, &mut edits);
        }
        edits.done(selection)
    }

    /// Without an empty line between, the words after an item or a quote would
    /// become part of it.
    fn part_from_next(&self, last: usize, view: &LineView, edits: &mut Edits) {
        if last + 1 >= self.buffer.line_count() || view.depth > 0 {
            return;
        }
        let next = self.line(last + 1);
        let words = next.kind == LineKind::Words
            && next.mark == Mark::None
            && next.depth == 0
            && next.quote == view.quote
            && !self.buffer.line_text(last + 1).trim().is_empty();
        if words {
            let text = self.buffer.slice(view.range.clone());
            let quotes = text[..view.body - view.range.start].trim_end();
            let ending = self.buffer.line_ending().as_str();
            edits.push_after(view.range.end, format!("{ending}{quotes}"));
        }
    }

    /// The mark the list above uses.
    fn bullet_before(&self, number: usize) -> char {
        let text = |view: &LineView| self.buffer.slice(view.mark_at..view.range.end).into_owned();
        number
            .checked_sub(1)
            .map(|number| self.line(number))
            .filter(|view| matches!(view.mark, Mark::Bullet | Mark::Task(_)))
            .and_then(|view| text(&view).chars().next())
            .filter(|mark| matches!(mark, '-' | '*' | '+'))
            .unwrap_or('-')
    }

    fn number_before(&self, number: usize, view: &LineView) -> u64 {
        let mut number = number;
        while number > 0 {
            number -= 1;
            let before = self.line(number);
            let indent = before.mark_at - before.body;
            let at = view.mark_at - view.body;
            if before.depth == 0 || before.quote != view.quote || indent < at {
                break;
            }
            if indent == at {
                return match before.mark {
                    Mark::Number(count) => count + 1,
                    _ => 1,
                };
            }
        }
        1
    }

    /// Makes the lines a box, or one of another kind, or takes the box away if
    /// that is what they are in.
    fn boxed(&self, selection: Selection, kind: BoxKind) -> Change {
        let buffer = self.buffer;
        let number = buffer.line_of(selection.head);
        let view = self.line(number);
        if view.boxed == Some(kind) {
            return self.quote(selection, None);
        }
        let mut edits = Edits::new(self);
        let name = kind.name().to_uppercase();
        if view.boxed.is_some() {
            let boxes = &self.marks.boxes;
            let at = boxes.partition_point(|it| it.line.start <= view.range.start);
            let line = boxes[at.saturating_sub(1)].line.clone();
            let title = buffer.slice(line.clone());
            if let (Some(from), Some(to)) = (title.find("[!"), title.find(']')) {
                edits.push(line.start + from + 2..line.start + to, name);
            }
            return edits.done(selection);
        }
        if view.quote == 0 {
            return self.quote(selection, Some(kind));
        }
        let mut first = number;
        while first > 0 && self.line(first - 1).quote > 0 {
            first -= 1;
        }
        let start = buffer.line_start(first);
        let ending = buffer.line_ending().as_str();
        edits.push(start..start, format!("> [!{name}]{ending}"));
        edits.done(selection)
    }

    fn quote(&self, selection: Selection, title: Option<BoxKind>) -> Change {
        let buffer = self.buffer;
        let lines = self.together(self.lines(selection));
        let views: Vec<_> = lines.map(|number| (number, self.line(number))).collect();
        let mut edits = Edits::new(self);
        let off = views.iter().all(|(_, view)| view.quote > 0);
        let ending = buffer.line_ending().as_str();
        for (ix, (number, view)) in views.iter().enumerate() {
            let text = buffer.slice(view.range.clone());
            let start = view.range.start;
            if off && matches!(view.kind, LineKind::Title(_)) {
                edits.push(buffer.full_line(*number), String::new());
                continue;
            }
            if !off {
                let mark = if text.is_empty() && views.len() > 1 {
                    ">"
                } else {
                    "> "
                };
                let title = title.filter(|_| ix == 0).map(|kind| {
                    let name = kind.name().to_uppercase();
                    format!("> [!{name}]{ending}")
                });
                edits.push(start..start, title.unwrap_or_default() + mark);
                continue;
            }
            if ix == 0
                && let Some(before) = number.checked_sub(1).map(|number| self.line(number))
                && before.quote >= view.quote
                && !buffer
                    .slice(before.lead.end..before.range.end)
                    .trim()
                    .is_empty()
            {
                edits.push(start..start, ending.into());
            }
            let blank = text.len() - text.trim_start_matches([' ', '\t']).len();
            if text[blank..].starts_with('>') {
                let space = usize::from(text[blank + 1..].starts_with(' '));
                edits.push(start..start + blank + 1 + space, String::new());
            }
        }
        if !off && let Some((last, view)) = views.last() {
            self.part_from_next(*last, view, &mut edits);
        }
        edits.done(selection)
    }

    /// Some lines, and those that would be nothing without them: the line under
    /// a heading, the rest of a table or of a box.
    pub(crate) fn together(
        &self,
        lines: std::ops::RangeInclusive<usize>,
    ) -> std::ops::RangeInclusive<usize> {
        let (mut first, mut last) = (*lines.start(), *lines.end());
        let mut around = |range: &Range<usize>| {
            let (start, end) = (self.buffer.snap(range.start), self.buffer.snap(range.end));
            let (from, to) = (self.buffer.line_of(start), self.buffer.line_of(end));
            if from <= last && first <= to {
                first = first.min(from);
                last = last.max(to);
            }
        };
        for heading in &self.marks.unders {
            around(&(heading.heading.start..heading.line.end));
        }
        for table in &self.marks.tables {
            around(&table.range);
        }
        for quote in &self.marks.boxes {
            around(&(quote.line.start..quote.range.end));
        }
        first..=last
    }

    fn code(&self, selection: Selection) -> Change {
        let buffer = self.buffer;
        let lines = self.together(self.lines(selection));
        let mut edits = Edits::new(self);
        let inside = self.marks.fences.iter().find(|fence| {
            let end = fence.close.as_ref().unwrap_or(&fence.open);
            fence.open.start <= selection.head && selection.head <= end.end
        });
        if let Some(fence) = inside {
            let open = buffer.line_of(fence.open.start);
            edits.push(buffer.full_line(open), String::new());
            if let Some(close) = &fence.close {
                let line = buffer.line_of(close.start);
                let before = buffer
                    .line_range(line - 1)
                    .end
                    .max(buffer.line_start(open + 1));
                edits.push(before..buffer.line_range(line).end, String::new());
            }
            return edits.done(selection);
        }
        let first = self.line(*lines.start());
        let last = buffer.line_range(*lines.end());
        let text = buffer.slice(first.range.start..last.end);
        let longest = text.split(|c| c != '`').map(str::len).max().unwrap_or(0);
        let fence = "`".repeat(longest.max(2) + 1);
        let quotes = &text[..first.body - first.range.start];
        let ending = buffer.line_ending().as_str();
        let start = first.range.start;
        edits.push(start..start, format!("{quotes}{fence}{ending}"));
        edits.push_after(last.end, format!("{ending}{quotes}{fence}"));
        let mut change = edits.done(selection);
        if selection.is_empty() && first.range.end == start {
            // Between the fences, where the empty line was.
            change.selection = Selection::caret(start + quotes.len() + fence.len() + ending.len());
        }
        change
    }

    /// Return. A list goes on, and an item with nothing in it ends it.
    pub fn new_line(&self, selection: Selection) -> Change {
        let buffer = self.buffer;
        let ending = buffer.line_ending().as_str();
        let range = selection.range();
        let write = |range: Range<usize>, text: &str| {
            let mut change = self.write(range, text, None);
            change.style = None;
            change
        };
        if !range.is_empty() {
            return write(range, ending);
        }
        let at = self.place(range.start);
        let number = buffer.line_of(at);
        let view = self.line(number);
        let text = buffer.slice(view.range.clone());
        let start = view.range.start;
        if let Some(change) = self.new_line_in_table(at) {
            return change;
        }
        if view.is_whole() {
            return Change::plain(at..at, ending);
        }
        if let Some(under) = &view.under
            && at > view.lead.end
            && under.start == view.range.end
        {
            // The line under a heading stays with the words before the caret.
            let split = self.pairs_over(at..at + 1).into_iter().any(|ix| {
                let pair = &self.marks.pairs[ix];
                pair.open.start < at && at < pair.close.end
            });
            let at = if split { view.range.end } else { at };
            let rest = &text[at - start..];
            let line = buffer.slice(under.clone());
            let quotes = &text[..view.body - start];
            let mut change = Change::plain(at..under.end, &format!("{line}{ending}{quotes}{rest}"));
            change.landed.end -= rest.len();
            change.selection = Selection::caret(change.landed.end);
            return change;
        }
        if view.kind == LineKind::Code {
            let words = &text[view.body - start..];
            let next = (number + 1 < buffer.line_count()).then(|| self.line(number + 1).kind);
            if words.is_empty() && next == Some(LineKind::Closing) {
                return self.leave_code(number, ending);
            }
            let blank = words.len() - words.trim_start_matches([' ', '\t']).len();
            let same = &text[..(view.body - start + blank).min(at - start)];
            return Change::plain(at..at, &format!("{ending}{same}"));
        }
        let goes_on = view.mark.is_list() || view.quote > 0 && view.body > start;
        if !goes_on || at < view.lead.end {
            return write(at..at, ending);
        }
        if text[view.lead.end - start..].trim().is_empty() {
            return self.end_list(number, &view, ending);
        }
        let quotes = &text[..view.body - start];
        let mut next = format!("{ending}{}", &text[..view.mark_at - start]);
        if view.mark.is_list() {
            let words = &text[view.mark_at - start..];
            let (digits, len) = marker(words).unwrap_or((None, 1));
            let gap = words[len..].len() - words[len..].trim_start_matches([' ', '\t']).len();
            let gap = &words[len..len + gap];
            let gap = if gap.is_empty() { " " } else { gap };
            match digits {
                Some(count) => {
                    // Some people write 1. before every one.
                    let same = number > 0 && {
                        let before = self.line(number - 1);
                        let before = buffer.slice(before.mark_at..before.range.end);
                        marker(&before).is_some_and(|(before, _)| before == digits)
                    };
                    let count = if same { count } else { count + 1 };
                    next += &format!("{count}{}{gap}", &words[len - 1..len]);
                }
                None => next += &format!("{}{gap}", &words[..len]),
            }
            if let Mark::Task(_) = view.mark {
                next += "[ ] ";
            }
        } else {
            next = format!("{ending}{quotes}");
        }
        // The space before the caret would be left at the end of the line, and
        // the one after it at the start of the next.
        write(at..at, &next)
    }

    fn end_list(&self, number: usize, view: &LineView, ending: &str) -> Change {
        let buffer = self.buffer;
        if view.mark.is_list() && view.depth > 1 {
            let at = Selection::caret(view.lead.end);
            if let Some(change) = self.indent(at, true) {
                return change;
            }
        }
        let start = view.range.start;
        let text = buffer.slice(view.range.clone());
        // An item in a quote ends before the quote does.
        let keep = if view.mark.is_list() {
            text[..view.body - start].to_owned()
        } else {
            let quotes = text[..view.body - start].trim_end();
            quotes[..quotes.len().saturating_sub(1)].to_owned()
        };
        let runs_on = number > 0 && {
            let before = buffer.line_range(number - 1);
            !buffer
                .slice(before)
                .trim_matches(['>', ' ', '\t'])
                .is_empty()
        };
        let new = if runs_on {
            format!("{}{ending}{keep}", keep.trim_end())
        } else {
            keep
        };
        Change::plain(view.range.clone(), &new)
    }

    /// From an empty last line of code to a new line under it.
    fn leave_code(&self, number: usize, ending: &str) -> Change {
        let buffer = self.buffer;
        let opens = matches!(self.line(number - 1).kind, LineKind::Opening(_));
        let close = buffer.line_range(number + 1);
        let start = if opens {
            buffer.line_start(number + 1)
        } else {
            buffer.line_range(number - 1).end
        };
        let fence = buffer.slice(close.clone()).into_owned();
        let quotes = fence.trim_end_matches(['`', '~', ' ']).trim_end();
        let gap = if opens { "" } else { ending };
        Change::plain(start..close.end, &format!("{gap}{fence}{ending}{quotes}"))
    }

    /// Moves items of a list one step in, or out. None if there is nowhere to
    /// go, or no list.
    ///
    /// In a table it goes to the next cell, or the one before.
    pub fn indent(&self, selection: Selection, out: bool) -> Option<Change> {
        if let Some(change) = self.next_cell(selection.head, out) {
            return Some(change);
        }
        let buffer = self.buffer;
        let lines = self.lines(selection);
        let items = &self.marks.items;
        let at = |number: usize| {
            let view = self.line(number);
            view.mark.is_list().then_some(view)
        };
        let (first, view) = lines
            .clone()
            .find_map(|number| at(number).map(|view| (number, view)))?;
        let column = |view: &LineView| view.mark_at - view.body;
        // The item it goes under, or comes out from under.
        let mut above = first;
        let above = loop {
            above = above.checked_sub(1)?;
            let before = self.line(above);
            if before.depth == 0 && !buffer.line_text(above).trim().is_empty()
                || before.quote != view.quote
            {
                return None;
            }
            if !before.mark.is_list() {
                continue;
            }
            if out && column(&before) < column(&view) {
                break before;
            }
            if !out && column(&before) <= column(&view) {
                if column(&before) < column(&view) {
                    // The first under its parent has nothing to go under.
                    return None;
                }
                break before;
            }
        };
        let text = buffer.slice(above.mark_at..above.range.end);
        let (_, len) = marker(&text)?;
        let to = if out {
            column(&above)
        } else {
            column(&above) + len + 1
        };
        let by = to as isize - column(&view) as isize;
        if by == 0 {
            return None;
        }
        let mut edits = Edits::new(self);
        // All that is in the items goes with them.
        let mut last = *lines.end();
        for number in lines.clone() {
            if let Some(view) = at(number)
                && let Some(item) = self.marks.item_at(view.mark_at)
                && items[item].range.start == view.mark_at
            {
                let mut end = buffer.line_of(buffer.snap(items[item].range.end.saturating_sub(1)));
                while end > number && buffer.line_text(end).trim().is_empty() {
                    end -= 1;
                }
                last = last.max(end);
            }
        }
        for number in first..=last {
            let line = self.line(number);
            let text = buffer.slice(line.range.clone());
            if text[line.body - line.range.start..].trim().is_empty() {
                continue;
            }
            if by > 0 {
                edits.push(line.body..line.body, " ".repeat(by as usize));
            } else {
                let words = &text[line.body - line.range.start..];
                let blank = words.len() - words.trim_start_matches(' ').len();
                let less = blank.min(by.unsigned_abs());
                edits.push(line.body..line.body + less, String::new());
            }
            // Its number is one of another list now.
            if number == first
                && let Mark::Number(count) = line.mark
            {
                let moved = LineView {
                    mark_at: line.body + to,
                    ..line.clone()
                };
                let new = self.number_before(number, &moved);
                if new != count {
                    let digits = text[line.mark_at - line.range.start..]
                        .bytes()
                        .take_while(u8::is_ascii_digit)
                        .count();
                    edits.push(line.mark_at..line.mark_at + digits, new.to_string());
                }
            }
        }
        Some(edits.done(selection))
    }

    /// Marks a task as done, or not.
    pub fn tick(&self, number: usize, selection: Selection) -> Option<Change> {
        let view = self.line(number);
        let Mark::Task(done) = view.mark else {
            return None;
        };
        let lead = self.buffer.slice(view.mark_at..view.lead.end);
        let at = view.mark_at + lead.find('[')? + 1;
        let mut edits = Edits::new(self);
        edits.push(at..at + 1, if done { " " } else { "x" }.to_owned());
        let mut change = edits.done(selection);
        change.selection = selection;
        Some(change)
    }

    /// Backspace, where it does more than take the letter before: at the start
    /// of a line that is something, the line becomes words again.
    pub fn backspace(&self, at: usize) -> Option<Change> {
        let buffer = self.buffer;
        let number = buffer.line_of(at);
        let view = self.line(number);
        let caret = Selection::caret(at);
        if view.is_thing() {
            return Some(Change::plain(view.range.clone(), ""));
        }
        if let Some(change) = self.backspace_by_table(at) {
            return Some(change);
        }
        if view.is_whole() {
            return Some(Change::caret(self.previous(at)));
        }
        if at > view.lead.end {
            return None;
        }
        let before = number.checked_sub(1).map(|number| self.line(number));
        let kind = before.as_ref().map(|before| &before.kind);
        if view.kind == LineKind::Code {
            return matches!(kind, Some(LineKind::Opening(_))).then(|| self.code(caret));
        }
        if view.mark.is_list() {
            let out = (view.depth > 1).then(|| self.indent(caret, true)).flatten();
            return Some(out.unwrap_or_else(|| self.set_block(caret, self.block_at(at))));
        }
        if let Mark::Note(_) = view.mark {
            // The number in the text is still there. Without words, it goes.
            let empty = view.lead.end == view.range.end;
            return Some(if empty {
                Change::plain(view.range.clone(), "")
            } else {
                Change::caret(self.previous(at))
            });
        }
        if let Some(under) = &view.under
            && matches!(view.mark, Mark::Heading(_))
        {
            let mut change = Change::plain(under.clone(), "");
            change.selection = caret;
            return Some(change);
        }
        if view.mark != Mark::None {
            return Some(Change::plain(view.mark_at..view.lead.end, ""));
        }
        if view.body > view.range.start {
            return Some(self.quote(caret, None));
        }
        let before = before?;
        match before.kind {
            LineKind::Rule | LineKind::Picture(_) => {
                let mut change = Change::plain(before.range.start..view.range.start, "");
                change.selection = Selection::caret(before.range.start);
                Some(change)
            }
            LineKind::Closing | LineKind::Under if view.range.is_empty() => {
                let mut change = Change::plain(before.range.end..view.range.end, "");
                change.selection = Selection::caret(self.previous(at));
                Some(change)
            }
            LineKind::Closing | LineKind::Under => Some(Change::caret(self.previous(at))),
            _ => None,
        }
    }

    /// Delete, where the next line isn't one to join.
    pub fn delete(&self, at: usize) -> Option<Change> {
        let buffer = self.buffer;
        let number = buffer.line_of(at);
        let view = self.line(number);
        if view.is_thing() {
            return Some(Change::plain(buffer.full_line(number), ""));
        }
        if let Some(change) = self.delete_by_table(at) {
            return Some(change);
        }
        if self.settle(at) != self.settle(view.range.end) || number + 1 >= buffer.line_count() {
            return None;
        }
        let next = self.line(number + 1);
        match next.kind {
            LineKind::Rule | LineKind::Picture(_) => {
                let mut change = Change::plain(view.range.end..next.range.end, "");
                change.selection = Selection::caret(at);
                Some(change)
            }
            _ if next.is_passed() => Some(Change::caret(at)),
            _ => None,
        }
    }
}

/// Several replacements, made as one.
pub(crate) struct Edits<'a> {
    page: &'a Page<'a>,
    edits: Vec<(Range<usize>, String)>,
    /// The one that goes after the caret.
    after: Option<usize>,
}

impl<'a> Edits<'a> {
    pub(crate) fn new(page: &'a Page<'a>) -> Self {
        Self {
            page,
            edits: Vec::new(),
            after: None,
        }
    }

    /// In the order of the text.
    pub(crate) fn push(&mut self, range: Range<usize>, text: String) {
        if !range.is_empty() || !text.is_empty() {
            self.edits.push((range, text));
        }
    }

    /// Puts text after the caret, if that is where the caret is.
    fn push_after(&mut self, at: usize, text: String) {
        self.after = Some(self.edits.len());
        self.edits.push((at..at, text));
    }

    pub(crate) fn done(self, selection: Selection) -> Change {
        let map = |at: usize| {
            let mut moved = at as isize;
            for (ix, (range, text)) in self.edits.iter().enumerate() {
                if range.start > at || range.start == at && self.after == Some(ix) {
                    break;
                }
                if at >= range.end {
                    moved += text.len() as isize - range.len() as isize;
                } else {
                    moved += (range.start + text.len()) as isize - at as isize;
                }
            }
            moved as usize
        };
        let selection_after = Selection {
            anchor: map(selection.anchor),
            head: map(selection.head),
        };
        let (Some((first, _)), Some((last, _))) = (self.edits.first(), self.edits.last()) else {
            let mut change = Change::caret(selection.head);
            change.selection = selection;
            return change;
        };
        let whole = first.start..last.end;
        let mut text = String::new();
        let mut at = whole.start;
        for (range, new) in &self.edits {
            text += &self.page.buffer.slice(at..range.start);
            text += new;
            at = range.end;
        }
        let mut change = Change::plain(whole, &text);
        change.selection = selection_after;
        change.trimmed(self.page.buffer)
    }
}

/// Marks for code that has marks in it.
fn code_around(atoms: &[Atom], mut ink: Ink) -> Ink {
    let text: String = atoms.iter().map(|atom| atom.text.as_str()).collect();
    let longest = text.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    if longest > 0 {
        let ticks = "`".repeat(longest + 1);
        ink.open = format!("{ticks} ");
        ink.close = format!(" {ticks}");
    }
    ink
}

/// An address as it can stand in a link.
pub(crate) fn target(address: &str) -> String {
    let address: String = address.chars().filter(|c| !c.is_control()).collect();
    if address.contains([' ', '(', ')', '<', '>']) {
        let address = address.replace('<', "%3C").replace('>', "%3E");
        format!("<{address}>")
    } else {
        // Or a table would be cut in two there.
        address.replace('|', "%7C")
    }
}

/// Whether a text is an address and nothing else, as copied from a browser.
pub fn is_address(text: &str) -> bool {
    let text = text.trim();
    let after = ["https://", "http://", "mailto:"]
        .iter()
        .find_map(|start| text.strip_prefix(start));
    after.is_some_and(|rest| !rest.is_empty()) && !text.contains(char::is_whitespace)
}

#[cfg(test)]
#[path = "format_tests.rs"]
pub(crate) mod tests;
