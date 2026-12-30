//! The files of the typefaces, whose letters go into a PDF.
//!
//! Ours are in the program. For any other GPUI knows only a name, and for the
//! letters a typeface doesn't have, not even that, so the system is asked.

use super::{Book, Bytes, Drawing, Face, Faces, pdf};
use crate::fonts;
use gpui::{Font, FontId, FontStyle, FontWeight, TextSystem};
use std::collections::HashMap;
use std::sync::Arc;

/// What tells typefaces apart.
#[derive(Default)]
struct Shapes {
    /// Letters, each with the number of its shape.
    letters: Vec<(char, u32)>,
    /// How much room its letters need, for where they have other shapes in words
    /// than alone, as in Arabic. At [`SIZE`].
    room: [f32; 3],
}

const SIZE: f32 = 12.;

/// Finds the file of every typeface in a book. What it returns does the reading,
/// which can take a while and needs no window.
pub fn faces(book: &Book, system: &TextSystem) -> impl FnOnce() -> Faces + Send + use<> {
    let mut wanted: HashMap<FontId, Shapes> = HashMap::new();
    let inks = book.sheets.iter().flat_map(|sheet| &sheet.inks);
    for ink in inks {
        let Drawing::Letters(letters) = &ink.drawing else {
            continue;
        };
        let shapes = wanted.entry(letters.font).or_default();
        for letter in &letters.letters {
            let mut says = letters.text[letter.says.clone()].chars();
            if let (Some(char), None) = (says.next(), says.next())
                && !shapes.letters.iter().any(|(known, _)| *known == char)
            {
                shapes.letters.push((char, letter.id));
            }
        }
    }
    let wanted: Vec<_> = wanted
        .into_iter()
        .map(|(id, mut shapes)| {
            let most = system.bounding_box(id, gpui::px(SIZE)).size;
            let up = system.ascent(id, gpui::px(SIZE));
            shapes.room = [most.width, most.height, up].map(f32::from);
            (id, system.get_font_for_id(id), shapes)
        })
        .collect();
    move || {
        wanted
            .into_iter()
            .filter_map(|(id, font, shapes)| {
                let found = find(font.as_ref(), &shapes).filter(pdf::accepts);
                let face = found.or_else(|| system::instead(&shapes))?;
                Some((id, Arc::new(face)))
            })
            .collect()
    }
}

/// Whether the letters of a typeface can go into a PDF.
pub fn can_print(font: &Font) -> bool {
    ours(font).is_some()
        || system::named(font, &Shapes::default()).is_some_and(|face| pdf::accepts(&face))
}

fn find(font: Option<&Font>, shapes: &Shapes) -> Option<Face> {
    match font {
        Some(font) => ours(font).or_else(|| system::named(font, shapes)),
        // Letters another typeface had to draw. Ours is asked first.
        None => {
            let ours = |weight, style| {
                let font = Font {
                    weight,
                    style,
                    ..gpui::font(fonts::INTERFACE)
                };
                ours(&font).filter(|_| system::draws(&font, shapes))
            };
            let found = [FontWeight::NORMAL, FontWeight::BOLD].into_iter();
            let mut found = found.flat_map(|weight| {
                [FontStyle::Normal, FontStyle::Italic].map(|style| (weight, style))
            });
            found
                .find_map(|(weight, style)| ours(weight, style))
                .or_else(|| system::anywhere(shapes))
        }
    }
}

fn ours(font: &Font) -> Option<Face> {
    let data = fonts::file(font)?;
    Some(Face {
        data: Bytes::Ours(data),
        index: 0,
        axes: Vec::new(),
        instead: HashMap::new(),
    })
}

/// Which of the typefaces in a file has a name. Most files have only one.
#[cfg_attr(
    not(target_os = "macos"),
    expect(dead_code, reason = "only a Mac has it yet")
)]
fn index_of(data: &[u8], name: &str) -> Option<u32> {
    let long = |at: usize| Some(u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?));
    match data.get(..4)? {
        b"ttcf" => (0..long(8)?).find(|ix| {
            let start = long(12 + *ix as usize * 4);
            start.is_some_and(|start| is_called(data, start as usize, name))
        }),
        [0, 1, 0, 0] | b"OTTO" | b"true" => Some(0),
        _ => None,
    }
}

