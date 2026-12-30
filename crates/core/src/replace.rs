//! Putting other words in the place of those that were found, in either view.

use crate::fold::Query;
use crate::formatted::{LineKind, Page};
use crate::markdown::highlight;
use crate::{Buffer, Edit, Rope};
use std::ops::Range;

/// All of it as one change, so that one undo takes it back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Replaced {
    pub range: Range<usize>,
    pub text: String,
    /// Every place on its own, each in the text as the ones before it left it.
    /// This says where a caret goes.
    pub edits: Vec<Edit>,
    pub count: usize,
}

impl Replaced {
    pub fn map(&self, at: usize) -> usize {
        self.edits.iter().fold(at, |at, edit| edit.map(at))
    }
}

/// The replacement as it is written over these words. Someone who typed both in
/// small letters wants "Colour" to become "Color", and "COLOUR" "COLOR".
pub fn fitted(query: &Query, found: &str, with: &str) -> String {
    let big = |text: &str| text.chars().any(char::is_uppercase);
    if big(query.raw()) || big(with) {
        return with.to_owned();
    }
    let mut letters = found.chars().filter(|c| c.is_alphabetic());
    let starts_big = letters.next().is_some_and(char::is_uppercase);
    let rest: Vec<char> = letters.collect();
    if starts_big && !rest.is_empty() && !rest.iter().any(|c| c.is_lowercase()) {
        return with.to_uppercase();
    }
    let mut out = with.chars();
    match out.next() {
        Some(first) if starts_big => first.to_uppercase().chain(out).collect(),
        _ => with.to_owned(),
    }
}

/// Replaces everything that was found. In the formatted view the marks around
/// the words stay whole, as they do when someone types over them.
pub fn all(page: &Page, query: &Query, with: &str, formatted: bool) -> Option<Replaced> {
    let old = page.buffer.rope().to_string();
    let (text, edits, count) = if formatted {
        on_page(page, &old, query, with)
    } else {
        in_text(&old, query, with)
    };
    if count == 0 {
        return None;
    }
    let same = |(a, b): &((usize, char), (usize, char))| a.1 == b.1;
    let front = old
        .char_indices()
        .zip(text.char_indices())
        .take_while(same)
        .last()
        .map_or(0, |((at, c), _)| at + c.len_utf8());
    let back: usize = old[front..]
        .chars()
        .rev()
        .zip(text[front..].chars().rev())
        .take_while(|(a, b)| a == b)
        .map(|(c, _)| c.len_utf8())
        .sum();
    Some(Replaced {
        range: front..old.len() - back,
        text: text[front..text.len() - back].to_owned(),
        edits,
        count,
    })
}

fn in_text(old: &str, query: &Query, with: &str) -> (String, Vec<Edit>, usize) {
    let places = query.find(old);
    let mut text = String::with_capacity(old.len());
    let mut edits = Vec::new();
    let mut at = 0;
    for place in &places {
        let new = fitted(query, &old[place.clone()], with);
        text += &old[at..place.start];
        let start = text.len();
        text += &new;
        at = place.end;
        edits.push(Edit {
            range: start..start + place.len(),
            new_len: new.len(),
        });
    }
    text += &old[at..];
    (text, edits, places.len())
}

/// Words in a line as it is shown. A change to the marks after them can move
/// them in the file, but not on the page.
struct Shown {
    line: usize,
    range: Range<usize>,
}

fn on_page(page: &Page, old: &str, query: &Query, with: &str) -> (String, Vec<Edit>, usize) {
    let mut left = Vec::new();
    for number in 0..page.buffer.line_count() {
        let view = page.line(number);
        let hidden = view.map();
        let found = query.find(&page.shown(number)).into_iter();
        let seen = found.filter(|it| !page.hides(&view.in_file(&hidden, it)));
        left.extend(seen.map(|range| Shown {
            line: view.range.start,
            range,
        }));
    }
    let count = left.len();
    let mut text = old.to_owned();
    let mut edits = Vec::new();
    let mut buffer = Buffer::new(page.buffer.rope().clone());
    let mut marks = None;
    while !left.is_empty() {
        let now = Page {
            buffer: &buffer,
            marks: marks.as_ref().unwrap_or(page.marks),
            fields: page.fields,
        };
        // From the end, so what is before stays where it is. Words beside a mark
        // can change it, so of these there is one at a time in a paragraph.
        // What is before them there waits for the next time around.
        let mut made: Vec<Edit> = Vec::new();
        let mut later = Vec::new();
        let mut from = usize::MAX;
        let mut busy = usize::MAX;
        for shown in left.into_iter().rev() {
            let number = buffer.line_of(shown.line);
            let view = now.line(number);
            let place = view.in_file(&view.map(), &shown.range);
            if number >= busy {
                later.push(shown);
                continue;
            }
            let new = fitted(query, &buffer.slice(place.clone()), with);
            let change = now.write(place.clone(), &new, None);
            if change.range.end > from {
                busy = paragraph(&now, number);
                later.push(shown);
                continue;
            }
            let beside = view
                .hidden()
                .any(|gone| gone.range.start <= place.end && gone.range.end >= place.start);
            if beside || change.range != place {
                busy = paragraph(&now, number);
            }
            from = change.range.start;
            text.replace_range(change.range.clone(), &change.text);
            made.push(Edit {
                range: change.range,
                new_len: change.text.len(),
            });
        }
        for shown in &mut later {
            shown.line = made.iter().fold(shown.line, |at, edit| edit.map(at));
        }
        later.reverse();
        left = later;
        edits.append(&mut made);
        if !left.is_empty() {
            buffer = Buffer::new(Rope::from(text.as_str()));
            marks = Some(highlight(&text));
        }
    }
    (text, edits, count)
}

