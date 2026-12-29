//! Writing and formatting: what the keys, the menu and the formatting bar do to
//! the note. What each of them means in Markdown is worked out in the core.

use super::{
    Bold, BulletedList, CodeBlock, Editor, EditorEvent, Heading1, Heading2, Heading3, Indent,
    InlineCode, Italic, Mode, NewLine, NumberedList, Outdent, PlainText, Quote, Strikethrough,
    TaskList, TickTask, Ticked,
};
use crate::motion::{self, Moving};
use gpui::{ClipboardItem, Context, Div, Stateful, prelude::*};
use notanib_core::format::{self, Block, Change};
use notanib_core::formatted::{LineKind, Page};
use notanib_core::markdown::Kind;
use notanib_core::{Merge, Selection};
use std::ops::Range;

/// Goes with copied words, before the Markdown they came from.
const COPIED: &str = "notanib:";

/// What the words at the caret, or all the selected ones, are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Styles {
    pub kinds: Vec<Kind>,
    pub block: Block,
    pub quote: bool,
}

impl Editor {
    /// Whether marks are left out of what is drawn.
    pub fn is_formatted(&self) -> bool {
        self.formatted && self.mode == Mode::Note
    }

    /// Shows the note with its marks or without. Nothing but the drawing
    /// changes: not the text, the selection, or what can be undone.
    pub fn set_formatted(&mut self, formatted: bool, cx: &mut Context<Self>) {
        if self.formatted != formatted {
            self.formatted = formatted;
            self.style = None;
            self.goal = None;
            self.drag = None;
            self.hold = None;
            // The row it was on may break in another place.
            self.upstream = false;
            // Words may be found in one that aren't in the other.
            self.look(cx);
            self.show_caret(cx);
        }
    }

