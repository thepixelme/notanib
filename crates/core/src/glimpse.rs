//! A few words of a note, for a look at it without opening it.

use crate::count::line;
use crate::formatted::Page;
use crate::markdown::{self, front_matter};
use crate::{Buffer, Rope};
use std::ops::Range;

/// As much of a note as is read for its first words, in bytes.
const READ: usize = 6000;
/// The words that are enough for a few lines, in letters.
const ENOUGH: usize = 260;
/// What stands before the words of a link, at most, in letters.
const BEFORE: usize = 50;

fn cut(text: &str, at: usize) -> &str {
    let mut at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    &text[..at]
}

fn read<R>(text: &str, act: impl FnOnce(&Page) -> R) -> R {
    let marks = markdown::highlight(text);
    let buffer = Buffer::new(Rope::from(text));
    act(&Page {
        buffer: &buffer,
        marks: &marks,
        fields: false,
    })
}

/// How a note begins, without its marks and without its title, which whoever
/// shows this has already said.
pub fn beginning(text: &str, title: &str) -> String {
    let text = cut(text, READ);
    read(&text[front_matter(text)..], |page| {
        let mut out = String::new();
        let whole = 0..page.buffer.len();
        for number in 0..page.buffer.line_count() {
            let words = line(page, number, &whole);
            let words = words.trim();
            let is_title = out.is_empty() && words.to_lowercase() == title.to_lowercase();
            if words.is_empty() || is_title {
                continue;
            }
            if !out.is_empty() {
                out.push(' ');
            }
            out += words;
            if out.chars().count() >= ENOUGH {
                break;
            }
        }
        out
    })
}

/// The sentence that something in a note is in, without marks, and where that
/// is in it. It starts a little before it if the sentence is long.
pub fn around(text: &str, range: &Range<usize>) -> (String, Range<usize>) {
    // The lines around it are all that has to be read.
    let from = text[..range.start].rfind("\n\n").map_or(0, |at| at + 2);
    let to = text[range.end..].find("\n\n");
    let to = to.map_or(text.len(), |at| range.end + at);
    let range = range.start - from..range.end - from;
    read(&text[from..to], |page| {
        let shown = |part: Range<usize>| {
            let lines = page.buffer.line_of(part.start)..=page.buffer.line_of(part.end);
            let lines: Vec<String> = lines.map(|number| line(page, number, &part)).collect();
            lines.join(" ")
        };
        let before = shown(0..range.start);
        let words = shown(range.clone());
        let after = shown(range.end..page.buffer.len());
        let sentence = [". ", "! ", "? "].iter();
        let start = sentence.filter_map(|end| before.rfind(end)).max();
        let mut kept = before[start.map_or(0, |at| at + 2)..]
            .trim_start()
            .to_owned();
        let long = kept.chars().count();
        if long > BEFORE {
            let rest: String = kept.chars().skip(long - BEFORE).collect();
            let at = rest.find(' ').map_or(0, |at| at + 1);
            kept = format!("\u{2026}{}", &rest[at..]);
        }
        let at = kept.len()..kept.len() + words.len();
        let after: String = after.chars().take(ENOUGH).collect();
        (kept + &words + after.trim_end(), at)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_begins_after_its_title() {
        let text = "---\na: b\n---\n# Roses\n\nThe **old** ones.\n\n- [ ] Cut *them*\n";
        let begins = beginning(text, "roses");
        assert!(begins.starts_with("The old ones."), "{begins}");
        assert!(begins.contains("Cut them") && !begins.contains("Roses"));
        assert_eq!(beginning("", "x"), "");
        assert_eq!(beginning("# x", "x"), "");
        let long = "Xin chào các bạn. ".repeat(2000);
        assert!(beginning(&long, "").chars().count() < 6000);
    }

    #[test]
    fn a_link_is_shown_in_its_sentence() {
        let said = |text: &str| {
            let link = &crate::links::links(text)[0];
            let (says, at) = around(text, &link.range);
            (says[at].to_owned(), says)
        };
        let (words, says) = said("One. It is *in* [the plan](p.md), really. More\n\nLast");
        assert_eq!(words, "the plan");
        assert_eq!(says, "It is in the plan, really. More");
        let (words, says) = said("# Title\n\nSee [[Plan|this]]");
        assert_eq!((&*words, &*says), ("this", "See this"));
        let long = format!("{} [a](a.md)", "đường dài ".repeat(30));
        let (words, says) = said(&long);
        assert_eq!(words, "a");
        assert!(says.starts_with('\u{2026}') && says.chars().count() < 60);
    }
}
