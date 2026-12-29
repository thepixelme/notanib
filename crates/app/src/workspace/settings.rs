//! The settings screen: the themes by their colours, and how the writing is
//! set, over a page that shows it. Every choice is in use at once and written
//! to the settings file, which nobody has to see.

use super::title_bar::press;
use super::*;
use crate::icons::{self, icon};
use crate::themes::{DEFAULT, Entry};
use gpui::{
    Anchor, BoxShadow, KeyDownEvent, MouseButton, MouseDownEvent, ScrollHandle, anchored, deferred,
    hsla, point,
};

/// The widest the screen's own columns get.
const WIDTH: f32 = 920.;
const GAP: f32 = 40.;
const CARD: f32 = 168.;
const CARD_HEIGHT: f32 = 104.;
const FONT_ROW: f32 = 34.;
/// How many fonts the menu shows without scrolling.
const FONT_ROWS: usize = 9;

/// Typefaces for long reading that come with a Mac and have every Vietnamese
/// letter. The rest of what is installed comes after them.
const FONTS: [&str; 7] = [
    "Georgia",
    "Baskerville",
    "Cochin",
    "Times New Roman",
    "Avenir Next",
    "Helvetica Neue",
    "American Typewriter",
];

const SPACINGS: [(&str, f32); 3] = [("Close", 1.4), ("Normal", 1.57), ("Open", 1.8)];
const LENGTHS: [(&str, f32); 3] = [("Short", 60.), ("Medium", 75.), ("Long", 93.)];

pub(super) struct Screen {
    scroll: ScrollHandle,
    fonts: Option<FontMenu>,
    fonts_focus: FocusHandle,
    /// What there was before going back to the original settings.
    before: Option<Before>,
    /// Where the mouse was pressed to shut the menu.
    fonts_shut: Option<gpui::Point<gpui::Pixels>>,
}

struct Before {
    settings: Settings,
    zoom: i32,
    theme: Option<String>,
}

