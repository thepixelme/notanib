//! Writing and formatting: what the keys, the menu and the formatting bar do to
//! the note. What each of them means in Markdown is worked out in the core.

use super::Drawn;
use super::element::Frame;
use super::picture::PictureSource;
use super::{
    AlignCenter, AlignLeft, AlignRight, Bold, BulletedList, Capitalize, CautionBox, CodeBlock,
    ColumnAfter, ColumnBefore, DeleteColumn, DeleteRow, DeleteTable, Editor, EditorEvent, Heading1,
    Heading2, Heading3, Highlight, ImportantBox, Indent, InlineCode, InsertDate, InsertFootnote,
    InsertLine, InsertTable, Italic, Lowercase, Mode, NewLine, NoteBox, NumberedList, Outdent,
    PlainText, Quote, RowAbove, RowBelow, Strikethrough, Subscript, Superscript, TaskList,
    TickTask, Ticked, TipBox, Underline, Uppercase, WarningBox,
};
use crate::clipboard;
use crate::config::Pasting;
use crate::dates;
use crate::formats::Formats;
use crate::motion::{self, Moving};
use crate::workspace::is_picture;
use gpui::{ClipboardEntry, ClipboardItem, Context, Div, Pixels, Point, Stateful, prelude::*};
use notanib_core::case::Case;
use notanib_core::format::{self, Block, Change};
use notanib_core::formatted::{LineKind, Mark, Page};
use notanib_core::markdown::{Align, BoxKind, Kind, Picture};
use notanib_core::table::TableEdit;
use notanib_core::templates::DATE;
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
    pub table: bool,
    /// Something is selected.
    pub selected: bool,
}

