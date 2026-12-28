//! Markdown structure over source text.
//!
//! pulldown-cmark reports the source range of every piece of text. Whatever
//! lies between those pieces is syntax: `**`, `# `, list markers, link targets.
//! That single rule styles the source today, and tells a future live view which
//! bytes to hide.

use crate::buffer::Edit;
use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag};
use std::ops::Range;

/// A set of styles that apply to the same bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Style(u16);

impl Style {
    pub const PLAIN: Self = Self(0);
    pub const SYNTAX: Self = Self(1);
    pub const HEADING: Self = Self(1 << 1);
    pub const STRONG: Self = Self(1 << 2);
    pub const EMPHASIS: Self = Self(1 << 3);
    pub const STRIKE: Self = Self(1 << 4);
    pub const CODE: Self = Self(1 << 5);
    pub const LINK: Self = Self(1 << 6);
    pub const QUOTE: Self = Self(1 << 7);
    /// With `CODE`: whole lines of it, not a few words inside a sentence.
    pub const BLOCK: Self = Self(1 << 8);
    /// With `HEADING`. Levels 4 to 6 have no mark of their own.
    pub const LEVEL_1: Self = Self(1 << 9);
    pub const LEVEL_2: Self = Self(1 << 10);
    pub const LEVEL_3: Self = Self(1 << 11);

    pub fn has(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    pub fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub range: Range<usize>,
    pub style: Style,
}

/// Styled spans in order, without overlaps. Bytes in no span are plain.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Highlights {
    spans: Vec<Span>,
}

pub fn options() -> Options {
    Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS
}

/// Finds the styles in a note. They are Markdown's, but for three things that
/// would change the page around someone still typing them:
///
/// - `#` alone is not a heading until there is a space after it.
/// - One or two marks under a line don't make that line a heading. They are how
///   a list starts. Three do.
/// - A block of code that is never closed ends at the first blank line, not at
///   the end of the note.
pub fn highlight(text: &str) -> Highlights {
    let mut painter = Painter {
        spans: Vec::new(),
        position: 0,
        text,
    };
    let mut from = 0;
    // Each turn but the first starts after a block that was never closed, of
    // which a note has one or two. The limit keeps a strange one quick.
    for turn in 0..8 {
        match painter.paint(from, turn < 7) {
            Some(rest) => from = rest,
            None => break,
        }
    }
    painter.syntax_until(text.len(), Style::PLAIN);
    Highlights {
        spans: painter.spans,
    }
}

/// Where to go on from, if the block of code at `block` runs to the end of the
/// note only because nothing closes it.
fn unclosed(text: &str, block: &Range<usize>) -> Option<usize> {
    if block.end < text.trim_end().len() {
        return None;
    }
    let code = &text[block.clone()];
    let fence = code.trim_start();
    let mark = fence.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let marks = |line: &str| line.len() - line.trim_start_matches(mark).len();
    let long = marks(fence);
    let last = code.trim_end().lines().last()?;
    let last = last.trim_start_matches([' ', '\t', '>']);
    let closed = code.trim().contains('\n') && marks(last) >= long && marks(last) == last.len();
    if closed {
        return None;
    }
    let mut at = block.start;
    for line in code.split_inclusive('\n') {
        at += line.len();
        if line.trim().is_empty() {
            return Some(at);
        }
    }
    None
}

/// Whether a heading is only half typed. See [`highlight`].
fn begun(heading: &str) -> bool {
    let heading = heading.trim_end_matches(['\r', '\n']);
    if heading.starts_with('#') {
        return heading.bytes().all(|b| b == b'#');
    }
    let under = heading.lines().last().unwrap_or_default();
    under.trim_start_matches([' ', '\t', '>']).trim_end().len() < 3
}

struct Painter<'a> {
    spans: Vec<Span>,
    position: usize,
    text: &'a str,
}

