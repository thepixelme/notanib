//! The shortcuts as they are: ours, with whatever the writer changed. The
//! changes are in a small text file, `shortcuts.toml`, that can be read, kept
//! and given to someone, as a theme can. Settings writes it.
//!
//! No two commands ever have the same shortcut. A file from somewhere else may
//! say so, or ask for keys that write text. Then that line isn't used, and the
//! writer is told which.

use crate::commands::{self, Command};
use crate::config::{Pasting, edit_file, sets, with_line, without_line};
use crate::keys;
use gpui::{Action, App, Global, KeyBinding, Keystroke, Modifiers};
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read};
use std::path::Path;

const MAC: bool = cfg!(target_os = "macos");
/// The version of the format this notanib reads.
const FORMAT: i64 = 1;
/// All of them written out are about 3 KB.
const LARGEST: u64 = 64 * 1024;

const TEMPLATE: &str = "\
# notanib shortcuts. Settings in the app changes them here.
# By hand: a command, and the keys for it. \"\" is no shortcut.
# It applies when you come back to notanib. What isn't in this file has the
# shortcut it came with. On Windows and Linux, cmd is Ctrl.

notanib-shortcuts = 1

# An example:
# toggle-focus = \"cmd+shift+j\"
";

/// Keys that are pressed together.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Keys {
    modifiers: Modifiers,
    key: String,
}

/// Keys without a letter on them, as the file calls them and as they are shown.
const NAMED: [(&str, &str, &str); 15] = [
    ("up", "\u{2191}", "Up"),
    ("down", "\u{2193}", "Down"),
    ("left", "\u{2190}", "Left"),
    ("right", "\u{2192}", "Right"),
    ("enter", "\u{21a9}", "Enter"),
    ("backspace", "\u{232b}", "Backspace"),
    ("delete", "\u{2326}", "Delete"),
    ("insert", "Insert", "Insert"),
    ("tab", "\u{21e5}", "Tab"),
    ("escape", "Esc", "Esc"),
    ("space", "Space", "Space"),
    ("home", "Home", "Home"),
    ("end", "End", "End"),
    ("pageup", "Page Up", "Page Up"),
    ("pagedown", "Page Down", "Page Down"),
];

/// What Shift makes of a sign on most keyboards. A Mac tells an app about the
/// sign that comes out, not about Shift.
const SHIFTED: [(&str, &str); 21] = [
    ("1", "!"),
    ("2", "@"),
    ("3", "#"),
    ("4", "$"),
    ("5", "%"),
    ("6", "^"),
    ("7", "&"),
    ("8", "*"),
    ("9", "("),
    ("0", ")"),
    ("-", "_"),
    ("=", "+"),
    ("[", "{"),
    ("]", "}"),
    ("\\", "|"),
    (";", ":"),
    ("'", "\""),
    (",", "<"),
    (".", ">"),
    ("/", "?"),
    ("`", "~"),
];

/// What a Mac keeps for itself, whichever program is in front.
const SYSTEMS_OWN: [&str; 13] = [
    "cmd+space",
    "alt+cmd+space",
    "ctrl+space",
    "ctrl+cmd+space",
    "cmd+tab",
    "cmd+shift+tab",
    "cmd+`",
    "cmd+~",
    "cmd+shift+3",
    "cmd+shift+4",
    "cmd+shift+5",
    "cmd+?",
    "alt+cmd+escape",
];

impl Keys {
    /// Reads `cmd+shift+e`. The last part is the key.
    pub fn parse(text: &str) -> Option<Self> {
        let mut modifiers = Modifiers::default();
        let mut rest = text.trim().to_lowercase();
        loop {
            let names = [
                "main", "cmd", "command", "ctrl", "control", "alt", "option", "shift",
            ];
            let first = names.into_iter().find(|name| {
                rest.strip_prefix(name)
                    .is_some_and(|rest| rest.len() > 1 && rest.starts_with('+'))
            });
            let Some(name) = first else { break };
            match name {
                "main" | "cmd" | "command" if MAC => modifiers.platform = true,
                "main" | "cmd" | "command" | "ctrl" | "control" => modifiers.control = true,
                "alt" | "option" => modifiers.alt = true,
                _ => modifiers.shift = true,
            }
            rest.drain(..=name.len());
        }
        let one = rest.chars().count() == 1 && !rest.contains(char::is_whitespace);
        let known = NAMED.iter().any(|(name, ..)| *name == rest) || is_function_key(&rest);
        if !one && !known {
            return None;
        }
        if MAC && modifiers.shift {
            // Letters are the ones that keep their Shift.
            let sign = SHIFTED.iter().find(|(plain, _)| *plain == rest);
            if let Some((_, sign)) = sign {
                modifiers.shift = false;
                rest = (*sign).to_owned();
            }
        }
        Some(Self {
            modifiers,
            key: rest,
        })
    }

