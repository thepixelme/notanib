//! One line of the note, shaped and wrapped, and where each caret position in
//! it falls.
//!
//! GPUI reports a glyph's position but not positions inside a glyph, and a wrap
//! boundary belongs to two rows. This works out both.
//!
//! A list item is shaped in two parts, its marker and its words, so that the
//! rows it wraps to line up under the first word.

use gpui::{Pixels, SharedString, WrappedLine, px};
use smallvec::SmallVec;
use std::ops::Range;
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
    /// Its size next to ordinary text. Its rows are as much taller.
    pub scale: f32,
    /// It is part of a block of code.
    pub block: bool,
}

pub struct Line {
    pub number: usize,
    /// The line's first byte in the note.
    pub start: usize,
    pub text: SharedString,
    pub setting: Setting,
    /// A list marker or the space that indents the line, before the words.
    pub marker: Option<WrappedLine>,
    /// Where the words start, in every row.
    pub indent: Pixels,
    pub words: WrappedLine,
    pub rows: SmallVec<[Row; 4]>,
}

/// A caret stop: a byte within the line and its distance from the row's start.
type Stop = (usize, Pixels);

impl Line {
    pub fn new(
        number: usize,
        start: usize,
        text: SharedString,
        setting: Setting,
        marker: Option<WrappedLine>,
        words: WrappedLine,
    ) -> Self {
        let skip = marker.as_ref().map_or(0, |marker| marker.len());
        let indent = marker
            .as_ref()
            .map_or(px(0.), |marker| marker.unwrapped_layout.width);
        let mut rows = SmallVec::new();
        let mut from = (0, px(0.));
        for boundary in words.wrap_boundaries() {
            let glyph = &words.runs()[boundary.run_ix].glyphs[boundary.glyph_ix];
            rows.push(Row {
                range: from.0..skip + glyph.index,
                x: from.1,
            });
            from = (skip + glyph.index, glyph.position.x);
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
            marker,
            indent,
            words,
            rows,
        }
    }

    pub fn end(&self) -> usize {
        self.start + self.text.len()
    }

    /// The height of one of its rows, where ordinary text has `line_height`.
    pub fn row_height(&self, line_height: Pixels) -> Pixels {
        (line_height * self.setting.scale).round()
    }

    pub fn height(&self, line_height: Pixels) -> Pixels {
        self.row_height(line_height) * self.rows.len() as f32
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
        let skip = self.marker.as_ref().map_or(0, |marker| marker.len());
        let mut out = SmallVec::new();
        if row == 0
            && let Some(marker) = &self.marker
        {
            out.extend(stops(marker, 0..skip, px(0.)));
            // The words begin where the marker ends.
            out.pop();
        }
        let words = range.start.max(skip) - skip..range.end - skip;
        out.extend(
            stops(&self.words, words, *x)
                .into_iter()
                .map(|(ix, x)| (skip + ix, self.indent + x)),
        );
        out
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

/// The caret stops of a part of `shaped` whose first glyph is at `x`.
fn stops(shaped: &WrappedLine, range: Range<usize>, x: Pixels) -> SmallVec<[Stop; 64]> {
    let mut glyphs = shaped
        .runs()
        .iter()
        .flat_map(|run| run.glyphs.iter())
        .map(|glyph| (glyph.index, glyph.position.x))
        .skip_while(|(ix, _)| *ix < range.start)
        .peekable();
    let end = (shaped.len(), shaped.unwrapped_layout.width);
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
