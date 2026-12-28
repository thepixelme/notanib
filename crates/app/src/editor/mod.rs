//! The writing surface: a view over a `Buffer` that turns keys, clicks and
//! input methods into edits. It knows nothing about files.

mod element;
mod input;
mod layout;
mod part;
#[cfg(test)]
mod tests;

use crate::config::Typography;
use crate::theme::Theme;
pub use element::Page;
use element::{EditorElement, Frame, Shaper};
use gpui::{
    App, ClipboardItem, Context, CursorStyle, EventEmitter, FocusHandle, Focusable, MouseDownEvent,
    Pixels, Point, Render, Role, SharedString, Subscription, Task, Window, accesskit, actions, div,
    prelude::*, px, size,
};
use layout::Line;
use notanib_core::markdown::{self, Highlights};
use notanib_core::{Buffer, Edit, Merge, Rope, Selection};
use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;

actions!(
    editor,
    [
        MoveLeft,
        MoveRight,
        MoveUp,
        MoveDown,
        MoveWordLeft,
        MoveWordRight,
        MoveToRowStart,
        MoveToRowEnd,
        MoveToStart,
        MoveToEnd,
        PageUp,
        PageDown,
        SelectLeft,
        SelectRight,
        SelectUp,
        SelectDown,
        SelectWordLeft,
        SelectWordRight,
        SelectToRowStart,
        SelectToRowEnd,
        SelectToStart,
        SelectToEnd,
        SelectPageUp,
        SelectPageDown,
        SelectAll,
        Backspace,
        Delete,
        DeleteWordLeft,
        DeleteWordRight,
        DeleteToRowStart,
        DeleteToRowEnd,
        NewLine,
        Indent,
        Undo,
        Redo,
        Cut,
        Copy,
        Paste,
    ]
);

/// Notes up to this size are parsed on every keystroke. Larger ones are parsed
/// in the background while the old styles move along with the text.
const PARSE_NOW: usize = 128 * 1024;
const BLINK: Duration = Duration::from_millis(530);
/// Then the caret stays lit, so an idle window draws nothing.
const BLINKS: u32 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// A whole note: Markdown, wrapping, scrolling.
    Note,
    /// One plain line, for a name.
    Field,
}

pub enum EditorEvent {
    Edited,
}

/// The top of the view: a line, and how far down that line the view starts.
/// Heights of lines never shown aren't known, so there is no document height.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Scroll {
    pub line: usize,
    pub offset: Pixels,
}

struct Drag {
    /// What the first click selected. Dragging never shrinks below it.
    origin: Range<usize>,
    clicks: usize,
    position: Point<Pixels>,
}

/// Why the caret has to be in view.
#[derive(Clone, Copy, PartialEq)]
enum Reveal {
    Moved,
    Typed,
}

#[derive(Clone, Copy)]
enum Motion {
    Left,
    Right,
    WordLeft,
    WordRight,
    Rows(i32),
    Page(i32),
    RowStart,
    RowEnd,
    Start,
    End,
}

pub struct Editor {
    buffer: Buffer,
    selection: Selection,
    /// The caret sits at the end of a wrapped row, not the start of the next.
    upstream: bool,
    /// The column that up and down try to keep.
    goal: Option<Pixels>,
    marked: Option<Range<usize>>,
    highlights: Highlights,
    parsing: Option<Task<()>>,
    mode: Mode,
    placeholder: SharedString,
    label: SharedString,
    scroll: Scroll,
    /// Above the first line, in the last frame.
    top_margin: Pixels,
    reveal: Option<Reveal>,
    /// The caret's lower edge in the last frame, from the top of the view.
    caret_bottom: Option<Pixels>,
    scrollbar_shown: bool,
    scrollbar_timer: Option<Task<()>>,
    caret_shown: bool,
    blink: Option<Task<()>>,
    drag: Option<Drag>,
    frame: Rc<RefCell<Option<Rc<Frame>>>>,
    focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<EditorEvent> for Editor {}

impl Focusable for Editor {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Editor {
    pub fn note(text: Rope, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut editor = Self::new(Buffer::new(text), Mode::Note, window, cx);
        editor.scroll.offset = px(-f32::MAX);
        editor.label = "Note".into();
        editor.parse(cx);
        editor
    }

    pub fn field(text: &str, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut editor = Self::new(Buffer::new(Rope::from(text)), Mode::Field, window, cx);
        editor.label = "Name".into();
        editor.selection = Selection {
            anchor: 0,
            head: text.len(),
        };
        editor
    }

