//! The panel for getting somewhere by typing: to a note by its name or by what
//! it says, to a folder or a tag, to the folder a note should move to, to a
//! command, to a theme, or to a template to start from.

use crate::commands::Command;
use crate::config::{Shown, Typography};
use crate::dates;
use crate::ease::{There, eased, turned, unfold};
use crate::editor::{Editor, EditorEvent};
use crate::formats::Formats;
use crate::glow::glow;
use crate::icons::{self, icon};
use crate::motion;
use crate::sheets::Sheet;
use crate::theme::Theme;
use gpui::{
    AnyElement, App, Context, Entity, EventEmitter, FocusHandle, Focusable, FontWeight,
    HighlightStyle, Pixels, Render, Role, ScrollHandle, ScrollStrategy, SharedString, StyledText,
    Subscription, Task, UniformListScrollHandle, Window, actions, div, prelude::*, px,
    uniform_list,
};
use notanib_core::fold::{Accents, Query, fold};
use notanib_core::library::{Ahead, Found, Hit, Library};
use notanib_core::store::NoteEntry;
use notanib_core::templates::Template;
use std::ops::Range;
use std::path::PathBuf;
use std::time::SystemTime;

actions!(
    finder,
    [
        ChooseNext,
        ChoosePrevious,
        ChooseNextPage,
        ChoosePreviousPage,
        ChooseBeside,
        ChooseBefore,
        Choose,
        CloseFinder
    ]
);

/// More than anyone reads through. Another word finds it sooner.
const MOST: usize = 50;
const WIDTH: Pixels = px(580.);
const TOP: Pixels = px(64.);
const FIELD_HEIGHT: Pixels = px(52.);
const FOOT_HEIGHT: Pixels = px(30.);
/// A row with one line, and one with what the note says under its name.
const SHORT_ROW: Pixels = px(34.);
const TALL_ROW: Pixels = px(54.);
const MARGIN: Pixels = px(18.);
/// How many rows are in view at most, short ones and tall ones.
const ROWS: (usize, usize) = (10, 7);

pub enum Kind {
    /// Any note. Before a word is typed, these.
    Notes(Vec<Hit>),
    /// Everything, a folder or a tag, and how many notes are in it.
    Shown(Vec<(Shown, usize)>),
    /// Where to move the note with this title, of these folders.
    Move { title: String, folders: Vec<String> },
    /// What can be done now.
    Commands(Vec<Offer>),
    /// The themes, and which of them is in use.
    Themes { all: Vec<Look>, now: Option<usize> },
    /// What a note can start from.
    Templates {
        all: Vec<Sheet>,
        /// Which of them the daily note starts from.
        daily: Option<usize>,
        /// Today's note is there already.
        started: bool,
    },
}

/// A command, with its name and shortcut as they are now.
#[derive(Clone)]
pub struct Offer {
    pub command: &'static Command,
    pub name: &'static str,
    pub keys: String,
}

#[derive(Clone)]
pub struct Look {
    pub id: String,
    pub name: String,
    pub colors: Theme,
}

impl Kind {
    pub fn is_like(&self, other: &Self) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(other)
    }
}

pub enum FinderEvent {
    /// The words that found it, and where they are in it.
    Note(PathBuf, Option<(String, Range<usize>)>),
    Shown(Shown),
    Move(String),
    Do(&'static Command),
    Theme(String),
    /// To start a note from it.
    Template(Template),
    /// To change them.
    Manage,
    /// To be seen while it is the chosen one.
    Preview(String),
    Closed,
}

enum Row {
    Note(Hit),
    Shown(Shown, usize),
    Folder(String),
    NewFolder(String),
    Command(Offer),
    Theme(Box<Look>, bool),
    /// And what there is to say about it.
    Template(Sheet, Option<&'static str>),
}

pub struct Finder {
    kind: Kind,
    /// None until the notes have been read.
    library: Option<Library>,
    /// The notes on screen whose text is ahead of their files.
    ahead: Vec<Ahead>,
    field: Entity<Editor>,
    rows: Vec<Row>,
    total: usize,
    chosen: usize,
    searching: Option<Task<()>>,
    /// Return was pressed before the search was over.
    choose_when_found: bool,
    list: UniformListScrollHandle,
    sheets: ScrollHandle,
    /// How many sheets are beside each other.
    across: usize,
    foots: There<SharedString>,
    /// It has a page to itself, this wide, and isn't over the others.
    pub within: Option<Pixels>,
    _edits: Subscription,
}

impl EventEmitter<FinderEvent> for Finder {}

impl Focusable for Finder {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.field.focus_handle(cx)
    }
}

impl Finder {
    pub fn new(
        kind: Kind,
        library: Option<Library>,
        ahead: Vec<Ahead>,
        beside: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let hint: SharedString = match &kind {
            Kind::Notes(_) if beside => "Open a note here".into(),
            Kind::Notes(_) => "Find a note by its name or its words".into(),
            Kind::Shown(_) => "Show a folder or a tag".into(),
            Kind::Move { title, .. } => format!("Move \u{201c}{title}\u{201d} to\u{2026}").into(),
            Kind::Commands(_) => "Search commands\u{2026}".into(),
            Kind::Themes { .. } => "Choose a theme".into(),
            Kind::Templates { .. } => "Choose a template".into(),
        };
        let field = cx.new(|cx| {
            let mut field = Editor::field("", window, cx);
            field.set_placeholder(hint.clone());
            field.set_label(hint);
            field
        });
        let edits = cx.subscribe(&field, |this, _, event, cx| {
            if matches!(event, EditorEvent::Edited) {
                this.chosen = 0;
                this.look(cx);
            }
        });
        let chosen = match &kind {
            Kind::Themes { now, .. } => now.unwrap_or(0),
            _ => 0,
        };
        let mut this = Self {
            kind,
            library,
            ahead,
            within: None,
            field,
            rows: Vec::new(),
            total: 0,
            chosen,
            searching: None,
            choose_when_found: false,
            list: UniformListScrollHandle::new(),
            sheets: ScrollHandle::new(),
            across: 4,
            foots: There::default(),
            _edits: edits,
        };
        this.look(cx);
        this
    }

