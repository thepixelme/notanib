//! The settings screen: what there are settings for on the left, as the notes
//! are, and the settings themselves on a page beside it. Every choice is in use at once and written
//! to the settings file, which nobody has to see.

use super::keys_page::KeysPage;
use super::title_bar::{PRESS, press};
use super::*;
use crate::at_login::{self, AtLogin};
use crate::config::{Pasting, Statistic, TabStyle};
use crate::ease::{Mark, appearing, beside, comes, eased, goes, marks, slip, solid, underline};
use crate::icons::{self, Icon, icon};
use crate::shortcuts::Shortcuts;
use crate::themes::{DEFAULT, Entry};
use gpui::{
    Anchor, BoxShadow, KeyDownEvent, MouseButton, MouseDownEvent, ScrollHandle, anchored, deferred,
    hsla, point,
};
use std::rc::Rc;

/// The widest the settings themselves get.
const WIDTH: f32 = 806.;
/// Between two theme cards.
const GAP: f32 = 14.;
/// The narrowest one, with the longest name of ours and its tick.
const CARD: f32 = 150.;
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
const APPEARANCES: [Choice<Appearance>; 3] = [
    ("Light", &icons::SUN, Appearance::Light),
    // Between the two, as it can be either.
    ("System", &icons::HALF, Appearance::System),
    ("Dark", &icons::MOON, Appearance::Dark),
];
const TAB_STYLES: [Choice<TabStyle>; 2] = [
    ("Index tabs", &icons::TABS_TOP, TabStyle::Index),
    ("Side tabs", &icons::TABS_SIDE, TabStyle::Side),
];
const PASTINGS: [Choice<Pasting>; 2] = [
    (Pasting::Plain.name(), &icons::PLAIN, Pasting::Plain),
    (
        Pasting::MatchStyle.name(),
        &icons::STYLED,
        Pasting::MatchStyle,
    ),
];
const STATISTICS: [(&str, Statistic); 3] = [
    ("Words", Statistic::Words),
    ("Characters", Statistic::Characters),
    ("Reading level", Statistic::ReadingLevel),
];
const LENGTHS: [(&str, f32); 3] = [("Short", 60.), ("Medium", 75.), ("Long", 93.)];

type Choice<T> = (&'static str, &'static Icon, T);

/// The settings are parted by what they are about. A new kind of setting gets a
/// line in `KINDS`, and its place in `Workspace::settings_of`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Kind {
    /// What is about the app and not about notes.
    General,
    Appearance,
    Editing,
    Shortcuts,
}

const KINDS: [Choice<Kind>; 4] = [
    ("General", &icons::SLIDERS, Kind::General),
    ("Appearance", &icons::DROP, Kind::Appearance),
    ("Editing", &icons::PENCIL, Kind::Editing),
    ("Shortcuts", &icons::KEYS, Kind::Shortcuts),
];

/// How the screen is parted in a window of some width.
#[derive(Clone, Copy)]
struct Parts {
    /// How wide the column of kinds is. Without the room they are a line.
    column: Option<f32>,
    /// How wide the settings are.
    width: f32,
}

impl Parts {
    fn new(window: f32) -> Self {
        let column = match window {
            900.0.. => Some(270.),
            640.0.. => Some(200.),
            _ => None,
        };
        let room = window - column.unwrap_or(0.);
        let margins = if room < 560. { 56. } else { 96. };
        Self {
            column,
            width: (room - margins).min(WIDTH),
        }
    }
}

