//! A stretch of a line, shaped and cut into rows.
//!
//! GPUI draws a line of text at one size. Code set in the size of the words
//! around it looks larger than they do, so a line that holds both is shaped a
//! piece at a time, each at its own size, and joined on one baseline.

use gpui::{
    App, LineLayout, Pixels, Point, ShapedLine, SharedString, TextAlign, TextRun, Window,
    WrappedLine, point, px,
};
use std::sync::Arc;

/// The sizes text is set in.
pub struct Sizes {
    pub words: Pixels,
    pub code: Pixels,
    pub code_family: SharedString,
}

impl Sizes {
    fn of(&self, run: &TextRun) -> Pixels {
        if run.font.family == self.code_family {
            self.code
        } else {
            self.words
        }
    }
}

pub struct Part {
    pub text: SharedString,
    /// Every glyph, on one endless row. For measuring, not for drawing: the
    /// glyphs can be of several sizes.
    pub layout: Arc<LineLayout>,
    /// Where each row after the first starts: a byte, and how far along.
    pub breaks: Vec<(usize, Pixels)>,
    drawing: Drawing,
}

enum Drawing {
    /// All of one size. GPUI wraps and draws it.
    Even(WrappedLine),
    /// Pieces of several sizes, each with its row and its place in it.
    Mixed(Vec<(usize, Pixels, ShapedLine)>),
}

impl Part {
    pub fn shape(
        text: SharedString,
        runs: &[TextRun],
        sizes: &Sizes,
        wrap: Option<Pixels>,
        window: &Window,
    ) -> Self {
        let mut size = runs.first().map_or(sizes.words, |run| sizes.of(run));
        if runs.iter().any(|run| sizes.of(run) != size) {
            if let Some(part) = Self::mixed(&text, runs, sizes, wrap, window) {
                return part;
            }
            size = sizes.words;
        }
        let line = shape(text.clone(), size, runs, wrap, window);
        let breaks = line.wrap_boundaries().iter().map(|boundary| {
            let glyph = &line.runs()[boundary.run_ix].glyphs[boundary.glyph_ix];
            (glyph.index, glyph.position.x)
        });
        Self {
            text,
            layout: line.unwrapped_layout.clone(),
            breaks: breaks.collect(),
            drawing: Drawing::Even(line),
        }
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
        let mut lines = Vec::new();
        let mut at = 0;
        for runs in runs.chunk_by(|a, b| sizes.of(a) == sizes.of(b)) {
            let end = at + runs.iter().map(|run| run.len).sum::<usize>();
            let piece = SharedString::from(text[at..end].to_owned());
            let line = window
                .text_system()
                .shape_line(piece, sizes.of(&runs[0]), runs, None);
            for run in &line.runs {
                let mut run = run.clone();
                run.glyphs.translate(at, layout.width);
                layout.runs.push(run);
            }
            layout.width += line.width();
            lines.push(line);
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
            layout: Arc::new(layout),
            breaks,
            drawing: Drawing::Mixed(pieces),
        })
    }

    /// Draws every row, with each piece's letters standing on `baseline`.
    pub fn paint(
        &self,
        origin: Point<Pixels>,
        row_height: Pixels,
        baseline: Pixels,
        window: &mut Window,
        cx: &mut App,
    ) {
        // GPUI centres text in its row by the height of its own font.
        let shift = |ascent: Pixels, descent: Pixels| {
            baseline - ((row_height - ascent - descent) / 2. + ascent)
        };
        let result = match &self.drawing {
            Drawing::Even(line) => {
                let origin = origin + point(px(0.), shift(line.ascent(), line.descent()));
                line.paint(origin, row_height, TextAlign::Left, None, window, cx)
            }
            Drawing::Mixed(pieces) => pieces.iter().try_for_each(|(row, x, line)| {
                let y = row_height * *row as f32 + shift(line.ascent, line.descent);
                let origin = origin + point(*x, y);
                line.paint(origin, row_height, TextAlign::Left, None, window, cx)
            }),
        };
        if let Err(error) = result {
            log::error!("couldn't draw a line: {error}");
        }
    }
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
        if right - glyphs[first].1 <= wrap || at == first {
            continue;
        }
        let row = &text[glyphs[first].0..end];
        let from = glyphs[first].0 + last_break(row, &runs[0], window).unwrap_or(row.len());
        // Without a place to break, the word is cut where the row is full.
        first = glyphs[..at]
            .partition_point(|(ix, _)| *ix < from)
            .max(first + 1);
        breaks.push(glyphs[first]);
    }
    breaks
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
fn cut(lines: &[ShapedLine], breaks: &[(usize, Pixels)]) -> Vec<(usize, Pixels, ShapedLine)> {
    let mut pieces = Vec::new();
    let (mut row, mut start, mut x) = (0, 0, px(0.));
    let mut left = px(0.);
    for line in lines {
        let mut cursor = line.cursor();
        while let Some((ix, along)) = breaks.get(row).copied()
            && ix < start + line.len()
        {
            let at = x + cursor.x_offset() - left;
            let piece = cursor.take_until(ix - start);
            if piece.len() > 0 {
                pieces.push((row, at, piece));
            }
            row += 1;
            left = along;
        }
        let at = x + cursor.x_offset() - left;
        pieces.push((row, at, cursor.take_until(line.len())));
        start += line.len();
        x += line.width();
    }
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Empty, TestAppContext, font, hsla};

    /// The test platform draws every font alike. So pieces of one size, joined,
    /// must wrap where GPUI wraps the same text, with every glyph in its place.
    /// (In rows narrower than a word GPUI can leave a row with only a space.)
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
            for wrap in (180..700).step_by(3) {
                let shape = |code: f32, window: &Window| {
                    let sizes = Sizes {
                        words: px(18.),
                        code: px(code),
                        code_family: "Code".into(),
                    };
                    let text = SharedString::from(text);
                    Part::shape(text, &runs, &sizes, Some(px(wrap as f32 + 0.5)), window)
                };
                let (whole, joined) =
                    cx.update(|window, _| (shape(18., window), shape(18.00001, window)));
                assert!(matches!(whole.drawing, Drawing::Even(_)));
                let Drawing::Mixed(pieces) = &joined.drawing else {
                    panic!("one size");
                };
                let at = |part: &Part| -> Vec<usize> { part.breaks.iter().map(|b| b.0).collect() };
                assert_eq!(at(&whole), at(&joined), "{text:?} at {wrap}");
                // Nothing is lost in the cutting, and nothing overlaps.
                let drawn: String = pieces
                    .iter()
                    .map(|(_, _, line)| line.text.as_ref())
                    .collect();
                assert_eq!(drawn, text);
                let mut end = (0, px(0.));
                for (row, x, line) in pieces {
                    let start = if *row > end.0 { px(0.) } else { end.1 };
                    assert!((*x - start).abs() < px(0.01), "{text:?} at {wrap}");
                    end = (*row, *x + line.width());
                }
                assert_eq!(end.0, joined.breaks.len());
            }
        }
    }
}
