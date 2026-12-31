//! Shortcuts and menus, following each platform's own habits.

use crate::commands::{self, Place};
use crate::config::{Pasting, State, View};
use crate::editor::*;
use crate::finder::*;
use crate::ready;
use crate::shortcuts::Shortcuts;
use crate::themes::Themes;
use crate::workspace::*;
use gpui::{
    App, KeyBinding, KeyBindingContextPredicate, Menu, MenuItem, OsAction, SystemMenuType, actions,
};
use std::rc::Rc;

actions!(
    app,
    [
        Quit,
        CloseTab,
        CloseWindow,
        Hide,
        HideOthers,
        ShowAll,
        Minimize,
        EnterFullScreen
    ]
);

/// Command on a Mac, Control elsewhere.
macro_rules! main_key {
    ($key:literal) => {
        if cfg!(target_os = "macos") {
            concat!("cmd-", $key)
        } else {
            concat!("ctrl-", $key)
        }
    };
}

/// Keys as a test has them, which is how they are on a Mac, as they are on this
/// computer.
#[cfg(test)]
pub fn here(keys: &str) -> String {
    if cfg!(target_os = "macos") {
        return keys.to_owned();
    }
    let here = keys.split(' ').map(|keys| match keys {
        "cmd-up" => "ctrl-home".to_owned(),
        "cmd-down" => "ctrl-end".to_owned(),
        "cmd-left" => "home".to_owned(),
        "cmd-right" => "end".to_owned(),
        "alt-shift-left" => "ctrl-shift-left".to_owned(),
        "alt-shift-right" => "ctrl-shift-right".to_owned(),
        "cmd-{" => "ctrl-shift-[".to_owned(),
        "cmd-}" => "ctrl-shift-]".to_owned(),
        // One key goes to the page that isn't written on.
        "cmd-alt-left" | "cmd-alt-right" => "f6".to_owned(),
        "cmd-alt-\\" => "ctrl-shift-\\".to_owned(),
        "cmd-alt-/" => "ctrl-shift-/".to_owned(),
        "cmd-alt-f" => "ctrl-h".to_owned(),
        "cmd-alt-up" => "alt-up".to_owned(),
        "cmd-alt-shift-v" => "ctrl-shift-v".to_owned(),
        keys => keys.replace("cmd-", "ctrl-"),
    });
    here.collect::<Vec<_>>().join(" ")
}

/// Puts every shortcut in its place, as they are now.
pub fn bind(cx: &mut App) {
    let shortcuts = Shortcuts::get(cx);
    let mut bindings = Vec::new();
    for command in commands::all() {
        let place = match command.place {
            Place::Writing => "Editor",
            Place::Notes => "Workspace",
            Place::Anywhere => "Workspace || Settings",
        };
        let place = KeyBindingContextPredicate::parse(place).map(Rc::new);
        for keys in shortcuts.keys(command.id) {
            let keys = keys.for_gpui();
            let place = place.as_ref().ok().cloned();
            match KeyBinding::load(&keys, (command.action)(), place, false, None, cx) {
                Ok(binding) => bindings.push(binding),
                Err(error) => log::error!("shortcut {keys}: {error}"),
            }
        }
    }
    cx.clear_key_bindings();
    cx.bind_keys(bindings);
    // After them, so that a field takes what it needs first.
    cx.bind_keys(fixed());
    cx.bind_keys(in_small_places());
    // A Quick Note chooses its template with the same keys.
    let choose = Shortcuts::get(cx).keys("new-from-template").to_vec();
    let choose = choose.into_iter().filter_map(|keys| {
        let place = KeyBindingContextPredicate::parse("Slip").ok().map(Rc::new);
        KeyBinding::load(
            &keys.for_gpui(),
            Box::new(NewFromTemplate),
            place,
            false,
            None,
            cx,
        )
        .ok()
    });
    let choose = choose.collect::<Vec<_>>();
    cx.bind_keys(choose);
    cx.set_global(shortcuts);
    ready::follow_shortcuts(cx);
}

