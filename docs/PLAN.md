# Plan

What is done, what is next, and how we will know. Later phases are in the [roadmap](ROADMAP.md). `[x]` means done and checked, on macOS 27 unless it says otherwise.

The phases were renumbered on 2026-12-28. Commits and notes from before then call the foundation "Phase 1".

## Done: the foundation

- [x] Window, resizing, light and dark, shortcuts, menus
- [x] Editing: caret, selection, words, rows, clipboard, undo, wrapping, scrolling
- [x] Text by grapheme, with the input method protocol
- [x] Markdown styling, in the background for large notes
- [x] Font, size and line height settings
- [x] Open a folder, list, create, open, rename, save, save as, autosave
- [x] Outside changes, conflicts, missing files, recovery copies
- [x] Tests of the core and the views
- [x] Release measurements on one Mac ([PERFORMANCE](PERFORMANCE.md))

What it never had is carried into Phase 2: a real Vietnamese keyboard, VoiceOver, a day of real writing, Windows and Linux.

## Done: Phase 1, vision and foundations

- [x] [VISION](VISION.md), [DESIGN](DESIGN.md) and the [experience audit](EXPERIENCE-AUDIT.md)
- [x] This plan and the roadmap in the new order
- [ ] The owner agrees with the direction. On 2026-12-28: go on, the look is a starting point

## Done: Phase 2, reliability and trust

