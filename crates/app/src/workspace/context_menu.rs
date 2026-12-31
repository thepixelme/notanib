//! The menu that a right-click opens where there is something to write in.
//! `commands` is the whole of what is in it: a new command is one more line
//! there, and everything under that works for any list. The menu under the plus
//! is one of them, with more room for its names.

use super::sidebar::{menu_shadow, stepped};
use super::*;
use crate::config::Pasting;
use crate::editor::*;
use crate::icons::{self, icon};
use gpui::{
    HighlightStyle, KeyDownEvent, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point,
    ScrollHandle, StyledText, UnderlineStyle, deferred,
};
use notanib_core::format::Block;
use notanib_core::links::Goes;
use notanib_core::markdown::Kind;

/// How a menu is built, in points.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Build {
    pub(super) wide: f32,
    pub(super) row: f32,
    /// The room a line between two groups takes.
    pub(super) line: f32,
    /// Around the rows, the border with it.
    pub(super) edge: f32,
}

/// Room for the longest name with its shortcut, which is words on other systems.
const SMALL: Build = Build {
    wide: if cfg!(target_os = "macos") {
        236.
    } else {
        290.
    },
    row: 28.,
    line: 9.,
    edge: 6.,
};
/// The names in it are the writer's own, in the face they write in.
const LARGE: Build = Build {
    wide: 290.,
    row: 36.,
    line: 11.,
    edge: 7.,
};
/// One of the menus of the window. It is as wide as its names need.
pub(super) const OF_WINDOW: Build = Build {
    wide: 248.,
    row: 28.,
    line: 11.,
    edge: 6.,
};
/// What a menu keeps from the edges of the window.
const APART: f32 = 8.;
/// How much of the menu it belongs to a second one covers.
const OVER: f32 = 4.;
/// The pointer rests on a row this long before its menu opens, and longer when
/// another is open, for it may only be crossing the row on its way there.
const REST: Duration = Duration::from_millis(60);
const CROSSING: Duration = Duration::from_millis(220);

pub(super) enum Command {
    Do {
        name: SharedString,
        action: Box<dyn Action>,
        /// The words have it already. None if it isn't something to have.
        on: Option<bool>,
        off: bool,
        /// Where in the name the letter is that chooses it.
        letter: Option<usize>,
    },
    /// A menu of its own, and the letter that opens it.
    Under(SharedString, Rc<[Command]>, Option<usize>),
    Line,
    /// What the ones after it are about.
    Head(&'static str),
}

pub(super) fn command(name: impl Into<SharedString>, action: impl Action) -> Command {
    Command::Do {
        name: name.into(),
        action: Box::new(action),
        on: None,
        off: false,
        letter: None,
    }
}

impl Clone for Command {
    fn clone(&self) -> Self {
        match self {
            Self::Do {
                name,
                action,
                on,
                off,
                letter,
            } => Self::Do {
                name: name.clone(),
                action: action.boxed_clone(),
                on: *on,
                off: *off,
                letter: *letter,
            },
            Self::Under(name, commands, letter) => {
                Self::Under(name.clone(), Rc::clone(commands), *letter)
            }
            Self::Line => Self::Line,
            Self::Head(says) => Self::Head(says),
        }
    }
}

fn under(name: &'static str, commands: Vec<Command>) -> Command {
    Command::Under(name.into(), commands.into(), None)
}

impl Command {
    pub(super) fn ticked(mut self, now: bool) -> Self {
        if let Self::Do { on, .. } = &mut self {
            *on = Some(now);
        }
        self
    }

    fn only_if(self, possible: bool) -> Option<Self> {
        possible.then_some(self)
    }

    /// It can be seen, and not chosen.
    pub(super) fn dimmed_if(mut self, dimmed: bool) -> Self {
        if let Self::Do { off, .. } = &mut self {
            *off = dimmed;
        }
        self
    }

    pub(super) fn name(&self) -> Option<&SharedString> {
        match self {
            Self::Do { name, .. } | Self::Under(name, ..) => Some(name),
            Self::Line | Self::Head(_) => None,
        }
    }

    fn letter(&self) -> Option<usize> {
        match self {
            Self::Do { letter, .. } | Self::Under(_, _, letter) => *letter,
            Self::Line | Self::Head(_) => None,
        }
    }

    /// Whether this letter chooses it.
    fn is_for(&self, typed: &str) -> bool {
        let of = |name: &SharedString| {
            let letter = name[self.letter()?..].chars().next()?;
            Some(letter.to_lowercase().eq(typed.chars()))
        };
        self.name().and_then(of).unwrap_or(false)
    }

    /// The shortcut beside it.
    pub(super) fn keys(&self, cx: &App) -> String {
        match self {
            Self::Do { action, .. } => match action.as_any().downcast_ref::<ForNote>() {
                Some(ForNote { what, .. }) => what.keys().to_owned(),
                None => shortcuts::hint(&**action, cx),
            },
            _ => String::new(),
        }
    }

    pub(super) fn can_be_chosen(&self) -> bool {
        !matches!(
            self,
            Self::Line | Self::Head(_) | Self::Do { off: true, .. }
        )
    }

