//! The tabs of the list: along its top or down its side, whichever the writer
//! chose, and in the writer's own order.

use super::title_bar::tip;
use super::*;
use crate::config::{TabStyle, View};
use crate::icons::{self, FOOT, icon};
use crate::motion::Moving;
use gpui::{
    CursorStyle, Font, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point,
    TextRun, canvas, svg,
};

/// How high what is above the list is, with the tabs along the top and without.
const HEAD: f32 = 108.;
const HEAD_ALONE: f32 = 66.;
/// Where the tabs along the top start and end.
const ENDS: (f32, f32) = (10., 11.);
const HIGH: f32 = 42.;
/// How wide the tabs down the side are, and where the first one starts.
pub(super) const SIDE: f32 = 36.;
const SIDE_TOP: f32 = 14.;
/// What shows of the strip beside the open one.
const SIDE_IN: f32 = 5.;
/// What is on both sides of a word down there together, where there is room.
const SIDE_PAD: f32 = 40.;
const SIDE_TEXT: f32 = 15.;
/// What a word needs on both sides together to stand well, and what it can do
/// with before a word is cut.
const PAD: f32 = 16.;
const LEAST: f32 = 10.;
/// The smallest words along the top.
const SMALLEST: f32 = 11.;
/// A press that moves less than this is a click.
const STEADY: f32 = 4.;
/// A spring rests within a thousandth of what it counts in.
const UNIT: f32 = 100.;

/// Something along the strip: where it starts and how long it is.
#[derive(Clone, Copy)]
struct Spot(Moving, Moving);

impl Spot {
    fn jump(&mut self, (start, long): (f32, f32)) {
        self.0.jump(start / UNIT);
        self.1.jump(long / UNIT);
    }

    fn go(&mut self, (start, long): (f32, f32), feel: motion::Feel, cx: &App) {
        self.0.go(start / UNIT, feel, cx);
        self.1.go(long / UNIT, feel, cx);
    }

    fn now(&mut self, window: &Window, cx: &App) -> (f32, f32) {
        (self.0.now(window, cx) * UNIT, self.1.now(window, cx) * UNIT)
    }
}

/// The tabs in one of the two places. The spots are by view, not in order.
struct Strip {
    spots: [Spot; 3],
    sheet: Spot,
    longs: [f32; 3],
    room: f32,
    open: Option<View>,
}

impl Default for Strip {
    fn default() -> Self {
        let spot = Spot(Moving::at(0.), Moving::at(0.));
        Self {
            spots: [spot; 3],
            sheet: spot,
            longs: [0.; 3],
            room: 0.,
            open: None,
        }
    }
}

/// A tab under the pointer's button.
#[derive(Clone, Copy)]
struct Held {
    view: View,
    from: Point<Pixels>,
    /// Where on the tab the pointer took hold.
    grip: f32,
    /// Where the tab is by now. None until it is more than a click.
    at: Option<f32>,
}

#[derive(Default)]
pub(super) struct Tabs {
    /// From the top to the side. None before the list was first drawn.
    side: Option<Moving>,
    along: Strip,
    down: Strip,
    held: Option<Held>,
    /// The press that is ending was a drag, so it isn't a click too.
    dragged: bool,
    letters: Letters,
}

