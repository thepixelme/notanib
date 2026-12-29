//! The ground that comes up softly under what the pointer is on.

use crate::motion::{HOVER, Moving};
use gpui::{
    App, Bounds, DispatchPhase, Element, ElementId, GlobalElementId, Hitbox, HitboxBehavior, Hsla,
    InspectorElementId, LayoutId, MouseMoveEvent, Pixels, Position, Style, Window, fill, px,
};
use std::cell::Cell;
use std::panic::Location;
use std::rc::Rc;

/// The first child of what it lies under, which needs an id.
pub struct Glow {
    color: Hsla,
    corner: Pixels,
    /// How far it reaches past the inside of the border.
    past: Pixels,
    /// It is there without the pointer, for the keyboard or for a state.
    held: bool,
    /// The pointer makes no difference.
    steady: bool,
}

impl Glow {
    /// It is there or not, wherever the pointer is.
    pub fn only(self, held: bool) -> Self {
        Self {
            held,
            steady: true,
            ..self
        }
    }

    pub fn held(mut self, held: bool) -> Self {
        self.held = held;
        self
    }
}

pub fn glow(color: Hsla, corner: f32, past: f32) -> Glow {
    Glow {
        color,
        corner: px(corner),
        past: px(past),
        held: false,
        steady: false,
    }
}

#[derive(Clone)]
struct Warmth {
    moving: Moving,
    hovered: Rc<Cell<bool>>,
}

impl Element for Glow {
    type RequestLayoutState = ();
    type PrepaintState = Hitbox;

    fn id(&self) -> Option<ElementId> {
        Some("glow".into())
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
        let past = (-self.past).into();
        let mut style = Style {
            position: Position::Absolute,
            ..Style::default()
        };
        style.inset.top = past;
        style.inset.right = past;
        style.inset.bottom = past;
        style.inset.left = past;
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        _: &mut App,
    ) -> Hitbox {
        window.insert_hitbox(bounds, HitboxBehavior::Normal)
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        hitbox: &mut Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(id) = id else { return };
        let on = hitbox.is_hovered(window);
        let (warm, hovered) = window.with_element_state(id, |state: Option<Warmth>, window| {
            let mut state = state.unwrap_or_else(|| Warmth {
                moving: Moving::at(if self.held { 1. } else { 0. }),
                hovered: Rc::default(),
            });
            state.hovered.set(on);
            let to = if on && !self.steady || self.held {
                1.
            } else {
                0.
            };
            state.moving.go(to, HOVER, cx);
            let warm = state.moving.now(window, cx);
            ((warm, state.hovered.clone()), state)
        });
        if warm > 0. {
            let color = self.color.opacity(warm);
            window.paint_quad(fill(bounds, color).corner_radii(self.corner));
        }
        let (hitbox, view) = (hitbox.clone(), window.current_view());
        window.on_mouse_event(move |_: &MouseMoveEvent, phase, window, cx| {
            if phase == DispatchPhase::Capture && hitbox.is_hovered(window) != hovered.get() {
                hovered.set(!hovered.get());
                cx.notify(view);
            }
        });
    }
}
