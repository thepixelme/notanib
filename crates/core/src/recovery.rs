//! Copies of unsaved text, kept only while a note can't be saved normally.
//!
//! Each is a plain text file: the note's path on the first line, then its text.
//! In the path a line break is `\\n` and a backslash is two of them. Copies from
//! before 2026-12-30 have it as it is, and the file's name tells which it was.

use crate::store;
use crop::Rope;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

fn file(folder: &Path, note: &Path) -> PathBuf {
    // FNV-1a. The name has to stay the same between versions of the app, which
    // the standard library's hasher doesn't promise.
    let hash = note
        .as_os_str()
        .as_encoded_bytes()
        .iter()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x100_0000_01b3)
        });
    folder.join(format!("{hash:016x}.txt"))
}

pub fn write(folder: &Path, note: &Path, text: &Rope) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let path = file(folder, note);
    let temporary = path.with_extension("tmp");
    let mut out = io::BufWriter::new(fs::File::create(&temporary)?);
    out.write_all(&first_line(note))?;
    out.write_all(b"\n")?;
    for chunk in text.chunks() {
        out.write_all(chunk.as_bytes())?;
    }
    out.into_inner()?.sync_all()?;
    fs::rename(temporary, path)
}

fn first_line(note: &Path) -> Vec<u8> {
    let mut line = Vec::new();
    for byte in note.as_os_str().as_encoded_bytes() {
        match byte {
            b'\n' => line.extend(b"\\n"),
            b'\\' => line.extend(b"\\\\"),
            byte => line.push(*byte),
        }
    }
    line
}

/// The path in the first line of a copy, whose file has the name for it.
fn note_in(line: &[u8], copy: &Path) -> Option<PathBuf> {
    let mut plain = Vec::with_capacity(line.len());
    let mut bytes = line.iter();
    while let Some(byte) = bytes.next() {
        plain.push(match byte {
            b'\\' => match bytes.next() {
                Some(b'n') => b'\n',
                Some(next) => *next,
                None => b'\\',
            },
            byte => *byte,
        });
    }
    let folder = copy.parent()?;
    [plain, line.to_vec()]
        .into_iter()
        .filter_map(as_path)
        .find(|note| file(folder, note) == copy)
}

#[cfg(unix)]
#[expect(
    clippy::unnecessary_wraps,
    reason = "elsewhere not every name can be one"
)]
fn as_path(bytes: Vec<u8>) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    Some(std::ffi::OsString::from_vec(bytes).into())
}

#[cfg(not(unix))]
fn as_path(bytes: Vec<u8>) -> Option<PathBuf> {
    String::from_utf8(bytes).ok().map(PathBuf::from)
}

fn open(copy: &Path) -> Option<(PathBuf, Rope)> {
    let bytes = fs::read(copy).ok()?;
    let end = bytes.iter().position(|byte| *byte == b'\n')?;
    let note = note_in(&bytes[..end], copy)?;
    let text = str::from_utf8(&bytes[end + 1..]).ok()?;
    Some((note, Rope::from(text)))
}

pub fn read(folder: &Path, note: &Path) -> Option<Rope> {
    let (path, text) = open(&file(folder, note))?;
    (path == note).then_some(text)
}

/// Every note with a copy, whatever became of its own file. A copy that says the
/// same as its file has done its work, and is cleared instead.
pub fn list(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut notes = Vec::new();
    for entry in entries {
        let path = entry?.path();
        if path.extension().is_none_or(|ext| ext != "txt") {
            continue;
        }
        let Some((note, copy)) = open(&path) else {
            continue;
        };
        if store::load(&note).is_ok_and(|contents| contents.text == copy) {
            clear(folder, &note);
        } else {
            notes.push(note);
        }
    }
    notes.sort();
    Ok(notes)
}

pub fn clear(folder: &Path, note: &Path) {
    let _ = fs::remove_file(file(folder, note));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_text_until_cleared() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("recovery");
        let note = Path::new("/notes/Bút.md");
        assert_eq!(read(&folder, note), None);
        write(&folder, note, &Rope::from("một\nhai")).unwrap();
        write(&folder, note, &Rope::from("một\nhai\n")).unwrap();
        assert_eq!(read(&folder, note), Some(Rope::from("một\nhai\n")));
        assert_eq!(read(&folder, Path::new("/notes/other.md")), None);
        clear(&folder, note);
        assert_eq!(read(&folder, note), None);
    }

    #[test]
    fn a_copy_that_cannot_be_written_leaves_the_one_there_is() {
        let dir = tempfile::tempdir().unwrap();
        let note = Path::new("/notes/a.md");
        write(dir.path(), note, &Rope::from("all of it")).unwrap();
        // Something is where the new one is made first.
        fs::create_dir(file(dir.path(), note).with_extension("tmp")).unwrap();
        assert!(write(dir.path(), note, &Rope::from("half")).is_err());
        assert_eq!(read(dir.path(), note), Some(Rope::from("all of it")));
    }

    #[test]
    fn a_copy_is_only_of_the_note_it_names() {
        let dir = tempfile::tempdir().unwrap();
        let [one, other] = ["/notes/a.md", "/notes/b.md"].map(Path::new);
        write(dir.path(), one, &Rope::from("words")).unwrap();
        fs::rename(file(dir.path(), one), file(dir.path(), other)).unwrap();
        assert_eq!(read(dir.path(), other), None);
        assert!(list(dir.path()).unwrap().is_empty());
    }

    #[test]
    fn says_when_it_cannot_look() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("recovery");
        fs::write(&folder, "not a folder").unwrap();
        assert!(list(&folder).is_err());
    }

    #[test]
    fn any_name_is_found_again() {
        let dir = tempfile::tempdir().unwrap();
        let mut names = vec![PathBuf::from("/notes/one\ntwo.md")];
        names.push("/notes/back\\nslash\\.md".into());
        #[cfg(unix)]
        names.extend(as_path(b"/notes/caf\xe9.md".to_vec()));
        for note in &names {
            write(dir.path(), note, &Rope::from("words\nmore")).unwrap();
            assert_eq!(read(dir.path(), note), Some(Rope::from("words\nmore")));
            assert_eq!(list(dir.path()).unwrap(), std::slice::from_ref(note));
            clear(dir.path(), note);
        }
        // One from before, when the path was written as it is.
        let old = Path::new("/notes/a\\new.md");
        fs::write(file(dir.path(), old), "/notes/a\\new.md\nwords").unwrap();
        assert_eq!(list(dir.path()).unwrap(), [old.to_owned()]);
        assert_eq!(read(dir.path(), old), Some(Rope::from("words")));
    }

    #[test]
    fn lists_what_no_file_holds() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("recovery");
        assert_eq!(list(&folder).unwrap(), Vec::<PathBuf>::new());
        let gone = dir.path().join("Đã mất.md");
        let differs = dir.path().join("differs.md");
        let same = dir.path().join("same.md");
        fs::write(&differs, "theirs").unwrap();
        fs::write(&same, "words").unwrap();
        for note in [&gone, &differs, &same] {
            write(&folder, note, &Rope::from("words")).unwrap();
        }
        fs::write(folder.join("stray.txt"), "not one of ours").unwrap();
        let mut expected = vec![gone, differs];
        expected.sort();
        assert_eq!(list(&folder).unwrap(), expected);
        assert_eq!(read(&folder, &same), None);
    }
}
