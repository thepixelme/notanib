//! Finding words in the open note.

use super::{Editor, EditorEvent, PARSE_NOW, Reveal};
use gpui::{AppContext, Context, Task, Window};
use notanib_core::fold::Query;
use notanib_core::formatted::Page;
use notanib_core::{Buffer, Edit, Merge, Selection, markdown, replace};
use std::ops::Range;

#[derive(Default)]
pub(super) struct Find {
    query: Query,
    /// In order, and never overlapping.
    pub places: Vec<Range<usize>>,
    /// Go to the first place after this once they are known.
    go_from: Option<usize>,
    looking: Option<Task<()>>,
}

impl Editor {
    /// Looks for something and marks everywhere it is. With `from`, also selects
    /// the first place at or after that, or else the first of all.
    pub fn find(&mut self, query: Query, from: Option<usize>, cx: &mut Context<Self>) {
        self.finding = Some(Find {
            query,
            go_from: from,
            ..Find::default()
        });
        self.look(cx);
    }

    pub fn stop_finding(&mut self, cx: &mut Context<Self>) {
        self.finding = None;
        cx.notify();
    }

    /// Which place is selected, counted from 1 and 0 for none, and how many
    /// there are.
    pub fn found(&self) -> Option<(usize, usize)> {
        let find = self.finding.as_ref()?;
        let selected = self.selection.range();
        let at = find.places.iter().position(|place| *place == selected);
        Some((at.map_or(0, |at| at + 1), find.places.len()))
    }

    /// Selects the next place, or the one before, going round at the ends.
    pub fn go_to_found(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(find) = &self.finding else { return };
        let selected = self.selection.range();
        let place = if forward {
            let after = |place: &&Range<usize>| place.start >= selected.end && **place != selected;
            find.places.iter().find(after).or(find.places.first())
        } else {
            let before = |place: &&Range<usize>| place.end <= selected.start && **place != selected;
            find.places.iter().rev().find(before).or(find.places.last())
        };
        if let Some(place) = place.cloned() {
            self.select(at(&place), false, window, cx);
            self.reveal = Some(Reveal::Found);
            self.hold = None;
            self.stop_coasting();
            cx.emit(EditorEvent::Found);
        }
    }

    /// Replaces the place that is selected and goes to the next. If none is
    /// selected, only goes there, so nobody replaces what they haven't seen.
    pub fn replace_found(&mut self, with: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(find) = &self.finding else { return };
        let selected = self.selection.range();
        if !find.places.contains(&selected) {
            return self.go_to_found(true, window, cx);
        }
        let words = self.buffer.slice(selected.clone()).into_owned();
        let with = replace::fitted(&find.query, &words, with);
        let landed = self.write(selected, &with, Merge::Never, cx);
        // Not into what was just written.
        self.selection = Selection::caret(landed.end);
        self.buffer.selected(self.selection);
        if let Some(find) = &mut self.finding {
            find.go_from = Some(landed.end);
        }
        self.look(cx);
    }

    /// Replaces everything that was found, as one step to undo. Says how many
    /// there were.
    pub fn replace_all_found(&mut self, with: &str, cx: &mut Context<Self>) -> usize {
        let Some(find) = &self.finding else { return 0 };
        // The marks may still be on their way, in a large note.
        let all = replace::all(&self.marks(), &find.query, with, self.is_formatted());
        let Some(all) = all else { return 0 };
        let after = Selection {
            anchor: all.map(self.selection.anchor),
            head: all.map(self.selection.head),
        };
        self.buffer.seal();
        self.replace(all.range, &all.text, Merge::Never, Some(after), cx);
        // The page stays where it was.
        self.reveal = None;
        all.count
    }

    /// Selects a place found by looking through the files, and shows it.
    pub fn go_to_place(&mut self, place: &Range<usize>) {
        // The file may have changed since.
        self.selection = Selection {
            anchor: self.buffer.snap(place.start),
            head: self.buffer.snap(place.end),
        };
        self.reveal = Some(Reveal::Found);
    }

    pub fn select_everything(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.select_all(&super::SelectAll, window, cx);
    }

    /// The selected words, if they are on one line.
    pub fn selected_words(&self) -> Option<String> {
        let words = self.buffer.slice(self.selection.range()).into_owned();
        (!words.trim().is_empty() && !words.contains('\n')).then_some(words)
    }

    /// Looks again after an edit, and moves the marks along until then.
    pub(super) fn found_moved(&mut self, edit: &Edit, cx: &mut Context<Self>) {
        let Some(find) = &mut self.finding else {
            return;
        };
        for place in &mut find.places {
            *place = edit.map(place.start)..edit.map(place.end);
        }
        find.places.retain(|place| !place.is_empty());
        self.look(cx);
    }

    pub(super) fn look(&mut self, cx: &mut Context<Self>) {
        let formatted = self.is_formatted();
        let Some(find) = &mut self.finding else {
            return;
        };
        let text = self.buffer.rope().clone();
        // Larger notes are searched in the background.
        if text.byte_len() <= PARSE_NOW {
            find.looking = None;
            let query = find.query.clone();
            let places = if formatted {
                self.marks().find(&query)
            } else {
                query.find(&text.to_string())
            };
            return self.looked(places, cx);
        }
        if find.looking.is_some() {
            // It looks again when it finishes.
            return;
        }
        let query = find.query.clone();
        let version = self.buffer.version();
        let fields = self.template;
        let look = cx.background_spawn(async move {
            let words = text.to_string();
            if !formatted {
                return query.find(&words);
            }
            let page = Page {
                buffer: &Buffer::new(text),
                marks: &markdown::highlight(&words),
                fields,
            };
            page.find(&query)
        });
        find.looking = Some(cx.spawn(async move |this, cx| {
            let places = look.await;
            this.update(cx, |this, cx| {
                if let Some(find) = &mut this.finding {
                    find.looking = None;
                }
                if this.buffer.version() == version && this.is_formatted() == formatted {
                    this.looked(places, cx);
                } else {
                    this.look(cx);
                }
            })
            .ok();
        }));
    }

    fn looked(&mut self, places: Vec<Range<usize>>, cx: &mut Context<Self>) {
        let Some(find) = &mut self.finding else {
            return;
        };
        find.places = places;
        if let Some(from) = find.go_from.take() {
            let after = find.places.iter().find(|place| place.start >= from);
            if let Some(place) = after.or(find.places.first()) {
                self.selection = at(place);
                self.upstream = false;
                self.goal = None;
                self.buffer.seal();
                self.reveal = Some(Reveal::Found);
                self.hold = None;
            }
        }
        cx.emit(EditorEvent::Found);
        cx.notify();
    }
}

fn at(place: &Range<usize>) -> Selection {
    Selection {
        anchor: place.start,
        head: place.end,
    }
}
