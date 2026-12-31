//! Everything notanib can be told to do, in one table. The command palette, the
//! shortcuts in Settings, the hints beside menus and buttons, and the shortcuts
//! file all read it, so a new command is one more line here.

use crate::config::Pasting;
use crate::editor::*;
use crate::keys::{CloseTab, CloseWindow, EnterFullScreen, Minimize, Quit};
use crate::workspace::*;
use gpui::Action;

/// Where a shortcut works.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    /// Where there is something to write in.
    Writing,
    /// Wherever the notes are.
    Notes,
    /// In Settings too.
    Anywhere,
}

/// What has to be there for a command to do something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Needs {
    Nothing,
    Folder,
    Note,
    /// Some of it selected.
    Words,
    Table,
    /// A note that was just moved to the trash.
    Trashed,
    /// The caret is at one.
    Link,
    /// A link was followed.
    Back,
}

pub struct Command {
    /// What the shortcuts file calls it. These stay as they are: people have
    /// them in their files.
    pub id: &'static str,
    name: &'static str,
    /// Other words that someone may look for it by.
    pub also: &'static str,
    pub place: Place,
    pub needs: Needs,
    pub action: fn() -> Box<dyn Action>,
    /// Ours, the first one shown. `main` is Command on a Mac, Control elsewhere.
    pub keys: &'static [&'static str],
    /// Every program has the same for it, so it isn't anyone's to change.
    pub fixed: bool,
}

impl Command {
    pub fn name(&self, pasting: Pasting) -> &'static str {
        if self.id == "paste-other" {
            pasting.other().name()
        } else {
            self.name
        }
    }
}

macro_rules! command {
    ($id:literal, $name:expr, $also:literal, $place:ident, $needs:ident, $action:expr, $keys:expr) => {
        Command {
            id: $id,
            name: $name,
            also: $also,
            place: Place::$place,
            needs: Needs::$needs,
            action: || Box::new($action),
            keys: &$keys,
            fixed: false,
        }
    };
    (fixed $($rest:tt)*) => {
        Command {
            fixed: true,
            ..command!($($rest)*)
        }
    };
}

const MAC: bool = cfg!(target_os = "macos");
const FULL_SCREEN: [&str; 1] = [if MAC { "ctrl+main+f" } else { "f11" }];
// Where they aren't a Mac's own, the keys that Windows and Linux know them by.
/// From anywhere, whatever program is in front. See ready.rs.
const QUICK_NOTE: &[&str] = if MAC || cfg!(windows) {
    &["ctrl+shift+space"]
} else {
    &[]
};
const PALETTE: &[&str] = if MAC {
    &["main+shift+p"]
} else {
    &["main+shift+p", "f1"]
};
const RENAME: &[&str] = if MAC {
    &["f2", "main+shift+r"]
} else {
    &["f2"]
};
const REDO: &[&str] = if MAC {
    &["main+shift+z"]
} else {
    &["main+shift+z", "ctrl+y"]
};
const COPY: &[&str] = if MAC {
    &["main+c"]
} else {
    &["main+c", "ctrl+insert"]
};
const PASTE: &[&str] = if MAC {
    &["main+v"]
} else {
    &["main+v", "shift+insert"]
};
const CUT: &[&str] = if MAC {
    &["main+x"]
} else {
    &["main+x", "shift+delete"]
};
pub const REVEAL: &str = if MAC {
    "Show in Finder"
} else if cfg!(windows) {
    "Show in File Explorer"
} else {
    "Show in Folder"
};
/// What this computer is called in a sentence.
pub const COMPUTER: &str = if MAC {
    "Mac"
} else if cfg!(windows) {
    "PC"
} else {
    "computer"
};
/// Where a thrown away note is, and the same with its name as a name.
pub const BIN: &str = if cfg!(windows) {
    "the Recycle Bin"
} else {
    "the trash"
};
pub const TRASH: &str = if cfg!(windows) {
    "the Recycle Bin"
} else {
    "the Trash"
};
pub const THROW: &str = if cfg!(windows) {
    "Move to Recycle Bin"
} else {
    "Move to Trash"
};
const PUT_BACK: &str = if cfg!(windows) {
    "Put Back from Recycle Bin"
} else {
    "Put Back from Trash"
};
const QUIT: &str = if cfg!(windows) {
    "Exit"
} else {
    "Quit notanib"
};

