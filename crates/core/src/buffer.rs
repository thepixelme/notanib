//! The text being edited: a rope, its line structure and its undo history.
//!
//! Every offset is a UTF-8 byte offset, the unit GPUI's text layout uses too.
//! UTF-16 appears only at the edge, for platform input methods.

use crop::Rope;
use std::borrow::Cow;
use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

/// A caret (`anchor == head`) or a selection. `head` is the end that moves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    pub anchor: usize,
    pub head: usize,
}

impl Selection {
    pub fn caret(offset: usize) -> Self {
        Self {
            anchor: offset,
            head: offset,
        }
    }

    pub fn range(&self) -> Range<usize> {
        self.anchor.min(self.head)..self.anchor.max(self.head)
    }

    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }

    pub fn is_reversed(&self) -> bool {
        self.head < self.anchor
    }
}

/// What changed: `range` in the old text became `new_len` bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub range: Range<usize>,
    pub new_len: usize,
}

impl Edit {
    /// Where an offset in the old text ends up in the new text. An offset
    /// inside the replaced range lands as close as the new text allows.
    pub fn map(&self, offset: usize) -> usize {
        if offset <= self.range.start {
            offset
        } else if offset >= self.range.end {
            offset - self.range.len() + self.new_len
        } else {
            offset.min(self.range.start + self.new_len)
        }
    }
}

/// How an edit joins the undo step before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Merge {
    /// Always its own step: paste, cut, a reload.
    Never,
    /// Typed text. Steps break at word starts.
    Typing,
    /// Backspace and delete.
    Deleting,
    /// An input method revising text it has not committed yet.
    Composing,
}

#[derive(Clone, Debug)]
struct Step {
    start: usize,
    deleted: String,
    inserted: String,
    before: Selection,
    after: Selection,
    kind: Merge,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineEnding {
    Lf,
    CrLf,
}

impl LineEnding {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Lf => "\n",
            Self::CrLf => "\r\n",
        }
    }
}

#[derive(Debug)]
pub struct Buffer {
    rope: Rope,
    ending: LineEnding,
    /// One for every view of the text.
    history: Rc<RefCell<History>>,
    version: u64,
}

#[derive(Debug, Default)]
struct History {
    undo: Vec<Step>,
    redo: Vec<Step>,
    /// An edit was made since the caret last moved, and the next can join it.
    open: bool,
}

impl Default for Buffer {
    fn default() -> Self {
        Self::new(Rope::new())
    }
}

impl Buffer {
    pub fn new(rope: Rope) -> Self {
        let ending = detect_ending(&rope);
        Self {
            rope,
            ending,
            history: Rc::default(),
            version: 0,
        }
    }

    /// The same text for another view of it, with one history for both. What is
    /// done in one has to be shared with the other before that is used again.
    pub fn share(&self) -> Self {
        Self {
            rope: self.rope.clone(),
            ending: self.ending,
            history: self.history.clone(),
            version: self.version,
        }
    }

    pub fn rope(&self) -> &Rope {
        &self.rope
    }

    /// Changes with every edit, undo and redo.
    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn len(&self) -> usize {
        self.rope.byte_len()
    }

    pub fn is_empty(&self) -> bool {
        self.rope.is_empty()
    }

    pub fn line_ending(&self) -> LineEnding {
        self.ending
    }

