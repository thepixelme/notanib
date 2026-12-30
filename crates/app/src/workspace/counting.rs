//! How many words and characters the note has, or how hard it is to read, at the
//! foot of the page. It is off until someone asks for it in the settings.
//!
//! Nothing is counted while someone types. The numbers fade at the first key and
//! are back, counted again, after a pause.

use super::format_bar::BAR_HEIGHT;
use super::*;
use crate::config::Counting;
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

/// What is counted: a note as it was, and the part that was selected.
#[derive(Clone, PartialEq)]
struct Of {
    note: gpui::EntityId,
    version: u64,
    part: Option<Range<usize>>,
    /// How hard it is to read is wanted, and not how long it is.
    level: bool,
}

#[derive(Clone, Copy)]
pub(super) enum Found {
    Count(Count, Option<Count>),
    /// None for a language it can't judge, or too few words.
    Level(Option<Level>),
}

#[derive(Default)]
pub(super) struct Counts {
    /// What was counted, or is about to be.
    of: Option<Of>,
    found: Option<Found>,
    work: Option<Task<()>>,
    /// The numbers, as they come and go.
    line: There<SharedString>,
    /// How often they came. Each time they start without the ones before.
    times: usize,
}

impl Counts {
    /// Says how long to wait before counting this, if it has to be counted. The
    /// numbers that are no longer true are let go.
    fn hold(&mut self, now: Option<Of>) -> Option<Duration> {
        if self.of == now {
            return None;
        }
        let before = std::mem::replace(&mut self.of, now);
        let Some(now) = &self.of else {
            self.found = None;
            self.work = None;
            return None;
        };
        let before = before.filter(|before| before.note == now.note && before.level == now.level);
        let Some(before) = before else {
            self.found = None;
            return Some(Duration::ZERO);
        };
        if before.version != now.version {
            self.found = None;
            return Some(PAUSE);
        }
        // Still waiting for the typing to pause.
        let part = match &mut self.found {
            Some(Found::Count(_, part)) => part,
            Some(Found::Level(_)) => return None,
            None => return Some(PAUSE),
        };
        if now.part.is_none() {
            *part = None;
            self.work = None;
            return None;
        }
        Some(SELECTED)
    }
}

impl Workspace {
    #[cfg(test)]
    pub(super) fn counted(&self) -> Option<SharedString> {
        says(self.settings.word_count, self.counts.found?)
    }

    pub(super) fn counts_shown(&self) -> bool {
        self.settings.word_count != Counting::Off && self.note.is_some()
    }

    /// Counts again if the page isn't what was counted.
    fn keep_count(&mut self, cx: &mut Context<Self>) {
        let note = self.note.as_ref().filter(|_| self.counts_shown());
        let level = self.settings.word_count == Counting::ReadingLevel;
        let now = note.map(|note| {
            let editor = note.editor.read(cx);
            let part = editor.selected();
            Of {
                note: note.editor.entity_id(),
                version: editor.version(),
                part: (!part.is_empty() && !level).then_some(part),
                level,
            }
        });
        let Some(wait) = self.counts.hold(now) else {
            return;
        };
        self.counts.work = Some(cx.spawn(async move |this, cx| {
            if !wait.is_zero() {
                cx.background_executor().timer(wait).await;
            }
            let counted = this.update(cx, |this, cx| {
                let (of, note) = (this.counts.of.clone()?, this.note.as_ref()?);
                let text = note.editor.read(cx).text().clone();
                Some(cx.background_spawn(async move {
                    if of.level {
                        return Found::Level(reading::level(&text.to_string()));
                    }
                    let (all, part) = count::count(text, of.part);
                    Found::Count(all, part)
                }))
            });
            let Ok(Some(counted)) = counted else { return };
            let found = counted.await;
            this.update(cx, |this, cx| {
                // Whatever changed in the meantime would have put an end to this.
                this.counts.found = Some(found);
                cx.notify();
            })
            .ok();
        }));
    }

    /// The place that is kept for the numbers under a page.
    pub(super) fn count_place(&self, theme: Theme, window: &Window) -> Option<AnyElement> {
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

    /// The numbers, under the page that is written on.
    pub(super) fn count_at_foot(
        &mut self,
        whole: f32,
        theme: Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        self.keep_count(cx);
        let what = self.settings.word_count;
        let line = self.counts.found.and_then(|found| says(what, found));
        let line = line.filter(|_| self.counts_shown());
        if line.is_some() && !self.counts.line.is_there() {
            self.counts.times += 1;
        }
        let line = self.counts.line.follow(line, motion::NOTICE, window, cx);
        if self.now.count <= 0. {
            return None;
        }
        // In Focus the formatting bar's place is empty until the bar comes, and
        // the numbers are down there until then.
        let under = BAR_HEIGHT * self.now.bar;
        let times = self.counts.times;
        let right = 24. + self.right_of_page(whole);
        line.map(|(line, strength, live)| {
            let full = line.clone();
            let line = swap(("count", times), line, motion::SWITCH, |line| {
                div()
                    .whitespace_nowrap()
                    .child(line.clone())
                    .into_any_element()
            });
            let el = div()
                .id("word-count")
                .role(Role::Label)
                .aria_label(full)
                .absolute()
                .right(px(right))
                .bottom(window.pixel_snap(px(PLACE - LINE + under)))
                .font_family(crate::fonts::WRITING)
                .italic()
                .text_size(px(15.))
                .line_height(px(LINE))
                .text_color(theme.soft)
                .when(strength < 1., |el| el.opacity(strength))
                .child(line);
            unless(live, el)
        })
    }
}

/// "1,204 words", and "12 of 1,204 words" when some of them are selected.
/// How hard it is to read is a few words, or nothing.
pub(super) fn says(what: Counting, found: Found) -> Option<SharedString> {
    let (all, part) = match found {
        Found::Count(all, part) => (all, part),
        Found::Level(level) => return level.map(|level| level.says().into()),
    };
    let some = |of: fn(&Count) -> usize, one: &str| {
        let all = of(&all);
        let part = part
            .as_ref()
            .map(|part| format!("{} of ", number(of(part))));
        let more = if all == 1 { "" } else { "s" };
        format!("{}{} {one}{more}", part.unwrap_or_default(), number(all))
    };
    let words = || some(|count| count.words, "word");
    let characters = || some(|count| count.characters, "character");
    let says = match what {
        Counting::Off | Counting::ReadingLevel => return None,
        Counting::Words => words(),
        Counting::Characters => characters(),
        Counting::Both => format!("{}, {}", characters(), words()),
    };
    Some(says.into())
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
