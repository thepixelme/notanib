//! Notes to start from, and the entry for a day.
//!
//! Both are ordinary notes in the notes folder. notanib brings a few templates
//! of its own, and they become files when someone first changes one.

use crate::store::{self, LoadError};
use std::fs;
use std::io;
use std::ops::Range;
use std::path::{Path, PathBuf};

/// The folder that templates are in, at the top of the notes.
pub const TEMPLATES: &str = "Templates";
/// And the one for the days.
pub const JOURNAL: &str = "Journal";
/// The template that a day starts from.
pub const DAY: &str = "Journal";

/// What there is before anyone makes their own.
pub const BUILT_IN: [(&str, &str); 3] = [
    (DAY, include_str!("templates/Journal.md")),
    ("Meeting", include_str!("templates/Meeting.md")),
    ("Project", include_str!("templates/Project.md")),
];

/// What a template can ask to have filled in.
#[derive(Clone, Debug)]
pub struct Now {
    /// As the writer would write it: "Tuesday, 29 December 2026".
    pub date: String,
    pub time: String,
}

/// Whether a folder, as in `NoteEntry::folder`, is the one for templates or
/// inside it.
pub fn is_for_templates(folder: &str) -> bool {
    let first = folder.split('/').next().unwrap_or_default();
    first.eq_ignore_ascii_case(TEMPLATES)
}

/// Puts the date, the time and the note's title where a template has `{{date}}`,
/// `{{time}}` and `{{title}}`. Anything else in braces is the writer's own.
pub fn fill(template: &str, title: &str, now: &Now) -> String {
    let mut filled = String::with_capacity(template.len() + 64);
    let mut rest = template;
    while let Some(at) = rest.find("{{") {
        filled.push_str(&rest[..at]);
        rest = &rest[at..];
        let asked = rest.find("}}").and_then(|end| {
            let with = match rest[2..end].trim().to_ascii_lowercase().as_str() {
                "date" => &now.date,
                "time" => &now.time,
                "title" => title,
                _ => return None,
            };
            Some((with, end + 2))
        });
        let (with, len) = asked.unwrap_or(("{", 1));
        filled.push_str(with);
        rest = &rest[len..];
    }
    filled.push_str(rest);
    filled
}

/// Where to start writing: the first empty item of a list, or the first line
/// with an empty one before it. If there is neither, the end.
pub fn first_gap(text: &str) -> usize {
    let mut at = 0;
    let mut before = "";
    for line in text.split_inclusive('\n') {
        let words = line.trim_end_matches(['\r', '\n']);
        let item = matches!(words.trim(), "-" | "*" | "+" | "- [ ]" | "* [ ]" | "+ [ ]");
        if item && words.ends_with(' ') {
            return at + words.len();
        }
        if at > 0 && words.is_empty() && before.trim_end_matches(['\r', '\n']).is_empty() {
            return at;
        }
        at += line.len();
        before = line;
    }
    text.len()
}

/// A folder at the top of the notes. One that differs only in its capitals is
/// the same one, as it is on a Mac.
fn folder(root: &Path, name: &str) -> PathBuf {
    let exact = root.join(name);
    let mut alike = None;
    for entry in fs::read_dir(root).into_iter().flatten().flatten() {
        let found = entry.file_name();
        if found == name {
            return exact;
        }
        let same = found.to_string_lossy().eq_ignore_ascii_case(name);
        if same && entry.path().is_dir() {
            alike = Some(entry.path());
        }
    }
    alike.unwrap_or(exact)
}

/// The note in a folder with this title, whichever kind of file it is.
fn titled(folder: &Path, title: &str) -> Option<PathBuf> {
    let mut found = None;
    for entry in fs::read_dir(folder).ok()?.flatten() {
        let path = entry.path();
        let same = store::title(&path).eq_ignore_ascii_case(title);
        if same && store::is_note(&path) && path.is_file() {
            // The one we would make, if there are two.
            if path.extension().is_some_and(|ext| ext == "md") {
                return Some(path);
            }
            found = Some(path);
        }
    }
    found
}

/// What a template says: its file if there is one, or else what we bring.
pub fn read(root: &Path, name: &str) -> Result<String, LoadError> {
    match titled(&folder(root, TEMPLATES), name) {
        Some(path) => Ok(store::load(&path)?.text.to_string()),
        None => Ok(built_in(name).unwrap_or_default().to_owned()),
    }
}

