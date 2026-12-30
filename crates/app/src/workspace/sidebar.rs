//! The list of notes: the search, the three views, and under them the notes by
//! date, in their folders, or only those with a bookmark.

use super::found::FoundPast;
use super::rows::{Face, Passing, Sign, moved, stroke};
use super::title_bar::{press, tip, tip_for};
use super::*;
use crate::config::{Dated, View};
use crate::dates;
use crate::ease::{Seen, There, appearing, marks};
use crate::icons::{self, icon};
use gpui::{
    BoxShadow, DragMoveEvent, MouseButton, MouseDownEvent, Pixels, Point, ScrollHandle, hsla,
    point, relative,
};
use notanib_core::folders as folder;
use notanib_core::library::Found;
use std::collections::HashSet;

/// Where its names and lines start and end.
pub(super) const LEFT: f32 = 22.67;
pub(super) const RIGHT: f32 = 23.;
pub(super) const ROW: f32 = 53.;
pub(super) const BRANCH: f32 = 39.;
/// The row under the list that leads to the settings, and in them back.
pub(super) const FOOT: f32 = 50.;
/// How much further in what is in a folder starts.
const STEP: f32 = 16.;
/// More notes than anyone reads through. Another word finds it sooner.
const MOST: usize = 100;

/// Looking for notes, from when the field has the keyboard.
pub(super) struct Search {
    /// What notes used to say, and how much of that is there while it goes.
    pub past: FoundPast,
    pub shown: There<FoundPast>,
    /// The arrow keys are on one of those.
    pub on_past: Option<usize>,
    pub scroll: ScrollHandle,
    /// The notes found, and where in them. None until something is typed.
    pub hits: Option<Vec<Hit>>,
    pub total: usize,
    looking: Option<Task<()>>,
    /// Return was pressed before the search was over.
    open_when_found: bool,
    /// Where the writer was before the arrow keys went through what was found.
    /// Escape goes back there.
    from: Option<Place>,
    /// The note that was open. Once it is another, the list has to show that.
    note: Option<PathBuf>,
    /// The list was away, or the writer in Focus, and will be again.
    before: (bool, bool, bool, bool),
}

type Hit = (PathBuf, Option<Range<usize>>);

/// A row of the folders.
pub(super) enum Branch {
    Folder {
        path: PathBuf,
        level: usize,
        open: bool,
    },
    Note {
        ix: usize,
        level: usize,
    },
    /// What there is to say in a folder that can't be reached, on two rows. The
    /// second has the buttons.
    Away {
        folder: PathBuf,
        second: bool,
    },
}

impl Workspace {
    // What the list shows.

