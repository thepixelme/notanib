//! How things move. Only drawing ever waits for a movement: what was asked for
//! has already happened, and the keyboard is already where it goes.

use gpui::{App, SpringConfig, Window};
use std::time::Instant;

/// How a movement feels: how fast it goes, and whether it gives a little.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Feel {
    /// Of the spring, in radians a second.
    rate: f32,
    /// 1 comes to rest without going past. Less goes past a little first.
    damping: f32,
}

impl Feel {
    /// The same for the springs that GPUI keeps with an element.
    pub const fn spring(self) -> SpringConfig {
        SpringConfig::new(self.rate * self.rate, 2. * self.damping * self.rate, 1.)
    }
}

/// Starts softly, and has 1% of the way left after this many milliseconds.
const fn glide(ms: f32) -> Feel {
    Feel {
        rate: 6640. / ms,
        damping: 1.,
    }
}

/// The ribbon reaches its lowest point after 220 ms, a twenty-fifth further
/// than its length, and comes up to rest in about as long again.
pub const DROP: Feel = Feel {
    rate: 20.5,
    damping: 0.72,
};
/// A Quick Note, on its way down.
pub const HANG: Feel = glide(240.);
pub const DRAW_BACK: Feel = glide(220.);
pub const LIST: Feel = glide(200.);
pub const FOCUS: Feel = glide(250.);
pub const SWITCH: Feel = glide(120.);
pub const FOLDER: Feel = glide(180.);
pub const SEARCH: Feel = glide(160.);
pub const MOVE: Feel = glide(200.);
pub const DELETE: Feel = glide(180.);
pub const PANEL: Feel = glide(140.);
pub const HOVER: Feel = glide(100.);
/// The settings, over the page.
pub const SCREEN: Feel = glide(250.);
/// From one theme to another, and between light and dark.
pub const COLORS: Feel = glide(240.);
/// The size of the writing, the space between its lines, and their length.
pub const TYPE: Feel = glide(200.);
/// The stroke beside the open note, and other marks of what is chosen.
pub const MARK: Feel = glide(200.);
/// From one view of the list to another.
pub const VIEW: Feel = glide(260.);
/// Menus, and one word in the place of another.
pub const MENU: Feel = glide(130.);
/// The tint on words that just came back, until the page is itself again.
pub const SETTLE: Feel = glide(1800.);
/// A line of news above the page, and the bars that open there.
pub const NOTICE: Feel = glide(180.);

/// Near enough to stop: a third of a pixel over the width of the list.
const NEAR: f32 = 0.001;
const SLOW: f32 = 0.05;

/// A number on its way to another, usually between 0 and 1. It can be sent
/// elsewhere at any moment, and goes on from where it is, as fast as it was.
#[derive(Clone, Copy, Debug)]
pub struct Moving {
    from: f32,
    speed: f32,
    to: f32,
    feel: Feel,
    /// None at rest.
    since: Option<Instant>,
}

impl Moving {
    pub const fn at(value: f32) -> Self {
        Self {
            from: value,
            speed: 0.,
            to: value,
            feel: HOVER,
            since: None,
        }
    }

    /// Sends it there. It arrives at once when the system asks for less motion.
    pub fn go(&mut self, to: f32, feel: Feel, cx: &App) {
        if self.to == to {
            return;
        }
        if cx.reduce_motion() {
            return self.jump(to);
        }
        let now = cx.background_executor().now();
        let (from, speed) = self.state(now);
        *self = Self {
            from,
            speed,
            to,
            feel,
            since: Some(now),
        };
    }

    pub fn jump(&mut self, to: f32) {
        *self = Self::at(to);
    }

    /// Sets it that much further off, as fast as it was, and on its way back.
    pub fn push(&mut self, by: f32, feel: Feel, cx: &App) {
        if by == 0. || cx.reduce_motion() {
            return;
        }
        let now = cx.background_executor().now();
        let (from, speed) = self.state(now);
        *self = Self {
            from: from + by,
            speed,
            to: self.to,
            feel,
            since: Some(now),
        };
    }

