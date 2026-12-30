# Version history

Asked for by the owner on 2026-12-30: get back anything that was deleted or overwritten, by paragraph or whole, and search what notes used to say. No Git, no server, nothing to set up. This is how it works, how it is kept, and what it looks like.

## What it promises

- **The note comes first.** A version is taken after the note is saved, on a thread of its own. Typing and saving never wait for it, and nothing that goes wrong with it can stop a save.
- **It never writes in the notes folder,** and never changes a note. Putting something back is an ordinary edit that one undo takes away.
- **It stays on this computer,** in `history` beside the recovery copies, readable only by the person's own account. It isn't encrypted, as the notes aren't.
- **What is deleted from it is gone from it.** The file is written again without it.

## When a version is taken

Saving happens every few seconds, so not every save is a version. One is taken:

- of the note as it was, before the first change notanib makes to it;
- after two minutes without a change, and every ten minutes of steady writing;
- of the text just before a save that loses 40 letters or more, at once or little by little, however soon after the last version. This is what a version is for;
- before and after another program's change to a note that is open, or that already has versions;
- of both sides, when the writer chooses between two versions of a note;
- when the app quits. Quitting waits at most 0.3 s for it. If the disk is slower than that, the next change to the note makes the version.

A note that notanib never changed has no versions. Opening one doesn't make any.

**What can still be missed:** words that were written and deleted again within the same few seconds, before any save; what another program did to a note that was closed and had no versions; and more than one change by another program between two looks. Notes over 8 MB have none. Pictures aren't kept, only the words that point to them.

If a version can't be written, it is tried again every minute, and the note is saved all the same. Nothing is said about it.

## The files

One text file for each note, named by a number. It starts with where the note is, and then has its versions, oldest first. Each says when, why, how long it is, and a checksum. A version holds only what differs from the one before, by paragraph, and every 32nd holds the whole text.

- **A new version is added at the end** and nothing before it is touched, so a crash can only spoil the last one.
- **A damaged part is stepped over.** Everything before it is there, and everything after the next whole text. The next version after damage is a whole one.
- **A file from a newer notanib** is left alone.
- Two copies of the app take turns, by a lock on the folder.

## Names, folders and the trash

- **Renamed or moved in notanib:** the versions go along.
- **Only capitals changed by another program:** the versions go along.
- **Renamed or moved by another program:** when a note is gone and a note without versions says exactly the same as its last version did, it is that note. If several do, the one with the same name is. A whole folder of notes that was moved is found the same way, if the names are the same too. If that doesn't settle it, nothing is guessed: the old versions stay under the old name and can still be found.
- **In the trash, or gone:** the versions stay for as long as versions are kept, counted from that day, so a note can be brought back after the trash was emptied. A new note with the old name starts a history of its own. A file that was only missing for up to a day is the same note, since some programs save by removing a file and putting another in its place.
- **Several folders of notes** share one place for versions, and a search looks in all [the folders that are in notanib](FOLDERS.md). Taking a folder out keeps its versions.

## How long

*Version History* in Settings, or `keep-versions` in `settings.toml`: `"month"`, `"half-year"`, `"year"` or `"forever"`. **A year is the default.** The time is counted from when a version was replaced, not from when it was written. So a sentence that stood for three years and was deleted yesterday can be found for another year. Older ones are deleted when the app starts and once a day. What a note says now is never deleted for its age. While `settings.toml` can't be read, nothing is.

*Keep previous versions*, `version-history` in the file, can be turned off. Then no new ones are taken, and those there are stay, however old, until someone deletes them. The page says so.

Choosing a shorter time in Settings, or turning it on again, asks first if that deletes any, and says how many. *Use the original settings* leaves both as they are.

There is no thinning out. It would drop just the version someone looks for, and saves little: a version is mostly a few hundred bytes. No version is taken while the disk has less than 200 MB free.

## Deleting for good

One version, all of a note's, one passage, all of the notes that are gone, or everything. A version holds what changed since the one before, so the file is written again without it. **Deleting one version doesn't delete a sentence** that is in its neighbours too, and the question before it says so.

**A passage** is one paragraph. It goes from every version of its note that has exactly those words. A version where it was worded differently keeps its own wording, and so does the note as it is now. A version with nothing left in it goes as well.

What notanib can't reach: Time Machine, other backups, and what a disk keeps of deleted files. The app must not promise more than *deleted from notanib*. **Moving a note to the trash, and emptying it, doesn't delete its versions.** The app has to say so where someone would expect otherwise.

## What it looks like

*Version History* is in the menu of a note in the list, in the File menu and among the commands. It has no button and no shortcut of its own; Settings can give it one. The owner chose this look on 2026-12-30, after Writer's.

- **The versions take the place of the list of notes**, by day, with how many words each has. *Notes* above them goes back, and so does Escape. It opens at the newest version that differs from the note. The arrow keys go through them, and Return goes to the page.
- **The page shows the chosen version**, in the same type as the note. Nothing can be written there. Words that aren't in the note any more are tinted, and each paragraph that has some has its own *Restore* beside it.
- **Compare** puts it beside the note as it is, paragraph by paragraph on one height, each with a tint on the words only it has. There is no red or green, as neither is right or wrong.
- **Restoring a paragraph** puts it over the one that took its place, or after the nearest one before it that is still there. **Restoring the version** replaces the note's words. Both are one edit in the note, and *Undo* in the message takes it back for as long as nothing else was written. What the note said before becomes a version first.
- **A note that is gone** is written again where it was, in a new file, and its versions go with it. If another note has its name by now, it gets the next free one.
- **Settings** has a page for it, with how many versions there are, how much room they take, and deleting those of deleted notes, or all.
- **Deleting** is under the three dots, and for one passage in its right-click menu. Every one asks first, with *Cancel* already chosen, and says that a backup may still have it.

In a narrow window the versions lie over the page, as the list does. Comparing puts them away.

## Search through time

The search over the list of notes finds both. **Current notes** come first, as they always did, and **Previous versions** are below them in the same list, each with a count (the owner's choice on 2026-12-30, after Evernote's). A part with nothing in it isn't shown. The two are looked through at the same time, so the slower one decides, and that is [a few thousandths of a second](PERFORMANCE.md#what-the-six-features-cost).

A row there has the note's name, the day of the last version that had the words, and the words themselves. *Deleted note* is said where the note is gone. Pressing it, or Return after going there with the arrow keys, opens that version at the words. *Search* goes back to where one was.

What is found is a **passage that is no longer in its note**: a paragraph that had the words, and was deleted or changed so that it hasn't any more. Templates are left out, as in any search, and so is what a note on the page says again but hasn't saved yet. It is found once, in the last version that had it, not in each of the versions it was in. A passage that is still in the note isn't counted. All of a note that is gone counts.

It is kept in memory like the notes themselves, folded in the same way, and only holds paragraphs that some version changed. Nothing more is written to disk.

All the words have to be in one paragraph. If they were typed as a phrase and the note no longer has that phrase, it counts as gone, even if each of the words is still there.
