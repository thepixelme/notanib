//! The menus of the window on Windows, which has no bar for them at the top of
//! the screen. One button in the top row unfolds into their names, and so does
//! Alt. Each opens as the menus of a right-click do: see context_menu.rs.
//!
//! In a name `&` stands before the letter that chooses it. Where two have the
//! same one, it goes from one to the other, as Windows does it. Every command is
//! in commands.rs as well.

use super::context_menu::{Build, Command, OF_WINDOW, OfWindow, command, underlined};
use super::title_bar::press;
use super::*;
use crate::commands;
use crate::config::Pasting;
use crate::editor::*;
use crate::icons::{self, icon};
use crate::keys::{self, EnterFullScreen, Quit};
use crate::motion::Moving;
use gpui::{Div, Keystroke, MenuItem, Modifiers, MouseButton, Stateful, TextRun, point};

/// A Mac has its own bar, and on Linux the menus come later.
pub(super) const HERE: bool = cfg!(windows);

pub(super) const NAMES: [&str; 7] = [
    "&File", "&Edit", "F&ormat", "&Insert", "&View", "&Go", "&Help",
];
/// How far down a menu hangs, so that it touches the row.
const TOP: f32 = 46.;
/// The words come in from this far to the left.
const FROM: f32 = 8.;
/// Less than this is no finger: Windows wants a key to bring a window to the
/// front, and GPUI presses Alt for that.
const TAP: Duration = Duration::from_millis(12);
/// The same key can still be on its way when the window is in front already, and
/// so can the Alt of Alt+Tab.
const ARRIVING: Duration = Duration::from_millis(150);

/// The names while they are there instead of the button.
#[derive(Default)]
pub(super) struct WindowMenus {
    /// Which one is chosen. Its menu may be open or not.
    at: Option<usize>,
    /// The letters are underlined.
    by_letter: bool,
    /// The keyboard goes back there.
    back: Option<WeakFocusHandle>,
    /// How far they have come in.
    part: Option<Moving>,
    alt: Alt,
}

/// Follows Alt, which only counts when it is pressed alone.
#[derive(Default)]
struct Alt {
    down: Option<Instant>,
    came_forward: Option<Instant>,
}

impl WindowMenus {
    pub(super) fn is_open(&self) -> bool {
        self.at.is_some()
    }

    #[cfg(all(test, windows))]
    pub(super) fn at(&self) -> Option<usize> {
        self.at
    }

    pub(super) fn by_letter(&self) -> bool {
        self.by_letter
    }

    /// Folds the names up. If they were there, where the keyboard goes.
    pub(super) fn close(&mut self) -> Option<Option<WeakFocusHandle>> {
        self.at.take()?;
        self.by_letter = false;
        Some(self.back.take())
    }
}

/// A name without its mark, and where the letter is.
fn marked(name: &str) -> (SharedString, Option<usize>) {
    let at = name.find('&');
    (name.replacen('&', "", 1).into(), at)
}

fn item(name: &str, action: impl Action) -> Command {
    let (name, at) = marked(name);
    let mut command = command(name, action);
    if let Command::Do { letter, .. } = &mut command {
        *letter = at;
    }
    command
}

fn under(name: &str, commands: Vec<Command>) -> Command {
    let (name, letter) = marked(name);
    Command::Under(name, commands.into(), letter)
}

/// How the names are set, and where each begins and ends.
struct Words {
    size: f32,
    /// They take the place of what is at the right too.
    tight: bool,
    start: f32,
    ends: [f32; NAMES.len()],
}

impl Words {
    fn new(window: &Window) -> Self {
        let whole = f32::from(window.viewport_size().width) - title_bar::BUTTONS;
        let wide = Self::set(13., 9., 11., window);
        // Before the outline, "Aa" and "Focus", with their gaps.
        let tools = 150.;
        let tight = wide.ends[NAMES.len() - 1] + 6. + tools > whole;
        if wide.ends[NAMES.len() - 1] + 6. <= whole {
            return Self { tight, ..wide };
        }
        Self {
            tight,
            ..Self::set(12.5, 4.5, 5., window)
        }
    }

    fn set(size: f32, pad: f32, start: f32, window: &Window) -> Self {
        let mut at = start;
        let ends = NAMES.map(|name| {
            at += width(&marked(name).0, size, window) + 2. * pad;
            at
        });
        Self {
            size,
            tight: false,
            start,
            ends,
        }
    }

    fn left(&self, word: usize) -> f32 {
        word.checked_sub(1).map_or(self.start, |one| self.ends[one])
    }
}