    pub fn kind(&self) -> &Kind {
        &self.kind
    }

    /// The notes have been read, or read again.
    pub fn set_library(&mut self, library: Library, cx: &mut Context<Self>) {
        self.library = Some(library);
        if matches!(self.kind, Kind::Notes(_)) {
            self.look(cx);
        }
    }

    fn typed(&self, cx: &App) -> String {
        self.field.read(cx).text().to_string()
    }

    fn look(&mut self, cx: &mut Context<Self>) {
        let typed = self.typed(cx);
        let query = Query::new(&typed);
        match &self.kind {
            Kind::Notes(recent) if query.is_empty() => {
                let rows = recent.iter().cloned().map(Row::Note).collect();
                self.show(rows, recent.len(), cx);
            }
            Kind::Notes(_) => {
                let library = self.library.clone().unwrap_or_default();
                let ahead = self.ahead.clone();
                let (year, format) = (dates::this_year(), Formats::get(cx).dates);
                let search = cx.background_spawn(async move {
                    let named =
                        |entry: &NoteEntry| dates::named(&entry.folder, &entry.title, year, format);
                    let library = library.with(&ahead);
                    library.search_named(&query, MOST, &ahead, named)
                });
                // What was found before stays until then, so nothing flickers.
                self.searching = Some(cx.spawn(async move |this, cx| {
                    let Found { hits, total } = search.await;
                    this.update(cx, |this, cx| {
                        this.show(hits.into_iter().map(Row::Note).collect(), total, cx);
                    })
                    .ok();
                }));
            }
            Kind::Shown(all) => {
                let rows = matching(all, &query, |(shown, _)| shown.name())
                    .into_iter()
                    .map(|(shown, count)| Row::Shown(shown.clone(), *count))
                    .collect::<Vec<_>>();
                let total = rows.len();
                self.show(rows, total, cx);
            }
            Kind::Move { folders, .. } => {
                let mut rows = matching(folders, &query, |folder| folder_name(folder))
                    .into_iter()
                    .map(|folder| Row::Folder(folder.clone()))
                    .collect::<Vec<_>>();
                let new = typed.split('/').map(str::trim);
                let new = new.filter(|name| !name.is_empty()).collect::<Vec<_>>();
                let new = new.join("/");
                if !new.is_empty() && !folders.iter().any(|folder| same(folder, &new)) {
                    rows.push(Row::NewFolder(new));
                }
                let total = rows.len();
                self.show(rows, total, cx);
            }
            Kind::Commands(all) => {
                let rows = commands(all, &query).into_iter().cloned();
                let rows = rows.map(Row::Command).collect::<Vec<_>>();
                let total = rows.len();
                self.show(rows, total, cx);
            }
            Kind::Themes { all, now } => {
                let now = now.and_then(|now| all.get(now)).map(|look| &look.id);
                let rows = matching(all, &query, |look| look.name.clone()).into_iter();
                let rows =
                    rows.map(|look| Row::Theme(Box::new(look.clone()), Some(&look.id) == now));
                let rows = rows.collect::<Vec<_>>();
                let total = rows.len();
                self.show(rows, total, cx);
            }
            Kind::Templates {
                all,
                daily,
                started,
            } => {
                let daily = daily.and_then(|daily| all.get(daily));
                let says = |sheet: &Sheet| {
                    let is_daily = daily.is_some_and(|it| it.template == sheet.template);
                    is_daily.then_some(if *started {
                        "Daily note, already started"
                    } else {
                        "Daily note"
                    })
                };
                let rows = matching(all, &query, |sheet| sheet.template.name.clone());
                let rows = rows.into_iter();
                let rows = rows.map(|sheet| Row::Template(sheet.clone(), says(sheet)));
                let rows = rows.collect::<Vec<_>>();
                let total = rows.len();
                self.show(rows, total, cx);
            }
        }
    }