    fn new(buffer: Buffer, mode: Mode, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle().tab_stop(true);
        let subscriptions = vec![
            cx.on_focus(&focus, window, |this, _, cx| this.show_caret(cx)),
            cx.on_blur(&focus, window, |this, _, cx| {
                this.blink = None;
                cx.notify();
            }),
            cx.observe_window_activation(window, |this, _, cx| this.show_caret(cx)),
        ];
        Self {
            buffer,
            selection: Selection::default(),
            upstream: false,
            goal: None,
            marked: None,
            highlights: Highlights::default(),
            parsing: None,
            mode,
            placeholder: SharedString::default(),
            label: SharedString::default(),
            scroll: Scroll::default(),
            top_margin: px(0.),
            reveal: None,
            caret_bottom: None,
            scrollbar_shown: false,
            scrollbar_timer: None,
            caret_shown: true,
            blink: None,
            drag: None,
            frame: Rc::default(),
            focus,
            _subscriptions: subscriptions,
        }
    }

    pub fn set_placeholder(&mut self, text: impl Into<SharedString>) {
        self.placeholder = text.into();
    }

    pub fn text(&self) -> &Rope {
        self.buffer.rope()
    }

    pub fn version(&self) -> u64 {
        self.buffer.version()
    }

    /// Where the writer is, for coming back to a note.
    pub fn place(&self) -> (Selection, Scroll) {
        (self.selection, self.scroll)
    }

    pub fn restore_place(&mut self, (selection, scroll): (Selection, Scroll)) {
        // The file may have changed since.
        self.selection = Selection {
            anchor: self.buffer.snap(selection.anchor),
            head: self.buffer.snap(selection.head),
        };
        if scroll.line < self.buffer.line_count() {
            self.scroll = scroll;
        }
    }

    /// Takes text from disk as one edit that undo can reverse.
    pub fn reload(&mut self, text: &Rope, cx: &mut Context<Self>) {
        self.marked = None;
        let top = self.buffer.line_start(self.scroll.line);
        if let Some(edit) = self.buffer.set_text(text, self.selection) {
            self.selection = Selection {
                anchor: edit.map(self.selection.anchor),
                head: edit.map(self.selection.head),
            };
            // Keep the text on screen still when a change lands above it.
            self.scroll.line = self.buffer.line_of(edit.map(top));
            self.edited(&edit, cx);
        }
    }

    // Editing.

    fn replace(
        &mut self,
        range: Range<usize>,
        text: &str,
        merge: Merge,
        after: Option<Selection>,
        cx: &mut Context<Self>,
    ) {
        if range.is_empty() && text.is_empty() {
            return;
        }
        let after = after.unwrap_or(Selection::caret(range.start + text.len()));
        let edit = self
            .buffer
            .replace(range, text, merge, self.selection, after);
        self.selection = after;
        self.edited(&edit, cx);
        self.reveal(cx);
        self.reveal = Some(Reveal::Typed);
    }

    fn edited(&mut self, edit: &Edit, cx: &mut Context<Self>) {
        self.scroll.line = self.scroll.line.min(self.buffer.line_count() - 1);
        self.goal = None;
        self.upstream = false;
        // What was under the mouse has moved.
        self.drag = None;
        self.highlights.apply(edit);
        self.parse(cx);
        cx.emit(EditorEvent::Edited);
        cx.notify();
    }

    fn parse(&mut self, cx: &mut Context<Self>) {
        if self.mode == Mode::Field {
            return;
        }
        if self.buffer.len() <= PARSE_NOW {
            self.parsing = None;
            self.highlights = markdown::highlight(&self.buffer.slice(0..self.buffer.len()));
            return;
        }
        if self.parsing.is_some() {
            // It looks again when it finishes.
            return;
        }
        let text = self.buffer.rope().clone();
        let version = self.buffer.version();
        let parse = cx.background_spawn(async move { markdown::highlight(&text.to_string()) });
        self.parsing = Some(cx.spawn(async move |this, cx| {
            let highlights = parse.await;
            this.update(cx, |this, cx| {
                this.parsing = None;
                if this.buffer.version() == version {
                    this.highlights = highlights;
                    cx.notify();
                } else {
                    this.parse(cx);
                }
            })
            .ok();
        }));
    }

    fn insert(&mut self, text: &str, merge: Merge, cx: &mut Context<Self>) {
        let text = match self.mode {
            Mode::Note => self.buffer.with_note_endings(text),
            Mode::Field => text.replace(['\r', '\n'], " "),
        };
        self.replace(self.selection.range(), &text, merge, None, cx);
    }

