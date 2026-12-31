# Architecture

Two crates, one direction of dependency.

```
crates/app   notanib         windows, keys, drawing, when to save
     │
     ▼
crates/core  notanib-core    text, Markdown, files. No GPUI.
```

## Core

| Module | Owns |
| --- | --- |
| `buffer` | The text as a rope, edits, undo, line endings, UTF-16 conversion |
| `motion` | Where the next character, word or line is |
| `markdown` | Styled spans over the source, and which marks belong together |
| `formatted` | What the formatted view shows of a line, and the way between places in the file and on the page |
| `format` | Changing styles, lists, links and code, as edits to the Markdown |
| `case` | Changing capitals, and leaving marks and addresses alone |
| `count` | Counting words and characters as a reader would |
| `html` | Turning HTML from other programs into Markdown |
| `store` | Listing, loading, safe saving, naming |
| `note` | An open file: its path, what we believe is on disk, and that version |
| `fold` | Text without case, accents, line breaks and emphasis marks, and finding words in it |
| `library` | What every note says, in memory: searching, ranking, tags, and which notes link to which |
| `templates` | [Notes to start from](TEMPLATES.md) |
| `quick_note` | What was jotted down in a Quick Note, as a note |
| `trash` | The system's trash |
| `recovery` | Copies of notes that could not be saved |
| `history` | [What notes used to say](HISTORY.md): the files, and deleting from them |
| `keeper` | When a note becomes a version. It has a thread of its own, and every call to it returns at once |
| `past` | Search through time: the passages that are no longer in their notes |
| `links` | [Links between notes](LINKS.md): reading them, where they go, and what a move changes |
| `relink` | Writing links anew in other notes' files, and taking that back |
| `glimpse` | How a note begins, and the sentence a link is in |
| `replace` | Replacing what was found, once or everywhere, in either view |
| `insert` | What the Insert menu puts in, as edits to the Markdown |
| `outline` | The headings of a note |
| `compare` | Two texts side by side, paragraph by paragraph, and where one paragraph goes back |
| `diff` | What differs between two texts, by paragraph and by word |
| `watch` | Telling us a folder changed |
| `folders` | Whether a folder can be added beside the others, which one a note is in, and what to call it |

## App

