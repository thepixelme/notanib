//! Settings the writer edits, and state the app remembers. They are separate
//! files so the app never rewrites the one with the writer's own comments.

use gpui::{App, Font, FontFallbacks, Global, Pixels, font, px};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const TEMPLATE: &str = "\
# notanib settings. Changes apply when you come back to the window.
# Remove the # in front of a line to change it.

# font-family = \"Baskerville\"
# font-size = 20
# line-height = 1.57
# code-font-family = \"Menlo\"

# The longest line, in characters of ordinary text.
# line-length = 93
";

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
pub struct Settings {
    pub font_family: String,
    pub font_size: f32,
    pub line_height: f32,
    pub code_font_family: String,
    pub line_length: f32,
}

impl Default for Settings {
    fn default() -> Self {
        // Georgia has every Vietnamese letter, drawn whole. In Palatino, Charter
        // and Iowan Old Style stacked accents run into the next letter, and the
        // last two borrow ơ and ư from another font.
        let (text, code) = if cfg!(target_os = "macos") {
            ("Georgia", "Menlo")
        } else if cfg!(target_os = "windows") {
            ("Georgia", "Consolas")
        } else {
            ("DejaVu Serif", "DejaVu Sans Mono")
        };
        Self {
            font_family: text.into(),
            font_size: 20.0,
            line_height: 1.57,
            code_font_family: code.into(),
            line_length: 93.0,
        }
    }
}

impl Settings {
    pub fn parse(text: &str) -> Result<Self, String> {
        let settings: Self = toml::from_str(text).map_err(|error| error.message().to_owned())?;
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
    pub fn new(settings: &Settings, zoom: i32) -> Self {
        let size = (settings.font_size + zoom as f32).clamp(8.0, 72.0);
        let with_fallback = |family: &str| Font {
            fallbacks: Some(FontFallbacks::from_fonts(vec![".SystemUIFont".into()])),
            ..font(family.to_owned())
        };
        Self {
            text: with_fallback(&settings.font_family),
            code: with_fallback(&settings.code_font_family),
            size: px(size),
            line_height: px((size * settings.line_height).round()),
            line_length: settings.line_length,
        }
    }

    pub fn get(cx: &App) -> Self {
        cx.global::<Self>().clone()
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

/// Which notes the timeline shows.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Shown {
    #[default]
    All,
    /// A folder and those inside it, as in `NoteEntry::folder`.
    Folder(String),
    Tag(String),
}

impl Shown {
    pub fn name(&self) -> String {
        match self {
            Self::All => "All notes".to_owned(),
            Self::Folder(folder) => folder.clone(),
            Self::Tag(tag) => format!("#{tag}"),
        }
    }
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

/// What to put back at the next launch.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct State {
    pub folder: Option<PathBuf>,
    pub note: Option<PathBuf>,
    pub sidebar_hidden: bool,
    /// Notes are shown with every Markdown mark.
    pub source: bool,
    pub format_bar: bool,
    pub zoom: i32,
    /// The theme's id. None is ours to choose.
    pub theme: Option<String>,
    /// x, y, width, height.
    pub window: Option<[f32; 4]>,
    pub view: View,
    /// The notes with a ribbon. Only here, never in their files.
    pub bookmarks: Vec<PathBuf>,
    /// The folders that are open in the list.
    pub open_folders: Vec<PathBuf>,
    pub shown: Shown,
    /// The notes last open, and where the writer was in them. The latest first.
    pub places: Vec<Place>,
}

impl State {
    /// Losing this costs a click, so a damaged file is the same as none.
    pub fn load(paths: &Paths) -> Self {
        fs::read_to_string(&paths.state)
            .ok()
            .and_then(|text| toml::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn place(&self, note: &Path) -> Option<&Place> {
        self.places.iter().find(|place| place.note == note)
    }

    pub fn keep_place(&mut self, place: Place) {
        self.places.retain(|other| other.note != place.note);
        self.places.insert(0, place);
        self.places.truncate(PLACES);
    }

    pub fn save(&self, paths: &Paths) -> io::Result<()> {
        let text = toml::to_string(self).map_err(io::Error::other)?;
        write(&paths.state, &text)
    }
}

fn write(path: &Path, text: &str) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let temporary = path.with_extension("tmp");
    fs::write(&temporary, text)?;
    fs::rename(temporary, path)
}

#[derive(Clone, Debug)]
pub struct Paths {
    pub settings: PathBuf,
    pub themes: PathBuf,
    pub state: PathBuf,
    pub recovery: PathBuf,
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
        Self::new(&pick(dirs::config_dir()), &pick(dirs::data_local_dir()))
    }

    pub fn new(config: &Path, data: &Path) -> Self {
        Self {
            settings: config.join("settings.toml"),
            themes: config.join("themes"),
            state: data.join("state.toml"),
            recovery: data.join("recovery"),
        }
    }

    /// The settings file, written with its explanations if it isn't there yet.
    pub fn ensure_settings(&self) -> io::Result<&Path> {
        if !self.settings.exists() {
            write(&self.settings, TEMPLATE)?;
        }
        Ok(&self.settings)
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
        assert_eq!(uncommented.lines().count(), 5);
        Settings::parse(&uncommented).unwrap();
    }

    #[test]
    fn impossible_sizes_are_brought_into_range() {
        let settings = Settings::parse("font-size = 0\nline-height = 90").unwrap();
        assert_eq!(settings.font_size, 8.0);
        assert_eq!(settings.line_height, 3.0);
        assert!(Settings::parse("font-sise = 12").is_err());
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
        assert_eq!(State::load(&paths), state);
    }
}