    fn delete_to(&mut self, motion: Motion, window: &mut Window, cx: &mut Context<Self>) {
        let (range, merge) = if self.selection.is_empty() {
            let (to, _) = self.target(motion, window, cx);
            let at = self.selection.head;
            (at.min(to)..at.max(to), Merge::Deleting)
        } else {
            (self.selection.range(), Merge::Never)
        };
        self.replace(range, "", merge, None, cx);
    }

    fn undo(&mut self, _: &Undo, window: &mut Window, cx: &mut Context<Self>) {
        let step = self.buffer.undo();
        self.travel(step, window, cx);
    }

    fn redo(&mut self, _: &Redo, window: &mut Window, cx: &mut Context<Self>) {
        let step = self.buffer.redo();
        self.travel(step, window, cx);
    }

    fn travel(
        &mut self,
        step: Option<(Edit, Selection)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some((edit, selection)) = step {
            self.marked = None;
            self.selection = selection;
            self.edited(&edit, cx);
            self.reveal(cx);
            window.notify_text_input_changed(&self.focus);
        }
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        let range = self.selection.range();
        if !range.is_empty() {
            let text = self.buffer.slice(range).into_owned();
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        if !self.selection.is_empty() {
            self.copy(&Copy, window, cx);
            self.replace(self.selection.range(), "", Merge::Never, None, cx);
        }
    }

    fn paste(&mut self, _: &Paste, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.insert(&text, Merge::Never, cx);
        }
    }

    // Moving.

    /// Shapes a line that may be off screen, as the last frame would have.
    fn line(&self, number: usize, window: &Window, cx: &App) -> Rc<Line> {
        let frame = self.frame.borrow();
        let view = frame
            .as_ref()
            .map_or(size(px(800.), px(600.)), |f| f.bounds.size);
        Shaper::new(self, view, window, cx).line(self, number, window)
    }

    fn target(&self, motion: Motion, window: &Window, cx: &App) -> (usize, bool) {
        let at = self.selection.head;
        let buffer = &self.buffer;
        let offset = match motion {
            Motion::Left => buffer.previous_grapheme(at),
            Motion::Right => buffer.next_grapheme(at),
            Motion::WordLeft => buffer.previous_word_start(at),
            Motion::WordRight if cfg!(target_os = "windows") => buffer.next_word_start(at),
            Motion::WordRight => buffer.next_word_end(at),
            Motion::Start => 0,
            Motion::End => buffer.len(),
            Motion::RowStart | Motion::RowEnd => {
                let line = self.line(buffer.line_of(at), window, cx);
                let row = line.row_of(at, self.upstream);
                let range = &line.rows[row].range;
                return if matches!(motion, Motion::RowStart) {
                    (line.start + range.start, false)
                } else {
                    (line.start + range.end, row + 1 < line.rows.len())
                };
            }
            Motion::Rows(rows) => return self.move_rows(rows, window, cx),
            Motion::Page(pages) => {
                let rows = self.frame.borrow().as_ref().map_or(20, |frame| {
                    (frame.bounds.size.height / frame.line_height) as i32 - 3
                });
                return self.move_rows(pages * rows.max(1), window, cx);
            }
        };
        (offset, false)
    }

    fn move_rows(&self, rows: i32, window: &Window, cx: &App) -> (usize, bool) {
        let at = self.selection.head;
        let mut line = self.line(self.buffer.line_of(at), window, cx);
        let mut row = line.row_of(at, self.upstream);
        let x = self.goal.unwrap_or_else(|| line.x_of(at, row));
        for _ in 0..rows.unsigned_abs() {
            if rows < 0 {
                if row > 0 {
                    row -= 1;
                } else if line.number > 0 {
                    line = self.line(line.number - 1, window, cx);
                    row = line.rows.len() - 1;
                } else {
                    return (0, false);
                }
            } else if row + 1 < line.rows.len() {
                row += 1;
            } else if line.number + 1 < self.buffer.line_count() {
                line = self.line(line.number + 1, window, cx);
                row = 0;
            } else {
                return (self.buffer.len(), false);
            }
        }
        line.offset_at(row, x)
    }

