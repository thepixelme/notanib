//! The settings screen: what there are settings for on the left, as the notes
//! are, and the settings themselves on a page beside it. Every choice is in use at once and written
//! to the settings file, which nobody has to see.

use super::keys_page::KeysPage;
use super::options::{Options, Seen, line, quiet_card, small, stepper, switch};
use super::sidebar::FOOT;
use super::title_bar::{PRESS, press, tip};
use super::*;
use crate::at_login::{self, AtLogin};
use crate::config::{Pasting, Statistic, TabStyle};
use crate::dates;
use crate::ease::{Mark, appearing, beside, comes, goes, marks};
use crate::formats::{DateFormat, NumberFormat};
use crate::icons::{self, Icon, icon};
use crate::shortcuts::Shortcuts;
use crate::themes::{DEFAULT, Entry};
use gpui::{MouseButton, ScrollHandle};

/// The widest the settings themselves get.
const WIDTH: f32 = 806.;
/// Between two theme cards.
const GAP: f32 = 14.;
/// The narrowest one, with the longest name of ours and its tick.
const CARD: f32 = 150.;
/// Ours, and typefaces for long reading that come with the system and have every
/// Vietnamese letter. The rest of what is installed comes after them. The Georgia
/// of Windows doesn't have them all.
#[cfg(windows)]
const FONTS: [&str; 8] = [
    crate::fonts::WRITING,
    "Cambria",
    "Constantia",
    "Palatino Linotype",
    "Times New Roman",
    "Calibri",
    "Segoe UI",
    "Verdana",
];
#[cfg(not(windows))]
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
    ("Light", Appearance::Light),
    // Between the two, as it can be either.
    ("System", Appearance::System),
    ("Dark", Appearance::Dark),
];
const TAB_STYLES: [(&str, TabStyle); 2] = [
    ("Index tabs", TabStyle::Index),
    ("Side tabs", TabStyle::Side),
];
const PASTINGS: [(&str, Pasting); 2] = [
    (Pasting::Plain.name(), Pasting::Plain),
    (Pasting::MatchStyle.name(), Pasting::MatchStyle),
];
const SAVES: [(&str, QuickNoteSave); 2] = [
    (QuickNoteSave::CmdReturn.name(), QuickNoteSave::CmdReturn),
    (QuickNoteSave::Return.name(), QuickNoteSave::Return),
];
const STATISTICS: [(&str, Statistic); 2] = [
    ("Words", Statistic::Words),
    ("Characters", Statistic::Characters),
];
const DATES: [(&str, DateFormat); 3] = [
    ("Month first", DateFormat::Month),
    ("Day first", DateFormat::Day),
    ("Year first", DateFormat::Year),
];
const NUMBERS: [(&str, NumberFormat); 2] = [
    (NumberFormat::CommaThenDot.key(), NumberFormat::CommaThenDot),
    (NumberFormat::DotThenComma.key(), NumberFormat::DotThenComma),
];
const LENGTHS: [(&str, f32); 3] = [("Short", 60.), ("Medium", 75.), ("Long", 93.)];

type Choice<T> = (&'static str, &'static Icon, T);

/// The settings are parted by what they are about. A new kind of setting gets a
/// line in `KINDS`, and its place in `Workspace::settings_of`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Kind {
    /// What is about the app and not about notes.
    General,
    /// Where the notes are.
    Folders,
    Appearance,
    Editing,
    Templates,
    Versions,
    Shortcuts,
}

