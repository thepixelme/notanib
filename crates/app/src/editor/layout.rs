//! One line of the note, shaped and wrapped, and where each caret position in
//! it falls.
//!
//! GPUI reports a glyph's position but not positions inside a glyph, and a wrap
//! boundary belongs to two rows. This works out both.
//!
//! A list item is shaped in two parts, its marker and its words, so that the
//! rows it wraps to line up under the first word.
//!
//! In the formatted view some of a line's text isn't drawn. Everything a line
//! answers is still a place in the note; only this file knows both.

use super::part::Part;
use gpui::{Pixels, SharedString, px};
use notanib_core::formatted::Hidden;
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
        let mut rows = SmallVec::new();
        let mut from = (0, px(0.));
        for (ix, x) in &words.breaks {
            rows.push(Row {
                range: from.0..skip + ix,
                x: from.1,
            });
            from = (skip + ix, *x);
        }
        rows.push(Row {
            range: from.0..text.len(),
            x: from.1,
        });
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
        let mut rows = SmallVec::new();
        let mut from = (0, px(0.));
        for (ix, x) in &words.breaks {
            let at = formatted.hidden.in_file(*ix);
            rows.push(Row {
                range: from.0..at,
                x: from.1,
            });
            from = (at, *x);
        }
        rows.push(Row {
            range: from.0..text.len(),
            x: from.1,
        });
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
        }
    }

    /// The text of a row, as it is drawn.
    pub fn shown(&self, row: usize) -> &str {
        let range = self.rows[row].range.clone();
        match &self.formatted {
            Some(formatted) => {
                let hidden = &formatted.hidden;
                &self.words.text[hidden.on_page(range.start)..hidden.on_page(range.end)]
            }
            None => &self.text[range],
        }
    }

    /// How far into the text of its row a place is.
    pub fn shown_before(&self, offset: usize, row: usize) -> usize {
        let ix = offset.saturating_sub(self.start);
        let first = self.rows[row].range.start;
        match &self.formatted {
            Some(formatted) => {
                let hidden = &formatted.hidden;
                hidden.on_page(ix).saturating_sub(hidden.on_page(first))
            }
            None => ix.saturating_sub(first),
        }
    }

    /// The place some way into the text of a row.
    pub fn offset_after(&self, into: usize, row: usize) -> usize {
        let first = self.rows[row].range.start;
        self.start
            + match &self.formatted {
                Some(Formatted { hidden, .. }) => hidden.in_file(hidden.on_page(first) + into),
                None => first + into,
            }
    }

    pub fn end(&self) -> usize {
        self.start + self.text.len()
    }

    pub fn height(&self) -> Pixels {
        self.top_of(self.rows.len()) + self.tail
    }

    /// How far down the line a row starts.
    pub fn top_of(&self, row: usize) -> Pixels {
        self.lead + self.row_height * row as f32
    }

    /// The row holding `offset`. At a wrap, `upstream` picks the end of the
    /// earlier row over the start of the later one.
    pub fn row_of(&self, offset: usize, upstream: bool) -> usize {
        let ix = offset.saturating_sub(self.start);
        self.rows
            .iter()
            .position(|row| ix < row.range.end || (upstream && ix == row.range.end))
            .unwrap_or(self.rows.len() - 1)
    }

    /// The caret stops of a row, one for each grapheme and one for its end.
    fn stops(&self, row: usize) -> SmallVec<[Stop; 64]> {
        let Row { range, x } = &self.rows[row];
        if let Some(Formatted { hidden, .. }) = &self.formatted {
            let words = hidden.on_page(range.start)..hidden.on_page(range.end);
            return stops(&self.words, words, *x)
                .into_iter()
                .map(|(ix, x)| (hidden.in_file(ix), (self.indent + x).min(self.edge)))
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
        let wraps = row + 1 < self.rows.len();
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
        match &self.formatted {
            Some(Formatted { hidden, .. }) => self.start + hidden.letter(hidden.on_page(ix)),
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
