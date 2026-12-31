//! A Quick Note: a small card that hangs over whatever the writer is doing, for
//! words that can't wait. It is a window of its own, so notanib's needn't be
//! open.

mod start;

use super::title_bar::{PRESS, press, tip};
use super::*;
use crate::editor::SLIP_EDGE;
use crate::formats::DateFormat;
use crate::icons::{self, icon};
use crate::motion::Moving;
use crate::{config, dates, fonts, ready};
use gpui::{
    WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind, WindowOptions, hsla,
};
use notanib_core::quick_note;
use notanib_core::templates::{self, Template};
use serde::{Deserialize, Serialize};
use start::{Menu, Start};
use std::io;

const WIDTH: f32 = 640.;
const CORNER: f32 = 12.;
/// Around the card in its window, for its shadow and its way down.
const AROUND: f32 = 44.;
const ABOVE: f32 = 32.;
/// Its name, and the words begin under it.
const HEAD: f32 = 48.;
const LEFT: f32 = 22.;
const GAP: f32 = 4.;
/// How high the words are at least and at most, before they scroll.
const HEIGHT: (f32, f32) = (84., 394.);
/// Under the words, with the button that saves them.
const FOOT: f32 = 56.;
/// The most that is said about something wrong.
const TROUBLE: f32 = 50.;
/// How far down the screen it hangs.
const DOWN: f32 = 0.14;
/// A spring rests within a thousandth of what it counts in.
const UNIT: f32 = 100.;
/// Words are written down for the next time after this long without a key.
const KEEP_AFTER: Duration = Duration::from_millis(500);

/// It comes from above, goes back a little when it is put away, and goes up and
/// out when it is saved.
const HANG: f32 = 26.;
const LIFT: f32 = 10.;
const FLY: f32 = 30.;

const TOLD: (f32, f32) = (400., 46.);
const TOLD_FOR: Duration = Duration::from_secs(7);

/// What is on the slip, for the next time.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "kebab-case")]
struct Draft {
    words: String,
    /// The template they began with.
    start: Start,
    /// Where the next ones go. Without it, after the last.
    at: Option<usize>,
}

impl Draft {
    fn load(path: &Path) -> Self {
        // Its name until 2026-12-30.
        let old = path.with_file_name("thought.toml");
        if old.is_file() && !path.exists() {
            let _ = std::fs::rename(old, path);
        }
        let text = match std::fs::read(path) {
            Ok(text) => text,
            Err(error) => {
                if error.kind() != io::ErrorKind::NotFound {
                    log::warn!("couldn't read the last Quick Note: {error}");
                }
                return Self::default();
            }
        };
        let draft = str::from_utf8(&text).ok();
        draft
            .and_then(|text| toml::from_str(text).ok())
            .unwrap_or_else(|| {
                // The words in it can still be read by a person.
                config::set_aside(path);
                Self::default()
            })
    }
}

/// How the writer has their notes, for one that is made without the window.
pub struct Wanted {
    /// Where unfinished words wait.
    place: PathBuf,
    formatted: bool,
    /// The key of the template that each starts with, or `BLANK`.
    template: String,
    save: QuickNoteSave,
    order: Vec<String>,
    dates: DateFormat,
}

impl Wanted {
    pub fn new(paths: &Paths, state: &State, settings: &Settings) -> Self {
        Self {
            place: paths.quick_note.clone(),
            formatted: !state.source,
            template: settings.quick_note_template.clone(),
            save: settings.quick_note_save,
            order: state.template_order.clone(),
            dates: settings.date_format,
        }
    }
}

/// The one there is.
struct Hanging(WindowHandle<Slip>);

impl gpui::Global for Hanging {}

