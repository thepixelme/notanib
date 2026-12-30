//! How the pages lie in the window: one, or two with a line between them, and
//! the tabs over them. Everything has its new size from the first frame, so
//! lines of text break once, and only the line between the pages travels.

use super::pages::Step;
use super::sidebar::menu_shadow;
use super::title_bar::tip_for;
use super::*;
use crate::ease::Few;
use crate::editor::Page;
use crate::icons::{self, FOOT, icon};
use crate::keys::CloseTab;
use crate::motion::Moving;
use crate::open::{LEFT, RIGHT};
use gpui::{
    Bounds, CursorStyle, DragMoveEvent, Font, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Point, ScrollEvent, canvas,
};

/// Two pages are never narrower than this. With less room one of them folds.
const LEAST: f32 = 360.;
/// How wide a folded page is.
pub(super) const FOLDED: f32 = 44.;
/// The row of tabs, and a tab in it.
const ROW: f32 = 44.;
const HIGH: f32 = 36.;
const START: f32 = 14.;
const WIDEST: f32 = 230.;
const NARROWEST: f32 = 92.;
/// A longer name is cut to this and no further, so that it can still be read.
const CUT: f32 = 136.;
/// Before a name, and after it, where the cross is.
const BEFORE: f32 = 15.;
const AFTER: f32 = 34.;
const SIZE: f32 = 15.;
/// How far an arrow key moves the line between the pages.
const STEP: f32 = 20.;
/// A spring rests within a thousandth of what it counts in.
const UNIT: f32 = 100.;

/// What a page is called while its note is being chosen.
const PICK: &str = "Open a note";

#[derive(Clone, Copy, Debug, PartialEq)]
enum Shape {
    One,
    Two,
    /// This page has the room, and the other is a strip with its name.
    Folded(usize),
    /// Focus shows the page that is written on.
    Alone(usize),
    /// The page on this side is going.
    Closing(usize),
}

/// Where the pages are in this frame.
#[derive(Clone, Copy)]
struct Laid {
    shape: Shape,
    /// The room there is, and how much of it the left page has by now.
    room: f32,
    split: f32,
    /// How wide the pages are when they get there.
    wide: [f32; 2],
    /// How far the tabs are there.
    row: f32,
}

impl Default for Laid {
    fn default() -> Self {
        Self {
            shape: Shape::One,
            room: 0.,
            split: 1.,
            wide: [0.; 2],
            row: 0.,
        }
    }
}

pub(super) struct Columns {
    split: Moving,
    row: Moving,
    before: Option<(Laid, f32)>,
    now: Laid,
    /// The page that just came, until it is there.
    fresh: Option<usize>,
    pub strips: [Strip; 2],
    /// The line was moved by a key or a double-click.
    glides: bool,
    /// The line is held, this far from its middle.
    held: Option<f32>,
    over: Option<Over>,
    zones: There<(f32, f32)>,
    /// The strokes in the list for the note on the other page. More than one
    /// while the pages change places.
    pub marks: Few<PathBuf>,
    /// The row under the pointer, which shows its small book.
    pub warm: Few<u64>,
}

impl Default for Columns {
    fn default() -> Self {
        Self {
            split: Moving::at(1.),
            row: Moving::at(0.),
            before: None,
            now: Laid::default(),
            fresh: None,
            strips: Default::default(),
            glides: false,
            held: None,
            over: None,
            zones: There::default(),
            marks: Few::default(),
            warm: Few::default(),
        }
    }
}

/// A page that closed, while it is still seen.
pub(super) struct Gone {
    side: usize,
    editor: Option<Entity<Editor>>,
    tabs: Vec<PathBuf>,
    on: usize,
}

/// A note under the pointer, from the list or from a tab.
#[derive(Clone)]
pub(super) struct Dragged {
    /// The page whose tab it is. From the list, it is none.
    pub from: Option<usize>,
    pub path: PathBuf,
    pub title: SharedString,
}

/// Where it would go.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Over {
    spot: Spot,
    /// The part of the room that shows it, or where between two tabs.
    from: f32,
    long: f32,
}

/// The note's name, by the pointer.
pub(super) struct Ghost(SharedString, Point<Pixels>);

impl Render for Ghost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::get(cx);
        // A drag is drawn from where the thing itself was.
        div().pl(self.1.x + px(10.)).pt(self.1.y + px(6.)).child(
            div()
                .max_w(px(WIDEST))
                .px(px(12.))
                .py(px(5.))
                .bg(theme.paper)
                .border_1()
                .border_color(theme.edge.unwrap_or(theme.line))
                .rounded(px(5.))
                .shadow(vec![menu_shadow()])
                .font(Typography::get(cx).text)
                .text_size(px(SIZE))
                .line_height(px(22.))
                .text_color(theme.ink)
                .truncate()
                .child(self.0.clone()),
        )
    }
}

pub(super) fn ghost(dragged: &Dragged, at: Point<Pixels>, cx: &mut App) -> Entity<Ghost> {
    let title = dragged.title.clone();
    cx.new(|_| Ghost(title, at))
}

struct Tab {
    note: PathBuf,
    name: SharedString,
    start: Moving,
    long: Moving,
    gone: bool,
}

