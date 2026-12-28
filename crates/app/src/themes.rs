//! Theme files: the five that come with notanib, and the ones in the writer's
//! themes folder. A theme is colours in a TOML file and nothing else.
//!
//! Files come from other people, so nothing in one is trusted. A file is read
//! only if it is small and ordinary, what it says is cut to a safe length
//! before it is shown, and theme.rs keeps its colours readable.

use crate::theme::{Colors, Theme};
use gpui::{Rgba, WindowAppearance, rgb};
use serde::de::{Error, IgnoredAny};
use serde::{Deserialize, Deserializer};
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

const BUILT_IN: [(&str, &str); 5] = [
    (DEFAULT, include_str!("../themes/bordeaux-heritage.toml")),
    // Known by these ids since before they had their present names. Someone's
    // choice is kept by id, so the ids stay.
    (
        "european-atelier",
        include_str!("../themes/european-atelier.toml"),
    ),
    (
        "japanese-stationery",
        include_str!("../themes/japanese-stationery.toml"),
    ),
    (
        "contemporary-minimalism",
        include_str!("../themes/contemporary-minimalism.toml"),
    ),
    ("original", include_str!("../themes/original.toml")),
];
const DEFAULT: &str = "bordeaux-heritage";

/// The version of the format this notanib reads.
const FORMAT: i64 = 1;
/// A theme is about 1 KB. Anything much larger isn't one.
const LARGEST: u64 = 64 * 1024;
/// More than anyone would pick from a menu.
const MOST: usize = 100;

#[derive(Clone, Debug, PartialEq)]
pub struct Pair {
    light: Theme,
    dark: Theme,
    /// The file's own colours that couldn't be read as they were.
    moved: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// A name of ours, or a file name with its `.toml`. Never both.
    pub id: String,
    pub name: String,
    colors: Result<Pair, String>,
}

impl Entry {
    pub fn is_built_in(&self) -> bool {
        BUILT_IN.iter().any(|(id, _)| *id == self.id)
    }

    pub fn is_broken(&self) -> bool {
        self.colors.is_err()
    }

    /// What the writer should know about a theme they chose.
    pub fn remark(&self) -> Option<String> {
        match &self.colors {
            Ok(pair) if pair.moved.is_empty() => None,
            Ok(pair) => Some(format!(
                "\u{201c}{}\u{201d} had colours too close to read, so notanib is using clearer ones for: {}.",
                self.name,
                pair.moved.join(", ")
            )),
            Err(error) => Some(format!(
                "The theme \u{201c}{}\u{201d} has a mistake, so it isn't in use: {error}",
                self.name
            )),
        }
    }
}

pub struct Themes {
    folder: PathBuf,
    entries: Vec<Entry>,
    chosen: String,
    /// The last colours that worked.
    now: Pair,
    /// The system is set to increase contrast.
    pub clearer: bool,
}

impl Themes {
    pub fn load(folder: &Path, chosen: Option<&str>) -> Self {
        let entries = list(folder);
        // Ours always parse: a test reads them all.
        let now = entries.iter().find_map(|entry| entry.colors.clone().ok());
        let mut this = Self {
            folder: folder.to_owned(),
            entries,
            chosen: chosen.unwrap_or(DEFAULT).to_owned(),
            now: now.expect("the themes that come with notanib are valid"),
            clearer: false,
        };
        this.settle();
        this
    }

    fn settle(&mut self) {
        if let Some(Ok(pair)) = self.chosen().map(|entry| entry.colors.clone()) {
            self.now = pair;
        }
    }

    /// Looks at the folder again. Says whether anything is different.
    pub fn reload(&mut self) -> bool {
        let entries = list(&self.folder);
        if entries == self.entries {
            return false;
        }
        self.entries = entries;
        self.settle();
        true
    }

