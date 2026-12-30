//! The typefaces that come inside the app, so that it looks the same on every
//! computer. Where they are from: assets/fonts/README.md.

use gpui::{App, AssetSource, Font, FontStyle, FontWeight, SharedString, TextSystem, font};
use std::borrow::Cow;

/// Notes, and the titles in the list. This is what people see and what settings
/// say, on every system. To draw with it, ask for [`here`].
pub const WRITING: &str = "Source Serif 4";
/// Windows adds the size that a typeface was designed for to its name.
const WRITING_ON_WINDOWS: &str = "Source Serif 4 14pt";
/// Buttons, menus and messages. The name has that size already, and Windows adds
/// it all the same.
pub const INTERFACE: &str = if cfg!(windows) {
    "Inter 18pt 18pt"
} else {
    "Inter 18pt"
};
/// Code in notes.
pub const CODE: &str = "Source Code Pro";

macro_rules! font {
    ($family:literal, $style:literal) => {
        include_bytes!(concat!(
            "../../../assets/fonts/",
            $family,
            "/",
            $family,
            "-",
            $style,
            ".ttf"
        ))
        .as_slice()
    };
}

/// The styles the app uses, and no others.
const FILES: [&[u8]; 12] = [
    font!("SourceSerif4", "Regular"),
    font!("SourceSerif4", "Italic"),
    font!("SourceSerif4", "Bold"),
    font!("SourceSerif4", "BoldItalic"),
    font!("Inter", "Regular"),
    font!("Inter", "Italic"),
    font!("Inter", "Medium"),
    font!("Inter", "Bold"),
    font!("SourceCodePro", "Regular"),
    font!("SourceCodePro", "Italic"),
    font!("SourceCodePro", "Bold"),
    font!("SourceCodePro", "BoldItalic"),
];

/// What this system calls a typeface.
pub fn here(family: &str) -> &str {
    match family {
        WRITING if cfg!(windows) => WRITING_ON_WINDOWS,
        family => family,
    }
}

/// The typefaces there are, by the names that people see.
pub fn installed(names: Vec<String>) -> Vec<String> {
    let names = names.into_iter().map(|name| {
        if cfg!(windows) && name == WRITING_ON_WINDOWS {
            WRITING.to_owned()
        } else {
            name
        }
    });
    names.collect()
}

/// The file of a style, if it is one of ours.
pub fn file(font: &Font) -> Option<&'static [u8]> {
    let leans = usize::from(font.style != FontStyle::Normal);
    let bold = font.weight >= FontWeight::SEMIBOLD;
    let ix = match font.family.as_ref() {
        WRITING | WRITING_ON_WINDOWS => leans + if bold { 2 } else { 0 },
        CODE => 8 + leans + if bold { 2 } else { 0 },
        INTERFACE if bold => 7,
        INTERFACE if leans == 1 => 5,
        INTERFACE if font.weight >= FontWeight::MEDIUM => 6,
        INTERFACE => 4,
        _ => return None,
    };
    Some(FILES[ix])
}

/// To be done before anything is drawn.
pub fn load(cx: &App) {
    let files = FILES.into_iter().map(Into::into).collect();
    if let Err(error) = cx.text_system().add_fonts(files) {
        // The system's own take their place.
        log::error!("couldn't load the app's fonts: {error}");
    }
}

/// What GPUI asks the app for by name. Words that lie on their side are drawn as
/// pictures, whose fonts are the computer's own and a few GPUI looks for under
/// fixed names. One of those names gets it ours.
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        let ours = path == "fonts/ibm-plex-sans/IBMPlexSans-Regular.ttf";
        Ok(ours.then_some(Cow::Borrowed(FILES[0])))
    }

    fn list(&self, _: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}

