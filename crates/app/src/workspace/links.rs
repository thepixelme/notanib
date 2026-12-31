//! Links between notes: the list that `[[` opens, the card at a link, going
//! where one leads and back, and keeping them right when a note is renamed.

use super::question::filled;
use super::sidebar::{menu_shadow, stepped};
use super::*;
use crate::dates;
use crate::editor::{Around, Indent, MoveDown, MoveUp, NewLine};
use gpui::{Bounds, MouseButton, Pixels, StyledText, deferred};
use notanib_core::fold::{Accents, fold};
use notanib_core::format::NoteLink;
use notanib_core::glimpse;
use notanib_core::links::{Form, Goes, Move, Names, link_around, link_to};
use notanib_core::relink::{Relinked, relink};

/// The pointer rests on a link this long before its card comes.
const REST: Duration = Duration::from_millis(420);
/// And may be elsewhere this long before the card goes, on its way there.
const AWAY: Duration = Duration::from_millis(280);
/// What the list and the card keep from the edges of the window.
const APART: f32 = 8.;
const LIST_WIDE: f32 = 310.;
const LIST_HIGH: f32 = 290.;
const ROW: f32 = 36.;
const CARD_WIDE: f32 = 330.;
/// With three buttons.
const GONE_WIDE: f32 = 388.;
const CARD_HIGH: f32 = 176.;
/// More than anyone goes through with the arrows.
const MOST: usize = 40;
/// How far back one can go.
const TRAIL: usize = 50;

/// A note that a link can be made to.
struct Known {
    path: PathBuf,
    title: String,
    folded: String,
    /// The day, or the folder if another has the same name.
    side: SharedString,
}

enum Row {
    /// Which one, and where what is typed is in its name.
    Note(usize, Vec<Range<usize>>),
    New(String),
}

/// The list, while it is open.
#[derive(Clone)]
pub(super) struct Ask {
    editor: Entity<Editor>,
    note: PathBuf,
    /// Where the `[[` is, up to the caret.
    range: Range<usize>,
    all: Rc<[Known]>,
    rows: Rc<[Row]>,
    at: usize,
    scroll: ScrollHandle,
    place: Option<Bounds<Pixels>>,
}

#[derive(Clone)]
enum Leads {
    Note { path: PathBuf, says: SharedString },
    Gone { path: Option<PathBuf>, trash: bool },
}

/// The card at a link.
#[derive(Clone)]
pub(super) struct Card {
    editor: Entity<Editor>,
    link: NoteLink,
    title: SharedString,
    leads: Leads,
    /// The keyboard is in it.
    by_key: bool,
    focus: FocusHandle,
    first: FocusHandle,
    place: Option<Bounds<Pixels>>,
}

/// What the last rename did to other notes, to take it back.
struct Followed {
    from: PathBuf,
    to: PathBuf,
    before: Arc<Names>,
    after: Arc<Names>,
    done: Relinked,
    /// The notes on screen, and what version they were at after it.
    open: Vec<(PathBuf, u64)>,
}

#[derive(Default)]
pub(super) struct Links {
    /// Nothing until the notes are known.
    names: Option<Arc<Names>>,
    ask: Option<Ask>,
    asks: There<Ask>,
    /// The `[[` whose list was closed.
    shut: Option<(gpui::EntityId, usize)>,
    card: Option<Card>,
    cards: There<Card>,
    /// The pointer is on the card.
    over: bool,
    wait: Option<Task<()>>,
    /// The link that is to lead to another note, which is being chosen.
    other: Option<(Entity<Editor>, NoteLink)>,
    /// The notes that links were followed from.
    trail: Vec<PathBuf>,
    followed: Option<Followed>,
}

impl Links {
    pub(super) fn names(&self) -> Option<&Arc<Names>> {
        self.names.as_ref()
    }

    #[cfg(test)]
    pub(super) fn listed(&self) -> Option<Vec<String>> {
        let ask = self.ask.as_ref()?;
        let name = |row: &Row| match row {
            Row::Note(ix, _) => ask.all[*ix].title.clone(),
            Row::New(name) => format!("+{name}"),
        };
        Some(ask.rows.iter().map(name).collect())
    }

    #[cfg(test)]
    pub(super) fn card(&self) -> Option<(String, bool)> {
        let card = self.card.as_ref()?;
        let gone = matches!(card.leads, Leads::Gone { .. });
        Some((card.title.to_string(), gone))
    }
}

