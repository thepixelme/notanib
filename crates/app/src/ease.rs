//! Small movements that need nothing of the window but a place to draw: what
//! comes and goes, what takes another's place, and what slides to a new one.

use crate::motion::{Feel, Moving};
use crate::theme::Theme;
use gpui::{
    AnimationExt, AnyElement, App, BorderStyle, Bounds, BoxShadow, ContentMask, Element, ElementId,
    GlobalElementId, Hsla, InspectorElementId, IntoElement, LayoutId, Pixels, SharedString,
    SpringAnimation, Style, Window, div, fill, hsla, point, prelude::*, px, quad, relative, size,
};
use std::cell::Cell;
use std::panic::Location;
use std::rc::Rc;

/// Draws an element at a number that glides to `to`. At first it is there.
pub fn eased<E: IntoElement + 'static>(
    id: impl Into<ElementId>,
    to: f32,
    feel: Feel,
    el: E,
    draw: impl FnOnce(E, f32) -> E + 'static,
) -> AnyElement {
    let spring = SpringAnimation::new(feel.spring()).to(to);
    el.with_spring(id, spring, draw).into_any_element()
}

/// The same between no and yes.
pub fn turned<E: IntoElement + 'static>(
    id: impl Into<ElementId>,
    on: bool,
    feel: Feel,
    el: E,
    draw: impl FnOnce(E, f32) -> E + 'static,
) -> AnyElement {
    eased(id, if on { 1. } else { 0. }, feel, el, draw)
}

/// Comes up from nothing when it is first drawn.
pub fn appearing<E: IntoElement + Styled + 'static>(
    id: impl Into<ElementId>,
    feel: Feel,
    el: E,
) -> AnyElement {
    let spring = SpringAnimation::new(feel.spring()).to(1.).from(0.);
    el.with_spring(id, spring, |el, part| el.opacity(part))
        .into_any_element()
}

/// Something that is on screen or not, and still known while it goes.
pub struct There<T> {
    it: Option<T>,
    part: Moving,
}

/// It, how much of it is there, and whether it can still be used.
pub type Seen<T> = Option<(T, f32, bool)>;

impl<T> Default for There<T> {
    fn default() -> Self {
        Self {
            it: None,
            part: Moving::at(0.),
        }
    }
}

impl<T: Clone> There<T> {
    /// There already, so that it doesn't have to come.
    pub fn from_the_start(it: T) -> Self {
        Self {
            it: Some(it),
            part: Moving::at(1.),
        }
    }

    /// It may be on its way out.
    pub fn is_there(&self) -> bool {
        self.it.is_some()
    }

    pub fn follow(&mut self, now: Option<T>, feel: Feel, window: &Window, cx: &App) -> Seen<T> {
        let live = now.is_some();
        if live {
            self.it = now;
        }
        self.part.go(if live { 1. } else { 0. }, feel, cx);
        let part = self.part.now(window, cx);
        if !live && !self.part.is_moving() {
            self.it = None;
        }
        Some((self.it.clone()?, part, live))
    }
}

/// Which of many things has something, such as the row under the pointer, and
/// those that just had it. The others cost nothing.
pub struct Few<T>(Vec<(T, Moving, f32)>);

impl<T> Default for Few<T> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<T: PartialEq> Few<T> {
    pub fn follow(&mut self, now: Option<T>, feel: Feel, window: &Window, cx: &App) {
        for (it, moving, _) in &mut self.0 {
            let has = now.as_ref() == Some(it);
            moving.go(if has { 1. } else { 0. }, feel, cx);
        }
        if let Some(now) = now
            && !self.0.iter().any(|(it, ..)| *it == now)
        {
            let mut moving = Moving::at(0.);
            moving.go(1., feel, cx);
            self.0.push((now, moving, 0.));
        }
        self.0.retain_mut(|(_, moving, part)| {
            *part = moving.now(window, cx).clamp(0., 1.);
            moving.goal() > 0. || moving.is_moving()
        });
    }

    /// How much of it that one has.
    pub fn part(&self, is: impl Fn(&T) -> bool) -> f32 {
        let one = self.0.iter().find(|(it, ..)| is(it));
        one.map_or(0., |(.., part)| *part)
    }
}

/// How strong a panel is that opens over words. It covers them early and is soon
/// gone again, so that two texts are hardly ever read through each other.
pub fn solid(part: f32, live: bool) -> f32 {
    let part = part.clamp(0., 1.);
    if live {
        1. - (1. - part).powi(4)
    } else {
        part.powi(3)
    }
}

/// Of two texts in one place the first is nearly gone before the other comes.
pub fn goes(part: f32) -> f32 {
    (1. - part * 2.).clamp(0., 1.)
}

pub fn comes(part: f32) -> f32 {
    ((part - 0.35) / 0.65).clamp(0., 1.)
}

/// What is on its way out. It is drawn, and the pointer goes through it.
pub struct Inert(AnyElement);

pub fn inert(el: impl IntoElement) -> Inert {
    Inert(el.into_any_element())
}