/// Whether the typeface that starts at a place in a file has this name.
#[cfg_attr(
    not(target_os = "macos"),
    expect(dead_code, reason = "only a Mac has it yet")
)]
fn is_called(data: &[u8], start: usize, name: &str) -> bool {
    let short = |at: usize| {
        let bytes = data.get(at..at + 2);
        bytes.map_or(0, |two| usize::from(u16::from_be_bytes([two[0], two[1]])))
    };
    let long = |at: usize| short(at) << 16 | short(at + 2);
    let mut tables = (0..short(start + 4)).map(|ix| start + 12 + ix * 16);
    let Some(names) = tables.find(|at| data.get(*at..at + 4) == Some(b"name")) else {
        return false;
    };
    let names = long(names + 8);
    let words = names + short(names + 4);
    (0..short(names + 2))
        .map(|ix| names + 6 + ix * 12)
        // The sixth name is the one programs use.
        .filter(|at| short(at + 6) == 6)
        .any(|at| {
            let from = words + short(at + 10);
            let Some(there) = data.get(from..from + short(at + 8)) else {
                return false;
            };
            let letters: Vec<u8> = there.iter().copied().filter(|byte| *byte != 0).collect();
            letters == name.as_bytes()
        })
}

#[cfg(target_os = "macos")]
#[expect(unsafe_code)]
mod system {
    //! Core Text, asked directly. Everything here only reads.

    use super::{Bytes, Face, Shapes, index_of, pdf};
    use gpui::{Font, FontStyle, FontWeight};
    use std::collections::HashMap;
    use std::ffi::{c_char, c_long, c_void};
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;
    use std::ptr::null;
    use std::sync::Arc;

    type Ref = *const c_void;

    #[repr(C)]
    struct Range {
        start: isize,
        len: isize,
    }

    #[repr(C)]
    struct Area {
        left: f64,
        bottom: f64,
        width: f64,
        height: f64,
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFRelease(it: Ref);
        fn CFStringCreateWithBytes(
            allocator: Ref,
            bytes: *const u8,
            len: c_long,
            encoding: u32,
            external: u8,
        ) -> Ref;
        fn CFStringGetCString(it: Ref, into: *mut c_char, size: c_long, encoding: u32) -> u8;
        fn CFURLGetFileSystemRepresentation(it: Ref, full: u8, buffer: *mut u8, len: isize) -> u8;
        fn CFDictionaryGetCount(it: Ref) -> isize;
        fn CFDictionaryGetKeysAndValues(it: Ref, keys: *mut Ref, values: *mut Ref);
        fn CFNumberGetValue(it: Ref, kind: isize, value: *mut c_void) -> u8;
    }

    #[link(name = "CoreText", kind = "framework")]
    unsafe extern "C" {
        static kCTFontURLAttribute: Ref;
        fn CTFontCreateWithNameAndOptions(
            name: Ref,
            size: f64,
            matrix: *const c_void,
            options: usize,
        ) -> Ref;
        fn CTFontCreateUIFontForLanguage(kind: u32, size: f64, language: Ref) -> Ref;
        fn CTFontCreateCopyWithSymbolicTraits(
            font: Ref,
            size: f64,
            matrix: *const c_void,
            value: u32,
            mask: u32,
        ) -> Ref;
        fn CTFontCreateForString(font: Ref, text: Ref, range: Range) -> Ref;
        fn CTFontCopyFamilyName(font: Ref) -> Ref;
        fn CTFontCopyPostScriptName(font: Ref) -> Ref;
        fn CTFontCopyAttribute(font: Ref, attribute: Ref) -> Ref;
        fn CTFontCopyVariation(font: Ref) -> Ref;
        fn CTFontGetBoundingBox(font: Ref) -> Area;
        fn CTFontGetAscent(font: Ref) -> f64;
        fn CTFontGetGlyphsForCharacters(
            font: Ref,
            characters: *const u16,
            glyphs: *mut u16,
            count: isize,
        ) -> u8;
    }

    const UTF_8: u32 = 0x0800_0100;
    const ITALIC: u32 = 1;
    const BOLD: u32 = 1 << 1;
    /// The system's own, for ordinary text.
    const SYSTEM: u32 = 2;
    const SIZE: f64 = super::SIZE as f64;
    /// Otherwise it can wait for a typeface to be switched on or downloaded.
    const ONLY_HERE: usize = 1 | 1 << 1;

    /// Something of the system's that is ours to let go of.
    struct Owned(Ref);

    impl Owned {
        fn new(it: Ref) -> Option<Self> {
            // Not `then_some`: that would make one of nothing, and let go of it.
            (!it.is_null()).then(|| Self(it))
        }
    }

    impl Drop for Owned {
        fn drop(&mut self) {
            // SAFETY: it isn't null, and it was made or copied for us, once.
            unsafe { CFRelease(self.0) }
        }
    }

