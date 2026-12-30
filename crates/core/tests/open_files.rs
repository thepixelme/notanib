//! A system lets a program have only so many files open, 256 on a Mac for an app
//! opened from the Dock. Whatever a day of writing does over and over has to
//! close its files. Alone in its own process, where nothing else opens any.
#![cfg(unix)]

use notanib_core::keeper::{Keep, Keeper};
use notanib_core::note::NoteFile;
use notanib_core::{Rope, recovery, store};
use std::fs;

const TIMES: u64 = 60;

fn open_files() -> usize {
    fs::read_dir("/dev/fd").unwrap().count()
}

#[test]
fn a_day_of_writing_leaves_no_file_open() {
    let dir = tempfile::tempdir().unwrap();
    let notes = dir.path().join("notes");
    fs::create_dir(&notes).unwrap();
    let path = notes.join("a.md");
    fs::write(&path, "0").unwrap();
    let keeper = Keeper::start(&dir.path().join("history"), Keep::Year);
    let mut file = NoteFile::open(&path).unwrap().kept_by(&keeper);
    let check = |what: &str, act: &mut dyn FnMut(u64)| {
        act(0);
        keeper.ask(|_| ()).recv().unwrap();
        let before = open_files();
        (1..=TIMES).for_each(&mut *act);
        keeper.ask(|_| ()).recv().unwrap();
        let after = open_files();
        assert!(
            after < before + 10,
            "{what}: {before} files open before, {after} after"
        );
    };

    check("saving", &mut |time| {
        file.save(&Rope::from(format!("{time} words")), time + 1)
            .unwrap();
    });
    check("recovery copies", &mut |time| {
        let words = Rope::from(time.to_string());
        recovery::write(&dir.path().join("recovery"), &path, &words).unwrap();
    });
    check("exporting", &mut |_| {
        store::put(&dir.path().join("a.pdf"), b"pages").unwrap();
    });
    check("new notes, renamed and moved", &mut |time| {
        let new = store::create_with(&notes, "new", |_| "words".into()).unwrap();
        let new = store::rename(&new, &format!("note {time}")).unwrap();
        store::move_to(&new, &notes, "folder").unwrap();
    });
    check("reading the folder", &mut |time| {
        if time < 20 {
            store::scan(&notes).unwrap();
            store::load(&path).unwrap();
        }
    });
}
