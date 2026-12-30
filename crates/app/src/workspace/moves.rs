//! What moves in the window. Everything goes to its new place and size at once,
//! and these say how far the drawing has come. Nothing else waits for them.

use super::*;
use crate::motion::{self, Moving};
use gpui::Pixels;

/// How much of the note shows in the first frame after it was chosen. From
/// nothing, going through notes quickly would be a row of blank pages.
const FAINT: f32 = 0.25;

pub(super) struct Moves {
    /// Out from the binding: 0 is away, 1 all there.
    list: Moving,
    /// The outline, from the window's right edge.
    outline: Moving,
    /// How much of its width it has from the page. Over it, none.
    outline_room: Moving,
    /// The window's width in the last frame.
    whole: Pixels,
    /// The list's width, where 1 is ours.
    width: Moving,
    /// Into Focus.
    quiet: Moving,
    /// The note's words coming up.
    page: Moving,
    /// Down from the binding: 0 is the tail alone, 1 the whole ribbon.
    /// One for each page.
    ribbon: [Moving; 2],
    /// The pointer on the tail.
    warm: [Moving; 2],
    /// The formatting bar.
    bar: Moving,
    /// Its place under the page.
    foot: Moving,
    /// The place of the writing statistics, over that.
    count: Moving,
    /// The settings over the page.
    screen: Moving,
    /// From the light colours of every theme to the dark ones.
    dark: Moving,
    /// From the theme before to this one.
    colors: Option<(Theme, Theme, Moving)>,
    /// The same for how the writing is set.
    setting: Option<(Typography, Typography, Moving)>,
    /// The page whose words come up. None is all of them.
    faded: Option<usize>,
    /// What the last frame was of.
    before: Option<Before>,
}

#[derive(PartialEq)]
struct Before {
    narrow: bool,
    quiet: bool,
    notes: [Option<PathBuf>; 2],
    marked: [bool; 2],
    /// What an empty page says.
    empty: Option<Empty>,
}

/// Where everything is in the frame being drawn.
#[derive(Clone, Copy, Default)]
pub(super) struct Now {
    pub list: f32,
    pub outline: f32,
    pub outline_room: f32,
    pub width: f32,
    pub quiet: f32,
    pub page: f32,
    pub ribbon: [f32; 2],
    pub warm: [f32; 2],
    pub bar: f32,
    pub foot: f32,
    pub count: f32,
    pub screen: f32,
    pub dark: f32,
}

impl Default for Moves {
    fn default() -> Self {
        Self {
            list: Moving::at(0.),
            outline: Moving::at(0.),
            outline_room: Moving::at(0.),
            whole: px(0.),
            width: Moving::at(1.),
            quiet: Moving::at(0.),
            page: Moving::at(1.),
            ribbon: [Moving::at(0.); 2],
            warm: [Moving::at(0.); 2],
            bar: Moving::at(0.),
            foot: Moving::at(0.),
            count: Moving::at(0.),
            screen: Moving::at(0.),
            dark: Moving::at(0.),
            colors: None,
            setting: None,
            faded: None,
            before: None,
        }
    }
}

fn part(on: bool) -> f32 {
    if on { 1. } else { 0. }
}

impl Moves {
    /// How much of a page's words show.
    pub fn strength(&self, side: usize, page: f32) -> f32 {
        if self.faded.is_none_or(|faded| faded == side) {
            page
        } else {
            1.
        }
    }

    /// Before the first frame of all.
    pub fn not_begun(&self) -> bool {
        self.before.is_none()
    }

    pub fn outline_gone(&self) -> bool {
        self.outline.goal() == 0. && !self.outline.is_moving()
    }

    /// The page on the left is the one on the right from now on.
    pub fn swap_sides(&mut self) {
        self.ribbon.swap(0, 1);
        self.warm.swap(0, 1);
        if let Some(before) = &mut self.before {
            before.notes.swap(0, 1);
            before.marked.swap(0, 1);
        }
    }
}

