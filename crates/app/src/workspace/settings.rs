//! The settings screen: the themes by their colours, and how the writing is
//! set, over a page that shows it. Every choice is in use at once and written
//! to the settings file, which nobody has to see.

use super::title_bar::press;
use super::*;
use crate::config::Pasting;
use crate::ease::{Mark, comes, goes, marks, solid, underline};
use crate::icons::{self, icon};
use crate::themes::{DEFAULT, Entry};
use gpui::{
    Anchor, BoxShadow, KeyDownEvent, MouseButton, MouseDownEvent, ScrollHandle, anchored, deferred,
    hsla, point,
};
use std::rc::Rc;

/// The widest the screen's own columns get.
const WIDTH: f32 = 920.;
const GAP: f32 = 40.;
const CARD: f32 = 168.;
const CARD_HEIGHT: f32 = 104.;
const FONT_ROW: f32 = 34.;
/// How many fonts the menu shows without scrolling.
const FONT_ROWS: usize = 9;

/// Ours, and typefaces for long reading that come with a Mac and have every
/// Vietnamese letter. The rest of what is installed comes after them.
const FONTS: [&str; 8] = [
    crate::fonts::WRITING,
    "Georgia",
    "Baskerville",
    "Cochin",
    "Times New Roman",
    "Avenir Next",
    "Helvetica Neue",
    "American Typewriter",
];

const SPACINGS: [(&str, f32); 3] = [("Close", 1.4), ("Normal", 1.57), ("Open", 1.8)];
const APPEARANCES: [(&str, Appearance); 3] = [
    ("System", Appearance::System),
    ("Light", Appearance::Light),
    ("Dark", Appearance::Dark),
];
const LENGTHS: [(&str, f32); 3] = [("Short", 60.), ("Medium", 75.), ("Long", 93.)];

/// The settings are parted by what they are about. A new kind of setting gets a
/// line in `KINDS`, and its place in `Workspace::settings_of`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Kind {
    Appearance,
    Editing,
}

const KINDS: [(&str, Kind); 2] = [("Appearance", Kind::Appearance), ("Editing", Kind::Editing)];

/// Each way to paste, and what it does.
const PASTINGS: [(Pasting, &str); 2] = [
    (
        Pasting::Plain,
        "Only the words come in, without their formatting.",
    ),
    (
        Pasting::MatchStyle,
        "Headings, bold, lists and links come in too, in your note\u{2019}s own fonts and colors.",
    ),
];

pub(super) struct Screen {
    kind: Kind,
    /// Each kind as it comes and goes.
    kinds: [There<()>; KINDS.len()],
    scroll: ScrollHandle,
    fonts: Option<FontMenu>,
    font_menus: There<FontMenu>,
    fonts_focus: FocusHandle,
    /// What the button for the original settings says, while there is one.
    turns: There<&'static str>,
    /// What there was before going back to the original settings.
    before: Option<Before>,
    /// Where the mouse was pressed to shut the menu.
    fonts_shut: Option<gpui::Point<gpui::Pixels>>,
}

struct Before {
    settings: Settings,
    zoom: i32,
    theme: Option<String>,
    appearance: Appearance,
}

#[derive(Clone)]
struct FontMenu {
    names: Rc<[SharedString]>,
    /// How many of them are ours.
    ours: usize,
    at: Option<usize>,
    list: UniformListScrollHandle,
}

/// What of the setting can't be on the way from one to another.
#[derive(Clone)]
struct Sample {
    font: gpui::Font,
    length: f32,
    width: gpui::Pixels,
}

impl PartialEq for Sample {
    fn eq(&self, other: &Self) -> bool {
        // The width goes with the size as well, which glides.
        self.font == other.font && self.length == other.length
    }
}

impl Workspace {
    pub(super) fn open_settings(
        &mut self,
        _: &OpenSettings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.screen.is_some() {
            return;
        }
        self.finish_renaming(window, cx);
        self.finder = None;
        self.tools = None;
        self.screen = Some(Screen {
            kind: Kind::Appearance,
            kinds: [There::from_the_start(()), There::default()],
            scroll: ScrollHandle::new(),
            fonts: None,
            font_menus: There::default(),
            turns: There::default(),
            fonts_focus: cx.focus_handle(),
            before: None,
            fonts_shut: None,
        });
        self.focus_note(window, cx);
        cx.notify();
    }

    pub(super) fn close_settings(
        &mut self,
        _: &CloseSettings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(mut screen) = self.screen.take() {
            screen.fonts = None;
            self.screen_left = Some(screen);
        }
        self.focus_note(window, cx);
        cx.notify();
    }

