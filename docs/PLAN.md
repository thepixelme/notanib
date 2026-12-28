# Plan

`[x]` means done and checked on macOS 27. Anything beyond Phase 2 is in the [roadmap](ROADMAP.md).

## Phase 1: an editor you can trust

**Done when** you can launch notanib, open a folder, browse, create, edit comfortably, save, close and reopen without losing anything, on every platform we claim.

- [x] Window, resizing, light and dark, shortcuts, menus
- [x] Editing: caret, selection, words, rows, clipboard, undo, wrapping, scrolling
- [x] Text by grapheme, with the input method protocol
- [x] Markdown styling, in the background for large notes
- [x] Font, size and line height settings
- [x] Open a folder, list, create, open, rename, save, save as, autosave
- [x] Outside changes, conflicts, missing files, recovery copies
- [x] Tests of the core and the views
- [x] Release measurements on one Mac
- [ ] **Vietnamese by hand, on macOS.** Type a paragraph with Apple's Telex and with a popular third-party keyboard, including fixing accents mid-word and undo. Tests simulate both ways these keyboards work, but no real one has been used.
- [ ] **VoiceOver by hand.** It reads the note, the caret and the list, and names every button.
- [ ] **A day of real writing** by someone other than the author, with problems filed.
- [ ] **Windows and Linux.** Builds, tests pass, and the hand checks below. Needs a machine or CI for each.

### Hand checks

Run these on each platform, and after every GPUI upgrade:

1. Make a note, click in it at once, and type. Quit within a second. Reopen: it is all there.
2. Click, double-click, triple-click and drag to select. Drag past the bottom edge.
3. Type with an input method. Its window sits by the caret.
4. Change the open note in another program, with and without unsaved edits.
5. Delete the open note's file. Then save it again.
6. Switch the system between light and dark.
7. Open a 10 MB note, scroll through it and type at the end.

## Phase 2: ready to share

**Done when** a stranger can download notanib, open it without warnings, and find any note.

- [ ] CI on the three systems: format, lint, test, build. *Every push shows all three.*
- [ ] Search across the folder. *Under 50 ms for 10,000 notes; "dep" finds "đẹp".*
- [ ] Find in the note.
- [ ] Move a note to the system trash.
- [ ] Remember the caret and scroll position between runs.
- [ ] App icon.
- [ ] Third-party licence notices in every download, made by `cargo-about`; `cargo-deny` in CI.
- [ ] Signed downloads: Developer ID and notarization on macOS, a signed installer on Windows, and a Flatpak or AppImage on Linux.

## Risks

| Risk | What we do |
| --- | --- |
| GPUI is young and pre-1.0, with many open issues on Windows and Linux | Pin it, upgrade alone, keep the core free of it, try the other platforms before adding features |
| GPUI puts the caret wrong in right-to-left and mixed text | Say so. Fix upstream, or build on its glyph positions |
| Screen readers can read the note but not move the selection | Needs a small change in GPUI, or an action on our side |
| One Mac is all we have measured | Say so beside every number |
