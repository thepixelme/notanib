//! Shortcuts and menus, following each platform's own habits.

use crate::config::{Pasting, State, View};
use crate::editor::*;
use crate::finder::*;
use crate::themes::Themes;
use crate::workspace::*;
use gpui::{App, KeyBinding, Menu, MenuItem, OsAction, SystemMenuType, actions};

actions!(app, [Quit, Hide, HideOthers, ShowAll]);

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

/// A shortcut with the main key, as the platform writes it.
pub fn shown(key: &str) -> String {
    if cfg!(target_os = "macos") {
        format!("\u{2318}{key}")
    } else {
        format!("Ctrl+{key}")
    }
}

pub fn bind(cx: &mut App) {
    const E: Option<&str> = Some("Editor");
    const W: Option<&str> = Some("Workspace");
    const NAME: Option<&str> = Some("Field");
    const LIST: Option<&str> = Some("List");
    const FIND: Option<&str> = Some("FindBar > Field");
    const LINK: Option<&str> = Some("LinkBar > Field");
    const SEARCH: Option<&str> = Some("SearchBar > Field");
    const TABS: Option<&str> = Some("Tabs");
    const MENU: Option<&str> = Some("Menu");
    const FINDER: Option<&str> = Some("Finder > Field");
    const S: Option<&str> = Some("Settings");
    const FONTS: Option<&str> = Some("FontMenu");
    cx.bind_keys([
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
        KeyBinding::new(main_key!("a"), SelectAll, E),
        KeyBinding::new(main_key!("c"), Copy, E),
        KeyBinding::new(main_key!("x"), Cut, E),
        KeyBinding::new(main_key!("v"), Paste, E),
        KeyBinding::new(main_key!("alt-shift-v"), PasteOther, E),
        KeyBinding::new(main_key!("z"), Undo, E),
        KeyBinding::new(main_key!("shift-z"), Redo, E),
        KeyBinding::new("shift-tab", Outdent, E),
        KeyBinding::new(main_key!("enter"), TickTask, E),
        KeyBinding::new(main_key!("b"), Bold, E),
        KeyBinding::new(main_key!("i"), Italic, E),
        KeyBinding::new(main_key!("u"), Underline, E),
        KeyBinding::new(main_key!("shift-x"), Strikethrough, E),
        KeyBinding::new(main_key!("shift-h"), Highlight, E),
        KeyBinding::new(main_key!("alt-c"), InlineCode, E),
        KeyBinding::new(main_key!("alt-0"), PlainText, E),
        KeyBinding::new(main_key!("alt-1"), Heading1, E),
        KeyBinding::new(main_key!("alt-2"), Heading2, E),
        KeyBinding::new(main_key!("alt-3"), Heading3, E),
        KeyBinding::new(main_key!("alt-l"), BulletedList, E),
        KeyBinding::new(main_key!("alt-n"), NumberedList, E),
        KeyBinding::new(main_key!("alt-t"), TaskList, E),
        KeyBinding::new(main_key!("'"), Quote, E),
        KeyBinding::new(main_key!("alt-shift-c"), CodeBlock, E),
        // After the editor's own keys, so a name takes these first.
        KeyBinding::new("shift-tab", gpui::NoAction, NAME),
        KeyBinding::new("enter", ConfirmName, NAME),
        KeyBinding::new("tab", ConfirmName, NAME),
        KeyBinding::new("escape", CancelName, NAME),
        KeyBinding::new(main_key!("o"), OpenFolder, W),
        KeyBinding::new(main_key!("n"), NewNote, W),
        KeyBinding::new(main_key!("s"), Save, W),
        KeyBinding::new(main_key!("shift-s"), SaveAs, W),
        KeyBinding::new(main_key!("\\"), ToggleSidebar, W),
        KeyBinding::new(main_key!("shift-e"), ToggleFocus, W),
        KeyBinding::new(main_key!("d"), ToggleBookmark, W),
        KeyBinding::new(main_key!("="), ZoomIn, W),
        KeyBinding::new(main_key!("+"), ZoomIn, W),
        KeyBinding::new(main_key!("-"), ZoomOut, W),
        KeyBinding::new(main_key!("0"), ZoomReset, W),
        KeyBinding::new(main_key!(","), OpenSettings, W),
        KeyBinding::new(main_key!("/"), ToggleSource, W),
        KeyBinding::new(main_key!("k"), EditLink, W),
        KeyBinding::new(main_key!("alt-up"), PreviousNote, W),
        KeyBinding::new(main_key!("alt-down"), NextNote, W),
        KeyBinding::new(main_key!("q"), Quit, None),
        KeyBinding::new(main_key!("w"), Quit, None),
        KeyBinding::new("f2", RenameNote, W),
        KeyBinding::new(main_key!("1"), GoToList, W),
        KeyBinding::new("escape", GoToPage, W),
        KeyBinding::new("tab", FocusNext, W),
        KeyBinding::new("shift-tab", FocusPrevious, W),
        // Tab types a tab in a note, so leave it as every Mac text view does.
        KeyBinding::new("ctrl-tab", FocusNext, W),
        KeyBinding::new("ctrl-shift-tab", FocusPrevious, W),
        KeyBinding::new("alt-left", MoveTabBack, TABS),
        KeyBinding::new("alt-up", MoveTabBack, TABS),
        KeyBinding::new("alt-right", MoveTabOn, TABS),
        KeyBinding::new("alt-down", MoveTabOn, TABS),
        KeyBinding::new("up", PreviousNote, LIST),
        KeyBinding::new("down", NextNote, LIST),
        KeyBinding::new("enter", OpenRow, LIST),
        KeyBinding::new("right", OpenBranch, LIST),
        KeyBinding::new("left", CloseBranch, LIST),
        KeyBinding::new("home", FirstNote, LIST),
        KeyBinding::new("end", LastNote, LIST),
        KeyBinding::new("pageup", PreviousNotes, LIST),
        KeyBinding::new("pagedown", NextNotes, LIST),
        KeyBinding::new(main_key!("backspace"), TrashNote, LIST),
        KeyBinding::new(main_key!("z"), PutBack, LIST),
        KeyBinding::new(main_key!("shift-backspace"), TrashNote, W),
        KeyBinding::new(main_key!("shift-m"), MoveNote, W),
        KeyBinding::new(main_key!("shift-o"), ShowFolderOrTag, W),
        KeyBinding::new(main_key!("shift-f"), SearchNotes, W),
        KeyBinding::new(main_key!("p"), FindNote, W),
        KeyBinding::new(main_key!("f"), Find, W),
        KeyBinding::new(main_key!("e"), FindSelection, W),
        KeyBinding::new(main_key!("g"), FindNext, W),
        KeyBinding::new(main_key!("shift-g"), FindPrevious, W),
        // Fields of their own, so after what every field does with these.
        KeyBinding::new("enter", FindNext, FIND),
        KeyBinding::new("shift-enter", FindPrevious, FIND),
        KeyBinding::new("escape", CloseFind, FIND),
        KeyBinding::new("tab", FocusNext, FIND),
        KeyBinding::new("shift-tab", FocusPrevious, FIND),
        KeyBinding::new("enter", OpenFound, SEARCH),
        KeyBinding::new("escape", CloseSearch, SEARCH),
        KeyBinding::new("down", NextNote, SEARCH),
        KeyBinding::new("up", PreviousNote, SEARCH),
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
        KeyBinding::new("escape", CloseSettings, S),
        KeyBinding::new(main_key!(","), OpenSettings, S),
        KeyBinding::new(main_key!("="), ZoomIn, S),
        KeyBinding::new(main_key!("+"), ZoomIn, S),
        KeyBinding::new(main_key!("-"), ZoomOut, S),
        KeyBinding::new(main_key!("0"), ZoomReset, S),
        KeyBinding::new("tab", FocusNext, S),
        KeyBinding::new("shift-tab", FocusPrevious, S),
        KeyBinding::new("down", NextFont, FONTS),
        KeyBinding::new("up", PreviousFont, FONTS),
        KeyBinding::new("tab", NextFont, FONTS),
        KeyBinding::new("shift-tab", PreviousFont, FONTS),
        KeyBinding::new("pagedown", NextFonts, FONTS),
        KeyBinding::new("pageup", PreviousFonts, FONTS),
        KeyBinding::new("enter", ChooseFont, FONTS),
        KeyBinding::new("space", ChooseFont, FONTS),
        KeyBinding::new("escape", CloseFonts, FONTS),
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
    ]);
    if cfg!(target_os = "macos") {
        cx.bind_keys([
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
            KeyBinding::new("cmd-shift-r", RenameNote, W),
            KeyBinding::new("ctrl-n", ChooseNext, FINDER),
            KeyBinding::new("ctrl-p", ChoosePrevious, FINDER),
            KeyBinding::new("pagedown", ChooseNextPage, FINDER),
            KeyBinding::new("pageup", ChoosePreviousPage, FINDER),
            KeyBinding::new("cmd-up", FirstNote, LIST),
            KeyBinding::new("cmd-down", LastNote, LIST),
            KeyBinding::new("cmd-h", Hide, None),
            KeyBinding::new("cmd-alt-h", HideOthers, None),
        ]);
    } else {
        cx.bind_keys([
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
            KeyBinding::new("ctrl-y", Redo, E),
            KeyBinding::new("ctrl-insert", Copy, E),
            KeyBinding::new("shift-insert", Paste, E),
            KeyBinding::new("shift-delete", Cut, E),
        ]);
    }
}

