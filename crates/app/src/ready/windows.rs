//! Beside the clock on Windows: the nib with its menu, and the keys that work in
//! every program. One hidden window hears of both. The functions are declared
//! here by hand, as no library of ours has them.

#![expect(unsafe_code)]

use super::*;
use crate::icons;
use crate::registry;
use crate::shortcuts::{Keys, Shortcuts};
use crate::workspace::OpenSettings;
use futures::StreamExt;
use futures::channel::mpsc::{self, UnboundedSender};
use gpui::{
    Global, QuitMode, SystemNotification, SystemNotificationAction, SystemNotificationResponse,
};
use std::cell::RefCell;
use std::ffi::c_void;
use std::io;
use std::ptr;

type Handle = *mut c_void;
type Procedure = unsafe extern "system" fn(Handle, u32, usize, isize) -> isize;

#[repr(C)]
struct WindowClass {
    style: u32,
    procedure: Procedure,
    class_extra: i32,
    window_extra: i32,
    instance: Handle,
    icon: Handle,
    cursor: Handle,
    background: Handle,
    menu: *const u16,
    name: *const u16,
}

/// NOTIFYICONDATAW, as it is since Windows Vista.
#[repr(C)]
struct IconData {
    size: u32,
    window: Handle,
    id: u32,
    flags: u32,
    message: u32,
    icon: Handle,
    tip: [u16; 128],
    state: u32,
    state_mask: u32,
    info: [u16; 256],
    version: u32,
    info_title: [u16; 64],
    info_flags: u32,
    guid: [u32; 4],
    balloon_icon: Handle,
}

#[link(name = "user32")]
unsafe extern "system" {
    fn RegisterClassW(class: *const WindowClass) -> u16;
    fn CreateWindowExW(
        more: u32,
        class: *const u16,
        name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: Handle,
        menu: Handle,
        instance: Handle,
        with: *const c_void,
    ) -> Handle;
    fn DefWindowProcW(window: Handle, message: u32, w: usize, l: isize) -> isize;
    fn PostMessageW(window: Handle, message: u32, w: usize, l: isize) -> i32;
    fn RegisterWindowMessageW(name: *const u16) -> u32;
    fn RegisterHotKey(window: Handle, id: i32, held: u32, key: u32) -> i32;
    fn UnregisterHotKey(window: Handle, id: i32) -> i32;
    fn VkKeyScanW(letter: u16) -> i16;
    fn SetForegroundWindow(window: Handle) -> i32;
    fn FindWindowW(class: *const u16, name: *const u16) -> Handle;
    fn GetDpiForWindow(window: Handle) -> u32;
    fn GetSystemMetricsForDpi(which: i32, dpi: u32) -> i32;
    fn CreatePopupMenu() -> Handle;
    fn AppendMenuW(menu: Handle, flags: u32, id: usize, name: *const u16) -> i32;
    fn TrackPopupMenu(
        menu: Handle,
        flags: u32,
        x: i32,
        y: i32,
        reserved: i32,
        window: Handle,
        within: *const c_void,
    ) -> i32;
    fn DestroyMenu(menu: Handle) -> i32;
    fn CreateIcon(
        instance: Handle,
        width: i32,
        height: i32,
        planes: u8,
        bits: u8,
        mask: *const u8,
        colors: *const u8,
    ) -> Handle;
    fn DestroyIcon(icon: Handle) -> i32;
    fn FindWindowExW(within: Handle, after: Handle, class: *const u16, name: *const u16) -> Handle;
    fn GetWindowThreadProcessId(window: Handle, process: *mut u32) -> u32;
    fn GetWindowLongPtrW(window: Handle, which: i32) -> isize;
    fn SetWindowLongPtrW(window: Handle, which: i32, to: isize) -> isize;
    fn GetClientRect(window: Handle, sides: *mut [i32; 4]) -> i32;
    fn ClientToScreen(window: Handle, point: *mut [i32; 2]) -> i32;
    fn SetWindowPos(
        window: Handle,
        after: Handle,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        flags: u32,
    ) -> i32;
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn Shell_NotifyIconW(what: u32, data: *const IconData) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> Handle;
    fn GetCurrentThreadId() -> u32;
}

