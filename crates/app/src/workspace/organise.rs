//! Finding notes and words, and moving notes about: the parts of the window
//! that stay out of sight until they are asked for.

use super::title_bar::{tip, tip_for};
use super::*;
use crate::commands::{self, BIN, Command, Needs, Place};
use crate::config::{Shown, View};
use crate::ease::eased;
use crate::editor::Undo;
use crate::finder::{Finder, FinderEvent, Kind, Look, Offer};
use crate::shortcuts::Shortcuts;
use notanib_core::fold::Query;
use notanib_core::library::Hit;
#[cfg(not(test))]
use notanib_core::trash;
use std::collections::{BTreeSet, HashSet};
use std::ops::Range;

/// Reading every note waits this long, so that it isn't in the way of starting.
const READ_AFTER: Duration = Duration::from_millis(400);
/// How long the offer to put a note back stays on screen.
const OFFER_FOR: Duration = Duration::from_secs(12);
/// How many notes are listed before a word is typed.
const RECENT: usize = 50;

/// The bar for finding words in the open note.
pub(super) struct FindBar {
    pub field: Entity<Editor>,
    /// What takes the place of the words.
    with: Entity<Editor>,
    /// The row for that is open.
    pub replacing: bool,
    replaced: Option<Replaced>,
    _edits: [Subscription; 2],
}

/// What was just replaced, as long as the note says the same.
#[derive(Clone, Copy)]
struct Replaced {
    version: u64,
    /// How many at once, or none after one by one.
    all: Option<usize>,
    /// How often it can be taken back from here.
    steps: usize,
}

/// What the bar shows.
#[derive(Clone)]
pub(super) struct FindLine {
    field: Entity<Editor>,
    with: Entity<Editor>,
    pub says: SharedString,
    /// It says how many were replaced.
    replaced: bool,
    any: bool,
}

/// What goes to the next and the previous place in the bar for finding.
const RETURN: (&str, &str) = if cfg!(target_os = "macos") {
    ("\u{21a9}", "\u{21e7}\u{21a9}")
} else {
    ("Enter", "Shift+Enter")
};

/// What replaces all.
const ALL: &str = if cfg!(target_os = "macos") {
    "\u{2318}\u{21a9}"
} else {
    "Ctrl+Enter"
};

pub(super) struct OpenFinder {
    pub finder: Entity<Finder>,
    /// What had the keyboard, and gets it back.
    from: Option<WeakFocusHandle>,
    /// That was the list, which has it after another note was chosen too.
    from_list: bool,
    /// Where the note opens that is found.
    spot: Spot,
    /// It is on a page of its own, and not over the window.
    pub beside: bool,
    _events: Subscription,
}

/// A note in the trash, and where it was.
pub(super) struct Trashed {
    now: PathBuf,
    pub(super) was: PathBuf,
    /// It had a bookmark, in this place.
    marked: Option<usize>,
    template: bool,
}

impl Workspace {
    // Everything the notes say.

    /// Reads the notes that changed. Soon rather than now when nothing waits.
    pub(super) fn read_notes(&mut self, cx: &mut Context<Self>) {
        // The list needs them now if it is to show a tag.
        let waited_for = self.finder.is_some()
            || self.search.is_some()
            || matches!(self.state.shown, Shown::Tag(_));
        let wait = if !waited_for && !self.library_read {
            READ_AFTER
        } else {
            Duration::ZERO
        };
        // What is only there to start from isn't in the way of what was written.
        let notes = self.notes.iter().filter(|entry| is_listed(entry));
        let notes: Vec<NoteEntry> = notes.cloned().collect();
        let library = self.library.clone();
        self.reading = Some(cx.spawn(async move |this, cx| {
            if !wait.is_zero() {
                cx.background_executor().timer(wait).await;
            }
            let read = cx.background_spawn(async move { library.refreshed(&notes) });
            let library = read.await;
            this.update(cx, |this, cx| {
                this.library = library.clone();
                this.library_read = true;
                this.outline.stale = true;
                this.relist();
                let filtered = this.state.view == View::Timeline && this.search.is_none();
                if filtered && this.listed.is_empty() && this.state.shown != Shown::All {
                    // The last note left that folder, or lost that tag.
                    this.show_only(Shown::All, cx);
                }
                if this.search.is_some() {
                    // A note that went or came back has other words to find.
                    this.read_past(cx);
                }
                this.look(cx);
                if let Some(open) = &this.finder {
                    let set = |finder: &mut Finder, cx: &mut Context<Finder>| {
                        finder.set_library(library, cx);
                    };
                    open.finder.update(cx, set);
                }
                cx.notify();
            })
            .ok();
        }));
    }

    /// The newest first, but the notes on screen stay where they are.
    pub(super) fn sort(&mut self) {
        let before = std::mem::take(&mut self.held);
        let shown: Vec<PathBuf> = self.notes_shown().map(|note| note.path.clone()).collect();
        let mut now = Vec::new();
        for path in shown {
            let Some(entry) = self.notes.iter_mut().find(|it| it.path == path) else {
                continue;
            };
            let held = before.iter().find(|held| held.0 == path);
            let date = held.map_or(entry.modified, |held| held.1);
            now.push(std::mem::replace(&mut entry.modified, date));
            self.held.push((path, date));
        }
        store::sort(&mut self.notes);
        for ((path, _), now) in self.held.iter().zip(now) {
            if let Some(entry) = self.notes.iter_mut().find(|it| it.path == *path) {
                entry.modified = now;
            }
        }
    }

