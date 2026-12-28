//! Paper and ink. One accent, and grey made from the ink itself.

use gpui::{App, Global, Hsla, WindowAppearance, rgb, rgba};

#[derive(Clone, Copy)]
pub struct Theme {
    pub paper: Hsla,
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
            paper: rgb(0xfdfdfe).into(),
            sidebar: rgb(0xf4f5f8).into(),
            row: rgb(0xe4e7ef).into(),
            row_hover: rgb(0xeceef3).into(),
            ink: rgb(0x1b2230).into(),
            ink_soft: rgb(0x545d70).into(),
            ink_faint: rgb(0x767e90).into(),
            accent: rgb(0x2b4c9b).into(),
            selection: rgba(0x2b4c9b2e).into(),
            selection_idle: rgba(0x545d7024).into(),
            scrollbar: rgba(0x545d704d).into(),
            notice: rgb(0xeef1f9).into(),
        }
    }

    pub fn dark() -> Self {
        Self {
            paper: rgb(0x14171c).into(),
            sidebar: rgb(0x101216).into(),
            row: rgb(0x232833).into(),
            row_hover: rgb(0x1a1e26).into(),
            ink: rgb(0xd8dce3).into(),
            ink_soft: rgb(0xa0a7b5).into(),
            ink_faint: rgb(0x7f8797).into(),
            accent: rgb(0x8facf2).into(),
            selection: rgba(0x8facf242).into(),
            selection_idle: rgba(0xa0a7b52e).into(),
            scrollbar: rgba(0xa0a7b54d).into(),
            notice: rgb(0x1c212b).into(),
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
                (t.ink_faint, t.paper, 3.9),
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