/// The tabs of one page.
pub(super) struct Strip {
    tabs: Vec<Tab>,
    sheet: (Moving, Moving),
    /// How far it is scrolled, where there are more than fit.
    along: Moving,
    most: f32,
    room: f32,
    on: Option<PathBuf>,
}

impl Default for Strip {
    fn default() -> Self {
        Self {
            tabs: Vec::new(),
            sheet: (Moving::at(0.), Moving::at(0.)),
            along: Moving::at(0.),
            most: 0.,
            room: 0.,
            on: None,
        }
    }
}

/// One frame of it.
struct Drawn {
    tabs: Vec<(PathBuf, SharedString, f32, f32, bool)>,
    sheet: (f32, f32),
    along: f32,
}

/// How long the tabs are: as their names, or shorter, the longest first, until
/// they fit. Below the least they don't, and the row scrolls.
fn longs(names: &[f32], room: f32) -> Vec<f32> {
    // Letter by letter a name is a little longer than as a whole, and that is
    // how it is seen whether it has to be cut.
    let own = |name: &f32| (name * 1.04 + BEFORE + AFTER).ceil() + 1.;
    let own = |name: &f32| own(name).clamp(NARROWEST, WIDEST);
    let mut longs: Vec<f32> = names.iter().map(own).collect();
    let mut most = WIDEST;
    while longs.iter().sum::<f32>() > room && most > CUT {
        most = (most - 1.).max(CUT);
        for long in &mut longs {
            *long = long.min(most);
        }
    }
    longs
}

impl Strip {
    pub(super) fn renamed(&mut self, from: &Path, to: &Path) {
        for tab in self.tabs.iter_mut().filter(|tab| tab.note == from) {
            tab.note = to.to_owned();
            tab.name = store::title(to).into();
        }
        if self.on.as_deref() == Some(from) {
            self.on = Some(to.to_owned());
        }
    }

    fn follow(
        &mut self,
        notes: &[(PathBuf, SharedString)],
        on: usize,
        room: f32,
        font: &Font,
        window: &Window,
        cx: &App,
    ) {
        let names: Vec<f32> = notes
            .iter()
            .map(|(_, name)| tabs::wide(name, font, SIZE, window))
            .collect();
        let longs = longs(&names, room - START * 2.);
        // It was away, or only the window's edge moved: then all is in place.
        let known = |note: &PathBuf| self.tabs.iter().any(|tab| tab.note == *note && !tab.gone);
        let same = notes.len() == self.tabs.iter().filter(|tab| !tab.gone).count()
            && notes.iter().all(|(note, _)| known(note));
        let jump = !notes.iter().any(|(note, _)| known(note)) || same && self.room != room;
        self.room = room;
        if jump {
            self.tabs.clear();
        }
        let mut before = std::mem::take(&mut self.tabs);
        let mut start = START;
        for ((note, name), long) in notes.iter().zip(&longs) {
            let known = before.iter().position(|tab| tab.note == *note);
            let mut tab = match known {
                Some(ix) => before.remove(ix),
                None => Tab {
                    note: note.clone(),
                    name: name.clone(),
                    start: Moving::at(start / UNIT),
                    long: Moving::at(if jump { long / UNIT } else { 0. }),
                    gone: false,
                },
            };
            tab.name = name.clone();
            tab.gone = false;
            tab.start.go(start / UNIT, motion::MOVE, cx);
            tab.long.go(long / UNIT, motion::MOVE, cx);
            self.tabs.push(tab);
            start += long;
        }
        self.most = (start + START - room).max(0.);
        // The others close where they are.
        for mut tab in before {
            tab.gone = true;
            tab.long.go(0., motion::DELETE, cx);
            if tab.long.is_moving() {
                self.tabs.push(tab);
            }
        }
        let place = longs.iter().take(on).sum::<f32>() + START;
        let long = longs.get(on).copied().unwrap_or(0.);
        let now = notes.get(on).map(|(note, _)| note.clone());
        if jump {
            self.sheet.0.jump(place / UNIT);
            self.sheet.1.jump(long / UNIT);
        } else {
            self.sheet.0.go(place / UNIT, motion::MARK, cx);
            self.sheet.1.go(long / UNIT, motion::MARK, cx);
        }
        // The one that shows is all in view.
        if self.on != now || jump || !same {
            let along = self.along.goal() * UNIT;
            let least = place + long + START - room;
            let to = along.min(place - START).max(least).clamp(0., self.most);
            if jump {
                self.along.jump(to / UNIT);
            } else {
                self.along.go(to / UNIT, motion::MARK, cx);
            }
            self.on = now;
        }
    }

    fn draw(&mut self, window: &Window, cx: &App) -> Drawn {
        let tabs = self.tabs.iter_mut().map(|tab| {
            let start = tab.start.now(window, cx) * UNIT;
            let long = tab.long.now(window, cx) * UNIT;
            (tab.note.clone(), tab.name.clone(), start, long, tab.gone)
        });
        let tabs = tabs.collect();
        self.tabs.retain(|tab| !tab.gone || tab.long.is_moving());
        Drawn {
            tabs,
            sheet: (
                self.sheet.0.now(window, cx) * UNIT,
                self.sheet.1.now(window, cx) * UNIT,
            ),
            along: self.along.now(window, cx) * UNIT,
        }
    }

