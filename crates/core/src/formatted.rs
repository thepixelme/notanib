//! The note without its Markdown marks: what to leave out of each line, and
//! where the caret may stand in what is left.
//!
//! Nothing here changes the text. A mark is left out only if the parser says it
//! is one. Tables, images, HTML and anything half typed stay as written.
//!
//! Beside a mark that isn't shown, one place on the page is two in the file.
//! The caret takes the one before, so that writing goes on as the letter to the
//! left of it is written. At the start of a line it stands after the marks.

use crate::buffer::Buffer;
use crate::fold::Query;
use crate::markdown::{self, Cut, Highlights, Role, Style};
use crop::Rope;
use std::ops::Range;

/// What stands before the words of a line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mark {
    #[default]
    None,
    Heading(u8),
    Bullet,
    Number(u64),
    /// And whether it is done.
    Task(bool),
}

impl Mark {
    pub fn is_list(self) -> bool {
        matches!(self, Self::Bullet | Self::Number(_) | Self::Task(_))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum LineKind {
    #[default]
    Words,
    /// Shown letter for letter.
    Code,
    /// A line across the page.
    Rule,
    /// The line that opens a block of code, and the language it names.
    Opening(Range<usize>),
    Closing,
}

/// A line of the note as the formatted view shows it. Every range counts from
/// the start of the note.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LineView {
    pub range: Range<usize>,
    pub kind: LineKind,
    /// The marks and spaces before the words, which aren't shown.
    pub lead: Range<usize>,
    /// Where the quotes end and the line itself starts, spaces and all.
    pub body: usize,
    /// Where its mark starts, after any spaces.
    pub mark_at: usize,
    pub mark: Mark,
    /// How many lists it is in.
    pub depth: usize,
    /// How many quotes it is in.
    pub quote: usize,
    /// Marks among the words. In order, and never overlapping.
    pub cuts: Vec<Cut>,
}

impl LineView {
    /// It has no words, so there is nothing in it to stand among.
    pub fn is_whole(&self) -> bool {
        !matches!(self.kind, LineKind::Words | LineKind::Code)
    }

    /// What isn't shown, in order.
    pub fn hidden(&self) -> impl Iterator<Item = Range<usize>> + '_ {
        let whole = self.is_whole().then(|| self.range.clone());
        let lead = (!self.is_whole() && !self.lead.is_empty()).then(|| self.lead.clone());
        let cuts = self.cuts.iter().map(|cut| cut.range.clone());
        whole.into_iter().chain(lead).chain(cuts)
    }

    pub fn map(&self) -> Hidden {
        let start = self.range.start;
        Hidden {
            lead: if self.is_whole() {
                0
            } else {
                self.lead.end - start
            },
            ranges: self
                .hidden()
                .map(|hidden| hidden.start - start..hidden.end - start)
                .collect(),
        }
    }
}

/// The way between places in a line of the file and places in what is shown of
/// it. Both count from the start of the line.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hidden {
    /// What comes before the words.
    lead: usize,
    /// All of it, in order.
    ranges: Vec<Range<usize>>,
}

impl Hidden {
    pub fn ranges(&self) -> &[Range<usize>] {
        &self.ranges
    }

    /// Where a place in the file is on the page.
    pub fn on_page(&self, at: usize) -> usize {
        let before = self.ranges.iter().take_while(|hidden| hidden.start < at);
        at - before
            .map(|hidden| hidden.end.min(at) - hidden.start)
            .sum::<usize>()
    }

    /// Where a place on the page is in the file. Beside a mark, before it.
    pub fn in_file(&self, at: usize) -> usize {
        self.find(at, |hidden, at| {
            hidden.start < at || hidden.end <= self.lead
        })
    }

    /// Where the letter after a place on the page is in the file.
    pub fn letter(&self, at: usize) -> usize {
        self.find(at, |hidden, at| hidden.start <= at)
    }

    fn find(&self, at: usize, passes: impl Fn(&Range<usize>, usize) -> bool) -> usize {
        let mut at = at;
        for hidden in &self.ranges {
            if !passes(hidden, at) {
                break;
            }
            at += hidden.len();
        }
        at
    }

