//! A thought jotted down from anywhere: a note of its own, or a few more words
//! at the end of today's note.

use crate::note::NoteFile;
use crate::store;
use crate::templates::{self, Now};
use crop::Rope;
use std::io;
use std::path::{Path, PathBuf};

/// How long a title is at most, in characters. A file name holds 255 bytes.
const LONGEST: usize = 60;
/// How often another program may change today's note while words are added.
const TRIES: usize = 5;

/// Makes a note of a thought at the top of the folder, named after its first
/// words.
pub fn as_note(root: &Path, words: &str) -> io::Result<PathBuf> {
    let text = words.trim_end().to_owned() + "\n";
    store::create_with(root, &title(words), |_| text.clone())
}

/// Adds a thought to the note for a day, given as "2026-12-29", and makes that
/// from the `chosen` template if there is none. The error is in words for the
/// writer.
pub fn to_day(
    root: &Path,
    day: &str,
    chosen: &str,
    now: &Now,
    words: &str,
) -> Result<PathBuf, String> {
    let (path, _) =
        templates::open_day(root, day, chosen, now).map_err(|error| error.to_string())?;
    let mut trouble = String::new();
    for _ in 0..TRIES {
        let mut file = NoteFile::open(&path).map_err(|error| error.to_string())?;
        let mut text = file.text().clone();
        text.insert(text.byte_len(), addition(&text, words, now));
        match file.save(&text, 1) {
            Ok(()) => return Ok(path),
            // Changed between the reading and the writing. It is read again.
            Err(error @ store::SaveError::Changed) => trouble = error.to_string(),
            Err(error) => return Err(error.to_string()),
        }
    }
    Err(trouble)
}

/// What to put at the end of a text to add a thought to it: a paragraph of its
/// own that starts with the time.
pub fn addition(text: &Rope, words: &str, now: &Now) -> String {
    let words = words.trim_end().trim_start_matches(['\r', '\n']);
    let len = text.byte_len();
    let mut tail = String::new();
    let mut from = len.saturating_sub(8);
    while !text.is_char_boundary(from) {
        from -= 1;
    }
    tail.extend(text.byte_slice(from..).chunks());
    let breaks = tail.chars().rev().take_while(|c| matches!(c, '\r' | '\n'));
    let gap = match breaks.filter(|c| *c == '\n').count() {
        _ if len == 0 => "",
        0 => "\n\n",
        1 => "\n",
        _ => "",
    };
    // A list or a heading only is one at the start of its line.
    let part = if starts_a_block(words) { "\n\n" } else { " " };
    let added = format!("{gap}*{}*{part}{words}\n", now.time);
    let first = text.raw_lines().next().map(|line| line.to_string());
    if first.is_some_and(|line| line.ends_with("\r\n")) {
        added.replace("\r\n", "\n").replace('\n', "\r\n")
    } else {
        added
    }
}

fn starts_a_block(words: &str) -> bool {
    let line = words.lines().next().unwrap_or_default();
    line.starts_with([' ', '\t']) || without_lead(line).len() < line.len() || line.starts_with('|')
}

/// A line without what makes it a heading, a quote, an item or a task.
fn without_lead(line: &str) -> &str {
    let mut rest = line.trim();
    loop {
        let digits = rest.trim_start_matches(|c: char| c.is_ascii_digit());
        let next = ["# ", "- ", "* ", "+ ", "> ", "[ ] ", "[x] "]
            .iter()
            .find_map(|lead| rest.strip_prefix(lead))
            .or_else(|| {
                let after = rest.strip_prefix('#')?;
                after.trim_start_matches('#').strip_prefix(' ')
            })
            .or_else(|| {
                let after = digits.strip_prefix(['.', ')'])?.strip_prefix(' ')?;
                (digits.len() < rest.len()).then_some(after)
            });
        match next {
            Some(next) => rest = next.trim_start(),
            None => return rest,
        }
    }
}

