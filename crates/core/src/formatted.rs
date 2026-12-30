//! The note without its Markdown marks: what to leave out of each line, and
//! where the caret may stand in what is left.
//!
//! Nothing here changes the text. A mark is left out only if the parser says it
//! is one. Blocks of HTML and anything half typed stay as written.
//!
//! Beside a mark that isn't shown, one place on the page is two in the file.
//! The caret takes the one before, so that writing goes on as the letter to the
//! left of it is written. At the start of a line it stands after the marks.

use crate::buffer::Buffer;
use crate::fold::Query;
use crate::markdown::{self, BoxKind, Cell, Cut, Highlights, Role, Style};
use crate::templates::fields;
use crop::Rope;
use std::ops::Range;

/// What stands before the words of a line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mark {
    #[default]
    None,
    Heading(u8),
    Bullet,
    Number(u64),
    /// And whether it is done.
    Task(bool),
    /// A footnote, and its number.
    Note(usize),
}

impl Mark {
    pub fn is_list(self) -> bool {
        matches!(self, Self::Bullet | Self::Number(_) | Self::Task(_))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum LineKind {
    #[default]
    Words,
    /// Shown letter for letter.
    Code,
    /// A line across the page.
    Rule,
    /// The line that opens a block of code, and the language it names.
    Opening(Range<usize>),
    Closing,
    /// The line under a heading or under the first row of a table. What it says
    /// is shown above it.
    Under,
    /// The line that makes a quote a box, and of which kind.
    Title(BoxKind),
    /// Nothing but the picture with this number.
    Picture(usize),
    /// Cells of the table with this number, and which of its rows it is.
    Row(usize, usize),
}

/// A line of the note as the formatted view shows it. Every range counts from
/// the start of the note.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LineView {
    pub range: Range<usize>,
    pub kind: LineKind,
    /// The marks and spaces before the words, which aren't shown.
    pub lead: Range<usize>,
    /// Where the quotes end and the line itself starts, spaces and all.
    pub body: usize,
    /// Where its mark starts, after any spaces.
    pub mark_at: usize,
    pub mark: Mark,
    /// How many lists it is in.
    pub depth: usize,
    /// How many quotes it is in.
    pub quote: usize,
    /// Marks among the words. In order, and never overlapping.
    pub cuts: Vec<Cut>,
    /// The cells of a row.
    pub cells: Vec<Cell>,
    /// For a heading with a line under it: that line, and the break before it.
    pub under: Option<Range<usize>>,
    /// The kind of box it is in.
    pub boxed: Option<BoxKind>,
}

impl LineView {
    /// It has no words, so there is nothing in it to stand among.
    pub fn is_whole(&self) -> bool {
        !matches!(
            self.kind,
            LineKind::Words | LineKind::Code | LineKind::Row(..)
        )
    }

    /// The caret goes over it and never onto it, unless the note ends there.
    pub fn is_passed(&self) -> bool {
        self.leads() || self.follows()
    }

    /// It belongs to the line after it.
    pub fn leads(&self) -> bool {
        matches!(self.kind, LineKind::Opening(_) | LineKind::Title(_))
    }

    /// It belongs to the line before it.
    pub fn follows(&self) -> bool {
        matches!(self.kind, LineKind::Closing | LineKind::Under)
    }

    /// The caret stands beside it.
    pub fn is_thing(&self) -> bool {
        matches!(self.kind, LineKind::Rule | LineKind::Picture(_))
    }

    /// What isn't shown as it is, in order.
    pub fn hidden(&self) -> impl Iterator<Item = Gone> + '_ {
        let whole = self.is_whole().then(|| Gone::plain(self.range.clone()));
        let lead = !self.is_whole() && !self.lead.is_empty();
        let lead = lead.then(|| Gone::plain(self.lead.clone()));
        let cuts = self.cuts.iter().map(|cut| Gone {
            range: cut.range.clone(),
            show: cut.show().to_owned(),
            style: cut.style(),
        });
        whole.into_iter().chain(lead).chain(cuts)
    }

    /// Where words are in the file, from where they are in the line as shown.
    pub(crate) fn in_file(&self, hidden: &Hidden, shown: &Range<usize>) -> Range<usize> {
        let start = self.range.start;
        start + hidden.letter(shown.start)..start + hidden.in_file(shown.end)
    }

    pub fn map(&self) -> Hidden {
        let lead = if self.is_whole() {
            0
        } else {
            self.lead.end - self.range.start
        };
        Hidden::new(lead, self.hidden(), self.range.start)
    }

    /// The same for one cell of a row, as if it were all there is in the line.
    pub fn cell_map(&self, cell: &Cell) -> Hidden {
        let before = Gone::plain(self.range.start..cell.start);
        let after = Gone::plain(cell.room..self.range.end);
        let inside = self
            .hidden()
            .filter(|gone| gone.range.start >= cell.start && gone.range.end <= cell.room);
        let all = [before]
            .into_iter()
            .chain(inside)
            .chain([after])
            .filter(|gone| !gone.range.is_empty());
        let start = self.range.start;
        Hidden::new(cell.start - start, all, start)
    }

    /// The cell a place is in, or the next one.
    pub fn cell_at(&self, at: usize) -> Option<usize> {
        let cell = self.cells.iter().position(|cell| at <= cell.room);
        cell.or(self.cells.len().checked_sub(1))
    }
}

/// Part of a line that isn't shown as it is written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gone {
    pub range: Range<usize>,
    /// What is there instead. Mostly nothing.
    pub show: String,
    pub style: Style,
}

impl Gone {
    fn plain(range: Range<usize>) -> Self {
        Self {
            range,
            show: String::new(),
            style: Style::PLAIN,
        }
    }
}

