//! Limits that catch something becoming many times slower, not a few percent.
//! They are about ten times what docs/PERFORMANCE.md measured, so that a busy
//! machine passes. Release builds only:
//!
//!     cargo test --release -p notanib-core --test speed
#![cfg(not(debug_assertions))]

use notanib_core::fold::Query;
use notanib_core::library::Library;
use notanib_core::{markdown, store};
use std::fs;
use std::hint::black_box;
use std::time::{Duration, Instant};

/// The best of a few runs, which a busy machine disturbs least.
fn within(what: &str, limit: Duration, mut work: impl FnMut()) {
    let best = (0..7)
        .map(|_| {
            let started = Instant::now();
            work();
            started.elapsed()
        })
        .min()
        .unwrap();
    println!("{what}: {best:.2?}, limit {limit:?}");
    assert!(best <= limit, "{what} took {best:.2?}, limit {limit:?}");
}

#[test]
fn stays_fast() {
    let ms = Duration::from_millis;
    let dir = tempfile::tempdir().unwrap();
    let paragraph = "## Buổi sáng\n\nMột buổi **sáng** yên tĩnh, tôi mở *trang giấy* trắng.\n\n";
    let text = paragraph.repeat(1_000_000 / paragraph.len());
    let note = dir.path().join("note.md");
    fs::write(&note, &text).unwrap();

    within("load 1 MB", ms(10), || {
        black_box(store::load(&note).unwrap());
    });
    within("style 1 MB", ms(60), || {
        black_box(markdown::highlight(&text));
    });
    let contents = store::load(&note).unwrap();
    within("save 1 MB", ms(250), || {
        store::save(&note, &contents, Some(&contents)).unwrap();
    });

    let many = dir.path().join("many");
    for folder in 0..20 {
        let folder = many.join(folder.to_string());
        fs::create_dir_all(&folder).unwrap();
        for note in 0..100 {
            fs::write(folder.join(format!("{note}.md")), "words").unwrap();
        }
    }
    within("list 2,000 notes", ms(60), || {
        assert_eq!(store::scan(&many).unwrap().len(), 2_000);
    });

    // As much text as in 10,000 notes of 3 KB. The goal is 50 ms
    // on a person's computer. CI has a few slow cores.
    let page = "Một buổi sáng yên tĩnh, she folded a paper boat and let it go. ".repeat(230);
    for (index, note) in store::scan(&many).unwrap().iter().enumerate() {
        fs::write(&note.path, format!("{page}\n\nđẹp {index}")).unwrap();
    }
    let notes = store::scan(&many).unwrap();
    let library = Library::default().refreshed(&notes);
    for words in ["a", "dep 1999", "paper boat", "nowhere to be found"] {
        let query = Query::new(words);
        within(words, ms(200), || {
            black_box(library.search(&query, 50, None));
        });
    }
}
