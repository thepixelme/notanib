//! The templates in the settings, and the writer's own order of them: a row is
//! dragged by its handle or anywhere on its words, or goes up and down with the
//! small arrows over and under the handle. Everything that offers templates has them in this order.

use super::options::{Options, Seen, ground, line, quiet_card, shade, small};
use super::settings::{Kind, quiet_button, section};
use super::title_bar::{PRESS, press};
use super::*;
use crate::config::BLANK;
use crate::icons::{self, Icon, icon};
use crate::motion::Moving;
use crate::sheets::Sheet;
use gpui::{
    CursorStyle, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, canvas,
    hsla,
};
use notanib_core::templates::{self, Template};
use std::cell::Cell;
use std::time::Instant;

/// How high a row is, with its buttons beside the words and under them.
const HIGH: f32 = 62.;
const HIGH_NARROW: f32 = HIGH + PRESS + 2.;
/// The least that the words and all the buttons need beside each other.
const WIDE: f32 = 540.;
/// The handle, and where the words begin.
const GRIP: f32 = 25.;
const GRIP_WIDE: f32 = 9.;
/// What there is to press for an arrow, which is much smaller itself.
const ARROW: (f32, f32) = (30., 21.);
/// A press that moves less than this is a click.
const STEADY: f32 = 4.;
/// A spring rests within a thousandth of what it counts in.
const UNIT: f32 = 100.;
/// This near to an end of the page it scrolls under a row that is held, at most
/// so many points in a second.
const NEAR: f32 = 56.;
const FAST: f32 = 900.;

/// A row under the pointer's button.
struct Held {
    key: String,
    from: Point<Pixels>,
    now: Point<Pixels>,
    /// Where on the row the pointer took hold.
    grip: f32,
    /// It is more than a click.
    moved: bool,
    /// The order there was, for Esc.
    before: Vec<String>,
    /// When the page last scrolled for it.
    scrolled: Option<Instant>,
}

#[derive(Default)]
pub(super) struct Rows {
    spots: Vec<(String, Moving)>,
    /// Where each is in this frame, in their order.
    laid: Vec<f32>,
    high: f32,
    held: Option<Held>,
    /// The one that passes over the others, until it is in its place.
    lifted: Option<String>,
    /// How far down the page the first one is.
    top: Rc<Cell<f32>>,
}

fn keys(sheets: &[Sheet]) -> Vec<String> {
    sheets.iter().map(|sheet| sheet.template.key()).collect()
}

/// The whole order after the ones there are were put in another. Those that are
/// gone stay between the same places.
fn merged(old: &[String], now: &[String]) -> Vec<String> {
    let mut next = now.iter();
    let mut all: Vec<String> = Vec::with_capacity(old.len());
    for key in old {
        let key = if now.contains(key) {
            next.next()
        } else {
            Some(key)
        };
        all.extend(key.cloned());
    }
    all.extend(next.cloned());
    all
}

/// Puts templates in the writer's order. Any it doesn't know come last.
pub(super) fn arrange(all: &mut [Template], order: &[String]) {
    all.sort_by_cached_key(|it| {
        let key = it.key();
        let place = order.iter().position(|it| *it == key);
        place.unwrap_or(order.len())
    });
}

impl Workspace {
    // The order.

    /// Puts them in the writer's order. Any it doesn't know come last, and stay
    /// where they are from then on.
    pub(super) fn put_in_order(&mut self, sheets: &mut [Sheet]) {
        let order = &mut self.state.template_order;
        let known = order.len();
        for key in keys(sheets) {
            if !order.contains(&key) {
                order.push(key);
            }
        }
        sheets.sort_by_cached_key(|sheet| {
            let key = sheet.template.key();
            order.iter().position(|it| *it == key)
        });
        if order.len() != known {
            self.remember();
        }
    }

    /// What a template goes by. Another folder may have one that is called the
    /// same, which had that first. `not` is one that has another name now.
    fn key_of(&self, path: &Path, not: Option<&Path>) -> Option<String> {
        let of = |sheet: &&Sheet| sheet.template.path.as_deref() == Some(path);
        if let Some(sheet) = self.sheets.iter().find(of) {
            return Some(sheet.template.key());
        }
        let key = templates::key_of(&self.root_of(path)?, path)?;
        let others = self.sheets.iter().filter(|sheet| {
            let path = sheet.template.path.as_deref();
            path.is_some() && path != not
        });
        let taken = others.map(|sheet| sheet.template.key()).any(|it| it == key);
        Some(if taken {
            path.to_string_lossy().into_owned()
        } else {
            key
        })
    }

