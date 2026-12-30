//! An open note's file: what the app last saw on disk, and whether it is safe
//! to write over it.

use crate::keeper::Keeper;
use crate::recovery;
use crate::store::{self, Contents, LoadError, SaveError, Stamp};
use crop::Rope;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub struct NoteFile {
    path: PathBuf,
    /// What the file held when last read or written. Saving refuses to replace
    /// anything else.
    known: Contents,
    /// The buffer version last written, so saves that finish out of order
    /// can't put older text back.
    version: u64,
    /// The one last kept in the recovery folder, for the same reason.
    aside: u64,
    /// The file as this app last left it.
    written: Option<Stamp>,
    /// Told of every change to the file.
    keeper: Option<Keeper>,
}

/// What a fresh look at the file found.
#[derive(Debug)]
pub enum Disk {
    Same,
    Changed(Contents),
    Missing,
    Unreadable(LoadError),
}

impl NoteFile {
    pub fn open(path: &Path) -> Result<Self, LoadError> {
        Ok(Self {
            path: path.to_owned(),
            known: store::load(path)?,
            version: 0,
            aside: 0,
            written: None,
            keeper: None,
        })
    }

    pub fn kept_by(mut self, keeper: &Keeper) -> Self {
        self.keeper = Some(keeper.clone());
        self
    }