    pub fn pressed(keystroke: &Keystroke) -> Self {
        Self {
            modifiers: keystroke.modifiers,
            key: keystroke.key.to_lowercase(),
        }
    }

    pub fn of(binding: &KeyBinding) -> Option<Self> {
        let [one] = binding.keystrokes() else {
            return None;
        };
        Some(Self {
            modifiers: *one.modifiers(),
            key: one.key().to_owned(),
        })
    }

    /// Only the key, with nothing held.
    pub fn is_only(&self, key: &str) -> bool {
        self.key == key && !self.modifiers.modified()
    }

    fn written(&self) -> String {
        let held = [
            (self.modifiers.control, "ctrl+"),
            (self.modifiers.alt, "alt+"),
            (self.modifiers.shift, "shift+"),
            (self.modifiers.platform, "cmd+"),
        ];
        let held = held.into_iter().filter_map(|(on, name)| on.then_some(name));
        held.collect::<String>() + &self.key
    }

    /// As GPUI writes them.
    pub fn for_gpui(&self) -> String {
        let written = self.written();
        let held = written.len() - self.key.len();
        written[..held].replace('+', "-") + &self.key
    }

    /// What is held down and the key itself, for what isn't GPUI.
    #[cfg_attr(
        not(any(target_os = "macos", windows)),
        expect(dead_code, reason = "Linux has nothing for it yet")
    )]
    pub fn parts(&self) -> (Modifiers, &str) {
        (self.modifiers, &self.key)
    }

    /// As the system's own menus show them.
    pub fn shown(&self) -> String {
        let named = NAMED.iter().find(|(name, ..)| *name == self.key);
        let key = match named {
            Some((_, sign, _)) if MAC => (*sign).to_owned(),
            Some((.., word)) => (*word).to_owned(),
            None => self.key.to_uppercase(),
        };
        held(self.modifiers) + &key
    }

    /// For someone who hears it.
    pub fn said(&self) -> String {
        let named = NAMED.iter().find(|(name, ..)| *name == self.key);
        let key = named.map_or_else(|| self.key.to_uppercase(), |(.., word)| (*word).to_owned());
        let held = [
            (self.modifiers.control, "Control "),
            (self.modifiers.alt, if MAC { "Option " } else { "Alt " }),
            (self.modifiers.shift, "Shift "),
            (self.modifiers.platform, "Command "),
        ];
        let held = held.into_iter().filter_map(|(on, name)| on.then_some(name));
        held.collect::<String>() + &key
    }

    /// Why these can't be a shortcut at all, as a sentence.
    fn unusable(&self) -> Option<String> {
        let shown = self.shown();
        let held = &self.modifiers;
        if held.function || !MAC && held.platform {
            return Some(format!("{shown} belongs to your computer."));
        }
        if MAC
            && SYSTEMS_OWN
                .iter()
                .any(|own| Self::parse(own).as_ref() == Some(self))
        {
            return Some(format!("{shown} belongs to your Mac."));
        }
        // Without one of these a key writes something, in one language or another.
        // Off a Mac, Alt with an arrow doesn't, and two commands have it.
        let arrow = matches!(&*self.key, "up" | "down" | "left" | "right");
        let writes = !(held.platform || held.control || !MAC && held.alt && arrow);
        if writes && !is_function_key(&self.key) {
            let with = if MAC { "\u{2318} or \u{2303}" } else { "Ctrl" };
            return Some(format!("A shortcut needs {with}, so that it isn't typed."));
        }
        None
    }
}

/// Modifiers as they are held, for a shortcut that is only half pressed.
pub fn held(modifiers: Modifiers) -> String {
    let held = [
        (modifiers.control, "\u{2303}", "Ctrl+"),
        (modifiers.alt, "\u{2325}", "Alt+"),
        (modifiers.shift, "\u{21e7}", "Shift+"),
        (modifiers.platform, "\u{2318}", "Win+"),
    ];
    let held = held
        .into_iter()
        .filter_map(|(on, sign, word)| on.then_some(if MAC { sign } else { word }));
    held.collect()
}