    fn string(text: &str) -> Option<Owned> {
        // SAFETY: the bytes are UTF-8, as many as is said, and are copied.
        Owned::new(unsafe {
            CFStringCreateWithBytes(null(), text.as_ptr(), text.len() as c_long, UTF_8, 0)
        })
    }

    fn text(string: &Owned) -> Option<String> {
        let mut buffer = [0_u8; 512];
        // SAFETY: it writes no more than the length it is given, with a zero at
        // the end.
        let done = unsafe {
            CFStringGetCString(
                string.0,
                buffer.as_mut_ptr().cast(),
                buffer.len() as c_long,
                UTF_8,
            )
        };
        let end = buffer.iter().position(|byte| *byte == 0)?;
        (done != 0).then(|| String::from_utf8_lossy(&buffer[..end]).into_owned())
    }

    /// The typeface of a family that is as heavy and leans as much as asked.
    fn font(font: &Font) -> Option<Owned> {
        let family = font.family.as_ref();
        // SAFETY: the name lives until the end of the call, and no matrix is
        // allowed.
        let plain = if family.starts_with('.') {
            Owned::new(unsafe { CTFontCreateUIFontForLanguage(SYSTEM, SIZE, null()) })?
        } else {
            let name = string(family)?;
            let found = Owned::new(unsafe {
                CTFontCreateWithNameAndOptions(name.0, SIZE, null(), ONLY_HERE)
            })?;
            // A name that isn't there gets another typeface.
            let called = Owned::new(unsafe { CTFontCopyFamilyName(found.0) })?;
            if text(&called)? != family {
                return None;
            }
            found
        };
        let mut traits = 0;
        if font.weight >= FontWeight::SEMIBOLD {
            traits |= BOLD;
        }
        if font.style != FontStyle::Normal {
            traits |= ITALIC;
        }
        if traits == 0 {
            return Some(plain);
        }
        // SAFETY: as above. Null means that there is none like it.
        let styled = unsafe {
            CTFontCreateCopyWithSymbolicTraits(plain.0, SIZE, null(), traits, BOLD | ITALIC)
        };
        Some(Owned::new(styled).unwrap_or(plain))
    }

    /// Whether these are the shapes the typeface has for these letters.
    fn has(font: &Owned, shapes: &Shapes) -> bool {
        let mut some = shapes.letters.iter().take(8);
        some.all(|(char, id)| shape(font, *char).unwrap_or(0) == *id)
    }

    /// The number of the shape a typeface has for a letter.
    fn shape(font: &Owned, char: char) -> Option<u32> {
        let mut units = [0; 2];
        let count = char.encode_utf16(&mut units).len();
        let mut glyphs = [0_u16; 2];
        // SAFETY: both have room for as many as is said.
        unsafe {
            CTFontGetGlyphsForCharacters(
                font.0,
                units.as_ptr(),
                glyphs.as_mut_ptr(),
                count as isize,
            )
        };
        (glyphs[0] != 0).then_some(u32::from(glyphs[0]))
    }

    fn face(font: &Owned) -> Option<Face> {
        // SAFETY: the attribute is there for as long as the system's library is.
        let url = Owned::new(unsafe { CTFontCopyAttribute(font.0, kCTFontURLAttribute) })?;
        let mut buffer = [0_u8; 1024];
        // SAFETY: it writes no more than the length it is given, with a zero at
        // the end.
        let done = unsafe {
            CFURLGetFileSystemRepresentation(url.0, 1, buffer.as_mut_ptr(), buffer.len() as isize)
        };
        let end = buffer.iter().position(|byte| *byte == 0)?;
        if done == 0 {
            return None;
        }
        let path = Path::new(std::ffi::OsStr::from_bytes(&buffer[..end]));
        let data = std::fs::read(path).ok()?;
        // SAFETY: it returns a copy, or null.
        let name = Owned::new(unsafe { CTFontCopyPostScriptName(font.0) })?;
        let index = index_of(&data, &text(&name)?)?;
        Some(Face {
            data: Bytes::Read(Arc::new(data)),
            index,
            axes: axes(font),
            instead: HashMap::new(),
        })
    }