const HOT_KEY: u32 = 0x0312;
const CONTEXT_MENU: u32 = 0x007b;
const SETTING_CHANGE: u32 = 0x001a;
const DISPLAY_CHANGE: u32 = 0x007e;
/// What the nib says is sent as this.
const NIB: u32 = 0x8001;
const SELECT: u32 = 0x0400;
const KEY_SELECT: u32 = 0x0401;

const ALT: u32 = 1;
const CTRL: u32 = 2;
const SHIFT: u32 = 4;
const WIN: u32 = 8;
/// Held down, they ask once.
const NO_REPEAT: u32 = 0x4000;

/// What GPUI calls all of its windows.
const CLASS: &str = "Zed::Window";
const IDENTITY: &str = "com.notanib.notanib";
const NOTICE: &str = "still-ready";
const TURN_OFF: &str = "turn-off";
const PICTURE: &[u8] =
    include_bytes!("../../../../assets/icon/notanib.xcassets/AppIcon.appiconset/icon_128x128.png");

enum Asked {
    QuickNote,
    Open,
    Settings,
    Exit,
    /// The taskbar is new, or looks another way.
    Look,
}

/// What the hidden window needs while the app is busy elsewhere.
struct Hears {
    ask: UnboundedSender<Asked>,
    taskbar_is_new: u32,
    /// The keys for Quick Note, as its menu shows them.
    keys: String,
}

thread_local! {
    static HEARS: RefCell<Option<Hears>> = const { RefCell::new(None) };
}

struct Ready {
    window: Handle,
    /// Set when notanib outlives its window.
    icon: Option<Handle>,
    now: Option<(u32, u32)>,
    /// Another program has the keys.
    taken: bool,
}

impl Global for Ready {}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Has notanib beside the clock, unless Settings says otherwise.
pub fn stay(cx: &mut App) {
    let (ask, mut asked) = mpsc::unbounded();
    let window = match hidden_window(ask) {
        Ok(window) => window,
        Err(error) => {
            log::error!("can't be beside the clock: {error}");
            return;
        }
    };
    cx.set_global(Ready {
        window,
        icon: None,
        now: None,
        taken: false,
    });
    cx.on_window_closed(|cx, _| {
        if desk(cx).is_none() && waits(cx) {
            tell_once(cx);
        }
    })
    .detach();
    cx.on_system_notification_response(answered);
    // Or it stays there until the pointer comes by.
    cx.on_app_quit(|cx| {
        take_away(cx);
        async {}
    })
    .detach();
    cx.spawn(async move |cx| {
        while let Some(asked) = asked.next().await {
            cx.update(|cx| match asked {
                Asked::QuickNote => quick_note(cx),
                Asked::Open => open(None, cx),
                Asked::Settings => have_it(Box::new(OpenSettings), cx),
                Asked::Exit => crate::quit(cx),
                Asked::Look => {
                    if waits(cx) {
                        put_icon(cx);
                    }
                }
            });
        }
    })
    .detach();
    let settings = Settings::load(&paths(cx)).unwrap_or_default();
    wait_or_not(settings.keep_quick_note_ready, cx);
}

fn paths(cx: &App) -> Paths {
    let paths = cx.try_global::<Paths>().cloned();
    paths.unwrap_or_else(Paths::find)
}

/// notanib outlives its window now.
fn waits(cx: &App) -> bool {
    let ready = cx.try_global::<Ready>();
    ready.is_some_and(|ready| ready.icon.is_some())
}

