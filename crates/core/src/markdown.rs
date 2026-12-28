//! Markdown structure over source text.
//!
//! pulldown-cmark reports the source range of every piece of text. Whatever
//! lies between those pieces is syntax: `**`, `# `, list markers, link targets.
//! That single rule styles the source today, and tells a future live view which
//! bytes to hide.

use crate::buffer::Edit;
use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag};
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

pub fn highlight(text: &str) -> Highlights {
    let mut painter = Painter {
        spans: Vec::new(),
        position: 0,
        text,
    };
    let mut styles = vec![Style::PLAIN];
    for (event, range) in Parser::new_ext(text, options()).into_offset_iter() {
        let style = *styles.last().unwrap_or(&Style::PLAIN);
        match event {
            Event::Start(tag) => {
                painter.syntax_until(range.start, style);
                styles.push(match tag {
                    Tag::Heading { level, .. } => style.with(Style::HEADING).with(match level {
                        HeadingLevel::H1 => Style::LEVEL_1,
                        HeadingLevel::H2 => Style::LEVEL_2,
                        HeadingLevel::H3 => Style::LEVEL_3,
                        _ => Style::PLAIN,
                    }),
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
                painter.syntax_until(range.end, style);
                styles.pop();
            }
            Event::Text(_) => painter.leaf(range, style),
            Event::Code(_) => {
                let ticks = text[range.clone()]
                    .bytes()
                    .take_while(|b| *b == b'`')
                    .count();
                let style = style.with(Style::CODE);
                painter.leaf(range.start + ticks..range.end - ticks, style);
                painter.syntax_until(range.end, style);
            }
            Event::Html(_) | Event::InlineHtml(_) => {
                painter.leaf(range, style.with(Style::CODE));
            }
            // Breaks, rules, task markers and footnote references are syntax,
            // which the next leaf or end event paints.
            _ => {}
        }
    }
    painter.syntax_until(text.len(), Style::PLAIN);
    Highlights {
        spans: painter.spans,
    }
}

struct Painter<'a> {
    spans: Vec<Span>,
    position: usize,
    text: &'a str,
}

impl Painter<'_> {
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