    /// The writer's folders in their own order. In them the folder with the note
    /// last changed is first, and the notes are by name. Only what is open is
    /// in it.
    pub(super) fn grow_tree(&mut self) {
        #[derive(Default)]
        struct Inside<'a> {
            folders: Vec<&'a Path>,
            notes: Vec<usize>,
        }
        fn grow(
            folder: &Path,
            level: usize,
            inside: &HashMap<&Path, Inside>,
            open: &HashSet<&Path>,
            tree: &mut Vec<Branch>,
        ) {
            let open_here = open.contains(folder);
            tree.push(Branch::Folder {
                path: folder.to_owned(),
                level,
                open: open_here,
            });
            let Some(here) = inside.get(folder).filter(|_| open_here) else {
                return;
            };
            for path in &here.folders {
                grow(path, level + 1, inside, open, tree);
            }
            let notes = here.notes.iter();
            tree.extend(notes.map(|ix| Branch::Note {
                ix: *ix,
                level: level + 1,
            }));
        }
        let roots: HashSet<&Path> = self.state.folders.iter().map(PathBuf::as_path).collect();
        let open: HashSet<&Path> = self
            .state
            .open_folders
            .iter()
            .map(PathBuf::as_path)
            .collect();
        let mut inside: HashMap<&Path, Inside> = HashMap::new();
        let mut known: HashSet<&Path> = HashSet::new();
        for (ix, entry) in self.notes.iter().enumerate() {
            let Some(mut folder) = entry.path.parent() else {
                continue;
            };
            inside.entry(folder).or_default().notes.push(ix);
            while !roots.contains(folder) && known.insert(folder) {
                let Some(above) = folder.parent() else { break };
                inside.entry(above).or_default().folders.push(folder);
                folder = above;
            }
        }
        for (folder, here) in &mut inside {
            // What is closed isn't drawn, so its order can wait.
            if open.contains(folder) {
                here.notes
                    .sort_by_cached_key(|ix| self.notes[*ix].title.to_lowercase());
            }
        }
        let mut tree = Vec::new();
        for root in &self.state.folders {
            if !self.is_away(root) {
                grow(root, 0, &inside, &open, &mut tree);
                continue;
            }
            let open = open.contains(root.as_path());
            tree.push(Branch::Folder {
                path: root.clone(),
                level: 0,
                open,
            });
            if open {
                tree.extend([false, true].map(|second| Branch::Away {
                    folder: root.clone(),
                    second,
                }));
            }
        }
        self.listed = tree
            .iter()
            .filter_map(|branch| match branch {
                Branch::Note { ix, .. } => Some(*ix),
                _ => None,
            })
            .collect();
        self.tree = tree;
    }

    /// Opens a folder and those it is in, so that a note in it can be seen.
    pub(super) fn open_folders_to(&mut self, folder: &Path) {
        let Some(root) = self.root_of(folder) else {
            return;
        };
        for folder in folder.ancestors().take_while(|it| it.starts_with(&root)) {
            if !self.state.open_folders.iter().any(|open| open == folder) {
                self.state.open_folders.push(folder.to_owned());
            }
        }
    }

    fn turn_folder(&mut self, folder: &Path, open: bool, cx: &mut Context<Self>) {
        self.state.open_folders.retain(|other| other != folder);
        if open {
            self.state.open_folders.push(folder.to_owned());
        }
        self.relist();
        self.remember();
        cx.notify();
    }

    /// The folder a note is in, if it is in one of ours.
    pub(super) fn folder_of(&self, path: &Path) -> Option<PathBuf> {
        let entry = self.notes.iter().find(|entry| entry.path == path)?;
        entry.path.parent().map(Path::to_owned)
    }

    /// Which row a note is on.
    pub(super) fn row_of(&self, path: &Path) -> Option<usize> {
        if self.tree.is_empty() {
            return self.place_in_list(path);
        }
        self.tree.iter().position(
            |branch| matches!(branch, Branch::Note { ix, .. } if self.notes[*ix].path == path),
        )
    }

    pub(super) fn scroll_to(&self, path: &Path, how: ScrollStrategy) {
        if let Some(row) = self.row_of(path) {
            self.reveal_row(row, how);
        }
    }

    pub(super) fn show_view(&mut self, view: View, cx: &mut Context<Self>) {
        self.forget_versions(cx);
        self.drop_search(cx);
        self.on_folder = None;
        self.state.shown = Shown::All;
        self.state.view = view;
        self.bring_list(cx);
        let current = self.current().map(Path::to_owned);
        if view == View::Folders
            && let Some(folder) = current.as_ref().and_then(|path| self.folder_of(path))
        {
            self.open_folders_to(&folder);
        }
        self.relist();
        self.list.scroll_to_item(0, ScrollStrategy::Top);
        if let Some(path) = current {
            self.scroll_to(&path, ScrollStrategy::Nearest);
        }
        self.remember();
        self.set_menus(cx);
        cx.notify();
    }

    /// Puts the list on screen, whatever hides it.
    pub(super) fn bring_list(&mut self, cx: &mut Context<Self>) {
        self.set_quiet(false, cx);
        if self.narrow {
            self.list_over = true;
            // Both would lie over the page.
            self.state.outline = false;
        } else {
            self.state.outline &= !self.list_gives_way();
            self.state.sidebar_hidden = false;
        }
    }

    // Getting about in it.

    /// Goes that many rows on. In the folders these keys rest on a folder too.
    pub(super) fn step(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        let from_list = self.list_focus.is_focused(window);
        let searching = self
            .search
            .as_ref()
            .is_some_and(|_| self.search_field.focus_handle(cx).is_focused(window));
        let folders = from_list && !self.tree.is_empty();
        let notes = self.listed.len();
        let count = if folders {
            self.tree.len()
        } else {
            notes + self.past_count()
        };
        let Some(last) = count.checked_sub(1) else {
            return;
        };
        let current = if folders {
            self.folder_row()
                .or_else(|| self.current().and_then(|path| self.row_of(path)))
        } else {
            let past = self.on_past().map(|at| notes + at);
            past.or_else(|| self.current().and_then(|path| self.place_in_list(path)))
        };
        if searching {
            let editor = self.note.as_ref().map(|note| (&note.path, &note.editor));
            let here = editor.map(|(path, editor)| kept(path, editor, cx));
            if let Some(search) = &mut self.search
                && search.from.is_none()
            {
                search.from = here;
            }
        }
        let next = match current {
            Some(ix) => ix.saturating_add_signed(by).min(last),
            None if by == isize::MAX => last,
            None => 0,
        };
        if folders {
            // There is nothing to be on where a folder that is away says so.
            let is_row = |row: &usize| !matches!(self.tree[*row], Branch::Away { .. });
            let next = if by < 0 {
                (0..=next).rev().find(is_row)
            } else {
                (next..=last).find(is_row)
            };
            let Some(next) = next else { return };
            self.reveal_row(next, ScrollStrategy::Nearest);
            match &self.tree[next] {
                Branch::Away { .. } => {}
                Branch::Folder { path, .. } => {
                    self.on_folder = Some(path.clone());
                    cx.notify();
                }
                Branch::Note { ix, .. } => {
                    let path = self.notes[*ix].path.clone();
                    self.on_folder = None;
                    self.go_to(&path, false, window, cx);
                }
            }
        } else if let Some(at) = next.checked_sub(notes) {
            self.go_to_past(at, cx);
        } else {
            self.open_listed(next, !from_list && !searching, window, cx);
        }
    }

    /// The row of the folder the keyboard is on.
    fn folder_row(&self) -> Option<usize> {
        let on = self.on_folder.as_ref()?;
        self.tree
            .iter()
            .position(|branch| matches!(branch, Branch::Folder { path, .. } if path == on))
    }

    /// Opens a note of the list. One that was searched for opens at the words.
    fn open_listed(
        &mut self,
        at: usize,
        to_page: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(ix) = self.listed.get(at) else {
            return;
        };
        let path = self.notes[*ix].path.clone();
        self.scroll_to(&path, ScrollStrategy::Nearest);
        self.on_folder = None;
        self.go_to(&path, to_page, window, cx);
        let Some(search) = &mut self.search else {
            return;
        };
        search.on_past = None;
        let found = search.hits.iter().flatten().find(|hit| hit.0 == path);
        if let Some((_, Some(place))) = found {
            let place = place.clone();
            self.words = self.search_field.read(cx).text().to_string();
            match &mut self.opening {
                Some(opening) => opening.found = Some(place),
                None => self.go_to_place(&place, cx),
            }
        }
    }

    /// Command and Return there: the note goes beside the page.
    pub(super) fn open_row_beside(
        &mut self,
        _: &OpenRowBeside,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.folder_row().is_none()
            && self.on_past().is_none()
            && let Some(path) = self.current().map(Path::to_owned)
        {
            self.open_at(&path, Spot::Beside, true, window, cx);
        }
    }

    /// Return in the list.
    pub(super) fn open_row(&mut self, _: &OpenRow, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(at) = self.on_past() {
            return self.open_past(at, window, cx);
        }
        match self.folder_row().map(|row| &self.tree[row]) {
            Some(Branch::Folder { path, open, .. }) => {
                let (path, open) = (path.clone(), *open);
                self.turn_folder(&path, !open, cx);
            }
            _ => self.go_to_page(&GoToPage, window, cx),
        }
    }

    pub(super) fn open_branch(&mut self, _: &OpenBranch, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(folder) = self.on_folder.clone() {
            self.turn_folder(&folder, true, cx);
        }
    }

    /// Closes the folder, or goes up to the one this is in.
    pub(super) fn close_branch(&mut self, _: &CloseBranch, _: &mut Window, cx: &mut Context<Self>) {
        if self.tree.is_empty() {
            return;
        }
        let above = |folder: &Path| {
            let is_top = self.state.folders.iter().any(|root| root == folder);
            let above = folder.parent().filter(|_| !is_top);
            above.map(Path::to_owned)
        };
        let to = match self.folder_row().map(|row| &self.tree[row]) {
            Some(Branch::Folder { path, open, .. }) if *open => {
                let path = path.clone();
                return self.turn_folder(&path, false, cx);
            }
            Some(Branch::Folder { path, .. }) => above(path),
            _ => self
                .current()
                .filter(|path| self.row_of(path).is_some())
                .and_then(|path| self.folder_of(path)),
        };
        if to.is_some() {
            self.on_folder = to;
            if let Some(row) = self.folder_row() {
                self.list.scroll_to_item(row, ScrollStrategy::Nearest);
            }
            cx.notify();
        }
    }

    // The menus. Only one is ever open.

    pub(super) fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_context_menu(window, cx);
        if self.tools.take().is_some() {
            self.focus_note(window, cx);
            cx.notify();
        }
    }

    pub(super) fn choose_item(
        &mut self,
        _: &ChooseItem,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.choose_context(window, cx);
        if let Some(at) = self.tools {
            self.choose_tool(at, window, cx);
        }
    }

    pub(super) fn step_menu(&mut self, by: isize, window: &Window, cx: &mut Context<Self>) {
        self.step_context_menu(by, cx);
        self.step_tools(by, window, cx);
    }

    // Searching.

    pub(super) fn search_notes(
        &mut self,
        _: &SearchNotes,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.has_folders() {
            return;
        }
        self.finish_renaming(window, cx);
        self.start_search(cx);
        let field = self.search_field.clone();
        field.update(cx, |field, cx| field.select_everything(window, cx));
        window.focus(&field.focus_handle(cx), cx);
        cx.notify();
    }

    /// The field at the top of the list, which is always there.
    pub(super) fn search_field(
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Entity<Editor>, [Subscription; 3]) {
        let field = cx.new(|cx| {
            let mut field = Editor::field("", window, cx);
            field.set_placeholder("Search notes");
            field.set_label("Search notes");
            field
        });
        let focus = field.focus_handle(cx);
        let follows = [
            cx.subscribe(&field, |this, field, event, cx| {
                if matches!(event, EditorEvent::Edited) {
                    if field.read(cx).text().byte_len() > 0 {
                        this.start_search(cx);
                    }
                    this.look(cx);
                }
            }),
            cx.on_focus(&focus, window, |this, _, cx| {
                this.start_search(cx);
                cx.notify();
            }),
            cx.on_blur(&focus, window, |this, window, cx| {
                // Going to another app and back leaves nothing.
                if let Some(search) = &mut this.search
                    && window.is_window_active()
                {
                    search.from = None;
                }
                // Left with nothing in it, and nothing to put back.
                let layout = this.layout();
                let over = this.search.as_ref().is_some_and(|it| it.before == layout);
                if over && this.search_field.read(cx).text().byte_len() == 0 {
                    this.search = None;
                }
                cx.notify();
            }),
        ];
        (field, follows)
    }

    pub(super) fn layout(&self) -> (bool, bool, bool, bool) {
        let hidden = self.state.sidebar_hidden;
        (hidden, self.list_over, self.quiet, self.state.outline)
    }

    fn start_search(&mut self, cx: &mut Context<Self>) {
        self.forget_versions(cx);
        if self.search.is_some() {
            return;
        }
        let before = self.layout();
        self.bring_list(cx);
        self.search = Some(Search {
            past: FoundPast::default(),
            shown: There::default(),
            on_past: None,
            scroll: ScrollHandle::new(),
            hits: None,
            total: 0,
            looking: None,
            open_when_found: false,
            from: None,
            note: self.current().map(Path::to_owned),
            before,
        });
        self.read_notes(cx);
        self.read_past(cx);
    }

    /// Ends the search, if there is one, and empties its field.
    pub(super) fn drop_search(&mut self, cx: &mut Context<Self>) -> Option<Search> {
        let search = self.search.take()?;
        self.search_field.update(cx, |field, cx| {
            if field.text().byte_len() > 0 {
                field.reload(&Rope::new(), cx);
            }
        });
        Some(search)
    }

    /// Looks for what is typed. What was found before stays until then.
    pub(super) fn look(&mut self, cx: &mut Context<Self>) {
        let ahead = self.ahead(cx);
        let library = self.library.clone();
        let Some(search) = &mut self.search else {
            return;
        };
        let query = Query::new(&self.search_field.read(cx).text().to_string());
        if query.is_empty() {
            search.hits = None;
            search.past = FoundPast::default();
            search.on_past = None;
            search.looking = None;
            search.open_when_found = false;
            self.relist();
            cx.notify();
            return;
        }
        let (past, asked) = (self.past.clone(), query.clone());
        let past = cx.background_spawn(async move { past.search(&asked, MOST) });
        let work = cx.background_spawn(async move {
            let found = library.with(&ahead).search(&query, MOST, &ahead);
            (found, ahead)
        });
        let window = self.window;
        search.looking = Some(cx.spawn(async move |this, cx| {
            let (Found { hits, total }, ahead) = work.await;
            let past = past.await;
            let show = |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                let read = this.library_read && this.past_read;
                let past = FoundPast::new(past, &ahead, |path| this.is_template(path));
                let Some(search) = &mut this.search else {
                    return;
                };
                search.looking = None;
                if !read {
                    // Looked again once the notes have been read.
                    return;
                }
                let place = |hit: notanib_core::library::Hit| {
                    let at = hit.snippet.map(|snippet| snippet.at);
                    (hit.path, at)
                };
                search.hits = Some(hits.into_iter().map(place).collect());
                search.total = total;
                // What only differs in how it was looked for keeps its place.
                let same = search.past.hits.iter().map(|hit| (&hit.id, hit.from));
                if !same.eq(past.hits.iter().map(|hit| (&hit.id, hit.from))) {
                    search.on_past = None;
                }
                search.past = past;
                search.scroll.set_offset(Point::default());
                let open = std::mem::take(&mut search.open_when_found);
                this.relist();
                this.list.scroll_to_item(0, ScrollStrategy::Top);
                if open {
                    this.open_found(&OpenFound, window, cx);
                }
                cx.notify();
            };
            window
                .update(cx, |_, window, cx| {
                    this.update(cx, |this, cx| show(this, window, cx))
                })
                .ok();
        }));
        cx.notify();
    }

    pub(super) fn is_waiting(&self, cx: &App) -> bool {
        self.search.as_ref().is_some_and(|search| {
            let typed = !self
                .search_field
                .read(cx)
                .text()
                .to_string()
                .trim()
                .is_empty();
            typed && (search.looking.is_some() || search.hits.is_none())
        })
    }

    /// Return in the search: the note the arrow keys are on, or the best one.
    pub(super) fn open_found(
        &mut self,
        _: &OpenFound,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_waiting(cx) {
            if let Some(search) = &mut self.search {
                search.open_when_found = true;
            }
            return;
        }
        if self
            .search
            .as_ref()
            .is_none_or(|search| search.hits.is_none())
        {
            // There is nothing to look for, so this only puts it away.
            if let Some(search) = &mut self.search {
                search.from = None;
            }
            return self.close_search(window, cx);
        }
        let past = self.on_past().or(self.listed.is_empty().then_some(0));
        if let Some(at) = past {
            return self.open_past(at, window, cx);
        }
        let current = self.current().and_then(|path| self.place_in_list(path));
        self.open_listed(current.unwrap_or(0), true, window, cx);
        // A list that was only brought for this goes again.
        let away = |it: &Search| {
            let (hidden, over, quiet, _) = it.before;
            quiet || if self.narrow { !over } else { hidden }
        };
        if self.search.as_ref().is_some_and(away)
            && let Some(search) = self.drop_search(cx)
        {
            self.as_it_was(&search, cx);
        }
    }

    /// The view that was there before comes back, and with it the note, if the
    /// arrow keys had only looked at others.
    pub(super) fn close_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.search_field.focus_handle(cx).is_focused(window) {
            self.focus_note(window, cx);
        }
        let Some(search) = self.drop_search(cx) else {
            return;
        };
        self.as_it_was(&search, cx);
        if let Some(from) = search.from {
            self.go_back_to(from, window, cx);
        }
    }

    fn go_back_to(&mut self, from: Place, window: &mut Window, cx: &mut Context<Self>) {
        let side = self.state.open.at();
        let is_here = |note: &&OpenNote| note.path == from.note;
        // It may be on its way already, to what was found in it.
        self.opening = None;
        if let Some(note) = self.note.as_ref().filter(is_here) {
            note.editor.update(cx, |editor, cx| {
                editor.restore_place(as_kept(&from));
                cx.notify();
            });
        } else {
            let path = from.note.clone();
            self.state.keep_place(from, side);
            self.open_at(&path, Spot::Here, true, window, cx);
        }
    }

    /// The window is as it was before the search.
    fn as_it_was(&mut self, search: &Search, cx: &mut Context<Self>) {
        let (hidden, over, quiet, outline) = search.before;
        self.state.sidebar_hidden = hidden;
        self.list_over = over;
        self.state.outline = outline;
        self.set_quiet(quiet, cx);
        self.relist();
        let coming = self.opening.as_ref().map(|opening| opening.path.clone());
        let open = coming.or_else(|| self.current().map(Path::to_owned));
        if let Some(open) = open.filter(|_| search.from.is_none())
            && Some(&open) != search.note.as_ref()
        {
            self.show_in_list(&open, cx);
        }
        if let Some(path) = self.current() {
            self.scroll_to(path, ScrollStrategy::Nearest);
        }
        cx.notify();
    }

    // Drawing.

    pub(super) fn sidebar(
        &mut self,
        width: Pixels,
        theme: Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.hold_bookmark(window, cx);
        self.light_folders(window, cx);
        self.follow_rows(window, cx);
        let typed = self.search_field.read(cx).text().byte_len() > 0;
        let clear = self
            .clears
            .follow(typed.then_some(()), motion::HOVER, window, cx);
        let (says, more) = self.list_says(cx);
        let found = match self.versions {
            Some(_) => None,
            None => self.found_list(theme, window, cx),
        };
        let says = self.rows.says.follow(says, motion::SEARCH, window, cx);
        let more = self.rows.more.follow(more, motion::SEARCH, window, cx);
        let place = self.tab_place(window, cx);
        let along = self.tabs_along(f32::from(width), place.side, theme, window, cx);
        let down = self.tabs_down(place.side, theme, window, cx);
        // One takes the place of the other from the side.
        let turned = self.turned_to_versions(window, cx);
        let line = self.under_tabs(place.left, theme, window, cx);
        let inside = match self.versions_in_list(theme, window, cx) {
            Some(versions) => versions.into(),
            None => vec![
                div()
                    .relative()
                    .flex_none()
                    .h(px(place.head))
                    .overflow_hidden()
                    .bg(blend(theme.head, theme.list, place.side))
                    .child(self.search_row(clear, place, theme, window, cx))
                    .children(along)
                    .into_any_element(),
                line.unwrap_or_else(|| div().into_any_element()),
                self.list_of_notes(found, says, more, place, theme, cx)
                    .into_any_element(),
            ],
        };
        let down = down.filter(|_| self.versions.is_none());
        let inside = div()
            .relative()
            .left(px(14. * (1. - turned)))
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .when(turned < 1., |el| el.opacity(turned))
            .children(inside)
            .children(down);
        div()
            .id("sidebar")
            .track_focus(&self.sidebar_focus)
            .occlude()
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .w(width)
            .h_full()
            .bg(theme.list)
            .border_r_1()
            .border_color(theme.line)
            .font(Typography::get(cx).text)
            .text_color(theme.ink)
            .overflow_hidden()
            .child(inside)
            .child(Self::settings_row(theme, cx))
            .into_any_element()
    }

    /// Under the notes, whatever the list shows.
    fn settings_row(theme: Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(FOOT))
            .pl(px(11.))
            .border_t_1()
            .border_color(theme.line)
            .text_size(px(16.))
            .line_height(px(24.))
            .child(
                press("settings-row", "Settings", theme)
                    .h(px(33.))
                    .pl(px(11.))
                    .pr(px(13.))
                    .gap(px(9.))
                    .text_color(theme.soft)
                    .tooltip(tip_for("Settings", OpenSettings, theme))
                    .child(icon(&icons::SETTINGS, theme.soft))
                    .child("Settings")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_settings(&OpenSettings, window, cx);
                    })),
            )
    }

    /// The search, and a sign for a new note.
    fn search_row(
        &self,
        clear: Seen<()>,
        place: tabs::Place,
        theme: Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        // Its signs lie on the head's ground, which is another than the list's.
        let theme = Theme {
            hover: blend(tabs::fold(theme), theme.hover, place.side),
            ..theme
        };
        let on = self.search_field.focus_handle(cx).is_focused(window);
        let open = self.new_menu_is_open();
        let sign = icon(&icons::SEARCH, theme.soft);
        let sign = turned("sign", on, motion::SEARCH, sign, move |el, part| {
            el.text_color(blend(theme.soft, theme.ink, part))
        });
        // As if drawn by hand, from the sign to the end.
        let line = div()
            .absolute()
            .bottom(px(-3.))
            .left_0()
            .h(px(1.))
            .bg(theme.accent);
        let line = turned("line", on, motion::SEARCH, line, |el, part| {
            el.w(relative(part)).when(part <= 0., |el| el.invisible())
        });
        let cleared = clear.as_ref().is_some_and(|(.., live)| *live);
        let clear = clear.map(|((), part, live)| {
            let clear = press("close-search", "Close the search", theme)
                .tooltip(tip("Close the search", "Esc".into(), theme))
                .child(icon(&icons::CROSS, theme.ink))
                .when(part < 1., |el| el.opacity(part))
                .on_click(cx.listener(|this, _, window, cx| this.close_search(window, cx)));
            unless(live, clear)
        });
        let field = div()
            .id("search")
            .key_context("SearchBar")
            .tooltip(tip_for("Search notes", SearchNotes, theme))
            .relative()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .h_full()
            .cursor_text()
            // Its sign and what is around the words are the field too.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    window.focus(&this.search_field.focus_handle(cx), cx);
                    window.prevent_default();
                }),
            )
            .child(div().flex_none().ml(px(1.)).child(sign))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .ml(px(8.))
                    .h(px(24.))
                    .text_size(px(16.))
                    .line_height(px(24.))
                    .child(self.search_field.clone()),
            )
            // Until it comes, the words have its place.
            .when(cleared, |el| el.child(div().flex_none().w(px(26.))))
            .child(div().absolute().right_0().w(px(26.)).children(clear))
            .child(line);
        div()
            .absolute()
            .top(px(18.))
            .left(px(LEFT + place.left))
            .right(px(RIGHT - 1.))
            .h(px(30.))
            .flex()
            .items_center()
            .child(field)
            .child(
                press("new-note", "New note", theme)
                    .aria_expanded(open)
                    .tooltip(tip("New note", String::new(), theme))
                    .child(glow(theme.hover, 6., RING).only(open))
                    .child(marks(&self.plus))
                    .child(icon(&icons::PLUS, theme.accent))
                    .on_click(cx.listener(|this, _, window, cx| this.show_new_menu(window, cx))),
            )
    }

    fn all_notes(&self, theme: Theme, cx: &mut Context<Self>) -> AnyElement {
        let tree = !self.tree.is_empty();
        let count = if tree {
            self.tree.len()
        } else {
            self.listed.len()
        };
        uniform_list(
            if tree { "folders" } else { "notes" },
            count,
            cx.processor(move |this, range: Range<usize>, window, cx| {
                let this_year = dates::this_year();
                let scrolled = this.scrolled();
                let height = height(!this.tree.is_empty());
                range
                    .filter_map(|row| {
                        let el = this.row(row, this_year, theme, window, cx)?;
                        Some(match this.rows.spot(row, scrolled) {
                            Some(spot) => moved(spot, row, height, el),
                            None => el,
                        })
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.list)
        .with_decoration(Passing {
            workspace: cx.weak_entity(),
            theme,
        })
        .size_full()
        .into_any_element()
    }

    fn list_of_notes(
        &self,
        found: Option<AnyElement>,
        says: Seen<&'static str>,
        more: Seen<String>,
        place: tabs::Place,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let tree = !self.tree.is_empty();
        let count = if tree {
            self.tree.len()
        } else {
            self.listed.len() + self.past_count()
        };
        let chosen = self
            .current()
            .is_some_and(|path| self.row_of(path).is_some())
            || self.folder_row().is_some()
            || self.on_past().is_some();
        let list = found.unwrap_or_else(|| self.all_notes(theme, cx));
        // From one view to another, the rows there were go before these come.
        let turn = self.rows.turn();
        let rows = div()
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left(px(turn.left))
                    .size_full()
                    .when(turn.strength < 1., |el| el.opacity(turn.strength))
                    .child(list),
            )
            .children(self.rows.leaving(theme));
        div()
            .id("list")
            .key_context("List")
            .track_focus(&self.list_focus)
            .role(if tree { Role::Tree } else { Role::ListBox })
            .aria_label("Notes")
            .aria_size_of_set(count)
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .ml(px(place.left))
            .on_drag_move(
                cx.listener(|this, event: &DragMoveEvent<columns::Dragged>, _, cx| {
                    this.drag_bookmark(event, cx);
                }),
            )
            .on_drop(cx.listener(|this, _: &columns::Dragged, _, cx| this.drop_bookmark(cx)))
            // The open note wears the ring, when there is one.
            .when(!chosen, |el| {
                focus_ring(el, theme)
                    .ml(px(place.left - RING))
                    .mr(px(-RING))
                    .mt(px(-RING))
            })
            .children(says.map(|(says, part, live)| {
                let el = div()
                    .id("list-says")
                    .role(Role::Status)
                    .aria_label(says)
                    .px(px(LEFT))
                    .pt(px(14.))
                    .text_size(px(15.))
                    .line_height(px(24.))
                    .text_color(theme.soft)
                    .opacity(part)
                    .child(says);
                // Over an empty list nothing has to make room for it.
                if live && count > 0 {
                    unfold("says", part, el).into_any_element()
                } else {
                    el.absolute().top_0().left_0().into_any_element()
                }
            }))
            .child(rows)
            .children(more.map(|(more, part, _)| {
                let el = div()
                    .px(px(LEFT))
                    .py(px(10.))
                    .text_size(px(13.))
                    .line_height(px(20.))
                    .text_color(theme.soft)
                    .opacity(part)
                    .child(more);
                unfold("more", part, el)
            }))
    }

    /// Why the list is empty, and what it leaves out.
    fn list_says(&self, cx: &App) -> (Option<&'static str>, Option<String>) {
        let Some(search) = &self.search else {
            let bare = self.state.view == View::Bookmarks && self.listed.is_empty();
            return (bare.then_some("No bookmarks yet."), None);
        };
        let Some(hits) = &search.hits else {
            let reading = self.is_waiting(cx) && !self.library_read;
            return (reading.then_some("Reading the notes\u{2026}"), None);
        };
        let none = hits.is_empty() && search.past.hits.is_empty();
        let none = none.then_some("Nothing found.");
        let mut more = Vec::new();
        if search.total > hits.len() {
            let total = self.settings.number_format.write(search.total);
            more.push(format!("The best {} of {total}.", hits.len()));
        }
        match self.library.unread() {
            0 => {}
            1 => more.push("Only the name of 1 note could be searched.".to_owned()),
            unread => more.push(format!(
                "Only the names of {} notes could be searched.",
                self.settings.number_format.write(unread)
            )),
        }
        (none, (!more.is_empty()).then(|| more.join(" ")))
    }

    /// What is on a row, as far as it can be seen.
    pub(super) fn face(&self, row: usize, this_year: i64) -> Option<Face> {
        let (ix, level) = match self.tree.get(row) {
            Some(Branch::Folder { path, level, open }) => {
                let away = *level == 0 && self.is_away(path);
                let more = if *level > 0 {
                    None
                } else if away {
                    Some(folders::away_word(path).into())
                } else {
                    // Only one that isn't alone with its name says where it is.
                    let alone = !folder::has_namesake(path, &self.state.folders);
                    let home = dirs::home_dir();
                    (!alone).then(|| folder::place(path, home.as_deref()).into())
                };
                return Some(Face {
                    sign: Some(Sign::Folder { open: *open }),
                    title: folder::name(path).into(),
                    day: more,
                    left: LEFT + STEP * *level as f32,
                    height: BRANCH,
                    open: false,
                    beside: 0.,
                    away,
                    lit: self.light_on(path),
                });
            }
            Some(Branch::Away { folder, second }) => {
                let title = if *second {
                    String::new()
                } else {
                    folders::how_back(folder)
                };
                return Some(Face {
                    sign: Some(Sign::Words),
                    title: title.into(),
                    day: None,
                    left: LEFT + 20.,
                    height: BRANCH,
                    open: false,
                    beside: 0.,
                    away: false,
                    lit: 0.,
                });
            }
            Some(Branch::Note { ix, level }) => (*ix, Some(*level)),
            None => (*self.listed.get(row)?, None),
        };
        let entry = self.notes.get(ix)?;
        let created =
            self.state.view == View::Timeline && self.state.timeline_date == Dated::Created;
        let date = if created {
            entry.created
        } else {
            entry.modified
        };
        Some(Face {
            sign: level.map(|_| Sign::Note),
            title: entry.title.clone().into(),
            day: level
                .is_none()
                .then(|| dates::day(date, this_year, self.settings.date_format).into()),
            left: level.map_or(LEFT, |level| LEFT + 2. + STEP * level as f32),
            height: height(level.is_some()),
            open: self.current() == Some(entry.path.as_path()),
            beside: self.columns.marks.part(|path| *path == entry.path),
            away: false,
            lit: 0.,
        })
    }

    pub(super) fn row(
        &self,
        row: usize,
        this_year: i64,
        theme: Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let keyboard = self.list_focus.is_focused(window);
        let face = self.face(row, this_year)?;
        if let Some(Branch::Away { folder, second }) = self.tree.get(row) {
            let el = div().id(self.rows.id(row)).cursor_default();
            let folder = second.then_some(folder);
            let buttons = folder.map(|folder| self.away_buttons(folder, theme, cx));
            let el = face.show(el, false, None, theme).children(buttons);
            return Some(el.into_any_element());
        }
        let el = div()
            .id(self.rows.id(row))
            .cursor_pointer()
            .child(glow(theme.hover, 0., 0.))
            // What the list is on shows in the page, which has the keyboard.
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default());
        let ring = |on| {
            let ring = div()
                .absolute()
                .inset_0()
                .border_2()
                .border_color(theme.accent);
            turned("ring", on, motion::HOVER, ring, |el, part| {
                el.opacity(part).when(part <= 0., |el| el.invisible())
            })
        };
        let (ix, level) = match self.tree.get(row) {
            Some(Branch::Folder { path, level, open }) => {
                let (path, open) = (path.clone(), *open);
                let on = keyboard && self.on_folder.as_ref() == Some(&path);
                let key = rows::key("folder", &path.as_os_str());
                let warm = self.warm_row == Some(key) && !cx.has_active_drag();
                let part = self.columns.warm.part(|row| *row == key);
                let (asked, pointed) = (path.clone(), path.clone());
                let more = (warm || part > 0.).then(|| {
                    let more = press("folder-menu", "More", theme)
                        .px(px(6.))
                        .h(px(28.))
                        .tooltip(tip("More", String::new(), theme))
                        .child(icon(&icons::MORE, theme.soft))
                        .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                            cx.stop_propagation();
                            if let Some(at) = pressed(event) {
                                this.show_folder_menu(&pointed, at, window, cx);
                            }
                        }));
                    (part, unless(warm, more).into_any_element())
                });
                let el = el
                    .role(Role::TreeItem)
                    .aria_label(face.title.clone())
                    .aria_level(level + 1)
                    .aria_expanded(open)
                    .when(on, |el| el.aria_active_descendant())
                    .when_some(face.day.clone(), |el, more| el.aria_description(more))
                    .child(ring(on))
                    .on_hover(cx.listener(move |this, on: &bool, _, cx| {
                        this.warm_to(key, *on, cx);
                    }))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                            window.prevent_default();
                            cx.stop_propagation();
                            this.show_folder_menu(&asked, event.position, window, cx);
                        }),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.on_folder = None;
                        this.turn_folder(&path, !open, cx);
                    }));
                return Some(
                    face.show(el, self.rows.stroked(), more, theme)
                        .into_any_element(),
                );
            }
            Some(Branch::Away { .. }) => return None,
            Some(Branch::Note { ix, level }) => (*ix, Some(*level)),
            None => (*self.listed.get(row)?, None),
        };
        let entry = self.notes.get(ix)?;
        let open = face.open;
        let on = open && keyboard && self.folder_row().is_none() && self.on_past().is_none();
        if let Some(renaming) = self.renaming.as_ref().filter(|r| r.path == entry.path) {
            let field = div().flex_1().h(px(24.)).child(renaming.editor.clone());
            let ground = div().absolute().inset_0().bg(theme.paper);
            let el = el.child(appearing("ground", motion::HOVER, ground));
            let el = face.frame(el, self.rows.stroked(), theme);
            return Some(el.child(field).into_any_element());
        }
        let says = match &face.day {
            Some(day) => match self.roots().holding(&entry.path) {
                folder if folder.is_empty() => day.to_string(),
                folder => format!("{day}, in {folder}"),
            },
            None => String::new(),
        };
        let path = entry.path.clone();
        let key = rows::key("row", &path.as_os_str());
        let (asked, beside) = (path.clone(), path.clone());
        let dragged = columns::Dragged {
            from: None,
            path: path.clone(),
            title: face.title.clone(),
        };
        let warm = self.warm_row == Some(key) && !cx.has_active_drag();
        let part = self.columns.warm.part(|row| *row == key);
        let open_beside = cx.listener(move |this, _: &ClickEvent, window, cx| {
            cx.stop_propagation();
            this.open_at(&beside, Spot::Beside, true, window, cx);
        });
        let book = || {
            let book = press("beside", "Open beside", theme)
                .px(px(5.))
                .h(px(28.))
                .tooltip(tip("Open beside", String::new(), theme))
                .child(icon(&icons::BOOK, theme.soft))
                .on_click(open_beside);
            unless(warm, book)
        };
        let book = (warm || part > 0.).then(|| (part, book().into_any_element()));
        let el = el
            .role(if level.is_some() {
                Role::TreeItem
            } else {
                Role::ListBoxOption
            })
            .aria_label(face.title.clone())
            .when_some(level, |el, level| el.aria_level(level + 1))
            .when(!says.is_empty(), |el| {
                el.aria_description(says)
                    .aria_position_in_set(row + 1)
                    .aria_size_of_set(self.listed.len())
            })
            .aria_selected(open)
            .when(on, |el| el.aria_active_descendant())
            .when(self.is_in_hand(&path), |el| el.opacity(0.35))
            .child(ring(on))
            .on_hover(cx.listener(move |this, on: &bool, _, cx| {
                this.warm_to(key, *on, cx);
            }))
            .on_drag(dragged, |dragged, at, _, cx| {
                columns::ghost(dragged, at, cx)
            })
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                    this.show_note_menu(&asked, event.position, window, cx);
                }),
            )
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                if event.modifiers().secondary(cx) {
                    this.open_at(&path, Spot::Tab, true, window, cx);
                } else if event.click_count() == 2 {
                    this.start_renaming(path.clone(), window, cx);
                } else if let Some(at) = this.place_in_list(&path) {
                    this.open_listed(at, true, window, cx);
                }
            }));
        let el = face.show(el, self.rows.stroked(), book, theme);
        Some(el.into_any_element())
    }
}

