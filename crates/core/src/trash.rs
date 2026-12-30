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

/// To the Recycle Bin, or nowhere. Asked for that and told to show nothing, the
/// system still deletes for good where there is no bin, such as on a memory
/// stick or another computer. It says so just before, and is stopped then.
#[cfg(windows)]
fn system(path: &Path) -> io::Result<Option<PathBuf>> {
    let path = std::path::absolute(path)?;
    // It has to be on a thread that was set up for it, so it gets its own.
    let work = std::thread::Builder::new().spawn({
        let path = path.clone();
        move || recycle::recycle(&path)
    })?;
    let asked = work
        .join()
        .map_err(|_| io::Error::other("something went wrong in notanib"))?;
    let now = asked?;
    // It is known to say that all went well when nothing happened.
    if path.symlink_metadata().is_ok() {
        return Err(io::Error::other("the system wouldn't say why"));
    }
    Ok(now)
}

/// The Recycle Bin keeps a second file for each, with where it came from. Once
/// that one is taken out, it speaks of nothing.
#[cfg(windows)]
pub(crate) fn taken_out(trashed: &Path) {
    let in_bin = trashed.components().any(|part| {
        let part = part.as_os_str();
        part.eq_ignore_ascii_case("$Recycle.Bin")
    });
    let name = trashed.file_name().and_then(|name| name.to_str());
    if let Some(rest) = name.and_then(|name| name.strip_prefix("$R"))
        && in_bin
    {
        let _ = std::fs::remove_file(trashed.with_file_name(format!("$I{rest}")));
    }
}

#[cfg(windows)]
#[path = "recycle.rs"]
mod recycle;

#[cfg(not(any(target_os = "macos", windows)))]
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

    #[cfg(any(target_os = "macos", windows))]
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
        // Nothing about it is left behind.
        #[cfg(windows)]
        {
            let name = trashed.file_name().unwrap().to_str().unwrap();
            let about = trashed.with_file_name(name.replacen("$R", "$I", 1));
            assert_ne!(about, trashed);
            assert!(!about.exists());
        }
    }

    /// Where there is no bin, the system would delete it for good.
    #[cfg(windows)]
    #[test]
    #[ignore = "goes through this computer's own shared disk, which not everybody may use"]
    fn what_no_bin_would_take_stays() {
        use std::fs;

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notanib tests itself.md");
        fs::write(&path, "words").unwrap();
        let path = path.to_str().unwrap().replacen(':', "$", 1);
        let shared = PathBuf::from(format!(r"\\localhost\{path}"));
        assert!(shared.exists(), "this disk isn't shared");
        let error = throw_away(&shared).unwrap_err();
        assert!(error.to_string().contains("no Recycle Bin"), "{error}");
        assert_eq!(fs::read_to_string(&shared).unwrap(), "words");
    }

    #[cfg(windows)]
    #[test]
    fn only_what_the_bin_itself_wrote_is_tidied() {
        let dir = tempfile::tempdir().unwrap();
        let mine = dir.path().join("$Iabc.md");
        std::fs::write(&mine, "words").unwrap();
        taken_out(&dir.path().join("$Rabc.md"));
        assert!(mine.exists());
        let bin = dir.path().join("$RECYCLE.BIN");
        std::fs::create_dir(&bin).unwrap();
        std::fs::write(bin.join("$Iabc.md"), "about it").unwrap();
        taken_out(&bin.join("$Rabc.md"));
        assert!(!bin.join("$Iabc.md").exists());
    }
}
