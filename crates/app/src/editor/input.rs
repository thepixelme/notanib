//! The conversation with the platform's input methods, in UTF-16 throughout.

use super::Editor;
use gpui::{Bounds, Context, EntityInputHandler, Pixels, Point, UTF16Selection, Window};
use notanib_core::{Merge, Selection};
use std::ops::Range;

impl Editor {
    /// Whether a key now would belong to an input method and its unfinished word.
    pub fn is_composing(&self) -> bool {
        self.marked.is_some() || self.composed.is_some()
    }

    fn composed(&mut self, cx: &mut Context<Self>) {
        if self.marked.is_some() {
            self.composed = Some(cx.spawn(async |this, cx| {
                this.update(cx, |this, _| this.composed = None).ok();
            }));
        }
    }

    fn bytes(&self, range: &Range<usize>) -> Range<usize> {
        let start = self.buffer.from_utf16(range.start);
        start..self.buffer.from_utf16(range.end).max(start)
    }

    fn units(&self, range: &Range<usize>) -> Range<usize> {
        self.buffer.to_utf16(range.start)..self.buffer.to_utf16(range.end)
    }
}

impl EntityInputHandler for Editor {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.bytes(&range);
        *adjusted = Some(self.units(&range));
        Some(self.buffer.slice(range).into_owned())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.units(&self.selection.range()),
            reversed: self.selection.is_reversed(),
        })
    }

    fn set_selected_text_range(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = self.bytes(&range);
        let selection = Selection {
            anchor: range.start,
            head: range.end,
        };
        self.select(selection, false, window, cx);
        self.reveal(cx);
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.buffer.to_utf16(self.buffer.len()))
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked.as_ref().map(|range| self.units(range))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.composed(cx);
        self.marked = None;
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_past() {
            return;
        }
        self.composed(cx);
        let range = range
            .map(|range| self.bytes(&range))
            .or(self.marked.take())
            .unwrap_or(self.selection.range());
        self.marked = None;
        let text = match self.mode {
            super::Mode::Note => self.buffer.with_note_endings(text),
            super::Mode::Field => text.replace(['\r', '\n'], " "),
        };
        self.write(range, &text, Merge::Typing, cx);
        window.notify_text_input_changed(&self.focus);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_past() {
            return;
        }
        let range = range
            .map(|range| self.bytes(&range))
            .or(self.marked.clone())
            .unwrap_or(self.selection.range());
        let landed = self.write(range, text, Merge::Composing, cx);
        // The selection counts from the start of the marked text.
        if let Some(selected) = selected {
            self.selection = Selection {
                anchor: landed.start + utf8_offset(text, selected.start),
                head: landed.start + utf8_offset(text, selected.end),
            };
            self.buffer.selected(self.selection);
        }
        self.marked = (!text.is_empty()).then_some(landed);
        window.notify_text_input_changed(&self.focus);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let range = self.bytes(&range);
        let frame = self.frame.borrow().clone()?;
        let start = frame.caret_bounds(range.start, false)?;
        // The part on the first row, which is where a candidate list belongs.
        let end = frame
            .caret_bounds(range.end, true)
            .filter(|end| end.top() == start.top() && end.left() > start.left())
            .map_or(start.right(), |end| end.left());
        Some(Bounds::from_corners(
            start.origin,
            gpui::point(end, start.bottom()),
        ))
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let frame = self.frame.borrow().clone()?;
        let offset = frame.character_at(point)?;
        Some(self.buffer.to_utf16(offset))
    }
}

fn utf8_offset(text: &str, utf16: usize) -> usize {
    let mut units = 0;
    for (ix, ch) in text.char_indices() {
        if units >= utf16 {
            return ix;
        }
        units += ch.len_utf16();
    }
    text.len()
}