    fn height(&self, build: Build) -> f32 {
        match self {
            Self::Line => build.line,
            Self::Head(_) => build.row - 2.,
            _ => build.row,
        }
    }
}

impl What {
    /// What does the same in the list.
    fn keys(self) -> &'static str {
        let mac = cfg!(target_os = "macos");
        match self {
            Self::Open if mac => "\u{21a9}",
            Self::Open => "Enter",
            Self::Beside if mac => "\u{2318}\u{21a9}",
            Self::Beside => "Ctrl+Enter",
            _ => "",
        }
    }
}

/// What the menu is for.
struct On {
    /// It is a note, not one of the small fields.
    note: bool,
    /// Its Markdown shows.
    source: bool,
    words: bool,
    can_find: bool,
    pasting: Pasting,
    /// There are two pages.
    two: bool,
    /// It is a template already.
    template: bool,
    styles: Styles,
    /// It is a link, and one to a note.
    link: Option<bool>,
}

/// Every command, in its place. Lines with nothing on one side of them go.
fn commands(on: &On) -> Vec<Command> {
    let block = |name: &'static str, action: Box<dyn Action>, block| Command::Do {
        name: name.into(),
        action,
        on: Some(match block {
            Block::Quote => on.styles.quote,
            Block::Text => on.styles.block == Block::Text && !on.styles.quote,
            block => on.styles.block == block,
        }),
        off: false,
        letter: None,
    };
    let has = |kind| on.styles.kinds.contains(&kind);
    let written = on.note && on.words;
    let all = [
        command("Open", OpenLink).only_if(on.link.is_some()),
        command("Open Beside", OpenLinkBeside).only_if(on.link == Some(true)),
        Some(Command::Line),
        command("Remove Link", RemoveLink).only_if(on.link.is_some()),
        Some(Command::Line),
        command("Cut", Cut).only_if(on.words),
        command("Copy", Copy).only_if(on.words),
        command("Paste", Paste).only_if(true),
        command(on.pasting.other().name(), PasteOther).only_if(on.note && !on.source),
        command("Select All", SelectAll).only_if(!on.words || !on.note),
        Some(Command::Line),
        under(
            "Format",
            vec![
                command("Bold", Bold).ticked(has(Kind::Strong)),
                command("Italic", Italic).ticked(has(Kind::Emphasis)),
                command("Underline", Underline).ticked(has(Kind::Underline)),
                command("Strikethrough", Strikethrough).ticked(has(Kind::Strike)),
                command("Highlight", Highlight).ticked(has(Kind::Highlight)),
                command("Code", InlineCode).ticked(has(Kind::Code)),
            ],
        )
        .only_if(written),
        // A table has neither headings nor lists in it.
        under(
            "Paragraph",
            vec![
                block("Text", Box::new(PlainText), Block::Text),
                block("Title", Box::new(Heading1), Block::Heading(1)),
                block("Heading", Box::new(Heading2), Block::Heading(2)),
                block("Subheading", Box::new(Heading3), Block::Heading(3)),
                block("Bulleted List", Box::new(BulletedList), Block::Bullets),
                block("Numbered List", Box::new(NumberedList), Block::Numbers),
                block("Task List", Box::new(TaskList), Block::Tasks),
                block("Quote", Box::new(Quote), Block::Quote),
            ],
        )
        .only_if(written && !on.styles.table),
        command("Link\u{2026}", EditLink).only_if(written),
        under(
            "Insert",
            vec![
                command("Picture\u{2026}", InsertPicture),
                command("Table", InsertTable),
                command("Line", InsertLine),
                command("Footnote", InsertFootnote),
                command("Date", InsertDate),
            ],
        )
        .only_if(on.note && !on.words),
        Some(Command::Line),
        under(
            "Change Case",
            vec![
                command("UPPERCASE", Uppercase),
                command("lowercase", Lowercase),
                command("Capitalize", Capitalize),
            ],
        )
        .only_if(written),
        command("Find Selected Words", FindSelection)
            .dimmed_if(!on.can_find)
            .only_if(written),
        Some(Command::Line),
        command("Open a Note Beside\u{2026}", TwoPages).only_if(on.note && !on.words && !on.two),
        command("Save as Template", SaveAsTemplate).only_if(on.note && !on.words && !on.template),
    ];
    let mut kept: Vec<Command> = Vec::new();
    for command in all.into_iter().flatten() {
        let line = matches!(command, Command::Line);
        if !line || kept.last().is_some_and(|last| last.can_be_chosen()) {
            kept.push(command);
        }
    }
    while matches!(kept.last(), Some(Command::Line)) {
        kept.pop();
    }
    kept
}

/// The menu while it is open.
#[derive(Clone)]
pub(super) struct ContextMenu {
    /// What it is about, unless that is a row of the list.
    editor: Option<Entity<Editor>>,
    /// The keyboard goes back there.
    back: Option<gpui::WeakFocusHandle>,
    commands: Rc<[Command]>,
    build: Build,
    /// It is the one of the line under the tabs.
    line: bool,
    /// It is one of the window's.
    of_window: bool,
    /// Where the mouse was pressed.
    spot: Point<Pixels>,
    /// In a low window it scrolls, and so does the one inside it.
    scroll: [ScrollHandle; 2],
    /// The row that the pointer or the keyboard is on.
    at: Option<usize>,
    /// The row whose own menu is open, and the row in that.
    open: Option<usize>,
    inner: Option<usize>,
}