    /// Works out which notes the list shows.
    pub(super) fn relist(&mut self) {
        self.rows.stale = true;
        self.tree.clear();
        if let Some(hits) = self.search.as_ref().and_then(|search| search.hits.as_ref()) {
            let by_path: HashMap<&Path, usize> = self
                .notes
                .iter()
                .enumerate()
                .map(|(ix, entry)| (entry.path.as_path(), ix))
                .collect();
            let found = hits
                .iter()
                .filter_map(|(path, _)| by_path.get(path.as_path()));
            self.listed = found.copied().collect();
            return;
        }
        let all = 0..self.notes.len();
        match self.state.view {
            View::Folders => return self.grow_tree(),
            View::Bookmarks => {
                let marked: HashSet<&PathBuf> = self.state.bookmarks.iter().collect();
                let mut listed: Vec<usize> = all
                    .filter(|ix| marked.contains(&self.notes[*ix].path))
                    .collect();
                self.sort_listed(&mut listed);
                self.listed = listed;
                return;
            }
            View::Timeline => {}
        }
        let all = all.filter(|ix| is_listed(&self.notes[*ix]));
        let mut listed: Vec<usize> = match &self.state.shown {
            Shown::All => all.collect(),
            Shown::Folder(folder) => all
                .filter(|ix| self.notes[*ix].path.starts_with(folder))
                .collect(),
            Shown::Tag(tag) => {
                let tagged: HashSet<_> = self.library.tagged(tag).into_iter().collect();
                all.filter(|ix| tagged.contains(&self.notes[*ix].path))
                    .collect()
            }
        };
        self.sort_listed(&mut listed);
        self.listed = listed;
    }

    /// Where a note is in the list.
    pub(super) fn place_in_list(&self, path: &Path) -> Option<usize> {
        self.listed
            .iter()
            .position(|ix| self.notes[*ix].path == path)
    }

    pub(super) fn show_only(&mut self, shown: Shown, cx: &mut Context<Self>) {
        self.forget_versions(cx);
        self.drop_search(cx);
        self.state.view = View::Timeline;
        self.state.shown = shown;
        self.relist();
        self.set_menus(cx);
        let open = self.current().and_then(|path| self.row_of(path));
        self.list
            .scroll_to_item(open.unwrap_or(0), ScrollStrategy::Nearest);
        self.remember();
        cx.notify();
    }

    /// Every folder in ours with a note in it or under it.
    pub(super) fn folders_inside(&self) -> Vec<PathBuf> {
        let mut folders = BTreeSet::new();
        for entry in &self.notes {
            let mut deep = Path::new(&entry.folder).iter().count();
            let mut folder = entry.path.parent();
            while let Some(one) = folder.filter(|_| deep > 0)
                && !folders.contains(one)
            {
                folders.insert(one.to_owned());
                folder = one.parent();
                deep -= 1;
            }
        }
        folders.into_iter().collect()
    }

    /// Those, and ours, with what they are called. Ours come before what is in
    /// them.
    fn folders(&self) -> Vec<(PathBuf, String)> {
        let roots = self.roots();
        let inside = self.folders_inside();
        let mut all = Vec::new();
        for root in self.folders_here() {
            let inside = inside.iter().filter(|it| it.starts_with(&root));
            let inside = inside.map(|it| (it.clone(), roots.says(it)));
            all.push((root.clone(), roots.says(&root)));
            all.extend(inside);
        }
        all
    }

    // The finder.

