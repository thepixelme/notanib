//! The line between the tabs and the list. It stays where it is while the list
//! scrolls, and has the one menu there is for that view: "Manage" for the
//! folders, "Sort" for the notes by date and for the bookmarks.

use super::sidebar::{LEFT, RIGHT, ROW};
use super::title_bar::press;
use super::*;
use crate::config::{Dated, Sort, View};
use crate::ease::Mark;
use crate::icons::{self, icon};
use gpui::{DragMoveEvent, Pixels, Point};

/// How high it is, with the hairline under it.
pub(super) const LINE: f32 = 46.;
/// This near to an end of the list it scrolls under a bookmark that is held, at
/// most so many points in a second.
const NEAR: f32 = 40.;
const FAST: f32 = 700.;

/// Chosen in "Sort".
#[derive(Action, Clone, Copy, PartialEq)]
#[action(namespace = notanib, no_json)]
pub enum SortBy {
    Timeline(Sort),
    Date(Dated),
    /// None is the writer's own order.
    Bookmarks(Option<Sort>),
}

#[derive(Default)]
pub(super) struct UnderTabs {
    shown: There<()>,
    button: Mark,
    held: Option<Held>,
}

impl UnderTabs {
    pub fn from_the_start() -> Self {
        Self {
            shown: There::from_the_start(()),
            ..Self::default()
        }
    }
}

/// A bookmark on its way to another place.
struct Held {
    path: PathBuf,
    before: Vec<PathBuf>,
    at: Point<Pixels>,
    /// It is over the list, not over a page where it would open.
    over: bool,
    scrolled: Option<Instant>,
}

impl Workspace {
    // The orders.

    /// Puts what the list shows in the order that was chosen. It comes with the
    /// note last changed first.
    pub(super) fn sort_listed(&self, listed: &mut [usize]) {
        let sort = match self.state.view {
            View::Folders => return,
            View::Timeline => {
                if self.state.timeline_date == Dated::Created
                    && self.state.timeline_sort != Sort::Name
                {
                    let created = |ix: &usize| std::cmp::Reverse(self.notes[*ix].created);
                    listed.sort_by_key(created);
                }
                self.state.timeline_sort
            }
            View::Bookmarks => match self.state.bookmark_sort {
                Some(sort) => sort,
                None => {
                    let order: HashMap<&PathBuf, usize> = self
                        .state
                        .bookmarks
                        .iter()
                        .enumerate()
                        .map(|(ix, path)| (path, ix))
                        .collect();
                    return listed.sort_by_key(|ix| order.get(&self.notes[*ix].path));
                }
            },
        };
        match sort {
            Sort::Newest => {}
            Sort::Oldest => listed.reverse(),
            Sort::Name => listed.sort_by_cached_key(|ix| self.notes[*ix].title.to_lowercase()),
        }
    }

    pub(super) fn sort_by(&mut self, by: &SortBy, _: &mut Window, cx: &mut Context<Self>) {
        match *by {
            SortBy::Timeline(sort) => self.state.timeline_sort = sort,
            SortBy::Date(date) => self.state.timeline_date = date,
            SortBy::Bookmarks(sort) => self.state.bookmark_sort = sort,
        }
        self.relist();
        self.list.scroll_to_item(0, ScrollStrategy::Top);
        self.remember();
        cx.notify();
    }

    // The writer's own order of the bookmarks.

    fn orders_bookmarks(&self) -> bool {
        self.state.view == View::Bookmarks
            && self.state.bookmark_sort.is_none()
            && !self.is_found()
            && self.listed.len() > 1
    }

    /// Puts a bookmark where the one on that row is.
    fn place_bookmark(&mut self, path: &Path, row: usize, cx: &mut Context<Self>) {
        let there = self.listed.get(row).map(|ix| self.notes[*ix].path.clone());
        let marks = &mut self.state.bookmarks;
        let find = |marks: &[PathBuf], path: &Path| marks.iter().position(|it| it == path);
        let (Some(from), Some(to)) = (find(marks, path), there.and_then(|it| find(marks, &it)))
        else {
            return;
        };
        if from != to {
            let mark = marks.remove(from);
            marks.insert(to, mark);
            self.relist();
            cx.notify();
        }
    }

    pub(super) fn move_bookmark(&mut self, by: isize, cx: &mut Context<Self>) {
        let Some(path) = self.current().map(Path::to_owned) else {
            return;
        };
        if !self.orders_bookmarks() {
            return;
        }
        let row = self.place_in_list(&path);
        let to = row.and_then(|row| row.checked_add_signed(by));
        if let Some(to) = to.filter(|to| *to < self.listed.len()) {
            self.place_bookmark(&path, to, cx);
            self.scroll_to(&path, ScrollStrategy::Nearest);
            self.remember();
        }
    }

