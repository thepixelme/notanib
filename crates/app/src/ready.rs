//! notanib while its window is closed: the shortcut that works in every
//! program, the nib in the menu bar or beside the clock, and the way back to the
//! window.
//!
//! Nothing here runs until the system says that a key or the menu was pressed.

use crate::config::{Paths, Settings, State};
use crate::open_desk;
use crate::workspace::{NewNote, QuickNote, Workspace, slip};
use gpui::{Action, App, Context, Window, WindowHandle};
use std::path::PathBuf;

/// notanib's window, if it is open.
pub fn desk(cx: &App) -> Option<WindowHandle<Workspace>> {
    cx.windows()
        .into_iter()
        .find_map(|window| window.downcast::<Workspace>())
}

/// Brings the window to the front, with a note if one is asked for.
pub fn open(note: Option<PathBuf>, cx: &mut App) {
    match (desk(cx), note) {
        (Some(desk), note) => {
            let _ = desk.update(cx, |desk, window, cx| {
                window.activate_window();
                if let Some(note) = note {
                    desk.open_note(&note, window, cx);
                }
            });
            cx.activate(true);
        }
        (None, note) => open_desk(note, None, cx),
    }
}

/// Has the window do something, and opens it first if it is closed.
pub fn have_it(action: Box<dyn Action>, cx: &mut App) {
    let Some(desk) = desk(cx) else {
        return open_desk(None, Some(action), cx);
    };
    let _ = desk.update(cx, |_, window, cx| {
        window.activate_window();
        window.dispatch_action(action, cx);
    });
    cx.activate(true);
}

/// Hangs a Quick Note over whatever is on screen.
pub fn quick_note(cx: &mut App) {
    // Not in the middle of what the window is doing.
    cx.defer(|cx| {
        let desk = desk(cx).and_then(|desk| desk.update(cx, |desk, _, _| desk.for_slip()).ok());
        let (folders, wanted) = desk.unwrap_or_else(|| {
            let paths = cx.try_global::<Paths>().cloned();
            let paths = paths.unwrap_or_else(Paths::find);
            let state = State::load(&paths);
            let settings = Settings::load(&paths).unwrap_or_default();
            cx.set_global(settings.formats());
            (
                slip::folders(&state),
                slip::Wanted::new(&paths, &state, &settings),
            )
        });
        if folders.is_empty() {
            // It asks where they should be, or says what is missing.
            have_it(Box::new(NewNote), cx);
        } else {
            slip::hang(folders, wanted, cx);
        }
    });
}

/// What everything that has no window yet is told to do.
pub fn listen(cx: &mut App) {
    cx.on_action(|_: &QuickNote, cx| quick_note(cx));
}

#[cfg(not(target_os = "macos"))]
pub use elsewhere::*;
#[cfg(target_os = "macos")]
pub use mac::*;

#[cfg(windows)]
mod windows;

#[cfg(not(target_os = "macos"))]
mod elsewhere {
    #[cfg(windows)]
    pub use super::windows::{follow_shortcuts, no_system_shadow, stay, wait_or_not};

    // Linux comes later. There notanib ends with its window.
    #[cfg(not(windows))]
    pub fn stay(_: &mut gpui::App) {}
    #[cfg(not(windows))]
    pub fn follow_shortcuts(_: &mut gpui::App) {}
    pub fn tell_readers_about_panels() {}
    #[cfg(not(windows))]
    pub fn no_system_shadow() {}
}

