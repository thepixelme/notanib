//! Moving a note to the system's own trash, where it can be found and put back
//! without this app.

use crate::store;
use std::io;
use std::path::{Path, PathBuf};

/// Moves a file to the trash and returns where it is now, if the system says.
pub fn throw_away(path: &Path) -> io::Result<Option<PathBuf>> {
    store::slow::wait("trash");
    // A folder with notes in it must never go because of a mistake here.
    if std::fs::symlink_metadata(path)?.is_dir() {
        return Err(io::Error::other("it is a folder"));
    }
    system(path)
}

#[cfg(target_os = "macos")]
#[expect(unsafe_code)]
fn system(path: &Path) -> io::Result<Option<PathBuf>> {
    use std::ffi::{CStr, CString, OsStr, c_char, c_void};
    use std::os::unix::ffi::OsStrExt;
    use std::ptr::null_mut;

    type Id = *mut c_void;

    #[link(name = "objc")]
    #[link(name = "Foundation", kind = "framework")]
    unsafe extern "C" {
        fn objc_getClass(name: *const c_char) -> Id;
        fn sel_registerName(name: *const c_char) -> Id;
        fn objc_msgSend();
        fn objc_autoreleasePoolPush() -> Id;
        fn objc_autoreleasePoolPop(pool: Id);
    }
    type Get = unsafe extern "C" fn(Id, Id) -> Id;
    type Text = unsafe extern "C" fn(Id, Id) -> *const c_char;
    type Url = unsafe extern "C" fn(Id, Id, *const c_char, i8, Id) -> Id;
    type Trash = unsafe extern "C" fn(Id, Id, Id, *mut Id, *mut Id) -> i8;

    // The system takes a path from the current folder as one from the top.
    let absolute = std::path::absolute(path)?;
    let bytes = CString::new(absolute.as_os_str().as_bytes())?;

    // SAFETY: these methods have been in Foundation since macOS 10.9, and each
    // is called with the types it declares: objects, a C string that outlives
    // the call, BOOLs of one byte, and places for two objects that are null
    // until it fills them. NSFileManager's shared object may be used from any
    // thread. What it returns belongs to the pool, and is copied before the
    // pool goes. Nothing here can panic in between, and a message to a missing
    // object answers zero, so each is checked before it is read as text.
    unsafe {
        let send = objc_msgSend as unsafe extern "C" fn();
        let get = std::mem::transmute::<unsafe extern "C" fn(), Get>(send);
        let text = std::mem::transmute::<unsafe extern "C" fn(), Text>(send);
        let url = std::mem::transmute::<unsafe extern "C" fn(), Url>(send);
        let trash = std::mem::transmute::<unsafe extern "C" fn(), Trash>(send);
        let selector = |name: &CStr| sel_registerName(name.as_ptr());
        let read = |of: Id, name: &CStr| {
            let found = text(of, selector(name));
            (!found.is_null()).then(|| CStr::from_ptr(found).to_owned())
        };

        let pool = objc_autoreleasePoolPush();
        let manager = get(
            objc_getClass(c"NSFileManager".as_ptr()),
            selector(c"defaultManager"),
        );
        let file = url(
            objc_getClass(c"NSURL".as_ptr()),
            selector(c"fileURLWithFileSystemRepresentation:isDirectory:relativeToURL:"),
            bytes.as_ptr(),
            0,
            null_mut(),
        );
        let (mut now, mut error) = (null_mut(), null_mut());
        let done = trash(
            manager,
            selector(c"trashItemAtURL:resultingItemURL:error:"),
            file,
            &raw mut now,
            &raw mut error,
        ) != 0;
        let answer = if done {
            read(now, c"fileSystemRepresentation")
        } else {
            read(get(error, selector(c"localizedDescription")), c"UTF8String")
        };
        objc_autoreleasePoolPop(pool);

        match (done, answer) {
            (true, now) => Ok(now.map(|now| PathBuf::from(OsStr::from_bytes(now.as_bytes())))),
            (false, why) => Err(io::Error::other(why.map_or_else(
                || "the system wouldn't say why".to_owned(),
                |why| why.to_string_lossy().trim_end_matches('.').to_owned(),
            ))),
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn system(_: &Path) -> io::Result<Option<PathBuf>> {
    // Deleting for good instead would be worse than refusing.
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "notanib can't use the trash on this system yet",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_cannot_go_stays() {
        let dir = tempfile::tempdir().unwrap();
        assert!(throw_away(dir.path()).is_err());
        assert!(dir.path().exists());
        assert!(throw_away(&dir.path().join("missing.md")).is_err());
    }

    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "uses the Trash of whoever runs it, for a moment"]
    fn goes_to_the_trash_and_comes_back() {
        use std::fs;

        // In the home folder's own disk, and taken out of the trash again.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notanib tự kiểm tra.md");
        fs::write(&path, "words").unwrap();
        let trashed = throw_away(&path).unwrap().expect("a place in the trash");
        assert!(!path.exists());
        store::put_back(&trashed, &path).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "words");
    }
}
