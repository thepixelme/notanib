# What notanib does

The whole list. The [front page](../README.md) shows only the best of it.

- Lists the notes in [as many folders as you like](FOLDERS.md), wherever they are: by date, by folder, or just the ones you gave a ribbon, in the order you choose. Creates, renames and saves them.
- Finds any note by its name or a few words it says, with or without accents, a few thousandths of a second after each letter. "dep" finds "đẹp".
- Replaces words, one at a time or everywhere in a note, and one Undo brings them all back.
- Finds what you deleted, too: a search also looks through what your notes used to say.
- Opens each note where you left it.
- Starts a blank note, or one from [a template](TEMPLATES.md): a journal page, a meeting, a project or your own. An empty note can still take a template.
- Takes a [Quick Note](QUICK-NOTE.md) from any program with `⌃⇧Space` (`Ctrl+Shift+Space` on Windows), and waits in the menu bar or beside the clock when its window is closed.
- Shows two notes side by side, or one note twice, each page with its own tabs. Markdown is on or off for each tab.
- Shows the outline of a note on the right, and under it the notes that link to it. Press a heading to go there.
- Keeps what notes used to say in [Version History](HISTORY.md), on your own computer. Compare a version with the note, and bring back one paragraph or all of it.
- [Links notes to each other](LINKS.md): type `[[` and choose one. The links follow when a note is renamed or moved.
- Saves a note as [a PDF](PDF.md) that looks as it does on your page, on US Letter or A4.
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

It has no telemetry and never uses the network.

## The right-click menu, and pasting

A right-click in the text opens a menu for what is under the pointer: cut, copy and paste, formatting, links, changing capitals, or putting something in.

Pasting brings in only the words. *Paste and Match Style*, in that menu and in Edit, keeps headings, bold, lists and links too, in your note's own fonts. Settings can make that the usual way.

## Settings

Settings are under your notes, and at the top of the window while the notes are hidden. *General* can open notanib when your Mac starts, which it doesn't until you ask. *Folders* has the folders your notes are in, and which one new notes go in. *Appearance* has the theme, light or dark or as your computer is, where the tabs of the list are, the font, the size of the text, the space between lines and how long a line gets. *Editing* has what Paste does, and what the foot of the page shows of its writing statistics: how many words, how many characters, or both. *Templates* are notes to start from. *Version History* is how long earlier versions are kept, and where they can be deleted. *Shortcuts* lists every shortcut. To change one, press its command and then the new keys. If another command has them, it says so first. They are in [a file you can share](SHORTCUTS.md). Every change shows at once, and one press brings back the original settings. Someone who wants to can [make a theme](THEMES.md), or keep the settings [by hand in a text file](ARCHITECTURE.md#where-things-are-kept).