    fn go(&mut self, motion: Motion, select: bool, window: &mut Window, cx: &mut Context<Self>) {
        let range = self.selection.range();
        let vertical = matches!(motion, Motion::Rows(_) | Motion::Page(_));
        // An arrow key leaves a selection by its edge.
        let edge = match motion {
            Motion::Left if !select && !range.is_empty() => Some(range.start),
            Motion::Right if !select && !range.is_empty() => Some(range.end),
            _ => None,
        };
        let goal = vertical.then(|| {
            self.goal.unwrap_or_else(|| {
                let at = self.selection.head;
                let line = self.line(self.buffer.line_of(at), window, cx);
                line.x_of(at, line.row_of(at, self.upstream))
            })
        });
        let (head, upstream) = match edge {
            Some(edge) => (edge, false),
            None => self.target(motion, window, cx),
        };
        let anchor = if select { self.selection.anchor } else { head };
        self.select(Selection { anchor, head }, upstream, window, cx);
        self.goal = goal;
        self.reveal(cx);
    }

    fn select(
        &mut self,
        selection: Selection,
        upstream: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.selection != selection {
            self.buffer.seal();
        }
        self.selection = selection;
        self.upstream = upstream;
        self.goal = None;
        self.marked = None;
        window.notify_text_selection_changed(&self.focus);
        self.show_caret(cx);
    }

    fn select_all(&mut self, _: &SelectAll, window: &mut Window, cx: &mut Context<Self>) {
        let all = Selection {
            anchor: 0,
            head: self.buffer.len(),
        };
        self.select(all, false, window, cx);
    }

    /// Moves the caret or the selection where a screen reader asks.
    fn select_for_reader(
        &mut self,
        selection: &accesskit::TextSelection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(frame) = self.frame.borrow().clone() else {
            return;
        };
        let place = |at| {
            let (offset, upstream) = frame.offset_of(at)?;
            // The text may have changed since that frame was drawn.
            Some((self.buffer.snap(offset), upstream))
        };
        if let (Some((anchor, _)), Some((head, upstream))) =
            (place(&selection.anchor), place(&selection.focus))
        {
            self.select(Selection { anchor, head }, upstream, window, cx);
            self.reveal(cx);
        }
    }

    // The mouse.

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let Some(frame) = self.frame.borrow().clone() else {
            return;
        };
        let Some((offset, upstream)) = frame.offset_at(event.position) else {
            return;
        };
        // The text may have changed since that frame was drawn.
        let offset = self.buffer.snap(offset);
        if event.modifiers.shift {
            let anchor = self.selection.anchor;
            self.select(
                Selection {
                    anchor,
                    head: offset,
                },
                upstream,
                window,
                cx,
            );
            self.drag = Some(Drag {
                origin: anchor..anchor,
                clicks: 1,
                position: event.position,
            });
            return;
        }
        let clicks = (event.click_count.max(1) - 1) % 3 + 1;
        let origin = self.unit(clicks, offset, event.position, &frame);
        self.select(
            Selection {
                anchor: origin.start,
                head: origin.end,
            },
            upstream && clicks == 1,
            window,
            cx,
        );
        self.drag = Some(Drag {
            origin,
            clicks,
            position: event.position,
        });
    }

    /// What a click selects: nothing, a word, or a line.
    fn unit(
        &self,
        clicks: usize,
        offset: usize,
        position: Point<Pixels>,
        frame: &Frame,
    ) -> Range<usize> {
        match clicks {
            1 => offset..offset,
            2 => {
                let at = frame.character_at(position).unwrap_or(offset);
                self.buffer.word_at(self.buffer.snap(at))
            }
            _ => self.buffer.full_line(self.buffer.line_of(offset)),
        }
    }

    fn mouse_drag(&mut self, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(frame) = self.frame.borrow().clone() else {
            return;
        };
        let Some(drag) = &mut self.drag else {
            return;
        };
        drag.position = position;
        let (clicks, origin) = (drag.clicks, drag.origin.clone());
        let Some((offset, upstream)) = frame.offset_at(position) else {
            return;
        };
        let offset = self.buffer.snap(offset);
        let unit = self.unit(clicks, offset, position, &frame);
        let selection = if unit.start < origin.start {
            Selection {
                anchor: origin.end,
                head: unit.start,
            }
        } else {
            Selection {
                anchor: origin.start,
                head: unit.end.max(origin.end),
            }
        };
        self.select(selection, upstream && clicks == 1, window, cx);
    }

    // Scrolling.

    fn reveal(&mut self, cx: &mut Context<Self>) {
        self.reveal = Some(Reveal::Moved);
        self.show_caret(cx);
    }

