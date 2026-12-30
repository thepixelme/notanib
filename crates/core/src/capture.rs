//! A thought jotted down from anywhere, as a note of its own.

use crate::store;
use std::io;
use std::path::{Path, PathBuf};

/// How long a title is at most, in characters. A file name holds 255 bytes.
const LONGEST: usize = 60;

/// Makes a note of a thought at the top of the folder, named after its first
/// words.
pub fn as_note(root: &Path, words: &str) -> io::Result<PathBuf> {
    let text = words.trim_end().to_owned() + "\n";
    store::create_with(root, &title(words), |_| text.clone())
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
}
