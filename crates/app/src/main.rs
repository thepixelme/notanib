#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod alone;
mod at_login;
#[cfg(feature = "profiler")]
mod bench;
mod clipboard;
mod commands;
mod config;
mod contrast;
mod dates;
mod ease;
mod editor;
mod finder;
mod fonts;
mod formats;
mod glow;
mod icons;
mod keys;
mod motion;
mod open;
mod print;
mod ready;
#[cfg(windows)]
mod registry;
mod roots;
mod sheets;
mod shortcuts;
mod theme;
mod themes;
mod workspace;

use config::{Paths, Settings, State, Typography};
use gpui::{
    Action, App, AppContext, Bounds, Context, QuitMode, TitlebarOptions, Window, WindowBounds,
    WindowOptions, point, px, size,
};
use shortcuts::Shortcuts;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use themes::Themes;
use workspace::Workspace;
use workspace::slip::Slip;

/// The menu bar and the shortcut from anywhere can come a moment after the page.
const READY_AFTER: Duration = Duration::from_millis(250);

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    let open = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .map(|path| std::path::absolute(&path).unwrap_or(path));
    #[cfg(windows)]
    let alone = {
        let paths = Paths::find();
        let folder = paths.state.parent().unwrap_or(&paths.state);
        match alone::begin(folder, open.as_deref()) {
            Some(alone) => alone,
            None => return,
        }
    };

    let app = gpui_platform::application()
        .with_assets(fonts::Assets)
        // Until it is in the menu bar, or beside the clock.
        .with_quit_mode(QuitMode::LastWindowClosed);
    // Opened again while it runs, from the Dock or the Finder.
    app.on_reopen(|cx| ready::open(None, cx));
    app.run(move |cx| {
        fonts::load(cx);
        cx.set_reduce_motion(contrast::is_motion_reduced());
        cx.on_action(|_: &keys::Quit, cx| quit(cx));
        cx.on_action(|_: &keys::CloseTab, cx| ready::close_tab(cx));
        cx.on_action(|_: &keys::CloseWindow, cx| ready::close_front(cx));
        cx.on_action(|_: &keys::Hide, cx| cx.hide());
        cx.on_action(|_: &keys::HideOthers, cx| cx.hide_other_apps());
        cx.on_action(|_: &keys::ShowAll, cx| cx.unhide_other_apps());
        cx.on_action(|_: &keys::Minimize, cx| in_front(cx, Window::minimize_window));
        cx.on_action(|_: &keys::EnterFullScreen, cx| in_front(cx, Window::toggle_fullscreen));
        ready::listen(cx);
        #[cfg(windows)]
        alone.listen(cx);
        open_desk(open, None, cx);
        // Once the window has been drawn, which nobody should wait for.
        cx.spawn(async |cx| {
            cx.background_executor().timer(READY_AFTER).await;
            cx.update(ready::stay);
        })
        .detach();
    });
}

/// Opens notanib's window as it was left, and has it do something. The files are
/// read again: they may have changed since it was closed.
pub(crate) fn open_desk(open: Option<PathBuf>, then: Option<Box<dyn Action>>, cx: &mut App) {
    let started = Instant::now();
    let paths = Paths::find();
    let settings = Settings::load(&paths);
    let state = State::load(&paths);
    let mut themes = Themes::load(&paths.themes, state.theme.as_deref());
    themes.clearer = contrast::is_increased();
    // The system's own dialogs and window buttons go by this too.
    cx.set_window_appearance(state.appearance.chosen());
    let appearance = state.appearance.on(cx.window_appearance());
    cx.set_global(themes.at(appearance));
    let fallback = Settings::default();
    cx.set_global(Typography::new(
        settings.as_ref().unwrap_or(&fallback),
        state.zoom,
        cx.text_system(),
    ));
    cx.set_global(Shortcuts::load(&paths.shortcuts));
    keys::bind(cx);
    let paste = settings.as_ref().unwrap_or(&fallback).paste;
    cx.set_global(paste);
    cx.set_global(settings.as_ref().unwrap_or(&fallback).formats());
    cx.set_menus(keys::menus(&themes, &state, paste));
    cx.set_global(paths.clone());
    #[cfg(target_os = "macos")]
    cx.set_activation_policy(gpui::ActivationPolicy::Regular);
    let options = window_options(&state, cx);
    let opened = cx.open_window(options, move |window, cx| {
        let workspace =
            cx.new(|cx| Workspace::new(paths, settings, themes, state, open, window, cx));
        let weak = workspace.downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            weak.update(cx, |workspace, cx| workspace.closing(window, cx))
                .unwrap_or(true)
        });
        window.on_next_frame(move |_, _| {
            log::info!("first frame after {:?}", started.elapsed());
        });
        workspace
    });
    cx.spawn(async move |cx| match opened.await {
        Ok(window) => {
            #[cfg(target_os = "macos")]
            tell_readers_about_focus();
            // A window focused as it opens is focused before GPUI can
            // tell a screen reader, which then never hears of it.
            let _ = window.update(cx, |_, window, _| window.activate_window());
            if let Some(then) = then {
                let act = |_: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>| {
                    window.dispatch_action(then, cx);
                };
                let _ = window.update(cx, act);
            }
            #[cfg(feature = "profiler")]
            let started_first = !cx.update(|cx| cx.has_global::<Measured>());
            #[cfg(feature = "profiler")]
            cx.update(|cx| cx.set_global(Measured));
            #[cfg(feature = "profiler")]
            if let Ok(phrase) = std::env::var("NOTANIB_BENCH_FIND") {
                if let Ok(workspace) = window.entity(cx) {
                    bench::find(workspace, window.into(), &phrase, cx).await;
                }
            } else if let Ok(keys) = std::env::var("NOTANIB_BENCH_PRESS") {
                bench::press(window.into(), &keys, cx).await;
            } else if std::env::var_os("NOTANIB_BENCH_QUICK_NOTE").is_some() && started_first {
                bench::quick_note(cx).await;
            } else if std::env::var_os("NOTANIB_BENCH_WALK").is_some() {
                bench::walk(window.into(), cx).await;
            } else if let Ok(keys) = std::env::var("NOTANIB_BENCH_KEYS") {
                bench::type_into(window.into(), keys.parse().unwrap_or(0), cx).await;
            }
        }
        Err(error) => {
            log::error!("couldn't open a window: {error}");
            cx.update(|cx| cx.quit());
        }
    })
    .detach();
    cx.activate(true);
}

