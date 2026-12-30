//! A stretch of a line, shaped and cut into rows.
//!
//! GPUI draws a line of text at one size. Code set in the size of the words
//! around it looks larger than they do, so a line that holds both is shaped a
//! piece at a time, each at its own size, and joined on one baseline.

use gpui::{
    App, FontId, GlyphId, LineLayout, Pixels, Point, ShapedGlyphs, ShapedLine, SharedString,
    TextAlign, TextRun, Window, WrappedLine, point, px,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;
use unicode_segmentation::UnicodeSegmentation;

/// The longest line, in bytes, whose letters are set closer. A longer one isn't a
/// title.
const TIGHTEST: usize = 400;

/// The parts of the last frame, so that the next doesn't set again what is still
/// there. Between two frames mostly one line changes, or none.
#[derive(Default)]
pub struct Parts {
    kept: RefCell<HashMap<SharedString, Vec<Kept>>>,
    /// The edges of the columns of each table, by what it says and how it is set.
    tables: RefCell<HashMap<u64, Edges>>,
}

/// Where the columns are, and whether that was asked for since the last frame.
type Edges = (Rc<[Pixels]>, bool);

struct Kept {
    sizes: Sizes,
    wrap: Option<Pixels>,
    part: Rc<Part>,
    /// Asked for since the last frame.
    used: bool,
}

impl Parts {
    /// The longest text kept, in bytes. To know a longer one again takes a while.
    const LONGEST: usize = 4096;
    /// More texts than a screen has. Lines can be asked for without a frame.
    const MOST: usize = 1000;

    pub fn shape(
        &self,
        text: SharedString,
        runs: &[TextRun],
        sizes: &Sizes,
        wrap: Option<Pixels>,
        window: &Window,
    ) -> Rc<Part> {
        let shape = |text| {
            let mut part = Part::shape(text, runs, sizes, wrap, window);
            part.runs = runs.into();
            Rc::new(part)
        };
        if text.len() > Self::LONGEST {
            return shape(text);
        }
        let mut parts = self.kept.borrow_mut();
        let kept = parts.get_mut(&text).and_then(|kept| {
            kept.iter_mut()
                .find(|kept| kept.wrap == wrap && kept.sizes == *sizes && *kept.part.runs == *runs)
        });
        if let Some(kept) = kept {
            kept.used = true;
            return kept.part.clone();
        }
        let part = shape(text.clone());
        if parts.len() >= Self::MOST {
            parts.clear();
        }
        parts.entry(text).or_default().push(Kept {
            sizes: sizes.clone(),
            wrap,
            part: part.clone(),
            used: true,
        });
        part
    }

    /// Lets go of what the frame now shaped had no use for.
    pub fn end_frame(&self) {
        self.kept.borrow_mut().retain(|_, kept| {
            kept.retain_mut(|kept| std::mem::take(&mut kept.used));
            !kept.is_empty()
        });
        self.tables
            .borrow_mut()
            .retain(|_, (_, used)| std::mem::take(used));
    }

    pub fn table(&self, key: u64, measure: impl FnOnce() -> Rc<[Pixels]>) -> Rc<[Pixels]> {
        if let Some((edges, used)) = self.tables.borrow_mut().get_mut(&key) {
            *used = true;
            return edges.clone();
        }
        let edges = measure();
        self.tables.borrow_mut().insert(key, (edges.clone(), true));
        edges
    }
}

/// The sizes text is set in.
#[derive(Clone, PartialEq)]
pub struct Sizes {
    pub words: Pixels,
    pub code: Pixels,
    pub code_family: SharedString,
    /// How much closer together the letters stand than the font has them.
    pub tight: Pixels,
    /// What is small and stands above the line, or below it.
    pub small: Vec<(Range<usize>, Shift)>,
    /// Each row is moved on its own, so it is drawn on its own.
    pub apart: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shift {
    Raised,
    Lowered,
}

/// Raised and lowered letters next to the others: their size, and how far up
/// they go.
const SMALL: f32 = 0.68;
const RAISED: f32 = 0.36;
const LOWERED: f32 = -0.14;

impl Sizes {
    fn of(&self, run: &TextRun) -> Pixels {
        if run.font.family == self.code_family {
            self.code
        } else {
            self.words
        }
    }

    /// The size of the text at a place, and how far up it stands.
    fn at(&self, at: usize, run: &TextRun) -> (Pixels, Pixels) {
        let size = self.of(run);
        let small = self.small.iter().find(|(range, _)| range.contains(&at));
        match small {
            Some((_, Shift::Raised)) => (size * SMALL, size * RAISED),
            Some((_, Shift::Lowered)) => (size * SMALL, size * LOWERED),
            None => (size, px(0.)),
        }
    }
}

pub struct Part {
    pub text: SharedString,
    /// How it was asked to look, if [`Parts`] made it.
    pub runs: Box<[TextRun]>,
    /// Every glyph, on one endless row. For measuring, not for drawing: the
    /// glyphs can be of several sizes.
    pub layout: Arc<LineLayout>,
    /// Where each row after the first starts: a byte, and how far along.
    pub breaks: Vec<(usize, Pixels)>,
    drawing: Drawing,
}

/// Letters beside each other on a row that are alike in everything.
pub struct Stretch {
    pub row: usize,
    /// Which of the runs they are from.
    pub run: usize,
    pub font: FontId,
    pub size: Pixels,
    /// They are pictures of their own colours.
    pub emoji: bool,
    /// How far up from the line they stand.
    pub up: Pixels,
    /// Each with its place, from the start of the row and up from the line, and
    /// what it stands for, in bytes of the text.
    pub letters: Vec<(GlyphId, Point<Pixels>, Range<usize>)>,
    /// Where the last one ends.
    pub right: Pixels,
}

enum Drawing {
    /// All of one size. GPUI wraps and draws it.
    Even(WrappedLine),
    /// Pieces of several sizes, each with its row and its place in it.
    Mixed(Vec<Piece>),
}

#[derive(Clone)]
struct Piece {
    row: usize,
    x: Pixels,
    /// How far up from the line it stands.
    up: Pixels,
    line: ShapedLine,
}

impl Part {
    pub fn shape(
        text: SharedString,
        runs: &[TextRun],
        sizes: &Sizes,
        wrap: Option<Pixels>,
        window: &Window,
    ) -> Self {
        let tight = sizes.tight > px(0.) && text.len() <= TIGHTEST;
        if (tight || sizes.apart || !sizes.small.is_empty())
            && let Some(part) = Self::tight(&text, runs, sizes, wrap, window)
                .or_else(|| Self::mixed(&text, runs, sizes, wrap, window))
        {
            return part;
        }
        let mut size = runs.first().map_or(sizes.words, |run| sizes.of(run));
        if runs.iter().any(|run| sizes.of(run) != size) {
            if let Some(part) = Self::mixed(&text, runs, sizes, wrap, window) {
                return part;
            }
            size = sizes.words;
        }
        let line = shape(text.clone(), size, runs, wrap, window);
        if wrap.is_some_and(|wrap| pushed_by_a_space(&line, &text, wrap))
            && let Some(part) = Self::mixed(&text, runs, sizes, wrap, window)
        {
            return part;
        }
        let breaks = line.wrap_boundaries().iter().map(|boundary| {
            let glyph = &line.runs()[boundary.run_ix].glyphs[boundary.glyph_ix];
            (glyph.index, glyph.position.x)
        });
        Self {
            text,
            runs: Box::default(),
            layout: line.unwrapped_layout.clone(),
            breaks: breaks.collect(),
            drawing: Drawing::Even(line),
        }
    }

    /// A title as most are: of one size, and on one row. Then there is nothing to
    /// cut or join, which [`Self::mixed`] would do again for every frame.
    fn tight(
        text: &SharedString,
        runs: &[TextRun],
        sizes: &Sizes,
        wrap: Option<Pixels>,
        window: &Window,
    ) -> Option<Self> {
        let size = sizes.of(runs.first()?);
        if !sizes.small.is_empty() || runs.iter().any(|run| sizes.of(run) != size) {
            return None;
        }
        let mut line = window
            .text_system()
            .shape_line(text.clone(), size, runs, None);
        let width = line.width() - sizes.tight * text.graphemes(true).count() as f32;
        let glyphs = line.runs.iter().flat_map(|run| run.glyphs.iter());
        if wrap.is_some_and(|wrap| width > wrap) || !glyphs.is_sorted_by_key(|g| g.index) {
            return None;
        }
        tighten(&mut line, sizes.tight);
        Some(Self {
            text: text.clone(),
            runs: Box::default(),
            layout: Arc::clone(&line),
            breaks: Vec::new(),
            drawing: Drawing::Mixed(vec![Piece {
                row: 0,
                x: px(0.),
                up: px(0.),
                line,
            }]),
        })
    }

    /// None if the text runs right to left anywhere, where the order on screen
    /// isn't the order in the note. It is drawn in one size instead.
    fn mixed(
        text: &SharedString,
        runs: &[TextRun],
        sizes: &Sizes,
        wrap: Option<Pixels>,
        window: &Window,
    ) -> Option<Self> {
        let mut layout = LineLayout {
            font_size: sizes.words,
            len: text.len(),
            ..LineLayout::default()
        };
        let tight = if text.len() <= TIGHTEST {
            sizes.tight
        } else {
            px(0.)
        };
        let mut lines = Vec::new();
        let mut at = 0;
        let mut start = 0;
        let placed: Vec<_> = runs
            .iter()
            .map(|run| {
                let place = sizes.at(start, run);
                start += run.len;
                (run.clone(), place)
            })
            .collect();
        for placed in placed.chunk_by(|a, b| a.1 == b.1) {
            let (size, up) = placed[0].1;
            let runs: Vec<TextRun> = placed.iter().map(|(run, _)| run.clone()).collect();
            let end = at + runs.iter().map(|run| run.len).sum::<usize>();
            let piece = SharedString::from(text[at..end].to_owned());
            let mut line = window.text_system().shape_line(piece, size, &runs, None);
            if tight > px(0.) {
                tighten(&mut line, tight);
            }
            for run in &line.runs {
                let mut run = run.clone();
                run.glyphs.translate(at, layout.width);
                layout.runs.push(run);
            }
            let left = layout.width;
            layout.width += line.width();
            lines.push((left, up, line));
            at = end;
        }
        let glyphs = layout.runs.iter().flat_map(|run| run.glyphs.iter());
        let mut glyphs: Vec<_> = glyphs.map(|g| (g.index, g.position.x)).collect();
        if !glyphs.is_sorted_by_key(|(ix, _)| *ix) {
            return None;
        }
        glyphs.dedup_by_key(|(ix, _)| *ix);
        let breaks = match wrap {
            Some(wrap) => breaks(text, &glyphs, layout.width, wrap, runs, window),
            None => Vec::new(),
        };
        let pieces = cut(&lines, &breaks);
        Some(Self {
            text: text.clone(),
            runs: Box::default(),
            layout: Arc::new(layout),
            breaks,
            drawing: Drawing::Mixed(pieces),
        })
    }

    /// Draws every row, with each piece's letters standing on `baseline`, and as
    /// far to the right as `shifts` says.
    /// Every letter where [`Self::paint`] draws it, for drawing it elsewhere.
    pub fn stretches(&self) -> Vec<Stretch> {
        let mut all: Vec<Stretch> = Vec::new();
        let ends: Vec<usize> = self
            .runs
            .iter()
            .scan(0, |end, run| {
                *end += run.len;
                Some(*end)
            })
            .collect();
        let mut add = |row, font, size, up, glyph: &gpui::ShapedGlyph, x, index: usize| {
            let (id, at) = (glyph.id, point(x, glyph.position.y));
            let run = ends.partition_point(|end| *end <= index);
            let run = run.min(ends.len().saturating_sub(1));
            if let Some(last) = all.last_mut().filter(|last| last.row == row) {
                last.right = at.x;
                if (last.run, last.font, last.size, last.up) == (run, font, size, up) {
                    last.letters.push((id, at, index..index));
                    return;
                }
            }
            all.push(Stretch {
                row,
                run,
                font,
                size,
                emoji: glyph.is_emoji,
                up,
                letters: vec![(id, at, index..index)],
                right: at.x,
            });
        };
        match &self.drawing {
            Drawing::Even(line) => {
                let mut breaks = line.wrap_boundaries().iter().peekable();
                let (mut row, mut left) = (0, px(0.));
                for (run_ix, run) in line.runs().iter().enumerate() {
                    for (glyph_ix, glyph) in run.glyphs.iter().enumerate() {
                        let here = |at: &&gpui::WrapBoundary| {
                            (at.run_ix, at.glyph_ix) == (run_ix, glyph_ix)
                        };
                        if breaks.next_if(here).is_some() {
                            (row, left) = (row + 1, glyph.position.x);
                        }
                        let x = glyph.position.x - left;
                        let size = self.layout.font_size;
                        add(row, run.font_id, size, px(0.), glyph, x, glyph.index);
                    }
                }
            }
            Drawing::Mixed(pieces) => {
                // Together they say the text, in its order.
                let mut start = 0;
                for piece in pieces {
                    for run in &piece.line.runs {
                        for glyph in run.glyphs.iter() {
                            let x = piece.x + glyph.position.x;
                            let (size, index) = (piece.line.font_size, start + glyph.index);
                            add(piece.row, run.font_id, size, piece.up, glyph, x, index);
                        }
                    }
                    start += piece.line.len();
                }
            }
        }
        // A letter goes on until the next in the text, which can be to its left.
        let letters = all.iter().flat_map(|stretch| &stretch.letters);
        let mut starts: Vec<usize> = letters.map(|(.., says)| says.start).collect();
        starts.sort_unstable();
        starts.dedup();
        for (.., says) in all.iter_mut().flat_map(|stretch| &mut stretch.letters) {
            let next = starts.partition_point(|start| *start <= says.start);
            says.end = starts.get(next).copied().unwrap_or(self.text.len());
        }
        // The last of a row ends where the row does.
        for ix in 0..all.len() {
            let row = all[ix].row;
            if all.get(ix + 1).is_none_or(|next| next.row != row) {
                let from = row
                    .checked_sub(1)
                    .map_or(px(0.), |before| self.breaks[before].1);
                let to = self
                    .breaks
                    .get(row)
                    .map_or(self.layout.width, |next| next.1);
                all[ix].right = to - from;
            }
        }
        all
    }

    pub fn paint(
        &self,
        origin: Point<Pixels>,
        row_height: Pixels,
        baseline: Pixels,
        shifts: &[Pixels],
        window: &mut Window,
        cx: &mut App,
    ) {
        // GPUI centres text in its row by the height of its own font.
        let shift = |ascent: Pixels, descent: Pixels| {
            baseline - ((row_height - ascent - descent) / 2. + ascent)
        };
        let result = match &self.drawing {
            Drawing::Even(line) => {
                let right = shifts.first().copied().unwrap_or_default();
                let origin = origin + point(right, shift(line.ascent(), line.descent()));
                line.paint(origin, row_height, TextAlign::Left, None, window, cx)
            }
            Drawing::Mixed(pieces) => pieces.iter().try_for_each(|piece| {
                let Piece { row, x, up, line } = piece;
                let y = row_height * *row as f32 + shift(line.ascent, line.descent) - *up;
                let right = shifts.get(*row).copied().unwrap_or_default();
                let origin = origin + point(*x + right, y);
                line.paint(origin, row_height, TextAlign::Left, None, window, cx)
            }),
        };
        if let Err(error) = result {
            log::error!("couldn't draw a line: {error}");
        }
    }
}

/// Moves the letters closer together. GPUI has no letter spacing, so each glyph
/// is given its new place.
fn tighten(line: &mut ShapedLine, by: Pixels) {
    // The places letters start at, unless every byte is one.
    let starts: Option<Vec<usize>> = (!line.text.is_ascii()).then(|| {
        let letters = line.text.grapheme_indices(true);
        letters.map(|(ix, _)| ix).collect()
    });
    let count = starts.as_ref().map_or(line.len, Vec::len);
    let mut layout = LineLayout {
        font_size: line.font_size,
        width: line.width - by * count as f32,
        ascent: line.ascent,
        descent: line.descent,
        runs: line.runs.clone(),
        len: line.len,
    };
    for run in &mut layout.runs {
        let mut glyphs = std::mem::take(&mut run.glyphs).into_vec();
        for glyph in &mut glyphs {
            // What makes up one letter moves together.
            let letter = starts.as_ref().map_or(glyph.index, |starts| {
                let after = starts.partition_point(|start| *start <= glyph.index);
                after.saturating_sub(1)
            });
            glyph.position.x -= by * letter as f32;
        }
        run.glyphs = ShapedGlyphs::from_vec(glyphs);
    }
    **line = Arc::new(layout);
}

fn shape(
    text: SharedString,
    size: Pixels,
    runs: &[TextRun],
    wrap: Option<Pixels>,
    window: &Window,
) -> WrappedLine {
    window
        .text_system()
        .shape_text(text, size, runs, wrap, None)
        .ok()
        .and_then(|mut lines| lines.drain(..).next())
        .unwrap_or_default()
}

/// Whether a word that fits its row was sent to the next one because the space
/// after it doesn't. GPUI does that, so a word being typed would jump away when
/// the space bar is pressed. A space can hang over the edge, where it isn't seen.
fn pushed_by_a_space(line: &WrappedLine, text: &str, wrap: Pixels) -> bool {
    let runs = line.runs();
    let mut spaces = runs
        .iter()
        .flat_map(|run| run.glyphs.iter())
        .filter(|glyph| text.as_bytes()[glyph.index] == b' ')
        .peekable();
    let mut start = px(0.);
    line.wrap_boundaries().iter().any(|boundary| {
        let first = &runs[boundary.run_ix].glyphs[boundary.glyph_ix];
        while spaces.next_if(|space| space.index < first.index).is_some() {}
        let row = std::mem::replace(&mut start, first.position.x);
        spaces
            .peek()
            .is_some_and(|space| space.position.x - row <= wrap)
    })
}

/// Wraps glyphs that GPUI can't, as it would. `glyphs` are in the order of the
/// text, each with its byte and its distance from the start.
fn breaks(
    text: &str,
    glyphs: &[(usize, Pixels)],
    width: Pixels,
    wrap: Pixels,
    runs: &[TextRun],
    window: &Window,
) -> Vec<(usize, Pixels)> {
    let mut breaks = Vec::new();
    let mut first = 0;
    for at in 0..glyphs.len() {
        let (end, right) = *glyphs.get(at + 1).unwrap_or(&(text.len(), width));
        let space = text.as_bytes()[glyphs[at].0] == b' ';
        if right - glyphs[first].1 <= wrap || at == first || space {
            continue;
        }
        let row = &text[glyphs[first].0..end];
        let last = after_a_space(row).or_else(|| last_break(row, &runs[0], window));
        let from = glyphs[first].0 + last.unwrap_or(row.len());
        // Without a place to break, the word is cut where the row is full.
        first = glyphs[..at]
            .partition_point(|(ix, _)| *ix < from)
            .max(first + 1);
        breaks.push(glyphs[first]);
    }
    breaks
}

/// The last place a row may break, if that is plainly after a space: the word
/// that doesn't fit and the one before it are ordinary. [`last_break`] knows
/// every case, but has to shape the row again.
fn after_a_space(row: &str) -> Option<usize> {
    let letter = |c: char| {
        matches!(c, '0'..='9' | '*' | '_')
            || c.is_alphabetic()
                && matches!(c, 'A'..='z' | '\u{c0}'..='\u{24f}' | '\u{1e00}'..='\u{1eff}')
    };
    let stop = |c: char| matches!(c, ',' | '.' | ':' | ';');
    let (before, word) = row.rsplit_once(' ')?;
    let before = before.trim_end_matches(' ');
    let plain = before.ends_with(|c| letter(c) || stop(c))
        && word.starts_with(letter)
        && word.chars().all(|c| letter(c) || stop(c));
    plain.then(|| row.len() - word.len())
}

/// The last place a row may break, by the rules GPUI follows. It keeps them to
/// itself, but wraps a line there if only the last character doesn't fit.
fn last_break(row: &str, run: &TextRun, window: &Window) -> Option<usize> {
    let text = SharedString::from(row.to_owned());
    let run = TextRun {
        len: row.len(),
        ..run.clone()
    };
    let size = px(16.);
    let line =
        window
            .text_system()
            .shape_line(text.clone(), size, std::slice::from_ref(&run), None);
    let last = line.runs.last()?.glyphs.last()?.position.x;
    let line = shape(text, size, &[run], Some(last), window);
    let boundary = line.wrap_boundaries().first()?;
    Some(line.runs()[boundary.run_ix].glyphs[boundary.glyph_ix].index)
}

/// Cuts pieces that reach over the end of a row, and places each in its row.
fn cut(lines: &[(Pixels, Pixels, ShapedLine)], breaks: &[(usize, Pixels)]) -> Vec<Piece> {
    let mut pieces = Vec::new();
    let (mut row, mut start) = (0, 0);
    let mut left = px(0.);
    for (x, up, line) in lines {
        let up = *up;
        let mut cursor = line.cursor();
        while let Some((ix, along)) = breaks.get(row).copied()
            && ix < start + line.len()
        {
            let x = *x + cursor.x_offset() - left;
            let line = cursor.take_until(ix - start);
            if line.len() > 0 {
                pieces.push(Piece { row, x, up, line });
            }
            row += 1;
            left = along;
        }
        let x = *x + cursor.x_offset() - left;
        start += line.len();
        let line = cursor.take_until(line.len());
        pieces.push(Piece { row, x, up, line });
    }
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Empty, TestAppContext, font, hsla};

    /// The test platform draws every font alike. So pieces of one size, joined,
    /// must wrap where GPUI wraps the same text, with every glyph in its place.
    /// Where a space would push a word off its row, both wrap it as we do.
    #[gpui::test]
    fn joined_pieces_wrap_as_one_text_does(cx: &mut TestAppContext) {
        let (_, cx) = cx.add_window_view(|_, _| Empty);
        let texts = [
            "The app stores its settings in `settings.toml` and saves `x`, often.",
            "`all of it, wrapped, more than once` `twice`.",
            "Chạy `Quyển_Một.md`; 日本語の`手紙`を書く、`cargo test --all -- --ignored`!",
            "a`Donaudampfschifffahrtselektrizitätenhauptbetriebswerk`b e\u{301}`e\u{301}` 👩\u{200d}🚀`👩\u{200d}🚀` c",
        ];
        for text in texts {
            let mut runs = Vec::new();
            for (ix, piece) in text.split('`').enumerate() {
                let family = if ix % 2 == 0 { "Words" } else { "Code" };
                runs.push(TextRun {
                    len: piece.len() + 1,
                    font: font(family),
                    color: hsla(0., 0., 0., 1.),
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                });
            }
            runs.last_mut().unwrap().len -= 1;
            runs.retain(|run| run.len > 0);
            let mut even = 0;
            for wrap in (180..700).step_by(3) {
                let shape = |code: f32, window: &Window| {
                    let sizes = Sizes {
                        words: px(18.),
                        code: px(code),
                        code_family: "Code".into(),
                        tight: px(0.),
                        small: Vec::new(),
                        apart: false,
                    };
                    let text = SharedString::from(text);
                    Part::shape(text, &runs, &sizes, Some(px(wrap as f32 + 0.5)), window)
                };
                let (whole, joined) =
                    cx.update(|window, _| (shape(18., window), shape(18.00001, window)));
                even += usize::from(matches!(whole.drawing, Drawing::Even(_)));
                assert!(!pushed(&whole, wrap as f32 + 0.5), "{text:?} at {wrap}");
                let Drawing::Mixed(pieces) = &joined.drawing else {
                    panic!("one size");
                };
                let at = |part: &Part| -> Vec<usize> { part.breaks.iter().map(|b| b.0).collect() };
                assert_eq!(at(&whole), at(&joined), "{text:?} at {wrap}");
                // Nothing is lost in the cutting, and nothing overlaps.
                let drawn: String = pieces
                    .iter()
                    .map(|piece| piece.line.text.as_ref())
                    .collect();
                assert_eq!(drawn, text);
                let mut end = (0, px(0.));
                for Piece { row, x, line, .. } in pieces {
                    let start = if *row > end.0 { px(0.) } else { end.1 };
                    assert!((*x - start).abs() < px(0.01), "{text:?} at {wrap}");
                    end = (*row, *x + line.width());
                }
                assert_eq!(end.0, joined.breaks.len());
            }
            assert!(even > 80, "{text:?}: {even}");
        }
    }

    #[gpui::test]
    fn what_is_kept_is_what_would_be_set_again(cx: &mut TestAppContext) {
        let (_, cx) = cx.add_window_view(|_, _| Empty);
        let run = |len: usize, light: f32| TextRun {
            len,
            font: font("Words"),
            color: hsla(0., 0., light, 1.),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let sizes = |words: f32| Sizes {
            words: px(words),
            code: px(17.),
            code_family: "Code".into(),
            tight: px(0.),
            small: Vec::new(),
            apart: false,
        };
        let parts = Parts::default();
        cx.update(|window, _| {
            let shape = |text: &str, light: f32, size: f32, wrap: f32| {
                let runs = [run(text.len(), light)];
                let text = SharedString::from(text.to_owned());
                parts.shape(text, &runs, &sizes(size), Some(px(wrap)), window)
            };
            let first = shape("some words", 0., 20., 300.);
            assert!(Rc::ptr_eq(&first, &shape("some words", 0., 20., 300.)));
            // Another colour, size or width is another part.
            for other in [
                shape("some words", 0.5, 20., 300.),
                shape("some words", 0., 21., 300.),
                shape("some words", 0., 20., 60.),
                shape("some word", 0., 20., 300.),
            ] {
                assert!(!Rc::ptr_eq(&first, &other));
            }
            parts.end_frame();
            assert!(Rc::ptr_eq(&first, &shape("some words", 0., 20., 300.)));
            parts.end_frame();
            assert_eq!(parts.kept.borrow().len(), 1);
            parts.end_frame();
            assert!(parts.kept.borrow().is_empty());
        });
    }

    #[gpui::test]
    fn a_title_on_one_row_is_set_as_one_that_wraps(cx: &mut TestAppContext) {
        let (_, cx) = cx.add_window_view(|_, _| Empty);
        for text in ["A house by the sea", "Buổi sáng e\u{301}t 👩\u{200d}🚀"] {
            let run = TextRun {
                len: text.len(),
                font: font("Words"),
                color: hsla(0., 0., 0., 1.),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let sizes = Sizes {
                words: px(34.),
                code: px(30.),
                code_family: "Code".into(),
                tight: px(1.5),
                small: Vec::new(),
                apart: false,
            };
            let (quick, sure, loose) = cx.update(|window, _| {
                let (text, runs) = (SharedString::from(text), std::slice::from_ref(&run));
                let quick = Part::tight(&text, runs, &sizes, Some(px(900.)), window).unwrap();
                assert!(Part::tight(&text, runs, &sizes, Some(px(90.)), window).is_none());
                let sure = Part::mixed(&text, runs, &sizes, Some(px(900.)), window).unwrap();
                (quick, sure, shape(text, px(34.), runs, None, window))
            });
            let places = |layout: &LineLayout| -> Vec<(usize, Pixels)> {
                let glyphs = layout.runs.iter().flat_map(|run| run.glyphs.iter());
                glyphs.map(|g| (g.index, g.position.x)).collect()
            };
            assert_eq!(places(&quick.layout), places(&sure.layout));
            assert_eq!(quick.layout.width, sure.layout.width);
            let letters = text.graphemes(true).count() as f32;
            let closer = loose.unwrapped_layout.width - quick.layout.width;
            assert!((closer - px(1.5) * letters).abs() < px(0.01), "{text:?}");
        }
    }

    /// Whether some row starts with a word that had room in the one before.
    fn pushed(part: &Part, wrap: f32) -> bool {
        let glyphs = || part.layout.runs.iter().flat_map(|run| run.glyphs.iter());
        let mut start = px(0.);
        part.breaks.iter().any(|(ix, x)| {
            let row = std::mem::replace(&mut start, *x);
            glyphs()
                .filter(|glyph| glyph.index >= *ix)
                .find(|glyph| part.text.as_bytes()[glyph.index] == b' ')
                .is_some_and(|space| space.position.x - row <= px(wrap))
        })
    }

    #[gpui::test]
    fn the_quick_way_to_find_a_break_agrees_with_the_sure_one(cx: &mut TestAppContext) {
        let (_, cx) = cx.add_window_view(|_, _| Empty);
        let run = TextRun {
            len: 0,
            font: font("Words"),
            color: hsla(0., 0., 0., 1.),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let text = "Một buổi sáng yên tĩnh, she said.  Then (all of it) 3 pens, e-mail and/or \
                    “quoted” 日本 語 x! y? it's **bold** _so_, 3.5: a.b,c;d ( z ) end .x";
        let mut quick = 0;
        for (start, _) in text.match_indices(' ') {
            let start = start + 1;
            for (at, c) in text[start..].char_indices().filter(|(_, c)| *c != ' ') {
                let row = &text[start..start + at + c.len_utf8()];
                if let Some(found) = after_a_space(row) {
                    quick += 1;
                    let sure = cx.update(|window, _| last_break(row, &run, window));
                    assert_eq!(Some(found), sure, "{row:?}");
                }
            }
        }
        assert!(quick > 200, "{quick}");
    }
}
