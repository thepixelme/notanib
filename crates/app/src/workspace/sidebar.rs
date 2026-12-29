//! The list of notes: one row of controls, and under it the notes by date, in
//! their folders, or only those with a bookmark.

use super::rows::{Face, Passing, Sign, moved, stroke};
use super::title_bar::{press, tip};
use super::*;
use crate::config::View;
use crate::dates;
use crate::ease::{Seen, appearing, solid};
use crate::icons::{self, icon};
use crate::motion::between;
use gpui::{BoxShadow, MouseButton, Pixels, Point, deferred, hsla, point};
use notanib_core::library::Found;
use std::collections::HashSet;

/// How high the list starts under the title bar.
const TOP: f32 = 93.;
/// Where its names and lines start and end.
const LEFT: f32 = 22.67;
const RIGHT: f32 = 23.;
const ROW: f32 = 53.;
const BRANCH: f32 = 39.;
/// How much further in what is in a folder starts.
const STEP: f32 = 16.;
/// More notes than anyone reads through. Another word finds it sooner.
const MOST: usize = 100;

pub(super) const VIEWS: [View; 3] = [View::Timeline, View::Folders, View::Bookmarks];

/// The menu under the view's name.
pub(super) struct ViewMenu {
    /// The one the arrow keys are on.
    at: Option<usize>,
    /// What had the keyboard before.
    back: Option<FocusHandle>,
}

/// What the menu shows: the view it is on, and where the arrow keys are.
#[derive(Clone, Copy)]
pub(super) struct MenuNow {
    view: View,
    at: Option<usize>,
}

/// Looking for notes, in the row where the view's name was.
pub(super) struct Search {
    pub field: Entity<Editor>,
    /// The notes found, and where in them. None until something is typed.
    pub hits: Option<Vec<Hit>>,
    total: usize,
    looking: Option<Task<()>>,
    /// Return was pressed before the search was over.
    open_when_found: bool,
    /// The list was away, or the writer in Focus, and will be again.
    before: (bool, bool, bool),
    _edits: Subscription,
}

type Hit = (PathBuf, Option<Range<usize>>);

/// A row of the folders.
pub(super) enum Branch {
    Folder {
        path: String,
        level: usize,
        open: bool,
    },
    Note {
        ix: usize,
        level: usize,
    },
}

impl Workspace {
    // What the list shows.

