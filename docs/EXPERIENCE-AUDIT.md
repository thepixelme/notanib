# Experience audit

2026-12-28, on the app at `6673b5b` (the later commit `54781eb` changed only docs). macOS 27.2.1, Apple M4 Pro, built-in display at 2x. Sample notes only.

**The question:** what would someone notice who meant to write here for hours?

**The short answer:** the ground is good. It starts at once, typing is immediate, the page is calm, and Vietnamese looks right. Three things keep it from being trusted and loved yet: some failures are handled safely but explained badly, the page isn't set for long reading and writing, and much of the window can't be reached without a mouse.

## How it was looked at

Light and dark, at 1040 × 760. Also 1680 × 980 with the list hidden (light), 420 × 480 with it hidden (dark), and 420 × 320 with it showing (dark). Notes in English and Vietnamese, with headings, lists, quotes, code, links and mixed scripts. Files were changed, deleted and made unreadable while open.

Each finding says how we know:

- **Seen**: observed in the running app.
- **Read**: follows from the code, not reproduced.
- **Guess**: a hypothesis to test.

**Not looked at:** Windows, Linux, a real input method, VoiceOver, other displays, increased contrast, cloud-synced or network folders (iCloud Drive and Dropbox were tried later, see [PLAN 6](PLAN.md)), and a long real writing session. The conflict strip wasn't seen this time because the window was covered. The files showed that the conflict was handled safely.

## What works

- First frame 126 to 211 ms in eleven timed launches during the audit.
- Quiet, balanced window in both appearances. Nothing competes with the text.
- Georgia at 18 with 1.6 line height is easy to read, and stacked Vietnamese accents are clean.
- Changes made by another program appear in an open note by themselves. With unsaved words in it, nothing was overwritten and a recovery copy was kept.
- A deleted file gives a clear message and two clear choices.

![Vietnamese in the dark](images/audit/vietnamese-dark.png)

## Trust: phase 2

### 1. Recovered words can become invisible. High

**Fixed 2026-12-28.** Every copy is offered at launch.

- **Now (seen):** the open note's file was deleted, more was typed, and the app was quit. The words were in the recovery folder. The next launch said only "Pick a note, or start one." A copy is offered only when a note at the same path is opened, and that note no longer exists.
- **Why it matters:** the words are safe and the writer believes they are lost. For them that is the same thing.
- **Do:** look through the recovery folder at launch and offer every copy, whatever became of its file.
- **Check:** repeat these steps. The words are offered, and can be saved as a note. Add a test. Try a renamed folder too.

### 2. A failed save isn't retried when it says it will be. High

**Fixed 2026-12-28.** Retried after 2 seconds, then less often, at most 30 seconds apart.

- **Now (read):** the message says saving will be tried again. It is tried on the next edit, on leaving the window, or on "Try now". Someone who stops typing and waits is not saved.
- **Why it matters:** a message about safety has to be exactly true.
- **Do:** retry on a timer that slows down, and when the folder changes. Say what is happening.
- **Check:** make the folder read-only, type, stop, make it writable. It saves with no action. Test with a fake clock.

### 3. "Not saved" can appear when nothing is unsaved. Medium

**Fixed 2026-12-28.** A file that can't be read has its own message, which goes when it is over.

- **Now:** making an open, unedited note's file unreadable raises the save-failure strip ("Try now" was seen in the window's accessibility tree). By the code, it also stays after the file is readable again, until something else clears it (read).
- **Why it matters:** false alarms teach people to ignore real ones.
- **Do:** separate "can't read the file" from "couldn't save", and clear either when it is over.
- **Check:** remove and restore read permission on a clean note and on an edited one.

### 4. Some file work holds up the window. Medium

