//! The window: a list of notes, the note being written, and the rules for
//! keeping what is on screen and what is on disk the same.

use crate::config::{
    Appearance, Pasting, Paths, Place, QuickNoteSave, Settings, Shown, State, StateFile,
    Typography, View,
};
use crate::ease::{self, There, solid, swap, turned, unfold, unless};
use crate::editor::{Editor, EditorEvent, Page, Scroll};
use crate::formats::Formats;
use crate::glow::glow;
use crate::keys;
use crate::motion;
use crate::open::{Open, Spot};
use crate::sheets::Sheet;
use crate::shortcuts;
use crate::theme::{Theme, blend};
use crate::themes::Themes;
use futures::StreamExt;
use futures::channel::{mpsc, oneshot};
use gpui::{
    Action, AnyElement, App, AsyncWindowContext, ClickEvent, Context, Entity, FocusHandle,
    Focusable, FontWeight, PathPromptOptions, Render, Role, ScrollHandle, ScrollStrategy,
    SharedString, Subscription, Task, UniformListScrollHandle, WeakEntity, WeakFocusHandle, Window,
    actions, div, prelude::*, px, uniform_list,
};
use notanib_core::fold::Query;
use notanib_core::history::{Totals, Why};
use notanib_core::keeper::{Keep, Keeper};
use notanib_core::library::{Ahead, Library};
use notanib_core::links::Names;
use notanib_core::note::{Disk, NoteFile};
use notanib_core::past::Past;
use notanib_core::store::{self, Contents, LoadError, NoteEntry, SaveError, Stamp};
use notanib_core::templates::Template;
use notanib_core::{Rope, Selection, recovery, watch};
use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};
use std::ops::{Range, RangeInclusive};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard, TryLockError};
use std::time::{Duration, Instant, SystemTime};

mod columns;
mod context_menu;
mod export;
mod folders;
mod folders_page;
mod format_bar;
mod found;
mod keeping;
mod keys_page;
mod links;
mod menu_bar;
mod moves;
mod options;
mod order;
mod organise;
mod outline;
mod pages;
mod pictures;
mod question;
mod rows;
mod settings;
mod sidebar;
pub mod slip;
mod statistics;
mod strip;
mod tabs;
mod templates;
mod title_bar;
mod under_tabs;
mod versions;

use folders::{Asked, ForFolder};
pub use pictures::is_picture;
use templates::is_listed;
use under_tabs::SortBy;

actions!(
    notanib,
    [
        OpenFolder,
        RemoveFolder,
        CollapseFolders,
        ExpandFolders,
        NewNote,
        Save,
        SaveAs,
        RenameNote,
        ShowVersions,
        ShowVersionSettings,
        ReadVersion,
        RestorePassage,
        DeletePassage,
        DeleteVersion,
        DeleteVersions,
        AnswerNo,
        NextAnswer,
        RevealNote,
        PreviousNote,
        NextNote,
        GoToList,
        GoToPage,
        FocusNext,
        FocusPrevious,
        ToggleSidebar,
        ToggleOutline,
        ResetSidebar,
        ZoomIn,
        ZoomOut,
        ZoomReset,
        OpenSettings,
        CloseSettings,
        NextOption,
        PreviousOption,
        NextOptions,
        PreviousOptions,
        ChooseOption,
        CloseOptions,
        InstallTheme,
        ShowThemes,
        ConfirmName,
        CancelName,
        NewTab,
        NextTab,
        PreviousTab,
        TwoPages,
        LeftPage,
        RightPage,
        /// The one that isn't written in.
        OtherPage,
        OpenRowBeside,
        Find,
        FindNext,
        FindPrevious,
        NextFound,
        /// The second row of the find bar, for replacing.
        Replace,
        ReplaceFound,
        ReplaceAllFound,
        PreviousFound,
        FindSelection,
        CloseFind,
        ShowFolderOrTag,
        OpenLink,
        OpenLinkBeside,
        RemoveLink,
        GoBack,
        CloseCard,
        MoveNote,
        QuickNote,
        KeepQuickNote,
        KeepByReturn,
        CloseSlip,
        NewFromTemplate,
        SaveAsTemplate,
        ExportPdf,
        EditTemplate,
        TrashNote,
        PutBack,
        ToggleSource,
        ToggleFormatBar,
        EditLink,
        ConfirmLink,
        CloseLink,
        FirstNote,
        LastNote,
        NextNotes,
        PreviousNotes,
        OpenRow,
        OpenBranch,
        CloseBranch,
        ToggleFocus,
        ToggleBookmark,
        InsertPicture,
        ShowTimeline,
        ShowFolders,
        ShowBookmarks,
        NextItem,
        PreviousItem,
        ChooseItem,
        CloseMenu,
        EnterItem,
        LeaveItem,
        MoveTabBack,
        MoveTabOn,
        MoveRowUp,
        MoveRowDown,
        SearchNotes,
        OpenFound,
        CloseSearch,
        ShowCommands,
        SwitchTheme,
        ShowShortcuts,
        NextShortcut,
        PreviousShortcut,
        NextShortcuts,
        PreviousShortcuts,
        ChangeShortcut,
        LeaveShortcuts,
        WidenList,
        NarrowList,
    ]
);

/// Something in the menu of a note in the list.
#[derive(Action, Clone, PartialEq)]
#[action(namespace = notanib, no_json)]
pub struct ForNote {
    pub note: PathBuf,
    pub what: What,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum What {
    Open,
    Beside,
    Tab,
    Bookmark,
    Rename,
    Versions,
    Template,
    Export,
    Trash,
}

/// To start a note from a template.
#[derive(Action, Clone, PartialEq)]
#[action(namespace = notanib, no_json)]
pub struct StartFrom {
    pub template: Template,
}

#[derive(Action, Clone, PartialEq)]
#[action(namespace = notanib, no_json)]
pub struct UseTheme {
    pub id: String,
}

/// A right-click where there is something to write in.
#[derive(Action, Clone, PartialEq)]
#[action(namespace = notanib, no_json)]
pub struct ShowContextMenu {
    pub editor: WeakEntity<Editor>,
    pub position: gpui::Point<gpui::Pixels>,
}

actions!(notanib, [TellPlace]);

/// Where on the window what has the keyboard was drawn, when it was last asked.
struct FocusPlace(gpui::Bounds<gpui::Pixels>);

impl gpui::Global for FocusPlace {}

/// How long after the last keystroke a note is saved.
const SAVE_AFTER: Duration = Duration::from_secs(1);
/// And the longest typing without a pause can put that off.
const SAVE_WITHIN: Duration = Duration::from_secs(5);
/// How soon to try again when the disk refuses, doubling up to the longest.
const RETRY_AFTER: Duration = Duration::from_secs(2);
const RETRY_WITHIN: Duration = Duration::from_secs(30);
/// How long quitting may wait for the last versions.
const LAST_VERSIONS: Duration = Duration::from_millis(300);
/// File events come in bursts.
const SETTLE: Duration = Duration::from_millis(250);
/// How long a window may wait to open with its note already in it.
const FIRST_NOTE_WITHIN: Duration = Duration::from_millis(100);
/// Ours, until its edge is dragged.
const SIDEBAR_WIDTH: f32 = 324.;
/// As far as it can be dragged.
const SIDEBAR_WIDTHS: RangeInclusive<f32> = 240. ..=520.;
/// What the page keeps beside the list: 320 px of text and margins.
const ROOM_FOR_PAGE: f32 = 320. + 2. * 48.;
/// What shows of the page when the list lies over it.
const PAST_LIST: f32 = 56.;
/// A bar above the page, with something to know or to type.
const BAR: f32 = 38.;
/// The line around what has the keyboard, border_2.
const RING: f32 = 2.;
/// The stroke beside the open note.
const STROKE: f32 = 3.;

/// Why the note on screen isn't being saved.
#[derive(Debug, PartialEq)]
enum Trouble {
    /// Another program changed the file while this one had unsaved edits.
    Changed,
    /// The file was moved or deleted.
    Missing,
    /// Unsaved text from an earlier run, now on screen but not in the file.
    Recovered,
    /// The same, and the file is gone or can't be read.
    Orphaned,
    /// The file can't be read right now, and nothing written here is unsaved.
    Unreadable(String),
    Failed(String),
}

impl Trouble {
    /// Saving waits for the writer to choose. The others just try again.
    fn needs_a_choice(&self) -> bool {
        !matches!(self, Self::Failed(_) | Self::Unreadable(_))
    }
}

/// How writing the text somewhere safe went.
#[derive(Default)]
struct Outcome {
    /// Why it isn't in the file.
    trouble: Option<Trouble>,
    /// Why it isn't in the recovery folder either: it is only in memory.
    unkept: Option<String>,
    /// The file as it is now.
    written: Option<Stamp>,
}

/// A note read from disk, with any unsaved text kept from earlier.
struct Loaded {
    file: Result<NoteFile, LoadError>,
    recovered: Option<Rope>,
}

#[derive(Clone, Copy, PartialEq)]
enum About {
    Folder,
    /// One was added, removed or found, or a note had to go in another.
    Folders,
    Settings,
    Theme,
    Shortcuts,
    Trash,
    /// A template that was just made, which can be opened.
    Template,
    /// Something came back from Version History, or was deleted there.
    Restored,
    /// The links in other notes followed a note.
    Links,
    /// A PDF was saved, which can be shown in its folder.
    Exported,
    Other,
}

struct OpenNote {
    path: PathBuf,
    file: Arc<Mutex<NoteFile>>,
    /// How it is seen on its page. With the note on both pages, the one that is
    /// written on.
    editor: Entity<Editor>,
    /// How it is seen on the other page, if it is there too. It is still one
    /// note with one file, saved once.
    twin: Option<Twin>,
    /// The buffer version the file holds.
    saved: u64,
    /// The newest version that is in the file or in the recovery folder.
    safe: u64,
    /// The newest version whose save has ended, well or not.
    settled: u64,
    dirty_since: Option<Instant>,
    trouble: Option<Trouble>,
    /// What else went wrong while in trouble, as a sentence.
    aside: Option<String>,
    autosave: Option<Task<()>>,
    retry: Option<Task<()>>,
    tries: u32,
    _follows: [Subscription; 2],
}

/// A note as one page shows it.
struct Twin {
    editor: Entity<Editor>,
    _follows: [Subscription; 2],
}

impl OpenNote {
    /// The one on the other page is the one that is written in from now on.
    fn swap_views(&mut self) {
        if let Some(twin) = &mut self.twin {
            std::mem::swap(&mut self.editor, &mut twin.editor);
            std::mem::swap(&mut self._follows, &mut twin._follows);
        }
    }

    fn editors(&self) -> impl Iterator<Item = &Entity<Editor>> {
        let twin = self.twin.as_ref().map(|twin| &twin.editor);
        std::iter::once(&self.editor).chain(twin)
    }

    fn dirty(&self, cx: &App) -> bool {
        self.editor.read(cx).version() != self.saved
    }

