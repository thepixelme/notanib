//! Makes up versions of a folder of notes, and times keeping and searching them.
//! See docs/PERFORMANCE.md. The versions go into a new folder, which is deleted.
//!
//!     cargo run --release -p notanib-core --example past -- FOLDER WORDS...

use notanib_core::fold::Query;
use notanib_core::history::{History, Why};
use notanib_core::past::{self, Past};
use notanib_core::store;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

const VERSIONS: usize = 12;

fn main() {
    let mut args = std::env::args().skip(1);
    let root = PathBuf::from(args.next().expect("a folder"));
    let notes = store::scan(&root).expect("a readable folder");
    let texts = notes.iter().filter_map(|note| store::load(&note.path).ok());
    let texts: Vec<String> = texts.map(|note| note.text.to_string()).collect();
    let folder = std::env::temp_dir().join(format!("notanib-past-{}", std::process::id()));
    let mut history = History::new(&folder);
    let start = SystemTime::now() - Duration::from_secs(86_400 * 300);
    let at = Instant::now();
    let mut slowest = Duration::ZERO;
    for (ix, note) in notes.iter().enumerate() {
        let mut parts: Vec<&str> = texts[ix % texts.len()].split_inclusive("\n\n").collect();
        for version in 0..VERSIONS {
            // A paragraph of another note comes in, and one of this goes.
            let other = &texts[(ix * 31 + version * 7 + 1) % texts.len()];
            let other = other.split_inclusive("\n\n").nth(1).unwrap_or("New.\n\n");
            let place = (ix + version * 5) % parts.len();
            parts[place] = other;
            let time = start + Duration::from_secs((ix * VERSIONS + version) as u64 * 60);
            let one = Instant::now();
            let added = history.add(&note.path, &parts.concat(), Why::Written, time);
            added.expect("a disk that takes it");
            slowest = slowest.max(one.elapsed());
        }
    }
    let count = notes.len() * VERSIONS;
    println!(
        "{count} versions of {} notes, {:.1} MB, {:.2?} each, the slowest {slowest:.1?}",
        notes.len(),
        history.size() as f64 / 1e6,
        at.elapsed() / count as u32,
    );
    let at = Instant::now();
    let files = past::files(&mut history, std::slice::from_ref(&root));
    println!("listed in {:.1?}", at.elapsed());
    let at = Instant::now();
    let past = Past::default().refreshed(&files);
    println!("read in {:.1?}", at.elapsed());
    let at = Instant::now();
    let past = past.refreshed(&files);
    println!("looked at again in {:.1?}", at.elapsed());
    for words in args {
        let mut times = Vec::new();
        let mut found = Default::default();
        for _ in 0..50 {
            let at = Instant::now();
            found = past.search(&Query::new(&words), 50);
            times.push(at.elapsed());
        }
        times.sort();
        println!(
            "{words:?}: {} found, p50 {:.1?}, worst {:.1?}",
            found.total, times[25], times[49]
        );
    }
    std::fs::remove_dir_all(&folder).expect("its own folder");
}
