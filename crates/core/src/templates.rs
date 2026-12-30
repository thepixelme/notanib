//! Notes to start from.
//!
//! They are ordinary notes in the notes folder. notanib brings a few templates
//! of its own, and they become files when someone first changes one.

use crate::store::{self, LoadError, NoteEntry};
use std::collections::HashSet;
use std::fs;
use std::io;
use std::ops::Range;
use std::path::{Path, PathBuf};

/// The folder that templates are in, at the top of the notes.
pub const TEMPLATES: &str = "Templates";

/// What there is before anyone makes their own.
pub const BUILT_IN: [(&str, &str); 3] = [
    ("Journal", include_str!("templates/Journal.md")),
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

/// Something a template can ask to have filled in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Date,
    Time,
    Title,
}

/// How a template asks for the date.
pub const DATE: &str = "{{date}}";

impl Field {
    /// What stands in its place in the template itself.
    pub fn name(self) -> &'static str {
        match self {
            Self::Date => "Today\u{2019}s date",
            Self::Time => "Time",
            Self::Title => "Name of the note",
        }
    }
}

/// Everything in a text that is to be filled in: `{{date}}`, `{{time}}` and
/// `{{title}}`. Anything else in braces is the writer's own.
pub fn fields(text: &str) -> Vec<(Range<usize>, Field)> {
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(next) = text[at..].find("{{") {
        at += next;
        let inside = &text[at + 2..];
        let end = inside.find("}}");
        let field = end.and_then(
            |end| match inside[..end].trim().to_ascii_lowercase().as_str() {
                "date" => Some((end, Field::Date)),
                "time" => Some((end, Field::Time)),
                "title" => Some((end, Field::Title)),
                _ => None,
            },
        );
        if let Some((end, field)) = field {
            let end = at + end + 4;
            found.push((at..end, field));
            at = end;
        } else {
            at += 1;
        }
    }
    found
}

/// Puts the date, the time and the note's title where a template asks for them.
pub fn fill(template: &str, title: &str, now: &Now) -> String {
    let mut filled = String::with_capacity(template.len() + 64);
    let mut at = 0;
    for (range, field) in fields(template) {
        filled.push_str(&template[at..range.start]);
        filled.push_str(match field {
            Field::Date => &now.date,
            Field::Time => &now.time,
            Field::Title => title,
        });
        at = range.end;
    }
    filled.push_str(&template[at..]);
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

/// One that notes can start from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Template {
    pub name: String,
    /// Inside the folder for templates.
    pub folder: String,
    /// None for one of ours that isn't a file yet.
    pub path: Option<PathBuf>,
    /// Another folder of notes has one that is called the same.
    pub is_twin: bool,
}

impl Template {
    pub fn text(&self) -> Result<String, LoadError> {
        match &self.path {
            Some(path) => Ok(store::load(path)?.text.to_string()),
            None => Ok(built_in(&self.name).unwrap_or_default().to_owned()),
        }
    }

    /// What it goes by where one is remembered: its file, inside the folder for
    /// templates. One of ours has it before there is a file. The second of a name
    /// goes by its whole path.
    pub fn key(&self) -> String {
        if let Some(path) = self.path.as_deref().filter(|_| self.is_twin) {
            return path.to_string_lossy().into_owned();
        }
        let file = self.path.as_deref().and_then(Path::file_name);
        let file = file.map_or_else(
            || format!("{}.md", self.name),
            |file| file.to_string_lossy().into_owned(),
        );
        if self.folder.is_empty() {
            file
        } else {
            format!("{}/{file}", self.folder)
        }
    }
}

/// The key of the template with this file.
pub fn key_of(root: &Path, path: &Path) -> Option<String> {
    let inside = path.strip_prefix(root).ok()?;
    let mut parts = inside.iter().map(|part| part.to_string_lossy());
    let is_one = parts.next().is_some_and(|first| is_for_templates(&first));
    let key = parts.collect::<Vec<_>>().join("/");
    (is_one && !key.is_empty()).then_some(key)
}