    /// A new one goes last, or right after the one it is a copy of.
    pub(super) fn place_template(&mut self, path: &Path, after: Option<&str>) {
        let Some(key) = self.key_of(path, None) else {
            return;
        };
        // Another by that name may have been chosen before it was deleted.
        if self.settings.quick_note_template == key {
            self.start_quick_notes_with(BLANK.into());
        }
        let sheets = keys(&self.sheets);
        let order = &mut self.state.template_order;
        for one in sheets {
            if !order.contains(&one) {
                order.push(one);
            }
        }
        order.retain(|it| *it != key);
        let at = after.and_then(|after| order.iter().position(|it| it == after));
        order.insert(at.map_or(order.len(), |at| at + 1), key);
        self.remember();
    }

    /// With another name it is still the same template.
    pub(super) fn follow_template(&mut self, was: &Path, now: &Path) {
        let (Some(was), Some(now)) = (self.key_of(was, None), self.key_of(now, Some(was))) else {
            return;
        };
        if self.settings.quick_note_template == was {
            self.start_quick_notes_with(now.clone());
        }
        let order = &mut self.state.template_order;
        order.retain(|it| *it != now);
        if let Some(one) = order.iter_mut().find(|it| **it == was) {
            *one = now;
        }
        self.remember();
    }

    fn keep_order(&mut self) {
        let order = merged(&self.state.template_order, &keys(&self.sheets));
        if order != self.state.template_order {
            self.state.template_order = order;
            self.remember();
        }
    }

    fn move_row(&mut self, key: &str, by: isize, cx: &mut Context<Self>) {
        let place = |it: &Sheet| it.template.key() == key;
        let Some(from) = self.sheets.iter().position(place) else {
            return;
        };
        let to = from.checked_add_signed(by);
        let Some(to) = to.filter(|to| *to < self.sheets.len()) else {
            return;
        };
        self.sheets.swap(from, to);
        self.order.lifted = Some(key.to_owned());
        self.keep_order();
        self.tell_finder(cx);
        // The keyboard goes with it, maybe out of view.
        if let Some(screen) = &self.screen {
            let view = screen.scroll.bounds();
            let top = self.order.top.get() + to as f32 * (self.order.high + 1.);
            let top = view.top() + screen.scroll.offset().y + px(top);
            let size = gpui::size(view.size.width, px(self.order.high));
            self.reveal(gpui::Bounds::new(gpui::point(view.left(), top), size));
        }
        cx.notify();
    }

    // Dragging.

    fn hold_row(&mut self, key: &str, from: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(top) = self.first_row() else { return };
        let mut spots = self.order.spots.iter();
        let Some((_, spot)) = spots.find(|(it, _)| it == key) else {
            return;
        };
        let at = spot.here(cx) * UNIT;
        self.order.held = Some(Held {
            key: key.to_owned(),
            from,
            now: from,
            grip: f32::from(from.y) - top - at,
            moved: false,
            before: keys(&self.sheets),
            scrolled: None,
        });
        cx.notify();
    }

    fn drag_row(&mut self, to: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(held) = &mut self.order.held else {
            return;
        };
        held.now = to;
        if !held.moved && f32::from(to.y - held.from.y).abs() < STEADY {
            return;
        }
        held.moved = true;
        self.order.lifted = Some(held.key.clone());
        cx.notify();
    }

    fn let_go_of_row(&mut self, cx: &mut Context<Self>) {
        if self.order.held.take().is_some_and(|held| held.moved) {
            self.keep_order();
            self.tell_finder(cx);
        }
        cx.notify();
    }

    /// Esc puts a row back where it was picked up. Says whether one was held.
    pub(super) fn drop_row(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(held) = self.order.held.take_if(|held| held.moved) else {
            return false;
        };
        self.sheets.sort_by_cached_key(|sheet| {
            let key = sheet.template.key();
            held.before.iter().position(|it| *it == key)
        });
        cx.notify();
        true
    }