/// Waits beside the clock or not, as Settings says.
pub fn wait_or_not(wanted: bool, cx: &mut App) {
    if !cx.has_global::<Ready>() || wanted == waits(cx) {
        return;
    }
    if wanted {
        put_icon(cx);
        if !waits(cx) {
            return;
        }
        cx.set_quit_mode(QuitMode::Explicit);
        follow_shortcuts(cx);
    } else {
        take_away(cx);
        cx.set_quit_mode(QuitMode::LastWindowClosed);
        if cx.windows().is_empty() {
            cx.quit();
        }
    }
}

fn take_away(cx: &mut App) {
    let ready = cx.global_mut::<Ready>();
    ready.let_keys_go();
    if let Some(icon) = ready.icon.take() {
        const DELETE: u32 = 2;
        let data = IconData::new(ready.window, ptr::null_mut());
        // SAFETY: the data says its own size, and is only read. The icon is ours,
        // and nothing shows it any more.
        unsafe {
            Shell_NotifyIconW(DELETE, &data);
            DestroyIcon(icon);
        }
    }
}

impl Ready {
    fn let_keys_go(&mut self) {
        self.taken = false;
        if self.now.take().is_some() {
            // SAFETY: the window is ours and lasts as long as the app.
            unsafe { UnregisterHotKey(self.window, 1) };
        }
    }
}

/// Asks Windows for the keys that Quick Note has now.
pub fn follow_shortcuts(cx: &mut App) {
    if !waits(cx) {
        return;
    }
    let shortcuts = Shortcuts::get(cx);
    let keys = shortcuts.keys("quick-note");
    let first = keys.first();
    let wanted = first.and_then(for_system);
    let shown = first.map(Keys::shown).unwrap_or_default();
    let ready = cx.global_mut::<Ready>();
    if ready.now == wanted && !ready.taken {
        return;
    }
    ready.let_keys_go();
    if let Some((held, key)) = wanted {
        // SAFETY: the window is ours, and it is this thread's.
        let done = unsafe { RegisterHotKey(ready.window, 1, held | NO_REPEAT, key) };
        if done != 0 {
            ready.now = wanted;
        } else {
            let error = io::Error::last_os_error();
            log::warn!("the shortcut for Quick Note: {error}");
            ready.taken = true;
            let shown = shown.clone();
            // The window may be what asked.
            cx.defer(move |cx| {
                if let Some(desk) = desk(cx) {
                    let _ = desk.update(cx, |desk, _, cx| desk.keys_taken(&shown, cx));
                }
            });
        }
    }
    let works = cx.global::<Ready>().now.is_some();
    HEARS.with_borrow_mut(|hears| {
        if let Some(hears) = hears {
            hears.keys = if works { shown } else { String::new() };
        }
    });
}

/// Windows knows a key by its number. Which one has a sign on it goes by the
/// keyboard.
fn for_system(keys: &Keys) -> Option<(u32, u32)> {
    let (held, key) = keys.parts();
    let mut mods = 0;
    for (is_held, one) in [
        (held.control, CTRL),
        (held.alt, ALT),
        (held.shift, SHIFT),
        (held.platform, WIN),
    ] {
        mods |= if is_held { one } else { 0 };
    }
    let mut letters = key.chars();
    let code = match (letters.next()?, letters.next()) {
        (one @ ('a'..='z' | '0'..='9'), None) => u32::from(one.to_ascii_uppercase()),
        ('f', Some('0'..='9')) => match key[1..].parse() {
            Ok(number @ 1..=24) => 0x6f + number,
            _ => return None,
        },
        (sign, None) if sign.is_ascii_punctuation() => {
            // SAFETY: it takes a letter and touches no memory of ours.
            let found = unsafe { VkKeyScanW(sign as u16) };
            // One that needs Shift or more can't be pressed as it is.
            u32::try_from(found).ok().filter(|key| *key < 0x100)?
        }
        _ => match key {
            "backspace" => 0x08,
            "tab" => 0x09,
            "enter" => 0x0d,
            "space" => 0x20,
            "pageup" => 0x21,
            "pagedown" => 0x22,
            "end" => 0x23,
            "home" => 0x24,
            "left" => 0x25,
            "up" => 0x26,
            "right" => 0x27,
            "down" => 0x28,
            "delete" => 0x2e,
            _ => return None,
        },
    };
    Some((mods, code))
}