/// For what may be on its way out.
pub fn unless(live: bool, el: impl IntoElement) -> AnyElement {
    if live {
        el.into_any_element()
    } else {
        inert(el).into_any_element()
    }
}

/// How much of its height a thing takes, uncovered from its lower edge as a
/// drawer is.
pub struct Unfold {
    id: ElementId,
    child: AnyElement,
    part: f32,
}

pub fn unfold(id: impl Into<ElementId>, part: f32, child: impl IntoElement) -> Unfold {
    Unfold {
        id: id.into(),
        child: child.into_any_element(),
        part,
    }
}

/// One thing where there was another: they fade into each other.
pub struct Swap<T> {
    id: ElementId,
    now: T,
    feel: Feel,
    draw: Box<dyn Fn(&T) -> AnyElement>,
}

pub fn swap<T: Clone + PartialEq + 'static>(
    id: impl Into<ElementId>,
    now: T,
    feel: Feel,
    draw: impl Fn(&T) -> AnyElement + 'static,
) -> Swap<T> {
    Swap {
        id: id.into(),
        now,
        feel,
        draw: Box::new(draw),
    }
}

struct Swapped<T> {
    now: T,
    /// What there was, and how strong it was when it went.
    before: Option<(T, f32)>,
    part: Moving,
}

/// Where the chosen one of a few is. It is told as they are laid out.
pub type Mark = Rc<Cell<Option<Bounds<Pixels>>>>;

/// Tells a mark where its parent is.
pub fn marks(mark: &Mark) -> impl IntoElement + use<> {
    let mark = mark.clone();
    gpui::canvas(move |bounds, _, _| mark.set(Some(bounds)), |_, _, _, _| {})
        .absolute()
        .top_0()
        .left_0()
        .size_full()
}

/// What the chosen one is known by.
#[derive(Clone, Copy)]
enum Look {
    /// A line under it.
    Line(Hsla),
    /// A stroke as long and as wide as its mark, in a column.
    Stroke(Hsla),
    /// A slip of paper behind it, with its edge.
    Slip(Hsla, Hsla),
}

/// What slides from one choice to the next. A line or a stroke is the last child
/// of what holds them all, and a slip the first.
pub struct Underline {
    mark: Mark,
    /// Which one it is under. While that is the same, what moves is the room
    /// around them, and the line goes with its word at once.
    under: SharedString,
    look: Look,
    feel: Feel,
}

pub fn underline(mark: Mark, under: impl Into<SharedString>, color: Hsla, feel: Feel) -> Underline {
    slides(mark, under, Look::Line(color), feel)
}

pub fn beside(mark: Mark, under: impl Into<SharedString>, color: Hsla, feel: Feel) -> Underline {
    slides(mark, under, Look::Stroke(color), feel)
}

pub fn slip(mark: Mark, under: impl Into<SharedString>, theme: Theme, feel: Feel) -> Underline {
    let edge = theme.edge.unwrap_or(theme.soft.opacity(0.35));
    slides(mark, under, Look::Slip(theme.paper, edge), feel)
}

fn slides(mark: Mark, under: impl Into<SharedString>, look: Look, feel: Feel) -> Underline {
    Underline {
        mark,
        under: under.into(),
        look,
        feel,
    }
}

struct Slid {
    under: SharedString,
    left: Moving,
    width: Moving,
    strength: Moving,
}

impl Element for Inert {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.0.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        // Where the pointer can reach something is settled here, and what shows
        // of it only as it is painted.
        let nowhere = ContentMask {
            bounds: Bounds::default(),
        };
        window.with_content_mask(Some(nowhere), |window| self.0.prepaint(window, cx));
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.0.paint(window, cx);
    }
}

impl Element for Unfold {
    type RequestLayoutState = LayoutId;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, LayoutId) {
        // How high it is was seen in the last frame. In the first there is
        // nothing of it to see yet.
        let whole = id.map_or(px(0.), |id| {
            window.with_element_state(id, |whole: Option<Pixels>, _| {
                let whole = whole.unwrap_or_default();
                (whole, whole)
            })
        });
        let height = if self.part < 1. {
            window.pixel_snap(whole * self.part).into()
        } else {
            gpui::Length::Auto
        };
        let style = Style {
            display: gpui::Display::Block,
            size: size(relative(1.).into(), height),
            flex_shrink: 0.,
            ..Style::default()
        };
        let child = self.child.request_layout(window, cx);
        (window.request_layout(style, [child], cx), child)
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        child: &mut LayoutId,
        window: &mut Window,
        cx: &mut App,
    ) {
        let whole = window.layout_bounds(*child).size.height;
        if let Some(id) = id {
            window.with_element_state(id, |_: Option<Pixels>, _| ((), whole));
        }
        let up = point(px(0.), bounds.size.height - whole);
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            window.with_element_offset(up, |window| self.child.prepaint(window, cx));
        });
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut LayoutId,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            self.child.paint(window, cx);
        });
    }
}

