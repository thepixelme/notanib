//! What Windows has to be asked itself, because the standard library doesn't.

use std::ffi::c_void;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::ptr::{null, null_mut};

#[link(name = "kernel32")]
#[expect(unsafe_code)]
unsafe extern "system" {
    fn MoveFileExW(from: *const u16, to: *const u16, flags: u32) -> i32;
    fn SetFileAttributesW(path: *const u16, attributes: u32) -> i32;
    fn GetDiskFreeSpaceExW(
        folder: *const u16,
        for_us: *mut u64,
        whole: *mut u64,
        free: *mut u64,
    ) -> i32;
    fn LocalFree(memory: *mut c_void) -> *mut c_void;
}

#[link(name = "advapi32")]
#[expect(unsafe_code)]
unsafe extern "system" {
    fn GetNamedSecurityInfoW(
        name: *const u16,
        kind: u32,
        which: u32,
        owner: *mut *mut c_void,
        group: *mut *mut c_void,
        access: *mut *mut c_void,
        audit: *mut *mut c_void,
        all: *mut *mut c_void,
    ) -> u32;
    fn SetNamedSecurityInfoW(
        name: *const u16,
        kind: u32,
        which: u32,
        owner: *const c_void,
        group: *const c_void,
        access: *const c_void,
        audit: *const c_void,
    ) -> u32;
    fn GetSecurityDescriptorControl(
        all: *const c_void,
        control: *mut u16,
        revision: *mut u32,
    ) -> i32;
}

/// A path as the system takes it, with a nought at the end. Written out whole, it
/// may be longer than the 260 letters that are the limit otherwise.
fn wide(path: &Path) -> io::Result<Vec<u16>> {
    let whole = std::path::absolute(path)?;
    let letters: Vec<u16> = whole.as_os_str().encode_wide().collect();
    if letters.contains(&0) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let starts = |with: &str| letters.iter().copied().take(4).eq(with.encode_utf16());
    let (before, rest) = if starts(r"\\?\") || starts(r"\\.\") {
        ("", &letters[..])
    } else if letters.starts_with(&[u16::from(b'\\'); 2]) {
        (r"\\?\UNC\", &letters[2..])
    } else {
        (r"\\?\", &letters[..])
    };
    Ok(before
        .encode_utf16()
        .chain(rest.iter().copied())
        .chain([0])
        .collect())
}

fn done(answer: i32) -> io::Result<()> {
    if answer == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

/// Renames a file, unless there is one of that name. The system looks and
/// renames in one step, and answers once it is on the disk.
#[expect(unsafe_code)]
pub fn rename_without_replacing(from: &Path, to: &Path) -> io::Result<()> {
    const WRITE_THROUGH: u32 = 8;
    let (from, to) = (wide(from)?, wide(to)?);
    // SAFETY: both end with a nought and live until the call is over.
    done(unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), WRITE_THROUGH) })
}

/// How many bytes the disk of a folder still takes from this person.
#[expect(unsafe_code)]
pub fn free_space(folder: &Path) -> io::Result<u64> {
    let folder = wide(folder)?;
    let mut free = 0;
    // SAFETY: the path ends with a nought. The number is written to a live
    // place, and the two that nobody wants may be null.
    done(unsafe { GetDiskFreeSpaceExW(folder.as_ptr(), &raw mut free, null_mut(), null_mut()) })?;
    Ok(free)
}

/// Gives a file the marks another has, such as being hidden. Not those that say
/// how it is stored, which can't be set this way.
#[expect(unsafe_code)]
pub fn set_attributes(path: &Path, of: u32) -> io::Result<()> {
    /// Hidden, system, archive and not indexed.
    const OURS: u32 = 0x2 | 0x4 | 0x20 | 0x2000;
    const NORMAL: u32 = 0x80;
    let marks = match of & OURS {
        0 => NORMAL,
        marks => marks,
    };
    let path = wide(path)?;
    // SAFETY: the path ends with a nought and lives until the call is over.
    done(unsafe { SetFileAttributesW(path.as_ptr(), marks) })
}

/// Lets the same people read and write a file as another one.
#[expect(unsafe_code)]
pub fn copy_access(from: &Path, to: &Path) -> io::Result<()> {
    const FILE: u32 = 1;
    const ACCESS: u32 = 4;
    /// What the folder says doesn't count for this file.
    const PROTECTED: u32 = 0x8000_0000;
    const UNPROTECTED: u32 = 0x2000_0000;
    const IS_PROTECTED: u16 = 0x1000;

    let (from, to) = (wide(from)?, wide(to)?);
    let (mut access, mut all) = (null_mut(), null_mut());
    let failed = |code: u32| match code {
        0 => Ok(()),
        code => Err(io::Error::from_raw_os_error(code as i32)),
    };
    // SAFETY: both paths end with a nought. The system fills in `all`, which is
    // freed once, at the end, and `access`, which points into it and is only used
    // before that. What isn't asked for may be null.
    unsafe {
        failed(GetNamedSecurityInfoW(
            from.as_ptr(),
            FILE,
            ACCESS,
            null_mut(),
            null_mut(),
            &raw mut access,
            null_mut(),
            &raw mut all,
        ))?;
        let (mut control, mut revision) = (0, 0);
        let known = done(GetSecurityDescriptorControl(
            all,
            &raw mut control,
            &raw mut revision,
        ));
        // Without a list everybody may do everything. Never hand that on.
        let result = known.and_then(|()| {
            if access.is_null() {
                return Ok(());
            }
            let how = if control & IS_PROTECTED == 0 {
                UNPROTECTED
            } else {
                PROTECTED
            };
            failed(SetNamedSecurityInfoW(
                to.as_ptr(),
                FILE,
                ACCESS | how,
                null(),
                null(),
                access,
                null(),
            ))
        });
        LocalFree(all);
        result
    }
}