fn hidden_window(ask: UnboundedSender<Asked>) -> io::Result<Handle> {
    const TOOL: u32 = 0x80;
    const POPUP: u32 = 0x8000_0000;
    let name = wide("notanib beside the clock");
    let new = wide("TaskbarCreated");
    // SAFETY: the names end with a zero and are only read. The class is copied,
    // and `hear` lives as long as the program. The window is never shown.
    let window = unsafe {
        let class = WindowClass {
            style: 0,
            procedure: hear,
            class_extra: 0,
            window_extra: 0,
            instance: GetModuleHandleW(ptr::null()),
            icon: ptr::null_mut(),
            cursor: ptr::null_mut(),
            background: ptr::null_mut(),
            menu: ptr::null(),
            name: name.as_ptr(),
        };
        if RegisterClassW(&class) == 0 {
            return Err(io::Error::last_os_error());
        }
        HEARS.set(Some(Hears {
            ask,
            taskbar_is_new: RegisterWindowMessageW(new.as_ptr()),
            keys: String::new(),
        }));
        // Not one for messages alone, which isn't told of a new taskbar.
        CreateWindowExW(
            TOOL,
            name.as_ptr(),
            name.as_ptr(),
            POPUP,
            0,
            0,
            0,
            0,
            ptr::null_mut(),
            ptr::null_mut(),
            class.instance,
            ptr::null(),
        )
    };
    if window.is_null() {
        return Err(io::Error::last_os_error());
    }
    Ok(window)
}

fn ask(what: Asked) {
    HEARS.with_borrow(|hears| {
        if let Some(hears) = hears {
            let _ = hears.ask.unbounded_send(what);
        }
    });
}

/// Windows calls this, maybe in the middle of something. So it only passes on
/// what it hears, except that the menu has to be shown from here.
unsafe extern "system" fn hear(window: Handle, message: u32, w: usize, l: isize) -> isize {
    match message {
        HOT_KEY => ask(Asked::QuickNote),
        NIB => match l as u32 & 0xffff {
            SELECT | KEY_SELECT => ask(Asked::Open),
            CONTEXT_MENU => {
                let x = i32::from(w as u16 as i16);
                let y = i32::from((w >> 16) as u16 as i16);
                show_menu(window, x, y);
            }
            _ => {}
        },
        SETTING_CHANGE | DISPLAY_CHANGE => ask(Asked::Look),
        _ => {
            let is_new = HEARS.with_borrow(|hears| {
                let hears = hears.as_ref();
                hears.is_some_and(|hears| hears.taskbar_is_new == message)
            });
            if is_new && message != 0 {
                ask(Asked::Look);
            }
            // SAFETY: what Windows sent goes on as it came.
            return unsafe { DefWindowProcW(window, message, w, l) };
        }
    }
    0
}

fn show_menu(window: Handle, x: i32, y: i32) {
    const LINE: u32 = 0x800;
    const RETURNS_IT: u32 = 0x100;
    const EITHER_BUTTON: u32 = 0x2;
    const UPWARDS: u32 = 0x20;
    let keys = HEARS.with_borrow(|hears| {
        let hears = hears.as_ref();
        hears.map(|hears| hears.keys.clone()).unwrap_or_default()
    });
    let quick_note = match keys.as_str() {
        "" => "&Quick Note".to_owned(),
        keys => format!("&Quick Note\t{keys}"),
    };
    let items = [
        (1, quick_note.as_str()),
        (0, ""),
        (2, "&Open notanib"),
        (3, "&Settings\u{2026}"),
        (0, ""),
        (4, "E&xit"),
    ];
    // SAFETY: the window is ours. The names end with a zero and are copied, and
    // the menu is let go once it has closed.
    let chosen = unsafe {
        let menu = CreatePopupMenu();
        for (id, name) in items {
            let flags = if id == 0 { LINE } else { 0 };
            AppendMenuW(menu, flags, id, wide(name).as_ptr());
        }
        // Or a press elsewhere wouldn't close it.
        SetForegroundWindow(window);
        let flags = RETURNS_IT | EITHER_BUTTON | UPWARDS;
        let chosen = TrackPopupMenu(menu, flags, x, y, 0, window, ptr::null());
        PostMessageW(window, 0, 0, 0);
        DestroyMenu(menu);
        chosen
    };
    match chosen {
        1 => ask(Asked::QuickNote),
        2 => ask(Asked::Open),
        3 => ask(Asked::Settings),
        4 => ask(Asked::Exit),
        _ => {}
    }
}