impl Workspace {
    /// Sends everything to where it belongs by now.
    pub(super) fn set_moving(&mut self, window: &Window, cx: &App) -> Now {
        let list = part(self.folder.is_some() && self.list_shown());
        let outline = part(self.outline_shown());
        let outline_room = part(self.outline_shown() && !self.outline_over(window));
        let whole = window.viewport_size().width;
        let bar = part(self.bar_wanted(cx));
        // In Focus the place is kept, so that the bar neither moves the page nor
        // covers a word when it comes.
        let foot = part(self.state.format_bar || self.quiet);
        let count = part(self.statistics_shown());
        let width = self.list_width(window);
        let glides = std::mem::take(&mut self.width_glides);
        let notes = [0, 1].map(|side| self.note_on(side).map(|note| note.path.clone()));
        let now = Before {
            narrow: self.narrow,
            quiet: self.quiet,
            marked: notes.each_ref().map(|note| {
                let is_marked = |note| self.state.bookmarks.contains(note);
                note.as_ref().is_some_and(is_marked)
            }),
            notes,
            empty: self.empty_for(),
        };
        let dark = part(crate::themes::is_dark(self.appearance(window)));
        let moves = &mut self.moves;
        if width != self.width {
            // Under the pointer, or with the window's edge, it is there at once.
            if glides {
                moves.width.go(width / SIDEBAR_WIDTH, motion::LIST, cx);
            } else {
                moves.width.jump(width / SIDEBAR_WIDTH);
            }
            self.width = width;
        }
        let (quiet, ribbon) = (part(now.quiet), now.marked.map(part));
        match moves.before.take() {
            // The window opens with everything in its place.
            None => {
                moves.list.jump(list);
                moves.outline.jump(outline);
                moves.outline_room.jump(outline_room);
                moves.quiet.jump(quiet);
                for (moving, ribbon) in moves.ribbon.iter_mut().zip(ribbon) {
                    moving.jump(ribbon);
                }
                moves.bar.jump(bar);
                moves.foot.jump(foot);
                moves.count.jump(count);
                moves.page.jump(1.);
                moves.dark.jump(dark);
            }
            Some(before) => {
                if before.empty != now.empty && now.empty.is_some() {
                    moves.page.jump(FAINT);
                    moves.page.go(1., motion::SWITCH, cx);
                }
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
                moves.outline.go(outline, feel, cx);
                if moves.whole != whole {
                    // The same, when it no longer has the room, or has it again.
                    moves.outline_room.jump(outline_room);
                } else {
                    moves.outline_room.go(outline_room, feel, cx);
                }
                moves.quiet.go(quiet, motion::FOCUS, cx);
                moves.bar.go(bar, motion::PANEL, cx);
                let feel = if with_focus {
                    motion::FOCUS
                } else {
                    motion::PANEL
                };
                moves.foot.go(foot, feel, cx);
                moves.count.go(count, motion::PANEL, cx);
                for (side, moving) in moves.ribbon.iter_mut().enumerate() {
                    let feel = if before.notes[side] != now.notes[side] {
                        // Another note's ribbon, not one that was just let go.
                        motion::SWITCH
                    } else if now.marked[side] {
                        motion::DROP
                    } else {
                        motion::DRAW_BACK
                    };
                    moving.go(ribbon[side], feel, cx);
                }
            }
        }
        moves.dark.go(dark, motion::COLORS, cx);
        let screen = part(self.screen.is_some());
        moves.screen.go(screen, motion::SCREEN, cx);
        moves.before = Some(now);
        moves.whole = whole;
        Now {
            list: moves.list.now(window, cx),
            outline: moves.outline.now(window, cx),
            outline_room: moves.outline_room.now(window, cx),
            width: if moves.width.is_moving() {
                moves.width.now(window, cx) * SIDEBAR_WIDTH
            } else {
                width
            },
            quiet: moves.quiet.now(window, cx),
            page: moves.page.now(window, cx),
            ribbon: moves.ribbon.each_mut().map(|it| it.now(window, cx)),
            warm: moves.warm.each_mut().map(|it| it.now(window, cx)),
            bar: moves.bar.now(window, cx),
            foot: moves.foot.now(window, cx),
            count: moves.count.now(window, cx),
            screen: moves.screen.now(window, cx),
            dark: moves.dark.now(window, cx),
        }
    }

    /// Another note is on the page. While notes go by quickly, one fade serves
    /// them all.
    pub(super) fn fade_in(&mut self, side: Option<usize>, cx: &App) {
        if self.moves.page.is_moving() && self.moves.faded != side {
            self.moves.faded = None;
        } else {
            self.moves.faded = side;
        }
        if !self.moves.page.is_moving() {
            self.moves.page.jump(FAINT);
            self.moves.page.go(1., motion::SWITCH, cx);
        }
    }

    /// What is typed is never faint.
    pub(super) fn show_all(&mut self) {
        self.moves.page.jump(1.);
    }

    /// The window goes over to other colours.
    pub(super) fn color_to(&mut self, to: Theme, window: &mut Window, cx: &mut App) {
        let from = Theme::get(cx);
        self.moves.colors = None;
        if cx.reduce_motion() || self.moves.before.is_none() {
            cx.set_global(to);
        } else if from != to {
            let mut part = Moving::at(0.);
            part.go(1., motion::COLORS, cx);
            self.moves.colors = Some((from, to, part));
        }
        window.refresh();
    }

    /// The colours it is in, or on its way to.
    pub(super) fn theme(&self, cx: &App) -> Theme {
        let colors = self.moves.colors.as_ref();
        colors.map_or_else(|| Theme::get(cx), |(_, to, _)| *to)
    }

    /// The writing goes over to another setting. A typeface has nothing between
    /// it and the next.
    pub(super) fn set_to(&mut self, to: Typography, window: &mut Window, cx: &mut App) {
        let from = Typography::get(cx);
        self.moves.setting = None;
        if cx.reduce_motion() || self.moves.before.is_none() {
            cx.set_global(to);
        } else if from != to {
            let mut part = Moving::at(0.);
            part.go(1., motion::TYPE, cx);
            self.moves.setting = Some((from, to, part));
        }
        window.refresh();
    }

    /// The colours and the setting of the frame about to be drawn, for
    /// everything that is in it.
    pub(super) fn set_look(&mut self, window: &Window, cx: &mut App) {
        if let Some((from, to, part)) = &mut self.moves.colors {
            let now = part.now(window, cx);
            cx.set_global(from.toward(*to, now));
            if !part.is_moving() {
                cx.set_global(*to);
                self.moves.colors = None;
            }
        }
        if let Some((from, to, part)) = &mut self.moves.setting {
            let now = part.now(window, cx);
            cx.set_global(from.toward(to, now));
            if !part.is_moving() {
                cx.set_global(to.clone());
                self.moves.setting = None;
            }
        }
    }

    pub(super) fn warm_ribbon(&mut self, side: usize, on: bool, cx: &mut Context<Self>) {
        self.moves.warm[side].go(part(on), motion::HOVER, cx);
        cx.notify();
    }
}