/// The rows of the lists.
impl Workspace {
    fn warm_to(&mut self, key: u64, on: bool, cx: &mut Context<Self>) {
        if on {
            self.warm_row = Some(key);
        } else if self.warm_row == Some(key) {
            self.warm_row = None;
        }
        cx.notify();
    }

    /// What can be done about a folder that is away.
    fn away_buttons(&self, folder: &Path, theme: Theme, cx: &mut Context<Self>) -> AnyElement {
        let act = |id: &'static str, name: &'static str, what| {
            let folder = folder.to_owned();
            self.say_button(id, name, None, theme)
                .h(px(28.))
                .on_click(cx.listener(move |this, _, window, cx| {
                    let folder = folder.clone();
                    this.do_for_folder(&ForFolder { folder, what }, window, cx);
                }))
        };
        div()
            .absolute()
            .left(px(LEFT + 20.))
            .top(px(4.))
            .flex()
            .gap(px(8.))
            .child(act("find-folder", "Find Folder\u{2026}", Asked::Find))
            .child(act("remove-folder", "Remove", Asked::Remove))
            .into_any_element()
    }
}

/// How high a row is, in the folders or among the notes by date.
pub(super) fn height(tree: bool) -> f32 {
    if tree { BRANCH } else { ROW }
}

impl Face {
    /// Everything of a row but its words.
    fn frame<E: Styled + ParentElement>(&self, el: E, stroked: bool, theme: Theme) -> E {
        let mut el = el
            .relative()
            .flex()
            .items_center()
            .w_full()
            .h(px(self.height))
            .pl(px(self.left))
            .pr(px(RIGHT))
            .text_size(px(if self.height == ROW { 16. } else { 15. }))
            .line_height(px(24.));
        if self.lit > 0. {
            let tint = theme.accent.opacity(0.18 * self.lit);
            el = el.child(div().absolute().inset_0().bg(tint));
        }
        if self.open && stroked {
            el = el.child(stroke(self.height, theme.accent));
        }
        // The one on the page beside it, more quietly.
        if self.beside > 0. {
            let color = theme.accent.opacity(0.32 * self.beside);
            el = el.child(stroke(self.height, color));
        }
        match self.sign {
            Some(Sign::Folder { open }) => {
                let arrow = icon(&icons::DOWN, theme.soft);
                let arrow = turned("arrow", open, motion::FOLDER, arrow, |el, part| {
                    let turn = gpui::radians(-std::f32::consts::FRAC_PI_2 * (1. - part));
                    el.with_transformation(gpui::Transformation::rotate(turn))
                });
                let turn = div()
                    .flex()
                    .flex_none()
                    .justify_center()
                    .w(px(12.))
                    .child(arrow);
                el.child(turn)
                    .child(div().ml(px(8.)).child(icon(&icons::FOLDER, theme.soft)))
            }
            Some(Sign::Words) => el,
            Some(Sign::Note) => el.child(icon(&icons::NOTE, theme.soft).mr(px(10.))),
            None => el.child(
                div()
                    .absolute()
                    .bottom_0()
                    .left(px(LEFT))
                    .right(px(RIGHT))
                    .h(px(1.))
                    .bg(theme.line),
            ),
        }
    }