struct FontMenu {
    names: Vec<SharedString>,
    /// How many of them are ours.
    ours: usize,
    at: Option<usize>,
    list: UniformListScrollHandle,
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
        self.menu = None;
        self.screen = Some(Screen {
            scroll: ScrollHandle::new(),
            fonts: None,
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
        self.screen = None;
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
                },
                Some(Before {
                    settings: self.settings.clone(),
                    zoom: self.state.zoom,
                    theme: self.state.theme.clone(),
                }),
            ),
        };
        self.state.zoom = to.zoom;
        self.keep_settings(to.settings, window, cx);
        let theme = to.theme.unwrap_or_else(|| DEFAULT.to_owned());
        if theme != self.themes.chosen_id() {
            self.use_theme(&theme, window, cx);
        }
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
            names,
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

    pub(super) fn settings_screen(
        &mut self,
        notice: Option<AnyElement>,
        theme: Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let view = window.viewport_size().width;
        let width = (view - crate::editor::side_margin(view) * 2.).min(px(WIDTH));
        let text = Typography::get(cx).text;
        // The screen's own words keep the face the app came with, so that a
        // font of only signs can't hide the way back.
        let own = gpui::Font {
            family: Settings::default().font_family.into(),
            ..text
        };
        let scroll = self.screen.as_ref().map(|screen| screen.scroll.clone());
        div()
            .id("settings")
            .key_context("Settings")
            .track_focus(&self.focus)
            .role(Role::Group)
            .aria_label("Settings")
            .on_action(cx.listener(Self::open_settings))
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
            .flex()
            .flex_col()
            .size_full()
            .bg(theme.paper)
            .font_family(".SystemUIFont")
            .text_size(px(13.))
            .text_color(theme.ink)
            .child(self.title_bar(theme, cx))
            .children(notice)
            .child(
                div()
                    .id("settings-page")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .when_some(scroll.as_ref(), |el, scroll| el.track_scroll(scroll))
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
                            .child(self.settings_head(theme, cx))
                            .child(self.theme_cards(theme, window, cx))
                            .child(self.type_rows(width, theme, cx))
                            .child(self.sample_page(width, theme, window, cx)),
                    ),
            )
            .into_any_element()
    }

    fn settings_head(&self, theme: Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let undo = self
            .screen
            .as_ref()
            .is_some_and(|screen| screen.before.is_some());
        let says = if undo {
            "Undo"
        } else {
            "Use the original settings"
        };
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
            .when(undo || !self.is_original(), |el| {
                el.child(
                    quiet_button("original", says, theme)
                        .on_click(cx.listener(|this, _, window, cx| this.turn_back(window, cx))),
                )
            })
    }

    fn theme_cards(
        &self,
        theme: Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let chosen = self.themes.chosen_id();
        let cards = self.themes.entries().iter().enumerate();
        let cards = cards.filter_map(|(ix, entry)| {
            let colors = self.themes.look(entry, window.appearance())?;
            let id = entry.id.clone();
            let card = card(ix, entry, colors, entry.id == chosen, theme);
            Some(card.on_click(cx.listener(move |this, _, window, cx| {
                this.pick_theme(&id, window, cx);
            })))
        });
        div()
            .flex()
            .flex_col()
            .mt(px(22.))
            .child(section("Theme", theme).child(
                quiet_button("add-theme", "Add a theme\u{2026}", theme).on_click(
                    cx.listener(|this, _, window, cx| {
                        this.install_theme(&InstallTheme, window, cx)
                    }),
                ),
            ))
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
                    .text_center()
                    .child(SharedString::from(size.to_string())),
            )
            .child(step("larger", "Larger text", "+", 1.));
        let spacing = self.words(
            "spacing",
            "Space between lines",
            SPACINGS,
            self.settings.line_height,
            theme,
            cx,
            |settings, value| settings.line_height = value,
        );
        let length = self.words(
            "length",
            "Line length",
            LENGTHS,
            self.settings.line_length,
            theme,
            cx,
            |settings, value| settings.line_length = value,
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
                    .child(setting("Font", row, theme).child(self.font_button(theme, cx)))
                    .child(setting("Text size", row, theme).child(size))
                    .child(setting("Space between lines", row, theme).child(spacing))
                    .child(setting("Line length", row, theme).child(length)),
            )
    }

    /// A few words to choose one from.
    #[expect(clippy::too_many_arguments)]
    fn words(
        &self,
        id: &'static str,
        label: &'static str,
        choices: [(&'static str, f32); 3],
        now: f32,
        theme: Theme,
        cx: &mut Context<Self>,
        set: fn(&mut Settings, f32),
    ) -> impl IntoElement + use<> {
        let choices = choices.into_iter().enumerate().map(|(ix, (name, value))| {
            let chosen = now == value;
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
                .child(
                    div()
                        .border_b_2()
                        .pt(px(2.))
                        .border_color(if chosen {
                            theme.accent
                        } else {
                            gpui::transparent_black()
                        })
                        .text_color(if chosen { theme.ink } else { theme.soft })
                        .child(name),
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.change_settings(window, cx, |settings| set(settings, value));
                }));
            focus_ring(el, theme)
        });
        div()
            .id(id)
            .role(Role::RadioGroup)
            .aria_label(label)
            .flex()
            .gap(px(4.))
            .mr(px(-10.))
            .children(choices)
    }

    fn font_button(&self, theme: Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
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
                    .gap(px(10.))
                    .child(face(&name, theme.ink).min_w_0().truncate())
                    .child(icon(&icons::DOWN, theme.ink))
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
            .children(self.font_menu(theme, cx))
    }

    fn font_menu(&self, theme: Theme, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let screen = self.screen.as_ref()?;
        let menu = screen.fonts.as_ref()?;
        let count = menu.names.len();
        let rows = uniform_list(
            "fonts",
            count,
            cx.processor(move |this, range: Range<usize>, _, cx| {
                range
                    .filter_map(|ix| this.font_row(ix, theme, cx))
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&menu.list)
        .h(px(FONT_ROW * count.min(FONT_ROWS) as f32));
        let menu = div()
            .id("font-menu")
            .key_context("FontMenu")
            .track_focus(&screen.fonts_focus)
            .role(Role::ListBox)
            .aria_label("Fonts")
            .aria_size_of_set(count)
            .occlude()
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
            .on_mouse_down_out(cx.listener(|this, event: &MouseDownEvent, window, cx| {
                this.close_fonts(window, cx);
                if let Some(screen) = &mut this.screen {
                    screen.fonts_shut = Some(event.position);
                }
            }))
            .child(rows);
        // Moved up when the window ends too soon under it.
        let menu = anchored()
            .anchor(Anchor::TopRight)
            .snap_to_window_with_margin(px(8.))
            .child(menu);
        Some(deferred(
            div().absolute().right_0().top(px(34.)).child(menu),
        ))
    }

    fn font_row(&self, ix: usize, theme: Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let menu = self.screen.as_ref()?.fonts.as_ref()?;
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
                .when(menu.at == Some(ix), |el| {
                    el.aria_active_descendant().bg(theme.hover)
                })
                .relative()
                .flex()
                .items_center()
                .w_full()
                .h(px(FONT_ROW))
                .px(px(10.))
                .rounded(px(6.))
                .cursor_pointer()
                .child(glow(theme.hover, 6., 0.))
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
        let page = Page::new(&typography, window.viewport_size(), false, window);
        div()
            .id("sample")
            .role(Role::Group)
            .aria_label("How your notes look")
            .flex()
            .flex_col()
            .gap(typography.line_height * 0.6)
            .w(page.width.min(width))
            .mt(px(30.))
            .font(typography.text)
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
                "The rain had stopped by the time we came to the old house on the hill. Nobody had \
                 lived there for eleven years, and the garden had gone its own way.",
            )
            .child(
                "We found the key beneath a terracotta pot. From the kitchen window we could see \
                 the sea.",
            )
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
        .filter(|name| !name.starts_with('.') && !FONTS.contains(&name.as_str()))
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
        .child(label)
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
                .flex()
                .w(px(CARD))
                .h(px(CARD_HEIGHT))
                .overflow_hidden()
                .rounded(px(7.))
                .bg(its.paper)
                .border_1()
                .border_color(theme.edge.unwrap_or(theme.line))
                .when(chosen, |el| el.border_2().border_color(theme.accent))
                .child(list)
                .child(page),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(7.))
                .w(px(CARD))
                .mt(px(7.))
                .text_size(px(15.))
                .when(chosen, |el| el.child(icon(&icons::CHECK, theme.accent)))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_color(if chosen { theme.ink } else { theme.soft })
                        .child(SharedString::from(entry.name.clone())),
                ),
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
