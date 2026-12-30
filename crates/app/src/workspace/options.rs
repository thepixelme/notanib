//! What settings are set with: a small menu that says what is chosen, a switch
//! with its word beside it, and the quiet card they all lie on.

use super::*;
use crate::ease::{comes, eased, goes, marks};
use crate::icons::{self, icon};
use gpui::{
    Anchor, BoxShadow, KeyDownEvent, MouseButton, MouseDownEvent, anchored, deferred, hsla, point,
};

/// A row of a menu.
pub(super) const ROW: f32 = 32.;
/// How many rows a menu shows without scrolling.
const MOST: usize = 9;
pub(super) const EDGE: f32 = 5.;
/// How tall what sets a setting is.
const HIGH: f32 = 32.;

/// What is done with the chosen one, which comes with its name.
type Pick = fn(&mut Workspace, (usize, SharedString), &mut Window, &mut Context<Workspace>);

/// A menu of the settings that is open.
#[derive(Clone)]
pub(super) struct Options {
    /// The setting it is for.
    pub id: &'static str,
    pub label: &'static str,
    pub names: Rc<[SharedString]>,
    /// Typefaces: these many of them are drawn in themselves.
    pub faces: Option<usize>,
    /// What there is to say about each, beside it.
    pub more: Vec<&'static str>,
    pub now: Option<usize>,
    pub pick: Pick,
    /// The row that the keyboard is on.
    at: Option<usize>,
    /// Over its button, for there is no room under it.
    up: bool,
    list: UniformListScrollHandle,
}

impl Options {
    pub fn new(
        id: &'static str,
        label: &'static str,
        names: Vec<SharedString>,
        pick: Pick,
    ) -> Self {
        Self {
            id,
            label,
            names: names.into(),
            faces: None,
            more: Vec::new(),
            now: None,
            pick,
            at: None,
            up: false,
            list: UniformListScrollHandle::new(),
        }
    }

    fn height(&self) -> f32 {
        ROW * self.names.len().min(MOST) as f32 + 2. * EDGE
    }
}

/// The menu there is, as far as it has come or gone.
pub(super) type Seen = Option<(Options, f32, bool)>;

/// The ground of the cards, and of what lies on them.
pub(super) fn ground(theme: Theme, dark: f32) -> gpui::Hsla {
    blend(theme.paper, gpui::white(), 0.6 + (0.04 - 0.6) * dark)
}

pub(super) fn shade(color: gpui::Hsla, down: f32, blur: f32, around: f32) -> BoxShadow {
    BoxShadow {
        color,
        offset: point(px(0.), px(down)),
        blur_radius: px(blur),
        spread_radius: px(around),
        inset: false,
    }
}

/// A thin line around something on a card, stronger as `part` comes.
pub(super) fn rim(theme: Theme, part: f32) -> BoxShadow {
    let line = blend(theme.paper, theme.soft, 0.26 + 0.29 * part);
    shade(theme.edge.unwrap_or(line), 0., 0., 1.)
}

/// Settings under each other, with a line between two of them.
pub(super) fn quiet_card(width: f32, dark: f32, theme: Theme, rows: Vec<AnyElement>) -> gpui::Div {
    let mut el = div()
        .flex()
        .flex_col()
        .mt(px(22.))
        .px(px(if width < 400. { 14. } else { 18. }))
        .rounded(px(12.))
        .bg(ground(theme, dark))
        .shadow(vec![
            shade(theme.edge.unwrap_or(theme.line), 0., 0., 1.),
            shade(hsla(0., 0., 0., 0.04), 1., 3., 0.),
        ]);
    for (ix, row) in rows.into_iter().enumerate() {
        if ix > 0 {
            el = el.child(div().h(px(1.)).flex_none().bg(theme.line));
        }
        el = el.child(row);
    }
    el
}

/// What there is to say about a setting, under its name.
pub(super) fn small(says: impl IntoElement, theme: Theme) -> AnyElement {
    div()
        .text_size(px(15.))
        .line_height(px(21.))
        .text_color(theme.soft)
        .child(says)
        .into_any_element()
}

/// A setting's name, and what there is to say about it. What it is set with
/// comes after it, or under it without the room, and is at the right either way.
pub(super) fn line(
    name: &'static str,
    says: Option<AnyElement>,
    control: Option<AnyElement>,
) -> gpui::Div {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_x(px(16.))
        .gap_y(px(8.))
        .min_h(px(64.))
        .py(px(11.))
        .child(div().flex_none().max_w_full().child(name).children(says))
        .children(control.map(|control| div().flex_none().ml_auto().child(control)))
}

