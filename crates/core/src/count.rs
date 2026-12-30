//! How many words and characters a note has, as its reader would count them.
//!
//! Only what the formatted view shows is counted. A mark isn't, nor a list's
//! bullet or number, a line across the page or a picture.
//!
//! Words are what has spaces around it, as other writing programs count them:
//! "don't" and "well-known" are one each, and so is each syllable of Vietnamese.
//! Chinese and Japanese have no spaces, and there each character counts as one.
//! Thai, Lao, Khmer and Burmese have none either, but their words are longer
//! than a character, so the system's dictionary finds them.
//!
//! A character is what looks like one: an accent or the parts of an emoji
//! belong to it. Spaces count, and the breaks between lines don't.

use crate::buffer::Buffer;
use crate::formatted::Page;
use crate::markdown::{self, Role};
use crop::Rope;
use std::ops::{AddAssign, Range};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Count {
    pub words: usize,
    pub characters: usize,
}

impl Count {
    fn of(line: &str) -> Self {
        Self {
            words: words(line),
            characters: line.graphemes(true).filter(|it| !is_break(it)).count(),
        }
    }
}

fn is_break(it: &str) -> bool {
    matches!(it, "\n" | "\r" | "\r\n")
}

impl AddAssign for Count {
    fn add_assign(&mut self, more: Self) {
        self.words += more.words;
        self.characters += more.characters;
    }
}

/// Counts a whole note, and a part of it if there is one. It reads all of the
/// note, so it is work for the background.
pub fn count(text: Rope, part: Option<Range<usize>>) -> (Count, Option<Count>) {
    let marks = markdown::highlight(&text.to_string());
    let buffer = Buffer::new(text);
    let page = Page {
        buffer: &buffer,
        marks: &marks,
        fields: false,
    };
    let counted = |range: Range<usize>| {
        let mut all = Count::default();
        for number in buffer.line_of(range.start)..=buffer.line_of(range.end) {
            all += Count::of(&line(&page, number, &range));
        }
        all
    };
    let part = part.map(|part| counted(part.start.min(buffer.len())..part.end.min(buffer.len())));
    (counted(0..buffer.len()), part)
}

/// What is shown of the part of a line that is in `range`.
pub(crate) fn line(page: &Page, number: usize, range: &Range<usize>) -> String {
    let view = page.line(number);
    let mut out = String::new();
    if view.is_whole() {
        return out;
    }
    let end = view.range.end.min(range.end);
    let mut at = view.range.start.max(view.lead.end).max(range.start);
    for cut in &view.cuts {
        if cut.range.end > at && cut.range.start < end {
            out += &page.buffer.slice(at..cut.range.start.max(at));
            out += match cut.role {
                // Two cells aren't one word.
                Role::Bar => "\n",
                _ => cut.show(),
            };
            at = cut.range.end;
        }
    }
    if at < end {
        out += &page.buffer.slice(at..end);
    }
    out
}

/// How many words there are in a text.
pub fn words(text: &str) -> usize {
    let mut count = 0;
    let mut in_word = false;
    let mut chars = text.char_indices().peekable();
    while let Some((start, c)) = chars.next() {
        if c.is_whitespace() || c == '\u{2014}' {
            in_word = false;
        } else if is_a_word(c) {
            count += 1;
            in_word = false;
        } else if has_no_spaces(c) {
            let mut end = start + c.len_utf8();
            while let Some((at, c)) = chars.next_if(|(_, c)| has_no_spaces(*c) || is_unseen(*c)) {
                end = at + c.len_utf8();
            }
            count += in_dictionary(&text[start..end]);
            in_word = false;
        } else if c.is_alphanumeric() && !in_word {
            count += 1;
            in_word = true;
        }
    }
    count
}

/// Chinese characters and Japanese syllables.
fn is_a_word(c: char) -> bool {
    matches!(c,
        '\u{3005}' | '\u{3007}'
        | '\u{3041}'..='\u{3096}'
        | '\u{309D}'..='\u{309F}'
        | '\u{30A1}'..='\u{30FA}'
        | '\u{30FC}'..='\u{30FF}'
        | '\u{31F0}'..='\u{31FF}'
        | '\u{3400}'..='\u{4DBF}'
        | '\u{4E00}'..='\u{9FFF}'
        | '\u{F900}'..='\u{FAFF}'
        | '\u{FF66}'..='\u{FF9D}'
        | '\u{20000}'..='\u{3FFFD}')
}

/// Thai, Lao, Burmese and Khmer.
fn has_no_spaces(c: char) -> bool {
    matches!(c,
        '\u{0E00}'..='\u{0EFF}'
        | '\u{1000}'..='\u{109F}'
        | '\u{1780}'..='\u{17FF}'
        | '\u{A9E0}'..='\u{A9FF}'
        | '\u{AA60}'..='\u{AA7F}')
}

/// Says where a line may break, or may not, and shows nothing.
fn is_unseen(c: char) -> bool {
    matches!(c, '\u{200B}'..='\u{200D}' | '\u{2060}')
}

/// The words in a run of letters without a space.
#[cfg(target_os = "macos")]
fn in_dictionary(run: &str) -> usize {
    system::words(run).unwrap_or_else(|| run.unicode_words().count())
}

#[cfg(not(target_os = "macos"))]
fn in_dictionary(run: &str) -> usize {
    run.unicode_words().count()
}