    fn show(&mut self, rows: Vec<Row>, total: usize, cx: &mut Context<Self>) {
        self.searching = None;
        self.rows = rows;
        self.total = total;
        self.choose(self.chosen, cx);
        if !self.is_waiting(cx) && std::mem::take(&mut self.choose_when_found) {
            self.take(self.chosen, cx);
        }
    }

    /// Whether what is listed isn't yet the answer to what is typed.
    pub fn is_waiting(&self, cx: &App) -> bool {
        let unread = self.library.is_none() && matches!(self.kind, Kind::Notes(_));
        self.searching.is_some() || unread && !self.typed(cx).trim().is_empty()
    }

    fn choose(&mut self, ix: usize, cx: &mut Context<Self>) {
        self.chosen = ix.min(self.rows.len().saturating_sub(1));
        if self.has_sheets() {
            self.sheets.scroll_to_item(self.chosen / self.across);
        } else {
            self.list
                .scroll_to_item(self.chosen, ScrollStrategy::Nearest);
        }
        // The keyboard stays in the field, so that is where a screen reader is.
        let says = match self.rows.get(self.chosen) {
            Some(row) => format!("{}, {} of {}", row.name(), self.chosen + 1, self.total),
            None => "Nothing found".to_owned(),
        };
        self.field.update(cx, |field, _| field.set_label(says));
        if let Some(Row::Theme(look, _)) = self.rows.get(self.chosen) {
            cx.emit(FinderEvent::Preview(look.id.clone()));
        }
        cx.notify();
    }

    /// Up from the first is the last, and the other way round.
    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        if self.has_sheets() {
            let next = up_or_down(self.chosen, by, self.across, self.rows.len());
            return self.choose(next, cx);
        }
        self.step_by_one(by, cx);
    }

    fn step_by_one(&mut self, by: isize, cx: &mut Context<Self>) {
        let last = self.rows.len().saturating_sub(1);
        let next = match self.chosen.checked_add_signed(by) {
            Some(next) if next <= last => next,
            Some(_) if by == 1 => 0,
            Some(_) => last,
            None if by == -1 => last,
            None => 0,
        };
        self.choose(next, cx);
    }

    fn has_sheets(&self) -> bool {
        matches!(self.kind, Kind::Templates { .. })
    }

    /// The templates have been read, or read again.
    pub fn set_sheets(&mut self, new: Vec<Sheet>, now: Option<usize>, cx: &mut Context<Self>) {
        if let Kind::Templates { all, daily, .. } = &mut self.kind
            && (*all != new || *daily != now)
        {
            (*all, *daily) = (new, now);
            self.look(cx);
        }
    }

    fn take(&mut self, ix: usize, cx: &mut Context<Self>) {
        if self.is_waiting(cx) {
            self.choose_when_found = true;
            return;
        }
        let event = match self.rows.get(ix) {
            Some(Row::Note(hit)) => {
                let found = hit.snippet.as_ref().map(|snippet| snippet.at.clone());
                FinderEvent::Note(hit.path.clone(), found.map(|at| (self.typed(cx), at)))
            }
            Some(Row::Shown(shown, _)) => FinderEvent::Shown(shown.clone()),
            Some(Row::Folder(folder) | Row::NewFolder(folder)) => FinderEvent::Move(folder.clone()),
            Some(Row::Command(offer)) => FinderEvent::Do(offer.command),
            Some(Row::Theme(look, _)) => FinderEvent::Theme(look.id.clone()),
            Some(Row::Template(sheet, _)) => FinderEvent::Template(sheet.template.clone()),
            None => return,
        };
        cx.emit(event);
    }