    /// Changes to a theme, unless it can't be used.
    pub fn choose(&mut self, id: &str) -> bool {
        let usable = self
            .entries
            .iter()
            .any(|entry| entry.id == id && !entry.is_broken());
        if usable {
            id.clone_into(&mut self.chosen);
            self.settle();
        }
        usable
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn entry(&self, id: &str) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.id == id)
    }

    /// The theme the writer chose. None if its file is gone.
    pub fn chosen(&self) -> Option<&Entry> {
        self.entry(&self.chosen)
    }

    pub fn chosen_id(&self) -> &str {
        &self.chosen
    }

    /// Why the chosen theme isn't the one on screen.
    pub fn problem(&self) -> Option<String> {
        match self.chosen() {
            Some(entry) if entry.is_broken() => entry.remark(),
            Some(_) => None,
            None => Some(format!(
                "The theme file \u{201c}{}\u{201d} is gone. Choose another theme from the View menu.",
                clean(&self.chosen, 60)
            )),
        }
    }

    pub fn at(&self, appearance: WindowAppearance) -> Theme {
        let theme = match appearance {
            WindowAppearance::Dark | WindowAppearance::VibrantDark => self.now.dark,
            WindowAppearance::Light | WindowAppearance::VibrantLight => self.now.light,
        };
        if self.clearer { theme.clearer() } else { theme }
    }

    /// The folder, made if it isn't there yet.
    pub fn folder(&self) -> io::Result<&Path> {
        fs::create_dir_all(&self.folder)?;
        Ok(&self.folder)
    }

    /// Copies a theme into the folder and gives its id. Never replaces a file:
    /// the writer may have changed the one that is there.
    pub fn install(&mut self, from: &Path) -> Result<String, String> {
        let text = read(from)?;
        let (name, _) = parse(&text)?;
        let same = self.entries.iter().find(|entry| {
            !entry.is_built_in()
                && read(&self.folder.join(&entry.id)).is_ok_and(|there| there == text)
        });
        let id = match same {
            Some(entry) => entry.id.clone(),
            None => {
                let folder = self.folder().map_err(|error| error.to_string())?;
                add(folder, &name, |_| text.clone()).map_err(|error| error.to_string())?
            }
        };
        self.reload();
        Ok(id)
    }

    /// The chosen theme's file, to change. For one of ours, a copy of it.
    pub fn file_to_edit(&mut self) -> io::Result<(String, PathBuf)> {
        let ours = BUILT_IN
            .iter()
            .find(|(id, _)| *id == self.chosen)
            .or((self.chosen().is_none()).then_some(&BUILT_IN[0]));
        let id = match ours {
            None => self.chosen.clone(),
            Some((id, text)) => {
                let name = self.entry(id).map_or(*id, |entry| &entry.name).to_owned();
                let line = format!("name = \"{name}\"");
                let id = add(self.folder()?, &format!("My {name}"), |stem| {
                    text.replacen(&line, &format!("name = \"{stem}\""), 1)
                })?;
                self.reload();
                id
            }
        };
        let path = self.folder.join(&id);
        Ok((id, path))
    }
}