fn is_function_key(key: &str) -> bool {
    let number = key
        .strip_prefix('f')
        .and_then(|rest| rest.parse::<u8>().ok());
    number.is_some_and(|number| (1..=24).contains(&number))
}

/// What the writer changed. None is a command that has no shortcut any more.
pub type Own = BTreeMap<&'static str, Option<Keys>>;

/// Why a command can't have some keys.
#[derive(Clone, Debug, PartialEq)]
pub enum Clash {
    /// Nothing can be done about it.
    Never(String),
    /// Another command has them, and could give them up.
    With(&'static str),
}

#[derive(Clone, Default)]
pub struct Shortcuts {
    own: Own,
    now: BTreeMap<&'static str, Vec<Keys>>,
    /// What in the file can't be used, as a sentence.
    remark: Option<String>,
}

impl Global for Shortcuts {}

impl Shortcuts {
    pub fn new(own: Own) -> Self {
        Self::settle(own, Vec::new())
    }

    /// Reads the file. Without one, all are ours.
    pub fn load(path: &Path) -> Self {
        match read(path) {
            Ok(None) => Self::new(Own::new()),
            Ok(Some(text)) => match parse(&text) {
                Ok((own, odd)) => Self::settle(own, odd),
                Err(error) => Self::broken(&error),
            },
            Err(error) => Self::broken(&error),
        }
    }

    fn broken(error: &str) -> Self {
        log::warn!("shortcuts: {error}");
        let remark = "Your shortcuts file can't be read, so the original shortcuts are in use.";
        Self {
            remark: Some(remark.into()),
            ..Self::new(Own::new())
        }
    }

    /// Leaves out what can't be, and gives the rest their keys.
    fn settle(asked: Own, mut odd: Vec<String>) -> Self {
        let mut own = Own::new();
        for (id, keys) in asked {
            let Some(command) = commands::named(id) else {
                continue;
            };
            let name = command.name(Pasting::default());
            let wrong = if command.fixed {
                Some(format!(
                    "The shortcut for \u{201c}{name}\u{201d} can't be changed."
                ))
            } else {
                keys.as_ref().and_then(|keys| {
                    let twin = own.iter().find(|(_, other)| other.as_ref() == Some(keys));
                    let twin = twin.and_then(|(id, _)| commands::named(id));
                    never(keys).or(twin.map(|twin| {
                        let twin = twin.name(Pasting::default());
                        let shown = keys.shown();
                        format!("{shown} is there twice, and \u{201c}{twin}\u{201d} has it.")
                    }))
                })
            };
            match wrong {
                Some(wrong) => odd.push(wrong),
                None => {
                    own.insert(id, keys);
                }
            }
        }
        for wrong in &odd {
            log::warn!("shortcuts: {wrong}");
        }
        let remark = odd.first().map(|first| {
            let rest = match odd.len() - 1 {
                0 => String::new(),
                1 => " One more shortcut there can't be used either.".to_owned(),
                more => format!(" {more} more shortcuts there can't be used either."),
            };
            format!("Something in your shortcuts file isn't used. {first}{rest}")
        });
        let mut this = Self {
            own,
            now: BTreeMap::new(),
            remark,
        };
        for command in commands::all() {
            let keys = match this.own.get(command.id) {
                Some(keys) => keys.iter().cloned().collect(),
                None => {
                    let taken = |keys: &Keys| this.own.values().flatten().any(|own| own == keys);
                    original(command).filter(|keys| !taken(keys)).collect()
                }
            };
            this.now.insert(command.id, keys);
        }
        this
    }

    pub fn get(cx: &App) -> Self {
        cx.try_global::<Self>()
            .cloned()
            .unwrap_or_else(|| Self::new(Own::new()))
    }

    pub fn own(&self) -> &Own {
        &self.own
    }

    pub fn remark(&self) -> Option<&str> {
        self.remark.as_deref()
    }

    /// What a command has now, the one to show first.
    pub fn keys(&self, id: &str) -> &[Keys] {
        self.now.get(id).map_or(&[], Vec::as_slice)
    }

    pub fn shown(&self, id: &str) -> String {
        self.keys(id).first().map_or_else(String::new, Keys::shown)
    }