    // Changing them.

    pub(super) fn change_settings(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Settings),
    ) {
        // Someone may have changed the file since the window came to the front.
        let mut settings = Settings::load(&self.paths).unwrap_or_else(|_| self.settings.clone());
        change(&mut settings);
        if let Some(screen) = &mut self.screen {
            screen.before = None;
        }
        self.keep_settings(settings, window, cx);
    }

    fn keep_settings(&mut self, settings: Settings, window: &mut Window, cx: &mut Context<Self>) {
        self.over(About::Settings);
        if let Err(error) = settings.save(&self.paths) {
            let text = format!(
                "Your settings are in use now, but couldn't be kept for next time: {}.",
                store::why(&error)
            );
            self.message = Some((About::Settings, text.into()));
        }
        self.settings = settings;
        self.set_type(window, cx);
    }

    /// The size of the writing now. ⌘+ and ⌘- are in it.
    fn size_now(&self) -> f32 {
        (self.settings.font_size + self.state.zoom as f32).clamp(8., 72.)
    }

    pub(super) fn change_size(&mut self, by: f32, window: &mut Window, cx: &mut Context<Self>) {
        let size = (self.size_now() + by).round().clamp(8., 72.);
        self.state.zoom = 0;
        self.remember();
        self.change_settings(window, cx, |settings| settings.font_size = size);
    }

    fn is_original(&self) -> bool {
        self.settings == Settings::default()
            && self.state.zoom == 0
            && self.themes.chosen_id() == DEFAULT
            && self.state.appearance == Appearance::System
    }

    /// Everything as it came, or, straight after that, as it was before.
    pub(super) fn turn_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(screen) = &mut self.screen else {
            return;
        };
        let (to, before) = match screen.before.take() {
            Some(before) => (before, None),
            None => (
                Before {
                    settings: Settings::default(),
                    zoom: 0,
                    theme: None,
                    appearance: Appearance::System,
                },
                Some(Before {
                    settings: self.settings.clone(),
                    zoom: self.state.zoom,
                    theme: self.state.theme.clone(),
                    appearance: self.state.appearance,
                }),
            ),
        };
        self.state.zoom = to.zoom;
        self.keep_settings(to.settings, window, cx);
        let theme = to.theme.unwrap_or_else(|| DEFAULT.to_owned());
        if theme != self.themes.chosen_id() {
            self.use_theme(&theme, window, cx);
        }
        self.use_appearance(to.appearance, window, cx);
        self.remember();
        if let Some(screen) = &mut self.screen {
            screen.before = before;
        }
        cx.notify();
    }

    // The menu of fonts.

    pub(super) fn show_fonts(
        &mut self,
        installed: Vec<String>,
        by_key: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let now = SharedString::from(self.settings.font_family.clone());
        let (names, ours) = fonts(installed, &now);
        let at = names.iter().position(|name| *name == now);
        let list = UniformListScrollHandle::new();
        list.scroll_to_item(at.unwrap_or(0), ScrollStrategy::Center);
        let Some(screen) = &mut self.screen else {
            return;
        };
        screen.fonts = Some(FontMenu {
            names: names.into(),
            ours,
            at: at.filter(|_| by_key),
            list,
        });
        window.focus(&screen.fonts_focus.clone(), cx);
        cx.notify();
    }

    fn close_fonts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(screen) = &mut self.screen
            && screen.fonts.take().is_some()
        {
            self.focus_note(window, cx);
            cx.notify();
        }
    }

    fn fonts_open(&mut self) -> Option<&mut FontMenu> {
        self.screen.as_mut()?.fonts.as_mut()
    }

    fn step_fonts(&mut self, by: isize, cx: &mut Context<Self>) {
        let now = self.settings.font_family.clone();
        let Some(menu) = self.fonts_open() else {
            return;
        };
        let last = menu.names.len().saturating_sub(1);
        let from = menu
            .at
            .or_else(|| menu.names.iter().position(|name| *name == now));
        let at = from.map_or(0, |at| at.saturating_add_signed(by).min(last));
        menu.at = Some(at);
        menu.list.scroll_to_item(at, ScrollStrategy::Nearest);
        cx.notify();
    }

    /// A letter goes to the next font that starts with it.
    fn type_in_fonts(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let keys = &event.keystroke;
        let typed = keys.key_char.as_deref().unwrap_or("").to_lowercase();
        if keys.modifiers.platform || keys.modifiers.control || typed.trim().is_empty() {
            return;
        }
        let Some(menu) = self.fonts_open() else {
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

    fn choose_font(&mut self, at: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = self
            .fonts_open()
            .and_then(|menu| menu.names.get(at.or(menu.at)?).cloned());
        self.close_fonts(window, cx);
        if let Some(name) = chosen {
            self.change_settings(window, cx, |settings| settings.font_family = name.into());
        }
    }

    // Drawing.

    /// The screen, or what is left of it on its way out.
    fn shown_screen(&mut self) -> Option<&mut Screen> {
        self.screen.as_mut().or(self.screen_left.as_mut())
    }

    pub(super) fn settings_keys(
        el: gpui::Stateful<gpui::Div>,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        el.on_action(cx.listener(Self::open_settings))
            .on_action(cx.listener(Self::close_settings))
            .on_action(cx.listener(|this, chosen: &UseTheme, window, cx| {
                this.pick_theme(&chosen.id, window, cx);
            }))
            .on_action(cx.listener(Self::install_theme))
            .on_action(cx.listener(Self::show_themes))
            .on_action(cx.listener(|_, _: &FocusNext, window, cx| window.focus_next(cx)))
            .on_action(cx.listener(|_, _: &FocusPrevious, window, cx| window.focus_prev(cx)))
            .on_action(cx.listener(|this, _: &ZoomIn, window, cx| {
                this.zoom(this.state.zoom + 1, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ZoomOut, window, cx| {
                this.zoom(this.state.zoom - 1, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ZoomReset, window, cx| this.zoom(0, window, cx)))
            .on_action(cx.listener(|this, _: &NextFont, _, cx| this.step_fonts(1, cx)))
            .on_action(cx.listener(|this, _: &PreviousFont, _, cx| this.step_fonts(-1, cx)))
            .on_action(cx.listener(|this, _: &NextFonts, _, cx| {
                this.step_fonts(FONT_ROWS as isize, cx);
            }))
            .on_action(cx.listener(|this, _: &PreviousFonts, _, cx| {
                this.step_fonts(-(FONT_ROWS as isize), cx);
            }))
            .on_action(cx.listener(|this, _: &ChooseFont, window, cx| {
                this.choose_font(None, window, cx);
            }))
            .on_action(cx.listener(|this, _: &CloseFonts, window, cx| {
                this.close_fonts(window, cx);
            }))
    }

    /// Everything under the title bar. It takes the notice when it has one.
    pub(super) fn settings_page(
        &mut self,
        notice: &mut Option<AnyElement>,
        theme: Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let live = self.screen.is_some();
        if live {
            self.screen_left = None;
        } else if self.now.screen <= 0. {
            self.screen_left = None;
            return None;
        }
        let undo = "Undo";
        let turns = match &self.screen {
            Some(screen) if screen.before.is_some() => Some(undo),
            Some(_) if !self.is_original() => Some("Use the original settings"),
            _ => None,
        };
        let screen = self.shown_screen()?;
        let scroll = screen.scroll.clone();
        let turns = screen.turns.follow(turns, motion::MENU, window, cx);
        let fonts = screen.fonts.clone();
        let fonts = screen.font_menus.follow(fonts, motion::MENU, window, cx);
        let view = window.viewport_size().width;
        let width = (view - crate::editor::side_margin(view) * 2.).min(px(WIDTH));
        let kind = screen.kind;
        let mut shown = Vec::new();
        for ((_, one), there) in KINDS.into_iter().zip(&mut screen.kinds) {
            let now = (one == kind).then_some(());
            let seen = there.follow(now, motion::SWITCH, window, cx);
            shown.extend(seen.map(|(_, part, live)| (one, part, live)));
        }
        let mut fonts = fonts;
        let shown = shown.into_iter().map(|(one, part, live)| {
            let el = self.settings_of(one, width, fonts.take_if(|_| live), theme, window, cx);
            // They stand beside each other, as their names do.
            let away = if one == Kind::Appearance { -1. } else { 1. };
            let strength = if live { comes(part) } else { goes(1. - part) };
            let el = el
                .relative()
                .left(px(away * 10. * (1. - part)))
                .when(part < 1., |el| el.opacity(strength))
                .when(!live, |el| el.absolute().top_0().w_full());
            unless(live, el)
        });
        let shown = shown.collect::<Vec<_>>();
        // The screen's own words keep the face the app came with, so that a
        // font of only signs can't hide the way back.
        let own = gpui::Font {
            family: Settings::default().font_family.into(),
            ..Typography::get(cx).text
        };
        // Once the page is out of the way, it comes up into its place.
        let part = ((self.now.screen - 0.3) / 0.7).clamp(0., 1.);
        let el = div()
            .absolute()
            .top(px(12. * (1. - part)))
            .left_0()
            .flex()
            .flex_col()
            .size_full()
            .when(part < 1., |el| el.opacity(part))
            .children(notice.take_if(|_| live))
            .child(
                div()
                    .id("settings-page")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&scroll)
                    .font(own)
                    .text_size(px(16.))
                    .line_height(px(24.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .w(width)
                            .mx_auto()
                            .pt(px(30.))
                            .pb(px(48.))
                            .child(self.settings_head(turns, theme, cx))
                            .child(self.settings_kinds(kind, theme, cx))
                            .child(div().relative().children(shown)),
                    ),
            );
        Some(unless(live, el))
    }

    fn settings_head(
        &self,
        turns: Option<(&'static str, f32, bool)>,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .min_h(px(38.))
            .child(
                div()
                    .text_size(px(30.))
                    .line_height(px(38.))
                    .text_color(theme.heading)
                    .child("Settings"),
            )
            .children(turns.map(|(says, part, live)| {
                let says_so = swap("says", says, motion::MENU, |says| {
                    div()
                        .flex()
                        .justify_end()
                        .whitespace_nowrap()
                        .child(*says)
                        .into_any_element()
                });
                let el = quiet_button("original", says, theme)
                    .when(part < 1., |el| el.opacity(part))
                    .child(says_so)
                    .on_click(cx.listener(|this, _, window, cx| this.turn_back(window, cx)));
                unless(live, el)
            }))
    }

    /// What there are settings for.
    fn settings_kinds(
        &self,
        kind: Kind,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let kinds = self.words(
            "kinds",
            "Settings for",
            KINDS,
            kind,
            theme,
            cx,
            |this, kind, window, cx| this.show_kind(kind, window, cx),
        );
        div().flex().mt(px(12.)).ml(px(-10.)).child(kinds)
    }

    pub(super) fn show_kind(&mut self, kind: Kind, window: &mut Window, cx: &mut Context<Self>) {
        self.close_fonts(window, cx);
        if let Some(screen) = &mut self.screen {
            screen.kind = kind;
            screen.scroll.set_offset(gpui::Point::default());
            cx.notify();
        }
    }

    fn settings_of(
        &self,
        kind: Kind,
        width: gpui::Pixels,
        fonts: Option<(FontMenu, f32, bool)>,
        theme: Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let el = div().flex().flex_col();
        match kind {
            Kind::Appearance => el
                .child(self.theme_cards(theme, cx))
                .child(self.type_rows(width, fonts, theme, cx))
                .child(self.sample_page(width, theme, window, cx)),
            Kind::Editing => el.child(self.pasting_rows(theme, cx)),
        }
    }

    fn pasting_rows(&self, theme: Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let now = self.settings.paste;
        let rows = PASTINGS.into_iter().enumerate().map(|(ix, (way, says))| {
            let chosen = way == now;
            let tick = icon(&icons::CHECK, theme.accent);
            let tick = turned(
                "tick",
                chosen,
                motion::MARK,
                div().child(tick),
                |el, part| el.opacity(part),
            );
            let el = div()
                .id(("pasting", ix))
                .role(Role::RadioButton)
                .aria_label(format!("{}. {says}", way.name()))
                .aria_toggled(chosen.into())
                .tab_index(0)
                .relative()
                .flex()
                .items_center()
                .gap(px(16.))
                .mx(px(-12.))
                .px(px(10.))
                .py(px(10.))
                .rounded(px(6.))
                .cursor_pointer()
                .child(glow(theme.hover, 6., RING))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(way.name())
                        .child(div().text_size(px(15.)).text_color(theme.soft).child(says)),
                )
                .child(div().flex_none().child(tick))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.change_settings(window, cx, |settings| settings.paste = way);
                }));
            focus_ring(el, theme)
        });
        div()
            .flex()
            .flex_col()
            .mt(px(22.))
            .child(section("Pasting", theme))
            .child(
                div()
                    .id("pasting")
                    .role(Role::RadioGroup)
                    .aria_label("What Paste does")
                    .flex()
                    .flex_col()
                    .mt(px(4.))
                    .children(rows),
            )
            .child(
                div()
                    .mt(px(10.))
                    .text_size(px(15.))
                    .text_color(theme.soft)
                    .child("Right-click where you write for the other one."),
            )
    }

    fn theme_cards(&self, theme: Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        use gpui::WindowAppearance::{Dark, Light};
        let chosen = self.themes.chosen_id();
        let cards = self.themes.entries().iter().enumerate();
        let cards = cards.filter_map(|(ix, entry)| {
            let (light, dark) = (
                self.themes.look(entry, Light)?,
                self.themes.look(entry, Dark)?,
            );
            let colors = light.toward(dark, self.now.dark);
            let id = entry.id.clone();
            let card = card(ix, entry, colors, entry.id == chosen, theme);
            Some(card.on_click(cx.listener(move |this, _, window, cx| {
                this.pick_theme(&id, window, cx);
            })))
        });
        let cards = cards.collect::<Vec<_>>();
        div()
            .flex()
            .flex_col()
            .mt(px(22.))
            .child(section("Theme", theme).child(self.words(
                "appearance",
                "Light or dark",
                APPEARANCES,
                self.state.appearance,
                theme,
                cx,
                |this, value, window, cx| {
                    if let Some(screen) = &mut this.screen {
                        screen.before = None;
                    }
                    this.use_appearance(value, window, cx);
                },
            )))
            .child(
                div()
                    .id("themes")
                    .role(Role::RadioGroup)
                    .aria_label("Theme")
                    .flex()
                    .flex_wrap()
                    .gap_x(px((WIDTH - CARD * 5.) / 4.))
                    .gap_y(px(12.))
                    .mt(px(14.))
                    .children(cards),
            )
            .child(
                div().flex().mt(px(8.)).ml(px(-8.)).child(
                    quiet_button("add-theme", "Add a theme\u{2026}", theme)
                        .child("Add a theme\u{2026}")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.install_theme(&InstallTheme, window, cx);
                        })),
                ),
            )
    }

    fn pick_theme(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(screen) = &mut self.screen {
            screen.before = None;
        }
        self.use_theme(id, window, cx);
    }

    fn type_rows(
        &self,
        width: gpui::Pixels,
        fonts: Option<(FontMenu, f32, bool)>,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        // Two in a row where there is room.
        let half = (width - px(GAP)) / 2.;
        let row = if half >= px(330.) { half } else { width };
        let size = self.size_now();
        let step = |id, label, sign: &'static str, by: f32| {
            press(id, label, theme)
                .w(px(34.))
                .justify_center()
                .text_size(px(20.))
                .child(sign)
                .on_click(cx.listener(move |this, _, window, cx| this.change_size(by, window, cx)))
        };
        let size = div()
            .flex()
            .items_center()
            .mr(px(-8.))
            .child(step("smaller", "Smaller text", "\u{2212}", -1.))
            .child(
                div()
                    .id("size")
                    .role(Role::Status)
                    .aria_label(format!("Text size {size}"))
                    .w(px(38.))
                    .child(swap("number", size, motion::MENU, |size| {
                        div()
                            .text_center()
                            .child(SharedString::from(size.to_string()))
                            .into_any_element()
                    })),
            )
            .child(step("larger", "Larger text", "+", 1.));
        let spacing = self.words(
            "spacing",
            "Space between lines",
            SPACINGS,
            self.settings.line_height,
            theme,
            cx,
            |this, value, window, cx| {
                this.change_settings(window, cx, |settings| settings.line_height = value);
            },
        );
        let length = self.words(
            "length",
            "Line length",
            LENGTHS,
            self.settings.line_length,
            theme,
            cx,
            |this, value, window, cx| {
                this.change_settings(window, cx, |settings| settings.line_length = value);
            },
        );
        div()
            .flex()
            .flex_col()
            .mt(px(30.))
            .child(section("Writing", theme))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_x(px(GAP))
                    .mt(px(2.))
                    .child(setting("Font", row, theme).child(self.font_button(fonts, theme, cx)))
                    .child(setting("Text size", row, theme).child(size))
                    .child(setting("Space between lines", row, theme).child(spacing))
                    .child(setting("Line length", row, theme).child(length)),
            )
    }

    /// A few words to choose one from. The line under the chosen one slides to
    /// the next.
    #[expect(clippy::too_many_arguments)]
    fn words<T: Copy + PartialEq + 'static, const N: usize>(
        &self,
        id: &'static str,
        label: &'static str,
        choices: [(&'static str, T); N],
        now: T,
        theme: Theme,
        cx: &mut Context<Self>,
        set: fn(&mut Self, T, &mut Window, &mut Context<Self>),
    ) -> impl IntoElement + use<T, N> {
        let mark = Mark::default();
        let current = choices.iter().find(|(_, value)| *value == now);
        let current = current.map_or("", |(name, _)| *name);
        let choices = choices.into_iter().enumerate().map(|(ix, (name, value))| {
            let chosen = now == value;
            let word = div().relative().pt(px(2.)).pb(px(2.)).child(name);
            let word = word.when(chosen, |el| el.child(marks(&mark)));
            let word = turned("word", chosen, motion::MARK, word, move |el, part| {
                el.text_color(blend(theme.soft, theme.ink, part))
            });
            let el = div()
                .id((id, ix))
                .role(Role::RadioButton)
                .aria_label(name)
                .aria_toggled(chosen.into())
                .tab_index(0)
                .px(px(8.))
                .rounded(px(6.))
                .cursor_pointer()
                .child(glow(theme.hover, 6., RING))
                .child(word)
                .on_click(cx.listener(move |this, _, window, cx| set(this, value, window, cx)));
            focus_ring(el, theme)
        });
        div()
            .id(id)
            .role(Role::RadioGroup)
            .aria_label(label)
            .relative()
            .flex()
            .gap(px(4.))
            .mr(px(-10.))
            .children(choices)
            .child(underline(mark.clone(), current, theme.accent, motion::MARK))
    }

    fn font_button(
        &self,
        fonts: Option<(FontMenu, f32, bool)>,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let name = SharedString::from(self.settings.font_family.clone());
        let open = self
            .screen
            .as_ref()
            .is_some_and(|screen| screen.fonts.is_some());
        div()
            .relative()
            .min_w_0()
            .mr(px(-8.))
            .child(
                press("font", "Font", theme)
                    .aria_label(format!("Font: {name}"))
                    .aria_expanded(open)
                    .child(swap("name", name, motion::MENU, move |name| {
                        div()
                            .flex()
                            .items_center()
                            .justify_end()
                            .gap(px(10.))
                            .child(face(name, theme.ink).min_w_0().truncate())
                            .child(icon(&icons::DOWN, theme.ink))
                            .into_any_element()
                    }))
                    .on_click(cx.listener(|this, event: &ClickEvent, window, cx| {
                        let shut = this.screen.as_mut().and_then(|s| s.fonts_shut.take());
                        // The press that shut the menu doesn't open it again.
                        if shut.is_none() || shut != sidebar::pressed(event) {
                            let by_key = matches!(event, ClickEvent::Keyboard(_));
                            let installed = cx.text_system().all_font_names();
                            this.show_fonts(installed, by_key, window, cx);
                        }
                    })),
            )
            .children(fonts.map(|seen| self.font_menu(seen, theme, cx)))
    }

    fn font_menu(
        &self,
        (menu, part, live): (FontMenu, f32, bool),
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let focus = self
            .screen
            .as_ref()
            .map(|screen| screen.fonts_focus.clone());
        let count = menu.names.len();
        let shown = menu.clone();
        let rows = uniform_list(
            "fonts",
            count,
            cx.processor(move |this, range: Range<usize>, _, cx| {
                range
                    .filter_map(|ix| this.font_row(&shown, ix, theme, cx))
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&menu.list)
        .h(px(FONT_ROW * count.min(FONT_ROWS) as f32));
        let menu = div()
            .id("font-menu")
            .when_some(focus.filter(|_| live), |el, focus| {
                el.key_context("FontMenu").track_focus(&focus)
            })
            .role(Role::ListBox)
            .aria_label("Fonts")
            .aria_size_of_set(count)
            .occlude()
            .when(part < 1., |el| el.opacity(solid(part, live)))
            .w(px(270.))
            .p(px(5.))
            .bg(theme.paper)
            .border_1()
            .border_color(theme.edge.unwrap_or(theme.line))
            .rounded(px(8.))
            .shadow(vec![BoxShadow {
                color: hsla(0.07, 0.3, 0.1, 0.09),
                offset: point(px(0.), px(4.)),
                blur_radius: px(11.),
                spread_radius: px(0.),
                inset: false,
            }])
            .on_key_down(
                cx.listener(|this, event: &KeyDownEvent, _, cx| this.type_in_fonts(event, cx)),
            )
            .when(live, |el| {
                el.on_mouse_down_out(cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    this.close_fonts(window, cx);
                    if let Some(screen) = &mut this.screen {
                        screen.fonts_shut = Some(event.position);
                    }
                }))
            })
            .child(rows);
        // Moved up when the window ends too soon under it.
        let menu = anchored()
            .anchor(Anchor::TopRight)
            .snap_to_window_with_margin(px(8.))
            .child(menu);
        // It opens downwards, a little way.
        let top = px(34. - 6. * (1. - part));
        let place = div().absolute().right_0().top(top);
        place.child(deferred(unless(live, menu)))
    }

    fn font_row(
        &self,
        menu: &FontMenu,
        ix: usize,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let name = menu.names.get(ix)?.clone();
        let now = *name == *self.settings.font_family;
        // Only ours are drawn in themselves: among the rest are fonts of signs.
        let shown = if ix < menu.ours {
            face(&name, theme.ink)
        } else {
            div().text_color(theme.soft).child(name.clone())
        };
        Some(
            div()
                .id(("font", ix))
                .role(Role::ListBoxOption)
                .aria_label(name)
                .aria_selected(now)
                .aria_position_in_set(ix + 1)
                .aria_size_of_set(menu.names.len())
                .when(menu.at == Some(ix), |el| el.aria_active_descendant())
                .relative()
                .flex()
                .items_center()
                .w_full()
                .h(px(FONT_ROW))
                .px(px(10.))
                .rounded(px(6.))
                .cursor_pointer()
                .child(glow(theme.hover, 6., 0.).held(menu.at == Some(ix)))
                .when(ix == menu.ours && ix > 0, |el| {
                    el.child(
                        div()
                            .absolute()
                            .top_0()
                            .left(px(10.))
                            .right(px(10.))
                            .h(px(1.))
                            .bg(theme.line),
                    )
                })
                .child(
                    div()
                        .flex_none()
                        .w(px(24.))
                        .when(now, |el| el.child(icon(&icons::CHECK, theme.ink))),
                )
                .child(shown.flex_1().min_w_0().truncate())
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.choose_font(Some(ix), window, cx);
                }))
                .into_any_element(),
        )
    }

    /// A few lines set the way a note is.
    fn sample_page(
        &self,
        width: gpui::Pixels,
        theme: Theme,
        window: &Window,
        cx: &App,
    ) -> impl IntoElement + use<> {
        let typography = Typography::get(cx);
        let page = Typography {
            line_length: self.settings.line_length,
            ..typography.clone()
        };
        let page = Page::new(&page, window.viewport_size(), false, window);
        let sample = Sample {
            font: typography.text.clone(),
            length: self.settings.line_length,
            width: page.width.min(width),
        };
        let lines = swap("lines", sample, motion::SWITCH, move |sample| {
            div()
                .flex()
                .flex_col()
                .gap(typography.line_height * 0.6)
                .w(sample.width)
                .font(sample.font.clone())
                .text_size(typography.size)
                .line_height(typography.line_height)
                .child(
                    div()
                        .text_size(typography.size * 1.7)
                        .line_height(typography.line_height + typography.size * 0.5)
                        .text_color(theme.heading)
                        .child("This is how your notes look"),
                )
                .child(
                    "The rain had stopped by the time we came to the old house on the hill. \
                     Nobody had lived there for eleven years, and the garden had gone its own way.",
                )
                .child(
                    "We found the key beneath a terracotta pot. From the kitchen window we could \
                     see the sea.",
                )
                .into_any_element()
        });
        div()
            .id("sample")
            .role(Role::Group)
            .aria_label("How your notes look")
            .mt(px(30.))
            .child(lines)
    }
}