/// Words on their side are drawn as pictures, and the first of those takes a
/// moment to find its font.
#[derive(Default)]
enum Letters {
    #[default]
    Unread,
    Reading(#[expect(dead_code, reason = "dropped, it would stop")] Task<()>),
    Ready,
}

/// Where the tabs of a strip belong.
struct Wanted {
    order: [View; 3],
    longs: [f32; 3],
    room: f32,
    open: View,
    /// The one that is held, and where.
    held: Option<(View, f32)>,
}

/// One frame of a strip.
struct Laid {
    spots: [(f32, f32); 3],
    sheet: (f32, f32),
}

/// What the rest of the list has to know.
#[derive(Clone, Copy)]
pub(super) struct Place {
    /// How far the tabs are from the top (0) to the side (1).
    pub side: f32,
    pub head: f32,
    /// How far in the list starts.
    pub left: f32,
}

/// How long each tab is, and what is at least on both sides of its word. Every
/// word has the same space around it, so the longer word has the longer tab.
/// When there is too little, the longest word is cut.
fn share(words: [f32; 3], room: f32) -> ([f32; 3], f32) {
    let spare = (room - words.iter().sum::<f32>()) / 3.;
    if spare >= LEAST {
        return (words.map(|word| word + spare), spare.min(PAD));
    }
    let longest = (0..3).max_by(|a, b| words[*a].total_cmp(&words[*b]));
    let longest = longest.unwrap_or(0);
    let mut longs = words.map(|word| word + PAD);
    longs[longest] = 0.;
    longs[longest] = (room - longs.iter().sum::<f32>()).max(0.);
    (longs, PAD)
}

/// Down the side there is room to be as long as is good.
fn stack(words: [f32; 3], room: f32) -> ([f32; 3], f32) {
    let good = words.map(|word| word + SIDE_PAD);
    if good.iter().sum::<f32>() <= room {
        (good, PAD)
    } else {
        share(words, room)
    }
}

fn starts(order: [View; 3], longs: [f32; 3]) -> [f32; 3] {
    let mut starts = [0.; 3];
    let mut at = 0.;
    for view in order {
        starts[view as usize] = at;
        at += longs[view as usize];
    }
    starts
}

/// The order with a tab held at that place. A neighbour makes room when half of
/// it is covered.
fn ordered(mut order: [View; 3], longs: [f32; 3], held: View, at: f32) -> [View; 3] {
    let middle =
        |order, view: View| starts(order, longs)[view as usize] + longs[view as usize] / 2.;
    loop {
        let Some(ix) = order.iter().position(|view| *view == held) else {
            return order;
        };
        if ix < 2 && at + longs[held as usize] > middle(order, order[ix + 1]) {
            order.swap(ix, ix + 1);
        } else if ix > 0 && at < middle(order, order[ix - 1]) {
            order.swap(ix, ix - 1);
        } else {
            return order;
        }
    }
}

impl Strip {
    fn lay(&mut self, wanted: Wanted, window: &Window, cx: &App) -> Laid {
        let Wanted {
            order,
            longs,
            room,
            open,
            held,
        } = wanted;
        let starts = starts(order, longs);
        // With the edge of the list or of the window everything is there at once.
        let at_once = self.room != room || self.open.is_none();
        let feel = if self.open == Some(open) {
            motion::MOVE
        } else {
            motion::VIEW
        };
        let place = |view: View| match held {
            Some((held, at)) if held == view => (at, longs[view as usize]),
            _ => (starts[view as usize], longs[view as usize]),
        };
        for view in order {
            let spot = &mut self.spots[view as usize];
            if at_once || held.is_some_and(|(held, _)| held == view) {
                spot.jump(place(view));
            } else {
                spot.go(place(view), motion::MOVE, cx);
            }
        }
        if at_once || held.is_some_and(|(held, _)| held == open) {
            self.sheet.jump(place(open));
        } else {
            self.sheet.go(place(open), feel, cx);
        }
        (self.longs, self.room, self.open) = (longs, room, Some(open));
        Laid {
            spots: self.spots.each_mut().map(|spot| spot.now(window, cx)),
            sheet: self.sheet.now(window, cx),
        }
    }
}

pub(super) fn wide(word: &SharedString, font: &Font, size: f32, window: &Window) -> f32 {
    let run = TextRun {
        len: word.len(),
        font: font.clone(),
        color: gpui::black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = window
        .text_system()
        .shape_line(word.clone(), px(size), &[run], None);
    f32::from(line.width())
}

/// As much of a word as fits.
pub(super) fn cut(
    word: &SharedString,
    room: f32,
    wide: impl Fn(&SharedString) -> f32,
) -> SharedString {
    if wide(word) <= room {
        return word.clone();
    }
    let ends: Vec<usize> = word.char_indices().map(|(at, _)| at).collect();
    let short = |at: usize| SharedString::from(format!("{}\u{2026}", word[..at].trim_end()));
    let fit = ends.partition_point(|at| wide(&short(*at)) <= room);
    short(ends[fit.saturating_sub(1)])
}

/// A word that reads upwards. GPUI turns pictures but not text, so it is one.
fn sideways(word: &str, long: f32, family: &str) -> gpui::Svg {
    let plain = |text: &str| -> String {
        let text = text.chars().filter(|letter| !letter.is_control());
        text.map(|letter| match letter {
            '&' => "&amp;".to_owned(),
            '<' => "&lt;".to_owned(),
            '>' => "&gt;".to_owned(),
            '"' => "&quot;".to_owned(),
            letter => letter.to_string(),
        })
        .collect()
    };
    // Room for a letter that leans over its end.
    let high = long.ceil() + 4.;
    let picture = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 {high}"><text transform="translate(16.5 {}) rotate(-90)" font-family="'{}'" font-size="{SIDE_TEXT}">{}</text></svg>"#,
        high - 2.,
        plain(&family.replace('\'', "")),
        plain(word),
    );
    svg()
        .data(picture.as_bytes())
        .flex_none()
        .w(px(24.))
        .h(px(high))
}

impl Workspace {
    pub(super) fn tab_place(&mut self, window: &Window, cx: &App) -> Place {
        let to = match self.state.tab_style {
            TabStyle::Index => 0.,
            TabStyle::Side => 1.,
        };
        let side = self.tabs.side.get_or_insert(Moving::at(to));
        side.go(to, motion::VIEW, cx);
        let side = side.now(window, cx);
        Place {
            side,
            head: motion::between(HEAD, HEAD_ALONE, side),
            left: SIDE * side,
        }
    }

