//! Links to other notes, as the writer sees and presses them.

use super::element::Frame;
use super::{Editor, EditorEvent, Mode};
use gpui::{Bounds, Context, Pixels, Point, Window, point, px, size};
use notanib_core::format::NoteLink;
use notanib_core::links::{Goes, Names};
use notanib_core::markdown::Style;
use notanib_core::{Merge, Selection};
use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;

/// The longest name that is looked for after `[[`, in bytes.
const LONGEST_NAME: usize = 200;

/// The notes around the one that is shown, which say where its links go.
#[derive(Clone)]
pub struct Around {
    pub names: Arc<Names>,
    pub note: PathBuf,
}

impl PartialEq for Around {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.names, &other.names) && self.note == other.note
    }
}

impl Editor {
    /// Nothing while the notes aren't known. A link isn't called gone then.
    pub fn set_around(&mut self, around: Option<Around>, cx: &mut Context<Self>) {
        if self.around != around {
            self.around = around;
            cx.notify();
        }
    }

    pub fn goes(&self, link: &NoteLink) -> Goes {
        let around = self.around.as_ref();
        around.map_or(Goes::Elsewhere, |it| {
            it.names.goes(&it.note, &link.address, link.form)
        })
    }

    /// The link that a letter is in.
    fn link_on(&self, at: usize) -> Option<NoteLink> {
        let links = self.marks().links_over(at..at + 1);
        links.into_iter().find(|link| link.range.contains(&at))
    }

    /// The link the caret is in or beside, or the selection is in.
    pub fn link_here(&self) -> Option<NoteLink> {
        let at = self.selection.range();
        let around = at.start.saturating_sub(1)..at.end + 1;
        let links = self.marks().links_over(around);
        links
            .into_iter()
            .find(|link| link.range.start <= at.start && at.end <= link.range.end)
    }

    /// Whether a link is still where it was.
    pub fn has_link(&self, link: &NoteLink) -> bool {
        let links = self.marks().links_over(link.range.clone());
        links.contains(link)
    }

    /// Whether the link that starts or goes on here leads to a note that isn't
    /// there.
    pub(super) fn is_gone(&self, at: usize) -> bool {
        self.around.is_some()
            && self
                .link_on(at)
                .is_some_and(|link| matches!(self.goes(&link), Goes::Gone { .. }))
    }

    /// The link to a note, there or gone, at a place in the window.
    pub(super) fn note_link_at(&self, frame: &Frame, position: Point<Pixels>) -> Option<NoteLink> {
        self.around.as_ref()?;
        if !frame.bounds.contains(&position) || !frame.is_on_words(position) {
            return None;
        }
        let at = self.buffer.snap(frame.character_at(position)?);
        let link = self.link_on(at)?;
        (self.goes(&link) != Goes::Elsewhere).then_some(link)
    }

    /// The links to notes that are on screen, and whether each is gone.
    pub(super) fn links_on(&self, frame: &Frame) -> Vec<(Range<usize>, bool)> {
        let (Some(_), Some((_, first)), Some((_, last))) =
            (&self.around, frame.lines.first(), frame.lines.last())
        else {
            return Vec::new();
        };
        if !self.is_formatted() {
            return Vec::new();
        }
        let links = self.marks().links_over(first.start..last.end());
        let on = |link: NoteLink| match self.goes(&link) {
            Goes::Elsewhere => None,
            goes => Some((link.words, matches!(goes, Goes::Gone { .. }))),
        };
        links.into_iter().filter_map(on).collect()
    }

    /// The pointer is there now, or gone. Where the Markdown shows, a link is
    /// text like the rest.
    pub(super) fn point(&mut self, position: Option<Point<Pixels>>, cx: &mut Context<Self>) {
        if self.around.is_none() || self.mode != Mode::Note {
            return;
        }
        let frame = self.frame.borrow().clone();
        let link = position
            .filter(|_| self.is_formatted() && !self.is_held())
            .zip(frame)
            .and_then(|(position, frame)| self.note_link_at(&frame, position));
        if self.pointed.as_ref() != link.as_ref() {
            self.pointed.clone_from(&link);
            cx.emit(EditorEvent::Pointed(link));
            cx.notify();
        }
    }

    /// Something is open that is about this link, so it stays marked.
    pub fn mark_link(&mut self, words: Option<Range<usize>>, cx: &mut Context<Self>) {
        if self.marked_link != words {
            self.marked_link = words;
            cx.notify();
        }
    }

    pub(super) fn strong_link(&self) -> Option<Range<usize>> {
        let pointed = self.pointed.as_ref().map(|link| link.words.clone());
        self.marked_link.clone().or(pointed)
    }

