//! Times searching a folder of notes. See docs/PERFORMANCE.md.
//!
//!     cargo run --release -p notanib-core --example search -- FOLDER WORDS...

use notanib_core::fold::Query;
use notanib_core::library::Library;
use notanib_core::store;
use std::path::PathBuf;
use std::time::Instant;

fn main() {
    let mut args = std::env::args().skip(1);
    let folder = PathBuf::from(args.next().expect("a folder"));
    let at = Instant::now();
    let notes = store::scan(&folder).expect("a readable folder");
    println!("{} notes, listed in {:.1?}", notes.len(), at.elapsed());
    let at = Instant::now();
    let library = Library::default().refreshed(&notes);
    println!("read in {:.1?}", at.elapsed());
    let at = Instant::now();
    let library = library.refreshed(&notes);
    println!("looked at again in {:.1?}", at.elapsed());
    for words in args {
        let mut times = Vec::new();
        let mut found = Default::default();
        for _ in 0..50 {
            let at = Instant::now();
            found = library.search(&Query::new(&words), 50, None);
            times.push(at.elapsed());
        }
        times.sort();
        let best = found.hits.first();
        println!(
            "{words:?}: {} found, p50 {:.1?}, worst {:.1?}, first {:?}: {:?}",
            found.total,
            times[25],
            times[49],
            best.map(|hit| &hit.title),
            best.and_then(|hit| hit.snippet.as_ref())
                .map(|snippet| &snippet.text),
        );
    }
    if std::env::var_os("STAY").is_some() {
        std::thread::sleep(std::time::Duration::from_secs(5));
    }
}
