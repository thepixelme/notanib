//! Tells the app that something under a folder changed. File systems merge and
//! drop events, so an event is a reason to look, never the whole story.

use notify::{Event, EventKind, RecursiveMode, Watcher};
use std::path::{Path, PathBuf};

/// Watching stops when this is dropped.
pub struct Watch {
    _watcher: notify::RecommendedWatcher,
}

/// Calls `changed` on another thread after each change under `folder`, with the
/// paths, links resolved, or `None` when anything may have changed. Hidden files
/// and folders, which aren't notes, are left out.
pub fn watch(
    folder: &Path,
    changed: impl Fn(Option<Vec<PathBuf>>) + Send + 'static,
) -> notify::Result<Watch> {
    let root = folder.canonicalize()?;
    let mut watcher = notify::recommended_watcher({
        let root = root.clone();
        move |event: notify::Result<Event>| match event {
            Ok(event) if matches!(event.kind, EventKind::Access(_)) => {}
            Ok(event) if !event.need_rescan() && !event.paths.is_empty() => {
                let mut paths = event.paths;
                paths.retain(|path| !hidden(&root, path));
                if !paths.is_empty() {
                    changed(Some(paths));
                }
            }
            // An error can mean events were lost.
            _ => changed(None),
        }
    })?;
    watcher.watch(&root, RecursiveMode::Recursive)?;
    Ok(Watch { _watcher: watcher })
}

/// Only names below the folder count: it may be inside a hidden one itself.
fn hidden(root: &Path, path: &Path) -> bool {
    path.strip_prefix(root).is_ok_and(|path| {
        path.iter()
            .any(|name| name.as_encoded_bytes().starts_with(b"."))
    })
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
        let _watch = watch(dir.path(), move |paths| {
            let _ = sender.send(paths);
        })
        .unwrap();
        std::fs::write(dir.path().join(".hidden"), "x").unwrap();
        let note = dir.path().canonicalize().unwrap().join("a.md");
        std::fs::write(&note, "x").unwrap();
        // Making the folder itself can still be reported first.
        loop {
            let paths = receiver.recv_timeout(Duration::from_secs(10)).unwrap();
            let paths = paths.unwrap_or_default();
            assert!(!paths.iter().any(|path| path.ends_with(".hidden")));
            if paths.contains(&note) {
                break;
            }
        }
    }
}
