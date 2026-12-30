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
icon!(BOOK, 18 x 16, "1.15", r#"<path d="M9 2.700v12M9 2.700C7 1.500 4 1.500 1.500 2.200v12c2.500-.7 5.500-.7 7.500.500 2-1.200 5-1.200 7.500-.500v-12C14 1.500 11 1.500 9 2.700z"/>"#);
icon!(PLUS, 14 x 14, "1.2", r#"<path d="M7 0.6v12.8M0.6 7h12.8"/>"#);
icon!(CROSS, 10 x 10, "1.1", r#"<path d="M0.6 0.6l8.8 8.8M9.4 0.6l-8.8 8.8"/>"#);
icon!(CHECK, 14 x 10, "1.2", r#"<path d="M0.7 5.4l4.3 3.9L13.3 0.7"/>"#);
icon!(DOWN, 9 x 6, "1", r#"<path d="M0.6 0.8L4.5 5.1L8.4 0.8"/>"#);
icon!(UP, 9 x 6, "1", r#"<path d="M0.6 5.1L4.5 0.8L8.4 5.1"/>"#);
icon!(RIGHT, 6 x 9, "1", r#"<path d="M0.8 0.6L5.1 4.5L0.8 8.4"/>"#);
icon!(FOLDER, 16 x 13, "1.1", r#"<path d="M0.9 12V1.2h5.3l1.6 1.6h7.3V12z"/>"#);
icon!(NOTE, 12 x 16, "1", r#"<path d="M0.8 0.8h6.8l3.6 3.6v10.8H0.8zM7.4 0.9v3.6h3.7M3.7 7.9h4.7M3.7 10.9h4.7"/>"#);

// What the settings are about, and what there is to choose in them.
icon!(SLIDERS, 19 x 19, "1.35", r#"<path d="M2.500 5.700h7.700M14 5.700h2.500M2.500 13.300h2.500M8.800 13.300h7.700"/><circle cx="12.100" cy="5.700" r="1.900"/><circle cx="6.900" cy="13.300" r="1.900"/>"#);
icon!(DROP, 19 x 19, "1.35", r#"<path d="M9.5 2.4c3.2 3.8 4.9 6.3 4.9 8.8a4.9 4.9 0 0 1-9.8 0c0-2.5 1.7-5 4.9-8.800z"/>"#);
icon!(PENCIL, 19 x 19, "1.35", r#"<path d="M3.3 15.700l1-3.800L12.9 3.200l2.9 2.900L7.1 14.700zM10.9 5.200l2.9 2.9"/>"#);
icon!(KEYS, 19 x 19, "1.35", r#"<path d="M3.400 4.700h12.200a1.500 1.500 0 0 1 1.500 1.500v6.600a1.500 1.500 0 0 1-1.500 1.500H3.400a1.500 1.500 0 0 1-1.500-1.500V6.200a1.500 1.500 0 0 1 1.500-1.500zM4.700 7.900h.500M7.700 7.900h.500M10.800 7.900h.500M13.800 7.900h.500M4.700 11.100h.500M7.300 11.100h4.400M13.800 11.100h.500"/>"#);
icon!(HALF, 18 x 18, "1.25", r#"<circle cx="9" cy="9" r="6.3"/><path d="M9 2.700v12.600a6.3 6.3 0 0 0 0-12.600z" fill="black"/>"#);
icon!(SUN, 18 x 18, "1.25", r#"<circle cx="9" cy="9" r="3.2"/><path d="M9 1.600v1.800M9 14.600v1.800M1.6 9h1.800M14.6 9h1.800M3.8 3.800l1.25 1.250M12.95 12.950l1.25 1.250M3.8 14.200l1.25-1.250M12.95 5.050l1.25-1.25"/>"#);
icon!(MOON, 18 x 18, "1.25", r#"<path d="M15.1 11.100A6.5 6.5 0 0 1 6.9 2.900a6.5 6.5 0 1 0 8.2 8.200z"/>"#);
icon!(TABS_TOP, 18 x 18, "1.25", r#"<path d="M2 15.2V7.2H3V4.4a1 1 0 0 1 1-1h4a1 1 0 0 1 1 1V7.2H16V15.2zM11.6 4.700h3"/>"#);
icon!(TABS_SIDE, 18 x 18, "1.25", r#"<path d="M6.6 2.600H15.400V15.400H6.600V14H3.800a1 1 0 0 1-1-1V9.200a1 1 0 0 1 1-1H6.600zM4.1 3.200v2.6"/>"#);
// What comes in with a paste: bare lines, or letters as they were set.
icon!(PLAIN, 18 x 18, "1.25", r#"<path d="M3 4.500h12M3 9h12M3 13.500h7.5"/>"#);
icon!(STYLED, 18 x 18, "1.25", r#"<path d="M4.5 12.3L9 2.9L13.5 12.3M6.1 9.1h5.8M3.6 15.5h10.8"/>"#);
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

/// The ribbon and the nib, for the menu bar.
pub const MENU_BAR: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="18" height="18" viewBox="0 0 18 18"><path fill-rule="evenodd" d="M2.750 .5h12.500v17L9 14.900l-6.250 2.600zM9 2.700C9.300 5.400 12.300 6.800 12.300 9.700c0 1.600-.9 2.400-1.150 3.300h-4.300C6.600 12.100 5.700 11.300 5.700 9.700 5.700 6.800 8.700 5.400 9 2.700z"/><path d="M8.550 4.500h.9v4.100a1.250 1.250 0 1 1-.9 0z"/></svg>"#;

pub fn icon(icon: &Icon, color: Hsla) -> Svg {
    svg()
        .data(icon.data.as_bytes())
        .flex_none()
        .w(px(icon.width))
        .h(px(icon.height))
        .text_color(color)
}