    fn row(&self, ix: usize, height: Pixels, theme: Theme, cx: &mut Context<Self>) -> AnyElement {
        let row = &self.rows[ix];
        let chosen = ix == self.chosen;
        let bold = |ranges: &[Range<usize>], color| {
            let style = HighlightStyle {
                font_weight: Some(FontWeight::BOLD),
                color,
                ..HighlightStyle::default()
            };
            ranges
                .iter()
                .map(move |range| (range.clone(), style))
                .collect::<Vec<_>>()
        };
        let (name, marks, beside, right, under) = match row {
            Row::Note(hit) => (
                SharedString::from(hit.title.clone()),
                bold(&hit.in_title, None),
                hit.folder.clone(),
                age(hit.modified),
                hit.snippet.as_ref(),
            ),
            Row::Shown(shown, count) => (
                row.name().into(),
                Vec::new(),
                match shown {
                    Shown::All => String::new(),
                    Shown::Folder(_) => "folder".to_owned(),
                    Shown::Tag(_) => "tag".to_owned(),
                },
                Formats::get(cx).numbers.write(*count),
                None,
            ),
            Row::Folder(_) | Row::NewFolder(_) => (
                row.name().into(),
                Vec::new(),
                String::new(),
                String::new(),
                None,
            ),
            Row::Command(offer) => (
                offer.name.into(),
                Vec::new(),
                String::new(),
                offer.keys.clone(),
                None,
            ),
            Row::Theme(look, _) => (
                look.name.clone().into(),
                Vec::new(),
                String::new(),
                String::new(),
                None,
            ),
            // Those are sheets, and not in a list.
            Row::Template(sheet, _) => (
                sheet.template.name.clone().into(),
                Vec::new(),
                String::new(),
                String::new(),
                None,
            ),
        };
        let theirs = match row {
            Row::Theme(look, now) => Some((look.colors, *now)),
            _ => None,
        };
        let is_command = matches!(row, Row::Command(_));
        let small = |text: String| {
            div()
                .text_size(px(11.))
                .text_color(theme.soft)
                .child(SharedString::from(text))
        };
        let mark = div().absolute().inset_0().bg(theme.row).child(
            div()
                .absolute()
                .left_0()
                .top_0()
                .w(px(3.))
                .h_full()
                .bg(theme.accent),
        );
        div()
            .id(("found", ix))
            .role(Role::ListBoxOption)
            .aria_label(name.clone())
            .aria_position_in_set(ix + 1)
            .aria_size_of_set(self.rows.len())
            .aria_selected(chosen)
            .relative()
            .flex()
            .flex_col()
            .justify_center()
            .w_full()
            .h(height)
            .px(MARGIN)
            .cursor_pointer()
            .child(glow(theme.hover, 0., 0.))
            .child(turned("chosen", chosen, motion::HOVER, mark, |el, part| {
                el.opacity(part)
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .font(Typography::get(cx).text)
                            .text_size(px(15.))
                            .line_height(px(22.))
                            .child(StyledText::new(name).with_highlights(marks)),
                    )
                    .child(small(beside).min_w_0().flex_1().truncate())
                    .children(theirs.map(|(colors, now)| {
                        let dots = [colors.paper, colors.ink, colors.accent].map(|color| {
                            let el = div().size(px(11.)).rounded_full().bg(color).border_1();
                            el.border_color(theme.edge.unwrap_or(theme.soft.opacity(0.35)))
                        });
                        let tick = icon(&icons::CHECK, theme.accent);
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .gap(px(5.))
                            .when(now, |el| el.child(div().mr(px(5.)).child(tick)))
                            .children(dots)
                    }))
                    .child(
                        small(right)
                            .flex_none()
                            .when(is_command, |el| el.text_size(px(13.))),
                    ),
            )
            .children(under.map(|snippet| {
                let text = SharedString::from(snippet.text.clone());
                let marks = bold(&snippet.found, Some(theme.accent));
                div()
                    .truncate()
                    .text_size(px(12.5))
                    .line_height(px(18.))
                    .text_color(theme.soft)
                    .child(StyledText::new(text).with_highlights(marks))
            }))
            .on_click(cx.listener(move |this, _, _, cx| this.take(ix, cx)))
            .into_any_element()
    }

    /// The line under the list, when there is something the list doesn't say.
    fn foot(&self, cx: &App) -> Option<String> {
        let typed = self.typed(cx);
        let unread = self.library.as_ref().map_or(0, Library::unread);
        let notes = matches!(self.kind, Kind::Notes(_)) && !typed.trim().is_empty();
        let mut says = Vec::new();
        if self.library.is_none() && notes {
            says.push("Reading the notes\u{2026}".to_owned());
        } else if self.rows.is_empty() && self.searching.is_none() {
            says.push(match &self.kind {
                Kind::Templates { all, .. } if all.is_empty() => {
                    "You have no templates yet.".to_owned()
                }
                Kind::Templates { .. } => "No template has that name.".to_owned(),
                Kind::Notes(_) if !notes => "There are no notes here yet.".to_owned(),
                _ => "Nothing found.".to_owned(),
            });
        } else if self.total > self.rows.len() {
            let total = Formats::get(cx).numbers.write(self.total);
            says.push(format!("The best {} of {total}.", self.rows.len()));
        }
        if notes && unread > 0 {
            says.push(match unread {
                1 => "1 note isn't on this computer or can't be read, so only its name was searched.".to_owned(),
                _ => format!("{} notes aren't on this computer or can't be read, so only their names were searched.", Formats::get(cx).numbers.write(unread)),
            });
        }
        (!says.is_empty()).then(|| says.join(" "))
    }
}

impl Row {
    fn name(&self) -> String {
        match self {
            Self::Note(hit) => hit.title.clone(),
            Self::Shown(shown, _) => shown.name(),
            Self::Folder(folder) => folder_name(folder),
            Self::NewFolder(folder) => format!("New folder \u{201c}{folder}\u{201d}"),
            Self::Command(offer) if offer.keys.is_empty() => offer.name.to_owned(),
            Self::Command(offer) => format!("{}, {}", offer.name, offer.keys),
            Self::Theme(look, _) => look.name.clone(),
            Self::Template(sheet, Some(says)) => format!("{}, {says}", sheet.template.name),
            Self::Template(sheet, None) => sheet.template.name.clone(),
        }
    }
}

/// The sheet a line or more under this one or over it. The last line may be
/// shorter, and then its last sheet is under all that have none under them.
fn up_or_down(at: usize, by: isize, across: usize, count: usize) -> usize {
    let last = count.saturating_sub(1);
    let lines = last / across;
    let line = (at / across).saturating_add_signed(by).min(lines);
    if line == at / across {
        at
    } else {
        (line * across + at % across).min(last)
    }
}

/// The top folder has a name of its own, but not one that says what it is.
fn folder_name(folder: &str) -> String {
    match folder {
        "" => "Top folder".to_owned(),
        folder => folder.to_owned(),
    }
}

/// Whether a disk that ignores case would say these are one folder.
fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// What has all the words, and first what starts with them.
fn matching<'a, T>(all: &'a [T], query: &Query, name: impl Fn(&T) -> String) -> Vec<&'a T> {
    let wanted = fold(query.raw(), Accents::Ignored);
    let mut found: Vec<(bool, &T)> = all
        .iter()
        .filter_map(|it| {
            let name = fold(&name(it), Accents::Ignored);
            let all = wanted.split(' ').all(|word| name.contains(word));
            let name = name.trim_start_matches('#');
            all.then(|| (!name.starts_with(wanted.trim_start_matches('#')), it))
        })
        .collect();
    found.sort_by_key(|(later, _)| *later);
    found.into_iter().map(|(_, it)| it).collect()
}

