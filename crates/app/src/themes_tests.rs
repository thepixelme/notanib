use super::*;
use crate::theme::tests::{assert_readable, ink_on_paper};
use WindowAppearance::{Dark, Light};

const SMALL: &str = r##"
notanib-theme = 1
name = "Pine"
[light]
paper = "#ffffff"
ink = "#1f2a24"
accent = "#1f5a3c"
"##;

fn folder(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (name, text) in files {
        fs::write(dir.path().join(name), text).unwrap();
    }
    dir
}

fn error(text: &str) -> String {
    parse(text).unwrap_err()
}

#[test]
fn ours_are_valid_and_readable_as_written() {
    for (id, text) in BUILT_IN {
        let (name, pair) = parse(text).unwrap();
        assert_eq!(pair.moved, [""; 0], "{name}");
        assert!(text.contains(&format!("\nname = \"{name}\"\n")), "{id}");
        assert_ne!(pair.light, pair.dark);
        for (theme, when) in [(&pair.light, "light"), (&pair.dark, "dark")] {
            assert_readable(theme, &format!("{name}, {when}"));
            assert!(ink_on_paper(theme) >= 7.0);
        }
    }
    let ids: Vec<_> = list(Path::new("/nowhere"))
        .into_iter()
        .map(|entry| entry.id)
        .collect();
    assert_eq!(ids[0], DEFAULT);
    assert_eq!(ids.len(), BUILT_IN.len());
}

/// These ids are in people's state files.
#[test]
fn a_theme_chosen_under_its_old_name_is_still_chosen() {
    let nowhere = Path::new("/nowhere");
    for (id, name, paper) in [
        ("european-atelier", "Florence Atelier", 0xfaf8f1),
        ("japanese-stationery", "Kyoto Stationery", 0xfaf8f3),
        ("contemporary-minimalism", "Zurich Studio", 0xfcfcfd),
        ("original", "Oxford Original", 0xfbfaf7),
    ] {
        let themes = Themes::load(nowhere, Some(id));
        assert_eq!(themes.chosen().unwrap().name, name);
        assert_eq!(themes.at(Light).paper, rgb(paper).into());
        assert_eq!(themes.problem(), None);
    }
    let fresh = Themes::load(nowhere, None);
    assert_eq!(fresh.chosen().unwrap().name, "Bordeaux Heritage");
}

#[test]
fn a_theme_can_be_five_lines_long() {
    let (name, pair) = parse(SMALL).unwrap();
    assert_eq!(name, "Pine");
    assert_eq!(pair.light, pair.dark);
    assert_eq!(pair.moved, [""; 0]);
}

#[test]
fn mistakes_are_said_with_their_line() {
    let with = |from: &str, to: &str| error(&SMALL.replace(from, to));
    assert_eq!(
        with("#1f2a24", "green"),
        "line 6: \u{201c}green\u{201d} isn't a colour. Write it like #2b2623."
    );
    assert!(with("accent", "acent").contains("unknown field `acent`"));
    assert!(with("accent = \"#1f5a3c\"", "").contains("missing field `accent`"));
    assert!(with("[light]", "[light").starts_with("line 4: "));
    assert_eq!(
        with("notanib-theme = 1", "notanib-theme = 2\nshiny = true"),
        "it needs a newer notanib."
    );
    assert_eq!(
        with("notanib-theme = 1", ""),
        "it doesn't say notanib-theme = 1."
    );
    assert_eq!(with("Pine", "\\u202e \\n"), "it has no name.");
    assert_eq!(
        error("notanib-theme = 1\nname = \"a\""),
        "it has no [light] or [dark] colours."
    );
}

#[test]
fn colours_that_hide_the_words_are_moved_and_named() {
    let (_, pair) = parse(&SMALL.replace("#1f2a24", "#fefefe")).unwrap();
    assert_eq!(pair.moved, ["light ink"]);
    assert_readable(&pair.light, "white on white");
}

#[test]
fn hostile_files_do_no_harm() {
    let deep = format!("x = {}", "[".repeat(60_000));
    let long = SMALL.replace("accent", &"a".repeat(50_000));
    let name = SMALL.replace("Pine", &"\\u202eePi\\n\\u0007".repeat(5_000));
    for text in [&deep, &long, "\0\0\0", "= = =", "[light]", ""] {
        let said = error(text);
        assert!(said.chars().count() < 250, "{said}");
        assert!(!said.contains(char::is_control));
    }
    let shown = parse(&name).unwrap().0;
    assert!(shown.chars().count() <= 41, "{shown}");
    assert!(!shown.contains(['\u{202e}', '\n', '\u{7}']));

    let dir = folder(&[
        ("big.toml", &" ".repeat(LARGEST as usize + 1)),
        ("good.toml", SMALL),
        ("readme.txt", "not a theme"),
        (".hidden.toml", SMALL),
    ]);
    fs::create_dir(dir.path().join("folder.toml")).unwrap();
    fs::write(dir.path().join("bytes.toml"), [0xff, 0xfe, 0x00]).unwrap();
    #[cfg(unix)]
    {
        // Reading these to the end would never finish.
        std::os::unix::fs::symlink("/dev/zero", dir.path().join("zero.toml")).unwrap();
        std::os::unix::fs::symlink("loop.toml", dir.path().join("loop.toml")).unwrap();
        let pipe = dir.path().join("pipe.toml");
        let made = std::process::Command::new("mkfifo").arg(pipe).status();
        assert!(made.unwrap().success());
    }
    let themes = Themes::load(dir.path(), None);
    let theirs = &themes.entries()[BUILT_IN.len()..];
    let good: Vec<_> = theirs.iter().filter(|e| !e.is_broken()).collect();
    assert_eq!(good.len(), 1);
    assert_eq!(good[0].id, "good.toml");
    assert_eq!(theirs.len(), if cfg!(unix) { 7 } else { 4 });

    for number in 0..MOST + 20 {
        fs::write(dir.path().join(format!("{number}.toml")), SMALL).unwrap();
    }
    assert_eq!(list(dir.path()).len(), BUILT_IN.len() + MOST);
}

