//! One line of the note, shaped and wrapped, and where each caret position in
//! it falls.
//!
//! GPUI reports a glyph's position but not positions inside a glyph, and a wrap
//! boundary belongs to two rows. This works out both.
//!
//! A list item is shaped in two parts, its marker and its words, so that the
//! rows it wraps to line up under the first word.
//!
//! A row of a table has the words of each cell beside each other, each wrapped in
//! its own column. Its rows are those of every cell in turn.
//!
//! In the formatted view some of a line's text isn't drawn. Everything a line
//! answers is still a place in the note; only this file knows both.

use super::part::Part;
use gpui::{Pixels, SharedString, Size, px};
use notanib_core::formatted::Hidden;
use notanib_core::markdown::Align;
use smallvec::SmallVec;
use std::ops::Range;
use std::rc::Rc;
use unicode_segmentation::UnicodeSegmentation;

/// A row on screen. A long line has several.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// Bytes within the line.
    pub range: Range<usize>,
    /// Where the row starts in the unwrapped words.
    x: Pixels,
    /// How many rows are above it in its line. Cells are beside each other.
    pub level: usize,
    /// The cell it is in.
    pub cell: usize,
    /// It is the last of its line, or of its cell.
    pub ends: bool,
    /// How far it is moved right, in a column that isn't set to the left.
    shift: Pixels,
}

/// The words between two bars of a table.
pub struct Cell {
    pub words: Rc<Part>,
    pub hidden: Hidden,
    /// Within the line.
    pub range: Range<usize>,
    /// Where its words can start, and where they have to end.
    pub left: Pixels,
    pub right: Pixels,
    pub align: Align,
}

/// What a line has to do with the lines drawn around the cells of a table.
#[derive(Clone)]
pub struct Grid {
    pub table: usize,
    /// The left edge of the table, and the right one of each column.
    pub edges: Rc<[Pixels]>,
    /// Which row it is. None for the line that parts the first from the others.
    pub row: Option<usize>,
}

/// How a line is set, from what it is in Markdown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Setting {
    /// Its size next to ordinary text.
    pub scale: f32,
    /// It is part of a block of code.
    pub block: bool,
    /// How many quotes it is in.
    pub quote: usize,
    /// One of them is a box, which says why it stands out.
    pub boxed: bool,
    /// It is a line across the page, which is drawn after its dashes where those
    /// are shown.
    pub ruled: bool,
    /// Space above it, next to the height of an ordinary row.
    pub lead: f32,
    /// Space below it, in the same measure. Less than none for a blank line,
    /// which parts paragraphs and doesn't need a whole row to do it.
    pub tail: f32,
}

/// What is drawn for a line's marks in the formatted view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sign {
    /// A list's bullet, and how deep the list is.
    Bullet(usize),
    /// A task, and whether it is done.
    Task(bool),
    /// A line across the page.
    Rule,
    /// A picture of this size.
    Picture(Size<Pixels>),
}

/// How the formatted view shows a line.
pub struct Formatted {
    pub hidden: Hidden,
    pub sign: Option<Sign>,
    /// What a screen reader says before the words.
    pub spoken: Option<SharedString>,
}

pub struct Line {
    pub number: usize,
    /// The line's first byte in the note.
    pub start: usize,
    pub text: SharedString,
    pub setting: Setting,
    pub row_height: Pixels,
    /// Space above the first row, and below the last.
    pub lead: Pixels,
    pub tail: Pixels,
    /// A heading's marks, a list marker or the space that indents the line,
    /// before the words.
    pub marker: Option<Rc<Part>>,
    /// Where the marker starts. Left of the column for one that hangs there.
    pub marker_x: Pixels,
    /// Where the words start, in every row.
    pub indent: Pixels,
    pub words: Rc<Part>,
    /// How far right the caret goes. A space at the end of a row can hang over
    /// the edge of the column, and the caret stays there with the words.
    pub edge: Pixels,
    pub rows: SmallVec<[Row; 4]>,
    pub formatted: Option<Formatted>,
    pub cells: Vec<Cell>,
    pub grid: Option<Grid>,
}

/// A caret stop: a byte within the line and its distance from the row's start.
type Stop = (usize, Pixels);

