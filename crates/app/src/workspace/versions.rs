//! Version History: the versions of a note take the place of the list of notes,
//! and the page shows the one that is chosen, alone or beside the note as it is
//! now. What comes back from there goes into the note as one edit, so it can be
//! undone, and what the note said before becomes a version first.

use super::options::track;
use super::question::{Question, filled};
use super::rows::stroke;
use super::sidebar::{LEFT, RIGHT};
use super::title_bar::{press, tip};
use super::*;
use crate::commands::COMPUTER;
use crate::dates;
use crate::ease::{Few, Seen, marks};
use crate::editor::{Offers, Pair};
use crate::icons::{self, icon};
use crate::motion::Moving;
use gpui::{ListAlignment, ListState, MouseButton, Pixels, list};
use notanib_core::compare::{Row, restored, side_by_side};
use notanib_core::count;
use notanib_core::history::{Id, Log};

/// The first of the two pages, which are 0 and 1.
const LEFT_PAGE: usize = 0;
/// How high a row is.
const ROW: f32 = 45.;
/// The bar over the page.
const HEAD: f32 = 54.;
/// On a page narrower than this its button says less.
const SHORT: f32 = 620.;
/// Beside the list that lies over the page, it has room for its buttons from
/// here on, and for the date from there.
const COVERED: f32 = 250.;
const NAMED: f32 = 400.;
/// How much of what is deleted a question repeats, in letters.
const REPEATED: usize = 70;

/// One version in the list.
#[derive(Clone, Copy)]
struct One {
    at: SystemTime,
    words: usize,
}

enum Line {
    /// "Yesterday", or what is over the numbers.
    Head(SharedString, bool),
    /// None is how the note is now.
    Version(Option<One>),
    Nothing,
}

/// Everything that makes a difference for what the page shows.
#[derive(Clone, Copy, PartialEq)]
struct Key {
    at: Option<SystemTime>,
    compare: bool,
    version: u64,
    markdown: bool,
}

/// What the page shows.
struct View {
    key: Key,
    old: Rc<str>,
    now: Rc<str>,
    rows: Rc<[Row]>,
    /// The version, and the note as it is now if they are compared.
    editors: Vec<Entity<Editor>>,
}

/// Words that were searched for, and where they are in the version.
#[derive(Clone)]
pub(super) struct Sought {
    pub words: String,
    pub from: usize,
}

/// Version History while it is open.
pub(super) struct Versions {
    note: PathBuf,
    id: Option<Id>,
    /// The note was deleted.
    gone: bool,
    /// The page it is on.
    side: usize,
    log: Option<Arc<Log>>,
    /// The newest first, without one that says what the note says now.
    all: Vec<One>,
    /// How many words the note has now.
    words: usize,
    lines: Rc<[Line]>,
    list: ListState,
    /// The one on the page. None is how the note is now.
    at: Option<SystemTime>,
    chosen: bool,
    compare: bool,
    sought: Option<Sought>,
    /// The paragraph that just came back, as it is in the version.
    landed: Option<Range<usize>>,
    /// The paragraph its menu is about, by its row.
    passage: Option<usize>,
    /// The note's text that the list was made for.
    seen: Option<u64>,
    /// Some of it was deleted, so what is on the page may be as well.
    stale: bool,
    asked: Option<Key>,
    view: Option<View>,
    reading: Option<Task<()>>,
    making: Option<Task<()>>,
    /// The list was away, and will be again.
    before: (bool, bool, bool, bool),
}

/// What Undo takes back.
enum Undo {
    Words {
        note: PathBuf,
        version: u64,
        /// It was the whole note, from this version.
        back: Option<(SystemTime, bool)>,
    },
    File(PathBuf),
}

/// The bar over the page, as far as it can be seen.
#[derive(Clone, PartialEq)]
struct Bar {
    side: usize,
    says: SharedString,
    compare: Option<bool>,
    restore: Option<&'static str>,
}

/// What stays when it closes.
pub(super) struct Shelf {
    pub focus: FocusHandle,
    bar: There<Bar>,
    marks: Few<Option<SystemTime>>,
    more: ease::Mark,
    /// The list turning from the notes to the versions, and back.
    turn: Moving,
    turned: bool,
    undo: Option<Undo>,
    /// It closed, maybe with the keyboard in it.
    lost: bool,
}

impl Shelf {
    pub fn new(cx: &mut App) -> Self {
        Self {
            focus: cx.focus_handle().tab_stop(true),
            bar: There::default(),
            marks: Few::default(),
            more: ease::Mark::default(),
            turn: Moving::at(1.),
            turned: false,
            undo: None,
            lost: false,
        }
    }
}

/// A paragraph without the space around it.
fn trimmed(text: &str, range: &Range<usize>) -> Range<usize> {
    let words = &text[range.clone()];
    let start = range.start + words.len() - words.trim_start().len();
    start..(range.start + words.trim_end().len()).max(start)
}

fn shortened(passage: &str) -> String {
    let passage = passage.split_whitespace().collect::<Vec<_>>().join(" ");
    if passage.chars().count() <= REPEATED {
        return passage;
    }
    let cut: String = passage.chars().take(REPEATED).collect();
    let cut = cut.rsplit_once(' ').map_or(cut.as_str(), |(cut, _)| cut);
    format!("{cut}\u{2026}")
}

impl Workspace {
    // Opening and leaving.

    pub(super) fn show_open_versions(
        &mut self,
        _: &ShowVersions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(path) = self.current().map(Path::to_owned) {
            self.show_versions(&path, window, cx);
        }
    }

    pub(super) fn show_versions(
        &mut self,
        note: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_version(note, None, None, None, window, cx);
    }

