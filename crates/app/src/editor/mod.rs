//! The writing surface: a view over a `Buffer` that turns keys, clicks and
//! input methods into edits. It knows nothing about files.

mod element;
#[cfg(test)]
mod feel_tests;
mod find;
mod format;
#[cfg(test)]
mod formatted_tests;
mod input;
mod layout;
mod links;
mod part;
mod past;
mod picture;
pub mod print;
mod reading;
#[cfg(test)]
mod tests;

use crate::config::{Pasting, Typography};
use crate::ease::Few;
use crate::motion::{self, Moving};
use crate::theme::Theme;
use crate::workspace::ShowContextMenu;
use element::{EditorElement, Frame, Shaper};
pub use element::{Page, SLIP_EDGE};
pub use format::Styles;
use gpui::{
    App, Bounds, Context, CursorStyle, Entity, EventEmitter, FocusHandle, Focusable, Global,
    MouseDownEvent, Pixels, Point, Render, Role, ScrollDelta, ScrollEvent, SharedString,
    Subscription, Task, TouchPhase, WeakEntity, Window, accesskit, actions, div, point, prelude::*,
    px, size,
};
use layout::Line;
pub use links::Around;
use notanib_core::format::NoteLink;
use notanib_core::markdown::{self, Highlights, Kind};
use notanib_core::{Buffer, Edit, Merge, Rope, Selection};
pub use past::{Offers, Pair};
pub use picture::PictureSource;
use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;
use std::time::{Duration, Instant};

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
        MoveToLineStart,
        MoveToLineEnd,
        MoveParagraphUp,
        MoveParagraphDown,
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
        SelectToLineStart,
        SelectToLineEnd,
        SelectParagraphUp,
        SelectParagraphDown,
        SelectToStart,
        SelectToEnd,
        SelectPageUp,
        SelectPageDown,
        SelectAll,
        ScrollPageUp,
        ScrollPageDown,
        ScrollToStart,
        ScrollToEnd,
        ScrollToCaret,
        Backspace,
        Delete,
        DeleteWordLeft,
        DeleteWordRight,
        DeleteToRowStart,
        DeleteToRowEnd,
        Kill,
        Yank,
        Transpose,
        SplitLine,
        NewLine,
        Indent,
        Undo,
        Redo,
        Cut,
        Copy,
        Paste,
        PasteOther,
        Uppercase,
        Lowercase,
        Capitalize,
        Bold,
        Italic,
        Strikethrough,
        InlineCode,
        Underline,
        Highlight,
        Superscript,
        Subscript,
        PlainText,
        Heading1,
        Heading2,
        Heading3,
        BulletedList,
        NumberedList,
        TaskList,
        Quote,
        CodeBlock,
        NoteBox,
        TipBox,
        ImportantBox,
        WarningBox,
        CautionBox,
        InsertLine,
        InsertTable,
        InsertFootnote,
        InsertDate,
        RowAbove,
        RowBelow,
        ColumnBefore,
        ColumnAfter,
        AlignLeft,
        AlignCenter,
        AlignRight,
        DeleteRow,
        DeleteColumn,
        DeleteTable,
        Outdent,
        TickTask,
        OpenMenu,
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
    /// Where the words being looked for are, or which of them is selected.
    Found,
    /// The caret came among words of another style.
    Styled,
    /// These were pasted or dropped, and need a place to stay.
    Pictures(Vec<PictureSource>),
    /// The pointer came onto a link to a note, or left it.
    Pointed(Option<NoteLink>),
    /// A link to a note was pressed.
    Follow {
        link: NoteLink,
        beside: bool,
    },
    /// The page moved under the pointer.
    Scrolled,
    /// Scrolling came to another line.
    Reading,
}

/// The top of the view: a line, and how far down that line the view starts.
/// Heights of lines never shown aren't known, so there is no document height.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Scroll {
    pub line: usize,
    pub offset: Pixels,
}

#[derive(Clone)]
struct Drag {
    /// What the first click selected. Dragging never shrinks below it.
    origin: Range<usize>,
    clicks: usize,
    position: Point<Pixels>,
    /// The mouse has moved since it was pressed.
    moved: bool,
    /// When the view last scrolled because the mouse was past its edge.
    scrolled: Option<Instant>,
}

/// What the fingers on a trackpad are doing.
#[derive(Clone, Copy, PartialEq)]
enum Swipe {
    /// Scrolling, or not there. A mouse's wheel is always this.
    Free,
    /// They let go, and the page may still be coasting.
    Coasting,
    /// The writer went on to something else, last coasting at this time.
    Stopped(Instant),
}

/// Coasting sends a movement for every frame. After a gap longer than this it
/// has ended, and what comes next is new.
const COAST_GAP: Duration = Duration::from_millis(if cfg!(test) {
    // A busy computer may take long from one step of a test to the next.
    3_600_000
} else {
    100
});

/// A place in the text to hold still while the text around it is laid out anew.
#[derive(Clone, Copy)]
struct Hold {
    offset: usize,
    upstream: bool,
    /// The top of its row, from the top of the view.
    top: Pixels,
}

/// What Kill took, for Yank to give back, as in every Mac text view. It isn't
/// the clipboard.
#[derive(Default)]
struct Killed(String);

impl Global for Killed {}

/// Why the caret has to be in view.
#[derive(Clone, Copy, PartialEq)]
enum Reveal {
    Moved,
    Typed,
    /// Goes to the middle of the window, if it is out of view.
    Found,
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
    LineStart,
    LineEnd,
    Paragraph(i32),
    Start,
    End,
}

impl Motion {
    fn is_forward(self) -> bool {
        match self {
            Self::Right | Self::WordRight | Self::RowEnd | Self::LineEnd | Self::End => true,
            Self::Rows(by) | Self::Page(by) | Self::Paragraph(by) => by > 0,
            _ => false,
        }
    }

    /// Selecting this way back over where the selection began keeps what was
    /// selected, and grows the other side.
    fn grows(self) -> bool {
        !matches!(
            self,
            Self::Left | Self::Right | Self::Rows(_) | Self::Page(_)
        )
    }
}