/// The notes that have all the words, those that start with them first. After
/// them a new one, unless there is one with just that name.
fn matching(all: &[Known], typed: &str, note: &Path) -> Vec<Row> {
    let typed = typed.trim();
    let wanted = fold(typed, Accents::Ignored);
    let query = Query::new(typed);
    let mut found: Vec<(bool, usize)> = all
        .iter()
        .enumerate()
        .filter(|(_, it)| wanted.split(' ').all(|word| it.folded.contains(word)))
        .map(|(ix, it)| (!it.folded.starts_with(&wanted), ix))
        .collect();
    found.sort_by_key(|(later, _)| *later);
    let rows = found.into_iter().take(MOST);
    let mut rows: Vec<Row> = rows
        .map(|(_, ix)| Row::Note(ix, query.find(&all[ix].title)))
        .collect();
    let same = |title: &str| title.to_lowercase() == typed.to_lowercase();
    let taken = same(&store::title(note)) || all.iter().any(|it| same(&it.title));
    if !taken && store::can_be_called(typed) {
        rows.push(Row::New(typed.to_owned()));
    }
    rows
}

impl Workspace {
    // What the notes are called.

    /// The notes are these now.
    pub(super) fn set_names(&mut self, names: Arc<Names>, cx: &mut Context<Self>) {
        self.links.names = Some(names);
        self.hand_names(cx);
    }

    /// So that each note on screen knows where its links go.
    pub(super) fn hand_names(&self, cx: &mut Context<Self>) {
        for note in self.notes_shown() {
            let around = self.around(&note.path);
            for editor in note.editors() {
                let around = around.clone();
                editor.update(cx, |editor, cx| editor.set_around(around, cx));
            }
        }
    }

    pub(super) fn around(&self, note: &Path) -> Option<Around> {
        let names = self.links.names.clone()?;
        let note = note.to_owned();
        Some(Around { names, note })
    }

    fn note_of(&self, editor: &Entity<Editor>) -> Option<PathBuf> {
        let mut notes = self.notes_shown();
        let note = notes.find(|note| note.editors().any(|it| it == editor))?;
        Some(note.path.clone())
    }

    // The list that `[[` opens.

    pub(super) fn ask_for_link(
        &mut self,
        editor: &Entity<Editor>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_card(cx);
        let it = editor.read(cx);
        let typed = it.asks_for_note();
        let typed = typed.filter(|_| editor.focus_handle(cx).is_focused(window));
        let (Some((range, typed)), Some(note)) = (typed, self.note_of(editor)) else {
            self.links.ask = None;
            self.links.shut = None;
            return;
        };
        if self.links.shut == Some((editor.entity_id(), range.start)) || self.links.names.is_none()
        {
            return;
        }
        let old = self.links.ask.take();
        let old = old.filter(|ask| ask.editor == *editor && ask.range.start == range.start);
        let (all, scroll, place) = match old {
            Some(ask) => (ask.all, ask.scroll, ask.place),
            None => (self.known(&note), ScrollHandle::new(), None),
        };
        let rows = matching(&all, &typed, &note);
        if !rows.is_empty() {
            scroll.scroll_to_item(0);
            self.links.ask = Some(Ask {
                editor: editor.clone(),
                note,
                range,
                all,
                rows: rows.into(),
                at: 0,
                scroll,
                place,
            });
        }
        cx.notify();
    }

    fn known(&self, note: &Path) -> Rc<[Known]> {
        let year = dates::this_year();
        let notes = self.notes.iter().filter(|it| is_listed(it));
        let mut notes: Vec<&NoteEntry> = notes.filter(|it| it.path != *note).collect();
        notes.sort_by_key(|it| std::cmp::Reverse(it.modified));
        let mut names: HashMap<String, usize> = HashMap::new();
        for it in &notes {
            *names.entry(it.title.to_lowercase()).or_default() += 1;
        }
        let roots = self.roots();
        let known = |it: &NoteEntry| Known {
            path: it.path.clone(),
            folded: fold(&it.title, Accents::Ignored),
            side: if roots.is_many() || names[&it.title.to_lowercase()] > 1 && !it.folder.is_empty()
            {
                roots.holding(&it.path).into()
            } else {
                dates::day(it.modified, year, self.settings.date_format).into()
            },
            title: it.title.clone(),
        };
        notes.into_iter().map(known).collect()
    }

    /// The keys that go to the list and not to the note while it is open.
    pub(super) fn ask_keys(
        el: gpui::Stateful<gpui::Div>,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        el.capture_action(cx.listener(|this, _: &MoveUp, _, cx| this.step_ask(-1, cx)))
            .capture_action(cx.listener(|this, _: &MoveDown, _, cx| this.step_ask(1, cx)))
            .capture_action(cx.listener(|this, _: &NewLine, window, cx| {
                this.take_asked(None, window, cx);
            }))
            .capture_action(cx.listener(|this, _: &Indent, window, cx| {
                this.take_asked(None, window, cx);
            }))
            .capture_action(cx.listener(|this, _: &GoToPage, _, cx| {
                if this.asking(cx) {
                    cx.stop_propagation();
                    this.shut_ask(cx);
                }
            }))
    }