/// Ours that are installed, with the one in use, and then all the others.
fn fonts(installed: Vec<String>, now: &str) -> (Vec<SharedString>, usize) {
    let mut names: Vec<SharedString> = FONTS
        .into_iter()
        .filter(|name| *name == now || installed.iter().any(|other| other == name))
        .map(Into::into)
        .collect();
    let ours = names.len();
    let mut rest: Vec<_> = installed
        .into_iter()
        .chain([now.to_owned()])
        // A dot marks the system's own, which only it may use by name.
        .filter(|name| {
            !name.starts_with('.')
                && name != crate::fonts::INTERFACE
                && !FONTS.contains(&name.as_str())
        })
        .collect();
    rest.sort_by_key(|name| name.to_lowercase());
    rest.dedup();
    names.extend(rest.into_iter().map(SharedString::from));
    (names, ours)
}

fn face(name: &SharedString, color: gpui::Hsla) -> gpui::Div {
    div()
        .font_family(name.clone())
        .text_color(color)
        .child(name.clone())
}

fn section(name: &'static str, theme: Theme) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .min_h(px(30.))
        .text_color(theme.heading)
        .child(div().text_size(px(18.)).line_height(px(26.)).child(name))
}

fn setting(name: &'static str, width: gpui::Pixels, theme: Theme) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.))
        .w(width)
        .h(px(50.))
        .border_b_1()
        .border_color(theme.line)
        .child(div().flex_none().child(name))
}

