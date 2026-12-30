# Folders of notes

Asked for by the owner on 2026-12-30: as many folders as someone needs, wherever they are, and one that new notes go in. The owner chose how it looks from mock-ups. In the app it is always *Add Folder* and *Remove Folder*.

## What it promises

- **A folder is never moved, copied or changed** by being added or removed. Removing one only takes it out of notanib. Its files stay where they are, its notes keep their versions, and *Undo* brings it back in its place, with the notes that were open in it.
- **A folder that can't be reached keeps its place.** It may be on a disk that isn't connected, or have been moved. Its notes are never taken for deleted, its bookmarks stay, and it comes back by itself. We look every three seconds while the window is in front, and only for folders that are away or on another disk.
- **No note is there twice.** A folder inside one that is there already isn't added, and the app says where it is. Nor is one with a folder of ours inside it: that one has to be removed first.

## Where new notes go

In the folder that is being looked at: the highlighted one, the open note's, or the one shown on its own. Otherwise, and always for a [Quick Note](QUICK-NOTE.md), in the folder chosen in Settings, Folders, under *New notes go in*. The first folder is that one until another is chosen. While it is away, new notes go in the next folder, and the app says so: *Travel Drive isn't connected, so this note is in Writing.*

## What it looks like

- **The first time,** the page asks *Where should your notes live?* The first row makes a folder called notanib in Documents and starts an empty note. The other one opens the system's window for choosing folders.
- **Settings, Folders** has the folder for new notes, and a card with all of them: the name, where it is, which shows it in the Finder, and *Remove*. *Add Folder…* is at the top right on the row of the page's name, which doesn't scroll. What was done is said under the list, so that it never covers the new folder.
- **Adding from anywhere is one press.** *Add Folder…* in *Manage*, in File and on ⌘O open that page and the system's window over it. Several can be chosen at once. Who presses Cancel is back where they were.
- **What was added is lit for a moment**, on that page and again in the list. So is a folder that turns out to be there already.
- **In the list,** every folder is a row at the top, in the order they were added. *Manage*, under the tabs, has Collapse All, Expand All, Add Folder… and Remove Folder…. A row's own menu, from a right click or its three dots, has New Note Here, Use for New Notes, Show in Finder and Remove from notanib.
- **Two folders with one name** each say where they are.
- **One that is away** is faded, and says *Not connected* or *Not found*. Opened, it says what brings it back, with *Find Folder…* for one that was moved, and *Remove*. Everything known about its notes follows to where it is found.

## What is shared

- Search, tags, the timeline and the bookmarks go over all the folders.
- [Links](LINKS.md) can go from one folder to another. A name alone finds the note in the same folder first. The list after `[[` says which folder a note is in.
- Each folder can have its own `Templates`. They are one list in the app, and a new one is saved in the folder for new notes.

## How it is kept

`state.toml` has the folders in their order, the one for new notes, and which are open in the list, as whole paths. A file from before 2026-12-30 had only one, which becomes the first. Whether folders are the same, or inside each other, is asked of the disk, so a link to a folder and capitals don't fool it.

**Not tried yet:** the system's own window for choosing, and a real disk being unplugged. Tests answer for the window, and move a folder away and back.