pub(super) struct Screen {
    pub kind: Kind,
    /// The one before it, which is where it came from.
    from: Kind,
    /// Each kind as it comes and goes.
    kinds: [There<()>; KINDS.len()],
    pub scroll: ScrollHandle,
    pub keys: KeysPage,
    fonts: Option<FontMenu>,
    font_menus: There<FontMenu>,
    fonts_focus: FocusHandle,
    /// What had the keyboard before the menu of fonts.
    before_fonts: Option<WeakFocusHandle>,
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
    tab_style: TabStyle,
    opens: bool,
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
        self.open_screen(Kind::General, window, cx);
    }

    pub(super) fn open_screen(&mut self, kind: Kind, window: &mut Window, cx: &mut Context<Self>) {
        if self.screen.is_some() {
            return;
        }
        self.finish_renaming(window, cx);
        self.close_menu(window, cx);
        self.finder = None;
        self.tools = None;
        self.before_settings = self.beside_page(window, cx);
        self.screen = Some(Screen {
            kind,
            from: kind,
            kinds: KINDS.map(|(.., one)| match one == kind {
                true => There::from_the_start(()),
                false => There::default(),
            }),
            scroll: ScrollHandle::new(),
            keys: KeysPage::new(window, cx),
            fonts: None,
            font_menus: There::default(),
            before_fonts: None,
            turns: There::default(),
            fonts_focus: cx.focus_handle(),
            before: None,
            fonts_shut: None,
        });
        self.focus_note(window, cx);
        self.look_at_login(cx);
        // The tabs may be about to go to the side.
        self.read_letters(cx);
        cx.notify();
    }

    pub(super) fn close_settings(
        &mut self,
        _: &CloseSettings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.stop_asking(window, cx);
        if let Some(mut screen) = self.screen.take() {
            screen.fonts = None;
            self.screen_left = Some(screen);
        }
        // Back to what had the keyboard, if it is still there.
        match self.before_settings.take().and_then(|it| it.upgrade()) {
            Some(before) => window.focus(&before, cx),
            None => self.focus_note(window, cx),
        }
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
            && self.state.tab_style == TabStyle::Index
            && !self.opens_at_login()
    }

    /// Everything as it came, or, straight after that, as it was before.
    pub(super) fn turn_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self
            .screen
            .as_ref()
            .is_some_and(|screen| screen.kind == Kind::Shortcuts)
        {
            return self.turn_shortcuts_back(window, cx);
        }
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
                    tab_style: TabStyle::Index,
                    opens: false,
                },
                Some(Before {
                    settings: self.settings.clone(),
                    zoom: self.state.zoom,
                    theme: self.state.theme.clone(),
                    appearance: self.state.appearance,
                    tab_style: self.state.tab_style,
                    opens: self.opens_at_login(),
                }),
            ),
        };
        self.state.zoom = to.zoom;
        self.state.tab_style = to.tab_style;
        self.keep_settings(to.settings, window, cx);
        let theme = to.theme.unwrap_or_else(|| DEFAULT.to_owned());
        if theme != self.themes.chosen_id() {
            self.use_theme(&theme, window, cx);
        }
        self.use_appearance(to.appearance, window, cx);
        if to.opens != self.opens_at_login() {
            self.open_at_login(to.opens, cx);
        }
        self.remember();
        if let Some(screen) = &mut self.screen {
            screen.before = before;
        }
        cx.notify();
    }

    // Opening when the Mac starts, which the system looks after.

    fn opens_at_login(&self) -> bool {
        matches!(self.at_login, AtLogin::Opens | AtLogin::Blocked)
    }

    /// Asks the system how it is. It may have been changed there.
    pub(super) fn look_at_login(&mut self, cx: &mut Context<Self>) {
        let now = cx.background_spawn(async { at_login::now() });
        self.asking_login = Some(cx.spawn(async move |this, cx| {
            let now = now.await;
            this.update(cx, |this, cx| {
                if this.at_login != now {
                    this.at_login = now;
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    pub(super) fn open_at_login(&mut self, opens: bool, cx: &mut Context<Self>) {
        // The choice shows at once. The system may take a moment, or refuse.
        self.over(About::Settings);
        self.at_login = if opens {
            AtLogin::Opens
        } else {
            AtLogin::Closed
        };
        let set = cx.background_spawn(async move { at_login::set(opens) });
        self.asking_login = Some(cx.spawn(async move |this, cx| {
            let now = set.await;
            this.update(cx, |this, cx| {
                this.at_login = now;
                if this.opens_at_login() != opens && now != AtLogin::Unknown {
                    let text = "Your Mac didn\u{2019}t let notanib change that. You can change it in \
                                System Settings, under Login Items.";
                    this.message = Some((About::Settings, text.into()));
                }
                cx.notify();
            })
            .ok();
        }));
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
        screen.before_fonts = window.focused(cx).map(|focus| focus.downgrade());
        window.focus(&screen.fonts_focus.clone(), cx);
        cx.notify();
    }

    fn close_fonts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(screen) = &mut self.screen
            && screen.fonts.take().is_some()
        {
            match screen.before_fonts.take().and_then(|it| it.upgrade()) {
                Some(before) => window.focus(&before, cx),
                None => self.focus_note(window, cx),
            }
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
            .on_action(cx.listener(Self::show_commands))
            .on_action(cx.listener(Self::switch_theme))
            .on_action(cx.listener(Self::show_shortcuts))
            .on_action(cx.listener(Self::install_theme))
            .on_action(cx.listener(Self::show_themes))
            .on_action(cx.listener(|_, _: &FocusNext, window, cx| {
                window.focus_next(cx);
                window.dispatch_action(Box::new(TellPlace), cx);
            }))
            .on_action(cx.listener(|_, _: &FocusPrevious, window, cx| {
                window.focus_prev(cx);
                window.dispatch_action(Box::new(TellPlace), cx);
            }))
            .on_action(cx.listener(|this, _: &TellPlace, _, cx| {
                // What has the keyboard has just said where it is.
                if let Some(FocusPlace(place)) = cx.try_global::<FocusPlace>() {
                    this.reveal(*place);
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &NextShortcut, _, cx| this.step_keys(1, cx)))
            .on_action(cx.listener(|this, _: &PreviousShortcut, _, cx| this.step_keys(-1, cx)))
            .on_action(cx.listener(|this, _: &NextShortcuts, _, cx| this.step_keys(10, cx)))
            .on_action(cx.listener(|this, _: &PreviousShortcuts, _, cx| this.step_keys(-10, cx)))
            .on_action(cx.listener(|this, _: &ChangeShortcut, window, cx| {
                this.change_chosen(window, cx);
            }))
            .on_action(cx.listener(|this, _: &LeaveShortcuts, window, cx| {
                this.leave_keys(window, cx);
            }))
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
            Some(screen) if screen.kind == Kind::Shortcuts => {
                let changed = !Shortcuts::get(cx).own().is_empty();
                match screen.keys.before {
                    Some(_) => Some(undo),
                    None => changed.then_some("Use the original shortcuts"),
                }
            }
            Some(screen) if screen.before.is_some() => Some(undo),
            Some(_) if !self.is_original() => Some("Use the original settings"),
            _ => None,
        };
        let screen = self.shown_screen()?;
        let scroll = screen.scroll.clone();
        let turns = screen.turns.follow(turns, motion::MENU, window, cx);
        let fonts = screen.fonts.clone();
        let fonts = screen.font_menus.follow(fonts, motion::MENU, window, cx);
        let parts = Parts::new(window.viewport_size().width.into());
        let (kind, from) = (screen.kind, screen.from);
        let mut shown = Vec::new();
        for ((name, _, one), there) in KINDS.into_iter().zip(&mut screen.kinds) {
            let now = (one == kind).then_some(());
            let seen = there.follow(now, motion::SWITCH, window, cx);
            shown.extend(seen.map(|(_, part, live)| (name, one, part, live)));
        }
        let mut fonts = fonts;
        let shown = shown.into_iter().map(|(name, one, part, live)| {
            let fonts = fonts.take_if(|_| live);
            let el = self.settings_of(one, parts.width, fonts, theme, window, cx);
            let el = div().flex().flex_col().child(title(name, theme)).child(el);
            // They are one above the other, as their names are.
            let other = if live { from } else { kind };
            let away = if (one as u8) < (other as u8) { -1. } else { 1. };
            let strength = if live { comes(part) } else { goes(1. - part) };
            let el = el
                .relative()
                .top(px(away * 10. * (1. - part)))
                .when(part < 1., |el| el.opacity(strength))
                .when(!live, |el| el.absolute().left_0().w_full());
            unless(live, el)
        });
        let shown = shown.collect::<Vec<_>>();
        // The screen's own words keep the face the app came with, so that a
        // font of only signs can't hide the way back.
        let own = gpui::Font {
            family: Settings::default().font_family.into(),
            ..Typography::get(cx).text
        };
        // In a small window the way back is after everything else.
        let mut turns = turns;
        let last = turns.take_if(|_| parts.column.is_none()).map(|seen| {
            let el = div().flex().mt(px(24.)).ml(px(-8.));
            el.child(self.turning_button(seen, theme, cx))
        });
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
            .children(self.keys_ear(cx))
            .child(
                div()
                    .flex()
                    .when(parts.column.is_none(), |el| el.flex_col())
                    .flex_1()
                    .min_h_0()
                    .font(own)
                    .text_size(px(16.))
                    .line_height(px(24.))
                    .child(match parts.column {
                        Some(wide) => self
                            .settings_column(wide, kind, turns, theme, cx)
                            .into_any_element(),
                        None => self
                            .settings_line(kind, window.viewport_size().width.into(), theme, cx)
                            .into_any_element(),
                    })
                    .child(
                        div()
                            .id("settings-page")
                            .flex_1()
                            .min_h_0()
                            .min_w_0()
                            .overflow_y_scroll()
                            .track_scroll(&scroll)
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .w(px(parts.width))
                                    .mx_auto()
                                    .pt(px(28.))
                                    .pb(px(40.))
                                    .child(div().relative().children(shown))
                                    .children(last),
                            ),
                    ),
            );
        Some(unless(live, el))
    }

    /// Back to the original settings, and from there again to these.
    fn turning_button(
        &self,
        (says, part, live): (&'static str, f32, bool),
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let says_so = swap("says", says, motion::MENU, |says| {
            let says = div().whitespace_nowrap().child(*says);
            says.into_any_element()
        });
        let el = quiet_button("original", says, theme)
            .text_size(px(14.))
            .when(part < 1., |el| el.opacity(part))
            .child(says_so)
            .on_click(cx.listener(|this, _, window, cx| this.turn_back(window, cx)));
        unless(live, el)
    }

    /// What there are settings for, where the list of notes is.
    fn settings_column(
        &self,
        wide: f32,
        kind: Kind,
        turns: Option<(&'static str, f32, bool)>,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let mark = Mark::default();
        let current = KINDS.iter().find(|(.., one)| *one == kind);
        let current = current.map_or("", |(name, ..)| *name);
        let kinds = KINDS.into_iter().map(|(name, sign, one)| {
            let chosen = one == kind;
            let stroke = div()
                .absolute()
                .left(px(10. - RING))
                .top(px(10. - RING))
                .w(px(STROKE))
                .h(px(26.))
                .child(marks(&mark));
            let el = self
                .kind_button(
                    name,
                    Some(sign),
                    one,
                    glow(theme.hover, 0., RING),
                    chosen,
                    theme,
                    cx,
                )
                .h(px(46.))
                .px(px(23. - RING))
                .gap(px(13.))
                .when(chosen, |el| el.child(stroke));
            focus_ring(el, theme)
        });
        let kinds = kinds.collect::<Vec<_>>();
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(wide))
            .h_full()
            .pt(px(28.))
            .pb(px(18.))
            .bg(theme.list)
            .border_r_1()
            .border_color(theme.line)
            .child(title("Settings", theme).px(px(23.)).mb(px(16.)))
            .child(
                div()
                    .id("kinds")
                    .role(Role::RadioGroup)
                    .aria_label("Settings for")
                    .relative()
                    .flex()
                    .flex_col()
                    .children(kinds)
                    .child(beside(mark, current, theme.accent, motion::MARK)),
            )
            .child(div().flex_1())
            .child(
                div()
                    .flex()
                    .h(px(PRESS))
                    .ml(px(23. - 8.))
                    .children(turns.map(|seen| self.turning_button(seen, theme, cx))),
            )
    }

    /// The same without the room for a column.
    fn settings_line(
        &self,
        kind: Kind,
        whole: f32,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        // In the smallest windows there is room for the names, not for the signs.
        let signs = whole >= 560.;
        let kinds = KINDS.map(|(name, sign, one)| {
            let chosen = one == kind;
            let ground = glow(theme.hover, 7., RING).held(chosen);
            let el = self
                .kind_button(name, signs.then_some(sign), one, ground, chosen, theme, cx)
                .h(px(36.))
                .px(px(if signs { 10. } else { 8. }))
                .gap(px(8.))
                .rounded(px(7.));
            focus_ring(el, theme)
        });
        div()
            .id("kinds")
            .role(Role::RadioGroup)
            .aria_label("Settings for")
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.))
            .h(px(50.))
            .px(px(if signs { 16. } else { 12. }))
            .bg(theme.list)
            .border_b_1()
            .border_color(theme.line)
            .children(kinds)
    }

    #[expect(clippy::too_many_arguments)]
    fn kind_button(
        &self,
        name: &'static str,
        sign: Option<&'static Icon>,
        one: Kind,
        ground: crate::glow::Glow,
        chosen: bool,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let sign = sign.map(|sign| {
            let sign = icon(sign, theme.soft);
            turned("sign", chosen, motion::MARK, sign, move |el, part| {
                el.text_color(blend(theme.soft, theme.accent, part))
            })
        });
        let word = div().child(name);
        let word = turned("word", chosen, motion::MARK, word, move |el, part| {
            el.text_color(blend(theme.soft, theme.ink, part))
        });
        div()
            .id(name)
            .role(Role::RadioButton)
            .aria_label(name)
            .aria_toggled(chosen.into())
            .tab_index(0)
            .relative()
            .flex()
            .items_center()
            .cursor_pointer()
            .child(ground)
            .children(sign)
            .child(word)
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                this.show_kind(one, window, cx);
                // With the mouse, what comes next is typing. With the keyboard
                // it may be the next kind.
                let by_mouse = !matches!(event, ClickEvent::Keyboard(_));
                match one {
                    Kind::Shortcuts if by_mouse => this.go_to_keys(window, cx),
                    _ if by_mouse => this.focus_note(window, cx),
                    _ => {}
                }
            }))
    }

    /// Scrolls the page as far as it takes to have a thing in view.
    pub(super) fn reveal(&self, place: gpui::Bounds<gpui::Pixels>) {
        const CLEAR: gpui::Pixels = px(24.);
        let Some(screen) = &self.screen else { return };
        let view = screen.scroll.bounds();
        // The column of kinds doesn't scroll.
        if place.center().x < view.left() || place.bottom() < title_bar::HEIGHT.into() {
            return;
        }
        let mut offset = screen.scroll.offset();
        if place.top() < view.top() + CLEAR {
            offset.y += view.top() + CLEAR - place.top();
        } else if place.bottom() > view.bottom() - CLEAR {
            offset.y -= place.bottom() - (view.bottom() - CLEAR);
        }
        offset.y = offset.y.clamp(-screen.scroll.max_offset().y, px(0.));
        screen.scroll.set_offset(offset);
    }

    pub(super) fn show_kind(&mut self, kind: Kind, window: &mut Window, cx: &mut Context<Self>) {
        self.close_fonts(window, cx);
        self.stop_asking(window, cx);
        if let Some(screen) = &mut self.screen {
            if screen.kind == kind {
                return;
            }
            screen.from = screen.kind;
            screen.kind = kind;
            screen.scroll.set_offset(gpui::Point::default());
            cx.notify();
        }
    }

    fn settings_of(
        &self,
        kind: Kind,
        width: f32,
        fonts: Option<(FontMenu, f32, bool)>,
        theme: Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let el = div().flex().flex_col();
        match kind {
            Kind::Appearance => el
                .child(self.theme_cards(width, theme, cx))
                .child(self.look_rows(fonts, theme, cx))
                .child(self.sample_page(px(width), theme, window, cx)),
            Kind::Editing => el.child(
                rows(theme)
                    .child(self.pasting_row(width, theme, cx))
                    .child(self.statistics_row(theme, cx)),
            ),
            Kind::Shortcuts => el.child(self.keys_of(width, theme, window, cx)),
            Kind::General => el.child(rows(theme).child(self.login_row(theme, cx))),
        }
    }

    /// What Paste does, and one line of it: as it was copied, and as it comes
    /// into the note.
    fn pasting_row(
        &self,
        width: f32,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let tray = self.tray(
            "pasting",
            "Default Pasting",
            // The names are long, and in the smallest window have no room for more.
            PASTINGS.map(|(name, sign, way)| (name, (width >= 400.).then_some(sign), way)),
            self.settings.paste,
            theme,
            cx,
            |this, way, window, cx| {
                this.change_settings(window, cx, |settings| settings.paste = way);
            },
        );
        let caption = |says| {
            let says = div().text_size(px(13.)).line_height(px(18.)).child(says);
            says.text_color(theme.soft)
        };
        let sheet = |ground| {
            div()
                .flex()
                .items_center()
                .h(px(34.))
                .px(px(12.))
                .overflow_hidden()
                .whitespace_nowrap()
                .rounded(px(6.))
                .border_1()
                .border_color(theme.edge.unwrap_or(theme.line))
                .bg(ground)
        };
        const WORDS: [&str; 3] = ["Winter walks", " and ", "the long way"];
        let [strong, and, link] = WORDS;
        // A page from the web, light or dark as the window is.
        let web = |light: u32, dark: u32| {
            let (light, dark) = (gpui::rgb(light).into(), gpui::rgb(dark).into());
            blend(light, dark, self.now.dark)
        };
        let (words, title, address) = (
            web(0x333333, 0xd6d6d6),
            web(0xc2410c, 0xf0a070),
            web(0x1a56db, 0x8ab4f8),
        );
        let web = sheet(web(0xffffff, 0x2a2a2a))
            .font_family("Helvetica Neue")
            .text_size(px(14.))
            .text_color(words)
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .text_color(title)
                    .child(strong),
            )
            .child(div().whitespace_nowrap().child(and.replace(' ', "\u{a0}")))
            .child(div().underline().text_color(address).child(link));
        let font = Typography::get(cx).text;
        let comes_in = swap(
            "comes-in",
            self.settings.paste,
            motion::SWITCH,
            move |way| {
                let styled = *way == Pasting::MatchStyle;
                let bold = div().child(strong).when(styled, |el| {
                    el.font_weight(FontWeight::BOLD)
                        .text_color(theme.inks.strong)
                });
                let link = div()
                    .child(link)
                    .when(styled, |el| el.underline().text_color(theme.inks.link));
                div()
                    .flex()
                    .whitespace_nowrap()
                    .child(bold)
                    .child(and.replace(' ', "\u{a0}"))
                    .child(link)
                    .into_any_element()
            },
        );
        let note = sheet(theme.paper)
            .font(font)
            .text_size(px(15.))
            .child(comes_in);
        let half = |says, sheet| {
            let el = div().flex().flex_col().flex_1().min_w_0().gap(px(4.));
            el.child(caption(says)).child(sheet)
        };
        // One above the other when a line of each doesn't fit beside.
        let above = width < 600.;
        let arrow = icon(&icons::ARROW, theme.soft);
        let shown = div()
            .flex()
            .when(above, |el| el.flex_col().gap(px(8.)))
            .when(!above, |el| el.gap(px(14.)))
            .child(half("What you copied", web))
            .when(!above, |el| {
                el.child(div().flex_none().mt(px(22. + 12.)).child(arrow))
            })
            .child(half("In your note", note));
        div()
            .flex()
            .flex_col()
            .pb(px(16.))
            .border_b_1()
            .border_color(theme.line)
            .child(
                line(
                    "Default Pasting",
                    Some("Right-click where you write for the other one."),
                    theme,
                )
                .child(tray),
            )
            .child(shown)
    }

    fn login_row(&self, theme: Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        const NAME: &str = "Open when your Mac starts";
        let says = match self.at_login {
            AtLogin::Unknown => "This needs macOS 13 or later.",
            AtLogin::Blocked => "Your Mac is stopping this. Allow notanib under Login Items.",
            _ => "The menu bar and New Thought are ready at once.",
        };
        let row = line(NAME, Some(says), theme)
            .border_b_1()
            .border_color(theme.line);
        if self.at_login == AtLogin::Unknown {
            return row;
        }
        let tray = self.tray(
            "at-login",
            NAME,
            [("On", None, true), ("Off", None, false)],
            self.opens_at_login(),
            theme,
            cx,
            |this, opens, _, cx| {
                if let Some(screen) = &mut this.screen {
                    screen.before = None;
                }
                this.open_at_login(opens, cx);
            },
        );
        let blocked = self.at_login == AtLogin::Blocked;
        let allow = blocked.then(|| {
            quiet_button("login-items", "Open Login Items", theme)
                .child("Open Login Items")
                .on_click(|_, _, _| at_login::show_system_settings())
        });
        let allow = allow.map(|el| appearing("allow", motion::NOTICE, el));
        let set = div().flex().flex_none().items_center().gap(px(8.));
        row.child(set.children(allow).child(tray))
    }

    /// What the foot of the page says about a note. Any of them, or none.
    fn statistics_row(&self, theme: Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        const NAME: &str = "Writing Statistics";
        let chosen = self.settings.writing_statistics;
        let boxes = STATISTICS.map(|(name, one)| {
            check(name, chosen.has(one), theme).on_click(cx.listener(move |this, _, window, cx| {
                this.change_settings(window, cx, |settings| settings.writing_statistics.turn(one));
            }))
        });
        let boxes = div()
            .id("writing-statistics")
            .role(Role::Group)
            .aria_label(NAME)
            .flex()
            .flex_none()
            .gap(px(4.))
            .mx(px(-8.))
            .children(boxes.map(|el| focus_ring(el, theme)));
        let says = "At the foot of the page. Reading level is for notes in English.";
        line(NAME, Some(says), theme)
            .border_b_1()
            .border_color(theme.line)
            .child(boxes)
    }

    fn theme_cards(
        &self,
        width: f32,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        use gpui::WindowAppearance::{Dark, Light};
        // As many as have room for their names. Four would leave one alone.
        let across = match ((width + GAP) / (CARD + GAP)).floor() {
            5.0.. => 5.,
            3.0.. => 3.,
            _ => 2.,
        };
        let wide = ((width - GAP * (across - 1.)) / across).floor();
        let chosen = self.themes.chosen_id();
        let cards = self.themes.entries().iter().enumerate();
        let cards = cards.filter_map(|(ix, entry)| {
            let (light, dark) = (
                self.themes.look(entry, Light)?,
                self.themes.look(entry, Dark)?,
            );
            let colors = light.toward(dark, self.now.dark);
            let id = entry.id.clone();
            let card = card(ix, wide, entry, colors, entry.id == chosen, theme);
            Some(card.on_click(cx.listener(move |this, _, window, cx| {
                this.pick_theme(&id, window, cx);
            })))
        });
        let cards = cards.collect::<Vec<_>>();
        div()
            .flex()
            .flex_col()
            .mt(px(14.))
            .child(
                section("Theme", theme).child(
                    quiet_button("add-theme", "Add a theme\u{2026}", theme)
                        .mr(px(-8.))
                        .child("Add a theme\u{2026}")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.install_theme(&InstallTheme, window, cx);
                        })),
                ),
            )
            .child(
                div()
                    .id("themes")
                    .role(Role::RadioGroup)
                    .aria_label("Theme")
                    .flex()
                    .flex_wrap()
                    .gap_x(px(GAP))
                    .gap_y(px(GAP))
                    .mt(px(12.))
                    .children(cards),
            )
    }

    pub(super) fn pick_theme(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(screen) = &mut self.screen {
            screen.before = None;
        }
        self.use_theme(id, window, cx);
    }

    /// The rows under the themes.
    fn look_rows(
        &self,
        fonts: Option<(FontMenu, f32, bool)>,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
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
        let appearance = self.tray(
            "appearance",
            "Light and dark",
            signed(APPEARANCES),
            self.state.appearance,
            theme,
            cx,
            |this, value, window, cx| {
                if let Some(screen) = &mut this.screen {
                    screen.before = None;
                }
                this.use_appearance(value, window, cx);
            },
        );
        let tab_style = self.tray(
            "tab-style",
            "Sidebar tabs",
            signed(TAB_STYLES),
            self.state.tab_style,
            theme,
            cx,
            |this, value, _, cx| {
                if let Some(screen) = &mut this.screen {
                    screen.before = None;
                }
                this.use_tab_style(value, cx);
            },
        );
        let row = |name, says, control: AnyElement| {
            line(name, says, theme)
                .border_b_1()
                .border_color(theme.line)
                .child(control)
        };
        let system = Some("System follows your computer.");
        let order = Some("Drag the tabs to change their order.");
        let font = self.font_button(fonts, theme, cx).into_any_element();
        rows(theme)
            .child(row("Light and dark", system, appearance.into_any_element()))
            .child(row("Sidebar tabs", order, tab_style.into_any_element()))
            .child(row("Font", None, font))
            .child(row("Text size", None, size.into_any_element()))
            .child(row("Space between lines", None, spacing.into_any_element()))
            .child(row("Line length", None, length.into_any_element()))
    }

    /// A few things to choose one from, each with its sign, in a tray. A slip in
    /// the accent slides under the chosen one, so that it can't be missed.
    #[expect(clippy::too_many_arguments)]
    fn tray<T: Copy + PartialEq + 'static, const N: usize>(
        &self,
        id: &'static str,
        label: &'static str,
        choices: [(&'static str, Option<&'static Icon>, T); N],
        now: T,
        theme: Theme,
        cx: &mut Context<Self>,
        set: fn(&mut Self, T, &mut Window, &mut Context<Self>),
    ) -> impl IntoElement + use<T, N> {
        let mark = Mark::default();
        let current = choices.iter().find(|(.., value)| *value == now);
        let current = current.map_or("", |(name, ..)| *name);
        let choices = choices.into_iter().enumerate();
        let choices = choices.map(|(ix, (name, sign, value))| {
            let chosen = now == value;
            let warm = self.warm_choice == Some((id, ix));
            let sign = sign.map(|sign| {
                let sign = icon(sign, theme.soft);
                turned("sign", chosen, motion::MARK, sign, move |el, part| {
                    el.text_color(blend(theme.soft, theme.paper, part))
                })
            });
            // Chosen, it is as light as the paper. Under the pointer it is ink.
            let to = match (chosen, warm) {
                (true, _) => -1.,
                (_, true) => 1.,
                _ => 0.,
            };
            let word = div().child(name);
            let word = eased("word", to, motion::MARK, word, move |el, part| {
                let to = if part < 0. { theme.paper } else { theme.ink };
                el.text_color(blend(theme.soft, to, part.abs().min(1.)))
            });
            let place = div().absolute().inset(px(-RING)).child(marks(&mark));
            let el = div()
                .id((id, ix))
                .role(Role::RadioButton)
                .aria_label(name)
                .aria_toggled(chosen.into())
                .tab_index(0)
                .relative()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(7.))
                .h(px(32.))
                .px(px(11.))
                .rounded(px(7.))
                .whitespace_nowrap()
                .cursor_pointer()
                .when(chosen, |el| el.child(place))
                .children(sign)
                .child(word)
                .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                    if *over {
                        this.warm_choice = Some((id, ix));
                    } else if this.warm_choice == Some((id, ix)) {
                        this.warm_choice = None;
                    }
                    cx.notify();
                }))
                .on_click(cx.listener(move |this, _, window, cx| set(this, value, window, cx)));
            focus_ring(el, theme)
        });
        let choices = choices.collect::<Vec<_>>();
        div()
            .id(id)
            .role(Role::RadioGroup)
            .aria_label(label)
            .relative()
            .flex()
            .flex_none()
            .p(px(2.))
            .text_size(px(15.))
            .rounded(px(9.))
            .border_1()
            .border_color(theme.edge.unwrap_or(theme.line))
            .bg(theme.list)
            .child(slip(mark, current, theme.accent, motion::MARK))
            .children(choices)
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
            .mx(px(-10.))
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

