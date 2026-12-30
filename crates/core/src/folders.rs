//! The folders that notes are kept in. There can be many, anywhere, and none is
//! inside another, or its notes would be there twice.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use crate::store::slow;

/// How a folder that is to be added stands to those there are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fits {
    Yes,
    /// It is this one.
    Same(PathBuf),
    /// It is inside this one, and its notes are there already.
    Inside(PathBuf),
    /// This one is inside it.
    Around(PathBuf),
}

/// How long the app waits for a disk before it goes on without its answer.
pub const ANSWER_WITHIN: Duration = Duration::from_millis(250);

/// Asks the disk about each of these at the same time. Nothing where no answer
/// came in time: a drive that is gone from the network can take minutes.
pub fn ask<T: Send + 'static>(
    paths: &[PathBuf],
    question: impl Fn(&Path) -> T + Clone + Send + 'static,
) -> Vec<Option<T>> {
    let (sender, answers) = mpsc::channel();
    for (at, path) in paths.iter().cloned().enumerate() {
        let (sender, question) = (sender.clone(), question.clone());
        let ask = move || {
            slow::wait("ask");
            // Nobody may be waiting any more.
            let _ = sender.send((at, question(&path)));
        };
        let _ = std::thread::Builder::new().name("ask".into()).spawn(ask);
    }
    drop(sender);
    let mut all: Vec<Option<T>> = paths.iter().map(|_| None).collect();
    let until = Instant::now() + ANSWER_WITHIN;
    while let Ok((at, answer)) =
        answers.recv_timeout(until.saturating_duration_since(Instant::now()))
    {
        all[at] = Some(answer);
    }
    all
}

/// Those that are there, as far as is known in time.
pub fn there(folders: &[PathBuf]) -> Vec<PathBuf> {
    let there = ask(folders, Path::is_dir);
    let there = folders
        .iter()
        .zip(there)
        .filter(|(_, it)| *it == Some(true));
    there.map(|(folder, _)| folder.clone()).collect()
}

/// Links are followed, and on most disks capitals don't count.
pub fn fits(new: &Path, folders: &[PathBuf]) -> Fits {
    let all: Vec<PathBuf> = [new]
        .into_iter()
        .chain(folders.iter().map(PathBuf::as_path))
        .map(Path::to_owned)
        .collect();
    let whole = ask(&all, |path| path.canonicalize().ok());
    // One that can't be reached is where it says.
    let mut whole = all.into_iter().zip(whole);
    let mut whole = whole
        .by_ref()
        .map(|(path, whole)| whole.flatten().unwrap_or(path));
    let new = whole.next().unwrap_or_default();
    for (folder, there) in folders.iter().zip(whole) {
        if there == new {
            return Fits::Same(folder.clone());
        } else if new.starts_with(&there) {
            return Fits::Inside(folder.clone());
        } else if there.starts_with(&new) {
            return Fits::Around(folder.clone());
        }
    }
    Fits::Yes
}

/// The one of these that a note or a folder is in.
pub fn holding<'a>(path: &Path, folders: &'a [PathBuf]) -> Option<&'a Path> {
    let mut folders = folders.iter().map(PathBuf::as_path);
    folders.find(|folder| path.starts_with(folder))
}

/// What a folder is called.
pub fn name(folder: &Path) -> String {
    let name = folder.file_name().unwrap_or(folder.as_os_str());
    name.to_string_lossy().into_owned()
}

/// The disk that a folder is on, if it is one that can be unplugged.
pub fn disk(folder: &Path) -> Option<String> {
    let mut parts = folder.strip_prefix("/Volumes").ok()?.iter();
    Some(parts.next()?.to_string_lossy().into_owned())
}

/// Where a folder is, from the outside in, as people know it: without the parts
/// of the path that only the system cares about.
fn parts(folder: &Path, home: Option<&Path>) -> Vec<String> {
    let parts = |path: &Path| -> Vec<String> {
        let names = path
            .iter()
            .filter(|name| *name != OsStr::new("/") && *name != OsStr::new("\\"));
        names.map(|it| it.to_string_lossy().into_owned()).collect()
    };
    if let Ok(inside) = folder.strip_prefix("/Volumes") {
        return parts(inside);
    }
    let Some(inside) = home.and_then(|home| folder.strip_prefix(home).ok()) else {
        return parts(folder);
    };
    let library = Path::new("Library");
    if let Ok(inside) = inside.strip_prefix(library.join("Mobile Documents")) {
        let mut parts = parts(inside);
        if let Some(app) = parts.first_mut() {
            "iCloud Drive".clone_into(app);
        }
        return parts;
    }
    if let Ok(inside) = inside.strip_prefix(library.join("CloudStorage")) {
        let mut parts = parts(inside);
        if let Some(service) = parts.first_mut() {
            // "GoogleDrive-someone@example.com" and "OneDrive-Personal".
            let name = service.split('-').next().unwrap_or_default();
            *service = match name {
                "GoogleDrive" => "Google Drive".to_owned(),
                name => name.to_owned(),
            };
        }
        return parts;
    }
    let mut all = parts(inside);
    if all.len() < 2 {
        // Right in the home folder, or the home folder itself.
        all.splice(0..0, home.map(name));
    }
    all
}