    pub fn slice(&self, range: Range<usize>) -> Cow<'_, str> {
        let slice = self.rope.byte_slice(range);
        let mut chunks = slice.chunks();
        match (chunks.next(), chunks.next()) {
            (None, _) => Cow::Borrowed(""),
            (Some(only), None) => Cow::Borrowed(only),
            _ => Cow::Owned(slice.to_string()),
        }
    }

    // Lines. `crop` treats a final line break as ending the last line. An
    // editor shows an empty line after it, so these count that line too.

    fn ends_with_break(&self) -> bool {
        let len = self.len();
        len > 0 && self.rope.byte(len - 1) == b'\n'
    }

    pub fn line_count(&self) -> usize {
        self.rope.line_len() + usize::from(self.is_empty() || self.ends_with_break())
    }

    pub fn line_of(&self, offset: usize) -> usize {
        self.rope.line_of_byte(offset.min(self.len()))
    }

    pub fn line_start(&self, line: usize) -> usize {
        if line >= self.rope.line_len() {
            if self.ends_with_break() {
                return self.len();
            }
            return self
                .rope
                .byte_of_line(self.rope.line_len().saturating_sub(1));
        }
        self.rope.byte_of_line(line)
    }

    /// The line's text range, without its line break.
    pub fn line_range(&self, line: usize) -> Range<usize> {
        let start = self.line_start(line);
        if line >= self.rope.line_len() {
            return start..self.len();
        }
        start..start + self.rope.line(line).byte_len()
    }

    pub fn line_text(&self, line: usize) -> Cow<'_, str> {
        self.slice(self.line_range(line))
    }

    // UTF-16, for input methods.

    pub fn to_utf16(&self, offset: usize) -> usize {
        self.rope.utf16_code_unit_of_byte(self.snap(offset))
    }

    pub fn from_utf16(&self, offset: usize) -> usize {
        let offset = offset.min(self.rope.utf16_len());
        self.snap(self.rope.byte_of_utf16_code_unit(offset))
    }

    /// The nearest character boundary at or before `offset`.
    pub fn snap(&self, offset: usize) -> usize {
        let mut offset = offset.min(self.len());
        while !self.rope.is_char_boundary(offset) {
            offset -= 1;
        }
        offset
    }

    // Editing.

    /// Text from outside, with its line breaks written the way this note's are.
    pub fn with_note_endings(&self, text: &str) -> String {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        match self.ending {
            LineEnding::Lf => text,
            LineEnding::CrLf => text.replace('\n', "\r\n"),
        }
    }

    /// Replaces `range` with `text` and records the undo step.
    pub fn replace(
        &mut self,
        range: Range<usize>,
        text: &str,
        merge: Merge,
        before: Selection,
        after: Selection,
    ) -> Edit {
        let step = Step {
            start: range.start,
            deleted: self.slice(range.clone()).into_owned(),
            inserted: text.to_owned(),
            before,
            after,
            kind: merge,
        };
        let edit = self.splice(range, text);
        let history = &mut *self.history.borrow_mut();
        history.redo.clear();
        let step = match history.undo.last_mut() {
            Some(last) if history.open => last.absorb(step),
            _ => Some(step),
        };
        match step {
            Some(step) => history.undo.push(step),
            // A cancelled composition leaves nothing to undo.
            None => {
                history.undo.pop_if(|last| last.deleted == last.inserted);
            }
        }
        history.open = merge != Merge::Never;
        edit
    }

    /// Ends the current undo step. Call it when the caret moves.
    pub fn seal(&mut self) {
        self.history.borrow_mut().open = false;
    }

    /// Says where the selection ended up after the last edit, for redo.
    pub fn selected(&mut self, selection: Selection) {
        if let Some(last) = self.history.borrow_mut().undo.last_mut() {
            last.after = selection;
        }
    }

    pub fn undo(&mut self) -> Option<(Edit, Selection)> {
        let step = self.history.borrow_mut().undo.pop()?;
        let edit = self.splice(step.start..step.start + step.inserted.len(), &step.deleted);
        let selection = step.before;
        let history = &mut *self.history.borrow_mut();
        history.redo.push(step);
        history.open = false;
        Some((edit, selection))
    }

    pub fn redo(&mut self) -> Option<(Edit, Selection)> {
        let step = self.history.borrow_mut().redo.pop()?;
        let edit = self.splice(step.start..step.start + step.deleted.len(), &step.inserted);
        let selection = step.after;
        let history = &mut *self.history.borrow_mut();
        history.undo.push(step);
        history.open = false;
        Some((edit, selection))
    }

    /// Makes the text equal `new`, as one undoable edit covering only the part
    /// that differs, so the caret and scroll position survive a reload.
    pub fn set_text(&mut self, new: &Rope, selection: Selection) -> Option<Edit> {
        let (range, new_range) = difference(&self.rope, new)?;
        let text = new.byte_slice(new_range.clone()).to_string();
        let edit = Edit {
            range: range.clone(),
            new_len: text.len(),
        };
        let after = Selection {
            anchor: edit.map(selection.anchor),
            head: edit.map(selection.head),
        };
        self.seal();
        Some(self.replace(range, &text, Merge::Never, selection, after))
    }

    fn splice(&mut self, range: Range<usize>, text: &str) -> Edit {
        self.rope.replace(range.clone(), text);
        self.version += 1;
        Edit {
            range,
            new_len: text.len(),
        }
    }
}