/// The first line of the paragraph that a line is in. Marks don't reach out of
/// it, nor out of a row of a table.
fn paragraph(page: &Page, line: usize) -> usize {
    if matches!(page.line(line).kind, LineKind::Row(..)) {
        return line;
    }
    let blank = |line: usize| page.buffer.line_text(line).trim().is_empty();
    (0..line)
        .rev()
        .find(|line| blank(*line))
        .map_or(0, |it| it + 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn replaced(text: &str, query: &str, with: &str, formatted: bool) -> (String, usize) {
        let buffer = Buffer::new(Rope::from(text));
        let marks = highlight(text);
        let page = Page {
            buffer: &buffer,
            marks: &marks,
            fields: false,
        };
        match all(&page, &Query::literal(query), with, formatted) {
            Some(it) => {
                let mut new = text.to_owned();
                new.replace_range(it.range, &it.text);
                (new, it.count)
            }
            None => (text.to_owned(), 0),
        }
    }

    fn both(text: &str, query: &str, with: &str) -> String {
        let one = replaced(text, query, with, false);
        assert_eq!(one, replaced(text, query, with, true));
        one.0
    }

    #[test]
    fn words_are_replaced_everywhere() {
        assert_eq!(
            both("a cat, a cat\n\ncat", "cat", "dog"),
            "a dog, a dog\n\ndog"
        );
        assert_eq!(both("a cat", "dog", "x"), "a cat");
        assert_eq!(both("aaaa", "aa", "a"), "aa");
        assert_eq!(both("a cat, a cat", " cat", ""), "a, a");
        assert_eq!(both("two  spaces  here", "  ", " "), "two spaces here");
        assert_eq!(both("it\u{2019}s", "it's", "it is"), "it is");
        assert_eq!(both("one\r\ntwo one", "one", "1"), "1\r\ntwo 1");
    }

    #[test]
    fn accents_count_and_capitals_follow() {
        assert_eq!(both("mà ma má", "ma", "me"), "mà me má");
        assert_eq!(both("đẹp Đẹp ĐẸP", "đẹp", "xấu"), "xấu Xấu XẤU");
        assert_eq!(both("Colour, colour", "colour", "color"), "Color, color");
        assert_eq!(both("Colour, colour", "colour", "Ink"), "Ink, Ink");
        assert_eq!(both("Colour, colour", "Colour", "ink"), "ink, ink");
        // An accent of its own belongs to its letter.
        assert_eq!(both("cafe\u{301} cafe", "cafe", "bar"), "cafe\u{301} bar");
    }

    #[test]
    fn marks_are_text_only_where_they_are_seen() {
        let text = "a **bold** word";
        assert_eq!(replaced(text, "bold word", "x", false).1, 0);
        assert_eq!(replaced(text, "**", "__", false).0, "a __bold__ word");
        assert_eq!(replaced(text, "**", "__", true).1, 0);
        assert_eq!(
            replaced(text, "bold", "strong", true).0,
            "a **strong** word"
        );
        assert_eq!(replaced(text, "bold", "", true).0, "a  word");
        // A part of the bold goes, and the rest of it stays bold.
        let part = "a **bold and brave** word";
        assert_eq!(
            replaced(part, "brave word", "deed", true).0,
            "a **bold and deed**"
        );
        // An address isn't on the page.
        let link = "[pens](https://pens.example)";
        assert_eq!(
            replaced(link, "pens", "ink", true).0,
            "[ink](https://pens.example)"
        );
        assert_eq!(replaced(link, "pens", "ink", false).1, 2);
    }

    #[test]
    fn a_phrase_is_not_found_over_two_paragraphs() {
        assert_eq!(both("one\n\ntwo", "one two", "x"), "one\n\ntwo");
    }

    #[test]
    fn a_caret_stays_with_its_words() {
        let buffer = Buffer::new(Rope::from("cat cat cat"));
        let marks = highlight("");
        let page = Page {
            buffer: &buffer,
            marks: &marks,
            fields: false,
        };
        let it = all(&page, &Query::literal("cat"), "horse", false).unwrap();
        assert_eq!(it.map(8), 12);
        assert_eq!(it.map(3), 5);
        assert_eq!(it.map(0), 0);
    }

    proptest! {
        /// What the formatted view shows changes as if there were no marks.
        #[test]
        fn the_page_shows_the_new_words(
            words in proptest::collection::vec("(\\*\\*)?(a|b|ab)(\\*\\*)?|\\*a b\\*|`b`", 1..8),
            lines in 1..3usize,
            with in "[xy]{1,3}",
        ) {
            let lines: Vec<String> = words
                .chunks(words.len().div_ceil(lines))
                .map(|line| line.join(" "))
                .collect();
            let text = lines.join("\n");
            let shown = |text: &str| {
                let buffer = Buffer::new(Rope::from(text));
                let marks = highlight(text);
                let page = Page { buffer: &buffer, marks: &marks, fields: false };
                let lines: Vec<String> = (0..buffer.line_count()).map(|it| page.shown(it)).collect();
                lines.join("\n")
            };
            let (new, count) = replaced(&text, "a", &with, true);
            prop_assert_eq!(count, shown(&text).matches('a').count());
            prop_assert_eq!(shown(&new), shown(&text).replace('a', &with));
        }
    }
}