/// A name for the file of a thought, out of its first line with words.
fn title(words: &str) -> String {
    let line = words
        .lines()
        .map(without_lead)
        .find(|line| line.chars().any(char::is_alphanumeric))
        .unwrap_or_default();
    let mut name = String::new();
    for word in line.split_whitespace() {
        let word: String = word
            .chars()
            .map(|c| if "/\\:|?\"<>".contains(c) { '-' } else { c })
            .filter(|c| !c.is_control() && !matches!(c, '*' | '`'))
            .collect();
        let longer = name.chars().count() + 1 + word.chars().count();
        if !name.is_empty() && longer > LONGEST {
            break;
        }
        if !name.is_empty() && !word.is_empty() {
            name.push(' ');
        }
        name.push_str(&word);
    }
    // One long word, or a language that puts no spaces between them.
    let name: String = name.chars().take(LONGEST).collect();
    let name = name.trim_start_matches('.');
    let name = name.trim_end_matches(['.', ',', ';', '-', ' ']).trim();
    if name.is_empty() {
        "Untitled".to_owned()
    } else {
        name.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn now() -> Now {
        Now {
            date: "29 December 2026".to_owned(),
            time: "4:40 PM".to_owned(),
        }
    }

    #[test]
    fn a_thought_is_named_after_its_first_words() {
        assert_eq!(title("Call the framer"), "Call the framer");
        assert_eq!(title("\n## **Mực** tím\nmore"), "Mực tím");
        assert_eq!(title("- [ ] buy ink"), "buy ink");
        assert_eq!(title("1) a/b: c."), "a-b- c");
        assert_eq!(title(".hidden"), "hidden");
        assert_eq!(title("---\n\n```"), "Untitled");
        assert_eq!(title("2026 plans"), "2026 plans");
        let long = "word ".repeat(40);
        assert_eq!(title(&long).chars().count(), 59);
        assert_eq!(title(&"字".repeat(200)).chars().count(), LONGEST);
    }

    #[test]
    fn a_note_of_its_own_never_replaces_another() {
        let dir = tempfile::tempdir().unwrap();
        let first = as_note(dir.path(), "Buy ink\n\nBlue-black.\n\n").unwrap();
        let second = as_note(dir.path(), "Buy ink").unwrap();
        assert_eq!(store::title(&first), "Buy ink");
        assert_eq!(store::title(&second), "Buy ink 2");
        assert_eq!(
            fs::read_to_string(first).unwrap(),
            "Buy ink\n\nBlue-black.\n"
        );
    }

    #[test]
    fn words_go_to_the_end_of_the_day() {
        let dir = tempfile::tempdir().unwrap();
        let path = to_day(dir.path(), "2026-12-29", templates::DAY, &now(), "one").unwrap();
        let made = fs::read_to_string(&path).unwrap();
        assert!(made.starts_with("# 29 December 2026"), "{made}");
        assert!(made.ends_with("\n\n*4:40 PM* one\n"), "{made}");
        assert_eq!(
            to_day(dir.path(), "2026-12-29", templates::DAY, &now(), "two\n").unwrap(),
            path
        );
        let with_both = fs::read_to_string(&path).unwrap();
        assert_eq!(with_both, made + "\n*4:40 PM* two\n");
    }

    #[test]
    fn an_addition_is_a_paragraph_of_its_own() {
        let add = |text: &str, words: &str| addition(&Rope::from(text), words, &now());
        assert_eq!(add("", "x"), "*4:40 PM* x\n");
        assert_eq!(add("é", "x"), "\n\n*4:40 PM* x\n");
        assert_eq!(add("a\n", "x"), "\n*4:40 PM* x\n");
        assert_eq!(add("a\n\n", "x"), "*4:40 PM* x\n");
        assert_eq!(add("a\r\nb\r\n", "x\ny"), "\r\n*4:40 PM* x\r\ny\r\n");
        assert_eq!(add("a\n\n", "- x\n- y"), "*4:40 PM*\n\n- x\n- y\n");
    }
}
