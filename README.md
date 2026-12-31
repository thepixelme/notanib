# notanib

A fast, quiet Markdown notes app for the desktop, written in Rust with [GPUI](https://gpui.rs).

Open it. Start writing. Enjoy writing.

The name joins *nota*, Italian for note, and *nib*, the point of a pen. The aim is a fine writing instrument for the digital world: [why](docs/VISION.md).

![notanib in the light](docs/images/light.png)

The same note as Markdown, one key away:

![The same note as Markdown](docs/images/markdown.png)

notanib opens your folders of Markdown files and lets you write in them. The files are the notes: there is no database, account or format of its own, and any other program can read and change them.

## Status

notanib runs on macOS and Windows. It is most used on a Mac. On Windows 11 it passes its tests and was tried on one computer. Linux isn't ready: it was only built and started there.

There is no release yet. For now, [build it yourself](#build-it).

## What it does

- Lists the notes in [as many folders as you like](docs/FOLDERS.md), wherever they are: by date, by folder, or just the ones you gave a ribbon, in the order you choose. Creates, renames and saves them.
- Finds any note by its name or a few words it says, with or without accents, a few thousandths of a second after each letter. "dep" finds "đẹp".
- Replaces words, one at a time or everywhere in a note, and one Undo brings them all back.
- Finds what you deleted, too: a search also looks through what your notes used to say.
- Opens each note where you left it.
- Starts a blank note, or one from [a template](docs/TEMPLATES.md): a journal page, a meeting, a project or your own. An empty note can still take a template.
- Takes a [Quick Note](docs/QUICK-NOTE.md) from any program with `⌃⇧Space` (`Ctrl+Shift+Space` on Windows), and waits in the menu bar or beside the clock when its window is closed.
- Shows two notes side by side, or one note twice, each page with its own tabs. Markdown is on or off for each tab.
- Shows the outline of a note on the right, and under it the notes that link to it. Press a heading to go there.
- Keeps what notes used to say in [Version History](docs/HISTORY.md), on your own computer. Compare a version with the note, and bring back one paragraph or all of it.
- [Links notes to each other](docs/LINKS.md): type `[[` and choose one. The links follow when a note is renamed or moved.
- Saves a note as [a PDF](docs/PDF.md) that looks as it does on your page, on US Letter or A4.
- Moves notes between folders and to the system's trash, and puts them back.
- Hides everything but the page when you press `⇧⌘E`. `Esc` brings it back.
- Shows one folder, or one `#tag` written in the text, when you ask for it.
- Shows formatted text while the file stays plain Markdown. No marks, no preview pane: a heading looks like a heading, and you type in it.
- Shows every mark instead when you press `⌘/`. Same note, same place, same undo.
- Shows all of Markdown: tables you type in, pictures, footnotes, note boxes, lines, web addresses. A menu puts them in for you.
- Formats from a menu, the keyboard or a small bar you can show, and turns Markdown you type into what it means.
- Changes nothing in a file that you didn't change.
- Moves by character as you see it, so accents, Vietnamese and emoji behave.
- Saves by itself a second after you pause, and when you leave the note or the window.
- Never overwrites a change made elsewhere. It asks which version to keep, or keeps both.
- Keeps a recovery copy whenever a note can't be saved.
- Follows the system's light and dark appearance.
- Comes with five themes, and takes your own: a theme is a small text file you can edit and share.

![Finding a note by a phrase](docs/images/search.png)

It has no telemetry and never uses the network.

## Shortcuts

`⌘` is `Ctrl` on Windows and Linux. Where a Mac has `⌥⌘`, they have [other keys](docs/SHORTCUTS.md#other-keys-on-windows-and-linux).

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

A right-click in the text opens a menu for what is under the pointer: cut, copy and paste, formatting, links, changing capitals, or putting something in.

Pasting brings in only the words. *Paste and Match Style*, in that menu and in Edit, keeps headings, bold, lists and links too, in your note's own fonts. Settings can make that the usual way.

Settings are under your notes, and at the top of the window while the notes are hidden. *General* can open notanib when your Mac starts, which it doesn't until you ask. *Folders* has the folders your notes are in, and which one new notes go in. *Appearance* has the theme, light or dark or as your computer is, where the tabs of the list are, the font, the size of the text, the space between lines and how long a line gets. *Editing* has what Paste does, and what the foot of the page shows of its writing statistics: how many words, how many characters, or both. *Templates* are notes to start from. *Version History* is how long earlier versions are kept, and where they can be deleted. *Shortcuts* lists every shortcut. To change one, press its command and then the new keys. If another command has them, it says so first. They are in [a file you can share](docs/SHORTCUTS.md). Every change shows at once, and one press brings back the original settings. Someone who wants to can [make a theme](docs/THEMES.md), or keep the settings [by hand in a text file](docs/ARCHITECTURE.md#where-things-are-kept).

## Build it

Install [Rust](https://rustup.rs) 1.101 or later. On a Mac you also need Xcode, and on Windows the Windows SDK.

```sh
cargo run --release              # reopens your folders
cargo run --release -- ~/Notes   # adds a folder, or opens a single note
scripts/check.sh                 # every check there is
scripts/bundle-macos.sh          # makes dist/notanib.app
```

Set `NOTANIB_HOME` to a scratch folder to keep settings and state apart from your own while developing.

## Take part

Tell us about [a mistake or an idea](https://github.com/thepixelme/notanib/issues), or [send a change](CONTRIBUTING.md). Write about security problems [in private](SECURITY.md).

## Read more

[Vision](docs/VISION.md) · [Design](docs/DESIGN.md) · [Quick Note](docs/QUICK-NOTE.md) · [Themes](docs/THEMES.md) · [Contributing](CONTRIBUTING.md) · [Plan](docs/PLAN.md) · [Roadmap](docs/ROADMAP.md) · [Architecture](docs/ARCHITECTURE.md) · [Editor](docs/EDITOR.md) · [Performance](docs/PERFORMANCE.md) · [Audit](docs/EXPERIENCE-AUDIT.md) · [Dependencies](docs/DEPENDENCIES.md)

## Licence

Copyright © 2026 the notanib contributors. Free software under the [GNU General Public License](LICENSE), version 3 or, at your option, any later version. Whoever passes on a changed notanib has to share its source under the same licence. It comes with no warranty.

The fonts and components keep their own licences. GPUI is Apache-2.0; see [Dependencies](docs/DEPENDENCIES.md#licences).