#[test]
fn random_bytes_and_random_edits_never_stop_the_app() {
    let mut seed = 11u32;
    let mut next = |below: usize| {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 8) as usize % below
    };
    let whole = BUILT_IN[0].1.as_bytes();
    for _ in 0..3_000 {
        let mut bytes = whole.to_vec();
        for _ in 0..=next(6) {
            let at = next(bytes.len().max(1));
            if bytes.is_empty() {
                break;
            }
            match next(3) {
                0 => bytes[at] = next(256) as u8,
                1 => drop(bytes.remove(at)),
                _ => bytes.truncate(at.max(1)),
            }
        }
        if let Ok((_, pair)) = parse(&String::from_utf8_lossy(&bytes)) {
            assert_readable(&pair.light, "changed by chance");
            assert_readable(&pair.dark, "changed by chance");
        }
    }
}

#[test]
fn a_broken_or_missing_choice_keeps_colours_that_work() {
    let dir = folder(&[("pine.toml", SMALL)]);
    let mut themes = Themes::load(dir.path(), Some("pine.toml"));
    let pine = themes.at(Light);
    assert_eq!(themes.problem(), None);
    assert!(!themes.reload());

    fs::write(dir.path().join("pine.toml"), "oops").unwrap();
    assert!(themes.reload());
    assert_eq!(themes.at(Light), pine);
    assert!(themes.problem().unwrap().contains("line 1"));
    assert!(!themes.choose("pine.toml"));

    fs::remove_file(dir.path().join("pine.toml")).unwrap();
    assert!(themes.reload());
    assert_eq!(themes.at(Light), pine);
    assert!(themes.problem().unwrap().contains("is gone"));

    // At launch there are no earlier colours, so ours are used.
    let fresh = Themes::load(dir.path(), Some("pine.toml"));
    assert_eq!(fresh.at(Dark), Themes::load(dir.path(), None).at(Dark));
    assert!(fresh.problem().is_some());

    // It comes back by itself when the file does.
    fs::write(dir.path().join("pine.toml"), SMALL).unwrap();
    assert!(themes.reload());
    assert_eq!(themes.problem(), None);
}

#[test]
fn installing_never_replaces_a_file() {
    let from = folder(&[("anything.toml", SMALL), ("bad.toml", "oops")]);
    let home = tempfile::tempdir().unwrap();
    let mut themes = Themes::load(&home.path().join("themes"), None);
    let source = from.path().join("anything.toml");
    let first = themes.install(&source).unwrap();
    assert_eq!(first, "Pine theme.toml");
    // The same file again is the same theme.
    assert_eq!(themes.install(&source).unwrap(), first);
    fs::write(&source, SMALL.replace("#ffffff", "#fafafa")).unwrap();
    assert_eq!(themes.install(&source).unwrap(), "Pine theme 2.toml");
    let there = fs::read_to_string(home.path().join("themes").join(first)).unwrap();
    assert_eq!(there, SMALL);
    assert!(themes.install(&from.path().join("bad.toml")).is_err());
    assert!(themes.install(from.path()).is_err());
    assert_eq!(themes.entries().len(), BUILT_IN.len() + 2);

    // A name can't lead out of the folder.
    fs::write(&source, SMALL.replace("Pine", "../../../etc/passwd")).unwrap();
    assert_eq!(themes.install(&source).unwrap(), "etcpasswd.toml");
}

#[test]
fn editing_one_of_ours_makes_a_copy_that_looks_the_same() {
    let home = tempfile::tempdir().unwrap();
    let mut themes = Themes::load(home.path(), None);
    let before = themes.at(Light);
    let (id, path) = themes.file_to_edit().unwrap();
    assert_eq!(id, "My Bordeaux Heritage.toml");
    assert!(themes.choose(&id));
    assert_eq!(themes.chosen().unwrap().name, "My Bordeaux Heritage");
    assert_eq!(themes.at(Light), before);
    assert!(fs::read_to_string(&path).unwrap().contains("# the page"));
    // The writer's own file is opened as it is.
    assert_eq!(themes.file_to_edit().unwrap(), (id, path));
    themes.choose(DEFAULT);
    assert_eq!(
        themes.file_to_edit().unwrap().0,
        "My Bordeaux Heritage 2.toml"
    );
}