/// A Mac's keys, and those for everyone else. There Ctrl with Alt is how many
/// keyboards write a sign, so no command of ours asks for the two.
const fn on_mac(
    mac: &'static [&'static str],
    elsewhere: &'static [&'static str],
) -> &'static [&'static str] {
    if MAC { mac } else { elsewhere }
}
const SHORTCUTS: &[&str] = on_mac(&["main+alt+/"], &["main+shift+/"]);
const TWO: &[&str] = on_mac(&["main+alt+\\"], &["main+shift+\\"]);
const LEFT: &[&str] = on_mac(&["main+alt+left"], &[]);
const RIGHT: &[&str] = on_mac(&["main+alt+right"], &[]);
const NEXT_TAB: &[&str] = on_mac(&["main+shift+]"], &["ctrl+tab", "main+shift+]"]);
const PREVIOUS_TAB: &[&str] = on_mac(&["main+shift+["], &["ctrl+shift+tab", "main+shift+["]);
const IN_FINDER: &[&str] = on_mac(&["main+alt+r"], &[]);
const PREVIOUS: &[&str] = on_mac(&["main+alt+up"], &["alt+up"]);
const NEXT: &[&str] = on_mac(&["main+alt+down"], &["alt+down"]);
const REPLACE: &[&str] = on_mac(&["main+alt+f"], &["main+h"]);
const PASTE_OTHER: &[&str] = on_mac(&["main+alt+shift+v"], &["main+shift+v"]);
const CODE: &[&str] = on_mac(&["main+alt+c"], &["main+shift+c"]);
const TEXT: &[&str] = on_mac(&["main+alt+0"], &["main+shift+0"]);
const TITLE: &[&str] = on_mac(&["main+alt+1"], &["main+shift+1"]);
const HEADING: &[&str] = on_mac(&["main+alt+2"], &["main+shift+2"]);
const SUBHEADING: &[&str] = on_mac(&["main+alt+3"], &["main+shift+3"]);
const BULLETS: &[&str] = on_mac(&["main+alt+l"], &["main+shift+8"]);
const NUMBERS: &[&str] = on_mac(&["main+alt+n"], &["main+shift+7"]);
const TASKS: &[&str] = on_mac(&["main+alt+t"], &["main+shift+9"]);
const CODE_BLOCK: &[&str] = on_mac(&["main+alt+shift+c"], &[]);

