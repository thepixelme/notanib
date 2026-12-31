# Audit before Phase 7

2026-12-30, of `0210df3`. Made before notanib goes to Windows and Linux.

Two faults that could cost words were found first and are already repaired: files left open after every save (`6b8adaa`), and renaming a link over its own note (`fd4f2d1`).

**Repaired on 2026-12-30, for the Mac:** W1 to W7, B1 to B8, S1 to S4, T1, T3, T4 and D1, and of T2 the breaks that could cost words. Each has a test that was seen to fail without its repair. Times before and after are in [PERFORMANCE](PERFORMANCE.md#after-the-audit). T5 waits until Windows and Linux are worked on. The breaks were then planted again, with 110 new ones from someone who had not seen the tests. The tests now notice 73 of the 86 and 109 of the 110, and none of the 14 others can lose words. That turned up one more hole, now closed: when a note moved to another disk, the original was deleted before the new name was sure to be on that disk, so a power cut could have lost it. It was tried once that notanib builds on Windows and Linux. What is said below is how it was before. **The rest isn't started.**

**Repaired for Windows on 2026-12-30,** built and tested on a computer with Windows 11 and NTFS: P1 to P8 and P10, as far as they are about Windows, and F1. [What was checked and what wasn't](#after-the-windows-repairs). Linux is as it was.

## In short

- **The heart is sound.** Saving, conflicts, line endings, version files and formatted editing held up against five fresh reviews and 20,000 random edits. No rewrite is needed anywhere, and no dependency should go.
- **At the edges words can still be lost,** most of all in Quick Note (W1), and the warning about a failed save is hard to read (W2).
- **It is still fast.** Starting takes as long as in the first version. A key takes a little longer, far below what anyone can see.
- **The app is much bigger:** 9.6 MB to download instead of 3.6. The limit is 30.
- **It runs on Windows and Linux today,** pictures below, but isn't ready for anybody's notes there. On Windows version history can't be written at all, and our typefaces don't load.

How it was done: five reviewers who hadn't seen the code before took one subject each (safety, structure, speed, other systems, documents and tests). I then ran their tests again or read the code for each finding. **Proven** means that a test, a run or a picture showed it. **Read** means only the code says so.

Size: S is hours, M is a day or two, L is most of a week or more.

## Then and now

The first version is `6673b5b` of 2026-12-27, the end of Phase 1 and the version the goals in [PERFORMANCE.md](PERFORMANCE.md) were first measured with. Same Mac (M4 Pro, 48 GB, macOS 27.2), on power, nobody using it, release builds one after the other in two rounds with `scripts/measure.py`. Both rounds are shown.

| | First version | Today |
| --- | --- | --- |
| Start, 10 KB note, middle of 8 | 125 / 126 ms | 129 / 125 ms |
| Start, 10 MB note, middle of 3 | 129 / 127 ms | 137 / 135 ms |
| Very first start of a new copy, middle of 3 | 277 / 230 ms | 305 / 291 ms |
| A key in a 10 KB note, handled and drawn | 0.3 / 0.5 ms | 0.5 / 0.8 ms |
| The same, 1 MB | 0.5 / 0.4 ms | 1.0 / 0.6 ms |
| The same, 10 MB | 1.7 / 1.6 ms | 2.2 / 2.1 ms |
| Slowest 1 in 100 draws, 1 MB | 0.9 / 0.9 ms | 5.2 / 2.4 ms |
| Memory at rest | 39 / 39 MB | 45 / 44 MB |
| Processor at rest, over 10 s | 0.0 / 0.1% | 0.0 / 0.0% |
| The program | 8.5 MB | 22.5 MB |
| Download, zipped | 3.6 MB | 9.6 MB |
| Lines of Rust, tests included | 6,185 | 71,996 |
| Packages in the lock file | 717 | 733 |

"Handled and drawn" adds two middle values. A frame at 120 Hz lasts 8.3 ms.

What only today's version has:

| | |
| --- | --- |
| Search in 10,000 notes, each letter, until the results are ready | 15 ms in the middle, 21 at worst, three runs |
| Memory with 10,000 notes, at rest | 105 MB (96 after Phase 4) |
| Turning pages, one draw | 0.1 to 0.4 ms, 1.4 for the slowest 1 in 100 |
| Scrolling, one draw | 0.3 ms, 17 for the slowest 1 in 100 |

The last number is the same for 10 KB and 10 MB, so it isn't our work growing with the note. I think it is waiting for a screen that was off, but I couldn't show it.

**Not measured:** the time from a key to the screen. The screen was off, and macOS then shows no frames. The last ones are in [PERFORMANCE.md](PERFORMANCE.md).

### A long sitting

The repair for files left open, tried in two ways, always with the 256 open files macOS allows an app:

| | Before the repair | After |
| --- | --- | --- |
| The whole app off screen, 400 saves one after the other | The 249th save failed, and every one after it. The words were in the recovery copy, and the strip said "Too many open files" | All 400 saved, no file left open |
| The real window, opened as Finder does, typing for 13 minutes | 150 files left open, one more with nearly every save | None |
| Memory over those 13 minutes | 48 to 49 MB | 49 to 50 MB |

The real windows stopped there, so more than 256 saves were seen off screen only.

## What to repair on every system

### Words can be lost

| | What happens | Where | Evidence | Size |
| --- | --- | --- | --- | --- |
| **W1** | **A Quick Note closes although its words couldn't be kept.** If the disk is full or refuses, Esc, a click into another program or quitting closes the card. The next one is empty and nothing is said. The main window refuses to close in the same case | `workspace/slip.rs:338-372` | Proven, by three reviewers apart | S |
| **W2** | **The warning can't be read.** See below | `workspace.rs:2707` | Proven, pictures | S |
| **W3** | A damaged `quick-note.toml` counts as empty and is written over | `slip.rs:66-75` | Proven | S |
| **W4** | A power cut can leave that file, the settings or the state empty, since they aren't flushed to the disk as notes are | `config.rs:803` | Read | S |
| **W5** | When two saves overlap, an older text can replace a newer recovery copy | `workspace.rs:2053` | The write is proven, the overlap never happened in a test | S |
| **W6** | A recovery copy isn't offered again if the note's name holds a line break (or isn't UTF-8, on Linux) | `core/recovery.rs` | Proven. Very rare | S |
| **W7** | "Close it" on a note that can't be saved removes the recovery copy before version history has the words. If history can't write either, they are only in memory | `workspace.rs:1469-1480` | Read | S |

**What someone sees when a save fails (W2).** An orange strip appears above the page and stays until the save works: "Not saved: (the reason). Your writing is kept, and saving will be tried again.", with a *Try now* button. If the words can't be kept anywhere else either, it says to keep the window open. The strip itself can't be missed. Its words can: since the animations went in (`4470e22`) they have the page's ink instead of the colour made for the strip.

| Light: 2.2 to 1, should be 6.4 | Dark: 1.6 to 1, should be 9.0 |
| --- | --- |
| ![](images/phase-7/not-saved-light.png) | ![](images/phase-7/not-saved-dark.png) |

The dark picture shows the worst case: three buttons, and a question that can hardly be read. **Proposal:** one line gives back the colour [DESIGN.md](DESIGN.md) already promises, and a test holds it there. The design stays as it is. Some reasons are also the system's raw words, such as "Too many open files"; plain words for the likely ones (full disk, no permission, disk gone) already exist for most.

### Wrong or broken

| | What happens | Where | Evidence | Size |
| --- | --- | --- | --- | --- |
| **B1** | One value it doesn't know empties the whole state file: bookmarks, the list of folders, the order of templates. Going back to an older version is enough | `config.rs:689` | Proven | S |
| **B2** | A note renamed in Finder only in its capitals loses sight of its versions. They still exist | `core/history.rs:822` | Proven | S |
| **B3** | After a rename, "Show it" for recovered words says the note is gone, and a note opened during its own rename keeps the old name | `workspace.rs:1608-1712` | Proven | S |
| **B4** | Where capitals count (Linux, a few Macs), renaming `note.md` also changes links to `Note.md` | `core/links.rs:355` | Proven | M |
| **B5** | Version history can stop without a word if its thread ever dies | `core/keeper.rs:85-97` | Read | S |
| **B6** | "Keep mine" over a file that isn't readable text leaves no version of what it replaced | `core/note.rs:80` | Proven. Rare | S |
| **B7** | *Save As* over the note on the other page drops what was typed there in the last second | `workspace.rs:1208` | Proven. Very rare | S |
| **B8** | A date the system can't write would close the app, since the check does the opposite of what it should | `dates.rs:169` | Proven. No ordinary way there | S |

### Slow

| | What happens | Where | Evidence | Size |
| --- | --- | --- | --- | --- |
| **S1** | **Pictures are looked for on the disk while drawing.** On a slow network drive the window stands still | `editor/picture.rs:120-141` | Proven: three missing pictures and a disk that needs 50 ms gave 1 s | S |
| **S2** | *Show Folder or Tag* takes 0.06 s with 50 folders, 0.6 s with 500 (10,000 notes) | `workspace/organise.rs:344` | Measured | S |
| **S3** | Starting, adding or removing a folder and opening Quick Note ask the disk on the main thread, so a drive that is gone can hold them up | `workspace.rs:760`, `folders.rs:597`, `slip.rs:148` | Read | M |
| **S4** | With the find bar open, a key takes 11 to 30 ms in a 500 KB note. Under 100 KB it is fine | `editor/find.rs:10, 138-172` | Measured | S |

**Leave alone:** 6 to 7 ms a key in a 10 MB note full of formatting, and undo without a limit. Neither has a shown benefit.

### Tests

- **T1. Quitting is safe today, but nothing guards it.** I broke four of its safety lines at once (closing, ⌘Q, saving on quit, the Quick Note's words) and all 353 tests still passed. Closing and quitting work differently on each system, so Phase 7 changes exactly this. **Do this before anything is ported.** M
- **T2.** Of 86 small breaks, the tests noticed 43. The most harmful of the rest are about recovery copies after a rename, and a note moved between disks while another program writes in it. M
- **T3.** One test fails when the Mac is busy (`a_key_stops_the_page_from_coasting`). S
- **T4.** Three tests put a temporary file in the real Trash and take it out again. S
- **T5.** CI builds only for the Mac, and `deny.toml` checks only the Mac's packages. Linux has about 150 more. S

### Documents

Mostly true: all 226 local links work, and shortcuts, defaults, limits and contrast tables match the code. Wrong, all together S (**D1**):

- The pictures in the README show the old window. *Settings* there leaves out Folders, Templates and Version History.
- `THEMES.md:23` tells people on Windows and Linux to edit a file by hand, which Settings now does.
- `DESIGN.md` has six parts in Settings (seven), the ribbon at 18 (23), the removed reading level and old tab padding. `DEPENDENCIES.md` is wrong about `dwrote` and krilla's crates.
- `PLAN.md` and `ROADMAP.md` still call finished work "being built" or "for later".

## Windows and Linux

Built and run on GitHub's own machines (Windows Server 2025, Ubuntu 24.04 with X11 and a software graphics card), on the branch `audit/other-systems`, which isn't for `main`.

| | Windows | Linux |
| --- | --- | --- |
| Compiles | yes | yes |
| Starts, takes typing, saves it, Vietnamese included | yes | yes |
| Core tests | 170 pass, 38 fail. With one word added for P1: **199 and 9** | all 212 pass |
| App tests | 256 pass, 74 fail | 281 pass, 55 fail |
| The program (with measuring built in) | 30 MB | 42 MB |

Many app tests press Mac keys, so most of those failures say little. I didn't go through them one by one.

| Linux | Windows |
| --- | --- |
| ![](images/phase-7/linux.png) | ![](images/phase-7/windows.png) |

### Must be right before anyone's notes are opened there

| | What happens | System | Evidence | Size |
| --- | --- | --- | --- | --- |
| **P1** | **No version can be written.** Windows refuses to lock a file opened only for adding. The app still says "What you had is in Version History" | Windows | Proven, the repair too (`core/history.rs:585`) | S |
| **P2** | Folders inside folders: moving a note into one fails, and links are written that work only on Windows | Windows | The links are proven by the failing tests, the moving is read | M |
| **P3** | A second start is a second notanib. The two replace each other's Quick Note, bookmarks and folders | both | Read; the replacing is proven | M |
| **P4** | A new note, a rename or a move looks first and replaces after, so another program's file can be lost in between | Windows | Read (`core/store.rs:606`) | S |
| **P5** | A save drops the file's creation date, permissions and attributes | Windows | Read | M |
| **P6** | Every time is Greenwich's. An evening in Toronto is dated tomorrow, also in dates put into notes | Windows | Read (`dates.rs:403`) | S |
| **P7** | Nothing can be thrown away. *Move to Trash* refuses and says so | both | Read (`core/trash.rs:101`) | M each |
| **P8** | Searching would download every OneDrive file kept only in the cloud | Windows | Read | S |
| **P9** | Up to about 5 seconds of typing are lost at log-out | Linux | Read | S |
| **P10** | Names such as `CON`, or a folder ending in a dot, are let through | Windows | Read | S |

### Would show that it came from a Mac

| | What happens | System | Evidence | Size |
| --- | --- | --- | --- | --- |
| **F1** | **None of notanib's typefaces load, and bold isn't bold.** Windows puts the letters' design size into the name: ours are "Source Serif 4 14pt" and "Inter 18pt 18pt" there, so asking for "Source Serif 4" finds nothing. With that taken out of the way, both load, bold included | Windows | Proven, cause and repair, on the same machine | S |
| **F2** | Two bars on top of each other: the system's and ours, which doesn't move the window | Windows, KDE, X11 | Proven on Windows, picture above | L, with F3 |
| **F3** | On GNOME the window has no frame at all: no close button, no edges to pull | Linux | Read ([GNOME leaves the frame to the app](https://discourse.gnome.org/t/proper-way-to-render-window-decorations-on-wayland-for-non-gtk-apps/6734)) | L |
| **F4** | No menus. What is only in the Mac's menu bar can be reached through the command palette or not at all | both | Read | M |
| **F5** | It says "Open when your Mac starts", "This needs macOS 13", "Saved on this Mac", "Finder", "Trash" on Windows, and offers the Mac's typefaces | both | The first two are proven by a picture, the rest is read | S |
| **F6** | Ctrl+Alt shortcuts are dead on many European keyboards, and [Microsoft advises against them](https://learn.microsoft.com/en-us/windows/win32/uxguide/inter-keyboard). Linux desktops take some for themselves | both | Read | M |
| **F7** | No Quick Note from other programs, no icon beside the clock, no opening at start | both | Read | L |
| **F8** | No icon on the program | Windows | Read, and the taskbar shows a plain one | S |
| **F9** | Pasting from a browser or Word loses the formatting | both | Read | M on Windows |
| **F10** | The middle button doesn't paste | Linux | Read | S |
| **F11** | More contrast and less motion, chosen in the system, aren't noticed | both | Read | M |
| **F12** | Sticks and other drives that go away are noticed late | both | Read | S |

### What GPUI 0.3 gives us there, and what it doesn't

Read in its sources. It works on both: drawing, typing in other languages, file windows, dark mode, screen readers, screens of different sharpness. It doesn't:

| Missing | What we can do |
| --- | --- |
| Menus on both (`set_menus` only stores them) | Draw our own |
| Moving the window by our own bar on Windows | Mark the bar and its buttons for the system, which GPUI can |
| Formatted text on the clipboard | Our own call on Windows. On Linux only by changing GPUI |
| Shortcuts from other programs on Wayland ([the crate says X11 only](https://github.com/tauri-apps/global-hotkey)) | [The desktop's own way](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.GlobalShortcuts.html), where there is one |
| Keeping the Quick Note card on top, or choosing its place, on GNOME | Nothing. Wayland's own rule |
| Coming back after the graphics card is lost, on a Linux machine without a real one | Only by changing GPUI |
| Linux's settings for how letters are drawn | Only by changing GPUI |

### Giving it to people

- **Windows:** the Microsoft Store is [free for one person](https://blogs.windows.com/windowsdeveloper/2025/09/10/free-developer-registration-for-individual-developers-on-microsoft-store/), signs the app and gives no warning on opening. Signing it ourselves is [about $10 a month](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/smartscreen-reputation), for one person only in the USA and Canada, and warns people until enough have downloaded it.
- **Linux:** Flathub is where most people look. It asks that [the use of AI is disclosed](https://www.gamingonlinux.com/2026/10/flathub-walked-back-their-generative-ai-ban-replaced-with-a-disclosure-policy/), and that a person, not an AI, writes and sends the request. A plain download (AppImage) asks for nothing.

## Healthy, leave alone

- **Saving:** a temporary file, flushed, the old text compared as late as possible, one rename. A crash leaves the old text or the new.
- **Conflicts** never replace anything without a choice. A window stays open while its words are nowhere else.
- **Bytes:** line endings, byte order marks and missing last line breaks come back exactly. Text that isn't UTF-8 is refused, not converted.
- **Formatted editing:** 20,000 random edits lost no letter.
- **Structure:** core never mentions GPUI. The big files are long but not tangled: of about 45 commits to `workspace.rs`, 4 were repairs and none came from its size. Splitting them has no shown benefit.
- **Duplicated code:** six small repeats in 72,000 lines. Two had drifted apart (W6 and B8) and are listed.
- **Dependencies:** every direct one is used, all licences fit, and nothing in the app can speak HTTP or TLS.
- **Speed with 10,000 notes:** 0.6 ms a key. Saving, loading, searching, versions and pictures work in the background. Nothing runs at rest.
- **Keys** for moving and editing already have their Windows and Linux form, and settings already go to the right folders.

## Couldn't check

- The time from a key to the screen, on any system.
- A real network drive, a synced folder, a power cut. The crash test and the full-disk test were not run again on their own for this.
- A person's own Windows or Linux computer: real graphics cards, GNOME and Wayland, touchpads, input methods, Narrator, NVDA, Orca, two screens.
- On the Mac: VoiceOver, 120 Hz, the switch for opening at start, ⌃⇧Space over another program.
- Published security advisories for the Linux and Windows packages. One in `zbus`, through GPUI, is known ([PLAN.md](PLAN.md)).

## After the Windows repairs

2026-12-30, on a computer with Windows 11. All 241 core tests and 365 app tests pass there, the speed limits hold, and so do the checks of the code, of licences and of known flaws. Before, 52 core tests failed.

| | Now | How it was checked |
| --- | --- | --- |
| P1 | Versions are written | Tests, and seen in the app |
| P2 | Links have `/` on every system. To another disk they have the whole address, `file:///D:/…` | Tests |
| P3 | A second start hands its note to the first and ends ([how](ARCHITECTURE.md#one-at-a-time)) | Tests, and two real starts |
| P4 | Windows looks and renames in one step | A test with many at once |
| P5 | A save keeps the creation date, who may read the file, and marks such as hidden | A test |
| P6 | Times are local, by the rules of that date | Seen in the app. No test would notice Greenwich's time |
| P7 | The Recycle Bin, and back. It refuses where there is no bin | Tests with the real bin and a shared disk, and in the app |
| P8 | Files kept only in the cloud aren't read | A test with the mark that Windows gives them, not a real OneDrive |
| P10 | Such names are refused | Tests |
| F1 | All three typefaces load, with bold and italic | A test, and seen in the app |

Not checked: a real OneDrive, a memory stick, a disk that isn't NTFS, a power cut, a Recycle Bin that is switched off, a real Vietnamese keyboard, Narrator. On a Mac, the same evening: every check passed, and in the built app, with made-up notes on a small temporary disk, a note was saved, its versions were taken, it went to the trash and came back unchanged, and a second start kept to the one app. Restoring a version was tried there on 2026-12-31: the file came back byte for byte, the text it replaced stayed in Version History, and Undo brought that text back. The Windows look changed nothing on a Mac: the same 16 screens, every menu item and every shortcut, before and after.

A shared disk in the test was this computer's own, reached as `\\localhost`.

**The Windows look, the same evening:** F2, F4, F5, F6, F7 and F8 are repaired for Windows ([how it is now](DESIGN.md#on-windows)), from mock-ups the owner chose from. F9 and F11 are open.

Pressed for real there, late the same evening, on one screen at 100%:

- Full screen with F11, from a normal and from a filled window, and back by the key and by the button. Minimizing out of full screen, and coming back to it.
- Filling the screen and going back, by the button, a double-click on the row, Win+arrows and dragging. Half the screen by dragging and by keys. The layouts that Windows shows over the middle button.
- Quick Note from the nib, over another program: the card has the keyboard, the note is saved, and the other program has the keyboard again. Windows drew a shadow of its own around the card's empty room, 730 by 630 points. That is repaired.
- *Open when Windows starts*: Windows lists notanib when it is on, and no longer when it is off. Switched off by Windows, the row says so.
- Quick Note by a key over another program. The key was Ctrl+Shift+F9, given in `shortcuts.toml`, since another program has the usual one on that computer.
- The first notice, and *Turn off* in it: the choice is kept, and notanib ends.

Once, a press on the close button did nothing while another program was in front. It came from a script, and nine more like it all worked, so the cause isn't known.

Not tried: signing in to Windows with it on, and a second screen or another sharpness.

## Proposed order

1. **Close the holes** on the Mac: W1 to W7, B1 to B8, and T1 before them. About a week, in small steps.
2. **Never wait for a disk:** S1 to S4. T2 to T5 and D1 go along. A few days.
3. **Safe on Windows and Linux:** core tests on both for every change, then P1 to P10. One to two weeks.
4. **At home there:** typefaces and wording (F1, F5, F8) first, since they are cheap and seen at once; then one bar with its own buttons and a menu (F2 to F4); then the rest.
5. **Quick Note there, and the installers.** Last.

## Only the owner can decide

1. **Whether this order is right,** and whether 1 and 2 may begin.
2. **Which system comes first.** I suggest Windows: more people, one desktop, a free store. Linux needs less for safety but has many desktops.
3. **How the top bar and the menu look there.** Mock-ups first, before any code.
4. **Shortcuts there.** The Ctrl+Alt ones need new keys.
5. **Where people get it:** the Microsoft Store, and Flathub with the disclosure or a plain download.
6. **New dependencies,** if the Trash or time zones should not be written by hand. I would ask for each.