    fn asking(&self, cx: &App) -> bool {
        let ask = self.links.ask.as_ref();
        ask.is_some_and(|ask| !ask.editor.read(cx).is_composing())
    }

    fn step_ask(&mut self, by: isize, cx: &mut Context<Self>) {
        if !self.asking(cx) {
            return;
        }
        cx.stop_propagation();
        if let Some(ask) = &mut self.links.ask {
            ask.at = stepped(Some(ask.at), by, ask.rows.len());
            ask.scroll.scroll_to_item(ask.at);
            cx.notify();
        }
    }

    fn shut_ask(&mut self, cx: &mut Context<Self>) {
        if let Some(ask) = self.links.ask.take() {
            self.links.shut = Some((ask.editor.entity_id(), ask.range.start));
            cx.notify();
        }
    }

    fn take_asked(&mut self, row: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        if !self.asking(cx) {
            return;
        }
        cx.stop_propagation();
        let Some(ask) = self.links.ask.take() else {
            return;
        };
        cx.notify();
        match ask.rows.get(row.unwrap_or(ask.at)) {
            Some(Row::Note(ix, _)) => {
                let known = &ask.all[*ix];
                let link = link_to(&ask.note, &known.path, &known.title);
                Self::put_asked(&ask, &link, cx);
            }
            Some(Row::New(name)) => {
                let beside = ask.note.parent().map(Path::to_owned);
                let folder = if self.is_template(&ask.note) {
                    self.usable_folder()
                } else {
                    beside
                };
                let Some(folder) = folder else { return };
                self.make_linked(folder, name.clone(), window, cx, move |_, path, _, cx| {
                    let link = link_to(&ask.note, path, &store::title(path));
                    Self::put_asked(&ask, &link, cx);
                });
            }
            None => {}
        }
    }

    fn put_asked(ask: &Ask, link: &str, cx: &mut Context<Self>) {
        ask.editor.update(cx, |editor, cx| {
            // It may be written in while a note is made.
            let now = editor.asks_for_note().map(|(range, _)| range);
            if let Some(range) = now.filter(|now| now.start == ask.range.start) {
                editor.put_link(range, link, cx);
            }
        });
    }