impl Painter<'_> {
    /// Paints the styles from `from` on. If `split`, it stops after a block of
    /// code that nothing closes, and says where.
    fn paint(&mut self, from: usize, split: bool) -> Option<usize> {
        let text = self.text;
        let mut styles = vec![Style::PLAIN];
        for (event, range) in Parser::new_ext(&text[from..], options()).into_offset_iter() {
            let range = from + range.start..from + range.end;
            let style = *styles.last().unwrap_or(&Style::PLAIN);
            match event {
                Event::Start(tag) => {
                    self.syntax_until(range.start, style);
                    if split
                        && styles.len() == 1
                        && matches!(tag, Tag::CodeBlock(CodeBlockKind::Fenced(_)))
                        && let Some(rest) = unclosed(text, &range)
                    {
                        let block = style.with(Style::CODE).with(Style::BLOCK);
                        let end = range.start + text[range.start..rest].trim_end().len();
                        let first = text[range.start..end]
                            .find('\n')
                            .unwrap_or(end - range.start);
                        self.syntax_until(range.start + first, block);
                        self.push(range.start + first..end, block);
                        self.position = rest;
                        return Some(rest);
                    }
                    styles.push(match tag {
                        Tag::Heading { .. } if begun(&text[range.clone()]) => style,
                        Tag::Heading { level, .. } => {
                            style.with(Style::HEADING).with(match level {
                                HeadingLevel::H1 => Style::LEVEL_1,
                                HeadingLevel::H2 => Style::LEVEL_2,
                                HeadingLevel::H3 => Style::LEVEL_3,
                                _ => Style::PLAIN,
                            })
                        }
                        Tag::BlockQuote(_) => style.with(Style::QUOTE),
                        Tag::CodeBlock(_) | Tag::HtmlBlock | Tag::MetadataBlock(_) => {
                            style.with(Style::CODE).with(Style::BLOCK)
                        }
                        Tag::Emphasis => style.with(Style::EMPHASIS),
                        Tag::Strong => style.with(Style::STRONG),
                        Tag::Strikethrough => style.with(Style::STRIKE),
                        Tag::Link { .. } | Tag::Image { .. } => style.with(Style::LINK),
                        _ => style,
                    });
                }
                Event::End(_) => {
                    self.syntax_until(range.end, style);
                    styles.pop();
                }
                Event::Text(_) => self.leaf(range, style),
                Event::Code(_) => {
                    let ticks = text[range.clone()]
                        .bytes()
                        .take_while(|b| *b == b'`')
                        .count();
                    let style = style.with(Style::CODE);
                    self.leaf(range.start + ticks..range.end - ticks, style);
                    self.syntax_until(range.end, style);
                }
                Event::Html(_) | Event::InlineHtml(_) => {
                    self.leaf(range, style.with(Style::CODE));
                }
                // Breaks, rules, task markers and footnote references are syntax,
                // which the next leaf or end event paints.
                _ => {}
            }
        }
        None
    }

    fn push(&mut self, range: Range<usize>, style: Style) {
        // Events can overlap where the parser expands a tab.
        let range = range.start.max(self.position)..range.end;
        if range.is_empty() {
            return;
        }
        self.position = range.end;
        if style == Style::PLAIN {
            return;
        }
        if let Some(last) = self.spans.last_mut()
            && last.range.end == range.start
            && last.style == style
        {
            last.range.end = range.end;
        } else {
            self.spans.push(Span { range, style });
        }
    }

    fn leaf(&mut self, range: Range<usize>, style: Style) {
        self.syntax_until(range.start, style);
        self.push(range, style);
    }

    fn syntax_until(&mut self, end: usize, style: Style) {
        if end <= self.position {
            return;
        }
        let gap = &self.text[self.position..end];
        if gap.trim().is_empty() {
            self.position = end;
        } else {
            self.push(self.position..end, style.with(Style::SYNTAX));
        }
    }
}

impl Highlights {
    pub fn spans(&self) -> &[Span] {
        &self.spans
    }

    /// The spans that touch `range`.
    pub fn in_range(&self, range: Range<usize>) -> &[Span] {
        let start = self.spans.partition_point(|s| s.range.end <= range.start);
        let end = self.spans.partition_point(|s| s.range.start < range.end);
        &self.spans[start..end.max(start)]
    }