fn quiet_button(id: &'static str, label: &'static str, theme: Theme) -> gpui::Stateful<gpui::Div> {
    press(id, label, theme)
        .mr(px(-8.))
        .text_size(px(15.))
        .text_color(theme.accent)
}

/// A theme as a small window in its own colours, over its name.
fn card(
    ix: usize,
    entry: &Entry,
    its: Theme,
    chosen: bool,
    theme: Theme,
) -> gpui::Stateful<gpui::Div> {
    let bar = |width: f32, height: f32, color: gpui::Hsla| {
        div()
            .flex_none()
            .w(px(width))
            .h(px(height))
            .rounded(px(height / 2.))
            .bg(color)
    };
    let list = div()
        .flex()
        .flex_col()
        .gap(px(9.))
        .w(px(46.))
        .h_full()
        .pt(px(16.))
        .pl(px(9.))
        .bg(its.list)
        .rounded_l(px(6.))
        .border_r_1()
        .border_color(its.line)
        .children([26., 20., 24., 17.].map(|width| bar(width, 2., its.soft).opacity(0.55)));
    let page = div()
        .relative()
        .flex()
        .flex_col()
        .flex_1()
        .pt(px(16.))
        .pl(px(28.))
        .child(
            icon(&icons::RIBBON, its.ribbon)
                .absolute()
                .top_0()
                .left(px(6.))
                .w(px(12.))
                .h(px(36.)),
        )
        .child(
            div()
                .text_size(px(20.))
                .line_height(px(24.))
                .text_color(its.heading)
                .child("Aa"),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(7.))
                .mt(px(9.))
                .children([68., 74., 58.].map(|width| bar(width, 2., its.ink).opacity(0.7)))
                .child(bar(30., 2., its.accent)),
        );
    // Over the card's own border, one point further in.
    let ring = div()
        .absolute()
        .inset(px(-1.))
        .rounded(px(7.))
        .border_2()
        .border_color(theme.accent);
    let ring = turned("ring", chosen, motion::MARK, ring, |el, part| {
        el.opacity(part)
    });
    // The name makes room for the tick.
    let tick = div()
        .flex_none()
        .overflow_hidden()
        .child(icon(&icons::CHECK, theme.accent));
    let tick = turned("tick", chosen, motion::MARK, tick, |el, part| {
        el.w(px(21. * part)).opacity(part)
    });
    let name = div()
        .min_w_0()
        .truncate()
        .child(SharedString::from(entry.name.clone()));
    let name = turned("name", chosen, motion::MARK, name, move |el, part| {
        el.text_color(blend(theme.soft, theme.ink, part))
    });
    let el = div()
        .id(("theme", ix))
        .role(Role::RadioButton)
        .aria_label(entry.name.clone())
        .aria_toggled(chosen.into())
        .tab_index(0)
        .flex()
        .flex_col()
        // The ring is outside the card, so cards line up with the words above.
        .m(px(-4.))
        .p(px(2.))
        .rounded(px(10.))
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
        .child(
            div()
                .relative()
                .flex()
                .w(px(CARD))
                .h(px(CARD_HEIGHT))
                .overflow_hidden()
                .rounded(px(7.))
                .bg(its.paper)
                .border_1()
                .border_color(theme.edge.unwrap_or(theme.line))
                .child(list)
                .child(page)
                .child(ring),
        )
        .child(
            div()
                .flex()
                .items_center()
                .w(px(CARD))
                .mt(px(7.))
                .text_size(px(15.))
                .child(tick)
                .child(name),
        );
    focus_ring(el, theme)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fonts_are_ours_first_and_then_the_rest() {
        let installed = ["Zapfino", ".Hidden", "Georgia", "arial", "Baskerville"];
        let installed: Vec<_> = installed.map(str::to_owned).into();
        let (names, ours) = fonts(installed.clone(), "Gone Font");
        assert_eq!(
            names,
            ["Georgia", "Baskerville", "arial", "Gone Font", "Zapfino"]
        );
        assert_eq!(ours, 2);
        assert_eq!(fonts(installed, "arial").0.len(), 4);
    }
}