    /// The folders with the note last changed first, and the notes in each by
    /// name. Only what is open is in it.
    pub(super) fn grow_tree(&mut self) {
        #[derive(Default)]
        struct Inside<'a> {
            folders: Vec<&'a str>,
            notes: Vec<usize>,
        }
        fn grow(
            folder: &str,
            level: usize,
            inside: &HashMap<&str, Inside>,
            open: &HashSet<String>,
            tree: &mut Vec<Branch>,
        ) {
            let Some(here) = inside.get(folder) else {
                return;
            };
            for path in &here.folders {
                let open_here = open.contains(*path);
                tree.push(Branch::Folder {
                    path: (*path).to_owned(),
                    level,
                    open: open_here,
                });
                if open_here {
                    grow(path, level + 1, inside, open, tree);
                }
            }
            tree.extend(here.notes.iter().map(|ix| Branch::Note { ix: *ix, level }));
        }
        let mut inside: HashMap<&str, Inside> = HashMap::new();
        let mut known: HashSet<&str> = HashSet::new();
        for (ix, entry) in self.notes.iter().enumerate() {
            let mut folder = entry.folder.as_str();
            inside.entry(folder).or_default().notes.push(ix);
            while !folder.is_empty() && known.insert(folder) {
                let above = folder.rsplit_once('/').map_or("", |(above, _)| above);
                inside.entry(above).or_default().folders.push(folder);
                folder = above;
            }
        }
        let root = self.folder.as_deref().unwrap_or(Path::new(""));
        let open: HashSet<String> = self
            .state
            .open_folders
            .iter()
            .filter_map(|open| Some(open.strip_prefix(root).ok()?.to_string_lossy().into_owned()))
            .collect();
        for (folder, here) in &mut inside {
            // What is closed isn't drawn, so its order can wait.
            if folder.is_empty() || open.contains(*folder) {
                here.notes
                    .sort_by_cached_key(|ix| self.notes[*ix].title.to_lowercase());
            }
        }
        let mut tree = Vec::new();
        grow("", 0, &inside, &open, &mut tree);
        self.listed = tree
            .iter()
            .filter_map(|branch| match branch {
                Branch::Note { ix, .. } => Some(*ix),
                Branch::Folder { .. } => None,
            })
            .collect();
        self.tree = tree;
    }

    /// Opens a folder and those it is in, so that a note in it can be seen.
    pub(super) fn open_folders_to(&mut self, folder: &str) {
        let Some(root) = &self.folder else { return };
        let mut folder = folder;
        while !folder.is_empty() {
            let path = root.join(folder);
            if !self.state.open_folders.contains(&path) {
                self.state.open_folders.push(path);
            }
            folder = folder.rsplit_once('/').map_or("", |(above, _)| above);
        }
    }

    fn turn_folder(&mut self, folder: &str, open: bool, cx: &mut Context<Self>) {
        let Some(root) = &self.folder else { return };
        let path = root.join(folder);
        self.state.open_folders.retain(|other| *other != path);
        if open {
            self.state.open_folders.push(path);
        }
        self.relist();
        self.remember();
        cx.notify();
    }

    /// The folder a note is in, inside the opened one.
    pub(super) fn folder_of(&self, path: &Path) -> Option<String> {
        let entry = self.notes.iter().find(|entry| entry.path == path)?;
        Some(entry.folder.clone())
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
            self.list.scroll_to_item(row, how);
        }
    }

    pub(super) fn show_view(&mut self, view: View, cx: &mut Context<Self>) {
        self.search = None;
        self.menu = None;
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
        cx.set_menus(keys::menus(&self.themes, &self.state));
        cx.notify();
    }

    /// Puts the list on screen, whatever hides it.
    pub(super) fn bring_list(&mut self, cx: &mut Context<Self>) {
        self.set_quiet(false, cx);
        if self.narrow {
            self.list_over = true;
        } else {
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
            .is_some_and(|search| search.field.focus_handle(cx).is_focused(window));
        let folders = from_list && !self.tree.is_empty();
        let count = if folders {
            self.tree.len()
        } else {
            self.listed.len()
        };
        let Some(last) = count.checked_sub(1) else {
            return;
        };
        let current = if folders {
            self.folder_row()
                .or_else(|| self.current().and_then(|path| self.row_of(path)))
        } else {
            self.current().and_then(|path| self.place_in_list(path))
        };
        let next = match current {
            Some(ix) => ix.saturating_add_signed(by).min(last),
            None if by == isize::MAX => last,
            None => 0,
        };
        if folders {
            self.list.scroll_to_item(next, ScrollStrategy::Nearest);
            match &self.tree[next] {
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
        let Some(search) = &self.search else { return };
        let found = search.hits.iter().flatten().find(|hit| hit.0 == path);
        if let Some((_, Some(place))) = found {
            let place = place.clone();
            self.words = search.field.read(cx).text().to_string();
            match &mut self.opening {
                Some(opening) => opening.found = Some(place),
                None => self.go_to_place(&place, cx),
            }
        }
    }

    /// Return in the list.
    pub(super) fn open_row(&mut self, _: &OpenRow, window: &mut Window, cx: &mut Context<Self>) {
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
        let above = |folder: &str| folder.rsplit_once('/').map(|(above, _)| above.to_owned());
        let to = match self.folder_row().map(|row| &self.tree[row]) {
            Some(Branch::Folder { path, open, .. }) if *open => {
                let path = path.clone();
                return self.turn_folder(&path, false, cx);
            }
            Some(Branch::Folder { path, .. }) => above(path),
            _ => self
                .current()
                .filter(|path| self.row_of(path).is_some())
                .and_then(|path| self.folder_of(path))
                .filter(|folder| !folder.is_empty()),
        };
        if to.is_some() {
            self.on_folder = to;
            if let Some(row) = self.folder_row() {
                self.list.scroll_to_item(row, ScrollStrategy::Nearest);
            }
            cx.notify();
        }
    }

    // The menu of views.

    pub(super) fn open_menu(&mut self, by_key: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_renaming(window, cx);
        let now = VIEWS.iter().position(|view| *view == self.state.view);
        self.menu = Some(ViewMenu {
            at: now.filter(|_| by_key),
            back: window.focused(cx),
        });
        window.focus(&self.menu_focus.clone(), cx);
        cx.notify();
    }

    pub(super) fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.tools.take().is_some() {
            self.focus_note(window, cx);
            cx.notify();
        }
        let Some(menu) = self.menu.take() else { return };
        match menu.back {
            Some(back) => window.focus(&back, cx),
            None => self.focus_note(window, cx),
        }
        cx.notify();
    }

    pub(super) fn step_menu(&mut self, by: isize, window: &Window, cx: &mut Context<Self>) {
        if let Some(menu) = &mut self.menu {
            menu.at = Some(stepped(menu.at, by, VIEWS.len()));
            cx.notify();
        } else {
            self.step_tools(by, window, cx);
        }
    }

    pub(super) fn choose_view(
        &mut self,
        _: &ChooseView,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(at) = self.tools {
            return self.choose_tool(at, window, cx);
        }
        let at = self.menu.as_ref().and_then(|menu| menu.at);
        self.close_menu(window, cx);
        if let Some(at) = at {
            self.show_view(VIEWS[at], cx);
        }
    }

    // Searching.

    pub(super) fn search_notes(
        &mut self,
        _: &SearchNotes,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.folder.is_none() {
            return;
        }
        if self.search.is_none() {
            self.finish_renaming(window, cx);
            self.menu = None;
            let before = (self.state.sidebar_hidden, self.list_over, self.quiet);
            self.bring_list(cx);
            let field = cx.new(|cx| {
                let mut field = Editor::field("", window, cx);
                field.set_placeholder("Search notes");
                field.set_label("Search notes");
                field
            });
            let edits = cx.subscribe(&field, |this, _, event, cx| {
                if matches!(event, EditorEvent::Edited) {
                    this.look(cx);
                }
            });
            self.search = Some(Search {
                field,
                hits: None,
                total: 0,
                looking: None,
                open_when_found: false,
                before,
                _edits: edits,
            });
            self.read_notes(cx);
        }
        if let Some(search) = &self.search {
            let field = search.field.clone();
            field.update(cx, |field, cx| field.select_everything(window, cx));
            window.focus(&field.focus_handle(cx), cx);
        }
        cx.notify();
    }

    /// Looks for what is typed. What was found before stays until then.
    pub(super) fn look(&mut self, cx: &mut Context<Self>) {
        let open = self
            .note
            .as_ref()
            .filter(|note| note.dirty(cx))
            .map(|note| (note.path.clone(), note.editor.read(cx).text().to_string()));
        let library = self.library.clone();
        let Some(search) = &mut self.search else {
            return;
        };
        let query = Query::new(&search.field.read(cx).text().to_string());
        if query.is_empty() {
            search.hits = None;
            search.looking = None;
            search.open_when_found = false;
            self.relist();
            cx.notify();
            return;
        }
        let work = cx.background_spawn(async move {
            match &open {
                Some((path, text)) => {
                    library
                        .with(path, text)
                        .search(&query, MOST, Some((path.as_path(), text)))
                }
                None => library.search(&query, MOST, None),
            }
        });
        let window = self.window;
        search.looking = Some(cx.spawn(async move |this, cx| {
            let Found { hits, total } = work.await;
            let show = |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                let read = this.library_read;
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

    fn is_waiting(&self, cx: &App) -> bool {
        self.search.as_ref().is_some_and(|search| {
            let typed = !search.field.read(cx).text().to_string().trim().is_empty();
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
            return self.focus_note(window, cx);
        }
        let current = self.current().and_then(|path| self.place_in_list(path));
        self.open_listed(current.unwrap_or(0), true, window, cx);
    }

    /// The view that was there before comes back.
    pub(super) fn close_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(search) = self.search.take() else {
            return;
        };
        let (hidden, over, quiet) = search.before;
        self.state.sidebar_hidden = hidden;
        self.list_over = over;
        self.set_quiet(quiet, cx);
        self.relist();
        if let Some(path) = self.current() {
            self.scroll_to(path, ScrollStrategy::Nearest);
        }
        if search.field.focus_handle(cx).is_focused(window) {
            self.focus_note(window, cx);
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
        self.follow_rows(window, cx);
        let menu = self.menu.as_ref().map(|menu| MenuNow {
            view: self.state.view,
            at: menu.at,
        });
        let menu = self.menus.follow(menu, motion::MENU, window, cx);
        let (says, more) = self.list_says(cx);
        let says = self.rows.says.follow(says, motion::SEARCH, window, cx);
        let more = self.rows.more.follow(more, motion::SEARCH, window, cx);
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
            .child(
                div().flex_none().h(px(TOP)).pt(px(36.)).child(
                    div()
                        .relative()
                        .h(px(38.))
                        .ml(px(LEFT))
                        .mr(px(RIGHT - 1.))
                        .children(
                            self.top_rows(f32::from(width), theme, cx)
                                .into_iter()
                                .flatten(),
                        ),
                ),
            )
            .child(self.list_of_notes(says, more, theme, cx))
            .children(menu.map(|seen| self.view_menu(seen, theme, cx)))
            .into_any_element()
    }

    /// The view's name, or the search, which opens out over it from its own
    /// sign and closes to there.
    fn top_rows(&self, width: f32, theme: Theme, cx: &mut Context<Self>) -> [Option<gpui::Div>; 2] {
        // From the sign, as it is in the row under it, to the end.
        const CLOSED: f32 = 60.;
        let part = self.now.search;
        let row = || div().absolute().top_0().flex().items_center().h_full();
        let under = (part < 1.).then(|| {
            let row = row().left_0().w_full();
            let row = row.when(part > 0., |el| el.opacity(1. - part));
            self.view_row(row, theme, cx)
        });
        // There from the first frame, to take what is typed.
        let over = (part > 0. || self.search.is_some()).then(|| {
            // The border of the list is in it.
            let whole = width - 1. - LEFT - (RIGHT - 1.);
            let row = row()
                .right_0()
                .w(px(between(CLOSED, whole, part)))
                .when(part < 1., |el| {
                    // It covers the name, and comes and goes with its line.
                    let strength = (part * 4.).min(1.);
                    el.bg(theme.list).overflow_hidden().opacity(strength)
                });
            self.search_row(row, theme, cx)
        });
        [under, over]
    }

    fn view_row(&self, row: gpui::Div, theme: Theme, cx: &mut Context<Self>) -> gpui::Div {
        let name: SharedString = match (&self.state.shown, self.state.view) {
            (shown @ (Shown::Folder(_) | Shown::Tag(_)), View::Timeline) => shown.name().into(),
            (_, view) => view.name().into(),
        };
        row.justify_between()
            .child(
                press("view", "View", theme)
                    .aria_label(format!("View: {name}"))
                    .aria_expanded(self.menu.is_some())
                    .ml(px(-8.))
                    .min_w_0()
                    .flex_shrink(1.)
                    .child(swap("name", name, motion::MENU, move |name| {
                        let name = div()
                            .min_w_0()
                            .truncate()
                            .text_size(px(18.))
                            .line_height(px(26.))
                            .child(name.clone());
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .child(name)
                            .child(icon(&icons::DOWN, theme.ink))
                            .into_any_element()
                    }))
                    .on_click(cx.listener(|this, event: &ClickEvent, window, cx| {
                        let shut = this.menu_shut.take();
                        // The press that shut the menu doesn't open it again.
                        if shut.is_none() || shut != pressed(event) {
                            let by_key = matches!(event, ClickEvent::Keyboard(_));
                            this.open_menu(by_key, window, cx);
                        }
                    })),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(5.))
                    .child(
                        press("search-notes", "Search notes", theme)
                            .tooltip(tip("Search notes", keys::shown("\u{21e7}F"), theme))
                            .child(icon(&icons::SEARCH, theme.ink))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.search_notes(&SearchNotes, window, cx);
                            })),
                    )
                    .child(
                        press("new-note", "New note", theme)
                            .tooltip(tip("New note", keys::shown("N"), theme))
                            .child(icon(&icons::PLUS, theme.accent))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.new_note(&NewNote, window, cx);
                            })),
                    ),
            )
    }

    fn search_row(&self, row: gpui::Div, theme: Theme, cx: &mut Context<Self>) -> gpui::Div {
        row.key_context("SearchBar")
            .border_b_1()
            .border_color(theme.accent)
            .child(div().ml(px(1.)).child(icon(&icons::SEARCH, theme.ink)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .ml(px(7.5))
                    .h(px(24.))
                    .text_size(px(16.))
                    .line_height(px(24.))
                    .children(self.search.as_ref().map(|search| search.field.clone())),
            )
            .child(
                press("close-search", "Close the search", theme)
                    .tooltip(tip("Close the search", "Esc".into(), theme))
                    .mr(px(1.5))
                    .child(icon(&icons::CROSS, theme.ink))
                    .on_click(cx.listener(|this, _, window, cx| this.close_search(window, cx))),
            )
    }

    /// Hangs over the list, from the view's name.
    fn view_menu(
        &self,
        (menu, part, live): (MenuNow, f32, bool),
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let items = VIEWS.into_iter().enumerate().map(|(ix, view)| {
            let now = menu.view == view;
            div()
                .id(("view", ix))
                .role(Role::MenuItemRadio)
                .aria_label(view.name())
                .aria_toggled(now.into())
                .aria_position_in_set(ix + 1)
                .aria_size_of_set(VIEWS.len())
                .when(menu.at == Some(ix), |el| el.aria_active_descendant())
                .flex()
                .items_center()
                .h(px(36.))
                .pl(px(13.))
                .rounded(px(6.))
                .cursor_pointer()
                .child(glow(theme.hover, 6., 0.).held(menu.at == Some(ix)))
                .child(
                    div()
                        .flex_none()
                        .w(px(24.3))
                        .when(now, |el| el.child(icon(&icons::CHECK, theme.ink))),
                )
                .child(view.name())
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.close_menu(window, cx);
                    this.show_view(view, cx);
                }))
        });
        let menu = div()
            .id("views")
            .when(live, |el| {
                el.key_context("ViewMenu").track_focus(&self.menu_focus)
            })
            .role(Role::Menu)
            .aria_label("Views")
            .occlude()
            .absolute()
            .left(px(LEFT))
            // It opens downwards, a little way.
            .top(px(126.67 - title_bar::HEIGHT - 6. * (1. - part)))
            .when(part < 1., |el| el.opacity(solid(part, live)))
            .w(px(178.))
            .px(px(5.))
            .py(px(5.))
            .bg(theme.paper)
            .border_1()
            .border_color(theme.edge.unwrap_or(theme.line))
            .rounded(px(8.))
            .shadow(vec![menu_shadow()])
            .text_size(px(15.))
            .line_height(px(24.))
            .when(live, |el| {
                el.on_mouse_down_out(cx.listener(
                    |this, event: &gpui::MouseDownEvent, window, cx| {
                        this.close_menu(window, cx);
                        this.menu_shut = Some(event.position);
                    },
                ))
            })
            .children(items);
        deferred(unless(live, menu))
    }

    fn list_of_notes(
        &self,
        says: Seen<&'static str>,
        more: Seen<String>,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let tree = !self.tree.is_empty();
        let count = if tree {
            self.tree.len()
        } else {
            self.listed.len()
        };
        let chosen = self
            .current()
            .is_some_and(|path| self.row_of(path).is_some())
            || self.folder_row().is_some();
        let list = uniform_list(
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
        .size_full();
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
            // The open note wears the ring, when there is one.
            .when(!chosen, |el| {
                focus_ring(el, theme).mx(px(-RING)).mt(px(-RING))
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
        let none = hits.is_empty().then_some("Nothing found.");
        let mut more = Vec::new();
        if search.total > hits.len() {
            more.push(format!("The best {} of {}.", hits.len(), search.total));
        }
        match self.library.unread() {
            0 => {}
            1 => more.push("Only the name of 1 note could be searched.".to_owned()),
            unread => more.push(format!(
                "Only the names of {unread} notes could be searched."
            )),
        }
        (none, (!more.is_empty()).then(|| more.join(" ")))
    }

    /// What is on a row, as far as it can be seen.
    pub(super) fn face(&self, row: usize, this_year: i64) -> Option<Face> {
        let (ix, level) = match self.tree.get(row) {
            Some(Branch::Folder { path, level, open }) => {
                let name = path.rsplit('/').next().unwrap_or(path).to_owned();
                return Some(Face {
                    sign: Some(Sign::Folder { open: *open }),
                    title: name.into(),
                    day: None,
                    left: LEFT + STEP * *level as f32,
                    height: BRANCH,
                    open: false,
                });
            }
            Some(Branch::Note { ix, level }) => (*ix, Some(*level)),
            None => (*self.listed.get(row)?, None),
        };
        let entry = self.notes.get(ix)?;
        Some(Face {
            sign: level.map(|_| Sign::Note),
            title: entry.title.clone().into(),
            day: level
                .is_none()
                .then(|| dates::day(entry.modified, this_year).into()),
            left: level.map_or(LEFT, |level| LEFT + 2. + STEP * level as f32),
            height: height(level.is_some()),
            open: self.current() == Some(entry.path.as_path()),
        })
    }

    fn row(
        &self,
        row: usize,
        this_year: i64,
        theme: Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let keyboard = self.list_focus.is_focused(window);
        let face = self.face(row, this_year)?;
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
                let el = el
                    .role(Role::TreeItem)
                    .aria_label(face.title.clone())
                    .aria_level(level + 1)
                    .aria_expanded(open)
                    .when(on, |el| el.aria_active_descendant())
                    .child(ring(on))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.on_folder = None;
                        this.turn_folder(&path, !open, cx);
                    }));
                return Some(face.show(el, self.rows.stroked(), theme).into_any_element());
            }
            Some(Branch::Note { ix, level }) => (*ix, Some(*level)),
            None => (*self.listed.get(row)?, None),
        };
        let entry = self.notes.get(ix)?;
        let open = face.open;
        let on = open && keyboard && self.folder_row().is_none();
        if let Some(renaming) = self.renaming.as_ref().filter(|r| r.path == entry.path) {
            let field = div().flex_1().h(px(24.)).child(renaming.editor.clone());
            let ground = div().absolute().inset_0().bg(theme.paper);
            let el = el.child(appearing("ground", motion::HOVER, ground));
            let el = face.frame(el, self.rows.stroked(), theme);
            return Some(el.child(field).into_any_element());
        }
        let says = match (&face.day, entry.folder.as_str()) {
            (Some(day), "") => day.to_string(),
            (Some(day), folder) => format!("{day}, in {folder}"),
            (None, _) => String::new(),
        };
        let path = entry.path.clone();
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
            .child(ring(on))
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                if event.click_count() == 2 {
                    this.start_renaming(path.clone(), window, cx);
                } else if let Some(at) = this.place_in_list(&path) {
                    this.open_listed(at, true, window, cx);
                }
            }));
        Some(face.show(el, self.rows.stroked(), theme).into_any_element())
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
        if self.open && stroked {
            el = el.child(stroke(self.height, theme.accent));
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

    pub(super) fn show<E: Styled + ParentElement>(self, el: E, stroked: bool, theme: Theme) -> E {
        let folder = matches!(self.sign, Some(Sign::Folder { .. }));
        let el = self.frame(el, stroked, theme).child(
            div()
                // A name of only spaces would leave nothing to click but the row.
                .flex_1()
                .min_w_0()
                .ml(px(if folder { 8. } else { 0. }))
                .truncate()
                .child(self.title),
        );
        let day = self.day.map(|day| {
            div()
                .flex_none()
                .ml(px(12.))
                .italic()
                .text_size(px(14.))
                .text_color(theme.soft)
                .child(day)
        });
        el.children(day)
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
