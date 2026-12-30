//! A template as a small sheet of paper: what it says, at the size of a stamp.

use crate::config::Typography;
use crate::icons::{self, icon};
use crate::theme::Theme;
use gpui::{AnyElement, App, IntoElement, SharedString, div, prelude::*, px};
use notanib_core::Buffer;
use notanib_core::formatted::{LineKind, Mark, Page};
use notanib_core::markdown::{self, Style};
use notanib_core::templates::Template;
use std::rc::Rc;

/// More lines than there is room for.
const MOST: usize = 24;
/// How much smaller than a page.
const SCALE: f32 = 0.38;

/// A template and what is seen of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    pub template: Template,
    lines: Rc<[Line]>,
    /// Its headings, in one line.
    pub headings: SharedString,
}

#[derive(Clone, Debug, PartialEq)]
struct Line {
    kind: Look,
    parts: Vec<Part>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Look {
    Title,
    Heading,
    Words,
    Bullet,
    Task(bool),
    Number(u64),
    Rule,
}

/// Some words, or something that is filled in later.
#[derive(Clone, Debug, PartialEq)]
struct Part {
    text: SharedString,
    field: bool,
}

/// What a text says, away from the window's thread.
pub struct Read(Vec<Line>, String);

pub fn read(text: &str) -> Read {
    let buffer = Buffer::new(text.into());
    let text = buffer.slice(0..buffer.len());
    let marks = markdown::highlight(&text);
    let page = Page {
        buffer: &buffer,
        marks: &marks,
        fields: true,
    };
    let mut lines = Vec::new();
    let mut headings = Vec::new();
    for number in 0..buffer.line_count() {
        let view = page.line(number);
        if view.is_passed() {
            continue;
        }
        let words = &text[view.range.clone()];
        let kind = match (&view.kind, view.mark) {
            (LineKind::Rule | LineKind::Picture(_), _) => Look::Rule,
            (_, Mark::Heading(1)) => Look::Title,
            (_, Mark::Heading(_)) => Look::Heading,
            (_, Mark::Bullet) => Look::Bullet,
            (_, Mark::Task(done)) => Look::Task(done),
            (_, Mark::Number(number)) => Look::Number(number),
            _ => Look::Words,
        };
        if matches!(kind, Look::Heading) {
            headings.push(view.map().show(words).trim().to_owned());
        }
        if lines.len() >= MOST {
            continue;
        }
        let mut parts: Vec<Part> = Vec::new();
        if kind != Look::Rule {
            let mut add = |text: &str, field: bool| match parts.last_mut() {
                _ if text.is_empty() => {}
                Some(last) if !field && !last.field => {
                    last.text = format!("{}{text}", last.text).into();
                }
                _ => parts.push(Part {
                    text: text.to_owned().into(),
                    field,
                }),
            };
            let mut at = view.range.start;
            for gone in view.hidden() {
                add(&text[at..gone.range.start.max(at)], false);
                add(&gone.show, gone.style.has(Style::FIELD));
                at = gone.range.end;
            }
            add(&text[at..view.range.end.max(at)], false);
        }
        lines.push(Line { kind, parts });
    }
    headings.retain(|heading| !heading.is_empty());
    let headings = if headings.is_empty() {
        "No headings".to_owned()
    } else {
        headings.join(", ")
    };
    Read(lines, headings)
}

impl Sheet {
    pub fn new(template: Template, Read(lines, headings): Read) -> Self {
        Self {
            template,
            lines: lines.into(),
            headings: headings.into(),
        }
    }

    /// The sheet itself. What it stands on gives it its size.
    pub fn draw(&self, theme: Theme, cx: &App) -> AnyElement {
        let at = |size: f32| px(size * SCALE);
        let line = |line: &Line| {
            let (size, high) = match line.kind {
                Look::Title => (36., 44.),
                Look::Heading => (28., 36.),
                _ => (21., 31.),
            };
            let words = line.parts.iter().map(|part| {
                div()
                    .whitespace_nowrap()
                    .child(part.text.replace(' ', "\u{a0}"))
                    .when(part.field, |el| {
                        el.px(at(size * 0.3))
                            .rounded(at(9.))
                            .bg(theme.selection)
                            .text_color(theme.accent)
                    })
            });
            let sign = match line.kind {
                Look::Bullet => Some(div().child("\u{2022}").into_any_element()),
                Look::Number(number) => Some(div().child(format!("{number}.")).into_any_element()),
                Look::Task(done) => Some(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(at(19.))
                        .rounded(at(5.))
                        .border_1()
                        .border_color(theme.soft)
                        .when(done, |el| {
                            el.child(icon(&icons::CHECK, theme.soft).size(at(12.)))
                        })
                        .into_any_element(),
                ),
                _ => None,
            };
            div()
                .flex()
                .flex_none()
                .items_center()
                .h(at(high))
                .text_size(at(size))
                .line_height(at(high))
                .when(matches!(line.kind, Look::Title | Look::Heading), |el| {
                    el.text_color(theme.heading)
                })
                .when(line.kind == Look::Heading, |el| el.italic())
                .when(line.kind == Look::Rule, |el| {
                    el.child(div().w_full().h(px(1.)).bg(theme.line))
                })
                .children(sign.map(|sign| {
                    let el = div().flex().flex_none().items_center().w(at(28.));
                    el.child(sign)
                }))
                .children(words)
        };
        div()
            .size_full()
            .overflow_hidden()
            .flex()
            .flex_col()
            .pt(at(46.))
            .pl(at(46.))
            .font(Typography::get(cx).text)
            .text_color(theme.ink)
            .children(self.lines.iter().map(line))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sheet_says_what_the_template_does() {
        let text = "# {{date}}\n\n## On **my** mind\n\n- [ ] milk\n\nBy {{title}}, {{x}}\n## Next";
        let Read(lines, headings) = read(text);
        assert_eq!(headings, "On my mind, Next");
        let kinds: Vec<_> = lines.iter().map(|line| line.kind).collect();
        assert_eq!(
            kinds,
            [
                Look::Title,
                Look::Words,
                Look::Heading,
                Look::Words,
                Look::Task(false),
                Look::Words,
                Look::Words,
                Look::Heading
            ]
        );
        let said = |ix: usize| {
            let parts = lines[ix].parts.iter();
            parts
                .map(|part| (part.text.to_string(), part.field))
                .collect::<Vec<_>>()
        };
        assert_eq!(said(0), [("Today\u{2019}s date".to_owned(), true)]);
        assert_eq!(said(2), [("On my mind".to_owned(), false)]);
        assert_eq!(said(6)[1], ("Name of the note".to_owned(), true));
        assert_eq!(said(6)[2], (", {{x}}".to_owned(), false));
        assert_eq!(read("").1, "No headings");
    }
}