    /// Where the first row is in the window.
    fn first_row(&self) -> Option<f32> {
        let scroll = &self.screen.as_ref()?.scroll;
        let top = scroll.bounds().top() + scroll.offset().y;
        Some(f32::from(top) + self.order.top.get())
    }

    /// Scrolls towards the end that a held row is near.
    fn scroll_for_row(&mut self, window: &Window, cx: &App) {
        let Some(screen) = &self.screen else { return };
        let Some(held) = self.order.held.as_mut().filter(|held| held.moved) else {
            return;
        };
        let view = screen.scroll.bounds();
        let y = held.now.y;
        let up = 1. - f32::from(y - view.top()) / NEAR;
        let down = 1. - f32::from(view.bottom() - y) / NEAR;
        let speed = (down.clamp(0., 1.) - up.clamp(0., 1.)) * FAST;
        let mut offset = screen.scroll.offset();
        let end = -screen.scroll.max_offset().y;
        let is_over = |y: Pixels| (speed < 0. && y >= px(0.)) || (speed > 0. && y <= end);
        if speed == 0. || is_over(offset.y) {
            held.scrolled = None;
            return;
        }
        let now = cx.background_executor().now();
        let since = held.scrolled.replace(now);
        let since = since.map_or(0., |since| (now - since).as_secs_f32().min(0.05));
        offset.y = (offset.y - px(speed * since)).clamp(end, px(0.));
        screen.scroll.set_offset(offset);
        window.request_animation_frame();
    }

    /// Finds the place of every row, for the frame that is being drawn.
    pub(super) fn lay_rows(&mut self, width: f32, window: &Window, cx: &mut Context<Self>) {
        let is_open = |screen: &settings::Screen| screen.kind == Kind::Templates;
        if !self.screen.as_ref().is_some_and(is_open) {
            // It went with the row in the hand.
            if self.order.held.take().is_some_and(|held| held.moved) {
                self.keep_order();
            }
            self.order.lifted = None;
            return;
        }
        let high = if width < WIDE { HIGH_NARROW } else { HIGH };
        let step = high + 1.;
        let count = self.sheets.len();
        self.scroll_for_row(window, cx);
        let mut held_at = None;
        let top = self.first_row();
        if let Some(held) = self.order.held.as_ref().filter(|held| held.moved)
            && let Some(top) = top
            && let Some(from) = self
                .sheets
                .iter()
                .position(|it| it.template.key() == held.key)
        {
            let end = (count - 1) as f32 * step;
            let at = (f32::from(held.now.y) - top - held.grip).clamp(0., end);
            // A neighbour makes room when half of it is covered.
            let to = (at / step).round() as usize;
            let row = self.sheets.remove(from);
            self.sheets.insert(to, row);
            held_at = Some((to, at));
        }
        let keys = keys(&self.sheets);
        let rows = &mut self.order;
        // Another row, or another width, and everything is there at once.
        let is_known = |key: &String| rows.spots.iter().any(|(it, _)| it == key);
        if rows.high != high || rows.spots.len() != count || !keys.iter().all(is_known) {
            rows.high = high;
            let there =
                |(ix, key): (usize, &String)| (key.clone(), Moving::at(ix as f32 * step / UNIT));
            rows.spots = keys.iter().enumerate().map(there).collect();
        }
        rows.laid.clear();
        for (ix, key) in keys.iter().enumerate() {
            let Some((_, spot)) = rows.spots.iter_mut().find(|(it, _)| it == key) else {
                continue;
            };
            match held_at {
                Some((held, at)) if held == ix => spot.jump(at / UNIT),
                _ => spot.go(ix as f32 * step / UNIT, motion::MOVE, cx),
            }
            rows.laid.push(spot.now(window, cx) * UNIT);
            let is_there = !spot.is_moving() && held_at.is_none();
            if is_there && rows.lifted.as_ref() == Some(key) {
                rows.lifted = None;
            }
        }
    }

    // What there is on the page.

