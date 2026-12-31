//! The writer's settings, and state the app remembers. The settings screen
//! writes the settings, a line at a time: whoever keeps the file by hand finds
//! their own lines and comments as they left them.

use crate::fonts;
use crate::formats::{DateFormat, Formats, NumberFormat};
use crate::open::Open;
use crate::print::Paper;
use gpui::{
    App, BackgroundExecutor, Font, FontFallbacks, Global, Pixels, TextSystem, WindowAppearance,
    font, px,
};
use notanib_core::keeper::Keep;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

macro_rules! template {
    ($($more:literal)?) => {
        concat!(
            "\
# notanib settings. The settings screen in the app changes them here.
# By hand: remove the # in front of a line. It applies when you come back.

# font-family = \"Georgia\"
# font-size = 18
# line-height = 1.57
# code-font-family = \"Menlo\"

# The longest line, in characters of ordinary text.
# line-length = 93

# What Paste does with formatted words: \"plain\" or \"match-style\".
# paste = \"plain\"

# What the foot of the page counts: \"words\", \"characters\" or both.
# writing-statistics = []

# How dates are written: \"month-first\", \"day-first\" or \"year-first\".
# date-format = \"month-first\"

# How numbers are written: \"1,234.5\" or \"1.234,5\".
# number-format = \"1,234.5\"

# What a Quick Note starts with: \"blank\", or the file of a template.
# quick-note-template = \"blank\"

# What saves a Quick Note: \"cmd-return\" or \"return\". The other one starts a
# new line. On Windows and Linux, cmd is Ctrl.
# quick-note-save = \"cmd-return\"

# Whether what notes used to say is kept, in Version History. With false no new
# versions are saved, and the ones there are stay.
# version-history = true

# How long versions are kept, from the day the words were replaced or deleted:
# \"month\", \"half-year\", \"year\" or \"forever\".
# keep-versions = \"year\"
"
            $(, $more)?
        )
    };
}

#[cfg(not(windows))]
const TEMPLATE: &str = template!();
#[cfg(windows)]
const TEMPLATE: &str = template!(
    "
# Whether notanib waits beside the clock once its window is closed, so that a
# Quick Note can be had in any program.
# keep-quick-note-ready = true
"
);

/// A line in the file that means nothing here is left as it is. It may be from an
/// older notanib, or a newer one.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Settings {
    pub font_family: String,
    pub font_size: f32,
    pub line_height: f32,
    pub code_font_family: String,
    pub line_length: f32,
    pub paste: Pasting,
    pub writing_statistics: Statistics,
    pub date_format: DateFormat,
    pub number_format: NumberFormat,
    /// The key of a template, or `BLANK`.
    pub quick_note_template: String,
    pub quick_note_save: QuickNoteSave,
    pub version_history: bool,
    #[serde(deserialize_with = "keep")]
    pub keep_versions: Keep,
    /// Whether notanib waits beside the clock once its window is closed. Only
    /// Windows asks: a Mac's programs all stay.
    pub keep_quick_note_ready: bool,
}

fn keep<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Keep, D::Error> {
    let said = String::deserialize(from)?;
    let found = Keep::ALL.into_iter().find(|keep| keep.key() == said);
    found.ok_or_else(|| {
        let known = Keep::ALL.map(|keep| format!("`{}`", keep.key())).join(", ");
        serde::de::Error::custom(format!("unknown variant `{said}`, expected one of {known}"))
    })
}

/// No template. One always has the ending of its file.
pub const BLANK: &str = "blank";

/// What the foot of the page says about a note: any of these, or nothing.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq)]
#[serde(try_from = "Vec<String>")]
pub struct Statistics([bool; 2]);

/// In the order in which they are said.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Statistic {
    Words,
    Characters,
}

impl Statistic {
    pub const ALL: [Self; 2] = [Self::Words, Self::Characters];

    fn key(self) -> &'static str {
        match self {
            Self::Words => "words",
            Self::Characters => "characters",
        }
    }
}

impl From<Vec<Statistic>> for Statistics {
    fn from(chosen: Vec<Statistic>) -> Self {
        Self(Statistic::ALL.map(|one| chosen.contains(&one)))
    }
}

impl TryFrom<Vec<String>> for Statistics {
    type Error = String;

    /// There was a third one until 2026-12-30. A file that has it still counts.
    fn try_from(chosen: Vec<String>) -> Result<Self, String> {
        const GONE: &str = "reading-level";
        let known = |key: &String| {
            let one = Statistic::ALL.into_iter().find(|one| one.key() == key);
            one.ok_or_else(|| format!("nothing is called {key:?}"))
        };
        let chosen = chosen.iter().filter(|key| *key != GONE).map(known);
        Ok(chosen.collect::<Result<Vec<_>, _>>()?.into())
    }
}

impl Statistics {
    pub fn has(self, one: Statistic) -> bool {
        self.0[one as usize]
    }

    pub fn is_empty(self) -> bool {
        self == Self::default()
    }