    /// The part of a line that is shown.
    pub fn show(&self, text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        let mut at = 0;
        for hidden in &self.ranges {
            out += &text[at..hidden.start.max(at)];
            at = hidden.end;
        }
        out + &text[at..]
    }
}

/// A note and its structure, for asking what the formatted view shows.
#[derive(Clone, Copy)]
pub struct Page<'a> {
    pub buffer: &'a Buffer,
    pub marks: &'a Highlights,
}

impl Page<'_> {
    pub fn line(&self, number: usize) -> LineView {
        let range = self.buffer.line_range(number);
        let text = self.buffer.slice(range.clone());
        self.line_of_text(range, &text)
    }

    fn line_at(&self, at: usize) -> LineView {
        self.line(self.buffer.line_of(at))
    }

    /// The same, for someone who has the line's text already.
    pub fn line_of_text(&self, range: Range<usize>, text: &str) -> LineView {
        let start = range.start;
        let spans = self.marks.in_range(start..range.end + 1);
        let block = spans.iter().any(|span| span.style.has(Style::BLOCK));
        let mut view = LineView {
            lead: start..start,
            range: range.clone(),
            body: start,
            mark_at: start,
            ..LineView::default()
        };
        // Quote marks, unless they are only text.
        let is_mark = |at: usize, style: Style| {
            spans.iter().any(|span| {
                span.range.contains(&(start + at)) && span.style.has(style.with(Style::SYNTAX))
            })
        };
        let blank = |at: usize| {
            let rest = &text[at..];
            rest.len() - rest.trim_start_matches([' ', '\t']).len()
        };
        let mut at = 0;
        loop {
            let next = at + blank(at);
            if next - at > 3 || !text[next..].starts_with('>') || !is_mark(next, Style::QUOTE) {
                break;
            }
            view.quote += 1;
            at = next + 1;
            at += usize::from(text[at..].starts_with(' '));
        }
        let quotes = at;
        if view.quote == 0 && spans.iter().any(|span| span.style.has(Style::QUOTE)) {
            view.quote = 1;
        }
        view.lead.end = start + quotes;
        view.body = start + quotes;
        view.mark_at = start + quotes + blank(quotes);

        let rules = &self.marks.rules;
        let rule = rules.partition_point(|rule| rule.start < start);
        if let Some(rule) = rules.get(rule)
            && rule.end <= range.end
            && start + quotes + blank(quotes) == rule.start
        {
            view.kind = LineKind::Rule;
            view.lead = start..start;
            return view;
        }
        if block {
            view.kind = self.code_line(&range, text);
            view.depth = 0;
            if view.is_whole() {
                view.lead = start..start;
            }
            return view;
        }

        at = quotes + blank(quotes);
        let hashes = text[at..].bytes().take_while(|b| *b == b'#').count();
        if (1..=6).contains(&hashes)
            && at - quotes < 4
            && is_mark(at, Style::HEADING)
            && (blank(at + hashes) > 0 || at + hashes == text.len())
        {
            view.mark = Mark::Heading(hashes as u8);
            at += hashes;
            at += blank(at);
            view.lead.end = start + at;
        } else if let Some((len, mark)) = self.list_mark(start + at, &text[at..]) {
            view.mark = mark;
            view.depth = self
                .marks
                .item_at(start + at)
                .map_or(1, |item| self.marks.items[item].depth);
            view.lead.end = start + at + len;
        } else if at < text.len() || at > quotes {
            view.depth = self
                .marks
                .item_at(start)
                .map_or(0, |item| self.marks.items[item].depth);
            if view.depth > 0 {
                // Its place in the item is shown by where it stands.
                view.lead.end = start + at;
            }
        }
        // Only if nothing else has been made of it: a heading or an item can
        // end with a mark that isn't a pair's.
        let first = view.lead.end;
        view.cuts = self
            .marks
            .cuts_in(range.clone())
            .iter()
            .filter(|cut| cut.range.start >= first && cut.range.end <= range.end)
            // Marks moved along with an edit can end inside a letter until the
            // note is read again.
            .filter(|cut| {
                text.is_char_boundary(cut.range.start - start)
                    && text.is_char_boundary(cut.range.end - start)
            })
            .cloned()
            .collect();
        if let Mark::Heading(_) = view.mark
            && let Some(span) = spans.last()
            && span.style.has(Style::SYNTAX.with(Style::HEADING))
            && span.range.start > first
            && let Some(cut) = closing_hashes(text, range.start)
            && span.range.start <= cut.start
        {
            view.cuts.push(Cut {
                range: cut,
                role: Role::Escape,
            });
        }
        view
    }

    /// The length of a list's mark with what follows it, and what it is.
    fn list_mark(&self, at: usize, text: &str) -> Option<(usize, Mark)> {
        let (digits, len) = marker(text)?;
        let blank = |text: &str| text.len() - text.trim_start_matches([' ', '\t']).len();
        let gap = blank(&text[len..]);
        // More space than that, and what follows is code.
        let gap = if gap > 4 { 1 } else { gap };
        let mut end = len + gap;
        let rest = text[end..].trim_end_matches([' ', '\t']);
        let items = &self.marks.items;
        let item = items.partition_point(|item| item.range.start < at);
        let item = items.get(item).filter(|item| item.range.start == at);
        // An empty item under a line of words isn't one to Markdown yet. It
        // will be with the next letter.
        let empty = gap > 0 && (rest.is_empty() || rest == "[ ]" && text.ends_with(' '));
        // Until the space after it, a mark is only a letter being typed.
        if item.is_none() && !empty || gap == 0 {
            return None;
        }
        let number = digits.map(|written| match item {
            Some(item) => item.number.unwrap_or(written),
            None => written,
        });
        let mut mark = number.map_or(Mark::Bullet, Mark::Number);
        let task = item.and_then(|item| item.task);
        if task.is_some() || rest == "[ ]" && empty {
            mark = Mark::Task(task.unwrap_or(false));
            end += 3;
            end += blank(&text[end..]).min(1);
        }
        Some((end, mark))
    }

    fn code_line(&self, range: &Range<usize>, text: &str) -> LineKind {
        let fences = &self.marks.fences;
        let after = fences.partition_point(|fence| fence.open.start < range.start);
        let opens = |fence: &&crate::markdown::Fence| fence.open.end <= range.end;
        if let Some(fence) = fences.get(after).filter(opens) {
            // One with nothing in it has no line to write on, so it stays.
            if !self.has_room(fence) {
                return LineKind::Code;
            }
            let from = fence.open.start - range.start;
            let name = text
                .get(from..)
                .unwrap_or_default()
                .trim_start_matches(['`', '~'])
                .trim();
            let end = range.start + text.trim_end().len();
            return LineKind::Opening(end - name.len()..end);
        }
        let closes = after
            .checked_sub(1)
            .and_then(|ix| fences.get(ix))
            .filter(|fence| {
                fence
                    .close
                    .as_ref()
                    .is_some_and(|close| close.start == range.start)
            })
            .is_some_and(|fence| self.has_room(fence));
        if closes {
            LineKind::Closing
        } else {
            LineKind::Code
        }
    }

    /// Whether there is a line between a block's fences.
    fn has_room(&self, fence: &crate::markdown::Fence) -> bool {
        let opens = self.buffer.line_of(fence.open.start);
        match &fence.close {
            Some(close) => self.buffer.line_of(close.start) > opens + 1,
            None => false,
        }
    }

    // Where the caret can be.

    /// The place the formatted view has for an offset.
    pub fn settle(&self, at: usize) -> usize {
        let number = self.buffer.line_of(at);
        let view = self.line(number);
        match view.kind {
            LineKind::Rule => view.range.end,
            LineKind::Opening(_) => self.first(number + 1),
            LineKind::Closing if number + 1 == self.buffer.line_count() => view.range.end,
            LineKind::Closing => self.buffer.line_range(number - 1).end,
            LineKind::Words | LineKind::Code => settle_in(&view, at),
        }
    }

    /// The first place in a line that has words, or the one after it.
    fn first(&self, number: usize) -> usize {
        let view = self.line(number);
        if view.is_whole() {
            view.range.end
        } else {
            view.lead.end
        }
    }

    pub fn next(&self, at: usize) -> usize {
        let mut number = self.buffer.line_of(at);
        let view = self.line(number);
        let mut from = at.max(view.lead.end);
        for cut in &view.cuts {
            if (cut.range.start..cut.range.end).contains(&from) {
                from = cut.range.end;
            }
        }
        if !view.is_whole() && from < view.range.end {
            return settle_in(&view, self.buffer.next_grapheme(from));
        }
        while number + 1 < self.buffer.line_count() {
            number += 1;
            let last = number + 1 == self.buffer.line_count();
            match self.line(number).kind {
                LineKind::Opening(_) => {}
                LineKind::Closing if !last => {}
                _ => return self.first(number),
            }
        }
        at
    }

    pub fn previous(&self, at: usize) -> usize {
        let mut number = self.buffer.line_of(at);
        let view = self.line(number);
        let mut from = at;
        for cut in view.cuts.iter().rev() {
            if from > cut.range.start && from <= cut.range.end {
                from = cut.range.start;
            }
        }
        if !view.is_whole() && from > view.lead.end {
            return settle_in(&view, self.buffer.previous_grapheme(from));
        }
        while number > 0 {
            number -= 1;
            let view = self.line(number);
            match view.kind {
                LineKind::Opening(_) | LineKind::Closing => {}
                LineKind::Rule => return view.range.end,
                LineKind::Words | LineKind::Code => return settle_in(&view, view.range.end),
            }
        }
        at
    }

    /// The end of the word at or after a place, as words are on the page: marks
    /// don't part them.
    pub fn next_word_end(&self, at: usize) -> usize {
        let mut at = at;
        loop {
            let to = self.in_line(at, Buffer::next_word_end);
            let next = self.next(at);
            if to > self.settle(at) || next == at {
                return to.max(at);
            }
            at = next;
        }
    }

    pub fn previous_word_start(&self, at: usize) -> usize {
        let mut at = at;
        loop {
            let to = self.in_line(at, Buffer::previous_word_start);
            let before = self.previous(at);
            if to < self.settle(at) || before == at {
                return to.min(at);
            }
            at = before;
        }
    }

    /// What a double-click on a letter selects.
    pub fn word_at(&self, at: usize) -> Range<usize> {
        let (view, hidden, shown) = self.shown_line(at);
        let start = view.range.start;
        let word = shown.word_at(hidden.on_page(at - start));
        let first = start + hidden.letter(word.start);
        first..(start + hidden.in_file(word.end)).max(first)
    }

    fn shown_line(&self, at: usize) -> (LineView, Hidden, Buffer) {
        let view = self.line_at(at);
        let hidden = view.map();
        let text = hidden.show(&self.buffer.slice(view.range.clone()));
        (view, hidden, Buffer::new(Rope::from(text)))
    }

    fn in_line(&self, at: usize, motion: impl Fn(&Buffer, usize) -> usize) -> usize {
        let (view, hidden, shown) = self.shown_line(at);
        if view.is_whole() {
            return self.settle(at);
        }
        let start = view.range.start;
        start + hidden.in_file(motion(&shown, hidden.on_page(at - start)))
    }

    /// Whether anything between two places is hidden.
    pub fn hides_any(&self, range: &Range<usize>) -> bool {
        let lines = self.buffer.line_of(range.start)..=self.buffer.line_of(range.end);
        lines.into_iter().any(|number| {
            let view = self.line(number);
            let touches =
                |hidden: Range<usize>| hidden.start < range.end && hidden.end > range.start;
            view.hidden().any(touches)
        })
    }

    /// Whether all of a place is hidden, such as words in a link's address.
    pub fn hides(&self, range: &Range<usize>) -> bool {
        let view = self.line_at(range.start);
        view.hidden()
            .any(|hidden| hidden.start <= range.start && range.end <= hidden.end)
    }

    /// Everywhere something is in the words as they are shown, marks or not.
    pub fn find(&self, query: &Query) -> Vec<Range<usize>> {
        let mut places = Vec::new();
        for number in 0..self.buffer.line_count() {
            let view = self.line(number);
            let hidden = view.map();
            let shown = hidden.show(&self.buffer.slice(view.range.clone()));
            let start = view.range.start;
            places.extend(query.find(&shown).into_iter().map(|place| {
                start + hidden.letter(place.start)..start + hidden.in_file(place.end)
            }));
        }
        places
    }

    /// The words as a program without Markdown should have them. The marks of
    /// lists stay, since they say what the lines are.
    pub fn plain(&self, range: Range<usize>) -> String {
        let mut out = String::new();
        let lines = self.buffer.line_of(range.start)..=self.buffer.line_of(range.end);
        for number in lines {
            let view = self.line(number);
            if matches!(view.kind, LineKind::Opening(_) | LineKind::Closing) {
                continue;
            }
            let shown = range.start.max(view.range.start)..range.end.min(view.range.end);
            let mut at = shown.start;
            if view.kind == LineKind::Words {
                if at < view.lead.end && !view.mark.is_list() {
                    at = view.lead.end.min(shown.end);
                }
                for cut in &view.cuts {
                    if cut.range.end > at && cut.range.start < shown.end {
                        out += &self.buffer.slice(at..cut.range.start.max(at));
                        at = cut.range.end.min(shown.end);
                    }
                }
            }
            out += &self.buffer.slice(at..shown.end.max(at));
            if range.end > view.range.end {
                let next = self.buffer.line_start(number + 1);
                out += &self.buffer.slice(view.range.end..next.min(range.end));
            }
        }
        out
    }

    /// The words of a line as they are shown.
    pub fn shown(&self, number: usize) -> String {
        let view = self.line(number);
        view.map().show(&self.buffer.slice(view.range.clone()))
    }
}