fn title(name: &'static str, theme: Theme) -> gpui::Div {
    div()
        .text_size(px(30.))
        .line_height(px(40.))
        .text_color(theme.heading)
        .child(name)
}

fn section(name: &'static str, theme: Theme) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .min_h(px(30.))
        .text_color(theme.heading)
        .child(div().text_size(px(19.)).line_height(px(28.)).child(name))
}

/// Choices with a sign before each.
fn signed<T, const N: usize>(
    choices: [Choice<T>; N],
) -> [(&'static str, Option<&'static Icon>, T); N] {
    choices.map(|(name, sign, value)| (name, Some(sign), value))
}

/// Settings under each other, with a line before the first.
fn rows(theme: Theme) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .mt(px(22.))
        .border_t_1()
        .border_color(theme.line)
}

/// A setting's name, and what there is to say about it. What it is set with
/// comes after it, or under it without the room.
fn line(name: &'static str, says: Option<&'static str>, theme: Theme) -> gpui::Div {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_x(px(16.))
        .gap_y(px(8.))
        .min_h(px(58.))
        .py(px(8.))
        .child(
            div()
                .flex_none()
                .max_w_full()
                .child(name)
                .children(says.map(|says| {
                    let says = div().text_size(px(14.)).line_height(px(20.)).child(says);
                    says.text_color(theme.soft)
                })),
        )
}