    /// Where it is, or is going.
    pub fn goal(&self) -> f32 {
        self.to
    }

    pub fn is_moving(&self) -> bool {
        self.since.is_some()
    }

    /// Where it is, when no frame is being drawn.
    pub fn here(&self, cx: &App) -> f32 {
        self.state(cx.background_executor().now()).0
    }

    /// Where it is, for the frame being drawn. Asks for another frame only
    /// while there is some way to go.
    pub fn now(&mut self, window: &Window, cx: &App) -> f32 {
        if self.since.is_none() {
            return self.to;
        }
        let (value, speed) = self.state(cx.background_executor().now());
        if (value - self.to).abs() < NEAR && speed.abs() < SLOW {
            self.jump(self.to);
            return self.to;
        }
        window.request_animation_frame();
        value
    }

    /// Where a spring let go at `from` with `speed` is by now, and how fast.
    /// Worked out from the clock, so it is the same at any number of frames.
    fn state(&self, now: Instant) -> (f32, f32) {
        let Some(since) = self.since else {
            return (self.to, 0.);
        };
        let t = now.saturating_duration_since(since).as_secs_f32();
        let Feel { rate, damping } = self.feel;
        let away = self.from - self.to;
        let fades = (-damping * rate * t).exp();
        if damping >= 1. {
            let slope = self.speed + rate * away;
            let value = away + slope * t;
            return (self.to + value * fades, (slope - rate * value) * fades);
        }
        let swing = rate * (1. - damping * damping).sqrt();
        let other = (self.speed + damping * rate * away) / swing;
        let (sin, cos) = (swing * t).sin_cos();
        let value = away * cos + other * sin;
        let slope = (other * cos - away * sin) * swing;
        (
            self.to + value * fades,
            (slope - damping * rate * value) * fades,
        )
    }
}

pub fn between(from: f32, to: f32, part: f32) -> f32 {
    from + (to - from) * part
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// Its place that many milliseconds after it was let go.
    fn after(moving: &Moving, ms: u64) -> f32 {
        let start = moving.since.unwrap();
        moving.state(start + Duration::from_millis(ms)).0
    }

    fn sent(feel: Feel) -> Moving {
        Moving {
            from: 0.,
            speed: 0.,
            to: 1.,
            feel,
            since: Some(Instant::now()),
        }
    }

    #[test]
    fn a_glide_takes_its_time_and_never_goes_past() {
        for (feel, ms) in [(HOVER, 100), (SWITCH, 120), (LIST, 200), (FOCUS, 250)] {
            let moving = sent(feel);
            assert!((after(&moving, ms) - 0.99).abs() < 0.002);
            assert!((0..1000).all(|ms| after(&moving, ms) <= 1.));
        }
    }

    #[test]
    fn the_ribbon_goes_past_by_a_little_and_comes_back() {
        let moving = sent(DROP);
        let (lowest, down) = (0..1000)
            .map(|ms| (ms, after(&moving, ms)))
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap();
        assert!((210..=230).contains(&lowest), "{lowest}");
        assert!((1.03..1.05).contains(&down), "{down}");
        assert!((after(&moving, 450) - 1.).abs() < 0.002);
    }

    #[test]
    fn turning_round_starts_from_the_same_place_and_speed() {
        for feel in [DROP, LIST] {
            let moving = sent(feel);
            let then = moving.since.unwrap() + Duration::from_millis(70);
            let (from, speed) = moving.state(then);
            let back = Moving {
                from,
                speed,
                to: 0.,
                feel: DRAW_BACK,
                since: Some(then),
            };
            let (value, its) = back.state(then);
            assert!((value - from).abs() < 1e-5 && (its - speed).abs() < 1e-3);
            assert!(after(&back, 600).abs() < 0.002);
        }
    }
}