/// The way to a folder, with its name: "Documents › Writing".
pub fn way(folder: &Path, home: Option<&Path>) -> String {
    parts(folder, home).join(" \u{203a} ")
}

/// Where a folder is, without its name: "Documents".
pub fn place(folder: &Path, home: Option<&Path>) -> String {
    let mut parts = parts(folder, home);
    if parts.len() > 1 {
        parts.pop();
    }
    parts.join(" \u{203a} ")
}

/// Whether another of them has the same name, so that both have to say where
/// they are.
pub fn has_namesake(folder: &Path, folders: &[PathBuf]) -> bool {
    let mine = name(folder);
    folders
        .iter()
        .any(|other| other != folder && name(other) == mine)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn a_folder_is_only_there_once() {
        let dir = tempfile::tempdir().unwrap();
        let path = |name: &str| dir.path().join(name);
        for name in ["a/in/it", "b", "ab"] {
            fs::create_dir_all(path(name)).unwrap();
        }
        let folders = [path("b"), path("a")];
        assert_eq!(fits(&path("a"), &folders), Fits::Same(path("a")));
        assert_eq!(fits(&path("a/in/.."), &folders), Fits::Same(path("a")));
        assert_eq!(fits(&path("a/in"), &folders), Fits::Inside(path("a")));
        assert_eq!(fits(&path("a/in/it"), &folders), Fits::Inside(path("a")));
        assert_eq!(fits(dir.path(), &folders), Fits::Around(path("b")));
        assert_eq!(fits(&path("ab"), &folders), Fits::Yes);
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(path("a"), path("link")).unwrap();
            assert_eq!(fits(&path("link"), &folders), Fits::Same(path("a")));
        }
        assert_eq!(holding(&path("a/in/x.md"), &folders), Some(&*folders[1]));
        assert_eq!(holding(&path("ab/x.md"), &folders), None);
    }

    #[test]
    fn places_are_said_as_people_know_them() {
        let home = Path::new("/Users/ada");
        let way = |path: &str| way(Path::new(path), Some(home));
        assert_eq!(way("/Users/ada/Documents/Writing"), "Documents › Writing");
        assert_eq!(way("/Users/ada/Writing"), "ada › Writing");
        assert_eq!(way("/Users/ada"), "ada");
        assert_eq!(
            way("/Users/ada/Library/Mobile Documents/com~apple~CloudDocs/Recipes"),
            "iCloud Drive › Recipes"
        );
        assert_eq!(
            way("/Users/ada/Library/CloudStorage/GoogleDrive-a@b.example/My Drive/Notes"),
            "Google Drive › My Drive › Notes"
        );
        assert_eq!(way("/Volumes/Travel Drive/Travel"), "Travel Drive › Travel");
        assert_eq!(way("/srv/notes"), "srv › notes");
        let place = |path: &str| place(Path::new(path), Some(home));
        assert_eq!(place("/Users/ada/Documents/Writing"), "Documents");
        assert_eq!(place("/Users/ada/Writing"), "ada");
        assert_eq!(place("/Volumes/Stick"), "Stick");
        assert_eq!(
            disk(Path::new("/Volumes/Stick/a")).as_deref(),
            Some("Stick")
        );
        assert_eq!(disk(Path::new("/Users/ada")), None);
    }

    #[test]
    fn only_folders_with_the_same_name_say_where_they_are() {
        let folders = ["/a/Notes", "/b/Notes", "/a/Recipes"].map(PathBuf::from);
        assert!(has_namesake(&folders[0], &folders));
        assert!(!has_namesake(&folders[2], &folders));
    }

    #[test]
    fn a_disk_that_does_not_answer_is_not_waited_for() {
        let paths = ["/a", "/slow", "/b"].map(PathBuf::from);
        let start = Instant::now();
        let answers = ask(&paths, |path| {
            if path.ends_with("slow") {
                std::thread::sleep(ANSWER_WITHIN * 20);
            }
            path.to_owned()
        });
        assert!(start.elapsed() < ANSWER_WITHIN * 10);
        assert_eq!(answers[1], None);
        assert_eq!(answers[0].as_deref(), Some(Path::new("/a")));
        assert_eq!(answers[2].as_deref(), Some(Path::new("/b")));
        assert!(ask(&[], |path| path.is_dir()).is_empty());
    }
}