/// The first window has been opened. Only that one is measured.
#[cfg(feature = "profiler")]
struct Measured;

#[cfg(feature = "profiler")]
impl gpui::Global for Measured {}

/// Lets VoiceOver ask what has the keyboard. GPUI 0.3 answers on the window's
/// outer view and gives the keyboard to an inner one, so macOS never asks, and
/// is told only that it is "the window".
#[cfg(target_os = "macos")]
#[expect(unsafe_code)]
fn tell_readers_about_focus() {
    // The window may be opened again, and a second time would panic.
    static ONCE: std::sync::Once = std::sync::Once::new();
    // SAFETY: the class exists once a window is open, it is a kind of NSWindow,
    // and this code is part of the app itself, so it is never unloaded.
    ONCE.call_once(|| unsafe {
        accesskit_macos::add_focus_forwarder_to_window_class("GPUIWindow");
    });
}

fn in_front(cx: &mut App, act: fn(&Window)) {
    // The window is busy with the keys that asked for it.
    cx.defer(move |cx| {
        if let Some(window) = cx.active_window() {
            let _ = window.update(cx, |_, window, _| act(window));
        }
    });
}

/// Closes the window the way its button does, which saves first, and ends the app.
pub(crate) fn quit(cx: &mut App) {
    if may_quit(cx) {
        cx.quit();
    }
}

/// Saves everything. False if a window holds words that couldn't be kept.
pub(crate) fn may_quit(cx: &mut App) -> bool {
    let windows = cx.windows();
    let mut stay = false;
    for window in windows {
        let closed = window.update(cx, |root, window, cx| match root.downcast::<Workspace>() {
            Ok(desk) => desk.update(cx, |desk, cx| desk.closing(window, cx)),
            Err(root) => root
                .downcast::<Slip>()
                .map_or(true, |slip| slip.update(cx, Slip::may_go)),
        });
        stay |= !closed.unwrap_or(true);
    }
    !stay
}

fn window_options(state: &State, cx: &App) -> WindowOptions {
    let default = size(px(1200.), px(800.));
    let bounds = match state.window {
        // A display that is gone would leave the window out of reach.
        Some([x, y, width, height])
            if cx
                .displays()
                .iter()
                .any(|display| display.bounds().contains(&point(px(x + 40.), px(y + 10.)))) =>
        {
            Bounds::new(point(px(x), px(y)), size(px(width), px(height)))
        }
        _ => Bounds::centered(None, default, cx),
    };
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(420.), px(320.))),
        titlebar: Some(TitlebarOptions {
            title: Some("notanib".into()),
            // The paper runs to the top edge on a Mac and on Windows. On Linux
            // the system's own bar stays, with its buttons.
            appears_transparent: cfg!(any(target_os = "macos", windows)),
            traffic_light_position: cfg!(target_os = "macos").then(|| point(px(19.), px(18.))),
        }),
        app_id: Some("com.notanib.notanib".into()),
        app_owns_titlebar_drag: true,
        // Focused by main once it is open. See there.
        focus: false,
        ..WindowOptions::default()
    }
}