/// In a Quick Note, in the list, in the outline and in the field for replacing,
/// where few commands mean anything. A command may have the same keys everywhere
/// else.
fn in_small_places() -> [KeyBinding; 15] {
    const SLIP: Option<&str> = Some("Slip");
    const WORDS: Option<&str> = Some("Slip > Editor");
    const BY_RETURN: Option<&str> = Some("SavedByReturn > Editor");
    [
        KeyBinding::new(main_key!("enter"), OpenRowBeside, Some("List")),
        KeyBinding::new(main_key!("enter"), OpenRowBeside, Some("Outline")),
        KeyBinding::new(
            main_key!("enter"),
            ReplaceAllFound,
            Some("ReplaceRow > Field"),
        ),
        KeyBinding::new("escape", CloseSlip, SLIP),
        KeyBinding::new(main_key!("w"), CloseSlip, SLIP),
        KeyBinding::new(main_key!("enter"), KeepQuickNote, SLIP),
        KeyBinding::new(main_key!("enter"), KeepQuickNote, WORDS),
        // After the two that they take the place of.
        KeyBinding::new("enter", KeepByReturn, BY_RETURN),
        KeyBinding::new(main_key!("enter"), NewLine, BY_RETURN),
        KeyBinding::new("tab", FocusNext, SLIP),
        KeyBinding::new("shift-tab", FocusPrevious, SLIP),
        KeyBinding::new("tab", Indent, WORDS),
        KeyBinding::new("shift-tab", Outdent, WORDS),
        KeyBinding::new("ctrl-tab", FocusNext, SLIP),
        KeyBinding::new("ctrl-shift-tab", FocusPrevious, SLIP),
    ]
}