/// The templates among some notes, in the order they are shown. Until there is a
/// folder for them they are ours.
pub fn among<'a>(notes: impl Iterator<Item = &'a NoteEntry>, has_folder: bool) -> Vec<Template> {
    let notes = notes.filter(|entry| is_for_templates(&entry.folder));
    let mut all: Vec<_> = notes
        .map(|entry| Template {
            name: entry.title.clone(),
            folder: entry
                .folder
                .split_once('/')
                .map_or("", |(_, inside)| inside)
                .to_owned(),
            path: Some(entry.path.clone()),
            is_twin: false,
        })
        .collect();
    if all.is_empty() && !has_folder {
        all = BUILT_IN
            .map(|(name, _)| Template {
                name: name.to_owned(),
                folder: String::new(),
                path: None,
                is_twin: false,
            })
            .into();
    }
    // Two of a name, one of them another kind of file, are still in one order.
    all.sort_by_cached_key(|it| {
        (
            it.folder.to_lowercase(),
            it.name.to_lowercase(),
            it.path.clone(),
        )
    });
    let mut known = HashSet::new();
    for one in &mut all {
        one.is_twin = !known.insert(one.key());
    }
    all
}

/// All the templates there are in some folders of notes, read from their folders
/// for templates alone.
pub fn list(roots: &[impl AsRef<Path>]) -> Vec<Template> {
    let mut is_there = false;
    let mut notes = Vec::new();
    for root in roots {
        let folder = folder(root.as_ref(), TEMPLATES);
        is_there |= folder.is_dir();
        let mut found = store::scan(&folder).unwrap_or_default();
        for note in &mut found {
            note.folder = if note.folder.is_empty() {
                TEMPLATES.to_owned()
            } else {
                format!("{TEMPLATES}/{}", note.folder)
            };
        }
        notes.extend(found);
    }
    among(notes.iter(), is_there)
}

