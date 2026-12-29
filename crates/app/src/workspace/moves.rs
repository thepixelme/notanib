//! What moves in the window. Everything goes to its new place and size at once,
//! and these say how far the drawing has come. Nothing else waits for them.

use super::*;
use crate::motion::{self, Moving};

/// How much of the note shows in the first frame after it was chosen. From
/// nothing, going through notes quickly would be a row of blank pages.
const FAINT: f32 = 0.25;

pub(super) struct Moves {
    /// Out from the binding: 0 is away, 1 all there.
    list: Moving,
    /// Into Focus.
    quiet: Moving,
    /// The note's words coming up.
    page: Moving,
    /// Down from the binding: 0 is the tail alone, 1 the whole ribbon.
    ribbon: Moving,
    /// The pointer on the tail.
    warm: Moving,
    /// The search over the view's name.
    search: Moving,
    /// The formatting bar.
    bar: Moving,
    /// What the last frame was of.
    before: Option<Before>,
}

#[derive(PartialEq)]
struct Before {
    narrow: bool,
    quiet: bool,
    note: Option<PathBuf>,
    marked: bool,
}

/// Where everything is in the frame being drawn.
#[derive(Clone, Copy, Default)]
pub(super) struct Now {
    pub list: f32,
    pub quiet: f32,
    pub page: f32,
    pub ribbon: f32,
    pub warm: f32,
    pub search: f32,
    pub bar: f32,
}

impl Default for Moves {
    fn default() -> Self {
        Self {
            list: Moving::at(0.),
            quiet: Moving::at(0.),
            page: Moving::at(1.),
            ribbon: Moving::at(0.),
            warm: Moving::at(0.),
            search: Moving::at(0.),
            bar: Moving::at(0.),
            before: None,
        }
    }
}

fn part(on: bool) -> f32 {
    if on { 1. } else { 0. }
}

impl Workspace {
    /// Sends everything to where it belongs by now.
    pub(super) fn set_moving(&mut self, window: &Window, cx: &App) -> Now {
        let list = part(self.folder.is_some() && self.list_shown());
        let bar = part(self.state.format_bar && !self.quiet);
        let note = self.note.as_ref().map(|note| &note.path);
        let now = Before {
            narrow: self.narrow,
            quiet: self.quiet,
            marked: note.is_some_and(|note| self.state.bookmarks.contains(note)),
            note: note.cloned(),
        };
        let moves = &mut self.moves;
        let (quiet, ribbon) = (part(now.quiet), part(now.marked));
        match moves.before.take() {
            // The window opens with everything in its place.
            None => {
                moves.list.jump(list);
                moves.quiet.jump(quiet);
                moves.ribbon.jump(ribbon);
                moves.bar.jump(bar);
                moves.page.jump(1.);
            }
            Some(before) => {
                if before.narrow != now.narrow {
                    // Dragging the window's edge did this, and that is movement
                    // enough.
                    moves.list.jump(list);
                }
                let with_focus = before.quiet != now.quiet;
                let feel = if with_focus {
                    motion::FOCUS
                } else {
                    motion::LIST
                };
                moves.list.go(list, feel, cx);
                moves.quiet.go(quiet, motion::FOCUS, cx);
                moves.bar.go(bar, motion::PANEL, cx);
                let feel = if before.note != now.note {
                    // Another note's ribbon, not one that was just let go.
                    motion::SWITCH
                } else if now.marked {
                    motion::DROP
                } else {
                    motion::DRAW_BACK
                };
                moves.ribbon.go(ribbon, feel, cx);
            }
        }
        moves
            .search
            .go(part(self.search.is_some()), motion::SEARCH, cx);
        moves.before = Some(now);
        Now {
            list: moves.list.now(window, cx),
            quiet: moves.quiet.now(window, cx),
            page: moves.page.now(window, cx),
            ribbon: moves.ribbon.now(window, cx),
            warm: moves.warm.now(window, cx),
            search: moves.search.now(window, cx),
            bar: moves.bar.now(window, cx),
        }
    }

    /// Another note is on the page. While notes go by quickly, one fade serves
    /// them all.
    pub(super) fn fade_in(&mut self, cx: &App) {
        if !self.moves.page.is_moving() {
            self.moves.page.jump(FAINT);
            self.moves.page.go(1., motion::SWITCH, cx);
        }
    }

    /// What is typed is never faint.
    pub(super) fn show_all(&mut self) {
        self.moves.page.jump(1.);
    }

    pub(super) fn warm_ribbon(&mut self, on: bool, cx: &mut Context<Self>) {
        self.moves.warm.go(part(on), motion::HOVER, cx);
        cx.notify();
    }
}