pub struct Slip {
    editor: Entity<Editor>,
    folder: PathBuf,
    /// All of them, for the templates in them.
    folders: Vec<PathBuf>,
    wanted: Wanted,
    /// What is written down for the next time.
    waiting: Draft,
    /// The template it starts from. While it says no more than that, there is
    /// nothing to keep.
    start: Start,
    templates: Vec<Template>,
    /// The words around each choice of a template, and what they started from.
    choices: Vec<(String, Start)>,
    /// Something was written, so the template of the settings comes too late.
    touched: bool,
    reading: Option<Task<()>>,
    choosing: Option<Task<()>>,
    menu: Option<Menu>,
    menu_seen: ease::There<Menu>,
    menu_focus: FocusHandle,
    /// How high the words are. It follows what is typed at once, and only a
    /// template that was chosen, with this version of the text, moves it.
    high: Moving,
    glides: Option<u64>,
    waits: Option<Task<()>>,
    part: Moving,
    /// How far it has to come or go.
    way: f32,
    leaving: Option<Task<()>>,
    saving: bool,
    /// Why it couldn't be saved.
    trouble: Option<SharedString>,
    trouble_seen: ease::There<SharedString>,
    /// The words are nowhere but on the slip, which stays for them.
    unkept: bool,
    been_active: bool,
    _subscriptions: Vec<Subscription>,
}

/// The folders that are there, and first the one that new notes go in.
pub fn folders(state: &State) -> Vec<PathBuf> {
    let mut folders = notanib_core::folders::there(&state.folders);
    let chosen = folders
        .iter()
        .position(|it| Some(it) == state.folder.as_ref());
    if let Some(chosen) = chosen {
        folders[..=chosen].rotate_right(1);
    }
    folders
}

/// Hangs one, or gives the one that hangs there the keyboard. The first of the
/// folders is the one it is saved in.
pub fn hang(folders: Vec<PathBuf>, wanted: Wanted, cx: &mut App) {
    if let Some(Hanging(there)) = cx.try_global::<Hanging>() {
        let there = *there;
        let back = there.update(cx, |slip, window, cx| slip.come_back(window, cx));
        if back.is_ok() {
            return;
        }
    }
    let display = cx.active_display().or_else(|| cx.primary_display());
    let size = gpui::size(
        px(WIDTH + AROUND * 2.),
        px(ABOVE + HEAD + GAP + HEIGHT.1 + TROUBLE + FOOT + AROUND),
    );
    let screen = display.as_ref().map(|display| display.bounds().size);
    let screen = screen.unwrap_or(gpui::size(px(1280.), px(800.)));
    // From the corner of its display.
    let at = gpui::point(
        (screen.width - size.width) / 2.,
        (screen.height * DOWN - px(ABOVE)).max(px(24.)),
    );
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(gpui::Bounds::new(at, size))),
        display_id: display.map(|display| display.id()),
        ..floating(true)
    };
    let opened = cx.open_window(options, move |window, cx| {
        cx.new(|cx| Slip::new(folders, wanted, window, cx))
    });
    cx.spawn(async move |cx| match opened.await {
        Ok(window) => {
            // Windows tells GPUI of it at once, which needs the app for that.
            ready::no_system_shadow();
            cx.update(|cx| {
                cx.set_global(Hanging(window));
                ready::tell_readers_about_panels();
                let _ = window.update(cx, |_, window, _| window.activate_window());
            });
        }
        Err(error) => log::error!("couldn't open a Quick Note: {error}"),
    })
    .detach();
}

/// A window over every other, with nothing of its own but what we draw.
fn floating(focus: bool) -> WindowOptions {
    WindowOptions {
        titlebar: None,
        focus,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        window_background: WindowBackgroundAppearance::Transparent,
        app_id: Some("com.notanib.notanib".into()),
        ..WindowOptions::default()
    }
}

fn shadow() -> Vec<gpui::BoxShadow> {
    let shadow = |down: f32, blur: f32, strength: f32| gpui::BoxShadow {
        color: hsla(0.07, 0.3, 0.1, strength),
        offset: gpui::point(px(0.), px(down)),
        blur_radius: px(blur),
        spread_radius: px(0.),
        inset: false,
    };
    vec![shadow(1., 3., 0.16), shadow(10., 28., 0.22)]
}

