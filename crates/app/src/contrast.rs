//! Whether the system is set to increase contrast or to reduce motion, which
//! GPUI 0.3 doesn't say.

/// System Settings, Accessibility, Display, Increase contrast.
pub fn is_increased() -> bool {
    asked(c"accessibilityDisplayShouldIncreaseContrast")
}

const REDUCE_MOTION: &std::ffi::CStr = c"accessibilityDisplayShouldReduceMotion";

/// System Settings, Accessibility, Motion, Reduce motion.
pub fn is_motion_reduced() -> bool {
    // Tests say for themselves, whatever the Mac they run on has been told.
    cfg!(not(test)) && asked(REDUCE_MOTION)
}

/// What NSWorkspace answers to one of the questions above.
#[cfg(target_os = "macos")]
#[expect(unsafe_code)]
fn asked(question: &std::ffi::CStr) -> bool {
    use std::ffi::{CStr, c_char, c_void};

    #[link(name = "objc")]
    #[link(name = "AppKit", kind = "framework")]
    unsafe extern "C" {
        fn objc_getClass(name: *const c_char) -> *mut c_void;
        fn sel_registerName(name: *const c_char) -> *mut c_void;
        fn objc_msgSend();
    }
    type Get = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void;
    type Ask = unsafe extern "C" fn(*mut c_void, *mut c_void) -> u8;

    const CLASS: &CStr = c"NSWorkspace";
    const SHARED: &CStr = c"sharedWorkspace";
    // SAFETY: the methods have been in AppKit since macOS 10.12, take nothing,
    // and return an object the system keeps and a BOOL, one byte. objc_msgSend
    // is to be called as the method it reaches, and answers a missing object
    // with zero.
    unsafe {
        let send = objc_msgSend as unsafe extern "C" fn();
        let get = std::mem::transmute::<unsafe extern "C" fn(), Get>(send);
        let ask = std::mem::transmute::<unsafe extern "C" fn(), Ask>(send);
        let workspace = get(
            objc_getClass(CLASS.as_ptr()),
            sel_registerName(SHARED.as_ptr()),
        );
        ask(workspace, sel_registerName(question.as_ptr())) != 0
    }
}

#[cfg(not(target_os = "macos"))]
fn asked(_: &std::ffi::CStr) -> bool {
    false
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    #[test]
    fn the_system_can_be_asked() {
        // Whatever the answer is on this Mac, asking twice gives the same one.
        assert_eq!(super::is_increased(), super::is_increased());
        let motion = || super::asked(super::REDUCE_MOTION);
        assert_eq!(motion(), motion());
    }
}
