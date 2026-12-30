//! Writing in a table without seeing its bars.
//!
//! A row is a line of the file, and a cell is what is between two bars. Nothing
//! here lets a cell be left without a bar, or two rows run together, unless a
//! row, a column or the table is what is being taken away.

use crate::Selection;
use crate::format::{Change, Edits};
use crate::formatted::{LineKind, LineView, Page};
use crate::markdown::{Align, Cell, Kind, Role, Table, cells};
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableEdit {
    RowAbove,
    RowBelow,
    ColumnBefore,
    ColumnAfter,
    Align(Align),
    DeleteRow,
    DeleteColumn,
    DeleteTable,
}

/// Where a place is in a table.
struct Place {
    view: LineView,
    number: usize,
    table: usize,
    row: usize,
    cell: usize,
}

impl Page<'_> {
    /// Whether a line is part of a table.
    pub fn is_table(&self, number: usize) -> bool {
        let line = self.buffer.line_range(number);
        let tables = &self.marks.tables;
        let before = tables.partition_point(|table| table.range.start <= line.end);
        before
            .checked_sub(1)
            .is_some_and(|table| tables[table].range.end >= line.start)
    }

    fn place_in_table(&self, at: usize) -> Option<Place> {
        let number = self.buffer.line_of(at);
        let view = self.line(number);
        let LineKind::Row(table, row) = view.kind else {
            return None;
        };
        let cell = view.cell_at(at)?;
        Some(Place {
            view,
            number,
            table,
            row,
            cell,
        })
    }

    pub fn is_in_table(&self, at: usize) -> bool {
        self.place_in_table(at).is_some()
    }

    fn is_blank(&self, number: usize) -> bool {
        self.buffer.line_text(number).trim().is_empty()
    }

    pub(crate) fn write_in_table(
        &self,
        range: &Range<usize>,
        text: &str,
        style: Option<&[Kind]>,
    ) -> Option<Change> {
        let tables = &self.marks.tables;
        let near = tables.partition_point(|table| table.range.end < range.start);
        if tables.get(near)?.range.start > range.end {
            return None;
        }
        let first = self.buffer.line_of(range.start);
        let last = self.buffer.line_of(range.end);
        let view = self.line(first);
        if first == last
            && let LineKind::Row(..) = view.kind
            && let Some(cell) = view.cell_at(range.start)
            && view.cell_at(range.end) == Some(cell)
        {
            return Some(self.write_in_cell(&view, view.cells[cell], range, text, style));
        }
        if range.is_empty() {
            return None;
        }
        self.write_over_tables(range, text, first, last)
    }

    fn write_in_cell(
        &self,
        view: &LineView,
        cell: Cell,
        range: &Range<usize>,
        text: &str,
        style: Option<&[Kind]>,
    ) -> Change {
        let start = range.start.clamp(cell.start, cell.room);
        let end = range.end.clamp(start, cell.room);
        let line = self.buffer.slice(view.range.clone());
        let before = &line[..start - view.range.start];
        let text = in_cell(before, text);
        if text.is_empty() && start == end {
            return Change::caret(start);
        }
        let touched = view.cuts.iter().any(|cut| {
            !matches!(cut.role, Role::Bar | Role::Sign)
                && cut.range.start <= end
                && cut.range.end >= start
        });
        if (touched || style.is_some())
            && let Some(change) = self.write_styled(start..end, &text, style)
        {
            return change;
        }
        // Room for the caret on both sides of the words.
        let after = &line[end - view.range.start..];
        let front = before.ends_with('|') && start == cell.start && !text.is_empty();
        let back = after.starts_with('|') && !text.is_empty();
        let space = |needed: bool| if needed { " " } else { "" };
        let mut change = Change::plain(
            start..end,
            &format!("{}{text}{}", space(front), space(back)),
        );
        change.landed.start += usize::from(front);
        change.landed.end -= usize::from(back);
        change.selection = Selection::caret(change.landed.end);
        change
    }

    /// Text over more than one cell. What they say goes, and the cells stay,
    /// but for rows that were chosen from end to end.
    fn write_over_tables(
        &self,
        range: &Range<usize>,
        text: &str,
        first: usize,
        last: usize,
    ) -> Option<Change> {
        let buffer = self.buffer;
        let tables = self.marks.tables.iter();
        let mut near =
            tables.filter(|table| table.range.end >= range.start && table.range.start <= range.end);
        let ends = |table: &Table| {
            let start = table.rows.first().and_then(|row| row.cells.first());
            let end = table.rows.last().and_then(|row| row.cells.last());
            Some((start?.start, end?.words))
        };
        if near.clone().all(|table| {
            ends(table).is_some_and(|(start, end)| range.start <= start && range.end >= end)
        }) {
            let first = near.next()?;
            let last = near.next_back().unwrap_or(first);
            let whole = range.start.min(first.range.start)..range.end.max(last.range.end);
            return (whole != *range).then(|| Change::plain(whole, text));
        }
        let mut gone: Vec<Range<usize>> = Vec::new();
        for number in first..=last {
            let view = self.line(number);
            let line = view.range.clone();
            let next = buffer.full_line(number).end;
            let start = range.start.max(line.start);
            if let LineKind::Row(_, row) = view.kind {
                // What is written instead needs a cell to be in.
                let first = number == first && !text.is_empty();
                let whole = range.start <= line.start && range.end >= next && next > line.end;
                if row > 0 && whole && !first {
                    gone.push(line.start..next);
                    continue;
                }
                for cell in &view.cells {
                    let words = start.max(cell.start)..range.end.min(cell.words);
                    if words.start < words.end {
                        gone.push(words);
                    }
                }
            } else if !self.is_table(number) {
                // Without an empty line around it, a table takes in what is there.
                let beside = |number: Option<usize>| {
                    number
                        .is_some_and(|number| number < buffer.line_count() && self.is_table(number))
                };
                let keeps = beside(Some(number + 1))
                    || self.is_blank(number) && beside(number.checked_sub(1))
                    || number < last && self.is_blank(number + 1) && beside(Some(number + 2));
                let end = if number < last && !keeps {
                    next
                } else {
                    range.end.min(line.end)
                };
                if start < end {
                    gone.push(start..end);
                }
            }
        }
        // A mark can't stay without its other half.
        for pair in self.pairs_over(range.clone()) {
            let pair = &self.marks.pairs[pair];
            let covers = |mark: &Range<usize>| {
                gone.iter()
                    .any(|gone| gone.start <= mark.start && mark.end <= gone.end)
            };
            match (covers(&pair.open), covers(&pair.close)) {
                (true, false) => gone.push(pair.close.clone()),
                (false, true) => gone.push(pair.open.clone()),
                _ => {}
            }
        }
        let view = self.line(first);
        let (at, text) = match view.cell_at(range.start) {
            Some(_) if text.is_empty() && range.start <= view.range.start => {
                (range.start, String::new())
            }
            Some(cell) => {
                let at = range
                    .start
                    .clamp(view.cells[cell].start, view.cells[cell].room);
                let line = buffer.slice(view.range.start..at);
                (at, in_cell(&line, text))
            }
            None => (range.start, text.to_owned()),
        };
        // It may have started inside a mark that goes.
        let around = gone
            .iter()
            .find(|gone| gone.start < at && at < gone.end && gone.start < range.start);
        let at = around.map_or(at, |gone| gone.start);
        gone.sort_by_key(|gone| (gone.start, gone.end));
        let mut edits = Edits::new(self);
        let mut written = false;
        let mut end = 0;
        for gone in gone {
            if !written && gone.start >= at {
                edits.push(at..at, text.clone());
                written = true;
            }
            let rest = gone.start.max(end)..gone.end.max(end);
            end = rest.end;
            edits.push(rest, String::new());
        }
        if !written {
            edits.push(at..at, text.clone());
        }
        let mut change = edits.done(Selection::caret(at));
        let end = change.selection.head;
        change.landed = end - text.len()..end;
        Some(change)
    }

    // Moving from cell to cell.

    fn cell_place(&self, number: usize, cell: usize) -> Change {
        let view = self.line(number);
        let cell = view.cells.get(cell).or(view.cells.last());
        Change::caret(cell.map_or(view.range.end, |cell| cell.words))
    }

    /// The line of a row of the table that `place` is in.
    fn line_of_row(&self, place: &Place, row: usize) -> usize {
        // The line under the first row is between it and the others.
        place.number - place.row - usize::from(place.row > 0) + row + usize::from(row > 0)
    }

    /// Tab, and Shift-Tab. After the last cell comes a new row.
    pub(crate) fn next_cell(&self, at: usize, back: bool) -> Option<Change> {
        let place = self.place_in_table(at)?;
        let table = &self.marks.tables[place.table];
        let Place {
            ref view,
            number,
            row,
            cell,
            ..
        } = place;
        Some(if back {
            match (cell, row) {
                (0, 0) => Change::caret(at),
                (0, _) => self.cell_place(self.line_of_row(&place, row - 1), usize::MAX),
                _ => self.cell_place(number, cell - 1),
            }
        } else if cell + 1 < view.cells.len() {
            self.cell_place(number, cell + 1)
        } else if view.cells.len() < table.aligns.len() {
            // A row can be written with fewer cells than it has.
            let end = view.range.end;
            let closed = self
                .buffer
                .slice(view.range.clone())
                .trim_end()
                .ends_with('|');
            let text = if closed { "  |" } else { " |  |" };
            let mut change = Change::plain(end..end, text);
            change.selection = Selection::caret(change.landed.end - 2);
            change
        } else if row + 1 < table.rows.len() {
            self.cell_place(self.line_of_row(&place, row + 1), 0)
        } else {
            self.add_row(&place, self.line_of_table_end(&place))
        })
    }

    fn line_of_table_end(&self, place: &Place) -> usize {
        let table = &self.marks.tables[place.table];
        self.buffer.line_of(self.buffer.snap(table.range.end))
    }

    /// An empty row under a line of the table.
    fn add_row(&self, place: &Place, number: usize) -> Change {
        let table = &self.marks.tables[place.table];
        let end = self.buffer.line_range(number).end;
        let ending = self.buffer.line_ending().as_str();
        let before = self.before_row(place);
        let cells = "  |".repeat(table.aligns.len());
        let mut change = Change::plain(end..end, &format!("{ending}{before}|{cells}"));
        change.selection = Selection::caret(end + ending.len() + before.len() + 2);
        change
    }

    /// Quote marks and spaces, in front of every row.
    fn before_row(&self, place: &Place) -> String {
        let row = &self.marks.tables[place.table].rows[place.row];
        self.buffer
            .slice(place.view.range.start..row.range.start)
            .into_owned()
    }

    /// Return: down to the next row, and out of the table after the last.
    pub(crate) fn new_line_in_table(&self, at: usize) -> Option<Change> {
        let place = self.place_in_table(at)?;
        let table = &self.marks.tables[place.table];
        if place.row + 1 < table.rows.len() {
            let below = self.line_of_row(&place, place.row + 1);
            return Some(self.cell_place(below, place.cell));
        }
        if place.row == 0 {
            return Some(self.add_row(&place, self.line_of_table_end(&place)));
        }
        let line = place.view.range.clone();
        if is_empty(&place.view) {
            // As an empty item ends a list.
            return Some(Change::plain(line, ""));
        }
        Some(if place.number + 1 < self.buffer.line_count() {
            Change::caret(self.buffer.line_start(place.number + 1))
        } else {
            let ending = self.buffer.line_ending().as_str();
            Change::plain(line.end..line.end, ending)
        })
    }

    // Deleting.

    pub(crate) fn backspace_by_table(&self, at: usize) -> Option<Change> {
        let buffer = self.buffer;
        let back = || Some(Change::caret(self.previous(at)));
        if let Some(place) = self.place_in_table(at) {
            if at > place.view.cells[place.cell].start {
                return None;
            }
            let table = &self.marks.tables[place.table];
            if place.cell == 0 && is_empty(&place.view) {
                if place.row > 0 {
                    let above = buffer.line_range(place.number - 1).end;
                    let mut change = Change::plain(above..place.view.range.end, "");
                    change.selection = Selection::caret(self.previous(at));
                    return Some(change);
                }
                let mut cells = table.rows.iter().flat_map(|row| &row.cells);
                if cells.all(|cell| cell.start == cell.words) {
                    return Some(Change::plain(table.range.clone(), ""));
                }
            }
            return back();
        }
        let number = buffer.line_of(at);
        let view = self.line(number);
        if number == 0 || at > view.lead.end || view.lead.end > view.range.start {
            return None;
        }
        if self.is_table(number - 1) {
            let next = number + 1;
            if !self.is_blank(number) || next < buffer.line_count() && !self.is_blank(next) {
                return back();
            }
            let mut change = Change::plain(buffer.line_range(number - 1).end..view.range.end, "");
            change.selection = Selection::caret(self.previous(at));
            return Some(change);
        }
        let parts = number > 1 && self.is_blank(number - 1) && self.is_table(number - 2);
        if parts && !self.is_blank(number) {
            return back();
        }
        None
    }

    pub(crate) fn delete_by_table(&self, at: usize) -> Option<Change> {
        let buffer = self.buffer;
        let stay = Some(Change::caret(at));
        if let Some(place) = self.place_in_table(at) {
            let cell = &place.view.cells[place.cell];
            return if self.settle(at) >= self.settle(cell.words) {
                stay
            } else {
                None
            };
        }
        let number = buffer.line_of(at);
        let next = number + 1;
        if next >= buffer.line_count()
            || self.settle(at) != self.settle(buffer.line_range(number).end)
        {
            return None;
        }
        let blank = self.is_blank(number);
        if self.is_table(next) {
            if blank && (number == 0 || self.is_blank(number - 1)) {
                return Some(Change::plain(buffer.full_line(number), ""));
            }
            return stay;
        }
        if blank && number > 0 && self.is_table(number - 1) && !self.is_blank(next) {
            return stay;
        }
        None
    }

    // Rows and columns.

    pub fn edit_table(&self, selection: Selection, edit: TableEdit) -> Option<Change> {
        let place = self.place_in_table(selection.head)?;
        let buffer = self.buffer;
        let table = &self.marks.tables[place.table];
        let delete_table = || {
            let line = buffer.line_start(buffer.line_of(table.range.start));
            Change::plain(line..table.range.end, "")
        };
        let first = self.line_of_row(&place, 0);
        let last = self.line_of_table_end(&place);
        Some(match edit {
            TableEdit::RowAbove if place.row > 0 => self.add_row(&place, place.number - 1),
            TableEdit::RowAbove | TableEdit::RowBelow => {
                let under = usize::from(place.row == 0);
                self.add_row(&place, place.number + under)
            }
            TableEdit::DeleteTable => delete_table(),
            TableEdit::DeleteRow if place.row > 0 => {
                let above = buffer.line_range(place.number - 1).end;
                let mut change = Change::plain(above..place.view.range.end, "");
                let row = if place.row + 1 < table.rows.len() {
                    // The next one takes its place.
                    let next = &table.rows[place.row + 1];
                    let cell = next.cells.get(place.cell).or(next.cells.last())?;
                    cell.words - (place.view.range.end - above)
                } else {
                    let number = self.line_of_row(&place, place.row - 1);
                    self.cell_place(number, place.cell).selection.head
                };
                change.selection = Selection::caret(row);
                change
            }
            TableEdit::DeleteRow if table.rows.len() == 1 => delete_table(),
            TableEdit::DeleteRow => {
                // The names of the columns go, and the next row has them.
                let ending = buffer.line_ending().as_str();
                let line = |number| buffer.slice(buffer.line_range(number)).into_owned();
                let start = buffer.line_start(first);
                let end = buffer.line_range(first + 2).end;
                let text = format!("{}{ending}{}", line(first + 2), line(first + 1));
                let mut change = Change::plain(start..end, &text);
                let next = &table.rows[1];
                let cell = next.cells.get(place.cell).or(next.cells.last())?;
                let into = cell.words - buffer.line_start(first + 2);
                change.selection = Selection::caret(start + into);
                change
            }
            TableEdit::DeleteColumn if table.aligns.len() <= 1 => delete_table(),
            TableEdit::DeleteColumn => {
                let mut edits = Edits::new(self);
                for number in first..=last {
                    if let Some(range) = self.column(number, first + 1, table, place.cell) {
                        edits.push(range, String::new());
                    }
                }
                let mut change = edits.done(selection);
                let cell = place.cell.min(table.aligns.len() - 2);
                change.selection = self.after_columns(&place, &change, first, cell);
                change
            }
            TableEdit::ColumnBefore | TableEdit::ColumnAfter => {
                let after = edit == TableEdit::ColumnAfter;
                let mut edits = Edits::new(self);
                for number in first..=last {
                    let Some(raw) = self.column(number, first + 1, table, place.cell) else {
                        continue;
                    };
                    let new = if number == first + 1 { " --- " } else { "  " };
                    let line = buffer.line_range(number);
                    let closed = |at: usize| at < line.end && buffer.slice(at..at + 1) == "|";
                    if after && place.cell == 0 && raw.end > raw.start && closed(raw.end - 1) {
                        edits.push(raw.end..raw.end, format!("{new}|"));
                    } else if after {
                        let text = if closed(raw.end) {
                            format!("|{new}")
                        } else {
                            format!(" |{new}|")
                        };
                        edits.push(raw.end..raw.end, text);
                    } else if place.cell == 0 {
                        // Before the first word there may be no bar.
                        let bar = raw.start > line.start && closed(raw.start - 1);
                        let front = if bar { "" } else { "|" };
                        edits.push(raw.start..raw.start, format!("{front}{new}|"));
                    } else {
                        edits.push(raw.start..raw.start, format!("|{new}"));
                    }
                }
                let mut change = edits.done(selection);
                change.selection =
                    self.after_columns(&place, &change, first, place.cell + usize::from(after));
                change
            }
            TableEdit::Align(align) => {
                let under = buffer.slice(table.under.clone());
                let parts = cells(&under, table.under.start);
                let cell = parts.get(place.cell)?;
                let mut edits = Edits::new(self);
                let text = match align {
                    Align::Left => "---",
                    Align::Center => ":-:",
                    Align::Right => "--:",
                };
                edits.push(cell.start..cell.words, text.into());
                edits.done(selection)
            }
        })
    }

    /// Where the caret goes once columns have changed: into one of the cells of
    /// the row it was in.
    fn after_columns(
        &self,
        place: &Place,
        change: &Change,
        first: usize,
        cell: usize,
    ) -> Selection {
        let start = self.buffer.line_start(first);
        let before = self.buffer.slice(start..change.range.start.max(start));
        let end = self.buffer.line_range(self.line_of_table_end(place)).end;
        let rest = self
            .buffer
            .slice(change.range.end..end.max(change.range.end));
        let text = format!("{before}{}{rest}", change.text);
        let mut at = 0;
        for (ix, line) in text.split_inclusive('\n').enumerate() {
            if first + ix == place.number {
                let quotes = self.before_row(place).len();
                let row = line.trim_end_matches(['\r', '\n']);
                let cells = cells(&row[quotes.min(row.len())..], start + at + quotes);
                if let Some(cell) = cells.get(cell) {
                    return Selection::caret(cell.words);
                }
            }
            at += line.len();
        }
        change.selection
    }

    /// A cell of one line of a table with one of its bars, so that the others are
    /// still parted by one when it goes.
    fn column(
        &self,
        number: usize,
        under: usize,
        table: &Table,
        column: usize,
    ) -> Option<Range<usize>> {
        let line = self.buffer.line_range(number);
        let text = self.buffer.slice(line.clone());
        let start = if number == under {
            table.under.start + quotes_of(&text)
        } else {
            let row = table
                .rows
                .iter()
                .find(|row| line.start <= row.range.start)?;
            row.range.start
        };
        let row = &text[start - line.start..];
        let cells = cells(row, start);
        let cell = cells.get(column)?;
        let bar_after = |at: usize| {
            let rest = &text[at - line.start..];
            rest.find('|').map_or(line.end, |bar| at + bar)
        };
        let end = bar_after(cell.words);
        Some(match column.checked_sub(1) {
            Some(before) => bar_after(cells[before].words)..end,
            None => {
                let bar = row.trim_start().starts_with('|');
                let blank = row.len() - row.trim_start().len();
                let from = start + blank + usize::from(bar);
                from..(end + 1).min(line.end)
            }
        })
    }
}

/// The quote marks in front of a line.
fn quotes_of(text: &str) -> usize {
    text.len() - text.trim_start_matches([' ', '\t', '>']).len()
}

fn is_empty(view: &LineView) -> bool {
    view.cells.iter().all(|cell| cell.start == cell.words)
}

/// Text as it can stand in a cell after what is there: on one line, and with no
/// bar that would end it.
fn in_cell(before: &str, text: &str) -> String {
    let slashes = before.len() - before.trim_end_matches('\\').len();
    let mut slash = slashes % 2 == 1;
    let mut out = String::with_capacity(text.len());
    for letter in text.trim_end_matches(['\r', '\n']).chars() {
        match letter {
            '\r' => continue,
            '\n' => out.push(' '),
            '|' if !slash => out += "\\|",
            letter => out.push(letter),
        }
        slash = letter == '\\' && !slash;
    }
    out
}

#[cfg(test)]
#[path = "table_tests.rs"]
mod tests;
