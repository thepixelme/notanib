//! Capital and small letters. Only what can be read on the page is changed:
//! the address of a link and the marks around words stay as they are.

use crate::Selection;
use crate::format::{Change, is_address};
use crate::formatted::Page;
use crate::markdown::Role;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Case {
    Upper,
    Lower,
    /// Every word starts with a capital, and the rest of it is small.
    Capitalized,
}

/// Accents that are written after their letter belong to its word, and so does
/// what is between the two parts of "don't".
fn is_in_word(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '\'' | '\u{2019}' | '\u{300}'..='\u{36f}')
}

impl Case {
    /// `inside` is whether the last letter before `text` was in the same word.
    fn put(self, text: &str, inside: &mut bool, out: &mut String) {
        match self {
            Self::Upper => out.push_str(&text.to_uppercase()),
            Self::Lower => out.push_str(&text.to_lowercase()),
            Self::Capitalized => {
                for c in text.chars() {
                    if *inside {
                        out.extend(c.to_lowercase());
                    } else {
                        out.extend(c.to_uppercase());
                    }
                    // A word starts with a letter, not with a quotation mark.
                    *inside = if *inside {
                        is_in_word(c)
                    } else {
                        c.is_alphanumeric()
                    };
                }
            }
        }
    }

    /// The same, but an address that can be read in the text goes on working.
    fn words(self, text: &str, inside: &mut bool, out: &mut String) {
        for part in text.split_inclusive(char::is_whitespace) {
            let start = part.find("http").or_else(|| part.find("mailto:"));
            match start.filter(|at| is_address(&part[*at..])) {
                Some(at) => {
                    self.put(&part[..at], inside, out);
                    out.push_str(&part[at..]);
                    *inside = !part.ends_with(char::is_whitespace);
                }
                None => self.put(part, inside, out),
            }
        }
    }
}

impl Page<'_> {
    /// The selected words in another case, still selected. None if that changes
    /// nothing.
    pub fn change_case(&self, selection: Selection, case: Case) -> Option<Change> {
        let range = selection.range();
        if range.is_empty() {
            return None;
        }
        let buffer = self.buffer;
        let mut text = String::with_capacity(range.len());
        let mut at = range.start;
        for number in buffer.line_of(range.start)..=buffer.line_of(range.end) {
            let view = self.line(number);
            if view.is_whole() {
                continue;
            }
            let end = view.range.end.min(range.end);
            let mut inside = false;
            let gone = view.cuts.iter().map(|cut| (cut.range.clone(), cut.role));
            let last = (end..end, Role::Alone);
            // What comes before the words is copied with what is between lines.
            let mut from = view.lead.end.max(range.start);
            for (cut, role) in gone.chain([last]) {
                let to = cut.start.min(end);
                if to > from {
                    text += &buffer.slice(at..from);
                    case.words(&buffer.slice(from..to), &mut inside, &mut text);
                    at = to;
                }
                if matches!(role, Role::Bar | Role::Sign) {
                    inside = false;
                }
                from = from.max(cut.end);
            }
        }
        text += &buffer.slice(at..range.end);
        if text == *buffer.slice(range.clone()) {
            return None;
        }
        let mut change = Change::plain(range.clone(), &text);
        let end = range.start + text.len();
        change.selection = if selection.is_reversed() {
            Selection {
                anchor: end,
                head: range.start,
            }
        } else {
            Selection {
                anchor: range.start,
                head: end,
            }
        };
        Some(change)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::tests::Desk;

    fn done(from: &str, case: Case) -> String {
        let mut desk = Desk::new(from);
        let change = desk.page().change_case(desk.selection, case);
        if let Some(change) = change {
            desk.make(change);
        }
        desk.shown()
    }

    #[test]
    fn words_change_and_stay_selected() {
        let from = "a ‹Rain on THE hill› b";
        assert_eq!(done(from, Case::Upper), "a ‹RAIN ON THE HILL› b");
        assert_eq!(done(from, Case::Lower), "a ‹rain on the hill› b");
        assert_eq!(done(from, Case::Capitalized), "a ‹Rain On The Hill› b");
        assert_eq!(
            done("‹don't “stop”, 'now' 3rd›", Case::Capitalized),
            "‹Don't “Stop”, 'Now' 3rd›"
        );
        assert_eq!(
            done("‹buổi chiều ĐÓ›", Case::Capitalized),
            "‹Buổi Chiều Đó›"
        );
        assert_eq!(
            done("‹e\u{301}te\u{301}›", Case::Capitalized),
            "‹E\u{301}te\u{301}›"
        );
        assert_eq!(done("‹straße›", Case::Upper), "‹STRASSE›");
        assert_eq!(done("‹12›", Case::Upper), "‹12›");
    }

    #[test]
    fn what_is_not_words_stays() {
        assert_eq!(
            done(
                "‹# one\n\n- [x] two [three](https://a.b/c) <u>four</u>›",
                Case::Upper
            ),
            "‹# ONE\n\n- [x] TWO [THREE](https://a.b/c) <u>FOUR</u>›"
        );
        // A word with two styles is one word.
        assert_eq!(
            done("‹he**llo** wo*rld*›", Case::Capitalized),
            "‹He**llo** Wo*rld*›"
        );
        assert_eq!(done("‹a &copy; b›", Case::Upper), "‹A &copy; B›");
        assert_eq!(
            done("‹see https://a.b/c now›", Case::Upper),
            "‹SEE https://a.b/c NOW›"
        );
        assert_eq!(done("‹![a](b.png)›", Case::Upper), "‹![a](b.png)›");
        assert_eq!(
            done(
                "‹¦ a b ¦ c ¦\n¦---¦---¦\n¦ d ¦ e ¦›"
                    .replace('¦', "|")
                    .as_str(),
                Case::Upper
            ),
            "‹| A B | C |\n|---|---|\n| D | E |›"
        );
    }
}