    /// A note whose file is gone or can't be read, for showing a recovery copy.
    pub fn without_a_file(path: &Path) -> Self {
        Self {
            path: path.to_owned(),
            known: Contents::default(),
            version: 0,
            aside: 0,
            written: None,
            keeper: None,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn text(&self) -> &Rope {
        &self.known.text
    }

    /// Writes `text`, unless the file changed since it was last seen or a newer
    /// version was already written.
    pub fn save(&mut self, text: &Rope, version: u64) -> Result<(), SaveError> {
        if version <= self.version {
            return Ok(());
        }
        self.write(text, version, true)
    }

    /// Writes `text` whatever the file holds now. Only for when the writer has
    /// seen the conflict and chosen this.
    pub fn overwrite(&mut self, text: &Rope, version: u64) -> Result<(), SaveError> {
        // What is about to be replaced may have never been seen here.
        if self.keeper.is_some() {
            let theirs = match self.look() {
                Disk::Changed(theirs) => Some(theirs),
                Disk::Unreadable(LoadError::NotText) => {
                    let text = store::guess(&self.path).map_err(SaveError::Io)?;
                    Some(Contents { text, bom: false })
                }
                _ => None,
            };
            if let Some(theirs) = theirs {
                self.accept(theirs, self.version, None);
            }
        }
        self.write(text, version, false)
    }

    fn write(&mut self, text: &Rope, version: u64, check: bool) -> Result<(), SaveError> {
        let new = Contents {
            text: text.clone(),
            bom: self.known.bom,
        };
        if !check || new != self.known {
            let stamp = store::save(&self.path, &new, check.then_some(&self.known))?;
            self.written = Some(stamp);
            if let Some(keeper) = &self.keeper {
                keeper.saved(&self.path, &self.known.text, text);
            }
            self.known = new;
        }
        self.version = self.version.max(version);
        Ok(())
    }

    /// The file as this app last wrote it, if it did.
    pub fn written(&self) -> Option<Stamp> {
        self.written
    }

    /// Whether the file is still the one this app wrote, going by its date, size
    /// and identity. Cheap, unlike looking.
    pub fn is_as_written(&self) -> bool {
        self.written.is_some() && self.written == Stamp::read(&self.path).ok()
    }

    pub fn look(&self) -> Disk {
        match store::load(&self.path) {
            Ok(contents) if contents == self.known => Disk::Same,
            Ok(contents) => Disk::Changed(contents),
            Err(LoadError::Io(error)) if error.kind() == io::ErrorKind::NotFound => Disk::Missing,
            Err(error) => Disk::Unreadable(error),
        }
    }

    /// Takes the disk's version as the one to build on. `aside` is what the
    /// writer had that wasn't saved.
    pub fn accept(&mut self, contents: Contents, version: u64, aside: Option<&Rope>) {
        if let Some(keeper) = &self.keeper
            && (contents.text != self.known.text || aside.is_some())
        {
            keeper.changed(&self.path, &self.known.text, aside, &contents.text);
        }
        self.known = contents;
        self.version = version;
        self.written = None;
    }

    /// Writes `text` to a new file beside this one, and returns that.
    pub fn save_beside(&self, text: &Rope, version: u64) -> io::Result<Self> {
        let contents = Contents {
            text: text.clone(),
            bom: self.known.bom,
        };
        Ok(Self {
            path: store::save_beside(&self.path, &contents)?,
            known: contents,
            version,
            aside: 0,
            written: None,
            keeper: self.keeper.clone(),
        })
    }

    pub fn save_as(&mut self, path: &Path, text: &Rope, version: u64) -> Result<(), SaveError> {
        let contents = Contents {
            text: text.clone(),
            bom: self.known.bom,
        };
        // Another note may be in that place.
        let replaced = self.keeper.as_ref().and_then(|_| store::load(path).ok());
        let stamp = store::save(path, &contents, None)?;
        if let (Some(keeper), Some(replaced)) = (&self.keeper, replaced) {
            // It is another note, so however short, what it said is a version.
            keeper.settle(path);
            keeper.saved(path, &replaced.text, text);
        }
        *self = Self {
            path: path.to_owned(),
            known: contents,
            version,
            aside: 0,
            written: Some(stamp),
            keeper: self.keeper.take(),
        };
        Ok(())
    }

    /// Keeps `text` in the recovery folder, unless a newer one is there.
    pub fn keep_aside(&mut self, recovery: &Path, text: &Rope, version: u64) -> io::Result<()> {
        if version >= self.aside {
            recovery::write(recovery, &self.path, text)?;
            self.aside = version;
        }
        Ok(())
    }

    /// The file holds this version, so an older copy has done its work.
    pub fn clear_aside(&self, recovery: &Path, version: u64) {
        if version >= self.aside {
            recovery::clear(recovery, &self.path);
        }
    }

    /// The file has another path now, whoever moved it.
    pub fn moved_to(&mut self, path: &Path) {
        path.clone_into(&mut self.path);
    }

    pub fn rename(&mut self, title: &str) -> io::Result<()> {
        self.path = store::rename(&self.path, title)?;
        Ok(())
    }

    /// Moves the file to a folder inside `root`.
    pub fn move_to(&mut self, root: &Path, folder: &str) -> io::Result<()> {
        self.path = store::move_to(&self.path, root, folder)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn note(text: &str) -> (tempfile::TempDir, NoteFile) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.md");
        fs::write(&path, text).unwrap();
        let file = NoteFile::open(&path).unwrap();
        (dir, file)
    }

    #[test]
    fn a_late_save_cannot_put_older_text_back() {
        let (_dir, mut file) = note("");
        file.save(&Rope::from("newer"), 7).unwrap();
        file.save(&Rope::from("older"), 5).unwrap();
        assert_eq!(fs::read_to_string(file.path()).unwrap(), "newer");
    }

    #[test]
    fn a_late_save_cannot_put_an_older_copy_aside() {
        let (dir, mut file) = note("start");
        let recovery = dir.path().join("recovery");
        file.keep_aside(&recovery, &Rope::from("newer"), 7).unwrap();
        file.keep_aside(&recovery, &Rope::from("older"), 5).unwrap();
        file.clear_aside(&recovery, 5);
        let kept = || recovery::read(&recovery, file.path());
        assert_eq!(kept(), Some(Rope::from("newer")));
        file.clear_aside(&recovery, 7);
        assert_eq!(kept(), None);
    }

    #[test]
    fn a_change_by_another_program_stops_saving_until_it_is_resolved() {
        let (_dir, mut file) = note("start");
        fs::write(file.path(), "theirs").unwrap();
        let mine = Rope::from("mine");
        assert!(matches!(file.save(&mine, 1), Err(SaveError::Changed)));
        assert_eq!(fs::read_to_string(file.path()).unwrap(), "theirs");
        assert!(matches!(file.look(), Disk::Changed(c) if c.text == "theirs"));
        file.overwrite(&mine, 1).unwrap();
        assert!(matches!(file.look(), Disk::Same));
        file.save(&Rope::from("mine too"), 2).unwrap();
        assert_eq!(fs::read_to_string(file.path()).unwrap(), "mine too");
    }

    #[test]
    fn nothing_that_is_replaced_is_lost() {
        use crate::keeper::{Keep, Keeper};
        let (dir, file) = note("start");
        let keeper = Keeper::start(&dir.path().join("history"), Keep::Year);
        let mut file = file.kept_by(&keeper);
        let path = file.path().to_owned();
        let say = |text: &str| Rope::from(text);
        fs::write(&path, "theirs").unwrap();
        file.overwrite(&say("mine"), 1).unwrap();
        fs::write(&path, "theirs again").unwrap();
        let theirs = store::load(&path).unwrap();
        file.accept(theirs, 2, Some(&say("not saved")));
        let other = dir.path().join("other.md");
        fs::write(&other, "another note").unwrap();
        file.save_as(&other, &say("over it"), 3).unwrap();
        let versions = |note: &Path| {
            let note = note.to_owned();
            let asked = keeper.ask(move |history| {
                let id = history.of(&note).unwrap();
                let mut all = Vec::new();
                history.read(&id).unwrap().each(|_, text| {
                    all.push(text.to_owned());
                    true
                });
                all
            });
            asked.recv().unwrap()
        };
        assert_eq!(
            versions(&path),
            ["start", "theirs", "mine", "not saved", "theirs again"]
        );
        assert_eq!(versions(&other), ["another note", "over it"]);
    }

    #[test]
    fn a_note_with_a_new_file_has_versions_too() {
        use crate::keeper::{Keep, Keeper};
        let (dir, file) = note("start");
        let keeper = Keeper::start(&dir.path().join("history"), Keep::Year);
        let file = file.kept_by(&keeper);
        let mine = Rope::from("words of mine that are long enough to be missed");
        let beside = file.save_beside(&mine, 1).unwrap();
        let other = dir.path().join("other.md");
        let mut again = NoteFile::open(file.path()).unwrap().kept_by(&keeper);
        again.save_as(&other, &mine, 1).unwrap();
        for mut new in [beside, again] {
            new.save(&Rope::from("x"), 2).unwrap();
            let path = new.path().to_owned();
            let said = keeper.ask(move |history| {
                let id = history.of(&path)?;
                let mut first = None;
                history.read(&id).ok()?.each(|_, text| {
                    first = Some(text.to_owned());
                    false
                });
                first
            });
            assert_eq!(said.recv().unwrap(), Some(mine.to_string()));
        }
    }

    #[test]
    fn what_is_not_ordinary_text_becomes_a_version_too() {
        use crate::keeper::{Keep, Keeper};
        let (dir, file) = note("start");
        let keeper = Keeper::start(&dir.path().join("history"), Keep::Year);
        let mut file = file.kept_by(&keeper);
        let path = file.path().to_owned();
        for (version, theirs) in [
            &b"caf\xe9"[..],
            b"\xff\xfec\0a\0f\0\xe9\0",
            b"\xfe\xff\0c\0a\0f\0\xe9",
        ]
        .into_iter()
        .enumerate()
        {
            let version = version as u64 + 1;
            fs::write(&path, theirs).unwrap();
            let mine = Rope::from(format!("mine {version}"));
            file.overwrite(&mine, version).unwrap();
            assert_eq!(file.text(), &mine);
        }
        let said = keeper.ask(move |history| {
            let id = history.of(&path).unwrap();
            let mut all = Vec::new();
            history.read(&id).unwrap().each(|_, text| {
                all.push(text.to_owned());
                true
            });
            all
        });
        let said = said.recv().unwrap();
        let theirs = said.iter().filter(|text| *text == "caf\u{e9}");
        assert_eq!(theirs.count(), 3, "{said:?}");
    }

    #[test]
    fn a_deleted_note_is_not_recreated_by_autosave() {
        let (_dir, mut file) = note("start");
        fs::remove_file(file.path()).unwrap();
        assert!(matches!(
            file.save(&Rope::from("x"), 1),
            Err(SaveError::Missing)
        ));
        assert!(matches!(file.look(), Disk::Missing));
        file.overwrite(&Rope::from("x"), 1).unwrap();
        assert!(file.path().exists());
    }

    #[test]
    fn knows_its_own_writing_from_another_program_s() {
        let (_dir, mut file) = note("start");
        assert!(!file.is_as_written());
        file.save(&Rope::from("mine"), 1).unwrap();
        assert!(file.is_as_written());
        // Windows dates files by a clock that ticks every few milliseconds. In
        // the same tick it can't tell, and the next save still reads the file.
        std::thread::sleep(std::time::Duration::from_millis(20));
        fs::write(file.path(), "them").unwrap();
        assert!(!file.is_as_written());
        fs::remove_file(file.path()).unwrap();
        assert!(!file.is_as_written());
    }

    #[cfg(unix)]
    #[test]
    fn another_file_as_long_and_as_old_is_not_our_own() {
        let (dir, mut file) = note("start");
        file.save(&Rope::from("mine"), 1).unwrap();
        let date = fs::metadata(file.path()).unwrap().modified().unwrap();
        let theirs = dir.path().join("theirs");
        fs::write(&theirs, "them").unwrap();
        let open = fs::File::options().write(true).open(&theirs).unwrap();
        open.set_modified(date).unwrap();
        fs::rename(&theirs, file.path()).unwrap();
        assert!(!file.is_as_written());
    }

    #[test]
    fn saving_unchanged_text_does_not_touch_the_file() {
        let (_dir, mut file) = note("same");
        let before = fs::metadata(file.path()).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        file.save(&Rope::from("same"), 3).unwrap();
        let after = fs::metadata(file.path()).unwrap().modified().unwrap();
        assert_eq!(before, after);
    }
}