/// Whether there is a font of this name, ours or the computer's own.
pub fn is_here(family: &str, system: &TextSystem) -> bool {
    // A name that isn't there resolves to a font with another one.
    let found = system.get_font_for_id(system.resolve_font(&font(family.to_owned())));
    found.is_some_and(|found| found.family == family)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LETTERS: &str = "aăâbcdđeêghiklmnoôơpqrstuưvxyàằầèềìòồờùừỳáắấéếíóốớúứýảẳẩẻểỉỏổởủửỷãẵẫẽễĩõỗỡũữỹạặậẹệịọộợụựỵ₫";

    fn number(file: &[u8], at: usize) -> usize {
        usize::from(u16::from_be_bytes([file[at], file[at + 1]]))
    }

    fn table(file: &[u8], name: &[u8]) -> usize {
        let records = (0..number(file, 4)).map(|ix| 12 + ix * 16);
        let record = records.into_iter().find(|at| &file[*at..at + 4] == name);
        let at = record.expect("the table is there") + 8;
        number(file, at) << 16 | number(file, at + 2)
    }

    /// Whether a font draws a letter itself, from its table of characters.
    fn has(file: &[u8], letter: char) -> bool {
        let map = table(file, b"cmap");
        let letter = letter as usize;
        (0..number(file, map + 2)).any(|ix| {
            let record = map + 4 + ix * 8;
            let at = map + (number(file, record + 4) << 16 | number(file, record + 6));
            // Format 4 is runs of characters, by their ends.
            if number(file, at) != 4 {
                return false;
            }
            let runs = number(file, at + 6);
            let ends = at + 14;
            let run = (0..runs)
                .step_by(2)
                .find(|run| number(file, ends + run) >= letter);
            run.is_some_and(|run| {
                let start = number(file, ends + runs + 2 + run);
                let delta = number(file, ends + runs * 2 + 2 + run);
                let place = ends + runs * 3 + 2 + run;
                if letter < start {
                    return false;
                }
                let glyph = match number(file, place) {
                    0 => letter,
                    offset => number(file, place + offset + (letter - start) * 2),
                };
                glyph != 0 && (glyph + delta) & 0xffff != 0
            })
        })
    }

    #[test]
    fn every_font_has_every_vietnamese_letter() {
        let capitals: String = LETTERS.to_uppercase();
        for (ix, file) in FILES.iter().enumerate() {
            for letter in LETTERS.chars().chain(capitals.chars()) {
                assert!(has(file, letter), "font {ix} has no {letter}");
            }
            assert!(!has(file, '字'), "the test would notice");
        }
    }

    #[test]
    fn bold_and_italic_are_drawn_and_not_made_up() {
        let styles: Vec<_> = FILES
            .iter()
            .map(|file| number(file, table(file, b"head") + 44) & 3)
            .collect();
        // One is bold and two is italic.
        assert_eq!(styles, [0, 2, 1, 3, 0, 2, 0, 1, 0, 2, 1, 3]);
    }

    #[cfg(windows)]
    #[test]
    fn windows_finds_every_style_of_ours() {
        let system = gpui_platform::current_platform(false).text_system();
        let files = FILES.into_iter().map(Into::into).collect();
        system.add_fonts(files).unwrap();
        let mut faces = std::collections::HashSet::new();
        for family in [here(WRITING), INTERFACE, here(CODE)] {
            for weight in [FontWeight::NORMAL, FontWeight::BOLD] {
                for style in [FontStyle::Normal, FontStyle::Italic] {
                    let font = Font {
                        weight,
                        style,
                        ..font(family.to_owned())
                    };
                    assert!(file(&font).is_some(), "{font:?}");
                    let id = system.font_id(&font).expect("it is there");
                    // Drawn in no other way, each has its own letters.
                    let size = |c| {
                        let letter = system.glyph_for_char(id, c).unwrap();
                        system.typographic_bounds(id, letter).unwrap()
                    };
                    let shape = format!("{family} {:?} {:?}", size('g'), size('W'));
                    let known = !faces.insert(shape);
                    // Inter's bold italic isn't one of the files, so it is made up.
                    let made_up = family == INTERFACE
                        && weight == FontWeight::BOLD
                        && style == FontStyle::Italic;
                    assert!(made_up || !known, "{font:?} looks like another");
                }
            }
        }
        let names = installed(system.all_font_names());
        assert!(names.iter().any(|name| name == WRITING));
        assert!(!names.iter().any(|name| name == WRITING_ON_WINDOWS));
    }
}
