//! Asks Windows to move one file to its Recycle Bin. The call is `IFileOperation`,
//! the only one that also says where the file is afterwards.

#![expect(unsafe_code)]

use std::cell::Cell;
use std::ffi::{OsString, c_void};
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::ptr::null_mut;

/// An object of the system's, or one of ours that it can use. The first thing in
/// it is where the list of its functions is.
type Object = *mut c_void;
type Text = *const u16;
/// Below nought it went wrong.
type Answer = i32;

const FINE: Answer = 0;
const STOP: Answer = 0x8000_4004_u32 as i32;
const NOT_THAT_KIND: Answer = 0x8000_4002_u32 as i32;

#[repr(C)]
#[derive(PartialEq)]
struct Id(u32, u16, u16, [u8; 8]);

const ANY_OBJECT: Id = Id(0, 0, 0, [0xc0, 0, 0, 0, 0, 0, 0, 0x46]);
const FILE_OPERATION: Id = Id(
    0x3ad0_5575,
    0x8857,
    0x4850,
    [0x92, 0x77, 0x11, 0xb8, 0x5b, 0xdb, 0x8e, 0x09],
);
const I_FILE_OPERATION: Id = Id(
    0x947a_ab5f,
    0x0a5c,
    0x4c13,
    [0xb4, 0xd6, 0x4b, 0xf7, 0x83, 0x6f, 0xc9, 0xf8],
);
const I_LISTENER: Id = Id(
    0x04b0_f1a7,
    0x9490,
    0x44bc,
    [0x96, 0xe1, 0x42, 0x96, 0xa3, 0x12, 0x52, 0xe2],
);
const I_SHELL_ITEM: Id = Id(
    0x4382_6d1e,
    0xe718,
    0x42ee,
    [0xbc, 0x55, 0xa1, 0xe2, 0x61, 0xc3, 0x7b, 0xfe],
);

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoInitializeEx(reserved: *mut c_void, how: u32) -> Answer;
    fn CoUninitialize();
    fn CoCreateInstance(
        class: *const Id,
        outer: Object,
        where_it_runs: u32,
        kind: *const Id,
        made: *mut Object,
    ) -> Answer;
    fn CoTaskMemFree(memory: *mut c_void);
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn SHCreateItemFromParsingName(
        path: Text,
        context: Object,
        kind: *const Id,
        made: *mut Object,
    ) -> Answer;
}

/// What every object begins with.
#[repr(C)]
struct Basics {
    query: unsafe extern "system" fn(Object, *const Id, *mut Object) -> Answer,
    hold: unsafe extern "system" fn(Object) -> u32,
    release: unsafe extern "system" fn(Object) -> u32,
}

/// `IFileOperation`. What isn't used only keeps its place.
#[repr(C)]
struct Operation {
    basics: Basics,
    advise: unsafe extern "system" fn(Object, Object, *mut u32) -> Answer,
    unadvise: unsafe extern "system" fn(Object, u32) -> Answer,
    set_flags: unsafe extern "system" fn(Object, u32) -> Answer,
    _up_to_copy_items: [usize; 12],
    delete_item: unsafe extern "system" fn(Object, Object, Object) -> Answer,
    _delete_items: usize,
    _new_item: usize,
    perform: unsafe extern "system" fn(Object) -> Answer,
    any_aborted: unsafe extern "system" fn(Object, *mut i32) -> Answer,
}

/// `IShellItem`.
#[repr(C)]
struct Item {
    basics: Basics,
    _bind: usize,
    _parent: usize,
    name: unsafe extern "system" fn(Object, i32, *mut *mut u16) -> Answer,
}

