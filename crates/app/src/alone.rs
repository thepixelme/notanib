//! One notanib at a time. Two would write over each other's bookmarks, folders
//! and Quick Note. A Mac sees to it itself. On Windows every start is a program of
//! its own, so a second one tells the first what it was asked for, and ends.

use futures::StreamExt;
use futures::channel::mpsc::{self, UnboundedReceiver};
use gpui::App;
use notanib_core::{store, watch};
use std::fs::{self, File, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How long the first has to answer. It may be busy with a big note.
const ANSWER_WITHIN: Duration = Duration::from_secs(5);
const LOOK_EVERY: Duration = Duration::from_millis(20);

/// Held for as long as this is the only one. The system lets go of it however the
/// program ends.
pub struct Alone {
    _lock: Option<File>,
    asked: PathBuf,
}

/// Nothing if another one runs, which has been told. `folder` is where the state
/// is kept: with another `NOTANIB_HOME` there is nothing to share.
pub fn begin(folder: &Path, note: Option<&Path>) -> Option<Alone> {
    let asked = folder.join("asked");
    let alone = |lock| {
        Some(Alone {
            _lock: lock,
            asked: asked.clone(),
        })
    };
    let lock = fs::create_dir_all(&asked).and_then(|()| {
        let mut options = File::options();
        let options = options.read(true).write(true).create(true).truncate(false);
        options.open(folder.join("running.lock"))
    });
    let lock = match lock {
        Ok(lock) => lock,
        Err(error) => {
            // Better two than none.
            log::warn!("can't tell whether notanib runs already: {error}");
            return alone(None);
        }
    };
    let mut question = None;
    let start = Instant::now();
    loop {
        match lock.try_lock() {
            Ok(()) => {
                // Nobody is left to answer it.
                if let Some(question) = &question {
                    let _ = fs::remove_file(question);
                }
                return alone(Some(lock));
            }
            Err(TryLockError::WouldBlock) => {}
            Err(TryLockError::Error(error)) => {
                log::warn!("can't tell whether notanib runs already: {error}");
                return alone(None);
            }
        }
        match &question {
            None => match ask(&asked, note) {
                Ok(file) => question = Some(file),
                Err(error) => {
                    log::error!("notanib runs already, and can't be told: {error}");
                    return None;
                }
            },
            Some(file) if !file.exists() => return None,
            Some(file) if start.elapsed() > ANSWER_WITHIN => {
                log::error!("notanib runs already, and doesn't answer");
                let _ = fs::remove_file(file);
                return None;
            }
            Some(_) => {}
        }
        std::thread::sleep(LOOK_EVERY);
    }
}

/// Leaves a file that says what to open. An empty one is for the window alone.
fn ask(asked: &Path, note: Option<&Path>) -> io::Result<PathBuf> {
    let_it_come_forward();
    let file = asked.join(format!("{}.txt", std::process::id()));
    let note = note.map(|note| note.to_string_lossy().into_owned());
    store::put(&file, note.unwrap_or_default().as_bytes())?;
    Ok(file)
}

/// Takes what was asked for, each only once.
fn take(asked: &Path) -> Vec<Option<PathBuf>> {
    let files = fs::read_dir(asked).into_iter().flatten().flatten();
    let files = files.map(|file| file.path());
    // Those that are still being written have another ending.
    let files = files.filter(|file| file.extension().is_some_and(|it| it == "txt"));
    let taken = files.filter_map(|file| {
        let note = fs::read_to_string(&file).ok()?;
        fs::remove_file(&file).ok()?;
        Some((!note.is_empty()).then(|| PathBuf::from(note)))
    });
    taken.collect()
}

impl Alone {
    /// Opens what later starts ask for.
    pub fn listen(self, cx: &mut App) {
        let (tell, told) = mpsc::unbounded();
        let watching = watch::watch(&self.asked, move |_| {
            let _ = tell.unbounded_send(());
        });
        let watching = match watching {
            Ok(watching) => watching,
            Err(error) => {
                log::warn!("won't hear of a second start: {error}");
                return std::mem::forget(self);
            }
        };
        self.answer(told, watching, cx);
    }

    /// `watching` is kept for as long.
    fn answer(self, mut told: UnboundedReceiver<()>, watching: impl Sized + 'static, cx: &App) {
        cx.spawn(async move |cx| {
            // All of it. Naming one part would keep only that, and let the lock go.
            let alone = self;
            // The first look is for what was asked before anybody listened.
            loop {
                let asked = alone.asked.clone();
                let notes = cx
                    .background_executor()
                    .spawn(async move { take(&asked) })
                    .await;
                cx.update(|cx| {
                    for note in notes {
                        crate::ready::open(note, cx);
                    }
                });
                if told.next().await.is_none() {
                    break;
                }
            }
            drop(watching);
        })
        .detach();
    }
}

/// Windows lets only the program that someone just used bring a window to the
/// front. That is this one, and it hands that on.
#[expect(unsafe_code)]
fn let_it_come_forward() {
    const ANY: u32 = u32::MAX;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn AllowSetForegroundWindow(process: u32) -> i32;
    }
    // SAFETY: it takes a number and touches no memory of ours.
    unsafe {
        AllowSetForegroundWindow(ANY);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui::test]
    fn it_is_the_only_one_for_as_long_as_it_listens(cx: &mut gpui::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let first = begin(dir.path(), None).unwrap();
        let (_tell, told) = mpsc::unbounded();
        cx.update(|cx| first.answer(told, (), cx));
        cx.run_until_parked();
        let lock = File::open(dir.path().join("running.lock")).unwrap();
        assert!(matches!(lock.try_lock(), Err(TryLockError::WouldBlock)));
    }

    #[test]
    fn a_second_one_tells_the_first_and_ends() {
        let dir = tempfile::tempdir().unwrap();
        let first = begin(dir.path(), None).expect("it is the first");
        for note in [Some(Path::new(r"C:\Notes\Bút máy.md")), None] {
            std::thread::scope(|scope| {
                let second = scope.spawn(|| begin(dir.path(), note).is_none());
                let start = Instant::now();
                let told = loop {
                    let told = take(&first.asked);
                    if !told.is_empty() {
                        break told;
                    }
                    assert!(start.elapsed() < ANSWER_WITHIN);
                    std::thread::sleep(LOOK_EVERY);
                };
                assert_eq!(told, [note.map(Path::to_owned)]);
                assert!(second.join().unwrap(), "there would be two");
            });
        }
        // Once it is gone, the next is the first.
        drop(first);
        assert!(begin(dir.path(), None).is_some());
    }

    #[test]
    fn one_that_waits_for_the_first_to_end_takes_its_place() {
        let dir = tempfile::tempdir().unwrap();
        let first = begin(dir.path(), None).unwrap();
        std::thread::scope(|scope| {
            let next = scope.spawn(|| begin(dir.path(), None).is_some());
            std::thread::sleep(LOOK_EVERY * 5);
            drop(first);
            assert!(next.join().unwrap());
        });
        assert!(take(&dir.path().join("asked")).is_empty());
    }
}