fn width(text: &str, size: f32, window: &Window) -> f32 {
    let run = TextRun {
        len: text.len(),
        font: gpui::font(crate::fonts::INTERFACE),
        color: gpui::black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = window
        .text_system()
        .shape_line(text.to_owned().into(), px(size), &[run], None);
    f32::from(line.width()).ceil()
}

/// A menu with room for its longest name and that one's shortcut.
pub(super) fn as_wide(commands: &[Command], least: f32, window: &Window, cx: &App) -> Build {
    /// The edges, the column for ticks, and the ends of a row.
    const AROUND: f32 = 12. + 22. + 18.;
    let needs = commands.iter().filter_map(|command| {
        let name = width(command.name()?, 13., window);
        let keys = command.keys(cx);
        let beside = match command {
            Command::Under(..) => 24. + 6.,
            _ if keys.is_empty() => 0.,
            _ => 24. + width(&keys, 13., window),
        };
        Some(AROUND + name + beside)
    });
    Build {
        wide: needs.fold(least, f32::max),
        ..OF_WINDOW
    }
}

/// The whole of a menu, before anyone asks what can be done now.
pub(super) fn menu(which: usize, themes: &Themes, state: &State, pasting: Pasting) -> Vec<Command> {
    use Command::Line;
    let paste_other = match pasting.other() {
        Pasting::Plain => "Paste as P&lain Text",
        Pasting::MatchStyle => "Paste and &Match Style",
    };
    match which {
        0 => vec![
            item("&New Note", NewNote),
            item("&Quick Note", QuickNote),
            item("&Choose a Template\u{2026}", NewFromTemplate),
            item("Add F&older\u{2026}", OpenFolder),
            Line,
            item("&Save", Save),
            item("Save &As\u{2026}", SaveAs),
            item("Save as &Template", SaveAsTemplate),
            item("&Manage Templates\u{2026}", EditTemplate),
            item("&Rename\u{2026}", RenameNote),
            item("&Version History", ShowVersions),
            item("Mo&ve to Folder\u{2026}", MoveNote),
            item("Move to Recycle &Bin", TrashNote),
            item("&Put Back from Recycle Bin", PutBack),
            Line,
            item("Export as P&DF\u{2026}", ExportPdf),
            item("Show in File &Explorer", RevealNote),
            Line,
            item("Settin&gs", OpenSettings),
            item("E&xit", Quit),
        ],
        1 => vec![
            item("&Undo", Undo),
            item("&Redo", Redo),
            Line,
            item("Cu&t", Cut),
            item("&Copy", Copy),
            item("&Paste", Paste),
            item(paste_other, PasteOther),
            Line,
            item("Select &All", SelectAll),
            Line,
            item("&Open Link", OpenLink),
            item("Open Link &Beside", OpenLinkBeside),
            Line,
            item("&Find in Note\u{2026}", Find),
            item("&Replace in Note\u{2026}", Replace),
            item("Find &Next", FindNext),
            item("Find Pre&vious", FindPrevious),
            item("Find &Selected Words", FindSelection),
        ],
        2 => vec![
            item("&Bold", Bold),
            item("&Italic", Italic),
            item("Stri&kethrough", Strikethrough),
            item("&Underline", Underline),
            item("Hi&ghlight", Highlight),
            item("&Code", InlineCode),
            item("Su&perscript", Superscript),
            item("Subsc&ript", Subscript),
            item("&Link\u{2026}", EditLink),
            Line,
            item("Te&xt", PlainText),
            item("&Title", Heading1),
            item("&Heading", Heading2),
            item("&Subheading", Heading3),
            Line,
            item("Bulleted List", BulletedList),
            item("&Numbered List", NumberedList),
            item("T&ask List", TaskList),
            item("&Quote", Quote),
            item("Co&de Block", CodeBlock),
            under(
                "Note Bo&x",
                vec![
                    item("&Note", NoteBox),
                    item("&Tip", TipBox),
                    item("&Important", ImportantBox),
                    item("&Warning", WarningBox),
                    item("&Caution", CautionBox),
                ],
            ),
            Line,
            item("Ind&ent", Indent),
            item("&Outdent", Outdent),
            item("Tick Tas&k", TickTask),
        ],
        3 => vec![
            item("&Line", InsertLine),
            item("&Table", InsertTable),
            item("&Picture\u{2026}", InsertPicture),
            item("&Footnote", InsertFootnote),
            item("&Date", InsertDate),
            Line,
            item("Row &Above", RowAbove),
            item("Row &Below", RowBelow),
            item("&Column Before", ColumnBefore),
            item("Colu&mn After", ColumnAfter),
            Line,
            under(
                "Colum&n",
                vec![
                    item("Align &Left", AlignLeft),
                    item("Align &Center", AlignCenter),
                    item("Align &Right", AlignRight),
                ],
            ),
            item("Delete &Row", DeleteRow),
            item("Delete C&olumn", DeleteColumn),
            item("D&elete Table", DeleteTable),
        ],
        4 => vec![
            item("&Command Palette\u{2026}", ShowCommands),
            Line,
            item("Show &Markdown", ToggleSource).ticked(state.is_markdown()),
            item("F&ormatting Bar", ToggleFormatBar).ticked(state.format_bar),
            item("&Focus", ToggleFocus),
            item("&Add or Remove Bookmark", ToggleBookmark),
            Line,
            item("&Timeline", ShowTimeline).ticked(state.view == View::Timeline),
            item("Fo&lders", ShowFolders).ticked(state.view == View::Folders),
            item("&Bookmarks", ShowBookmarks).ticked(state.view == View::Bookmarks),
            Line,
            item("Show or &Hide Notes", ToggleSidebar),
            item("&Reset Sidebar Width", ResetSidebar),
            item("O&utline and Backlinks", ToggleOutline).ticked(state.outline),
            item("Two &Pages", TwoPages).ticked(state.open.is_two()),
            Line,
            item("Lar&ger Text", ZoomIn),
            item("&Smaller Text", ZoomOut),
            item("&Normal Size", ZoomReset),
            Line,
            under("Th&eme", theme_menu(themes)),
            item("Full S&creen", EnterFullScreen),
        ],
        5 => vec![
            item("&Search Notes", SearchNotes),
            item("Go to &Notes", GoToList),
            item("Show Folder or &Tag\u{2026}", ShowFolderOrTag),
            Line,
            item("Ne&w Tab\u{2026}", NewTab),
            item("Ne&xt Tab", NextTab),
            item("&Previous Tab", PreviousTab),
            item("&Other Page", OtherPage),
            Line,
            item("Go &Back", GoBack),
            item("P&revious Note", PreviousNote),
            item("N&ext Note", NextNote),
        ],
        _ => vec![item("&Keyboard Shortcuts", ShowShortcuts)],
    }
}

/// The same as on a Mac, with letters for what is always there.
fn theme_menu(themes: &Themes) -> Vec<Command> {
    const LETTERS: [&str; 8] = [
        "&Bordeaux Heritage",
        "&Zurich Studio",
        "&Florence Atelier",
        "&Kyoto Stationery",
        "&Oxford Original",
        "&Switch Theme\u{2026}",
        "&Add a Theme\u{2026}",
        "Sho&w Added Themes",
    ];
    let items = keys::theme_menu(themes).items.into_iter();
    let items = items.filter_map(|item| match item {
        MenuItem::Separator => Some(Command::Line),
        MenuItem::Action {
            name,
            action,
            checked,
            ..
        } => {
            let same = LETTERS.iter().map(|it| marked(it)).find(|it| it.0 == name);
            let chosen = action.as_any().is::<UseTheme>().then_some(checked);
            Some(Command::Do {
                name,
                action,
                on: chosen,
                off: false,
                letter: same.and_then(|(_, letter)| letter),
            })
        }
        _ => None,
    });
    items.collect()
}

impl Workspace {
    /// What can't be done now is dim, as in any program.
    fn window_menu(
        &self,
        which: usize,
        back: Option<&gpui::FocusHandle>,
        window: &Window,
        cx: &App,
    ) -> Vec<Command> {
        let possible = self.possible(cx);
        let can = |action: &dyn Action| {
            let answered = match back {
                Some(back) => window.is_action_available_in(action, back, cx),
                None => window.is_action_available(action, cx),
            };
            let mut known = commands::all();
            let known = known.find(|it| (it.action)().partial_eq(action));
            answered && known.is_none_or(&possible)
        };
        let dim = |command: Command| match command {
            Command::Do { ref action, .. } => {
                let off = !can(&**action);
                command.dimmed_if(off)
            }
            command => command,
        };
        let all = menu(which, &self.themes, &self.state, self.settings.paste);
        let all = all.into_iter().map(|command| match command {
            Command::Under(name, inside, letter) => {
                Command::Under(name, inside.iter().cloned().map(dim).collect(), letter)
            }
            command => dim(command),
        });
        all.collect()
    }

    /// Shows the names with this one chosen, and its menu if it should open.
    pub(super) fn choose_word(
        &mut self,
        which: usize,
        open: bool,
        by_letter: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !HERE && !cfg!(test) {
            return;
        }
        let first = !self.window_menus.is_open();
        if first {
            // Whatever menu was open gives the keyboard back before that is asked.
            self.close_menu(window, cx);
            self.window_menus.back = window.focused(cx).map(|focus| focus.downgrade());
            let mut part = Moving::at(0.);
            part.go(1., motion::NOTICE, cx);
            self.window_menus.part = Some(part);
        }
        self.window_menus.at = Some(which);
        self.window_menus.by_letter = by_letter;
        let back = self.window_menus.back.clone();
        if !open {
            self.context.now = None;
            window.focus(&self.menu_focus.clone(), cx);
            cx.notify();
            return;
        }
        let from = back.as_ref().and_then(|back| back.upgrade());
        let commands = self.window_menu(which, from.as_ref(), window, cx);
        let build = as_wide(&commands, OF_WINDOW.wide, window, cx);
        let spot = point(px(Words::new(window).left(which)), px(TOP));
        let menu = OfWindow {
            commands,
            back,
            spot,
            build,
            first: by_letter,
            comes: first,
        };
        self.open_window_menu(menu, window, cx);
    }

    /// To the menu beside this one, round the ends.
    fn step_words(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(at) = self.window_menus.at {
            let to = (at as isize + by).rem_euclid(NAMES.len() as isize) as usize;
            let open = self.context.now.is_some();
            let by_letter = self.window_menus.by_letter;
            self.choose_word(to, open, by_letter, window, cx);
            if open && !by_letter {
                // The keys go on from there, also in one the mouse opened.
                self.step_context_menu(1, cx);
            }
        }
    }

    /// What the keys do while the names are there. In Settings nothing else
    /// answers them.
    pub(super) fn window_menu_keys(el: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        el.on_action(cx.listener(|this, _: &NextItem, window, cx| {
            if this.context.now.is_some() {
                this.step_context_menu(1, cx);
            } else if let Some(at) = this.window_menus.at {
                this.choose_word(at, true, true, window, cx);
            }
        }))
        .on_action(cx.listener(|this, _: &PreviousItem, _, cx| this.step_context_menu(-1, cx)))
        .on_action(cx.listener(|this, _: &ChooseItem, window, cx| {
            if this.context.now.is_some() {
                this.choose_context(window, cx);
            } else if let Some(at) = this.window_menus.at {
                this.choose_word(at, true, true, window, cx);
            }
        }))
        .on_action(cx.listener(|this, _: &EnterItem, window, cx| {
            if this.context.goes_in() {
                this.enter_context_menu(cx);
            } else {
                this.step_words(1, window, cx);
            }
        }))
        .on_action(cx.listener(|this, _: &LeaveItem, window, cx| {
            if this.context.is_inside() {
                this.leave_context_menu(cx);
            } else {
                this.step_words(-1, window, cx);
            }
        }))
        .on_action(cx.listener(|this, _: &CloseMenu, window, cx| {
            if this.context.is_inside() {
                this.leave_context_menu(cx);
            } else {
                this.close_context_menu(window, cx);
            }
        }))
    }

    /// Alt alone shows the names, and with a letter it opens a menu.
    pub(super) fn follow_alt(el: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        el.on_modifiers_changed(cx.listener(
            |this, event: &gpui::ModifiersChangedEvent, window, cx| {
                this.alt_changed(event.modifiers, window, cx);
            },
        ))
        .capture_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
            this.window_menus.alt.down = None;
            if this.alt_letter(&event.keystroke, window, cx) {
                cx.stop_propagation();
            }
        }))
        .capture_any_mouse_down(cx.listener(
            |this, event: &gpui::MouseDownEvent, window, cx| {
                this.window_menus.alt.down = None;
                // The rest of the row is as good as anywhere else. Below it the
                // ground of an open menu sees to it.
                let [x, y] = [event.position.x, event.position.y].map(f32::from);
                let end = Words::new(window).ends[NAMES.len() - 1];
                let beside = y < title_bar::HEIGHT && x > end || this.context.now.is_none();
                let on_words = y < title_bar::HEIGHT && x <= end;
                if this.window_menus.is_open() && beside && !on_words {
                    this.close_context_menu(window, cx);
                }
            },
        ))
    }

    /// The names have no place there, or something else has the keyboard.
    fn has_no_words(&self) -> bool {
        self.quiet && self.screen.is_none() || self.finder.is_some() || self.is_asking()
    }

    pub(super) fn alt_changed(
        &mut self,
        held: Modifiers,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let now = cx.background_executor().now();
        let alt = &mut self.window_menus.alt;
        if held == Modifiers::alt() {
            alt.down = Some(now);
            return;
        }
        let Some(down) = alt.down.take() else { return };
        let arriving = |came: Instant| came + ARRIVING > down;
        if held != Modifiers::none()
            || now.saturating_duration_since(down) < TAP
            || alt.came_forward.is_some_and(arriving)
        {
            return;
        }
        if self.window_menus.is_open() {
            self.close_context_menu(window, cx);
        } else if !self.has_no_words() {
            self.choose_word(0, false, true, window, cx);
        }
    }

    pub(super) fn came_forward(&mut self, active: bool, cx: &App) {
        let now = cx.background_executor().now();
        let alt = &mut self.window_menus.alt;
        alt.down = None;
        alt.came_forward = active.then_some(now);
    }

    /// A letter with Alt, or alone once the names are there.
    fn alt_letter(
        &mut self,
        keys: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let words = self.window_menus.is_open() && self.context.now.is_none();
        let alone = words && keys.modifiers == Modifiers::none();
        if !alone && (keys.modifiers != Modifiers::alt() || self.has_no_words()) {
            return false;
        }
        let which = NAMES.iter().position(|name| {
            let letter = name.find('&').and_then(|at| name.get(at + 1..at + 2));
            letter.is_some_and(|letter| letter.eq_ignore_ascii_case(&keys.key))
        });
        if let Some(which) = which {
            self.choose_word(which, true, true, window, cx);
        }
        which.is_some()
    }

    /// The button, or the names in its place.
    pub(super) fn words(
        &mut self,
        theme: Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(at) = self.window_menus.at else {
            let tip = title_bar::tip("Menu", "Alt".into(), theme);
            return title_bar::in_row(press("menu-button", "Menu", theme))
                .tooltip(tip)
                .child(icon(&icons::MENU, theme.ink))
                .on_click(cx.listener(|this, event, window, cx| {
                    let by_letter = sidebar::pressed(event).is_none();
                    this.choose_word(0, true, by_letter, window, cx);
                }))
                .into_any_element();
        };
        let set = Words::new(window);
        let open = self.context.now.is_some();
        let by_letter = self.window_menus.by_letter;
        let words = NAMES.iter().enumerate().map(|(which, name)| {
            let (name, letter) = marked(name);
            let wide = set.ends[which] - set.left(which);
            let on = which == at;
            let says = match letter.filter(|_| by_letter) {
                Some(letter) => underlined(name.clone(), letter).into_any_element(),
                None => name.clone().into_any_element(),
            };
            div()
                .id(name.clone())
                .role(Role::MenuItem)
                .aria_label(name)
                .aria_expanded(on && open)
                .when(on, |el| el.aria_active_descendant())
                .relative()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .w(px(wide))
                .h(px(30.))
                .rounded(px(5.))
                .child(glow(theme.hover, 5., 0.).held(on))
                .child(div().relative().child(says))
                .on_hover(cx.listener(move |this, on: &bool, window, cx| {
                    let other = this.window_menus.at != Some(which);
                    if *on && other && this.context.now.is_some() {
                        let by_letter = this.window_menus.by_letter;
                        this.choose_word(which, true, by_letter, window, cx);
                    }
                }))
                .on_click(cx.listener(move |this, _, window, cx| {
                    let is_open = this.context.now.is_some();
                    if is_open && this.window_menus.at == Some(which) {
                        this.close_context_menu(window, cx);
                    } else {
                        let by_letter = this.window_menus.by_letter;
                        this.choose_word(which, true, by_letter, window, cx);
                    }
                }))
                .into_any_element()
        });
        let words: Vec<AnyElement> = words.collect();
        let el = div()
            .id("words")
            .role(Role::MenuBar)
            .aria_label("Menu")
            .relative()
            .flex()
            .flex_none()
            .font_family(crate::fonts::INTERFACE)
            .text_size(px(set.size))
            .line_height(px(20.))
            .whitespace_nowrap()
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            // With a menu open, that has the keyboard.
            .when(!open, |el| {
                let el = el.key_context("Menu").track_focus(&self.menu_focus);
                Self::window_menu_keys(el, cx)
            })
            .children(words);
        // They start a little way in from where the button was.
        let el = el.ml(px(set.start - title_bar::START));
        let el = el.when(!set.tight, |el| el.mr(px(6. - 3.)));
        let part = self.window_menus.part.as_mut();
        let part = part.map_or(1., |part| part.now(window, cx));
        el.left(px(-FROM * (1. - part)))
            .opacity(part)
            .into_any_element()
    }

    /// The names take the room of what is at the right.
    pub(super) fn words_are_tight(&self, window: &Window) -> bool {
        self.window_menus.is_open() && Words::new(window).tight
    }
}
