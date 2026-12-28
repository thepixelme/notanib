//! Copies of unsaved text, kept only while a note can't be saved normally.
//!
//! Each is a plain text file: the note's path on the first line, then its text.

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
    writeln!(out, "{}", note.display())?;
    for chunk in text.chunks() {
        out.write_all(chunk.as_bytes())?;
    }
    out.into_inner()?.sync_all()?;
    fs::rename(temporary, path)
}

pub fn read(folder: &Path, note: &Path) -> Option<Rope> {
    let text = fs::read_to_string(file(folder, note)).ok()?;
    let (path, text) = text.split_once('\n')?;
    (path == note.display().to_string()).then(|| Rope::from(text))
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
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let Some((note, _)) = text.split_once('\n') else {
            continue;
        };
        let note = PathBuf::from(note);
        let Some(copy) = read(folder, &note) else {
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
