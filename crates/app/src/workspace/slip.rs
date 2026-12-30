//! A slip of paper that hangs over whatever the writer is doing, for a thought
//! that can't wait. It is a window of its own, so notanib's needn't be open.

use super::title_bar::tip;
use super::*;
use crate::ease::{Mark, marks, underline};
use crate::editor::SLIP_EDGE;
use crate::icons::{self, icon};
use crate::motion::Moving;
use crate::{config, dates, fonts, ready};
use gpui::{
    WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind, WindowOptions, hsla,
};
use notanib_core::capture;
use serde::{Deserialize, Serialize};
use std::io;

const WIDTH: f32 = 580.;
/// Around the slip in its window, for its shadow and its way down.
const AROUND: f32 = 44.;
const ABOVE: f32 = 32.;
/// Its words begin here, clear of the ribbon.
const LEFT: f32 = 68.;
const RIGHT: f32 = 28.;
const TOP: f32 = 26.;
/// How high the words are at least and at most, before they scroll.
const HEIGHT: (f32, f32) = (92., 300.);
const FOOT: f32 = 56.;
/// How far down the screen it hangs.
const DOWN: f32 = 0.14;
const RIBBON: (f32, f32) = (20., 60.);
/// Words are written down for the next time after this long without a key.
const KEEP_AFTER: Duration = Duration::from_millis(500);

/// It comes from above, goes back a little when it is put away, and goes up and
/// out when it is saved.
const HANG: f32 = 26.;
const LIFT: f32 = 10.;
const FLY: f32 = 30.;

const TOLD: (f32, f32) = (400., 46.);
const TOLD_FOR: Duration = Duration::from_secs(7);

/// Where a thought goes.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
enum Into {
    #[default]
    Note,
    Today,
}

/// What is on the slip, for the next time.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "kebab-case")]
struct Draft {
    into: Into,
    words: String,
}

impl Draft {
    fn load(path: &Path) -> Self {
        let text = std::fs::read_to_string(path).ok();
        text.and_then(|text| toml::from_str(&text).ok())
            .unwrap_or_default()
    }
}

/// The one there is.
struct Hanging(WindowHandle<Slip>);

impl gpui::Global for Hanging {}

pub struct Slip {
    editor: Entity<Editor>,
    into: Into,
    folder: PathBuf,
    /// Which template the daily note starts from.
    daily: String,
    /// Where unfinished words wait, and what waits there now.
    place: PathBuf,
    waiting: Draft,
    waits: Option<Task<()>>,
    part: Moving,
    /// How far it has to come or go.
    way: f32,
    leaving: Option<Task<()>>,
    saving: bool,
    /// Why it couldn't be saved.
    trouble: Option<SharedString>,
    been_active: bool,
    _subscriptions: Vec<Subscription>,
}

