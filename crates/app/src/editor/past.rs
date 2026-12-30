//! An earlier version of a note on the page. It can be read, selected and
//! copied, and not written in. Beside another text its paragraphs stand level
//! with those they became.

use super::element::Shaper;
use super::{Editor, Scroll};
use crate::motion::{Feel, Moving, SETTLE};
use gpui::{AnyElement, App, Context, Pixels, WeakEntity, Window, px};
use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;

/// The room beside the words for what stands there, and in a narrow window.
const BESIDE: Pixels = px(78.);
const BESIDE_NARROW: Pixels = px(66.);
const NARROW: Pixels = px(460.);
/// What stands under a paragraph takes this much, a little away from it.
const UNDER: Pixels = px(31.);
pub(super) const UNDER_GAP: Pixels = px(3.);
pub(super) const OFFER: Pixels = px(28.);
pub(super) const OFFER_GAP: Pixels = px(16.);
/// Beside another text the letters are this much of their size.
pub(super) const SMALLER: f32 = 0.9;

/// Draws what is offered for a paragraph, by its number.
pub type Offers = Rc<dyn Fn(usize, &mut Window, &mut App) -> AnyElement>;

/// Where a paragraph is, by lines, in the first text and in the second.
pub type Pair = [Option<Range<usize>>; 2];

/// Something to do about a paragraph.
struct Offer {
    id: usize,
    first: usize,
    /// Of its lines, the last that has words.
    last: usize,
}

/// One of two texts beside each other.
struct Level {
    side: usize,
    other: WeakEntity<Editor>,
    rows: Rc<[Pair]>,
    shared: Rc<Shared>,
}

/// Where both are: the paragraph at the top, how far into it, and which of them
/// said so.
#[derive(Default)]
struct Shared {
    place: Cell<(usize, Pixels)>,
    from: Cell<usize>,
}

#[derive(Default)]
pub(super) struct Past {
    /// Words that are only in this text.
    pub tinted: Vec<Range<usize>>,
    offers: Vec<Offer>,
    draw: Option<Offers>,
    /// Room is kept beside the words, whether or not something stands there.
    narrowed: bool,
    level: Option<Level>,
    /// What just came back, until its tint has gone.
    pub landed: Option<(Range<usize>, Moving, f32)>,
    /// Where it was scrolled to in the last frame.
    drawn: Scroll,
}

impl Editor {
    /// From now on it is only read. `offers` are paragraphs with something to do
    /// about them, each by a number of its own.
    pub fn set_past(
        &mut self,
        tinted: Vec<Range<usize>>,
        offers: Vec<(usize, Range<usize>)>,
        draw: Option<Offers>,
        cx: &mut Context<Self>,
    ) {
        let offers = offers.into_iter().map(|(id, range)| {
            let words = self.buffer.slice(range.clone()).trim_end().len();
            Offer {
                id,
                first: self.buffer.line_of(range.start),
                last: self.buffer.line_of(range.start + words),
            }
        });
        let offers = offers.collect();
        self.past = Some(Past {
            tinted,
            offers,
            narrowed: draw.is_some(),
            draw,
            ..Past::default()
        });
        self.setting = None;
        cx.notify();
    }

    pub fn is_past(&self) -> bool {
        self.past.is_some()
    }

    /// The lines that a stretch of the text takes, for a `Pair`.
    pub fn lines_of(&self, range: &Range<usize>) -> Range<usize> {
        let end = if range.end >= self.buffer.len() {
            self.buffer.line_count()
        } else {
            self.buffer.line_of(range.end)
        };
        self.buffer.line_of(range.start)..end
    }

    /// Two texts that were made for reading, beside each other from now on.
    pub fn level(sides: [&gpui::Entity<Self>; 2], rows: Rc<[Pair]>, cx: &mut App) {
        let shared = Rc::new(Shared::default());
        for side in [0, 1] {
            let other = sides[1 - side].downgrade();
            sides[side].update(cx, |it, cx| {
                if let Some(past) = &mut it.past {
                    past.level = Some(Level {
                        side,
                        other,
                        rows: rows.clone(),
                        shared: shared.clone(),
                    });
                    it.setting = None;
                    cx.notify();
                }
            });
        }
    }

    /// Shows for a moment what came back.
    pub fn land(&mut self, range: Range<usize>, cx: &mut Context<Self>) {
        if let Some(past) = &mut self.past {
            const FEEL: Feel = SETTLE;
            let mut part = Moving::at(1.);
            part.go(0., FEEL, cx);
            past.landed = Some((range, part, 1.));
            cx.notify();
        }
    }

    /// Before a frame: how strong the tint of what came back still is.
    pub(super) fn follow_landed(&mut self, window: &Window, cx: &App) {
        let Some(past) = &mut self.past else { return };
        if let Some((_, part, now)) = &mut past.landed {
            *now = part.now(window, cx);
            if !part.is_moving() {
                past.landed = None;
            }
        }
    }

    /// The room that is taken from the page beside the words.
    pub(super) fn kept_beside(&self, view: Pixels) -> Pixels {
        match &self.past {
            Some(past) if past.narrowed && past.level.is_none() => {
                if view < NARROW {
                    BESIDE_NARROW
                } else {
                    BESIDE
                }
            }
            _ => px(0.),
        }
    }

    pub(super) fn is_level(&self) -> bool {
        self.past.as_ref().is_some_and(|past| past.level.is_some())
    }

    /// What to draw for a paragraph.
    pub(super) fn offers(&self) -> Option<Offers> {
        self.past.as_ref()?.draw.clone()
    }