/// `IFileOperationProgressSink`: ours, for the system to tell.
#[repr(C)]
struct Listening {
    basics: Basics,
    start: unsafe extern "system" fn(Object) -> Answer,
    finish: unsafe extern "system" fn(Object, Answer) -> Answer,
    before_rename: unsafe extern "system" fn(Object, u32, Object, Text) -> Answer,
    after_rename: unsafe extern "system" fn(Object, u32, Object, Text, Answer, Object) -> Answer,
    before_move: unsafe extern "system" fn(Object, u32, Object, Object, Text) -> Answer,
    after_move:
        unsafe extern "system" fn(Object, u32, Object, Object, Text, Answer, Object) -> Answer,
    before_copy: unsafe extern "system" fn(Object, u32, Object, Object, Text) -> Answer,
    after_copy:
        unsafe extern "system" fn(Object, u32, Object, Object, Text, Answer, Object) -> Answer,
    before_delete: unsafe extern "system" fn(Object, u32, Object) -> Answer,
    after_delete: unsafe extern "system" fn(Object, u32, Object, Answer, Object) -> Answer,
    before_new: unsafe extern "system" fn(Object, u32, Object, Text) -> Answer,
    after_new:
        unsafe extern "system" fn(Object, u32, Object, Text, Text, u32, Answer, Object) -> Answer,
    progress: unsafe extern "system" fn(Object, u32, u32) -> Answer,
    reset: unsafe extern "system" fn(Object) -> Answer,
    pause: unsafe extern "system" fn(Object) -> Answer,
    resume: unsafe extern "system" fn(Object) -> Answer,
}

#[repr(C)]
struct Listener {
    functions: *const Listening,
    holders: Cell<u32>,
    /// It was about to delete for good.
    no_bin: Cell<bool>,
    went: Cell<Answer>,
    now: Cell<Option<PathBuf>>,
}

/// Most of what it tells is of no interest.
macro_rules! nothing_to_do {
    ($($name:ident($($kind:ty),*);)*) => {
        $(unsafe extern "system" fn $name($(_: $kind),*) -> Answer { FINE })*
    };
}

nothing_to_do! {
    moment(Object);
    finish(Object, Answer);
    before_one(Object, u32, Object, Text);
    after_rename(Object, u32, Object, Text, Answer, Object);
    before_two(Object, u32, Object, Object, Text);
    after_two(Object, u32, Object, Object, Text, Answer, Object);
    after_new(Object, u32, Object, Text, Text, u32, Answer, Object);
    progress(Object, u32, u32);
}

static LISTENING: Listening = Listening {
    basics: Basics {
        query,
        hold,
        release,
    },
    start: moment,
    finish,
    before_rename: before_one,
    after_rename,
    before_move: before_two,
    after_move: after_two,
    before_copy: before_two,
    after_copy: after_two,
    before_delete,
    after_delete,
    before_new: before_one,
    after_new,
    progress,
    reset: moment,
    pause: moment,
    resume: moment,
};

unsafe extern "system" fn query(this: Object, kind: *const Id, out: *mut Object) -> Answer {
    // SAFETY: the system hands over the object it was given, a kind to read and
    // a place to write to.
    unsafe {
        let known = *kind == ANY_OBJECT || *kind == I_LISTENER;
        *out = if known { this } else { null_mut() };
        if !known {
            return NOT_THAT_KIND;
        }
        hold(this);
    }
    FINE
}

unsafe extern "system" fn hold(this: Object) -> u32 {
    // SAFETY: it is a Listener for as long as anybody holds it, and all of this
    // happens on one thread.
    let holders = unsafe { &(*this.cast::<Listener>()).holders };
    holders.set(holders.get() + 1);
    holders.get()
}

unsafe extern "system" fn release(this: Object) -> u32 {
    // SAFETY: as in `hold`. It came from a Box, and goes with its last holder.
    unsafe {
        let holders = &(*this.cast::<Listener>()).holders;
        let left = holders.get() - 1;
        holders.set(left);
        if left == 0 {
            drop(Box::from_raw(this.cast::<Listener>()));
        }
        left
    }
}

unsafe extern "system" fn before_delete(this: Object, how: u32, _: Object) -> Answer {
    /// It is going to the bin, and not for good.
    const TO_THE_BIN: u32 = 0x80;
    if how & TO_THE_BIN != 0 {
        return FINE;
    }
    // SAFETY: as in `hold`.
    unsafe { (*this.cast::<Listener>()).no_bin.set(true) };
    STOP
}

unsafe extern "system" fn after_delete(
    this: Object,
    _: u32,
    _: Object,
    went: Answer,
    now: Object,
) -> Answer {
    // SAFETY: as in `hold`. `now` is a live IShellItem, or null.
    unsafe {
        let listener = &*this.cast::<Listener>();
        listener.went.set(went);
        listener.now.set(place_of(now));
    }
    FINE
}

