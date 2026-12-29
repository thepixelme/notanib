//! The few signs in the window, drawn as thin as the letters beside them.

use gpui::{Hsla, Styled, Svg, px, svg};

pub struct Icon {
    data: &'static str,
    width: f32,
    height: f32,
}

macro_rules! icon {
    ($name:ident, $width:literal x $height:literal, $stroke:literal, $shapes:literal) => {
        pub const $name: Icon = Icon {
            data: concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 "#,
                $width,
                " ",
                $height,
                r#"" fill="none" stroke="black" stroke-linecap="round" stroke-linejoin="round" stroke-width=""#,
                $stroke,
                r#"">"#,
                $shapes,
                "</svg>"
            ),
            width: $width as f32,
            height: $height as f32,
        };
    };
}

icon!(SIDEBAR, 16 x 14, "1.1", r#"<rect x="0.6" y="0.6" width="14.8" height="12.8" rx="0.8"/><path d="M6.3 0.6v12.8"/>"#);
icon!(SETTINGS, 16 x 16, "1.1", r#"<circle cx="8" cy="8" r="2.3"/><path d="M6.74 2.54L6.91 0.68L9.09 0.68L9.26 2.54L10.97 3.25L12.40 2.05L13.95 3.60L12.75 5.03L13.46 6.74L15.32 6.91L15.32 9.09L13.46 9.26L12.75 10.97L13.95 12.40L12.40 13.95L10.97 12.75L9.26 13.46L9.09 15.32L6.91 15.32L6.74 13.46L5.03 12.75L3.60 13.95L2.05 12.40L3.25 10.97L2.54 9.26L0.68 9.09L0.68 6.91L2.54 6.74L3.25 5.03L2.05 3.60L3.60 2.05L5.03 3.25z"/>"#);
icon!(SEARCH, 16 x 16, "1.2", r#"<circle cx="6.5" cy="6.5" r="5.9"/><path d="M10.8 10.8L15.3 15.4"/>"#);
// Two arrows that meet, as systems have it for leaving the full screen.
icon!(LEAVE, 16 x 16, "1.2", r#"<path d="M0.9 0.9l5.6 5.6M6.5 2.2v4.3H2.2M15.1 15.1L9.5 9.5M9.5 13.8V9.5h4.3"/>"#);
icon!(PLUS, 14 x 14, "1.2", r#"<path d="M7 0.6v12.8M0.6 7h12.8"/>"#);
icon!(CROSS, 10 x 10, "1.1", r#"<path d="M0.6 0.6l8.8 8.8M9.4 0.6l-8.8 8.8"/>"#);
icon!(CHECK, 14 x 10, "1.2", r#"<path d="M0.7 5.4l4.3 3.9L13.3 0.7"/>"#);
icon!(DOWN, 9 x 6, "1", r#"<path d="M0.6 0.8L4.5 5.1L8.4 0.8"/>"#);
icon!(UP, 9 x 6, "1", r#"<path d="M0.6 5.1L4.5 0.8L8.4 5.1"/>"#);
icon!(RIGHT, 6 x 9, "1", r#"<path d="M0.8 0.6L5.1 4.5L0.8 8.4"/>"#);
icon!(FOLDER, 16 x 13, "1.1", r#"<path d="M0.9 12V1.2h5.3l1.6 1.6h7.3V12z"/>"#);
icon!(NOTE, 12 x 16, "1", r#"<path d="M0.8 0.8h6.8l3.6 3.6v10.8H0.8zM7.4 0.9v3.6h3.7M3.7 7.9h4.7M3.7 10.9h4.7"/>"#);

pub const RIBBON_WIDTH: f32 = 24.;
pub const RIBBON_HEIGHT: f32 = 72.;
/// A ribbon with a notch, hanging from the title bar.
pub const RIBBON: Icon = Icon {
    data: r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 72"><path d="M0 0h24v72L12 64L0 72z"/></svg>"#,
    width: RIBBON_WIDTH,
    height: RIBBON_HEIGHT,
};

pub fn icon(icon: &Icon, color: Hsla) -> Svg {
    svg()
        .data(icon.data.as_bytes())
        .flex_none()
        .w(px(icon.width))
        .h(px(icon.height))
        .text_color(color)
}