    pub(super) fn templates_page(
        &self,
        width: f32,
        options: &Seen,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let quick = quiet_card(
            width,
            self.now.dark,
            theme,
            vec![self.quick_note_row(options, theme, cx)],
        );
        let list = if self.sheets.is_empty() {
            small("You have no templates yet.", theme)
        } else {
            self.template_rows(width, theme, cx)
        };
        let how =
            (self.sheets.len() > 1).then(|| small("Drag to reorder, or use the arrows.", theme));
        div()
            .flex()
            .flex_col()
            .child(quick)
            .child(section("Your templates", theme).mt(px(30.)))
            .children(how)
            .child(div().h(px(12.)))
            .child(list)
            .child(
                div().flex().mt(px(14.)).ml(px(-8.)).child(
                    quiet_button("new-template", "New template\u{2026}", theme)
                        .child("New template\u{2026}")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.new_template(window, cx);
                        })),
                ),
            )
    }

    fn quick_note_row(&self, seen: &Seen, theme: Theme, cx: &mut Context<Self>) -> AnyElement {
        const NAME: &str = "Default template for Quick Note";
        let names = self.sheets.iter().map(|sheet| sheet.template.name.clone());
        let names = std::iter::once("Blank".into()).chain(names.map(SharedString::from));
        let pick = |this: &mut Self,
                    (ix, name): (usize, SharedString),
                    window: &mut Window,
                    cx: &mut Context<Self>| {
            let sheet = ix.checked_sub(1).and_then(|ix| this.sheets.get(ix));
            // They may have changed under the menu.
            let sheet = sheet.filter(|sheet| sheet.template.name == *name);
            let key = sheet.map_or_else(|| BLANK.into(), |sheet| sheet.template.key());
            this.change_settings(window, cx, |settings| settings.quick_note_template = key);
        };
        let mut options = Options::new("quick-note-template", NAME, names.collect(), pick);
        let now = &self.settings.quick_note_template;
        // One that is gone is the same as none.
        let mut keys = self.sheets.iter().map(|sheet| sheet.template.key());
        options.now = Some(keys.position(|key| key == *now).map_or(0, |ix| ix + 1));
        let menu = self.options_button(options, seen, theme, cx);
        line(NAME, None, Some(menu)).into_any_element()
    }

    /// Without the settings on screen, so only this changes.
    fn start_quick_notes_with(&mut self, key: String) {
        let mut settings = Settings::load(&self.paths).unwrap_or_else(|_| self.settings.clone());
        settings.quick_note_template.clone_from(&key);
        if let Err(error) = settings.save(&self.paths) {
            log::warn!("couldn't change the settings: {error}");
        }
        self.settings.quick_note_template = key;
    }

    fn template_rows(&self, width: f32, theme: Theme, cx: &mut Context<Self>) -> AnyElement {
        let rows = &self.order;
        let high = if rows.high > 0. { rows.high } else { HIGH };
        let step = high + 1.;
        let count = self.sheets.len();
        let lines = (1..count).map(|ix| {
            div()
                .absolute()
                .top(px(ix as f32 * step - 1.))
                .left_0()
                .right_0()
                .h(px(1.))
                .bg(theme.line)
        });
        // A row would pass over them.
        let still = rows.lifted.is_none();
        let lines = div().absolute().inset_0().children(lines);
        let lines = turned("lines", still, motion::HOVER, lines, |el, part| {
            el.opacity(part)
        });
        let mut all: Vec<_> = self.sheets.iter().enumerate().collect();
        // The one that is lifted passes over the others.
        all.sort_by_key(|(_, sheet)| rows.lifted.as_ref() == Some(&sheet.template.key()));
        let all = all.into_iter().map(|(ix, sheet)| {
            let at = rows.laid.get(ix).copied();
            self.template_row(ix, sheet, high, theme, cx)
                .top(px(at.unwrap_or(ix as f32 * step)))
        });
        let all: Vec<_> = all.collect();
        let list = div()
            .relative()
            .h(px(count as f32 * step - 1.))
            .child(self.row_ear(cx))
            .child(lines)
            .children(all);
        quiet_card(width, self.now.dark, theme, vec![list.into_any_element()])
            .mt(px(0.))
            .into_any_element()
    }

    /// Follows the pointer while a row is held, and knows where the rows begin.
    fn row_ear(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let this = cx.weak_entity();
        let held = self.order.held.as_ref().map(|held| held.moved);
        let top = self.order.top.clone();
        let scroll = self.screen.as_ref().map(|screen| screen.scroll.clone());
        canvas(
            move |bounds, _, _| {
                if let Some(scroll) = scroll {
                    let page = scroll.bounds().top() + scroll.offset().y;
                    top.set((bounds.top() - page).into());
                }
            },
            move |_, (), window, _| {
                let Some(moved) = held else { return };
                if moved {
                    window.set_window_cursor_style(CursorStyle::ClosedHand);
                }
                let follow = this.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase.capture() {
                        follow
                            .update(cx, |this, cx| {
                                if event.pressed_button == Some(MouseButton::Left) {
                                    this.drag_row(event.position, cx);
                                } else {
                                    this.let_go_of_row(cx);
                                }
                            })
                            .ok();
                    }
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                    if phase.capture() && event.button == MouseButton::Left {
                        this.update(cx, |this, cx| this.let_go_of_row(cx)).ok();
                    }
                });
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_0()
    }

    /// A template, and what can be done with it.
    fn template_row(
        &self,
        ix: usize,
        sheet: &Sheet,
        high: f32,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let name = &sheet.template.name;
        let key = sheet.template.key();
        let count = self.sheets.len();
        let act =
            |label: &'static str,
             act: fn(&mut Self, &Template, &mut Window, &mut Context<Self>)| {
                let template = sheet.template.clone();
                press(label, label, theme)
                    .aria_label(format!("{label} {name}"))
                    .px(px(8.))
                    .text_size(px(15.))
                    .text_color(theme.soft)
                    .child(label)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        act(this, &template, window, cx);
                    }))
            };
        let change = act("Change", Self::change_template);
        let copy = act("Duplicate", |this, template, window, cx| {
            this.copy_template(template, false, window, cx);
        });
        let throw = act("Delete", Self::throw_template);
        let narrow = high > HIGH;
        let acts = div()
            .flex()
            .flex_none()
            .gap(px(2.))
            .mr(px(-10.))
            .child(change)
            .child(copy)
            .child(throw);
        let words = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .child(div().truncate().child(name.clone()))
            .child(
                div()
                    .truncate()
                    .text_size(px(14.5))
                    .line_height(px(20.))
                    .text_color(theme.soft)
                    .child(sheet.headings.clone()),
            );
        let many = count > 1;
        let grip = many.then(|| {
            div()
                .flex_none()
                .w(px(GRIP))
                .child(icon(&icons::GRIP, theme.soft))
        });
        let hold = key.clone();
        // The buttons are not something to drag by.
        let handle = div()
            .id("handle")
            .flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .items_center()
            .children(grip)
            .child(words)
            .when(many, |el| {
                el.cursor(CursorStyle::OpenHand).on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                        window.prevent_default();
                        this.hold_row(&hold, event.position, cx);
                    }),
                )
            });
        // Over and under the handle, as one thing with it.
        let arrows = many.then(|| {
            div()
                .absolute()
                .top(px(1.))
                .bottom(px(1.))
                .left(px((GRIP_WIDE - ARROW.0) / 2.))
                .flex()
                .flex_col()
                .justify_between()
                .child(self.arrow(&key, name, true, ix > 0, theme, cx))
                .child(self.arrow(&key, name, false, ix + 1 < count, theme, cx))
        });
        let first = div()
            .relative()
            .flex()
            .items_center()
            .gap(px(12.))
            .h(px(HIGH))
            .child(handle)
            .children(arrows);
        let up = self.order.lifted.as_ref() == Some(&key);
        // What it passes over is covered.
        let sheet = ground(theme, self.now.dark);
        let rim = theme.edge.unwrap_or(theme.line);
        let paper = div()
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(-10.))
            .right(px(-10.))
            .rounded(px(8.))
            .when(up, |el| el.bg(sheet));
        // It covers them at once, and only its shadow comes and goes.
        let paper = turned("up", up, motion::HOVER, paper, move |el, part| {
            el.when(part > 0., |el| {
                el.shadow(vec![
                    shade(rim.opacity(part), 0., 0., 1.),
                    shade(hsla(0., 0., 0., 0.16 * part), 3., 12., 0.),
                ])
            })
        });
        let (back, on) = (key.clone(), key.clone());
        div()
            .id(SharedString::from(format!("template {key}")))
            .key_context("TemplateRow")
            .role(Role::Group)
            .aria_label(name.clone())
            .aria_position_in_set(ix + 1)
            .aria_size_of_set(count)
            .absolute()
            .left_0()
            .right_0()
            .h(px(high))
            .on_action(cx.listener(move |this, _: &MoveRowUp, _, cx| {
                this.move_row(&back, -1, cx);
            }))
            .on_action(cx.listener(move |this, _: &MoveRowDown, _, cx| {
                this.move_row(&on, 1, cx);
            }))
            .child(paper)
            .map(|el| {
                if narrow {
                    el.child(first)
                        .child(div().flex().justify_end().mt(px(-6.)).child(acts))
                } else {
                    el.child(first.child(acts))
                }
            })
    }

    /// Moves a row by one. At the end it is dimmed, and stays for the keyboard,
    /// which may have just brought the row there.
    fn arrow(
        &self,
        key: &str,
        name: &str,
        up: bool,
        can: bool,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        // No tooltip: it would lie on the handle and the other arrow.
        let (id, sign, by): (_, &Icon, _) = if up {
            ("up", &icons::MOVE_UP, -1)
        } else {
            ("down", &icons::MOVE_DOWN, 1)
        };
        let key = key.to_owned();
        let sign = div().child(icon(sign, theme.soft));
        let sign = turned("sign", can, motion::HOVER, sign, |el, part| {
            el.opacity(motion::between(0.28, 1., part))
        });
        let label = if up {
            format!("Move {name} up")
        } else {
            format!("Move {name} down")
        };
        let el = div()
            .id(id)
            .role(Role::Button)
            .aria_label(label)
            .tab_index(0)
            .flex()
            .flex_none()
            .justify_center()
            .when(up, |el| el.items_end().pb(px(3.)))
            .when(!up, |el| el.items_start().pt(px(3.)))
            .w(px(ARROW.0))
            .h(px(ARROW.1))
            .rounded(px(6.))
            .child(glow(
                if can {
                    theme.hover
                } else {
                    gpui::transparent_black()
                },
                6.,
                RING,
            ))
            .child(sign)
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .when(can, |el| {
                el.cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| this.move_row(&key, by, cx)))
            });
        focus_ring(el, theme)
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::Desk;
    use super::*;
    use gpui::{Modifiers, TestAppContext, VisualTestContext, point};

    fn names(desk: &Desk, cx: &mut VisualTestContext) -> Vec<String> {
        desk.workspace.read_with(cx, |this, _| {
            let names = this.sheets.iter().map(|it| it.template.name.clone());
            names.collect()
        })
    }

    fn open_page(desk: &Desk, cx: &mut VisualTestContext) {
        desk.workspace.update_in(cx, |this, window, cx| {
            this.open_screen(Kind::Templates, window, cx);
        });
        cx.run_until_parked();
    }

    fn act(
        desk: &Desk,
        cx: &mut VisualTestContext,
        act: impl FnOnce(&mut Workspace, &mut Window, &mut Context<Workspace>),
    ) {
        desk.workspace.update_in(cx, act);
        cx.run_until_parked();
    }

    fn saved(desk: &Desk, cx: &mut VisualTestContext) -> Vec<String> {
        let paths = desk.workspace.read_with(cx, |this, _| this.paths.clone());
        State::load(&paths).template_order
    }

    #[gpui::test]
    async fn the_order_is_the_writers(cx: &mut TestAppContext) {
        let (desk, cx) = Desk::open(&[("a.md", "a")], cx);
        open_page(&desk, cx);
        act(&desk, cx, |this, _, cx| this.move_row("Project.md", -1, cx));
        act(&desk, cx, |this, _, cx| this.move_row("Project.md", -1, cx));
        // There is nothing over the first or under the last.
        act(&desk, cx, |this, _, cx| this.move_row("Project.md", -1, cx));
        act(&desk, cx, |this, _, cx| this.move_row("Meeting.md", 1, cx));
        assert_eq!(names(&desk, cx), ["Project", "Journal", "Meeting"]);
        assert_eq!(saved(&desk, cx), ["Project.md", "Journal.md", "Meeting.md"]);
        // A copy is under its original, and a new one is last.
        act(&desk, cx, |this, window, cx| {
            let project = this.sheets[0].template.clone();
            this.copy_template(&project, false, window, cx);
        });
        let note = desk.path("a.md");
        act(&desk, cx, |this, _, cx| {
            this.save_note_as_template(note, cx)
        });
        desk.look(cx);
        let all = ["Project", "Project copy", "Journal", "Meeting", "a"];
        assert_eq!(names(&desk, cx), all);
        // Another name doesn't move it.
        let copy = desk.path("Templates/Project copy.md");
        act(&desk, cx, |this, window, cx| {
            this.change_place(copy, Change::Title("Boat".into()), window, cx);
        });
        desk.look(cx);
        let all = ["Project", "Boat", "Journal", "Meeting", "a"];
        assert_eq!(names(&desk, cx), all);
        // One that is gone for a while comes back to its place.
        let (boat, away) = (desk.path("Templates/Boat.md"), desk.path("Boat.txt.away"));
        std::fs::rename(&boat, &away).unwrap();
        desk.look(cx);
        act(&desk, cx, |this, _, cx| this.move_row("a.md", -1, cx));
        std::fs::rename(&away, &boat).unwrap();
        desk.look(cx);
        let all = ["Project", "Boat", "Journal", "a", "Meeting"];
        assert_eq!(names(&desk, cx), all);
        // The chooser has them in the same order.
        cx.simulate_keystrokes(&crate::keys::here("escape cmd-shift-n enter"));
        cx.run_until_parked();
        let open = desk
            .workspace
            .read_with(cx, |this, _| this.note.as_ref().unwrap().path.clone());
        assert_eq!(open, desk.path("Project.md"));
    }

    #[gpui::test]
    async fn a_row_is_dragged(cx: &mut TestAppContext) {
        let (desk, cx) = Desk::open(&[("a.md", "a")], cx);
        open_page(&desk, cx);
        let (left, top, step) = desk.workspace.read_with(cx, |this, _| {
            let view = this.screen.as_ref().unwrap().scroll.bounds();
            let left = f32::from(view.center().x) - 60.;
            (left, this.first_row().unwrap(), this.order.high + 1.)
        });
        let on = |row: f32| point(px(left), px(top + step * row + 20.));
        let none = Modifiers::none();
        let button = MouseButton::Left;
        // A press alone moves nothing.
        cx.simulate_mouse_down(on(0.), button, none);
        cx.simulate_mouse_up(on(0.), button, none);
        assert_eq!(names(&desk, cx), ["Journal", "Meeting", "Project"]);
        cx.simulate_mouse_down(on(0.), button, none);
        cx.simulate_mouse_move(on(0.4), button, none);
        cx.run_until_parked();
        assert_eq!(names(&desk, cx), ["Journal", "Meeting", "Project"]);
        cx.simulate_mouse_move(on(1.7), button, none);
        cx.run_until_parked();
        assert_eq!(names(&desk, cx), ["Meeting", "Project", "Journal"]);
        // Esc puts it back, and leaves the settings open.
        cx.simulate_keystrokes("escape");
        assert_eq!(names(&desk, cx), ["Journal", "Meeting", "Project"]);
        assert!(
            desk.workspace
                .read_with(cx, |this, _| this.screen.is_some())
        );
        cx.simulate_mouse_up(on(1.7), button, none);
        cx.simulate_mouse_down(on(2.), button, none);
        cx.simulate_mouse_move(on(-4.), button, none);
        cx.run_until_parked();
        cx.simulate_mouse_up(on(-4.), button, none);
        cx.run_until_parked();
        assert_eq!(names(&desk, cx), ["Project", "Journal", "Meeting"]);
        assert_eq!(saved(&desk, cx), ["Project.md", "Journal.md", "Meeting.md"]);
    }

    #[test]
    fn what_is_gone_keeps_its_place() {
        let all = |text: &str| -> Vec<String> { text.split(' ').map(Into::into).collect() };
        assert_eq!(merged(&all("a b c d"), &all("d a c")), all("d b a c"));
        assert_eq!(merged(&[], &all("b a")), all("b a"));
        assert_eq!(merged(&all("a b"), &all("b a c")), all("b a c"));
    }
}