impl ContextMenu {
    #[cfg(test)]
    pub(super) fn names(&self) -> Vec<SharedString> {
        self.commands
            .iter()
            .map(|it| it.name().cloned().unwrap_or("-".into()))
            .collect()
    }

    fn place(&self, view: gpui::Size<Pixels>) -> Place {
        if self.of_window {
            place_of_window(self.spot, self.build, view)
        } else {
            place(self.spot, &self.commands, self.build, view)
        }
    }

    /// The highest it can be.
    fn room(&self, view: gpui::Size<Pixels>) -> f32 {
        let above = if self.of_window {
            f32::from(self.spot.y)
        } else {
            APART
        };
        f32::from(view.height) - above - APART
    }

    fn let_go(&self, cx: &mut App) {
        if let Some(editor) = &self.editor {
            editor.update(cx, |editor, cx| editor.hold(false, cx));
        }
    }

    fn under(&self, row: usize) -> Option<&Rc<[Command]>> {
        match self.commands.get(row)? {
            Command::Under(_, commands, _) => Some(commands),
            _ => None,
        }
    }

    /// What the keyboard goes up and down in, and where it is there.
    fn here(&mut self) -> (Rc<[Command]>, &mut Option<usize>) {
        if self.inner.is_some()
            && let Some(commands) = self.open.and_then(|open| self.under(open)).cloned()
        {
            return (commands, &mut self.inner);
        }
        (Rc::clone(&self.commands), &mut self.at)
    }
}

/// The menu, and the menus that open from its rows, as they come and go.
#[derive(Default)]
pub(super) struct ContextMenus {
    pub(super) now: Option<ContextMenu>,
    whole: There<ContextMenu>,
    /// One for each row.
    unders: Vec<There<ContextMenu>>,
    /// The one before, if another was opened over it.
    before: There<ContextMenu>,
    /// Waits for the pointer to rest.
    resting: Option<Task<()>>,
}

impl ContextMenus {
    /// The row that is chosen has a menu that isn't open yet.
    pub(super) fn goes_in(&self) -> bool {
        let into = |menu: &ContextMenu| {
            let at = menu.at.or(menu.open).and_then(|at| menu.under(at));
            menu.inner.is_none() && at.is_some()
        };
        self.now.as_ref().is_some_and(into)
    }

    pub(super) fn is_inside(&self) -> bool {
        self.now.as_ref().is_some_and(|menu| menu.inner.is_some())
    }
}

/// One of the window's menus, before it is open.
pub(super) struct OfWindow {
    pub(super) commands: Vec<Command>,
    pub(super) back: Option<gpui::WeakFocusHandle>,
    pub(super) spot: Point<Pixels>,
    pub(super) build: Build,
    /// The keyboard starts on the first command.
    pub(super) first: bool,
    /// None was open before it.
    pub(super) comes: bool,
}

/// A size and a place in the window, in its own points.
#[derive(Clone, Copy)]
struct Place {
    left: f32,
    top: f32,
    /// Which way it opens, from where the pointer or the other menu is.
    from: (f32, f32),
}

impl Place {
    /// The same place, from something that begins that far down.
    fn under(self, top: f32) -> Self {
        Self {
            top: self.top - top,
            ..self
        }
    }
}

fn height(commands: &[Command], build: Build) -> f32 {
    let rows = commands.iter().map(|it| it.height(build));
    rows.sum::<f32>() + 2. * build.edge
}

/// Below and right of the pointer, or on the other side where there is no room.
fn place(
    spot: Point<Pixels>,
    commands: &[Command],
    build: Build,
    view: gpui::Size<Pixels>,
) -> Place {
    let fit = |at: f32, long: f32, room: f32| {
        if at + long <= room - APART {
            (at, -1.)
        } else if at - long >= APART {
            (at - long, 1.)
        } else {
            ((room - APART - long).max(APART), 0.)
        }
    };
    let (left, _) = fit(spot.x.into(), build.wide, view.width.into());
    let high = height(commands, build).min(f32::from(view.height) - 2. * APART);
    let (top, down) = fit(spot.y.into(), high, view.height.into());
    Place {
        left,
        top,
        from: (0., down),
    }
}

/// Under its word in the top row, or as near as there is room.
fn place_of_window(spot: Point<Pixels>, build: Build, view: gpui::Size<Pixels>) -> Place {
    const APART: f32 = 6.;
    let most = f32::from(view.width) - build.wide - APART;
    Place {
        left: f32::from(spot.x).min(most).max(APART),
        top: spot.y.into(),
        from: (0., -1.),
    }
}

