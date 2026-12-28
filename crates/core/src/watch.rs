//! Tells the app that something under a folder changed. The event says only
//! that: file systems merge and drop events, so the app looks for itself.

use notify::{Event, EventKind, RecursiveMode, Watcher};
use std::path::Path;

/// Watching stops when this is dropped.
pub struct Watch {
    _watcher: notify::RecommendedWatcher,
}

/// Calls `changed` on another thread after each change under `folder`.
pub fn watch(folder: &Path, changed: impl Fn() + Send + 'static) -> notify::Result<Watch> {
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<Event>| {
        // An error can mean events were lost, so it counts as a change.
        if !matches!(&event, Ok(event) if matches!(event.kind, EventKind::Access(_))) {
            changed();
        }
    })?;
    watcher.watch(folder, RecursiveMode::Recursive)?;
    Ok(Watch { _watcher: watcher })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn reports_a_new_file() {
        let dir = tempfile::tempdir().unwrap();
        let (sender, receiver) = mpsc::channel();
        let _watch = watch(dir.path(), move || {
            let _ = sender.send(());
        })
        .unwrap();
        std::fs::write(dir.path().join("a.md"), "x").unwrap();
        assert!(receiver.recv_timeout(Duration::from_secs(10)).is_ok());
    }
}