    /// Opens it at one version. `gone` are the versions of a deleted note.
    pub(super) fn show_version(
        &mut self,
        note: &Path,
        gone: Option<Id>,
        at: Option<SystemTime>,
        sought: Option<Sought>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.finish_renaming(window, cx);
        self.close_find_bar(window, cx);
        self.close_link_bar(window, cx);
        self.tools = None;
        let before = match self.versions.take() {
            Some(versions) => versions.before,
            None => self.layout(),
        };
        self.bring_list(cx);
        if gone.is_none() && self.current() != Some(note) {
            self.open_at(note, Spot::Here, false, window, cx);
        }
        self.versions = Some(Versions {
            note: note.to_owned(),
            gone: gone.is_some(),
            id: gone,
            side: self.state.open.at(),
            log: None,
            all: Vec::new(),
            words: 0,
            lines: Rc::new([]),
            list: ListState::new(0, ListAlignment::Top, px(200.)),
            at,
            chosen: at.is_some(),
            compare: false,
            sought,
            landed: None,
            passage: None,
            seen: None,
            stale: false,
            asked: None,
            view: None,
            reading: None,
            making: None,
            before,
        });
        window.focus(&self.shelf.focus.clone(), cx);
        self.follow_versions(window, cx);
        cx.notify();
    }