/// The commands someone may mean, the likeliest first: by how a name starts, by
/// how one of its words starts, by what is in it, and by what else it is known
/// as. Every word has to be there.
fn commands<'a>(all: &'a [Offer], query: &Query) -> Vec<&'a Offer> {
    let wanted = fold(query.raw(), Accents::Ignored);
    let wanted = wanted.trim();
    if wanted.is_empty() {
        return all.iter().collect();
    }
    let starts = |text: &str, word: &str| text.split(' ').any(|it| it.starts_with(word));
    let mut found: Vec<(u8, &Offer)> = all
        .iter()
        .filter_map(|offer| {
            let name = fold(offer.name, Accents::Ignored);
            let every = |fits: &dyn Fn(&str) -> bool| wanted.split_whitespace().all(fits);
            let rank = if name.starts_with(wanted) {
                0
            } else if every(&|word| starts(&name, word)) {
                1
            } else if every(&|word| name.contains(word)) {
                2
            } else if every(&|word| name.contains(word) || starts(offer.command.also, word)) {
                3
            } else {
                return None;
            };
            Some((rank, offer))
        })
        .collect();
    found.sort_by_key(|(rank, _)| *rank);
    found.into_iter().map(|(_, offer)| offer).collect()
}

/// How long ago, in the words someone would remember it by.
fn age(then: SystemTime) -> String {
    let hours = then.elapsed().unwrap_or_default().as_secs() / 3600;
    let days = hours / 24;
    let (count, unit) = match (days, hours) {
        (0, 0) => return "just now".to_owned(),
        (0, hours) => (hours, "hour"),
        (1..14, _) => (days, "day"),
        (14..61, _) => (days / 7, "week"),
        (61..730, _) => (days * 10 / 304, "month"),
        _ => (days / 365, "year"),
    };
    let s = if count == 1 { "" } else { "s" };
    format!("{count} {unit}{s} ago")
}