impl Line {
    #[expect(clippy::too_many_arguments)]
    pub fn new(
        number: usize,
        start: usize,
        text: SharedString,
        setting: Setting,
        row_height: Pixels,
        (lead, tail): (Pixels, Pixels),
        marker: Option<Rc<Part>>,
        hang: bool,
        words: Rc<Part>,
        edge: Pixels,
    ) -> Self {
        let skip = marker.as_ref().map_or(0, |marker| marker.text.len());
        let width = marker.as_ref().map_or(px(0.), |marker| marker.layout.width);
        let (marker_x, indent) = if hang {
            (-width, px(0.))
        } else {
            (px(0.), width)
        };
        let rows = rows(&words, 0..text.len(), 0, |ix| skip + ix).collect();
        Self {
            number,
            start,
            text,
            setting,
            row_height,
            lead,
            tail,
            marker,
            marker_x,
            indent,
            words,
            edge,
            rows,
            formatted: None,
            cells: Vec::new(),
            grid: None,
        }
    }

    /// A line in the formatted view. Its marker isn't part of the text.
    #[expect(clippy::too_many_arguments)]
    pub fn formatted(
        number: usize,
        start: usize,
        text: SharedString,
        setting: Setting,
        row_height: Pixels,
        (lead, tail): (Pixels, Pixels),
        marker: Option<(Rc<Part>, Pixels)>,
        indent: Pixels,
        words: Rc<Part>,
        edge: Pixels,
        formatted: Formatted,
    ) -> Self {
        let hidden = &formatted.hidden;
        let rows = rows(&words, 0..text.len(), 0, |ix| hidden.in_file(ix)).collect();
        let (marker, marker_x) = marker.map_or((None, px(0.)), |(part, x)| (Some(part), x));
        Self {
            number,
            start,
            text,
            setting,
            row_height,
            lead,
            tail,
            marker,
            marker_x,
            indent,
            words,
            edge,
            rows,
            formatted: Some(formatted),
            cells: Vec::new(),
            grid: None,
        }
    }

    /// Makes it a row of a table. There is at least one cell.
    pub fn with_cells(mut self, cells: Vec<Cell>, grid: Grid) -> Self {
        self.rows.clear();
        for (ix, cell) in cells.iter().enumerate() {
            let to_file = |at| cell.hidden.in_file(at);
            self.rows
                .extend(rows(&cell.words, cell.range.clone(), ix, to_file));
        }
        self.cells = cells;
        for row in 0..self.rows.len() {
            let cell = &self.cells[self.rows[row].cell];
            let share = match cell.align {
                Align::Left => continue,
                Align::Center => 0.5,
                Align::Right => 1.,
            };
            // A space at its end isn't seen, so it doesn't count.
            let seen = self.shown(row).trim_end().len();
            let stops = self.stops(row);
            let right = stops
                .iter()
                .find(|(ix, _)| {
                    let from = cell.hidden.on_page(self.rows[row].range.start);
                    cell.hidden.on_page(*ix) >= from + seen
                })
                .map_or(cell.left, |(_, x)| *x);
            let shift = ((cell.right - right) * share).max(px(0.));
            self.rows[row].shift = shift;
        }
        self.grid = Some(grid);
        self
    }

    /// What a row is part of: the text that is drawn, what of the line isn't, and
    /// where it starts and has to end.
    fn part_of(&self, row: usize) -> (&Part, Option<&Hidden>, Pixels, Pixels) {
        match self.cells.get(self.rows[row].cell) {
            Some(cell) => (&cell.words, Some(&cell.hidden), cell.left, cell.right),
            None => {
                let hidden = self.formatted.as_ref().map(|line| &line.hidden);
                (&self.words, hidden, self.indent, self.edge)
            }
        }
    }

    /// How far each row of a cell is moved.
    pub fn shifts(&self, cell: usize) -> SmallVec<[Pixels; 4]> {
        let rows = self.rows.iter().filter(|row| row.cell == cell);
        rows.map(|row| row.shift).collect()
    }

    /// The row to go on in when coming from another line, at `x`.
    pub fn row_beside(&self, x: Pixels, from_above: bool) -> usize {
        let cell = self.cell_beside(x);
        let mut rows = (0..self.rows.len()).filter(|row| self.rows[*row].cell == cell);
        let row = if from_above {
            rows.next()
        } else {
            rows.next_back()
        };
        row.unwrap_or(0)
    }