#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use crate::icons;
    use crate::shortcuts::{Keys, Shortcuts};
    use crate::workspace::OpenSettings;
    use futures::StreamExt;
    use futures::channel::mpsc;
    use global_hotkey::hotkey::{Code, HotKey, Modifiers};
    use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
    use gpui::{ActivationPolicy, Global, QuitMode};
    use std::sync::Arc;
    use tray_icon::menu::accelerator::Accelerator;
    use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

    struct Ready {
        keys: GlobalHotKeyManager,
        now: Option<HotKey>,
        /// Another program has the keys.
        taken: bool,
        quick_note: MenuItem,
        _icon: TrayIcon,
    }

    impl Global for Ready {}

    enum Asked {
        QuickNote,
        Item(String),
    }

    /// Puts the nib in the menu bar. Only once it is there does the app outlive
    /// its window, or nobody could tell that it runs, or make it stop.
    pub fn stay(cx: &mut App) {
        let ready = match make(cx) {
            Ok(ready) => ready,
            Err(error) => {
                log::error!("can't be in the menu bar: {error}");
                return;
            }
        };
        cx.set_global(ready);
        follow_shortcuts(cx);
        cx.set_quit_mode(QuitMode::Explicit);
        cx.on_window_closed(|cx, _| {
            if desk(cx).is_none() {
                // Out of the Dock and the list of programs, in the menu bar only.
                cx.set_activation_policy(ActivationPolicy::Accessory);
            }
        })
        .detach();

        let (ask, mut asked) = mpsc::unbounded();
        GlobalHotKeyEvent::set_event_handler(Some({
            let ask = ask.clone();
            move |event: GlobalHotKeyEvent| {
                if event.state() == HotKeyState::Pressed {
                    let _ = ask.unbounded_send(Asked::QuickNote);
                }
            }
        }));
        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            let _ = ask.unbounded_send(Asked::Item(event.id.0));
        })));
        cx.spawn(async move |cx| {
            while let Some(asked) = asked.next().await {
                cx.update(|cx| match asked {
                    Asked::QuickNote => quick_note(cx),
                    Asked::Item(id) => match id.as_str() {
                        "quick-note" => quick_note(cx),
                        "open" => open(None, cx),
                        "settings" => have_it(Box::new(OpenSettings), cx),
                        "quit" => crate::quit(cx),
                        _ => {}
                    },
                });
            }
        })
        .detach();
    }

    fn make(cx: &App) -> Result<Ready, Box<dyn std::error::Error>> {
        let item = |id: &str, name: &str| MenuItem::with_id(id, name, true, None);
        let quick_note = item("quick-note", "Quick Note");
        let quit = item("quit", "Quit notanib");
        let q = Accelerator::new(Modifiers::META, Code::KeyQ);
        quit.set_accelerator(Some(q))?;
        let menu = Menu::with_items(&[
            &quick_note,
            &PredefinedMenuItem::separator(),
            &item("open", "Open notanib"),
            &item("settings", "Settings\u{2026}"),
            &PredefinedMenuItem::separator(),
            &quit,
        ])?;
        let image = cx
            .svg_renderer()
            .render_single_frame(icons::MENU_BAR.as_bytes(), 1.)?;
        let size = image.size(0);
        let (wide, high) = (u32::from(size.width), u32::from(size.height));
        let pixels = image.as_bytes(0).unwrap_or_default().to_vec();
        let icon = TrayIconBuilder::new()
            .with_icon_templated(Icon::from_rgba_with_scale(pixels, wide, high, 2.)?)
            // The system colours it for the menu bar it is on.
            .with_tooltip("notanib")
            .with_menu(Box::new(menu))
            .build()?;
        Ok(Ready {
            keys: GlobalHotKeyManager::new()?,
            now: None,
            taken: false,
            quick_note,
            _icon: icon,
        })
    }

    /// Asks the system for the keys that Quick Note has now.
    pub fn follow_shortcuts(cx: &mut App) {
        let shortcuts = Shortcuts::get(cx);
        let Some(keys) = cx
            .has_global::<Ready>()
            .then(|| shortcuts.keys("quick-note"))
        else {
            return;
        };
        let first = keys.first();
        let wanted = first.and_then(for_system);
        let ready = cx.global_mut::<Ready>();
        if ready.now == wanted && !ready.taken {
            return;
        }
        if let Some(before) = ready.now.take() {
            let _ = ready.keys.unregister(before);
        }
        ready.taken = false;
        if let Some(wanted) = wanted {
            match ready.keys.register(wanted) {
                Ok(()) => ready.now = Some(wanted),
                Err(error) => {
                    log::warn!("the shortcut for Quick Note: {error}");
                    ready.taken = true;
                    let shown = first.map(Keys::shown).unwrap_or_default();
                    // The window may be what asked.
                    cx.defer(move |cx| {
                        if let Some(desk) = desk(cx) {
                            let _ = desk.update(cx, |desk, _, cx| desk.keys_taken(&shown, cx));
                        }
                    });
                }
            }
        }
        let shown = wanted.map(|keys| Accelerator::new(keys.mods, keys.key));
        let _ = cx.global::<Ready>().quick_note.set_accelerator(shown);
    }

    /// The system knows a key by its place on the keyboard, as a US one has it.
    fn for_system(keys: &Keys) -> Option<HotKey> {
        let (held, key) = keys.parts();
        let mut mods = Modifiers::empty();
        for (is_held, one) in [
            (held.control, Modifiers::CONTROL),
            (held.alt, Modifiers::ALT),
            (held.shift, Modifiers::SHIFT),
            (held.platform, Modifiers::META),
        ] {
            mods.set(one, is_held);
        }
        let mut letters = key.chars();
        let code = match (letters.next()?, letters.next()) {
            (letter @ 'a'..='z', None) => format!("Key{}", letter.to_ascii_uppercase()),
            (digit @ '0'..='9', None) => format!("Digit{digit}"),
            ('f', Some('0'..='9')) => key.to_uppercase(),
            _ => match key {
                "space" => "Space",
                "enter" => "Enter",
                "tab" => "Tab",
                "backspace" => "Backspace",
                "delete" => "Delete",
                "home" => "Home",
                "end" => "End",
                "pageup" => "PageUp",
                "pagedown" => "PageDown",
                "up" => "ArrowUp",
                "down" => "ArrowDown",
                "left" => "ArrowLeft",
                "right" => "ArrowRight",
                "," => "Comma",
                "." => "Period",
                "/" => "Slash",
                ";" => "Semicolon",
                "'" => "Quote",
                "[" => "BracketLeft",
                "]" => "BracketRight",
                "\\" => "Backslash",
                "-" => "Minus",
                "=" => "Equal",
                "`" => "Backquote",
                _ => return None,
            }
            .to_owned(),
        };
        Some(HotKey::new(Some(mods), code.parse::<Code>().ok()?))
    }

    /// The same for a Quick Note as for the window. See
    /// `tell_readers_about_focus`.
    #[expect(unsafe_code)]
    pub fn tell_readers_about_panels() {
        static ONCE: std::sync::Once = std::sync::Once::new();
        // SAFETY: the class exists once a panel is open, it is a kind of
        // NSWindow, and this code is never unloaded.
        ONCE.call_once(|| unsafe {
            accesskit_macos::add_focus_forwarder_to_window_class("GPUIPanel");
        });
    }

    /// Our small windows draw their own shadow. The system's is made once from
    /// how a window looked, and would stay behind as the paper moves.
    #[expect(unsafe_code)]
    pub fn no_system_shadow() {
        use std::ffi::{CStr, c_char, c_void};

        #[link(name = "objc")]
        #[link(name = "AppKit", kind = "framework")]
        unsafe extern "C" {
            fn objc_getClass(name: *const c_char) -> *mut c_void;
            fn object_getClass(object: *mut c_void) -> *mut c_void;
            fn sel_registerName(name: *const c_char) -> *mut c_void;
            fn objc_msgSend();
        }
        type Send = unsafe extern "C" fn();
        type Get = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void;
        type Count = unsafe extern "C" fn(*mut c_void, *mut c_void) -> usize;
        type At = unsafe extern "C" fn(*mut c_void, *mut c_void, usize) -> *mut c_void;
        type Set = unsafe extern "C" fn(*mut c_void, *mut c_void, u8);

        // SAFETY: on the main thread, like all of GPUI's callbacks. The methods
        // are as old as AppKit and are called with the types it declares: an
        // object, NSUInteger and BOOL, one byte. The array keeps its windows
        // while they are looked at, and a missing object answers with zero.
        unsafe {
            let name = |name: &CStr| sel_registerName(name.as_ptr());
            let get = std::mem::transmute::<Send, Get>(objc_msgSend);
            let count = std::mem::transmute::<Send, Count>(objc_msgSend);
            let at = std::mem::transmute::<Send, At>(objc_msgSend);
            let set = std::mem::transmute::<Send, Set>(objc_msgSend);
            let app = get(
                objc_getClass(c"NSApplication".as_ptr()),
                name(c"sharedApplication"),
            );
            let windows = get(app, name(c"windows"));
            let panel = objc_getClass(c"GPUIPanel".as_ptr());
            for ix in 0..count(windows, name(c"count")) {
                let window = at(windows, name(c"objectAtIndex:"), ix);
                if object_getClass(window) == panel {
                    set(window, name(c"setHasShadow:"), 0);
                }
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn every_key_there_is_has_a_place_on_the_keyboard() {
            let keys = |text: &str| for_system(&Keys::parse(text).unwrap());
            let shown = |text: &str| keys(text).unwrap().into_string();
            assert_eq!(shown("ctrl+shift+n"), "shift+control+KeyN");
            assert_eq!(shown("main+alt+f12"), "alt+meta+F12");
            for key in ["1", "space", "enter", "up", "/", "`", "pagedown"] {
                assert!(keys(&format!("ctrl+{key}")).is_some(), "{key}");
            }
            assert!(keys("ctrl+é").is_none());
        }
    }
}

/// Closes a tab, if there are several, and else the window.
pub fn close_tab(cx: &mut App) {
    cx.defer(|cx| {
        let closed = cx.active_window().and_then(|window| {
            let window = window.downcast::<Workspace>()?;
            let close = |desk: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>| {
                desk.close_tab(window, cx)
            };
            window.update(cx, close).ok()
        });
        if closed != Some(true) {
            close_front(cx);
        }
    });
}

/// Closes a window as its button does. The app stays in the menu bar, or beside
/// the clock.
pub fn close_front(cx: &mut App) {
    cx.defer(|cx| {
        let Some(window) = cx.active_window() else {
            return;
        };
        let _ = window.update(cx, |root, window, cx| {
            let may = match root.downcast::<Workspace>() {
                Ok(desk) => desk.update(cx, |desk, cx| desk.closing(window, cx)),
                Err(root) => match root.downcast::<slip::Slip>() {
                    Ok(slip) => {
                        slip.update(cx, |slip, cx| slip.put_away(window, cx));
                        false
                    }
                    Err(_) => true,
                },
            };
            if may {
                window.remove_window();
            }
        });
    });
}