impl Step {
    /// Folds `next` into this step, or hands it back to stand alone.
    fn absorb(&mut self, next: Step) -> Option<Step> {
        let end = self.start + self.inserted.len();
        let next_end = next.start + next.deleted.len();
        let inside = next.start >= self.start && next_end <= end;
        let joins = match (self.kind, next.kind) {
            (Merge::Never, _) | (_, Merge::Never) => false,
            // Revising a composition, or correcting what was just typed. Some
            // Vietnamese keyboards do the latter for every accent.
            (Merge::Typing | Merge::Composing, Merge::Composing | Merge::Deleting) => {
                inside && (!next.deleted.is_empty() || !self.starts_word(&next))
            }
            (Merge::Typing | Merge::Composing, Merge::Typing) => {
                inside && (!next.deleted.is_empty() || !self.starts_word(&next))
            }
            (Merge::Deleting, Merge::Deleting) => true,
            (Merge::Deleting, _) => false,
        };
        if !joins {
            return Some(next);
        }
        // Two deletions side by side make one, but only if neither left text.
        let both_empty = self.inserted.is_empty() && next.inserted.is_empty();
        if inside {
            let at = next.start - self.start;
            self.inserted
                .replace_range(at..at + next.deleted.len(), &next.inserted);
        } else if both_empty && next_end == self.start {
            self.deleted.insert_str(0, &next.deleted);
            self.start = next.start;
        } else if both_empty && next.start == self.start {
            self.deleted.push_str(&next.deleted);
        } else {
            return Some(next);
        }
        if next.kind != Merge::Deleting {
            self.kind = next.kind;
        }
        self.after = next.after;
        None
    }

    fn starts_word(&self, next: &Step) -> bool {
        self.inserted.ends_with(char::is_whitespace)
            && !next.inserted.starts_with(char::is_whitespace)
    }
}

fn detect_ending(rope: &Rope) -> LineEnding {
    match rope.raw_lines().next() {
        Some(line) if line.byte_len() >= 2 && line.byte(line.byte_len() - 2) == b'\r' => {
            if line.byte(line.byte_len() - 1) == b'\n' {
                LineEnding::CrLf
            } else {
                LineEnding::Lf
            }
        }
        _ => LineEnding::Lf,
    }
}