pub fn menus(themes: &Themes, state: &State, pasting: Pasting) -> Vec<Menu> {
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
    app.push(MenuItem::action("Quit notanib", Quit));
    vec![
        Menu::new("notanib").items(app),
        Menu::new("File").items([
            MenuItem::action("New Note", NewNote),
            MenuItem::action("Open Folder\u{2026}", OpenFolder),
            MenuItem::separator(),
            MenuItem::action("Save", Save),
            MenuItem::action("Save As\u{2026}", SaveAs),
            MenuItem::action("Rename\u{2026}", RenameNote),
            MenuItem::action("Move to Folder\u{2026}", MoveNote),
            MenuItem::action("Move to Trash", TrashNote),
            MenuItem::action("Put Back from Trash", PutBack),
            MenuItem::separator(),
            MenuItem::action(
                if cfg!(target_os = "macos") {
                    "Show in Finder"
                } else {
                    "Show in Folder"
                },
                RevealNote,
            ),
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
            MenuItem::action("Find in Note\u{2026}", Find),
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
            MenuItem::action("Show Markdown", ToggleSource).checked(state.source),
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
            MenuItem::action("Go to Notes", GoToList),
            MenuItem::action("Search Notes", SearchNotes),
            MenuItem::action("Find a Note\u{2026}", FindNote),
            MenuItem::action("Show Folder or Tag\u{2026}", ShowFolderOrTag),
            MenuItem::separator(),
            MenuItem::action("Previous Note", PreviousNote),
            MenuItem::action("Next Note", NextNote),
            MenuItem::separator(),
            MenuItem::action("Larger Text", ZoomIn),
            MenuItem::action("Smaller Text", ZoomOut),
            MenuItem::action("Normal Size", ZoomReset),
            MenuItem::separator(),
            MenuItem::submenu(theme_menu(themes)),
        ]),
    ]
}

fn theme_menu(themes: &Themes) -> Menu {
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
        MenuItem::action("Add a Theme\u{2026}", InstallTheme),
        MenuItem::action("Show Added Themes", ShowThemes),
    ]);
    Menu::new("Theme").items(items)
}