**Fixed 2026-12-28.** With every file operation made to take a second, the longest hold was 9.4 ms ([PERFORMANCE](PERFORMANCE.md#a-slow-disk)). On such a disk, words typed before the next note appears go into the note still on screen.

- **Now (read):** opening a note, saving when leaving one, renaming, making a note and settling a conflict run on the main thread. On this disk that is short: loading 1 MB takes 0.6 ms, and a safe save about 10 ms, 23 at worst (measured, [PERFORMANCE](PERFORMANCE.md#files)).
- **Why it matters:** on a network folder, a sleeping disk or a file still in the cloud, the window could freeze for seconds (guess).
- **Do:** measure on a slow folder first. Then move what is slow, keeping the order that prevents losing words.
- **Check:** a test with a deliberately slow file layer. No frame waits over 16 ms.

### 5. Every save makes the app read everything again. Low

**Fixed 2026-12-28.** Our own save lists and reads nothing.

- **Now (read):** our own save wakes the folder watcher, which rereads the open note and lists the whole folder. Listing 10,000 notes takes about 16 ms in the background (measured).
- **Why it matters:** small here, but it is waste on every pause, and more on slow disks and batteries.
- **Do:** recognise our own writes, and join up bursts.
- **Check:** count listings per save in a test. The goal is none.

### 6. A crash can take up to five seconds of typing. Medium

**Checked 2026-12-28.** 200 kills, no damaged file, at most 5.02 seconds lost.

**Accepted by the owner, 2026-12-28.** The kill test was done the same day, with 200 kills.

- **Now (read):** saving waits for a pause of one second, or five at most.
- **Why it matters:** five seconds is a sentence.
- **Do:** kill the app while typing and measure the real loss. Then decide whether a shorter limit is enough.
- **Check:** a script that types, kills and compares, many times over.

### 7. The keyboard can't reach the list or the strip. High

**Changed 2026-12-28.** ⌘1, Esc and ⌃Tab move between page, list and message, with a ring. Seen in the app for the list, and tested for the message.
- **Now (seen and read):** the notes, "New", and the buttons in a message aren't in any tab order. Only previous and next note have keys. Tab types a tab.
- **Why it matters:** a writer's hands are on the keys, and some people have only the keyboard. "Try now" and "Save it again" need a mouse just when it matters most.
- **Do:** let focus move between page, list and message, with a visible ring. GPUI has tab stops and a keyboard-only focus style.
- **Check:** complete every action with the mouse unplugged.

### 8. Screen reader support is partly built and never tried. High

**Partly changed 2026-12-28.** The list is a list, the caret can be moved, and macOS now knows what has the keyboard, which it never did. VoiceOver itself is still to be tried. See [EDITOR](EDITOR.md#screen-readers).
- **Now (seen in the accessibility tree):** the text area and buttons have names. The notes are plain groups, not a list with a selection. A screen reader can't move the text selection (known).
- **Do:** try VoiceOver first and write down what happens. Then give the list its roles.
- **Check:** open, write, rename and settle a conflict with VoiceOver and the screen curtain on.

## The page: phase 3

### 9. Lines are too long. High

**Fixed 2026-12-28.** Full rows hold about 66 characters in English and 63 in Vietnamese, counted in the app (Phase 3.1). A day of writing is still to come.

- **Now (seen):** 80 to 90 characters a line in a default window, though the setting says 68. It counts widths of "0", which is wide in Georgia.
- **Why it matters:** this affects every minute of reading. The eye loses its place on the way back.
- **Do:** count average characters, and aim for 66 ([DESIGN](DESIGN.md#type)).
- **Check:** count characters in ten full lines, in three fonts. Write in it for a day.

![A wide window](images/audit/wide-light.png)

### 10. You write along the bottom edge. High

**Fixed 2026-12-28.** Typing keeps out of the bottom quarter. Clicking and scrolling leave the view alone. By tests.

- **Now (seen):** at the end of a long note the caret stays on the window's last row.
- **Why it matters:** that is where nearly all writing happens. It strains the neck and hides what comes after.
- **Do:** keep the caret above the bottom quarter while typing. Leave the view alone when clicking or scrolling.
- **Check:** write past the end at three window heights. Nothing jumps.

### 11. Text runs under the window's buttons. Medium

**Fixed 2026-12-28.**

- **Now (seen):** with the list hidden in a narrow window, scrolled text overlaps the red, yellow and green buttons. At any size, text is cut at the top edge.
- **Do:** a strip in the paper colour that text passes behind.
- **Check:** scroll at 420 px wide, in both appearances.

![Text under the window buttons](images/audit/narrow-scrolled.jpg)

### 12. Headings don't stand apart. Medium

**Fixed 2026-12-28.** In Phase 3.1 a heading that wraps got the row spacing of text, where it had been loose. Typing speed is unchanged.

- **Now (seen):** every level is bold at the size of the text. Only the number of `#` marks tells them apart.
- **Do:** the small steps in [DESIGN](DESIGN.md#type).
- **Check:** find a section in a 3,000-word note by scrolling. Typing speed is unchanged.

### 13. Lists lose their shape when they wrap. Medium

**Fixed 2026-12-28.** Nested items are still set in only by their own spaces.

- **Now (seen):** the second row returns to the margin, and nested items are set in by only a few pixels.
- **Do:** line up wrapped rows under the item's first word.
- **Check:** nested, numbered and task lists at three widths. Caret and clicks still land correctly.

### 14. Code looks too big. Low

**Fixed 2026-12-28.** Code in a sentence is sized so that its x is as tall as the text's ([DESIGN](DESIGN.md#type)).

- **Now (seen):** Menlo at the size of Georgia looks larger, both in a line and in a block. Blocks have nothing else to mark them.
- **Do:** 0.88 of the text size and a quiet surface behind blocks.
- **Check:** look at both, in both appearances.

### 15. The smallest window is hard to use. Low

**Fixed 2026-12-28.**

- **Now (seen):** at 420 × 320 the list leaves 180 px for the page, and "afternoon" breaks inside the word.
- **Do:** hide the list by itself when the page would be too narrow.
- **Check:** resize slowly from wide to narrow and back.

![The smallest window](images/audit/smallest-dark.png)

### 16. The light paper is cool, and hints are faint. Low

**Changed 2026-12-28.** The page is now a soft ivory with warm-black ink by default, three other themes come with the app, and tests hold every text contrast above 4.5, selected text included ([DESIGN](DESIGN.md#colour)). The day with each is still to come.

- **Now:** near-pure white with a hint of blue (seen). Marks and hints have a contrast of 4.0, under the usual 4.5 (calculated).
- **Do:** try the proposed colours. That warmer paper is more comfortable over hours is a guess.
- **Check:** a day with each, in daylight and at night. The contrast test is raised to 4.5.

## The notebook: phases 4 and 5

### 17. A note doesn't open where you left it. High, phase 4

**Fixed 2026-12-28**, in Phase 4.

- **Now (seen):** the caret is at the start of the note after a relaunch.
- **Do:** remember the caret and scroll for recent notes, outside the note files.
- **Check:** quit in the middle of a long note, reopen and type.

### 18. There is no way to find anything. High, phase 4

**Fixed 2026-12-28**, in Phase 4.

- **Now (seen):** no search, in a note or across them.
- **Do:** find in the note first. Then measure a plain search of the files before building an index. A first probe read and searched 10,000 small notes in 151 ms on one thread, against a goal of 50.
- **Check:** the goal is met, and "dep" finds "đẹp".

### 19. The list moves while you write. Medium, phase 4

**Fixed 2026-12-28**, in Phase 4.

- **Now (seen):** an autosave sends the note from sixth place to first, a second after you begin.
- **Why it matters:** the place your hand remembers changes, and so does what "next note" means.
- **Do:** hold its place until you leave the note.
- **Check:** edit a note low in the list and use next and previous.

### 20. Notes can't be deleted. Medium, phase 4

**Fixed 2026-12-28**, in Phase 4.

- **Now (seen):** there is no command. **Do:** move to the system's trash. **Check:** delete, then put it back from the trash.

### 21. Return doesn't continue a list. Medium, phase 5. Fixed

- **Now (seen):** each marker is typed by hand. **Do:** continue it, and end the list on an empty item. One undo removes the marker. **Check:** bullets, numbers, tasks and quotes, with a Vietnamese input method running.

## The finish: phases 6 and 7

### 22. The first run is clear, and may be too brief. Low, phase 6

- **Now (seen):** "Your notes stay in a folder you choose." and "Open a folder". It is calm and true. Someone new may still wonder whether any folder will do (guess).
- **Since 3.3:** "Somewhere to write", then "Your notes are plain text files. They stay in a folder you choose, where other programs can read them too."
- **Do:** nothing until people have been watched. No tour.
- **Check:** watch three people who have never used it.

### 23. A note's name is hard to see with the list hidden. Low, phase 6

- **Now (seen):** nothing in the window names the note. The system knows it as the window's title.
- **Do:** try the name in the top strip, in faint ink. It may be better left out.
- **Check:** compare both over a day of writing.

### 24. ⌘W quits. Low, phase 7

- **Done 2026-12-29 on macOS:** ⌘W closes the window and the app waits in the menu bar ([Quick Note](QUICK-NOTE.md)).
- **Then (read):** closing the only window ends the program. Some Mac apps stay open. **Do:** decide on purpose, for each system. **Check:** against each system's guidelines.