impl Render for Finder {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::get(cx);
        if self.has_sheets() {
            return self.draw_sheets(theme, window, cx).into_any_element();
        }
        let tall = self
            .rows
            .iter()
            .any(|row| matches!(row, Row::Note(hit) if hit.snippet.is_some()));
        let (height, most) = if tall {
            (TALL_ROW, ROWS.1)
        } else {
            (SHORT_ROW, ROWS.0)
        };
        let view = window.viewport_size();
        let room = view.height - TOP - FIELD_HEIGHT - FOOT_HEIGHT - px(24.);
        let shown = ((room / height) as usize).clamp(1, most);
        let page = shown.saturating_sub(1).max(1) as isize;
        let foot = self.foot(cx).map(SharedString::from);
        let foot = self.foots.follow(foot, motion::SEARCH, window, cx);
        let count = self.rows.len();
        let tall = height * count.min(shown) as f32;
        let found = div().id("found").flex_none().overflow_hidden().child(
            uniform_list(
                "found-rows",
                count,
                cx.processor(move |this, range: Range<usize>, _, cx| {
                    range
                        .filter(|ix| *ix < this.rows.len())
                        .map(|ix| this.row(ix, height, theme, cx))
                        .collect::<Vec<_>>()
                }),
            )
            .track_scroll(&self.list)
            .size_full(),
        );
        let found = found.when(count > 0, |el| {
            el.role(Role::ListBox)
                .aria_label("Found")
                .aria_size_of_set(count)
        });
        // It opens as far as there is something to show.
        let found = eased(
            "found-height",
            tall.as_f32(),
            motion::SEARCH,
            found,
            |el, tall| el.h(px(tall)).mb(px(tall.min(6.))),
        );
        let over = self.within.is_none();
        let room = self.within.unwrap_or(view.width);
        div()
            .id("finder")
            .key_context("Finder")
            .role(Role::Dialog)
            .aria_label("Find")
            .occlude()
            .absolute()
            .top(TOP)
            .left(((room - WIDTH) / 2.).max(px(16.)))
            .w(WIDTH.min(room - px(32.)))
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(10.))
            .bg(theme.paper)
            .border_1()
            .border_color(theme.edge.unwrap_or(theme.soft.opacity(0.35)))
            .when(over, |el| el.shadow_lg())
            .on_mouse_down_out(cx.listener(|_, _, _, cx| cx.emit(FinderEvent::Closed)))
            .on_action(cx.listener(|this, _: &ChooseNext, _, cx| this.step(1, cx)))
            .on_action(cx.listener(|this, _: &ChoosePrevious, _, cx| this.step(-1, cx)))
            .on_action(cx.listener(move |this, _: &ChooseNextPage, _, cx| this.step(page, cx)))
            .on_action(cx.listener(move |this, _: &ChoosePreviousPage, _, cx| {
                this.step(-page, cx);
            }))
            .on_action(cx.listener(|this, _: &Choose, _, cx| this.take(this.chosen, cx)))
            .on_action(cx.listener(|_, _: &CloseFinder, _, cx| cx.emit(FinderEvent::Closed)))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .h(FIELD_HEIGHT)
                    .px(MARGIN)
                    .font(Typography::get(cx).text)
                    .text_size(px(18.))
                    .line_height(px(26.))
                    .child(div().flex_1().h(px(26.)).child(self.field.clone())),
            )
            .child(found)
            .children(foot.map(|(foot, part, _)| {
                let el = div()
                    .flex_none()
                    .min_h(FOOT_HEIGHT)
                    .px(MARGIN)
                    .pt(px(2.))
                    .pb(px(10.))
                    .text_size(px(12.))
                    .text_color(theme.soft)
                    .opacity(part)
                    .child(foot);
                unfold("foot", part, el)
            }))
            .into_any_element()
    }
}

/// The templates as sheets beside each other.
mod sheets {
    use super::*;

    const WIDTH: Pixels = px(760.);
    const FIELD: Pixels = px(56.);
    const SIDE: Pixels = px(24.);
    const GAPS: (f32, f32) = (20., 18.);
    /// The most that is in view without scrolling.
    const MOST: f32 = 500.;
    /// Under a sheet, for its name and what there is to say about it.
    const NAMES: f32 = 54.;
    /// Around a sheet, for the ring.
    const AROUND: f32 = 4.;