/// Writes a new file named after the theme, with a number if that is taken.
fn add(folder: &Path, name: &str, text: impl Fn(&str) -> String) -> io::Result<String> {
    // Letters, digits, spaces and dashes are safe in a file name everywhere.
    let kept = |c: &char| c.is_alphanumeric() || " -_".contains(*c);
    let mut stem = name.chars().filter(kept).collect::<String>();
    stem = stem.trim().to_owned();
    // Windows keeps some short names, such as "con", for itself.
    if stem.len() < 5 {
        stem = format!("{stem} theme").trim().to_owned();
    }
    for number in 1..=1000 {
        let stem = match number {
            1 => stem.clone(),
            _ => format!("{stem} {number}"),
        };
        let id = format!("{stem}.toml");
        let path = folder.join(&id);
        match fs::File::create_new(&path) {
            Ok(mut file) => {
                if let Err(error) = file.write_all(text(&stem).as_bytes()) {
                    let _ = fs::remove_file(&path);
                    return Err(error);
                }
                return Ok(id);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

fn list(folder: &Path) -> Vec<Entry> {
    let mut entries: Vec<_> = BUILT_IN
        .iter()
        .map(|(id, text)| entry((*id).to_owned(), Ok((*text).to_owned())))
        .collect();
    let mut files: Vec<_> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(|file| file.ok()?.file_name().into_string().ok())
        .filter(|name| !name.starts_with('.') && name.ends_with(".toml"))
        .collect();
    files.sort_by_key(|name| name.to_lowercase());
    files.truncate(MOST);
    entries.extend(files.into_iter().map(|id| {
        let text = read(&folder.join(&id));
        entry(id, text)
    }));
    entries
}

fn entry(id: String, text: Result<String, String>) -> Entry {
    let (name, colors) = match text.and_then(|text| parse(&text)) {
        Ok((name, pair)) => (name, Ok(pair)),
        Err(error) => (clean(&id, 60), Err(error)),
    };
    Entry { id, name, colors }
}

fn read(path: &Path) -> Result<String, String> {
    // Looked at first: opening a pipe would wait for ever.
    let about = fs::metadata(path).map_err(|error| error.to_string())?;
    if !about.is_file() || about.len() > LARGEST {
        return Err("it isn't a theme file.".into());
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|file| file.take(LARGEST).read_to_end(&mut bytes))
        .map_err(|error| error.to_string())?;
    let text = String::from_utf8(bytes).map_err(|_| "it isn't UTF-8 text.")?;
    // Some Windows editors put a mark in front.
    Ok(text.trim_start_matches('\u{feff}').to_owned())
}

#[derive(Deserialize)]
struct Format {
    #[serde(rename = "notanib-theme")]
    format: Option<i64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(rename = "notanib-theme")]
    _format: IgnoredAny,
    name: String,
    // For people, not for us.
    #[serde(rename = "version")]
    _version: Option<IgnoredAny>,
    #[serde(rename = "author")]
    _author: Option<IgnoredAny>,
    #[serde(rename = "description")]
    _description: Option<IgnoredAny>,
    #[serde(rename = "license")]
    _license: Option<IgnoredAny>,
    light: Option<Palette>,
    dark: Option<Palette>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Palette {
    paper: Color,
    ink: Color,
    accent: Color,
    list: Option<Color>,
    row: Option<Color>,
    heading: Option<Color>,
    soft: Option<Color>,
    faint: Option<Color>,
    selection: Option<Color>,
    ribbon: Option<Color>,
    line: Option<Color>,
}

#[derive(Clone, Copy)]
struct Color(Rgba);

impl<'de> Deserialize<'de> for Color {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let text = String::deserialize(from)?;
        text.strip_prefix('#')
            .filter(|digits| digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_hexdigit()))
            .and_then(|digits| u32::from_str_radix(digits, 16).ok())
            .map(|value| Self(rgb(value)))
            .ok_or_else(|| {
                let text = clean(&text, 20);
                D::Error::custom(format!(
                    "\u{201c}{text}\u{201d} isn't a colour. Write it like #2b2623."
                ))
            })
    }
}

fn parse(text: &str) -> Result<(String, Pair), String> {
    // The version comes first, so that a file from a later notanib is called
    // that, and not a file full of mistakes.
    let format: Format = toml::from_str(text).map_err(|error| mistake(text, &error))?;
    match format.format {
        Some(FORMAT) => {}
        Some(later) if later > FORMAT => return Err("it needs a newer notanib.".into()),
        _ => return Err(format!("it doesn't say notanib-theme = {FORMAT}.")),
    }
    let file: File = toml::from_str(text).map_err(|error| mistake(text, &error))?;
    let name = clean(&file.name, 40);
    if name.is_empty() {
        return Err("it has no name.".into());
    }
    let mut moved = Vec::new();
    let mut make = |palette: &Palette, when: &str| {
        let own = |color: Option<Color>| color.map(|color| color.0);
        let (theme, names) = Theme::new(&Colors {
            paper: palette.paper.0,
            ink: palette.ink.0,
            accent: palette.accent.0,
            list: own(palette.list),
            row: own(palette.row),
            heading: own(palette.heading),
            soft: own(palette.soft),
            faint: own(palette.faint),
            selection: own(palette.selection),
            ribbon: own(palette.ribbon),
            line: own(palette.line),
        });
        moved.extend(names.iter().map(|name| format!("{when} {name}")));
        theme
    };
    let light = file.light.as_ref().map(|palette| make(palette, "light"));
    let dark = file.dark.as_ref().map(|palette| make(palette, "dark"));
    // One set of colours serves day and night.
    let (light, dark) = match (light, dark) {
        (Some(light), Some(dark)) => (light, dark),
        (Some(only), None) | (None, Some(only)) => (only, only),
        (None, None) => return Err("it has no [light] or [dark] colours.".into()),
    };
    Ok((name, Pair { light, dark, moved }))
}

fn mistake(text: &str, error: &toml::de::Error) -> String {
    let what = clean(error.message(), 200);
    let what = what.trim_end_matches('.');
    match error.span().and_then(|span| text.get(..span.start)) {
        Some(before) => {
            let line = before.matches('\n').count() + 1;
            format!("line {line}: {what}.")
        }
        None => format!("{what}."),
    }
}

/// Words from a file, made fit to show: one line, not too long, and without the
/// characters that turn the text around them backwards.
fn clean(text: &str, most: usize) -> String {
    let hidden = |c: char| matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}');
    let words = text.split(|c: char| c.is_whitespace() || c.is_control() || hidden(c));
    let line = words
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    match line.char_indices().nth(most) {
        Some((end, _)) => format!("{}\u{2026}", line[..end].trim_end()),
        None => line,
    }
}

/// The colours for tests that need some.
#[cfg(test)]
pub fn ours() -> Theme {
    Themes::load(Path::new("/nowhere"), None).at(WindowAppearance::Light)
}

#[cfg(test)]
#[path = "themes_tests.rs"]
mod tests;