    fn scroll_by(&mut self, distance: Pixels, cx: &mut Context<Self>) {
        self.scroll.offset += distance;
        self.reveal = None;
        self.scrollbar_shown = true;
        self.scrollbar_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            this.update(cx, |this, cx| {
                this.scrollbar_shown = false;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// Settles where the view starts before a frame: scrolls while a drag is
    /// past the edge, brings the caret into view, and stops at the ends.
    fn place_scroll(&mut self, shaper: &Shaper, view: Pixels, window: &mut Window) {
        if self.mode == Mode::Field {
            self.scroll = Scroll::default();
            return;
        }
        self.scroll_while_dragging(window);
        let height = |this: &Self, line: usize| {
            this.line_height(line, shaper, window) // shaped once a frame, then cached
        };
        // A note at its top stays there when the window, and so the margin, grows.
        if self.scroll.line == 0 && self.scroll.offset <= -self.top_margin {
            self.scroll.offset = px(-1e6);
        }
        self.top_margin = shaper.top_margin;
        self.scroll = self.settle(self.scroll, shaper.top_margin, &height);

        if let Some(reveal) = self.reveal.take() {
            let number = self.buffer.line_of(self.selection.head);
            let line = shaper.line(self, number, window);
            let row = line.row_of(self.selection.head, self.upstream);
            let top = line.top_of(row);
            let bottom = top + line.row_height;
            let room = shaper.line_height.min(view / 4.);
            // Typing keeps out of the bottom quarter, so there is paper below
            // the words. If the caret is already there, it stays where it is
            // and the text moves up, a row at a time. Nothing jumps.
            let below = match (reveal, self.caret_bottom) {
                (Reveal::Typed, Some(was)) => (view - was.max(view * 0.75)).max(room),
                (Reveal::Typed, None) => view / 4.,
                (Reveal::Moved, _) => room,
            };
            // The highest and lowest starts that keep the caret in view.
            let latest = Scroll {
                line: number,
                offset: top - room - element::TOP_STRIP,
            };
            let earliest = Scroll {
                line: number,
                offset: bottom + below - view,
            };
            let latest = self.settle(latest, shaper.top_margin, &height);
            let earliest = self.settle(earliest, shaper.top_margin, &height);
            let position = |scroll: Scroll| (scroll.line, scroll.offset);
            if position(self.scroll) > position(latest) {
                self.scroll = latest;
            } else if position(self.scroll) < position(earliest) {
                self.scroll = earliest;
            }
        }

        // Let the last line rise to the middle of the view and no further.
        let last = self.buffer.line_count() - 1;
        let end = Scroll {
            line: last,
            offset: height(self, last) - view / 2.,
        };
        let fits = last < (view / (shaper.line_height * element::BLOCK_SCALE)) as usize && {
            let total: Pixels = (0..=last)
                .map(|line| height(self, line))
                .fold(px(0.), |a, b| a + b);
            total + shaper.top_margin * 2. <= view
        };
        let end = if fits {
            Scroll {
                line: 0,
                offset: -shaper.top_margin,
            }
        } else {
            self.settle(end, shaper.top_margin, &height)
        };
        if (self.scroll.line, self.scroll.offset) > (end.line, end.offset) {
            self.scroll = end;
        }
    }

    fn line_height(&self, line: usize, shaper: &Shaper, window: &Window) -> Pixels {
        shaper.line(self, line, window).height()
    }

    /// Rewrites a position so its offset falls inside its line.
    fn settle(
        &self,
        mut scroll: Scroll,
        top_margin: Pixels,
        height: &impl Fn(&Self, usize) -> Pixels,
    ) -> Scroll {
        let last = self.buffer.line_count() - 1;
        while scroll.offset < px(0.) && scroll.line > 0 {
            scroll.line -= 1;
            scroll.offset += height(self, scroll.line);
        }
        if scroll.line == 0 {
            scroll.offset = scroll.offset.max(-top_margin);
        }
        while scroll.line < last && scroll.offset > px(0.) {
            let height = height(self, scroll.line);
            if scroll.offset < height {
                break;
            }
            scroll.offset -= height;
            scroll.line += 1;
        }
        scroll
    }

    fn scroll_while_dragging(&mut self, window: &mut Window) {
        let (Some(drag), Some(frame)) = (&self.drag, self.frame.borrow().clone()) else {
            return;
        };
        let position = drag.position;
        let past = if position.y < frame.bounds.top() {
            position.y - frame.bounds.top()
        } else if position.y > frame.bounds.bottom() {
            position.y - frame.bounds.bottom()
        } else {
            return;
        };
        self.scroll.offset += (past / 4.).clamp(px(-40.), px(40.));
        // Extend the selection once this frame's new lines are on screen.
        let this = window.current_view();
        window.on_next_frame(move |window, cx| {
            window.refresh();
            cx.notify(this);
        });
    }

    // The caret.

    fn show_caret(&mut self, cx: &mut Context<Self>) {
        self.caret_shown = true;
        self.blink = Some(cx.spawn(async move |this, cx| {
            for _ in 0..BLINKS * 2 {
                cx.background_executor().timer(BLINK).await;
                let alive = this.update(cx, |this, cx| {
                    this.caret_shown = !this.caret_shown;
                    cx.notify();
                });
                if alive.is_err() {
                    return;
                }
            }
        }));
        cx.notify();
    }
}

impl Render for Editor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        /// Binds an action to a movement, and its twin that selects.
        macro_rules! motions {
            ($el:expr, $($go:ident $select:ident $motion:expr;)*) => {
                $el$(
                    .on_action(cx.listener(|this, _: &$go, window, cx| {
                        this.go($motion, false, window, cx)
                    }))
                    .on_action(cx.listener(|this, _: &$select, window, cx| {
                        this.go($motion, true, window, cx)
                    }))
                )*
            };
        }
        macro_rules! deletions {
            ($el:expr, $($action:ident $motion:expr;)*) => {
                $el$(.on_action(cx.listener(|this, _: &$action, window, cx| {
                    this.delete_to($motion, window, cx)
                })))*
            };
        }
        // Dragging past an edge scrolls on every frame, so keep extending.
        if let Some(drag) = &self.drag {
            let position = drag.position;
            self.mouse_drag(position, window, cx);
        }
        let this = cx.weak_entity();
        let note = self.mode == Mode::Note;
        let frame = self.frame.clone();
        let (selection, upstream) = (self.selection, self.upstream);
        let scale = window.scale_factor();
        let el = div()
            .id("editor")
            .key_context(if note { "Editor" } else { "Editor Field" })
            .track_focus(&self.focus)
            .role(if note {
                Role::MultilineTextInput
            } else {
                Role::TextInput
            })
            .aria_label(self.label.clone())
            .a11y_synthetic_children(move |builder| {
                if let Some(frame) = &*frame.borrow() {
                    element::describe(frame, scale, selection, upstream, builder);
                }
            })
            .on_a11y_action(
                accesskit::Action::SetTextSelection,
                move |data, window, cx| {
                    if let Some(accesskit::ActionData::SetTextSelection(selection)) = data {
                        this.update(cx, |this, cx| this.select_for_reader(selection, window, cx))
                            .ok();
                    }
                },
            )
            .cursor(CursorStyle::IBeam)
            .size_full()
            .text_color(Theme::get(cx).ink);
        let el = motions!(el,
            MoveLeft SelectLeft Motion::Left;
            MoveRight SelectRight Motion::Right;
            MoveWordLeft SelectWordLeft Motion::WordLeft;
            MoveWordRight SelectWordRight Motion::WordRight;
            MoveUp SelectUp Motion::Rows(-1);
            MoveDown SelectDown Motion::Rows(1);
            PageUp SelectPageUp Motion::Page(-1);
            PageDown SelectPageDown Motion::Page(1);
            MoveToRowStart SelectToRowStart Motion::RowStart;
            MoveToRowEnd SelectToRowEnd Motion::RowEnd;
            MoveToStart SelectToStart Motion::Start;
            MoveToEnd SelectToEnd Motion::End;
        );
        let el = deletions!(el,
            Backspace Motion::Left;
            Delete Motion::Right;
            DeleteWordLeft Motion::WordLeft;
            DeleteWordRight Motion::WordRight;
            DeleteToRowStart Motion::RowStart;
            DeleteToRowEnd Motion::RowEnd;
        );
        el.on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::undo))
            .on_action(cx.listener(Self::redo))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::paste))
            .when(note, |el| {
                el.on_action(cx.listener(|this, _: &NewLine, _, cx| {
                    this.insert("\n", Merge::Never, cx);
                }))
                .on_action(cx.listener(|this, _: &Indent, _, cx| {
                    this.insert("\t", Merge::Typing, cx);
                }))
                .line_height(Typography::get(cx).line_height)
            })
            .child(EditorElement::new(cx.entity()))
    }
}