/// On or off, which it says beside it as well.
pub(super) fn switch(
    id: impl Into<gpui::ElementId>,
    label: &'static str,
    on: bool,
    theme: Theme,
) -> gpui::Stateful<gpui::Div> {
    let word = swap("word", on, motion::SWITCH, |on| {
        let word = if *on { "On" } else { "Off" };
        div().text_right().child(word).into_any_element()
    });
    let track = track(on, theme);
    let el = div()
        .id(id)
        .role(Role::Switch)
        .aria_label(label)
        .aria_toggled(on.into())
        .tab_index(0)
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(10.))
        .h(px(30.))
        .px(px(4.))
        .mr(px(-6.))
        .rounded(px(8.))
        .cursor_pointer()
        .text_color(theme.ink)
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
        .child(div().w(px(24.)).child(word))
        .child(track);
    focus_ring(control(el), theme)
}

/// What slides in a switch.
pub(super) fn track(on: bool, theme: Theme) -> AnyElement {
    // White on both grounds, and dark on the light accent of a dark theme.
    let knob = blend(
        theme.paper,
        gpui::white(),
        if theme.paper.l > 0.5 { 1. } else { 0. },
    );
    let track = div()
        .relative()
        .flex_none()
        .w(px(36.))
        .h(px(22.))
        .rounded(px(11.));
    turned("track", on, motion::SWITCH, track, move |el, part| {
        el.bg(blend(
            blend(theme.paper, theme.soft, 0.42),
            theme.accent,
            part,
        ))
        .child(
            div()
                .absolute()
                .top(px(2.))
                .left(px(2. + 14. * part))
                .size(px(18.))
                .rounded(px(9.))
                .bg(knob)
                .shadow(vec![shade(hsla(0., 0., 0., 0.24), 1., 2., 0.)]),
        )
    })
    .into_any_element()
}

/// The face of everything that sets something.
pub(super) fn control<E: Styled>(el: E) -> E {
    el.font_family(crate::fonts::INTERFACE)
        .font_weight(FontWeight::MEDIUM)
        .text_size(px(13.5))
        .line_height(px(20.))
}

/// A number between a minus and a plus.
pub(super) fn stepper(theme: Theme, dark: f32) -> gpui::Div {
    control(div())
        .flex()
        .items_center()
        .h(px(HIGH))
        .rounded(px(8.))
        .bg(ground(theme, dark))
        .shadow(vec![
            rim(theme, 0.),
            shade(hsla(0., 0., 0., 0.06), 1., 2., 0.),
        ])
}