/// The way between places in a line of the file and places in what is shown of
/// it. Both count from the start of the line.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hidden {
    /// What comes before the words.
    lead: usize,
    /// All of it, in order.
    gone: Vec<Gone>,
}

impl Hidden {
    fn new(lead: usize, gone: impl Iterator<Item = Gone>, start: usize) -> Self {
        Self {
            lead,
            gone: gone
                .map(|gone| Gone {
                    range: gone.range.start - start..gone.range.end - start,
                    ..gone
                })
                .collect(),
        }
    }

    pub fn gone(&self) -> &[Gone] {
        &self.gone
    }

    /// Where a place in the file is on the page.
    pub fn on_page(&self, at: usize) -> usize {
        let mut page = at;
        for Gone { range, show, .. } in &self.gone {
            if range.start >= at {
                break;
            }
            page -= range.end.min(at) - range.start;
            if range.end <= at {
                page += show.len();
            }
        }
        page
    }

    /// Where a place on the page is in the file. Beside a mark, before it.
    pub fn in_file(&self, at: usize) -> usize {
        self.find(at, |hidden, at| {
            hidden.start < at || hidden.end <= self.lead
        })
    }

    /// Where the letter after a place on the page is in the file.
    pub fn letter(&self, at: usize) -> usize {
        self.find(at, |hidden, at| hidden.start <= at)
    }

    fn find(&self, at: usize, passes: impl Fn(&Range<usize>, usize) -> bool) -> usize {
        let mut at = at;
        for Gone { range, show, .. } in &self.gone {
            if show.is_empty() {
                if !passes(range, at) {
                    break;
                }
                at += range.len();
            } else if at >= range.start + show.len() {
                at = at - show.len() + range.len();
            } else {
                // In the middle of a sign there is no place.
                at = at.min(range.start);
                break;
            }
        }
        at
    }

    /// The part of a line that is shown.
    pub fn show(&self, text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        let mut at = 0;
        for Gone { range, show, .. } in &self.gone {
            out += &text[at..range.start.max(at)];
            out += show;
            at = range.end;
        }
        out + &text[at..]
    }
}

/// A note and its structure, for asking what the formatted view shows.
#[derive(Clone, Copy)]
pub struct Page<'a> {
    pub buffer: &'a Buffer,
    pub marks: &'a Highlights,
    /// It is a template, so what is filled in later goes by its name.
    pub fields: bool,
}

