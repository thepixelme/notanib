//! Writing statistics: how many words and characters the note has, and how hard
//! it is to read, at the foot of the page. Nothing is there until someone chooses
//! any of them in the settings.
//!
//! Nothing is counted while someone types. The line fades at the first key and
//! is back, counted again, after a pause.

use super::format_bar::BAR_HEIGHT;
use super::*;
use crate::config::{Statistic, Statistics};
use gpui::{linear_color_stop, linear_gradient};
use notanib_core::count::{self, Count};
use notanib_core::reading::{self, Level};

/// How long nothing is typed before it counts.
const PAUSE: Duration = Duration::from_millis(900);
/// The same for a selection, which mostly grows under the pointer.
const SELECTED: Duration = Duration::from_millis(120);

/// The page ends this much higher, so that the numbers are never on its words.
const PLACE: f32 = 40.;
/// Over that the words fade into the paper.
const FADE: f32 = 24.;
const LINE: f32 = 22.;
const SIZE: f32 = 15.;

/// What is looked at: a note as it was, and the part that was selected.
#[derive(Clone, PartialEq)]
struct Of {
    note: gpui::EntityId,
    version: u64,
    part: Option<Range<usize>>,
    /// Whether words or characters are wanted.
    counts: bool,
    /// Whether it is wanted how hard the note is to read.
    level: bool,
}

/// What was found out, as far as it was asked for.
#[derive(Clone, Copy, Default)]
pub(super) struct Facts {
    /// All of it, and the part that is selected.
    pub count: Option<(Count, Option<Count>)>,
    /// None inside for a language it can't judge, or too few words.
    pub level: Option<Option<Level>>,
}

#[derive(Default)]
pub(super) struct Found {
    /// What was looked at, or is about to be.
    of: Option<Of>,
    facts: Option<Facts>,
    work: Option<Task<()>>,
    /// The line, as it comes and goes.
    line: There<SharedString>,
    /// How often it came. Each time it starts without the one before.
    times: usize,
}

impl Found {
    /// Says how long to wait before looking at this, if that has to be done.
    /// What is no longer true is let go.
    fn hold(&mut self, now: Option<Of>) -> Option<Duration> {
        if self.of == now {
            return None;
        }
        let before = std::mem::replace(&mut self.of, now);
        let Some(now) = &self.of else {
            self.facts = None;
            self.work = None;
            return None;
        };
        let Some(before) = before.filter(|before| before.note == now.note) else {
            self.facts = None;
            return Some(Duration::ZERO);
        };
        if before.version != now.version {
            self.facts = None;
            return Some(PAUSE);
        }
        // Still waiting for the typing to pause.
        let Some(facts) = &mut self.facts else {
            return Some(PAUSE);
        };
        if (before.counts, before.level) != (now.counts, now.level) {
            return Some(Duration::ZERO);
        }
        if now.part.is_none() {
            if let Some((_, part)) = &mut facts.count {
                *part = None;
            }
            self.work = None;
            return None;
        }
        Some(SELECTED)
    }
}

impl Workspace {
    #[cfg(test)]
    pub(super) fn said(&self) -> Option<SharedString> {
        says(self.settings.writing_statistics, self.statistics.facts?)
    }

    pub(super) fn statistics_shown(&self) -> bool {
        !self.settings.writing_statistics.is_empty() && self.note.is_some()
    }

    /// Looks again if the page isn't what was looked at.
    fn keep_statistics(&mut self, cx: &mut Context<Self>) {
        let note = self.note.as_ref().filter(|_| self.statistics_shown());
        let chosen = self.settings.writing_statistics;
        let counts = chosen.has(Statistic::Words) || chosen.has(Statistic::Characters);
        let now = note.map(|note| {
            let editor = note.editor.read(cx);
            let part = editor.selected();
            Of {
                note: note.editor.entity_id(),
                version: editor.version(),
                part: (!part.is_empty() && counts).then_some(part),
                counts,
                level: chosen.has(Statistic::ReadingLevel),
            }
        });
        let Some(wait) = self.statistics.hold(now) else {
            return;
        };
        self.statistics.work = Some(cx.spawn(async move |this, cx| {
            if !wait.is_zero() {
                cx.background_executor().timer(wait).await;
            }
            let looked = this.update(cx, |this, cx| {
                let (of, note) = (this.statistics.of.clone()?, this.note.as_ref()?);
                let text = note.editor.read(cx).text().clone();
                // Selecting some of it doesn't make it any harder to read.
                let known = this.statistics.facts.and_then(|facts| facts.level);
                Some(cx.background_spawn(async move {
                    let level = || known.unwrap_or_else(|| reading::level(&text.to_string()));
                    let level = of.level.then(level);
                    let count = of.counts.then(|| count::count(text, of.part));
                    Facts { count, level }
                }))
            });
            let Ok(Some(looked)) = looked else { return };
            let facts = looked.await;
            this.update(cx, |this, cx| {
                // Whatever changed in the meantime would have put an end to this.
                this.statistics.facts = Some(facts);
                cx.notify();
            })
            .ok();
        }));
    }

