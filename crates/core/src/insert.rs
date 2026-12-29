//! Things that are put into a note rather than typed: a line, a table, a
//! picture, a footnote. For people who don't know how Markdown writes them.

use crate::Selection;
use crate::format::Change;
use crate::formatted::{LineKind, Page};

impl Page<'_> {
    /// A line across the page.
    pub fn insert_rule(&self, selection: Selection) -> Change {
        self.insert_block(selection, "---", None)
    }

    pub fn insert_table(&self, selection: Selection, columns: usize, rows: usize) -> Change {
        let ending = self.buffer.line_ending().as_str();
        let row = format!("|{}", "  |".repeat(columns));
        let under = format!("|{}", " --- |".repeat(columns));
        let mut table = format!("{row}{ending}{under}");
        for _ in 1..rows {
            table += ending;
            table += &row;
        }
        self.insert_block(selection, &table, Some(2))
    }

    /// `address` is as it goes in the note.
    pub fn insert_picture(&self, selection: Selection, words: &str, address: &str) -> Change {
        let words = words.replace(['[', ']', '\n', '\r'], " ");
        let target = crate::format::target(address);
        self.insert_block(selection, &format!("![{}]({target})", words.trim()), None)
    }

    /// Puts something on lines of its own, with empty ones around it. The caret
    /// goes `into` it, or on the line after.
    fn insert_block(&self, selection: Selection, block: &str, into: Option<usize>) -> Change {
        let buffer = self.buffer;
        let ending = buffer.line_ending().as_str();
        let last = buffer.line_count() - 1;
        let blank = |number: usize| buffer.line_text(number).trim().is_empty();
        let mut number = buffer.line_of(selection.head);
        // After what it can't be in the middle of.
        loop {
            let together = *self.together(number..=number).end();
            let next = (together < last).then(|| self.line(together + 1));
            let goes_on = next.is_some_and(|next| {
                matches!(next.kind, LineKind::Code | LineKind::Closing)
                    || next.quote > 0 && self.line(together).quote > 0
            });
            number = together;
            if !goes_on {
                break;
            }
            number += 1;
        }
        let line = buffer.line_range(number);
        let (range, mut text) = if blank(number) {
            let parted = number == 0 || blank(number - 1);
            let front = if parted { "" } else { ending };
            (line, front.to_owned())
        } else {
            (line.end..line.end, ending.repeat(2))
        };
        let at = range.start + text.len();
        text += block;
        let end = range.start + text.len();
        let mut after = buffer.full_line(number).end - range.end;
        if number == last || !blank(number + 1) {
            text += ending;
            after = ending.len();
        }
        let mut change = Change::plain(range, &text);
        change.selection = Selection::caret(match into {
            Some(into) => at + into,
            None => end + after,
        });
        change
    }

    /// A footnote for the place of the caret, which goes to where it is written.
    /// None in code.
    pub fn insert_footnote(&self, selection: Selection) -> Option<Change> {
        let buffer = self.buffer;
        let ending = buffer.line_ending().as_str();
        let at = self.settle(selection.range().end);
        let view = self.line(buffer.line_of(at));
        if view.kind == LineKind::Code || view.is_whole() {
            return None;
        }
        let taken = |name: &str| {
            self.marks.notes.iter().any(|note| note.name == name)
                || self.marks.references.iter().any(|it| it.name == name)
        };
        let name = (1..).map(|n: usize| n.to_string()).find(|n| !taken(n))?;
        let rest = buffer.slice(at..buffer.len());
        let mut text = format!("[^{name}]{rest}");
        let words = text.trim_end().len();
        let breaks = text[words..].matches('\n').count();
        // Footnotes stand together, and apart from everything else.
        let end = buffer.snap(at + rest.trim_end().len());
        let beside = self
            .marks
            .notes
            .last()
            .is_some_and(|note| note.range.end >= end);
        let needed = if beside { 1 } else { 2 };
        text += &ending.repeat(needed.max(breaks) - breaks);
        text += &format!("[^{name}]: ");
        Some(Change::plain(at..buffer.len(), &text))
    }
}

#[cfg(test)]
#[path = "insert_tests.rs"]
mod tests;