/// The marks in a piece of a note, for showing only its words. In order.
pub fn marks_in(text: &str) -> Vec<Range<usize>> {
    let buffer = Buffer::new(Rope::from(text));
    let marks = markdown::highlight(text);
    let page = Page {
        buffer: &buffer,
        marks: &marks,
    };
    (0..buffer.line_count())
        .flat_map(|number| page.line(number).hidden().collect::<Vec<_>>())
        .collect()
}

fn settle_in(view: &LineView, at: usize) -> usize {
    let mut at = at.max(view.lead.end);
    for cut in view.cuts.iter().rev() {
        if at > cut.range.start && at <= cut.range.end {
            at = cut.range.start;
        }
    }
    at
}

/// A list's mark at the start of a text: its number, and its length.
pub fn marker(text: &str) -> Option<(Option<u64>, usize)> {
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    match text.as_bytes().get(digits)? {
        b'-' | b'*' | b'+' if digits == 0 => Some((None, 1)),
        b'.' | b')' if (1..=9).contains(&digits) => Some((text[..digits].parse().ok(), digits + 1)),
        _ => None,
    }
}

/// The hashes some people put after a heading as well, with the space before.
fn closing_hashes(text: &str, start: usize) -> Option<Range<usize>> {
    let words = text.trim_end().trim_end_matches('#');
    let end = words.trim_end().len();
    (words.len() < text.trim_end().len() && end < words.len())
        .then(|| start + end..start + text.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown::highlight;
    use proptest::prelude::*;

    struct Note(Buffer, Highlights);

    impl Note {
        fn new(text: &str) -> Self {
            Self(Buffer::new(Rope::from(text)), highlight(text))
        }

        fn page(&self) -> Page<'_> {
            Page {
                buffer: &self.0,
                marks: &self.1,
            }
        }

        fn shown(&self) -> Vec<String> {
            let page = self.page();
            (0..self.0.line_count()).map(|n| page.shown(n)).collect()
        }

        /// Every place the caret stops at, going forward.
        fn stops(&self) -> Vec<usize> {
            let mut at = self.page().settle(0);
            let mut stops = vec![at];
            while self.page().next(at) != at {
                at = self.page().next(at);
                stops.push(at);
            }
            stops
        }
    }

    fn shown(text: &str) -> Vec<String> {
        Note::new(text).shown()
    }

    fn mark(text: &str, line: usize) -> (Mark, usize, usize) {
        let note = Note::new(text);
        let view = note.page().line(line);
        (view.mark, view.depth, view.quote)
    }

    #[test]
    fn leaves_out_marks_and_nothing_else() {
        for (text, words) in [
            ("a **b** *c* ~~d~~ `e`", "a b c d e"),
            ("***a** b*", "a b"),
            ("`` `a` ``", "`a`"),
            (
                "[Zed **it**](https://zed.dev \"x\") <https://a.b>",
                "Zed it https://a.b",
            ),
            ("## Một *hai* ##", "Một hai"),
            ("5 \\* 3 \\_a\\_ C:\\dir", "5 * 3 _a_ C:\\dir"),
            ("> > q", "q"),
            ("- [ ] milk", "milk"),
            ("- [x] milk", "milk"),
            ("12. twelve", "twelve"),
            // Not marks, or not ones that can be spared.
            (
                "snake_case 2 * 3 * 4 #tag **open",
                "snake_case 2 * 3 * 4 #tag **open",
            ),
            (
                "[](https://a.b) ![alt *x*](a.png)",
                "[](https://a.b) ![alt *x*](a.png)",
            ),
            ("**bold **", "**bold **"),
            ("#", "#"),
            ("# ", ""),
            ("-", "-"),
            ("- ", ""),
            ("a [x] [^1] <b>c</b> &amp;", "a [x] [^1] <b>c</b> &amp;"),
        ] {
            assert_eq!(shown(text), [words], "{text:?}");
        }
    }

    #[test]
    fn knows_what_each_line_is() {
        let text = "- a\n  - b\n    c\n- d\n\ne";
        assert_eq!(mark(text, 0), (Mark::Bullet, 1, 0));
        assert_eq!(mark(text, 1), (Mark::Bullet, 2, 0));
        assert_eq!(mark(text, 2), (Mark::None, 2, 0));
        assert_eq!(mark(text, 3), (Mark::Bullet, 1, 0));
        assert_eq!(mark(text, 4), (Mark::None, 0, 0));
        assert_eq!(mark(text, 5), (Mark::None, 0, 0));
        // Counted, whatever is written.
        let text = "3. a\n3. b\n3. c";
        assert_eq!(mark(text, 2), (Mark::Number(5), 1, 0));
        assert_eq!(mark("> 1) a", 0), (Mark::Number(1), 1, 1));
        assert_eq!(mark("> a\nb", 1), (Mark::None, 0, 1));
        assert_eq!(mark("- [x] a", 0), (Mark::Task(true), 1, 0));
        // Before the first letter it is shown as what it is about to be.
        assert_eq!(mark("a\n- ", 1), (Mark::Bullet, 1, 0));
        assert_eq!(mark("- [ ] ", 0), (Mark::Task(false), 1, 0));
        assert_eq!(mark("### a", 0).0, Mark::Heading(3));
        assert_eq!(mark("- # a", 0), (Mark::Bullet, 1, 0));
    }

    #[test]
    fn blocks_of_code_and_rules_have_lines_of_their_own() {
        let text = "a\n\n```rust\nlet *x*;\n```\n\n---\nb";
        let note = Note::new(text);
        let kinds: Vec<_> = (0..8).map(|n| note.page().line(n).kind).collect();
        assert_eq!(kinds[2], LineKind::Opening(6..10));
        assert_eq!(&text[6..10], "rust");
        assert_eq!(kinds[3], LineKind::Code);
        assert_eq!(kinds[4], LineKind::Closing);
        assert_eq!(kinds[6], LineKind::Rule);
        assert_eq!(note.shown(), ["a", "", "", "let *x*;", "", "", "", "b"]);
        // The caret goes over the fences and stops once at the rule.
        let start = text.find("let").unwrap();
        assert_eq!(note.page().next(2), start);
        assert_eq!(note.page().previous(start), 2);
        let end = start + "let *x*;".len();
        assert_eq!(note.page().next(end), end + 5);
        assert_eq!(note.page().previous(end + 5), end);
        // Nothing to write in, so nothing is hidden.
        assert_eq!(shown("```\n```"), ["```", "```"]);
        assert_eq!(shown("```\nopen"), ["```", "open"]);
        assert_eq!(shown("> ```\n> a\n> ```"), ["", "a", ""]);
        assert_eq!(shown("| a | *b* |\n|---|---|\n| c | d |")[0], "| a | *b* |");
        assert_eq!(shown("---\ntitle: *x*\n---")[1], "title: *x*");
    }

    #[test]
    fn the_caret_steps_over_what_is_hidden() {
        let note = Note::new("- **ab** c\n# d");
        // Before a, b, the space, c, the end. Then d and the end.
        assert_eq!(note.stops(), [2, 5, 6, 9, 10, 13, 14]);
        let page = note.page();
        assert_eq!(page.previous(13), 10);
        assert_eq!(page.previous(9), 6);
        // Inside the marks, from the other view.
        assert_eq!(page.settle(3), 2);
        assert_eq!(page.settle(8), 6);
        assert_eq!(page.settle(0), 2);
        assert_eq!(page.settle(11), 13);
    }

    #[test]
    fn words_are_reached_over_an_address() {
        let text = "see [one](https://two.three/four) five";
        let note = Note::new(text);
        let page = note.page();
        let one = text.find("](").unwrap();
        assert_eq!(page.next_word_end(3), one);
        assert_eq!(page.next_word_end(one), text.len());
        let five = text.find("five").unwrap();
        assert_eq!(page.previous_word_start(five), 4);
        assert_eq!(page.previous_word_start(4), 0);
        // Half of it bold, and still one word.
        let note = Note::new("a **wo**rd\n\n- b");
        assert_eq!(note.page().next_word_end(1), 10);
        assert_eq!(note.page().previous_word_start(10), 2);
        assert_eq!(note.page().word_at(9), 4..10);
        assert_eq!(note.page().next_word_end(10), 15);
        assert_eq!(note.page().previous_word_start(14), 2);
        let note = Note::new(text);
        let page = note.page();
        assert!(page.hides(&(12..15)));
        assert!(!page.hides(&(5..8)));
    }

    #[test]
    fn plain_words_keep_the_marks_of_lists() {
        let text = "# A **b**\n- c\n- [ ] d\n\n> e [f](g)\n\n```\nh\n```\n";
        let note = Note::new(text);
        assert_eq!(
            note.page().plain(0..text.len()),
            "A b\n- c\n- [ ] d\n\ne f\n\nh\n"
        );
        assert_eq!(note.page().plain(2..7), "A b");
    }

    proptest! {
        /// Forward and back stop at the same places, each of them one that
        /// settling leaves alone, and every one can be reached.
        #[test]
        fn the_caret_reaches_every_place_both_ways(
            text in "([a-c ế]|\\*\\*|\\*|`|~~|\\[a\\]\\(b\\)|\\\\|\n|\n- |\n1\\. |\n> |\n# |\n```\n|\n\n---\n|  ){0,24}"
        ) {
            let note = Note::new(&text);
            let page = note.page();
            let stops = note.stops();
            for at in &stops {
                prop_assert_eq!(page.settle(*at), *at, "{:?}", text);
            }
            let mut at = *stops.last().unwrap();
            let mut back = vec![at];
            while page.previous(at) != at {
                at = page.previous(at);
                back.push(at);
            }
            back.reverse();
            prop_assert_eq!(&stops, &back, "{:?}", text);
            for at in 0..=text.len() {
                if text.is_char_boundary(at) {
                    prop_assert!(stops.contains(&page.settle(at)), "{:?} at {}", text, at);
                }
            }
            for line in 0..note.0.line_count() {
                let mut end = 0;
                let view = page.line(line);
                let map = view.map();
                let shown = page.shown(line);
                for (at, _) in shown.char_indices().chain([(shown.len(), ' ')]) {
                    prop_assert_eq!(map.on_page(map.in_file(at)), at);
                    prop_assert_eq!(map.on_page(map.letter(at)), at);
                    if !view.is_whole() {
                        let at = view.range.start + map.in_file(at);
                        prop_assert_eq!(page.settle(at), at);
                    }
                }
                for hidden in view.hidden() {
                    prop_assert!(hidden.start >= end && hidden.end >= hidden.start);
                    end = hidden.end;
                }
            }
        }
    }
}