    /// With one more, or without it.
    pub fn turn(&mut self, one: Statistic) {
        self.0[one as usize] ^= true;
    }

    fn written(self) -> String {
        let chosen = Statistic::ALL.into_iter().filter(|one| self.has(*one));
        let keys: Vec<String> = chosen.map(|one| format!("\"{}\"", one.key())).collect();
        format!("[{}]", keys.join(", "))
    }
}

/// What saves a Quick Note. The other one starts a new line in it.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum QuickNoteSave {
    #[default]
    CmdReturn,
    Return,
}

impl QuickNoteSave {
    pub fn other(self) -> Self {
        match self {
            Self::CmdReturn => Self::Return,
            Self::Return => Self::CmdReturn,
        }
    }

    /// As its key is called where it is chosen.
    pub const fn name(self) -> &'static str {
        match (self, cfg!(target_os = "macos")) {
            (Self::CmdReturn, true) => "\u{2318}Return",
            (Self::Return, true) => "Return",
            (Self::CmdReturn, false) => "Ctrl+Enter",
            (Self::Return, false) => "Enter",
        }
    }

    /// As it is on the button.
    pub const fn sign(self) -> &'static str {
        match (self, cfg!(target_os = "macos")) {
            (Self::CmdReturn, true) => "\u{2318}\u{21a9}",
            (Self::Return, true) => "\u{21a9}",
            _ => self.name(),
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::CmdReturn => "cmd-return",
            Self::Return => "return",
        }
    }
}

/// What Paste does with words that are formatted.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Pasting {
    /// Only the words come in.
    #[default]
    Plain,
    /// The formatting comes with them, and looks as the note does.
    MatchStyle,
}

impl Global for Pasting {}

impl Pasting {
    pub fn get(cx: &App) -> Self {
        cx.try_global::<Self>().copied().unwrap_or_default()
    }

    pub fn other(self) -> Self {
        match self {
            Self::Plain => Self::MatchStyle,
            Self::MatchStyle => Self::Plain,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Plain => "Paste as Plain Text",
            Self::MatchStyle => "Paste and Match Style",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Plain => "plain",
            Self::MatchStyle => "match-style",
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            font_family: fonts::WRITING.into(),
            font_size: 18.0,
            line_height: 1.57,
            code_font_family: fonts::CODE.into(),
            line_length: 93.0,
            paste: Pasting::default(),
            writing_statistics: Statistics::default(),
            date_format: DateFormat::default(),
            number_format: NumberFormat::default(),
            quick_note_template: BLANK.into(),
            quick_note_save: QuickNoteSave::default(),
            version_history: true,
            keep_versions: Keep::default(),
            keep_quick_note_ready: true,
        }
    }
}

impl Settings {
    pub fn parse(text: &str) -> Result<Self, String> {
        let settings: Self =
            toml::from_str(&renamed(text)).map_err(|error| error.message().to_owned())?;
        Ok(Self {
            font_size: settings.font_size.clamp(8.0, 72.0),
            line_height: settings.line_height.clamp(1.0, 3.0),
            line_length: settings.line_length.clamp(20.0, 400.0),
            ..settings
        })
    }

    pub fn load(paths: &Paths) -> Result<Self, String> {
        match fs::read_to_string(&paths.settings) {
            Ok(text) => Self::parse(&text),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error.to_string()),
        }
    }

    /// Writes them into the file.
    pub fn save(&self, paths: &Paths) -> io::Result<()> {
        edit_file(&paths.settings, TEMPLATE, |text| self.written_into(text))
    }

    /// The file's text with these settings in it, and nothing else changed.
    fn written_into(&self, text: &str) -> Option<String> {
        let before = Self::parse(text).ok()?;
        let mut text = renamed(text);
        for ((key, old), (_, new)) in before.lines().into_iter().zip(self.lines()) {
            if old != new {
                text = with_line(&text, key, &new);
            }
        }
        // Some ways to write TOML are beyond with_line.
        (Self::parse(&text).ok()? == *self).then_some(text)
    }

    pub fn formats(&self) -> Formats {
        Formats {
            dates: self.date_format,
            numbers: self.number_format,
        }
    }

    /// What becomes of versions.
    pub fn keeping(&self) -> Keep {
        if self.version_history {
            self.keep_versions
        } else {
            Keep::Off
        }
    }

    fn lines(&self) -> Vec<(&'static str, String)> {
        let quoted = |text: &String| toml::Value::from(text.as_str()).to_string();
        let ready = self.keep_quick_note_ready.to_string();
        let ready = cfg!(windows).then_some(("keep-quick-note-ready", ready));
        let lines = [
            ("font-family", quoted(&self.font_family)),
            ("font-size", self.font_size.to_string()),
            ("line-height", self.line_height.to_string()),
            ("code-font-family", quoted(&self.code_font_family)),
            ("line-length", self.line_length.to_string()),
            ("paste", quoted(&self.paste.key().to_owned())),
            ("writing-statistics", self.writing_statistics.written()),
            ("date-format", quoted(&self.date_format.key().to_owned())),
            (
                "number-format",
                quoted(&self.number_format.key().to_owned()),
            ),
            ("quick-note-template", quoted(&self.quick_note_template)),
            (
                "quick-note-save",
                quoted(&self.quick_note_save.key().to_owned()),
            ),
            ("version-history", self.version_history.to_string()),
            (
                "keep-versions",
                quoted(&self.keep_versions.key().to_owned()),
            ),
        ];
        lines.into_iter().chain(ready).collect()
    }
}