    pub(super) fn marks(&self) -> Page<'_> {
        Page {
            buffer: &self.buffer,
            marks: &self.highlights,
        }
    }

    /// The nearest place the caret can be.
    pub(super) fn settled(&self, at: usize) -> usize {
        if self.is_formatted() {
            self.marks().settle(at)
        } else {
            at
        }
    }

    pub fn styles(&self) -> Styles {
        let page = self.marks();
        let block = page.block_at(self.selection.head);
        Styles {
            kinds: match &self.style {
                Some(style) => style.clone(),
                None => page.kinds_over(self.selection.range()),
            },
            block,
            quote: page.line(self.buffer.line_of(self.selection.head)).quote > 0,
        }
    }

    /// Tells the formatting bar, if what it shows has changed.
    pub(super) fn restyled(&mut self, cx: &mut Context<Self>) {
        if self.mode == Mode::Field {
            return;
        }
        let styles = Some(self.styles());
        if self.styled != styles {
            self.styled = styles;
            cx.emit(EditorEvent::Styled);
        }
    }

    pub(super) fn make(&mut self, change: Change, merge: Merge, cx: &mut Context<Self>) {
        if change.is_empty() {
            self.selection = change.selection;
            self.buffer.seal();
            self.reveal(cx);
        } else {
            let after = Some(change.selection);
            self.replace(change.range, &change.text, merge, after, cx);
        }
        self.style = change.style;
        self.restyled(cx);
    }

    /// Puts text over a range as the view shown wants it, and answers with where
    /// it went.
    pub(super) fn write(
        &mut self,
        range: Range<usize>,
        text: &str,
        merge: Merge,
        cx: &mut Context<Self>,
    ) -> Range<usize> {
        if !self.is_formatted() {
            let landed = range.start..range.start + text.len();
            self.replace(range, text, merge, None, cx);
            return landed;
        }
        let style = self.style.take();
        if style.is_some() {
            // The first letter of a word, though marks move along with it.
            self.buffer.seal();
        }
        let change = self.marks().write(range, text, style.as_deref());
        let landed = change.landed.clone();
        self.make(change, merge, cx);
        landed
    }

    pub fn format(&mut self, kind: Kind, cx: &mut Context<Self>) {
        if let Some(change) = self.marks().toggle(self.selection, kind) {
            return self.make(change, Merge::Never, cx);
        }
        if !self.selection.is_empty() {
            return;
        }
        let at = self.selection.head;
        let mut kinds = match self.style.take() {
            Some(style) => style,
            None => self.marks().kinds_at(at),
        };
        let has = kinds.contains(&kind);
        if self.is_formatted() {
            // For the next letter. There is nothing yet to put marks around.
            if has {
                kinds.retain(|other| *other != kind);
            } else {
                kinds.push(kind);
            }
            self.style = Some(kinds);
            self.show_caret(cx);
            return self.restyled(cx);
        }
        let mark = match kind {
            Kind::Strong => "**",
            Kind::Emphasis => "*",
            Kind::Strike => "~~",
            Kind::Code => "`",
            Kind::Link => return,
        };
        let len = mark.len();
        let near = |range: Range<usize>| {
            range.end <= self.buffer.len()
                && self.buffer.snap(range.start) == range.start
                && self.buffer.snap(range.end) == range.end
                && self.buffer.slice(range) == mark
        };
        if near(at..at + len) && at >= len && near(at - len..at) {
            self.replace(at - len..at + len, "", Merge::Never, None, cx);
        } else if has && near(at..at + len) {
            // At the end of it already, so go on after it.
            self.selection = Selection::caret(at + len);
            self.buffer.seal();
            self.reveal(cx);
        } else {
            let after = Selection::caret(at + len);
            self.replace(at..at, &mark.repeat(2), Merge::Never, Some(after), cx);
        }
        self.restyled(cx);
    }

    pub fn set_block(&mut self, block: Block, cx: &mut Context<Self>) {
        let change = self.marks().set_block(self.selection, block);
        self.make(change, Merge::Never, cx);
    }

    fn new_line(&mut self, _: &NewLine, _: &mut gpui::Window, cx: &mut Context<Self>) {
        let change = self.marks().new_line(self.selection, self.is_formatted());
        self.make(change, Merge::Never, cx);
    }

    fn indent(&mut self, _: &Indent, _: &mut gpui::Window, cx: &mut Context<Self>) {
        if let Some(change) = self.marks().indent(self.selection, false) {
            return self.make(change, Merge::Never, cx);
        }
        let range = self.selection.range();
        let view = self.marks().line(self.buffer.line_of(range.start));
        let first = self
            .buffer
            .slice(view.body..range.start.max(view.body))
            .trim()
            .is_empty();
        let code = view.kind == LineKind::Code;
        if self.is_formatted() && !code && (first || view.mark.is_list()) {
            // It would turn the line into code.
            return;
        }
        self.insert("\t", Merge::Typing, cx);
    }

    fn outdent(&mut self, _: &Outdent, _: &mut gpui::Window, cx: &mut Context<Self>) {
        if let Some(change) = self.marks().indent(self.selection, true) {
            return self.make(change, Merge::Never, cx);
        }
        let at = self.selection.head;
        let view = self.marks().line(self.buffer.line_of(at));
        if view.kind != LineKind::Code {
            return;
        }
        let text = self.buffer.slice(view.body..view.range.end);
        let spaces = text.len() - text.trim_start_matches(' ').len();
        let len = if text.starts_with('\t') {
            1
        } else {
            spaces.min(4)
        };
        let back = |at: usize| at.saturating_sub(len).max(view.body.min(at));
        let after = Selection {
            anchor: back(self.selection.anchor),
            head: back(at),
        };
        self.replace(
            view.body..view.body + len,
            "",
            Merge::Never,
            Some(after),
            cx,
        );
    }

    fn tick_task(&mut self, _: &TickTask, _: &mut gpui::Window, cx: &mut Context<Self>) {
        self.tick(self.buffer.line_of(self.selection.head), cx);
    }

    /// Marks the task on a line as done, or not.
    pub(super) fn tick(&mut self, line: usize, cx: &mut Context<Self>) {
        if let Some(change) = self.marks().tick(line, self.selection) {
            // The caret, and the page, stay where they are.
            self.replace(
                change.range,
                &change.text,
                Merge::Never,
                Some(change.selection),
                cx,
            );
            self.reveal = None;
            let before = self.ticked_now(line);
            let mut part = Moving::at(before.map_or(0., |part| 1. - part));
            part.go(1., motion::HOVER, cx);
            self.ticked = Some(Ticked {
                line,
                version: self.version(),
                part,
                now: 0.,
            });
        }
    }

    /// How far the box on a line has changed, while it does.
    pub(super) fn ticked_now(&self, line: usize) -> Option<f32> {
        let ticked = self.ticked.as_ref()?;
        (ticked.line == line).then_some(ticked.now)
    }

    /// The same for the frame about to be drawn.
    pub(super) fn follow_tick(&mut self, window: &gpui::Window, cx: &gpui::App) {
        let version = self.version();
        if let Some(ticked) = &mut self.ticked {
            ticked.now = ticked.part.now(window, cx);
            if !ticked.part.is_moving() || ticked.version != version {
                self.ticked = None;
            }
        }
    }

    // Links.

    /// Where the link at the caret goes. Empty where there is none.
    pub fn link_address(&self) -> String {
        self.marks()
            .link_at(self.selection)
            .map_or(String::new(), |(_, address)| address.to_owned())
    }

    pub fn set_link(&mut self, address: &str, cx: &mut Context<Self>) {
        if let Some(change) = self.marks().link(self.selection, address) {
            self.make(change, Merge::Never, cx);
        }
    }

    /// The address of the link under a letter, if it is one for a browser or a
    /// mail program. A note can come from anyone, so nothing else is opened.
    pub(super) fn web_link(&self, at: usize) -> Option<String> {
        let page = self.marks();
        let (_, address) = page.link_at(Selection::caret(at))?;
        format::is_address(address).then(|| address.to_owned())
    }

    // Copying.

    /// The selected words. Without their marks in the formatted view, but
    /// notanib itself gets those too when it pastes them.
    pub(super) fn copied(&self) -> Option<ClipboardItem> {
        let range = self.selection.range();
        if range.is_empty() {
            return None;
        }
        if !self.is_formatted() {
            let text = self.buffer.slice(range).into_owned();
            return Some(ClipboardItem::new_string(text));
        }
        let page = self.marks();
        let markdown = format!("{COPIED}{}", page.markdown(range.clone()));
        Some(ClipboardItem::new_string_with_metadata(
            page.plain(range),
            markdown,
        ))
    }

    pub(super) fn paste_item(&mut self, item: &ClipboardItem, cx: &mut Context<Self>) {
        let markdown = item.metadata().and_then(|text| text.strip_prefix(COPIED));
        let Some(text) = markdown.map(str::to_owned).or_else(|| item.text()) else {
            return;
        };
        // An address over some words makes them a link.
        if self.mode == Mode::Note
            && format::is_address(&text)
            && let Some(words) = self.selected_words()
            && !format::is_address(&words)
            && self.marks().kinds_over(self.selection.range()) != [Kind::Code]
            && let Some(change) = self.marks().link(self.selection, &text)
        {
            return self.make(change, Merge::Never, cx);
        }
        self.insert(&text, Merge::Never, cx);
    }

    pub(super) fn formatting(el: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        macro_rules! formats {
            ($el:expr, $($action:ident $method:ident $what:expr;)*) => {
                $el$(.on_action(cx.listener(|this, _: &$action, _, cx| this.$method($what, cx))))*
            };
        }
        formats!(el,
            Bold format Kind::Strong;
            Italic format Kind::Emphasis;
            Strikethrough format Kind::Strike;
            InlineCode format Kind::Code;
            PlainText set_block Block::Text;
            Heading1 set_block Block::Heading(1);
            Heading2 set_block Block::Heading(2);
            Heading3 set_block Block::Heading(3);
            BulletedList set_block Block::Bullets;
            NumberedList set_block Block::Numbers;
            TaskList set_block Block::Tasks;
            Quote set_block Block::Quote;
            CodeBlock set_block Block::Code;
        )
        .on_action(cx.listener(Self::new_line))
        .on_action(cx.listener(Self::indent))
        .on_action(cx.listener(Self::outdent))
        .on_action(cx.listener(Self::tick_task))
    }
}