impl IconData {
    fn new(window: Handle, icon: Handle) -> Self {
        const MESSAGE: u32 = 1;
        const ICON: u32 = 2;
        const TIP: u32 = 4;
        const SHOW_TIP: u32 = 0x80;
        let mut tip = [0; 128];
        for (to, from) in tip.iter_mut().zip("notanib".encode_utf16()) {
            *to = from;
        }
        Self {
            size: size_of::<Self>() as u32,
            window,
            id: 1,
            flags: MESSAGE | ICON | TIP | SHOW_TIP,
            message: NIB,
            icon,
            tip,
            state: 0,
            state_mask: 0,
            info: [0; 256],
            version: 4,
            info_title: [0; 64],
            info_flags: 0,
            guid: [0; 4],
            balloon_icon: ptr::null_mut(),
        }
    }
}

/// Puts the nib beside the clock, or changes it to go with the taskbar.
fn put_icon(cx: &mut App) {
    const ADD: u32 = 0;
    const MODIFY: u32 = 1;
    const SET_VERSION: u32 = 4;
    let Some(icon) = draw(cx) else {
        log::error!("can't draw the nib");
        return;
    };
    let ready = cx.global_mut::<Ready>();
    let data = IconData::new(ready.window, icon);
    // SAFETY: the data says its own size, and is only read. Windows copies the
    // icon, and the one before is ours to let go.
    unsafe {
        let there = Shell_NotifyIconW(MODIFY, &data) != 0;
        if !there && Shell_NotifyIconW(ADD, &data) == 0 {
            log::error!("the taskbar doesn't take the nib");
            DestroyIcon(icon);
            return;
        }
        Shell_NotifyIconW(SET_VERSION, &data);
        if let Some(before) = ready.icon.replace(icon) {
            DestroyIcon(before);
        }
    }
}

/// The nib as large as the taskbar has them, dark on a light one.
fn draw(cx: &App) -> Option<Handle> {
    const SMALL_ICON: i32 = 49;
    const LOOK: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
    let light =
        registry::read(LOOK, "SystemUsesLightTheme").is_some_and(|it| it.first() == Some(&1));
    let taskbar = wide("Shell_TrayWnd");
    // SAFETY: the name ends with a zero. No taskbar has no resolution, which is
    // zero.
    let side = unsafe {
        let dpi = GetDpiForWindow(FindWindowW(taskbar.as_ptr(), ptr::null()));
        GetSystemMetricsForDpi(SMALL_ICON, dpi.max(96))
    };
    let svg = icons::MENU_BAR.as_bytes();
    // At a scale of one it is drawn twice as large as it says it is, 18.
    let image = cx
        .svg_renderer()
        .render_single_frame(svg, side as f32 / 36.);
    let image = image.ok()?;
    let size = image.size(0);
    let (width, height) = (i32::from(size.width), i32::from(size.height));
    let shade = if light { 0x1c } else { 0xff };
    let pixels = image.as_bytes(0)?.as_chunks::<4>().0.iter();
    let pixels: Vec<u8> = pixels
        .flat_map(|pixel| [shade, shade, shade, pixel[3]])
        .collect();
    // One bit a pixel, in rows of whole words. The other picture has it all.
    let mask = vec![0_u8; usize::try_from((width + 15) / 16 * 2 * height).ok()?];
    // SAFETY: both pictures are as large as Windows is told, and are copied.
    let icon = unsafe {
        CreateIcon(
            GetModuleHandleW(ptr::null()),
            width,
            height,
            1,
            32,
            mask.as_ptr(),
            pixels.as_ptr(),
        )
    };
    (!icon.is_null()).then_some(icon)
}

