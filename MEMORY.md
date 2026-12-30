# MEMORY

What a newcomer can't see from the code: where things stand, what was decided and why, what surprised us.

## Where things stand (2026-12-28)

Phases 1, 2, 3.1 (typography and the writing surface), 3.2 (colour and themes), 3.3 (Markdown on the page, the list, empty screens, increased contrast), 3.4 (the feel of writing), 4 (search, places, folders, tags, the trash) and 5 (formatted editing) are done on macOS. On 2026-12-28 the owner chose the [Binding Ribbon layout](docs/images/binding-ribbon/README.md) for Phase 6. One sidebar row keeps navigation and search from crowding the writing. It is built, icon included. Never tried: a real Vietnamese keyboard, VoiceOver, a second synced device, Windows, Linux. Those wait for the finished product ([PLAN](docs/PLAN.md#final-product-testing)).

## Decisions

- **GPUI 0.3 from crates.io** (2026-12-27). It became its own project that month, so there is no need to depend on Zed's repository. It is pre-1.0: expect breaking upgrades.
- **Two crates.** The core has no GPUI in it, so the rules about people's text can be tested alone and would survive a change of interface.
- **`crop` for text**, for its line, UTF-16 and grapheme support and cheap snapshots. **`pulldown-cmark` for Markdown**, for exact source ranges.
- **Reparse the whole note** on every change: at once up to 128 KB, in the background above that. Simpler than incremental parsing, and fast enough (docs/PERFORMANCE.md).
- **No document height.** The scroll position is a line and an offset into it, and only lines in view are laid out. The scrollbar is an estimate.
- **A new note is a file straight away**, `Untitled.md`. There is no unsaved, nameless state to lose.
- **Autosave with a check before every write.** If the file isn't what we last saw, nothing is written and the writer chooses.
- **The typical writer isn't a coder** (the owner, 2026-12-28). Settings never open a file, nothing in the app sends anyone to one, and messages carry no codes, line numbers or names of formats. Details go to the log.
- **Settings and state are separate files.** The settings screen changes `settings.toml` a line at a time (2026-12-28), so what someone wrote there by hand stays. Before, the app only read it. A line it doesn't know is left alone and not refused (2026-12-30), so a setting that is gone can't stop an old file from loading.
- **The owner's design is followed, not interpreted** (the owner, 2026-12-28). Four rounds of proposals were turned down as busy, wasteful of space or too close to Apple's Notes. Where [the pictures](docs/images/binding-ribbon/README.md) and older notes differ, the pictures win.
- **The software should be exceptionally fast. The experience should invite you to slow down** (the owner, 2026-12-28). So a change to the look is measured before it is kept.
- **Bookmarks and the list's view are in `state.toml`** (the owner, 2026-12-28), never in a note.
- **A note without a bookmark shows the tail of the ribbon, on the left** (the owner, 2026-12-29), not an outline, which looked odd. Hanging it halfway between the list and the text was tried and turned down.
- **The ribbon hangs 23 from the line, as the dates do on its other side** (the owner, 2026-12-29). 12 and 18 were too close and 30 too far.
- **Whatever appears, goes or changes is animated, without being asked for one by one** (the owner, 2026-12-29). Anything new gets its movement with it, from `ease.rs`, and a line in the list in [DESIGN](docs/DESIGN.md#what-moves). What stays instant is there too, with the reason.
- **Light, System and Dark in Settings, in that order, System by default** (the owner, 2026-12-29 and 30). The word is System, not Auto.
- **Everything moves on one kind of spring, and only the ribbon bounces** (2026-12-29). The owner asked for movement that feels like a fountain pen's mechanism, can be interrupted, never delays a key and draws nothing at rest. A spring keeps its speed when it is turned round, which a fixed curve can't. Its state is always the target: how far it has come is only for drawing.
- **The way out of Focus is a sign, not words** (the owner, 2026-12-29), to keep it clean.
- **No wordmark in the top row, in any view** (the owner, 2026-12-29), since it takes up space and attention.
- **No control may vanish because the window is narrow** (the owner, 2026-12-29). The formatting bar used to drop most of its tools. Now *More* holds them.
- **Keys: the owner's first, then the system's, then what Zed and VS Code share** (the owner, 2026-12-29). Both use ⌘K and ⌘B as the start of others, which writers know as link and bold, so we don't. ⇧⌘/ is the Mac's Help menu, so the shortcuts are at ⌥⌘/. [The comparison](docs/SHORTCUTS.md#how-the-keys-were-chosen).
- **Switch Theme, Move to Trash, Find Next and Find Previous have no default keys** (the owner, 2026-12-29). Don't give them any.
- **Every command is in `commands.rs` once** (2026-12-29). The panel, the shortcuts, the page in Settings and the hints read it there. A new command goes in that table, and a test fails if its keys are taken.
- **In Focus the formatting bar comes for a selection** (the owner, 2026-12-29), so that nobody has to know the shortcuts. Its row is kept free all the time there: laid over the text it would have covered the last lines, and making room would have moved them.
- **Source Serif 4 for writing, Inter for controls, Source Code Pro for code, all in the app** (the owner, 2026-12-29). Static files of version 4.004 from Google Fonts. Adobe's own newest is 4.005. It replaced Georgia, which the next entry is about. GPUI knows Inter's small cut as *Inter 18pt*, and gives another font without a word when a name isn't there, so `fonts.rs` looks.
- **Three words above the list, not a menu** (the owner, 2026-12-29), and the line under them slides. The search is always there above them. One folder or tag on its own has its name where *Timeline* was, as it had before.
- **Georgia 20, line height 1.57, up to 93 characters** (2026-12-28), measured from the owner's design. Before it: 18, 1.65 and 68. Compared in the app with five other typefaces and two other settings. Palatino, Charter and Iowan Old Style let stacked Vietnamese accents collide, and the last two lack ơ and ư. Reasons: [DESIGN](docs/DESIGN.md#type).
- **Five themes, Bordeaux Heritage by default, and theme files people can edit and share** (the owner, 2026-12-28). In Phase 6 the first four got new names. Their ids and files kept the old ones, so nobody's choice is lost: never rename those. This replaced "No theme picker". The format is versioned and holds only colours.
- **Warnings can't be themed** (2026-12-28). A shared theme must never be able to hide that words aren't saved. For the same reason unreadable colours are moved, not refused: someone's theme should still work.
- **The chosen theme is in `state.toml`** (2026-12-28), from when the app only read the settings file. It works, so it stays there.
- **Inline code is sized by x-height, from the fonts in use** (2026-12-28), not by a fixed share, so it is right for whatever fonts the writer sets.
- **Heading marks hang in the margin** (2026-12-28), so headings and text share an edge while every character stays visible. In a narrow window they go back into the line.
- **Increased contrast is worked out from the theme, not a theme of its own** (2026-12-28), so it holds for themes people make.
- **Keys follow Apple's own text view, measured** (2026-12-28). `scripts/appkit-keys.swift` asks a real one what 363 key presses do, and a test holds the editor to its answers. When unsure what a key should do, add a row there rather than guess.
- **Three small departures from Markdown while typing** (2026-12-28), so half-typed marks don't move the page: see [EDITOR](docs/EDITOR.md#markdown).
- **The caret stops blinking after ten blinks**, so a window left alone draws nothing.
- **Notes are deleted only into the system's trash** (2026-12-28), and only once their words are in the file. A note with an open choice can't be thrown away.
- **No search index and no search engine** (2026-12-28). Measured first: a copy of all the text with accents and case removed, kept in memory and read on several threads, answers in 1 to 25 ms over 10,000 notes. Reading the files for each search took 94 ms. Nothing is written to disk, so nothing can go stale. Think again if someone has far more than 30 MB of notes.
- **One panel for names and words** (2026-12-28), since people don't remember which of the two they remember. Since 2026-12-30 it is the search above the list: ⌘P and ⇧⌘F both go there, for the owner found two searches with different results (previous versions were only in one). The panel is only for choosing a note for a tab, a page or a link.
- **Folders are folders, and tags are words in the text** (2026-12-28). There is no list of tags anywhere but in the notes.
- **Where the writer was is in `state.toml`** (2026-12-28), for the last 200 notes, never in the notes.
- **The open note keeps its place in the list until it is left** (2026-12-28), so "next note" means the same thing while you write.
- **Formatted text and Markdown are one editor with one text** (2026-12-28). The formatted view only skips the marks when it draws and when the caret moves. There is no second document, so switching can't change a file, and undo is shared.
- **Formatted is what a new user sees** (2026-12-28), because the owner wants Markdown to be optional knowledge. ⌘/ is remembered.
- **Marks don't come back when the caret is near** (2026-12-28), unlike in Typora. Text that shifts as the caret passes is what we had just removed in 3.4, and marks that appear need explaining to someone who doesn't know them. ⌘/ shows them all.
- **With the Markdown showing, a note is plain text** (2026-12-29). Nothing is drawn, resized or added there. Colour alone marks the syntax. This replaces a line being drawn in both views.
- **The button that switches the view says *Markdown*, on and off** (the owner, 2026-12-29). Don't rename it.
- **All of standard Markdown is drawn** (the owner, 2026-12-29), GitHub's additions too. What isn't standard is shown as written, for hiding part of it would hide what the writer has.
- **Tables are edited in place** (2026-12-29), as a grid over the same text. The bars in the file are never lined up again, since that would rewrite rows nobody touched.
- **Pictures go in one `Pictures` folder at the top of the notes** (2026-12-29), not beside each note. Notes that move between folders still find them.
- **One note can be open on both pages, and Markdown is on or off for each tab** (2026-12-30). It replaces the rule that a note is never open twice. There is one `OpenNote` and one save however many pages show it, so that neither page can write over the other.
- **Pictures on the web are not fetched** (2026-12-29). The app never uses the network, and fetching one would tell its owner that the note was opened.
- **Formatting is refused where it can't be written back exactly** (2026-12-28). Every change of style reads the lines, writes them again unchanged, and compares. If a byte differs, nothing is done.
- **Copying from the formatted view gives other programs plain words** (2026-12-28), and gives notanib the Markdown.
- **A small bar for formatting, hidden until asked for** (2026-12-28; hidden by default since Phase 6, as in the owner's design). DESIGN said "no toolbar". The owner asked for a panel to style text, and someone who doesn't know Markdown has to be able to see what is possible.

- **A writing instrument, with a fountain pen's standards** (the owner, 2026-12-28). The pen is a measure of quality, never a decoration: [VISION](docs/VISION.md).
- **New phase numbers** (the owner, 2026-12-28). Ten phases to 1.0, trust before features. Notes from before that call the foundation "Phase 1".
- **Design values are proposals until someone has written with them** (2026-12-28). The interface was deliberately left as it was in Phase 1.
- **macOS first** (the owner, 2026-12-28). Windows and Linux wait, in CI too.
- **Up to five seconds of typing lost in a crash is acceptable** (the owner, 2026-12-28).
- **A right-click menu, kept short and easy to add to** (the owner, 2026-12-29). What is in it was approved item by item: [DESIGN](docs/DESIGN.md#the-right-click-menu). Searching the web from it was left out, since the app sends nothing out.
- **Paste is plain text unless the writer chooses otherwise** (the owner, 2026-12-29). The other way is always in the right-click menu. Plain means the same for what was copied inside notanib.
- **Settings are laid out like a page of contents** (the owner, 2026-12-29), with Appearance and Editing on the left. What Paste does is called *Default Pasting* and must stay low, since more controls will come to Editing.
- **Writing statistics are at the foot of the page, and none unless the writer chooses them** (the owner, 2026-12-29). Words, characters or both. A reading level was there for a day and was removed, since it helped with nothing. The foot shows just those, with nothing to press.
- **What is chosen has to be plain at a glance**, in every theme, light and dark (the owner, 2026-12-30).
- **Quick Note is the one name for the window on ⌃⇧Space** (the owner, 2026-12-30), in the code too. It is the "Named card": its top line has its template, which changes this note alone, and *Blank* (never "None") is the default in Settings. Words that were written are never discarded for a template. It comes from any program (2026-12-29), and the nib is in the menu bar. The app outlives its window only while the nib is there: nobody may be left with an app they can't see or quit. ⌃⇧N in the mock-up became ⌃⇧Space, because it selects text on every Mac: [QUICK-NOTE](docs/QUICK-NOTE.md#the-shortcut).
- **All templates are alike** (the owner, 2026-12-30). None is chosen beforehand, and nothing in the app treats one of them, or a note made from it, differently. A note starts blank, from a template, or blank and then with a template: [TEMPLATES](docs/TEMPLATES.md).
- **Templates are in the writer's own order** (the owner, 2026-12-30), set in Settings by dragging or with arrows, and the same wherever templates are offered. That they can be reordered must be plain without pointing at anything.
- **Nothing is put on an empty note** (the owner, 2026-12-30). A line there that offered the templates was our idea, and it spoiled a clean page. Don't add offers, tips or hints to the page.
- **Dates and numbers are American unless the writer chooses otherwise** (the owner, 2026-12-30). The order and the signs come from Settings, not from the Mac's region. The language still comes from the Mac.
- **Settings are on quiet cards** (the owner, 2026-12-30, after Linear's): a switch for yes or no with *On* or *Off* beside it, a small menu for every other choice. Filled buttons in a tray were turned down as ugly.
- **The three views are tabs that can be dragged** (the owner, 2026-12-29): Index tabs by default, Side tabs in Settings, one order for both. This ended the hold on the list's design.
- **Every new feature has to earn its place** (the owner, 2026-12-30), when asking for the six in [PLAN](docs/PLAN.md). The advantage stays simple: a beautiful place to write, an effortless way to find things, and the confidence that words are safe and always yours.
- **Versions are kept away from the notes, one file for each, for a year by default** (2026-12-30, ours). The year counts from when words were replaced, not from when they were written, and there is no thinning out: [HISTORY](docs/HISTORY.md). Emptying the trash doesn't delete them, and the app has to say so.
- **Links are written as Markdown's own, with an address from the note they are in** (the owner, 2026-12-30). `[[ ]]` is a way to type them, and is understood in notes from other programs without being turned into the other form: [LINKS](docs/LINKS.md).
- **How the six features look** (the owner, 2026-12-30). Version History in the sidebar, after Writer. Search in one list, with previous versions below the current notes, after Evernote. A page in Settings to turn it on or off, choose how long, and delete. Links underlined, outline and backlinks in one panel on the right, find and replace in a second row. PDF with one page style, *As written*, and the choices beside the pages.
- **Few new shortcuts** (the owner, 2026-12-30). They collide with other programs and frustrate people. Only what is used most gets a default, after looking at Zed and VS Code. Replace is the only new one of the six. Everything else is a command without keys, in the menus and the palette, that Settings can give some.
- **Settings are under the list of notes, not in the top row** (the owner, 2026-12-30), as the right corner had too many signs. The left corner arranges the window, the right one is about the note.
- **krilla writes the PDFs, for now** (the owner, 2026-12-30), and it must be easy to switch. Only one module may name its types. Typst isn't approved.
- **The licence is GPL-3.0-or-later, not MIT** (the owner, 2026-12-30). A licence that forbids selling isn't open source, and being open source mattered more. Only our own commits were there, so nobody else had to agree.
- **Any number of folders, never replaced by adding one** (the owner, 2026-12-30): [FOLDERS](docs/FOLDERS.md). *Manage* and *Sort* are the owner's words. The menu doesn't list the folders.
- **Never ask for the same press twice, and never make anyone scroll to a button** (the owner, 2026-12-30). *Add Folder* was at the end of a long page, and then had to be pressed in the menu and again in Settings. Now the one press goes to Settings and opens the system's window. What belongs together goes to the same place.
- **The text is 18 unless the writer chooses otherwise** (the owner, 2026-12-30), not 20. A Quick Note is always 18, whatever size the notes have.

## Learned the hard way

- Two `---` lines anywhere in a note used to turn everything between them into code: `pulldown-cmark` takes front matter in the middle of a text. Ours is found at the very start only. Fixed 2026-12-29.
- `KeyBinding::new` panics on GPUI's `secondary-` prefix. Use `main_key!` in `keys.rs`.
- A mouse press can be over before the next frame. Mouse listeners registered only "while dragging" missed the release, and the app crashed as you typed. No test had caught it; typing in the real window did. Fixed in `6673b5b`.
- A covered window gets no frames on macOS, so screenshots of it show old content and typing can't be timed there.
- Building GPUI's shaders ahead of time needs Xcode's separate Metal Toolchain. We use `runtime_shaders` instead, which compiles them at launch. Start time meets its goal anyway.
- Right after drawing, macOS counts about 110 MB more graphics memory for the app, and lets go of it within seconds. Measure memory at rest.
- SQLite's `remove_diacritics 2` finds "viết" for "viet" but not "đẹp" for "dep" (tried on 3.54.1). Search has its own folding (`fold.rs`).
- GPUI draws a line in one size and keeps its rules for wrapping to itself. `editor/part.rs` gets round both. In rows narrower than a word the two can differ by a space.
- GPUI centres a line by its tallest font, so a borrowed letter could shift the words. We place the baseline ourselves.
- GPUI's test fonts are all alike, so tests of mixed sizes use a made-up pair (`TwoFonts` in `editor/tests.rs`). The same tests passed with the Mac's own fonts, through `gpui_platform_apple::AppleTextSystem`, in a copy outside the repository.
- The random test of the text buffer found, on about its tenth run, that undo could lose text when a replacement touched a deletion. The editor never makes that edit. Failing cases are kept in `crates/core/proptest-regressions`.
- Kept unsaved writing used to be hidden at launch by any other message, such as a mistake in the settings. Found while adding theme messages, fixed 2026-12-28.
- The menu's items are greyed out while the app is in the background, so a tool that presses them from there can't. Send the action from inside a temporary build.
- To see the light appearance without changing the system, launch with `-NSRequiresAquaSystemAppearance YES` after the path.
- A failed recovery copy used to turn an open conflict into an ordinary failed save, and the next autosave then replaced the other program's version unasked. Shown by a test on the old code and fixed 2026-12-28. A choice, once open, ends only when the writer makes it.
- GPUI 0.3 doesn't tell macOS what has the keyboard, so VoiceOver would only hear "the window". `main.rs` has two workarounds. Check both at every GPUI upgrade ([EDITOR](docs/EDITOR.md#screen-readers)).
- The app's accessibility tree is empty until something asks for it, and needs a drawn frame. With the Mac's screen locked it can't be read at all, and the app appears to contain itself.
- Don't retry a failed save on folder events. The failed attempt can touch the folder itself, and it would never stop. Use the timer.
- GPUI doesn't say when the system wants more contrast, and macOS reports the ordinary appearance either way. `contrast.rs` asks AppKit itself, at launch and when the window comes to the front.
- macOS lets only the app that trashed a file take it out of the Trash again. A shell gets "Operation not permitted". A test of the trash has to clean up in the same process.
- `accesskit` measures in physical pixels, not points. Forgetting it put everything a screen reader pointed at in the wrong place on a Retina display, and the text it read out was still right, so nobody noticed. Found 2026-12-28 when a click sent through accessibility landed on the wrong line.
- To judge speed without taking over someone's screen, time the handling of a key and `window.draw` in an off-screen window, in a scratch copy with GPUI's `test-support`. It uses the real fonts, and leaves out only the wait for the display.
- Four spaces, or a tab, before words make Markdown read them as code. In the formatted view that looked like the words changing by themselves, so there the fourth space and the tab do nothing.
- GPUI has no letter spacing. `tighten` in `editor/part.rs` moves the glyphs of a shaped line instead. One element for each letter cost 2 ms a key.
- What was shaped for the last frame is kept for the next (`Parts` in `editor/part.rs`), because a key shapes the whole view twice.
- Random notes found what examples didn't: a caret inside "ế" written as two characters, and code made only of spaces that ran over two lines. Run `PROPTEST_CASES=40000 cargo test --release -p notanib-core format` after any change to `format.rs` or `formatted.rs`. It takes seconds.
- **The Mac on GitHub has *Reduce motion* on** (2026-12-29), so nothing moved there and three tests failed. In tests the app no longer asks the system: a test that wants less motion says so.
- A Mac tells GPUI the sign that comes out with Shift and not that Shift was held, except with letters: ⇧⌘/ arrives as `cmd-?`. `Keys` in `shortcuts.rs` knows this.
- A menu shows the shortcut that was bound when it was made, so the menus are made again after a change.
- A Mac's menu shows any key bound to its command, even one that only works in some place. A bare key such as Return needs an action of its own (`NextFound` in `keys.rs`).
- macOS tells an app without translations that it is in English, whatever language its owner reads. `dates.rs` asks for their first language itself, and uses the system's own locale only when it is the same language, because that one has their other choices in it, such as a 24-hour clock (2026-12-29).
- Templates are left out of the library, so search and tags don't know them. Anything new that goes through `self.notes` has to ask `is_listed` (2026-12-29).
- The window can now be opened twice in one run. Anything done once for each program run must say so: adding the focus forwarder a second time panicked (2026-12-29). `NOTANIB_BENCH_QUICK_NOTE=1` with the `profiler` feature closes and reopens the window by itself.
- Copying a new build over a program that has run leaves macOS a broken signature, and it is killed without a word. Delete the old file first.
- Opening at login goes through the Mac's own `SMAppService`, without a new dependency. The real call isn't in the tests: that changes the login items of the Mac it runs on, and tests use a stand-in (2026-12-29).
- A page must be drawn while it is still zero wide if it has the keyboard, or the first letters typed on it are lost (2026-12-29).
- Every key draws the list, so anything added to a row is paid for by each letter. A spring in every row cost 0.3 ms. Use `Few` in `ease.rs` for what only one row has (2026-12-29).
- A tool that drives a copy of the app off screen must be built with the stand-in for opening at login. One press on that switch in such a copy really added it to the login items of the Mac, and was taken back at once (2026-12-29).
- What leaves the screen keeps its place in the Tab order until its movement is over. A test that goes by keyboard has to let the window come to rest first (2026-12-29).
- The last folder couldn't be removed: the one for new notes was worked out again while it still pointed to the folder that was going, and that put it back (2026-12-30). Only walking through it showed this, not the tests there were.
- `mem::forget` on something that holds a file skips closing it as well. Every save left one open until the 2026-12-30 audit, and after about 250 a Mac refuses to open any more. A shell usually allows far more, so starting the app from one hides this.