    fn cell_beside(&self, x: Pixels) -> usize {
        let Some(grid) = &self.grid else { return 0 };
        let cells = self.cells.len().saturating_sub(1);
        let edges = grid.edges.iter().skip(1);
        edges.take_while(|edge| **edge <= x).count().min(cells)
    }

    /// The row at a place in the line, from its left and its top.
    pub fn row_at(&self, x: Pixels, y: Pixels) -> usize {
        let level = ((y - self.lead).max(px(0.)) / self.row_height) as usize;
        let first = self.row_beside(x, true);
        first + level.min(self.row_beside(x, false) - first)
    }

    /// The text of a row, as it is drawn.
    pub fn shown(&self, row: usize) -> &str {
        let range = self.rows[row].range.clone();
        match self.part_of(row) {
            (words, Some(hidden), ..) => {
                &words.text[hidden.on_page(range.start)..hidden.on_page(range.end)]
            }
            _ => &self.text[range],
        }
    }

    /// How far into the text of its row a place is.
    pub fn shown_before(&self, offset: usize, row: usize) -> usize {
        let ix = offset.saturating_sub(self.start);
        let first = self.rows[row].range.start;
        match self.part_of(row).1 {
            Some(hidden) => hidden.on_page(ix).saturating_sub(hidden.on_page(first)),
            None => ix.saturating_sub(first),
        }
    }

    /// The place some way into the text of a row.
    pub fn offset_after(&self, into: usize, row: usize) -> usize {
        let first = self.rows[row].range.start;
        self.start
            + match self.part_of(row).1 {
                Some(hidden) => hidden.in_file(hidden.on_page(first) + into),
                None => first + into,
            }
    }

    pub fn end(&self) -> usize {
        self.start + self.text.len()
    }

    pub fn height(&self) -> Pixels {
        let levels = self.rows.iter().map(|row| row.level + 1).max();
        self.lead + self.row_height * levels.unwrap_or(1) as f32 + self.tail
    }

    /// How far down the line a row starts.
    pub fn top_of(&self, row: usize) -> Pixels {
        let level = self.rows.get(row).map_or(row, |row| row.level);
        self.lead + self.row_height * level as f32
    }

    /// The row holding `offset`. At a wrap, `upstream` picks the end of the
    /// earlier row over the start of the later one.
    pub fn row_of(&self, offset: usize, upstream: bool) -> usize {
        let ix = offset.saturating_sub(self.start);
        self.rows
            .iter()
            .position(|row| ix < row.range.end || (upstream || row.ends) && ix == row.range.end)
            .unwrap_or(self.rows.len() - 1)
    }

    /// The caret stops of a row, one for each grapheme and one for its end.
    fn stops(&self, row: usize) -> SmallVec<[Stop; 64]> {
        let Row {
            range, x, shift, ..
        } = &self.rows[row];
        if let (part, Some(hidden), left, edge) = self.part_of(row) {
            let words = hidden.on_page(range.start)..hidden.on_page(range.end);
            let left = left + *shift;
            return stops(part, words, *x)
                .into_iter()
                .map(|(ix, x)| (hidden.in_file(ix), (left + x).min(edge)))
                .collect();
        }
        let skip = self.marker.as_ref().map_or(0, |marker| marker.text.len());
        let mut out = SmallVec::new();
        if row == 0
            && let Some(marker) = &self.marker
        {
            out.extend(stops(marker, 0..skip, -self.marker_x));
            // The words begin where the marker ends.
            out.pop();
        }
        let words = range.start.max(skip) - skip..range.end - skip;
        out.extend(
            stops(&self.words, words, *x)
                .into_iter()
                .map(|(ix, x)| (skip + ix, (self.indent + x).min(self.edge))),
        );
        out
    }

    /// Where each character of a row starts, and where the last one ends.
    pub fn places(&self, row: usize) -> Vec<Pixels> {
        self.stops(row).iter().map(|(_, x)| *x).collect()
    }

    pub fn x_of(&self, offset: usize, row: usize) -> Pixels {
        let ix = offset.saturating_sub(self.start);
        let stops = self.stops(row);
        stops
            .iter()
            .take_while(|(stop, _)| *stop <= ix)
            .last()
            // Among the marks before the words.
            .or(stops.first())
            .map_or(px(0.), |(_, x)| *x)
    }

