//! One line of the note, shaped and wrapped, and where each caret position in
//! it falls.
//!
//! GPUI reports a glyph's position but not positions inside a glyph, and a wrap
//! boundary belongs to two rows. This works out both.

use gpui::{Pixels, WrappedLine, px};
use smallvec::SmallVec;
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

/// A row on screen. A long line has several.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// Bytes within the line.
    pub range: Range<usize>,
    /// Where the row starts in the unwrapped line.
    x: Pixels,
}

pub struct Line {
    pub number: usize,
    /// The line's first byte in the note.
    pub start: usize,
    pub shaped: WrappedLine,
    pub rows: SmallVec<[Row; 4]>,
}

/// A caret stop: a byte within the line and its distance from the row's start.
type Stop = (usize, Pixels);

impl Line {
    pub fn new(number: usize, start: usize, shaped: WrappedLine) -> Self {
        let mut rows = SmallVec::new();
        let mut from = (0, px(0.));
        for boundary in shaped.wrap_boundaries() {
            let glyph = &shaped.runs()[boundary.run_ix].glyphs[boundary.glyph_ix];
            rows.push(Row {
                range: from.0..glyph.index,
                x: from.1,
            });
            from = (glyph.index, glyph.position.x);
        }
        rows.push(Row {
            range: from.0..shaped.len(),
            x: from.1,
        });
        Self {
            number,
            start,
            shaped,
            rows,
        }
    }

    pub fn end(&self) -> usize {
        self.start + self.shaped.len()
    }

    pub fn height(&self, line_height: Pixels) -> Pixels {
        line_height * self.rows.len() as f32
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
        let row = &self.rows[row];
        let mut glyphs = self
            .shaped
            .runs()
            .iter()
            .flat_map(|run| run.glyphs.iter())
            .map(|glyph| (glyph.index, glyph.position.x))
            .skip_while(|(ix, _)| *ix < row.range.start)
            .peekable();
        let end = (self.shaped.len(), self.shaped.unwrapped_layout.width);
        let mut from = (row.range.start, row.x);
        let mut to = from;
        let mut stops = SmallVec::new();
        let text = &self.shaped.text[row.range.clone()];
        let boundaries = text
            .grapheme_indices(true)
            .map(|(ix, _)| row.range.start + ix)
            .chain([row.range.end]);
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
            let x = if ix > from.0 && to.0 > from.0 {
                let count = |range: Range<usize>| {
                    self.shaped.text[range].graphemes(true).count().max(1) as f32
                };
                from.1 + (to.1 - from.1) * (count(from.0..ix) / count(from.0..to.0))
            } else {
                from.1
            };
            stops.push((ix, x - row.x));
        }
        stops
    }

    pub fn x_of(&self, offset: usize, row: usize) -> Pixels {
        let ix = offset.saturating_sub(self.start);
        self.stops(row)
            .iter()
            .take_while(|(stop, _)| *stop <= ix)
            .last()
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
        self.start + ix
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