    pub(super) fn use_tab_style(&mut self, style: TabStyle, cx: &mut Context<Self>) {
        if self.state.tab_style != style {
            self.state.tab_style = style;
            self.remember();
            cx.notify();
        }
    }

    /// Finds the font for words on their side, before they are needed.
    pub(super) fn read_letters(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.tabs.letters, Letters::Unread) {
            return;
        }
        let drawing = cx.svg_renderer();
        // In quotes, as a part of a name can't start with a number otherwise.
        let family = format!("'{}'", Typography::get(cx).text.family);
        let read = cx.background_spawn(async move {
            let font = gpui::SvgTextFont {
                family: &family,
                size: SIDE_TEXT,
                weight: "normal",
                style: "normal",
            };
            drawing.measure_text_width("a", &font).ok();
        });
        self.tabs.letters = Letters::Reading(cx.spawn(async move |this, cx| {
            read.await;
            this.update(cx, |this, cx| {
                this.tabs.letters = Letters::Ready;
                cx.notify();
            })
            .ok();
        }));
    }

    /// One folder or tag on its own stands where all the notes would.
    fn tab_name(&self, view: View) -> SharedString {
        match &self.state.shown {
            shown @ (Shown::Folder(_) | Shown::Tag(_))
                if view == View::Timeline && self.state.view == view =>
            {
                match shown {
                    Shown::Folder(folder) => notanib_core::folders::name(folder).into(),
                    Shown::Tag(tag) => format!("#{tag}").into(),
                    Shown::All => view.name().into(),
                }
            }
            _ => view.name().into(),
        }
    }

    fn held_at(&self, style: TabStyle) -> Option<(View, f32)> {
        let held = self.tabs.held.filter(|_| style == self.state.tab_style)?;
        Some((held.view, held.at?))
    }

    /// Along the top of the list. Nothing of them is left when they are at its
    /// side.
    pub(super) fn tabs_along(
        &mut self,
        width: f32,
        side: f32,
        theme: Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if side >= 1. {
            self.tabs.along = Strip::default();
            return None;
        }
        let (left, right) = ENDS;
        let room = width - left - right;
        let font = Typography::get(cx).text;
        let views = [View::Timeline, View::Folders, View::Bookmarks];
        // In a narrow list the words are smaller, so that all three fit, and
        // more so in a font that runs wide.
        let size = (width * 0.05).clamp(13., 16.);
        let names = views.map(|view| wide(&view.name().into(), &font, size, window));
        let fits = (room - 3. * PAD) / names.iter().sum::<f32>();
        let size = (size * fits.min(1.)).max(SMALLEST);
        let words = views.map(|view| wide(&self.tab_name(view), &font, size, window));
        let (longs, pad) = share(words, room);
        let order = self.state.views();
        let wanted = Wanted {
            order,
            longs,
            room,
            open: self.state.view,
            held: self.held_at(TabStyle::Index),
        };
        let laid = self.tabs.along.lay(wanted, window, cx);
        let (start, long) = laid.sheet;
        let sheet = div()
            .absolute()
            .top_0()
            .left(px(start - FOOT))
            .w(px(long + 2. * FOOT))
            .h_full()
            .child(
                icon(&icons::FOOT_BEFORE, theme.list)
                    .absolute()
                    .bottom_0()
                    .left_0(),
            )
            .child(
                icon(&icons::FOOT_AFTER, theme.list)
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
                    .bg(theme.list),
            );
        let tabs = order.map(|view| {
            let (start, long) = laid.spots[view as usize];
            let word = swap("name", self.tab_name(view), motion::MENU, |name| {
                let name = div().truncate().text_center().child(name.clone());
                name.into_any_element()
            });
            let el = self
                .tab(view, word, pad, theme, cx)
                .top_0()
                .left(px(start))
                .w(px(long))
                .h_full();
            self.over_others(view, el)
        });
        let el = self
            .strip("views", cx)
            .top(px(HEAD_ALONE))
            .left(px(left))
            .w(px(room))
            .h(px(HIGH))
            .text_size(px(size))
            .line_height(px(24.))
            .when(side > 0., |el| el.opacity(crate::ease::goes(side)))
            .child(sheet)
            .children(tabs);
        Some(unless(self.state.tab_style == TabStyle::Index, el))
    }