    /// Whether it can go off screen without losing a word.
    fn can_go(&self, cx: &App) -> bool {
        let version = self.editor.read(cx).version();
        version == self.saved || version == self.safe
    }
}

/// Held while the disk is being used, so never wait for it on the main thread.
/// Quitting is the exception: it has to know the words are safe.
///
/// A panic in another thread leaves the file record as it was before the write,
/// which is still a safe thing to compare against.
fn lock(file: &Mutex<NoteFile>) -> MutexGuard<'_, NoteFile> {
    file.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

struct Renaming {
    path: PathBuf,
    editor: Entity<Editor>,
    _blur: Subscription,
}

/// Where a note's file goes.
enum Change {
    Title(String),
    /// A folder inside the opened one.
    Folder {
        root: PathBuf,
        folder: String,
    },
}

pub struct Workspace {
    paths: Paths,
    keeper: Keeper,
    settings: Settings,
    themes: Themes,
    state: State,
    folders: folders::Folders,
    /// The way to add one, in the settings.
    add_focus: FocusHandle,
    under_tabs: under_tabs::UnderTabs,
    notes: Vec<NoteEntry>,
    /// Which of them the list shows, in its order.
    listed: Vec<usize>,
    /// The notes on screen and the dates they had when they were opened. They
    /// keep their places in the list until they are left.
    held: Vec<(PathBuf, SystemTime)>,
    /// The rows of the list, when it shows the folders. Empty otherwise.
    tree: Vec<sidebar::Branch>,
    /// The folder the keyboard is on in the list.
    on_folder: Option<PathBuf>,
    /// The menu of what the formatting bar has no room for, and where the
    /// arrow keys are in it.
    tools: Option<Option<usize>>,
    context: context_menu::ContextMenus,
    window_menus: menu_bar::WindowMenus,
    links: links::Links,
    /// Version History, while it is open, and what stays of it.
    versions: Option<versions::Versions>,
    shelf: versions::Shelf,
    questions: question::Questions,
    tools_scroll: ScrollHandle,
    tool_widths: OnceCell<Rc<format_bar::Widths>>,
    menu_focus: FocusHandle,
    /// Where the mouse was pressed to shut the menu.
    menu_shut: Option<gpui::Point<gpui::Pixels>>,
    search: Option<sidebar::Search>,
    search_field: Entity<Editor>,
    /// What notes can start from, as it is seen, in the order it is shown.
    sheets: Vec<Sheet>,
    /// There is a folder for them, so none of ours are shown.
    has_templates: bool,
    reading_sheets: Option<Task<()>>,
    /// The template that was just made.
    made: Option<PathBuf>,
    /// The PDF that was just saved, which can be shown in its folder.
    exported: Option<PathBuf>,
    /// The strips over templates on the pages.
    strips: [strip::Strip; 2],
    /// The name of the template that comes on screen is to be typed next.
    name_next: bool,
    /// The template that was opened to be changed, and the note before it.
    before_template: Option<(PathBuf, Option<PathBuf>)>,
    /// Where the plus is.
    plus: ease::Mark,
    /// The view the pointer is on.
    warm_view: Option<View>,
    /// And the one of the settings' choices.
    warm_choice: Option<(&'static str, usize)>,
    tabs: tabs::Tabs,
    /// The templates in the settings, as they are moved.
    order: order::Rows,
    /// Focus: nothing on screen but the page.
    quiet: bool,
    moves: moves::Moves,
    /// Where they are in the frame being drawn.
    now: moves::Now,
    /// The list's, once its movement is over.
    width: f32,
    /// While its edge is dragged, how far from it the pointer took hold.
    edge_held: Option<f32>,
    /// It goes back to our width, and shows it.
    width_glides: bool,
    rows: rows::Rows,
    window: gpui::AnyWindowHandle,
    library: Library,
    library_read: bool,
    /// What notes used to say.
    past: Past,
    past_read: bool,
    reading_past: Option<Task<()>>,
    /// How many versions there are, for Settings.
    totals: Option<Totals>,
    finder: Option<organise::OpenFinder>,
    find_bar: Option<organise::FindBar>,
    link_bar: Option<format_bar::LinkBar>,
    /// What was last looked for, in any note.
    words: String,
    /// And what took its place.
    instead: String,
    trashed: Option<organise::Trashed>,
    offer: Option<Task<()>>,
    /// The note that is written in, and the one on the page beside it.
    note: Option<OpenNote>,
    other: Option<OpenNote>,
    /// Something is being done with the other, in the place of the first.
    behind: bool,
    remember_soon: bool,
    state_file: StateFile,
    opening: Option<pages::Opening>,
    /// The page that just closed.
    /// Whether the system opens notanib by itself, as it last said.
    at_login: crate::at_login::AtLogin,
    asking_login: Option<Task<()>>,
    gone: Option<columns::Gone>,
    columns: columns::Columns,
    /// A note was chosen on the page that is there for it, and is on its way.
    picked: bool,
    /// The row and the tab that the pointer is on.
    warm_row: Option<u64>,
    warm_tab: Option<u64>,
    renaming: Option<Renaming>,
    /// The window has no room for the list beside a note, so it hides by itself.
    narrow: bool,
    /// The writer asked for the list anyway.
    list_over: bool,
    outline: outline::Outline,
    /// The way to the settings in the top row, while the list isn't there.
    gears: There<()>,
    /// Something to say that isn't about saving the open note.
    message: Option<(About, SharedString)>,
    /// The settings screen, while it is open.
    screen: Option<settings::Screen>,
    /// The same on its way out, when it is only drawn.
    screen_left: Option<settings::Screen>,
    /// What had the keyboard when it opened.
    before_settings: Option<WeakFocusHandle>,
    /// Chosen in the palette, and done with the next frame.
    to_do: Option<Box<dyn Action>>,
    /// What comes above the page and goes again.
    notices: There<Notice>,
    find_bars: There<organise::FindLine>,
    replace_rows: There<()>,
    /// Around everything in the find bar.
    bar_focus: FocusHandle,
    link_bars: There<format_bar::LinkLine>,
    /// The cross that empties the search.
    clears: There<()>,
    tool_menus: There<format_bar::ToolsNow>,
    statistics: statistics::Found,
    finders: There<Entity<crate::finder::Finder>>,
    /// Notes whose unsaved text is in the recovery folder and not on screen.
    kept: Vec<PathBuf>,
    list: UniformListScrollHandle,
    focus: FocusHandle,
    /// The list and its button, the notes in it, and the message.
    sidebar_focus: FocusHandle,
    list_focus: FocusHandle,
    notice_focus: FocusHandle,
    /// The message whose buttons have the keyboard.
    in_notice: Option<SharedString>,
    scanning: Option<Task<()>>,
    reading: Option<Task<()>>,
    #[cfg(test)]
    scans: usize,
    _subscriptions: Vec<Subscription>,
}

impl Focusable for Workspace {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Workspace {
    /// `open` is a note or folder named on the command line.
    pub fn new(
        paths: Paths,
        settings: Result<Settings, String>,
        themes: Themes,
        state: State,
        open: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (search_field, search_follows) = Self::search_field(window, cx);
        let mut subscriptions = vec![
            cx.observe_window_appearance(window, |this, window, cx| this.look_again(window, cx)),
            cx.observe_window_activation(window, |this, window, cx| {
                this.folders.active = window.is_window_active();
                this.came_forward(this.folders.active, cx);
                if this.folders.active {
                    this.look_again(window, cx);
                    this.reload_settings(window, cx);
                    this.reload_themes(window, cx);
                    this.reload_shortcuts(cx);
                    if this.screen.is_some() {
                        this.look_at_login(cx);
                    }
                    this.look_at_disk(cx);
                } else {
                    this.check_folders(cx);
                    this.close_context_menu(window, cx);
                    this.stop_asking(window, cx);
                    this.on_each(|this| this.save(cx));
                    this.keep_places(cx);
                    this.remember();
                }
            }),
            cx.on_app_quit(|this, cx| {
                this.flush(cx);
                this.state_file.write_now(&this.state, &this.paths);
                // What isn't a version by then becomes one with the next change.
                this.keeper.finish(LAST_VERSIONS);
                async {}
            }),
        ];
        subscriptions.extend(search_follows);
        let message = settings
            .as_ref()
            .err()
            .map(|error| (About::Settings, settings_error(error)))
            .or_else(|| Some((About::Theme, themes.problem()?.into())))
            .or_else(|| {
                let remark = shortcuts::Shortcuts::get(cx).remark()?.to_owned();
                Some((About::Shortcuts, remark.into()))
            });
        let mut this = Self {
            keeper: Keeper::start(
                &paths.history,
                // While they can't be read, nothing is deleted.
                settings.as_ref().map_or(Keep::Forever, Settings::keeping),
            ),
            paths,
            settings: settings.unwrap_or_default(),
            themes,
            folders: folders::Folders::default(),
            under_tabs: under_tabs::UnderTabs::default(),
            add_focus: cx.focus_handle().tab_stop(true),
            notes: Vec::new(),
            listed: Vec::new(),
            held: Vec::new(),
            tree: Vec::new(),
            on_folder: None,
            menu_focus: cx.focus_handle(),
            menu_shut: None,
            tools: None,
            context: context_menu::ContextMenus::default(),
            window_menus: menu_bar::WindowMenus::default(),
            links: links::Links::default(),
            versions: None,
            shelf: versions::Shelf::new(cx),
            questions: question::Questions::new(cx),
            tools_scroll: ScrollHandle::new(),
            tool_widths: OnceCell::new(),
            width: SIDEBAR_WIDTH,
            edge_held: None,
            width_glides: false,
            search: None,
            search_field,
            warm_view: None,
            warm_choice: None,
            tabs: tabs::Tabs::default(),
            order: order::Rows::default(),
            quiet: false,
            moves: moves::Moves::default(),
            now: moves::Now::default(),
            rows: rows::Rows::default(),
            window: window.window_handle(),
            library: Library::default(),
            library_read: false,
            past: Past::default(),
            past_read: false,
            reading_past: None,
            totals: None,
            finder: None,
            screen_left: None,
            before_settings: None,
            to_do: None,
            notices: There::default(),
            find_bars: There::default(),
            replace_rows: There::default(),
            bar_focus: cx.focus_handle(),
            link_bars: There::default(),
            clears: There::default(),
            tool_menus: There::default(),
            statistics: statistics::Found::default(),
            finders: There::default(),
            find_bar: None,
            link_bar: None,
            words: String::new(),
            instead: String::new(),
            trashed: None,
            offer: None,
            sheets: Vec::new(),
            has_templates: false,
            reading_sheets: None,
            made: None,
            exported: None,
            strips: Default::default(),
            name_next: false,
            before_template: None,
            plus: ease::Mark::default(),
            note: None,
            other: None,
            behind: false,
            remember_soon: false,
            state_file: StateFile::new(cx.background_executor()),
            opening: None,
            at_login: Default::default(),
            asking_login: None,
            gone: None,
            columns: columns::Columns::default(),
            picked: false,
            warm_row: None,
            warm_tab: None,
            renaming: None,
            narrow: false,
            list_over: false,
            outline: outline::Outline::new(cx),
            gears: There::default(),
            message,
            screen: None,
            kept: Vec::new(),
            list: UniformListScrollHandle::new(),
            focus: cx.focus_handle(),
            sidebar_focus: cx.focus_handle(),
            list_focus: cx.focus_handle().tab_stop(true),
            notice_focus: cx.focus_handle(),
            in_notice: None,
            scanning: None,
            reading: None,
            #[cfg(test)]
            scans: 0,
            state,
            _subscriptions: subscriptions,
        };
        window.focus(&this.focus, cx);
        this.state.settle_folders();
        if this.has_folders() {
            this.under_tabs = under_tabs::UnderTabs::from_the_start();
        }
        let mut added = None;
        let remembered = std::mem::take(&mut this.state.open);
        let open = match open {
            Some(path) if !path.is_dir() => Open::only(path),
            folder => {
                added = folder;
                if remembered.is_empty() {
                    // A file from before there were tabs has one note.
                    let note = this.state.note.clone();
                    note.map(Open::only).unwrap_or_default()
                } else {
                    remembered
                }
            }
        };
        let there = notanib_core::folders::there(&this.state.folders);
        let away = this.state.folders.iter();
        let away = away.filter(|folder| !there.contains(folder));
        this.folders.away = away.cloned().collect();
        // Show the notes first. The list can follow a moment later.
        let recovery = &this.paths.recovery;
        this.state.open = open;
        // One from before each tab had its own.
        this.state.open.or_markdown(this.state.source);
        let tabs = this.state.open.all();
        // Without an answer it stays, and opening it says what is wrong.
        let there = notanib_core::folders::ask(&tabs, |note| note.is_file());
        let gone = tabs.iter().zip(there).filter(|(_, it)| *it == Some(false));
        let gone: Vec<&PathBuf> = gone.map(|(note, _)| note).collect();
        this.state.open.keep(|note| {
            !gone.iter().any(|it| *it == note) || recovery::read(recovery, note).is_some()
        });
        if !this.state.open.is_empty() {
            this.open_first(window, cx);
        }
        match added {
            Some(folder) => this.add_folders(vec![folder], window, cx),
            None => this.folders_changed(cx),
        }
        this.find_kept(cx);
        this
    }