impl<T: Clone + PartialEq + 'static> Element for Swap<T> {
    type RequestLayoutState = AnyElement;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, AnyElement) {
        let state = |state: Option<Swapped<T>>, window: &mut Window| {
            let mut state = state.unwrap_or_else(|| Swapped {
                now: self.now.clone(),
                before: None,
                part: Moving::at(1.),
            });
            if state.now != self.now {
                let part = state.part.now(window, cx);
                let was = state.now.clone();
                // Of two that were fading already, the one that shows more.
                state.before = match state.before.take() {
                    Some((first, strength)) if strength * goes(part) > comes(part) => {
                        Some((first, strength * goes(part)))
                    }
                    _ => Some((was, comes(part))),
                };
                state.part.jump(0.);
                state.part.go(1., self.feel, cx);
            }
            // Even if it is equal: it may say more than it is compared by.
            state.now = self.now.clone();
            let part = state.part.now(window, cx);
            if !state.part.is_moving() {
                state.before = None;
            }
            ((state.before.clone(), part), state)
        };
        let (before, part) = match id {
            Some(id) => window.with_element_state(id, state),
            None => (None, 1.),
        };
        let now = (self.draw)(&self.now);
        let before = before.map(|(before, strength)| {
            let before = div()
                .absolute()
                .top_0()
                .left_0()
                .min_w_full()
                .opacity(strength * goes(part))
                .child((self.draw)(&before));
            inert(before)
        });
        let mut el = div()
            .relative()
            .min_w_0()
            .child(
                div()
                    .min_w_0()
                    .when(part < 1., |el| el.opacity(comes(part)))
                    .child(now),
            )
            .children(before)
            .into_any_element();
        (el.request_layout(window, cx), el)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        el: &mut AnyElement,
        window: &mut Window,
        cx: &mut App,
    ) {
        el.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        el: &mut AnyElement,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        el.paint(window, cx);
    }
}

impl Element for Underline {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some("underline".into())
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style {
            position: gpui::Position::Absolute,
            ..Style::default()
        };
        style.inset.top = px(0.).into();
        style.inset.left = px(0.).into();
        style.size = size(relative(1.).into(), relative(1.).into());
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut Window,
        _: &mut App,
    ) {
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        /// A spring rests within a thousandth of what it counts in.
        const UNIT: f32 = 100.;
        let Some(id) = id else { return };
        let down = matches!(self.look, Look::Stroke(_));
        let to = self.mark.get().map(|it| {
            let (start, long) = if down {
                (it.top() - bounds.top(), it.size.height)
            } else {
                (it.left() - bounds.left(), it.size.width)
            };
            (f32::from(start) / UNIT, f32::from(long) / UNIT, it)
        });
        let (left, width, strength) = window.with_element_state(id, |state, window| {
            let mut state = state.unwrap_or_else(|| {
                let (left, width) = to.map_or((0., 0.), |(left, width, _)| (left, width));
                Slid {
                    under: self.under.clone(),
                    left: Moving::at(left),
                    width: Moving::at(width),
                    strength: Moving::at(if to.is_some() { 1. } else { 0. }),
                }
            });
            if let Some((left, width, _)) = to {
                let nowhere = state.strength.now(window, cx) == 0.;
                let same = state.under == self.under && !state.left.is_moving();
                if nowhere || (same && !state.width.is_moving()) {
                    // It has nowhere to come from, or nothing was chosen.
                    state.left.jump(left);
                    state.width.jump(width);
                }
                state.left.go(left, self.feel, cx);
                state.width.go(width, self.feel, cx);
                state.under = self.under.clone();
            }
            let there = if to.is_some() { 1. } else { 0. };
            state.strength.go(there, self.feel, cx);
            let now = (
                state.left.now(window, cx),
                state.width.now(window, cx),
                state.strength.now(window, cx),
            );
            (now, state)
        });
        if strength > 0. {
            let mark = to.map_or(bounds, |(.., mark)| mark);
            let (start, long) = (px(left * UNIT), px(width * UNIT));
            let left = bounds.left() + start;
            match self.look {
                Look::Line(color) => {
                    let at = point(left, mark.bottom() - px(2.));
                    let line = Bounds::new(at, size(long, px(2.)));
                    window.paint_quad(fill(line, color.opacity(strength)));
                }
                Look::Stroke(color) => {
                    let at = point(mark.left(), bounds.top() + start);
                    let stroke = Bounds::new(at, size(mark.size.width, long));
                    window.paint_quad(fill(stroke, color.opacity(strength)));
                }
                Look::Slip(paper, edge) => {
                    let at = point(left, mark.top());
                    let slip = Bounds::new(at, size(long, mark.size.height));
                    let corners = px(7.).into();
                    let shadow = BoxShadow {
                        color: hsla(0.07, 0.3, 0.1, 0.08 * strength),
                        offset: point(px(0.), px(1.)),
                        blur_radius: px(2.),
                        spread_radius: px(0.),
                        inset: false,
                    };
                    window.paint_drop_shadows(slip, corners, &[shadow]);
                    window.paint_quad(quad(
                        slip,
                        corners,
                        paper.opacity(strength),
                        px(1.),
                        edge.opacity(strength),
                        BorderStyle::Solid,
                    ));
                }
            }
        }
    }
}