/// Changes a file that people may keep by hand. One that can't be understood is
/// set aside under another name, and a new one takes its place.
pub fn edit_file(
    path: &Path,
    template: &str,
    change: impl Fn(&str) -> Option<String>,
) -> io::Result<()> {
    // It may be a link to where someone keeps their settings.
    let path = path.canonicalize().unwrap_or_else(|_| path.to_owned());
    let text = match fs::read(&path) {
        Ok(bytes) => String::from_utf8(bytes).ok(),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Some(template.to_owned()),
        Err(error) => return Err(error),
    };
    if let Some(text) = text.and_then(|text| change(&text)) {
        return write(&path, &text);
    }
    fs::copy(&path, aside(&path))?;
    write(&path, &change(template).ok_or(io::ErrorKind::InvalidData)?)
}

/// A name beside it that nothing has yet.
fn aside(path: &Path) -> PathBuf {
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    (1..)
        .map(|number| path.with_file_name(format!("{name} before {number}.toml")))
        .find(|aside| !aside.exists())
        .unwrap_or_default()
}

/// Gives a file that can't be understood another name, so that a new one doesn't
/// take its place.
pub fn set_aside(path: &Path) {
    let aside = aside(path);
    match fs::rename(path, &aside) {
        Ok(()) => log::warn!(
            "{} is damaged, and is now {}",
            path.display(),
            aside.display()
        ),
        Err(error) => log::error!("couldn't set {} aside: {error}", path.display()),
    }
}

/// Settings from before 2026-12-30 had one word where any of them can be now.
/// They are read as what they were, and written the new way.
fn renamed(text: &str) -> String {
    const OLD: &str = "word-count";
    const NEW: &str = "writing-statistics";
    const EXPLAINED: &str = "\
# What the foot of the page counts: \"off\", \"words\", \"characters\", \"both\"
# or, for notes in English, \"reading-level\".
# word-count = \"off\"
";
    const EXPLAINED_NEXT: &str = "\
# What the foot of the page says about a note, any of these: \"words\",
# \"characters\" and, for notes in English, \"reading-level\".
# writing-statistics = []
";
    let explains = TEMPLATE
        .split("\n\n")
        .find(|part| part.contains("# writing-statistics"));
    let explains = explains.unwrap_or_default().to_owned() + "\n";
    let text = text
        .replace(EXPLAINED, &explains)
        .replace(EXPLAINED_NEXT, &explains);
    let is_new = text.lines().any(|line| sets(line, NEW));
    let lines = text.split_inclusive('\n').filter_map(|line| {
        if !sets(line, OLD) {
            return Some(line.to_owned());
        }
        let (_, old) = line.split_once('=')?;
        let value = old.trim_start();
        let said = |word: &str| value.starts_with(&format!("\"{word}\""));
        let new = match () {
            _ if said("off") => "[]",
            _ if said("words") => r#"["words"]"#,
            _ if said("characters") => r#"["characters"]"#,
            _ if said("both") => r#"["words", "characters"]"#,
            _ if said("reading-level") => "[]",
            _ => return Some(line.to_owned()),
        };
        let ending = &line[line.trim_end().len()..];
        (!is_new).then(|| format!("{NEW} = {new}{}{ending}", comment(old).trim_end()))
    });
    lines.collect()
}

/// Whether a line sets this.
pub fn sets(line: &str, key: &str) -> bool {
    let rest = line.trim_start().strip_prefix(key);
    rest.is_some_and(|rest| rest.trim_start().starts_with('='))
}

/// Takes the line for a setting away.
pub fn without_line(text: &str, key: &str) -> String {
    let kept = text.split_inclusive('\n').filter(|line| !sets(line, key));
    kept.collect()
}

/// Changes the line for a setting. If there is none, a new one goes under the
/// line that explains it, or at the end.
pub fn with_line(text: &str, key: &str, value: &str) -> String {
    let is_for = |line: &str| sets(line, key);
    let lines: Vec<&str> = text.lines().collect();
    let explained = |line: &&str| line.strip_prefix('#').is_some_and(is_for);
    let mut new: Vec<String> = lines.iter().map(|line| (*line).to_owned()).collect();
    if let Some(at) = lines.iter().position(|line| is_for(line)) {
        let (name, old) = lines[at].split_once('=').unwrap_or_default();
        new[at] = format!("{name}= {value}{}", comment(old));
    } else {
        let at = lines.iter().position(explained);
        new.insert(
            at.map_or(lines.len(), |at| at + 1),
            format!("{key} = {value}"),
        );
    }
    let ending = if text.contains("\r\n") { "\r\n" } else { "\n" };
    new.join(ending) + ending
}