    /// Between which tabs something at this place would go, and where that is.
    fn gap(&self, at: f32) -> (usize, f32) {
        let at = at + self.along.goal() * UNIT;
        let live: Vec<&Tab> = self.tabs.iter().filter(|tab| !tab.gone).collect();
        let place = |tab: &Tab| (tab.start.goal() * UNIT, tab.long.goal() * UNIT);
        let ix = live.partition_point(|tab| {
            let (start, long) = place(tab);
            start + long / 2. < at
        });
        let line = match live.get(ix) {
            Some(tab) => place(tab).0,
            None => live.last().map_or(START, |tab| {
                let (start, long) = place(tab);
                start + long
            }),
        };
        (ix, line - self.along.goal() * UNIT)
    }
}

impl Workspace {
    /// Whether the other side is there for a note to be chosen in.
    pub(super) fn is_picking(&self) -> bool {
        let choosing = self.finder.as_ref().is_some_and(|open| open.beside);
        let coming = self.picked && self.opening.is_some();
        (choosing || coming) && !self.state.open.is_two()
    }

    /// The page where a note was to be chosen goes again.
    pub(super) fn leave_pick(&mut self, was: bool) {
        if was && !self.state.open.is_two() {
            self.gone = Some(Gone {
                side: RIGHT,
                editor: None,
                tabs: vec![PathBuf::from(PICK)],
                on: 0,
            });
        }
    }

    /// Before the pages become what is planned: which one comes, which one goes,
    /// and which only has another note.
    pub(super) fn follow_pages(&mut self, plan: &Open, cx: &App) {
        let was = &self.state.open;
        if self.columns.before.is_none() || was.is_empty() || plan.is_empty() {
            self.gone = None;
            self.fade_in(None, cx);
            return;
        }
        let picked = std::mem::take(&mut self.picked);
        match (was.is_two(), plan.is_two()) {
            (false, true) => {
                let new = plan.at();
                self.gone = None;
                self.columns.fresh = Some(new);
                if !(picked && new == RIGHT) {
                    self.columns.split.jump(if new == RIGHT { 1. } else { 0. });
                }
                if new == LEFT {
                    self.columns.strips.swap(LEFT, RIGHT);
                    self.moves.swap_sides();
                }
            }
            (true, false) => {
                let left = was.side_in(LEFT, plan).is_none();
                let side = if left { LEFT } else { RIGHT };
                // It may be on its way to the page that stays.
                let shown = was.shown(side);
                let goes = plan.shown(LEFT) == shown && was.shown(1 - side) != shown;
                let editor = self.editor_on(side).filter(|_| !goes);
                let gone = Gone {
                    side,
                    editor: editor.cloned(),
                    tabs: was.tabs(side).to_vec(),
                    on: was.on(side),
                };
                self.gone = Some(gone);
                self.columns.fresh = None;
                if side == LEFT {
                    self.moves.swap_sides();
                }
            }
            _ => {
                let changed = |side: &usize| was.shown(*side) != plan.shown(*side);
                let changed: Vec<usize> = [LEFT, RIGHT].into_iter().filter(changed).collect();
                match changed[..] {
                    [] => {}
                    [side] => self.fade_in(Some(side), cx),
                    _ => self.fade_in(None, cx),
                }
            }
        }
    }

    /// How much of the room the left page has by now.
    #[cfg(test)]
    pub(super) fn split_now(&self) -> f32 {
        self.columns.now.split
    }

    fn room(&self, window: &Window) -> f32 {
        let whole = f32::from(window.viewport_size().width);
        let beside = !self.narrow && self.folder.is_some() && self.list_shown();
        whole - if beside { self.width } else { 0. }
    }