    /// Down the side of the list, where the words read upwards.
    pub(super) fn tabs_down(
        &mut self,
        side: f32,
        theme: Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if side <= 0. {
            self.tabs.down = Strip::default();
            return None;
        }
        self.read_letters(cx);
        let font = Typography::get(cx).text;
        let measure = |word: &SharedString| wide(word, &font, SIDE_TEXT, window);
        let names = [View::Timeline, View::Folders, View::Bookmarks].map(|it| self.tab_name(it));
        let high = f32::from(window.viewport_size().height) - title_bar::HEIGHT;
        let room = high - 2. * SIDE_TOP;
        let (longs, pad) = stack(names.each_ref().map(measure), room);
        let order = self.state.views();
        let wanted = Wanted {
            order,
            longs,
            room,
            open: self.state.view,
            held: self.held_at(TabStyle::Side),
        };
        let laid = self.tabs.down.lay(wanted, window, cx);
        let (start, long) = laid.sheet;
        let sheet = div()
            .absolute()
            .top(px(start - FOOT))
            .left(px(SIDE_IN))
            .right_0()
            .h(px(long + 2. * FOOT))
            .child(
                icon(&icons::FOOT_ABOVE, theme.list)
                    .absolute()
                    .top_0()
                    .right_0(),
            )
            .child(
                icon(&icons::FOOT_BELOW, theme.list)
                    .absolute()
                    .bottom_0()
                    .right_0(),
            )
            .child(
                div()
                    .absolute()
                    .top(px(FOOT))
                    .bottom(px(FOOT))
                    .left_0()
                    .right_0()
                    .rounded_l(px(FOOT))
                    .bg(theme.list),
            );
        let ready = matches!(self.tabs.letters, Letters::Ready);
        let tabs = order.map(|view| {
            let (start, long) = laid.spots[view as usize];
            let name = cut(&names[view as usize], longs[view as usize] - pad, measure);
            let word = ready.then(|| {
                let (long, family) = (measure(&name), font.family.clone());
                let word = swap("name", (name, long.to_bits()), motion::MENU, move |it| {
                    let word = Sideways {
                        word: it.0.clone(),
                        long: f32::from_bits(it.1),
                        family: family.clone(),
                    };
                    div().child(word).into_any_element()
                });
                crate::ease::appearing("word", motion::SWITCH, div().child(word))
            });
            let el = self
                .tab(view, div().children(word), pad, theme, cx)
                .left_0()
                .top(px(start))
                .h(px(long))
                .w_full()
                .pl(px(SIDE_IN - RING));
            self.over_others(view, el)
        });
        let tabs = self
            .strip("side-views", cx)
            .top(px(SIDE_TOP))
            .left_0()
            .w(px(SIDE))
            .h(px(room))
            .when(side < 1., |el| el.opacity(crate::ease::comes(side)))
            .child(sheet)
            .children(tabs);
        let el = div()
            .absolute()
            .top_0()
            .left(px(SIDE * (side - 1.)))
            .w(px(SIDE))
            .h_full()
            .bg(theme.head)
            .child(tabs);
        Some(unless(self.state.tab_style == TabStyle::Side, el))
    }

