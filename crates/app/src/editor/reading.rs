//! Where in the note its reader is, and going to one of its headings.

use super::element::Shaper;
use super::{Editor, EditorEvent, Scroll};
use crate::motion::{Moving, SETTLE, VIEW};
use gpui::{App, Context, Pixels, Window, px};
use notanib_core::Selection;
use std::ops::Range;

/// A heading stops this far from the top.
const OVER: Pixels = px(40.);
/// What has come this near to the top is what is being read.
const READ: Pixels = px(150.);
/// A heading further off than this many pages is not scrolled to all the way.
const FAR: f32 = 1.5;

/// On the way to a line.
pub(super) struct Glide {
    line: usize,
    version: u64,
    /// How long the way is, and how much of it is left. None before its first
    /// frame.
    left: Option<(Pixels, Moving)>,
}

/// What was just gone to, and how much of its tint there still is.
pub(super) struct Flash {
    pub range: Range<usize>,
    pub now: f32,
    version: u64,
    part: Moving,
}

impl Editor {
    /// Where the writer is: at the caret, or after scrolling away from it, near
    /// the top of what is on screen.
    pub fn reading_at(&self) -> usize {
        let head = self.selection.head;
        if self.scrolled_from != Some(head) {
            return head;
        }
        let frame = self.frame.borrow();
        let Some(frame) = frame.as_ref() else {
            return head;
        };
        let line = frame.bounds.top() + READ;
        let read = frame.lines.iter().take_while(|(top, _)| *top < line);
        read.last().map_or(head, |(_, line)| line.start)
    }

    /// After a frame: tells the window if that is another line now.
    pub(super) fn tell_reading(&mut self, cx: &mut Context<Self>) {
        let now = self.reading_at();
        if self.scrolled_from.is_some() && self.reading != now {
            cx.emit(EditorEvent::Reading);
        }
        self.reading = now;
    }

    /// Puts the caret at the end of a heading, and the heading near the top.
    pub fn go_to_heading(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let at = self.buffer.snap(at.min(self.buffer.len()));
        let line = self.buffer.line_of(at);
        let range = self.buffer.line_range(line);
        self.select(Selection::caret(range.end), false, window, cx);
        self.stop_coasting();
        self.reveal = None;
        self.hold = None;
        self.scrolled_from = None;
        let version = self.buffer.version();
        self.glide = Some(Glide {
            line,
            version,
            left: None,
        });
        let mut part = Moving::at(1.);
        part.go(0., SETTLE, cx);
        self.flash = Some(Flash {
            range,
            now: 1.,
            version,
            part,
        });
        self.show_scrollbar(cx);
    }

    pub(super) fn follow_flash(&mut self, window: &Window, cx: &App) {
        let version = self.buffer.version();
        if let Some(flash) = &mut self.flash {
            flash.now = flash.part.now(window, cx);
            if !flash.part.is_moving() || flash.version != version {
                self.flash = None;
            }
        }
    }

    /// Where the view starts in this frame, on its way to a heading.
    pub(super) fn glide_on(
        &mut self,
        shaper: &Shaper,
        view: Pixels,
        top_margin: Pixels,
        height: &impl Fn(&Self, usize) -> Pixels,
        window: &Window,
        cx: &App,
    ) {
        let Some(mut glide) = self.glide.take() else {
            return;
        };
        if self.reveal.is_some() || glide.version != self.buffer.version() {
            return;
        }
        let offset = shaper.line(self, glide.line, window).top_of(0) - OVER;
        let to = Scroll {
            line: glide.line,
            offset,
        };
        let to = self.settle(to, top_margin, height);
        let (way, left) = glide.left.get_or_insert_with(|| {
            let mut left = Moving::at(1.);
            left.go(0., VIEW, cx);
            (self.way(to, view * FAR, height), left)
        });
        let now = Scroll {
            line: to.line,
            offset: to.offset - *way * left.now(window, cx),
        };
        self.scroll = self.settle(now, top_margin, height);
        if left.is_moving() {
            self.glide = Some(glide);
        }
    }

    /// How far it is from the top of the view, but no more than `most`.
    fn way(&self, to: Scroll, most: Pixels, height: &impl Fn(&Self, usize) -> Pixels) -> Pixels {
        let from = self.scroll;
        let down = (to.line, to.offset) >= (from.line, from.offset);
        let (first, last) = if down { (from, to) } else { (to, from) };
        let mut way = last.offset - first.offset;
        for line in first.line..last.line {
            way += height(self, line);
            if way > most {
                break;
            }
        }
        let way = way.min(most);
        if down { way } else { -way }
    }
}