    fn axes(font: &Owned) -> Vec<([u8; 4], f32)> {
        const LONG: isize = 4;
        const DOUBLE: isize = 13;
        // SAFETY: null if it can be drawn in only one way. If not, names of the
        // axes as numbers, and how far along each it is.
        let Some(all) = Owned::new(unsafe { CTFontCopyVariation(font.0) }) else {
            return Vec::new();
        };
        let count = unsafe { CFDictionaryGetCount(all.0) }.max(0) as usize;
        let (mut keys, mut values) = (vec![null(); count], vec![null(); count]);
        // SAFETY: there is room for as many as there are, and they live as long
        // as the dictionary.
        unsafe { CFDictionaryGetKeysAndValues(all.0, keys.as_mut_ptr(), values.as_mut_ptr()) };
        keys.into_iter()
            .zip(values)
            .filter_map(|(key, value)| {
                let (mut name, mut along) = (0_i64, 0_f64);
                // SAFETY: both are numbers, asked for as what they are put into.
                let done = unsafe {
                    CFNumberGetValue(key, LONG, (&raw mut name).cast()) != 0
                        && CFNumberGetValue(value, DOUBLE, (&raw mut along).cast()) != 0
                };
                done.then(|| ((name as u32).to_be_bytes(), along as f32))
            })
            .collect()
    }

    pub fn named(wanted: &Font, shapes: &Shapes) -> Option<Face> {
        let found = font(wanted)?;
        if !has(&found, shapes) {
            // Some letters have several shapes, so this can still be right.
            log::warn!("{} doesn't draw all its letters as expected", wanted.family);
        }
        face(&found)
    }

    /// Apple's newest typeface for Chinese keeps its shapes in a way that only
    /// the Mac can read. These draw the same letters, just as wide.
    pub fn instead(shapes: &Shapes) -> Option<Face> {
        const OTHERS: [&str; 4] = [
            "Hiragino Sans GB",
            "Hiragino Sans",
            "Songti SC",
            "Arial Unicode MS",
        ];
        let found = OTHERS.into_iter().filter_map(|name| {
            let found = font(&gpui::font(name))?;
            let instead: HashMap<_, _> = shapes
                .letters
                .iter()
                .filter_map(|(char, id)| Some((*id, shape(&found, *char)?)))
                .collect();
            Some((found, instead))
        });
        // The first of those that have the most.
        let (found, instead) = found.rev().max_by_key(|(_, instead)| instead.len())?;
        let face = Face {
            instead,
            ..face(&found)?
        };
        pdf::accepts(&face).then_some(face)
    }

    pub fn draws(wanted: &Font, shapes: &Shapes) -> bool {
        font(wanted).is_some_and(|font| has(&font, shapes))
    }

    /// Whether the letters of a typeface need as much room as they should.
    fn as_large(font: &Owned, shapes: &Shapes) -> bool {
        // SAFETY: they only read numbers.
        let (most, up) = unsafe { (CTFontGetBoundingBox(font.0), CTFontGetAscent(font.0)) };
        let room = [most.width, most.height, up];
        let near = |(a, b): (f64, f32)| (a - f64::from(b)).abs() < 0.02;
        room.into_iter().zip(shapes.room).all(near)
    }

    /// The typeface the system draws letters with that others don't have.
    pub fn anywhere(shapes: &Shapes) -> Option<Face> {
        let (char, _) = shapes.letters.first()?;
        let letter = string(&char.to_string())?;
        let mut all = Vec::new();
        for traits in [0, ITALIC, BOLD, BOLD | ITALIC] {
            // Which it is depends on the one that doesn't have the letter.
            for family in [".SystemUIFont", "Georgia", "Menlo"] {
                let Some(asked) = font(&gpui::font(family)) else {
                    continue;
                };
                // SAFETY: as in `font`, and the range is that of the one letter.
                let asked = Owned::new(unsafe {
                    CTFontCreateCopyWithSymbolicTraits(asked.0, SIZE, null(), traits, BOLD | ITALIC)
                })
                .unwrap_or(asked);
                let range = Range {
                    start: 0,
                    len: char.len_utf16() as isize,
                };
                let other = unsafe { CTFontCreateForString(asked.0, letter.0, range) };
                all.extend([Some(asked), Owned::new(other)].into_iter().flatten());
            }
        }
        let tell: [fn(&Owned, &Shapes) -> bool; 3] = [
            |font, shapes| has(font, shapes) && as_large(font, shapes),
            as_large,
            has,
        ];
        let found = tell
            .into_iter()
            .find_map(|is| all.iter().find(|font| is(font, shapes)));
        face(found?)
    }
}

#[cfg(not(target_os = "macos"))]
mod system {
    //! Not looked for yet. A note in another typeface is printed in ours.

    use super::{Face, Shapes};
    use gpui::Font;

    pub fn named(_: &Font, _: &Shapes) -> Option<Face> {
        None
    }

    pub fn instead(_: &Shapes) -> Option<Face> {
        None
    }

    pub fn draws(_: &Font, _: &Shapes) -> bool {
        false
    }

    pub fn anywhere(_: &Shapes) -> Option<Face> {
        None
    }
}
