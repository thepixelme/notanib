//! Notes to start from, and the note for a day, which starts from one of them.
//!
//! Both are ordinary notes in the notes folder. notanib brings a few templates
//! of its own, and they become files when someone first changes one.

use crate::store::{self, LoadError, NoteEntry};
use std::fs;
use std::io;
use std::ops::Range;
use std::path::{Path, PathBuf};

/// The folder that templates are in, at the top of the notes.
pub const TEMPLATES: &str = "Templates";
/// And the one for the days.
pub const JOURNAL: &str = "Journal";
/// The template that a day starts from until another is chosen.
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

/// The year, month and day a daily note is for, by the folder it is in and its
/// name. Dates that don't exist are only names.
pub fn day_of(folder: &str, title: &str) -> Option<(i64, u32, u32)> {
    let shape = |(ix, letter): (usize, u8)| match ix {
        4 | 7 => letter == b'-',
        _ => letter.is_ascii_digit(),
    };
    if !folder.eq_ignore_ascii_case(JOURNAL)
        || title.len() != 10
        || !title.bytes().enumerate().all(shape)
    {
        return None;
    }
    let year: i64 = title[..4].parse().ok()?;
    let (month, day): (u32, u32) = (title[5..7].parse().ok()?, title[8..].parse().ok()?);
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let last = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return None,
    };
    (1..=last).contains(&day).then_some((year, month, day))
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
}

impl Template {
    /// What it goes by in the settings.
    pub fn key(&self) -> String {
        if self.folder.is_empty() {
            self.name.clone()
        } else {
            format!("{}/{}", self.folder, self.name)
        }
    }