pub fn has_folder(root: &Path) -> bool {
    folder(root, TEMPLATES).is_dir()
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

/// The folder for templates. `is_first` if there is none in any folder of notes:
/// then ours go in it.
fn ready(root: &Path, is_first: bool) -> io::Result<PathBuf> {
    let folder = folder(root, TEMPLATES);
    if folder.is_dir() {
        Ok(folder)
    } else if is_first {
        write_built_in(root)
    } else {
        fs::create_dir(&folder)?;
        Ok(folder)
    }
}

/// Keeps a text as a template. Beside the first one ours are written too, or
/// they would seem to be gone.
pub fn keep(root: &Path, name: &str, text: &str, is_first: bool) -> io::Result<PathBuf> {
    store::create_with(&ready(root, is_first)?, name, |_| text.to_owned())
}

/// Makes another like this one, beside it. `text` is what it says on screen, if
/// that is ahead of its file.
pub fn copy(root: &Path, one: &Template, text: Option<String>) -> Result<PathBuf, LoadError> {
    let text = text.map_or_else(|| one.text(), Ok)?;
    let beside = one.path.as_deref().and_then(Path::parent);
    let folder = match beside {
        Some(folder) => folder.to_owned(),
        None => ready(root, true).map_err(LoadError::Io)?,
    };
    let name = format!("{} copy", one.name);
    store::create_with(&folder, &name, |_| text.clone()).map_err(LoadError::Io)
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

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> Now {
        Now {
            date: "Thứ Ba, 29 tháng 12, 2026".to_owned(),
            time: "19:24".to_owned(),
        }
    }

    /// Those there are on the disk.
    fn all(root: &Path) -> Result<Vec<Template>, LoadError> {
        let inside = folder(root, TEMPLATES);
        if !inside.is_dir() {
            return Ok(among([].iter(), false));
        }
        let mut notes = store::scan(&inside).map_err(LoadError::Io)?;
        for note in &mut notes {
            let slash = if note.folder.is_empty() { "" } else { "/" };
            note.folder = format!("{TEMPLATES}{slash}{}", note.folder);
        }
        Ok(among(notes.iter(), true))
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
    fn ours_become_files_without_touching_theirs() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join(TEMPLATES)).unwrap();
        let theirs = dir.path().join(TEMPLATES).join("Meeting.md");
        fs::write(&theirs, "theirs").unwrap();
        write_built_in(dir.path()).unwrap();
        assert_eq!(fs::read_to_string(theirs).unwrap(), "theirs");
        let all = all(dir.path()).unwrap();
        assert_eq!(all[1].text().unwrap(), "theirs");
        assert_eq!(all[2].text().unwrap(), BUILT_IN[2].1);
        // Two of the same name are both kept.
        let second = keep(dir.path(), "Meeting", "mine", true).unwrap();
        assert_eq!(second, dir.path().join(TEMPLATES).join("Meeting 2.md"));
        // The first one someone keeps doesn't take the place of ours.
        let dir = tempfile::tempdir().unwrap();
        keep(dir.path(), "Trip", "mine", true).unwrap();
        let count = fs::read_dir(dir.path().join(TEMPLATES)).unwrap().count();
        assert_eq!(count, 4);
    }

    #[test]
    fn a_copy_stands_beside_what_it_is_a_copy_of() {
        let dir = tempfile::tempdir().unwrap();
        let one = all(dir.path()).unwrap()[1].clone();
        let path = copy(dir.path(), &one, None).unwrap();
        assert_eq!(path, dir.path().join("Templates/Meeting copy.md"));
        assert_eq!(fs::read_to_string(path).unwrap(), BUILT_IN[1].1);
        let names = all(dir.path()).unwrap().into_iter().map(|it| it.name);
        let names: Vec<_> = names.collect();
        assert_eq!(names, ["Journal", "Meeting", "Meeting copy", "Project"]);
        let one = all(dir.path()).unwrap()[1].clone();
        let path = copy(dir.path(), &one, Some("ahead".into())).unwrap();
        assert_eq!(store::title(&path), "Meeting copy 2");
        assert_eq!(fs::read_to_string(path).unwrap(), "ahead");
    }

    #[test]
    fn every_template_has_a_key() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let keys = |root| list(&[root]).iter().map(Template::key).collect::<Vec<_>>();
        // Ours, before and after they are files.
        let ours = ["Journal.md", "Meeting.md", "Project.md"];
        assert_eq!(keys(root), ours);
        let path = to_change(root, "Meeting").unwrap();
        assert_eq!(key_of(root, &path).unwrap(), "Meeting.md");
        assert_eq!(keys(root), ours);
        let deep = root.join("Templates/Work/Plan.md");
        fs::create_dir_all(deep.parent().unwrap()).unwrap();
        fs::write(&deep, "plan").unwrap();
        fs::write(root.join("a.md"), "a").unwrap();
        assert_eq!(key_of(root, &deep).unwrap(), "Work/Plan.md");
        assert_eq!(key_of(root, &root.join("a.md")), None);
        assert_eq!(keys(root)[3], "Work/Plan.md");
        fs::remove_file(path).unwrap();
        assert_eq!(keys(root), ["Journal.md", "Project.md", "Work/Plan.md"]);
    }

    #[test]
    fn templates_of_several_folders_are_one_list() {
        let dirs = [(); 2].map(|()| tempfile::tempdir().unwrap());
        let roots: Vec<_> = dirs.iter().map(tempfile::TempDir::path).collect();
        assert_eq!(list(&roots).len(), 3);
        keep(roots[0], "Trip", "a", false).unwrap();
        keep(roots[1], "Trip", "b", false).unwrap();
        keep(roots[1], "Meal", "c", false).unwrap();
        // Ours only come where there was nothing at all.
        let all = list(&roots);
        let names: Vec<_> = all.iter().map(|it| it.name.as_str()).collect();
        assert_eq!(names, ["Meal", "Trip", "Trip"]);
        assert_eq!(all[1].key(), "Trip.md");
        assert_ne!(all[1].key(), all[2].key());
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