impl Slip {
    fn new(
        folders: Vec<PathBuf>,
        wanted: Wanted,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let waiting = Draft::load(&wanted.place);
        let editor = cx.new(|cx| {
            let mut editor = Editor::slip(&waiting.words, window, cx);
            editor.set_placeholder("Start writing");
            editor.set_formatted(wanted.formatted, cx);
            if let Some(at) = waiting.at {
                let (_, scroll) = editor.place();
                editor.restore_place((Selection::caret(at), scroll));
            }
            editor
        });
        window.focus(&editor.focus_handle(cx), cx);
        let subscriptions = vec![
            cx.subscribe(&editor, |this, _, event, cx| {
                if matches!(event, EditorEvent::Edited) {
                    if !this.unkept {
                        this.trouble = None;
                    }
                    this.follow_words(cx);
                    this.wait_soon(cx);
                }
                cx.notify();
            }),
            cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() {
                    this.been_active = true;
                } else if this.been_active {
                    // The writer went on with something else.
                    this.put_away(window, cx);
                }
            }),
            cx.on_app_quit(|this, cx| {
                this.wait_for_next_time(cx);
                async {}
            }),
        ];
        let mut part = Moving::at(0.);
        part.go(1., motion::HANG, cx);
        let mut slip = Self {
            editor,
            folder: folders.first().cloned().unwrap_or_default(),
            folders,
            wanted,
            start: waiting.start.clone(),
            waiting,
            templates: Vec::new(),
            choices: Vec::new(),
            touched: false,
            reading: None,
            choosing: None,
            menu: None,
            menu_seen: ease::There::default(),
            menu_focus: cx.focus_handle(),
            high: Moving::at(HEIGHT.0 / UNIT),
            glides: None,
            waits: None,
            part,
            way: HANG,
            leaving: None,
            saving: false,
            trouble: None,
            trouble_seen: ease::There::default(),
            unkept: false,
            been_active: false,
            _subscriptions: subscriptions,
        };
        slip.read_templates(window, cx);
        slip
    }

    /// What was written on it. A template that nothing was added to is nothing.
    fn words(&self, cx: &App) -> String {
        let words = self.editor.read(cx).text().to_string();
        if self.start.is_all_of(&words) {
            String::new()
        } else {
            words
        }
    }

    #[cfg(test)]
    pub fn words_editor(&self) -> Entity<Editor> {
        self.editor.clone()
    }

    #[cfg(test)]
    pub fn trouble(&self) -> Option<SharedString> {
        self.trouble.clone()
    }

    #[cfg(test)]
    pub fn seen(&self, cx: &App) -> (String, String) {
        let text = self.editor.read(cx).text().to_string();
        (text, self.start.name().to_owned())
    }

    /// Writes down what is on the slip, saved nowhere else yet. False if the
    /// words are nowhere but there.
    fn wait_for_next_time(&mut self, cx: &mut Context<Self>) -> bool {
        self.waits = None;
        if self.saving {
            return !self.unkept;
        }
        let words = self.words(cx);
        let draft = if words.is_empty() {
            Draft::default()
        } else {
            Draft {
                words,
                start: self.start.clone(),
                at: Some(self.editor.read(cx).selected().end),
            }
        };
        let written = self.write_down(draft);
        if let Err(error) = &written {
            log::error!("can't keep the words on the slip: {error}");
            self.trouble = Some(not_saved(&store::why(error)));
            cx.notify();
        } else if self.unkept {
            self.trouble = None;
            cx.notify();
        }
        self.unkept = written.is_err();
        !self.unkept
    }

    fn write_down(&mut self, draft: Draft) -> io::Result<()> {
        if draft == self.waiting {
            return Ok(());
        }
        let place = &self.wanted.place;
        if draft == Draft::default() {
            // A full disk still lets go of a file.
            match std::fs::remove_file(place) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
                _ => {}
            }
        } else {
            let text = toml::to_string(&draft).map_err(io::Error::other)?;
            config::write(place, &text)?;
        }
        self.waiting = draft;
        Ok(())
    }

    /// Nothing is on the slip now that isn't in a note.
    fn let_go(&mut self) {
        self.unkept = false;
        if let Err(error) = self.write_down(Draft::default()) {
            log::warn!("the last Quick Note will be there again: {error}");
        }
    }

    fn wait_soon(&mut self, cx: &mut Context<Self>) {
        self.waits = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(KEEP_AFTER).await;
            this.update(cx, |this, cx| {
                this.wait_for_next_time(cx);
            })
            .ok();
        }));
    }

    fn come_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.saving {
            self.leaving = None;
            self.part.go(1., motion::HANG, cx);
        }
        window.activate_window();
        window.focus(&self.editor.focus_handle(cx), cx);
        cx.notify();
    }

    /// Stays if the words can't be kept for the next time.
    pub fn put_away(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.saving || self.leaving.is_some() {
            return;
        }
        self.menu = None;
        if self.wait_for_next_time(cx) {
            self.leave(LIFT, window, cx);
        }
    }

    /// For when the app wants to go. False if words would go with it.
    pub fn may_go(&mut self, cx: &mut Context<Self>) -> bool {
        self.wait_for_next_time(cx)
    }

    fn leave(&mut self, way: f32, window: &mut Window, cx: &mut Context<Self>) {
        if !self.part.is_moving() {
            self.way = way;
        }
        self.part.go(0., motion::PANEL, cx);
        let gone_after = if cx.reduce_motion() {
            Duration::ZERO
        } else {
            Duration::from_millis(180)
        };
        self.leaving = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(gone_after).await;
            this.update_in(cx, |_, window, _| window.remove_window())
                .ok();
        }));
        cx.notify();
    }

    fn close(&mut self, _: &CloseSlip, window: &mut Window, cx: &mut Context<Self>) {
        self.put_away(window, cx);
    }

    fn keep(&mut self, _: &KeepQuickNote, window: &mut Window, cx: &mut Context<Self>) {
        self.save(false, window, cx);
    }

    /// The Return that ends a word of an input method belongs to the word.
    fn keep_by_return(&mut self, _: &KeepByReturn, window: &mut Window, cx: &mut Context<Self>) {
        if !self.editor.read(cx).is_composing() {
            self.save(false, window, cx);
        }
    }

    /// Goes on with it in notanib. A template that nothing was added to goes
    /// along, for the writer means to write there.
    pub(super) fn go_on(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.save(true, window, cx);
    }

    fn save(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.saving || self.leaving.is_some() {
            return;
        }
        self.menu = None;
        let words = if open {
            self.editor.read(cx).text().to_string()
        } else {
            self.words(cx)
        };
        if words.trim().is_empty() {
            self.let_go();
            if open {
                cx.defer(|cx| ready::have_it(Box::new(NewNote), cx));
            }
            return self.leave(LIFT, window, cx);
        }
        // They stay where they wait until they are in a note.
        self.wait_for_next_time(cx);
        self.saving = true;
        // Nothing more can be written meanwhile, or it would be lost.
        window.blur(cx);
        let root = self.folder.clone();
        let kept = cx.background_spawn(async move {
            quick_note::as_note(&root, &words).map_err(|error| store::why(&error))
        });
        cx.spawn_in(window, async move |this, cx| {
            let kept = kept.await;
            this.update_in(cx, |this, window, cx| match kept {
                Ok(path) => {
                    this.let_go();
                    this.leave(FLY, window, cx);
                    cx.defer(move |cx| {
                        if let Some(desk) = ready::desk(cx) {
                            let _ = desk.update(cx, |desk, _, cx| desk.scan(cx));
                        }
                        if open {
                            ready::open(Some(path), cx);
                        } else {
                            tell("Saved at the top of your Timeline", path, cx);
                        }
                    });
                }
                Err(error) => {
                    this.saving = false;
                    this.trouble = Some(not_saved(&error));
                    window.focus(&this.editor.focus_handle(cx), cx);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn head(
        &self,
        seen: ease::Seen<Menu>,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let grow = press("go-on", "Open in notanib", theme)
            .w(px(PRESS))
            .justify_center()
            .child(icon(&icons::GROW, theme.soft))
            .tooltip(tip("Open in notanib", String::new(), theme))
            .on_click(cx.listener(|this, _, window, cx| this.go_on(window, cx)));
        let close = press("put-away", "Close", theme)
            .w(px(PRESS))
            .justify_center()
            .child(icon(&icons::CROSS, theme.soft))
            .tooltip(tip("Close", "esc".into(), theme))
            .on_click(cx.listener(|this, _, window, cx| {
                this.close(&CloseSlip, window, cx);
            }));
        div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(HEAD))
            .pl(px(LEFT))
            .pr(px(10.))
            .gap(px(2.))
            .text_color(theme.soft)
            .child(
                div()
                    .flex_none()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.ink)
                    .child("Quick Note"),
            )
            .child(
                div()
                    .flex_none()
                    .ml(px(7.))
                    .mr(px(1.))
                    .child(icon(&icons::RIGHT, theme.faint)),
            )
            .child(self.template_button(seen, theme, cx))
            .child(div().flex_1())
            .child(grow)
            .child(close)
    }

    fn foot(&self, theme: Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let keys = self.wanted.save.sign();
        let close = press("close", "Close", theme)
            .gap(px(7.))
            // Its word is in line with the others.
            .ml(px(-6. - RING))
            .text_color(theme.soft)
            .child("Close")
            .child(div().text_color(theme.faint).child("esc"))
            .on_click(cx.listener(|this, _, window, cx| {
                this.close(&CloseSlip, window, cx);
            }));
        let can = !self.saving && !self.words(cx).trim().is_empty();
        let (fill, word) = theme.button();
        let save = div()
            .id("save")
            .role(Role::Button)
            .aria_label("Save")
            .tab_index(0)
            .flex()
            .items_center()
            .gap(px(7.))
            .h(px(32.))
            .px(px(11.))
            .rounded(px(7.))
            .bg(fill)
            .text_color(word)
            .font_weight(FontWeight::MEDIUM)
            .whitespace_nowrap()
            .child(if can {
                glow(word.opacity(0.14), 7., RING)
            } else {
                glow(gpui::transparent_black(), 7., RING).only(false)
            })
            .child("Save")
            .child(div().opacity(0.8).child(keys))
            .on_mouse_down(gpui::MouseButton::Left, |_, window, _| {
                window.prevent_default();
            })
            .when(can, |el| {
                el.cursor_pointer()
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.keep(&KeepQuickNote, window, cx);
                    }))
            });
        // It is quiet until there is something to save.
        let save = turned(
            "can-save",
            can,
            motion::HOVER,
            save_ring(save, theme),
            |el, part| el.opacity(motion::between(0.38, 1., part)),
        );
        div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(FOOT))
            .pl(px(LEFT))
            .pr(px(12.))
            .child(close)
            .child(div().flex_1())
            .child(save)
    }
}