/// Our small windows draw their own shadow. Windows takes them for ones with a
/// frame, and would put another around all of the empty room beside the paper.
///
/// Not for use while the app is borrowed: Windows tells GPUI at once.
pub fn no_system_shadow() {
    const STYLE: i32 = -16;
    const MORE: i32 = -20;
    const FRAME: isize = 0x00cf_0000;
    const BARE: isize = 0x8000_0000;
    const TOOL: isize = 0x80;
    // The order and the keyboard stay as they are, and the frame is looked at again.
    const ONLY_THE_FRAME: u32 = 0x4 | 0x10 | 0x20;
    let class = wide(CLASS);
    let mut window = ptr::null_mut();
    loop {
        // SAFETY: the name ends with a zero, and what is written to is as large as
        // Windows expects. A window that is gone makes the calls fail, no more, and
        // only those of this thread are changed.
        unsafe {
            window = FindWindowExW(ptr::null_mut(), window, class.as_ptr(), ptr::null());
            if window.is_null() {
                return;
            }
            let ours = GetWindowThreadProcessId(window, ptr::null_mut()) == GetCurrentThreadId();
            let style = GetWindowLongPtrW(window, STYLE);
            let small = GetWindowLongPtrW(window, MORE) & TOOL != 0;
            if !ours || !small || style & BARE != 0 {
                continue;
            }
            // What is drawn on stays where it is, without the frame around it.
            let (mut sides, mut at) = ([0; 4], [0; 2]);
            if GetClientRect(window, &mut sides) == 0 || ClientToScreen(window, &mut at) == 0 {
                continue;
            }
            SetWindowLongPtrW(window, STYLE, style & !FRAME | BARE);
            let [_, _, width, height] = sides;
            let [x, y] = at;
            SetWindowPos(window, ptr::null_mut(), x, y, width, height, ONLY_THE_FRAME);
        }
    }
}

/// The first time the window closes, Windows says that notanib is still there.
fn tell_once(cx: &mut App) {
    let paths = paths(cx);
    let mut state = State::load(&paths);
    if state.told_of_clock {
        return;
    }
    state.told_of_clock = true;
    if let Err(error) = state.save(&paths) {
        log::warn!("will say again that Quick Note is ready: {error}");
    }
    let keys = HEARS.with_borrow(|hears| {
        let hears = hears.as_ref();
        hears.map(|hears| hears.keys.clone()).unwrap_or_default()
    });
    let press = match keys.as_str() {
        "" => String::new(),
        keys => format!("Press {keys} over any program. "),
    };
    cx.set_app_identity(IDENTITY, "notanib");
    // Beside the name in the notice. It has to be a file.
    let picture = paths.state.with_file_name("icon.png");
    let class = format!(r"Software\Classes\AppUserModelId\{IDENTITY}");
    let shown = std::fs::write(&picture, PICTURE)
        .and_then(|()| registry::write(&class, "IconUri", &picture.to_string_lossy()));
    if let Err(error) = shown {
        log::warn!("the notice has no picture: {error}");
    }
    let action = |id: &'static str, label: &'static str| SystemNotificationAction {
        id: id.into(),
        label: label.into(),
    };
    cx.show_system_notification(SystemNotification {
        tag: NOTICE.into(),
        title: "Quick Note is still ready".into(),
        body: format!("{press}You\u{2019}ll find notanib beside the clock.").into(),
        actions: vec![action(TURN_OFF, "Turn off"), action("ok", "OK")],
    });
}