    /// `book` opens it beside the page, and shows where the day is while the
    /// pointer is on the row. It is made only then, as every key draws the list.
    pub(super) fn show<E: Styled + ParentElement>(
        self,
        el: E,
        stroked: bool,
        book: Option<(f32, AnyElement)>,
        theme: Theme,
    ) -> E {
        let folder = matches!(self.sign, Some(Sign::Folder { .. }));
        if self.sign == Some(Sign::Words) {
            let words = div()
                .text_size(px(13.5))
                .line_height(px(18.))
                .text_color(theme.soft)
                .line_clamp(2)
                .child(self.title.clone());
            return self.frame(el, stroked, theme).child(words);
        }
        let away = self.away;
        let el = self.frame(el, stroked, theme).child(
            div()
                // A name of only spaces would leave nothing to click but the row.
                .flex_1()
                .min_w_0()
                .ml(px(if folder { 8. } else { 0. }))
                .truncate()
                .when(away, |el| el.text_color(theme.soft))
                .child(self.title),
        );
        let day = self.day.map(|day| {
            div()
                .italic()
                .text_size(px(14.))
                .text_color(theme.soft)
                .child(day)
        });
        let Some((part, book)) = book else {
            return el.children(day.map(|day| day.flex_none().ml(px(12.))));
        };
        // Without a day the name makes room for it.
        let end = div().relative().flex_none();
        let end = match day {
            Some(day) => end.ml(px(12.)).child(day.opacity(1. - part)),
            None => end.w(px(26. * part)).h(px(24.)),
        };
        let book = div()
            .absolute()
            .top(px(-8.))
            .bottom(px(-8.))
            .right(px(-5.))
            .flex()
            .items_center()
            .opacity(part)
            .child(book);
        el.child(end.child(book))
    }
}

/// Where the arrow keys go in a menu, round from its end to its start.
pub(super) fn stepped(at: Option<usize>, by: isize, count: usize) -> usize {
    let count = count.max(1) as isize;
    let at = at.map_or(if by > 0 { -1 } else { count }, |at| at as isize);
    (at + by).rem_euclid(count) as usize
}

/// Under a menu.
pub(super) fn menu_shadow() -> BoxShadow {
    BoxShadow {
        color: hsla(0.07, 0.3, 0.1, 0.09),
        offset: point(px(0.), px(4.)),
        blur_radius: px(11.),
        spread_radius: px(0.),
        inset: false,
    }
}

pub(super) fn pressed(event: &ClickEvent) -> Option<Point<Pixels>> {
    match event {
        ClickEvent::Mouse(event) => Some(event.down.position),
        _ => None,
    }
}