/// A box on its way from empty to ticked, or back.
struct Ticked {
    line: usize,
    /// Of the text. After any other change the line may be another.
    version: u64,
    part: Moving,
    now: f32,
}

/// What was just made, on its way to being drawn whole.
struct Drawn {
    line: usize,
    version: u64,
    part: Moving,
    now: f32,
}

pub struct Editor {
    buffer: Buffer,
    /// The other view of the same note, on the page beside this one.
    twin: Option<WeakEntity<Editor>>,
    selection: Selection,
    /// The caret sits at the end of a wrapped row, not the start of the next.
    upstream: bool,
    /// The column that up and down try to keep.
    goal: Option<Pixels>,
    marked: Option<Range<usize>>,
    /// An input method just finished a word, and the key that did it may still
    /// be on its way to us.
    composed: Option<Task<()>>,
    /// Its menu is open.
    held: bool,
    highlights: Highlights,
    parsing: Option<Task<()>>,
    mode: Mode,
    /// It is written in a Quick Note, not on a page.
    slip: bool,
    /// There is nothing on screen but the page.
    quiet: bool,
    /// Towards the higher margin that goes with it.
    air: Moving,
    /// Where that is in the frame being drawn.
    air_now: f32,
    /// Marks are left out of what is drawn.
    formatted: bool,
    /// What the next letter will be, if that isn't up to where it lands.
    style: Option<Vec<Kind>>,
    /// What the formatting bar was last told.
    styled: Option<Styles>,
    placeholder: SharedString,
    /// Notes start from it. What they have filled in goes by its name here.
    template: bool,
    /// What it is, over its first line.
    tip: SharedString,
    label: SharedString,
    scroll: Scroll,
    /// Above the first line, in the last frame.
    top_margin: Pixels,
    reveal: Option<Reveal>,
    /// The caret's lower edge in the last frame, from the top of the view.
    caret_bottom: Option<Pixels>,
    scrollbar_shown: bool,
    /// How much of the scroll bar shows, and that in this frame.
    bar: Moving,
    bar_now: f32,
    /// The box that was ticked or cleared last, until it has changed.
    ticked: Option<Ticked>,
    /// The line across the page, or the table, that was made last.
    drawn: Option<Drawn>,
    pictures: picture::Pictures,
    scrollbar_timer: Option<Task<()>>,
    parts: Rc<part::Parts>,
    caret_shown: bool,
    blink: Option<Task<()>>,
    drag: Option<Drag>,
    /// The last drag and what it selected, for a click with Shift to go on from.
    dragged: Option<(Drag, Selection)>,
    /// How far down the scroll bar's handle the mouse holds it.
    grab: Option<Pixels>,
    swipe: Swipe,
    /// As far down as the view goes, in the last frame.
    end: Scroll,
    hold: Option<Hold>,
    /// What the last frame was laid out with: the column, the type, and
    /// whether marks were left out.
    setting: Option<(Pixels, Typography, bool)>,
    /// The note's version after a kill. Another right after adds to it.
    killed: Option<u64>,
    finding: Option<find::Find>,
    /// The notes that links lead to.
    around: Option<Around>,
    /// The link under the pointer, the one something is open about, and the one
    /// the button went down on.
    pointed: Option<NoteLink>,
    marked_link: Option<Range<usize>>,
    pressed_link: Option<NoteLink>,
    /// How strong the line is under each.
    lines: Few<Range<usize>>,
    /// Where the caret was when the page was last scrolled away from it.
    scrolled_from: Option<usize>,
    /// What was being read in the last frame.
    reading: usize,
    glide: Option<reading::Glide>,
    flash: Option<reading::Flash>,
    /// It is an earlier version, which nobody writes in.
    past: Option<past::Past>,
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

    /// Another view of the note that this one shows, in the same place of it.
    pub fn beside(other: &Entity<Self>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let it = other.read(cx);
        let (buffer, highlights, place) = (it.buffer.share(), it.highlights.clone(), it.place());
        let mut editor = Self::new(buffer, Mode::Note, window, cx);
        editor.label = "Note".into();
        editor.highlights = highlights;
        editor.selection = place.0;
        editor.scroll = place.1;
        // The other's may not be ready.
        if editor.buffer.len() > PARSE_NOW {
            editor.parse(cx);
        }
        editor
    }

    #[cfg(test)]
    pub fn is_like(&self, other: &Self) -> bool {
        let at = [self.selection.anchor, self.selection.head];
        self.text() == other.text()
            && self.version() == other.version()
            && self.highlights == other.highlights
            && at.iter().all(|at| self.buffer.snap(*at) == *at)
    }

    /// From now on, what is written in one of these is in the other at once.
    pub fn pair(one: &Entity<Self>, other: &Entity<Self>, cx: &mut App) {
        one.update(cx, |it, _| it.twin = Some(other.downgrade()));
        other.update(cx, |it, _| it.twin = Some(one.downgrade()));
    }

    /// The other view is gone.
    pub fn unpair(&mut self) {
        self.twin = None;
    }

    /// The words of a Quick Note, which is as high as they are.
    pub fn slip(text: &str, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut editor = Self::note(Rope::from(text), window, cx);
        editor.slip = true;
        editor.label = "Quick Note".into();
        editor.selection = Selection::caret(text.len());
        editor
    }