fn not_saved(why: &str) -> SharedString {
    format!("Not saved: {why}. Your words are still here.").into()
}

/// A ring in its own colour can't be seen on a filled button, so it is around it.
fn save_ring(el: gpui::Stateful<gpui::Div>, theme: Theme) -> gpui::Stateful<gpui::Div> {
    el.border_2()
        .border_color(gpui::transparent_black())
        .focus_visible(|el| el.border_color(theme.ink))
}

impl Render for Slip {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::get(cx);
        let part = self.part.now(window, cx);
        let live = self.leaving.is_none();
        let menu = self
            .menu_seen
            .follow(self.menu.clone(), motion::MENU, window, cx);
        // In its own room, for what hangs beside the words.
        let wide = px(WIDTH - LEFT * 2. - 2.) + SLIP_EDGE * 2.;
        let editor = self.editor.read(cx);
        let version = editor.version();
        let goal = editor
            .height_on(wide, px(HEIGHT.1), window, cx)
            .max(px(HEIGHT.0));
        // At once, like the words: what is typed is never waited for.
        if self.glides == Some(version) {
            self.high.go(f32::from(goal) / UNIT, motion::MOVE, cx);
        } else {
            self.glides = None;
            self.high.jump(f32::from(goal) / UNIT);
        }
        let high = px(self.high.now(window, cx) * UNIT);
        let trouble = self
            .trouble_seen
            .follow(self.trouble.clone(), motion::NOTICE, window, cx);
        let trouble = trouble.map(|(trouble, part, live)| {
            let line = div()
                .id("trouble")
                .role(Role::Alert)
                .aria_label(trouble.clone())
                .px(px(LEFT))
                .pt(px(10.))
                .text_color(theme.accent)
                .child(trouble);
            bar_in("trouble-line", part, live, line)
        });
        let slip = div()
            .id("slip")
            .key_context(match self.wanted.save {
                QuickNoteSave::CmdReturn => "Slip",
                QuickNoteSave::Return => "Slip SavedByReturn",
            })
            .role(Role::Dialog)
            .aria_label("Quick Note")
            .relative()
            .w(px(WIDTH))
            .flex()
            .flex_col()
            .rounded(px(CORNER))
            .bg(theme.paper)
            .border_1()
            .border_color(theme.edge.unwrap_or(theme.soft.opacity(0.35)))
            .shadow(shadow())
            .text_size(px(13.))
            .line_height(px(20.))
            .text_color(theme.ink)
            // Beside it is what lies under it. With the menu open a press only
            // shuts that.
            .on_mouse_down_out(cx.listener(|this, _, window, cx| {
                if this.menu.is_none() {
                    this.put_away(window, cx);
                }
            }))
            .on_action(cx.listener(Self::close))
            .on_action(cx.listener(Self::keep))
            .on_action(cx.listener(Self::keep_by_return))
            .on_action(cx.listener(Self::choose_template))
            .on_action(cx.listener(|_, _: &FocusNext, window, cx| window.focus_next(cx)))
            .on_action(cx.listener(|_, _: &FocusPrevious, window, cx| window.focus_prev(cx)))
            .child(self.head(menu, theme, cx))
            .child(
                div()
                    .mt(px(GAP))
                    .px(px(LEFT) - SLIP_EDGE)
                    .h(high)
                    .flex_none()
                    .overflow_hidden()
                    // Whole from the start, so that the words lie still.
                    .child(div().h(goal).child(self.editor.clone())),
            )
            .children(trouble)
            .child(self.foot(theme, cx))
            .opacity(solid(part, live));
        let behind = self.menu.is_some().then(|| {
            let el = div().absolute().inset_0().occlude();
            let el = el.on_any_mouse_down(cx.listener(|this, _, window, cx| {
                window.prevent_default();
                this.close_menu(window, cx);
            }));
            gpui::deferred(el).with_priority(1)
        });
        div()
            .size_full()
            .font_family(fonts::INTERFACE)
            .px(px(AROUND))
            .pt(px(ABOVE - self.way * (1. - part)))
            .child(unless(live, slip))
            .children(behind)
    }
}