/// What the writer noted after a value, with the space before it.
fn comment(value: &str) -> &str {
    let start = value.trim_start();
    let after = match start.chars().next() {
        Some(quote @ ('"' | '\'')) => start[1..].split_once(quote).map_or("", |(_, after)| after),
        _ => start,
    };
    match after.find('#') {
        Some(at) => &after[after[..at].trim_end().len()..],
        None => "",
    }
}

/// How notes are set: the settings with the current zoom applied.
#[derive(Clone, PartialEq)]
pub struct Typography {
    pub text: Font,
    pub code: Font,
    pub size: Pixels,
    pub line_height: Pixels,
    pub line_length: f32,
}

impl Global for Typography {}

impl Typography {
    pub fn new(settings: &Settings, zoom: i32, system: &TextSystem) -> Self {
        let size = (settings.font_size + zoom as f32).clamp(8.0, 72.0);
        // Settings can come from another computer, with a font that isn't here.
        let chosen = |family: &str, ours: &'static str| {
            let family = fonts::here(family);
            let family = if fonts::is_here(family, system) {
                family.to_owned()
            } else {
                fonts::here(ours).to_owned()
            };
            Font {
                fallbacks: Some(FontFallbacks::from_fonts(vec![
                    fonts::INTERFACE.into(),
                    ".SystemUIFont".into(),
                ])),
                ..font(family)
            }
        };
        Self {
            text: chosen(&settings.font_family, fonts::WRITING),
            code: chosen(&settings.code_font_family, fonts::CODE),
            size: px(size),
            line_height: px((size * settings.line_height).round()),
            line_length: settings.line_length,
        }
    }

    /// On the way to another setting. The typefaces are the new ones.
    pub fn toward(&self, to: &Self, part: f32) -> Self {
        let length = self.line_length + (to.line_length - self.line_length) * part;
        Self {
            size: self.size + (to.size - self.size) * part,
            line_height: self.line_height + (to.line_height - self.line_height) * part,
            line_length: length,
            ..to.clone()
        }
    }

    pub fn get(cx: &App) -> Self {
        cx.global::<Self>().clone()
    }
}

/// Whether the window is light or dark.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Appearance {
    /// As the computer is, now and whenever it changes.
    #[default]
    System,
    Light,
    Dark,
}

impl Appearance {
    /// What it comes to on a computer that is set to this.
    pub fn on(self, system: WindowAppearance) -> WindowAppearance {
        self.chosen().unwrap_or(system)
    }

    /// None is for the system to say.
    pub fn chosen(self) -> Option<WindowAppearance> {
        match self {
            Self::System => None,
            Self::Light => Some(WindowAppearance::Light),
            Self::Dark => Some(WindowAppearance::Dark),
        }
    }
}

/// How the list shows the notes.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum View {
    #[default]
    Timeline,
    Folders,
    Bookmarks,
}

impl View {
    pub fn name(self) -> &'static str {
        match self {
            Self::Timeline => "Timeline",
            Self::Folders => "Folders",
            Self::Bookmarks => "Bookmarks",
        }
    }
}

/// Where the names of the views are.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum TabStyle {
    /// Along the top of the list.
    #[default]
    Index,
    /// Down its side.
    Side,
}

/// Which notes the timeline shows.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Shown {
    #[default]
    All,
    /// A folder and those inside it.
    Folder(PathBuf),
    Tag(String),
}

/// The order of the notes in a list.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Sort {
    #[default]
    Newest,
    Oldest,
    Name,
}

/// Which day of a note the timeline goes by.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Dated {
    #[default]
    Edited,
    Created,
}

/// Where the writer was in a note.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Place {
    pub note: PathBuf,
    pub anchor: usize,
    pub head: usize,
    /// The line at the top of the window, and how far down it that is.
    pub line: usize,
    pub offset: f32,
}

/// Places in more notes than anyone has on the go.
const PLACES: usize = 200;

/// How the last PDF was made.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct ExportChoices {
    pub paper: Paper,
    pub page_numbers: bool,
    /// Where the last one went.
    pub folder: Option<PathBuf>,
}

impl Default for ExportChoices {
    fn default() -> Self {
        Self {
            paper: Paper::default(),
            page_numbers: true,
            folder: None,
        }
    }
}