    /// Back to the notes, or to the search it was opened from.
    pub(super) fn leave_versions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(versions) = self.drop_versions(window, cx) else {
            return;
        };
        let (hidden, over, quiet, outline) = versions.before;
        self.state.sidebar_hidden = hidden;
        self.list_over = over;
        self.state.outline = outline;
        self.set_quiet(quiet, cx);
        if self.search.is_some() {
            window.focus(&self.search_field.focus_handle(cx), cx);
        } else {
            self.focus_note(window, cx);
        }
    }

    /// Ends it where it is. What had the keyboard in it gives that to the page.
    pub(super) fn drop_versions(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Versions> {
        self.versions.as_ref()?;
        self.close_find_bar(window, cx);
        let versions = self.versions.take()?;
        let on_page = |view: &View| {
            let mut editors = view.editors.iter();
            editors.any(|editor| editor.focus_handle(cx).is_focused(window))
        };
        if self.shelf.focus.is_focused(window) || versions.view.as_ref().is_some_and(on_page) {
            self.focus_note(window, cx);
        }
        self.fade_in(Some(versions.side), cx);
        cx.notify();
        Some(versions)
    }

    /// The list is wanted for something else.
    pub(super) fn forget_versions(&mut self, cx: &mut Context<Self>) {
        if let Some(versions) = self.versions.take() {
            self.shelf.lost = true;
            self.fade_in(Some(versions.side), cx);
            cx.notify();
        }
    }

    /// The folder with the note isn't one of ours any more.
    pub(super) fn leave_versions_in(&mut self, folder: &Path, cx: &mut Context<Self>) {
        let versions = self.versions.as_ref();
        if versions.is_some_and(|versions| versions.note.starts_with(folder)) {
            self.forget_versions(cx);
        }
    }

    /// The note has another place, and so have its versions.
    pub(super) fn versions_moved(&mut self, from: &Path, to: &Path) {
        if let Some(versions) = self.versions.as_mut().filter(|it| it.note == from) {
            versions.note = to.to_owned();
        }
    }

    /// The text on the page: a version while one is read, or else the note.
    pub(super) fn read_on_page(&self) -> Option<Entity<Editor>> {
        let view = self.versions.as_ref().and_then(|it| it.view.as_ref());
        match view {
            Some(view) => view.editors.first().cloned(),
            None => self.note.as_ref().map(|note| note.editor.clone()),
        }
    }

    /// Every text on the pages, as they are seen.
    pub(super) fn editors_to_press(&self) -> Vec<Entity<Editor>> {
        let covered = self.versions.as_ref().map(|it| it.side);
        let covered = covered.filter(|_| self.version_editors().next().is_some());
        let sides = [LEFT_PAGE, 1 - LEFT_PAGE].into_iter();
        let notes = sides.filter(|side| Some(*side) != covered);
        let notes = notes.filter_map(|side| self.editor_on(side));
        notes.chain(self.version_editors()).cloned().collect()
    }

    pub(super) fn version_editors(&self) -> impl Iterator<Item = &Entity<Editor>> {
        let view = self.versions.as_ref().and_then(|it| it.view.as_ref());
        view.into_iter().flat_map(|view| &view.editors)
    }

    /// What has the keyboard while it is open.
    pub(super) fn versions_focus(&self, cx: &App) -> Option<FocusHandle> {
        self.versions.as_ref()?;
        if self.list_shown() {
            return Some(self.shelf.focus.clone());
        }
        Some(self.version_editors().next()?.focus_handle(cx))
    }

    pub(super) fn read_version(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The list may lie over it.
        self.list_over = false;
        if let Some(editor) = self.version_editors().next() {
            window.focus(&editor.focus_handle(cx), cx);
        }
    }

    // Reading.

    /// Keeps the list and the page with what is chosen and what the note says.
    pub(super) fn follow_versions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.shelf.lost)
            && self.versions.is_none()
            && (self.shelf.focus.is_focused(window) || window.focused(cx).is_none())
        {
            self.focus_note(window, cx);
        }
        if let Some(Undo::Words { note, version, .. }) = &self.shelf.undo {
            let same = |it: &OpenNote| it.path == *note && it.editor.read(cx).version() == *version;
            if !self.notes_shown().any(same) {
                self.shelf.undo = None;
                self.over(About::Restored);
            }
        }
        let at = self.state.open.at();
        let Some(versions) = &mut self.versions else {
            return;
        };
        let there = self.note.as_ref().map(|note| &note.path) == Some(&versions.note);
        let coming = self
            .opening
            .as_ref()
            .is_some_and(|it| it.path == versions.note);
        if !there && coming && !versions.gone {
            versions.side = at;
            return;
        }
        let Some(versions) = &self.versions else {
            return;
        };
        let here = versions.side == at;
        if !here || !versions.gone && !there || self.quiet {
            self.drop_versions(window, cx);
            return;
        }
        let version = match &self.note {
            Some(note) if !versions.gone => note.editor.read(cx).version(),
            _ => 0,
        };
        if versions.seen != Some(version) {
            self.read_versions(version, cx);
        }
        let markdown = self.state.is_markdown();
        let Some(versions) = &self.versions else {
            return;
        };
        let key = Key {
            at: versions.at,
            compare: versions.compare && versions.at.is_some() && !versions.gone,
            version,
            markdown,
        };
        let ready = versions.chosen && (key.at.is_none() || versions.log.is_some());
        if ready && versions.asked != Some(key) {
            self.make_view(key, cx);
        }
    }

    /// What the note says now. A deleted one says nothing.
    fn says_now(&self, cx: &App) -> Option<Rope> {
        let versions = self.versions.as_ref()?;
        let note = self.note.as_ref().filter(|_| !versions.gone)?;
        Some(note.editor.read(cx).text().clone())
    }

    fn read_versions(&mut self, version: u64, cx: &mut Context<Self>) {
        let now = self.says_now(cx);
        let Some(versions) = &mut self.versions else {
            return;
        };
        versions.seen = Some(version);
        let (note, id) = (versions.note.clone(), versions.id.clone());
        let gone = versions.gone;
        let asked = self.keeper.ask(move |history| {
            let id = if gone { id } else { history.of(&note) }?;
            let log = history.read(&id).ok()?;
            Some((id, log))
        });
        let work = cx.background_spawn(async move {
            let found = asked.recv().ok().flatten();
            let words = now.as_ref().map_or(0, |now| count::words(&now.to_string()));
            let mut all = Vec::new();
            if let Some((_, log)) = &found {
                log.each(|version, text| {
                    all.push(One {
                        at: version.at,
                        words: count::words(text),
                    });
                    true
                });
                let last = log.last();
                if now.is_some_and(|now| last.is_some_and(|(_, last)| now == last.as_str())) {
                    all.pop();
                }
            }
            all.reverse();
            (found, all, words)
        });
        let read = cx.spawn(async move |this, cx| {
            let (found, all, words) = work.await;
            this.update(cx, |this, cx| {
                let (id, log) = found.unzip();
                this.versions_read(id, log, all, words, cx);
            })
            .ok();
        });
        if let Some(versions) = &mut self.versions {
            versions.reading = Some(read);
        }
    }

    fn versions_read(
        &mut self,
        id: Option<Id>,
        log: Option<Log>,
        all: Vec<One>,
        words: usize,
        cx: &mut Context<Self>,
    ) {
        let format = self.settings.date_format;
        let Some(versions) = &mut self.versions else {
            return;
        };
        versions.id = id;
        versions.log = log.map(Arc::new);
        versions.words = words;
        // Deleted, or thinned out: the one before it, or after.
        let there = |at: SystemTime| all.iter().any(|one| one.at == at);
        if let Some(at) = versions.at.filter(|at| !there(*at)) {
            let older = all.iter().find(|one| one.at < at);
            versions.at = older.or(all.last()).map(|one| one.at);
        } else if !versions.chosen {
            versions.at = all.first().map(|one| one.at);
        }
        versions.chosen = true;
        if std::mem::take(&mut versions.stale) {
            versions.asked = None;
        }
        versions.all = all;
        let mut lines = Vec::new();
        if !versions.gone {
            lines.push(Line::Head("Now".into(), true));
            lines.push(Line::Version(None));
        }
        let mut day = String::new();
        for one in &versions.all {
            let its = dates::day_in_words(one.at, format);
            if its != day {
                day.clone_from(&its);
                lines.push(Line::Head(its.into(), versions.gone && lines.is_empty()));
            }
            lines.push(Line::Version(Some(*one)));
        }
        if versions.all.is_empty() {
            lines.push(Line::Nothing);
        }
        let top = versions.list.logical_scroll_top();
        versions.list.reset(lines.len());
        versions.list.scroll_to(top);
        versions.lines = lines.into();
        self.show_version_row();
        cx.notify();
    }

    fn show_version_row(&self) {
        let Some(versions) = &self.versions else {
            return;
        };
        let is_it = |line: &Line| matches!(line, Line::Version(one) if one.map(|one| one.at) == versions.at);
        if let Some(row) = versions.lines.iter().position(is_it) {
            // With the day over it.
            versions.list.scroll_to_reveal_item(row.saturating_sub(1));
            versions.list.scroll_to_reveal_item(row);
        }
    }

    fn pick_version(&mut self, at: Option<SystemTime>, cx: &mut Context<Self>) {
        if let Some(versions) = &mut self.versions {
            versions.at = at;
            versions.sought = None;
            cx.notify();
        }
        self.show_version_row();
    }

    pub(super) fn step_versions(&mut self, by: isize, cx: &mut Context<Self>) {
        let Some(versions) = &self.versions else {
            return;
        };
        let now = (!versions.gone).then_some(None);
        let all = versions.all.iter().map(|one| Some(one.at));
        let all: Vec<_> = now.into_iter().chain(all).collect();
        let Some(last) = all.len().checked_sub(1) else {
            return;
        };
        let on = all.iter().position(|at| *at == versions.at).unwrap_or(0);
        self.pick_version(all[on.saturating_add_signed(by).min(last)], cx);
    }

    /// Reads a version and sees what is different, away from the window.
    fn make_view(&mut self, key: Key, cx: &mut Context<Self>) {
        let now = self.says_now(cx);
        let Some(versions) = &mut self.versions else {
            return;
        };
        versions.asked = Some(key);
        let log = versions.log.clone();
        let work = cx.background_spawn(async move {
            let now = now.map(|now| now.to_string());
            let Some(at) = key.at else {
                let now = now.unwrap_or_default();
                return Some((now.clone(), now, Vec::new()));
            };
            let old = log?.text(at)?;
            let rows = now.as_ref().map(|now| side_by_side(&old, now));
            Some((old, now.unwrap_or_default(), rows.unwrap_or_default()))
        });
        let window = self.window;
        versions.making = Some(cx.spawn(async move |this, cx| {
            let Some((old, now, rows)) = work.await else {
                return;
            };
            window
                .update(cx, |_, window, cx| {
                    this.update(cx, |this, cx| {
                        this.show_view_of(key, old, now, rows, window, cx);
                    })
                })
                .ok();
        }));
    }

    fn show_view_of(
        &mut self,
        key: Key,
        old: String,
        now: String,
        rows: Vec<Row>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(versions) = &mut self.versions else {
            return;
        };
        let (gone, side, note) = (versions.gone, versions.side, versions.note.clone());
        let landed = versions.landed.take();
        let sought = versions.sought.clone();
        let before = versions.view.take();
        let again = before
            .as_ref()
            .is_some_and(|it| (it.key.at, it.key.compare) == (key.at, key.compare));
        let places = before.as_ref().map(|view| {
            let places = view.editors.iter().map(|it| it.read(cx).place());
            places.collect::<Vec<_>>()
        });
        let focused = before.as_ref().is_some_and(|view| {
            let mut editors = view.editors.iter();
            editors.any(|editor| editor.focus_handle(cx).contains_focused(window, cx))
        });
        let texts = if key.compare {
            vec![&old, &now]
        } else {
            vec![&old]
        };
        let editors: Vec<_> = texts
            .into_iter()
            .enumerate()
            .map(|(column, text)| {
                let (tinted, offers) = match (key.at, column) {
                    (None, _) => (Vec::new(), Vec::new()),
                    (_, 0) => {
                        let offers = rows.iter().enumerate();
                        let offers = offers.filter(|(_, row)| row.changed);
                        let offers = offers.filter_map(|(ix, row)| Some((ix, row.old.clone()?)));
                        let tinted = rows.iter().flat_map(|row| row.gone.clone());
                        (tinted.collect(), offers.collect())
                    }
                    _ => {
                        let tinted = rows.iter().flat_map(|row| row.came.clone());
                        (tinted.collect(), Vec::new())
                    }
                };
                let draw = (key.at.is_some() && !gone && column == 0).then(|| self.offers(cx));
                let label = match (key.at, column) {
                    (Some(at), 0) => self.version_label(at),
                    _ => "Current version".to_owned(),
                };
                cx.new(|cx| {
                    let mut editor = Editor::note(Rope::from(text.as_str()), window, cx);
                    self.set_up(&mut editor, &note, side, cx);
                    editor.set_placeholder("");
                    editor.set_label(label);
                    editor.set_past(tinted, offers, draw, cx);
                    editor
                })
            })
            .collect();
        if let [one, other] = &editors[..] {
            let level = rows.iter().map(|row| -> Pair {
                [
                    row.old.as_ref().map(|it| one.read(cx).lines_of(it)),
                    row.new.as_ref().map(|it| other.read(cx).lines_of(it)),
                ]
            });
            let level: Rc<[Pair]> = level.collect();
            Editor::level([one, other], level, cx);
        }
        if let Some(places) = places.filter(|_| again) {
            for (editor, place) in editors.iter().zip(places) {
                editor.update(cx, |editor, _| editor.restore_place(place));
            }
        } else {
            self.fade_in(Some(side), cx);
        }
        let new = landed.and_then(|landed| {
            let row = rows.iter().find(|row| row.old.as_ref() == Some(&landed))?;
            Some(trimmed(&now, row.new.as_ref()?))
        });
        if let (Some(editor), Some(new)) = (editors.get(1), new) {
            editor.update(cx, |editor, cx| editor.land(new, cx));
        }
        if let Some(first) = editors.first() {
            let query = match &sought {
                _ if self.find_bar.is_some() => Some((Query::new(&self.words), None)),
                Some(sought) if !again => Some((Query::new(&sought.words), Some(sought.from))),
                Some(sought) => Some((Query::new(&sought.words), None)),
                None => None,
            };
            if let Some((query, from)) = query {
                first.update(cx, |editor, cx| editor.find(query, from, cx));
            }
            if focused {
                window.focus(&first.focus_handle(cx), cx);
            }
        }
        if let Some(versions) = &mut self.versions {
            versions.view = Some(View {
                key,
                old: old.into(),
                now: now.into(),
                rows: rows.into(),
                editors,
            });
        }
        cx.notify();
    }

    // Restoring.

    /// What stands beside each paragraph that isn't in the note any more.
    fn offers(&self, cx: &Context<Self>) -> Offers {
        let this = cx.weak_entity();
        Rc::new(move |row, _, cx| {
            let theme = Theme::get(cx);
            let this = this.clone();
            let el = div()
                .id(("restore", row))
                .role(Role::Button)
                .aria_label("Restore this paragraph")
                .occlude()
                .tab_index(0)
                .flex()
                .items_center()
                .h(px(28.))
                .px(px(4.))
                .ml(px(-6.))
                .rounded(px(5.))
                .font(Typography::get(cx).text)
                .text_size(px(16.))
                .line_height(px(24.))
                .text_color(theme.accent)
                .whitespace_nowrap()
                .cursor_pointer()
                .child(glow(theme.hover, 5., RING))
                .child("Restore")
                .on_mouse_down(MouseButton::Left, |_, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                })
                .on_click(move |_, window, cx| {
                    this.update(cx, |this, cx| this.restore_row(row, window, cx))
                        .ok();
                });
            focus_ring(el, theme).into_any_element()
        })
    }

    /// What the note says now becomes a version, whatever comes next.
    fn keep_as_version(&self, cx: &App) {
        if let Some(note) = &self.note {
            let text = note.editor.read(cx).text().clone();
            self.keeper.keep(&note.path, &text, Why::SetAside);
        }
    }

    pub(super) fn restore_row(&mut self, row: usize, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(versions), Some(note)) = (&mut self.versions, &self.note) else {
            return;
        };
        let Some(view) = &versions.view else { return };
        let editor = note.editor.clone();
        // Written to since: what is on the page will follow in a moment.
        if versions.gone || view.key.version != editor.read(cx).version() {
            return;
        }
        let Some(back) = restored(&view.old, &view.now, &view.rows, row) else {
            return;
        };
        versions.landed = view.rows[row].old.clone();
        let path = note.path.clone();
        self.keep_as_version(cx);
        editor.update(cx, |editor, cx| editor.put(back.range, &back.text, cx));
        self.shelf.undo = Some(Undo::Words {
            note: path,
            version: editor.read(cx).version(),
            back: None,
        });
        self.say_restored("Paragraph restored.".into(), cx);
        // The button that had it is gone.
        if let Some(focus) = self.versions_focus(cx) {
            window.focus(&focus, cx);
        }
    }

    fn say_restored(&mut self, says: SharedString, cx: &mut Context<Self>) {
        self.message = Some((About::Restored, says));
        self.offer_for_a_while(About::Restored, cx);
        cx.notify();
    }

    pub(super) fn restore_version(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(versions) = &self.versions else {
            return;
        };
        let (Some(at), Some(view)) = (versions.at, &versions.view) else {
            return;
        };
        if view.key.at != Some(at) {
            return;
        }
        let (old, compare) = (view.old.clone(), versions.compare);
        if versions.gone {
            return self.restore_gone(&old, window, cx);
        }
        let Some(note) = &self.note else { return };
        let (path, editor) = (note.path.clone(), note.editor.clone());
        self.keep_as_version(cx);
        self.leave_versions(window, cx);
        editor.update(cx, |editor, cx| {
            editor.reload(&Rope::from(&*old), cx);
        });
        self.shelf.undo = Some(Undo::Words {
            note: path,
            version: editor.read(cx).version(),
            back: Some((at, compare)),
        });
        let mut when = self.version_label(at);
        if when.starts_with("Today") || when.starts_with("Yesterday") {
            when[..1].make_ascii_lowercase();
        }
        let kept = if !self.settings.version_history {
            ""
        } else {
            " What you had is in Version History."
        };
        self.say_restored(format!("Restored from {when}.{kept}").into(), cx);
    }

    /// Writes a deleted note again, where it was if nothing else is there.
    fn restore_gone(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(versions) = &self.versions else {
            return;
        };
        let (note, id, text) = (versions.note.clone(), versions.id.clone(), text.to_owned());
        let keeper = self.keeper.clone();
        let work = cx.background_spawn(async move {
            let folder = note.parent().unwrap_or(Path::new(""));
            // Its folder may be gone with it.
            std::fs::create_dir_all(folder)?;
            let made = store::create_with(folder, &store::title(&note), |_| text.clone())?;
            if let Some(id) = id {
                let to = made.clone();
                let done = keeper.ask(move |history| history.restored(&id, &to));
                if let Ok(Err(error)) = done.recv() {
                    log::warn!("the versions of a restored note stay apart: {error}");
                }
            }
            Ok::<_, std::io::Error>(made)
        });
        cx.spawn_in(window, async move |this, cx| {
            let made = work.await;
            this.update_in(cx, |this, window, cx| match made {
                Ok(path) => {
                    this.drop_versions(window, cx);
                    if this.drop_search(cx).is_some() {
                        this.relist();
                    }
                    this.open_at(&path, Spot::Here, true, window, cx);
                    this.scan(cx);
                    this.shelf.undo = Some(Undo::File(path));
                    this.say_restored("Note restored.".into(), cx);
                }
                Err(error) => {
                    this.say(format!("Couldn't restore the note: {}", store::why(&error)));
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn can_undo_restoring(&self) -> bool {
        self.shelf.undo.is_some()
    }

    pub(super) fn undo_restoring(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.over(About::Restored);
        cx.notify();
        let (path, version, back) = match self.shelf.undo.take() {
            None => return,
            Some(Undo::File(path)) => return self.throw(&path, window, cx),
            Some(Undo::Words {
                note,
                version,
                back,
            }) => (note, version, back),
        };
        let Some(note) = self.notes_shown().find(|note| note.path == path) else {
            return;
        };
        let editor = note.editor.clone();
        let done = editor.update(cx, |editor, cx| editor.take_back(version, window, cx));
        if let Some((at, compare)) = back.filter(|_| done) {
            self.show_version(&path, None, Some(at), None, window, cx);
            if let Some(versions) = &mut self.versions {
                versions.compare = compare;
            }
        }
    }

    pub(super) fn compare_versions(&mut self, cx: &mut Context<Self>) {
        if let Some(versions) = &mut self.versions {
            versions.compare = !versions.compare;
            // Two texts need the whole of a narrow window.
            if versions.compare && self.narrow {
                self.list_over = false;
            }
            cx.notify();
        }
    }

    // The menus, and deleting for good.

    /// The paragraph that a right-click in a version is about, and what can be
    /// done: whether it can come back, and be deleted.
    pub(super) fn point_at_passage(
        &mut self,
        editor: &Entity<Editor>,
        cx: &App,
    ) -> Option<(bool, bool)> {
        let versions = self.versions.as_mut()?;
        let view = versions.view.as_ref()?;
        versions.passage = None;
        if view.key.at.is_none() || view.editors.first() != Some(editor) {
            return Some((false, false));
        }
        let at = editor.read(cx).selected().start;
        if versions.gone {
            // It has nothing beside it, so there are no rows.
            let has = passage_at(&view.old, at).is_some();
            return Some((false, has));
        }
        let mut rows = view.rows.iter();
        let row = rows.position(|row| {
            let old = row.old.as_ref();
            old.is_some_and(|old| old.contains(&at) || at == old.end && at == view.old.len())
        });
        versions.passage = row;
        let changed = row.is_some_and(|row| view.rows[row].changed);
        Some((changed, passage_at(&view.old, at).is_some()))
    }

    pub(super) fn restore_passage(
        &mut self,
        _: &RestorePassage,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let row = self.versions.as_ref().and_then(|it| it.passage);
        if let Some(row) = row {
            self.restore_row(row, window, cx);
        }
    }

    pub(super) fn delete_passage(
        &mut self,
        _: &DeletePassage,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(versions) = &self.versions else {
            return;
        };
        let (Some(view), Some(log), Some(id)) = (&versions.view, &versions.log, &versions.id)
        else {
            return;
        };
        let Some(editor) = view.editors.first() else {
            return;
        };
        let at = editor.read(cx).selected().start;
        let Some(passage) = passage_at(&view.old, at) else {
            return;
        };
        let passage = view.old[passage].to_owned();
        let many = match log.having(&passage) {
            1 => "1 previous version".to_owned(),
            many => format!(
                "{} previous versions",
                self.settings.number_format.write(many)
            ),
        };
        let stays = if versions.gone {
            ""
        } else {
            " Your current note stays as it is."
        };
        let says = format!(
            "\u{201c}{}\u{201d} will be deleted for good from {many} of this note.{stays} A backup of your {COMPUTER} may still have it.",
            shortened(&passage)
        );
        let id = id.clone();
        let question = Question {
            title: "Delete this passage from history?".into(),
            says: says.into(),
            yes: "Delete Passage",
            act: Rc::new(move |this, window, cx| {
                let (id, passage) = (id.clone(), passage.clone());
                let says = "Passage deleted from history.";
                this.delete_for_good(says, window, cx, move |history| {
                    history.forget_passage(&id, &passage)
                });
            }),
        };
        self.ask_first(question, window, cx);
    }

    pub(super) fn delete_version(
        &mut self,
        _: &DeleteVersion,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(versions) = &self.versions else {
            return;
        };
        let (Some(at), Some(id)) = (versions.at, versions.id.clone()) else {
            return;
        };
        let mut when = self.version_label(at);
        if when.starts_with("Today") || when.starts_with("Yesterday") {
            when[..1].make_ascii_lowercase();
        }
        let question = Question {
            title: "Delete this version?".into(),
            says: format!(
                "The version from {when} will be deleted for good. Words that are also in other versions stay there."
            )
            .into(),
            yes: "Delete",
            act: Rc::new(move |this, window, cx| {
                let id = id.clone();
                this.delete_for_good("Version deleted.", window, cx, move |history| {
                    history.forget(&id, at)
                });
            }),
        };
        self.ask_first(question, window, cx);
    }

    pub(super) fn delete_versions(
        &mut self,
        _: &DeleteVersions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(versions) = &self.versions else {
            return;
        };
        let Some(id) = versions.id.clone() else {
            return;
        };
        let title = store::title(&versions.note);
        let many = match versions.all.len() {
            0 | 1 => format!("The previous version of \u{201c}{title}\u{201d} will be deleted"),
            many => format!(
                "All {} previous versions of \u{201c}{title}\u{201d} will be deleted",
                self.settings.number_format.write(many)
            ),
        };
        let stays = if versions.gone {
            "You won\u{2019}t be able to restore this note in notanib."
        } else {
            "Your current note stays as it is."
        };
        let question = Question {
            title: "Delete this note\u{2019}s history?".into(),
            says: format!(
                "{many} for good. {stays} A backup of your {COMPUTER} may still have them."
            )
            .into(),
            yes: "Delete History",
            act: Rc::new(move |this, window, cx| {
                let id = id.clone();
                this.delete_for_good("History deleted.", window, cx, move |history| {
                    history.forget_note(&id)
                });
            }),
        };
        self.ask_first(question, window, cx);
    }

    /// Deletes some versions, and says so. When this leaves none, there is
    /// nothing more to see.
    pub(super) fn delete_for_good(
        &mut self,
        says: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
        what: impl FnOnce(&mut notanib_core::history::History) -> std::io::Result<()> + Send + 'static,
    ) {
        // What they were restored from may be gone.
        self.shelf.undo = None;
        self.over(About::Restored);
        let id = self.versions.as_ref().and_then(|it| it.id.clone());
        let asked = self.keeper.ask(move |history| {
            let done = what(history);
            let left = id.and_then(|id| history.read(&id).ok());
            (done, left.is_some_and(|log| log.versions().len() > 0))
        });
        let work = cx.background_spawn(async move { asked.recv() });
        cx.spawn_in(window, async move |this, cx| {
            let Ok((done, left)) = work.await else {
                return;
            };
            this.update_in(cx, |this, window, cx| {
                // A search must not find it any more.
                this.read_past(cx);
                this.count_versions(cx);
                match done {
                    Ok(()) => {
                        this.message = Some((About::Restored, says.into()));
                        this.offer_for_a_while(About::Restored, cx);
                    }
                    Err(error) => {
                        this.say(format!("Couldn't delete that: {}", store::why(&error)));
                    }
                }
                if let Some(versions) = &mut this.versions {
                    versions.seen = None;
                    versions.stale = true;
                    if !left {
                        this.leave_versions(window, cx);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn more_of_versions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(versions), Some(more)) = (&self.versions, self.shelf.more.get()) else {
            return;
        };
        let (one, any) = (versions.at.is_some(), !versions.all.is_empty());
        let spot = more.bottom_left() + gpui::point(px(0.), px(4.));
        self.show_versions_menu(one, any, spot, window, cx);
    }

    // Drawing.

    /// "Yesterday, 6:21 PM".
    fn version_label(&self, at: SystemTime) -> String {
        let day = dates::day_in_words(at, self.settings.date_format);
        format!("{day}, {}", dates::time(at))
    }

    /// The head of the list and the versions, instead of the notes.
    pub(super) fn versions_in_list(
        &mut self,
        theme: Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<[AnyElement; 2]> {
        let versions = self.versions.as_ref()?;
        self.shelf
            .marks
            .follow(Some(versions.at), motion::MARK, window, cx);
        let head_theme = Theme {
            hover: tabs::fold(theme),
            ..theme
        };
        let back = if self.search.is_some() {
            "Search"
        } else {
            "Notes"
        };
        let back = press("leave-versions", back, head_theme)
            .h(px(32.))
            .gap(px(7.))
            .tooltip(tip("Close Version History", "Esc".into(), theme))
            .text_color(theme.soft)
            .child(icon(&icons::LEFT, theme.soft))
            .child(back)
            .on_click(cx.listener(|this, _, window, cx| this.leave_versions(window, cx)));
        let more = press("versions-more", "More", head_theme)
            .w(px(32.))
            .h(px(32.))
            .justify_center()
            .tooltip(tip("More", String::new(), theme))
            .child(marks(&self.shelf.more))
            .child(icon(&icons::MORE, theme.soft))
            .on_click(cx.listener(|this, _, window, cx| this.more_of_versions(window, cx)));
        let head = div()
            .relative()
            .flex_none()
            .h(px(108.))
            .overflow_hidden()
            .bg(theme.head)
            .text_size(px(16.))
            .line_height(px(22.))
            .child(
                div()
                    .absolute()
                    .top(px(17.))
                    .left(px(14.))
                    .right(px(20.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(back)
                    .child(more),
            )
            .child(
                div()
                    .absolute()
                    .left(px(LEFT))
                    .right(px(22.))
                    .bottom(px(15.))
                    .text_size(px(25.))
                    .line_height(px(32.))
                    .italic()
                    .truncate()
                    .child("Version History"),
            );
        let keyboard = self.shelf.focus.is_focused(window) && window.last_input_was_keyboard();
        let rows = cx.processor(move |this, ix: usize, _, cx| {
            this.version_line(ix, keyboard, theme, cx)
                .unwrap_or_else(|| div().into_any_element())
        });
        let list = div()
            .id("versions")
            .key_context("Versions")
            .track_focus(&self.shelf.focus)
            .on_action(cx.listener(|this, _: &PreviousNote, _, cx| this.step_versions(-1, cx)))
            .on_action(cx.listener(|this, _: &NextNote, _, cx| this.step_versions(1, cx)))
            .on_action(cx.listener(|this, _: &PreviousNotes, _, cx| this.step_versions(-10, cx)))
            .on_action(cx.listener(|this, _: &NextNotes, _, cx| this.step_versions(10, cx)))
            .on_action(cx.listener(|this, _: &FirstNote, _, cx| {
                this.step_versions(isize::MIN, cx);
            }))
            .on_action(cx.listener(|this, _: &LastNote, _, cx| {
                this.step_versions(isize::MAX, cx);
            }))
            .on_action(cx.listener(|this, _: &ReadVersion, window, cx| {
                this.read_version(window, cx);
            }))
            .role(Role::ListBox)
            .aria_label("Versions")
            .flex_1()
            .min_h_0()
            .child(list(versions.list.clone(), rows).size_full());
        Some([head.into_any_element(), list.into_any_element()])
    }

    fn version_line(
        &self,
        ix: usize,
        keyboard: bool,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let versions = self.versions.as_ref()?;
        let small = |says: SharedString| {
            div()
                .flex_none()
                .text_size(px(14.))
                .line_height(px(22.))
                .text_color(theme.soft)
                .child(says)
        };
        let one = match versions.lines.get(ix)? {
            Line::Head(says, words) => {
                let el = div()
                    .flex()
                    .w_full()
                    .justify_between()
                    .pt(px(if ix == 0 { 14. } else { 20. }))
                    .pb(px(3.))
                    .pl(px(LEFT))
                    .pr(px(RIGHT))
                    .child(small(says.clone()))
                    .when(*words, |el| el.child(small("Words".into())));
                return Some(el.into_any_element());
            }
            Line::Nothing => {
                let el = div()
                    .px(px(LEFT))
                    .py(px(12.))
                    .text_size(px(15.))
                    .line_height(px(22.))
                    .text_color(theme.soft)
                    .child("Previous versions will appear here as you write.");
                return Some(el.into_any_element());
            }
            Line::Version(one) => *one,
        };
        let at = one.map(|one| one.at);
        let words = one.map_or(versions.words, |one| one.words);
        let number = self.settings.number_format.write(words);
        let says: SharedString = match at {
            Some(at) => dates::time(at).into(),
            None => "Current version".into(),
        };
        let label = match at {
            Some(at) => self.version_label(at),
            None => "Current version".to_owned(),
        };
        let chosen = versions.at == at;
        let part = self.shelf.marks.part(|it| *it == at);
        let ring = (chosen && keyboard).then(|| {
            div()
                .absolute()
                .inset_0()
                .border_2()
                .border_color(theme.accent)
        });
        let el = div()
            .id(("version", ix))
            .role(Role::ListBoxOption)
            .aria_label(label)
            .aria_description(format!("{number} words"))
            .aria_selected(chosen)
            .when(chosen, |el| el.aria_active_descendant())
            .relative()
            .flex()
            .items_center()
            .gap(px(12.))
            .w_full()
            .h(px(ROW))
            .pl(px(LEFT))
            .pr(px(RIGHT))
            .text_size(px(16.))
            .line_height(px(24.))
            .cursor_pointer()
            .child(glow(theme.hover, 0., 0.))
            .when(part > 0., |el| {
                el.child(stroke(ROW, theme.accent.opacity(part)))
            })
            .children(ring)
            .child(div().flex_1().min_w_0().truncate().child(says))
            .child(small(number.into()))
            .child(
                div()
                    .absolute()
                    .bottom_0()
                    .left(px(LEFT))
                    .right(px(RIGHT))
                    .h(px(1.))
                    .bg(theme.line),
            )
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(cx.listener(move |this, _, window, cx| {
                window.focus(&this.shelf.focus.clone(), cx);
                this.pick_version(at, cx);
            }));
        Some(el.into_any_element())
    }

    /// How far the list has turned to what it shows, from 0 to 1.
    pub(super) fn turned_to_versions(&mut self, window: &Window, cx: &App) -> f32 {
        let now = self.versions.is_some();
        if self.shelf.turned != now {
            self.shelf.turned = now;
            self.shelf.turn.jump(0.);
            self.shelf.turn.go(1., motion::VIEW, cx);
        }
        self.shelf.turn.now(window, cx)
    }

    /// The bar over the page that has a version.
    pub(super) fn versions_bar(
        &mut self,
        whole: Pixels,
        theme: Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<(usize, AnyElement)> {
        let page = if self.state.open.is_two() {
            whole / 2.
        } else {
            whole
        };
        // The list may lie over some of it.
        let covered = if self.narrow && self.list_shown() {
            self.width
        } else {
            0.
        };
        let room = f32::from(page) - covered;
        let covered = covered > 0. && room > COVERED;
        let room = if covered { room } else { f32::from(page) };
        let short = room < SHORT;
        let now = self.versions.as_ref().filter(|it| it.chosen).map(|it| Bar {
            side: it.side,
            says: match it.at {
                Some(_) if it.compare && !it.gone || room < NAMED => "".into(),
                Some(at) => self.version_label(at).into(),
                None => "Current version".into(),
            },
            compare: (it.at.is_some() && !it.gone).then_some(it.compare),
            restore: it.at.map(|_| match (it.gone, short) {
                (true, _) => "Restore Note",
                (_, true) => "Restore",
                _ => "Restore This Version",
            }),
        });
        let seen: Seen<Bar> = self.shelf.bar.follow(now, motion::NOTICE, window, cx);
        let (bar, part, live) = seen?;
        let compare = bar.compare.map(|on| {
            press("compare", "Compare", theme)
                .role(Role::Switch)
                .aria_toggled(on.into())
                .h(px(34.))
                .gap(px(10.))
                .text_color(theme.ink)
                .child("Compare")
                .child(track(on, theme))
                .on_click(cx.listener(|this, _, _, cx| this.compare_versions(cx)))
        });
        let restore = bar.restore.map(|says| {
            filled("restore-version", says, theme)
                .on_click(cx.listener(|this, _, window, cx| this.restore_version(window, cx)))
        });
        let margin = match (covered, short) {
            (true, _) => self.width + 12.,
            (_, true) => 16.,
            _ => self.bar_margin(),
        };
        let says = swap("says", bar.says.clone(), motion::SWITCH, |says| {
            div().truncate().child(says.clone()).into_any_element()
        });
        let el = div()
            .id("version-bar")
            .role(Role::Group)
            .aria_label("Version")
            .flex()
            .items_center()
            .gap(px(if short { 12. } else { 18. }))
            .h(px(HEAD))
            .pl(px(margin))
            .pr(px(if short { 12. } else { 16. }))
            .bg(theme.head)
            .font(Typography::get(cx).text)
            .text_size(px(16.))
            .line_height(px(22.))
            .text_color(theme.ink)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(div().flex_1().min_w_0().h(px(22.)).child(says))
            .children(compare)
            .children(restore);
        Some((bar.side, bar_in("versions-bar", part, live, el)))
    }

    /// The version on a page, instead of the note that is there.
    pub(super) fn version_on(
        &self,
        side: usize,
        whole: Pixels,
        theme: Theme,
        cx: &App,
    ) -> Option<AnyElement> {
        let versions = self.versions.as_ref().filter(|it| it.side == side)?;
        let view = versions.view.as_ref()?;
        let [one, other] = &view.editors[..] else {
            let editor = view.editors.first()?.clone();
            return Some(editor.into_any_element());
        };
        // As the texts under them.
        let margin = if whole / 2. < px(330.) { 26. } else { 36. };
        let head = |says: SharedString| {
            div()
                .flex_1()
                .min_w_0()
                .px(px(margin))
                .py(px(15.))
                .truncate()
                .child(says)
        };
        let column =
            |editor: &Entity<Editor>| div().flex_1().min_w_0().h_full().child(editor.clone());
        let then = view.key.at.map(|at| self.version_label(at));
        let el = div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .font(Typography::get(cx).text)
                    .text_size(px(15.))
                    .line_height(px(22.))
                    .text_color(theme.soft)
                    .child(head(then.unwrap_or_default().into()))
                    .child(head("Current version".into())),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(column(one))
                    .child(column(other)),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left(gpui::relative(0.5))
                    .w(px(1.))
                    .h_full()
                    .bg(theme.line),
            );
        Some(el.into_any_element())
    }

    #[cfg(test)]
    pub(super) fn version_view(&self) -> Option<&Versions> {
        self.versions.as_ref()
    }
}

/// The paragraph at a place, without the space around it.
fn passage_at(text: &str, at: usize) -> Option<Range<usize>> {
    let all = notanib_core::diff::paragraphs(text);
    let one = all.iter().rfind(|it| it.start <= at)?;
    let words = trimmed(text, one);
    (!words.is_empty()).then_some(words)
}

#[cfg(test)]
impl Versions {
    pub fn counts(&self) -> Vec<usize> {
        self.all.iter().map(|one| one.words).collect()
    }

    pub fn texts(&self, cx: &App) -> Vec<String> {
        let view = self.view.iter().flat_map(|view| &view.editors);
        view.map(|editor| editor.read(cx).text().to_string())
            .collect()
    }

    pub fn changed(&self) -> Vec<usize> {
        let rows = self.view.iter().flat_map(|view| view.rows.iter());
        let rows = rows.enumerate().filter(|(_, row)| row.changed);
        rows.map(|(ix, _)| ix).collect()
    }
}