    /// A note from the list is being dragged. Over the list a bookmark takes the
    /// place it is at, and anywhere else it goes back to its own.
    pub(super) fn drag_bookmark(
        &mut self,
        event: &DragMoveEvent<columns::Dragged>,
        cx: &mut Context<Self>,
    ) {
        let dragged = event.drag(cx);
        if dragged.from.is_some() || !self.orders_bookmarks() {
            return;
        }
        let path = dragged.path.clone();
        let at = event.event.position;
        let over = event.bounds.contains(&at);
        let before = &self.state.bookmarks;
        let held = self.under_tabs.held.get_or_insert_with(|| Held {
            path,
            before: before.clone(),
            at,
            over,
            scrolled: None,
        });
        (held.at, held.over) = (at, over);
        self.follow_bookmark(cx);
    }

    fn follow_bookmark(&mut self, cx: &mut Context<Self>) {
        let Some(held) = &self.under_tabs.held else {
            return;
        };
        if !held.over {
            if self.state.bookmarks != held.before {
                self.state.bookmarks.clone_from(&held.before);
                self.relist();
                cx.notify();
            }
            return;
        }
        let top = self.list.0.borrow().base_handle.bounds().top();
        let down = f32::from(held.at.y - top) - self.scrolled();
        let row = (down / ROW).max(0.) as usize;
        let path = held.path.clone();
        let last = self.listed.len().saturating_sub(1);
        self.place_bookmark(&path, row.min(last), cx);
    }

    pub(super) fn drop_bookmark(&mut self, cx: &mut Context<Self>) {
        if self.under_tabs.held.take().is_some() {
            self.remember();
            cx.notify();
        }
    }

    /// For each frame: scrolls towards the end that a held bookmark is near, and
    /// puts it back when it was let go of anywhere else.
    pub(super) fn hold_bookmark(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(held) = &mut self.under_tabs.held else {
            return;
        };
        if !cx.has_active_drag() {
            if self.state.bookmarks != held.before {
                self.state.bookmarks = std::mem::take(&mut held.before);
                self.relist();
            }
            self.under_tabs.held = None;
            return;
        }
        let list = self.list.0.borrow().base_handle.clone();
        let view = list.bounds();
        let up = 1. - f32::from(held.at.y - view.top()) / NEAR;
        let down = 1. - f32::from(view.bottom() - held.at.y) / NEAR;
        let speed = (down.clamp(0., 1.) - up.clamp(0., 1.)) * FAST;
        let mut offset = list.offset();
        let end = -list.max_offset().y;
        let is_over = (speed < 0. && offset.y >= px(0.)) || (speed > 0. && offset.y <= end);
        if !held.over || speed == 0. || is_over {
            held.scrolled = None;
            return;
        }
        let now = cx.background_executor().now();
        let since = held.scrolled.replace(now);
        let since = since.map_or(0., |since| (now - since).as_secs_f32().min(0.05));
        offset.y = (offset.y - px(speed * since)).clamp(end, px(0.));
        list.set_offset(offset);
        self.follow_bookmark(cx);
        window.request_animation_frame();
    }

    /// How strong a row is: the one in the hand is by the pointer.
    pub(super) fn is_in_hand(&self, path: &Path) -> bool {
        let held = self.under_tabs.held.as_ref();
        held.is_some_and(|held| held.path == path && held.over)
    }

    // Drawing.

    /// `left` is how far in the list starts.
    pub(super) fn under_tabs(
        &mut self,
        left: f32,
        theme: Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        // What was found has an order of its own.
        let wanted = !self.is_found() && self.has_folders();
        let shown = &mut self.under_tabs.shown;
        let seen = shown.follow(wanted.then_some(()), motion::SEARCH, window, cx);
        let ((), part, live) = seen?;
        let view = self.state.view;
        let word = match view {
            View::Folders => "Manage",
            View::Timeline | View::Bookmarks => "Sort",
        };
        let open = self.line_menu_is_open();
        let says = swap("says", word, motion::MENU, |word| {
            div().child(*word).into_any_element()
        });
        let button = press("under-tabs", word, theme)
            .aria_expanded(open)
            .relative()
            .h(px(34.))
            .pl(px(10.5 - RING))
            .pr(px(8. - RING))
            .gap(px(7.))
            .text_size(px(15.))
            .line_height(px(24.))
            .text_color(theme.ink)
            .child(glow(theme.hover, 6., RING).only(open))
            .child(crate::ease::marks(&self.under_tabs.button))
            .child(says)
            .child(icon(&icons::DOWN, theme.soft))
            .on_click(cx.listener(|this, _, window, cx| this.show_line_menu(window, cx)));
        let el = div()
            .relative()
            .h(px(LINE))
            .w_full()
            .child(
                div()
                    .absolute()
                    .top(px(6.))
                    .left(px(left + 12.))
                    .child(button),
            )
            .child(
                div()
                    .absolute()
                    .bottom_0()
                    .left(px(left + LEFT))
                    .right(px(RIGHT))
                    .h(px(1.))
                    .bg(theme.line),
            )
            .when(part < 1., |el| el.opacity(part));
        Some(unless(live, unfold("under-tabs-line", part, el)))
    }

    /// Where the menu of the line opens.
    pub(super) fn under_line_button(&self) -> Option<Point<Pixels>> {
        let button = self.under_tabs.button.get()?;
        Some(button.bottom_left() + gpui::point(px(0.), px(4.)))
    }
}