/// Where a file is.
///
/// # Safety
/// `item` is a live `IShellItem`, or null.
unsafe fn place_of(item: Object) -> Option<PathBuf> {
    const PATH_ON_DISK: i32 = 0x8005_8000_u32 as i32;
    if item.is_null() {
        return None;
    }
    // SAFETY: by the promise above. The text ends with a nought, is ours to
    // free, and is copied before that.
    unsafe {
        let mut text = null_mut();
        let functions = *item.cast::<*const Item>();
        if ((*functions).name)(item, PATH_ON_DISK, &raw mut text) < 0 || text.is_null() {
            return None;
        }
        let long = (0..).take_while(|at| *text.add(*at) != 0).count();
        let path = OsString::from_wide(std::slice::from_raw_parts(text, long));
        CoTaskMemFree(text.cast());
        Some(path.into())
    }
}

/// Lets go of an object at the end.
struct Held(Object);

impl Drop for Held {
    fn drop(&mut self) {
        // SAFETY: only made for a live object that we hold, once.
        unsafe { ((**self.0.cast::<*const Basics>()).release)(self.0) };
    }
}

/// The thread is set up for these calls while this lives.
struct Ready;

impl Drop for Ready {
    fn drop(&mut self) {
        // SAFETY: only made once the set-up worked, on this thread.
        unsafe { CoUninitialize() };
    }
}

/// Moves a file to the bin, and says where in it. Only for a thread of its own.
pub fn recycle(path: &Path) -> io::Result<Option<PathBuf>> {
    /// One that shows no windows, on a thread that handles its own messages.
    const ON_ITS_OWN: u32 = 0x2 | 0x4;
    const IN_THIS_PROGRAM: u32 = 0x1;
    /// No windows and no questions, to the bin, and stop at the first trouble.
    const QUIETLY: u32 = 0x0614 | 0x0008_0000 | 0x0010_0000;

    // This call takes a path only as people write it.
    let mut text: Vec<u16> = path.as_os_str().encode_wide().collect();
    if text.contains(&0) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    text.push(0);

    // SAFETY: every object is checked before it is used, is used as the kind
    // that was asked for, whose functions stand above in the system's order, and
    // is let go of once, before the thread's set-up is undone: what is made last
    // goes first. The text and the places for answers outlive their calls.
    unsafe {
        fine(CoInitializeEx(null_mut(), ON_ITS_OWN))?;
        let _ready = Ready;

        let mut item = null_mut();
        let made =
            SHCreateItemFromParsingName(text.as_ptr(), null_mut(), &I_SHELL_ITEM, &raw mut item);
        fine(made)?;
        let item = Held(item);

        let mut operation = null_mut();
        let made = CoCreateInstance(
            &FILE_OPERATION,
            null_mut(),
            IN_THIS_PROGRAM,
            &I_FILE_OPERATION,
            &raw mut operation,
        );
        fine(made)?;
        let operation = Held(operation);
        let functions = &**operation.0.cast::<*const Operation>();

        let ours = Box::into_raw(Box::new(Listener {
            functions: &raw const LISTENING,
            holders: Cell::new(1),
            no_bin: Cell::new(false),
            went: Cell::new(FINE),
            now: Cell::new(None),
        }));
        let held = Held(ours.cast());
        let listener = &*ours;

        fine((functions.set_flags)(operation.0, QUIETLY))?;
        fine((functions.delete_item)(operation.0, item.0, held.0))?;
        let done = (functions.perform)(operation.0);
        if listener.no_bin.get() {
            return Err(io::Error::other("there is no Recycle Bin for that disk"));
        }
        fine(listener.went.get())?;
        fine(done)?;
        let mut stopped = 0;
        fine((functions.any_aborted)(operation.0, &raw mut stopped))?;
        if stopped != 0 {
            return Err(io::Error::other("the system stopped it"));
        }
        Ok(listener.now.take())
    }
}

/// What an answer means, in words where the system has none.
fn fine(answer: Answer) -> io::Result<()> {
    if answer >= 0 {
        return Ok(());
    }
    let code = answer as u32;
    Err(match (code >> 16, code & 0xffff) {
        (0x8007, code) => io::Error::from_raw_os_error(code as i32),
        (0x8027, 0x02 | 0x21 | 0x3f) => io::ErrorKind::PermissionDenied.into(),
        (0x8027, 0x23) => io::ErrorKind::NotFound.into(),
        (0x8027, 0x27) => io::Error::other("another program is using it"),
        (0x8027, 0x35..=0x3a) => io::Error::other("the Recycle Bin doesn't take it"),
        _ => io::Error::other(format!("Windows says {code:#x}")),
    })
}