impl Workspace {
    /// Says what is chosen, and opens the menu to choose another.
    pub(super) fn options_button(
        &self,
        options: Options,
        seen: &Seen,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = options.id;
        let menu = seen.clone().filter(|(menu, ..)| menu.id == id);
        let open = menu.as_ref().is_some_and(|(.., live)| *live);
        let name = options.now.and_then(|ix| options.names.get(ix).cloned());
        let name = name.unwrap_or_default();
        let says: SharedString = format!("{}: {name}", options.label).into();
        let is_face = options.faces.is_some();
        let warm = open || self.warm_choice == Some((id, 0));
        let place = ease::Mark::default();
        let sign = swap("sign", open, motion::MARK, move |open| {
            let sign = if *open { &icons::UP } else { &icons::DOWN };
            icon(sign, theme.soft).into_any_element()
        });
        let word = swap("says", name, motion::SEARCH, move |name| {
            let word = div().truncate().child(name.clone());
            word.when(is_face, |el| {
                el.font_family(crate::fonts::here(name).to_owned())
                    .text_size(px(15.))
            })
            .into_any_element()
        });
        let button = div()
            .id(id)
            .role(Role::ComboBox)
            .aria_label(says)
            .aria_expanded(open)
            .tab_index(0)
            .relative()
            .flex()
            .items_center()
            .gap(px(8.))
            .h(px(HIGH))
            .pl(px(10.))
            .pr(px(8.))
            .max_w(px(270.))
            .rounded(px(8.))
            .bg(ground(theme, self.now.dark))
            .text_color(theme.ink)
            .whitespace_nowrap()
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .child(div().min_w_0().child(word))
            .child(div().flex_none().child(sign))
            .child(div().absolute().inset_0().child(marks(&place)))
            .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                if *over {
                    this.warm_choice = Some((id, 0));
                } else if this.warm_choice == Some((id, 0)) {
                    this.warm_choice = None;
                }
                cx.notify();
            }))
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                let shut = this.screen.as_mut().and_then(|s| s.options_shut.take());
                // The press that shut the menu doesn't open it again.
                if shut.is_some_and(|(it, at)| it == id && Some(at) == sidebar::pressed(event)) {
                    return;
                }
                let by_key = matches!(event, ClickEvent::Keyboard(_));
                let mut options = options.clone();
                if options.faces.is_some() {
                    options = this
                        .font_options(crate::fonts::installed(cx.text_system().all_font_names()));
                }
                let room = window.viewport_size().height;
                options.up = place.get().is_some_and(|button| {
                    let tall = px(options.height() + 14.);
                    button.bottom() + tall > room && button.top() > tall
                });
                this.show_options(options, by_key, window, cx);
            }));
        let button = control(focus_ring(button, theme));
        let to = if warm { 1. } else { 0. };
        let button = eased("rim", to, motion::HOVER, button, move |el, part| {
            el.shadow(vec![
                rim(theme, part),
                shade(hsla(0., 0., 0., 0.06), 1., 2., 0.),
            ])
        });
        div()
            // What moves in each is told apart by this.
            .id(SharedString::from(format!("{id}-set")))
            .relative()
            .flex()
            .min_w_0()
            .child(button)
            .children(menu.map(|seen| self.options_menu(seen, theme, cx)))
            .into_any_element()
    }

    /// A button that looks like the menus beside it.
    pub(super) fn say_button(
        &self,
        id: &'static str,
        label: &'static str,
        sign: Option<&'static icons::Icon>,
        theme: Theme,
    ) -> gpui::Stateful<gpui::Div> {
        let button = title_bar::press(id, label, theme)
            .h(px(HIGH))
            .px(px(11.))
            .gap(px(8.))
            .rounded(px(8.))
            .bg(ground(theme, self.now.dark))
            .text_color(theme.ink)
            .whitespace_nowrap()
            .shadow(vec![
                rim(theme, 0.),
                shade(hsla(0., 0., 0., 0.06), 1., 2., 0.),
            ])
            .children(sign.map(|sign| icon(sign, theme.soft)))
            .child(label);
        control(button)
    }

    pub(super) fn show_options(
        &mut self,
        mut options: Options,
        by_key: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        options.at = options.now.filter(|_| by_key);
        let now = options.now.unwrap_or(0);
        options.list.scroll_to_item(now, ScrollStrategy::Center);
        let Some(screen) = &mut self.screen else {
            return;
        };
        screen.options = Some(options);
        screen.before_options = window.focused(cx).map(|focus| focus.downgrade());
        window.focus(&screen.options_focus.clone(), cx);
        cx.notify();
    }

    pub(super) fn close_options(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(screen) = &mut self.screen
            && screen.options.take().is_some()
        {
            match screen.before_options.take().and_then(|it| it.upgrade()) {
                Some(before) => window.focus(&before, cx),
                None => self.focus_note(window, cx),
            }
            cx.notify();
        }
    }

    fn options_open(&mut self) -> Option<&mut Options> {
        self.screen.as_mut()?.options.as_mut()
    }

    pub(super) fn step_options(&mut self, by: isize, cx: &mut Context<Self>) {
        let Some(menu) = self.options_open() else {
            return;
        };
        let last = menu.names.len().saturating_sub(1);
        let from = menu.at.or(menu.now);
        let at = from.map_or(0, |at| at.saturating_add_signed(by).min(last));
        menu.at = Some(at);
        menu.list.scroll_to_item(at, ScrollStrategy::Nearest);
        cx.notify();
    }

    pub(super) fn page_options(&mut self, by: isize, cx: &mut Context<Self>) {
        self.step_options(by * MOST as isize, cx);
    }

    /// A letter goes to the next one that starts with it.
    fn type_in_options(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let keys = &event.keystroke;
        let typed = keys.key_char.as_deref().unwrap_or("").to_lowercase();
        if keys.modifiers.platform || keys.modifiers.control || typed.trim().is_empty() {
            return;
        }
        let Some(menu) = self.options_open() else {
            return;
        };
        let after = menu.at.map_or(0, |at| at + 1);
        let count = menu.names.len();
        let next = (after..after + count)
            .map(|at| at % count)
            .find(|at| menu.names[*at].to_lowercase().starts_with(&typed));
        if let Some(at) = next {
            menu.at = Some(at);
            menu.list.scroll_to_item(at, ScrollStrategy::Nearest);
            cx.notify();
        }
    }

    pub(super) fn choose_option(
        &mut self,
        at: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let chosen = self.options_open().and_then(|menu| {
            let at = at.or(menu.at)?;
            Some((menu.pick, at, menu.names.get(at)?.clone()))
        });
        self.close_options(window, cx);
        if let Some((pick, at, name)) = chosen {
            pick(self, (at, name), window, cx);
        }
    }

    fn options_menu(
        &self,
        (menu, part, live): (Options, f32, bool),
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let focus = self.screen.as_ref();
        let focus = focus.map(|screen| screen.options_focus.clone());
        let count = menu.names.len();
        let dark = self.now.dark;
        let rows = if menu.faces.is_some() {
            let shown = menu.clone();
            uniform_list(
                "options",
                count,
                cx.processor(move |this, range: Range<usize>, _, cx| {
                    range
                        .filter_map(|ix| this.option_row(&shown, ix, theme, cx))
                        .collect::<Vec<_>>()
                }),
            )
            .track_scroll(&menu.list)
            .h(px(ROW * count.min(MOST) as f32))
            .into_any_element()
        } else {
            let rows = (0..count).filter_map(|ix| self.option_row(&menu, ix, theme, cx));
            let rows = rows.collect::<Vec<_>>();
            div().flex().flex_col().children(rows).into_any_element()
        };
        let strength = if live { comes(part) } else { goes(1. - part) };
        let el = control(div())
            .id("options-menu")
            .when_some(focus.filter(|_| live), |el, focus| {
                el.key_context("Options").track_focus(&focus)
            })
            .role(Role::ListBox)
            .aria_label(menu.label)
            .aria_size_of_set(count)
            .occlude()
            .when(part < 1., |el| el.opacity(strength))
            .min_w(px(150.))
            .when(menu.faces.is_some(), |el| el.w(px(270.)))
            .p(px(EDGE))
            .rounded(px(10.))
            .bg(ground(theme, dark))
            .text_color(theme.ink)
            .shadow(vec![
                rim(theme, 0.),
                shade(hsla(0., 0., 0., 0.13), 8., 28., 0.),
            ])
            .on_key_down(
                cx.listener(|this, event: &KeyDownEvent, _, cx| this.type_in_options(event, cx)),
            )
            .when(live, |el| {
                el.on_mouse_down_out(cx.listener(
                    move |this, event: &MouseDownEvent, window, cx| {
                        this.close_options(window, cx);
                        if let Some(screen) = &mut this.screen {
                            screen.options_shut = Some((menu.id, event.position));
                        }
                    },
                ))
            })
            .child(rows);
        // From its button, a little way.
        let away = 4. * (1. - part);
        let place = div().absolute().right_0();
        let (place, anchor) = if menu.up {
            (place.bottom(px(38. - away)), Anchor::BottomRight)
        } else {
            (place.top(px(38. - away)), Anchor::TopRight)
        };
        let el = anchored()
            .anchor(anchor)
            .snap_to_window_with_margin(px(8.))
            .child(el);
        place
            .child(deferred(unless(live, el)).with_priority(1))
            .into_any_element()
    }

    fn option_row(
        &self,
        menu: &Options,
        ix: usize,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let name = menu.names.get(ix)?.clone();
        let now = menu.now == Some(ix);
        // Only our typefaces are drawn in themselves: among the rest are signs.
        let word = div().child(name.clone());
        let word = match menu.faces {
            Some(ours) if ix < ours => word
                .font_family(crate::fonts::here(&name).to_owned())
                .text_size(px(15.)),
            Some(_) => word.text_color(theme.soft),
            None => word,
        };
        let tick = div().flex_none().w(px(14.));
        let tick = tick.when(now, |el| el.child(icon(&icons::CHECK, theme.accent)));
        Some(
            div()
                .id(("option", ix))
                .role(Role::ListBoxOption)
                .aria_label(name)
                .aria_selected(now)
                .aria_position_in_set(ix + 1)
                .aria_size_of_set(menu.names.len())
                .when(menu.at == Some(ix), |el| el.aria_active_descendant())
                .relative()
                .flex()
                .items_center()
                .gap(px(22.))
                .w_full()
                .h(px(ROW))
                .pl(px(10.))
                .pr(px(9.))
                .rounded(px(6.))
                .whitespace_nowrap()
                .cursor_pointer()
                // The menu is lighter than the page, so the page's own shade is lost here.
                .child(glow(theme.ink.opacity(0.07), 6., 0.).held(menu.at == Some(ix)))
                .when(menu.faces == Some(ix) && ix > 0, |el| {
                    let line = div().absolute().top_0().left(px(10.)).right(px(10.));
                    el.child(line.h(px(1.)).bg(theme.line))
                })
                .child(word.flex_1().min_w_0().truncate())
                .children(menu.more.get(ix).map(|more| {
                    let el = div().flex_none().font_weight(FontWeight::NORMAL);
                    el.text_color(theme.soft).child(*more)
                }))
                .child(tick)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.choose_option(Some(ix), window, cx);
                }))
                .into_any_element(),
        )
    }
}