    pub fn text(&self) -> Result<String, LoadError> {
        match &self.path {
            Some(path) => Ok(store::load(path)?.text.to_string()),
            None => Ok(built_in(&self.name).unwrap_or_default().to_owned()),
        }
    }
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
        })
        .collect();
    if all.is_empty() && !has_folder {
        all = BUILT_IN
            .map(|(name, _)| Template {
                name: name.to_owned(),
                folder: String::new(),
                path: None,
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
    all
}

pub fn has_folder(root: &Path) -> bool {
    folder(root, TEMPLATES).is_dir()
}

/// The same, from the disk.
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

/// The one the daily note starts from: the one that was chosen, or else the
/// first there is, so that there always is one.
pub fn daily<'a>(all: &'a [Template], chosen: &str) -> Option<&'a Template> {
    let chosen = chosen.to_lowercase();
    let is_it = |it: &&Template| it.key().to_lowercase() == chosen;
    all.iter().find(is_it).or(all.first())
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

/// The folder for templates, with ours in it if there was none.
fn ready(root: &Path) -> io::Result<PathBuf> {
    let folder = folder(root, TEMPLATES);
    if folder.is_dir() {
        Ok(folder)
    } else {
        write_built_in(root)
    }
}

/// Keeps a text as a template. Beside the first one ours are written too, or
/// they would seem to be gone.
pub fn keep(root: &Path, name: &str, text: &str) -> io::Result<PathBuf> {
    store::create_with(&ready(root)?, name, |_| text.to_owned())
}

/// Makes another like this one, beside it. `text` is what it says on screen, if
/// that is ahead of its file.
pub fn copy(root: &Path, one: &Template, text: Option<String>) -> Result<PathBuf, LoadError> {
    let text = text.map_or_else(|| one.text(), Ok)?;
    let beside = one.path.as_deref().and_then(Path::parent);
    let folder = match beside {
        Some(folder) => folder.to_owned(),
        None => ready(root).map_err(LoadError::Io)?,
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

/// The note for a day, given as "2026-12-29". Without a place to write if it
/// was there already, and then it is as it was left.
///
/// `chosen` is the template that days start from, as [`Template::key`] has it.
pub fn open_day(
    root: &Path,
    day: &str,
    chosen: &str,
    now: &Now,
) -> Result<(PathBuf, Option<Range<usize>>), LoadError> {
    let journal = folder(root, JOURNAL);
    if let Some(path) = titled(&journal, day) {
        return Ok((path, None));
    }
    let template = match daily(&all(root)?, chosen) {
        Some(template) => template.text()?,
        None => format!("# {DATE}\n\n"),
    };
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
    fn a_day_is_known_by_its_place_and_name() {
        assert_eq!(day_of("Journal", "2026-12-29"), Some((2026, 12, 29)));
        assert_eq!(day_of("journal", "2024-02-29"), Some((2024, 2, 29)));
        for (folder, title) in [
            ("", "2026-12-29"),
            ("Work/Journal", "2026-12-29"),
            ("Journal", "2026-02-29"),
            ("Journal", "2026-13-01"),
            ("Journal", "2026-12-00"),
            ("Journal", "2026-12-29 2"),
            ("Journal", "2026-1-290"),
            ("Journal", "\u{e9}26-12-29"),
        ] {
            assert_eq!(day_of(folder, title), None, "{folder}/{title}");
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
        let (path, gap) = open_day(dir.path(), "2026-12-29", DAY, &now()).unwrap();
        assert_eq!(path, dir.path().join("Journal/2026-12-29.md"));
        assert!(gap.is_some());
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("# Thứ Ba, 29 tháng 12, 2026\n"), "{text}");
        assert!(!text.contains("{{"));
        fs::write(&path, "mine").unwrap();
        assert_eq!(
            open_day(dir.path(), "2026-12-29", DAY, &now()).unwrap(),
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
        let (path, gap) = open_day(dir.path(), "2026-12-29", DAY, &now()).unwrap();
        assert_eq!((path, gap), (theirs, None));
    }

    #[test]
    fn a_day_starts_from_the_writer_s_own_template() {
        let dir = tempfile::tempdir().unwrap();
        let mine = to_change(dir.path(), DAY).unwrap();
        fs::write(&mine, "{{title}}, {{date}}").unwrap();
        let (path, _) = open_day(dir.path(), "2026-12-29", DAY, &now()).unwrap();
        let text = fs::read_to_string(path).unwrap();
        assert_eq!(text, "2026-12-29, Thứ Ba, 29 tháng 12, 2026");
        // One that can't be read stops it, rather than being passed over.
        fs::write(&mine, [0xff, 0xfe, 0x00]).unwrap();
        assert!(open_day(dir.path(), "2026-12-30", DAY, &now()).is_err());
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
        let all = all(dir.path()).unwrap();
        assert_eq!(all[1].text().unwrap(), "theirs");
        assert_eq!(all[2].text().unwrap(), BUILT_IN[2].1);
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
    fn one_of_them_always_is_the_daily_one() {
        let dir = tempfile::tempdir().unwrap();
        let text = |day: &str, chosen: &str| {
            let (path, _) = open_day(dir.path(), day, chosen, &now()).unwrap();
            fs::read_to_string(path).unwrap()
        };
        assert!(text("2026-12-01", "project").contains("## Goal"));
        // That one is gone, so it is the first.
        assert!(text("2026-12-02", "Trip").contains("## On my mind"));
        let templates = write_built_in(dir.path()).unwrap();
        fs::create_dir(templates.join("Work")).unwrap();
        fs::write(templates.join("Work/Day.md"), "at work").unwrap();
        assert_eq!(text("2026-12-03", "Work/Day"), "at work");
        // Nothing is left to start from, and ours don't come back by themselves.
        fs::remove_dir_all(templates.join("Work")).unwrap();
        for (name, _) in BUILT_IN {
            fs::remove_file(templates.join(format!("{name}.md"))).unwrap();
        }
        assert!(all(dir.path()).unwrap().is_empty());
        assert_eq!(text("2026-12-04", DAY), "# Thứ Ba, 29 tháng 12, 2026\n\n");
        let first = keep(dir.path(), "Mine", "mine").unwrap();
        assert_eq!(fs::read_dir(first.parent().unwrap()).unwrap().count(), 1);
        assert_eq!(text("2026-12-05", DAY), "mine");
    }

    #[test]
    fn a_copy_stands_beside_what_it_is_a_copy_of() {
        let dir = tempfile::tempdir().unwrap();
        let one = all(dir.path()).unwrap()[1].clone();
        let path = copy(dir.path(), &one, None).unwrap();
        assert_eq!(path, dir.path().join("Templates/Meeting copy.md"));
        assert_eq!(fs::read_to_string(path).unwrap(), BUILT_IN[1].1);
        let names: Vec<_> = all(dir.path()).unwrap().iter().map(Template::key).collect();
        assert_eq!(names, ["Journal", "Meeting", "Meeting copy", "Project"]);
        let one = all(dir.path()).unwrap()[1].clone();
        let path = copy(dir.path(), &one, Some("ahead".into())).unwrap();
        assert_eq!(store::title(&path), "Meeting copy 2");
        assert_eq!(fs::read_to_string(path).unwrap(), "ahead");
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