fn built_in(name: &str) -> Option<&'static str> {
    let ours = BUILT_IN.iter().find(|(ours, _)| *ours == name)?;
    Some(ours.1)
}

/// Makes files of the templates we bring, so that they can be changed, and
/// returns the folder. What is there already stays as it is.
pub fn write_built_in(root: &Path) -> io::Result<PathBuf> {
    let folder = folder(root, TEMPLATES);
    fs::create_dir_all(&folder)?;
    for (name, text) in BUILT_IN {
        if titled(&folder, name).is_some() {
            continue;
        }
        match store::create_only(&folder.join(format!("{name}.md")), text) {
            Err(error) if error.kind() != io::ErrorKind::AlreadyExists => return Err(error),
            _ => {}
        }
    }
    Ok(folder)
}

/// Makes a file of one we bring, along with the others, and says where it is.
pub fn to_change(root: &Path, name: &str) -> io::Result<PathBuf> {
    let folder = write_built_in(root)?;
    titled(&folder, name).ok_or_else(|| io::ErrorKind::NotFound.into())
}

/// Keeps a note's text as a template. Beside the first one ours are written too,
/// or they would seem to be gone.
pub fn keep(root: &Path, name: &str, text: &str) -> io::Result<PathBuf> {
    let mut folder = folder(root, TEMPLATES);
    let inside = fs::read_dir(&folder).into_iter().flatten().flatten();
    if !inside
        .map(|entry| entry.path())
        .any(|path| store::is_note(&path))
    {
        folder = write_built_in(root)?;
    }
    store::create_with(&folder, name, |_| text.to_owned())
}

/// Starts a note from a template, named after it. Says where to write first.
pub fn start(
    folder: &Path,
    name: &str,
    template: &str,
    now: &Now,
) -> io::Result<(PathBuf, Range<usize>)> {
    let path = store::create_with(folder, name, |title| fill(template, title, now))?;
    let gap = first_gap(&fill(template, &store::title(&path), now));
    Ok((path, gap..gap))
}

