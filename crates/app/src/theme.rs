//! Paper and ink. One accent, and grey made from the ink itself.

use gpui::{App, Global, Hsla, WindowAppearance, rgb, rgba};

#[derive(Clone, Copy)]
pub struct Theme {
    pub paper: Hsla,
    /// The list, and blocks of code.
    pub sidebar: Hsla,
    /// The note that is open, and a row under the pointer.
    pub row: Hsla,
    pub row_hover: Hsla,
    pub ink: Hsla,
    /// Text that supports: other notes, banners, code.
    pub ink_soft: Hsla,
    /// Markdown marks and hints.
    pub ink_faint: Hsla,
    pub accent: Hsla,
    pub selection: Hsla,
    /// A selection in a window that isn't in front.
    pub selection_idle: Hsla,
    pub scrollbar: Hsla,
    pub notice: Hsla,
}

impl Global for Theme {}

impl Theme {
    pub fn for_appearance(appearance: WindowAppearance) -> Self {
        match appearance {
            WindowAppearance::Dark | WindowAppearance::VibrantDark => Self::dark(),
            WindowAppearance::Light | WindowAppearance::VibrantLight => Self::light(),
        }
    }

    pub fn light() -> Self {
        Self {
            paper: rgb(0xfbfaf7).into(),
            sidebar: rgb(0xf3f2ee).into(),
            row: rgb(0xe5e5e3).into(),
            row_hover: rgb(0xecebe7).into(),
            ink: rgb(0x1a2233).into(),
            ink_soft: rgb(0x4f586a).into(),
            ink_faint: rgb(0x646c7b).into(),
            accent: rgb(0x27457f).into(),
            selection: rgba(0x27457f2e).into(),
            selection_idle: rgba(0x4f586a24).into(),
            scrollbar: rgba(0x4f586a4d).into(),
            notice: rgb(0xeeefee).into(),
        }
    }

    pub fn dark() -> Self {
        Self {
            paper: rgb(0x15181d).into(),
            sidebar: rgb(0x111317).into(),
            row: rgb(0x242932).into(),
            row_hover: rgb(0x1b1f26).into(),
            ink: rgb(0xd5d8dd).into(),
            ink_soft: rgb(0xa3aab6).into(),
            ink_faint: rgb(0x8a92a0).into(),
            accent: rgb(0x94aee0).into(),
            selection: rgba(0x94aee042).into(),
            selection_idle: rgba(0xa3aab62e).into(),
            scrollbar: rgba(0xa3aab64d).into(),
            notice: rgb(0x1d222a).into(),
        }
    }

    pub fn get(cx: &App) -> Self {
        *cx.global::<Self>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::Rgba;

    fn luminance(color: Hsla) -> f32 {
        let c = Rgba::from(color);
        let channel = |v: f32| {
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(c.r) + 0.7152 * channel(c.g) + 0.0722 * channel(c.b)
    }

    fn contrast(a: Hsla, b: Hsla) -> f32 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn text_is_readable_on_every_ground_it_sits_on() {
        for t in [Theme::light(), Theme::dark()] {
            for (text, ground, least) in [
                (t.ink, t.paper, 7.0),
                (t.ink_soft, t.paper, 4.5),
                (t.ink_faint, t.paper, 4.5),
                (t.ink_faint, t.sidebar, 4.5),
                (t.ink, t.sidebar, 7.0),
                (t.accent, t.paper, 4.5),
                (t.accent, t.notice, 4.5),
                (t.ink, t.row, 7.0),
                (t.ink_soft, t.sidebar, 4.5),
                (t.ink_soft, t.row, 4.5),
                (t.ink_soft, t.notice, 4.5),
            ] {
                let ratio = contrast(text, ground);
                assert!(ratio >= least, "{ratio} is under {least}");
            }
        }
    }
}