Everything that needs no person is done. What does is under [final product testing](#final-product-testing).

**Done when** we have tried hard to make notanib lose words on macOS, and it didn't, and a change that would break that is caught before it lands.

In this order. macOS only for now: Windows and Linux come later (the owner, 2026-12-28).

1. - [x] **CI on macOS.** Format, lint, test, build, and `cargo-deny`, on GitHub at first. *Every push of code shows the result.* Since 2026-12-31 it is `scripts/check.sh`, here and in [GitHub's checks](../.github/workflows/checks.yml), on Mac and Windows
2. - [x] **Offer every recovery copy at launch** ([audit 1](EXPERIENCE-AUDIT.md#1-recovered-words-can-become-invisible-high)). *The words come back when the file, or its whole folder, is gone.* Both launch messages were seen in the app. Saving from them is covered by tests, not yet by hand.
3. - [x] **Honest failures** (audit 2, 3). *A failed save is retried unprompted. No alarm without unsaved words. Each message clears when it is over.* By tests; the new messages haven't been looked at in the app yet.
4. - [x] **Tests of things going wrong.** Full disk, read-only folder, no permission, file locked, symbolic link, folder renamed, disk ejected, another program saving first. *Each ends with the words in the file or in recovery, and a message that is true.* Another program writing in the instant between our check and our rename can still lose its change ([limits](ARCHITECTURE.md#saving-without-losing-anything)).
5. - [x] **Kill it while typing** (audit 6). A script types, kills and compares. *Never a damaged file, and never more than five seconds lost,* which the owner accepts (2026-12-28). `scripts/crash.py`, 200 kills, 100 of them during a save, notes from empty to 10 MB: no damaged file, at most 5.02 s lost, half lost 3.2 s or less. It kills the app, not the Mac: a power cut hasn't been tried.
6. - [x] **Outside changes in real folders.** iCloud Drive, one other sync service, git checkout, and another editor saving as we do. *Results written down, no silent loss.* Done 2026-12-28 with real git, vim and `sed -i`, in tests (`follows_git_and_other_editors`): with nothing unsaved the page follows the file, and with unsaved words both versions are kept. Git replacing a note while the real app typed in it was also tried: git's file was left alone and the typed words were in the recovery copy. The same day, in real iCloud Drive and Dropbox folders on one Mac: 1,600 keys typed into a note in each, with nine saves, left the exact text, no conflict copy, and a finished upload. Notes that existed only in the cloud were listed without being downloaded, and opened with their text (first frame at about 0.3 s, for a small note). Removing the open note's local copy, at rest and while typing, lost nothing and raised no message. **Not tried:** a change arriving from a second device, and being offline.
7. - [x] **Main thread and needless work** (audit 4, 5). Measure with a slow file layer, then move only what needs it. *No file operation holds a frame over 16 ms. Our own save causes no new listing.* Longest hold 9.4 ms with a disk that takes a second for everything. A real network folder hasn't been tried.
8. **Vietnamese by hand.** Moved to [final product testing](#final-product-testing).
9. - [x] **Keyboard and screen readers, first pass** (audit 7, 8). *Every action works without a mouse. macOS is told the note, the caret, the list and its selection, and the name of every button. What GPUI prevents is written down.* Built and checked against what macOS reports. VoiceOver itself hasn't been turned on: moved to [final product testing](#final-product-testing).
10. - [x] **Guard the speed.** Time limits in the checks for parsing, loading, saving and listing, loose enough not to fail by chance. `scripts/measure.py` before each release. *A deliberate slowdown fails them.* `crates/core/tests/speed.rs`, at about ten times what this Mac takes. Typing itself is only measured by hand.
11. **Later: Windows and Linux.** The checks, `cargo-deny` and the hand checks below on each. On 2026-12-30 it was tried once that notanib builds on both. Notes were made safe on Windows the same day ([audit](AUDIT-PHASE-7.md#after-the-windows-repairs)), and it [looks at home there](DESIGN.md#on-windows). Known already: on Linux, GPUI 0.3 brings `zbus` 5.19.0 and 6.9.0, which have published flaws ([RUSTSEC-2026-0724](https://rustsec.org/advisories/RUSTSEC-2026-0724), [RUSTSEC-2026-0740](https://rustsec.org/advisories/RUSTSEC-2026-0740)). 5.19.2 and 6.10 repair both. On 2026-12-30 `cargo update` got only as far as 5.19.1 and changed packages for Windows as well, so it was left for when Linux is worked on.
12. **A day of real writing.** Moved to [final product testing](#final-product-testing).

## Done: Phase 3.1, typography and the writing surface

2026-12-28. What was chosen and why is in [DESIGN](DESIGN.md#type).

- [x] Six typefaces and three settings compared in the app, in English and Vietnamese
- [x] Line height, line length, top margin and row spacing settled
- [x] Inline code sized to the words around it, on one baseline, with tests
- [x] Looked at in the app: English, Vietnamese and code in both appearances, headings, a nearly empty note, a large one, and windows from 420 × 320 to 1700 × 1000
- [x] Speed measured before and after ([PERFORMANCE](PERFORMANCE.md#after-the-type-changed))

Looked at on one built-in display at 2x. **Not seen:** a 1x display, true full screen, and anything wider than 1700.

The notes in `samples/` are invented, and are for looking at type. Use them after any change to it.

## Done: Phase 3.2, ink and paper

2026-12-28. What was chosen and why is in [DESIGN](DESIGN.md#colour), and the guide to theme files is [THEMES](THEMES.md).

- [x] Three directions compared in the app with the colours there were. The owner chose all four, with European Atelier as the default
- [x] Themes are files anyone can read, edit, share and install, with no scripts, account or network
- [x] Every text contrast at 4.5 or more, on selected text too, held by tests for our themes and for any other
- [x] Warnings about words that aren't saved look like nothing else, and no theme can change them
- [x] Looked at in the app: the four themes in light and dark with selected text; and in the default theme English, Vietnamese, mixed and technical notes, code, a nearly empty note, no note, no folder, 420 and 1720 wide, an inactive selection, a failed save, a conflict, a missing file, recovered writing, and broken and hostile theme files
- [x] Changing theme, and light to dark, in the running app
- [x] Speed measured before and after ([PERFORMANCE](PERFORMANCE.md#after-themes))

**Not seen or tried:** a 1x display, true full screen, VoiceOver, the system's increased contrast setting (the app doesn't follow it), and colours on another screen. Increased contrast and most of the menu were done in 3.3.

## Done: Phase 3.3, Markdown, the list and empty screens

2026-12-28. What was chosen and why is in [DESIGN](DESIGN.md#markdown-on-the-page).

- [x] Headings, lists, tasks, quotes, links and code set apart by space, weight and place, with every character of the file still shown
- [x] The system's increased contrast setting followed, in our themes and any other, held by tests over 20,000 random themes
- [x] The list and the empty screens set in the writing typeface, on the page's own edges
- [x] Looked at in the app: before and after in light and dark; the four themes with and without increased contrast; 420, 560 and 1500 wide; Vietnamese; selected text; a failed save, a conflict, a missing file and recovered writing; a renamed note, a long name, a subfolder and keyboard focus
- [x] The Theme menu, Edit Theme and the file picker used in the running app
- [x] Positions reported to screen readers corrected. On a Retina display they were half of what they should be, so a click made through them landed on the wrong line
- [x] Speed measured before and after ([PERFORMANCE](PERFORMANCE.md#after-phase-33))

**Not seen or tried:** the system's real increased contrast switch, since turning it on changes the whole Mac. The look was seen by telling a temporary build that it was on. The menu was pressed through macOS's accessibility, in a temporary build that takes menu commands in the background. There the picker opened and was cancelled, but no file could be chosen in it; what follows a choice is tested. VoiceOver, a 1x display and true full screen are still untried.

## Done: Phase 3.4, the feel of writing

2026-12-28. Refining what was there, with nothing animated. How it works is in [EDITOR](EDITOR.md), and the figures are in [PERFORMANCE](PERFORMANCE.md#after-phase-34).

- [x] **Keyboard.** Every one of 363 key presses compared with Apple's text view gives the same result; 96 did not before
- [x] **Caret.** As tall as the letters beside it, never past the column's edge, still in a window that isn't in front
- [x] **Selection.** Shift-click by the unit it began with, clicks above and below the text, dragging past an edge that is also the screen's
- [x] **Scrolling.** Whole pixels, no coasting after a key, a steady scroll bar that can be pulled, and the row in use held still when the width or text size changes
- [x] **Typing.** A space at a row's end moves nothing, and half-typed marks don't restyle the page
- [x] Looked at in the app's own drawing, off screen, before and after; speed measured on notes up to 10 MB

**Not seen or tried:** a real trackpad's momentum, a real drag at the screen's edge, and VoiceOver. Scrolling was tested with the events a trackpad sends.

## Done: Phase 4, the everyday notebook

2026-12-28. How it works is in [ARCHITECTURE](ARCHITECTURE.md#search), how it looks in [DESIGN](DESIGN.md#finding), and the figures are in [PERFORMANCE](PERFORMANCE.md#after-phase-4).

- [x] Measured before choosing: no index, no database, no new dependency
- [x] **Search** in every note by name or words, without accents, across line breaks and emphasis. 4 to 25 ms for a letter over 10,000 notes
- [x] **One phrase** written three years ago found among 10,000 notes by keyboard alone, in English and in Vietnamese typed without accents
- [x] **Find in a note**, next, previous, and the selected words
- [x] **Places**: caret and scroll for the last 200 notes, and the folder or tag shown, after a restart too
- [x] **Keyboard**: every part of it, with the list's Home, End and pages
- [x] **Moving and the trash**, with putting back. Tried in a real app bundle with throwaway notes
- [x] **Folders and tags**, unseen until used
- [x] Looked at in the app's own drawing, off screen, in light and dark

**Not seen or tried:** putting a note back with Finder's own command, VoiceOver, notes that are only in iCloud, and a first search on a slow or cold disk. Replacing words isn't there; it wasn't asked for.

## Done: Phase 5, seamless Markdown editing

2026-12-28. How it works is in [EDITOR](EDITOR.md#formatted-and-markdown), how it looks in [DESIGN](DESIGN.md#formatted-text), and the figures are in [PERFORMANCE](PERFORMANCE.md#after-phase-5).

- [x] **Formatted**, the view a new user sees: no marks, still edited directly, no preview pane
- [x] **Markdown**, the view there was, with every character. ⌘/ switches, and keeps the caret and the undo history
- [x] **Formatting** from a bar, a menu and the keyboard: bold, italic, strikethrough, code, links, three headings, lists, numbers, tasks, quotes, blocks of code
- [x] **Lists and tasks** that go on, step out, move in and out, and tick
- [x] **No silent reformatting.** Opening, moving about, finding and switching left files with mixed line endings, marks and accents the same to the byte, date included
- [x] **Every automatic edit undone by one undo**, over 120,000 random notes
- [x] **Speed** measured against Phase 4 on notes up to 10 MB
- [x] Looked at in the app's own drawing, off screen: formatted text and links in light and dark, the bar wide and narrow, nested lists and quotes, code, tables, Vietnamese, search, and the other three themes

**Not seen or tried:** VoiceOver, a real Vietnamese keyboard, opening a link in a real browser, copying into other programs, and the time from a key to the screen itself.

## Done: Phase 6, the Binding Ribbon

2026-12-28. The owner's own design, after four rounds of proposals were turned down. The [references](images/binding-ribbon/README.md) are twelve pictures; how it works is in [DESIGN](DESIGN.md#layout), and the figures are in [PERFORMANCE](PERFORMANCE.md#after-phase-6).

- [x] **Window**: one row at the top, the list, the page, thin lines
- [x] **List**: Timeline, Folders and Bookmarks from one control, search in its place, ⌘N
- [x] **Ribbon**, kept in `state.toml` and never in a file
- [x] **Focus**, and Esc back to what was there
- [x] **Bordeaux Heritage** as the default theme. The other four have new names, and whoever chose one keeps it
- [x] Compared with all twelve pictures by measuring both, in light and dark. [What differs](DESIGN.md#where-the-app-differs-from-the-pictures)
- [x] **Speed** measured against Phase 5
- [x] After the owner tried it: **a settings screen** instead of a file, a gear that opens it, themes chosen by sight, and messages without error codes or line numbers. [How it works](DESIGN.md#settings)
- [x] **The icon**, a nib cut out of the ribbon, [drawn separately](../assets/icon/README.md) and chosen by the owner. Checked as macOS draws it for the built app, at every size
- [x] **The ribbon** thicker, and tucked under the top row on a note without a bookmark, chosen by the owner from mock-ups on 2026-12-29. [How it works](DESIGN.md#the-ribbon)
- [x] **Movement**, from the owner's list, with the ribbon first. [What moves](DESIGN.md#what-moves), and [what it costs](PERFORMANCE.md#after-the-animations). Looked at frame by frame off screen
- [x] **Everything else that jumped**, after the owner found gaps on 2026-12-29: the stroke in the list, its views, Settings and all that is in it, menus, bars, messages and more
- [x] **Light, System and Dark** in Settings
- [x] **Tabs for the list's views**, in two styles and any order, and **Settings as a page of contents**, chosen by the owner from mock-ups on 2026-12-29. [The list](DESIGN.md#the-list), [Settings](DESIGN.md#settings)
- [x] **The rest of Markdown**, asked for by the owner on 2026-12-29: lines, underlined headings, tables, pictures, footnotes, plain addresses, HTML, character codes, note boxes. [How it works](EDITOR.md#tables), and [how it looks](DESIGN.md#formatted-text). Every kind was typed, edited and looked at in the app's own drawing, off screen
- [x] **Keyboard mastery**, asked for by the owner on 2026-12-29: every command by name, shortcuts for the gaps, shortcuts shown in menus and tooltips, and a page in Settings to look them up and change them. [How it works](SHORTCUTS.md)
- [x] **Templates**, asked for by the owner on 2026-12-29. Start blank, start from a template, or start and then choose one: under the plus, in a chooser on ⇧⌘N, either of which fills a note that is empty. They are managed in Settings. [How they work](TEMPLATES.md). Looked at off screen, in light, dark and a narrow window
- [x] **Date and number formats** in Settings, General, American by default, asked for by the owner on 2026-12-30
- [x] **Settings on quiet cards**, with small menus and switches that say On or Off, chosen by the owner from mock-ups on 2026-12-30. [How it looks](DESIGN.md#settings). Gone through from the keyboard by a test, and looked at off screen, in light, dark and a narrow window
- [x] **Writing statistics** at the foot of the page, asked for and chosen by the owner on 2026-12-29, and off until someone turns it on. [How it looks](DESIGN.md#writing-statistics), [what it counts](EDITOR.md#counting-words). Looked at off screen, in light, dark and a narrow window
- [x] **Quick Note**, asked for by the owner on 2026-12-29 and drawn again on 2026-12-30: a small card from any program, with a template, and a nib in the menu bar. [How it works](QUICK-NOTE.md)
- [x] **One search, a second way out of the settings, and no reading level**, asked for by the owner on 2026-12-30. ⌘P goes to the search over the list, which has previous versions too. Reading level was among the writing statistics for a day
- [x] **As many folders of notes as someone needs**, and one that new notes go in, asked for by the owner on 2026-12-30, with *Manage* and *Sort* under the tabs. [How it works](FOLDERS.md). Tests go through adding, cancelling, removing with its undo, a folder that is away, both orders and the smallest window. Looked at off screen, in light, dark and narrow windows. The system's own window for choosing was only tried in tests
- [x] **Two notes side by side**, with tabs on each page, asked for and chosen by the owner on 2026-12-29. [How it works](DESIGN.md#two-notes-side-by-side), and [what it costs](PERFORMANCE.md#after-two-pages). Looked at off screen, in light, dark and a narrow window
- [x] **Markdown on or off for each tab, and one note on both pages**, asked for by the owner on 2026-12-30. Keys pressed at random on either page, in both views, keep the two the same and can all be undone. Looked at off screen, in light and dark
- [x] **General** in Settings, with opening when the Mac starts, off by default, asked for by the owner on 2026-12-29. The Mac's own list of login items was left alone, so **that switch has not been tried on a real Mac**

**Not seen or tried:** the finished window on a screen, with the system's own three buttons in it. It was drawn off screen, and the real app was started and stopped without looking. Also VoiceOver, and movement on a 120 Hz display. *Reduce motion* has only been met on the Mac that runs the tests on GitHub, where it is on: there nothing moved.

## Done: six features the owner asked for on 2026-12-30

What can be seen of each is drawn as options first, and the owner picks.

- [x] **Version history.** [How it works and what it looks like](HISTORY.md), chosen by the owner on 2026-12-30. Tests cover damage, a full disk, two copies of the app, the trash, what other programs do, restoring with its undo, and deleting. Looked at off screen, in light, dark and narrow windows
- [x] **Search through time.** [What is found](HISTORY.md#search-through-time), and [how fast](PERFORMANCE.md#what-the-six-features-cost). Previous versions are below the current notes, in one list, chosen by the owner on 2026-12-30. Looked at off screen, in light and dark
- [x] **Find and replace.** One at a time, or all with one undo, in both views. [How it works](EDITOR.md#replacing), in a [second row](DESIGN.md#finding) of the find bar, chosen by the owner on 2026-12-30. Tested, also with marks put together at random. Looked at off screen, in light, dark and a narrow window
- [x] **An outline of the note,** in a panel on the right. [How it works](DESIGN.md#outline-and-backlinks), chosen by the owner on 2026-12-30, with Settings moved under the notes. Tests cover following the writing and the scrolling, the keyboard, two notes and a narrow window. Looked at off screen, in light, dark and narrow windows
- [x] **Links between notes.** [How they work and what they look like](LINKS.md), chosen by the owner on 2026-12-30. Tests cover the list, pressing, the card, going back, links to nothing, and renaming with its undo. Looked at off screen, in light, dark and a narrow window
- [x] **What links here,** in the same panel, with the sentence around each link
- [x] **Export to PDF.** [How it works and what it looks like](PDF.md), chosen by the owner on 2026-12-30: one page style, *As written*, and the choices beside the pages. With krilla, in one file so that it can be replaced. Tests read the finished file back. Looked at off screen, in light, dark and narrow windows. The system's own window for saving was only tried in tests

## Final product testing

These need a person, so they wait for the finished product and hold no phase open. Until then, none of this is verified.

- [ ] **Vietnamese by hand.** A paragraph with Apple's Telex and with a popular third-party keyboard, fixing accents mid-word, and undo. *Every problem is a test or a filed issue.* Tests simulate both ways these keyboards work, but no real one has been used.
- [ ] **VoiceOver.** *It reads the note, the caret, the list and its selection, and names every button.* So far only what macOS reports to a screen reader has been checked.
- [ ] **A second device.** *A change arriving through iCloud Drive or Dropbox, and working offline, lose nothing.* Tried on one Mac only, and it passed there.
- [ ] **Windows and Linux.** On Windows the tests pass and the main things were tried once ([what wasn't](AUDIT-PHASE-7.md#after-the-windows-repairs)). Nobody has written in it there. On Linux it was only built and started.
- [ ] **A day of real writing** by someone other than the author, with problems filed.

## Hand checks

Run these on each platform, and after every GPUI upgrade:

1. Make a note, click in it at once, and type. Quit within a second. Reopen: it is all there.
2. Click, double-click, triple-click and drag to select. Drag past the bottom edge.
3. Type with an input method. Its window sits by the caret.
4. Change the open note in another program, with and without unsaved edits.
5. Delete the open note's file. Then save it again.
6. Switch the system between light and dark.
7. Open a 10 MB note, scroll through it and type at the end.

## Risks

| Risk | What we do |
| --- | --- |
| GPUI is young and pre-1.0, with many open issues on Windows and Linux | Pin it, upgrade alone, keep the core free of it, try the other platforms before adding features |
| GPUI puts the caret wrong in right-to-left and mixed text | Say so. Fix upstream, or build on its glyph positions |
| Screen readers reach only what is on screen, and two fixes for GPUI are ours ([EDITOR](EDITOR.md#screen-readers)) | Offer them upstream. Check both at every GPUI upgrade |
| Lines with code are wrapped by our own code, which has to agree with GPUI's | A test compares the two at 174 widths. Run it at every GPUI upgrade |
| Network folders and a second synced device have never been tried | Said here. A slow disk was imitated, and synced folders tried on one Mac |
| Linux limits how many folders a program may watch | Try a very large folder there. Fall back to checking when the window is entered |
| One Mac is all we have measured | Say so beside every number |