    /// Sends the pages to where they belong by now.
    pub(super) fn set_columns(&mut self, window: &Window, cx: &App) {
        let other = self.other.as_ref().map(|note| note.path.clone());
        let marks = &mut self.columns.marks;
        marks.follow(other, motion::MARK, window, cx);
        let warm = self.warm_row.filter(|_| !cx.has_active_drag());
        let rows = &mut self.columns.warm;
        rows.follow(warm, motion::HOVER, window, cx);
        if !cx.has_active_drag() {
            self.columns.over = None;
        }
        let whole = f32::from(window.viewport_size().width);
        let room = self.room(window);
        let picking = self.is_picking();
        let open = &self.state.open;
        let two = open.is_two() || picking;
        let at = if picking { RIGHT } else { open.at() };
        let share = self.state.page_share.unwrap_or(0.5).clamp(0., 1.);
        let left = (room * share).round();
        let left = left.clamp(LEAST.min(room / 2.), (room - LEAST).max(room / 2.));
        let pair = [left, room - left];
        let shape = match &self.gone {
            Some(gone) => Shape::Closing(gone.side),
            None if !two => Shape::One,
            None if self.quiet => Shape::Alone(at),
            None if room < 2. * LEAST => Shape::Folded(at),
            None => Shape::Two,
        };
        let folded = (room - FOLDED).max(0.);
        let away = |side: usize| if side == LEFT { 0. } else { 1. };
        let (split, wide) = match shape {
            Shape::One => (1., [room; 2]),
            Shape::Two => (left / room.max(1.), pair),
            Shape::Folded(LEFT) => (folded / room.max(1.), [folded; 2]),
            Shape::Folded(_) => (FOLDED / room.max(1.), [folded; 2]),
            Shape::Alone(side) | Shape::Closing(side) => {
                let stays = if matches!(shape, Shape::Alone(_)) {
                    side
                } else {
                    1 - side
                };
                let mut wide = pair;
                wide[stays] = room;
                (away(1 - stays), wide)
            }
        };
        let row = (open.is_many() || picking) && !self.quiet;
        let row = if row { 1. } else { 0. };
        let columns = &mut self.columns;
        let glides = std::mem::take(&mut columns.glides);
        match columns.before {
            None => {
                columns.split.jump(split);
                columns.row.jump(row);
            }
            Some((before, was)) => {
                let resized = was != whole;
                if shape == Shape::One {
                    columns.split.jump(split);
                } else if resized && before.shape != Shape::One {
                    // The window's edge did this.
                    columns.split.jump(split);
                } else if before.shape != shape || glides {
                    if before.shape == Shape::One
                        && columns.split.goal() == 1.
                        && shape != Shape::One
                        && columns.fresh.is_none()
                    {
                        columns.fresh = Some(RIGHT);
                    }
                    if let (Shape::Alone(at), Shape::Two) = (before.shape, shape) {
                        columns.fresh = Some(1 - at);
                    }
                    let feel = if self.quiet || matches!(before.shape, Shape::Alone(_)) {
                        motion::FOCUS
                    } else {
                        motion::LIST
                    };
                    columns.split.go(split, feel, cx);
                } else if columns.split.goal() != split {
                    if columns.split.is_moving() {
                        columns.split.go(split, motion::LIST, cx);
                    } else {
                        columns.split.jump(split);
                    }
                }
                let feel = if self.quiet != matches!(before.shape, Shape::Alone(_)) {
                    motion::FOCUS
                } else {
                    motion::PANEL
                };
                columns.row.go(row, feel, cx);
            }
        }
        let laid = Laid {
            shape,
            room,
            split: columns.split.now(window, cx),
            wide,
            row: columns.row.now(window, cx),
        };
        columns.before = Some((laid, whole));
        columns.now = laid;
        if !columns.split.is_moving() {
            columns.fresh = None;
            if let Shape::Closing(side) = shape {
                self.gone = None;
                if side == LEFT {
                    columns.strips.swap(LEFT, RIGHT);
                }
                columns.strips[RIGHT] = Strip::default();
                columns.split.jump(1.);
                columns.now = Laid {
                    shape: Shape::One,
                    split: 1.,
                    wide: [room; 2],
                    ..laid
                };
                columns.before = Some((columns.now, whole));
            }
        }
    }

    /// The side of the window that a page is on, which is another than its own
    /// for as long as the left one closes.
    fn place_of(&self, side: usize) -> usize {
        match &self.gone {
            Some(gone) => 1 - gone.side,
            None => side,
        }
    }

    /// From the right edge of the page that is written on to the window's.
    pub(super) fn right_of_page(&self, whole: f32) -> f32 {
        let laid = self.columns.now;
        if laid.shape == Shape::One || self.place_of(self.state.open.at()) == RIGHT {
            0.
        } else {
            whole * (1. - laid.split)
        }
    }

    /// How wide the page is that is written on.
    pub(super) fn width_of_page(&self, whole: f32) -> f32 {
        let laid = self.columns.now;
        if laid.shape == Shape::One {
            whole
        } else if self.place_of(self.state.open.at()) == RIGHT {
            whole * (1. - laid.split)
        } else {
            whole * laid.split
        }
    }

    /// The pages, in the room beside the list.
    pub(super) fn draw_columns(
        &mut self,
        whole: Pixels,
        mut news: Vec<(usize, AnyElement)>,
        theme: Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let laid = self.columns.now;
        let edge = if laid.shape == Shape::One {
            whole
        } else {
            window.pixel_snap(whole * laid.split)
        };
        let mut pages = Vec::new();
        for place in [LEFT, RIGHT] {
            let (from, wide) = if place == LEFT {
                (px(0.), edge)
            } else {
                (edge, whole - edge)
            };
            // The page with the keyboard is drawn before there is any of it to
            // see, or the first letters would go nowhere.
            let writes = if self.is_picking() {
                place == RIGHT
            } else {
                place == self.place_of(self.state.open.at())
            };
            if wide <= px(0.) && !(writes && laid.shape != Shape::One) {
                continue;
            }
            let here = news
                .iter()
                .position(|(side, _)| self.place_of(*side) == place);
            let mut mine = Vec::new();
            if here.is_some() {
                let (now, later) = std::mem::take(&mut news)
                    .into_iter()
                    .partition(|(side, _)| self.place_of(*side) == place);
                news = later;
                mine = now;
            }
            let mine = mine.into_iter().map(|(_, el)| el).collect();
            let page = self.column(place, wide, mine, theme, window, cx);
            pages.push(
                div()
                    .absolute()
                    .top_0()
                    .left(from)
                    .w(wide)
                    .h_full()
                    .overflow_hidden()
                    .child(page),
            );
        }
        let line = (laid.shape != Shape::One && edge > px(0.) && edge < whole).then(|| {
            div()
                .absolute()
                .top_0()
                .left(edge)
                .w(px(1.))
                .h_full()
                .bg(theme.line)
        });
        let grip = (laid.shape == Shape::Two).then(|| self.grip(edge, theme, cx));
        let over = self.columns.over;
        let page = over.filter(|over| !matches!(over.spot, Spot::Row(..)));
        let zone = page.map(|over| (over.from, over.long));
        let zone = self.columns.zones.follow(zone, motion::HOVER, window, cx);
        let zone = zone.map(|((from, long), part, _)| {
            let zone = div()
                .absolute()
                .top(px(ROW * laid.row))
                .bottom_0()
                .left(whole * from)
                .w(whole * long)
                .bg(theme.accent.opacity(0.13 * part));
            crate::ease::inert(zone)
        });
        let mark = over.filter(|over| matches!(over.spot, Spot::Row(..)));
        let mark = mark.map(|over| {
            let mark = div()
                .absolute()
                .top(px(ROW - HIGH + 4.))
                .h(px(HIGH - 8.))
                .left(whole * over.from - px(1.))
                .w(px(2.))
                .rounded(px(1.))
                .bg(theme.accent);
            crate::ease::inert(mark)
        });
        div()
            .id("pages")
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .on_drag_move(cx.listener(|this, event: &DragMoveEvent<Dragged>, _, cx| {
                this.drag_over(event, cx);
            }))
            .on_drop(cx.listener(|this, dragged: &Dragged, window, cx| {
                if let Some(over) = this.columns.over.take() {
                    let step = match dragged.from {
                        Some(from) => Step::Move(from, dragged.path.clone(), over.spot),
                        None => Step::Open(dragged.path.clone(), over.spot),
                    };
                    this.arrange(step, true, window, cx);
                }
                cx.notify();
            }))
            .children(pages)
            .children(line)
            .children(grip)
            .children(zone)
            .children(mark)
            .into_any_element()
    }