/// The entry for a day, given as "2026-12-29". Without a place to write if it
/// was there already, and then it is as it was left.
pub fn open_day(
    root: &Path,
    day: &str,
    now: &Now,
) -> Result<(PathBuf, Option<Range<usize>>), LoadError> {
    let journal = folder(root, JOURNAL);
    if let Some(path) = titled(&journal, day) {
        return Ok((path, None));
    }
    let template = read(root, DAY)?;
    let text = fill(&template, day, now);
    fs::create_dir_all(&journal).map_err(LoadError::Io)?;
    let path = journal.join(format!("{day}.md"));
    match store::create_only(&path, &text) {
        Ok(()) => {
            let gap = first_gap(&text);
            Ok((path, Some(gap..gap)))
        }
        // Another program made it in the meantime.
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok((path, None)),
        Err(error) => Err(LoadError::Io(error)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> Now {
        Now {
            date: "Thứ Ba, 29 tháng 12, 2026".to_owned(),
            time: "19:24".to_owned(),
        }
    }

    #[test]
    fn fills_in_what_it_knows_and_leaves_the_rest() {
        let fill = |text| fill(text, "{{date}}", &now());
        assert_eq!(
            fill("# {{date}}\n{{ Time }}"),
            "# Thứ Ba, 29 tháng 12, 2026\n19:24"
        );
        // What was filled in isn't filled in again.
        assert_eq!(fill("{{title}}"), "{{date}}");
        for same in [
            "{{other}}",
            "{{",
            "}}",
            "{{date",
            "{date}",
            "ế {{ế}} {{}}",
            "",
        ] {
            assert_eq!(fill(same), same);
        }
        assert_eq!(fill("{{{time}}}"), "{19:24}");
        assert_eq!(fill("{{x {{time}}"), "{{x 19:24");
    }

    #[test]
    fn writing_starts_in_the_first_gap() {
        let at = |text: &str| first_gap(text);
        assert_eq!(at("# A\n\n\n\n## B\n"), 5);
        assert_eq!(at("# A\r\n\r\n\r\n## B"), 7);
        assert_eq!(at("# A\n\n- \n"), 7);
        assert_eq!(at("# A\n\n- [ ] \n"), 11);
        assert_eq!(at("# A\n\n---\n"), 9);
        assert_eq!(at("\n\nA"), 1);
        assert_eq!(at(""), 0);
        for (name, text) in BUILT_IN {
            assert!(at(text) < text.len(), "{name}");
        }
    }

    #[test]
    fn a_day_is_made_once_and_never_written_over() {
        let dir = tempfile::tempdir().unwrap();
        let (path, gap) = open_day(dir.path(), "2026-12-29", &now()).unwrap();
        assert_eq!(path, dir.path().join("Journal/2026-12-29.md"));
        assert!(gap.is_some());
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("# Thứ Ba, 29 tháng 12, 2026\n"), "{text}");
        assert!(!text.contains("{{"));
        fs::write(&path, "mine").unwrap();
        assert_eq!(
            open_day(dir.path(), "2026-12-29", &now()).unwrap(),
            (path.clone(), None)
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), "mine");
        // Nothing else was put among the notes.
        assert!(!dir.path().join(TEMPLATES).exists());
    }

    #[test]
    fn a_day_kept_as_another_kind_of_file_is_that_day() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("journal")).unwrap();
        let theirs = dir.path().join("journal/2026-12-29.markdown");
        fs::write(&theirs, "theirs").unwrap();
        let (path, gap) = open_day(dir.path(), "2026-12-29", &now()).unwrap();
        assert_eq!((path, gap), (theirs, None));
    }

    #[test]
    fn a_day_starts_from_the_writer_s_own_template() {
        let dir = tempfile::tempdir().unwrap();
        let mine = to_change(dir.path(), DAY).unwrap();
        fs::write(&mine, "{{title}}, {{date}}").unwrap();
        let (path, _) = open_day(dir.path(), "2026-12-29", &now()).unwrap();
        let text = fs::read_to_string(path).unwrap();
        assert_eq!(text, "2026-12-29, Thứ Ba, 29 tháng 12, 2026");
        // One that can't be read stops it, rather than being passed over.
        fs::write(&mine, [0xff, 0xfe, 0x00]).unwrap();
        assert!(open_day(dir.path(), "2026-12-30", &now()).is_err());
        assert!(!dir.path().join("Journal/2026-12-30.md").exists());
    }

    #[test]
    fn ours_become_files_without_touching_theirs() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join(TEMPLATES)).unwrap();
        let theirs = dir.path().join(TEMPLATES).join("Meeting.md");
        fs::write(&theirs, "theirs").unwrap();
        write_built_in(dir.path()).unwrap();
        assert_eq!(fs::read_to_string(theirs).unwrap(), "theirs");
        assert_eq!(read(dir.path(), "Meeting").unwrap(), "theirs");
        assert_eq!(read(dir.path(), "Project").unwrap(), BUILT_IN[2].1);
        // Two of the same name are both kept.
        let second = keep(dir.path(), "Meeting", "mine").unwrap();
        assert_eq!(second, dir.path().join(TEMPLATES).join("Meeting 2.md"));
        // The first one someone keeps doesn't take the place of ours.
        let dir = tempfile::tempdir().unwrap();
        keep(dir.path(), "Trip", "mine").unwrap();
        let count = fs::read_dir(dir.path().join(TEMPLATES)).unwrap().count();
        assert_eq!(count, 4);
    }

    #[test]
    fn a_note_is_named_after_its_template() {
        let dir = tempfile::tempdir().unwrap();
        let begin = || start(dir.path(), "Trip", "# {{title}}\n\n- ", &now()).unwrap();
        assert_eq!(begin().0, dir.path().join("Trip.md"));
        let (path, gap) = begin();
        assert_eq!(path, dir.path().join("Trip 2.md"));
        assert_eq!(fs::read_to_string(path).unwrap(), "# Trip 2\n\n- ");
        assert_eq!(gap, 12..12);
    }

    #[test]
    fn knows_the_folder_for_templates() {
        assert!(is_for_templates("Templates"));
        assert!(is_for_templates("templates/Work"));
        assert!(!is_for_templates("Work/Templates"));
        assert!(!is_for_templates("Templates for cakes"));
        assert!(!is_for_templates(""));
    }
}