/// The pictures that were copied, if that is all there is: words that come with a
/// picture of themselves are words.
fn pictures_in(item: &ClipboardItem) -> Option<Vec<PictureSource>> {
    let files = item.entries().iter().find_map(|entry| match entry {
        ClipboardEntry::ExternalPaths(files) => Some(files.paths()),
        _ => None,
    });
    if let Some(files) = files.filter(|files| files.iter().any(|file| is_picture(file))) {
        return Some(files.iter().cloned().map(PictureSource::File).collect());
    }
    if item.text().is_some_and(|text| !text.is_empty()) {
        return None;
    }
    item.entries().iter().find_map(|entry| match entry {
        ClipboardEntry::Image(image) => {
            let copied = PictureSource::Copied(image.bytes.clone(), image.format.extension());
            Some(vec![copied])
        }
        _ => None,
    })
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
            fields: self.template,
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

    pub(super) fn selection_settled(&self, selection: Selection) -> Selection {
        Selection {
            anchor: self.settled(selection.anchor),
            head: self.settled(selection.head),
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
            table: page.is_in_table(self.selection.head),
            selected: !self.selection.range().is_empty(),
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
        if self.is_past() {
            return;
        }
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
        if self.is_past() {
            return range.start..range.start;
        }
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
            // Only HTML has these, with one mark before and another after.
            Kind::Underline => return self.put_tags("u", cx),
            Kind::Highlight => return self.put_tags("mark", cx),
            Kind::Raised => return self.put_tags("sup", cx),
            Kind::Lowered => return self.put_tags("sub", cx),
            Kind::Keys => return self.put_tags("kbd", cx),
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

    fn put_tags(&mut self, name: &str, cx: &mut Context<Self>) {
        let at = self.selection.head;
        let after = Selection::caret(at + name.len() + 2);
        let tags = format!("<{name}></{name}>");
        self.replace(at..at, &tags, Merge::Never, Some(after), cx);
        self.restyled(cx);
    }

    pub fn set_block(&mut self, block: Block, cx: &mut Context<Self>) {
        let change = self.marks().set_block(self.selection, block);
        self.make(change, Merge::Never, cx);
    }

    pub(super) fn change_case(&mut self, case: Case, cx: &mut Context<Self>) {
        if let Some(change) = self.marks().change_case(self.selection, case) {
            self.make(change, Merge::Never, cx);
        }
    }

    // Things that are put in rather than typed.

    pub fn insert_line(&mut self, cx: &mut Context<Self>) {
        let change = self.marks().insert_rule(self.selection);
        self.make(change, Merge::Never, cx);
    }

    pub fn insert_table(&mut self, cx: &mut Context<Self>) {
        let change = self.marks().insert_table(self.selection, 3, 3);
        self.make(change, Merge::Never, cx);
    }

    pub fn insert_footnote(&mut self, cx: &mut Context<Self>) {
        if let Some(change) = self.marks().insert_footnote(self.selection) {
            self.make(change, Merge::Never, cx);
        }
    }

    /// Today's date, or in a template what will be the date.
    pub fn insert_date(&mut self, cx: &mut Context<Self>) {
        let text = if self.template {
            DATE.to_owned()
        } else {
            dates::now(Formats::get(cx).dates).date
        };
        self.insert(&text, Merge::Never, cx);
    }

    pub fn insert_picture(&mut self, name: &str, address: &str, cx: &mut Context<Self>) {
        let change = self.marks().insert_picture(self.selection, name, address);
        self.make(change, Merge::Never, cx);
    }

    pub fn edit_table(&mut self, edit: TableEdit, cx: &mut Context<Self>) {
        if let Some(change) = self.marks().edit_table(self.selection, edit) {
            self.make(change, Merge::Never, cx);
        }
    }

    pub(super) fn drop_files(
        &mut self,
        files: &gpui::ExternalPaths,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        if self.mode != Mode::Note || self.is_past() {
            return;
        }
        let place = self
            .frame
            .borrow()
            .as_ref()
            .and_then(|frame| frame.offset_at(window.mouse_position()));
        if let Some((at, _)) = place {
            let at = self.settled(self.buffer.snap(at));
            self.select(Selection::caret(at), false, window, cx);
        }
        let files = files.paths().iter().cloned();
        let pictures = files.map(PictureSource::File).collect();
        cx.emit(EditorEvent::Pictures(pictures));
    }

    fn new_line(&mut self, _: &NewLine, _: &mut gpui::Window, cx: &mut Context<Self>) {
        if !self.is_formatted() {
            return self.insert("\n", Merge::Never, cx);
        }
        let change = self.marks().new_line(self.selection);
        self.make(change, Merge::Never, cx);
    }

    fn indent(&mut self, _: &Indent, _: &mut gpui::Window, cx: &mut Context<Self>) {
        // With the Markdown showing, a tab is a tab. Over several lines it can't
        // be meant to replace them.
        let lines = self.selection.range();
        let several = self.buffer.slice(lines).contains('\n');
        if !self.is_formatted() && !several {
            return self.insert("\t", Merge::Typing, cx);
        }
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
        if let Some(drawn) = &mut self.drawn {
            drawn.now = drawn.part.now(window, cx);
            if !drawn.part.is_moving() || drawn.version != version {
                self.drawn = None;
            }
        }
    }

    /// Lets a line across the page or a table that an edit just made be drawn, and
    /// not only be there.
    pub(super) fn draw_new(
        &mut self,
        edit: &notanib_core::Edit,
        (rules, tables): (usize, usize),
        cx: &mut Context<Self>,
    ) {
        if !self.is_formatted() {
            return;
        }
        let new = edit.range.start..edit.range.start + edit.new_len;
        let made = |range: &Range<usize>| range.start <= new.end && range.end >= new.start;
        let found = &self.highlights;
        let start = if found.rules.len() == rules + 1 {
            found.rules.iter().find(|rule| made(rule)).cloned()
        } else if found.tables.len() == tables + 1 {
            let tables = found.tables.iter().map(|table| &table.range);
            tables.into_iter().find(|table| made(table)).cloned()
        } else {
            None
        };
        if let Some(start) = start {
            let mut part = Moving::at(0.);
            part.go(1., motion::MARK, cx);
            self.drawn = Some(Drawn {
                line: self.buffer.line_of(self.buffer.snap(start.start)),
                version: self.version(),
                part,
                now: 0.,
            });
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
        let picture = self.picture_on(self.buffer.line_of(at));
        let (_, address) = page
            .link_at(Selection::caret(at))
            .or_else(|| picture.map(|it| (it.range.clone(), it.address.as_str())))?;
        format::is_address(address).then(|| address.to_owned())
    }

    /// The picture that a line consists of.
    pub(super) fn picture_on(&self, line: usize) -> Option<&Picture> {
        match self.marks().line(line).kind {
            LineKind::Picture(ix) => self.highlights.pictures.get(ix),
            _ => None,
        }
    }

    /// From the number in the text to its footnote, and from there back.
    pub(super) fn other_end(&self, frame: &Frame, position: Point<Pixels>) -> Option<usize> {
        let marks = &self.highlights;
        if let Some(line) = frame.marks_at(position)
            && let Mark::Note(number) = self.marks().line(line).mark
        {
            let note = marks.notes.iter().find(|note| note.number == number)?;
            let mut references = marks.references.iter();
            let reference = references.find(|it| it.name == note.name)?;
            return Some(self.settled(reference.range.end));
        }
        let at = self.buffer.snap(frame.character_at(position)?);
        let reference = marks.references.iter().find(|it| it.range.contains(&at))?;
        let note = marks.notes.iter().find(|it| it.name == reference.name)?;
        Some(self.settled(note.range.end))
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

    pub(super) fn paste_item(
        &mut self,
        item: &ClipboardItem,
        how: Pasting,
        cx: &mut Context<Self>,
    ) {
        if self.mode == Mode::Note
            && let Some(pictures) = pictures_in(item)
        {
            return cx.emit(EditorEvent::Pictures(pictures));
        }
        let formatted = || {
            let ours = item.metadata().and_then(|text| text.strip_prefix(COPIED));
            ours.map(str::to_owned).or_else(clipboard::formatted)
        };
        let matched = self.mode == Mode::Note && how == Pasting::MatchStyle;
        let markdown = matched.then(formatted).flatten();
        let Some(text) = markdown.or_else(|| item.text()) else {
            return;
        };
        // An address over some words makes them a link.
        if self.is_formatted()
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

    pub(super) fn formatting(
        el: Stateful<Div>,
        in_table: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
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
            Underline format Kind::Underline;
            Highlight format Kind::Highlight;
            Uppercase change_case Case::Upper;
            Lowercase change_case Case::Lower;
            Capitalize change_case Case::Capitalized;
            Superscript format Kind::Raised;
            Subscript format Kind::Lowered;
            PlainText set_block Block::Text;
            Heading1 set_block Block::Heading(1);
            Heading2 set_block Block::Heading(2);
            Heading3 set_block Block::Heading(3);
            BulletedList set_block Block::Bullets;
            NumberedList set_block Block::Numbers;
            TaskList set_block Block::Tasks;
            Quote set_block Block::Quote;
            CodeBlock set_block Block::Code;
            NoteBox set_block Block::Box(BoxKind::Note);
            TipBox set_block Block::Box(BoxKind::Tip);
            ImportantBox set_block Block::Box(BoxKind::Important);
            WarningBox set_block Block::Box(BoxKind::Warning);
            CautionBox set_block Block::Box(BoxKind::Caution);
        )
        .on_action(cx.listener(|this, _: &InsertLine, _, cx| this.insert_line(cx)))
        .on_action(cx.listener(|this, _: &InsertTable, _, cx| this.insert_table(cx)))
        .on_action(cx.listener(|this, _: &InsertDate, _, cx| this.insert_date(cx)))
        .on_action(cx.listener(|this, _: &InsertFootnote, _, cx| this.insert_footnote(cx)))
        // Elsewhere the menu shows that there is no table for them.
        .when(in_table, |el| {
            formats!(el,
                RowAbove edit_table TableEdit::RowAbove;
                RowBelow edit_table TableEdit::RowBelow;
                ColumnBefore edit_table TableEdit::ColumnBefore;
                ColumnAfter edit_table TableEdit::ColumnAfter;
                AlignLeft edit_table TableEdit::Align(Align::Left);
                AlignCenter edit_table TableEdit::Align(Align::Center);
                AlignRight edit_table TableEdit::Align(Align::Right);
                DeleteRow edit_table TableEdit::DeleteRow;
                DeleteColumn edit_table TableEdit::DeleteColumn;
                DeleteTable edit_table TableEdit::DeleteTable;
            )
        })
        .on_action(cx.listener(Self::new_line))
        .on_action(cx.listener(Self::indent))
        .on_action(cx.listener(Self::outdent))
        .on_action(cx.listener(Self::tick_task))
    }
}
