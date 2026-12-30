//! Times what links cost in a folder of notes. See docs/PERFORMANCE.md.
//!
//!     cargo run --release -p notanib-core --example links -- FOLDER

use notanib_core::library::Library;
use notanib_core::links::{Move, Names};
use notanib_core::store;
use std::path::{Path, PathBuf};
use std::time::Instant;

fn main() {
    let folder = PathBuf::from(std::env::args().nth(1).expect("a folder"));
    let notes = store::scan(&folder).expect("a readable folder");
    let at = Instant::now();
    let library = Library::default().refreshed(&notes);
    println!("{} notes read in {:.1?}", notes.len(), at.elapsed());
    let at = Instant::now();
    let before = library.names(&[&folder]);
    println!("names in {:.1?}", at.elapsed());
    let note = &notes[notes.len() / 2].path;
    let at = Instant::now();
    let found = library.linking_to(note, &before);
    println!("{} notes link to one, in {:.1?}", found.len(), at.elapsed());
    let to = note.with_file_name("Another name.md");
    let paths = notes.iter().map(|it| it.path.as_path());
    let paths = paths.map(|it| if it == note { to.as_path() } else { it });
    let after = Names::new(&[&folder], paths.collect::<Vec<&Path>>());
    let at = Instant::now();
    let wrong = library.wrong_after(&Move {
        from: note,
        to: &to,
        before: &before,
        after: &after,
    });
    println!(
        "{} wrong after a rename, in {:.1?}",
        wrong.len(),
        at.elapsed()
    );
}