    /// The offers on some lines: whose they are, and whether they stand under
    /// that line or beside it.
    pub(super) fn offers_on(&self, line: usize) -> impl Iterator<Item = (usize, bool)> + '_ {
        let under = self.is_level();
        let offers = self.past.iter().flat_map(|past| &past.offers);
        offers
            .filter(move |offer| line == if under { offer.last } else { offer.first })
            .map(move |offer| (offer.id, under))
    }

    /// How high some lines are with what stands under them.
    fn height_of(&self, lines: &Range<usize>, shaper: &Shaper, window: &Window) -> Pixels {
        lines.clone().fold(px(0.), |sum, line| {
            sum + shaper.line(self, line, window).height() + self.under(line)
        })
    }

    fn under(&self, line: usize) -> Pixels {
        if self.is_level() && self.offers_on(line).next().is_some() {
            UNDER
        } else {
            px(0.)
        }
    }

    /// How much higher the other texts from `row` on are, up to the next that
    /// has something on this side as well.
    fn missing(
        &self,
        level: &Level,
        row: usize,
        shaper: &Shaper,
        window: &Window,
        cx: &App,
    ) -> Pixels {
        let Some(other) = level.other.upgrade() else {
            return px(0.);
        };
        let other = other.read(cx);
        let theirs = Shaper::new(other, shaper.view, window, cx);
        let rows = level.rows[row..].iter();
        rows.take_while(|row| row[level.side].is_none())
            .filter_map(|row| row[1 - level.side].as_ref())
            .fold(px(0.), |sum, lines| {
                sum + other.height_of(lines, &theirs, window)
            })
    }

    /// The row of a line, and the lines that are in it.
    fn row_of_line(level: &Level, line: usize) -> Option<(usize, &Range<usize>)> {
        // In order, but for the ones that aren't there.
        let mut rows = level.rows.iter().enumerate();
        rows.find_map(|(ix, row)| {
            let lines = row[level.side].as_ref()?;
            lines.contains(&line).then_some((ix, lines))
        })
    }

    /// What comes between a line and the next.
    pub(super) fn room_after(
        &self,
        line: usize,
        shaper: &Shaper,
        window: &Window,
        cx: &App,
    ) -> Pixels {
        let under = self.under(line);
        let level = self.past.as_ref().and_then(|past| past.level.as_ref());
        let Some(level) = level else { return under };
        let Some((row, lines)) = Self::row_of_line(level, line) else {
            return under;
        };
        if line + 1 != lines.end {
            return under;
        }
        let mut room = self.missing(level, row + 1, shaper, window, cx);
        if let (Some(theirs), Some(other)) =
            (&level.rows[row][1 - level.side], level.other.upgrade())
        {
            let other = other.read(cx);
            let shapes = Shaper::new(other, shaper.view, window, cx);
            let high = other.height_of(theirs, &shapes, window);
            room += (high - self.height_of(lines, shaper, window)).max(px(0.));
        }
        under + room
    }

    /// What comes before the first line, for paragraphs only the other has.
    pub(super) fn room_before(&self, shaper: &Shaper, window: &Window, cx: &App) -> Pixels {
        let level = self.past.as_ref().and_then(|past| past.level.as_ref());
        level.map_or(px(0.), |level| self.missing(level, 0, shaper, window, cx))
    }

    /// Where the other text says that this one is, if it was the last to move.
    pub(super) fn led(&self, shaper: &Shaper, window: &Window, cx: &App) -> Option<Scroll> {
        let past = self.past.as_ref()?;
        let level = past.level.as_ref()?;
        let own = self.scroll != past.drawn || self.reveal.is_some() || self.is_held();
        if own {
            level.shared.from.set(level.side);
        }
        if level.shared.from.get() == level.side {
            return None;
        }
        let (row, into) = level.shared.place.get();
        if let Some(lines) = level.rows.get(row)?[level.side].as_ref() {
            return Some(Scroll {
                line: lines.start,
                offset: into,
            });
        }
        // It isn't on this side. From the next one that is, or the end.
        let after = self.missing(level, row, shaper, window, cx);
        let next = level.rows[row..]
            .iter()
            .find_map(|row| row[level.side].as_ref());
        Some(match next {
            Some(lines) => Scroll {
                line: lines.start,
                offset: into - after,
            },
            None => {
                let last = self.buffer.line_count() - 1;
                let height = self.line_height(last, shaper, window, cx);
                Scroll {
                    line: last,
                    offset: height - after + into,
                }
            }
        })
    }

    /// Tells the other text where this one is now.
    pub(super) fn lead(&mut self, shaper: &Shaper, window: &Window, cx: &App) {
        let scroll = self.scroll;
        let Some(past) = &self.past else { return };
        let moved = past.drawn != scroll;
        if let Some(level) = &past.level
            && level.shared.from.get() == level.side
            && let Some((row, lines)) = Self::row_of_line(level, scroll.line)
        {
            let above = (lines.start..scroll.line).fold(px(0.), |sum, line| {
                sum + self.line_height(line, shaper, window, cx)
            });
            level.shared.place.set((row, above + scroll.offset));
            if moved && let Some(other) = level.other.upgrade() {
                // It may have been drawn already.
                let id = other.entity_id();
                window.on_next_frame(move |_, cx| cx.notify(id));
            }
        }
        if let Some(past) = &mut self.past {
            past.drawn = scroll;
        }
    }

    /// The wheel over the second text moves the first, which is drawn before
    /// it, so that both are there in the same frame.
    pub(super) fn first_beside(&self) -> Option<gpui::Entity<Self>> {
        let level = self.past.as_ref()?.level.as_ref()?;
        (level.side == 1).then(|| level.other.upgrade())?
    }
}