/// A box that is ticked or not, with its name. Any number of them can be.
fn check(name: &'static str, on: bool, theme: Theme) -> gpui::Stateful<gpui::Div> {
    let square = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(18.))
        .rounded(px(5.))
        .border_1();
    let square = turned("box", on, motion::MARK, square, move |el, part| {
        let tick = icon(&icons::CHECK, theme.paper).opacity(part);
        el.border_color(blend(theme.soft, theme.accent, part))
            .bg(theme.accent.opacity(part))
            .child(tick)
    });
    let word = turned(
        "word",
        on,
        motion::MARK,
        div().child(name),
        move |el, part| el.text_color(blend(theme.soft, theme.ink, part)),
    );
    div()
        .id(name)
        .role(Role::CheckBox)
        .aria_label(name)
        .aria_toggled(on.into())
        .tab_index(0)
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(8.))
        .h(px(34.))
        .px(px(8.))
        .rounded(px(6.))
        .text_size(px(15.))
        .whitespace_nowrap()
        .cursor_pointer()
        .child(glow(theme.hover, 6., 0.))
        .child(square)
        .child(word)
}

fn quiet_button(id: &'static str, label: &'static str, theme: Theme) -> gpui::Stateful<gpui::Div> {
    press(id, label, theme)
        .text_size(px(15.))
        .text_color(theme.accent)
}

/// A theme as a small window in its own colours, over its name.
fn card(
    ix: usize,
    wide: f32,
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
    let part = ((wide - 86.) / 82.).clamp(0.5, 1.);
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
                .children([68., 74., 58.].map(|width| bar(width * part, 2., its.ink).opacity(0.7)))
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
                .w(px(wide))
                .h(px(104.))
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
                .w(px(wide))
                .mt(px(7.))
                .text_size(px(14.5))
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