/// What to put back at the next launch.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct State {
    /// The one of the folders that new notes go in.
    pub folder: Option<PathBuf>,
    /// All the folders with notes, in the order they are shown.
    pub folders: Vec<PathBuf>,
    pub note: Option<PathBuf>,
    /// The notes in the tabs. `note` is the one that is written in.
    pub open: Open,
    /// How much of the room for two pages the left one has. None is half.
    pub page_share: Option<f32>,
    pub sidebar_hidden: bool,
    /// The outline and backlinks, on the right of the page.
    pub outline: bool,
    /// None is ours.
    pub sidebar_width: Option<f32>,
    /// The last choice between Markdown and the words as they are meant to
    /// look, for the first tab and for a Quick Note. Each tab has its own.
    pub source: bool,
    pub format_bar: bool,
    pub zoom: i32,
    /// The theme's id. None is ours to choose.
    pub theme: Option<String>,
    pub appearance: Appearance,
    /// x, y, width, height.
    pub window: Option<[f32; 4]>,
    pub view: View,
    pub tab_style: TabStyle,
    /// The writer's own order. `views` has them all.
    pub tab_order: Vec<View>,
    /// The keys of the templates, in the writer's own order. One that is gone
    /// keeps its place, for it may come back.
    pub template_order: Vec<String>,
    /// The notes with a ribbon, in the writer's own order. Only here, never in
    /// their files.
    pub bookmarks: Vec<PathBuf>,
    /// None is that order.
    pub bookmark_sort: Option<Sort>,
    pub timeline_sort: Sort,
    pub timeline_date: Dated,
    /// The folders that are open in the list.
    pub open_folders: Vec<PathBuf>,
    pub shown: Shown,
    /// The notes last open, and where the writer was in them. The latest first.
    pub places: Vec<Place>,
    /// The same for the tabs of each page, since a note can be on both.
    pub page_places: [Vec<Place>; 2],
    pub export: ExportChoices,
    /// Windows has said once that notanib is still there without its window.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub told_of_clock: bool,
}

impl State {
    /// What can't be understood costs only itself, and the file is set aside:
    /// the bookmarks are nowhere else.
    pub fn load(paths: &Paths) -> Self {
        let text = fs::read(&paths.state).unwrap_or_default();
        let text = String::from_utf8_lossy(&text);
        let mut state: Self = toml::from_str(&text).unwrap_or_else(|_| {
            let table = text.parse::<toml::Table>().unwrap_or_default();
            let parts = table.into_iter().filter(|(key, value)| {
                let one = toml::Table::from_iter([(key.clone(), value.clone())]);
                one.try_into::<Self>().is_ok()
            });
            let state = toml::Table::from_iter(parts).try_into();
            set_aside(&paths.state);
            state.unwrap_or_default()
        });
        state.settle_folders();
        state
    }

    /// Makes sense of the folders, whatever the file says. One from before there
    /// could be many has only the one, and says where things are in it.
    pub fn settle_folders(&mut self) {
        if self.folders.is_empty()
            && let Some(folder) = &self.folder
        {
            self.folders.push(folder.clone());
            self.open_folders.push(folder.clone());
            if let Shown::Folder(shown) = &mut self.shown {
                // A whole path stays what it is.
                *shown = folder.join(&shown);
            }
        }
        let folders = std::mem::take(&mut self.folders);
        for folder in folders {
            if !self.folders.contains(&folder) {
                self.folders.push(folder);
            }
        }
        if !self
            .folder
            .as_ref()
            .is_some_and(|it| self.folders.contains(it))
        {
            self.folder = self.folders.first().cloned();
        }
        if let Shown::Folder(shown) = &self.shown
            && !self.folders.iter().any(|folder| shown.starts_with(folder))
        {
            self.shown = Shown::All;
        }
    }

    /// Every path that starts with one folder starts with the other from now on.
    pub fn folder_moved(&mut self, from: &Path, to: &Path) {
        let places = self.places.iter_mut();
        let places = places.chain(self.page_places.iter_mut().flatten());
        let shown = match &mut self.shown {
            Shown::Folder(shown) => Some(shown),
            _ => None,
        };
        let paths = self.folders.iter_mut().chain(&mut self.folder);
        let paths = paths.chain(&mut self.open_folders).chain(&mut self.note);
        let paths = paths.chain(&mut self.bookmarks).chain(shown);
        for path in paths.chain(places.map(|place| &mut place.note)) {
            if let Ok(inside) = path.strip_prefix(from) {
                *path = if inside.as_os_str().is_empty() {
                    to.to_owned()
                } else {
                    to.join(inside)
                };
            }
        }
    }

    /// Every view, in the order of the tabs.
    pub fn views(&self) -> [View; 3] {
        let all = [View::Timeline, View::Folders, View::Bookmarks];
        let mut views = all;
        let own = self.tab_order.iter().chain(&all).copied();
        let mut count = 0;
        for view in own {
            // One that is in the file twice counts once.
            if !views[..count].contains(&view) {
                views[count] = view;
                count += 1;
            }
        }
        views
    }

    /// Whether the tab that is written in shows its Markdown.
    pub fn is_markdown(&self) -> bool {
        if self.open.is_empty() {
            self.source
        } else {
            self.open.is_markdown(self.open.at())
        }
    }

    /// Where the writer was in a note on this page, or else on any.
    pub fn place(&self, note: &Path, side: usize) -> Option<&Place> {
        let here = self.place_on(note, side);
        here.or_else(|| self.places.iter().find(|place| place.note == note))
    }