/// The smallest single span that differs, as ranges in the old and new text.
fn difference(old: &Rope, new: &Rope) -> Option<(Range<usize>, Range<usize>)> {
    if old == new {
        return None;
    }
    let shorter = old.byte_len().min(new.byte_len());
    let mut prefix = old
        .bytes()
        .zip(new.bytes())
        .take_while(|(a, b)| a == b)
        .count();
    while !old.is_char_boundary(prefix) || !new.is_char_boundary(prefix) {
        prefix -= 1;
    }
    let mut suffix = old
        .bytes()
        .rev()
        .zip(new.bytes().rev())
        .take(shorter - prefix)
        .take_while(|(a, b)| a == b)
        .count();
    while !old.is_char_boundary(old.byte_len() - suffix)
        || !new.is_char_boundary(new.byte_len() - suffix)
    {
        suffix -= 1;
    }
    Some((
        prefix..old.byte_len() - suffix,
        prefix..new.byte_len() - suffix,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn buffer(text: &str) -> Buffer {
        Buffer::new(Rope::from(text))
    }

    fn insert(buffer: &mut Buffer, at: usize, text: &str, merge: Merge) {
        replace(buffer, at..at, text, merge);
    }

    fn replace(buffer: &mut Buffer, range: Range<usize>, text: &str, merge: Merge) {
        let before = Selection::caret(range.end);
        let after = Selection::caret(range.start + text.len());
        buffer.replace(range, text, merge, before, after);
    }

    #[test]
    fn counts_the_empty_line_after_a_final_break() {
        assert_eq!(buffer("").line_count(), 1);
        assert_eq!(buffer("a").line_count(), 1);
        assert_eq!(buffer("a\n").line_count(), 2);
        assert_eq!(buffer("a\n").line_range(1), 2..2);
        assert_eq!(buffer("a\r\nb").line_range(0), 0..1);
        assert_eq!(buffer("a\r\nb").line_range(1), 3..4);
    }

    #[test]
    fn undoes_typing_a_word_at_a_time() {
        let mut b = buffer("");
        for (ix, ch) in "one two".char_indices() {
            insert(&mut b, ix, &ch.to_string(), Merge::Typing);
        }
        b.undo();
        assert_eq!(b.rope().to_string(), "one ");
        b.undo();
        assert_eq!(b.rope().to_string(), "");
        b.redo();
        b.redo();
        assert_eq!(b.rope().to_string(), "one two");
    }

    #[test]
    fn a_vietnamese_composition_is_one_undo_step() {
        let mut b = buffer("");
        // Telex "tieengs", as an input method revises its marked text.
        let mut len = 0;
        for text in ["t", "ti", "tie", "tiê", "tiên", "tiêng", "tiếng"] {
            replace(&mut b, 0..len, text, Merge::Composing);
            len = text.len();
        }
        replace(&mut b, 0..len, "tiếng", Merge::Typing);
        assert_eq!(b.rope().to_string(), "tiếng");
        b.undo();
        assert_eq!(b.rope().to_string(), "");
        assert!(b.undo().is_none());
    }

    #[test]
    fn a_keyboard_that_backspaces_to_add_accents_is_one_undo_step() {
        let mut b = buffer("");
        insert(&mut b, 0, "a", Merge::Typing);
        replace(&mut b, 0..1, "", Merge::Deleting);
        insert(&mut b, 0, "á", Merge::Typing);
        b.undo();
        assert_eq!(b.rope().to_string(), "");
        assert!(b.undo().is_none());
    }

    #[test]
    fn a_cancelled_composition_leaves_no_undo_step() {
        let mut b = buffer("x");
        insert(&mut b, 1, "に", Merge::Composing);
        replace(&mut b, 1..4, "", Merge::Composing);
        assert_eq!(b.rope().to_string(), "x");
        assert!(b.undo().is_none());
    }

    #[test]
    fn a_run_of_backspaces_is_one_undo_step() {
        let mut b = buffer("abc");
        for at in [2, 1, 0] {
            replace(&mut b, at..at + 1, "", Merge::Deleting);
        }
        b.undo();
        assert_eq!(b.rope().to_string(), "abc");
    }

    #[test]
    fn moving_the_caret_ends_the_step() {
        let mut b = buffer("");
        insert(&mut b, 0, "a", Merge::Typing);
        b.seal();
        insert(&mut b, 1, "b", Merge::Typing);
        b.undo();
        assert_eq!(b.rope().to_string(), "a");
    }

    #[test]
    fn keeps_the_notes_line_endings() {
        let b = buffer("a\r\nb");
        assert_eq!(b.with_note_endings("x\ny\r\nz"), "x\r\ny\r\nz");
        assert_eq!(buffer("a\nb").with_note_endings("x\r\ny"), "x\ny");
    }

    #[test]
    fn reload_touches_only_what_changed() {
        let mut b = buffer("Xin chào thế giới");
        let new = Rope::from("Xin chào cả thế giới");
        let end = b.len();
        let edit = b.set_text(&new, Selection::caret(end)).unwrap();
        assert_eq!(edit.map(end), new.byte_len());
        assert!(edit.range.is_empty());
        assert_eq!(b.rope(), &new);
        b.undo();
        assert_eq!(b.rope().to_string(), "Xin chào thế giới");
    }

    #[test]
    fn reload_never_cuts_through_a_letter() {
        for (old, new) in [("né", "nè"), ("é", "ĩ"), ("ế", "ề"), ("aé", "aĩ")] {
            let mut b = buffer(old);
            b.set_text(&Rope::from(new), Selection::caret(0)).unwrap();
            assert_eq!(b.rope().to_string(), new);
            b.undo();
            assert_eq!(b.rope().to_string(), old);
        }
    }

    #[test]
    fn undo_takes_a_reload_and_leaves_what_was_typed() {
        let mut b = buffer("");
        insert(&mut b, 0, "a", Merge::Typing);
        b.set_text(&Rope::from("ab"), Selection::caret(1)).unwrap();
        b.undo();
        assert_eq!(b.rope().to_string(), "a");
    }

    /// Found by the test below: the second edit's text was dropped from undo.
    #[test]
    fn a_deletion_that_leaves_text_is_not_folded_into_its_neighbour() {
        let mut b = buffer("abcdef");
        replace(&mut b, 3..5, "", Merge::Deleting);
        replace(&mut b, 1..3, "x", Merge::Deleting);
        assert_eq!(b.rope().to_string(), "axf");
        while b.undo().is_some() {}
        assert_eq!(b.rope().to_string(), "abcdef");
        while b.redo().is_some() {}
        assert_eq!(b.rope().to_string(), "axf");
    }

    fn text() -> impl Strategy<Value = String> {
        proptest::collection::vec(
            prop_oneof![
                Just("a"),
                Just(" "),
                Just("\n"),
                Just("\r\n"),
                Just("ế"),
                Just("e\u{302}\u{301}"),
                Just("👩‍🚀"),
                Just("漢"),
            ],
            0..40,
        )
        .prop_map(|parts| parts.concat())
    }

    proptest! {
        #[test]
        fn matches_a_plain_string(
            start in text(),
            edits in proptest::collection::vec((0usize..200, 0usize..20, text(), 0u8..4), 0..20),
        ) {
            let mut b = buffer(&start);
            let mut model = start.clone();
            for (at, len, text, merge) in edits {
                let from = b.snap(at.min(b.len()));
                let to = b.snap((from + len).min(b.len())).max(from);
                let merge = [Merge::Never, Merge::Typing, Merge::Deleting, Merge::Composing]
                    [merge as usize];
                replace(&mut b, from..to, &text, merge);
                model.replace_range(from..to, &text);
                prop_assert_eq!(b.rope().to_string(), model.as_str());
            }
            let lines: Vec<&str> = model.split('\n').collect();
            prop_assert_eq!(b.line_count(), lines.len());
            let mut offset = 0;
            for (ix, line) in lines.iter().enumerate() {
                prop_assert_eq!(b.line_start(ix), offset);
                prop_assert_eq!(b.line_of(offset), ix);
                let last = ix + 1 == lines.len();
                let shown = if last { line } else { line.strip_suffix('\r').unwrap_or(line) };
                prop_assert_eq!(b.line_text(ix), shown);
                offset += line.len() + 1;
            }
            for (ix, _) in model.char_indices() {
                let utf16 = model[..ix].encode_utf16().count();
                prop_assert_eq!(b.to_utf16(ix), utf16);
                prop_assert_eq!(b.from_utf16(utf16), ix);
            }
            while b.undo().is_some() {}
            prop_assert_eq!(b.rope().to_string(), start);
            while b.redo().is_some() {}
            prop_assert_eq!(b.rope().to_string(), model);
        }

        /// Two views of one text, each shared with the other after its turn.
        #[test]
        fn two_views_have_one_history(
            start in text(),
            edits in proptest::collection::vec((any::<bool>(), any::<u8>(), "[a-c\n ]{0,3}"), 0..20),
        ) {
            let mut views = [buffer(&start), Buffer::default()];
            views[1] = views[0].share();
            for (which, what, new) in edits {
                let which = usize::from(which);
                let view = &mut views[which];
                match what % 5 {
                    0 => {
                        view.undo();
                    }
                    1 => {
                        view.redo();
                    }
                    _ => {
                        let at = view.snap(usize::from(what) % (view.len() + 1));
                        let after = Selection::caret(at + new.len());
                        view.replace(at..at, &new, Merge::Typing, Selection::caret(at), after);
                    }
                }
                views[1 - which] = views[which].share();
                prop_assert_eq!(views[0].rope(), views[1].rope());
                prop_assert_eq!(views[0].version(), views[1].version());
            }
            while views[0].undo().is_some() {}
            prop_assert_eq!(views[0].rope().to_string(), start);
        }

        #[test]
        fn set_text_reaches_the_new_text(old in text(), new in text()) {
            let mut b = buffer(&old);
            b.set_text(&Rope::from(new.as_str()), Selection::default());
            prop_assert_eq!(b.rope().to_string(), new);
            b.undo();
            prop_assert_eq!(b.rope().to_string(), old);
        }
    }
}
