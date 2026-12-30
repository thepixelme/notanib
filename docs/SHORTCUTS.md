# Shortcuts

Everything in notanib can be done from the keyboard. ⇧⌘P opens every command, and ⌥⌘/ opens every shortcut, in **Settings, Shortcuts**.

## Change one

Press a command in **Settings, Shortcuts**, or go to it with the arrow keys and press Return. Then press the new keys.

- If another command has them, notanib says which, and asks. *Use it here* takes them from the other one.
- Esc keeps the old keys. Delete leaves the command without any.
- *Use the original shortcuts* brings all of them back. *Undo*, straight after, brings yours back.

Some keys can't be used: a letter by itself, what the system needs for itself, and what is the same in every program, such as ⌘C.

## The file

What you changed is in `shortcuts.toml`, beside [the settings file](ARCHITECTURE.md#where-things-are-kept). *Show the file* opens its folder. Only changes are in it, so it is short, and someone else can use a copy of it:

```toml
notanib-shortcuts = 1
toggle-focus = "cmd+shift+j"
bold = ""
```

`""` means no shortcut. `cmd` is Ctrl on Windows and Linux. The names are in [`commands.rs`](../crates/app/src/commands.rs). A change to the file is in use as soon as you come back to notanib. A line that can't be used is left out and stays in the file, and a message says why.

## How the keys were chosen

Checked on 2026-12-29 against the system shortcuts of macOS 27, and the default keys of Zed and VS Code 1.151. Where they differ, what writers and Mac users expect wins.

| Command | Key | Zed | VS Code |
| --- | --- | --- | --- |
| Command Palette | ⇧⌘P | Same | Same |
| Find a Note | ⌘P | Same, files | Same, files |
| Settings | ⌘, | Same | Same |
| Search Notes | ⇧⌘F | Same | Same |
| Find in Note | ⌘F | Same | Same |
| Find Selected Words | ⌘E | Same | Same |
| Larger, Smaller, Normal | ⌘=, ⌘-, ⌘0 | Same | ⌘= and ⌘- |
| Indent, Outdent | ⌘], ⌘[ | Same | Same |
| Show in Finder | ⌥⌘R | Same | Same |
| Full Screen | ⌃⌘F | Same | Same |
| Keyboard Shortcuts | ⌥⌘/ | ⌘K ⌘S | ⌘K ⌘S |
| Toggle Sidebar | ⌘\ | ⌘B | ⌘B |
| Today's Journal Entry | ⌘J | Bottom panel | Bottom panel |
| New from Template | ⇧⌘N | New window | New window |
| New Thought, from any program | ⌃⇧Space | Words to finish with | Free on a Mac |
| Timeline, Folders, Bookmarks | ⌘2, ⌘3, ⌘4 | Second to fourth pane | Second to fourth group |
| Two Pages | ⌥⌘\ | ⌘\ splits | ⌘\ splits |
| Left Page, Right Page | ⌥⌘←, ⌥⌘→ | Previous, next tab | Previous, next tab |
| New Tab | ⌘T | A name in the project | A name in the project |
| Next Tab, Previous Tab | ⇧⌘], ⇧⌘[ | Same | Same |
| Close Tab, Close Window | ⌘W, ⇧⌘W | Same | Same |

- ⌘B is bold and ⌘K is a link for anyone who writes, so the keys that start with them there can't be ours.
- ⌃⇧Space works in every program: [how it was chosen](QUICK-CAPTURE.md#the-shortcut).
- ⌘W closes the tab, or the window when only one note is open, as in a browser. ⇧⌘W always closes the window, and ⌘Q quits. Without a menu bar icon, as on Windows and Linux so far, both end the app.
- ⇧⌘/ is the Help menu on a Mac. Ours is ⌥⌘/ instead.
- ⌘J is for the panel under the text in both, which notanib doesn't have. ⇧⌘N is beside ⌘N, and there is only one window.
- On Windows and Linux, F1 opens the commands, F11 fills the screen and ⇧F10 opens the menu, as in both.
- Switch Theme, Move to Trash, Find Next and Find Previous come without keys, as the owner decided on 2026-12-29. They are in the menus and the command palette, and can be given keys. In the find bar, Return and ⇧Return go to the next and the previous place.

**To settle before the Linux version:** some desktops use Ctrl+Alt with an arrow, T or L themselves.