    /// One page with its tabs, on this side of the window.
    fn column(
        &mut self,
        place: usize,
        wide: Pixels,
        news: Vec<AnyElement>,
        theme: Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let laid = self.columns.now;
        let closing = self.gone.as_ref().is_some_and(|gone| gone.side == place);
        let side = if self.gone.is_some() { LEFT } else { place };
        let picking = self.is_picking() && place == RIGHT;
        let whole = px(laid.wide[place]);
        let row = self.tab_row(place, closing, picking, theme, window, cx);
        let editor = if closing {
            self.gone.as_ref().and_then(|gone| gone.editor.clone())
        } else {
            self.editor_on(side).cloned()
        };
        let aside = self.aside(place, closing, wide, whole, window, cx);
        let page: AnyElement = if picking {
            match self.finder.as_ref().map(|open| open.finder.clone()) {
                Some(finder) => {
                    finder.update(cx, |finder, _| finder.within = Some(whole));
                    finder.into_any_element()
                }
                None => div().into_any_element(),
            }
        } else if let Some(editor) = editor {
            editor.into_any_element()
        } else {
            match self
                .empty_for()
                .filter(|_| !closing && laid.shape == Shape::One)
            {
                Some(why) => self.empty(why, theme, window, cx),
                None => div().into_any_element(),
            }
        };
        let strength = self.moves.strength(side, self.now.page);
        let ribbon = (!closing && !picking).then(|| self.ribbon(side, whole, theme, window, cx));
        let offer = (!closing && !picking).then(|| self.offer(side, whole, theme, window, cx));
        let page = div()
            .id("page")
            .relative()
            .flex_1()
            .min_h_0()
            .when(!closing && !picking, |el| {
                // Whatever is pressed on a page, that is the one it is about.
                el.capture_any_mouse_down(cx.listener(move |this, _, window, cx| {
                    this.turn(side, window, cx);
                }))
                .capture_action(cx.listener(
                    move |this, _: &crate::editor::MoveDown, window, cx| {
                        if this.go_to_offer(side, window, cx) {
                            cx.stop_propagation();
                        }
                    },
                ))
            })
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left(aside)
                    .w(whole)
                    .h_full()
                    .when(!closing && strength < 1., |el| el.opacity(strength))
                    .child(page)
                    .children(ribbon.flatten())
                    .children(offer.flatten()),
            );
        // Folded, only a strip of it is left, with its name.
        let fold = matches!(laid.shape, Shape::Folded(at) if self.place_of(at) != place);
        let away = (f32::from(wide) - FOLDED) / (laid.room - 2. * FOLDED).max(1.);
        let fold = if fold { 1. - away.clamp(0., 1.) } else { 0. };
        let strip = (fold > 0.).then(|| self.folded(place, side, fold, theme, window, cx));
        let count = self.statistics_place(theme, window);
        let el = div()
            .id(("column", place))
            .role(Role::Group)
            .aria_label(if place == LEFT {
                "Left page"
            } else {
                "Right page"
            })
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .when(fold < 1., |el| {
                el.children(row).children(news).child(page).children(count)
            })
            .children(strip);
        unless(!closing, el)
    }

    /// How far the page is from its own place. One that stays keeps its words
    /// where they were, and they glide to where they will be. One that comes or
    /// goes does so with the line between the pages.
    fn aside(
        &self,
        place: usize,
        closing: bool,
        now: Pixels,
        whole: Pixels,
        window: &Window,
        cx: &App,
    ) -> Pixels {
        if (now - whole).abs() < px(1.) {
            return px(0.);
        }
        let shape = self.columns.now.shape;
        let carried = closing
            || self.columns.fresh == Some(place)
            || matches!(shape, Shape::Folded(_))
            || matches!(shape, Shape::Alone(at) if at != place);
        if carried {
            return if place == LEFT { now - whole } else { px(0.) };
        }
        if self.narrow && shape == Shape::One {
            return px(0.);
        }
        let height = window.viewport_size().height;
        let typography = Typography::get(cx);
        let start = |width| {
            let page = Page::new(&typography, gpui::size(width, height), false, window);
            (width - page.width) / 2.
        };
        window.pixel_snap(start(now) - start(whole))
    }

    fn folded(
        &mut self,
        place: usize,
        side: usize,
        part: f32,
        theme: Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.read_letters(cx);
        let name: SharedString = match self.note_on(side) {
            Some(note) => store::title(&note.path).into(),
            None => "".into(),
        };
        let font = Typography::get(cx).text;
        let room = f32::from(window.viewport_size().height) - title_bar::HEIGHT - 80.;
        let measure = |word: &SharedString| tabs::wide(word, &font, SIZE, window);
        let short = tabs::cut(&name, room.max(40.), measure);
        let long = measure(&short);
        let warm = self.columns.over.is_some();
        let el = div()
            .id("folded")
            .role(Role::Button)
            .aria_label(format!("Go to {name}"))
            .tab_index(0)
            .absolute()
            .top_0()
            .h_full()
            .w(px(FOLDED))
            .map(|el| {
                if place == LEFT {
                    el.left_0()
                } else {
                    el.right_0()
                }
            })
            .flex()
            .flex_col()
            .items_center()
            .pt(px(24.))
            .bg(theme.head)
            .text_color(theme.soft)
            .cursor_pointer()
            .when(part < 1., |el| el.opacity(part))
            .child(glow(tabs::fold(theme), 0., 0.).held(warm))
            .child(tabs::Sideways::new(short, long, font.family))
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(cx.listener(move |this, _, window, cx| {
                this.go_to_side(side, window, cx);
            }));
        unless(part >= 0.5, focus_ring(el, theme))
    }

    // The tabs.

    fn tab_row(
        &mut self,
        place: usize,
        closing: bool,
        picking: bool,
        theme: Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let laid = self.columns.now;
        if laid.row <= 0. {
            self.columns.strips[place] = Strip::default();
            return None;
        }
        let open = &self.state.open;
        let side = if self.gone.is_some() { LEFT } else { place };
        let (notes, on) = match &self.gone {
            Some(gone) if closing => (gone.tabs.clone(), gone.on),
            _ if picking => (vec![PathBuf::from(PICK)], 0),
            _ => (open.tabs(side).to_vec(), open.on(side)),
        };
        let here = picking || !closing && side == open.at() && !self.is_picking();
        let notes: Vec<(PathBuf, SharedString)> = notes
            .into_iter()
            .map(|note| {
                let name = store::title(&note).into();
                (note, name)
            })
            .collect();
        let font = Typography::get(cx).text;
        let strip = &mut self.columns.strips[place];
        strip.follow(&notes, on, laid.wide[place], &font, window, cx);
        let drawn = strip.draw(window, cx);
        let (start, long) = drawn.sheet;
        let sheet = div()
            .absolute()
            .bottom_0()
            .left(px(start - FOOT))
            .w(px(long + 2. * FOOT))
            .h(px(HIGH))
            .child(
                icon(&icons::FOOT_BEFORE, theme.paper)
                    .absolute()
                    .bottom_0()
                    .left_0(),
            )
            .child(
                icon(&icons::FOOT_AFTER, theme.paper)
                    .absolute()
                    .bottom_0()
                    .right_0(),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(px(FOOT))
                    .right(px(FOOT))
                    .rounded_t(px(FOOT))
                    .bg(theme.paper),
            );
        // On the page that isn't written on it only shows which one is open.
        let sheet = turned("sheet", here, motion::MARK, sheet, |el, part| {
            el.opacity(0.45 + 0.55 * part)
        });
        let count = notes.len();
        let shown = notes.get(on).map(|(note, _)| note.clone());
        let tabs = drawn
            .tabs
            .into_iter()
            .map(|(note, name, start, long, gone)| {
                let ix = notes.iter().position(|(it, _)| *it == note).unwrap_or(0);
                let on = shown.as_ref() == Some(&note);
                let look = Look {
                    side,
                    on,
                    here,
                    ix,
                    count,
                };
                let el = self
                    .tab_of(note, name, look, theme, cx)
                    .left(px(start))
                    .w(px(long));
                unless(!gone, el)
            });
        let tabs = tabs.collect::<Vec<_>>();
        let along = div()
            .absolute()
            .top_0()
            .left(px(-drawn.along))
            .w_full()
            .h_full()
            .child(sheet)
            .children(tabs);
        let row = div()
            .id("tab-row")
            .role(Role::RadioGroup)
            .aria_label("Open notes")
            .relative()
            .flex_none()
            .w(px(laid.wide[place]))
            .h(px(ROW))
            .overflow_hidden()
            .bg(theme.head)
            .font(font)
            .text_size(px(SIZE))
            .line_height(px(24.))
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_scroll(cx.listener(move |this, event: &ScrollEvent, _, cx| {
                let by = event.delta.pixel_delta(px(24.));
                let by = if by.x.abs() > by.y.abs() { by.x } else { by.y };
                let strip = &mut this.columns.strips[place];
                let to = strip.along.goal() * UNIT - f32::from(by);
                strip.along.jump(to.clamp(0., strip.most) / UNIT);
                cx.notify();
            }))
            .child(along);
        let row = div()
            .flex_none()
            .h(window.pixel_snap(px(ROW * laid.row)))
            .overflow_hidden()
            .bg(theme.head)
            .flex()
            .flex_col()
            .justify_end()
            .child(row);
        Some(unless(laid.row >= 0.5, row))
    }

    fn tab_of(
        &self,
        note: PathBuf,
        name: SharedString,
        look: Look,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let Look {
            side,
            on,
            here,
            ix,
            count,
        } = look;
        let picking = note.as_os_str() == PICK;
        let key = rows::key("tab", &(side, note.as_os_str()));
        let word = div().flex_1().min_w_0().truncate().child(name.clone());
        let word = turned("word", on && here, motion::MARK, word, move |el, part| {
            el.text_color(blend(theme.soft, theme.ink, part))
        });
        let (gone, pressed) = (note.clone(), note.clone());
        let close = div()
            .id("close")
            .role(Role::Button)
            .aria_label(format!("Close {name}"))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(22.))
            .rounded(px(5.))
            .cursor_pointer()
            .child(glow(theme.hover, 5., 0.))
            .child(icon(&icons::CROSS, theme.soft))
            .tooltip(tip_for("Close", CloseTab, theme))
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.close_note(side, &gone, window, cx);
            }));
        // A tab that is behind shows it to the pointer.
        let lit = on || self.warm_tab == Some(key);
        let close = turned("cross", lit, motion::HOVER, close, |el, part| {
            el.opacity(part)
        });
        let dragged = Dragged {
            from: Some(side),
            path: note.clone(),
            title: name.clone(),
        };
        let middle = note.clone();
        let el = div()
            .id(("tab", key))
            .role(Role::RadioButton)
            .aria_label(name)
            .aria_toggled(on.into())
            .aria_position_in_set(ix + 1)
            .aria_size_of_set(count)
            .tab_index(0)
            .absolute()
            .bottom_0()
            .h(px(HIGH))
            .overflow_hidden()
            .flex()
            .items_center()
            .pl(px(BEFORE))
            .pr(px(8.))
            .gap(px(4.))
            .cursor_pointer()
            .child(word)
            .child(close)
            .on_hover(cx.listener(move |this, on: &bool, _, cx| {
                if *on {
                    this.warm_tab = Some(key);
                } else if this.warm_tab == Some(key) {
                    this.warm_tab = None;
                }
                cx.notify();
            }))
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .when(!picking, |el| {
                el.on_drag(dragged, |dragged, at, _, cx| ghost(dragged, at, cx))
                    .on_aux_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                        if event.is_middle_click() {
                            this.close_note(side, &middle, window, cx);
                        }
                    }))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.finish_renaming(window, cx);
                        this.open_at(&pressed, Spot::There(side), true, window, cx);
                    }))
            });
        focus_ring(el, theme)
    }

    /// Closes a tab, and its page with the last one. The only note there is
    /// stays: there is nothing to put in its place.
    pub(super) fn close_note(
        &mut self,
        side: usize,
        note: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_picking() && note.as_os_str() == PICK {
            return self.two_pages(&TwoPages, window, cx);
        }
        let open = &self.state.open;
        if open.is_many() && open.place_on(side, note).is_some() {
            self.arrange(Step::CloseTab(side, note.to_owned()), true, window, cx);
        }
    }

    /// False if there is none to close before the window.
    pub fn close_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.screen.is_some() {
            return false;
        }
        if self.is_picking() {
            self.two_pages(&TwoPages, window, cx);
            return true;
        }
        let open = self.tabs_soon();
        let note = open.current().filter(|_| open.is_many());
        if let Some(note) = note {
            self.close_note(open.at(), note, window, cx);
        }
        note.is_some()
    }

    /// A second page, where a note can be chosen, or back to one.
    pub(super) fn two_pages(&mut self, _: &TwoPages, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.open.is_two() {
            let other = 1 - self.state.open.at();
            self.arrange(Step::ClosePage(other), true, window, cx);
        } else if self.note.is_some() {
            self.set_quiet(false, cx);
            self.pick_beside(window, cx);
        }
    }

    // Dragging.

    fn drag_over(&mut self, event: &DragMoveEvent<Dragged>, cx: &mut Context<Self>) {
        let dragged = event.drag(cx).clone();
        let (bounds, at) = (event.bounds, event.event.position);
        let over = bounds
            .contains(&at)
            .then(|| self.spot_for(&dragged, bounds, at))
            .flatten();
        if over != self.columns.over {
            self.columns.over = over;
            cx.notify();
        }
    }

    fn spot_for(
        &self,
        dragged: &Dragged,
        bounds: Bounds<Pixels>,
        at: Point<Pixels>,
    ) -> Option<Over> {
        let laid = self.columns.now;
        let open = &self.state.open;
        if self.gone.is_some() || self.is_picking() || self.quiet || open.is_empty() {
            return None;
        }
        let (x, y) = (at.x - bounds.origin.x, f32::from(at.y - bounds.origin.y));
        let whole = bounds.size.width;
        let edge = whole * laid.split;
        let side = if open.is_two() && x >= edge {
            RIGHT
        } else {
            LEFT
        };
        let (from, long) = if side == LEFT {
            (0., laid.split)
        } else {
            (laid.split, 1. - laid.split)
        };
        let folded = matches!(laid.shape, Shape::Folded(at) if at != side);
        if y < ROW * laid.row && !folded {
            let start = whole * from;
            let (before, line) = self.columns.strips[side].gap(f32::from(x - start));
            return Some(Over {
                spot: Spot::Row(side, before),
                from: (start + px(line)) / whole,
                long: 0.,
            });
        }
        if open.is_two() {
            // It is there already.
            let there = open.place_on(side, &dragged.path).is_some();
            return (!there).then_some(Over {
                spot: Spot::Side(side),
                from,
                long,
            });
        }
        // A tab that is alone has nothing to be beside.
        if dragged.from.is_some() && !open.is_many() {
            return None;
        }
        let side = if x < whole / 2. { LEFT } else { RIGHT };
        Some(Over {
            spot: Spot::Side(side),
            from: if side == LEFT { 0. } else { 0.5 },
            long: 0.5,
        })
    }

    // The line between the pages.

    fn grip(&self, at: Pixels, theme: Theme, cx: &mut Context<Self>) -> AnyElement {
        const REACH: f32 = 6.;
        let this = cx.weak_entity();
        let held = self.columns.held.is_some();
        let follow = canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                if !held {
                    return;
                }
                window.set_window_cursor_style(CursorStyle::ResizeColumn);
                let moved = this.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase.capture() {
                        moved
                            .update(cx, |this, cx| {
                                if event.pressed_button == Some(MouseButton::Left) {
                                    this.drag_line(event.position.x, cx);
                                } else {
                                    this.let_go_of_line(cx);
                                }
                            })
                            .ok();
                    }
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                    if phase.capture() && event.button == MouseButton::Left {
                        this.update(cx, |this, cx| this.let_go_of_line(cx)).ok();
                    }
                });
            },
        );
        let line = div()
            .absolute()
            .top_0()
            .h_full()
            .w(px(3.))
            .map(|el| {
                if held {
                    el.left(at - px(1.))
                } else {
                    el.left(px(REACH - 1.))
                }
            })
            .bg(theme.accent.opacity(0.5))
            .when(!held, |el| {
                el.opacity(0.).group_hover("grip", |el| el.opacity(1.))
            });
        div()
            .id("page-edge")
            .group("grip")
            .key_context("Edge")
            .role(Role::Splitter)
            .aria_label("Between the pages")
            .tab_index(0)
            .focus_visible(|el| el.bg(theme.accent.opacity(0.3)))
            .on_action(cx.listener(|this, _: &NarrowList, _, cx| this.step_line(-STEP, cx)))
            .on_action(cx.listener(|this, _: &WidenList, _, cx| this.step_line(STEP, cx)))
            .on_action(cx.listener(|this, _: &ResetSidebar, _, cx| this.make_equal(cx)))
            .tooltip(title_bar::tip(
                "Drag to resize. Double-click to make them equal.",
                String::new(),
                theme,
            ))
            .absolute()
            .top_0()
            .h_full()
            .map(|el| {
                if held {
                    el.left_0().w_full()
                } else {
                    el.left(at - px(REACH)).w(px(2. * REACH))
                }
            })
            .occlude()
            .cursor(CursorStyle::ResizeColumn)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                    if event.click_count == 2 {
                        this.make_equal(cx);
                    } else {
                        let laid = this.columns.now;
                        let edge = laid.split * laid.room;
                        this.columns.held = Some(f32::from(event.position.x) - edge);
                        cx.notify();
                    }
                }),
            )
            .child(line)
            .child(follow.size_full())
            .into_any_element()
    }

    fn set_line(&mut self, left: f32, cx: &mut Context<Self>) {
        let room = self.columns.now.room;
        let left = left.round().clamp(LEAST, (room - LEAST).max(LEAST));
        self.state.page_share = Some(left / room.max(1.));
        cx.notify();
    }

    fn drag_line(&mut self, to: Pixels, cx: &mut Context<Self>) {
        if let Some(from) = self.columns.held {
            self.set_line(f32::from(to) - from, cx);
        }
    }

    fn let_go_of_line(&mut self, cx: &mut Context<Self>) {
        self.columns.held = None;
        self.remember();
        cx.notify();
    }

    fn step_line(&mut self, by: f32, cx: &mut Context<Self>) {
        let laid = self.columns.now;
        self.columns.glides = true;
        self.set_line(laid.wide[LEFT] + by, cx);
        self.remember();
    }

    fn make_equal(&mut self, cx: &mut Context<Self>) {
        self.columns.held = None;
        self.columns.glides = true;
        self.state.page_share = None;
        self.remember();
        cx.notify();
    }
}

struct Look {
    side: usize,
    /// Its note shows, and on the page that is written on.
    on: bool,
    here: bool,
    ix: usize,
    count: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_names_give_way_first() {
        assert_eq!(longs(&[60., 100.], 900.), [113., 154.]);
        let tight = longs(&[60., 400.], 300.);
        assert_eq!(tight, [113., 187.]);
        // Too many for the row, which scrolls then.
        assert_eq!(longs(&[200.; 9], 400.), [CUT; 9]);
    }
}
