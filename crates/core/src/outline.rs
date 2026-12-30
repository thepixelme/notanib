//! The headings of a note, for finding the way in a long one.

use crate::formatted::{Mark, Page};
use crate::markdown::Style;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heading {
    /// 1 to 6, as it is written.
    pub level: u8,
    /// How many headings it is under. A note that goes from a title to a third
    /// level has no gap here.
    pub depth: usize,
    /// Its words, without marks.
    pub text: String,
    /// Where its line starts.
    pub at: usize,
}

/// Every heading that has words, in order. Those inside quotes and lists belong
/// to these, and not to the note.
pub fn headings(page: &Page) -> Vec<Heading> {
    let mut found: Vec<Heading> = Vec::new();
    let mut last = None;
    let spans = page.marks.spans().iter();
    for span in spans.filter(|span| span.style.has(Style::HEADING)) {
        let lines = page.buffer.line_of(span.range.start)..=page.buffer.line_of(span.range.end);
        for number in lines {
            if last.is_some_and(|last| number <= last) {
                continue;
            }
            let view = page.line(number);
            let own = page.marks.in_range(view.range.clone());
            if !own.iter().any(|span| span.style.has(Style::HEADING)) || view.is_thing() {
                continue;
            }
            let start = view.range.start;
            let goes_on =
                page.marks.unders.iter().any(|it| {
                    page.buffer.line_of(it.heading.start) < number && start < it.heading.end
                });
            let text = page.shown(number);
            let text = text.trim();
            if text.is_empty() || view.quote > 0 {
                continue;
            }
            last = Some(number);
            // Two lines of words over a line of `===` are one heading.
            if goes_on && let Some(heading) = found.last_mut() {
                heading.text.push(' ');
                heading.text += text;
            } else if let Mark::Heading(level) = view.mark
                && view.depth == 0
            {
                found.push(Heading {
                    level,
                    depth: 0,
                    text: text.to_owned(),
                    at: start,
                });
            }
        }
    }
    let mut over: Vec<u8> = Vec::new();
    for heading in &mut found {
        while over.pop_if(|level| *level >= heading.level).is_some() {}
        heading.depth = over.len();
        over.push(heading.level);
    }
    found
}

/// The heading that a place in the note is under.
pub fn heading_at(headings: &[Heading], at: usize) -> Option<usize> {
    headings
        .partition_point(|heading| heading.at <= at)
        .checked_sub(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown::highlight;
    use crate::{Buffer, Rope};

    fn outline(text: &str) -> Vec<Heading> {
        let buffer = Buffer::new(Rope::from(text));
        let marks = highlight(text);
        headings(&Page {
            buffer: &buffer,
            marks: &marks,
            fields: false,
        })
    }

    fn drawn(text: &str) -> Vec<String> {
        let found = outline(text).into_iter();
        found
            .map(|it| format!("{}{} {}", "  ".repeat(it.depth), it.level, it.text))
            .collect()
    }

    #[test]
    fn says_what_a_note_is_made_of() {
        let text =
            "# Con đường **ven biển**\n\nwords\n\n## One [link](a.md)\n### Deep\n## `Two` ##\n";
        assert_eq!(
            drawn(text),
            [
                "1 Con đường ven biển",
                "  2 One link",
                "    3 Deep",
                "  2 Two"
            ]
        );
    }

    #[test]
    fn levels_can_be_left_out() {
        let text = "### a\n# b\n#### c\n###### d\n## e\n";
        assert_eq!(drawn(text), ["3 a", "1 b", "  4 c", "    6 d", "  2 e"]);
    }

    #[test]
    fn only_headings_of_the_note_itself() {
        let text = "Title\n===\n\n```\n# code\n```\n\n> # quoted\n\n- # in a list\n\n#\n\n#tag\n\nand\n---\n";
        assert_eq!(drawn(text), ["1 Title", "  2 and"]);
        assert_eq!(drawn("two\nlines\n===\n\nwords"), ["1 two lines"]);
        assert_eq!(drawn("---\ntitle: a\n---\n# b"), ["1 b"]);
        assert_eq!(drawn(""), [""; 0]);
    }

    #[test]
    fn knows_where_the_writer_is() {
        let text = "before\n\n# a\n\nwords\n\n## b\n";
        let all = outline(text);
        assert_eq!(&text[all[1].at..], "## b\n");
        assert_eq!(heading_at(&all, 0), None);
        assert_eq!(heading_at(&all, all[0].at), Some(0));
        assert_eq!(heading_at(&all, all[1].at - 1), Some(0));
        assert_eq!(heading_at(&all, text.len()), Some(1));
    }
}