const KINDS: [Choice<Kind>; 7] = [
    ("General", &icons::SLIDERS, Kind::General),
    ("Folders", &icons::FOLDER, Kind::Folders),
    ("Appearance", &icons::DROP, Kind::Appearance),
    ("Editing", &icons::PENCIL, Kind::Editing),
    ("Templates", &icons::SHEETS, Kind::Templates),
    ("Version History", &icons::PAST, Kind::Versions),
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
    /// The menu of one of the settings.
    pub(super) options: Option<Options>,
    pub(super) option_menus: There<Options>,
    pub(super) options_focus: FocusHandle,
    /// What had the keyboard before it.
    pub(super) before_options: Option<WeakFocusHandle>,
    /// What the button for the original settings says, while there is one.
    turns: There<&'static str>,
    /// What there was before going back to the original settings.
    before: Option<Before>,
    /// Which menu a press of the mouse shut, and where that was.
    pub(super) options_shut: Option<(&'static str, gpui::Point<gpui::Pixels>)>,
    /// The pages of a note instead of the settings.
    pub(super) export: Option<export::Export>,
}

struct Before {
    settings: Settings,
    zoom: i32,
    theme: Option<String>,
    appearance: Appearance,
    tab_style: TabStyle,
    opens: bool,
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
            options: None,
            option_menus: There::default(),
            before_options: None,
            turns: There::default(),
            options_focus: cx.focus_handle(),
            before: None,
            options_shut: None,
            export: None,
        });
        self.focus_note(window, cx);
        self.look_at_login(cx);
        self.read_sheets(cx);
        self.count_versions(cx);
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
        if self.drop_row(cx) {
            return;
        }
        self.stop_asking(window, cx);
        if let Some(mut screen) = self.screen.take() {
            screen.options = None;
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
        self.keeper.set_keep(self.settings.keeping());
        self.follow_ready(cx);
        self.set_type(window, cx);
    }

    /// notanib waits beside the clock, or no longer.
    pub(super) fn follow_ready(&self, _cx: &mut Context<Self>) {
        #[cfg(windows)]
        {
            let on = self.settings.keep_quick_note_ready;
            _cx.defer(move |cx| crate::ready::wait_or_not(on, cx));
        }
    }

    #[cfg(windows)]
    pub fn keep_quick_note_ready(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.change_settings(window, cx, |settings| settings.keep_quick_note_ready = on);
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
        self.settings == self.original()
            && self.state.zoom == 0
            && self.themes.chosen_id() == DEFAULT
            && self.state.appearance == Appearance::System
            && self.state.tab_style == TabStyle::Index
            && !self.opens_at_login()
    }

    /// The settings as they came. How long versions are kept stays as it is:
    /// going back on that could delete some.
    fn original(&self) -> Settings {
        Settings {
            version_history: self.settings.version_history,
            keep_versions: self.settings.keep_versions,
            ..Settings::default()
        }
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
        let original = self.original();
        let Some(screen) = &mut self.screen else {
            return;
        };
        let (to, before) = match screen.before.take() {
            Some(before) => (before, None),
            None => (
                Before {
                    settings: original,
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

    // Opening when the computer starts, which the system looks after.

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
                    let text = if cfg!(windows) {
                        "Windows didn\u{2019}t let notanib change that. You can change it in \
                         Settings, under Apps, Startup."
                    } else {
                        "Your Mac didn\u{2019}t let notanib change that. You can change it in \
                         System Settings, under Login Items."
                    };
                    this.message = Some((About::Settings, text.into()));
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// The menu of fonts, with those there are.
    pub(super) fn font_options(&self, installed: Vec<String>) -> Options {
        let now = SharedString::from(self.settings.font_family.clone());
        let (names, ours) = fonts(installed, &now);
        let at = names.iter().position(|name| *name == now);
        let mut options = Options::new("font", "Font", names, |this, (_, name), window, cx| {
            this.change_settings(window, cx, |settings| settings.font_family = name.into());
        });
        options.now = at;
        options.faces = Some(ours);
        options
    }

    // Drawing.

    /// The screen, or what is left of it on its way out.
    pub(super) fn shown_screen(&mut self) -> Option<&mut Screen> {
        self.screen.as_mut().or(self.screen_left.as_mut())
    }

    pub(super) fn settings_keys(
        el: gpui::Stateful<gpui::Div>,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        Self::screen_keys(el, cx)
            .on_action(cx.listener(Self::open_settings))
            .on_action(cx.listener(Self::open_folder))
            .on_action(cx.listener(Self::manage_folders))
            .on_action(cx.listener(|this, _: &SearchNotes, window, cx| {
                this.close_settings(&CloseSettings, window, cx);
                this.search_notes(&SearchNotes, window, cx);
            }))
            .on_action(cx.listener(|this, chosen: &UseTheme, window, cx| {
                this.pick_theme(&chosen.id, window, cx);
            }))
            .on_action(cx.listener(Self::show_commands))
            .on_action(cx.listener(Self::edit_template))
            .on_action(cx.listener(Self::switch_theme))
            .on_action(cx.listener(Self::show_shortcuts))
            .on_action(cx.listener(Self::install_theme))
            .on_action(cx.listener(Self::show_themes))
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
    }

    /// What the settings and the pages of a PDF both answer to.
    pub(super) fn screen_keys(
        el: gpui::Stateful<gpui::Div>,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        el.on_action(cx.listener(Self::close_settings))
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
            .on_action(cx.listener(|this, _: &NextOption, _, cx| this.step_options(1, cx)))
            .on_action(cx.listener(|this, _: &PreviousOption, _, cx| this.step_options(-1, cx)))
            .on_action(cx.listener(|this, _: &NextOptions, _, cx| {
                this.page_options(1, cx);
            }))
            .on_action(cx.listener(|this, _: &PreviousOptions, _, cx| {
                this.page_options(-1, cx);
            }))
            .on_action(cx.listener(|this, _: &ChooseOption, window, cx| {
                this.choose_option(None, window, cx);
            }))
            .on_action(cx.listener(|this, _: &CloseOptions, window, cx| {
                this.close_options(window, cx);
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
            self.let_go_of_pages(cx);
        } else if self.now.screen <= 0. {
            self.let_go_of_pages(cx);
            return None;
        }
        if self.shown_screen()?.export.is_some() {
            return self.export_screen(notice, theme, window, cx);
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
        if live {
            self.focus_folders(window, cx);
        }
        self.light_folders(window, cx);
        self.lay_rows(
            Parts::new(window.viewport_size().width.into()).width,
            window,
            cx,
        );
        let screen = self.shown_screen()?;
        let scroll = screen.scroll.clone();
        let turns = screen.turns.follow(turns, motion::MENU, window, cx);
        let options = screen.options.clone();
        let options = screen
            .option_menus
            .follow(options, motion::MENU, window, cx);
        let parts = Parts::new(window.viewport_size().width.into());
        let (kind, from) = (screen.kind, screen.from);
        let mut shown = Vec::new();
        for ((name, _, one), there) in KINDS.into_iter().zip(&mut screen.kinds) {
            let now = (one == kind).then_some(());
            let seen = there.follow(now, motion::SWITCH, window, cx);
            shown.extend(seen.map(|(_, part, live)| (name, one, part, live)));
        }
        let mut options = options;
        // In the smallest windows every row counts.
        let above_head = if parts.column.is_some() { 28. } else { 12. };
        let head = shown.iter().find(|(_, one, ..)| *one == Kind::Folders);
        let head = head.map(|(name, _, part, live)| {
            // It is drawn over the page, and the keyboard comes to it first.
            let el = div()
                .tab_group()
                .tab_index(0)
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .bg(theme.paper)
                .occlude()
                .pt(px(above_head))
                .pb(px(8.))
                .when(*part < 1., |el| el.opacity(*part))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .w(px(parts.width))
                        .mx_auto()
                        .child(title(name, theme))
                        .child(self.add_folder_button(theme, cx)),
                );
            unless(*live, el).into_any_element()
        });
        let shown = shown.into_iter().map(|(name, one, part, live)| {
            let options = options.take_if(|_| live);
            let el = self.settings_of(one, parts.width, options, theme, window, cx);
            // The folders have theirs over the page, with the way to add one.
            let fixed = one == Kind::Folders;
            let el = div()
                .flex()
                .flex_col()
                .when(!fixed, |el| el.child(title(name, theme)))
                .when(fixed, |el| el.pt(px(40. + above_head - 28.)))
                .child(el);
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
            family: crate::fonts::here(crate::fonts::WRITING).into(),
            ..Typography::get(cx).text
        };
        // In a small window the way back is after everything else.
        let mut turns = turns;
        let last = turns.take_if(|_| parts.column.is_none()).map(|seen| {
            let el = div().flex().mt(px(24.)).ml(px(-8.));
            el.child(self.turning_button(seen, theme, cx))
        });
        let said = notice.take_if(|_| live);
        let (above, below) = if kind == Kind::Folders {
            (None, said)
        } else {
            (said, None)
        };
        let el = self
            .comes_up()
            .children(above)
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
                            .tab_group()
                            .relative()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_h_0()
                            .min_w_0()
                            .child(
                                div()
                                    .id("settings-page")
                                    .tab_group()
                                    .tab_index(1)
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
                            )
                            .children(head)
                            // Under the folders, or it would cover the new one.
                            .children(below.map(|below| {
                                div()
                                    .flex_none()
                                    .font_family(crate::fonts::INTERFACE)
                                    .text_size(px(13.))
                                    .line_height(gpui::phi())
                                    .child(below)
                            })),
                    )
                    // Without a column it is where the list had it, or up in
                    // the top row.
                    .when(parts.column.is_none() && self.list_is_out(), |el| {
                        el.child(Self::way_back(theme, cx))
                    }),
            );
        Some(unless(live, el))
    }

    /// The way out, on the very spot of the way in under the notes.
    fn way_back(theme: Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        div()
            .flex()
            .flex_none()
            .items_center()
            .w_full()
            .h(px(FOOT))
            .pl(px(11.))
            .bg(theme.list)
            .border_t_1()
            .border_color(theme.line)
            .child(Self::to_notes(theme, cx).h(px(33.)).pl(px(11.)).pr(px(13.)))
    }

    /// "Notes", as the versions of a note have it.
    pub(super) fn to_notes(theme: Theme, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        press("leave-settings", "Notes", theme)
            .gap(px(9.))
            .text_color(theme.soft)
            .tooltip(tip("Close Settings", "Esc".into(), theme))
            // As wide as the gear, so the word is where "Settings" was.
            .child(
                div()
                    .w(px(icons::SETTINGS.width))
                    .child(icon(&icons::LEFT, theme.soft)),
            )
            .child("Notes")
            .on_click(cx.listener(|this, _, window, cx| {
                this.close_settings(&CloseSettings, window, cx);
            }))
    }

    /// Once the page is out of the way, a screen comes up into its place.
    pub(super) fn comes_up(&self) -> gpui::Div {
        let part = ((self.now.screen - 0.3) / 0.7).clamp(0., 1.);
        div()
            .absolute()
            .top(px(12. * (1. - part)))
            .left_0()
            .flex()
            .flex_col()
            .size_full()
            .when(part < 1., |el| el.opacity(part))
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
            .bg(theme.list)
            .border_r_1()
            .border_color(theme.line)
            .child(title("Settings", theme).flex_none().px(px(23.)).mb(px(16.)))
            // In a low window they scroll, and the way back stays in sight.
            .child(
                div()
                    .id("kinds-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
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
                    ),
            )
            // It takes room only while it is there, so that a low window shows as
            // many of the kinds as it can.
            .children(turns.map(|seen| {
                let el = div().flex().flex_none().h(px(PRESS)).ml(px(23. - 8.));
                el.mb(px(10.)).child(self.turning_button(seen, theme, cx))
            }))
            .child(Self::way_back(theme, cx))
    }

    /// The same without the room for a column.
    fn settings_line(
        &self,
        kind: Kind,
        whole: f32,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        // There is room for the names, not for the signs, and in the smallest
        // windows only in two rows.
        let small = whole < 650.;
        let kinds = KINDS.map(|(name, _, one)| {
            let chosen = one == kind;
            let ground = glow(theme.hover, 7., RING).held(chosen);
            let el = self
                .kind_button(name, None, one, ground, chosen, theme, cx)
                .flex_none()
                .h(px(36.))
                .px(px(5.))
                .when(small, |el| el.text_size(px(14.5)))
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
            .flex_wrap()
            .items_center()
            .min_h(px(50.))
            .py(px(6.))
            .px(px(12.))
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
            let sign = turned("sign", chosen, motion::MARK, sign, move |el, part| {
                el.text_color(blend(theme.soft, theme.accent, part))
            });
            // Not all are as wide, and the names line up.
            div()
                .flex()
                .flex_none()
                .justify_center()
                .w(px(19.))
                .child(sign)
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
        let mut view = screen.scroll.bounds();
        if screen.kind == Kind::Folders {
            // The page's name stays where it is, over them.
            let head = px(76.).min(view.size.height / 2.);
            view.origin.y += head;
            view.size.height -= head;
        }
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
        self.close_options(window, cx);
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
        options: Seen,
        theme: Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let el = div().flex().flex_col();
        match kind {
            Kind::Appearance => el
                .child(self.theme_cards(width, theme, cx))
                .child(self.look_rows(width, &options, theme, cx))
                .child(self.sample_page(px(width), theme, window, cx)),
            Kind::Editing => el.child(self.card(
                width,
                theme,
                vec![
                    self.pasting_row(width, &options, theme, cx),
                    self.statistics_row(theme, cx),
                    self.save_row(&options, theme, cx),
                ],
            )),
            Kind::Folders => el.child(self.folders_page(width, &options, theme, cx)),
            Kind::Templates => el.child(self.templates_page(width, &options, theme, cx)),
            Kind::Versions => el.child(self.versions_page(width, &options, theme, cx)),
            Kind::Shortcuts => el.child(self.keys_of(width, theme, window, cx)),
            Kind::General => {
                let dates = [
                    self.date_row(&options, theme, cx),
                    self.number_row(&options, theme, cx),
                ];
                #[cfg(not(windows))]
                let el = {
                    let rows = [self.login_row(theme, cx)].into_iter().chain(dates);
                    el.child(self.card(width, theme, rows.collect()))
                };
                #[cfg(windows)]
                let el = {
                    let opens = vec![self.login_row(theme, cx), self.ready_row(theme, cx)];
                    el.child(self.card(width, theme, opens))
                        .child(self.card(width, theme, dates.into()).mt(px(26.)))
                };
                el
            }
        }
    }

    pub(super) fn card(&self, width: f32, theme: Theme, rows: Vec<AnyElement>) -> gpui::Div {
        quiet_card(width, self.now.dark, theme, rows)
    }

    /// A menu of a few things to choose one from.
    #[expect(clippy::too_many_arguments)]
    pub(super) fn menu<T: Copy + PartialEq, const N: usize>(
        &self,
        id: &'static str,
        label: &'static str,
        choices: [(&'static str, T); N],
        now: T,
        seen: &Seen,
        theme: Theme,
        cx: &mut Context<Self>,
        pick: fn(&mut Self, (usize, SharedString), &mut Window, &mut Context<Self>),
    ) -> AnyElement {
        let names = choices.iter().map(|(name, _)| (*name).into()).collect();
        let mut options = Options::new(id, label, names, pick);
        options.now = choices.iter().position(|(_, value)| *value == now);
        self.options_button(options, seen, theme, cx)
    }

    fn date_row(&self, seen: &Seen, theme: Theme, cx: &mut Context<Self>) -> AnyElement {
        const NAME: &str = "Date format";
        let now = self.settings.date_format;
        let says = swap("date-example", now, motion::SEARCH, move |format| {
            let (long, short) = dates::examples(*format);
            let el = div().flex().flex_col().child(long).child(short);
            el.into_any_element()
        });
        let pick = |this: &mut Self,
                    (ix, _): (usize, SharedString),
                    window: &mut Window,
                    cx: &mut Context<Self>| {
            this.change_settings(window, cx, |settings| settings.date_format = DATES[ix].1);
        };
        let menu = self.menu("date-format", NAME, DATES, now, seen, theme, cx, pick);
        line(NAME, Some(small(says, theme)), Some(menu)).into_any_element()
    }

    fn number_row(&self, seen: &Seen, theme: Theme, cx: &mut Context<Self>) -> AnyElement {
        const NAME: &str = "Number format";
        let now = self.settings.number_format;
        let says = swap("number-example", now, motion::SEARCH, |format| {
            let says = format!("{} words", format.write(12_480));
            div().child(says).into_any_element()
        });
        let pick = |this: &mut Self,
                    (ix, _): (usize, SharedString),
                    window: &mut Window,
                    cx: &mut Context<Self>| {
            this.change_settings(window, cx, |settings| {
                settings.number_format = NUMBERS[ix].1
            });
        };
        let menu = self.menu("number-format", NAME, NUMBERS, now, seen, theme, cx, pick);
        line(NAME, Some(small(says, theme)), Some(menu)).into_any_element()
    }

    fn save_row(&self, seen: &Seen, theme: Theme, cx: &mut Context<Self>) -> AnyElement {
        const NAME: &str = "Save Quick Note with";
        let now = self.settings.quick_note_save;
        let says = swap("save-example", now, motion::SEARCH, |now| {
            let says = format!("{} starts a new line.", now.other().name());
            div().child(says).into_any_element()
        });
        let pick = |this: &mut Self,
                    (ix, _): (usize, SharedString),
                    window: &mut Window,
                    cx: &mut Context<Self>| {
            this.change_settings(window, cx, |settings| {
                settings.quick_note_save = SAVES[ix].1
            });
        };
        let menu = self.menu("quick-note-save", NAME, SAVES, now, seen, theme, cx, pick);
        line(NAME, Some(small(says, theme)), Some(menu)).into_any_element()
    }

    /// What Paste does, and one line of it: as it was copied, and as it comes
    /// into the note.
    fn pasting_row(
        &self,
        width: f32,
        seen: &Seen,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        const NAME: &str = "Default Pasting";
        let now = self.settings.paste;
        let pick = |this: &mut Self,
                    (ix, _): (usize, SharedString),
                    window: &mut Window,
                    cx: &mut Context<Self>| {
            this.change_settings(window, cx, |settings| settings.paste = PASTINGS[ix].1);
        };
        let menu = self.menu("pasting", NAME, PASTINGS, now, seen, theme, cx, pick);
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
            .pb(px(18.))
            .child(line(
                NAME,
                Some(small(
                    "Right-click where you write for the other one.",
                    theme,
                )),
                Some(menu),
            ))
            .child(shown)
            .into_any_element()
    }

    fn login_row(&self, theme: Theme, cx: &mut Context<Self>) -> AnyElement {
        const NAME: &str = if cfg!(windows) {
            "Open when Windows starts"
        } else {
            "Open when your Mac starts"
        };
        /// Where the system has it in its own settings.
        const THERE: &str = if cfg!(windows) {
            "Open Startup Apps"
        } else {
            "Open Login Items"
        };
        let says = match self.at_login {
            AtLogin::Unknown => "This needs macOS 13 or later.",
            AtLogin::Blocked if cfg!(windows) => {
                "Windows is stopping this. Allow notanib under Startup Apps."
            }
            AtLogin::Blocked => "Your Mac is stopping this. Allow notanib under Login Items.",
            _ if cfg!(windows) => "Quick Note is ready at once.",
            _ => "The menu bar and Quick Note are ready at once.",
        };
        let says = small(says, theme);
        if self.at_login == AtLogin::Unknown {
            return line(NAME, Some(says), None).into_any_element();
        }
        let on = self.opens_at_login();
        let set = switch("at-login", NAME, on, theme).on_click(cx.listener(|this, _, _, cx| {
            if let Some(screen) = &mut this.screen {
                screen.before = None;
            }
            let opens = !this.opens_at_login();
            this.open_at_login(opens, cx);
        }));
        let blocked = self.at_login == AtLogin::Blocked;
        let allow = blocked.then(|| {
            quiet_button("login-items", THERE, theme)
                .child(THERE)
                .on_click(|_, _, _| at_login::show_system_settings())
        });
        let allow = allow.map(|el| appearing("allow", motion::NOTICE, el));
        let both = div().flex().flex_none().items_center().gap(px(8.));
        let both = both.children(allow).child(set).into_any_element();
        line(NAME, Some(says), Some(both)).into_any_element()
    }

    #[cfg(windows)]
    fn ready_row(&self, theme: Theme, cx: &mut Context<Self>) -> AnyElement {
        const NAME: &str = "Keep Quick Note ready";
        let on = self.settings.keep_quick_note_ready;
        let set = switch("keep-ready", NAME, on, theme).on_click(
            cx.listener(move |this, _, window, cx| this.keep_quick_note_ready(!on, window, cx)),
        );
        let says = "After you close the window, notanib waits beside the clock.";
        let set = set.into_any_element();
        line(NAME, Some(small(says, theme)), Some(set)).into_any_element()
    }

    /// What the foot of the page says about a note. Any of them, or none.
    fn statistics_row(&self, theme: Theme, cx: &mut Context<Self>) -> AnyElement {
        const NAME: &str = "Writing Statistics";
        let chosen = self.settings.writing_statistics;
        let rows = STATISTICS.into_iter().enumerate().map(|(ix, (name, one))| {
            let set = switch(name, name, chosen.has(one), theme).on_click(cx.listener(
                move |this, _, window, cx| {
                    this.change_settings(window, cx, |settings| {
                        settings.writing_statistics.turn(one);
                    });
                },
            ));
            div()
                .flex()
                .items_center()
                .justify_between()
                .h(px(44.))
                .text_size(px(15.))
                .line_height(px(20.))
                .when(ix > 0, |el| el.border_t_1().border_color(theme.line))
                .child(name)
                .child(set)
        });
        let rows = rows.collect::<Vec<_>>();
        div()
            .id("writing-statistics")
            .role(Role::Group)
            .aria_label(NAME)
            .flex()
            .flex_col()
            .pt(px(14.))
            .pb(px(6.))
            .child(NAME)
            .child(small("At the foot of the page.", theme))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .mt(px(6.))
                    .pl(px(18.))
                    .children(rows),
            )
            .into_any_element()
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
        width: f32,
        seen: &Seen,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let size = self.size_now();
        let step = |id: &'static str, label: &'static str, sign: &'static str, by: f32| {
            let el = div()
                .id(id)
                .role(Role::Button)
                .aria_label(label)
                .tab_index(0)
                .relative()
                .flex()
                .items_center()
                .justify_center()
                .size(px(32.))
                .rounded(px(8.))
                .cursor_pointer()
                .text_size(px(17.))
                .text_color(theme.soft)
                .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                .child(glow(theme.hover, 8., RING))
                .child(sign)
                .on_click(cx.listener(move |this, _, window, cx| this.change_size(by, window, cx)));
            focus_ring(el, theme)
        };
        let size = stepper(theme, self.now.dark)
            .child(step("smaller", "Smaller text", "\u{2212}", -1.))
            .child(
                div()
                    .id("size")
                    .role(Role::Status)
                    .aria_label(format!("Text size {size}"))
                    .w(px(30.))
                    .child(swap("number", size, motion::MENU, |size| {
                        div()
                            .text_center()
                            .child(SharedString::from(size.to_string()))
                            .into_any_element()
                    })),
            )
            .child(step("larger", "Larger text", "+", 1.));
        const SPACE: &str = "Space between lines";
        let now = self.settings.line_height;
        let pick = |this: &mut Self,
                    (ix, _): (usize, SharedString),
                    window: &mut Window,
                    cx: &mut Context<Self>| {
            this.change_settings(window, cx, |settings| settings.line_height = SPACINGS[ix].1);
        };
        let spacing = self.menu("spacing", SPACE, SPACINGS, now, seen, theme, cx, pick);
        const LENGTH: &str = "Line length";
        let now = self.settings.line_length;
        let pick = |this: &mut Self,
                    (ix, _): (usize, SharedString),
                    window: &mut Window,
                    cx: &mut Context<Self>| {
            this.change_settings(window, cx, |settings| settings.line_length = LENGTHS[ix].1);
        };
        let length = self.menu("length", LENGTH, LENGTHS, now, seen, theme, cx, pick);
        const LIGHT: &str = "Light and dark";
        let now = self.state.appearance;
        let pick = |this: &mut Self,
                    (ix, _): (usize, SharedString),
                    window: &mut Window,
                    cx: &mut Context<Self>| {
            if let Some(screen) = &mut this.screen {
                screen.before = None;
            }
            this.use_appearance(APPEARANCES[ix].1, window, cx);
        };
        let light = self.menu("appearance", LIGHT, APPEARANCES, now, seen, theme, cx, pick);
        const TABS: &str = "Sidebar tabs";
        let now = self.state.tab_style;
        let pick = |this: &mut Self,
                    (ix, _): (usize, SharedString),
                    _: &mut Window,
                    cx: &mut Context<Self>| {
            if let Some(screen) = &mut this.screen {
                screen.before = None;
            }
            this.use_tab_style(TAB_STYLES[ix].1, cx);
        };
        let tabs = self.menu("tab-style", TABS, TAB_STYLES, now, seen, theme, cx, pick);
        // The rest of the fonts are asked for when the menu opens.
        let font = self.font_options(vec![self.settings.font_family.clone()]);
        let font = self.options_button(font, seen, theme, cx);
        let row = |name, says: Option<&'static str>, set: AnyElement| {
            let says = says.map(|says| small(says, theme));
            line(name, says, Some(set)).into_any_element()
        };
        self.card(
            width,
            theme,
            vec![
                row(LIGHT, Some("System follows your computer."), light),
                row(TABS, Some("Drag the tabs to change their order."), tabs),
                row("Font", None, font),
                row("Text size", None, size.into_any_element()),
                row(SPACE, None, spacing),
                row(LENGTH, None, length),
            ],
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

pub(super) fn title(name: &'static str, theme: Theme) -> gpui::Div {
    div()
        .text_size(px(30.))
        .line_height(px(40.))
        .text_color(theme.heading)
        .child(name)
}

pub(super) fn section(name: &'static str, theme: Theme) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .min_h(px(30.))
        .text_color(theme.heading)
        .child(div().text_size(px(19.)).line_height(px(28.)).child(name))
}

pub(super) fn quiet_button(
    id: &'static str,
    label: &'static str,
    theme: Theme,
) -> gpui::Stateful<gpui::Div> {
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
        let two = if cfg!(windows) {
            ["Cambria", "Verdana"]
        } else {
            ["Georgia", "Baskerville"]
        };
        let installed = ["Zapfino", ".Hidden", two[1], "arial", two[0]];
        let installed: Vec<_> = installed.map(str::to_owned).into();
        let (names, ours) = fonts(installed.clone(), "Gone Font");
        assert_eq!(names, [two[0], two[1], "arial", "Gone Font", "Zapfino"]);
        assert_eq!(ours, 2);
        assert_eq!(fonts(installed, "arial").0.len(), 4);
    }
}
