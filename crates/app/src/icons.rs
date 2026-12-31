//! The few signs in the window, drawn as thin as the letters beside them.

use gpui::{Hsla, Styled, Svg, px, svg};

pub struct Icon {
    data: &'static str,
    pub width: f32,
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
// The menus of a window without a menu bar, and the buttons Windows has at the
// end of one, with the square ends they have everywhere there.
icon!(MENU, 20 x 20, "1.3", r#"<path d="M3 5.500h14M3 10h14M3 14.500h14"/>"#);
icon!(MINIMIZE, 10 x 10, "1", r#"<path stroke-linecap="butt" d="M0 5.500h10"/>"#);
icon!(MAXIMIZE, 10 x 10, "1", r#"<rect x="0.5" y="0.5" width="9" height="9" rx="1"/>"#);
icon!(RESTORE, 10 x 10, "1", r#"<rect x="0.5" y="2.5" width="7" height="7" rx="1"/><path stroke-linecap="butt" stroke-linejoin="miter" d="M2.500 2.500V1.500a1 1 0 0 1 1-1h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1h-1"/>"#);
icon!(CLOSE, 10 x 10, "1", r#"<path stroke-linecap="butt" d="M0.500 0.500l9 9M9.500 0.500l-9 9"/>"#);
icon!(SETTINGS, 16 x 16, "1.1", r#"<circle cx="8" cy="8" r="2.3"/><path d="M6.74 2.54L6.91 0.68L9.09 0.68L9.26 2.54L10.97 3.25L12.40 2.05L13.95 3.60L12.75 5.03L13.46 6.74L15.32 6.91L15.32 9.09L13.46 9.26L12.75 10.97L13.95 12.40L12.40 13.95L10.97 12.75L9.26 13.46L9.09 15.32L6.91 15.32L6.74 13.46L5.03 12.75L3.60 13.95L2.05 12.40L3.25 10.97L2.54 9.26L0.68 9.09L0.68 6.91L2.54 6.74L3.25 5.03L2.05 3.60L3.60 2.05L5.03 3.25z"/>"#);
icon!(SEARCH, 16 x 16, "1.2", r#"<circle cx="6.5" cy="6.5" r="5.9"/><path d="M10.8 10.8L15.3 15.4"/>"#);
// Two arrows that meet, as systems have it for leaving the full screen.
icon!(LEAVE, 16 x 16, "1.2", r#"<path d="M0.9 0.9l5.6 5.6M6.5 2.2v4.3H2.2M15.1 15.1L9.5 9.5M9.5 13.8V9.5h4.3"/>"#);
icon!(BOOK, 18 x 16, "1.15", r#"<path d="M9 2.700v12M9 2.700C7 1.500 4 1.500 1.500 2.200v12c2.500-.7 5.500-.7 7.500.500 2-1.200 5-1.200 7.500-.500v-12C14 1.500 11 1.500 9 2.700z"/>"#);
icon!(OUTLINE, 18 x 14, "1.2", r#"<path d="M4.500 1.600h12.700M8 7h9.200M8 12.400h9.200M1.200 1.600h.01M4.500 7h.01M4.500 12.400h.01"/>"#);
icon!(PLUS, 14 x 14, "1.2", r#"<path d="M7 0.6v12.8M0.6 7h12.8"/>"#);
icon!(CROSS, 10 x 10, "1.1", r#"<path d="M0.6 0.6l8.8 8.8M9.4 0.6l-8.8 8.8"/>"#);
icon!(CHECK, 14 x 10, "1.2", r#"<path d="M0.7 5.4l4.3 3.9L13.3 0.7"/>"#);
icon!(PAST, 19 x 19, "1.35", r#"<path d="M3 7a7 7 0 1 1-.5 3.500M2.800 3.200v3.900h3.900M9.500 5.700v4.100l2.900 1.700"/>"#);
icon!(MORE, 14 x 4, "2.6", r#"<path d="M1.500 2h.01M7 2h.01M12.500 2h.01"/>"#);
icon!(DOWN, 9 x 6, "1", r#"<path d="M0.6 0.8L4.5 5.1L8.4 0.8"/>"#);
icon!(UP, 9 x 6, "1", r#"<path d="M0.6 5.1L4.5 0.8L8.4 5.1"/>"#);
icon!(RIGHT, 6 x 9, "1", r#"<path d="M0.8 0.6L5.1 4.5L0.8 8.4"/>"#);
icon!(LEFT, 6 x 9, "1", r#"<path d="M5.2 0.6L0.9 4.5L5.2 8.4"/>"#);
// What a row is dragged by, and over and under it its way up and down.
icon!(GRIP, 9 x 15, "2", r#"<path d="M2 2h.01M7 2h.01M2 7.500h.01M7 7.500h.01M2 13h.01M7 13h.01"/>"#);
icon!(MOVE_UP, 9 x 6, "1.1", r#"<path d="M1 4.800L4.500 1.200L8 4.800"/>"#);
icon!(MOVE_DOWN, 9 x 6, "1.1", r#"<path d="M1 1.200L4.500 4.800L8 1.200"/>"#);
// Out of a small window into the whole of notanib.
icon!(GROW, 14 x 14, "1.2", r#"<path d="M8.500 0.900h4.600v4.600M13.100 0.900L8.200 5.800M5.500 13.100H0.900V8.500M0.900 13.100l4.900-4.900"/>"#);
icon!(FOLDER, 16 x 13, "1.1", r#"<path d="M0.9 12V1.2h5.3l1.6 1.6h7.3V12z"/>"#);
icon!(NOTE, 12 x 16, "1", r#"<path d="M0.8 0.8h6.8l3.6 3.6v10.8H0.8zM7.4 0.9v3.6h3.7M3.7 7.9h4.7M3.7 10.9h4.7"/>"#);

// What the settings are about, and what there is to choose in them.
icon!(SLIDERS, 19 x 19, "1.35", r#"<path d="M2.500 5.700h7.700M14 5.700h2.500M2.500 13.300h2.500M8.800 13.300h7.700"/><circle cx="12.100" cy="5.700" r="1.900"/><circle cx="6.900" cy="13.300" r="1.900"/>"#);
icon!(DROP, 19 x 19, "1.35", r#"<path d="M9.5 2.4c3.2 3.8 4.9 6.3 4.9 8.8a4.9 4.9 0 0 1-9.8 0c0-2.5 1.7-5 4.9-8.800z"/>"#);
icon!(PENCIL, 19 x 19, "1.35", r#"<path d="M3.3 15.700l1-3.800L12.9 3.200l2.9 2.900L7.1 14.700zM10.9 5.200l2.9 2.9"/>"#);
icon!(KEYS, 19 x 19, "1.35", r#"<path d="M3.400 4.700h12.200a1.500 1.500 0 0 1 1.500 1.500v6.600a1.500 1.500 0 0 1-1.500 1.500H3.400a1.500 1.500 0 0 1-1.500-1.500V6.200a1.500 1.500 0 0 1 1.500-1.500zM4.700 7.900h.500M7.700 7.900h.500M10.800 7.900h.500M13.800 7.900h.500M4.700 11.100h.500M7.300 11.100h4.400M13.800 11.100h.500"/>"#);
icon!(SHEETS, 19 x 19, "1.35", r#"<path d="M6.200 2.200h9.800v11.800h-9.800zM13 14v2.800h-9.800v-11.800h3"/>"#);
// What comes in with a paste: bare lines, or letters as they were set.
icon!(ARROW, 16 x 10, "1.1", r#"<path d="M0.7 5h14.400M11 0.900L15.1 5L11 9.1"/>"#);

/// How round a tab is, and the curve at its foot that joins it to the sheet.
pub const FOOT: f32 = 9.;
macro_rules! foot {
    ($name:ident, $width:literal x $height:literal, $path:literal) => {
        pub const $name: Icon = Icon {
            data: concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 "#,
                $width,
                " ",
                $height,
                r#""><path d=""#,
                $path,
                r#""/></svg>"#
            ),
            width: $width as f32,
            height: $height as f32,
        };
    };
}
// Each goes a point under its tab, so that no line shows between them.
foot!(FOOT_BEFORE, 10 x 9, "M9 0H10V9H0A9 9 0 0 0 9 0z");
foot!(FOOT_AFTER, 10 x 9, "M1 0H0V9H10A9 9 0 0 1 1 0z");
foot!(FOOT_ABOVE, 9 x 10, "M9 0V10H0V9A9 9 0 0 0 9 0z");
foot!(FOOT_BELOW, 9 x 10, "M9 10V0H0V1A9 9 0 0 1 9 10z");

pub const RIBBON_WIDTH: f32 = 24.;
pub const RIBBON_HEIGHT: f32 = 72.;
/// A ribbon with a notch, hanging from the title bar.
pub const RIBBON: Icon = Icon {
    data: r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 72"><path d="M0 0h24v72L12 64L0 72z"/></svg>"#,
    width: RIBBON_WIDTH,
    height: RIBBON_HEIGHT,
};

/// The nib, for the menu bar. Its slit is over two pixels wide there, or it
/// would be lost.
#[cfg_attr(
    not(any(target_os = "macos", windows)),
    expect(dead_code, reason = "Linux has no place for it yet")
)]
pub const MENU_BAR: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="18" height="18" viewBox="0 0 18 18"><path fill-rule="evenodd" d="M9 .3C9.600 4.200 14.700 6.500 14.700 10.900c0 2.700-1.500 3.900-1.900 6.800H5.200C4.800 14.800 3.300 13.600 3.300 10.900 3.300 6.500 8.400 4.200 9 .3zM8.350 4.800v4.700a1.900 1.900 0 1 0 1.300 0V4.800z"/></svg>"#;

pub fn icon(icon: &Icon, color: Hsla) -> Svg {
    svg()
        .data(icon.data.as_bytes())
        .flex_none()
        .w(px(icon.width))
        .h(px(icon.height))
        .text_color(color)
}
