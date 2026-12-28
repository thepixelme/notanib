//! Caret movement by grapheme, word and line. Movement by wrapped row needs a
//! layout, so it lives in the app.

use crate::buffer::Buffer;
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

impl Buffer {
    /// The start of the character before `offset`, as a reader counts them.
    pub fn previous_grapheme(&self, offset: usize) -> usize {
        let line = self.line_of(offset);
        let start = self.line_start(line);
        if offset <= start {
            return if line == 0 {
                0
            } else {
                self.line_range(line - 1).end
            };
        }
        let before = self.rope().byte_slice(start..offset);
        let len = before.graphemes().next_back().map_or(0, |g| g.len());
        offset - len
    }

    pub fn next_grapheme(&self, offset: usize) -> usize {
        let line = self.line_of(offset);
        let end = self.line_range(line).end;
        if offset >= end {
            return if line + 1 < self.line_count() {
                self.line_start(line + 1)
            } else {
                self.len()
            };
        }
        let after = self.rope().byte_slice(offset..end);
        let len = after.graphemes().next().map_or(0, |g| g.len());
        offset + len
    }

    pub fn previous_word_start(&self, offset: usize) -> usize {
        let mut line = self.line_of(offset);
        loop {
            let start = self.line_start(line);
            let text = self.line_text(line);
            let found = text
                .unicode_word_indices()
                .map(|(ix, _)| start + ix)
                .take_while(|ix| *ix < offset)
                .last();
            match found {
                Some(found) => return found,
                None if line == 0 => return 0,
                None => line -= 1,
            }
        }
    }

    pub fn next_word_end(&self, offset: usize) -> usize {
        for line in self.line_of(offset)..self.line_count() {
            let start = self.line_start(line);
            let found = self
                .line_text(line)
                .unicode_word_indices()
                .map(|(ix, word)| start + ix + word.len())
                .find(|end| *end > offset);
            if let Some(found) = found {
                return found;
            }
        }
        self.len()
    }

    /// Where Ctrl+Right goes on Windows.
    pub fn next_word_start(&self, offset: usize) -> usize {
        for line in self.line_of(offset)..self.line_count() {
            let start = self.line_start(line);
            let found = self
                .line_text(line)
                .unicode_word_indices()
                .map(|(ix, _)| start + ix)
                .find(|ix| *ix > offset);
            if let Some(found) = found {
                return found;
            }
        }
        self.len()
    }

    /// The start of the paragraph, or of the one before if already there. A
    /// paragraph is a line of the file.
    pub fn previous_paragraph(&self, offset: usize) -> usize {
        let line = self.line_of(offset);
        if offset > self.line_start(line) {
            self.line_start(line)
        } else {
            self.line_start(line.saturating_sub(1))
        }
    }

    /// The end of the paragraph, or of the one after if already there.
    pub fn next_paragraph(&self, offset: usize) -> usize {
        let line = self.line_of(offset);
        let end = self.line_range(line).end;
        if offset < end || line + 1 == self.line_count() {
            end
        } else {
            self.line_range(line + 1).end
        }
    }

    /// What a double-click selects: the word, space or mark under `offset`.
    pub fn word_at(&self, offset: usize) -> Range<usize> {
        let line = self.line_range(self.line_of(offset));
        let text = self.slice(line.clone());
        let mut last = line.start..line.start;
        for (ix, piece) in text.split_word_bound_indices() {
            last = line.start + ix..line.start + ix + piece.len();
            if offset < last.end {
                break;
            }
        }
        last
    }

    /// The whole line with its break, for a triple-click.
    pub fn full_line(&self, line: usize) -> Range<usize> {
        let end = if line + 1 < self.line_count() {
            self.line_start(line + 1)
        } else {
            self.len()
        };
        self.line_start(line)..end
    }
}

#[cfg(test)]
mod tests {
    use crate::{Buffer, Rope};

    fn buffer(text: &str) -> Buffer {
        Buffer::new(Rope::from(text))
    }

    fn stops(b: &Buffer) -> Vec<usize> {
        let mut stops = vec![0];
        while *stops.last().unwrap() < b.len() {
            stops.push(b.next_grapheme(*stops.last().unwrap()));
        }
        stops
    }

    #[test]
    fn steps_over_whole_graphemes() {
        // Decomposed Vietnamese, a joined emoji, a flag, and a CRLF break.
        let text = "e\u{302}\u{301}👩‍🚀🇻🇳\r\nx";
        let b = buffer(text);
        let forward = stops(&b);
        assert_eq!(forward.len(), 6);
        let mut backward = vec![b.len()];
        while *backward.last().unwrap() > 0 {
            backward.push(b.previous_grapheme(*backward.last().unwrap()));
        }
        backward.reverse();
        assert_eq!(forward, backward);
    }

    #[test]
    fn moves_by_word_across_lines() {
        let b = buffer("Viết, **bút** máy\n\nđẹp");
        let word = |s: &str| b.rope().to_string().find(s).unwrap();
        assert_eq!(b.next_word_end(0), "Viết".len());
        assert_eq!(b.next_word_end("Viết".len()), word("bút") + "bút".len());
        assert_eq!(b.next_word_start(0), word("bút"));
        assert_eq!(b.next_word_end(word("máy") + "máy".len()), b.len());
        assert_eq!(b.previous_word_start(b.len()), word("đẹp"));
        assert_eq!(b.previous_word_start(word("đẹp")), word("máy"));
        assert_eq!(b.previous_word_start(0), 0);
    }

    #[test]
    fn finds_the_word_under_a_double_click() {
        let b = buffer("một hai\n");
        assert_eq!(b.word_at(1), 0.."một".len());
        assert_eq!(b.word_at("một hai".len()), "một ".len().."một hai".len());
        assert_eq!(b.word_at(b.len()), b.len()..b.len());
        assert_eq!(b.full_line(0), 0..b.len());
    }
}