    impl Finder {
        pub(super) fn draw_sheets(
            &mut self,
            theme: Theme,
            window: &mut Window,
            cx: &mut Context<Self>,
        ) -> impl IntoElement + use<> {
            let view = window.viewport_size();
            let wide = WIDTH.min(view.width - px(40.));
            let inside = f32::from(wide - SIDE * 2.) - 2.;
            let (across, high) = match inside {
                600.0.. => (4, 196.),
                400.0.. => (3, 172.),
                _ => (2, 172.),
            };
            self.across = across;
            let one = ((inside - GAPS.0 * (across - 1) as f32) / across as f32).floor();
            let count = self.rows.len();
            let sheets = self.rows.iter().enumerate().map(|(ix, row)| {
                let el = match row {
                    Row::Template(sheet, says) => self.sheet(ix, sheet, *says, theme, cx),
                    _ => div().id(ix),
                };
                el.w(px(one)).into_any_element()
            });
            let mut sheets = sheets.collect::<Vec<_>>().into_iter();
            let lines = count.div_ceil(across);
            let rows = (0..lines).map(|line| {
                div()
                    .flex()
                    .flex_none()
                    .gap(px(GAPS.0))
                    .px(SIDE)
                    .pt(px(if line == 0 { 22. } else { GAPS.1 }))
                    .when(line + 1 == lines, |el| el.pb(px(18.)))
                    .children(sheets.by_ref().take(across))
            });
            let rows = rows.collect::<Vec<_>>();
            let tall = match lines as f32 {
                0. => 0.,
                lines => lines * (high + NAMES) + (lines - 1.) * GAPS.1 + 40.,
            };
            let room = f32::from(view.height - TOP - FIELD - px(40. + 24.));
            let tall = tall.min(MOST).min(room.max(high));
            let found = div()
                .id("templates")
                .flex_none()
                .overflow_y_scroll()
                .track_scroll(&self.sheets)
                .children(rows)
                .when(count > 0, |el| {
                    el.role(Role::ListBox)
                        .aria_label("Templates")
                        .aria_size_of_set(count)
                });
            let found = eased(
                "templates-height",
                tall,
                motion::SEARCH,
                found,
                |el, tall| el.h(px(tall)),
            );
            let nothing = self.foot(cx).map(SharedString::from);
            let nothing = self.foots.follow(nothing, motion::SEARCH, window, cx);
            let nothing = nothing.map(|(says, part, _)| {
                let el = div()
                    .px(SIDE)
                    .py(px(26.))
                    .font(Typography::get(cx).text)
                    .text_size(px(16.))
                    .text_color(theme.soft)
                    .opacity(part)
                    .child(says);
                unfold("nothing", part, el)
            });
            let hint = |keys: &'static str, says: &'static str| {
                div()
                    .flex()
                    .gap(px(5.))
                    .child(div().text_color(theme.ink).child(keys))
                    .child(says)
            };
            let hints = inside >= 460.;
            let foot = div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(18.))
                .h(px(40.))
                .px(SIDE)
                .border_t_1()
                .border_color(theme.line)
                .text_size(px(13.))
                .text_color(theme.soft)
                .when(hints, |el| {
                    el.child(hint("\u{2190} \u{2192}", "to move"))
                        .child(hint("\u{21a9}", "to start"))
                        .child(hint("esc", "to close"))
                })
                .child(div().flex_1())
                .child(
                    div()
                        .id("manage-templates")
                        .role(Role::Button)
                        .aria_label("Manage Templates\u{2026}")
                        .relative()
                        .px(px(8.))
                        .py(px(3.))
                        .mr(px(-8.))
                        .rounded(px(6.))
                        .cursor_pointer()
                        .text_color(theme.accent)
                        .child(glow(theme.hover, 6., 0.))
                        .child("Manage Templates\u{2026}")
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(FinderEvent::Manage))),
                );
            div()
                .id("finder")
                .key_context("Finder Sheets")
                .role(Role::Dialog)
                .aria_label("Choose a template")
                .occlude()
                .absolute()
                .top(TOP)
                .left((view.width - wide) / 2.)
                .w(wide)
                .flex()
                .flex_col()
                .overflow_hidden()
                .rounded(px(10.))
                .bg(theme.paper)
                .border_1()
                .border_color(theme.edge.unwrap_or(theme.soft.opacity(0.35)))
                .shadow_lg()
                .on_mouse_down_out(cx.listener(|_, _, _, cx| cx.emit(FinderEvent::Closed)))
                .on_action(cx.listener(|this, _: &ChooseNext, _, cx| this.step(1, cx)))
                .on_action(cx.listener(|this, _: &ChoosePrevious, _, cx| this.step(-1, cx)))
                .on_action(cx.listener(|this, _: &ChooseNextPage, _, cx| this.step(2, cx)))
                .on_action(cx.listener(|this, _: &ChoosePreviousPage, _, cx| this.step(-2, cx)))
                .on_action(cx.listener(|this, _: &ChooseBeside, _, cx| this.step_by_one(1, cx)))
                .on_action(cx.listener(|this, _: &ChooseBefore, _, cx| this.step_by_one(-1, cx)))
                .on_action(cx.listener(|this, _: &Choose, _, cx| this.take(this.chosen, cx)))
                .on_action(cx.listener(|_, _: &CloseFinder, _, cx| cx.emit(FinderEvent::Closed)))
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .h(FIELD)
                        .px(SIDE)
                        .border_b_1()
                        .border_color(theme.line)
                        .font(Typography::get(cx).text)
                        .text_size(px(18.))
                        .line_height(px(26.))
                        .child(div().flex_1().h(px(26.)).child(self.field.clone())),
                )
                .child(found)
                .children(nothing)
                .child(foot)
        }

        fn sheet(
            &self,
            ix: usize,
            sheet: &Sheet,
            says: Option<&'static str>,
            theme: Theme,
            cx: &mut Context<Self>,
        ) -> gpui::Stateful<gpui::Div> {
            let chosen = ix == self.chosen;
            let name = SharedString::from(sheet.template.name.clone());
            let ring = div()
                .absolute()
                .inset(px(-AROUND))
                .rounded(px(7. + AROUND))
                .border_2()
                .border_color(theme.accent);
            let ring = turned("ring", chosen, motion::MARK, ring, |el, part| {
                el.opacity(part)
            });
            div()
                .id(("template", ix))
                .role(Role::ListBoxOption)
                .aria_label(name.clone())
                .aria_position_in_set(ix + 1)
                .aria_size_of_set(self.rows.len())
                .aria_selected(chosen)
                .flex()
                .flex_col()
                .flex_none()
                .cursor_pointer()
                .child(
                    div()
                        .relative()
                        .w_full()
                        .h(px(if self.across == 4 { 196. } else { 172. }))
                        .child(paper(sheet.draw(theme, cx), theme))
                        .child(ring),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .h(px(NAMES))
                        .pt(px(9.))
                        .font(Typography::get(cx).text)
                        .child(
                            div()
                                .truncate()
                                .text_size(px(16.))
                                .line_height(px(22.))
                                .child(name),
                        )
                        .children(says.map(|says| {
                            div()
                                .truncate()
                                .text_size(px(14.))
                                .line_height(px(20.))
                                .text_color(theme.soft)
                                .child(says)
                        })),
                )
                .on_click(cx.listener(move |this, _, _, cx| this.take(ix, cx)))
        }
    }

    /// What is written lies on the list's ground, with a thin edge.
    pub fn paper(written: AnyElement, theme: Theme) -> impl IntoElement {
        div()
            .size_full()
            .overflow_hidden()
            .rounded(px(7.))
            .bg(theme.list)
            .border_1()
            .border_color(theme.edge.unwrap_or(theme.line))
            .child(written)
    }
}
pub use sheets::paper;

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn up_and_down_stay_among_the_sheets() {
        // Four across, and two in the last line.
        let go = |at, by| up_or_down(at, by, 4, 6);
        assert_eq!((go(0, 1), go(1, 1), go(2, 1), go(3, 1)), (4, 5, 5, 5));
        assert_eq!((go(5, -1), go(4, -1), go(4, 1), go(2, -1)), (1, 0, 4, 2));
        assert_eq!((go(0, 2), up_or_down(0, 1, 4, 0)), (4, 0));
    }

    #[test]
    fn ages_read_as_people_say_them() {
        let ago = |days: f64| {
            let then = Duration::from_secs_f64(days * 86400.);
            age(SystemTime::now() - then)
        };
        assert_eq!(ago(0.), "just now");
        assert_eq!(ago(0.05), "1 hour ago");
        assert_eq!(ago(1.5), "1 day ago");
        assert_eq!(ago(15.), "2 weeks ago");
        assert_eq!(ago(62.), "2 months ago");
        assert_eq!(ago(729.), "23 months ago");
        assert_eq!(ago(3. * 365.3), "3 years ago");
        // A clock that was wrong when the note was written.
        let ahead = SystemTime::now() + Duration::from_secs(9000);
        assert_eq!(age(ahead), "just now");
    }

    #[test]
    fn commands_are_found_by_what_people_call_them() {
        let all = crate::commands::for_palette().map(|command| Offer {
            command,
            name: command.name(crate::config::Pasting::default()),
            keys: String::new(),
        });
        let all = all.collect::<Vec<_>>();
        let first = |query: &str| {
            let found = commands(&all, &Query::new(query));
            found.first().map(|offer| offer.name)
        };
        assert_eq!(first(""), Some("Toggle Focus Mode"));
        assert_eq!(first("theme"), Some("Switch Theme\u{2026}"));
        assert_eq!(first("sidebar"), Some("Toggle Sidebar"));
        assert_eq!(first("ribbon"), Some("Toggle Bookmark"));
        assert_eq!(first("dark"), Some("Settings\u{2026}"));
        assert_eq!(first("BO"), Some("Bold"));
        assert_eq!(first("focus toggle"), Some("Toggle Focus Mode"));
        assert_eq!(first("zzz"), None);
    }

    #[test]
    fn places_match_without_accents() {
        let all = ["work/nhật ký", "nhật ký", "Recipes"].map(str::to_owned);
        let names = |query: &str| {
            let found = matching(&all, &Query::new(query), Clone::clone);
            found.into_iter().cloned().collect::<Vec<_>>()
        };
        assert_eq!(names("nhat"), ["nhật ký", "work/nhật ký"]);
        assert_eq!(names("").len(), 3);
        assert!(names("zz").is_empty());
    }
}
