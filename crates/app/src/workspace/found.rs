//! What a search found, in one list: the notes as they are, and below them what
//! notes used to say. docs/HISTORY.md, *Search through time*.

use super::rows::{Spot, key, placed};
use super::sidebar::{LEFT, RIGHT, ROW};
use super::versions::Sought;
use super::*;
use crate::dates;
use crate::ease::appearing;
use crate::glow::glow;
use gpui::{HighlightStyle, MouseButton, StyledText, point};
use notanib_core::history::State;
use notanib_core::library::Ahead;
use notanib_core::past::{self, PastFound, PastHit};

/// The line that says how many notes were found, over the first of them.
const HEAD: f32 = 39.;
/// More than one screen of them is drawn before the list knows its height.
const ROOM: f32 = 1600.;

/// What notes used to say, as far as it was found.
#[derive(Clone, Default)]
pub(super) struct FoundPast {
    pub hits: Rc<[PastHit]>,
    pub total: usize,
}

impl FoundPast {
    /// Without what the notes on the pages say again by now, and without the
    /// templates, which a search leaves out.
    pub fn new(found: PastFound, ahead: &[Ahead], is_template: impl Fn(&Path) -> bool) -> Self {
        let PastFound { hits, total } = found;
        let before = hits.len();
        let said = |hit: &PastHit| {
            let now = ahead.iter().find(|(path, _)| *path == hit.note);
            hit.state == State::Here && now.is_some_and(|(_, text)| text.contains(&hit.passage))
        };
        let hits: Rc<[PastHit]> = hits
            .into_iter()
            .filter(|hit| !said(hit) && !is_template(&hit.note))
            .collect();
        Self {
            total: total - (before - hits.len()),
            hits,
        }
    }
}

impl Workspace {
    /// Whether the list shows what was found.
    pub(super) fn is_found(&self) -> bool {
        self.search.as_ref().is_some_and(|it| it.hits.is_some())
    }

    /// Reads what the versions say, as far as it is new. The thread that has
    /// them says which files there are.
    pub(super) fn read_past(&mut self, cx: &mut Context<Self>) {
        let Some(folder) = self.folder.clone() else {
            return;
        };
        let asked = self
            .keeper
            .ask(move |history| past::files(history, &folder));
        let past = self.past.clone();
        let work = cx.background_spawn(async move {
            // Without versions there is nothing to find.
            past.refreshed(&asked.recv().unwrap_or_default())
        });
        self.reading_past = Some(cx.spawn(async move |this, cx| {
            let past = work.await;
            this.update(cx, |this, cx| {
                this.past = past;
                this.past_read = true;
                this.look(cx);
            })
            .ok();
        }));
    }

    /// The passage the arrow keys are on.
    pub(super) fn on_past(&self) -> Option<usize> {
        self.search.as_ref()?.on_past
    }

    pub(super) fn past_count(&self) -> usize {
        self.search.as_ref().map_or(0, |it| it.past.hits.len())
    }

    pub(super) fn go_to_past(&mut self, at: usize, cx: &mut Context<Self>) {
        if let Some(search) = &mut self.search {
            search.on_past = Some(at);
            // After the notes, and the two lines that count.
            search.scroll.scroll_to_item(at + 3);
        }
        self.on_folder = None;
        cx.notify();
    }

    /// Opens the version that had the passage, where it says it.
    pub(super) fn open_past(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(hit) = self.search.as_ref().and_then(|it| it.past.hits.get(at)) else {
            return;
        };
        let hit = hit.clone();
        let sought = Sought {
            words: self.search_field.read(cx).text().to_string(),
            from: hit.from,
        };
        let gone = (hit.state != State::Here).then_some(hit.id);
        self.show_version(&hit.note, gone, Some(hit.version), Some(sought), window, cx);
        self.go_to_past(at, cx);
    }

    /// Brings a row of the list on screen.
    pub(super) fn reveal_row(&self, row: usize, how: ScrollStrategy) {
        let Some(search) = self.search.as_ref().filter(|it| it.hits.is_some()) else {
            return self.list.scroll_to_item(row, how);
        };
        let room = f32::from(search.scroll.bounds().size.height);
        let offset = search.scroll.offset();
        let top = HEAD + row as f32 * ROW;
        let scrolled = -f32::from(offset.y);
        // With the first note, what is over it.
        let above = if row == 0 { 0. } else { top };
        let to = if room <= 0. || above < scrolled {
            above
        } else {
            scrolled.max(top + ROW - room)
        };
        search.scroll.set_offset(point(offset.x, px(-to)));
    }

    /// How far down the notes start in what was found.
    pub(super) fn found_scrolled(&self) -> Option<f32> {
        let search = self.search.as_ref().filter(|it| it.hits.is_some())?;
        Some(f32::from(search.scroll.offset().y) + HEAD)
    }