    /// Whether a command can have these keys.
    pub fn clash(&self, id: &str, keys: &Keys) -> Option<Clash> {
        if let Some(why) = never(keys) {
            return Some(Clash::Never(why));
        }
        let mut others = self.now.iter().filter(|(other, _)| **other != id);
        let other = others.find(|(_, has)| has.contains(keys));
        other.map(|(other, _)| Clash::With(other))
    }

    /// What the file would hold with this command changed. Whichever command
    /// has the keys now loses them.
    pub fn with(&self, id: &'static str, keys: Option<Keys>) -> Own {
        let mut own = self.own.clone();
        if let Some(keys) = &keys {
            for (other, has) in &mut own {
                if *other != id && has.as_ref() == Some(keys) {
                    *has = None;
                }
            }
        }
        let command = commands::named(id);
        let first = command.and_then(|command| original(command).next());
        if keys == first {
            own.remove(id);
        } else {
            own.insert(id, keys);
        }
        own
    }
}

/// The keys a command came with.
pub fn original(command: &Command) -> impl Iterator<Item = Keys> + use<> {
    command.keys.iter().filter_map(|keys| Keys::parse(keys))
}

/// Why no command can be given these, as a sentence.
fn never(keys: &Keys) -> Option<String> {
    if let Some(why) = keys.unusable() {
        return Some(why);
    }
    let fixed = commands::all().filter(|command| command.fixed);
    let mut fixed = fixed.filter(|command| original(command).any(|own| own == *keys));
    if let Some(command) = fixed.next() {
        let name = command.name(Pasting::default());
        return Some(format!("{} is always for {name}.", keys.shown()));
    }
    // The list moves a note with the keys that go to the next one elsewhere. It
    // has the arrows alone for that.
    if commands::all().any(|command| original(command).any(|own| own == *keys)) {
        return None;
    }
    let mut others = keys::fixed().into_iter();
    others
        .any(|binding| Keys::of(&binding).as_ref() == Some(keys))
        .then(|| format!("{} is for moving about and editing text.", keys.shown()))
}

fn read(path: &Path) -> Result<Option<String>, String> {
    // Looked at first: opening a pipe would wait for ever.
    let about = match fs::metadata(path) {
        Ok(about) => about,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.to_string()),
    };
    if !about.is_file() || about.len() > LARGEST {
        return Err("it isn't a shortcuts file".into());
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|file| file.take(LARGEST).read_to_end(&mut bytes))
        .map_err(|error| error.to_string())?;
    let text = String::from_utf8(bytes).map_err(|_| "it isn't UTF-8 text")?;
    Ok(Some(text.trim_start_matches('\u{feff}').to_owned()))
}

/// What a file asks for, and what in it means nothing.
/// Some commands had another name before 2026-12-30: Quick Note, and the window
/// for finding a note, which is the search now. Their keys are kept, and written
/// under the new name.
fn renamed(text: &str) -> String {
    const NAMES: [(&str, &str); 2] = [("new-thought", "quick-note"), ("find-note", "search-notes")];
    let mut text = text.to_owned();
    for (old, new) in NAMES {
        let is_new = text.lines().any(|line| sets(line, new));
        let lines = text.split_inclusive('\n').filter_map(|line| {
            if !sets(line, old) {
                return Some(line.to_owned());
            }
            (!is_new).then(|| line.replacen(old, new, 1))
        });
        text = lines.collect();
    }
    text
}

fn parse(text: &str) -> Result<(Own, Vec<String>), String> {
    let table: toml::Table =
        toml::from_str(&renamed(text)).map_err(|error| error.message().to_owned())?;
    let mut own = Own::new();
    let mut odd = Vec::new();
    for (id, value) in table {
        if id == "notanib-shortcuts" {
            if value.as_integer().is_none_or(|format| format > FORMAT) {
                return Err("it was made for a newer notanib".into());
            }
            continue;
        }
        let Some(command) = commands::named(&id) else {
            // Perhaps from a notanib with more commands. It stays in the file.
            log::warn!("shortcuts: there is no command {id:?}");
            continue;
        };
        let keys = match value.as_str().map(str::trim) {
            Some("") => None,
            Some(keys) if Keys::parse(keys).is_some() => Keys::parse(keys),
            _ => {
                let name = command.name(Pasting::default());
                odd.push(format!(
                    "The keys for \u{201c}{name}\u{201d} can't be read."
                ));
                continue;
            }
        };
        own.insert(command.id, keys);
    }
    Ok((own, odd))
}