#[rustfmt::skip]
pub const GROUPS: [(&str, &[Command]); 9] = [
    ("General", &[
        command!("command-palette", "Command Palette", "commands", Anywhere, Nothing, ShowCommands, PALETTE),
        command!("settings", "Settings\u{2026}", "preferences appearance light dark font editing", Anywhere, Nothing, OpenSettings, ["main+,"]),
        command!("keyboard-shortcuts", "Keyboard Shortcuts", "keys keybindings help", Anywhere, Nothing, ShowShortcuts, SHORTCUTS),
        command!("version-history-settings", "Version History Settings", "keep how long delete previous versions", Anywhere, Nothing, ShowVersionSettings, []),
        command!("switch-theme", "Switch Theme\u{2026}", "colors colours", Anywhere, Nothing, SwitchTheme, []),
        command!("add-theme", "Add a Theme\u{2026}", "colors colours install", Anywhere, Nothing, InstallTheme, []),
        command!("show-added-themes", "Show Added Themes", "folder", Anywhere, Nothing, ShowThemes, []),
        command!("larger-text", "Larger Text", "zoom in bigger font size", Anywhere, Nothing, ZoomIn, ["main+=", "main++"]),
        command!("smaller-text", "Smaller Text", "zoom out font size", Anywhere, Nothing, ZoomOut, ["main+-"]),
        command!("normal-size", "Normal Size", "zoom reset font text", Anywhere, Nothing, ZoomReset, ["main+0"]),
        command!("full-screen", "Full Screen", "window", Anywhere, Nothing, EnterFullScreen, FULL_SCREEN),
        command!("minimize", "Minimize", "window", Anywhere, Nothing, Minimize, ["main+m"]),
        command!(fixed "close-tab", "Close Tab", "page", Anywhere, Nothing, CloseTab, ["main+w"]),
        command!(fixed "close-window", "Close Window", "", Anywhere, Nothing, CloseWindow, ["main+shift+w"]),
        command!(fixed "quit", QUIT, "close exit quit", Anywhere, Nothing, Quit, ["main+q"]),
    ]),
    ("View", &[
        command!("toggle-focus", "Toggle Focus Mode", "distraction free", Notes, Folder, ToggleFocus, ["main+shift+e"]),
        command!("two-pages", "Two Pages", "side by side split pane beside second", Notes, Note, TwoPages, TWO),
        command!("left-page", "Go to Left Page", "side by side pane", Notes, Note, LeftPage, LEFT),
        command!("right-page", "Go to Right Page", "side by side pane", Notes, Note, RightPage, RIGHT),
        #[cfg(not(target_os = "macos"))]
        command!("other-page", "Go to Other Page", "side by side pane left right", Notes, Note, OtherPage, ["f6"]),
        command!("new-tab", "New Tab\u{2026}", "open note", Notes, Note, NewTab, ["main+t"]),
        command!("next-tab", "Next Tab", "", Notes, Note, NextTab, NEXT_TAB),
        command!("previous-tab", "Previous Tab", "", Notes, Note, PreviousTab, PREVIOUS_TAB),
        command!("toggle-sidebar", "Toggle Sidebar", "show or hide notes list", Notes, Folder, ToggleSidebar, ["main+\\"]),
        command!("outline", "Outline and Backlinks", "headings contents links here panel", Notes, Note, ToggleOutline, []),
        command!("toggle-formatting-bar", "Toggle Formatting Bar", "show or hide tools", Notes, Folder, ToggleFormatBar, ["main+shift+b"]),
        command!("toggle-markdown", "Toggle Markdown", "show source plain text", Notes, Folder, ToggleSource, ["main+/"]),
        command!("show-timeline", "Show Timeline", "view tab dates", Notes, Folder, ShowTimeline, ["main+2"]),
        command!("show-folders", "Show Folders", "view tab", Notes, Folder, ShowFolders, ["main+3"]),
        command!("show-bookmarks", "Show Bookmarks", "view tab ribbon", Notes, Folder, ShowBookmarks, ["main+4"]),
        command!("show-folder-or-tag", "Show Folder or Tag\u{2026}", "filter", Notes, Folder, ShowFolderOrTag, ["main+shift+o"]),
        command!("go-to-notes", "Go to Notes", "list sidebar", Notes, Folder, GoToList, ["main+1"]),
        command!("reset-sidebar-width", "Reset Sidebar Width", "size", Notes, Folder, ResetSidebar, []),
    ]),
    ("Notes", &[
        command!("new-note", "New Note", "create file", Notes, Nothing, NewNote, ["main+n"]),
        command!("quick-note", "Quick Note", "jot capture slip paper", Anywhere, Nothing, QuickNote, QUICK_NOTE),
        command!("new-from-template", "Choose a Template\u{2026}", "new from template meeting project journal start", Notes, Folder, NewFromTemplate, ["main+shift+n"]),
        command!("open-folder", "Add Folder\u{2026}", "open directory where notes are kept", Anywhere, Nothing, OpenFolder, ["main+o"]),
        command!("remove-folder", "Remove Folder\u{2026}", "manage directory where notes are kept", Anywhere, Folder, RemoveFolder, []),
        command!("collapse-folders", "Collapse All Folders", "close tree", Notes, Folder, CollapseFolders, []),
        command!("expand-folders", "Expand All Folders", "open tree", Notes, Folder, ExpandFolders, []),
        command!("save", "Save", "file", Notes, Note, Save, ["main+s"]),
        command!("save-as", "Save As\u{2026}", "file copy", Notes, Note, SaveAs, ["main+shift+s"]),
        command!("save-as-template", "Save as Template", "make keep reuse", Notes, Note, SaveAsTemplate, []),
        command!("export-pdf", "Export as PDF\u{2026}", "print save file", Notes, Note, ExportPdf, []),
        command!("edit-template", "Manage Templates\u{2026}", "edit template change journal meeting project", Anywhere, Folder, EditTemplate, []),
        command!("rename", "Rename\u{2026}", "title name file", Notes, Note, RenameNote, RENAME),
    command!("version-history", "Version History", "previous versions restore compare past", Notes, Note, ShowVersions, []),
        command!("toggle-bookmark", "Toggle Bookmark", "add or remove ribbon", Notes, Note, ToggleBookmark, ["main+d"]),
        command!("move-to-folder", "Move to Folder\u{2026}", "file", Notes, Note, MoveNote, ["main+shift+m"]),
        command!("move-to-trash", THROW, "delete remove trash", Notes, Note, TrashNote, []),
        command!("put-back", PUT_BACK, "undo delete restore", Notes, Trashed, PutBack, []),
        command!("show-in-finder", REVEAL, "file reveal", Notes, Note, RevealNote, IN_FINDER),
        command!("previous-note", "Previous Note", "up", Notes, Note, PreviousNote, PREVIOUS),
        command!("next-note", "Next Note", "down", Notes, Note, NextNote, NEXT),
    ]),
    ("Find", &[
        command!("search-notes", "Search Notes", "find a note all go to open quick previous versions", Anywhere, Folder, SearchNotes, ["main+p", "main+shift+f"]),
        command!("find-in-note", "Find in Note\u{2026}", "search", Notes, Note, Find, ["main+f"]),
        command!("replace-in-note", "Replace in Note\u{2026}", "find change swap substitute", Notes, Note, Replace, REPLACE),
        command!("find-next", "Find Next", "search", Notes, Note, FindNext, []),
        command!("find-previous", "Find Previous", "search", Notes, Note, FindPrevious, []),
        command!("open-link", "Open Link", "go to follow note web address", Notes, Link, OpenLink, []),
        command!("open-link-beside", "Open Link Beside", "go to follow note two pages", Notes, Link, OpenLinkBeside, []),
        command!("go-back", "Go Back", "previous note link return", Notes, Back, GoBack, []),
        command!("find-selected-words", "Find Selected Words", "search selection", Notes, Words, FindSelection, ["main+e"]),
    ]),
    ("Edit", &[
        command!(fixed "undo", "Undo", "", Writing, Note, Undo, ["main+z"]),
        command!(fixed "redo", "Redo", "", Writing, Note, Redo, REDO),
        command!(fixed "cut", "Cut", "", Writing, Words, Cut, CUT),
        command!(fixed "copy", "Copy", "", Writing, Words, Copy, COPY),
        command!(fixed "paste", "Paste", "", Writing, Note, Paste, PASTE),
        command!("paste-other", "Paste and Match Style", "plain text formatting", Writing, Note, PasteOther, PASTE_OTHER),
        command!(fixed "select-all", "Select All", "", Writing, Note, SelectAll, ["main+a"]),
        command!("uppercase", "UPPERCASE", "change case capitals", Writing, Words, Uppercase, []),
        command!("lowercase", "lowercase", "change case small", Writing, Words, Lowercase, []),
        command!("capitalize", "Capitalize", "change case title", Writing, Words, Capitalize, []),
    ]),
    ("Format", &[
        command!("bold", "Bold", "strong", Writing, Note, Bold, ["main+b"]),
        command!("italic", "Italic", "emphasis", Writing, Note, Italic, ["main+i"]),
        command!("underline", "Underline", "", Writing, Note, Underline, ["main+u"]),
        command!("strikethrough", "Strikethrough", "", Writing, Note, Strikethrough, ["main+shift+x"]),
        command!("highlight", "Highlight", "mark", Writing, Note, Highlight, ["main+shift+h"]),
        command!("code", "Code", "monospace", Writing, Note, InlineCode, CODE),
        command!("superscript", "Superscript", "", Writing, Note, Superscript, []),
        command!("subscript", "Subscript", "", Writing, Note, Subscript, []),
        command!("link", "Link\u{2026}", "web address url", Notes, Note, EditLink, ["main+k"]),
    ]),
    ("Paragraph", &[
        command!("text", "Text", "plain body paragraph", Writing, Note, PlainText, TEXT),
        command!("title", "Title", "heading 1", Writing, Note, Heading1, TITLE),
        command!("heading", "Heading", "heading 2", Writing, Note, Heading2, HEADING),
        command!("subheading", "Subheading", "heading 3", Writing, Note, Heading3, SUBHEADING),
        command!("bulleted-list", "Bulleted List", "", Writing, Note, BulletedList, BULLETS),
        command!("numbered-list", "Numbered List", "", Writing, Note, NumberedList, NUMBERS),
        command!("task-list", "Task List", "todo checkbox", Writing, Note, TaskList, TASKS),
        command!("tick-task", "Tick Task", "todo checkbox done", Writing, Note, TickTask, ["main+enter"]),
        command!("indent", "Indent", "list", Writing, Note, Indent, ["main+]"]),
        command!("outdent", "Outdent", "list", Writing, Note, Outdent, ["main+["]),
        command!("quote", "Quote", "", Writing, Note, Quote, ["main+'"]),
        command!("code-block", "Code Block", "", Writing, Note, CodeBlock, CODE_BLOCK),
        command!("note-box", "Note Box: Note", "callout", Writing, Note, NoteBox, []),
        command!("tip-box", "Note Box: Tip", "callout", Writing, Note, TipBox, []),
        command!("important-box", "Note Box: Important", "callout", Writing, Note, ImportantBox, []),
        command!("warning-box", "Note Box: Warning", "callout", Writing, Note, WarningBox, []),
        command!("caution-box", "Note Box: Caution", "callout", Writing, Note, CautionBox, []),
    ]),
    ("Insert", &[
        command!("insert-line", "Insert Line", "rule divider", Writing, Note, InsertLine, []),
        command!("insert-table", "Insert Table", "", Writing, Note, InsertTable, []),
        command!("insert-picture", "Insert Picture\u{2026}", "image photo", Notes, Note, InsertPicture, []),
        command!("insert-date", "Insert Date", "today day", Writing, Note, InsertDate, []),
        command!("insert-footnote", "Insert Footnote", "", Writing, Note, InsertFootnote, []),
    ]),
    ("Table", &[
        command!("row-above", "Row Above", "table add insert", Writing, Table, RowAbove, []),
        command!("row-below", "Row Below", "table add insert", Writing, Table, RowBelow, []),
        command!("column-before", "Column Before", "table add insert", Writing, Table, ColumnBefore, []),
        command!("column-after", "Column After", "table add insert", Writing, Table, ColumnAfter, []),
        command!("align-left", "Align Left", "table column", Writing, Table, AlignLeft, []),
        command!("align-center", "Align Center", "table column", Writing, Table, AlignCenter, []),
        command!("align-right", "Align Right", "table column", Writing, Table, AlignRight, []),
        command!("delete-row", "Delete Row", "table remove", Writing, Table, DeleteRow, []),
        command!("delete-column", "Delete Column", "table remove", Writing, Table, DeleteColumn, []),
        command!("delete-table", "Delete Table", "remove", Writing, Table, DeleteTable, []),
    ]),
];

/// What the palette starts with. The others follow as they are above.
const FIRST: [&str; 8] = [
    "toggle-focus",
    "toggle-sidebar",
    "toggle-bookmark",
    "switch-theme",
    "show-timeline",
    "show-folders",
    "show-bookmarks",
    "toggle-formatting-bar",
];

pub fn all() -> impl Iterator<Item = &'static Command> {
    GROUPS.iter().flat_map(|(_, commands)| commands.iter())
}

pub fn named(id: &str) -> Option<&'static Command> {
    all().find(|command| command.id == id)
}

/// In the order of the palette, without the palette itself.
pub fn for_palette() -> impl Iterator<Item = &'static Command> {
    let first = FIRST.into_iter().filter_map(named);
    let rest = all().filter(|it| !FIRST.contains(&it.id) && it.id != "command-palette");
    first.chain(rest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_command_has_a_name_of_its_own() {
        let ids: HashSet<_> = all().map(|it| it.id).collect();
        let names: HashSet<_> = all().map(|it| it.name).collect();
        assert_eq!((ids.len(), names.len()), (all().count(), all().count()));
        assert_eq!(for_palette().count(), all().count() - 1);
        assert!(FIRST.iter().all(|id| named(id).is_some()));
    }
}
