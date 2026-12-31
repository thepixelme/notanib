//! Whether notanib opens when someone logs in. The system keeps that, and shows
//! it in its own settings, where it can be changed as well. So it is asked each
//! time and never written down here.

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum AtLogin {
    #[default]
    Closed,
    Opens,
    /// Asked for, and switched off in the system's settings.
    Blocked,
    /// This system has no way for an app to ask.
    Unknown,
}

#[cfg(test)]
pub use fake::*;
#[cfg(all(target_os = "macos", not(test)))]
pub use mac::*;
#[cfg(not(any(target_os = "macos", windows, test)))]
pub use nowhere::*;
#[cfg(all(windows, not(test)))]
pub use windows::*;

/// Linux comes later.
#[cfg(not(any(target_os = "macos", windows, test)))]
mod nowhere {
    use super::AtLogin;

    pub fn now() -> AtLogin {
        AtLogin::Unknown
    }

    pub fn set(_: bool) -> AtLogin {
        AtLogin::Unknown
    }

    pub fn show_system_settings() {}
}

/// Windows opens what is on its list, one line a program. Whoever switches it off
/// in Task Manager or in Settings leaves the line, and a mark in another place.
#[cfg(all(windows, not(test)))]
mod windows {
    use super::AtLogin;
    use crate::registry;
    use std::process::Command;

    const LIST: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const MARKS: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
    const NAME: &str = "notanib";

    pub fn now() -> AtLogin {
        if registry::read(LIST, NAME).is_none() {
            return AtLogin::Closed;
        }
        // An odd number is off.
        let mark = registry::read(MARKS, NAME);
        match mark.and_then(|mark| mark.first().copied()) {
            Some(mark) if mark % 2 == 1 => AtLogin::Blocked,
            _ => AtLogin::Opens,
        }
    }

    pub fn set(opens: bool) -> AtLogin {
        let done = if opens {
            std::env::current_exe().and_then(|program| {
                let line = format!("\"{}\"", program.display());
                registry::write(LIST, NAME, &line)
            })
        } else {
            registry::remove(LIST, NAME)
        };
        if let Err(error) = done {
            log::warn!("Windows refused to change what opens at login: {error}");
        }
        now()
    }

    /// The page where Windows lists what opens at login.
    pub fn show_system_settings() {
        let page = Command::new("explorer")
            .arg("ms-settings:startupapps")
            .spawn();
        if let Err(error) = page {
            log::warn!("can't show the settings of Windows: {error}");
        }
    }
}

/// Tests leave the computer they run on as it is.
#[cfg(test)]
pub mod fake {
    use super::AtLogin;
    use std::cell::Cell;

    thread_local! {
        static NOW: Cell<AtLogin> = const { Cell::new(AtLogin::Closed) };
        static REFUSES: Cell<bool> = const { Cell::new(false) };
    }

    pub fn now() -> AtLogin {
        NOW.get()
    }

    pub fn set(opens: bool) -> AtLogin {
        if !REFUSES.get() {
            elsewhere(if opens {
                AtLogin::Opens
            } else {
                AtLogin::Closed
            });
        }
        now()
    }

    /// Changed in the system's settings.
    pub fn elsewhere(to: AtLogin) {
        NOW.set(to);
    }

    pub fn refuse() {
        REFUSES.set(true);
    }

    pub fn show_system_settings() {}
}

#[cfg(all(target_os = "macos", not(test)))]
#[expect(unsafe_code)]
mod mac {
    use super::AtLogin;
    use std::ffi::{CStr, c_char, c_void};
    use std::ptr;

    type Object = *mut c_void;

    #[link(name = "objc")]
    #[link(name = "ServiceManagement", kind = "framework")]
    unsafe extern "C" {
        fn objc_getClass(name: *const c_char) -> Object;
        fn sel_registerName(name: *const c_char) -> Object;
        fn objc_msgSend();
        fn objc_autoreleasePoolPush() -> Object;
        fn objc_autoreleasePoolPop(pool: Object);
    }

    type Send = unsafe extern "C" fn();
    type Get = unsafe extern "C" fn(Object, Object) -> Object;
    type Count = unsafe extern "C" fn(Object, Object) -> isize;
    type Try = unsafe extern "C" fn(Object, Object, *mut Object) -> u8;

    /// SMAppService, or nothing before macOS 13.
    fn class() -> Option<Object> {
        // SAFETY: it reads the name and returns a class, which stays, or null.
        let class = unsafe { objc_getClass(c"SMAppService".as_ptr()) };
        (!class.is_null()).then_some(class)
    }

    /// Does something with the object that stands for this app.
    fn with_app<R>(act: impl FnOnce(Object) -> R) -> Option<R> {
        let class = class()?;
        // SAFETY: `mainAppService` takes nothing and returns an object, which
        // lives until the pool is let go.
        unsafe {
            let pool = objc_autoreleasePoolPush();
            let get = std::mem::transmute::<Send, Get>(objc_msgSend);
            let app = get(class, name(c"mainAppService"));
            let done = (!app.is_null()).then(|| act(app));
            objc_autoreleasePoolPop(pool);
            done
        }
    }

    fn name(name: &CStr) -> Object {
        // SAFETY: it only reads the name.
        unsafe { sel_registerName(name.as_ptr()) }
    }

    fn status(app: Object) -> AtLogin {
        // SAFETY: `status` takes nothing and returns an NSInteger.
        let status =
            unsafe { std::mem::transmute::<Send, Count>(objc_msgSend)(app, name(c"status")) };
        match status {
            1 => AtLogin::Opens,
            2 => AtLogin::Blocked,
            // Not asked for, or not known yet, which is the same here.
            _ => AtLogin::Closed,
        }
    }

    /// It may take a moment, as the system is asked.
    pub fn now() -> AtLogin {
        with_app(status).unwrap_or(AtLogin::Unknown)
    }

    /// Asks the system for it, and says what came of that.
    pub fn set(opens: bool) -> AtLogin {
        let set = |app| {
            let way = if opens {
                c"registerAndReturnError:"
            } else {
                c"unregisterAndReturnError:"
            };
            let mut error: Object = ptr::null_mut();
            // SAFETY: both take a place for an error, which the pool keeps, and
            // return a BOOL, one byte.
            let done = unsafe {
                std::mem::transmute::<Send, Try>(objc_msgSend)(app, name(way), &mut error)
            };
            if done == 0 {
                log::warn!("the system refused to change what opens at login");
            }
            status(app)
        };
        with_app(set).unwrap_or(AtLogin::Unknown)
    }

    /// The page where the Mac lists what opens at login.
    pub fn show_system_settings() {
        if let Some(class) = class() {
            // SAFETY: it takes nothing and returns nothing. On the main thread,
            // like all of GPUI's callbacks.
            unsafe {
                std::mem::transmute::<Send, Get>(objc_msgSend)(
                    class,
                    name(c"openSystemSettingsLoginItems"),
                );
            }
        }
    }
}