    /// The caret offset nearest to `x`, and whether it sits upstream of a wrap.
    pub fn offset_at(&self, row: usize, x: Pixels) -> (usize, bool) {
        let ix = self
            .stops(row)
            .iter()
            .min_by_key(|(_, stop)| (*stop - x).abs())
            .map_or(0, |(ix, _)| *ix);
        let wraps = !self.rows[row].ends;
        (self.start + ix, wraps && ix == self.rows[row].range.end)
    }

    /// The character under `x`, for a double-click, which must not round over
    /// to the next word.
    pub fn character_at(&self, row: usize, x: Pixels) -> usize {
        let stops = self.stops(row);
        let ix = stops
            .iter()
            .take(stops.len().saturating_sub(1).max(1))
            .take_while(|(_, stop)| *stop <= x)
            .last()
            .map_or(self.rows[row].range.start, |(ix, _)| *ix);
        match self.part_of(row).1 {
            Some(hidden) => self.start + hidden.letter(hidden.on_page(ix)),
            None => self.start + ix,
        }
    }

    /// The part of `range` that falls in a row, as distances from its start.
    pub fn span_in_row(&self, range: &Range<usize>, row: usize) -> Option<Range<Pixels>> {
        let bounds = &self.rows[row].range;
        let from = range.start.saturating_sub(self.start).max(bounds.start);
        let to = range.end.saturating_sub(self.start).min(bounds.end);
        if range.end < self.start || from > to {
            return None;
        }
        Some(self.x_of(self.start + from, row)..self.x_of(self.start + to, row))
    }
}

/// The rows that some words were wrapped into. `range` is where they are in the
/// line, and `to_line` takes a place in what is drawn there.
fn rows(
    words: &Part,
    range: Range<usize>,
    cell: usize,
    to_line: impl Fn(usize) -> usize,
) -> impl Iterator<Item = Row> {
    let breaks = &words.breaks;
    let Range { start, end } = range;
    let place = move |level: usize| {
        let at = level.checked_sub(1).map(|before| breaks[before]);
        at.map_or((start, px(0.)), |(ix, x)| (to_line(ix), x))
    };
    (0..=breaks.len()).map(move |level| {
        let ends = level == breaks.len();
        let (start, x) = place(level);
        Row {
            range: start..if ends { end } else { place(level + 1).0 },
            x,
            level,
            cell,
            ends,
            shift: px(0.),
        }
    })
}

/// The caret stops of a part of `shaped` whose first glyph is at `x`.
fn stops(shaped: &Part, range: Range<usize>, x: Pixels) -> SmallVec<[Stop; 64]> {
    let mut glyphs = shaped
        .layout
        .runs
        .iter()
        .flat_map(|run| run.glyphs.iter())
        .map(|glyph| (glyph.index, glyph.position.x))
        .skip_while(|(ix, _)| *ix < range.start)
        .peekable();
    let end = (shaped.text.len(), shaped.layout.width);
    let mut from = (range.start, x);
    let mut to = from;
    let mut stops = SmallVec::new();
    let text = &shaped.text[range.clone()];
    let boundaries = text
        .grapheme_indices(true)
        .map(|(ix, _)| range.start + ix)
        .chain([range.end]);
    for ix in boundaries {
        while to.0 <= ix {
            from = to;
            // Marks drawn over a letter are glyphs too. Only a glyph that
            // starts later text moves the caret on.
            while let Some(next) = glyphs.next_if(|next| next.0 <= from.0) {
                if next.0 == from.0 && next.1 < from.1 {
                    from.1 = next.1;
                }
            }
            to = glyphs.peek().copied().unwrap_or(end);
            if to.0 <= from.0 {
                break;
            }
        }
        // One glyph can stand for several letters, as in "fi". Share its
        // width between them.
        let at = if ix > from.0 && to.0 > from.0 {
            let count =
                |range: Range<usize>| shaped.text[range].graphemes(true).count().max(1) as f32;
            from.1 + (to.1 - from.1) * (count(from.0..ix) / count(from.0..to.0))
        } else {
            from.1
        };
        stops.push((ix, at - x));
    }
    stops
}