| Module | Owns |
| --- | --- |
| `main` | Start, window, quit |
| `ready` | What works while the window is closed: the shortcut in every program, the menu bar, the way back. `ready/windows` does it beside the clock |
| `workspace` | The open notes, saving, conflicts, the list |
| `open` | Which notes are open, on which page and in which tab. It draws nothing and knows no files |
| `workspace/menu_bar` | The menus inside the window, on Windows: what is in them, Alt and the letters. `workspace/context_menu` draws them |
| `registry` | Reading and writing the few values we keep in the Windows registry |
| `workspace/pages` | What opening, closing and moving a note between pages does to the notes themselves |
| `workspace/columns` | The two pages as they are seen: tabs, dragging, the line between, the folded strip |
| `workspace/found` | What a search found: the notes, and below them what notes used to say |
| `workspace/links` | [Links](LINKS.md#what-it-looks-like): the list after `[[`, the card, opening and going back, and what a rename changes |
| `print` | [Pages on paper](PDF.md#how-it-works): what is on them, drawn on screen or written as a PDF. `editor/print` sets a note into them, and `workspace/export` shows them |
| `workspace/outline` | [The panel on the right](DESIGN.md#outline-and-backlinks): the headings, and the notes with a link here |
| `workspace/versions` | [Version History](HISTORY.md#what-it-looks-like): its list, the version on the page, restoring and deleting |
| `workspace/keeping` | Version History in Settings |
| `workspace/question` | The question before something that can't be undone |
| `workspace/organise` | Finding, showing a folder or tag, moving, trashing, putting back |
| `workspace/folders` | [The folders of notes](FOLDERS.md): adding, removing, putting back, those that are away, their menus. `workspace/folders_page` draws them in Settings, and the first question |
| `workspace/under_tabs` | The line under the tabs, the orders in *Sort*, and dragging bookmarks |
| `workspace/templates` | [Notes from templates](TEMPLATES.md), and what is done with templates. The files are core's `templates` |
| `workspace/strip` | The strip over a template on the page |
| `workspace/options` | The rows, switches and small menus that Settings is made of |
| `workspace/order` | The templates in Settings, and the writer's order of them |
| `workspace/slip` | [Quick Note](QUICK-NOTE.md), a window of its own, and the line that says what became of it. `slip/start` is its template |
| `workspace/title_bar` | The top row, the ribbon, Focus, showing and hiding the list |
| `workspace/sidebar` | The list: search, the three views, its keys |
| `workspace/tabs` | The tabs of the three views: both styles, dragging, their order |
| `workspace/moves` | How far each thing in the window has come on its way |
| `workspace/rows` | How the list goes from one order to the next |
| `workspace/format_bar` | The formatting bar, the strip for a link, and switching views |
| `workspace/context_menu` | The right-click menu. `commands` is the whole list: a new command is one line there |
| `workspace/statistics` | Writing statistics at the foot of the page: words and characters |
| `workspace/pictures` | Copying pictures to where they stay, and putting them in the note |
| `roots` | The folders with the names they are shown by |
| `finder` | The panel for getting to a note, a folder or a tag by typing |
| `editor` | Editing one text: see [EDITOR.md](EDITOR.md) |
| `workspace/settings` | The settings screen: its kinds of settings, themes, type, the menu of fonts, pasting, writing statistics, back to the original |
| `config` | Settings and state: reading and writing both files |
| `at_login` | Whether the Mac opens notanib by itself. The Mac or Windows keeps that, not a file |
| `clipboard` | What other programs copied, with its style |
| `themes` | Theme files: reading, listing, installing, saying what is wrong |
| `theme` | The colours in use, worked out from a file and made safe to read |
| `fonts` | The fonts that come with the app |
| `motion` | The spring behind everything that moves |
| `ease` | Ready-made movement for what comes, goes, unfolds, slides or is swapped |
| `glow` | The background that comes up under the pointer |
| `icons` | The small pictures in the window |
| `dates` | A note's day, as the list writes it, and today's date in the writer's language |
| `formats` | The order of a date and the signs in a number, as chosen in Settings |
| `sheets` | A template, drawn small |
| `contrast` | Whether macOS has been asked for more contrast or less motion |
| `commands` | Every command, once: its name, its action and the keys it comes with |
| `shortcuts` | The keys someone chose, their file, and which can't be used |
| `bench` | Times the app by itself, only with the `profiler` feature |
| `keys` | Puts both in use, with the keys that never change, and makes the menus |

All work with notes on disk runs in the background, and so does parsing large notes. While the next note loads, the one before it stays on screen and can still be written in. It goes only once its words are in the file or in the recovery folder. If neither works, it stays. Four things do wait on the main thread: quitting, which has to know the words are safe; the first note, for at most 0.1 s, so the window opens with it; whether a folder or a tab's file is there, for at most 0.25 s (`folders::ask`); and the app's own small files. A folder whose disk doesn't answer in that time counts as away until it does.

`NoteFile` sits behind a lock that is held while the disk works, so the main thread never waits for it. After a save the app keeps the file's date, size and identity. A folder event about a file that still matches those is our own, and nothing is read again.

## A keystroke

1. The system hands it to the input method, which hands text to `editor/input.rs`.
2. The buffer applies the edit and records the undo step.
3. Styles are recomputed, or shifted along while a background parse runs.
4. GPUI draws. Only the lines in view are laid out.
5. The workspace hears "edited" and schedules a save: one second after the last key, five at most.

## Saving without losing anything

`NoteFile` remembers the exact contents it last read or wrote. To save, it:

1. reads the file again. If it isn't what we remember, it stops and reports a conflict;
2. writes a temporary file beside it, flushes it to disk, and copies the permissions and extended attributes;
3. renames it over the original.

Each save carries the text's version, so a slow save can't replace a newer one.

On a conflict the writer chooses: keep mine, use the file (which can be undone), or keep both. While a note can't be saved, its text goes to a recovery copy, offered when that note is opened. An older save never replaces a newer copy. The copy goes only once the words are in the file or, if the writer lets go of them, in the note's history. At launch, and on leaving such a note, the app says that writing was kept, even if the file or its folder is gone. Saving it then never replaces another file. When the disk refuses a save, it is tried again after 2 seconds, then less and less often, up to every 30. If even the recovery copy fails, the notice says so, and the window won't close over the words. Files that aren't UTF-8 are refused and left alone. If one takes the place of an open note and the writer chooses *Keep mine*, what it said becomes a version first, as well as it can be read. A byte order mark and line endings are kept.

**Limits.** Another program can still write in the instant between the check and the rename. Replacing a file breaks hard links to it and doesn't carry over access control lists. A crash can lose up to five seconds of typing, which the owner accepts and `scripts/crash.py` checks. A crash during a save also leaves a hidden `.notanib-*.tmp` beside the note. The first listing at least an hour later removes it.

**Open files.** A Mac lets an app opened from the Dock have 256 files open at once, so whatever happens at every save has to close its files. `crates/core/tests/open_files.rs` counts them.

**Links.** Renaming never replaces another file. A symbolic link and the note it leads to are two names, so neither can take the other's.

## Where things are kept

| | macOS | Windows | Linux |
| --- | --- | --- | --- |
| `settings.toml`, `shortcuts.toml`, `themes/` | `~/Library/Application Support/notanib` | `%APPDATA%\notanib` | `~/.config/notanib` |
| `state.toml`, `quick-note.toml`, `recovery/`, `history/` | the same folder | `%LOCALAPPDATA%\notanib` | `~/.local/share/notanib` |

The chosen theme, whether it is light, dark or as the system is, the list's view, the style and order of its tabs, the order of the templates, [the folders of notes](FOLDERS.md#how-it-is-kept) and which are open, the bookmarks and how they and the timeline are sorted, and which notes are open side by side are in `state.toml`, since `settings.toml` is only about type and pasting.

`quick-note.toml` holds the words of a Quick Note that aren't in a note yet.

Each of these files is written whole beside the old one and flushed to disk before it takes its place. Flushing takes a few milliseconds, so `state.toml` is written in the background, the newest last, and at once when the window closes or the app quits. In `state.toml` a value that isn't understood costs only itself. The file as it was, or a `quick-note.toml` that can't be read, is set aside under another name, as `settings.toml` is.

`shortcuts.toml` holds only [the shortcuts someone changed](SHORTCUTS.md), and is written the same way.

The settings screen writes `settings.toml` one line at a time, so comments and lines kept by hand stay as they are. The file can hold more than the screen offers: any number for the sizes, and `code-font-family`. Changes by hand apply when the window comes to the front. A file that can't be understood is left alone until something is changed on the screen. Then it is set aside as `settings before 1.toml` and a new one is written. The app itself never opens or names these files. What is wrong with one is in the log, which `notanib` prints when it is started from a terminal.

## One at a time

Two copies of notanib would write over each other's bookmarks, folders and Quick Note. A Mac never starts a second one. On Windows the first holds a lock on `running.lock`, beside `state.toml`. A second start leaves what it was asked to open in the folder `asked`, waits for the first to take it, and ends (`alone.rs`). With another `NOTANIB_HOME` both run. On Linux nothing stops a second one yet.

**In the Windows registry,** all under the person's own part: `Run`, for opening when Windows starts, only while that is on, and what GPUI writes so that notices have our name and icon.

## Files from strangers

People share themes, so a theme file is treated like anything from the internet. Only a regular file of up to 64 KB is read, 100 at most. It can hold colours and a few words, and an unknown line is refused. A theme's name is stripped of characters that could fake other text before it is shown, and of anything but letters, digits, spaces and dashes before it names a file. `Theme::new` makes every pair readable. `themes_tests.rs` tries huge files, pipes, loops, deep nesting and thousands of random edits.

## Why GPUI

It draws native windows on the GPU from Rust, on macOS, Windows and Linux, with input method and accessibility support built in, and it runs a serious editor every day in Zed. The costs are real: it is pre-1.0, and everything about text editing beyond laying out a line is ours to write. We found nothing that rules it out. The risks are in [PLAN.md](PLAN.md#risks).

## Search

There is no index. `Library` keeps a folded copy of every note in memory: no case, no accents, `đ` as `d`, one space for a line break, no emphasis marks. A search reads all of it on several threads. Nothing is written to disk, so there is nothing to repair or delete.

- It is read in the background, 0.4 s after the notes are listed, or at once if the finder is opened. Later only files whose date or size changed are read again.
- What is found is ranked: the name, then the whole phrase, then all the words close together, then all of them somewhere. The newest comes first within each. Typed accents count first: "đẹp" puts "đẹp" before "dep".
- The open note is searched as it is on screen, saved or not.
- A file that is in the cloud and not on this Mac is found by its name only, and isn't downloaded.
- It takes about 50 MB for 10,000 notes of 3 KB ([PERFORMANCE](PERFORMANCE.md#after-phase-4)). If someone needs far more than that, SQLite with FTS5 is the likely next step, as a cache that can be deleted.

## Moving and trashing

Both hold the file's lock from start to end, so a save can't fall between. A move never replaces a file, makes the folder if it is new, and takes the recovery copy and the remembered place along. Before a note goes to the trash its words are saved. If that fails, or the note has a choice open, it stays. "Put it back" is offered for the last note trashed, until the app quits; after that the file is in the system's trash like any other. On Windows that is the Recycle Bin. Where there is none, such as on another computer's disk, Windows would delete the note for good, so notanib stops it and says so. On Linux the trash isn't built, and the app says so.