/// The keys that nobody changes: getting about in the text and in lists, and
/// what each small field and menu does with Return and Escape.
pub fn fixed() -> Vec<KeyBinding> {
    const E: Option<&str> = Some("Editor");
    const W: Option<&str> = Some("Workspace");
    const NAME: Option<&str> = Some("Field");
    const LIST: Option<&str> = Some("List");
    const FIND: Option<&str> = Some("FindBar > Field");
    const REPLACE: Option<&str> = Some("ReplaceRow > Field");
    const LINK: Option<&str> = Some("LinkBar > Field");
    const SEARCH: Option<&str> = Some("SearchBar > Field");
    const TABS: Option<&str> = Some("Tabs");
    const ROW: Option<&str> = Some("TemplateRow");
    const MENU: Option<&str> = Some("Menu");
    const EDGE: Option<&str> = Some("Edge");
    const FINDER: Option<&str> = Some("Finder > Field");
    const SHEETS: Option<&str> = Some("Sheets > Field");
    const S: Option<&str> = Some("Settings");
    const KEYS: Option<&str> = Some("Shortcuts > Field");
    const OPTIONS: Option<&str> = Some("Options");
    const VERSIONS: Option<&str> = Some("Versions");
    const QUESTION: Option<&str> = Some("Question");
    const OUTLINE: Option<&str> = Some("Outline");
    const EXPORT: Option<&str> = Some("Export");
    const CARD: Option<&str> = Some("LinkCard");
    let mut all = vec![
        KeyBinding::new("up", PreviousNote, VERSIONS),
        KeyBinding::new("down", NextNote, VERSIONS),
        KeyBinding::new("pageup", PreviousNotes, VERSIONS),
        KeyBinding::new("pagedown", NextNotes, VERSIONS),
        KeyBinding::new("home", FirstNote, VERSIONS),
        KeyBinding::new("end", LastNote, VERSIONS),
        KeyBinding::new("enter", ReadVersion, VERSIONS),
        KeyBinding::new("up", PreviousNote, EXPORT),
        KeyBinding::new("down", NextNote, EXPORT),
        KeyBinding::new("pageup", PreviousNotes, EXPORT),
        KeyBinding::new("pagedown", NextNotes, EXPORT),
        KeyBinding::new("home", FirstNote, EXPORT),
        KeyBinding::new("end", LastNote, EXPORT),
        KeyBinding::new("up", PreviousNote, OUTLINE),
        KeyBinding::new("down", NextNote, OUTLINE),
        KeyBinding::new("pageup", PreviousNotes, OUTLINE),
        KeyBinding::new("pagedown", NextNotes, OUTLINE),
        KeyBinding::new("home", FirstNote, OUTLINE),
        KeyBinding::new("end", LastNote, OUTLINE),
        KeyBinding::new("enter", OpenRow, OUTLINE),
        KeyBinding::new("escape", CloseCard, CARD),
        KeyBinding::new("escape", AnswerNo, QUESTION),
        KeyBinding::new("tab", NextAnswer, QUESTION),
        KeyBinding::new("shift-tab", NextAnswer, QUESTION),
        KeyBinding::new("left", NextAnswer, QUESTION),
        KeyBinding::new("right", NextAnswer, QUESTION),
        KeyBinding::new("left", MoveLeft, E),
        KeyBinding::new("right", MoveRight, E),
        KeyBinding::new("up", MoveUp, E),
        KeyBinding::new("down", MoveDown, E),
        KeyBinding::new("shift-left", SelectLeft, E),
        KeyBinding::new("shift-right", SelectRight, E),
        KeyBinding::new("shift-up", SelectUp, E),
        KeyBinding::new("shift-down", SelectDown, E),
        KeyBinding::new("shift-pageup", SelectPageUp, E),
        KeyBinding::new("shift-pagedown", SelectPageDown, E),
        KeyBinding::new("backspace", Backspace, E),
        KeyBinding::new("shift-backspace", Backspace, E),
        KeyBinding::new("delete", Delete, E),
        KeyBinding::new("enter", NewLine, E),
        KeyBinding::new("shift-enter", NewLine, E),
        KeyBinding::new("tab", Indent, E),
        KeyBinding::new("shift-tab", Outdent, E),
        // After the editor's own keys, so a name takes these first.
        KeyBinding::new("shift-tab", gpui::NoAction, NAME),
        KeyBinding::new("enter", ConfirmName, NAME),
        KeyBinding::new("tab", ConfirmName, NAME),
        KeyBinding::new("escape", CancelName, NAME),
        KeyBinding::new("escape", GoToPage, W),
        KeyBinding::new("tab", FocusNext, W),
        KeyBinding::new("shift-tab", FocusPrevious, W),
        KeyBinding::new("alt-left", MoveTabBack, TABS),
        KeyBinding::new("alt-up", MoveTabBack, TABS),
        KeyBinding::new("alt-right", MoveTabOn, TABS),
        KeyBinding::new("alt-down", MoveTabOn, TABS),
        KeyBinding::new("alt-up", MoveRowUp, ROW),
        KeyBinding::new("alt-down", MoveRowDown, ROW),
        KeyBinding::new("alt-up", MoveRowUp, LIST),
        KeyBinding::new("alt-down", MoveRowDown, LIST),
        KeyBinding::new("up", PreviousNote, LIST),
        KeyBinding::new("down", NextNote, LIST),
        KeyBinding::new("enter", OpenRow, LIST),
        KeyBinding::new("right", OpenBranch, LIST),
        KeyBinding::new("left", CloseBranch, LIST),
        KeyBinding::new("home", FirstNote, LIST),
        KeyBinding::new("end", LastNote, LIST),
        KeyBinding::new("pageup", PreviousNotes, LIST),
        KeyBinding::new("pagedown", NextNotes, LIST),
        KeyBinding::new(main_key!("z"), PutBack, LIST),
        // Fields of their own, so after what every field does with these.
        // Not the menu's commands, or a Mac's menu would take Return for them.
        KeyBinding::new("enter", NextFound, FIND),
        KeyBinding::new("shift-enter", PreviousFound, FIND),
        KeyBinding::new("enter", ReplaceFound, REPLACE),
        KeyBinding::new("escape", CloseFind, FIND),
        KeyBinding::new("tab", FocusNext, FIND),
        KeyBinding::new("shift-tab", FocusPrevious, FIND),
        KeyBinding::new("enter", OpenFound, SEARCH),
        KeyBinding::new("escape", CloseSearch, SEARCH),
        KeyBinding::new("down", NextNote, SEARCH),
        KeyBinding::new("up", PreviousNote, SEARCH),
        KeyBinding::new("pagedown", NextNotes, SEARCH),
        KeyBinding::new("pageup", PreviousNotes, SEARCH),
        KeyBinding::new("tab", FocusNext, SEARCH),
        KeyBinding::new("shift-tab", FocusPrevious, SEARCH),
        KeyBinding::new("down", NextItem, MENU),
        KeyBinding::new("up", PreviousItem, MENU),
        KeyBinding::new("tab", NextItem, MENU),
        KeyBinding::new("shift-tab", PreviousItem, MENU),
        KeyBinding::new("enter", ChooseItem, MENU),
        KeyBinding::new("space", ChooseItem, MENU),
        KeyBinding::new("right", EnterItem, MENU),
        KeyBinding::new("left", LeaveItem, MENU),
        KeyBinding::new("escape", CloseMenu, MENU),
        KeyBinding::new("left", NarrowList, EDGE),
        KeyBinding::new("right", WidenList, EDGE),
        KeyBinding::new("enter", ResetSidebar, EDGE),
        KeyBinding::new("escape", CloseSettings, S),
        KeyBinding::new("tab", FocusNext, S),
        KeyBinding::new("shift-tab", FocusPrevious, S),
        KeyBinding::new("down", NextShortcut, KEYS),
        KeyBinding::new("up", PreviousShortcut, KEYS),
        KeyBinding::new("pagedown", NextShortcuts, KEYS),
        KeyBinding::new("pageup", PreviousShortcuts, KEYS),
        KeyBinding::new("enter", ChangeShortcut, KEYS),
        KeyBinding::new("escape", LeaveShortcuts, KEYS),
        KeyBinding::new("tab", FocusNext, KEYS),
        KeyBinding::new("shift-tab", FocusPrevious, KEYS),
        KeyBinding::new("down", NextOption, OPTIONS),
        KeyBinding::new("up", PreviousOption, OPTIONS),
        KeyBinding::new("tab", NextOption, OPTIONS),
        KeyBinding::new("shift-tab", PreviousOption, OPTIONS),
        KeyBinding::new("pagedown", NextOptions, OPTIONS),
        KeyBinding::new("pageup", PreviousOptions, OPTIONS),
        KeyBinding::new("enter", ChooseOption, OPTIONS),
        KeyBinding::new("space", ChooseOption, OPTIONS),
        KeyBinding::new("escape", CloseOptions, OPTIONS),
        KeyBinding::new("enter", ConfirmLink, LINK),
        KeyBinding::new("escape", CloseLink, LINK),
        KeyBinding::new("tab", FocusNext, LINK),
        KeyBinding::new("shift-tab", FocusPrevious, LINK),
        KeyBinding::new("enter", Choose, FINDER),
        KeyBinding::new("escape", CloseFinder, FINDER),
        KeyBinding::new("down", ChooseNext, FINDER),
        KeyBinding::new("up", ChoosePrevious, FINDER),
        KeyBinding::new("tab", ChooseNext, FINDER),
        KeyBinding::new("shift-tab", ChoosePrevious, FINDER),
        KeyBinding::new("pagedown", ChooseNextPage, FINDER),
        KeyBinding::new("pageup", ChoosePreviousPage, FINDER),
        // Beside each other, templates have the arrows for all four ways.
        KeyBinding::new("right", ChooseBeside, SHEETS),
        KeyBinding::new("left", ChooseBefore, SHEETS),
        KeyBinding::new("tab", ChooseBeside, SHEETS),
        KeyBinding::new("shift-tab", ChooseBefore, SHEETS),
    ];
    if cfg!(target_os = "macos") {
        all.extend([
            KeyBinding::new("alt-left", MoveWordLeft, E),
            KeyBinding::new("alt-right", MoveWordRight, E),
            KeyBinding::new("alt-shift-left", SelectWordLeft, E),
            KeyBinding::new("alt-shift-right", SelectWordRight, E),
            KeyBinding::new("cmd-left", MoveToRowStart, E),
            KeyBinding::new("cmd-right", MoveToRowEnd, E),
            KeyBinding::new("cmd-shift-left", SelectToRowStart, E),
            KeyBinding::new("cmd-shift-right", SelectToRowEnd, E),
            KeyBinding::new("cmd-up", MoveToStart, E),
            KeyBinding::new("cmd-down", MoveToEnd, E),
            KeyBinding::new("cmd-shift-up", SelectToStart, E),
            KeyBinding::new("cmd-shift-down", SelectToEnd, E),
            KeyBinding::new("alt-backspace", DeleteWordLeft, E),
            KeyBinding::new("alt-delete", DeleteWordRight, E),
            KeyBinding::new("cmd-backspace", DeleteToRowStart, E),
            KeyBinding::new("cmd-delete", DeleteToRowEnd, E),
            KeyBinding::new("alt-up", MoveParagraphUp, E),
            KeyBinding::new("alt-down", MoveParagraphDown, E),
            KeyBinding::new("alt-shift-up", SelectParagraphUp, E),
            KeyBinding::new("alt-shift-down", SelectParagraphDown, E),
            // On a Mac these move the page and leave the caret where it is.
            KeyBinding::new("home", ScrollToStart, E),
            KeyBinding::new("end", ScrollToEnd, E),
            KeyBinding::new("pageup", ScrollPageUp, E),
            KeyBinding::new("pagedown", ScrollPageDown, E),
            KeyBinding::new("alt-pageup", PageUp, E),
            KeyBinding::new("alt-pagedown", PageDown, E),
            KeyBinding::new("shift-home", SelectToStart, E),
            KeyBinding::new("shift-end", SelectToEnd, E),
            // The Emacs keys every Mac text field has.
            KeyBinding::new("ctrl-a", MoveToLineStart, E),
            KeyBinding::new("ctrl-e", MoveToLineEnd, E),
            KeyBinding::new("ctrl-shift-a", SelectToLineStart, E),
            KeyBinding::new("ctrl-shift-e", SelectToLineEnd, E),
            KeyBinding::new("ctrl-shift-b", SelectLeft, E),
            KeyBinding::new("ctrl-shift-f", SelectRight, E),
            KeyBinding::new("ctrl-shift-p", SelectUp, E),
            KeyBinding::new("ctrl-shift-n", SelectDown, E),
            KeyBinding::new("ctrl-left", MoveToRowStart, E),
            KeyBinding::new("ctrl-right", MoveToRowEnd, E),
            KeyBinding::new("ctrl-shift-left", SelectToRowStart, E),
            KeyBinding::new("ctrl-shift-right", SelectToRowEnd, E),
            KeyBinding::new("ctrl-v", PageDown, E),
            KeyBinding::new("ctrl-shift-v", SelectPageDown, E),
            KeyBinding::new("ctrl-l", ScrollToCaret, E),
            KeyBinding::new("ctrl-o", SplitLine, E),
            KeyBinding::new("ctrl-t", Transpose, E),
            KeyBinding::new("ctrl-y", Yank, E),
            KeyBinding::new("ctrl-b", MoveLeft, E),
            KeyBinding::new("ctrl-f", MoveRight, E),
            KeyBinding::new("ctrl-p", MoveUp, E),
            KeyBinding::new("ctrl-n", MoveDown, E),
            KeyBinding::new("ctrl-h", Backspace, E),
            KeyBinding::new("ctrl-d", Delete, E),
            KeyBinding::new("ctrl-k", Kill, E),
            // Where a Mac has it since its fifteenth version.
            KeyBinding::new("ctrl-enter", OpenMenu, E),
            KeyBinding::new("shift-f10", OpenMenu, E),
            KeyBinding::new("ctrl-n", ChooseNext, FINDER),
            KeyBinding::new("ctrl-p", ChoosePrevious, FINDER),
            KeyBinding::new("pagedown", ChooseNextPage, FINDER),
            KeyBinding::new("pageup", ChoosePreviousPage, FINDER),
            KeyBinding::new("cmd-up", FirstNote, LIST),
            KeyBinding::new("cmd-down", LastNote, LIST),
            // Tab types a tab in a note, so leave it as every Mac text view does.
            // Elsewhere these go from tab to tab.
            KeyBinding::new("ctrl-tab", FocusNext, W),
            KeyBinding::new("ctrl-shift-tab", FocusPrevious, W),
            KeyBinding::new("cmd-h", Hide, None),
            KeyBinding::new("cmd-alt-h", HideOthers, None),
        ]);
    } else {
        all.extend([
            KeyBinding::new("shift-f10", OpenMenu, E),
            KeyBinding::new("menu", OpenMenu, E),
            KeyBinding::new("home", MoveToRowStart, E),
            KeyBinding::new("end", MoveToRowEnd, E),
            KeyBinding::new("shift-home", SelectToRowStart, E),
            KeyBinding::new("shift-end", SelectToRowEnd, E),
            KeyBinding::new("pageup", PageUp, E),
            KeyBinding::new("pagedown", PageDown, E),
            KeyBinding::new("ctrl-left", MoveWordLeft, E),
            KeyBinding::new("ctrl-right", MoveWordRight, E),
            KeyBinding::new("ctrl-shift-left", SelectWordLeft, E),
            KeyBinding::new("ctrl-shift-right", SelectWordRight, E),
            KeyBinding::new("ctrl-home", MoveToStart, E),
            KeyBinding::new("ctrl-end", MoveToEnd, E),
            KeyBinding::new("ctrl-shift-home", SelectToStart, E),
            KeyBinding::new("ctrl-shift-end", SelectToEnd, E),
            KeyBinding::new("ctrl-backspace", DeleteWordLeft, E),
            KeyBinding::new("ctrl-delete", DeleteWordRight, E),
        ]);
    }
    all
}