/// Beside the row it belongs to, which may have been scrolled.
fn place_under(
    main: Place,
    menu: &ContextMenu,
    row: usize,
    inside: &[Command],
    build: Build,
    view: gpui::Size<Pixels>,
) -> Place {
    let commands = &menu.commands;
    let wide = build.wide;
    let (width, tall) = (f32::from(view.width), f32::from(view.height));
    let (right, left) = (main.left + menu.build.wide - OVER, main.left - wide + OVER);
    let (left, from) = if right + wide <= width - APART {
        (right, -1.)
    } else if left >= APART {
        (left, 1.)
    } else {
        ((width - APART - wide).max(APART), -1.)
    };
    let above: f32 = commands[..row].iter().map(|it| it.height(build)).sum();
    let scrolled = f32::from(menu.scroll[0].offset().y);
    let lowest = tall - APART - height(inside, build);
    Place {
        left,
        top: (main.top + above + scrolled).min(lowest).max(APART),
        from: (from, 0.),
    }
}

impl Workspace {
    pub(super) fn show_context_menu(
        &mut self,
        asked: &ShowContextMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(editor) = asked.editor.upgrade() else {
            return;
        };
        self.tools = None;
        if let Some((back, delete)) = self.point_at_passage(&editor, cx) {
            return self.show_passage_menu(editor, back, delete, asked.position, window, cx);
        }
        let two = self.state.open.is_two();
        let template = self
            .notes_shown()
            .find(|note| note.editors().any(|it| *it == editor))
            .is_some_and(|note| self.is_template(&note.path));
        let commands = editor.update(cx, |editor, cx| {
            editor.hold(true, cx);
            let styles = editor.styles();
            commands(&On {
                note: editor.is_note(),
                source: !editor.is_formatted(),
                words: styles.selected,
                can_find: editor.selected_words().is_some(),
                pasting: self.settings.paste,
                two,
                template,
                styles,
                link: editor
                    .link_here()
                    .map(|link| editor.goes(&link) != Goes::Elsewhere),
            })
        });
        let back = editor.focus_handle(cx).downgrade();
        self.open_context_menu(
            commands,
            Some(editor),
            Some(back),
            asked.position,
            window,
            cx,
        );
    }

    /// The menu of an earlier version, where nothing can be written.
    fn show_passage_menu(
        &mut self,
        editor: Entity<Editor>,
        back: bool,
        delete: bool,
        spot: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let words = editor.update(cx, |editor, cx| {
            editor.hold(true, cx);
            !editor.selected().is_empty()
        });
        let mut commands = Vec::new();
        commands.extend(command("Copy", Copy).only_if(words));
        commands.extend(command("Select All", SelectAll).only_if(!words));
        commands.extend(command("Restore This Paragraph", RestorePassage).only_if(back));
        if delete {
            commands.push(Command::Line);
            commands.push(command(
                "Delete Passage from History\u{2026}",
                DeletePassage,
            ));
        }
        let focus = editor.focus_handle(cx).downgrade();
        self.open_context_menu(commands, Some(editor), Some(focus), spot, window, cx);
    }

    /// What else can be done with the versions: `one` is on the page, and there
    /// are `any`.
    pub(super) fn show_versions_menu(
        &mut self,
        one: bool,
        any: bool,
        spot: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let by_key = window.last_input_was_keyboard();
        let commands = vec![
            command("Delete This Version\u{2026}", DeleteVersion).dimmed_if(!one),
            command("Delete This Note\u{2019}s History\u{2026}", DeleteVersions).dimmed_if(!any),
            Command::Line,
            command("Version History Settings\u{2026}", ShowVersionSettings),
        ];
        let first = commands.iter().position(Command::can_be_chosen);
        let back = window.focused(cx).map(|focus| focus.downgrade());
        self.open_context_menu(commands, None, back, spot, window, cx);
        if let Some(menu) = &mut self.context.now {
            menu.at = first.filter(|_| by_key);
        }
    }