    /// Moves the spans along with an edit, so text keeps roughly the right
    /// style until a background parse replaces them.
    pub fn apply(&mut self, edit: &Edit) {
        let first = self
            .spans
            .partition_point(|s| s.range.end < edit.range.start);
        for span in &mut self.spans[first..] {
            let inside = span.range.start <= edit.range.start && span.range.end >= edit.range.end;
            span.range = if inside && !span.range.is_empty() && span.range.start < edit.range.start
            {
                span.range.start..span.range.end - edit.range.len() + edit.new_len
            } else {
                edit.map(span.range.start)..edit.map(span.range.end)
            };
            if span.range.end < span.range.start {
                span.range.end = span.range.start;
            }
        }
        let mut position = 0;
        self.spans.retain_mut(|span| {
            span.range.start = span.range.start.max(position);
            position = position.max(span.range.end);
            span.range.start < span.range.end
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn styled(text: &str) -> Vec<(&str, Style)> {
        highlight(text)
            .spans
            .into_iter()
            .map(|s| (&text[s.range], s.style))
            .collect()
    }

    #[test]
    fn separates_text_from_syntax() {
        let strong = Style::STRONG;
        let heading = Style::HEADING.with(Style::LEVEL_2);
        assert_eq!(
            styled("a **b** c"),
            [
                ("**", strong.with(Style::SYNTAX)),
                ("b", strong),
                ("**", strong.with(Style::SYNTAX)),
            ]
        );
        assert_eq!(
            styled("## Bút máy"),
            [("## ", heading.with(Style::SYNTAX)), ("Bút máy", heading),]
        );
        assert_eq!(
            styled("[a](http://b)"),
            [
                ("[", Style::LINK.with(Style::SYNTAX)),
                ("a", Style::LINK),
                ("](http://b)", Style::LINK.with(Style::SYNTAX)),
            ]
        );
        assert_eq!(
            styled("``a`b``"),
            [
                ("``", Style::CODE.with(Style::SYNTAX)),
                ("a`b", Style::CODE),
                ("``", Style::CODE.with(Style::SYNTAX)),
            ]
        );
    }

    #[test]
    fn styles_blocks() {
        assert_eq!(styled("- one\n- two").len(), 2);
        assert_eq!(styled("> q")[1], ("q", Style::QUOTE));
        let code = styled("```rust\nlet a;\n```\n");
        assert_eq!(code[1], ("let a;\n", Style::CODE.with(Style::BLOCK)));
        assert!(code[0].1.has(Style::SYNTAX) && code[2].1.has(Style::SYNTAX));
        assert!(styled("---\ntitle: x\n---\n\nhi")[0].1.has(Style::CODE));
        assert_eq!(styled("plain words"), []);
    }

    #[test]
    fn half_typed_marks_leave_the_words_around_them_alone() {
        // A list, a rule or a heading, begun under a line of words.
        for text in [
            "words\n-",
            "words\n--",
            "words\n=",
            "#",
            "##",
            "words\n#\nwords",
        ] {
            let heading = |(_, style): &(&str, Style)| style.has(Style::HEADING);
            assert!(!styled(text).iter().any(heading), "{text:?}");
        }
        for text in ["words\n---", "words\n===", "# ", "## a", "#\ta"] {
            let heading = |(_, style): &(&str, Style)| style.has(Style::HEADING);
            assert!(styled(text).iter().any(heading), "{text:?}");
        }
    }

    #[test]
    fn code_never_closed_ends_at_a_blank_line() {
        let block = |text: &str| -> Vec<String> {
            styled(text)
                .into_iter()
                .filter(|(_, style)| style.has(Style::BLOCK))
                .map(|(text, _)| text.to_owned())
                .collect()
        };
        let after = "\n\n## Two\n\nwords *here*\n";
        assert_eq!(block(&format!("one\n\n```{after}")), ["```"]);
        assert_eq!(
            block(&format!("```rust\nlet a;{after}")),
            ["```rust", "\nlet a;"]
        );
        let text = format!("```rust\nlet a;{after}");
        assert!(styled(&text).contains(&("Two", Style::HEADING.with(Style::LEVEL_2))));
        assert!(styled(&text).contains(&("here", Style::EMPHASIS)));
        // Closed, or at the end, it is what Markdown says.
        assert_eq!(block("```\na\n\nb\n```\n").concat(), "```\na\n\nb\n```");
        assert_eq!(block("~~~~\na\n\nb\n~~~~\n\n").len(), 3);
        assert_eq!(block("```\na\nb"), ["```\n", "a\nb"]);
        // Many of them take no longer.
        highlight(&"```\na\n\n~~~~\n\n".repeat(20_000));
    }

    #[test]
    fn nests_styles() {
        let both = Style::STRONG.with(Style::EMPHASIS);
        assert!(styled("**a *b* c**").contains(&("b", both)));
    }

    fn valid(highlights: &Highlights, len: usize) -> bool {
        let mut position = 0;
        highlights.spans.iter().all(|s| {
            let ok = s.range.start >= position && s.range.start < s.range.end && s.range.end <= len;
            position = s.range.end;
            ok
        })
    }

    proptest! {
        #[test]
        fn spans_are_ordered_and_on_character_boundaries(text in "[a-zế*_`#>\\[\\]()~|<&;!\\-\t \r\n0-9.\\\\]{0,80}") {
            let highlights = highlight(&text);
            prop_assert!(valid(&highlights, text.len()));
            for span in highlights.spans() {
                prop_assert!(text.is_char_boundary(span.range.start));
                prop_assert!(text.is_char_boundary(span.range.end));
            }
        }

        #[test]
        fn spans_stay_valid_through_an_edit(
            text in "[a-z*_`# \n]{0,60}", a in 0usize..60, b in 0usize..60, new_len in 0usize..10,
        ) {
            let mut highlights = highlight(&text);
            let (a, b) = (a.min(text.len()), b.min(text.len()));
            let edit = Edit { range: a.min(b)..a.max(b), new_len };
            highlights.apply(&edit);
            prop_assert!(valid(&highlights, text.len() - edit.range.len() + new_len));
        }
    }
}