    /// Where the first row of a stretch of the text is in the window, if it is
    /// in view.
    pub fn place_of(&self, range: &Range<usize>) -> Option<Bounds<Pixels>> {
        let frame = self.frame.borrow().clone()?;
        let start = frame.caret_bounds(range.start, false)?;
        let end = frame.caret_bounds(range.end, true);
        let end = end.filter(|end| end.top() == start.top() && end.left() > start.left());
        let right = end.map_or(start.left() + px(1.), |end| end.left());
        let bounds = Bounds::new(start.origin, size(right - start.left(), start.size.height));
        let middle = point(bounds.left(), bounds.center().y);
        frame.bounds.contains(&middle).then_some(bounds)
    }

    /// What is typed after `[[` up to the caret, and where the brackets start.
    pub fn asks_for_note(&self) -> Option<(Range<usize>, String)> {
        if !self.selection.is_empty() || self.mode != Mode::Note || self.is_past() || self.slip {
            return None;
        }
        let at = self.selection.head;
        let line = self.buffer.line_range(self.buffer.line_of(at));
        let from = self
            .buffer
            .snap(line.start.max(at.saturating_sub(LONGEST_NAME)));
        let before = self.buffer.slice(from..at);
        let open = before.rfind("[[")?;
        let name = &before[open + 2..];
        if name.starts_with([' ', '\t'])
            || name.contains([']', '[', '|'])
            || before[..open].ends_with(['\\', '!', '['])
        {
            return None;
        }
        // Inside one that is whole already, its name is only changed.
        let after = self.buffer.slice(at..line.end);
        let next = after.find(['[', ']']);
        if next.is_some_and(|next| after[next..].starts_with("]]")) {
            return None;
        }
        let start = from + open;
        let spans = self.highlights.in_range(start..start + 2);
        if spans.iter().any(|span| span.style.has(Style::CODE)) {
            return None;
        }
        Some((start..at, name.to_owned()))
    }

    /// Writes a link that was chosen from a list, with a space to go on.
    pub fn put_link(&mut self, range: Range<usize>, link: &str, cx: &mut Context<Self>) {
        let line = self.buffer.line_range(self.buffer.line_of(range.end));
        let after = self.buffer.slice(range.end..line.end);
        let spaced = after.starts_with([' ', '\t']);
        self.put(
            range,
            &if spaced {
                link.to_owned()
            } else {
                format!("{link} ")
            },
            cx,
        );
        if spaced {
            let at = self.settled(self.selection.head + 1);
            self.selection = Selection::caret(at);
        }
    }

    /// Changes parts of the text that the writer isn't writing in. The caret
    /// stays with its words.
    pub fn change_parts(&mut self, parts: &[(Range<usize>, String)], cx: &mut Context<Self>) {
        let (Some(first), Some(last)) = (parts.first(), parts.last()) else {
            return;
        };
        let whole = first.0.start..last.0.end;
        let mut text = String::new();
        let mut at = whole.start;
        for (range, new) in parts {
            text += &self.buffer.slice(at..range.start);
            text += new;
            at = range.end;
        }
        let map = |at: usize| {
            let mut moved = at as isize;
            for (range, new) in parts {
                if at >= range.end {
                    moved += new.len() as isize - range.len() as isize;
                } else if at > range.start {
                    moved += (range.start + new.len()) as isize - at as isize;
                }
            }
            moved.max(0) as usize
        };
        let after = Selection {
            anchor: map(self.selection.anchor),
            head: map(self.selection.head),
        };
        let (scroll, reveal) = (self.scroll, self.reveal);
        self.buffer.seal();
        self.replace(whole, &text, Merge::Never, Some(after), cx);
        self.buffer.seal();
        // Nothing on screen jumps.
        (self.scroll, self.reveal) = (scroll, reveal);
        self.scroll.line = self.scroll.line.min(self.buffer.line_count() - 1);
    }

    /// Whether the caret is at a link that can be opened.
    pub fn is_at_link(&self) -> bool {
        self.link_here().is_some() || self.page_here().is_some()
    }

    /// The address of the web page that the link at the caret goes to.
    pub fn page_here(&self) -> Option<String> {
        let link = self.link_here().map(|link| link.address);
        let link = link.filter(|address| notanib_core::format::is_address(address));
        link.or_else(|| self.web_link(self.selection.head))
    }

    /// The button went down on a link and came up without moving.
    pub(super) fn let_go_of_link(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let still = self
            .drag
            .as_ref()
            .is_some_and(|drag| !drag.moved && drag.clicks == 1);
        if let Some(link) = self.pressed_link.take().filter(|_| still) {
            cx.emit(EditorEvent::Follow {
                link,
                beside: false,
            });
        }
    }
}