/// What became of a Quick Note, near the menu bar for a moment. It never takes the
/// keyboard.
struct Told {
    says: &'static str,
    path: PathBuf,
    part: Moving,
    _goes: Task<()>,
}

struct LastTold(WindowHandle<Told>);

impl gpui::Global for LastTold {}

fn tell(says: &'static str, path: PathBuf, cx: &mut App) {
    if let Some(LastTold(before)) = cx.try_global::<LastTold>() {
        let before = *before;
        let _ = before.update(cx, |_, window, _| window.remove_window());
    }
    let display = cx.active_display().or_else(|| cx.primary_display());
    let screen = display.as_ref().map(|display| display.bounds().size);
    let screen = screen.unwrap_or(gpui::size(px(1280.), px(800.)));
    let size = gpui::size(px(TOLD.0 + AROUND * 2.), px(TOLD.1 + AROUND * 2.));
    let at = gpui::point(screen.width - size.width + px(AROUND - 20.), px(0.));
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(gpui::Bounds::new(at, size))),
        display_id: display.map(|display| display.id()),
        ..floating(false)
    };
    let opened = cx.open_window(options, move |window, cx| {
        cx.new(|cx: &mut Context<Told>| {
            let goes = cx.spawn_in(window, async move |this: WeakEntity<Told>, cx| {
                cx.background_executor().timer(TOLD_FOR).await;
                this.update(cx, |this, cx| {
                    this.part.go(0., motion::NOTICE, cx);
                    cx.notify();
                })
                .ok();
                cx.background_executor()
                    .timer(Duration::from_millis(220))
                    .await;
                this.update_in(cx, |_, window, _| window.remove_window())
                    .ok();
            });
            let mut part = Moving::at(0.);
            part.go(1., motion::NOTICE, cx);
            Told {
                says,
                path,
                part,
                _goes: goes,
            }
        })
    });
    cx.spawn(async move |cx| match opened.await {
        Ok(window) => {
            ready::no_system_shadow();
            cx.update(|cx| cx.set_global(LastTold(window)));
        }
        Err(error) => log::error!("couldn't say that a Quick Note was saved: {error}"),
    })
    .detach();
}