/// Hangs a slip, or gives the one that hangs there the keyboard. `formatted` is
/// how the writer has their notes.
pub fn hang(paths: &Paths, folder: PathBuf, formatted: bool, daily: String, cx: &mut App) {
    if let Some(Hanging(there)) = cx.try_global::<Hanging>() {
        let there = *there;
        let back = there.update(cx, |slip, window, cx| slip.come_back(window, cx));
        if back.is_ok() {
            return;
        }
    }
    let display = cx.active_display().or_else(|| cx.primary_display());
    let place = paths.thought.clone();
    let size = gpui::size(
        px(WIDTH + AROUND * 2.),
        px(ABOVE + TOP + HEIGHT.1 + FOOT * 2. + AROUND),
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
        cx.new(|cx| Slip::new(place, folder, formatted, daily, window, cx))
    });
    cx.spawn(async move |cx| match opened.await {
        Ok(window) => cx.update(|cx| {
            cx.set_global(Hanging(window));
            ready::tell_readers_about_panels();
            ready::no_system_shadow();
            let _ = window.update(cx, |_, window, _| window.activate_window());
        }),
        Err(error) => log::error!("couldn't open a slip of paper: {error}"),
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
        place: PathBuf,
        folder: PathBuf,
        formatted: bool,
        daily: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let waiting = Draft::load(&place);
        let editor = cx.new(|cx| {
            let mut editor = Editor::slip(&waiting.words, window, cx);
            editor.set_placeholder("Write a thought");
            editor.set_formatted(formatted, cx);
            editor
        });
        window.focus(&editor.focus_handle(cx), cx);
        let subscriptions = vec![
            cx.subscribe(&editor, |this, _, event, cx| {
                if matches!(event, EditorEvent::Edited) {
                    this.trouble = None;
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
        Self {
            editor,
            into: waiting.into,
            folder,
            daily,
            place,
            waiting,
            waits: None,
            part,
            way: HANG,
            leaving: None,
            saving: false,
            trouble: None,
            been_active: false,
            _subscriptions: subscriptions,
        }
    }

    fn words(&self, cx: &App) -> String {
        self.editor.read(cx).text().to_string()
    }

    /// Writes down what is on the slip, saved nowhere else yet.
    fn wait_for_next_time(&mut self, cx: &App) {
        self.waits = None;
        if self.saving {
            return;
        }
        let words = self.words(cx);
        self.write_down(words);
    }

    fn write_down(&mut self, words: String) {
        let into = self.into;
        let draft = Draft { into, words };
        if draft == self.waiting {
            return;
        }
        let written = toml::to_string(&draft)
            .map_err(io::Error::other)
            .and_then(|text| config::write(&self.place, &text));
        match written {
            Ok(()) => self.waiting = draft,
            Err(error) => log::error!("can't keep the words on the slip: {error}"),
        }
    }

    fn wait_soon(&mut self, cx: &mut Context<Self>) {
        self.waits = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(KEEP_AFTER).await;
            this.update(cx, |this, cx| this.wait_for_next_time(cx)).ok();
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

    fn put_away(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.saving || self.leaving.is_some() {
            return;
        }
        self.wait_for_next_time(cx);
        self.leave(LIFT, window, cx);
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

    fn keep(&mut self, _: &KeepThought, window: &mut Window, cx: &mut Context<Self>) {
        if self.saving || self.leaving.is_some() {
            return;
        }
        let words = self.words(cx);
        if words.trim().is_empty() {
            self.write_down(String::new());
            return self.leave(LIFT, window, cx);
        }
        // They stay where they wait until they are in a note.
        self.wait_for_next_time(cx);
        self.saving = true;
        // Nothing more can be written meanwhile, or it would be lost.
        window.blur(cx);
        let into = self.into;
        let desk = ready::desk(cx).filter(|_| into == Into::Today);
        let on_screen = desk.and_then(|desk| {
            let add = |desk: &mut Workspace, _: &mut Window, cx: &mut Context<Workspace>| {
                desk.add_to_today(&words, cx)
            };
            desk.update(cx, add).ok().flatten()
        });
        let (root, daily) = (self.folder.clone(), self.daily.clone());
        let now = dates::now(Formats::get(cx).dates);
        let kept = cx.background_spawn(async move {
            if let Some(path) = on_screen {
                return Ok(path);
            }
            match into {
                Into::Note => capture::as_note(&root, &words).map_err(|error| store::why(&error)),
                Into::Today => capture::to_day(&root, &dates::file_name(), &daily, &now, &words),
            }
        });
        cx.spawn_in(window, async move |this, cx| {
            let kept = kept.await;
            this.update_in(cx, |this, window, cx| match kept {
                Ok(path) => {
                    this.write_down(String::new());
                    this.leave(FLY, window, cx);
                    let says = match into {
                        Into::Note => "Saved at the top of your Timeline",
                        Into::Today => "Added to today\u{2019}s note",
                    };
                    cx.defer(move |cx| {
                        if let Some(desk) = ready::desk(cx) {
                            let _ = desk.update(cx, |desk, _, cx| desk.scan(cx));
                        }
                        tell(says, path, cx);
                    });
                }
                Err(error) => {
                    this.saving = false;
                    this.trouble =
                        Some(format!("Not saved: {error}. Your words are still here.").into());
                    window.focus(&this.editor.focus_handle(cx), cx);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn send_to(&mut self, into: Into, window: &mut Window, cx: &mut Context<Self>) {
        self.into = into;
        self.wait_soon(cx);
        window.focus(&self.editor.focus_handle(cx), cx);
        cx.notify();
    }

    fn places(&self, theme: Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let mark = Mark::default();
        let choices = [
            (
                "New note",
                "A note of its own, at the top of the Timeline",
                Into::Note,
            ),
            (
                "Today\u{2019}s note",
                "Added to the end of today\u{2019}s note, with the time",
                Into::Today,
            ),
        ];
        let now = self.into;
        let current = choices.iter().find(|(.., into)| *into == now);
        let current = current.map_or("", |(name, ..)| *name);
        let choices = choices.into_iter().enumerate();
        let choices = choices.map(|(ix, (name, says, into))| {
            let chosen = into == now;
            let word = div().relative().pb(px(3.)).child(name);
            let word = word.when(chosen, |el| el.child(marks(&mark)));
            let word = turned("word", chosen, motion::MARK, word, move |el, part| {
                el.text_color(blend(theme.soft, theme.ink, part))
            });
            let el = div()
                .id(("into", ix))
                .role(Role::RadioButton)
                .aria_label(name)
                .aria_toggled(chosen.into())
                .tab_index(0)
                .px(px(8.))
                .pt(px(3.))
                .rounded(px(6.))
                .whitespace_nowrap()
                .cursor_pointer()
                .child(glow(theme.hover, 6., RING))
                .tooltip(tip(says, String::new(), theme))
                .child(word)
                .on_click(cx.listener(move |this, _, window, cx| this.send_to(into, window, cx)));
            focus_ring(el, theme)
        });
        div()
            .id("goes-to")
            .role(Role::RadioGroup)
            .aria_label("Where it goes")
            .relative()
            .flex()
            .gap(px(4.))
            .ml(px(-10.))
            .children(choices)
            .child(underline(mark.clone(), current, theme.accent, motion::MARK))
    }

    fn foot(&self, theme: Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let word = |id: &'static str, name: &'static str, keys: &'static str| {
            let el = div()
                .id(id)
                .role(Role::Button)
                .aria_label(name)
                .tab_index(0)
                .flex()
                .flex_none()
                .gap(px(6.))
                .px(px(8.))
                .py(px(3.))
                .rounded(px(6.))
                .cursor_pointer()
                .child(glow(theme.hover, 6., RING))
                .child(name)
                .child(div().text_color(theme.faint).child(keys));
            focus_ring(el, theme)
        };
        let keys = if cfg!(target_os = "macos") {
            "\u{2318}\u{21a9}"
        } else {
            "Ctrl+Enter"
        };
        div()
            .flex()
            .items_center()
            .h(px(FOOT))
            .mr(px(-10.))
            .gap(px(4.))
            .child(self.places(theme, cx))
            .child(div().flex_1())
            .child(
                word("close", "Close", "esc")
                    .text_color(theme.soft)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.close(&CloseSlip, window, cx);
                    })),
            )
            .child(
                word("save", "Save", keys)
                    .text_color(theme.accent)
                    .font_weight(FontWeight::MEDIUM)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.keep(&KeepThought, window, cx);
                    })),
            )
    }
}

impl Render for Slip {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::get(cx);
        let part = self.part.now(window, cx);
        let live = self.leaving.is_none();
        let wide = px(WIDTH - LEFT - RIGHT) + SLIP_EDGE * 2.;
        let editor = self.editor.read(cx);
        // At once, like the words: what is typed is never waited for.
        let high = editor
            .height_on(wide, px(HEIGHT.1), window, cx)
            .max(px(HEIGHT.0));
        let ribbon = icon(&icons::RIBBON, theme.ribbon)
            .absolute()
            .top(px(-1.))
            .left(px(24.))
            .w(px(RIBBON.0))
            .h(px(RIBBON.1));
        let trouble = self.trouble.clone().map(|trouble| {
            div()
                .id("trouble")
                .role(Role::Alert)
                .aria_label(trouble.clone())
                .pt(px(10.))
                .text_color(theme.accent)
                .child(trouble)
        });
        let slip = div()
            .id("slip")
            .key_context("Slip")
            .role(Role::Dialog)
            .aria_label("Quick capture")
            .relative()
            .w(px(WIDTH))
            .flex()
            .flex_col()
            .pt(px(TOP))
            .pl(px(LEFT))
            .pr(px(RIGHT))
            .rounded(px(6.))
            .bg(theme.paper)
            .border_1()
            .border_color(theme.edge.unwrap_or(theme.soft.opacity(0.35)))
            .shadow(shadow())
            .text_size(px(13.))
            .line_height(px(20.))
            .text_color(theme.ink)
            // Beside it is what lies under it.
            .on_mouse_down_out(cx.listener(|this, _, window, cx| this.put_away(window, cx)))
            .on_action(cx.listener(Self::close))
            .on_action(cx.listener(Self::keep))
            .on_action(cx.listener(|_, _: &FocusNext, window, cx| window.focus_next(cx)))
            .on_action(cx.listener(|_, _: &FocusPrevious, window, cx| window.focus_prev(cx)))
            .child(ribbon)
            .child(
                div()
                    .mx(-SLIP_EDGE)
                    .h(high)
                    .flex_none()
                    .child(self.editor.clone()),
            )
            .children(trouble)
            .child(self.foot(theme, cx))
            .opacity(solid(part, live));
        div()
            .size_full()
            .font_family(fonts::INTERFACE)
            .px(px(AROUND))
            .pt(px(ABOVE - self.way * (1. - part)))
            .child(unless(live, slip))
    }
}

/// What became of a thought, near the menu bar for a moment. It never takes the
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
        Ok(window) => cx.update(|cx| {
            cx.set_global(LastTold(window));
            ready::no_system_shadow();
        }),
        Err(error) => log::error!("couldn't say that a thought was saved: {error}"),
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
            .child(button("open-thought", "Open", theme).on_click(cx.listener(
                |this, _, window, cx| {
                    let path = this.path.clone();
                    window.remove_window();
                    cx.defer(move |cx| ready::open(Some(path), cx));
                },
            )))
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