impl Page<'_> {
    pub fn line(&self, number: usize) -> LineView {
        let range = self.buffer.line_range(number);
        let text = self.buffer.slice(range.clone());
        self.line_of_text(range, &text)
    }

    fn line_at(&self, at: usize) -> LineView {
        self.line(self.buffer.line_of(at))
    }

    /// The same, for someone who has the line's text already.
    pub fn line_of_text(&self, range: Range<usize>, text: &str) -> LineView {
        let start = range.start;
        let spans = self.marks.in_range(start..range.end + 1);
        let block = spans.iter().any(|span| span.style.has(Style::BLOCK));
        let mut view = LineView {
            lead: start..start,
            range: range.clone(),
            body: start,
            mark_at: start,
            ..LineView::default()
        };
        // Quote marks, unless they are only text.
        let is_mark = |at: usize, style: Style| {
            spans.iter().any(|span| {
                span.range.contains(&(start + at)) && span.style.has(style.with(Style::SYNTAX))
            })
        };
        let blank = |at: usize| {
            let rest = &text[at..];
            rest.len() - rest.trim_start_matches([' ', '\t']).len()
        };
        let mut at = 0;
        loop {
            let next = at + blank(at);
            if next - at > 3 || !text[next..].starts_with('>') || !is_mark(next, Style::QUOTE) {
                break;
            }
            view.quote += 1;
            at = next + 1;
            at += usize::from(text[at..].starts_with(' '));
        }
        let quotes = at;
        if view.quote == 0 && spans.iter().any(|span| span.style.has(Style::QUOTE)) {
            view.quote = 1;
        }
        let boxes = &self.marks.boxes;
        let boxed = boxes.partition_point(|it| it.line.start <= start);
        if let Some(it) = boxed.checked_sub(1).map(|ix| &boxes[ix])
            && start <= it.range.end
        {
            view.boxed = Some(it.kind);
        }
        view.lead.end = start + quotes;
        view.body = start + quotes;
        view.mark_at = start + quotes + blank(quotes);

        let rules = &self.marks.rules;
        let rule = rules.partition_point(|rule| rule.start < start);
        if let Some(rule) = rules.get(rule)
            && rule.end <= range.end
            && start + quotes + blank(quotes) == rule.start
        {
            view.kind = LineKind::Rule;
            view.lead = start..start;
            return view;
        }
        if let Some(kind) = self.special(&view, text) {
            view.kind = kind;
            if view.is_whole() {
                view.lead = start..start;
                return view;
            }
            let (first, cuts) = self.row_cuts(&view, text);
            view.lead.end = first;
            view.cuts = cuts.0;
            view.cells = cuts.1;
            self.add_fields(&mut view, text);
            return view;
        }
        if block {
            view.kind = self.code_line(&range, text);
            view.depth = 0;
            if view.is_whole() {
                view.lead = start..start;
            }
            return view;
        }

        at = quotes + blank(quotes);
        let hashes = text[at..].bytes().take_while(|b| *b == b'#').count();
        if (1..=6).contains(&hashes)
            && at - quotes < 4
            && is_mark(at, Style::HEADING)
            && (blank(at + hashes) > 0 || at + hashes == text.len())
        {
            view.mark = Mark::Heading(hashes as u8);
            at += hashes;
            at += blank(at);
            view.lead.end = start + at;
        } else if let Some((len, mark)) = self.list_mark(start + at, &text[at..]) {
            view.mark = mark;
            view.depth = self
                .marks
                .item_at(start + at)
                .map_or(1, |item| self.marks.items[item].depth);
            view.lead.end = start + at + len;
        } else if let Some(note) = self.note_at(start + at)
            && note.range.start == start + at
            && note.words <= range.end
        {
            view.mark = Mark::Note(note.number);
            view.depth = 1;
            view.lead.end = note.words;
        } else if at < text.len() || at > quotes {
            view.depth = self
                .marks
                .item_at(start)
                .map_or(0, |item| self.marks.items[item].depth);
            let words = at < text.len();
            view.depth += usize::from(words && self.note_at(start + at).is_some());
            if view.depth > 0 {
                // Its place in the item is shown by where it stands.
                view.lead.end = start + at;
            }
        }
        if let Some(under) = self.under(start + at)
            && at < text.len()
        {
            if view.mark == Mark::None {
                view.mark = Mark::Heading(under.level);
                view.lead.end = start + at;
            }
            let line = self.buffer.line_of(under.line.start.min(self.buffer.len()));
            let above = self.buffer.line_range(line.saturating_sub(1)).end;
            view.under = Some(above.min(under.line.end)..under.line.end);
        }
        if view.mark == Mark::None
            && let Some(picture) = self.picture(start + at)
            && !block
            && text[self.marks.pictures[picture].range.end.min(range.end) - start..]
                .trim()
                .is_empty()
            && self.marks.pictures[picture].range.end <= range.end
        {
            view.kind = LineKind::Picture(picture);
            view.lead = start..start;
            return view;
        }
        // Only if nothing else has been made of it: a heading or an item can
        // end with a mark that isn't a pair's.
        let first = view.lead.end;
        view.cuts = self
            .marks
            .cuts_in(range.clone())
            .iter()
            .filter(|cut| cut.range.start >= first && cut.range.end <= range.end)
            // Marks moved along with an edit can end inside a letter until the
            // note is read again.
            .filter(|cut| {
                text.is_char_boundary(cut.range.start - start)
                    && text.is_char_boundary(cut.range.end - start)
            })
            .cloned()
            .collect();
        if let Mark::Heading(_) = view.mark
            && view.under.is_none()
            && let Some(span) = spans.last()
            && span.style.has(Style::SYNTAX.with(Style::HEADING))
            && span.range.start > first
            && let Some(cut) = closing_hashes(text, range.start)
            && span.range.start <= cut.start
        {
            view.cuts.push(Cut::new(cut, Role::Alone));
        }
        self.add_fields(&mut view, text);
        view
    }

    /// Among the marks, what a template will have filled in.
    fn add_fields(&self, view: &mut LineView, text: &str) {
        if !self.fields {
            return;
        }
        let start = view.range.start;
        for (range, field) in fields(text) {
            let range = start + range.start..start + range.end;
            let at = view
                .cuts
                .partition_point(|cut| cut.range.end <= range.start);
            let clear = view
                .cuts
                .get(at)
                .is_none_or(|cut| range.end <= cut.range.start);
            if clear && range.start >= view.lead.end {
                view.cuts.insert(at, Cut::field(range, field.name()));
            }
        }
    }

    /// What a line is, if it is one of those that aren't told from their own
    /// words: the line under something, the title of a box, a row.
    fn special(&self, view: &LineView, text: &str) -> Option<LineKind> {
        let start = view.range.start;
        let marks = self.marks;
        let under = marks.unders.partition_point(|it| it.line.start < start);
        let lines_up = |line: &Range<usize>| line.start == start && line.end <= view.range.end;
        // Right after an edit, what a line belongs to may be gone.
        let (first, last) = (start == 0, view.range.end == self.buffer.len());
        if marks.unders.get(under).is_some_and(|it| lines_up(&it.line)) && !first {
            return Some(LineKind::Under);
        }
        let title = marks.boxes.partition_point(|it| it.line.start < start);
        // One with nothing in it yet has no line to write on, so it stays.
        if let Some(title) = marks.boxes.get(title)
            && lines_up(&title.line)
            && title.range.end > view.range.end
            && !last
        {
            return Some(LineKind::Title(title.kind));
        }
        let table = marks
            .tables
            .partition_point(|it| it.range.start <= view.range.end);
        let table = table.checked_sub(1)?;
        let found = &marks.tables[table];
        if lines_up(&found.under) && !first {
            return Some(LineKind::Under);
        }
        let row = found.rows.partition_point(|row| row.range.start < start);
        let row_found = found.rows.get(row)?;
        let mut at = view.body;
        let fits = row_found.range.start >= view.body
            && row_found.range.end <= view.range.end
            && !row_found.cells.is_empty()
            // Moved along with an edit, they can be anywhere until the note is
            // read again.
            && row_found.cells.iter().all(|cell| {
                let places = [cell.start, cell.words, cell.room];
                places.iter().all(|place| {
                    let ok = *place >= at
                        && *place <= view.range.end
                        && text.is_char_boundary(*place - start);
                    at = *place;
                    ok
                })
            });
        fits.then_some(LineKind::Row(table, row))
    }

    /// Where the first cell of a row starts, the marks in the row, and the cells.
    fn row_cuts(&self, view: &LineView, text: &str) -> (usize, (Vec<Cut>, Vec<Cell>)) {
        let LineKind::Row(table, row) = view.kind else {
            return (view.body, Default::default());
        };
        let cells = self.marks.tables[table].rows[row].cells.clone();
        let start = view.range.start;
        let inside = self.marks.cuts_in(view.range.clone());
        let mut cuts = Vec::new();
        for (ix, cell) in cells.iter().enumerate() {
            let own = inside
                .iter()
                .filter(|cut| cut.range.start >= cell.start && cut.range.end <= cell.words)
                .filter(|cut| {
                    text.is_char_boundary(cut.range.start - start)
                        && text.is_char_boundary(cut.range.end - start)
                });
            cuts.extend(own.cloned());
            let next = cells.get(ix + 1).map(|next| next.start);
            let bar = cell.room..next.unwrap_or(view.range.end);
            if !bar.is_empty() {
                let cut = Cut::new(bar, Role::Bar);
                // Words in two cells aren't one word.
                cuts.push(match next {
                    Some(_) => cut.showing(" ".into(), Style::PLAIN),
                    None => cut,
                });
            }
        }
        (cells[0].start, (cuts, cells))
    }

    fn note_at(&self, at: usize) -> Option<&'_ markdown::Note> {
        let notes = &self.marks.notes;
        let before = notes.partition_point(|note| note.range.start <= at);
        let note = notes.get(before.checked_sub(1)?)?;
        (at < note.range.end || at == note.range.start).then_some(note)
    }

    pub(crate) fn under(&self, at: usize) -> Option<&'_ markdown::Under> {
        let unders = &self.marks.unders;
        let before = unders.partition_point(|under| under.heading.start <= at);
        let under = unders.get(before.checked_sub(1)?)?;
        (at < under.line.start && under.line.end <= self.buffer.len()).then_some(under)
    }

    fn picture(&self, at: usize) -> Option<usize> {
        let pictures = &self.marks.pictures;
        let ix = pictures.partition_point(|picture| picture.range.start < at);
        let here = pictures.get(ix)?;
        (here.range.start == at && !here.range.is_empty()).then_some(ix)
    }

    /// The length of a list's mark with what follows it, and what it is.
    fn list_mark(&self, at: usize, text: &str) -> Option<(usize, Mark)> {
        let (digits, len) = marker(text)?;
        let blank = |text: &str| text.len() - text.trim_start_matches([' ', '\t']).len();
        let gap = blank(&text[len..]);
        // More space than that, and what follows is code.
        let gap = if gap > 4 { 1 } else { gap };
        let mut end = len + gap;
        let rest = text[end..].trim_end_matches([' ', '\t']);
        let items = &self.marks.items;
        let item = items.partition_point(|item| item.range.start < at);
        let item = items.get(item).filter(|item| item.range.start == at);
        // An empty item under a line of words isn't one to Markdown yet. It
        // will be with the next letter.
        let empty = gap > 0 && (rest.is_empty() || rest == "[ ]" && text.ends_with(' '));
        // Until the space after it, a mark is only a letter being typed.
        if item.is_none() && !empty || gap == 0 {
            return None;
        }
        let number = digits.map(|written| match item {
            Some(item) => item.number.unwrap_or(written),
            None => written,
        });
        let mut mark = number.map_or(Mark::Bullet, Mark::Number);
        // Right after an edit its box may be gone.
        let boxed = text.as_bytes()[end..].get(2) == Some(&b']');
        let task = item.and_then(|item| item.task).filter(|_| boxed);
        if task.is_some() || rest == "[ ]" && empty {
            mark = Mark::Task(task.unwrap_or(false));
            end += 3;
            end += blank(&text[end..]).min(1);
        }
        Some((end, mark))
    }

    fn code_line(&self, range: &Range<usize>, text: &str) -> LineKind {
        let fences = &self.marks.fences;
        let after = fences.partition_point(|fence| fence.open.start < range.start);
        let opens = |fence: &&crate::markdown::Fence| fence.open.end <= range.end;
        if let Some(fence) = fences.get(after).filter(opens) {
            // One with nothing in it has no line to write on, so it stays.
            if !self.has_room(fence) {
                return LineKind::Code;
            }
            let from = fence.open.start - range.start;
            let name = text
                .get(from..)
                .unwrap_or_default()
                .trim_start_matches(['`', '~'])
                .trim();
            let end = range.start + text.trim_end().len();
            return LineKind::Opening(end - name.len()..end);
        }
        let closes = after
            .checked_sub(1)
            .and_then(|ix| fences.get(ix))
            .filter(|fence| {
                fence
                    .close
                    .as_ref()
                    .is_some_and(|close| close.start == range.start)
            })
            .is_some_and(|fence| self.has_room(fence));
        if closes {
            LineKind::Closing
        } else {
            LineKind::Code
        }
    }

    /// Whether there is a line between a block's fences.
    fn has_room(&self, fence: &crate::markdown::Fence) -> bool {
        let opens = self.buffer.line_of(fence.open.start);
        match &fence.close {
            Some(close) => self.buffer.line_of(close.start) > opens + 1,
            None => false,
        }
    }

    // Where the caret can be.

    /// The place the formatted view has for an offset.
    pub fn settle(&self, at: usize) -> usize {
        let number = self.buffer.line_of(at);
        let view = self.line(number);
        if view.is_thing() || view.follows() && number + 1 == self.buffer.line_count() {
            view.range.end
        } else if view.leads() {
            self.first(number + 1)
        } else if view.follows() {
            let above = self.line(number - 1);
            settle_in(&above, above.range.end)
        } else {
            settle_in(&view, at)
        }
    }

    /// The first place in a line that has words, or the one after it.
    fn first(&self, number: usize) -> usize {
        let view = self.line(number);
        if view.leads() && number + 1 < self.buffer.line_count() {
            // Code can be the first thing in a box.
            self.first(number + 1)
        } else if view.is_whole() {
            view.range.end
        } else {
            settle_in(&view, view.lead.end)
        }
    }

    pub fn next(&self, at: usize) -> usize {
        let mut number = self.buffer.line_of(at);
        let view = self.line(number);
        let mut from = at.max(view.lead.end);
        for cut in view.cuts.iter().filter(|cut| cut.role != Role::Bar) {
            if !(cut.range.start..cut.range.end).contains(&from) {
                continue;
            }
            if cut.is_solid() {
                return settle_in(&view, cut.range.end);
            }
            from = cut.range.end;
        }
        let mut end = view.range.end;
        if let Some(cell) = view.cell_at(from) {
            end = view.cells[cell].words;
            if from >= end
                && let Some(next) = view.cells.get(cell + 1)
            {
                return settle_in(&view, next.start);
            }
        }
        if !view.is_whole() && from < end {
            return settle_in(&view, self.buffer.next_grapheme(from));
        }
        while number + 1 < self.buffer.line_count() {
            number += 1;
            let last = number + 1 == self.buffer.line_count();
            let view = self.line(number);
            if !view.leads() && (last || !view.follows()) {
                return self.first(number);
            }
        }
        at
    }

    pub fn previous(&self, at: usize) -> usize {
        let mut number = self.buffer.line_of(at);
        let view = self.line(number);
        let mut from = at;
        for cut in view.cuts.iter().rev().filter(|cut| cut.role != Role::Bar) {
            if from <= cut.range.start || from > cut.range.end {
                continue;
            }
            if cut.is_solid() {
                return settle_in(&view, cut.range.start);
            }
            from = cut.range.start;
        }
        let mut start = view.lead.end;
        if let Some(cell) = view.cell_at(from) {
            start = view.cells[cell].start;
            if from <= start
                && let Some(before) = cell.checked_sub(1)
            {
                return settle_in(&view, view.cells[before].words);
            }
        }
        if !view.is_whole() && from > start {
            return settle_in(&view, self.buffer.previous_grapheme(from));
        }
        while number > 0 {
            number -= 1;
            let view = self.line(number);
            if view.is_thing() {
                return view.range.end;
            } else if !view.is_passed() {
                return settle_in(&view, view.range.end);
            }
        }
        at
    }

    /// The end of the word at or after a place, as words are on the page: marks
    /// don't part them.
    pub fn next_word_end(&self, at: usize) -> usize {
        let mut at = at;
        loop {
            let to = self.in_line(at, Buffer::next_word_end);
            let next = self.next(at);
            if to > self.settle(at) || next == at {
                return to.max(at);
            }
            at = next;
        }
    }

    pub fn previous_word_start(&self, at: usize) -> usize {
        let mut at = at;
        loop {
            let to = self.in_line(at, Buffer::previous_word_start);
            let before = self.previous(at);
            if to < self.settle(at) || before == at {
                return to.min(at);
            }
            at = before;
        }
    }

    /// What a double-click on a letter selects.
    pub fn word_at(&self, at: usize) -> Range<usize> {
        let (view, hidden, shown) = self.shown_line(at);
        let start = view.range.start;
        let word = shown.word_at(hidden.on_page(at - start));
        let first = start + hidden.letter(word.start);
        first..(start + hidden.in_file(word.end)).max(first)
    }

    fn shown_line(&self, at: usize) -> (LineView, Hidden, Buffer) {
        let view = self.line_at(at);
        let hidden = view.map();
        let text = hidden.show(&self.buffer.slice(view.range.clone()));
        (view, hidden, Buffer::new(Rope::from(text)))
    }

    fn in_line(&self, at: usize, motion: impl Fn(&Buffer, usize) -> usize) -> usize {
        let (view, hidden, shown) = self.shown_line(at);
        if view.is_whole() {
            return self.settle(at);
        }
        let start = view.range.start;
        start + hidden.in_file(motion(&shown, hidden.on_page(at - start)))
    }

    /// Whether anything between two places is hidden.
    pub fn hides_any(&self, range: &Range<usize>) -> bool {
        let lines = self.buffer.line_of(range.start)..=self.buffer.line_of(range.end);
        lines.into_iter().any(|number| {
            let view = self.line(number);
            view.hidden()
                .any(|gone| gone.range.start < range.end && gone.range.end > range.start)
        })
    }

    /// Whether all of a place is hidden, such as words in a link's address.
    pub fn hides(&self, range: &Range<usize>) -> bool {
        let view = self.line_at(range.start);
        view.hidden().any(|gone| {
            gone.show.is_empty() && gone.range.start <= range.start && range.end <= gone.range.end
        })
    }

    /// Everywhere something is in the words as they are shown, marks or not.
    pub fn find(&self, query: &Query) -> Vec<Range<usize>> {
        let mut places = Vec::new();
        for number in 0..self.buffer.line_count() {
            let view = self.line(number);
            let hidden = view.map();
            let shown = hidden.show(&self.buffer.slice(view.range.clone()));
            let found = query.find(&shown).into_iter();
            places.extend(found.map(|place| view.in_file(&hidden, &place)));
        }
        places
    }

    /// The words as a program without Markdown should have them. The marks of
    /// lists stay, since they say what the lines are.
    pub fn plain(&self, range: Range<usize>) -> String {
        let mut out = String::new();
        let lines = self.buffer.line_of(range.start)..=self.buffer.line_of(range.end);
        for number in lines {
            let view = self.line(number);
            if view.is_passed() {
                continue;
            }
            let shown = range.start.max(view.range.start)..range.end.min(view.range.end);
            let mut at = shown.start;
            if matches!(view.kind, LineKind::Words | LineKind::Row(..)) {
                if at < view.lead.end && !view.mark.is_list() {
                    at = view.lead.end.min(shown.end);
                }
                for cut in &view.cuts {
                    if cut.range.end > at && cut.range.start < shown.end {
                        out += &self.buffer.slice(at..cut.range.start.max(at));
                        // A table goes into other programs as one.
                        let bar = cut.role == Role::Bar && !cut.show().is_empty();
                        out += if bar { "\t" } else { cut.show() };
                        at = cut.range.end.min(shown.end);
                    }
                }
            }
            out += &self.buffer.slice(at..shown.end.max(at));
            if range.end > view.range.end {
                let next = self.buffer.line_start(number + 1);
                out += &self.buffer.slice(view.range.end..next.min(range.end));
            }
        }
        out
    }

    /// The words of a line as they are shown.
    pub fn shown(&self, number: usize) -> String {
        let view = self.line(number);
        view.map().show(&self.buffer.slice(view.range.clone()))
    }
}