/// The Mac's dictionaries. A crate with the same would bring its own, of several
/// megabytes.
#[cfg(target_os = "macos")]
#[expect(unsafe_code)]
mod system {
    use std::ffi::{c_long, c_ulong, c_void};
    use std::ptr::null;

    type Ref = *const c_void;

    #[repr(C)]
    struct Range {
        location: c_long,
        length: c_long,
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
        fn CFStringGetLength(it: Ref) -> c_long;
        fn CFStringTokenizerCreate(
            allocator: Ref,
            text: Ref,
            range: Range,
            options: c_ulong,
            locale: Ref,
        ) -> Ref;
        fn CFStringTokenizerAdvanceToNextToken(it: Ref) -> c_ulong;
    }
    const UTF8: u32 = 0x0800_0100;
    const BY_WORD: c_ulong = 0;

    /// None if the system has no answer.
    pub fn words(run: &str) -> Option<usize> {
        let len = c_long::try_from(run.len()).ok()?;
        // SAFETY: the bytes are UTF-8, as many as it is told, and are copied.
        // The range is all of the text. What was created isn't null when it is
        // used, and is released once, after its last use.
        unsafe {
            let text = CFStringCreateWithBytes(null(), run.as_ptr(), len, UTF8, 0);
            if text.is_null() {
                return None;
            }
            let all = Range {
                location: 0,
                length: CFStringGetLength(text),
            };
            let words = CFStringTokenizerCreate(null(), text, all, BY_WORD, null());
            CFRelease(text);
            if words.is_null() {
                return None;
            }
            let mut count = 0;
            while CFStringTokenizerAdvanceToNextToken(words) != 0 {
                count += 1;
            }
            CFRelease(words);
            Some(count)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(text: &str) -> (usize, usize) {
        let (count, _) = count(Rope::from(text), None);
        (count.words, count.characters)
    }

    #[test]
    fn words_are_what_has_spaces_around_it() {
        for (text, count) in [
            ("", 0),
            ("  \t ", 0),
            ("The rain had stopped.", 4),
            ("don't, well-known; 3.14 and/or", 4),
            ("old\u{2014}and then \u{2013} new", 4),
            ("nh\u{e0} c\u{169} tr\u{ea}n \u{111}\u{1ed3}i", 4),
            // The same with its accents apart.
            ("nha\u{300} cu\u{303}", 2),
            ("... \u{2022} \u{1f642}", 0),
            ("\u{c548}\u{b155} \u{c138}\u{ac00}", 2),
            ("\u{6211}\u{4eec}\u{5728}\u{5c71}\u{4e0a}\u{3002}", 5),
            ("\u{6628}\u{65e5}\u{306f}\u{96e8}", 4),
            ("\u{4e2d}\u{6587}abc\u{4e2d}", 4),
        ] {
            assert_eq!(words(text), count, "{text}");
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_dictionary_finds_words_without_spaces() {
        // "Thailand is beautiful", as the system has it.
        let thai = "\u{e1b}\u{e23}\u{e30}\u{e40}\u{e17}\u{e28}\u{e44}\u{e17}\u{e22}\
                    \u{e2a}\u{e27}\u{e22}\u{e07}\u{e32}\u{e21}";
        assert_eq!(words(thai), 3);
        assert_eq!(words(&format!("{thai} {thai}")), 6);
        assert_eq!(words(&format!("notanib {thai}")), 4);
    }

    #[test]
    fn a_character_is_what_looks_like_one() {
        assert_eq!(all("e\u{301}").1, 1);
        assert_eq!(all("\u{1f469}\u{200d}\u{1f4bb}!").1, 2);
        assert_eq!(all("one two\nthree\r\nfour").1, 16);
    }

    #[test]
    fn marks_are_not_counted() {
        for (text, words, characters) in [
            ("# A house by the sea", 5, 18),
            ("**Bold**, *thin* and `code`", 4, 19),
            ("[the sea](https://example.com/a/b)", 2, 7),
            ("- one\n- two\n  1. three", 3, 11),
            ("- [x] done\n- [ ] to do", 3, 9),
            ("> said\n> so", 2, 6),
            ("one\n\n---\n\ntwo", 2, 6),
            ("Title\n=====\n\nWords", 2, 10),
            ("```rust\nlet a = 1;\n```", 3, 10),
            ("| a | b |\n| - | - |\n| cc | dd |", 4, 6),
            ("a \\* b", 2, 5),
            ("![a picture](one.png)", 0, 0),
        ] {
            assert_eq!(all(text), (words, characters), "{text}");
        }
    }

    #[test]
    fn a_part_is_counted_alone() {
        let text = "one **two** three\nfour";
        let part = |range: Range<usize>| {
            let (all, part) = count(Rope::from(text), Some(range));
            assert_eq!((all.words, all.characters), (4, 17));
            let part = part.unwrap();
            (part.words, part.characters)
        };
        assert_eq!(part(4..11), (1, 3));
        assert_eq!(part(6..9), (1, 3));
        assert_eq!(part(4..6), (0, 0));
        assert_eq!(part(12..22), (2, 9));
        assert_eq!(part(0..text.len()), (4, 17));
        // The note got shorter in the meantime.
        assert_eq!(part(18..90), (1, 4));
    }
}
