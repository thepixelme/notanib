//! The few things notanib asks of the Windows registry, all of them in the part
//! that is this person's own.

#![expect(unsafe_code)]

use std::ffi::c_void;
use std::io;
use std::ptr;

const CURRENT_USER: isize = 0x8000_0001_u32 as i32 as isize;
const TEXT: u32 = 1;
const ANY: u32 = 0xffff;
const NOT_THERE: i32 = 2;

#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegGetValueW(
        key: isize,
        path: *const u16,
        name: *const u16,
        flags: u32,
        kind: *mut u32,
        data: *mut c_void,
        size: *mut u32,
    ) -> i32;
    fn RegSetKeyValueW(
        key: isize,
        path: *const u16,
        name: *const u16,
        kind: u32,
        data: *const c_void,
        size: u32,
    ) -> i32;
    fn RegDeleteKeyValueW(key: isize, path: *const u16, name: *const u16) -> i32;
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn done(code: i32) -> io::Result<()> {
    match code {
        0 => Ok(()),
        code => Err(io::Error::from_raw_os_error(code)),
    }
}

/// The start of what is there, as it is kept. A longer one is not ours.
pub fn read(path: &str, name: &str) -> Option<Vec<u8>> {
    let mut data = [0_u8; 2048];
    let mut size = data.len() as u32;
    let (path, name) = (wide(path), wide(name));
    // SAFETY: both names end with a zero, and no more than `size` bytes are
    // written into `data`. The kind may be null.
    let code = unsafe {
        RegGetValueW(
            CURRENT_USER,
            path.as_ptr(),
            name.as_ptr(),
            ANY,
            ptr::null_mut(),
            data.as_mut_ptr().cast(),
            &mut size,
        )
    };
    done(code).ok()?;
    data.get(..size as usize).map(<[u8]>::to_vec)
}

pub fn write(path: &str, name: &str, text: &str) -> io::Result<()> {
    let (path, name, text) = (wide(path), wide(name), wide(text));
    let size = size_of_val(text.as_slice()) as u32;
    // SAFETY: both names end with a zero, and `size` is how many bytes `text`
    // has, with its own zero.
    done(unsafe {
        RegSetKeyValueW(
            CURRENT_USER,
            path.as_ptr(),
            name.as_ptr(),
            TEXT,
            text.as_ptr().cast(),
            size,
        )
    })
}

/// One that isn't there is gone already.
pub fn remove(path: &str, name: &str) -> io::Result<()> {
    let (path, name) = (wide(path), wide(name));
    // SAFETY: both names end with a zero.
    match unsafe { RegDeleteKeyValueW(CURRENT_USER, path.as_ptr(), name.as_ptr()) } {
        NOT_THERE => Ok(()),
        code => done(code),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_is_there_until_it_is_removed() {
        let path = format!(r"Software\notanib tests\{}", std::process::id());
        assert_eq!(read(&path, "a"), None);
        write(&path, "a", "Bút").unwrap();
        let bytes: Vec<u8> = wide("Bút").into_iter().flat_map(u16::to_le_bytes).collect();
        assert_eq!(read(&path, "a"), Some(bytes));
        remove(&path, "a").unwrap();
        assert_eq!(read(&path, "a"), None);
        remove(&path, "a").unwrap();
        // The empty keys go too.
        let whole = wide(&path);
        #[link(name = "advapi32")]
        unsafe extern "system" {
            fn RegDeleteKeyW(key: isize, path: *const u16) -> i32;
        }
        // SAFETY: the name ends with a zero. A key with others in it stays.
        unsafe {
            RegDeleteKeyW(CURRENT_USER, whole.as_ptr());
            RegDeleteKeyW(CURRENT_USER, wide(r"Software\notanib tests").as_ptr());
        }
    }
}