/// The marks in a piece of a note, for showing only its words. In order.
pub fn marks_in(text: &str) -> Vec<Gone> {
    let buffer = Buffer::new(Rope::from(text));
    let marks = markdown::highlight(text);
    let page = Page {
        buffer: &buffer,
        marks: &marks,
        fields: false,
    };
    (0..buffer.line_count())
        .flat_map(|number| page.line(number).hidden().collect::<Vec<_>>())
        .collect()
}

fn settle_in(view: &LineView, at: usize) -> usize {
    let mut at = at.min(view.range.end).max(view.lead.end);
    if let Some(cell) = view.cell_at(at) {
        at = at.clamp(view.cells[cell].start, view.cells[cell].words);
    }
    for cut in view.cuts.iter().rev().filter(|cut| cut.role != Role::Bar) {
        let inside = at > cut.range.start && at < cut.range.end;
        if inside || at == cut.range.end && !cut.is_solid() && !cut.range.is_empty() {
            at = cut.range.start;
        }
    }
    at
}

/// A list's mark at the start of a text: its number, and its length.
pub fn marker(text: &str) -> Option<(Option<u64>, usize)> {
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    match text.as_bytes().get(digits)? {
        b'-' | b'*' | b'+' if digits == 0 => Some((None, 1)),
        b'.' | b')' if (1..=9).contains(&digits) => Some((text[..digits].parse().ok(), digits + 1)),
        _ => None,
    }
}