    /// The place that is kept for the line under a page.
    pub(super) fn statistics_place(&self, theme: Theme, window: &Window) -> Option<AnyElement> {
        let part = self.now.count;
        if part <= 0. {
            return None;
        }
        let place = div()
            .relative()
            .flex_none()
            .h(window.pixel_snap(px(PLACE * part)))
            // The page keeps the keyboard.
            .on_mouse_down(gpui::MouseButton::Left, |_, window, _| {
                window.prevent_default();
            })
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(px(-FADE))
                    .h(px(FADE))
                    .bg(linear_gradient(
                        180.,
                        linear_color_stop(theme.paper.opacity(0.), 0.),
                        linear_color_stop(theme.paper.opacity(part), 1.),
                    )),
            );
        Some(place.into_any_element())
    }

    /// The line itself, under the page that is written on.
    pub(super) fn statistics_at_foot(
        &mut self,
        whole: f32,
        theme: Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        self.keep_statistics(cx);
        let chosen = self.settings.writing_statistics;
        let facts = self.statistics.facts.filter(|_| self.statistics_shown());
        let line = facts.and_then(|facts| says(chosen, facts));
        if line.is_some() && !self.statistics.line.is_there() {
            self.statistics.times += 1;
        }
        let line = self
            .statistics
            .line
            .follow(line, motion::NOTICE, window, cx);
        if self.now.count <= 0. {
            return None;
        }
        // In Focus the formatting bar's place is empty until the bar comes, and
        // the numbers are down there until then.
        let under = BAR_HEIGHT * self.now.bar;
        let times = self.statistics.times;
        let room = self.width_of_page(whole) - 48.;
        let right = 24. + self.right_of_page(whole);
        line.map(|(line, strength, live)| {
            let full = line.clone();
            // All three with some words selected are long for a narrow page.
            let mut font = gpui::font(crate::fonts::WRITING);
            font.style = gpui::FontStyle::Italic;
            let long = tabs::wide(&line, &font, SIZE, window);
            let text = SIZE * (room / long.max(1.)).clamp(0.7, 1.);
            let line = swap(("count", times), line, motion::SWITCH, |line| {
                div()
                    .whitespace_nowrap()
                    .child(line.clone())
                    .into_any_element()
            });
            let el = div()
                .id("writing-statistics")
                .role(Role::Label)
                .aria_label(full)
                .absolute()
                .right(px(right))
                .bottom(window.pixel_snap(px(PLACE - LINE + under)))
                .font_family(crate::fonts::WRITING)
                .italic()
                .text_size(px(text))
                .line_height(px(LINE))
                .text_color(theme.soft)
                .when(strength < 1., |el| el.opacity(strength))
                .child(line);
            unless(live, el)
        })
    }
}

/// "1,204 words, 6,020 characters, easy to read", as far as it is chosen, and
/// "12 of 1,204 words" when some of them are selected.
pub(super) fn says(chosen: Statistics, facts: Facts) -> Option<SharedString> {
    let some = |of: fn(&Count) -> usize, one: &str| {
        let (all, part) = facts.count?;
        let all = of(&all);
        let part = part.map(|part| format!("{} of ", number(of(&part))));
        let more = if all == 1 { "" } else { "s" };
        let part = part.unwrap_or_default();
        Some(format!("{part}{} {one}{more}", number(all)))
    };
    let mut line = String::new();
    for one in Statistic::ALL.into_iter().filter(|one| chosen.has(*one)) {
        let said = match one {
            Statistic::Words => some(|count| count.words, "word"),
            Statistic::Characters => some(|count| count.characters, "character"),
            Statistic::ReadingLevel => facts.level.flatten().map(|level| level.says().into()),
        };
        let Some(said) = said else { continue };
        if line.is_empty() {
            line = said;
        } else {
            line.push_str(", ");
            line.push_str(&said.to_lowercase());
        }
    }
    (!line.is_empty()).then(|| line.into())
}

/// "12,345".
fn number(it: usize) -> String {
    let digits = it.to_string();
    let mut out = String::new();
    for (ix, digit) in digits.chars().enumerate() {
        if ix > 0 && (digits.len() - ix).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}