    pub fn place_on(&self, note: &Path, side: usize) -> Option<&Place> {
        self.page_places[side].iter().find(|it| it.note == note)
    }

    pub fn keep_place(&mut self, place: Place, side: usize) {
        let open = &self.open;
        let kept = &mut self.page_places[side];
        kept.retain(|it| it.note != place.note && open.place_on(side, &it.note).is_some());
        kept.push(place.clone());
        self.places.retain(|other| other.note != place.note);
        self.places.insert(0, place);
        self.places.truncate(PLACES);
    }

    #[cfg(any(test, windows))]
    pub fn save(&self, paths: &Paths) -> io::Result<()> {
        write(&paths.state, &self.text()?)
    }

    fn text(&self) -> io::Result<String> {
        toml::to_string(self).map_err(io::Error::other)
    }
}

/// Writes the state where nobody waits for the disk, the newest last.
pub struct StateFile {
    disk: BackgroundExecutor,
    asked: u64,
    written: Arc<Mutex<u64>>,
}

impl StateFile {
    pub fn new(disk: &BackgroundExecutor) -> Self {
        Self {
            disk: disk.clone(),
            asked: 0,
            written: Arc::default(),
        }
    }

    pub fn write_soon(&mut self, state: &State, paths: &Paths) {
        let work = self.work(state, paths);
        self.disk.spawn(async move { work() }).detach();
    }

    /// For when the app goes.
    pub fn write_now(&mut self, state: &State, paths: &Paths) {
        self.work(state, paths)();
    }

    fn work(&mut self, state: &State, paths: &Paths) -> impl FnOnce() + Send + use<> {
        self.asked += 1;
        let (number, written) = (self.asked, self.written.clone());
        let (text, path) = (state.text(), paths.state.clone());
        move || {
            let mut written = written.lock().unwrap_or_else(PoisonError::into_inner);
            if *written >= number {
                return;
            }
            *written = number;
            if let Err(error) = text.and_then(|text| write(&path, &text)) {
                log::warn!("couldn't remember the window: {error}");
            }
        }
    }
}

pub fn write(path: &Path, text: &str) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    // Two at once must not write in the same file.
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let count = COUNT.fetch_add(1, Ordering::Relaxed);
    let temporary = path.with_extension(format!("{}-{count}.tmp", std::process::id()));
    let written = fs::File::create(&temporary).and_then(|mut file| {
        file.write_all(text.as_bytes())?;
        // On the disk before it has the name, or a power cut leaves nothing.
        file.sync_all()
    });
    let written = written.and_then(|()| fs::rename(&temporary, path));
    if written.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    written
}

#[derive(Clone, Debug)]
pub struct Paths {
    pub settings: PathBuf,
    pub shortcuts: PathBuf,
    pub themes: PathBuf,
    pub state: PathBuf,
    pub recovery: PathBuf,
    /// The words of a Quick Note that was put away before they were saved.
    pub quick_note: PathBuf,
    /// What notes used to say.
    pub history: PathBuf,
    /// The folder for notes that is offered to who has none.
    pub suggested: PathBuf,
}

impl Global for Paths {}

impl Paths {
    /// `NOTANIB_HOME` keeps everything in one folder, for tests and trials.
    pub fn find() -> Self {
        let home = std::env::var_os("NOTANIB_HOME").map(PathBuf::from);
        let pick = |platform: Option<PathBuf>| {
            home.clone()
                .or_else(|| platform.map(|dir| dir.join("notanib")))
                .unwrap_or_else(|| std::env::temp_dir().join("notanib"))
        };
        let mut paths = Self::new(&pick(dirs::config_dir()), &pick(dirs::data_local_dir()));
        if home.is_none()
            && let Some(documents) = dirs::document_dir().or_else(dirs::home_dir)
        {
            paths.suggested = documents.join("notanib");
        }
        paths
    }