/// The hashes some people put after a heading as well, with the space before.
fn closing_hashes(text: &str, start: usize) -> Option<Range<usize>> {
    let words = text.trim_end().trim_end_matches('#');
    let end = words.trim_end().len();
    (words.len() < text.trim_end().len() && end < words.len())
        .then(|| start + end..start + text.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buffer::Selection;
    use crate::markdown::highlight;
    use proptest::prelude::*;

    struct Note(Buffer, Highlights, bool);

    impl Note {
        fn new(text: &str) -> Self {
            Self(Buffer::new(Rope::from(text)), highlight(text), false)
        }

        fn page(&self) -> Page<'_> {
            Page {
                buffer: &self.0,
                marks: &self.1,
                fields: self.2,
            }
        }

        fn shown(&self) -> Vec<String> {
            let page = self.page();
            (0..self.0.line_count()).map(|n| page.shown(n)).collect()
        }

        /// Every place the caret stops at, going forward.
        fn stops(&self) -> Vec<usize> {
            let mut at = self.page().settle(0);
            let mut stops = vec![at];
            while self.page().next(at) != at {
                at = self.page().next(at);
                stops.push(at);
            }
            stops
        }
    }

    fn shown(text: &str) -> Vec<String> {
        Note::new(text).shown()
    }

    fn mark(text: &str, line: usize) -> (Mark, usize, usize) {
        let note = Note::new(text);
        let view = note.page().line(line);
        (view.mark, view.depth, view.quote)
    }

    #[test]
    fn leaves_out_marks_and_nothing_else() {
        for (text, words) in [
            ("a **b** *c* ~~d~~ `e`", "a b c d e"),
            ("***a** b*", "a b"),
            ("`` `a` ``", "`a`"),
            (
                "[Zed **it**](https://zed.dev \"x\") <https://a.b>",
                "Zed it https://a.b",
            ),
            ("## Một *hai* ##", "Một hai"),
            ("5 \\* 3 \\_a\\_ C:\\dir", "5 * 3 _a_ C:\\dir"),
            ("> > q", "q"),
            ("- [ ] milk", "milk"),
            ("- [x] milk", "milk"),
            ("12. twelve", "twelve"),
            // Not marks, or not ones that can be spared.
            (
                "snake_case 2 * 3 * 4 #tag **open",
                "snake_case 2 * 3 * 4 #tag **open",
            ),
            ("[](https://a.b) ![alt *x*](a.png)", "[](https://a.b) alt x"),
            ("**bold **", "**bold **"),
            ("#", "#"),
            ("# ", ""),
            ("-", "-"),
            ("- ", ""),
            ("a [x] [^1] <b>c &bad; <br", "a [x] [^1] <b>c &bad; <br"),
            // What stands for something else.
            ("a &amp; b &copy;&#8212;", "a & b ©—"),
            ("<b>c</b> <U>d</U> H<sub>2</sub>O", "c d H2O"),
            ("<a href=\"https://a.b\">c</a> <!-- d -->", "c <!-- d -->"),
            ("a<br>b", "a↵b"),
            ("https://a.b/c_d_e, a@b.co", "https://a.b/c_d_e, a@b.co"),
        ] {
            assert_eq!(shown(text), [words], "{text:?}");
        }
    }

    #[test]
    fn knows_what_each_line_is() {
        let text = "- a\n  - b\n    c\n- d\n\ne";
        assert_eq!(mark(text, 0), (Mark::Bullet, 1, 0));
        assert_eq!(mark(text, 1), (Mark::Bullet, 2, 0));
        assert_eq!(mark(text, 2), (Mark::None, 2, 0));
        assert_eq!(mark(text, 3), (Mark::Bullet, 1, 0));
        assert_eq!(mark(text, 4), (Mark::None, 0, 0));
        assert_eq!(mark(text, 5), (Mark::None, 0, 0));
        // Counted, whatever is written.
        let text = "3. a\n3. b\n3. c";
        assert_eq!(mark(text, 2), (Mark::Number(5), 1, 0));
        assert_eq!(mark("> 1) a", 0), (Mark::Number(1), 1, 1));
        assert_eq!(mark("> a\nb", 1), (Mark::None, 0, 1));
        assert_eq!(mark("- [x] a", 0), (Mark::Task(true), 1, 0));
        // Before the first letter it is shown as what it is about to be.
        assert_eq!(mark("a\n- ", 1), (Mark::Bullet, 1, 0));
        assert_eq!(mark("- [ ] ", 0), (Mark::Task(false), 1, 0));
        assert_eq!(mark("### a", 0).0, Mark::Heading(3));
        assert_eq!(mark("- # a", 0), (Mark::Bullet, 1, 0));
        assert_eq!(mark("- a\n\t- b", 1), (Mark::Bullet, 2, 0));
        assert_eq!(mark("- [ ] a\n\t- b\n\t- c", 2), (Mark::Bullet, 2, 0));
    }

    #[test]
    fn blocks_of_code_and_rules_have_lines_of_their_own() {
        let text = "a\n\n```rust\nlet *x*;\n```\n\n---\nb";
        let note = Note::new(text);
        let kinds: Vec<_> = (0..8).map(|n| note.page().line(n).kind).collect();
        assert_eq!(kinds[2], LineKind::Opening(6..10));
        assert_eq!(&text[6..10], "rust");
        assert_eq!(kinds[3], LineKind::Code);
        assert_eq!(kinds[4], LineKind::Closing);
        assert_eq!(kinds[6], LineKind::Rule);
        assert_eq!(note.shown(), ["a", "", "", "let *x*;", "", "", "", "b"]);
        // The caret goes over the fences and stops once at the rule.
        let start = text.find("let").unwrap();
        assert_eq!(note.page().next(2), start);
        assert_eq!(note.page().previous(start), 2);
        let end = start + "let *x*;".len();
        assert_eq!(note.page().next(end), end + 5);
        assert_eq!(note.page().previous(end + 5), end);
        // Nothing to write in, so nothing is hidden.
        assert_eq!(shown("```\n```"), ["```", "```"]);
        assert_eq!(shown("```\nopen"), ["```", "open"]);
        assert_eq!(shown("> ```\n> a\n> ```"), ["", "a", ""]);
        // Two rules, and the words between them are words.
        assert_eq!(shown("a\n\n---\n*b*\n\n---\nc")[3], "b");
        assert_eq!(shown("---\n*a*\n\n---\nb")[1], "a");
        assert_eq!(shown("---\ntitle: *x*\n---")[1], "title: *x*");
    }

    #[test]
    fn lines_that_belong_to_others_are_passed_over() {
        let text = "One *two*\n===\nb";
        let note = Note::new(text);
        assert_eq!(note.shown(), ["One two", "", "b"]);
        assert_eq!(mark(text, 0).0, Mark::Heading(1));
        assert_eq!(note.page().line(1).kind, LineKind::Under);
        assert_eq!(note.page().next(8), 14);
        assert_eq!(note.page().previous(14), 8);

        let text = "> [!tip]\n> a\n\n> [!NOTE]";
        let note = Note::new(text);
        assert_eq!(note.shown(), ["", "a", "", "[!NOTE]"]);
        assert_eq!(note.page().line(0).kind, LineKind::Title(BoxKind::Tip));
        assert_eq!(note.page().line(1).boxed, Some(BoxKind::Tip));
        assert_eq!(note.page().settle(0), 11);

        let text = "a[^x]\n\n[^x]: note\n    more\n[id]: https://a.b\n[b][id] [id][]";
        let note = Note::new(text);
        assert_eq!(note.shown()[0], "a1");
        assert_eq!(note.shown()[2], "note");
        assert_eq!(mark(text, 2), (Mark::Note(1), 1, 0));
        let text = "[b][id] [id][] [id]\n\n[id]: https://a.b";
        assert_eq!(shown(text), ["b id id", "", "id https://a.b"]);

        let text = "a\\\nb  \nc\\";
        assert_eq!(shown(text), ["a", "b  ", "c\\"]);
    }

    #[test]
    fn what_a_template_fills_in_is_one_place() {
        let mut note = Note::new("# {{date}}\n\nOn **{{ Date }}** at {{time}}.");
        assert_eq!(note.shown()[0], "{{date}}");
        note.2 = true;
        let shown = note.shown();
        assert_eq!(shown[0], "Today\u{2019}s date");
        assert_eq!(shown[2], "On Today\u{2019}s date at Time.");
        assert_eq!(&note.stops()[..3], [2, 10, 11]);
        let page = note.page();
        assert_eq!((page.next(2), page.previous(10)), (10, 2));
        // Writing beside one leaves it as it is, and so does a style over it.
        let change = page.write(10..10, "x", None);
        assert_eq!(change.text, "x");
        let all = Selection {
            anchor: 2,
            head: 10,
        };
        let change = page.toggle(all, markdown::Kind::Emphasis).unwrap();
        assert!(
            change.text.contains("*{{date}}*") || change.text == "*",
            "{change:?}"
        );
    }

    #[test]
    fn a_picture_alone_is_one_place() {
        let text = "a\n\n![b](c.png)\n\nd ![e](f.png)";
        let note = Note::new(text);
        assert_eq!(note.page().line(2).kind, LineKind::Picture(0));
        assert_eq!(note.shown()[4], "d e");
        assert_eq!(note.stops(), [0, 1, 2, 14, 15, 16, 17, 18, text.len()]);
    }

    #[test]
    fn a_row_shows_its_cells() {
        let text = "| a | *b* |\n|---|:-:|\n| c \\| d |\n";
        let note = Note::new(text);
        assert_eq!(note.shown(), ["a b", "", "c | d", ""]);
        // a, its end, b, its end. The line under them is passed.
        assert_eq!(note.stops()[..5], [2, 3, 6, 8, 24]);
        let view = note.page().line(0);
        assert_eq!(view.kind, LineKind::Row(0, 0));
        let cell = view.cell_map(&view.cells[1]);
        assert_eq!(cell.show("| a | *b* |"), "b");
        assert_eq!(note.page().plain(0..text.len()), "a\tb\nc | d\n");
        // Without bars around it, and in a quote.
        assert_eq!(shown("> a|b\n> -|-\n> c|")[0], "a b");
    }

    #[test]
    fn the_caret_steps_over_what_is_hidden() {
        let note = Note::new("- **ab** c\n# d");
        // Before a, b, the space, c, the end. Then d and the end.
        assert_eq!(note.stops(), [2, 5, 6, 9, 10, 13, 14]);
        let page = note.page();
        assert_eq!(page.previous(13), 10);
        assert_eq!(page.previous(9), 6);
        // Inside the marks, from the other view.
        assert_eq!(page.settle(3), 2);
        assert_eq!(page.settle(8), 6);
        assert_eq!(page.settle(0), 2);
        assert_eq!(page.settle(11), 13);
    }

    #[test]
    fn words_are_reached_over_an_address() {
        let text = "see [one](https://two.three/four) five";
        let note = Note::new(text);
        let page = note.page();
        let one = text.find("](").unwrap();
        assert_eq!(page.next_word_end(3), one);
        assert_eq!(page.next_word_end(one), text.len());
        let five = text.find("five").unwrap();
        assert_eq!(page.previous_word_start(five), 4);
        assert_eq!(page.previous_word_start(4), 0);
        // Half of it bold, and still one word.
        let note = Note::new("a **wo**rd\n\n- b");
        assert_eq!(note.page().next_word_end(1), 10);
        assert_eq!(note.page().previous_word_start(10), 2);
        assert_eq!(note.page().word_at(9), 4..10);
        assert_eq!(note.page().next_word_end(10), 15);
        assert_eq!(note.page().previous_word_start(14), 2);
        let note = Note::new(text);
        let page = note.page();
        assert!(page.hides(&(12..15)));
        assert!(!page.hides(&(5..8)));
    }

    #[test]
    fn plain_words_keep_the_marks_of_lists() {
        let text = "# A **b**\n- c\n- [ ] d\n\n> e [f](g)\n\n```\nh\n```\n";
        let note = Note::new(text);
        assert_eq!(
            note.page().plain(0..text.len()),
            "A b\n- c\n- [ ] d\n\ne f\n\nh\n"
        );
        assert_eq!(note.page().plain(2..7), "A b");
    }

    proptest! {
        /// Forward and back stop at the same places, each of them one that
        /// settling leaves alone, and every one can be reached.
        #[test]
        fn the_caret_reaches_every_place_both_ways(
            text in crate::markdown::any_note()
        ) {
            let note = Note::new(&text);
            let page = note.page();
            let stops = note.stops();
            for at in &stops {
                prop_assert_eq!(page.settle(*at), *at, "{:?}", text);
            }
            let mut at = *stops.last().unwrap();
            let mut back = vec![at];
            while page.previous(at) != at {
                at = page.previous(at);
                back.push(at);
            }
            back.reverse();
            prop_assert_eq!(&stops, &back, "{:?}", text);
            for at in 0..=text.len() {
                if text.is_char_boundary(at) {
                    prop_assert!(stops.contains(&page.settle(at)), "{:?} at {}", text, at);
                }
            }
            for line in 0..note.0.line_count() {
                let view = page.line(line);
                let map = view.map();
                let shown = page.shown(line);
                for (at, _) in shown.char_indices().chain([(shown.len(), ' ')]) {
                    // In the middle of a sign there is no place.
                    if map.on_page(map.in_file(at)) < at && map.gone().iter().any(|gone| gone.show.len() > 1) {
                        continue;
                    }
                    prop_assert_eq!(map.on_page(map.in_file(at)), at);
                    prop_assert_eq!(map.on_page(map.letter(at)), at);
                    // The spaces in a cell after its words are for typing on.
                    let cell = view.cell_at(view.range.start + map.in_file(at));
                    let room = cell.is_some_and(|cell| {
                        view.range.start + map.in_file(at) > view.cells[cell].words
                    });
                    if !view.is_whole() && !room {
                        let at = view.range.start + map.in_file(at);
                        prop_assert_eq!(page.settle(at), at);
                    }
                }
                let mut end = 0;
                for hidden in view.hidden() {
                    prop_assert!(hidden.range.start >= end && hidden.range.end >= hidden.range.start);
                    end = hidden.range.end;
                }
            }
        }

        /// Between an edit and the next reading of the note, everything has moved
        /// and some of it is wrong. It can still be asked about.
        #[test]
        fn a_page_can_be_drawn_right_after_an_edit(
            text in crate::markdown::any_note(), a in 0usize..90, b in 0usize..90, new in "[a|\n-]{0,3}",
        ) {
            let mut note = Note::new(&text);
            let (a, b) = (note.0.snap(a.min(b)), note.0.snap(a.max(b)));
            note.1.apply(&crate::Edit { range: a..b, new_len: new.len() });
            let mut changed = text.clone();
            changed.replace_range(a..b, &new);
            note.0 = Buffer::new(Rope::from(changed.as_str()));
            note.shown();
            let page = note.page();
            for at in (0..=changed.len()).filter(|at| changed.is_char_boundary(*at)) {
                let place = page.settle(at);
                prop_assert!(changed.is_char_boundary(place), "{:?} at {}", changed, at);
                page.next(place);
                page.previous(place);
            }
        }
    }
}