impl Render for Told {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::get(cx);
        let part = self.part.now(window, cx);
        let note = div()
            .id("told")
            .role(Role::Status)
            .aria_label(self.says)
            .flex()
            .items_center()
            .gap(px(8.))
            .h(px(TOLD.1))
            .pl(px(16.))
            .pr(px(6.))
            .rounded(px(7.))
            .bg(theme.paper)
            .border_1()
            .border_color(theme.edge.unwrap_or(theme.soft.opacity(0.35)))
            .shadow(shadow())
            .text_size(px(14.))
            .text_color(theme.ink)
            .child(self.says)
            .child(
                button("open-quick-note", "Open", theme).on_click(cx.listener(
                    |this, _, window, cx| {
                        let path = this.path.clone();
                        window.remove_window();
                        cx.defer(move |cx| ready::open(Some(path), cx));
                    },
                )),
            )
            .opacity(solid(part, true));
        div()
            .size_full()
            .font_family(fonts::INTERFACE)
            .flex()
            .justify_end()
            .items_start()
            .pr(px(AROUND))
            .pt(px(AROUND - 6. * (1. - part)))
            .child(note)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_from_an_older_slip_are_still_there() {
        let old = "into = \"somewhere\"\nwords = \"a thought\"\n";
        let draft = toml::from_str::<Draft>(old).unwrap();
        assert_eq!(draft.words, "a thought");
        // The file had another name, too.
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("thought.toml"), old).unwrap();
        let place = dir.path().join("quick-note.toml");
        assert_eq!(Draft::load(&place), draft);
        assert_eq!(Draft::load(&place), draft);
    }

    #[test]
    fn words_that_cannot_be_read_are_set_aside() {
        let dir = tempfile::tempdir().unwrap();
        let place = dir.path().join("quick-note.toml");
        for (damaged, aside) in [
            (
                &b"words = \"yesterday's thought\n"[..],
                "quick-note before 1.toml",
            ),
            (b"words = \"caf\xe9\"", "quick-note before 2.toml"),
        ] {
            std::fs::write(&place, damaged).unwrap();
            assert_eq!(Draft::load(&place), Draft::default());
            assert_eq!(std::fs::read(dir.path().join(aside)).unwrap(), damaged);
        }
    }
}
