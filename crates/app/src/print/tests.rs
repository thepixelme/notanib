//! Reads finished PDFs back with the Mac's own PDFKit. Nothing here knows what
//! wrote them, so it holds for anything else that does.
#![expect(unsafe_code)]

use std::ffi::{CStr, c_char, c_void};

/// What a reader finds in a file.
#[derive(Debug, Default)]
pub struct Found {
    /// The words of each page, as they are copied.
    pub pages: Vec<String>,
    /// Where the links on each page go.
    pub links: Vec<Vec<String>>,
    /// The headings beside the pages, each with how deep it is.
    pub outline: Vec<(usize, String)>,
    pub title: Option<String>,
}

type Ref = *mut c_void;

#[link(name = "objc")]
#[link(name = "PDFKit", kind = "framework")]
unsafe extern "C" {
    fn objc_getClass(name: *const c_char) -> Ref;
    fn sel_registerName(name: *const c_char) -> Ref;
    fn objc_msgSend();
    fn objc_autoreleasePoolPush() -> Ref;
    fn objc_autoreleasePoolPop(pool: Ref);
}

/// Asks an object for another one, or for a number, with up to one argument.
fn ask(it: Ref, question: &CStr, about: usize) -> Ref {
    type Ask = unsafe extern "C" fn(Ref, Ref, usize) -> Ref;
    // SAFETY: only asked what the object answers, with an object or a number as
    // large as a pointer. Nothing answers nothing.
    unsafe {
        let send = objc_msgSend as unsafe extern "C" fn();
        let ask = std::mem::transmute::<unsafe extern "C" fn(), Ask>(send);
        ask(it, sel_registerName(question.as_ptr()), about)
    }
}

fn class(name: &CStr) -> Ref {
    // SAFETY: a name that isn't there gives null, which answers nothing.
    unsafe { objc_getClass(name.as_ptr()) }
}

fn text(string: Ref) -> Option<String> {
    let bytes = ask(string, c"UTF8String", 0) as *const c_char;
    // SAFETY: a string's own bytes, with a zero at the end, until the pool goes.
    (!bytes.is_null()).then(|| {
        unsafe { CStr::from_ptr(bytes) }
            .to_string_lossy()
            .into_owned()
    })
}

pub fn read_back(file: &[u8]) -> Found {
    type Make = unsafe extern "C" fn(Ref, Ref, *const u8, usize) -> Ref;
    // SAFETY: everything made here is let go of with the pool, or is read before
    // it. The bytes are copied.
    let pool = unsafe { objc_autoreleasePoolPush() };
    let data = unsafe {
        let send = objc_msgSend as unsafe extern "C" fn();
        let make = std::mem::transmute::<unsafe extern "C" fn(), Make>(send);
        let how = sel_registerName(c"dataWithBytes:length:".as_ptr());
        make(class(c"NSData"), how, file.as_ptr(), file.len())
    };
    let new = ask(class(c"PDFDocument"), c"alloc", 0);
    let it = ask(new, c"initWithData:", data as usize);
    assert!(!it.is_null(), "a reader can open it");
    let mut found = Found::default();
    for ix in 0..ask(it, c"pageCount", 0) as usize {
        let page = ask(it, c"pageAtIndex:", ix);
        found
            .pages
            .push(text(ask(page, c"string", 0)).unwrap_or_default());
        let all = ask(page, c"annotations", 0);
        let links = (0..ask(all, c"count", 0) as usize).filter_map(|ix| {
            let url = ask(ask(all, c"objectAtIndex:", ix), c"URL", 0);
            text(ask(url, c"absoluteString", 0))
        });
        found.links.push(links.collect());
    }
    fn deeper(node: Ref, depth: usize, all: &mut Vec<(usize, String)>) {
        for ix in 0..ask(node, c"numberOfChildren", 0) as usize {
            let child = ask(node, c"childAtIndex:", ix);
            all.push((depth, text(ask(child, c"label", 0)).unwrap_or_default()));
            deeper(child, depth + 1, all);
        }
    }
    deeper(ask(it, c"outlineRoot", 0), 0, &mut found.outline);
    let key = ask(
        class(c"NSString"),
        c"stringWithUTF8String:",
        c"Title".as_ptr() as usize,
    );
    let about = ask(it, c"documentAttributes", 0);
    found.title = text(ask(about, c"objectForKey:", key as usize));
    ask(it, c"release", 0);
    // SAFETY: the pool made above, once, after all that is in it.
    unsafe { objc_autoreleasePoolPop(pool) };
    found
}