    /// Makes an empty note with a name, and does something with it. Whoever is
    /// writing stays where they are.
    fn make_linked(
        &self,
        folder: PathBuf,
        name: String,
        window: &Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, &Path, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let make = cx.background_spawn(async move {
            std::fs::create_dir_all(&folder)?;
            store::create_with(&folder, &name, |_| String::new())
        });
        cx.spawn_in(window, async move |this, cx| {
            let made = make.await;
            this.update_in(cx, |this, window, cx| {
                match made {
                    Ok(path) => {
                        if let Some(names) = this.links.names.clone() {
                            this.set_names(Arc::new(names.with(&path)), cx);
                        }
                        then(this, &path, window, cx);
                        this.scan(cx);
                    }
                    Err(error) => {
                        this.say(format!("Can't make a note here: {}", store::why(&error)));
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    // The card at a link.

    pub(super) fn link_pointed(
        &mut self,
        editor: &Entity<Editor>,
        link: Option<&NoteLink>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.links.card.as_ref().is_some_and(|card| card.by_key) {
            return;
        }
        let Some(link) = link else {
            return self.leave_card(cx);
        };
        let open = self.links.card.as_ref();
        if open.is_some_and(|card| card.editor == *editor && card.link == *link) {
            self.links.wait = None;
            return;
        }
        let (editor, link) = (editor.clone(), link.clone());
        self.show_card(editor, link, None, window, cx);
    }

    /// The pointer is on neither the link nor the card.
    fn leave_card(&mut self, cx: &mut Context<Self>) {
        self.links.wait = self.links.card.is_some().then(|| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(AWAY).await;
                this.update(cx, |this, cx| {
                    if !this.links.over {
                        this.close_card(cx);
                    }
                })
                .ok();
            })
        });
    }

    pub(super) fn close_card(&mut self, cx: &mut Context<Self>) {
        self.links.wait = None;
        self.links.over = false;
        if let Some(card) = self.links.card.take() {
            card.editor
                .update(cx, |editor, cx| editor.mark_link(None, cx));
            cx.notify();
        }
    }

    /// The card of a link: once the pointer has rested on it, or at once if it
    /// was pressed, by the keyboard or not.
    fn show_card(
        &mut self,
        editor: Entity<Editor>,
        link: NoteLink,
        pressed: Option<bool>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let by_key = pressed.unwrap_or(false);
        let goes = editor.read(cx).goes(&link);
        let (title, path, gone) = match goes {
            Goes::Note(path) => (store::title(&path), Some(path), false),
            Goes::Gone { name, path } => (name, path, true),
            Goes::Elsewhere => return,
        };
        let shown = self
            .notes_shown()
            .find(|it| Some(&it.path) == path.as_ref());
        let shown = shown.map(|it| it.editor.read(cx).text().to_string());
        let read = cx.background_spawn({
            let (path, title) = (path.clone(), title.clone());
            async move {
                if gone {
                    return String::new();
                }
                let text = shown.or_else(|| {
                    let read = store::load(&path?).ok()?;
                    Some(read.text.to_string())
                });
                glimpse::beginning(&text.unwrap_or_default(), &title)
            }
        });
        let thrown = self.trashed.as_ref().map(|it| &it.was);
        let leads = match path {
            Some(path) if !gone => Leads::Note {
                path,
                says: "".into(),
            },
            path => Leads::Gone {
                trash: path.is_some() && path.as_ref() == thrown,
                path,
            },
        };
        let mut card = Card {
            editor,
            title: title.into(),
            leads,
            by_key,
            focus: cx.focus_handle(),
            first: cx.focus_handle().tab_stop(true),
            place: None,
            link,
        };
        if pressed.is_some() && gone {
            return self.put_card(card, window, cx);
        }
        self.links.wait = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(REST).await;
            let read = read.await;
            if let Leads::Note { says, .. } = &mut card.leads {
                *says = read.into();
            }
            this.update_in(cx, |this, window, cx| this.put_card(card, window, cx))
                .ok();
        }));
    }

    fn put_card(&mut self, card: Card, window: &mut Window, cx: &mut Context<Self>) {
        // Something else may have come in front meanwhile.
        if self.finder.is_some() || self.context.now.is_some() || self.links.ask.is_some() {
            return;
        }
        self.close_card(cx);
        let words = card.link.words.clone();
        card.editor
            .update(cx, |editor, cx| editor.mark_link(Some(words), cx));
        if card.by_key {
            window.focus(&card.first, cx);
        }
        self.links.card = Some(card);
        cx.notify();
    }

    /// Escape in it.
    pub(super) fn leave_link_card(
        &mut self,
        _: &CloseCard,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(card) = &self.links.card {
            window.focus(&card.editor.focus_handle(cx), cx);
        }
        self.close_card(cx);
    }

    /// Takes the card away, for what one of its buttons does.
    fn use_card(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Card> {
        let card = self.links.card.clone()?;
        self.close_card(cx);
        window.focus(&card.editor.focus_handle(cx), cx);
        Some(card)
    }

    fn put_back_linked(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.use_card(window, cx);
        self.bring_back(false, window, cx);
    }

    fn create_linked(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let card = self.use_card(window, cx);
        if let Some(Leads::Gone {
            path: Some(path), ..
        }) = card.map(|card| card.leads)
            && let Some(folder) = path.parent()
        {
            let folder = folder.to_owned();
            self.make_linked(folder, store::title(&path), window, cx, |_, _, _, _| {});
        }
    }

    fn link_another(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(card) = self.use_card(window, cx) {
            self.pick_note(window, cx);
            self.links.other = Some((card.editor, card.link));
        }
    }

    /// The finder closes, and may have been open for a link.
    pub(super) fn chosen_for_link(&mut self, path: Option<&Path>, cx: &mut Context<Self>) -> bool {
        let Some((editor, link)) = self.links.other.take() else {
            return false;
        };
        let (Some(path), Some(from)) = (path, self.note_of(&editor)) else {
            return path.is_some();
        };
        let old = match editor.read(cx).goes(&link) {
            Goes::Note(path) => store::title(&path),
            Goes::Gone { name, .. } => name,
            Goes::Elsewhere => String::new(),
        };
        let names = self.links.names.clone();
        editor.update(cx, |editor, cx| {
            if !editor.has_link(&link) {
                return;
            }
            let words = editor.text().byte_slice(link.words.clone()).to_string();
            let title = store::title(path);
            // It was called what the note is called, and still is.
            let named = words == old || words == link.address;
            let name = names.filter(|_| link.form == Form::Brackets);
            let new = match name.and_then(|names| names.in_brackets(&from, path)) {
                Some(name) if named => format!("[[{name}]]"),
                Some(name) => format!("[[{name}|{words}]]"),
                None if named => link_to(&from, path, &title),
                None => link_around(&from, path, &words),
            };
            editor.put(link.range.clone(), &new, cx);
        });
        true
    }

    fn unlink(editor: &Entity<Editor>, link: &NoteLink, cx: &mut Context<Self>) {
        editor.update(cx, |editor, cx| {
            if editor.has_link(link) {
                let words = editor.text().byte_slice(link.words.clone()).to_string();
                editor.put(link.range.clone(), &words, cx);
            }
        });
    }

    pub(super) fn remove_link(&mut self, _: &RemoveLink, _: &mut Window, cx: &mut Context<Self>) {
        let Some(note) = &self.note else { return };
        let editor = note.editor.clone();
        if let Some(link) = editor.read(cx).link_here() {
            Self::unlink(&editor, &link, cx);
        }
    }

    // Going where a link leads, and back.

    /// Opens the link at the caret, for the keyboard and the menus.
    pub(super) fn follow_here(
        &mut self,
        beside: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(note) = &self.note else { return };
        let editor = note.editor.clone();
        let it = editor.read(cx);
        let link = it.link_here();
        let link = link.filter(|link| it.goes(link) != Goes::Elsewhere);
        match (link, it.page_here()) {
            (Some(link), _) => self.follow_link(&editor, &link, beside, true, window, cx),
            (None, Some(address)) => cx.open_url(&address),
            _ => {}
        }
    }

    pub(super) fn follow_link(
        &mut self,
        editor: &Entity<Editor>,
        link: &NoteLink,
        beside: bool,
        by_key: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match editor.read(cx).goes(link) {
            Goes::Note(path) => {
                self.close_card(cx);
                self.go_from(editor, &path, beside, window, cx);
            }
            Goes::Gone { .. } => {
                self.show_card(editor.clone(), link.clone(), Some(by_key), window, cx);
            }
            Goes::Elsewhere => {}
        }
    }

    /// To a note that something on the page of `editor` leads to.
    pub(super) fn go_from(
        &mut self,
        editor: &Entity<Editor>,
        path: &Path,
        beside: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let side = [0, 1]
            .into_iter()
            .find(|side| self.editor_on(*side) == Some(editor));
        if let Some(side) = side {
            self.turn(side, window, cx);
        }
        let other = 1 - self.state.open.at();
        let there =
            self.state.open.is_two() && self.note_on(other).is_some_and(|note| note.path == *path);
        if beside && there {
            return self.go_to_side(other, window, cx);
        }
        let from = self.current().map(Path::to_owned);
        if !beside && let Some(from) = from.filter(|from| from != path) {
            self.links.trail.push(from);
            let more = self.links.trail.len().saturating_sub(TRAIL);
            self.links.trail.drain(..more);
        }
        self.show_in_list(path, cx);
        let spot = if beside { Spot::Beside } else { Spot::Here };
        self.open_at(path, spot, true, window, cx);
    }

    pub(super) fn can_go_back(&self) -> bool {
        !self.links.trail.is_empty()
    }

    pub(super) fn go_back(&mut self, _: &GoBack, window: &mut Window, cx: &mut Context<Self>) {
        while let Some(path) = self.links.trail.pop() {
            let there = self.notes.iter().any(|entry| entry.path == path);
            if there && self.current() != Some(&path) {
                self.show_in_list(&path, cx);
                return self.open_at(&path, Spot::Here, true, window, cx);
            }
        }
    }

    // When a note is renamed or moved.

    /// The links in other notes, and its own, follow it.
    pub(super) fn links_follow(
        &mut self,
        from: &Path,
        to: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for known in &mut self.links.trail {
            if known == from {
                to.clone_into(known);
            }
        }
        let Some(before) = self.links.names.clone() else {
            return;
        };
        let after = Arc::new(before.moved(from, to));
        self.set_names(after.clone(), cx);
        // A note on screen belongs to its page, which may hold unsaved words.
        let mut open = Vec::new();
        let mut shown = HashSet::new();
        for note in self.notes_shown() {
            let old = if note.path == *to { from } else { &note.path };
            shown.insert(old.to_owned());
            let moved = Move {
                from,
                to,
                before: &before,
                after: &after,
            };
            let text = note.editor.read(cx).text().to_string();
            let pieces = moved.pieces(old, &text);
            if !pieces.is_empty() {
                note.editor
                    .update(cx, |editor, cx| editor.change_parts(&pieces, cx));
                open.push((note.path.clone(), note.editor.read(cx).version()));
            }
        }
        let library = self.library_read.then(|| self.library.clone());
        let notes = self.notes.iter().filter(|it| is_listed(it));
        let notes: Vec<NoteEntry> = notes.cloned().collect();
        let keeper = self.keeper.clone();
        let mut followed = Followed {
            from: from.to_owned(),
            to: to.to_owned(),
            before,
            after,
            done: Relinked::default(),
            open,
        };
        let work = cx.background_spawn(async move {
            let library = library.unwrap_or_else(|| Library::default().refreshed(&notes));
            let moved = followed.moved();
            let mut wrong = library.wrong_after(&moved);
            wrong.retain(|note| !shown.contains(note));
            followed.done = relink(&wrong, &moved, &keeper);
            followed
        });
        cx.spawn_in(window, async move |this, cx| {
            let followed = work.await;
            this.update(cx, |this, cx| this.links_followed(followed, cx))
                .ok();
        })
        .detach();
    }

    fn links_followed(&mut self, followed: Followed, cx: &mut Context<Self>) {
        let count = followed.open.len() + followed.done.done.len();
        let mut says = Vec::new();
        if count > 0 {
            says.push(format!("Updated links in {}.", self.notes_named(count)));
        }
        says.extend(self.not_updated(&followed.done.failed));
        if says.is_empty() {
            return;
        }
        self.message = Some((About::Links, says.join(" ").into()));
        self.links.followed = (count > 0).then_some(followed);
        if count > 0 {
            self.offer_for_a_while(About::Links, cx);
        }
        self.scan(cx);
        cx.notify();
    }

    fn notes_named(&self, count: usize) -> String {
        if count == 1 {
            return "1 note".into();
        }
        format!("{} notes", self.settings.number_format.write(count))
    }

    fn not_updated(&self, failed: &[(PathBuf, String)]) -> Option<String> {
        match failed {
            [] => None,
            [(path, why)] => {
                let title = store::title(path);
                Some(format!(
                    "Couldn't update the links in \u{201c}{title}\u{201d}: {why}."
                ))
            }
            many => {
                let notes = self.notes_named(many.len());
                Some(format!("Couldn't update the links in {notes}."))
            }
        }
    }

    pub(super) fn can_undo_links(&self) -> bool {
        self.links.followed.is_some()
    }

    pub(super) fn undo_links(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.over(About::Links);
        cx.notify();
        let Some(mut followed) = self.links.followed.take() else {
            return;
        };
        let mut closed = Vec::new();
        let shown: HashMap<PathBuf, Entity<Editor>> = self
            .notes_shown()
            .map(|note| (note.path.clone(), note.editor.clone()))
            .collect();
        let mut open = std::mem::take(&mut followed.open);
        // One that came on screen since is its page's to change.
        let all = std::mem::take(&mut followed.done.done);
        let (now, rest): (Vec<_>, Vec<_>) =
            all.into_iter().partition(|it| shown.contains_key(&it.path));
        followed.done.done = rest;
        open.extend(now.into_iter().map(|it| (it.path, u64::MAX)));
        for (path, version) in open {
            let Some(editor) = shown.get(&path) else {
                closed.push(path);
                continue;
            };
            editor.update(cx, |editor, cx| {
                if !editor.take_back(version, window, cx) {
                    let text = editor.text().to_string();
                    let pieces = followed.back().pieces(&path, &text);
                    editor.change_parts(&pieces, cx);
                }
            });
        }
        let keeper = self.keeper.clone();
        let work = cx.background_spawn(async move {
            let mut failed = relink(&closed, &followed.back(), &keeper).failed;
            failed.extend(std::mem::take(&mut followed.done).undo(&keeper).failed);
            failed
        });
        cx.spawn(async move |this, cx| {
            let failed = work.await;
            this.update(cx, |this, cx| {
                if let Some(says) = this.not_updated(&failed) {
                    this.message = Some((About::Links, says.into()));
                }
                this.scan(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    // Drawing.

    /// What is open about links goes once it has nothing to stand at.
    pub(super) fn follow_links(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let alone = self.finder.is_none() && self.screen.is_none() && self.context.now.is_none();
        if let Some(ask) = &mut self.links.ask {
            let editor = ask.editor.read(cx);
            let start = ask.range.start;
            let now = editor.asks_for_note();
            let there = now.is_some_and(|(range, _)| range.start == start);
            if there && alone && ask.editor.focus_handle(cx).is_focused(window) {
                // Where it is once the line is drawn, if it wasn't yet.
                ask.place = editor.place_of(&(start..start + 1)).or(ask.place);
            } else {
                self.links.ask = None;
            }
        }
        let mut close = false;
        if let Some(card) = &mut self.links.card {
            let place = card.editor.read(cx).place_of(&card.link.words);
            // Until it is drawn only its first button is known to be in it.
            let inside = card.first.is_focused(window) || card.focus.contains_focused(window, cx);
            let left = card.by_key && !inside;
            close = place.is_none() || left || !alone;
            card.place = place;
        }
        if close {
            // Not while this frame is being made.
            let this = cx.weak_entity();
            window.defer(cx, move |_, cx| {
                this.update(cx, |this, cx| this.close_card(cx)).ok();
            });
        }
    }

    pub(super) fn draw_links(
        &mut self,
        theme: Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let ask = self.links.ask.clone().filter(|ask| ask.place.is_some());
        let ask = self.links.asks.follow(ask, motion::MENU, window, cx);
        let card = self.links.card.clone().filter(|card| card.place.is_some());
        let card = self.links.cards.follow(card, motion::MENU, window, cx);
        let ask = ask.map(|seen| Self::draw_ask(seen, theme, window, cx));
        let card = card.map(|seen| self.draw_card(seen, theme, window, cx));
        ask.into_iter().chain(card).collect()
    }

    fn draw_ask(
        (ask, part, live): (Ask, f32, bool),
        theme: Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let row = |(ix, row): (usize, &Row)| {
            let name = match row {
                Row::New(name) => {
                    StyledText::new(format!("New note \u{201c}{name}\u{201d}")).into_any_element()
                }
                Row::Note(known, places) => {
                    let color = gpui::HighlightStyle::color(theme.accent);
                    let places = places.iter().map(|place| (place.clone(), color));
                    StyledText::new(ask.all[*known].title.clone())
                        .with_highlights(places)
                        .into_any_element()
                }
            };
            let (says, side) = match row {
                Row::New(name) => (format!("New note {name}"), None),
                Row::Note(known, _) => {
                    let known = &ask.all[*known];
                    (known.title.clone(), Some(known.side.clone()))
                }
            };
            div()
                .id(("link-to", ix))
                .role(Role::ListBoxOption)
                .aria_label(says)
                .aria_selected(ix == ask.at)
                .flex()
                .flex_none()
                .items_center()
                .gap(px(10.))
                .h(px(ROW))
                .px(px(11.))
                .rounded(px(6.))
                .cursor_pointer()
                .when(ix == ask.at, |el| el.bg(theme.hover))
                .on_mouse_move(cx.listener(move |this, _, _, cx| {
                    if let Some(ask) = this.links.ask.as_mut().filter(|ask| ask.at != ix) {
                        ask.at = ix;
                        cx.notify();
                    }
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        // The keyboard stays in the note.
                        window.prevent_default();
                        this.take_asked(Some(ix), window, cx);
                    }),
                )
                .child(div().flex_1().min_w_0().truncate().child(name))
                .children(side.map(|side| {
                    div()
                        .flex_none()
                        .max_w(px(120.))
                        .truncate()
                        .text_size(px(14.))
                        .text_color(theme.soft)
                        .child(side)
                }))
        };
        let rows: Vec<_> = ask.rows.iter().enumerate().map(row).collect();
        let high = (rows.len() as f32 * ROW + 12.).min(LIST_HIGH);
        let el = panel(
            "link-list",
            ask.place,
            (LIST_WIDE, high),
            part,
            theme,
            window,
        )
        .role(Role::ListBox)
        .aria_label("Notes to link to")
        .p(px(5.))
        .overflow_y_scroll()
        .track_scroll(&ask.scroll)
        .flex()
        .flex_col()
        .font(Typography::get(cx).text)
        .text_size(px(16.))
        .line_height(px(22.))
        .when(part < 1., |el| el.opacity(solid(part, live)))
        .when(live, |el| {
            el.on_mouse_down_out(cx.listener(|this, _, _, cx| this.shut_ask(cx)))
        })
        .children(rows);
        deferred(unless(live, el))
            .with_priority(1)
            .into_any_element()
    }

    fn draw_card(
        &self,
        (card, part, live): (Card, f32, bool),
        theme: Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut buttons: Vec<gpui::Stateful<gpui::Div>> = Vec::new();
        let (says, wide): (SharedString, f32) = match &card.leads {
            Leads::Note { path, says } => {
                let go = |id, name, beside| {
                    let path = path.clone();
                    plain(id, name, theme).on_click(cx.listener(move |this, _, window, cx| {
                        if let Some(card) = this.use_card(window, cx) {
                            this.go_from(&card.editor, &path, beside, window, cx);
                        }
                    }))
                };
                buttons.push(go("card-open", "Open", false));
                buttons.push(go("card-beside", "Open Beside", true));
                (says.clone(), CARD_WIDE)
            }
            Leads::Gone { path, trash } => {
                if *trash {
                    let back = filled("card-put-back", "Put Back", theme).h(px(32.));
                    buttons.push(back.on_click(cx.listener(|this, _, window, cx| {
                        this.put_back_linked(window, cx);
                    })));
                } else if path.is_some() {
                    let create = filled("card-create", "Create It", theme).h(px(32.));
                    buttons.push(create.on_click(cx.listener(|this, _, window, cx| {
                        this.create_linked(window, cx);
                    })));
                }
                let another = plain("card-another", "Link Another Note\u{2026}", theme);
                buttons.push(another.on_click(cx.listener(|this, _, window, cx| {
                    this.link_another(window, cx);
                })));
                let remove = plain("card-remove", "Remove Link", theme);
                buttons.push(remove.on_click(cx.listener(|this, _, window, cx| {
                    if let Some(card) = this.use_card(window, cx) {
                        Self::unlink(&card.editor, &card.link, cx);
                    }
                })));
                let says = if *trash {
                    format!("This note is in {}.", crate::commands::TRASH)
                } else {
                    "This note no longer exists.".to_owned()
                };
                (says.into(), GONE_WIDE)
            }
        };
        if let Some(first) = buttons.first_mut() {
            let el = std::mem::replace(first, div().id("none"));
            *first = el.track_focus(&card.first);
        }
        let el = panel(
            "link-card",
            card.place,
            (wide, CARD_HIGH),
            part,
            theme,
            window,
        )
        .role(Role::Group)
        .aria_label(card.title.clone())
        .track_focus(&card.focus)
        .key_context("LinkCard")
        .on_action(cx.listener(Self::leave_link_card))
        .on_hover(cx.listener(|this, over, _, cx| {
            this.links.over = *over;
            if *over {
                this.links.wait = None;
            } else if this.links.card.as_ref().is_some_and(|card| !card.by_key) {
                this.leave_card(cx);
            }
        }))
        .px(px(18.))
        .pt(px(15.))
        .pb(px(14.))
        .font(Typography::get(cx).text)
        .text_size(px(15.5))
        .line_height(px(23.))
        .when(part < 1., |el| el.opacity(solid(part, live)))
        .child(
            div()
                .mb(px(9.))
                .text_size(px(20.))
                .line_height(px(26.))
                .truncate()
                .child(card.title.clone()),
        )
        .when(!says.is_empty(), |el| {
            let words = div().text_color(theme.soft).text_ellipsis().line_clamp(3);
            el.child(words.child(says))
        })
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(px(6.))
                .mt(px(13.))
                .mx(px(-4.))
                .font_family(crate::fonts::INTERFACE)
                .text_size(px(13.))
                .line_height(px(20.))
                .children(buttons),
        );
        deferred(unless(live, el))
            .with_priority(1)
            .into_any_element()
    }
}

impl Followed {
    fn moved(&self) -> Move<'_> {
        Move {
            from: &self.from,
            to: &self.to,
            before: &self.before,
            after: &self.after,
        }
    }

    /// Links that say what they said before, while the note stays where it is.
    fn back(&self) -> Move<'_> {
        Move {
            from: &self.to,
            to: &self.from,
            before: &self.after,
            after: &self.before,
        }
    }
}

/// A button with a line around it.
fn plain(id: &'static str, label: &'static str, theme: Theme) -> gpui::Stateful<gpui::Div> {
    title_bar::press(id, label, theme)
        .relative()
        .h(px(32.))
        .px(px(12.))
        .rounded(px(7.))
        .whitespace_nowrap()
        .child(
            div()
                .absolute()
                .inset(px(-2.))
                .rounded(px(7.))
                .border_1()
                .border_color(theme.edge.unwrap_or(theme.line)),
        )
        .child(label)
}

/// A little panel under some words, or over them where there is no room.
fn panel(
    id: &'static str,
    words: Option<Bounds<Pixels>>,
    (wide, high): (f32, f32),
    part: f32,
    theme: Theme,
    window: &Window,
) -> gpui::Stateful<gpui::Div> {
    let view = window.viewport_size();
    let (room, tall) = (f32::from(view.width), f32::from(view.height));
    let words = words.unwrap_or_default();
    let (top, bottom) = (f32::from(words.top()), f32::from(words.bottom()));
    let wide = wide.min(room - 2. * APART);
    let left = f32::from(words.left()).min(room - APART - wide).max(APART);
    let above = bottom + high + APART > tall && top > tall - bottom;
    let rise = 5. * (1. - part);
    let most = if above { top } else { tall - bottom } - 6. - APART;
    div()
        .id(id)
        .occlude()
        .absolute()
        .left(px(left))
        .when(above, |el| el.bottom(px(tall - top + 4. - rise)))
        .when(!above, |el| el.top(px(bottom + 4. - rise)))
        .w(px(wide))
        .max_h(px(most.min(LIST_HIGH)))
        .rounded(px(10.))
        .bg(theme.paper)
        .border_1()
        .border_color(theme.edge.unwrap_or(theme.line))
        .shadow(vec![menu_shadow()])
        .text_color(theme.ink)
}