fn answered(answer: SystemNotificationResponse, cx: &mut App) {
    if answer.tag != NOTICE {
        return;
    }
    match answer.action_id.as_deref() {
        // The notice itself was pressed.
        None => open(None, cx),
        Some(TURN_OFF) => stop_waiting(cx),
        Some(_) => {}
    }
}

/// The same as the switch in Settings, which shows it if the window is open.
fn stop_waiting(cx: &mut App) {
    if let Some(desk) = desk(cx) {
        let _ = desk.update(cx, |desk, window, cx| {
            desk.keep_quick_note_ready(false, window, cx);
        });
        return;
    }
    let paths = paths(cx);
    let mut settings = Settings::load(&paths).unwrap_or_default();
    settings.keep_quick_note_ready = false;
    if let Err(error) = settings.save(&paths) {
        log::error!("couldn't keep the choice about Quick Note: {error}");
    }
    wait_or_not(false, cx);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_knows_every_key_there_is() {
        let keys = |text: &str| for_system(&Keys::parse(text).unwrap());
        assert_eq!(keys("ctrl+shift+space"), Some((CTRL | SHIFT, 0x20)));
        assert_eq!(keys("ctrl+alt+f12"), Some((CTRL | ALT, 0x7b)));
        assert_eq!(keys("ctrl+7"), Some((CTRL, 0x37)));
        for key in ["n", "enter", "up", "pagedown", ","] {
            assert!(keys(&format!("ctrl+{key}")).is_some(), "{key}");
        }
        assert!(keys("ctrl+é").is_none());
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetWindowRect(window: Handle, sides: *mut [i32; 4]) -> i32;
        fn DestroyWindow(window: Handle) -> i32;
    }

    #[test]
    fn a_small_window_loses_its_frame_and_a_large_one_keeps_it() {
        let name = wide(CLASS);
        // SAFETY: as in `hidden_window`. They are never shown.
        let open = |more| unsafe {
            let window = CreateWindowExW(
                more,
                name.as_ptr(),
                name.as_ptr(),
                0,
                100,
                100,
                500,
                400,
                ptr::null_mut(),
                ptr::null_mut(),
                GetModuleHandleW(ptr::null()),
                ptr::null(),
            );
            assert!(!window.is_null());
            window
        };
        // How large it is with its frame, and without.
        let sizes = |window| unsafe {
            let (mut all, mut inside) = ([0; 4], [0; 4]);
            GetWindowRect(window, &mut all);
            GetClientRect(window, &mut inside);
            ([all[2] - all[0], all[3] - all[1]], [inside[2], inside[3]])
        };
        // SAFETY: as in `hidden_window`.
        unsafe {
            let class = WindowClass {
                style: 0,
                procedure: DefWindowProcW,
                class_extra: 0,
                window_extra: 0,
                instance: GetModuleHandleW(ptr::null()),
                icon: ptr::null_mut(),
                cursor: ptr::null_mut(),
                background: ptr::null_mut(),
                menu: ptr::null(),
                name: name.as_ptr(),
            };
            assert_ne!(RegisterClassW(&class), 0);
        }
        let (small, large) = (open(0x80), open(0));
        let before = [sizes(small), sizes(large)];
        assert_ne!(before[0].0, before[0].1, "it has no frame to lose");
        no_system_shadow();
        assert_eq!(sizes(small), (before[0].1, before[0].1));
        assert_eq!(sizes(large), before[1]);
        // SAFETY: both are ours, and of this thread.
        unsafe {
            DestroyWindow(small);
            DestroyWindow(large);
        }
    }

    #[test]
    fn what_windows_reads_is_as_large_as_it_thinks() {
        assert_eq!(size_of::<IconData>(), 976);
        assert_eq!(size_of::<WindowClass>(), 72);
    }
}
