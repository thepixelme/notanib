//! Keeps the links in other notes right when a note is renamed or moved.
//!
//! This writes in files that nobody has open, so it is careful. Each is read
//! again first, only addresses change, a file that another program changes in
//! the meantime is left alone, the text from before stays in the versions, and
//! all of it can be taken back.

use crate::Rope;
use crate::keeper::Keeper;
use crate::links::{Move, with_pieces};
use crate::store::{self, Contents};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Rewritten {
    pub path: PathBuf,
    before: Contents,
    after: Contents,
}

/// What became of the notes with links in them.
#[derive(Clone, Debug, Default)]
pub struct Relinked {
    pub done: Vec<Rewritten>,
    /// The notes that couldn't be written, and why. Their links are as they were.
    pub failed: Vec<(PathBuf, String)>,
}

/// Writes the links in these notes anew, once the note itself has moved. They
/// are named as before it, as [`crate::library::Library::wrong_after`] does.
/// Notes that are open belong to whoever has them open, and are not for this.
pub fn relink(notes: &[PathBuf], moved: &Move, keeper: &Keeper) -> Relinked {
    let mut all = Relinked::default();
    for note in notes {
        let path = moved.now(note);
        match rewrite(note, path, moved, keeper) {
            Ok(Some(done)) => all.done.push(done),
            Ok(None) => {}
            Err(why) => all.failed.push((path.to_owned(), why)),
        }
    }
    all
}

fn rewrite(
    note: &Path,
    path: &Path,
    moved: &Move,
    keeper: &Keeper,
) -> Result<Option<Rewritten>, String> {
    let before = store::load(path).map_err(|error| error.to_string())?;
    let text = before.text.to_string();
    let pieces = moved.pieces(note, &text);
    if pieces.is_empty() {
        return Ok(None);
    }
    let after = Contents {
        text: Rope::from(with_pieces(&text, &pieces)),
        bom: before.bom,
    };
    write(path, &before, &after, keeper)?;
    Ok(Some(Rewritten {
        path: path.to_owned(),
        before,
        after,
    }))
}

fn write(path: &Path, from: &Contents, to: &Contents, keeper: &Keeper) -> Result<(), String> {
    store::save(path, to, Some(from)).map_err(|error| error.to_string())?;
    keeper.changed(path, &from.text, None, &to.text);
    Ok(())
}

impl Relinked {
    /// Takes it back. A note that says something else by now keeps what it says,
    /// and is among the failed.
    pub fn undo(self, keeper: &Keeper) -> Self {
        let mut back = Self::default();
        for Rewritten {
            path,
            before,
            after,
        } in self.done
        {
            match write(&path, &after, &before, keeper) {
                Ok(()) => back.done.push(Rewritten {
                    path,
                    before: after,
                    after: before,
                }),
                Err(why) => back.failed.push((path, why)),
            }
        }
        back
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::History;
    use crate::keeper::Keep;
    use crate::library::Library;
    use std::fs;
    use std::time::Duration;

    #[test]
    fn a_rename_keeps_every_link_right_and_can_be_taken_back() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("notes");
        fs::create_dir_all(root.join("T")).unwrap();
        let put = |name: &str, text: &str| fs::write(root.join(name), text).unwrap();
        let read = |name: &str| fs::read_to_string(root.join(name)).unwrap();
        put("a.md", "\u{feff}see [b](b.md)\r\nand [[b]]");
        put("T/c.md", "[b](../b.md) ![p](p.png)");
        put("T/late.md", "[b](../b.md)");
        put("other.md", "b.md is not a link");
        put("b.md", "[me](b.md)");
        let library = Library::default().refreshed(&store::scan(&root).unwrap());
        let before = library.names(&[&root]);
        let old = root.join("b.md");
        let from = library.linking_to(&old, &before);
        let names: Vec<_> = from
            .iter()
            .map(|(it, at)| (it.title.as_str(), at.len()))
            .collect();
        assert!(names.contains(&("a", 2)) && names.contains(&("c", 1)));
        assert_eq!(names.len(), 3);

        let new = store::rename(&old, "new name").unwrap();
        let after = Library::default().refreshed(&store::scan(&root).unwrap());
        let after = after.names(&[&root]);
        let moved = Move {
            from: &old,
            to: &new,
            before: &before,
            after: &after,
        };
        let wrong = library.wrong_after(&moved);
        assert_eq!(wrong.len(), 4);
        // Gone since, and that is no reason to stop.
        fs::remove_file(root.join("T/late.md")).unwrap();
        let versions = dir.path().join("versions");
        let keeper = Keeper::start(&versions, Keep::Year);
        let done = relink(&wrong, &moved, &keeper);
        assert_eq!((done.done.len(), done.failed.len()), (3, 1));
        assert_eq!(
            read("a.md"),
            "\u{feff}see [b](new%20name.md)\r\nand [[new name]]"
        );
        assert_eq!(read("T/c.md"), "[b](../new%20name.md) ![p](p.png)");
        assert_eq!(read("new name.md"), "[me](new%20name.md)");

        // Someone wrote in one of them, which counts for more.
        put("T/c.md", "mine");
        let back = done.undo(&keeper);
        assert_eq!((back.done.len(), back.failed.len()), (2, 1));
        assert_eq!(read("a.md"), "\u{feff}see [b](b.md)\r\nand [[b]]");
        assert_eq!(read("T/c.md"), "mine");
        assert!(keeper.finish(Duration::from_secs(20)));
        let mut history = History::new(&versions);
        let kept = history.of(&root.join("a.md")).unwrap();
        let log = history.read(&kept).unwrap();
        assert!(log.versions().len() >= 2);
    }
}