    /// What holds the tabs, and follows the pointer while one is held.
    fn strip(&self, id: &'static str, cx: &Context<Self>) -> gpui::Stateful<gpui::Div> {
        let this = cx.weak_entity();
        let held = self.tabs.held;
        let follow = canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                let Some(held) = held else { return };
                if held.at.is_some() {
                    window.set_window_cursor_style(CursorStyle::ClosedHand);
                }
                let moved = this.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase.capture() {
                        moved
                            .update(cx, |this, cx| {
                                if event.pressed_button == Some(MouseButton::Left) {
                                    this.drag_tab(event.position, cx);
                                } else {
                                    this.let_go_of_tab(cx);
                                }
                            })
                            .ok();
                    }
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                    if phase.capture() && event.button == MouseButton::Left {
                        this.update(cx, |this, cx| this.let_go_of_tab(cx)).ok();
                    }
                });
            },
        );
        div()
            .id(id)
            .role(Role::RadioGroup)
            .aria_label("Views")
            .absolute()
            .child(follow.absolute().size_0())
    }

    fn tab(
        &self,
        view: View,
        word: impl IntoElement,
        pad: f32,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let views = self.state.views();
        let ix = views.iter().position(|it| *it == view).unwrap_or(0);
        let open = self.state.view == view;
        let dragged = |held: Held| held.view == view && held.at.is_some();
        let up = self.tabs.held.is_some_and(dragged);
        let lit = open || up || self.warm_view == Some(view);
        let word = div()
            .flex()
            .items_center()
            .justify_center()
            .size_full()
            .px(px(pad / 2. - RING))
            .child(word);
        let word = turned("word", lit, motion::MARK, word, move |el, part| {
            el.text_color(blend(theme.soft, theme.ink, part))
        });
        // Whatever is picked up has a ground of its own, to cover the words it
        // passes.
        let ground = div()
            .absolute()
            .inset_0()
            .rounded(px(FOOT - RING))
            .bg(if open { theme.list } else { fold(theme) });
        let ground = turned("up", up, motion::HOVER, ground, |el, part| {
            el.opacity(part).when(part <= 0., |el| el.invisible())
        });
        let el = div()
            .id(("view", view as usize))
            .key_context("Tabs")
            .role(Role::RadioButton)
            .aria_label(self.tab_name(view))
            .aria_toggled(open.into())
            .aria_position_in_set(ix + 1)
            .aria_size_of_set(views.len())
            .tab_index(0)
            .absolute()
            .rounded(px(FOOT))
            .cursor_pointer()
            .tooltip(move |window, cx| {
                let keys = match view {
                    View::Timeline => shortcuts::hint(&ShowTimeline, cx),
                    View::Folders => shortcuts::hint(&ShowFolders, cx),
                    View::Bookmarks => shortcuts::hint(&ShowBookmarks, cx),
                };
                tip(view.name(), keys, theme)(window, cx)
            })
            .child(ground)
            .child(word)
            .on_action(cx.listener(move |this, _: &MoveTabBack, _, cx| {
                this.move_tab(view, -1, cx);
            }))
            .on_action(cx.listener(move |this, _: &MoveTabOn, _, cx| this.move_tab(view, 1, cx)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    window.prevent_default();
                    this.hold_tab(view, event.position, cx);
                }),
            )
            .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                if *over {
                    this.warm_view = Some(view);
                } else if this.warm_view == Some(view) {
                    this.warm_view = None;
                }
                cx.notify();
            }))
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                if this.tabs.dragged && sidebar::pressed(event).is_some() {
                    return;
                }
                this.finish_renaming(window, cx);
                this.show_view(view, cx);
                if this.search_field.focus_handle(cx).is_focused(window) {
                    this.focus_note(window, cx);
                }
            }));
        focus_ring(el, theme)
    }

    /// The one that is held, or still on its way down, passes over the others.
    fn over_others(&self, view: View, el: gpui::Stateful<gpui::Div>) -> AnyElement {
        let held = self.tabs.held.filter(|held| held.at.is_some());
        if held.is_some_and(|held| held.view == view) {
            gpui::deferred(el).into_any_element()
        } else {
            el.into_any_element()
        }
    }

    // Another order.

    fn strip_now(&mut self) -> &mut Strip {
        match self.state.tab_style {
            TabStyle::Index => &mut self.tabs.along,
            TabStyle::Side => &mut self.tabs.down,
        }
    }

    fn along(&self, at: Point<Pixels>) -> f32 {
        f32::from(match self.state.tab_style {
            TabStyle::Index => at.x,
            TabStyle::Side => at.y,
        })
    }

    fn hold_tab(&mut self, view: View, from: Point<Pixels>, cx: &mut Context<Self>) {
        let at = self.strip_now().spots[view as usize].0.here(cx) * UNIT;
        self.tabs.dragged = false;
        self.tabs.held = Some(Held {
            view,
            from,
            grip: self.along(from) - at,
            at: None,
        });
        cx.notify();
    }

    fn drag_tab(&mut self, to: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(mut held) = self.tabs.held else {
            return;
        };
        let moved = self.along(to) - self.along(held.from);
        if held.at.is_none() && moved.abs() < STEADY {
            return;
        }
        let at = self.along(to) - held.grip;
        let longs = self.strip_now().longs;
        let whole: f32 = longs.iter().sum();
        let at = at.clamp(0., (whole - longs[held.view as usize]).max(0.));
        held.at = Some(at);
        self.tabs.held = Some(held);
        self.tabs.dragged = true;
        let order = ordered(self.state.views(), longs, held.view, at);
        self.state.tab_order = order.into();
        cx.notify();
    }

    fn let_go_of_tab(&mut self, cx: &mut Context<Self>) {
        if self.tabs.held.take().is_some_and(|held| held.at.is_some()) {
            self.remember();
        }
        cx.notify();
    }

    fn move_tab(&mut self, view: View, by: isize, cx: &mut Context<Self>) {
        let mut order = self.state.views();
        let Some(from) = order.iter().position(|it| *it == view) else {
            return;
        };
        let Some(to) = from.checked_add_signed(by).filter(|to| *to < order.len()) else {
            return;
        };
        order.swap(from, to);
        self.state.tab_order = order.into();
        self.remember();
        cx.notify();
    }
}