    pub(super) fn found_list(
        &mut self,
        theme: Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let search = self.search.as_mut()?;
        let total = search.total;
        search.hits.as_ref()?;
        let past = (!search.past.hits.is_empty()).then(|| search.past.clone());
        let past = search.shown.follow(past, motion::SEARCH, window, cx);
        let scroll = search.scroll.clone();
        let count = self.listed.len();
        let room = match f32::from(scroll.bounds().size.height) {
            room if room > 0. => room,
            _ => ROOM,
        };
        // Only the rows that can be seen, as there may be a hundred.
        let top = -self.scrolled();
        let first = ((top / ROW).floor().max(0.) as usize).min(count);
        let last = (((top + room) / ROW).ceil().max(0.) as usize + 1).min(count);
        let range = first..last.max(first);
        let passing = self.passing(range.clone(), room, theme);
        let scrolled = self.scrolled();
        let this_year = dates::this_year();
        let rows: Vec<_> = range
            .filter_map(|row| {
                let el = self.row(row, this_year, theme, window, cx)?;
                let spot = self.rows.spot(row, scrolled).unwrap_or(Spot {
                    top: row as f32 * ROW,
                    shown: (0., ROW),
                    strength: 1.,
                });
                Some(placed(spot, ROW, el))
            })
            .collect();
        let high = self.rows.high(ROW);
        let number = |count| self.settings.number_format.write(count);
        let head = |says: &'static str, count: usize, first: bool| {
            div()
                .flex()
                .w_full()
                .justify_between()
                .pt(px(if first { 10. } else { 22. }))
                .pb(px(7.))
                .pl(px(LEFT))
                .pr(px(RIGHT))
                .text_size(px(15.))
                .line_height(px(22.))
                .text_color(theme.soft)
                .child(says)
                .child(number(count))
        };
        let on = self.on_past().filter(|_| {
            self.list_focus.is_focused(window)
                || self.search_field.focus_handle(cx).is_focused(window)
        });
        let mut els: Vec<AnyElement> = Vec::new();
        els.push(if count > 0 {
            head("Current notes", total, true).into_any_element()
        } else {
            div().into_any_element()
        });
        els.push(
            div()
                .relative()
                .w_full()
                .h(px(high))
                .children(rows)
                .children(passing)
                .into_any_element(),
        );
        if let Some((past, part, live)) = past {
            let head = head("Previous versions", past.total, count == 0).opacity(part);
            els.push(head.into_any_element());
            for (ix, hit) in past.hits.iter().enumerate() {
                let row = self.past_row(ix, hit, on == Some(ix), this_year, theme, cx);
                let row = row.when(part < 1., |el| el.opacity(part));
                els.push(ease::unless(live, row));
            }
            els.push(div().h(px(14.)).into_any_element());
        }
        let el = div()
            .id("found")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .children(els);
        Some(el.into_any_element())
    }

    fn past_row(
        &self,
        ix: usize,
        hit: &PastHit,
        on: bool,
        this_year: i64,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        const GONE: &str = "Deleted note. ";
        let title: SharedString = store::title(&hit.note).into();
        let day = dates::day(hit.version, this_year, self.settings.date_format);
        let gone = if hit.state == State::Here { "" } else { GONE };
        let says = format!("{gone}{}", hit.snippet.text);
        let ink = HighlightStyle {
            color: Some(theme.ink),
            ..HighlightStyle::default()
        };
        let found = hit.snippet.found.iter();
        let found = found.map(|at| (at.start + gone.len()..at.end + gone.len(), ink));
        let words = StyledText::new(says.clone()).with_highlights(found.collect::<Vec<_>>());
        let name = key("past", &(&hit.id, hit.version, hit.from));
        let ring = div()
            .absolute()
            .inset_0()
            .border_2()
            .border_color(theme.accent);
        let ring = turned("ring", on, motion::HOVER, ring, |el, part| {
            el.opacity(part).when(part <= 0., |el| el.invisible())
        });
        let line = div()
            .absolute()
            .bottom_0()
            .left(px(LEFT))
            .right(px(RIGHT))
            .h(px(1.))
            .bg(theme.line);
        let inside = div()
            .w_full()
            .pt(px(11.))
            .pb(px(12.))
            .pl(px(LEFT))
            .pr(px(RIGHT))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .text_size(px(16.))
                    .line_height(px(24.))
                    .child(div().flex_1().min_w_0().truncate().child(title.clone()))
                    .child(
                        div()
                            .flex_none()
                            .italic()
                            .text_size(px(14.))
                            .text_color(theme.soft)
                            .child(day.clone()),
                    ),
            )
            .child(
                div()
                    .mt(px(2.))
                    .text_size(px(14.5))
                    .line_height(px(20.))
                    .text_color(theme.soft)
                    .text_ellipsis()
                    .line_clamp(2)
                    .child(words),
            );
        div()
            .id(gpui::ElementId::NamedInteger("past".into(), name))
            .relative()
            .w_full()
            .cursor_pointer()
            .role(Role::ListBoxOption)
            .aria_label(title)
            .aria_description(format!("Previous version, {day}. {says}"))
            .aria_selected(on)
            .when(on, |el| el.aria_active_descendant())
            .child(glow(theme.hover, 0., 0.))
            .child(line)
            .child(appearing("came", motion::SEARCH, inside))
            .child(ring)
            // The search keeps the keyboard, or gives it to the versions.
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(cx.listener(move |this, _, window, cx| this.open_past(ix, window, cx)))
    }
}