    /// The menu of a note in the list.
    pub(super) fn show_note_menu(
        &mut self,
        note: &Path,
        spot: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.finish_renaming(window, cx);
        let of = |name: &'static str, what| {
            let note = note.to_owned();
            command(name, ForNote { note, what })
        };
        let marked = self.state.bookmarks.iter().any(|marked| marked == note);
        let mut commands = vec![
            of("Open", What::Open),
            of("Open Beside", What::Beside),
            of("Open in New Tab", What::Tab),
            Command::Line,
            of("Bookmark", What::Bookmark).ticked(marked),
            of("Rename\u{2026}", What::Rename),
            of("Version History", What::Versions),
        ];
        if !self.is_template(note) {
            commands.push(of("Save as Template", What::Template));
        }
        commands.push(of("Export as PDF\u{2026}", What::Export));
        commands.push(of(crate::commands::THROW, What::Trash));
        let back = window.focused(cx).map(|focus| focus.downgrade());
        self.open_context_menu(commands, None, back, spot, window, cx);
    }

    /// What there is to start: a blank note, or one from a template.
    pub(super) fn show_new_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(plus) = self.plus.get() else { return };
        self.finish_renaming(window, cx);
        let by_key = window.last_input_was_keyboard();
        let mut commands = vec![
            command("Blank Note", NewNote),
            command("Choose a Template\u{2026}", NewFromTemplate),
            Command::Line,
        ];
        // Any more are a step away, where they can be seen.
        const MOST: usize = 8;
        for sheet in self.sheets.iter().take(MOST) {
            let template = sheet.template.clone();
            commands.push(command(template.name.clone(), StartFrom { template }));
        }
        if !self.sheets.is_empty() {
            commands.push(Command::Line);
        }
        commands.push(command("Manage Templates\u{2026}", EditTemplate));
        let back = window.focused(cx).map(|focus| focus.downgrade());
        let spot = plus.bottom_left() + gpui::point(px(-4.), px(4.));
        self.open_context_menu(commands, None, back, spot, window, cx);
        if let Some(menu) = &mut self.context.now {
            menu.build = LARGE;
            menu.at = by_key.then_some(0);
        }
    }

    pub(super) fn open_line_menu(
        &mut self,
        commands: Vec<Command>,
        spot: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let first = commands.iter().position(Command::can_be_chosen);
        let by_key = window.last_input_was_keyboard();
        let back = window.focused(cx).map(|focus| focus.downgrade());
        self.open_context_menu(commands, None, back, spot, window, cx);
        if let Some(menu) = &mut self.context.now {
            menu.line = true;
            menu.at = first.filter(|_| by_key);
        }
    }

    pub(super) fn line_menu_is_open(&self) -> bool {
        self.context.now.as_ref().is_some_and(|menu| menu.line)
    }

    /// The menu under the plus is open.
    pub(super) fn new_menu_is_open(&self) -> bool {
        let menu = self.context.now.as_ref();
        menu.is_some_and(|menu| menu.build == LARGE)
    }

    pub(super) fn open_context_menu(
        &mut self,
        commands: Vec<Command>,
        editor: Option<Entity<Editor>>,
        back: Option<gpui::WeakFocusHandle>,
        spot: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let menus = &mut self.context;
        menus.before = std::mem::take(&mut menus.whole);
        menus.resting = None;
        menus.unders.clear();
        menus.unders.resize_with(commands.len(), There::default);
        menus.now = Some(ContextMenu {
            editor,
            back,
            commands: commands.into(),
            build: SMALL,
            line: false,
            of_window: false,
            spot,
            scroll: Default::default(),
            at: None,
            open: None,
            inner: None,
        });
        window.focus(&self.menu_focus.clone(), cx);
        cx.notify();
    }

    /// One of the window's own, under its name in the top row.
    pub(super) fn open_window_menu(
        &mut self,
        menu: OfWindow,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let OfWindow {
            commands,
            back,
            spot,
            build,
            first,
            comes,
        } = menu;
        let first = commands
            .iter()
            .position(Command::can_be_chosen)
            .filter(|_| first);
        self.open_context_menu(commands, None, back, spot, window, cx);
        let menus = &mut self.context;
        if let Some(menu) = &mut menus.now {
            menu.of_window = true;
            menu.build = build;
            menu.at = first;
            // From one to the next there is nothing to wait for.
            menus.before = There::default();
            if !comes {
                menus.whole = There::from_the_start(menu.clone());
            }
        }
    }

    pub(super) fn do_for_note(
        &mut self,
        asked: &ForNote,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let note = &asked.note;
        match asked.what {
            What::Open => self.open_at(note, Spot::Here, true, window, cx),
            What::Beside => self.open_at(note, Spot::Beside, true, window, cx),
            What::Tab => self.open_at(note, Spot::Tab, true, window, cx),
            What::Bookmark => self.mark(note.clone(), cx),
            What::Template => self.save_note_as_template(note.clone(), cx),
            What::Rename => self.start_renaming(note.clone(), window, cx),
            What::Versions => self.show_versions(note, window, cx),
            What::Export => self.export(note.clone(), window, cx),
            What::Trash => self.throw(note, window, cx),
        }
    }

    /// Closes it and gives the keyboard back to where it was opened.
    pub(super) fn close_context_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.context.resting = None;
        let words = self.window_menus.close();
        if let Some(menu) = self.context.now.take() {
            menu.let_go(cx);
            let back = menu.back.as_ref().and_then(|back| back.upgrade());
            match back {
                Some(back) => window.focus(&back, cx),
                None => self.focus_note(window, cx),
            }
            cx.notify();
        } else if let Some(back) = words {
            match back.and_then(|back| back.upgrade()) {
                Some(back) => window.focus(&back, cx),
                None => self.focus_note(window, cx),
            }
            cx.notify();
        }
    }

    /// Lets go of it when the keyboard has gone somewhere else, as it does when
    /// a shortcut opens something.
    pub(super) fn keep_context_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is_open = self.context.now.is_some() || self.window_menus.is_open();
        if !is_open || self.menu_focus.is_focused(window) {
            return;
        }
        self.context.resting = None;
        self.window_menus.close();
        if let Some(menu) = self.context.now.take() {
            menu.let_go(cx);
        }
        let named = self.renaming.as_ref().map(|it| it.editor.focus_handle(cx));
        if named.is_some_and(|named| !named.is_focused(window)) {
            let to = window.focused(cx);
            self.finish_renaming(window, cx);
            if let Some(to) = to {
                window.focus(&to, cx);
            }
        }
    }

    // The keyboard.

    pub(super) fn step_context_menu(&mut self, by: isize, cx: &mut Context<Self>) {
        self.context.resting = None;
        let Some(menu) = &mut self.context.now else {
            return;
        };
        let (commands, at) = menu.here();
        let can: Vec<usize> = (0..commands.len())
            .filter(|row| commands[*row].can_be_chosen())
            .collect();
        let from = at.and_then(|at| can.iter().position(|row| *row == at));
        *at = can.get(stepped(from, by, can.len())).copied();
        let to = *at;
        let inside = usize::from(menu.inner.is_some());
        if let Some(to) = to {
            menu.scroll[inside].scroll_to_item(to);
        }
        if menu.inner.is_none() && menu.open != menu.at {
            menu.open = None;
        }
        cx.notify();
    }

    /// Into the menu of the row, with the keyboard on its first command.
    pub(super) fn enter_context_menu(&mut self, cx: &mut Context<Self>) {
        self.context.resting = None;
        if let Some(menu) = &mut self.context.now
            && menu.inner.is_none()
            && let Some(at) = menu.at.or(menu.open)
            && menu.under(at).is_some()
        {
            menu.at = Some(at);
            menu.open = Some(at);
            menu.inner = Some(0);
            cx.notify();
        }
    }

    pub(super) fn leave_context_menu(&mut self, cx: &mut Context<Self>) {
        self.context.resting = None;
        if let Some(menu) = &mut self.context.now
            && let Some(open) = menu.open.take()
        {
            menu.at = Some(open);
            menu.inner = None;
            cx.notify();
        }
    }

    pub(super) fn choose_context(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = &mut self.context.now else {
            return;
        };
        let (commands, at) = menu.here();
        if let Some(at) = *at {
            self.choose_command(&commands, at, window, cx);
        }
    }

    /// A letter goes to the next command that starts with it.
    fn type_in_context_menu(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let keys = &event.keystroke;
        let typed = keys.key_char.as_deref().unwrap_or("").to_lowercase();
        if keys.modifiers.platform || keys.modifiers.control || typed.trim().is_empty() {
            return;
        }
        let Some(menu) = &mut self.context.now else {
            return;
        };
        let of_window = menu.of_window;
        let (commands, at) = menu.here();
        if of_window {
            // There a letter does what it is under. One that is there twice goes
            // from one to the other.
            let is_it = |row: &usize| {
                let command = &commands[*row];
                command.is_for(&typed) && command.can_be_chosen()
            };
            let rows: Vec<usize> = (0..commands.len()).filter(is_it).collect();
            if let [row] = rows[..] {
                self.choose_command(&commands, row, window, cx);
            } else if let Some(first) = rows.first() {
                let next = rows.iter().find(|row| Some(**row) > *at);
                *at = Some(*next.unwrap_or(first));
                cx.notify();
            }
            return;
        }
        let count = commands.len();
        let after = at.map_or(0, |at| at + 1);
        let starts = |row: &usize| {
            let name = commands[*row].name().map(|name| name.to_lowercase());
            let name = name.unwrap_or_default();
            commands[*row].can_be_chosen() && name.starts_with(&typed)
        };
        let next = (after..after + count).map(|row| row % count).find(starts);
        if let Some(to) = next {
            *at = next;
            menu.scroll[usize::from(menu.inner.is_some())].scroll_to_item(to);
            if menu.inner.is_none() && menu.open != menu.at {
                menu.open = None;
            }
            cx.notify();
        }
    }

    /// Does it where the menu was opened, or opens the menu it stands for.
    fn choose_command(
        &mut self,
        commands: &Rc<[Command]>,
        row: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match &commands[row] {
            Command::Do {
                action, off: false, ..
            } => {
                self.close_context_menu(window, cx);
                window.dispatch_action(action.boxed_clone(), cx);
            }
            Command::Under(..) => {
                self.context.resting = None;
                if let Some(menu) = &mut self.context.now {
                    menu.at = Some(row);
                    // Return goes into it, as an arrow does.
                    menu.inner = window.last_input_was_keyboard().then_some(0);
                    menu.open = Some(row);
                }
                cx.notify();
            }
            _ => {}
        }
    }

    // The pointer.

    /// It came onto a row, or left it.
    fn point_at(&mut self, inside: bool, row: usize, on: bool, cx: &mut Context<Self>) {
        let Some(menu) = &mut self.context.now else {
            return;
        };
        cx.notify();
        if inside {
            if on {
                self.context.resting = None;
                menu.at = menu.open;
                menu.inner = Some(row);
            } else if menu.inner == Some(row) {
                menu.inner = None;
            }
            return;
        }
        if !on {
            if menu.at == Some(row) && menu.inner.is_none() {
                menu.at = None;
                self.context.resting = None;
            }
            return;
        }
        menu.at = Some(row);
        menu.inner = None;
        if menu.open == Some(row) {
            self.context.resting = None;
            return;
        }
        let opens = menu.under(row).map(|_| row);
        if menu.open == opens {
            self.context.resting = None;
            return;
        }
        let rest = if menu.open.is_some() { CROSSING } else { REST };
        self.context.resting = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(rest).await;
            this.update(cx, |this, cx| {
                if let Some(menu) = &mut this.context.now {
                    menu.open = opens;
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    /// The mouse was pressed beside the menu. That closes it and does nothing
    /// else, except that a right-click in the note opens it there.
    fn pressed_beside(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_context_menu(window, cx);
        window.prevent_default();
        cx.stop_propagation();
        if event.button == MouseButton::Right && self.finder.is_none() {
            let editors: Vec<_> = self.editors_to_press();
            for editor in editors {
                editor.update(cx, |editor, cx| {
                    if editor.is_over(event.position) {
                        editor.press_right(event.position, window, cx);
                    }
                });
            }
        }
    }

    // Drawing.

    pub(super) fn context_menu(
        &mut self,
        theme: Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let menus = &mut self.context;
        let view = window.viewport_size();
        let now = menus.now.clone();
        let before = menus.before.follow(None, motion::MENU, window, cx);
        let whole = menus.whole.follow(now.clone(), motion::MENU, window, cx);
        let mut unders = Vec::new();
        for (row, there) in menus.unders.iter_mut().enumerate() {
            let open = now.clone().filter(|menu| menu.open == Some(row));
            let seen = there.follow(open, motion::MENU, window, cx);
            unders.extend(seen.map(|seen| (row, seen)));
        }
        let live = now.is_some();
        let of_window = now.as_ref().is_some_and(|menu| menu.of_window);
        // The words of the window's menus stay within reach, above the ground.
        let ground_top = if of_window { title_bar::HEIGHT } else { 0. };
        let by_letter = self.window_menus.by_letter();
        let mut panels = Vec::new();
        for (id, seen) in [("menu-before", before), ("menu", whole)] {
            let Some((menu, part, live)) = seen else {
                continue;
            };
            let panel = Panel {
                id: id.into(),
                commands: Rc::clone(&menu.commands),
                build: menu.build,
                scroll: menu.scroll[0].clone(),
                room: menu.room(view),
                line: menu.line,
                of_window: menu.of_window,
                by_letter: by_letter && menu.of_window,
                inside: false,
                at: menu.at.or(menu.open),
                open: menu.open,
                place: menu.place(view).under(ground_top),
                part,
                live,
            };
            panels.push(menu_panel(panel, theme, cx));
        }
        for (row, (menu, part, live)) in unders {
            let Some(inside) = menu.under(row).cloned() else {
                continue;
            };
            let main = menu.place(view);
            let build = if menu.of_window {
                menu_bar::as_wide(&inside, 190., window, cx)
            } else {
                menu.build
            };
            let panel = Panel {
                id: menu.commands[row].name().cloned().unwrap_or_default(),
                build,
                scroll: menu.scroll[1].clone(),
                room: f32::from(view.height) - 2. * APART,
                line: false,
                of_window: menu.of_window,
                by_letter: by_letter && menu.of_window,
                place: place_under(main, &menu, row, &inside, build, view).under(ground_top),
                commands: inside,
                inside: true,
                at: menu.inner,
                open: None,
                part,
                live,
            };
            panels.push(menu_panel(panel, theme, cx));
        }
        if panels.is_empty() {
            return None;
        }
        // Over everything, so that nothing else has the pointer meanwhile.
        let ground = div()
            .id("context-menu")
            .absolute()
            .top(px(ground_top))
            .left_0()
            .right_0()
            .bottom_0()
            .when(of_window, |el| Self::window_menu_keys(el, cx))
            .when(live, |el| {
                el.key_context("Menu")
                    .track_focus(&self.menu_focus)
                    .occlude()
                    .cursor_default()
                    .on_key_down(cx.listener(|this, event, window, cx| {
                        this.type_in_context_menu(event, window, cx);
                    }))
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::pressed_beside))
                    .on_mouse_down(MouseButton::Right, cx.listener(Self::pressed_beside))
            })
            .text_size(px(13.))
            .line_height(px(20.))
            .text_color(theme.ink)
            .whitespace_nowrap()
            .children(panels);
        Some(deferred(ground).with_priority(1).into_any_element())
    }
}

/// A name with a line under the letter that chooses it.
pub(super) fn underlined(name: SharedString, letter: usize) -> StyledText {
    let after = name[letter..].chars().next().map_or(0, char::len_utf8);
    let line = HighlightStyle {
        underline: Some(UnderlineStyle {
            thickness: px(1.),
            ..UnderlineStyle::default()
        }),
        ..HighlightStyle::default()
    };
    StyledText::new(name).with_highlights([(letter..letter + after, line)])
}

/// One menu as it is drawn.
struct Panel {
    id: SharedString,
    commands: Rc<[Command]>,
    build: Build,
    scroll: ScrollHandle,
    /// The highest it can be.
    room: f32,
    line: bool,
    of_window: bool,
    /// The letters that choose something are underlined.
    by_letter: bool,
    /// It belongs to a row of another.
    inside: bool,
    at: Option<usize>,
    open: Option<usize>,
    place: Place,
    part: f32,
    live: bool,
}

fn menu_panel(panel: Panel, theme: Theme, cx: &mut Context<Workspace>) -> AnyElement {
    let Panel {
        id,
        commands,
        build,
        scroll,
        room,
        line,
        of_window,
        by_letter,
        inside,
        at,
        open,
        place,
        part,
        live,
    } = panel;
    let large = build == LARGE;
    let ticks = |command: &Command| matches!(command, Command::Do { on: Some(_), .. });
    let ticks = of_window || commands.iter().any(ticks);
    let (round, warm, mark) = if of_window {
        (4., theme.hover, theme.accent)
    } else {
        (6., theme.selection, theme.ink)
    };
    let count = commands.iter().filter(|it| it.name().is_some()).count();
    let mut number = 0;
    let rows = commands.iter().enumerate().map(|(row, command)| {
        if let Command::Head(says) = command {
            let head = div().flex().flex_none().items_center();
            let head = head.h(px(build.row - 2.)).px(px(10.)).text_size(px(12.));
            return head.text_color(theme.soft).child(*says).into_any_element();
        }
        let Some(name) = command.name().cloned() else {
            let line = div()
                .flex_none()
                .my(px((build.line - 1.) / 2.))
                .mx(px(if of_window { 9. } else { 8. }))
                .h(px(1.));
            return line.bg(theme.line).into_any_element();
        };
        number += 1;
        let (on, off, more) = match command {
            Command::Do { on, off, .. } => (*on, *off, false),
            _ => (None, false, true),
        };
        let held = at == Some(row) && !off;
        let keys = command.keys(cx);
        let says = match command.letter().filter(|_| by_letter) {
            Some(letter) => underlined(name.clone(), letter).into_any_element(),
            None => name.clone().into_any_element(),
        };
        let (all, all_up) = (Rc::clone(&commands), Rc::clone(&commands));
        div()
            .id((name.clone(), row))
            .role(Role::MenuItem)
            .aria_label(if large && !keys.is_empty() {
                format!("{name}, {keys}").into()
            } else {
                name.clone()
            })
            .aria_position_in_set(number)
            .aria_size_of_set(count)
            .when_some(on, |el, on| el.aria_toggled(on.into()))
            .when(more, |el| el.aria_expanded(open == Some(row)))
            .when(held, |el| el.aria_active_descendant())
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .h(px(build.row))
            .px(px(10.))
            .when(of_window, |el| el.pl(px(8.)))
            .rounded(px(round))
            .child(glow(warm, round, 0.).only(held))
            .when(ticks, |el| {
                let tick = div().flex_none().w(px(22.));
                let on = on == Some(true);
                el.child(tick.when(on, |el| el.child(icon(&icons::CHECK, mark))))
            })
            .child(div().flex_1().min_w_0().truncate().child(says))
            .when(!keys.is_empty(), |el| {
                let color = if off { theme.faint } else { theme.soft };
                let keys = div().flex_none().text_color(color).child(keys);
                el.child(keys.when(large, |el| {
                    let el = el.pl(px(24.)).text_size(px(13.));
                    el.font_family(crate::fonts::INTERFACE)
                }))
            })
            .when(more, |el| el.child(icon(&icons::RIGHT, theme.soft)))
            .when(off, |el| el.text_color(theme.faint))
            .on_hover(cx.listener(move |this, on: &bool, _, cx| {
                this.point_at(inside, row, *on, cx);
            }))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.choose_command(&all, row, window, cx);
            }))
            // Held down on the way here, the button chooses as it is let go.
            .on_mouse_up(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseUpEvent, window, cx| {
                    let menu = this.context.now.as_ref();
                    let came = |menu: &ContextMenu| {
                        let far = event.position - menu.spot;
                        far.x.abs() > px(4.) || far.y.abs() > px(4.)
                    };
                    if menu.is_some_and(came) {
                        this.choose_command(&all_up, row, window, cx);
                    }
                }),
            )
            .into_any_element()
    });
    let rows = rows.collect::<Vec<_>>();
    // It opens a little way out of what it comes from.
    let step = 6. * (1. - part);
    let el = div()
        .id(id.clone())
        .role(Role::Menu)
        .aria_label(match (inside, large) {
            (true, _) => id,
            (_, true) => "Start a note".into(),
            _ if line => "List".into(),
            _ if of_window => "Menu".into(),
            _ => "Commands".into(),
        })
        .occlude()
        .absolute()
        .left(px(place.left + place.from.0 * step))
        .top(px(place.top + place.from.1 * step))
        .w(px(build.wide))
        .when(part < 1., |el| el.opacity(solid(part, live)))
        .flex()
        .flex_col()
        .max_h(px(room))
        .overflow_y_scroll()
        .track_scroll(&scroll)
        .p(px(build.edge - 1.))
        .when(large, |el| {
            let el = el.font(Typography::get(cx).text);
            el.text_size(px(16.)).line_height(px(24.))
        })
        .bg(theme.paper)
        .border_1()
        .border_color(theme.edge.unwrap_or(theme.line))
        .rounded(px(8.))
        .shadow(vec![menu_shadow()])
        .children(rows);
    unless(live, el)
}