/// Under what the pointer is on, where the ground is the head's.
pub(super) fn fold(theme: Theme) -> gpui::Hsla {
    blend(theme.head, theme.ink, 0.09)
}

/// Takes the colour of the text around it, as a word does.
#[derive(IntoElement)]
pub(super) struct Sideways {
    word: SharedString,
    long: f32,
    family: SharedString,
}

impl Sideways {
    pub(super) fn new(word: SharedString, long: f32, family: SharedString) -> Self {
        Self { word, long, family }
    }
}

impl gpui::RenderOnce for Sideways {
    fn render(self, window: &mut Window, _: &mut App) -> impl IntoElement {
        let color = window.text_style().color;
        sideways(&self.word, self.long, &self.family).text_color(color)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use View::{Bookmarks, Folders, Timeline};

    #[test]
    fn every_word_has_its_room() {
        // The same space around every word, however long it is.
        let (longs, pad) = share([68., 56., 86.], 288.);
        assert_eq!((longs, pad), ([94., 82., 112.], PAD));
        // With less room it gives way before a word does.
        assert_eq!(share([60., 50., 70.], 216.), ([72., 62., 82.], 12.));
        // The name of a folder can be as long as it likes.
        let cut = share([500., 50., 70.], 300.);
        assert_eq!(cut, ([148., 66., 86.], PAD));
        let good = [100., 90., 110.];
        assert_eq!(stack([60., 50., 70.], 700.), (good, PAD));
        assert_eq!(stack([60., 50., 70.], 240.), ([80., 70., 90.], PAD));
    }

    #[test]
    fn a_neighbour_makes_room_when_half_of_it_is_covered() {
        let all = [Timeline, Folders, Bookmarks];
        let longs = [80., 60., 100.];
        assert_eq!(ordered(all, longs, Timeline, 29.), all);
        let next = [Folders, Timeline, Bookmarks];
        assert_eq!(ordered(all, longs, Timeline, 31.), next);
        // And stays there when nothing moves.
        assert_eq!(ordered(next, longs, Timeline, 31.), next);
        let last = [Folders, Bookmarks, Timeline];
        assert_eq!(ordered(all, longs, Timeline, 160.), last);
        let first = [Bookmarks, Timeline, Folders];
        assert_eq!(ordered(all, longs, Bookmarks, 0.), first);
    }

    #[test]
    fn a_long_name_is_cut_where_it_fits() {
        let wide = |word: &SharedString| word.chars().count() as f32;
        let name = SharedString::from("Écrits à garder");
        assert_eq!(cut(&name, 15., wide), name);
        assert_eq!(cut(&name, 9., wide), "Écrits à\u{2026}");
        assert_eq!(cut(&name, 0., wide), "\u{2026}");
    }
}