    pub fn new(config: &Path, data: &Path) -> Self {
        Self {
            settings: config.join("settings.toml"),
            shortcuts: config.join("shortcuts.toml"),
            themes: config.join("themes"),
            state: data.join("state.toml"),
            recovery: data.join("recovery"),
            quick_note: data.join("quick-note.toml"),
            history: data.join("history"),
            suggested: data.join("Documents").join("notanib"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_template_is_valid_and_changes_nothing() {
        assert_eq!(Settings::parse(TEMPLATE).unwrap(), Settings::default());
        let uncommented: String = TEMPLATE
            .lines()
            .filter(|line| line.contains(" = "))
            .map(|line| line.trim_start_matches("# ").to_owned() + "\n")
            .collect();
        assert_eq!(
            uncommented.lines().count(),
            Settings::default().lines().len()
        );
        Settings::parse(&uncommented).unwrap();
    }

    #[test]
    fn every_view_has_one_tab_whatever_the_file_says() {
        use View::{Bookmarks, Folders, Timeline};
        let views = |text: &str| toml::from_str::<State>(text).unwrap().views();
        assert_eq!(views(""), [Timeline, Folders, Bookmarks]);
        let text = "tab-order = [\"bookmarks\", \"bookmarks\", \"timeline\"]";
        assert_eq!(views(text), [Bookmarks, Timeline, Folders]);
        let text = "tab-order = [\"folders\", \"bookmarks\", \"timeline\", \"folders\"]";
        assert_eq!(views(text), [Folders, Bookmarks, Timeline]);
    }

    #[test]
    fn what_was_chosen_as_a_word_count_carries_over() {
        for (old, new) in [
            ("off", "[]"),
            ("words", "[\"words\"]"),
            ("both", "[\"words\", \"characters\"]"),
            ("reading-level", "[]"),
        ] {
            let text =
                format!("font-size = 24\nword-count = \"{old}\"  # mine\npaste = \"plain\"\n");
            let settings = Settings::parse(&text).unwrap();
            assert_eq!(settings.writing_statistics.written(), new);
            let kept = Settings {
                font_size: 25.,
                ..settings
            }
            .written_into(&text)
            .unwrap();
            let lines = format!("writing-statistics = {new}  # mine\npaste = \"plain\"\n");
            assert_eq!(kept, format!("font-size = 25\n{lines}"));
        }
        for (three, two) in [
            ("[\"reading-level\"]", "[]"),
            (
                "[\"words\", \"characters\", \"reading-level\"]",
                "[\"words\", \"characters\"]",
            ),
        ] {
            let text = format!("font-size = 24\nwriting-statistics = {three}\n");
            let settings = Settings::parse(&text).unwrap();
            assert_eq!(settings.writing_statistics.written(), two);
            assert_eq!(settings.font_size, 24.);
        }
        assert!(Settings::parse("writing-statistics = [\"lines\"]").is_err());
        let both = "word-count = \"both\"\nwriting-statistics = []\n";
        assert!(Settings::parse(both).unwrap().writing_statistics.is_empty());
        let neither = Settings::parse("word-count = \"lots\"").unwrap();
        assert_eq!(neither, Settings::default());
        let old = TEMPLATE.replace("writing-statistics = []", "word-count = \"off\"");
        assert_eq!(Settings::parse(&old).unwrap(), Settings::default());
    }

    #[test]
    fn impossible_sizes_are_brought_into_range() {
        let settings = Settings::parse("font-size = 0\nline-height = 90").unwrap();
        assert_eq!(settings.font_size, 8.0);
        assert_eq!(settings.line_height, 3.0);
    }

    #[test]
    fn changing_a_setting_keeps_everything_else_in_the_file() {
        let own = "# mine\r\nfont-size = 18   # for the big screen\r\n\r\ncode-font-family = 'Mo#no' # code\r\n";
        let mut settings = Settings::parse(own).unwrap();
        settings.font_size = 21.0;
        settings.line_height = 1.4;
        settings.font_family = "Say \"hi\"".into();
        settings.code_font_family = "Menlo".into();
        let text = settings.written_into(own).unwrap();
        assert_eq!(
            text,
            "# mine\r\nfont-size = 21   # for the big screen\r\n\r\ncode-font-family = \"Menlo\" # code\r\nfont-family = 'Say \"hi\"'\r\nline-height = 1.4\r\n"
        );
        assert_eq!(settings.written_into(&text).unwrap(), text);
        // Under the line that explains it.
        let text = settings.written_into(TEMPLATE).unwrap();
        assert!(
            text.contains("# font-size = 18\nfont-size = 21\n"),
            "{text}"
        );
        assert!(text.starts_with("# notanib settings."));
    }

    #[test]
    fn a_setting_that_is_no_more_is_left_alone() {
        let text = "a-setting-that-went = \"x\"\nfont-size = 24\n";
        let mut settings = Settings::parse(text).unwrap();
        assert_eq!(settings.font_size, 24.0);
        settings.font_size = 18.0;
        let written = settings.written_into(text).unwrap();
        assert_eq!(written, "a-setting-that-went = \"x\"\nfont-size = 18\n");
    }

    #[test]
    fn a_file_that_makes_no_sense_is_set_aside() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(dir.path(), dir.path());
        let settings = Settings {
            font_size: 24.0,
            ..Settings::default()
        };
        for (number, own) in ["oops", "\"font-size\" = 12", "a = \"\"\"\n"]
            .iter()
            .enumerate()
        {
            fs::write(&paths.settings, own).unwrap();
            settings.save(&paths).unwrap();
            assert_eq!(Settings::load(&paths).unwrap(), settings);
            let aside = dir
                .path()
                .join(format!("settings before {}.toml", number + 1));
            assert_eq!(fs::read_to_string(aside).unwrap(), *own);
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_link_to_the_settings_stays_a_link() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("kept elsewhere.toml");
        fs::write(&real, "font-size = 24\n").unwrap();
        let paths = Paths::new(&dir.path().join("config"), dir.path());
        fs::create_dir(dir.path().join("config")).unwrap();
        std::os::unix::fs::symlink(&real, &paths.settings).unwrap();
        Settings::default().save(&paths).unwrap();
        assert!(paths.settings.is_symlink());
        assert_eq!(fs::read_to_string(&real).unwrap(), "font-size = 18\n");
    }

    #[test]
    fn state_survives_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(dir.path(), dir.path());
        assert_eq!(State::load(&paths), State::default());
        let state = State {
            folder: Some("/ghi chú".into()),
            zoom: -2,
            window: Some([1.0, 2.0, 800.0, 600.0]),
            ..State::default()
        };
        state.save(&paths).unwrap();
        let mut again = State::load(&paths);
        assert_eq!(again.folders, [PathBuf::from("/ghi chú")]);
        again.save(&paths).unwrap();
        assert_eq!(State::load(&paths), again);
        again.folders.clear();
        again.open_folders.clear();
        assert_eq!(again, state);
    }

    #[test]
    fn one_folder_becomes_the_first_of_many() {
        let old = "folder = \"/n\"\nopen-folders = [\"/n/Stories\"]\n\
                   shown = { folder = \"Stories/Old\" }\n";
        let mut state: State = toml::from_str(old).unwrap();
        state.settle_folders();
        let paths = |paths: &[&str]| paths.iter().map(PathBuf::from).collect::<Vec<_>>();
        assert_eq!(state.folders, paths(&["/n"]));
        assert_eq!(state.open_folders, paths(&["/n/Stories", "/n"]));
        assert_eq!(state.shown, Shown::Folder("/n/Stories/Old".into()));
        let once = state.clone();
        state.settle_folders();
        assert_eq!(state, once);
        // What isn't there is no place for new notes, nor for the timeline.
        state.folders = paths(&["/a", "/b", "/a"]);
        state.settle_folders();
        assert_eq!(state.folders, paths(&["/a", "/b"]));
        assert_eq!(state.folder.as_deref(), Some(Path::new("/a")));
        assert_eq!(state.shown, Shown::All);
        assert_eq!(state.bookmark_sort, None);
    }

    #[test]
    fn everything_remembered_follows_a_folder() {
        let place = |note: &str| Place {
            note: note.into(),
            ..Place::default()
        };
        let mut state = State {
            folder: Some("/a".into()),
            folders: vec!["/b".into(), "/a".into()],
            open_folders: vec!["/a/x".into(), "/ab".into()],
            bookmarks: vec!["/a/x/1.md".into(), "/b/2.md".into()],
            shown: Shown::Folder("/a/x".into()),
            places: vec![place("/a/1.md")],
            page_places: [vec![], vec![place("/a/x/1.md")]],
            ..State::default()
        };
        state.folder_moved(Path::new("/a"), Path::new("/c/d"));
        assert_eq!(state.folder, Some("/c/d".into()));
        assert_eq!(state.folders[1], Path::new("/c/d"));
        assert_eq!(state.open_folders[0], Path::new("/c/d/x"));
        assert_eq!(state.open_folders[1], Path::new("/ab"));
        assert_eq!(state.bookmarks[0], Path::new("/c/d/x/1.md"));
        assert_eq!(state.shown, Shown::Folder("/c/d/x".into()));
        assert_eq!(state.places[0].note, Path::new("/c/d/1.md"));
        assert_eq!(state.page_places[1][0].note, Path::new("/c/d/x/1.md"));
    }

    #[test]
    fn one_unknown_word_costs_only_itself() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(&dir.path().join("config"), &dir.path().join("data"));
        let state = State {
            bookmarks: vec!["/notes/a.md".into()],
            folders: vec!["/notes".into()],
            folder: Some("/notes".into()),
            zoom: 2,
            ..State::default()
        };
        state.save(&paths).unwrap();
        let text = fs::read_to_string(&paths.state).unwrap();
        // From a newer notanib.
        let newer = text.replace("view = \"timeline\"", "view = \"calendar\"");
        assert_ne!(newer, text);
        fs::write(&paths.state, &newer).unwrap();
        assert_eq!(State::load(&paths), state);
        let aside = paths.state.with_file_name("state before 1.toml");
        assert_eq!(fs::read_to_string(&aside).unwrap(), newer);
        // One that isn't in any order at all is still there to read.
        fs::write(&paths.state, "bookmarks = [\"/notes/a.md\"").unwrap();
        assert_eq!(State::load(&paths), State::default());
        assert!(aside.with_file_name("state before 2.toml").exists());
    }

    #[gpui::test]
    fn the_newest_state_is_written_last(cx: &mut gpui::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(&dir.path().join("config"), &dir.path().join("data"));
        let mut file = StateFile::new(&cx.executor());
        let zoomed = |zoom| State {
            zoom,
            ..State::default()
        };
        let older = file.work(&zoomed(1), &paths);
        file.write_now(&zoomed(2), &paths);
        older();
        assert_eq!(State::load(&paths).zoom, 2);
    }
}