    /// To choose a note for something, such as the end of a link. Going to one is
    /// what the search over the list is for.
    pub(super) fn pick_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.find_for(Spot::Here, window, cx);
    }

    /// The same, for a tab of its own.
    pub(super) fn new_tab(&mut self, _: &NewTab, window: &mut Window, cx: &mut Context<Self>) {
        self.find_for(Spot::Tab, window, cx);
    }

    /// The same, on a page of its own.
    pub(super) fn pick_beside(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.find_for(Spot::Beside, window, cx);
    }

    fn find_for(&mut self, spot: Spot, window: &mut Window, cx: &mut Context<Self>) {
        if !self.has_folders() {
            return;
        }
        let mut open: Vec<&Path> = self.notes_shown().map(|note| note.path.as_path()).collect();
        // Beside itself a note can be read in one place and written in another.
        let again = (spot == Spot::Beside && !open.is_empty()).then(|| open.remove(0));
        let hit = |entry: &NoteEntry| Hit {
            path: entry.path.clone(),
            title: entry.title.clone(),
            folder: entry.folder.clone(),
            modified: entry.modified,
            in_title: Vec::new(),
            snippet: None,
        };
        // The one before this first, so that the shortcut and Return go back
        // and forth between two notes.
        let by_path: HashMap<&Path, &NoteEntry> = self
            .notes
            .iter()
            .filter(|entry| is_listed(entry))
            .map(|entry| (entry.path.as_path(), entry))
            .collect();
        let before = self.state.places.iter().map(|place| place.note.as_path());
        let before: Vec<&NoteEntry> = before
            .filter(|path| !open.contains(path) && Some(*path) != again)
            .filter_map(|path| by_path.get(path).copied())
            .take(RECENT)
            .collect();
        let known: HashSet<&Path> = before.iter().map(|entry| entry.path.as_path()).collect();
        let rest = self.notes.iter().filter(|entry| {
            !known.contains(entry.path.as_path())
                && !open.contains(&entry.path.as_path())
                && Some(entry.path.as_path()) != again
                && is_listed(entry)
        });
        let recent = before.iter().copied().chain(rest).take(RECENT).map(hit);
        let mut recent: Vec<Hit> = recent.collect();
        // Return still picks another one.
        if let Some(again) = again.and_then(|path| by_path.get(path)) {
            recent.insert(recent.len().min(1), hit(again));
            recent.truncate(RECENT);
        }
        self.open_finder_for(Kind::Notes(recent), spot, window, cx);
    }

    pub(super) fn show_place(
        &mut self,
        _: &ShowFolderOrTag,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.has_folders() {
            self.open_finder(Kind::Shown(self.places_to_show()), window, cx);
        }
    }

    /// Every folder and tag, with how many notes it has.
    pub(super) fn places_to_show(&self) -> Vec<(Shown, String, usize)> {
        let count = self.notes.iter().filter(|entry| is_listed(entry)).count();
        let mut all = vec![(Shown::All, "All notes".to_owned(), count)];
        let mut counts: HashMap<&Path, usize> = HashMap::new();
        for entry in self.notes.iter().filter(|entry| is_listed(entry)) {
            if let Some(folder) = entry.path.parent() {
                *counts.entry(folder).or_default() += 1;
            }
        }
        // A folder has the notes of those in it too.
        for (folder, count) in counts.clone() {
            for around in folder.ancestors().skip(1) {
                *counts.entry(around).or_default() += count;
            }
        }
        let folders = self.folders().into_iter();
        let folders = folders
            .filter(|(folder, name)| !name.is_empty() && !self.is_template(&folder.join("note")));
        all.extend(folders.map(|(folder, name)| {
            let count = counts.get(folder.as_path()).copied().unwrap_or(0);
            (Shown::Folder(folder), name, count)
        }));
        let tags = self.library.tags().into_iter();
        all.extend(tags.map(|(tag, count)| {
            let name = format!("#{tag}");
            (Shown::Tag(tag), name, count)
        }));
        all
    }

    pub(super) fn move_note(&mut self, _: &MoveNote, window: &mut Window, cx: &mut Context<Self>) {
        let Some(note) = &self.note else { return };
        let title = store::title(&note.path);
        let here = note.path.parent().map(Path::to_owned);
        let root = self.root_of(&note.path).or_else(|| self.usable_folder());
        let Some(root) = root.filter(|root| !self.is_away(root)) else {
            return;
        };
        let mut folders = self.folders();
        if let [(_, top), ..] = folders.as_mut_slice()
            && top.is_empty()
        {
            // It has a name, but not one that says what it is.
            "Top folder".clone_into(top);
        }
        folders.retain(|(folder, _)| Some(folder) != here.as_ref());
        let kind = Kind::Move {
            title,
            folders,
            root,
        };
        self.open_finder(kind, window, cx);
    }

    /// Whether there is what a command needs.
    pub(super) fn possible(&self, cx: &App) -> impl Fn(&Command) -> bool + use<'_> {
        let styles = self.note.as_ref().map(|note| note.editor.read(cx).styles());
        let link = self
            .note
            .as_ref()
            .is_some_and(|note| note.editor.read(cx).is_at_link());
        move |command| match command.needs {
            Needs::Nothing => command.id != "settings" || self.screen.is_none(),
            Needs::Folder => self.has_folders(),
            Needs::Note => self.note.is_some(),
            Needs::Words => styles.as_ref().is_some_and(|styles| styles.selected),
            Needs::Table => styles.as_ref().is_some_and(|styles| styles.table),
            Needs::Trashed => self.trashed.is_some(),
            Needs::Link => link,
            Needs::Back => self.can_go_back(),
        }
    }

    /// The palette: everything that can be done now, by name.
    pub(super) fn show_commands(
        &mut self,
        _: &ShowCommands,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let shortcuts = Shortcuts::get(cx);
        let can = self.possible(cx);
        let offer = |command: &'static Command| Offer {
            command,
            name: command.name(self.settings.paste),
            keys: shortcuts.shown(command.id),
        };
        let offers = commands::for_palette().filter(|command| can(command));
        let offers = offers.map(offer).collect();
        drop(can);
        self.open_finder(Kind::Commands(offers), window, cx);
    }

    pub(super) fn switch_theme(
        &mut self,
        _: &SwitchTheme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.reload_themes(window, cx);
        let appearance = self.appearance(window);
        let look = |entry: &crate::themes::Entry| {
            Some(Look {
                id: entry.id.clone(),
                name: entry.name.clone(),
                colors: self.themes.look(entry, appearance)?,
            })
        };
        let all: Vec<_> = self.themes.entries().iter().filter_map(look).collect();
        let chosen = self.themes.chosen_id();
        let now = all.iter().position(|look| look.id == chosen);
        self.open_finder(Kind::Themes { all, now }, window, cx);
    }

    /// Does what was chosen in the palette, once the window is as it will be.
    fn carry_out(&mut self, command: &Command, window: &mut Window, cx: &mut Context<Self>) {
        if command.place != Place::Anywhere && self.screen.is_some() {
            self.close_settings(&CloseSettings, window, cx);
        }
        if command.place == Place::Writing {
            self.focus_note(window, cx);
        }
        self.to_do = Some((command.action)());
        cx.notify();
    }

    pub(super) fn open_finder(&mut self, kind: Kind, window: &mut Window, cx: &mut Context<Self>) {
        self.open_finder_for(kind, Spot::Here, window, cx);
    }

    fn open_finder_for(
        &mut self,
        kind: Kind,
        spot: Spot,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(open) = &self.finder {
            let again = open.spot == spot && open.finder.read(cx).kind().is_like(&kind);
            if again {
                return self.close_finder(true, window, cx);
            }
        }
        self.close_menu(window, cx);
        // A name being changed is settled first, as a click elsewhere would.
        self.finish_renaming(window, cx);
        let (from, from_list) = match self.finder.take() {
            Some(open) => {
                self.leave_pick(open.beside);
                (open.from, open.from_list)
            }
            None => (
                self.beside_page(window, cx),
                self.list_focus.is_focused(window),
            ),
        };
        let ahead = self.ahead(cx);
        let library = self.library_read.then(|| self.library.clone());
        let roots = self.roots();
        let finder = cx.new(|cx| {
            Finder::new(
                kind,
                roots,
                library,
                ahead,
                spot == Spot::Beside,
                window,
                cx,
            )
        });
        window.focus(&finder.focus_handle(cx), cx);
        let events = cx.subscribe_in(&finder, window, Self::finder_said);
        self.finder = Some(OpenFinder {
            finder,
            from,
            from_list,
            spot,
            beside: spot == Spot::Beside,
            _events: events,
        });
        self.read_notes(cx);
        cx.notify();
    }

    /// For measuring: whether the search is still looking, and what is selected.
    #[cfg(feature = "profiler")]
    pub fn is_looking(&self, cx: &App) -> bool {
        self.is_waiting(cx)
    }

    #[cfg(feature = "profiler")]
    pub fn selected(&self, cx: &App) -> Option<(PathBuf, String)> {
        let note = self.note.as_ref()?;
        let editor = note.editor.read(cx);
        let range = editor.place().0.range();
        Some((
            note.path.clone(),
            editor.text().to_string().get(range)?.to_owned(),
        ))
    }

    /// Closes it. If nothing came of it, or something that isn't about a note,
    /// the keyboard goes back to exactly where it was.
    fn close_finder(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.finder.take() else {
            return;
        };
        if back {
            self.leave_pick(open.beside);
        }
        if matches!(open.finder.read(cx).kind(), Kind::Themes { .. }) {
            // What was only looked at goes.
            self.recolor(window, cx);
        }
        let from = open.from.filter(|_| back).and_then(|from| from.upgrade());
        if let Some(from) = from {
            window.focus(&from, cx);
        } else if open.from_list && self.list_shown() {
            window.focus(&self.list_focus.clone(), cx);
        } else {
            self.focus_note(window, cx);
        }
        cx.notify();
    }

    fn finder_said(
        &mut self,
        _: &Entity<Finder>,
        event: &FinderEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // A press in the menu over it is not one beside it.
        if matches!(event, FinderEvent::Closed) && self.context.now.is_some() {
            return;
        }
        if let FinderEvent::Preview(id) = event {
            let look = self.themes.entry(id);
            let look = look.and_then(|entry| self.themes.look(entry, self.appearance(window)));
            if let Some(look) = look {
                self.color_to(look, window, cx);
            }
            return;
        }
        let back = !matches!(
            event,
            FinderEvent::Note(..)
                | FinderEvent::Move(_)
                | FinderEvent::Template(_)
                | FinderEvent::Manage
        );
        let spot = self.finder.as_ref().map_or(Spot::Here, |open| open.spot);
        self.picked = !back && self.is_picking();
        self.close_finder(back, window, cx);
        let chosen = match event {
            FinderEvent::Note(path, _) => Some(path.as_path()),
            _ => None,
        };
        if self.chosen_for_link(chosen, cx) {
            return;
        }
        match event {
            FinderEvent::Note(path, found) => {
                self.show_in_list(path, cx);
                self.finish_renaming(window, cx);
                self.open_at(path, spot, true, window, cx);
                if let Some((words, place)) = found {
                    self.words = words.clone();
                    match &mut self.opening {
                        Some(opening) => opening.found = Some(place.clone()),
                        None => self.go_to_place(place, cx),
                    }
                }
            }
            FinderEvent::Shown(shown) => {
                self.show_only(shown.clone(), cx);
                self.go_to_list(&GoToList, window, cx);
            }
            FinderEvent::Move(folder) => self.move_to(folder, window, cx),
            FinderEvent::Do(command) => self.carry_out(command, window, cx),
            FinderEvent::Theme(id) if self.screen.is_some() => self.pick_theme(id, window, cx),
            FinderEvent::Theme(id) => self.use_theme(id, window, cx),
            FinderEvent::Template(template) => self.start_from(template, window, cx),
            FinderEvent::Manage => {
                self.focus_note(window, cx);
                self.edit_template(&EditTemplate, window, cx);
            }
            FinderEvent::Preview(_) | FinderEvent::Closed => {}
        }
    }

    /// Has the list show a note that is about to be opened.
    pub(super) fn show_in_list(&mut self, path: &Path, cx: &mut Context<Self>) {
        if self.drop_search(cx).is_some() {
            self.relist();
        }
        if self.place_in_list(path).is_none() {
            match self.state.view {
                View::Timeline => self.show_only(Shown::All, cx),
                View::Folders => {
                    if let Some(folder) = self.folder_of(path) {
                        self.open_folders_to(&folder);
                    }
                    self.relist();
                }
                View::Bookmarks => {}
            }
        }
        self.scroll_to(path, ScrollStrategy::Nearest);
    }

    pub(super) fn go_to_place(&mut self, place: &Range<usize>, cx: &mut Context<Self>) {
        if let Some(note) = &self.note {
            note.editor.update(cx, |editor, cx| {
                editor.go_to_place(place);
                cx.notify();
            });
        }
    }

    // Finding in the open note.

    pub(super) fn find_in_note(&mut self, _: &Find, window: &mut Window, cx: &mut Context<Self>) {
        self.show_find_bar(true, window, cx);
        if let Some(bar) = &self.find_bar {
            let field = bar.field.clone();
            field.update(cx, |field, cx| field.select_everything(window, cx));
            window.focus(&field.focus_handle(cx), cx);
        }
    }

    /// The same with the second row. The keyboard goes to it if there is
    /// something to look for.
    pub(super) fn replace_in_note(
        &mut self,
        _: &Replace,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Nobody writes in an earlier version.
        if self.versions.is_some() {
            return self.find_in_note(&Find, window, cx);
        }
        self.show_find_bar(true, window, cx);
        let nothing = self.words.trim().is_empty();
        let Some(bar) = &mut self.find_bar else {
            return;
        };
        bar.replacing = true;
        let field = if nothing { &bar.field } else { &bar.with }.clone();
        field.update(cx, |field, cx| field.select_everything(window, cx));
        window.focus(&field.focus_handle(cx), cx);
        cx.notify();
    }

    /// Replaces the place that is selected, or all of them.
    pub(super) fn replace_found(&mut self, all: bool, window: &mut Window, cx: &mut Context<Self>) {
        let with = self.instead.clone();
        let (Some(note), Some(bar)) = (&self.note, &mut self.find_bar) else {
            return;
        };
        if !bar.replacing || self.versions.is_some() {
            return;
        }
        let before = bar.replaced;
        note.editor.update(cx, |editor, cx| {
            let was = editor.version();
            let count = if all {
                editor.replace_all_found(&with, cx)
            } else {
                editor.replace_found(&with, window, cx);
                0
            };
            let version = editor.version();
            if version != was {
                let before = before.filter(|it| it.version == was);
                bar.replaced = Some(Replaced {
                    version,
                    all: all.then_some(count),
                    steps: before.map_or(0, |it| it.steps) + 1,
                });
            }
        });
        cx.notify();
    }

    /// What was replaced from the bar, if nothing was written since.
    fn just_replaced(&self, cx: &App) -> Option<Replaced> {
        let version = self.note.as_ref()?.editor.read(cx).version();
        let replaced = self.find_bar.as_ref()?.replaced;
        replaced.filter(|it| it.version == version && it.steps > 0)
    }

    /// From the bar: says whether there was something to take back.
    fn take_back_replaced(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(replaced) = self.just_replaced(cx) else {
            return false;
        };
        let (Some(note), Some(bar)) = (&self.note, &mut self.find_bar) else {
            return false;
        };
        note.editor.update(cx, |editor, cx| {
            editor.take_back(replaced.version, window, cx);
            bar.replaced = Some(Replaced {
                version: editor.version(),
                all: None,
                steps: replaced.steps - 1,
            });
        });
        cx.notify();
        true
    }

    /// Shows the bar with the words last looked for. With `go`, selects the
    /// first of them from the caret on.
    fn show_find_bar(&mut self, go: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.read_on_page() else {
            return;
        };
        if self.find_bar.is_some() {
            return;
        }
        let from = editor.read(cx).place().0.range().start;
        let query = Query::new(&self.words);
        editor.update(cx, |editor, cx| editor.find(query, go.then_some(from), cx));
        let words = self.words.clone();
        let field = cx.new(|cx| {
            let mut field = Editor::field(&words, window, cx);
            field.set_placeholder("Find in this note");
            field.set_label("Find in this note");
            field
        });
        let edits = cx.subscribe(&field, |this, field, event, cx| {
            if matches!(event, EditorEvent::Edited) {
                this.words = field.read(cx).text().to_string();
                if let Some(bar) = &mut this.find_bar {
                    bar.replaced = None;
                }
                let query = Query::new(&this.words);
                if let Some(editor) = this.read_on_page() {
                    editor.update(cx, |editor, cx| {
                        let from = editor.place().0.range().start;
                        editor.find(query, Some(from), cx);
                    });
                }
            }
        });
        let instead = self.instead.clone();
        let with = cx.new(|cx| {
            let mut field = Editor::field(&instead, window, cx);
            field.set_placeholder("Replace with");
            field.set_label("Replace with");
            field
        });
        let changes = cx.subscribe(&with, |this, field, event, cx| {
            if matches!(event, EditorEvent::Edited) {
                this.instead = field.read(cx).text().to_string();
                if let Some(bar) = &mut this.find_bar {
                    bar.replaced = None;
                }
                cx.notify();
            }
        });
        self.replace_rows = There::default();
        self.find_bar = Some(FindBar {
            field,
            with,
            replacing: false,
            replaced: None,
            _edits: [edits, changes],
        });
        cx.notify();
    }

    pub(super) fn find_again(
        &mut self,
        forward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.words.trim().is_empty() {
            return self.find_in_note(&Find, window, cx);
        }
        self.show_find_bar(false, window, cx);
        if let Some(editor) = self.read_on_page() {
            editor.update(cx, |editor, cx| {
                editor.go_to_found(forward, window, cx);
            });
        }
    }

    pub(super) fn find_selection(
        &mut self,
        _: &FindSelection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let words = self
            .read_on_page()
            .and_then(|editor| editor.read(cx).selected_words());
        if let Some(words) = words {
            self.words = words;
            let replacing = self.find_bar.take().is_some_and(|bar| bar.replacing);
            self.show_find_bar(false, window, cx);
            if let Some(bar) = &mut self.find_bar {
                bar.replacing = replacing;
            }
        }
    }

    pub(super) fn close_find_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(bar) = self.find_bar.take() else {
            return;
        };
        if let Some(editor) = self.read_on_page() {
            editor.update(cx, |editor, cx| editor.stop_finding(cx));
        }
        let fields = [&bar.field, &bar.with];
        let mut fields = fields.iter().map(|field| field.focus_handle(cx));
        if self.bar_focus.contains_focused(window, cx) || fields.any(|it| it.is_focused(window)) {
            self.focus_note(window, cx);
        }
        cx.notify();
    }

    pub(super) fn find_line(&self, cx: &App) -> Option<FindLine> {
        let bar = self.find_bar.as_ref()?;
        let found = self.read_on_page()?.read(cx).found();
        let all = self.just_replaced(cx).and_then(|it| it.all);
        let says: SharedString = match found {
            _ if all.is_some() => {
                let count = self.settings.number_format.write(all.unwrap_or(0));
                format!("{count} replaced").into()
            }
            _ if self.words.trim().is_empty() => "".into(),
            Some((_, 0)) => "Not found".into(),
            Some((0, 1)) => "1 place".into(),
            Some((0, all)) => format!("{all} places").into(),
            Some((at, all)) => format!("{at} of {all}").into(),
            None => "".into(),
        };
        Some(FindLine {
            field: bar.field.clone(),
            with: bar.with.clone(),
            says,
            replaced: all.is_some(),
            any: found.is_some_and(|(_, all)| all > 0),
        })
    }

    /// One line above the note, in the same place as a notice, and a second one
    /// for replacing.
    pub(super) fn find_bar(
        &mut self,
        (line, part, live): (FindLine, f32, bool),
        theme: Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let FindLine {
            field,
            with,
            says,
            replaced,
            any,
        } = line;
        // It goes with the whole bar, not before it.
        let open = match &self.find_bar {
            Some(bar) => bar.replacing && self.versions.is_none(),
            None => self.replace_rows.is_there(),
        };
        let second = open.then_some(());
        let second = (self.replace_rows).follow(second, motion::NOTICE, window, cx);
        let (opened, second_live) = second.map_or((0., false), |((), part, live)| (part, live));
        let first = opened < 1. && self.versions.is_none();
        let count = swap("count", says.clone(), motion::HOVER, |says| {
            div()
                .whitespace_nowrap()
                .child(says.clone())
                .into_any_element()
        });
        let margin = px(self.bar_margin());
        let row = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.))
            .h(px(BAR))
            .pl(margin)
            .pr(px(14.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h(px(20.))
                    .text_size(px(14.))
                    .line_height(px(20.))
                    .child(field),
            )
            .child(
                div()
                    .id("found-count")
                    .role(Role::Status)
                    .aria_label(says.clone())
                    .flex_none()
                    .px(px(8.))
                    .text_color(theme.soft)
                    .child(count),
            )
            .when(replaced, |el| {
                el.child(
                    button("undo-replacing", "Undo", theme)
                        .tooltip(tip_for("Undo", Undo, theme))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.take_back_replaced(window, cx);
                        })),
                )
            })
            .child(
                button("find-previous", "Previous", theme)
                    .tooltip(tip("Previous", RETURN.1.into(), theme))
                    .on_click(
                        cx.listener(|this, _, window, cx| this.find_again(false, window, cx)),
                    ),
            )
            .child(
                button("find-next", "Next", theme)
                    .tooltip(tip("Next", RETURN.0.into(), theme))
                    .on_click(cx.listener(|this, _, window, cx| this.find_again(true, window, cx))),
            )
            .when(first, |el| {
                let more = button("find-replace", "Replace", theme)
                    .tooltip(tip_for("Replace", Replace, theme))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.replace_in_note(&Replace, window, cx);
                    }));
                // It closes up as the row below opens.
                let more = div()
                    .flex_none()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .when(opened > 0., |el| {
                        el.max_w(px(72. * (1. - opened))).opacity(1. - opened)
                    })
                    .child(more);
                el.child(unless(opened > 0., more))
            })
            .child(
                button("find-done", "Done", theme)
                    .tooltip(tip("Done", "Esc".into(), theme))
                    .on_click(cx.listener(|this, _, window, cx| this.close_find_bar(window, cx))),
            );
        let act = |id, label, keys: &str, all: bool| {
            button(id, label, theme)
                .tooltip(tip(label, keys.to_owned(), theme))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.replace_found(all, window, cx);
                }))
        };
        let acts = div()
            .flex()
            .flex_none()
            .gap(px(4.))
            .child(act("replace-found", "Replace", RETURN.0, false))
            .child(act("replace-all", "Replace All", ALL, true));
        let acts = eased(
            "replace-acts",
            if any { 1. } else { 0.45 },
            motion::HOVER,
            acts,
            |el, now| el.opacity(now),
        );
        // Drawn before any of it shows, or the first letters typed there are lost.
        let second = second.is_some().then(|| {
            let row = div()
                .when(second_live, |el| el.key_context("ReplaceRow"))
                .flex()
                .items_center()
                .gap(px(4.))
                .h(px(BAR))
                .pl(margin)
                .pr(px(14.))
                .border_t_1()
                .border_color(theme.line)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h(px(20.))
                        .text_size(px(14.))
                        .line_height(px(20.))
                        .child(with),
                )
                .child(acts);
            unfold("replace-row", opened, unless(second_live, row))
        });
        let el = div()
            .id("find-bar")
            .when(live, |el| el.key_context("FindBar"))
            .track_focus(&self.bar_focus)
            .role(Role::Group)
            .aria_label("Find in this note")
            .flex()
            .flex_col()
            .flex_none()
            .bg(theme.notice)
            // Undo in the fields, right after replacing, is about the note.
            .capture_action(cx.listener(|this, _: &Undo, window, cx| {
                if this.take_back_replaced(window, cx) {
                    cx.stop_propagation();
                }
            }))
            .child(row)
            .children(second);
        bar_in("find", part, live, el)
    }

    // Moving and throwing away.

    fn move_to(&mut self, folder: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(note), Some(root)) = (&self.note, self.root_of(folder)) else {
            return;
        };
        let path = note.path.clone();
        let folder = folder.strip_prefix(&root).unwrap_or(folder);
        let folder = store::with_slashes(folder);
        self.change_place(path, Change::Folder { root, folder }, window, cx);
    }

    /// Puts the open note in the system's trash, once its words are in its file.
    pub(super) fn trash_note(
        &mut self,
        _: &TrashNote,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Not while looking for another one, and not one that is on its way.
        if self.finder.is_some() || self.opening.is_some() || self.renaming.is_some() {
            return;
        }
        if let Some(path) = self.note.as_ref().map(|note| note.path.clone()) {
            self.throw(&path, window, cx);
        }
    }

    /// Any note of the list. One that isn't on screen has nothing unsaved.
    pub(super) fn throw(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let file = self.notes_shown().find(|note| note.path == path);
        let Some(file) = file.map(|note| note.file.clone()) else {
            let path = path.to_owned();
            let keeper = self.keeper.clone();
            let thrown = cx.background_spawn(async move {
                let thrown = trash::throw_away(&path);
                if thrown.is_ok() {
                    keeper.trashed(&path);
                }
                (thrown, path)
            });
            cx.spawn_in(window, async move |this, cx| {
                let (thrown, was) = thrown.await;
                this.update_in(cx, |this, window, cx| match thrown {
                    Ok(now) => this.thrown_away(None, now, was, window, cx),
                    Err(error) => this.not_thrown(&error, cx),
                })
                .ok();
            })
            .detach();
            return;
        };
        let keeper = self.keeper.clone();
        cx.spawn_in(window, async move |this, cx| {
            if !Self::put_away(&this, &file, cx).await {
                return;
            }
            let ready = this.update(cx, |this, cx| {
                let shown = [&mut this.note, &mut this.other].into_iter().flatten();
                let mut shown = shown.into_iter();
                let Some(note) = shown.find(|note| Arc::ptr_eq(&note.file, &file)) else {
                    return false;
                };
                // Words that are only in the recovery folder would be left behind,
                // or thrown away without a choice.
                if note.dirty(cx) || note.trouble.is_some() {
                    note.aside = Some(format!("It wasn't moved to {BIN}."));
                    cx.notify();
                    return false;
                }
                true
            });
            if !ready.unwrap_or(false) {
                return;
            }
            let thrown = cx.background_spawn({
                let file = file.clone();
                // Held to the end, so a save can't come between.
                async move {
                    let file = lock(&file);
                    let now = trash::throw_away(file.path())?;
                    keeper.trashed(file.path());
                    Ok::<_, std::io::Error>((now, file.path().to_owned()))
                }
            });
            let thrown = thrown.await;
            this.update_in(cx, |this, window, cx| match thrown {
                Ok((now, was)) => this.thrown_away(Some(&file), now, was, window, cx),
                Err(error) => this.not_thrown(&error, cx),
            })
            .ok();
        })
        .detach();
    }

    fn not_thrown(&mut self, error: &std::io::Error, cx: &mut Context<Self>) {
        let why = store::why(error);
        self.say(format!("Couldn't move it to {BIN}: {why}"));
        cx.notify();
    }

    /// `file` is there if it was on screen.
    fn thrown_away(
        &mut self,
        file: Option<&Arc<Mutex<NoteFile>>>,
        now: Option<PathBuf>,
        was: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let next = self.place_in_list(&was).unwrap_or(0);
        self.notes.retain(|entry| entry.path != was);
        self.relist();
        let title = store::title(&was);
        let template = self.is_template(&was);
        let says = if template {
            self.template_thrown(&was)
        } else {
            format!("\u{201c}{title}\u{201d} is in {BIN}.")
        };
        self.message = Some((About::Trash, says.into()));
        let marked = self.unmark(&was);
        self.trashed = now.map(|now| Trashed {
            now,
            was: was.clone(),
            marked,
            template,
        });
        self.offer_for_a_while(About::Trash, cx);
        let Some(file) = file else {
            // It may have come on screen meanwhile, and says so then.
            self.state.open.close_unseen(&was);
            self.remember();
            self.on_each(|this| this.look_at_note(cx));
            self.scan(cx);
            cx.notify();
            return;
        };
        let there = self.on_file(file, |this| {
            let dirty = this.note.as_ref().is_some_and(|note| note.dirty(cx));
            if dirty {
                // Written in the moment it took. Those words have no file now,
                // and the note says so and stays.
                this.look_at_note(cx);
            }
            !dirty
        });
        let on_page = self
            .notes_shown()
            .find(|note| Arc::ptr_eq(&note.file, file))
            .is_some_and(|note| note.editor.focus_handle(cx).is_focused(window));
        // Another tab comes first, and then the list.
        let gone = there == Some(true) && !self.drop_note(&was, on_page, window, cx);
        if gone && template {
            // Back to the note before it, and no other.
            let before = self.before_template.take().and_then(|(_, before)| before);
            match before.filter(|note| self.notes.iter().any(|entry| entry.path == *note)) {
                Some(path) => self.go_to(&path, on_page, window, cx),
                None => window.focus(&self.focus, cx),
            }
        } else if gone {
            let next = next.min(self.listed.len().saturating_sub(1));
            match self.listed.get(next).map(|ix| self.notes[*ix].path.clone()) {
                Some(path) => self.go_to(&path, on_page, window, cx),
                None => window.focus(&self.focus, cx),
            }
        }
        self.scan(cx);
        cx.notify();
    }

    /// A message with something to do about it goes by itself.
    pub(super) fn offer_for_a_while(&mut self, about: About, cx: &mut Context<Self>) {
        self.offer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(OFFER_FOR).await;
            this.update(cx, |this, cx| {
                this.over(about);
                cx.notify();
            })
            .ok();
        }));
    }

    pub(super) fn put_back(&mut self, _: &PutBack, window: &mut Window, cx: &mut Context<Self>) {
        if self.can_put_folder_back() {
            return self.put_folder_back(window, cx);
        }
        self.bring_back(true, window, cx);
    }

    /// `open` is whether to go to it.
    pub(super) fn bring_back(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(trashed) = self.trashed.take() else {
            return;
        };
        let (now, was) = (trashed.now.clone(), trashed.was.clone());
        let keeper = self.keeper.clone();
        let work = cx.background_spawn(async move {
            let result = store::put_back(&now, &was);
            if result.is_ok() {
                keeper.put_back(&was);
            }
            (result, was)
        });
        cx.spawn_in(window, async move |this, cx| {
            let (result, was) = work.await;
            this.update_in(cx, |this, window, cx| {
                this.over(About::Trash);
                match result {
                    Ok(()) => {
                        let marks = &mut this.state.bookmarks;
                        if let Some(at) = trashed.marked.filter(|_| !marks.contains(&was)) {
                            marks.insert(at.min(marks.len()), was.clone());
                        }
                        // A template is managed, not written in.
                        if open && !trashed.template {
                            this.open_note(&was, window, cx);
                        }
                        this.scan(cx);
                    }
                    Err(error) => {
                        this.say(format!(
                            "Couldn't put it back: {}. It is still in {BIN}",
                            store::why(&error)
                        ));
                        this.trashed = Some(trashed);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn can_put_back(&self) -> bool {
        self.trashed.is_some()
    }

    /// What was just moved to the trash was a template, and it still says so.
    pub(super) fn threw_template(&self) -> bool {
        let told = matches!(self.message, Some((About::Trash, _)));
        told && self.trashed.as_ref().is_some_and(|it| it.template)
    }
}

/// Tests keep out of the Trash of whoever runs them.
#[cfg(test)]
mod trash {
    use std::io;
    use std::path::{Path, PathBuf};

    pub fn throw_away(path: &Path) -> io::Result<Option<PathBuf>> {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let now = path.with_file_name(format!(".thrown away {name}"));
        std::fs::rename(path, &now).map(|()| Some(now))
    }
}