    /// How high its text is on a page this wide, up to `most`.
    pub fn height_on(&self, width: Pixels, most: Pixels, window: &Window, cx: &App) -> Pixels {
        let shaper = element::Shaper::new(self, size(width, most), window, cx);
        let mut height = px(0.);
        for line in 0..self.buffer.line_count() {
            height += self.line_height(line, &shaper, window, cx);
            if height >= most {
                return most;
            }
        }
        height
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

    /// Without a selection, after the last word.
    pub fn go_to_end(&mut self) {
        let end = self.buffer.len();
        self.selection = Selection {
            anchor: end,
            head: end,
        };
    }

    fn new(buffer: Buffer, mode: Mode, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle().tab_stop(true);
        let subscriptions = vec![
            cx.on_release(|this, cx| this.drop_pictures(cx)),
            cx.on_focus(&focus, window, |this, _, cx| this.show_caret(cx)),
            cx.on_blur(&focus, window, |this, _, cx| {
                this.blink = None;
                cx.notify();
            }),
            cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() {
                    this.look_again();
                    this.show_caret(cx);
                } else {
                    // No caret is drawn, so there is nothing to blink.
                    this.blink = None;
                    cx.notify();
                }
            }),
        ];
        Self {
            buffer,
            twin: None,
            selection: Selection::default(),
            upstream: false,
            goal: None,
            marked: None,
            composed: None,
            held: false,
            highlights: Highlights::default(),
            parsing: None,
            mode,
            slip: false,
            quiet: false,
            air: Moving::at(0.),
            air_now: 0.,
            formatted: false,
            style: None,
            styled: None,
            placeholder: SharedString::default(),
            template: false,
            tip: SharedString::default(),
            label: SharedString::default(),
            scroll: Scroll::default(),
            top_margin: px(0.),
            reveal: None,
            caret_bottom: None,
            scrollbar_shown: false,
            bar: Moving::at(0.),
            bar_now: 0.,
            ticked: None,
            drawn: None,
            pictures: picture::Pictures::default(),
            scrollbar_timer: None,
            parts: Rc::default(),
            caret_shown: true,
            blink: None,
            drag: None,
            dragged: None,
            grab: None,
            swipe: Swipe::Free,
            end: Scroll::default(),
            hold: None,
            setting: None,
            killed: None,
            finding: None,
            around: None,
            pointed: None,
            marked_link: None,
            pressed_link: None,
            lines: Few::default(),
            scrolled_from: None,
            reading: 0,
            glide: None,
            flash: None,
            past: None,
            frame: Rc::default(),
            focus,
            _subscriptions: subscriptions,
        }
    }

    pub fn set_quiet(&mut self, quiet: bool, cx: &mut Context<Self>) {
        if self.quiet != quiet {
            self.quiet = quiet;
            let air = if quiet { 1. } else { 0. };
            if self.frame.borrow().is_some() {
                self.air.go(air, motion::FOCUS, cx);
            } else {
                self.air.jump(air);
            }
            cx.notify();
        }
    }

    /// What a screen reader calls it.
    pub fn set_label(&mut self, text: impl Into<SharedString>) {
        self.label = text.into();
    }

    /// Whether it is a template, and then what a line above it says.
    pub fn set_template(&mut self, tip: Option<&'static str>, cx: &mut Context<Self>) {
        let (template, tip) = (tip.is_some(), SharedString::from(tip.unwrap_or_default()));
        if (self.template, &self.tip) == (template, &tip) {
            return;
        }
        if self.template != template {
            // Rows may break in other places.
            self.setting = None;
        }
        self.template = template;
        self.placeholder = if template {
            "Write what every new note should begin with".into()
        } else {
            SharedString::default()
        };
        self.label = if template {
            format!("Template. {tip}").into()
        } else {
            "Note".into()
        };
        self.tip = tip;
        cx.notify();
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

    pub fn selected(&self) -> Range<usize> {
        self.selection.range()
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

    /// Writes the first words of an empty note, as one edit that undo can take
    /// back, and goes to where the next ones belong.
    pub fn begin_with(&mut self, text: &str, at: usize, cx: &mut Context<Self>) {
        if self.buffer.is_empty() {
            let after = Selection::caret(at);
            self.replace(0..0, text, Merge::Never, Some(after), cx);
            self.restyled(cx);
        }
    }

    /// Has this text after a place instead of what is there, as one edit that
    /// undo can take back, and goes to `at`.
    pub fn put_after(&mut self, from: usize, text: &str, at: usize, cx: &mut Context<Self>) {
        let after = Selection::caret(at);
        let range = from..self.buffer.len();
        self.replace(range, text, Merge::Never, Some(after), cx);
        self.restyled(cx);
    }

    /// Puts text over a range as one edit that undo can take back.
    pub fn put(&mut self, range: Range<usize>, text: &str, cx: &mut Context<Self>) {
        let text = self.buffer.with_note_endings(text);
        self.buffer.seal();
        self.replace(range, &text, Merge::Never, None, cx);
        self.selection = self.selection_settled(self.selection);
        self.restyled(cx);
    }

    /// Undoes the last edit, unless there was another after `version`.
    pub fn take_back(&mut self, version: u64, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let same = self.version() == version;
        if same {
            self.undo(&Undo, window, cx);
        }
        same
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
        if range.is_empty() && text.is_empty() || self.is_past() {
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
        self.pressed_link = None;
        self.marked_link = None;
        if self.pointed.take().is_some() {
            cx.emit(EditorEvent::Pointed(None));
        }
        self.hold = None;
        self.style = None;
        let before = (self.highlights.rules.len(), self.highlights.tables.len());
        self.highlights.apply(edit);
        self.parse(cx);
        self.draw_new(edit, before, cx);
        self.found_moved(edit, cx);
        self.restyled(cx);
        if let Some(twin) = self.twin.as_ref().and_then(WeakEntity::upgrade) {
            twin.update(cx, |twin, cx| twin.follow(edit, self, cx));
        }
        cx.emit(EditorEvent::Edited);
        cx.notify();
    }

    /// The same edit was made in the other view. The writer's place in this one
    /// stays where it is in the text, and nothing on screen jumps.
    fn follow(&mut self, edit: &Edit, other: &Self, cx: &mut Context<Self>) {
        let top = self.buffer.line_start(self.scroll.line);
        self.buffer = other.buffer.share();
        self.scroll.line = self.buffer.line_of(edit.map(top));
        self.marked = self.marked.take().and_then(|marked| {
            let apart = edit.range.end <= marked.start || edit.range.start >= marked.end;
            apart.then(|| {
                let start = if edit.range.end <= marked.start {
                    marked.start - edit.range.len() + edit.new_len
                } else {
                    marked.start
                };
                start..start + marked.len()
            })
        });
        self.goal = None;
        self.upstream = false;
        self.drag = None;
        self.dragged = None;
        self.hold = None;
        self.style = None;
        let before = (self.highlights.rules.len(), self.highlights.tables.len());
        if self.buffer.len() <= PARSE_NOW {
            self.parsing = None;
            self.highlights = other.highlights.clone();
        } else {
            self.highlights.apply(edit);
            self.parse(cx);
        }
        self.selection = self.selection_settled(Selection {
            anchor: edit.map(self.selection.anchor),
            head: edit.map(self.selection.head),
        });
        self.draw_new(edit, before, cx);
        self.found_moved(edit, cx);
        self.restyled(cx);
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
                    this.restyled(cx);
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
        self.write(self.selection.range(), &text, merge, cx);
    }

    fn delete_to(&mut self, motion: Motion, window: &mut Window, cx: &mut Context<Self>) {
        let (range, merge) = if self.selection.is_empty() {
            let at = self.selection.head;
            if self.is_formatted() {
                let change = match motion {
                    Motion::Left => self.marks().backspace(at),
                    Motion::Right => self.marks().delete(at),
                    _ => None,
                };
                if let Some(change) = change {
                    return self.make(change, Merge::Never, cx);
                }
            }
            let (to, _) = self.target(motion, (at, self.upstream), window, cx);
            (at.min(to)..at.max(to), Merge::Deleting)
        } else {
            (self.selection.range(), Merge::Never)
        };
        if !range.is_empty() {
            self.write(range, "", merge, cx);
        }
    }

    /// Takes the rest of the paragraph, or its break if there is no more.
    fn kill(&mut self, _: &Kill, _: &mut Window, cx: &mut Context<Self>) {
        if self.is_past() {
            return;
        }
        let mut range = self.selection.range();
        if range.is_empty() {
            let at = range.start;
            let end = self.buffer.line_range(self.buffer.line_of(at)).end;
            range.end = self.settled(end).max(at);
            if range.is_empty() {
                range.end = if self.is_formatted() {
                    self.marks().next(at)
                } else {
                    self.buffer.next_grapheme(at)
                };
            }
        }
        if range.is_empty() {
            return;
        }
        let goes_on = self.killed == Some(self.buffer.version());
        let text = self.buffer.slice(range.clone()).into_owned();
        let killed = &mut cx.default_global::<Killed>().0;
        if !goes_on {
            killed.clear();
        }
        killed.push_str(&text);
        self.write(range, "", Merge::Deleting, cx);
        self.killed = Some(self.buffer.version());
    }

    fn yank(&mut self, _: &Yank, _: &mut Window, cx: &mut Context<Self>) {
        let text = cx.default_global::<Killed>().0.clone();
        self.insert(&text, Merge::Never, cx);
    }

    /// Swaps the characters either side of the caret, or the last two of a line.
    fn transpose(&mut self, _: &Transpose, _: &mut Window, cx: &mut Context<Self>) {
        let line = self
            .buffer
            .line_range(self.buffer.line_of(self.selection.head));
        let mut at = self.selection.head;
        if at == line.end && at > line.start {
            at = self.buffer.previous_grapheme(at);
        }
        if !self.selection.is_empty() || at == line.start {
            return;
        }
        let start = self.buffer.previous_grapheme(at);
        let end = self.buffer.next_grapheme(at);
        if self.is_formatted() && self.marks().hides_any(&(start..end)) {
            return;
        }
        let swapped = [at..end, start..at].map(|range| self.buffer.slice(range).into_owned());
        self.replace(start..end, &swapped.concat(), Merge::Never, None, cx);
    }

    /// Breaks the line after the caret.
    fn split_line(&mut self, _: &SplitLine, _: &mut Window, cx: &mut Context<Self>) {
        let start = self.selection.range().start;
        let text = self.buffer.with_note_endings("\n");
        self.write(self.selection.range(), &text, Merge::Never, cx);
        self.selection = Selection::caret(self.settled(start.min(self.buffer.len())));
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
            // It may have been made where the marks show.
            self.selection = self.selection_settled(selection);
            self.reveal(cx);
            window.notify_text_input_changed(&self.focus);
        }
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(item) = self.copied() {
            cx.write_to_clipboard(item);
        }
    }

    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        if !self.selection.is_empty() {
            self.copy(&Copy, window, cx);
            self.write(self.selection.range(), "", Merge::Never, cx);
        }
    }

    fn paste(&mut self, _: &Paste, _: &mut Window, cx: &mut Context<Self>) {
        self.paste_as(Pasting::get(cx), cx);
    }

    /// The way that isn't the writer's usual one.
    fn paste_other(&mut self, _: &PasteOther, _: &mut Window, cx: &mut Context<Self>) {
        self.paste_as(Pasting::get(cx).other(), cx);
    }

    fn paste_as(&mut self, how: Pasting, cx: &mut Context<Self>) {
        if !self.is_past()
            && let Some(item) = cx.read_from_clipboard()
        {
            self.paste_item(&item, how, cx);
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

    /// Where a motion goes from a place, and whether that is upstream of a wrap.
    fn target(
        &self,
        motion: Motion,
        (at, upstream): (usize, bool),
        window: &Window,
        cx: &App,
    ) -> (usize, bool) {
        let buffer = &self.buffer;
        let page = self.is_formatted().then(|| self.marks());
        if let Some(page) = page {
            let offset = match motion {
                Motion::Left => page.previous(at),
                Motion::Right => page.next(at),
                Motion::WordLeft => page.previous_word_start(at),
                Motion::WordRight => page.next_word_end(at),
                _ => at,
            };
            if offset != at {
                return (offset, false);
            }
        }
        let offset = match motion {
            Motion::Left => buffer.previous_grapheme(at),
            Motion::Right => buffer.next_grapheme(at),
            Motion::WordLeft => buffer.previous_word_start(at),
            Motion::WordRight if cfg!(target_os = "windows") => buffer.next_word_start(at),
            Motion::WordRight => buffer.next_word_end(at),
            Motion::LineStart => buffer.line_start(buffer.line_of(at)),
            Motion::LineEnd => buffer.line_range(buffer.line_of(at)).end,
            Motion::Paragraph(by) if by < 0 => buffer.previous_paragraph(at),
            Motion::Paragraph(_) => buffer.next_paragraph(at),
            Motion::Start => 0,
            Motion::End => buffer.len(),
            Motion::RowStart | Motion::RowEnd => {
                let line = self.line(buffer.line_of(at), window, cx);
                let row = line.row_of(at, upstream);
                let range = &line.rows[row].range;
                return if matches!(motion, Motion::RowStart) {
                    (self.settled(line.start + range.start), false)
                } else {
                    let end = self.settled(line.start + range.end);
                    (end, !line.rows[row].ends)
                };
            }
            // These need a column to keep, so `go` sees to them.
            Motion::Rows(_) | Motion::Page(_) => at,
        };
        if page.is_some()
            && let Motion::Left | Motion::Right | Motion::WordLeft | Motion::WordRight = motion
        {
            // There was nowhere to go.
            return (at, false);
        }
        (self.settled(offset), false)
    }

    /// The row a number of rows, or as many as fit in a height, from the one
    /// that holds a place. Also how far away it is, and whether the text ended
    /// before that.
    fn row_from(
        &self,
        (at, upstream): (usize, bool),
        forward: bool,
        (rows, height): (usize, Pixels),
        x: Pixels,
        window: &Window,
        cx: &App,
    ) -> (Rc<Line>, usize, Pixels, bool) {
        let mut line = self.line(self.buffer.line_of(at), window, cx);
        let mut row = line.row_of(at, upstream);
        let mut gone = px(0.);
        for _ in 0..rows {
            let (next, to, by) = if !forward {
                if line.rows[row].level > 0 {
                    (line.clone(), row - 1, line.row_height)
                } else if line.number > 0 {
                    let next = self.line(line.number - 1, window, cx);
                    let last = next.row_beside(x, false);
                    let by = line.lead + next.height() - next.top_of(last);
                    (next, last, by)
                } else {
                    return (line, row, gone, true);
                }
            } else if !line.rows[row].ends {
                (line.clone(), row + 1, line.row_height)
            } else if line.number + 1 < self.buffer.line_count() {
                let next = self.line(line.number + 1, window, cx);
                let by = line.height() - line.top_of(row) + next.lead;
                let first = next.row_beside(x, true);
                (next, first, by)
            } else {
                return (line, row, gone, true);
            };
            if gone + by > height {
                break;
            }
            (line, row, gone) = (next, to, gone + by);
        }
        (line, row, gone, false)
    }

    /// A page is what the window shows, less two rows to find your place by.
    fn page(&self) -> Pixels {
        self.frame.borrow().as_ref().map_or(px(400.), |frame| {
            let shown = frame.bounds.size.height;
            (shown - frame.line_height * 2.).max(frame.line_height)
        })
    }

    fn go(&mut self, motion: Motion, select: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_past() && !select {
            // There is no caret to go anywhere.
            let row = Typography::get(cx).line_height;
            return match motion {
                Motion::Rows(by) => self.scroll_by(row * by as f32, cx),
                Motion::Page(by) => self.turn_page(by as f32, cx),
                Motion::Start => self.scroll_to(0, px(-1e6), cx),
                Motion::End => self.scroll_to(self.buffer.line_count() - 1, px(1e6), cx),
                _ => {}
            };
        }
        let Selection { anchor, head } = self.selection;
        let range = self.selection.range();
        // Without Shift, a motion leaves a selection by the edge it goes towards.
        let leaves = !select && !range.is_empty();
        let at = match (leaves, motion.is_forward()) {
            (false, _) => head,
            (true, true) => range.end,
            (true, false) => range.start,
        };
        let from = (at, self.upstream && at == head);
        let mut goal = None;
        let (to, upstream) = match motion {
            Motion::Left | Motion::Right if leaves => (at, false),
            Motion::Rows(by) | Motion::Page(by) => {
                let kept = self.goal.filter(|_| at == head);
                let x = kept.unwrap_or_else(|| {
                    let line = self.line(self.buffer.line_of(at), window, cx);
                    line.x_of(at, line.row_of(at, from.1))
                });
                goal = Some(x);
                let forward = by > 0;
                let page = matches!(motion, Motion::Page(_));
                let (rows, height) = if page {
                    (usize::MAX, self.page())
                } else {
                    (by.unsigned_abs() as usize, Pixels::MAX)
                };
                let (mut line, mut row, gone, mut ended) =
                    self.row_from(from, forward, (rows, height), x, window, cx);
                // The lines around code have no place for the caret.
                while !ended && !page && self.passes(&line) {
                    let from = (if forward { line.end() } else { line.start }, false);
                    (line, row, _, ended) =
                        self.row_from(from, forward, (1, height), x, window, cx);
                }
                if page {
                    // The page turns under the caret, which stays where it is.
                    self.scroll.offset += if forward { gone } else { -gone };
                }
                match (ended, forward) {
                    (true, true) => (self.settled(self.buffer.len()), false),
                    (true, false) => (self.settled(0), false),
                    _ => {
                        let (to, upstream) = line.offset_at(row, x);
                        (self.settled(to), upstream)
                    }
                }
            }
            _ => self.target(motion, from, window, cx),
        };
        let crosses = (head < anchor && to > anchor) || (head > anchor && to < anchor);
        let anchor = match (select, crosses && motion.grows()) {
            (true, true) => head,
            (true, false) => anchor,
            (false, _) => to,
        };
        self.select(Selection { anchor, head: to }, upstream, window, cx);
        self.goal = goal;
        self.reveal(cx);
    }

    /// Whether the caret goes over a line and never onto it.
    fn passes(&self, line: &Line) -> bool {
        self.is_formatted()
            && self.marks().line(line.number).is_whole()
            && self.buffer.line_of(self.settled(line.start)) != line.number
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
            self.killed = None;
            self.style = None;
        }
        self.selection = selection;
        self.upstream = upstream;
        self.goal = None;
        self.marked = None;
        window.notify_text_selection_changed(&self.focus);
        self.restyled(cx);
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
        self.stop_coasting();
        let Some(frame) = self.frame.borrow().clone() else {
            return;
        };
        if let Some(bar) = frame.scrollbar {
            // Wider than it is drawn, or it would be hard to catch.
            let from = point(bar.left() - px(8.), bar.top());
            let handle = Bounds::from_corners(from, point(frame.bounds.right(), bar.bottom()));
            if handle.contains(&event.position) {
                self.grab = Some(event.position.y - bar.top());
                return;
            }
        }
        window.focus(&self.focus, cx);
        if let Some(line) = frame.task_at(event.position) {
            return self.tick(line.min(self.buffer.line_count() - 1), cx);
        }
        if event.modifiers.secondary(cx)
            && let Some(at) = frame.character_at(event.position)
            && let Some(address) = self.web_link(self.buffer.snap(at))
        {
            return cx.open_url(&address);
        }
        let link = self.note_link_at(&frame, event.position);
        if event.modifiers.secondary(cx)
            && let Some(link) = link.clone()
        {
            return cx.emit(EditorEvent::Follow { link, beside: true });
        }
        self.pressed_link = link.filter(|_| self.is_formatted() && !event.modifiers.shift);
        if event.modifiers.secondary(cx)
            && let Some(to) = self.other_end(&frame, event.position)
        {
            self.select(Selection::caret(to), false, window, cx);
            return self.reveal(cx);
        }
        let Some((offset, upstream)) = frame.offset_at(event.position) else {
            return;
        };
        // The text may have changed since that frame was drawn.
        let offset = self.settled(self.buffer.snap(offset));
        let drag = |origin, clicks| Drag {
            origin,
            clicks,
            position: event.position,
            moved: false,
            scrolled: None,
        };
        if event.modifiers.shift {
            // On from the last click if its selection is still there: by words
            // after a double-click, and never losing the first of them.
            let last = self.dragged.take();
            let (origin, clicks) = last
                .filter(|(_, selection)| *selection == self.selection)
                .map(|(drag, _)| (drag.origin, drag.clicks))
                .unwrap_or((self.selection.anchor..self.selection.anchor, 1));
            self.drag = Some(drag(origin, clicks));
            self.extend(event.position, window, cx);
            return;
        }
        let clicks = (event.click_count.max(1) - 1) % 3 + 1;
        let origin = self.unit(clicks, offset, event.position, &frame);
        let selection = Selection {
            anchor: origin.start,
            head: origin.end,
        };
        self.select(selection, upstream && clicks == 1, window, cx);
        let drag = drag(origin, clicks);
        self.dragged = Some((drag.clone(), selection));
        self.drag = Some(drag);
    }

    pub fn is_over(&self, position: Point<Pixels>) -> bool {
        let frame = self.frame.borrow();
        frame
            .as_ref()
            .is_some_and(|it| it.bounds.contains(&position))
    }

    /// Asks for the menu for what is under the pointer: the selection, or the
    /// word there, or else the place itself.
    pub fn press_right(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.stop_coasting();
        self.drag = None;
        self.grab = None;
        window.focus(&self.focus, cx);
        let Some(frame) = self.frame.borrow().clone() else {
            return;
        };
        if let Some((offset, upstream)) = frame.offset_at(position) {
            // The text may have changed since that frame was drawn.
            let offset = self.settled(self.buffer.snap(offset));
            let range = self.selection.range();
            if range.is_empty() || offset < range.start || offset > range.end {
                let word = frame.is_on_words(position);
                let word = word.then(|| self.unit(2, offset, position, &frame));
                let word = word.filter(|word| {
                    let text = self.buffer.slice(word.clone());
                    text.contains(char::is_alphanumeric)
                });
                let upstream = upstream && word.is_none();
                let word = word.unwrap_or(offset..offset);
                let selection = Selection {
                    anchor: word.start,
                    head: word.end,
                };
                self.select(selection, upstream, window, cx);
            }
        }
        let editor = cx.weak_entity();
        window.dispatch_action(Box::new(ShowContextMenu { editor, position }), cx);
    }

    /// The same menu from the keyboard, at the caret.
    fn open_menu(&mut self, _: &OpenMenu, window: &mut Window, cx: &mut Context<Self>) {
        self.stop_coasting();
        let frame = self.frame.borrow().clone();
        let place = |frame: Rc<Frame>| {
            let caret = frame.caret_bounds(self.selection.head, self.upstream);
            let caret = caret.filter(|caret| frame.bounds.contains(&caret.center()));
            // With the caret out of sight, where the text starts.
            caret.map_or(frame.bounds.origin, |caret| caret.bottom_left())
        };
        let Some(position) = frame.map(place) else {
            return;
        };
        let editor = cx.weak_entity();
        window.dispatch_action(Box::new(ShowContextMenu { editor, position }), cx);
    }

    /// Its menu has the keyboard for a while, and the selection stays as it is.
    pub fn hold(&mut self, held: bool, cx: &mut Context<Self>) {
        self.held = held;
        self.caret_shown = true;
        cx.notify();
    }

    fn has_keyboard(&self, window: &Window) -> bool {
        (self.held || self.focus.is_focused(window)) && window.is_window_active()
    }

    pub fn is_note(&self) -> bool {
        self.mode == Mode::Note
    }

    /// The mouse holds some text or the scroll bar.
    fn is_held(&self) -> bool {
        self.drag.is_some() || self.grab.is_some()
    }

    fn let_go(&mut self, cx: &mut Context<Self>) {
        self.drag = None;
        if self.grab.take().is_some() {
            self.show_scrollbar(cx);
        }
        cx.notify();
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
                let at = self.buffer.snap(at);
                if self.is_formatted() {
                    self.marks().word_at(at)
                } else {
                    self.buffer.word_at(at)
                }
            }
            _ => self.buffer.full_line(self.buffer.line_of(offset)),
        }
    }

    fn mouse_drag(&mut self, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(drag) = &mut self.drag {
            drag.moved |= drag.position != position;
        }
        self.extend(position, window, cx);
    }

    /// Selects from where the mouse was pressed to where it is.
    fn extend(&mut self, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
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
        let offset = self.settled(self.buffer.snap(offset));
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
        // The mouse can be still while the page isn't. Only a change is news.
        if self.selection != selection {
            self.select(selection, upstream && clicks == 1, window, cx);
        }
        self.dragged = self.drag.clone().map(|drag| (drag, selection));
    }

    // Scrolling.

    fn reveal(&mut self, cx: &mut Context<Self>) {
        self.reveal = Some(Reveal::Moved);
        self.hold = None;
        self.stop_coasting();
        self.show_caret(cx);
    }

    /// The writer has gone on to something else, so the page must not go on
    /// coasting away from it.
    fn stop_coasting(&mut self) {
        if self.swipe == Swipe::Coasting {
            self.swipe = Swipe::Stopped(Instant::now());
        }
    }

    /// A wheel or a trackpad moved. GPUI doesn't tell fingers from the coasting
    /// after them, but coasting is what comes once they have let go.
    fn swiped(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        if self.pointed.take().is_some() || self.marked_link.is_some() {
            cx.emit(EditorEvent::Scrolled);
        }
        match event.touch_phase {
            TouchPhase::Started => self.swipe = Swipe::Free,
            TouchPhase::Ended | TouchPhase::Cancelled => self.swipe = Swipe::Coasting,
            TouchPhase::Moved => {}
        }
        if let (Swipe::Stopped(last), ScrollDelta::Pixels(_)) = (self.swipe, event.delta) {
            let now = Instant::now();
            if now - last < COAST_GAP {
                self.swipe = Swipe::Stopped(now);
                return;
            }
            self.swipe = Swipe::Free;
        }
        let row = Typography::get(cx).line_height;
        let distance = -event.delta.pixel_delta(row).y;
        if distance == px(0.) {
            return;
        }
        match self.first_beside() {
            Some(first) => first.update(cx, |first, cx| first.scroll_by(distance, cx)),
            None => self.scroll_by(distance, cx),
        }
    }

    fn scroll_by(&mut self, distance: Pixels, cx: &mut Context<Self>) {
        self.scroll_to(self.scroll.line, self.scroll.offset + distance, cx);
    }

    fn scroll_to(&mut self, line: usize, offset: Pixels, cx: &mut Context<Self>) {
        self.scroll = Scroll { line, offset };
        self.scrolled_from = Some(self.selection.head);
        self.glide = None;
        self.reveal = None;
        self.hold = None;
        self.show_scrollbar(cx);
    }

    /// Turns the page and leaves the caret where it is, as a Mac's keys do.
    fn turn_page(&mut self, by: f32, cx: &mut Context<Self>) {
        self.swipe = Swipe::Free;
        self.scroll_by(self.page() * by, cx);
    }

    /// Puts the caret in the middle of the window.
    fn scroll_to_caret(&mut self, _: &ScrollToCaret, window: &mut Window, cx: &mut Context<Self>) {
        let at = self.selection.head;
        let line = self.line(self.buffer.line_of(at), window, cx);
        let top = line.top_of(line.row_of(at, self.upstream));
        let view = self.frame.borrow().as_ref().map(|f| f.bounds.size.height);
        let above = (view.unwrap_or_default() - line.row_height) / 2.;
        self.scroll_to(line.number, top - above, cx);
    }

    /// How far down the note the view starts, from 0 to 1.
    fn progress(&self, lines: &[(Pixels, Rc<Line>)]) -> f32 {
        let place = |scroll: Scroll, height: Option<Pixels>| {
            let bytes = self.buffer.line_range(scroll.line);
            let into = height.map_or(0., |height| (scroll.offset / height).clamp(0., 1.));
            bytes.start as f32 + (bytes.len() + 1) as f32 * into
        };
        let height = lines.first().map(|(_, line)| line.height());
        let end = place(self.end, None).max(1.);
        (place(self.scroll, height) / end).clamp(0., 1.)
    }

    fn pull_scrollbar(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let frame = self.frame.borrow().clone();
        let (Some(grab), Some(frame)) = (self.grab, frame) else {
            return;
        };
        let Some(bar) = frame.scrollbar else {
            return;
        };
        let track = element::track(frame.bounds);
        let room = (track.size.height - bar.size.height).max(px(1.));
        let progress = ((at.y - grab - track.top()) / room).clamp(0., 1.);
        if progress == 0. {
            return self.scroll_to(0, px(-1e6), cx);
        }
        if progress == 1. {
            return self.scroll_to(self.end.line, self.end.offset, cx);
        }
        let byte = self.buffer.line_start(self.end.line) as f32 * progress;
        let number = self.buffer.line_of(self.buffer.snap(byte as usize));
        let line = self.line(number, window, cx);
        let into = (byte - line.start as f32) / (line.text.len() + 1) as f32;
        self.scroll_to(number, line.height() * into.clamp(0., 1.), cx);
    }

    fn show_scrollbar(&mut self, cx: &mut Context<Self>) {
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
    fn place_scroll(&mut self, shaper: &Shaper, view: Pixels, window: &mut Window, cx: &App) {
        if self.mode == Mode::Field {
            self.scroll = Scroll::default();
            return;
        }
        self.scroll_while_dragging(window);
        let led = self.led(shaper, window, cx);
        let top_margin = shaper.top_margin + self.room_before(shaper, window, cx);
        let height = |this: &Self, line: usize| {
            this.line_height(line, shaper, window, cx) // shaped once a frame, then cached
        };
        // A note at its top stays there when the window, and so the margin, grows.
        if self.scroll.line == 0 && self.scroll.offset <= -self.top_margin {
            self.scroll.offset = px(-1e6);
        }
        self.top_margin = top_margin;
        self.hold_still(shaper, window);
        self.glide_on(shaper, view, top_margin, &height, window, cx);
        let is_led = led.is_some();
        self.scroll = self.settle(led.unwrap_or(self.scroll), top_margin, &height);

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
                (Reveal::Moved | Reveal::Found, _) => room,
            };
            // The highest and lowest starts that keep the caret in view.
            let latest = Scroll {
                line: number,
                offset: top - room,
            };
            let earliest = Scroll {
                line: number,
                offset: bottom + below - view,
            };
            let latest = self.settle(latest, top_margin, &height);
            let earliest = self.settle(earliest, top_margin, &height);
            let position = |scroll: Scroll| (scroll.line, scroll.offset);
            let out = position(self.scroll) > position(latest)
                || position(self.scroll) < position(earliest);
            if out && reveal == Reveal::Found {
                let middle = Scroll {
                    line: number,
                    offset: top - (view - line.row_height) / 2.,
                };
                self.scroll = self.settle(middle, top_margin, &height);
            } else if position(self.scroll) > position(latest) {
                self.scroll = latest;
            } else if position(self.scroll) < position(earliest) {
                self.scroll = earliest;
            }
        }

        // Let the last line rise to the middle of the view and no further. A slip
        // is as high as its words, and shows the last of them at its foot.
        let last = self.buffer.line_count() - 1;
        let below = if self.slip { view } else { view / 2. };
        let end = Scroll {
            line: last,
            offset: height(self, last) - below,
        };
        let fits = last < (view / (shaper.line_height * element::BLOCK_SCALE)) as usize && {
            let total: Pixels = (0..=last)
                .map(|line| height(self, line))
                .fold(px(0.), |a, b| a + b);
            total + top_margin + shaper.top_margin <= view
        };
        let end = if fits {
            Scroll {
                line: 0,
                offset: -top_margin,
            }
        } else {
            self.settle(end, top_margin, &height)
        };
        if !is_led && (self.scroll.line, self.scroll.offset) > (end.line, end.offset) {
            self.scroll = end;
        }
        self.end = end;
        self.lead(shaper, window, cx);
    }

    /// When the window or the text changes size, rows break in new places. The
    /// row with the caret stays where it is, or the top one if the caret is out
    /// of view, rather than whatever is now as far down as they were.
    fn hold_still(&mut self, shaper: &Shaper, window: &Window) {
        let setting = shaper.setting();
        let before = self.setting.replace(setting.clone());
        let same = before.is_none_or(|before| before == setting);
        // A picture that opens makes room for itself.
        if same && !self.pictures.is_opening() {
            return;
        }
        let at_top = self.scroll.line == 0 && self.scroll.offset <= px(-1e6);
        if at_top || self.reveal.is_some() {
            return;
        }
        if self.hold.is_none() {
            self.hold = self.frame.borrow().as_ref().and_then(|frame| {
                let view = frame.bounds;
                let shown = view.top()..view.bottom();
                let caret = frame
                    .caret_bounds(self.selection.head, self.upstream)
                    .filter(|caret| caret.top() >= shown.start && caret.bottom() <= shown.end)
                    .map(|caret| (self.selection.head, self.upstream, caret.top()));
                let (offset, upstream, top) = caret.or_else(|| frame.first_row(shown.start))?;
                Some(Hold {
                    offset,
                    upstream,
                    top: top - view.top(),
                })
            });
        }
        if let Some(Hold {
            offset,
            upstream,
            top,
        }) = self.hold
        {
            let line = shaper.line(self, self.buffer.line_of(self.buffer.snap(offset)), window);
            self.scroll = Scroll {
                line: line.number,
                offset: line.top_of(line.row_of(offset, upstream)) - top,
            };
        }
    }

    /// How high a line is, with the room after it.
    fn line_height(&self, line: usize, shaper: &Shaper, window: &Window, cx: &App) -> Pixels {
        let height = shaper.line(self, line, window).height();
        height + self.room_after(line, shaper, window, cx)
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

    /// Scrolls while a drag is past the top or the bottom, faster the further
    /// it goes, and as fast on every screen however often it draws.
    fn scroll_while_dragging(&mut self, window: &mut Window) {
        let frame = self.frame.borrow().clone();
        let (Some(drag), Some(frame)) = (&mut self.drag, frame) else {
            return;
        };
        // The mouse can't leave a window that fills the screen, so past the edge
        // starts a little inside it.
        let top = frame.bounds.top() + px(8.);
        let bottom = frame.bounds.bottom() - px(8.);
        let past = (drag.position.y - drag.position.y.clamp(top, bottom)) / px(1.);
        if past == 0. || !drag.moved {
            drag.scrolled = None;
            return;
        }
        let now = Instant::now();
        let last = drag.scrolled.replace(now);
        let since = last.map_or(1. / 120., |last| (now - last).as_secs_f32().min(0.05));
        self.hold = None;
        self.scroll.offset += px((past * 20.).clamp(-4000., 4000.) * since);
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
            self.extend(position, window, cx);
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
            MoveToLineStart SelectToLineStart Motion::LineStart;
            MoveToLineEnd SelectToLineEnd Motion::LineEnd;
            MoveParagraphUp SelectParagraphUp Motion::Paragraph(-1);
            MoveParagraphDown SelectParagraphDown Motion::Paragraph(1);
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
            .on_action(cx.listener(Self::open_menu))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::paste_other))
            .on_action(cx.listener(Self::kill))
            .on_action(cx.listener(Self::yank))
            .on_action(cx.listener(Self::transpose))
            .when(note, |el| {
                el.on_action(cx.listener(Self::split_line))
                    .on_action(cx.listener(Self::scroll_to_caret))
                    .on_action(cx.listener(|this, _: &ScrollPageUp, _, cx| {
                        this.turn_page(-1., cx);
                    }))
                    .on_action(cx.listener(|this, _: &ScrollPageDown, _, cx| {
                        this.turn_page(1., cx);
                    }))
                    .on_action(cx.listener(|this, _: &ScrollToStart, _, cx| {
                        this.scroll_to(0, px(-1e6), cx);
                    }))
                    .on_action(cx.listener(|this, _: &ScrollToEnd, _, cx| {
                        let last = this.buffer.line_count() - 1;
                        this.scroll_to(last, px(1e6), cx);
                    }))
                    .map(|el| Self::formatting(el, self.styles().table, cx))
                    .on_drop(cx.listener(Self::drop_files))
                    .line_height(Typography::get(cx).line_height)
            })
            .child(EditorElement::new(cx.entity()))
    }
}
