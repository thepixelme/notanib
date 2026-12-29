//! Formatted words that another program has put on the clipboard, of which
//! GPUI 0.3 reads only the plain ones.

use notanib_core::html::to_markdown;

/// What is on the clipboard as Markdown, if there is formatting to keep.
pub fn formatted() -> Option<String> {
    // Tests have no business with the clipboard of the Mac they run on.
    #[cfg(all(target_os = "macos", not(test)))]
    return mac::formatted(mac::general());
    #[cfg(not(all(target_os = "macos", not(test))))]
    None
}

#[cfg(target_os = "macos")]
#[expect(unsafe_code)]
mod mac {
    use super::to_markdown;
    use std::ffi::{CStr, c_char, c_void};
    use std::ptr;

    type Object = *mut c_void;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Range {
        location: usize,
        length: usize,
    }

    #[link(name = "objc")]
    #[link(name = "AppKit", kind = "framework")]
    unsafe extern "C" {
        fn objc_getClass(name: *const c_char) -> Object;
        fn sel_registerName(name: *const c_char) -> Object;
        fn objc_msgSend();
        fn objc_autoreleasePoolPush() -> Object;
        fn objc_autoreleasePoolPop(pool: Object);
        static NSDocumentTypeDocumentAttribute: Object;
        static NSHTMLTextDocumentType: Object;
    }

    /// Longer than this, it is pasted as plain words.
    const MOST: usize = 8 * 1024 * 1024;

    // What methods look like, by what they take.
    type Get = unsafe extern "C" fn(Object, Object) -> Object;
    type With = unsafe extern "C" fn(Object, Object, Object) -> Object;
    type WithTwo = unsafe extern "C" fn(Object, Object, Object, Object) -> Object;
    type Count = unsafe extern "C" fn(Object, Object) -> usize;
    type Part = unsafe extern "C" fn(Object, Object, Range, Object, Object) -> Object;

    /// Sends a message as the kind of method that it reaches. objc_msgSend is to
    /// be called as that method, and answers a missing object with zero.
    macro_rules! send {
        ($kind:ty, $to:expr, $name:literal $(, $what:expr)*) => {
            std::mem::transmute::<unsafe extern "C" fn(), $kind>(objc_msgSend)(
                $to,
                sel_registerName($name.as_ptr()),
                $($what),*
            )
        };
    }

    #[cfg(not(test))]
    pub fn general() -> Object {
        // SAFETY: it takes nothing and returns an object that the system keeps.
        unsafe {
            send!(
                Get,
                objc_getClass(c"NSPasteboard".as_ptr()),
                c"generalPasteboard"
            )
        }
    }

    /// As HTML, which the web and office programs write, or else as RTF, which
    /// is what the Mac's own programs write.
    pub fn formatted(board: Object) -> Option<String> {
        // SAFETY: `board` is a pasteboard. Everything else that is made in here
        // belongs to the pool, except the text that is released, and is copied
        // before the pool goes. All methods and both constants have been in
        // AppKit and Foundation since macOS 10.6.
        unsafe {
            let pool = objc_autoreleasePoolPush();
            let html = bytes(data(board, c"public.html"));
            let found = html.and_then(|html| to_markdown(&html));
            let found = found.or_else(|| to_markdown(&rtf_as_html(data(board, c"public.rtf"))?));
            objc_autoreleasePoolPop(pool);
            found
        }
    }

    unsafe fn string(text: &CStr) -> Object {
        // SAFETY: the text ends with a zero, and is copied.
        unsafe {
            let class = objc_getClass(c"NSString".as_ptr());
            send!(
                With,
                class,
                c"stringWithUTF8String:",
                text.as_ptr() as Object
            )
        }
    }

    unsafe fn data(board: Object, kind: &CStr) -> Object {
        // SAFETY: a pasteboard and a string.
        unsafe { send!(With, board, c"dataForType:", string(kind)) }
    }

    /// The text in some data, if there is any.
    unsafe fn bytes(data: Object) -> Option<String> {
        // SAFETY: `data` is an NSData or nothing. It has `length` bytes where it
        // says, for as long as it is there.
        unsafe {
            let length = send!(Count, data, c"length");
            let start = send!(Get, data, c"bytes") as *const u8;
            if start.is_null() || length == 0 || length > MOST {
                return None;
            }
            let bytes = std::slice::from_raw_parts(start, length);
            Some(String::from_utf8_lossy(bytes).into_owned())
        }
    }

    /// The system knows how to read one and to write the other.
    unsafe fn rtf_as_html(rtf: Object) -> Option<String> {
        // SAFETY: `rtf` is an NSData that isn't empty. The text is made here and
        // released here. The range is all of it, and nobody asks for the error.
        unsafe {
            let length = send!(Count, rtf, c"length");
            if length == 0 || length > MOST {
                return None;
            }
            let text = objc_getClass(c"NSAttributedString".as_ptr());
            let text = send!(Get, text, c"alloc");
            let none = ptr::null_mut();
            let text = send!(WithTwo, text, c"initWithRTF:documentAttributes:", rtf, none);
            if text.is_null() {
                return None;
            }
            let whole = Range {
                location: 0,
                length: send!(Count, text, c"length"),
            };
            let kind = send!(
                WithTwo,
                objc_getClass(c"NSDictionary".as_ptr()),
                c"dictionaryWithObject:forKey:",
                NSHTMLTextDocumentType,
                NSDocumentTypeDocumentAttribute
            );
            let html = send!(
                Part,
                text,
                c"dataFromRange:documentAttributes:error:",
                whole,
                kind,
                none
            );
            let html = bytes(html);
            send!(Get, text, c"release");
            html
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        type Put = unsafe extern "C" fn(Object, Object, *const u8, usize) -> Object;

        /// What is read from a clipboard of its own with this on it.
        fn read(kind: &CStr, text: &str) -> Option<String> {
            // SAFETY: as above. The board is let go of at the end.
            unsafe {
                let pool = objc_autoreleasePoolPush();
                let class = objc_getClass(c"NSPasteboard".as_ptr());
                let board = send!(Get, class, c"pasteboardWithUniqueName");
                let class = objc_getClass(c"NSData".as_ptr());
                let data = send!(
                    Put,
                    class,
                    c"dataWithBytes:length:",
                    text.as_ptr(),
                    text.len()
                );
                send!(Get, board, c"clearContents");
                send!(WithTwo, board, c"setData:forType:", data, string(kind));
                let found = formatted(board);
                send!(Get, board, c"releaseGlobally");
                objc_autoreleasePoolPop(pool);
                found
            }
        }

        // In one test, for two clipboards made at once can be the same one.
        #[test]
        fn what_other_programs_copy_is_read() {
            let found = read(c"public.html", "<h1>Mưa</h1><p>a <b>b</b></p>");
            assert_eq!(found.as_deref(), Some("# Mưa\n\na **b**"));
            assert_eq!(read(c"public.html", "<p>plain</p>"), None);

            let rtf = r"{\rtf1\ansi\deff0{\fonttbl{\f0 Helvetica;}}\f0\fs24 One {\b bold} {\i word} {\ul line} {\strike gone} \u432?\par two\par}";
            assert_eq!(
                read(c"public.rtf", rtf).as_deref(),
                Some("One **bold** *word* <u>line</u> ~~gone~~ ư\ntwo")
            );
            assert_eq!(read(c"public.rtf", "nothing of the kind"), None);
            assert_eq!(read(c"public.utf8-plain-text", "words"), None);
        }
    }
}
