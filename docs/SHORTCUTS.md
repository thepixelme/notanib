# Shortcuts

Everything in notanib can be done from the keyboard. ⇧⌘P opens every command, and ⌥⌘/ opens every shortcut, in **Settings, Shortcuts**.

## All of them

`⌘` is `Ctrl` on Windows and Linux. Where a Mac has `⌥⌘`, they have [other keys](#other-keys-on-windows-and-linux).

| | |
| --- | --- |
| `⇧⌘P` | Every command, found by typing its name |
| `⌥⌘/` | Every shortcut, to look up or change |
| `⌘/` | Show the Markdown, or the formatted text |
| `⌘B`, `⌘I`, `⌘U`, `⇧⌘X`, `⇧⌘H`, `⌥⌘C` | Bold, italic, underline, strikethrough, highlight, code |
| `⌘K` | Make, change or remove a link. `⌘`-click opens one |
| `⌥⌘1`, `⌥⌘2`, `⌥⌘3`, `⌥⌘0` | Title, heading, subheading, plain text |
| `⌥⌘L`, `⌥⌘N`, `⌥⌘T` | List, numbered list, tasks |
| `⌘'`, `⌥⇧⌘C` | Quote, block of code |
| `⌘↩` | Tick a task |
| `Tab`, `⇧Tab` | Move a list item in, out. In a table, next and previous cell |
| `⌘]`, `⌘[` | Move a list item in, out |
| `⌘N` | New note |
| `⇧⌘N` | Choose a template for a new note |
| `⌃⇧Space` (Mac, Windows) | Quick Note, from any program |
| `⌥⌘\` | Two notes side by side, or one again |
| `⌥⌘←`, `⌥⌘→` | Write on the left page, the right page |
| `⌘T` | Open a note in a new tab |
| `⇧⌘]`, `⇧⌘[` | Next, previous tab |
| `⌘↩` in the list | Open the note beside the one that is open |
| `⌘O` | Add a folder |
| `⌘S`, `⇧⌘S` | Save, save as |
| `⌘P` or `⇧⌘F` | Search the notes and their previous versions, or go to a note by its name |
| `⌘D` | Give the note a ribbon, or take it away |
| `⇧⌘E` | Focus: only the page. `Esc` goes back |
| `⌘F` | Find in the note |
| `↩`, `⇧↩` in the find bar | Next, previous place found |
| `⌥⌘F` | Replace in the note |
| `↩`, `⌘↩` in the row for replacing | Replace this one, all of them |
| `⌘E` | Find the selected words |
| `⇧⌘O` | Show a folder or a tag |
| `F2`, `⇧⌘R` (Mac) | Rename |
| `⇧⌘M` | Move to a folder, or a new one |
| `⌘Z` in the list | Put back the note that was just moved to the trash |
| `⌥⌘↑`, `⌥⌘↓` | Previous, next note |
| `⌥⌘R` | Show the file in the Finder |
| `⌘1`, `Esc` | Go to the list, back to the page |
| `⌘2`, `⌘3`, `⌘4` | Timeline, Folders, Bookmarks |
| `←`, `→` in the list | Close, open a folder |
| `⌥↑`, `⌥↓` in Bookmarks | Move the bookmark, in your own order. A mouse can drag it |
| `⌥←`, `⌥→` on a tab | Move the tab. A mouse can drag it |
| `⌃Tab`, `⌃⇧Tab` (Mac) | Next, previous part of the window |
| `⌘\`, `⇧⌘B` | Show or hide the list, the formatting bar |
| `←`, `→` on the edge of the list | Make it narrower, wider |
| `⌃↩` (Mac), `⇧F10` | The right-click menu, at the caret |
| `⌃⌘F`, `⌘M` | Full screen (`F11` on Windows and Linux), minimize |
| `⌘+`, `⌘-`, `⌘0` | Text size |
| `⇧⌥⌘V` | Paste the other way: with its style, or as plain text |
| `⌘,` | Settings |
| `⌘W`, `⇧⌘W`, `⌘Q` | Close the tab, or the window with only one note open. Close the window. Quit |

In the text, keys do what they do in any Mac text view: `⌥` moves by word and paragraph, `⌘` to the ends of the row and the note, `⇧` selects, and `Home`, `End`, `Page Up` and `Page Down` look around without moving the caret. `⌃L` brings the caret to the middle.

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
| Settings | ⌘, | Same | Same |
| Search Notes | ⌘P, ⇧⌘F | Same, ⌘P for files | Same, ⌘P for files |
| Find in Note | ⌘F | Same | Same |
| Replace in Note | ⌥⌘F | ⇧⌘H, and ⌥⌘F looks through the project | Same |
| Find Selected Words | ⌘E | Same | Same |
| Larger, Smaller, Normal | ⌘=, ⌘-, ⌘0 | Same | ⌘= and ⌘- |
| Indent, Outdent | ⌘], ⌘[ | Same | Same |
| Show in Finder | ⌥⌘R | Same | Same |
| Full Screen | ⌃⌘F | Same | Same |
| Keyboard Shortcuts | ⌥⌘/ | ⌘K ⌘S | ⌘K ⌘S |
| Toggle Sidebar | ⌘\ | ⌘B | ⌘B |
| Choose a Template | ⇧⌘N | New window | New window |
| Quick Note, from any program | ⌃⇧Space | Words to finish with | Free on a Mac |
| Timeline, Folders, Bookmarks | ⌘2, ⌘3, ⌘4 | Second to fourth pane | Second to fourth group |
| Two Pages | ⌥⌘\ | ⌘\ splits | ⌘\ splits |
| Left Page, Right Page | ⌥⌘←, ⌥⌘→ | Previous, next tab | Previous, next tab |
| New Tab | ⌘T | A name in the project | A name in the project |
| Next Tab, Previous Tab | ⇧⌘], ⇧⌘[ | Same | Same |
| Close Tab, Close Window | ⌘W, ⇧⌘W | Same | Same |

- ⌘B is bold and ⌘K is a link for anyone who writes, so the keys that start with them there can't be ours.
- ⌃⇧Space works in every program: [how it was chosen](QUICK-NOTE.md#the-shortcut).
- ⌘W closes the tab, or the window when only one note is open, as in a browser. ⇧⌘W always closes the window, and ⌘Q quits. On Windows ⌘W and ⇧⌘W leave notanib waiting beside the clock, and Ctrl+Q ends it. Without the nib there or in the menu bar, as on Linux so far, both end the app.
- ⇧⌘/ is the Help menu on a Mac. Ours is ⌥⌘/ instead.
- ⇧⌘N is beside ⌘N, which starts a blank note, and there is only one window.
- On Windows and Linux, F1 opens the commands, F11 fills the screen and ⇧F10 opens the menu, as in both.
- Switch Theme, Move to Trash, Find Next and Find Previous come without keys, as the owner decided on 2026-12-29. They are in the menus and the command palette, and can be given keys. In the find bar, Return and ⇧Return go to the next and the previous place.

## Other keys on Windows and Linux

⌘ is Ctrl there, ⇧ is Shift and ⌥ is Alt. Ctrl with Alt is how many European keyboards write a sign, such as € or @, so no command asks for the two together (2026-12-30). These are other keys than on a Mac:

| Command | Windows and Linux | Mac |
| --- | --- | --- |
| Replace in Note | Ctrl+H | ⌥⌘F |
| Paste the other way | Ctrl+Shift+V | ⇧⌥⌘V |
| Code | Ctrl+Shift+C | ⌥⌘C |
| Text, Title, Heading, Subheading | Ctrl+Shift+0, 1, 2, 3 | ⌥⌘0, 1, 2, 3 |
| Numbered List, Bulleted List, Task List | Ctrl+Shift+7, 8, 9 | ⌥⌘N, ⌥⌘L, ⌥⌘T |
| Two Pages | Ctrl+Shift+\ | ⌥⌘\ |
| Go to the other page | F6 | ⌥⌘←, ⌥⌘→ |
| Previous Note, Next Note | Alt+Up, Alt+Down | ⌥⌘↑, ⌥⌘↓ |
| Next Tab, Previous Tab | Ctrl+Tab, Ctrl+Shift+Tab, and Ctrl+Shift+], [ | ⇧⌘], ⇧⌘[ |
| Keyboard Shortcuts | Ctrl+Shift+/ | ⌥⌘/ |
| Quick Note, from any program | Ctrl+Shift+Space | ⌃⇧Space |
| Show in File Explorer, Code Block | In the menus only | ⌥⌘R, ⇧⌥⌘C |

- On Windows, Alt shows the menus, and a letter with it opens one.
- Ctrl+Tab goes from tab to tab, as everywhere there. On a Mac it goes through the parts of the window. Ctrl+1 goes to the list, and Tab goes on from it.
- In Bookmarks in the writer's own order, and in the list of Folders, Alt with an arrow moves the row that has the keyboard.
- Two can fail, and Settings can change them. Windows can take Ctrl+Shift+0 for changing the keyboard's language, where there is more than one. On a German keyboard Ctrl+Shift+7 is Ctrl+/, which shows the Markdown.
- Another program may have Ctrl+Shift+Space already. notanib then says so.