/// Writes what was changed, and leaves everything else in the file alone.
pub fn save(path: &Path, own: &Own) -> io::Result<()> {
    edit_file(path, TEMPLATE, |text| {
        let (before, _) = parse(text).ok()?;
        let mut text = renamed(text);
        for command in commands::all() {
            let id = command.id;
            if before.get(id) == own.get(id) {
                continue;
            }
            text = match own.get(id) {
                Some(keys) => {
                    let keys = keys.as_ref().map_or_else(String::new, Keys::written);
                    with_line(&text, id, &toml::Value::from(keys).to_string())
                }
                None => without_line(&text, id),
            };
        }
        (parse(&text).ok()?.0 == *own).then_some(text)
    })
}

/// The shortcut for an action, as the system writes it. Empty if it has none.
pub fn hint(action: &dyn Action, cx: &App) -> String {
    let same = |command: &&Command| (command.action)().partial_eq(action);
    let command = commands::all().find(same);
    let shown = |command: &Command| match cx.try_global::<Shortcuts>() {
        Some(shortcuts) => shortcuts.shown(command.id),
        None => original(command)
            .next()
            .map_or_else(String::new, |keys| keys.shown()),
    };
    command.map_or_else(String::new, shown)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(text: &str) -> Keys {
        Keys::parse(text).unwrap()
    }

    fn own(all: &[(&'static str, &str)]) -> Own {
        let all = all.iter();
        all.map(|(id, text)| (*id, (!text.is_empty()).then(|| keys(text))))
            .collect()
    }

    #[test]
    fn the_keys_of_quick_note_outlive_its_old_name() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("shortcuts.toml");
        let old = "notanib-shortcuts = 1\nnew-thought = \"cmd+alt+y\" # mine\n";
        fs::write(&path, old).unwrap();
        let shortcuts = Shortcuts::load(&path);
        assert_eq!(shortcuts.keys("quick-note"), [keys("cmd+alt+y")]);
        let mut own = shortcuts.own().clone();
        own.insert("find-next", Keys::parse("cmd+alt+u"));
        save(&path, &own).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(
            text.contains("quick-note = \"cmd+alt+y\" # mine\n"),
            "{text}"
        );
        assert!(!text.contains("new-thought"), "{text}");
        // Back to ours, and the old line doesn't come back.
        own.remove("quick-note");
        save(&path, &own).unwrap();
        assert_eq!(Shortcuts::load(&path).own(), &own);
    }

    #[test]
    fn the_keys_for_finding_a_note_go_to_the_search() {
        let of = |text: &str| {
            let (own, odd) = parse(text).unwrap();
            assert!(odd.is_empty());
            own
        };
        let j = own(&[("search-notes", "cmd+alt+j")]);
        assert_eq!(of("find-note = \"cmd+alt+j\"\n"), j);
        let both = "find-note = \"cmd+alt+y\"\nsearch-notes = \"cmd+alt+j\"\n";
        assert_eq!(of(both), j);
        let ours = Shortcuts::new(Own::new());
        let keys = ours.keys("search-notes");
        assert_eq!(keys, [self::keys("cmd+p"), self::keys("cmd+shift+f")]);
    }

    #[test]
    fn no_two_commands_come_with_the_same_keys() {
        let mut seen = BTreeMap::new();
        for command in commands::all() {
            assert_eq!(original(command).count(), command.keys.len());
            for keys in original(command) {
                let shown = keys.shown();
                if !command.fixed {
                    assert_eq!(never(&keys), None, "{}", command.id);
                }
                let before = seen.insert(shown.clone(), command.id);
                assert_eq!(before, None, "{shown} is also for {}", command.id);
            }
        }
    }

    #[test]
    fn keys_are_read_as_people_write_them() {
        assert_eq!(keys("Shift+CMD+e"), keys("cmd+shift+E"));
        assert_eq!(keys("cmd++").key, "+");
        assert_eq!(keys("f5").written(), "f5");
        for odd in ["", "cmd", "cmd+", "cmd+shift", "cmd+ee", "hyper+e", "f99"] {
            assert_eq!(Keys::parse(odd), None, "{odd}");
        }
        for command in commands::all() {
            for keys in original(command) {
                assert_eq!(Keys::parse(&keys.written()), Some(keys));
            }
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn keys_are_shown_as_a_mac_shows_them() {
        assert_eq!(keys("cmd+shift+e").shown(), "\u{21e7}\u{2318}E");
        assert_eq!(keys("cmd+alt+up").shown(), "\u{2325}\u{2318}\u{2191}");
        assert_eq!(keys("cmd+alt+shift+v").for_gpui(), "alt-shift-cmd-v");
        // A Mac says which sign comes out, and not that Shift was held.
        assert_eq!(keys("cmd+shift+/"), keys("cmd+?"));
    }

    #[test]
    fn some_keys_are_never_a_shortcut() {
        let main = if MAC { "cmd" } else { "ctrl" };
        for odd in ["e", "shift+e", "alt+e", "tab"] {
            assert!(never(&keys(odd)).is_some(), "{odd}");
        }
        for odd in ["z", "c", "q"] {
            assert!(never(&keys(&format!("{main}+{odd}"))).is_some(), "{odd}");
        }
        assert!(!MAC || never(&keys("cmd+space")).is_some());
        assert_eq!(never(&keys("f6")), None);
        assert_eq!(never(&keys(&format!("{main}+j"))), None);
    }

    #[test]
    fn a_shortcut_moves_from_one_command_to_another() {
        let now = Shortcuts::new(Own::new());
        let theirs = keys("main+b");
        assert_eq!(now.clash("italic", &theirs), Some(Clash::With("bold")));
        assert_eq!(now.clash("bold", &theirs), None);
        let now = Shortcuts::new(now.with("italic", Some(theirs.clone())));
        assert_eq!(now.keys("italic"), std::slice::from_ref(&theirs));
        assert!(now.keys("bold").is_empty());
        // And on to a third, which leaves the second without.
        let now = Shortcuts::new(now.with("underline", Some(theirs.clone())));
        assert!(now.keys("italic").is_empty());
        // Its own again, it isn't a change any more.
        let now = Shortcuts::new(now.with("underline", Some(keys("main+u"))));
        assert_eq!(now.own(), &own(&[("italic", "")]));
        assert_eq!(now.keys("bold"), [theirs]);
    }

    #[test]
    fn a_file_with_clashes_is_used_as_far_as_it_goes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("shortcuts.toml");
        let text = "bold = \"cmd+j\"\nitalic = \"cmd+j\"\ncopy = \"cmd+y\"\nquote = \"e\"\n\
                    code = 7\nfuture = \"cmd+shift+y\"\nlink = \"\"\n";
        fs::write(&path, text).unwrap();
        let now = Shortcuts::load(&path);
        assert_eq!(now.own(), &own(&[("bold", "cmd+j"), ("link", "")]));
        assert_eq!(now.shown("italic"), keys("main+i").shown());
        let remark = now.remark().unwrap();
        assert!(remark.ends_with("3 more shortcuts there can't be used either."));

        fs::write(&path, "bold = ").unwrap();
        let now = Shortcuts::load(&path);
        assert!(now.own().is_empty() && now.remark().is_some());
        fs::remove_file(&path).unwrap();
        assert_eq!(Shortcuts::load(&path).remark(), None);
    }

    #[test]
    fn saving_leaves_what_others_wrote_alone() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("shortcuts.toml");
        let first = own(&[("toggle-focus", "cmd+shift+j")]);
        save(&path, &first).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("# notanib shortcuts."));
        assert_eq!(Shortcuts::load(&path).own(), &first);

        let text = text + "bold = \"cmd+j\" # as in my other program\nfuture = \"f9\"\n";
        fs::write(&path, &text).unwrap();
        let both = own(&[("bold", "f8"), ("toggle-focus", "cmd+shift+j")]);
        save(&path, &both).unwrap();
        let kept = fs::read_to_string(&path).unwrap();
        assert_eq!(kept, text.replace("\"cmd+j\"", "\"f8\""));
        save(&path, &Own::new()).unwrap();
        let kept = fs::read_to_string(&path).unwrap();
        assert!(kept.contains("future = \"f9\"") && !kept.contains("\nbold"));

        // One that can't be read is set aside.
        fs::write(&path, "bold = ").unwrap();
        save(&path, &first).unwrap();
        assert_eq!(Shortcuts::load(&path).own(), &first);
        let aside = dir.path().join("shortcuts before 1.toml");
        assert_eq!(fs::read_to_string(aside).unwrap(), "bold = ");
    }
}