    /// What a Quick Note has to know. The first folder is the one it goes in.
    pub fn for_slip(&self) -> (Vec<PathBuf>, slip::Wanted) {
        let wanted = slip::Wanted::new(&self.paths, &self.state, &self.settings);
        let first = self.usable_folder();
        let mut folders = self.folders_here();
        folders.retain(|folder| Some(folder) != first.as_ref());
        (first.into_iter().chain(folders).collect(), wanted)
    }

    /// Says something went wrong. While the note is in trouble its own notice is
    /// showing, so it is said there.
    fn say(&mut self, text: String) {
        match &mut self.note {
            Some(note) if note.trouble.is_some() => {
                note.aside = Some(format!("{}.", text.trim_end_matches('.')));
            }
            _ => self.message = Some((About::Other, text.into())),
        }
    }

    /// Takes a message away once it is no longer true.
    fn over(&mut self, about: About) -> bool {
        self.message.take_if(|(it, _)| *it == about).is_some()
    }

    // The folders.

    fn scan(&mut self, cx: &mut Context<Self>) {
        let folders = self.state.folders.clone();
        log::debug!("listing the folders");
        #[cfg(test)]
        {
            self.scans += 1;
        }
        let keeper = self.keeper.clone();
        let known = self.links.names().cloned();
        let scan = cx.background_spawn(async move {
            let mut found = Vec::new();
            let mut away = Vec::new();
            let mut trouble = None;
            let mut has_templates = false;
            for folder in &folders {
                match store::scan(folder) {
                    Ok(notes) => {
                        has_templates |= notanib_core::templates::has_folder(folder);
                        found.push((folder, notes));
                    }
                    Err(error) => {
                        away.push(folder.clone());
                        // The list says when one isn't there.
                        if error.kind() != std::io::ErrorKind::NotFound {
                            trouble = Some((folder.clone(), store::why(&error)));
                        }
                    }
                }
            }
            for (folder, notes) in &found {
                keeper.listed(folder, notes, &away);
            }
            let mut notes: Vec<NoteEntry> = found.into_iter().flat_map(|(_, it)| it).collect();
            if folders.len() > 1 {
                store::sort(&mut notes);
            }
            let mut names = known;
            let now = Names::new(&folders, notes.iter().map(|it| it.path.as_path()));
            if names.as_deref() != Some(&now) {
                names = Some(Arc::new(now));
            }
            (folders, notes, away, trouble, has_templates, names)
        });
        self.scanning = Some(cx.spawn(async move |this, cx| {
            let (folders, notes, away, trouble, has_templates, names) = scan.await;
            this.update(cx, |this, cx| {
                if folders != this.state.folders {
                    // One came or went, and it is looking again.
                    return;
                }
                if let Some(names) = names {
                    this.set_names(names, cx);
                }
                let over = this.over(About::Folder);
                let told = trouble.is_some();
                if let Some((folder, why)) = trouble {
                    let name = this.name_of(&folder);
                    let text = format!("Can't read the folder {name}: {why}.");
                    this.message = Some((About::Folder, text.into()));
                }
                let moved = away != this.folders.away;
                if moved {
                    let before = std::mem::replace(&mut this.folders.away, away);
                    this.say_who_is_back(&before, cx);
                    this.watch_folders(cx);
                }
                this.check_folders(cx);
                let same = has_templates == this.has_templates && !moved && over == told;
                let same = same && this.reading_sheets.is_some();
                if notes == this.notes && same {
                    return;
                }
                let first = this.notes.is_empty();
                this.notes = notes;
                this.has_templates = has_templates;
                this.read_sheets(cx);
                this.sort();
                this.relist();
                let open = this.current().and_then(|path| this.row_of(path));
                if let Some(open) = open.filter(|_| first) {
                    this.list.scroll_to_item(open, ScrollStrategy::Center);
                }
                this.read_notes(cx);
                cx.notify();
            })
            .ok();
        }));
    }

    // Unsaved writing from earlier.

    /// Looks for recovery copies, so none is left for the writer to discover.
    fn find_kept(&mut self, cx: &mut Context<Self>) {
        let recovery = self.paths.recovery.clone();
        let find = cx.background_spawn(async move { recovery::list(&recovery) });
        cx.spawn(async move |this, cx| {
            let found = find.await;
            this.update(cx, |this, cx| {
                match found {
                    Ok(notes) => {
                        this.kept = notes;
                        this.kept.retain(|path| {
                            let shown = [&this.note, &this.other].into_iter().flatten();
                            !shown.into_iter().any(|note| note.path == *path)
                        });
                    }
                    Err(error) => {
                        this.say(format!(
                            "Can't look for unsaved writing from last time: {}",
                            store::why(&error)
                        ));
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn show_kept(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(path) = self.kept.first().cloned() {
            self.open_note(&path, window, cx);
        }
    }

    /// Puts text whose file is gone back into a file, asking where if its folder
    /// is gone too. It never replaces one: a file that can't be read is still
    /// somebody's.
    fn restore(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(note) = &self.note else { return };
        let path = note.path.clone();
        let look = cx.background_spawn(async move {
            let folder = path.parent().is_some_and(Path::is_dir);
            (folder, path.symlink_metadata().is_ok())
        });
        let file = note.file.clone();
        cx.spawn_in(window, async move |this, cx| {
            let (folder, taken) = look.await;
            this.update_in(cx, |this, window, cx| {
                this.on_file(&file, |this| {
                    if !folder {
                        this.save_as(&SaveAs, window, cx);
                    } else if taken {
                        this.keep_both(window, cx);
                    } else {
                        this.keep_mine(cx);
                    }
                });
            })
            .ok();
        })
        .detach();
    }

    // Opening and closing a note.

    pub fn open_note(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        self.go_to(path, true, window, cx);
    }

    fn go_to(&mut self, path: &Path, to_page: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.open_at(path, Spot::Here, to_page, window, cx);
    }

    fn path_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let path = self.note.as_ref().map(|note| note.path.clone());
        if let Some(note) = &self.note {
            // Its pictures are beside it.
            let folder = note.path.parent().map(Path::to_owned);
            let root = self.root_of(&note.path);
            let around = self.around(&note.path);
            for editor in note.editors() {
                let (folder, root) = (folder.clone(), root.clone());
                let around = around.clone();
                editor.update(cx, |editor, cx| {
                    editor.set_folder(folder, root, cx);
                    editor.set_around(around, cx);
                });
            }
        }
        if !self.behind {
            match &path {
                Some(path) => window.set_window_title(&store::title(path)),
                None => window.set_window_title("notanib"),
            }
            window.set_document_path(path.as_deref());
            self.state.note = path;
        }
        self.remember();
    }

    fn keep_places(&mut self, cx: &App) {
        let at = self.state.open.at();
        // The one that is written in is the latest.
        for side in [1 - at, at] {
            if let (Some(note), Some(editor)) = (self.note_on(side), self.editor_on(side)) {
                let place = kept(&note.path, editor, cx);
                self.state.keep_place(place, side);
            }
        }
    }

    // Saving.

    fn schedule_save(&mut self, cx: &mut Context<Self>) {
        let Some(note) = &mut self.note else { return };
        let since = *note.dirty_since.get_or_insert_with(Instant::now);
        let wait = SAVE_AFTER.min(SAVE_WITHIN.saturating_sub(since.elapsed()));
        let file = note.file.clone();
        note.autosave = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            this.update(cx, |this, cx| this.on_file(&file, |this| this.save(cx)))
                .ok();
        }));
        cx.notify();
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        // It finishes whether or not anyone waits.
        drop(self.write_out(cx));
    }

    /// Starts writing the note, unless the file has it all. The answer is whether
    /// what was on screen is safe, in the file or in the recovery folder.
    fn write_out(&mut self, cx: &mut Context<Self>) -> Option<oneshot::Receiver<bool>> {
        let note = self.note.as_mut()?;
        let version = note.editor.read(cx).version();
        if version == note.saved {
            return None;
        }
        note.dirty_since = None;
        let text = note.editor.read(cx).text().clone();
        let file = note.file.clone();
        let recovery = self.paths.recovery.clone();
        let blocked = note.trouble.as_ref().is_some_and(Trouble::needs_a_choice);
        let work = cx.background_spawn({
            let file = file.clone();
            async move { write(&mut lock(&file), &recovery, &text, version, blocked) }
        });
        let (sender, receiver) = oneshot::channel();
        cx.spawn(async move |this, cx| {
            let outcome = work.await;
            let safe = outcome.unkept.is_none();
            this.update(cx, |this, cx| {
                this.redate(&file, outcome.written);
                this.on_file(&file, |this| {
                    if let Some(note) = &mut this.note {
                        note.settle(outcome, version, blocked);
                    }
                    this.try_again_later(cx);
                    cx.notify();
                });
            })
            .ok();
            let _ = sender.send(safe);
        })
        .detach();
        Some(receiver)
    }

    /// Moves the note in the list after a save, which needs no look at the disk.
    fn redate(&mut self, file: &Arc<Mutex<NoteFile>>, written: Option<Stamp>) {
        let mut shown = self.notes_shown();
        let Some(note) = shown.find(|note| Arc::ptr_eq(&note.file, file)) else {
            return;
        };
        let path = note.path.clone();
        drop(shown);
        if let Some(written) = written
            && let Some(entry) = self.notes.iter_mut().find(|entry| entry.path == path)
        {
            entry.modified = written.modified;
            entry.len = written.len;
            self.sort();
            self.relist();
        }
    }

    /// Saves before returning, for when the note or the app is going away.
    /// False means the text is still nowhere but in memory.
    pub fn flush(&mut self, cx: &mut Context<Self>) -> bool {
        let mut safe = true;
        self.on_each(|this| safe &= this.flush_note(cx));
        safe
    }

    fn flush_note(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(note) = &mut self.note else {
            return true;
        };
        note.autosave = None;
        let version = note.editor.read(cx).version();
        if version == note.saved {
            return true;
        }
        let text = note.editor.read(cx).text().clone();
        let blocked = note.trouble.as_ref().is_some_and(Trouble::needs_a_choice);
        let recovery = &self.paths.recovery;
        let outcome = write(&mut lock(&note.file), recovery, &text, version, blocked);
        let safe = outcome.unkept.is_none();
        note.settle(outcome, version, blocked);
        self.try_again_later(cx);
        cx.notify();
        safe
    }

    /// Keeps trying while the disk refuses, less and less often. A timer, because
    /// a failed save can itself touch the folder: trying on every change there
    /// would never stop.
    fn try_again_later(&mut self, cx: &mut Context<Self>) {
        let Some(note) = &mut self.note else { return };
        let refused = matches!(
            note.trouble,
            Some(Trouble::Failed(_) | Trouble::Unreadable(_))
        );
        if !refused && note.aside.is_none() {
            note.tries = 0;
            note.retry = None;
            return;
        }
        let wait = (RETRY_AFTER * 2_u32.pow(note.tries.min(10))).min(RETRY_WITHIN);
        note.tries += 1;
        let file = note.file.clone();
        note.retry = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            this.update(cx, |this, cx| {
                this.on_file(&file, |this| {
                    let trouble = this.note.as_ref().and_then(|note| note.trouble.as_ref());
                    if matches!(trouble, Some(Trouble::Unreadable(_))) {
                        this.look_at_note(cx);
                    } else {
                        this.save(cx);
                    }
                });
            })
            .ok();
        }));
    }