pub fn menus(themes: &Themes, state: &State, pasting: Pasting) -> Vec<Menu> {
    let name = |id| commands::named(id).map_or("", |command| command.name(pasting));
    let mut app = vec![
        MenuItem::action("Settings\u{2026}", OpenSettings),
        MenuItem::separator(),
    ];
    if cfg!(target_os = "macos") {
        app.extend([
            MenuItem::os_submenu("Services", SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action("Hide notanib", Hide),
            MenuItem::action("Hide Others", HideOthers),
            MenuItem::action("Show All", ShowAll),
            MenuItem::separator(),
        ]);
    }
    app.push(MenuItem::action(name("quit"), Quit));
    vec![
        Menu::new("notanib").items(app),
        Menu::new("File").items([
            MenuItem::action("New Note", NewNote),
            MenuItem::action("Quick Note", QuickNote),
            MenuItem::action("Choose a Template\u{2026}", NewFromTemplate),
            MenuItem::action("Add Folder\u{2026}", OpenFolder),
            MenuItem::separator(),
            MenuItem::action("Save", Save),
            MenuItem::action("Save As\u{2026}", SaveAs),
            MenuItem::action("Save as Template", SaveAsTemplate),
            MenuItem::action("Manage Templates\u{2026}", EditTemplate),
            MenuItem::action("Rename\u{2026}", RenameNote),
            MenuItem::action("Version History", ShowVersions),
            MenuItem::action("Move to Folder\u{2026}", MoveNote),
            MenuItem::action(name("move-to-trash"), TrashNote),
            MenuItem::action(name("put-back"), PutBack),
            MenuItem::separator(),
            MenuItem::action("Export as PDF\u{2026}", ExportPdf),
            MenuItem::action(commands::REVEAL, RevealNote),
        ]),
        Menu::new("Edit").items([
            MenuItem::os_action("Undo", Undo, OsAction::Undo),
            MenuItem::os_action("Redo", Redo, OsAction::Redo),
            MenuItem::separator(),
            MenuItem::os_action("Cut", Cut, OsAction::Cut),
            MenuItem::os_action("Copy", Copy, OsAction::Copy),
            MenuItem::os_action("Paste", Paste, OsAction::Paste),
            MenuItem::action(pasting.other().name(), PasteOther),
            MenuItem::separator(),
            MenuItem::os_action("Select All", SelectAll, OsAction::SelectAll),
            MenuItem::separator(),
            MenuItem::action("Open Link", OpenLink),
            MenuItem::action("Open Link Beside", OpenLinkBeside),
            MenuItem::separator(),
            MenuItem::action("Find in Note\u{2026}", Find),
            MenuItem::action("Replace in Note\u{2026}", Replace),
            MenuItem::action("Find Next", FindNext),
            MenuItem::action("Find Previous", FindPrevious),
            MenuItem::action("Find Selected Words", FindSelection),
        ]),
        Menu::new("Format").items([
            MenuItem::action("Bold", Bold),
            MenuItem::action("Italic", Italic),
            MenuItem::action("Strikethrough", Strikethrough),
            MenuItem::action("Underline", Underline),
            MenuItem::action("Highlight", Highlight),
            MenuItem::action("Code", InlineCode),
            MenuItem::action("Superscript", Superscript),
            MenuItem::action("Subscript", Subscript),
            MenuItem::action("Link\u{2026}", EditLink),
            MenuItem::separator(),
            MenuItem::action("Text", PlainText),
            MenuItem::action("Title", Heading1),
            MenuItem::action("Heading", Heading2),
            MenuItem::action("Subheading", Heading3),
            MenuItem::separator(),
            MenuItem::action("Bulleted List", BulletedList),
            MenuItem::action("Numbered List", NumberedList),
            MenuItem::action("Task List", TaskList),
            MenuItem::action("Quote", Quote),
            MenuItem::action("Code Block", CodeBlock),
            MenuItem::submenu(Menu::new("Note Box").items([
                MenuItem::action("Note", NoteBox),
                MenuItem::action("Tip", TipBox),
                MenuItem::action("Important", ImportantBox),
                MenuItem::action("Warning", WarningBox),
                MenuItem::action("Caution", CautionBox),
            ])),
            MenuItem::separator(),
            MenuItem::action("Indent", Indent),
            MenuItem::action("Outdent", Outdent),
            MenuItem::action("Tick Task", TickTask),
        ]),
        Menu::new("Insert").items([
            MenuItem::action("Line", InsertLine),
            MenuItem::action("Table", InsertTable),
            MenuItem::action("Picture\u{2026}", InsertPicture),
            MenuItem::action("Footnote", InsertFootnote),
            MenuItem::action("Date", InsertDate),
            MenuItem::separator(),
            MenuItem::action("Row Above", RowAbove),
            MenuItem::action("Row Below", RowBelow),
            MenuItem::action("Column Before", ColumnBefore),
            MenuItem::action("Column After", ColumnAfter),
            MenuItem::separator(),
            MenuItem::submenu(Menu::new("Column").items([
                MenuItem::action("Align Left", AlignLeft),
                MenuItem::action("Align Center", AlignCenter),
                MenuItem::action("Align Right", AlignRight),
            ])),
            MenuItem::action("Delete Row", DeleteRow),
            MenuItem::action("Delete Column", DeleteColumn),
            MenuItem::action("Delete Table", DeleteTable),
        ]),
        Menu::new("View").items([
            MenuItem::action("Command Palette\u{2026}", ShowCommands),
            MenuItem::separator(),
            MenuItem::action("Show Markdown", ToggleSource).checked(state.is_markdown()),
            MenuItem::action("Formatting Bar", ToggleFormatBar).checked(state.format_bar),
            MenuItem::action("Focus", ToggleFocus),
            MenuItem::action("Add or Remove Bookmark", ToggleBookmark),
            MenuItem::separator(),
            MenuItem::action("Timeline", ShowTimeline).checked(state.view == View::Timeline),
            MenuItem::action("Folders", ShowFolders).checked(state.view == View::Folders),
            MenuItem::action("Bookmarks", ShowBookmarks).checked(state.view == View::Bookmarks),
            MenuItem::separator(),
            MenuItem::action("Show or Hide Notes", ToggleSidebar),
            MenuItem::action("Reset Sidebar Width", ResetSidebar),
            MenuItem::action("Outline and Backlinks", ToggleOutline).checked(state.outline),
            MenuItem::action("Go to Notes", GoToList),
            MenuItem::action("Search Notes", SearchNotes),
            MenuItem::action("Show Folder or Tag\u{2026}", ShowFolderOrTag),
            MenuItem::separator(),
            MenuItem::action("Two Pages", TwoPages).checked(state.open.is_two()),
            MenuItem::action("Go to Left Page", LeftPage),
            MenuItem::action("Go to Right Page", RightPage),
            MenuItem::action("New Tab\u{2026}", NewTab),
            MenuItem::action("Next Tab", NextTab),
            MenuItem::action("Previous Tab", PreviousTab),
            MenuItem::separator(),
            MenuItem::action("Go Back", GoBack),
            MenuItem::action("Previous Note", PreviousNote),
            MenuItem::action("Next Note", NextNote),
            MenuItem::separator(),
            MenuItem::action("Larger Text", ZoomIn),
            MenuItem::action("Smaller Text", ZoomOut),
            MenuItem::action("Normal Size", ZoomReset),
            MenuItem::separator(),
            MenuItem::submenu(theme_menu(themes)),
            MenuItem::separator(),
            MenuItem::action("Full Screen", EnterFullScreen),
        ]),
        // A Mac adds what it has for every window to a menu of this name, and a
        // search to the last.
        Menu::new("Window").items([MenuItem::action("Minimize", Minimize)]),
        Menu::new("Help").items([MenuItem::action("Keyboard Shortcuts", ShowShortcuts)]),
    ]
}

pub fn theme_menu(themes: &Themes) -> Menu {
    let item = |entry: &crate::themes::Entry| {
        let alike = |other: &&crate::themes::Entry| other.name == entry.name;
        let name = if entry.is_broken() {
            format!("{} (can't be used)", entry.name)
        } else if !entry.is_built_in() && themes.entries().iter().filter(alike).count() > 1 {
            format!("{} ({})", entry.name, entry.id.trim_end_matches(".toml"))
        } else {
            entry.name.clone()
        };
        let id = entry.id.clone();
        MenuItem::action(name, UseTheme { id }).checked(entry.id == themes.chosen_id())
    };
    let (ours, theirs): (Vec<_>, Vec<_>) = themes
        .entries()
        .iter()
        .partition(|entry| entry.is_built_in());
    let mut items: Vec<_> = ours.into_iter().map(item).collect();
    if !theirs.is_empty() {
        items.push(MenuItem::separator());
        items.extend(theirs.into_iter().map(item));
    }
    items.extend([
        MenuItem::separator(),
        MenuItem::action("Switch Theme\u{2026}", SwitchTheme),
        MenuItem::action("Add a Theme\u{2026}", InstallTheme),
        MenuItem::action("Show Added Themes", ShowThemes),
    ]);
    Menu::new("Theme").items(items)
}