    fn save_now(&mut self, _: &Save, _: &mut Window, cx: &mut Context<Self>) {
        self.save(cx);
    }

    fn save_as(&mut self, _: &SaveAs, window: &mut Window, cx: &mut Context<Self>) {
        let Some(note) = &self.note else { return };
        let folder = note.path.parent().unwrap_or(Path::new("."));
        let name = note.path.file_name().unwrap_or_default().to_string_lossy();
        let answer = cx.prompt_for_new_path(folder, Some(&name));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(mut path))) = answer.await else {
                return;
            };
            if path.extension().is_none() {
                path.set_extension("md");
            }
            this.update_in(cx, |this, window, cx| this.write_as(&path, window, cx))
                .ok();
        })
        .detach();
    }

    fn write_as(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        // The note beside it is about to be replaced. What it says becomes a
        // version, and so its last words have to be in the file.
        let beside = self.other.as_ref().filter(|other| other.path == path);
        if let Some(beside) = beside.map(|other| other.file.clone())
            && let Some(Some(written)) = self.on_file(&beside, |this| this.write_out(cx))
        {
            let path = path.to_owned();
            cx.spawn_in(window, async move |this, cx| {
                // If they are nowhere, that page says so.
                if written.await.unwrap_or(false) {
                    this.update_in(cx, |this, window, cx| this.write_over(&path, window, cx))
                        .ok();
                }
            })
            .detach();
        } else {
            self.write_over(path, window, cx);
        }
    }

    fn write_over(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let Some(note) = &mut self.note else { return };
        let version = note.editor.read(cx).version();
        let text = note.editor.read(cx).text().clone();
        let file = note.file.clone();
        let recovery = self.paths.recovery.clone();
        let work = cx.background_spawn({
            let (file, path) = (file.clone(), path.to_owned());
            async move {
                let mut file = lock(&file);
                let old = file.path().to_owned();
                file.save_as(&path, &text, version)?;
                recovery::clear(&recovery, &old);
                Ok::<_, SaveError>(path)
            }
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = work.await;
            this.update_in(cx, |this, window, cx| {
                match result {
                    Ok(path) => {
                        this.on_file(&file, |this| {
                            this.moved_to(&path);
                            this.now_saved(version, cx);
                            this.path_changed(window, cx);
                        });
                        this.scan(cx);
                    }
                    Err(error) => this.say(format!("Couldn't save there: {error}")),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The note has another file now, and its tab goes by that.
    fn moved_to(&mut self, path: &Path) {
        if let Some(note) = &mut self.note {
            self.state.open.renamed(&note.path, path);
            for strip in &mut self.columns.strips {
                strip.renamed(&note.path, path);
            }
            note.path = path.to_owned();
            // Saved over the note beside it, which is this one now.
            self.other.take_if(|other| other.path == path);
        }
    }

    /// The file holds this version, and whatever was wrong is over.
    fn now_saved(&mut self, version: u64, cx: &mut Context<Self>) {
        let Some(note) = &mut self.note else { return };
        note.saved = note.saved.max(version);
        note.calm();
        note.autosave = None;
        if note.dirty(cx) {
            self.schedule_save(cx);
        }
    }

    // What other programs do.

    /// Something changed in the folder. Our own saves are nothing new.
    fn noticed(&mut self, changed: Option<Vec<PathBuf>>, cx: &mut Context<Self>) {
        let files: Vec<_> = self.notes_shown().map(|note| note.file.clone()).collect();
        let Some(changed) = changed.filter(|_| !files.is_empty()) else {
            return self.look_at_disk(cx);
        };
        let ours = cx.background_spawn(async move {
            let mut known = HashSet::new();
            for file in &files {
                let file = lock(file);
                if !file.is_as_written() {
                    return false;
                }
                // Events have links resolved.
                known.extend(file.path().canonicalize().ok());
            }
            changed.iter().all(|changed| known.contains(changed))
        });
        cx.spawn(async move |this, cx| {
            if !ours.await {
                this.update(cx, |this, cx| this.look_at_disk(cx)).ok();
            }
        })
        .detach();
    }

    /// Checks the folder and the notes on screen against the disk.
    fn look_at_disk(&mut self, cx: &mut Context<Self>) {
        self.scan(cx);
        self.on_each(|this| this.look_at_note(cx));
    }

    fn look_at_note(&mut self, cx: &mut Context<Self>) {
        let Some(note) = &self.note else { return };
        let file = note.file.clone();
        let executor = cx.background_executor().clone();
        let look = cx.background_spawn({
            let file = file.clone();
            async move {
                let found = lock(&file).look();
                if !matches!(found, Disk::Missing) {
                    return found;
                }
                // Many programs save by removing the file and putting a new one
                // in its place. Give them time to finish.
                executor.timer(SETTLE).await;
                lock(&file).look()
            }
        });
        cx.spawn(async move |this, cx| {
            let found = look.await;
            this.update(cx, |this, cx| {
                this.on_file(&file, |this| this.found(found, cx));
            })
            .ok();
        })
        .detach();
    }

    /// Shows the file's own text. False if the file is busy, and nothing changed.
    fn take(&mut self, contents: Contents, cx: &mut Context<Self>) -> bool {
        let Some(note) = &mut self.note else {
            return true;
        };
        let mut file = match note.file.try_lock() {
            Ok(file) => file,
            Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
            Err(TryLockError::WouldBlock) => return false,
        };
        let dirty = note.dirty(cx);
        let aside = dirty.then(|| note.editor.read(cx).text().clone());
        let aside = aside.filter(|aside| *aside != contents.text);
        note.editor
            .update(cx, |editor, cx| editor.reload(&contents.text, cx));
        let version = note.editor.read(cx).version();
        recovery::clear(&self.paths.recovery, file.path());
        file.accept(contents, version, aside.as_ref());
        drop(file);
        note.saved = version;
        note.calm();
        true
    }

    fn found(&mut self, disk: Disk, cx: &mut Context<Self>) {
        let Some(note) = &mut self.note else {
            return;
        };
        let dirty = note.dirty(cx);
        match disk {
            Disk::Same => {
                // Put back the way it was, by hand or by a sync service.
                if matches!(
                    note.trouble,
                    Some(Trouble::Missing | Trouble::Unreadable(_))
                ) {
                    note.calm();
                    if dirty {
                        self.schedule_save(cx);
                    }
                }
            }
            Disk::Changed(contents) if !dirty || contents.text == *note.editor.read(cx).text() => {
                if !self.take(contents, cx) {
                    self.look_at_note(cx);
                }
            }
            Disk::Changed(_) => {
                if !matches!(note.trouble, Some(Trouble::Recovered)) {
                    note.trouble = Some(Trouble::Changed);
                }
                self.save(cx);
            }
            // Nothing new: there was no file to begin with.
            Disk::Missing | Disk::Unreadable(_)
                if matches!(note.trouble, Some(Trouble::Orphaned)) => {}
            Disk::Missing => {
                note.trouble = Some(Trouble::Missing);
                self.save(cx);
            }
            // Saving will find out what is wrong, and keep a copy.
            Disk::Unreadable(_) if dirty => self.save(cx),
            Disk::Unreadable(error) => {
                note.trouble = Some(Trouble::Unreadable(error.to_string()));
                self.try_again_later(cx);
            }
        }
        cx.notify();
    }

    fn keep_mine(&mut self, cx: &mut Context<Self>) {
        let Some(note) = &mut self.note else { return };
        let version = note.editor.read(cx).version();
        let text = note.editor.read(cx).text().clone();
        let file = note.file.clone();
        let recovery = self.paths.recovery.clone();
        let work = cx.background_spawn({
            let file = file.clone();
            async move {
                let mut file = lock(&file);
                file.overwrite(&text, version)?;
                recovery::clear(&recovery, file.path());
                Ok::<_, SaveError>(())
            }
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            this.update(cx, |this, cx| {
                this.on_file(&file, |this| match result {
                    Ok(()) => {
                        this.now_saved(version, cx);
                        // It may be back in the folder, or new in it.
                        this.scan(cx);
                    }
                    Err(error) => {
                        if let Some(note) = &mut this.note {
                            note.aside = Some(format!("Couldn't save: {error}."));
                        }
                    }
                });
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The writer's own version stays one undo away.
    fn use_disk(&mut self, cx: &mut Context<Self>) {
        let Some(note) = &self.note else { return };
        let file = note.file.clone();
        cx.spawn(async move |this, cx| {
            loop {
                let load = cx.background_spawn({
                    let file = file.clone();
                    async move { store::load(lock(&file).path()) }
                });
                let loaded = load.await;
                let done = this.update(cx, |this, cx| {
                    let taken = this.on_file(&file, |this| match loaded {
                        Ok(contents) => this.take(contents, cx),
                        Err(error) => {
                            this.say(format!("Can't read the file: {error}"));
                            true
                        }
                    });
                    cx.notify();
                    taken.unwrap_or(true)
                });
                if done.unwrap_or(true) {
                    return;
                }
            }
        })
        .detach();
    }

    /// Mine goes to a new note beside the original, and stays on screen.
    fn keep_both(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(note) = &self.note else { return };
        let version = note.editor.read(cx).version();
        let text = note.editor.read(cx).text().clone();
        let file = note.file.clone();
        let recovery = self.paths.recovery.clone();
        let work = cx.background_spawn({
            let file = file.clone();
            async move {
                let file = lock(&file);
                let copy = file.save_beside(&text, version)?;
                recovery::clear(&recovery, file.path());
                Ok::<_, std::io::Error>(copy)
            }
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = work.await;
            this.update_in(cx, |this, window, cx| {
                match result {
                    Ok(copy) => {
                        this.on_file(&file, |this| {
                            this.moved_to(copy.path());
                            if let Some(note) = &mut this.note {
                                note.file = Arc::new(Mutex::new(copy));
                            }
                            this.now_saved(version, cx);
                            this.path_changed(window, cx);
                        });
                        this.scan(cx);
                    }
                    Err(error) => this.say(format!("Couldn't save a copy: {}", store::why(&error))),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(note) = self.note.take() {
            let (recovery, path) = (self.paths.recovery.clone(), note.path.clone());
            let clear = move || recovery::clear(&recovery, &path);
            if note.dirty(cx) {
                let text = note.editor.read(cx).text().clone();
                // The copy stays until the words are a version.
                self.keeper
                    .keep_then(&note.path, &text, Why::SetAside, clear);
            } else {
                clear();
            }
            self.drop_note(&note.path, true, window, cx);
        }
        self.focus_note(window, cx);
        cx.notify();
    }

    // Naming and making notes.

    fn new_note(&mut self, _: &NewNote, window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = self.place_for_new(cx) else {
            return;
        };
        self.say_where_it_went(&folder, cx);
        self.start_note(folder, window, cx);
    }

    /// A new note in this folder and no other.
    fn new_note_in(&mut self, folder: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if self.drop_search(cx).is_some() {
            self.relist();
        }
        self.open_folders_to(&folder);
        self.start_note(folder, window, cx);
    }

    fn start_note(&mut self, folder: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let make = cx.background_spawn(async move { store::create(&folder) });
        cx.spawn_in(window, async move |this, cx| {
            let made = make.await;
            this.update_in(cx, |this, window, cx| {
                match made {
                    Ok(path) => {
                        this.open_note(&path, window, cx);
                        this.scan(cx);
                    }
                    Err(error) => {
                        this.say(format!("Can't make a note here: {}", store::why(&error)))
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The folder a new note goes in: where the writer is looking, or else the
    /// one that is chosen for them.
    fn place_for_new(&mut self, cx: &mut Context<Self>) -> Option<PathBuf> {
        let folder = self.folder_for_new(cx)?;
        if self.drop_search(cx).is_some() {
            self.relist();
        }
        Some(match (self.state.view, &self.state.shown) {
            (View::Folders, _) => {
                let open = self.current().and_then(|path| self.folder_of(path));
                let inside = self.on_folder.clone().or(open);
                let inside = inside.filter(|inside| !self.is_away(inside));
                let inside = inside.unwrap_or(folder);
                self.open_folders_to(&inside);
                inside
            }
            (View::Timeline, Shown::Folder(inside)) if !self.is_away(inside) => inside.clone(),
            (View::Bookmarks, _) | (_, Shown::Tag(_) | Shown::Folder(_)) => {
                // It has no bookmark or tag yet, so it wouldn't be in the list.
                self.show_only(Shown::All, cx);
                folder
            }
            _ => folder,
        })
    }

    fn rename_open_note(&mut self, _: &RenameNote, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(path) = self.note.as_ref().map(|note| note.path.clone()) {
            self.set_quiet(false, cx);
            if !self.narrow {
                self.state.sidebar_hidden = false;
                self.state.outline &= !self.list_gives_way();
            }
            self.start_renaming(path, window, cx);
        }
    }

    fn start_renaming(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.forget_versions(cx);
        let editor = cx.new(|cx| Editor::field(&store::title(&path), window, cx));
        let focus = editor.focus_handle(cx);
        window.focus(&focus, cx);
        let blur = cx.on_blur(&focus, window, |this, window, cx| {
            // The keyboard comes back when its menu closes.
            if this.context.now.is_none() {
                this.finish_renaming(window, cx);
            }
        });
        if self.place_in_list(&path).is_none() {
            if self.state.view == View::Folders || self.is_template(&path) {
                self.state.view = View::Folders;
                self.drop_search(cx);
                if let Some(folder) = self.folder_of(&path) {
                    self.open_folders_to(&folder);
                }
                self.relist();
            } else {
                self.show_only(Shown::All, cx);
            }
        }
        self.scroll_to(&path, ScrollStrategy::Nearest);
        self.renaming = Some(Renaming {
            path,
            editor,
            _blur: blur,
        });
        cx.notify();
    }

    fn finish_renaming(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Renaming { path, editor, .. }) = self.renaming.take() else {
            return;
        };
        if self.finder.is_none() {
            self.focus_note(window, cx);
        }
        cx.notify();
        let title = editor.read(cx).text().to_string();
        if title.trim() == store::title(&path) {
            return;
        }
        self.change_place(path, Change::Title(title), window, cx);
    }

    /// Gives a note another name or folder, and takes along everything that goes
    /// by its path.
    fn change_place(
        &mut self,
        path: PathBuf,
        change: Change,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let file = self
            .notes_shown()
            .find(|note| note.path == path)
            .map(|note| note.file.clone());
        let recovery = self.paths.recovery.clone();
        let keeper = self.keeper.clone();
        let work = cx.background_spawn({
            let (file, path) = (file.clone(), path.clone());
            async move {
                // Held to the end, so a save can't come between.
                let mut file = file.as_deref().map(lock);
                let renamed = match (&mut file, &change) {
                    (Some(file), Change::Title(title)) => {
                        file.rename(title).map(|()| file.path().to_owned())
                    }
                    (Some(file), Change::Folder { root, folder }) => {
                        file.move_to(root, folder).map(|()| file.path().to_owned())
                    }
                    (None, Change::Title(title)) => store::rename(&path, title),
                    (None, Change::Folder { root, folder }) => store::move_to(&path, root, folder),
                };
                let renamed = renamed.map_err(|error| explain(&error, &change))?;
                keeper.renamed(&path, &renamed);
                if let Some(text) = recovery::read(&recovery, &path)
                    && recovery::write(&recovery, &renamed, &text).is_ok()
                {
                    recovery::clear(&recovery, &path);
                }
                Ok::<_, String>(renamed)
            }
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = work.await;
            this.update_in(cx, |this, window, cx| {
                match result {
                    Ok(renamed) => {
                        if let Some(held) = this.held.iter_mut().find(|held| held.0 == path) {
                            held.0.clone_from(&renamed);
                        }
                        let hits = this.search.iter_mut().flat_map(|search| &mut search.hits);
                        let hits = hits.flatten().map(|(path, _)| path);
                        let known = this.state.bookmarks.iter_mut().chain(&mut this.kept);
                        for known in known.chain(hits) {
                            if *known == path {
                                known.clone_from(&renamed);
                            }
                        }
                        if let Some(entry) = this.notes.iter_mut().find(|e| e.path == path) {
                            let row = |path: &Path| rows::key("note", &path.as_os_str());
                            this.rows.renamed(row(&path), row(&renamed));
                            entry.path = renamed.clone();
                            entry.title = store::title(&renamed);
                            let root =
                                notanib_core::folders::holding(&renamed, &this.state.folders);
                            let folder = renamed.parent();
                            if let (Some(root), Some(folder)) = (root, folder)
                                && let Ok(folder) = folder.strip_prefix(root)
                            {
                                entry.folder = store::with_slashes(folder);
                            }
                            if this.state.view == View::Folders
                                && let Some(folder) = folder
                            {
                                this.open_folders_to(folder);
                            }
                            this.relist();
                        }
                        this.template_renamed(&path, &renamed, cx);
                        let state = &mut this.state;
                        let on_pages = state.page_places.iter_mut().flatten();
                        for place in state.places.iter_mut().chain(on_pages) {
                            if place.note == path {
                                place.note.clone_from(&renamed);
                            }
                        }
                        this.versions_moved(&path, &renamed);
                        let moved = (path.clone(), renamed.clone());
                        this.state.open.renamed(&path, &renamed);
                        for strip in &mut this.columns.strips {
                            strip.renamed(&path, &renamed);
                        }
                        if let Some(file) = &file {
                            this.on_file(file, |this| {
                                this.moved_to(&renamed);
                                this.path_changed(window, cx);
                            });
                        } else {
                            this.opened_meanwhile(&path, &renamed, window, cx);
                        }
                        this.remember();
                        this.links_follow(&moved.0, &moved.1, window, cx);
                        this.scan(cx);
                    }
                    Err(error) => this.say(error),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// A note that was opened, or began to be, while it got another path.
    fn opened_meanwhile(
        &mut self,
        path: &Path,
        now: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(opening) = &self.opening
            && let pages::Step::Open(asked, spot) = &opening.step
            && asked == path
        {
            let (spot, to_page) = (*spot, opening.to_page);
            self.opening = None;
            self.arrange(pages::Step::Open(now.to_owned(), spot), to_page, window, cx);
        }
        let mut shown = self.notes_shown();
        let Some(file) = shown.find(|it| it.path == path).map(|it| it.file.clone()) else {
            return;
        };
        drop(shown);
        let follow = cx.background_spawn({
            let (file, now) = (file.clone(), now.to_owned());
            async move { lock(&file).moved_to(&now) }
        });
        let now = now.to_owned();
        cx.spawn_in(window, async move |this, cx| {
            follow.await;
            this.update_in(cx, |this, window, cx| {
                this.on_file(&file, |this| {
                    this.moved_to(&now);
                    this.path_changed(window, cx);
                    // What it said meanwhile was about the old one.
                    this.look_at_note(cx);
                });
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn confirm_name(&mut self, _: &ConfirmName, window: &mut Window, cx: &mut Context<Self>) {
        if self.leave_template_name(true, window, cx) {
            return;
        }
        self.finish_renaming(window, cx);
    }

    fn cancel_name(&mut self, _: &CancelName, window: &mut Window, cx: &mut Context<Self>) {
        if self.leave_template_name(false, window, cx) {
            return;
        }
        self.renaming = None;
        self.focus_note(window, cx);
        cx.notify();
    }

    fn focus_note(&self, window: &mut Window, cx: &mut Context<Self>) {
        let focus = match &self.note {
            _ if self.versions.is_some() && self.screen.is_none() => {
                let version = self.version_editors().next();
                version.map_or(self.focus.clone(), |editor| editor.focus_handle(cx))
            }
            Some(note) if self.screen.is_none() => note.editor.focus_handle(cx),
            _ => self.focus.clone(),
        };
        window.focus(&focus, cx);
    }

    /// What has the keyboard, if it isn't the page. The page may be another one
    /// by the time it gets the keyboard back.
    fn beside_page(&self, window: &Window, cx: &App) -> Option<WeakFocusHandle> {
        let now = window.focused(cx)?;
        let note = self.note.as_ref();
        let page = note.is_some_and(|note| note.editor.focus_handle(cx) == now);
        (!page && now != self.focus).then(|| now.downgrade())
    }

    /// The note on screen, or the one about to be.
    fn current(&self) -> Option<&Path> {
        let opening = self.opening.as_ref().map(|opening| &opening.path);
        opening
            .or(self.note.as_ref().map(|note| &note.path))
            .map(PathBuf::as_path)
    }

    fn go_to_list(&mut self, _: &GoToList, window: &mut Window, cx: &mut Context<Self>) {
        if !self.has_folders() {
            return;
        }
        self.bring_list(cx);
        self.on_folder = None;
        let list = match self.versions {
            Some(_) => &self.shelf.focus,
            None => &self.list_focus,
        };
        window.focus(&list.clone(), cx);
        cx.notify();
    }

    fn go_to_page(&mut self, _: &GoToPage, window: &mut Window, cx: &mut Context<Self>) {
        let from_list = self.list_focus.is_focused(window);
        if !from_list {
            // One thing at a time, the last one first.
            if self.find_bar.is_some() {
                self.close_find_bar(window, cx);
            } else if self.versions.is_some() {
                return self.leave_versions(window, cx);
            } else if self.search.is_some() && self.list_shown() {
                self.close_search(window, cx);
            } else if self.quiet {
                self.set_quiet(false, cx);
            } else if self.is_changing_template() {
                return self.back_to_templates(window, cx);
            }
        }
        self.on_folder = None;
        if self.note.is_none() && self.list_focus.is_focused(window) {
            // Return on a list with nothing chosen yet.
            self.step(0, window, cx);
        }
        if let Some(opening) = &mut self.opening {
            opening.to_page = true;
        }
        self.focus_note(window, cx);
    }

    /// Gives the keyboard back to the page when what had it is about to go: the
    /// list hides, or a message is settled.
    fn keep_focus(
        &mut self,
        notice: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.notice_focus.contains_focused(window, cx) {
            let before = self
                .in_notice
                .get_or_insert_with(|| notice.clone().unwrap_or_default());
            if notice.as_ref() != Some(before) {
                self.in_notice = None;
                self.focus_note(window, cx);
            }
        } else {
            self.in_notice = None;
        }
        if !self.list_shown() && self.sidebar_focus.contains_focused(window, cx) {
            self.focus_note(window, cx);
        }
    }

    // Settings and state.

    fn reload_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match Settings::load(&self.paths) {
            Ok(settings) if settings == self.settings => {
                if self.over(About::Settings) {
                    cx.notify();
                }
            }
            Ok(settings) => {
                self.settings = settings;
                self.keeper.set_keep(self.settings.keeping());
                self.follow_ready(cx);
                self.over(About::Settings);
                self.set_type(window, cx);
            }
            Err(error) => {
                self.message = Some((About::Settings, settings_error(&error)));
                cx.notify();
            }
        }
    }

    /// The menu bar, as things are now.
    fn set_menus(&self, cx: &mut App) {
        cx.set_menus(keys::menus(&self.themes, &self.state, self.settings.paste));
    }

    /// What Paste does and how dates and numbers are written, for every page and
    /// window there is.
    fn set_ways(&self, cx: &mut Context<Self>) {
        if Pasting::get(cx) != self.settings.paste {
            cx.set_global(self.settings.paste);
            self.set_menus(cx);
        }
        let formats = self.settings.formats();
        if Formats::get(cx) != formats {
            cx.set_global(formats);
        }
    }

    fn set_type(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let to = Typography::new(&self.settings, self.state.zoom, cx.text_system());
        self.set_to(to, window, cx);
        self.set_ways(cx);
        cx.notify();
    }

    fn zoom(&mut self, zoom: i32, window: &mut Window, cx: &mut Context<Self>) {
        self.state.zoom = zoom.clamp(-10, 40);
        self.set_type(window, cx);
        self.remember();
    }

    // Themes.

    /// Light or dark: what was chosen, or else what the system says.
    fn appearance(&self, window: &Window) -> gpui::WindowAppearance {
        self.state.appearance.on(window.appearance())
    }

    fn recolor(&mut self, window: &mut Window, cx: &mut App) {
        self.color_to(self.themes.at(self.appearance(window)), window, cx);
    }

    fn use_appearance(
        &mut self,
        appearance: Appearance,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.state.appearance == appearance {
            return;
        }
        self.state.appearance = appearance;
        self.remember();
        // Back to the system's own, its answer comes to look_again.
        cx.set_window_appearance(appearance.chosen());
        self.recolor(window, cx);
        cx.notify();
    }

    /// Follows the system's appearance and contrast.
    fn look_again(&mut self, window: &mut Window, cx: &mut App) {
        self.themes.clearer = crate::contrast::is_increased();
        cx.set_reduce_motion(crate::contrast::is_motion_reduced());
        if self.themes.at(self.appearance(window)) != self.theme(cx) {
            self.recolor(window, cx);
        }
    }

    /// Shows the themes as they are now, and says what is wrong with the chosen
    /// one, if anything.
    fn retheme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.recolor(window, cx);
        self.set_menus(cx);
        self.over(About::Theme);
        let remark = self.themes.chosen().and_then(|entry| entry.remark());
        if let Some(remark) = self.themes.problem().or(remark) {
            self.message = Some((About::Theme, remark.into()));
        }
        cx.notify();
    }

    fn reload_themes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.themes.reload() {
            self.retheme(window, cx);
        }
    }

    fn use_theme(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        // The file may have changed since the menu was made.
        self.themes.reload();
        if self.themes.choose(id) {
            self.state.theme = Some(id.to_owned());
            self.remember();
            self.retheme(window, cx);
        } else {
            self.retheme(window, cx);
            let remark = self.themes.entry(id).and_then(|entry| entry.remark());
            let remark = remark.unwrap_or_else(|| "That theme is gone.".into());
            self.message = Some((About::Theme, remark.into()));
        }
    }

    fn show_themes(&mut self, _: &ShowThemes, _: &mut Window, cx: &mut Context<Self>) {
        match self.themes.folder() {
            Ok(folder) => cx.open_with_system(folder),
            Err(error) => {
                self.say(format!("Can't show the themes: {}.", store::why(&error)));
                cx.notify();
            }
        }
    }

    fn install_theme(&mut self, _: &InstallTheme, window: &mut Window, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Add".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else {
                return;
            };
            let _ = this.update_in(cx, |this, window, cx| {
                for path in &paths {
                    this.install(path, window, cx);
                }
            });
        })
        .detach();
    }

    fn install(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        match self.themes.install(path) {
            Ok(id) => self.use_theme(&id, window, cx),
            Err(error) => {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                log::warn!("theme {name}: {error}");
                self.say(format!(
                    "\u{201c}{name}\u{201d} couldn't be added. It isn't a theme that notanib can use."
                ));
                cx.notify();
            }
        }
    }

    fn remember(&mut self) {
        if self.behind {
            // The pages are the wrong way round for a moment.
            self.remember_soon = true;
            return;
        }
        self.state_file.write_soon(&self.state, &self.paths);
    }

    /// For the window's own close button.
    pub fn closing(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.keep_places(cx);
        let bounds = window.window_bounds().get_bounds();
        self.state.window = Some([
            bounds.origin.x.into(),
            bounds.origin.y.into(),
            bounds.size.width.into(),
            bounds.size.height.into(),
        ]);
        self.state_file.write_now(&self.state, &self.paths);
        self.flush(cx)
    }
}

impl OpenNote {
    fn calm(&mut self) {
        self.trouble = None;
        self.aside = None;
        self.retry = None;
        self.tries = 0;
    }

    /// Takes in how a save ended.
    fn settle(&mut self, outcome: Outcome, version: u64, blocked: bool) {
        if version < self.settled {
            // A later one ended first, and what it said still holds.
            return;
        }
        self.settled = version;
        let choosing = self.trouble.as_ref().is_some_and(Trouble::needs_a_choice);
        match outcome.trouble {
            // Kept as a recovery copy. The choice is still open.
            None if blocked => {}
            None => {
                self.saved = self.saved.max(version);
                // A conflict noticed while this was being written still stands.
                if !choosing {
                    self.trouble = None;
                }
            }
            Some(Trouble::Failed(_)) if choosing => {}
            trouble => self.trouble = trouble,
        }
        if outcome.unkept.is_none() {
            self.safe = self.safe.max(version);
        }
        self.aside = outcome.unkept.map(|error| {
            format!("Keep this window open: your writing couldn't be kept anywhere else ({error}).")
        });
    }
}

/// Saves, or keeps a recovery copy when it can't. While the writer has a choice
/// to make, the file is left alone.
fn write(
    file: &mut NoteFile,
    recovery: &Path,
    text: &Rope,
    version: u64,
    blocked: bool,
) -> Outcome {
    let trouble = if blocked {
        None
    } else {
        match file.save(text, version) {
            Ok(()) => {
                file.clear_aside(recovery, version);
                return Outcome {
                    written: file.written(),
                    ..Outcome::default()
                };
            }
            Err(SaveError::Changed) => Some(Trouble::Changed),
            Err(SaveError::Missing) => Some(Trouble::Missing),
            Err(SaveError::Io(error)) => Some(Trouble::Failed(store::why(&error))),
        }
    };
    let unkept = file
        .keep_aside(recovery, text, version)
        .err()
        .map(|error| store::why(&error));
    Outcome {
        trouble,
        unkept,
        written: None,
    }
}

type NoticeButton = (
    &'static str,
    &'static str,
    fn(&mut Workspace, &mut Window, &mut Context<Workspace>),
);

/// Something to decide or to know, and what can be done about it.
#[derive(Clone)]
struct Notice {
    text: SharedString,
    /// It is about words that aren't in their file.
    alarm: bool,
    buttons: &'static [NoticeButton],
    /// The page it is about, of two.
    side: Option<usize>,
}

impl PartialEq for Notice {
    fn eq(&self, other: &Self) -> bool {
        let names = |it: &Self| it.buttons.iter().map(|button| button.0).collect::<Vec<_>>();
        self.side == other.side
            && self.text == other.text
            && self.alarm == other.alarm
            && names(self) == names(other)
    }
}

/// What the page says when no note is on it.
#[derive(Clone, Copy, PartialEq)]
enum Empty {
    /// No folder has been chosen.
    Homeless,
    /// There are no notes.
    Clean,
    /// None of them is open.
    Closed,
}

/// Why a note couldn't be renamed or moved, as a sentence.
fn explain(error: &std::io::Error, change: &Change) -> String {
    let taken = error.kind() == std::io::ErrorKind::AlreadyExists;
    match change {
        Change::Title(_) if taken => "Couldn't rename: there is a note with that name.".into(),
        Change::Title(_) => format!("Couldn't rename: {}", store::why(error)),
        Change::Folder { .. } if taken => {
            "Couldn't move it: there is a note with the same name there.".into()
        }
        Change::Folder { .. } => format!("Couldn't move it: {}", store::why(error)),
    }
}

/// Where the writer is in a note, to be remembered.
fn kept(note: &Path, editor: &Entity<Editor>, cx: &App) -> Place {
    let (selection, scroll) = editor.read(cx).place();
    Place {
        note: note.to_owned(),
        anchor: selection.anchor,
        head: selection.head,
        line: scroll.line,
        offset: scroll.offset.into(),
    }
}

fn as_kept(place: &Place) -> (Selection, Scroll) {
    let selection = Selection {
        anchor: place.anchor,
        head: place.head,
    };
    let scroll = Scroll {
        line: place.line,
        offset: px(place.offset),
    };
    (selection, scroll)
}

fn settings_error(error: &str) -> SharedString {
    log::warn!("settings.toml: {error}");
    "Your settings couldn't be read, so the original ones are in use.".into()
}

// Drawing.

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.set_look(window, cx);
        if let Some(action) = self.to_do.take() {
            // This frame is the first that can answer it.
            window.defer(cx, move |window, cx| window.dispatch_action(action, cx));
        }
        let theme = Theme::get(cx);
        let dirty = self.notes_shown().any(|note| note.dirty(cx));
        window.set_window_edited(dirty);
        self.narrow = self.is_narrow(window);
        self.list_over &= self.narrow;
        let notice = self.notice();
        self.follow_versions(window, cx);
        self.keep_focus(notice.as_ref().map(|it| it.text.clone()), window, cx);
        self.keep_context_menu(window, cx);
        self.follow_links(window, cx);
        self.keep_outline(window, cx);
        self.now = self.set_moving(window, cx);
        self.set_columns(window, cx);
        let notice = self.notices.follow(notice, motion::NOTICE, window, cx);
        // One that is about a page is over that page, when there are two.
        let side = notice.as_ref().and_then(|(notice, ..)| notice.side);
        let thin = self.is_thin(window);
        let margin = if thin { 24. } else { self.bar_margin() };
        let mut notice = notice.map(|seen| self.draw_notice(seen, margin, theme, cx));
        // Beside the list there is no room to read it. It goes over the list then,
        // above what is under that.
        let above_foot = notice.take_if(|_| thin).map(|notice| {
            let el = div().absolute().left_0().right_0();
            el.bottom(px(sidebar::FOOT)).child(notice)
        });
        let now = self.now;
        let settings = self.settings_page(&mut notice, theme, window, cx);
        // Under the settings, once they are all there, nothing is drawn.
        let page = if self.screen.is_none() || now.screen < 1. {
            Some(self.page(notice, side, theme, window, cx))
        } else {
            self.rows.away();
            None
        };
        let settled = self.screen.is_some();
        let el = div()
            .id("workspace")
            .track_focus(&self.focus)
            .role(Role::Group)
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(theme.paper)
            .font_family(crate::fonts::INTERFACE)
            .text_size(px(13.))
            .text_color(theme.ink);
        let el = if settled {
            let export = self.screen.as_ref().is_some_and(|it| it.export.is_some());
            if export {
                let el = el.key_context("Settings Export");
                Self::export_keys(el.aria_label("Export as PDF"), cx)
            } else {
                Self::settings_keys(el.key_context("Settings").aria_label("Settings"), cx)
            }
        } else {
            Self::page_keys(el.key_context("Workspace").aria_label("notanib"), cx)
        };
        let el = el.when(menu_bar::HERE, |el| Self::follow_alt(el, cx));
        let over = self.finder.as_ref().filter(|_| !self.is_picking());
        let finder = over.map(|open| open.finder.clone());
        let finder = self.finders.follow(finder, motion::PANEL, window, cx);
        let links = self.draw_links(theme, window, cx);
        let context = self.context_menu(theme, window, cx);
        let question = self.question(theme, window, cx);
        el.child(self.title_bar(theme, window, cx))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .children(page)
                    .children(above_foot)
                    .children(settings),
            )
            .children(finder.map(|(finder, part, live)| {
                // It comes down into its place.
                let el = div()
                    .absolute()
                    .size_full()
                    .left_0()
                    .top(px(-8. * (1. - part)))
                    .when(part < 1., |el| el.opacity(solid(part, live)))
                    .child(finder);
                unless(live, el)
            }))
            .children(links)
            .children(context)
            .children(question)
    }
}

impl Workspace {
    /// The list and the note, and what comes above and under it.
    fn page(
        &mut self,
        notice: Option<AnyElement>,
        side: Option<usize>,
        theme: Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let now = self.now;
        // Without the room it lies over the page, which then stays as it is.
        let whole = window.viewport_size().width;
        let wide = px(now.width);
        // On its way out it is still drawn, sliding under the window's edge. On
        // its way in it is there from the first frame, to take what is typed.
        let out = window.pixel_snap(wide * now.list);
        let list = if self.has_folders() && (out > px(0.) || self.list_shown()) {
            let list = div()
                .absolute()
                .top_0()
                .left(out - wide)
                .h_full()
                .child(self.sidebar(wide, theme, window, cx));
            Some(list)
        } else {
            self.rows.away();
            None
        };
        let (beside, list_over) = if self.narrow {
            (None, list)
        } else {
            let place = |list| {
                div()
                    .relative()
                    .flex_none()
                    .w(out)
                    .h_full()
                    .overflow_hidden()
                    .child(list)
            };
            (list.map(place), None)
        };
        let find = self.find_line(cx);
        let find = self.find_bars.follow(find, motion::NOTICE, window, cx);
        let find = find.map(|seen| self.find_bar(seen, theme, window, cx));
        let link = self.link_line(cx);
        let link = self.link_bars.follow(link, motion::NOTICE, window, cx);
        let link = link.map(|seen| self.link_bar(seen, theme, cx));
        let edge = (self.has_folders() && self.list_shown()).then(|| self.edge(out, cx));
        let (bar, menu) = self.format_bar(theme, window, cx).unzip();
        let whole = if self.narrow { whole } else { whole - out };
        let whole = whole - window.pixel_snap(px(outline::WIDE * now.outline_room));
        let outline = self.draw_outline(theme, window, cx);
        let count = self.statistics_at_foot(f32::from(whole), theme, window, cx);
        let at = self.state.open.at();
        let (over, mut news) = match (notice, side) {
            (Some(notice), Some(side)) => (None, vec![(side, notice)]),
            (notice, _) => (notice, Vec::new()),
        };
        news.extend(find.into_iter().chain(link).map(|el| (at, el)));
        news.splice(0..0, self.template_strips(theme, window, cx));
        news.splice(0..0, self.versions_bar(whole, theme, window, cx));
        let pages = self.draw_columns(whole, news, theme, window, cx);
        // Gone before the settings come, as they share a place.
        let strength = (1. - now.screen * 2.2).clamp(0., 1.);
        let el = div()
            .relative()
            .flex()
            .size_full()
            .when(strength < 1., |el| el.opacity(strength))
            .children(beside)
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .children(over)
                    .child(pages)
                    .children(bar)
                    .children(count)
                    .children(menu.flatten()),
            )
            .child(
                div()
                    .flex_none()
                    .w(window.pixel_snap(px(outline::WIDE * now.outline_room))),
            )
            .children(outline)
            .children(list_over)
            .children(edge);
        unless(self.screen.is_none(), el)
    }

    fn page_keys(
        el: gpui::Stateful<gpui::Div>,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        Self::ask_keys(el, cx)
            .on_action(
                cx.listener(|this, _: &OpenLink, window, cx| this.follow_here(false, window, cx)),
            )
            .on_action(cx.listener(|this, _: &OpenLinkBeside, window, cx| {
                this.follow_here(true, window, cx)
            }))
            .on_action(cx.listener(Self::remove_link))
            .on_action(cx.listener(Self::go_back))
            .on_action(cx.listener(Self::toggle_outline))
            .on_action(cx.listener(Self::open_folder))
            .on_action(cx.listener(Self::manage_folders))
            .on_action(cx.listener(|this, _: &CollapseFolders, _, cx| this.turn_all(false, cx)))
            .on_action(cx.listener(|this, _: &ExpandFolders, _, cx| this.turn_all(true, cx)))
            .on_action(cx.listener(Self::do_for_folder))
            .on_action(cx.listener(Self::sort_by))
            .on_action(cx.listener(|this, _: &MoveRowUp, _, cx| this.move_bookmark(-1, cx)))
            .on_action(cx.listener(|this, _: &MoveRowDown, _, cx| this.move_bookmark(1, cx)))
            .on_action(cx.listener(Self::new_note))
            .on_action(cx.listener(Self::new_from_template))
            .on_action(cx.listener(|this, asked: &StartFrom, window, cx| {
                this.start_from(&asked.template, window, cx);
            }))
            .on_action(cx.listener(Self::save_as_template))
            .on_action(cx.listener(Self::export_open_note))
            .on_action(cx.listener(Self::edit_template))
            .on_action(cx.listener(Self::save_now))
            .on_action(cx.listener(Self::save_as))
            .on_action(cx.listener(Self::rename_open_note))
            .on_action(cx.listener(Self::show_open_versions))
            .on_action(cx.listener(Self::restore_passage))
            .on_action(cx.listener(Self::delete_passage))
            .on_action(cx.listener(Self::delete_version))
            .on_action(cx.listener(Self::delete_versions))
            .on_action(cx.listener(Self::confirm_name))
            .on_action(cx.listener(Self::cancel_name))
            .on_action(cx.listener(Self::open_settings))
            .on_action(cx.listener(Self::show_commands))
            .on_action(cx.listener(Self::switch_theme))
            .on_action(cx.listener(Self::show_shortcuts))
            .on_action(cx.listener(Self::show_version_settings))
            .on_action(cx.listener(|this, chosen: &UseTheme, window, cx| {
                this.use_theme(&chosen.id, window, cx);
            }))
            .on_action(cx.listener(Self::install_theme))
            .on_action(cx.listener(Self::show_themes))
            .on_action(cx.listener(|this, _: &RevealNote, _, cx| {
                if let Some(note) = &this.note {
                    cx.reveal_path(&note.path);
                }
            }))
            .on_action(cx.listener(|this, _: &PreviousNote, window, cx| this.step(-1, window, cx)))
            .on_action(cx.listener(|this, _: &NextNote, window, cx| this.step(1, window, cx)))
            .on_action(cx.listener(|this, _: &FirstNote, window, cx| {
                this.step(isize::MIN, window, cx);
            }))
            .on_action(cx.listener(|this, _: &LastNote, window, cx| {
                this.step(isize::MAX, window, cx);
            }))
            .on_action(cx.listener(|this, _: &NextNotes, window, cx| this.step(10, window, cx)))
            .on_action(cx.listener(|this, _: &PreviousNotes, window, cx| {
                this.step(-10, window, cx);
            }))
            .on_action(cx.listener(Self::new_tab))
            .on_action(cx.listener(Self::two_pages))
            .on_action(cx.listener(|this, _: &NextTab, window, cx| this.step_tabs(1, window, cx)))
            .on_action(
                cx.listener(|this, _: &PreviousTab, window, cx| this.step_tabs(-1, window, cx)),
            )
            .on_action(cx.listener(|this, _: &LeftPage, window, cx| this.go_to_side(0, window, cx)))
            .on_action(
                cx.listener(|this, _: &RightPage, window, cx| this.go_to_side(1, window, cx)),
            )
            .on_action(cx.listener(|this, _: &OtherPage, window, cx| {
                this.go_to_side(1 - this.state.open.at(), window, cx);
            }))
            .on_action(cx.listener(Self::open_row_beside))
            .on_action(cx.listener(Self::do_for_note))
            .on_action(cx.listener(Self::find_in_note))
            .on_action(cx.listener(|this, _: &FindNext, window, cx| {
                this.find_again(true, window, cx);
            }))
            .on_action(cx.listener(|this, _: &FindPrevious, window, cx| {
                this.find_again(false, window, cx);
            }))
            .on_action(cx.listener(|this, _: &NextFound, window, cx| {
                this.find_again(true, window, cx);
            }))
            .on_action(cx.listener(|this, _: &PreviousFound, window, cx| {
                this.find_again(false, window, cx);
            }))
            .on_action(cx.listener(Self::replace_in_note))
            .on_action(cx.listener(|this, _: &ReplaceFound, window, cx| {
                this.replace_found(false, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ReplaceAllFound, window, cx| {
                this.replace_found(true, window, cx);
            }))
            .on_action(cx.listener(Self::find_selection))
            .on_action(cx.listener(|this, _: &CloseFind, window, cx| {
                this.close_find_bar(window, cx);
            }))
            .on_action(cx.listener(Self::toggle_source))
            .on_action(cx.listener(Self::toggle_format_bar))
            .on_action(cx.listener(Self::edit_link))
            .on_action(cx.listener(Self::confirm_link))
            .on_action(cx.listener(|this, _: &CloseLink, window, cx| {
                this.close_link_bar(window, cx);
            }))
            .on_action(cx.listener(Self::show_place))
            .on_action(cx.listener(Self::move_note))
            .on_action(cx.listener(Self::trash_note))
            .on_action(cx.listener(Self::put_back))
            .on_action(cx.listener(Self::go_to_list))
            .on_action(cx.listener(Self::go_to_page))
            .on_action(cx.listener(|_, _: &FocusNext, window, cx| window.focus_next(cx)))
            .on_action(cx.listener(|_, _: &FocusPrevious, window, cx| window.focus_prev(cx)))
            .on_action(cx.listener(Self::toggle_sidebar))
            .on_action(cx.listener(Self::reset_sidebar))
            .on_action(cx.listener(Self::toggle_focus))
            .on_action(cx.listener(Self::toggle_bookmark))
            .on_action(cx.listener(Self::insert_picture))
            .on_action(cx.listener(|this, _: &ShowTimeline, _, cx| {
                this.show_view(View::Timeline, cx);
            }))
            .on_action(cx.listener(|this, _: &ShowFolders, _, cx| {
                this.show_view(View::Folders, cx);
            }))
            .on_action(cx.listener(|this, _: &ShowBookmarks, _, cx| {
                this.show_view(View::Bookmarks, cx);
            }))
            .on_action(cx.listener(|this, _: &NextItem, window, cx| this.step_menu(1, window, cx)))
            .on_action(
                cx.listener(|this, _: &PreviousItem, window, cx| this.step_menu(-1, window, cx)),
            )
            .on_action(cx.listener(|this, _: &EnterItem, _, cx| this.enter_context_menu(cx)))
            .on_action(cx.listener(|this, _: &LeaveItem, _, cx| this.leave_context_menu(cx)))
            .on_action(cx.listener(Self::show_context_menu))
            .on_action(cx.listener(Self::choose_item))
            .on_action(cx.listener(|this, _: &CloseMenu, window, cx| {
                this.close_menu(window, cx);
            }))
            .on_action(cx.listener(Self::search_notes))
            .on_action(cx.listener(Self::open_found))
            .on_action(cx.listener(|this, _: &CloseSearch, window, cx| {
                this.close_search(window, cx);
            }))
            .on_action(cx.listener(Self::open_row))
            .on_action(cx.listener(Self::open_branch))
            .on_action(cx.listener(Self::close_branch))
            .on_action(cx.listener(|this, _: &ZoomIn, window, cx| {
                this.zoom(this.state.zoom + 1, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ZoomOut, window, cx| {
                this.zoom(this.state.zoom - 1, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ZoomReset, window, cx| this.zoom(0, window, cx)))
    }

    fn list_shown(&self) -> bool {
        !self.quiet && self.list_is_out()
    }

    /// The same, whether or not Focus has taken it away for now.
    fn list_is_out(&self) -> bool {
        if self.narrow {
            // A name is changed in the list.
            self.list_over || self.renaming.is_some()
        } else {
            !self.state.sidebar_hidden && !self.list_gives_way()
        }
    }

    /// One quiet line above the note, only when there is something to decide or
    /// to know.
    fn notice(&self) -> Option<Notice> {
        let at = self.state.open.at();
        let news = |note: &&OpenNote| note.trouble.is_some() || note.aside.is_some();
        let (note, side) = match (self.note.as_ref(), self.other.as_ref().filter(news)) {
            (note, Some(other)) if note.filter(news).is_none() => (Some(other), 1 - at),
            (note, _) => (note, at),
        };
        let trouble = note.and_then(|note| note.trouble.as_ref());
        let aside = note.and_then(|note| note.aside.as_ref());
        let side = (trouble.is_some() && self.state.open.is_two()).then_some(side);
        let text: SharedString = match trouble {
            Some(Trouble::Changed) => {
                "This note was changed by another program while you were writing.".into()
            }
            Some(Trouble::Recovered) => {
                "This is unsaved writing from last time. The file holds something else.".into()
            }
            Some(Trouble::Orphaned) => {
                "This is writing that was never saved. Its file is gone or can't be read.".into()
            }
            Some(Trouble::Missing) => "This note's file was moved or deleted.".into(),
            Some(Trouble::Unreadable(error)) => {
                format!("This note's file can't be read right now: {error}. Nothing is unsaved.")
                    .into()
            }
            Some(Trouble::Failed(error)) if aside.is_some() => {
                format!("Not saved: {error}. Saving will be tried again.").into()
            }
            Some(Trouble::Failed(error)) => {
                format!("Not saved: {error}. Your writing is kept, and saving will be tried again.")
                    .into()
            }
            None => match (&self.message, self.kept.as_slice()) {
                (Some((_, message)), []) => message.clone(),
                (None, []) => return None,
                (message, kept) => {
                    let from = match kept {
                        [path] => format!("\u{201c}{}\u{201d}", store::title(path)),
                        paths => {
                            format!("{} notes", self.settings.number_format.write(paths.len()))
                        }
                    };
                    // Nothing else there is to say may stand in front of this.
                    let kept = format!("Unsaved writing from {from} was kept.");
                    match message {
                        Some((_, message)) => format!("{kept} {message}").into(),
                        None => kept.into(),
                    }
                }
            },
        };
        // Whether this is about words that aren't in their file.
        let alarm = match trouble {
            Some(Trouble::Unreadable(_)) => aside.is_some(),
            Some(_) => true,
            None => !self.kept.is_empty(),
        };
        let text = match aside {
            Some(aside) => format!("{aside} {text}").into(),
            None => text,
        };
        let buttons: &'static [NoticeButton] = match trouble {
            Some(Trouble::Changed | Trouble::Recovered) => &[
                ("keep-mine", "Keep mine", |this, _, cx| this.keep_mine(cx)),
                ("use-file", "Use the file", |this, _, cx| this.use_disk(cx)),
                ("keep-both", "Keep both", Self::keep_both),
            ],
            Some(Trouble::Missing) => &[
                ("save-again", "Save it again", Self::restore),
                ("discard", "Close it", Self::discard),
            ],
            Some(Trouble::Orphaned) => &[
                ("restore", "Save it", Self::restore),
                ("delete-kept", "Delete it", Self::discard),
            ],
            Some(Trouble::Failed(_)) => &[("try-again", "Try now", |this, _, cx| this.save(cx))],
            Some(Trouble::Unreadable(_)) => &[("look-again", "Look again", |this, _, cx| {
                this.look_at_note(cx);
            })],
            None if !self.kept.is_empty() => &[
                ("show-kept", "Show it", Self::show_kept),
                ("later", "Later", |this, _, cx| {
                    this.kept.clear();
                    cx.notify();
                }),
            ],
            None if self.can_put_back() && self.threw_template() => {
                &[("undo", "Undo", |this, window, cx| {
                    this.put_back(&PutBack, window, cx);
                })]
            }
            None if self.can_put_folder_back() => &[("undo", "Undo", Self::put_folder_back)],
            None if self.made.is_some() && matches!(self.message, Some((About::Template, _))) => {
                &[("open-made", "Open", Self::open_made)]
            }
            None if self.exported.is_some()
                && matches!(self.message, Some((About::Exported, _))) =>
            {
                &[(
                    "show-exported",
                    crate::commands::REVEAL,
                    Self::show_exported,
                )]
            }
            None if self.can_undo_links() && matches!(self.message, Some((About::Links, _))) => {
                &[("undo", "Undo", Self::undo_links)]
            }
            None if self.can_undo_restoring()
                && matches!(self.message, Some((About::Restored, _))) =>
            {
                &[("undo", "Undo", Self::undo_restoring)]
            }
            None if self.can_put_back() && matches!(self.message, Some((About::Trash, _))) => {
                &[("put-back", "Put it back", |this, window, cx| {
                    this.put_back(&PutBack, window, cx);
                })]
            }
            None => &[("dismiss", "Dismiss", |this, _, cx| {
                this.message = None;
                cx.notify();
            })],
        };
        Some(Notice {
            text,
            alarm,
            buttons,
            side,
        })
    }

    fn draw_notice(
        &self,
        (notice, part, live): (Notice, f32, bool),
        margin: f32,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let this = cx.weak_entity();
        let text = notice.text.clone();
        let (alarm, side) = (notice.alarm, notice.side);
        let says = swap("says", notice, motion::MENU, move |notice| {
            let theme = if notice.alarm {
                theme.on_alarm()
            } else {
                theme
            };
            let buttons = notice.buttons.iter().map(|(id, label, press)| {
                let this = this.clone();
                button(id, label, theme)
                    // On an alarm a button is a shape as well, since its colour
                    // is the text's.
                    .when(notice.alarm, |el| el.bg(theme.hover))
                    .on_click(move |_, window, cx| {
                        this.update(cx, |this, cx| {
                            if let Some(side) = side {
                                this.turn(side, window, cx);
                            }
                            press(this, window, cx);
                        })
                        .ok();
                    })
            });
            div()
                .flex()
                .items_center()
                .gap(px(4.))
                .w_full()
                .min_h(px(BAR - 12.))
                .text_color(theme.ink)
                .when(notice.alarm, |el| el.font_weight(FontWeight::MEDIUM))
                .child(div().flex_1().min_w_0().child(notice.text.clone()))
                .children(buttons)
                .into_any_element()
        });
        let el = div()
            .id("notice")
            .when(live, |el| el.track_focus(&self.notice_focus))
            .role(Role::Alert)
            .aria_label(text)
            .py(px(6.))
            .pl(px(margin))
            .pr(px(14.))
            .child(says);
        let el = turned("ground", alarm, motion::NOTICE, el, move |el, part| {
            el.bg(blend(theme.notice, theme.alarm, part))
        });
        bar_in("notice-bar", part, live, el)
    }

    /// Clear of the list when it lies over the page.
    fn bar_margin(&self) -> f32 {
        if self.narrow && self.list_shown() && self.screen.is_none() {
            self.width + 24.
        } else {
            24.
        }
    }

    /// Whether the list leaves too little of the page for a sentence.
    fn is_thin(&self, window: &Window) -> bool {
        let whole = f32::from(window.viewport_size().width);
        let over = self.narrow && self.list_shown() && self.screen.is_none();
        over && whole - self.width < 280.
    }

    fn empty_for(&self) -> Option<Empty> {
        if self.note.is_some() || self.opening.is_some() {
            None
        } else if !self.has_folders() {
            Some(Empty::Homeless)
        } else if !self.notes.iter().any(is_listed) {
            Some(Empty::Clean)
        } else {
            Some(Empty::Closed)
        }
    }

    /// The same, set where a note would be.
    fn empty(
        &self,
        why: Empty,
        theme: Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (title, text) = match why {
            Empty::Homeless => {
                let small = window.viewport_size().width < px(480.);
                return self.first_question(small, theme, cx);
            }
            Empty::Clean => (
                "A clean page",
                "There are no notes here yet. The first one starts here.",
            ),
            Empty::Closed => ("Nothing open", "Pick a note from the list, or start one."),
        };
        let (id, label, keys) = ("start", "New note", shortcuts::hint(&NewNote, cx));
        let typography = Typography::get(cx);
        let mut view = window.viewport_size();
        view.height -= px(title_bar::HEIGHT);
        if self.list_shown() {
            view.width -= px(self.width);
        }
        let page = Page::new(&typography, view, self.quiet, window);
        div()
            .flex()
            .flex_col()
            .items_start()
            .size_full()
            .pt(page.top_margin)
            .pl((view.width - page.width) / 2.)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .w(page.width)
                    .font(typography.text.clone())
                    .text_size(typography.size)
                    .line_height(typography.line_height)
                    .child(
                        div()
                            .text_size(typography.size * 1.7)
                            .line_height(typography.line_height + typography.size * 0.5)
                            .text_color(theme.heading)
                            .child(title),
                    )
                    .child(div().text_color(theme.soft).child(text)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .mt(px(16.))
                    // The button's own edge, so that its words line up.
                    .ml(px(-10.))
                    .child(
                        button(id, label, theme)
                            .text_size(px(15.))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.new_note(&NewNote, window, cx);
                            })),
                    )
                    .child(div().text_color(theme.faint).child(keys)),
            )
            .into_any_element()
    }
}

/// What comes above the page opens there as a drawer does, and the page makes
/// room for it.
fn bar_in(id: &'static str, part: f32, live: bool, el: impl IntoElement) -> AnyElement {
    let el = div()
        .w_full()
        .flex_none()
        .when(part < 1., |el| el.opacity(part))
        .child(el);
    unless(live, unfold(id, part, el))
}

/// Room for the ring is always there, so nothing moves when it shows.
fn focus_ring(el: gpui::Stateful<gpui::Div>, theme: Theme) -> gpui::Stateful<gpui::Div> {
    // Where it is, for a page that has to scroll to it.
    let place = ease::Mark::default();
    let marks = ease::marks(&place);
    el.child(div().absolute().inset_0().child(marks))
        .on_action(move |_: &TellPlace, _, cx| {
            if let Some(place) = place.get() {
                cx.set_global(FocusPlace(place));
            }
            cx.propagate();
        })
        .border_2()
        .border_color(gpui::transparent_black())
        .focus_visible(|el| el.border_color(theme.accent))
}

fn button(id: &'static str, label: &'static str, theme: Theme) -> gpui::Stateful<gpui::Div> {
    let el = div()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .flex_none()
        .tab_index(0)
        .px(px(8.))
        .py(px(2.))
        .rounded(px(6.))
        .text_color(theme.accent)
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .child(glow(theme.hover, 6., RING))
        .child(label);
    focus_ring(el, theme)
}

#[cfg(test)]
#[path = "workspace_tests.rs"]
mod tests;

#[cfg(test)]
mod columns_tests;
#[cfg(test)]
#[path = "workspace/context_menu_tests.rs"]
mod context_menu_tests;
#[cfg(test)]
#[path = "workspace/menu_bar_tests.rs"]
mod menu_bar_tests;
#[cfg(test)]
mod statistics_tests;
#[cfg(test)]
#[path = "workspace/twice_tests.rs"]
mod twice_tests;

#[cfg(test)]
#[path = "workspace/organise_tests.rs"]
mod organise_tests;

#[cfg(test)]
mod folders_tests;
#[cfg(test)]
mod keys_tests;
#[cfg(test)]
#[path = "workspace/links_tests.rs"]
mod links_tests;
#[cfg(test)]
mod outline_tests;
#[cfg(test)]
mod settings_tests;

#[cfg(test)]
mod moving_tests;
#[cfg(test)]
mod sidebar_tests;
#[cfg(test)]
mod slip_tests;

#[cfg(test)]
mod templates_tests;
#[cfg(test)]
#[path = "workspace/versions_tests.rs"]
mod versions_tests;
