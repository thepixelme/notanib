# Design

How notanib should look and behave. The reasons behind it are in [VISION.md](VISION.md), and what we found in today's app is in [EXPERIENCE-AUDIT.md](EXPERIENCE-AUDIT.md).

Values here have one of three standings:

- **Now**: in the code today.
- **Proposed**: reasoned but not built.
- **Checked**: measured or seen, with how.

**Phase 6 changed the window, the list, the type's size and the default colours**, on the same day, to the owner's own [Binding Ribbon design](images/binding-ribbon/README.md). Some of the pictures below show the app before it.

The type, page and colours below went into the app on 2026-12-28. The owner accepted them as a starting point, not as finished. The type and the page were settled in Phase 3.1, the colours in 3.2, and how Markdown, the list and the empty screens look in 3.3. All of it stays open to what a day of real writing shows.

## Principles

1. **The text is the interface.** It has the strongest contrast. Everything else is quieter.
2. **Space before lines, lines before boxes.** No shadows or borders where spacing does the job.
3. **One accent**, used for the caret, links and actions, with a tint of it behind selected text.
4. **Every state is designed**: empty, focused, hovered, selected, inactive, failed.
5. **Nothing moves by itself**, and nothing you are reading jumps.
6. **Native first.** The system's menus, keys, dialogs and appearance.
7. **No decoration.** Never gold, leather, paper texture or pens.

## Type

Settled in Phase 3.1, 2026-12-28, by looking at the real app. In Phase 6 the owner's design set the row, the line and the headings, and a size of 20. The owner made it 18 on 2026-12-30. The fonts are the owner's choice of 2026-12-29. All of it is **now**.

| | Now | Before |
| --- | --- | --- |
| Writing | Source Serif 4, 18 | Source Serif 4 and Georgia, 20 |
| Line height | 1.57: 28 px | 1.65: 30 px |
| Line length | Up to 93 average characters, 736 px at 18 | 68, 537 px at 18 |
| Headings | H1 1.7, H2 1.4, H3 1.15 times the text; H4 to H6 the size of text. Never bold: size and space tell them, and all but the title are italic. The letters of the first two stand a little closer. The space between rows is the same as in text. Space above, see [Markdown](#markdown-on-the-page) | 1.5, 1.25 and 1.1, all bold |
| Code in a sentence | Source Code Pro, sized so that its x is as tall as the text's. Worked out from the two fonts in use, between 0.75 and 1 | The size of the text |
| Code in a block | 0.88 of the text, letters and rows, on the list's colour with 4 px above and below | The same, with no space above and below |
| Controls | Inter 13 | System font 13 |

The writer's own font, size, line height and line length still win. There are no presets.

![Inline code, before and after](images/type/inline-code.png)

**Why Source Serif 4.** The owner wanted fonts that come with the app, and chose this one on 2026-12-29 from pictures of the app in it, Gelasio, Lora and Georgia. It was drawn for reading on screens, has every Vietnamese letter in every style, and a real italic and bold. Inter for the controls and Source Code Pro for code go with it. All three are built in, so notanib looks the same on every computer: where they are from is in [assets/fonts](../assets/fonts/README.md). A font named in the settings that isn't installed gives way to ours.

**Before it, Georgia**, looked at in the app beside Charter, Iowan Old Style, Palatino, Baskerville and the system's sans. Charter and Iowan lack the 24 letters with ơ and ư and borrow them from another font, and in those two and Palatino stacked accents run into the next letter ("buổi", "viết"). The sans is clean but has no warmth. Georgia is still in the settings.

**Why these measures.** The owner's design sets them. The pictures below are of Phase 3.1's choice, made by comparing. Three settings, with the same notes and window:

![Compact, balanced and spacious](images/type/configurations.png)

- *Compact*, 17 / 1.5 / 72: a page to read. Dense to write in, and Vietnamese accents come close to the row above.
- *Balanced*, 18 / 1.6 / 66: right in size, slightly short in the line, so more rows end early.
- *Spacious*, 19 / 1.7 / 64: rows start to come apart, and less of a thought is in view.

The choice is the balanced one with a little more air and a little more line. Common advice for long reading is 45 to 75 characters. The design's rows are longer than that, and `line-length` in the settings shortens them. Georgia's tallest Vietnamese capitals need 1.24 times the size (1.27 in bold), so nothing touches.

**Inline code.** Every letter stands on one baseline, so code never moves the words beside it or changes a row's height. Text that also runs right to left is still set in one size.

**International text.** Mixed scripts fall back to the system's fonts, checked for Chinese, Japanese, Korean, Cyrillic, Greek and emoji. Letters written with separate marks look and measure like the ready-made ones. Text direction is a known limit ([risks](PLAN.md#risks)).

## The writing surface

| | Now | Before |
| --- | --- | --- |
| Side margin | A twelfth of the page, between 48 and 72 at least | Between 24 and 48 |
| Top margin | 32 under the top row, 62 in Focus. A note at its top stays there while the window changes | A tenth of the window's height |
| While scrolling | A 38 px strip in the paper colour that text passes behind | The same |
| Writing at the end | Typing keeps the caret above the bottom quarter. If you click lower and type, it stays there and the text moves up | The same |
| Wrapped list items and quotes | Line up under the first word | The same |
| Smallest window | 420 × 320. The list hides when the text would have less than 320 px, and ⌘\ still shows it | The same |

The column is centred in the space it has. Blank lines in the file are the space between paragraphs: we show what is there and don't add space that isn't.

## Formatted text

Settled in Phase 5, 2026-12-28. All of it is **now**, and it is what a new user sees. ⌘/ shows the Markdown instead.

![Formatted](images/light.png)

- Same type and same column as the Markdown view. When you switch, the row with the caret stays where it is, or the top row if the caret is out of view.
- Marks are gone, not faint, and don't come back near the caret. Nothing on the page shifts while the caret passes.
- List items stand 1.35 times the text's size in, for each level: a dot, then a ring, then a dash. Numbers are right-aligned, so 9 and 10 line up.
- A task has a box to click. Done, it is filled with the accent and its words go soft.
- A quote has a line in the margin, one for each level.
- A block of code keeps its ground. The language is a small faint word at the top.
- `---` is a thin line across the column, dark enough to be seen as one. A new one draws itself from the left in 200 ms.
- A table has the thin lines of the list around its cells and the list's ground behind its first row, with no bold.
- A picture has corners of 4 points. The caret beside it is a line around it in the accent. One that can't be shown is a box with its name.
- A note box is a quote whose line is the accent, under its name. All five kinds look alike: colour is for what matters now, not for kinds of things.
- Footnotes have a small raised number in the accent. ⌘-click goes to the footnote and back.
- Highlighted words have the accent at 18% behind them.

### The formatting bar

Hidden until asked for, since Phase 6: *Aa* in the top row shows and hides it, and so does the View menu. One row of words under the page, in the control type, with no icons and no border. It says what the caret is in: the open row's tint marks the active ones. On the right, *Markdown* switches the view, and is lit while it is on. The name is settled (the owner, 2026-12-29). In a table, headings and lists give way to rows and columns.

Every tool can be reached at every width (the owner, 2026-12-29). What the bar has no room for goes into a menu at its end, *More*, the least used first, and comes back when there is room. *More* is lit when the words have something that is in it. The Format and Insert menus have everything whether it shows or not.

The address of a link is changed in a strip above the text, in the same place as finding.

## Markdown on the page

Settled 2026-12-29 by the owner: who chooses Markdown wants to write in Markdown, so it is plain text and is not mixed with formatted text. All of it is **now**. ⌘/ or *Markdown* shows it.

![Markdown](images/markdown.png)

- Every character of the file is on the page, in its order, in the writing font at one size, weight and slant. Every row is as tall as the next. `#` is a letter like any other, at the text's edge.
- Nothing is drawn: no lines, boxes, grounds, tables or pictures.
- Nothing is written that wasn't typed. Return is a new line and Tab is a tab. What the formatting bar, the menus and their shortcuts write is Markdown.
- Colour alone tells the parts apart, like ink from another bottle:

| Part | Colour |
| --- | --- |
| Marks, addresses, words struck through | `faint` |
| Headings, list markers, task boxes | `accent` |
| Bold | Ochre |
| Italics | Plum |
| Code | Moss |
| Words of a link | Blue |
| Quotes | `soft` |

The last four inks are in no theme file. Each is mixed with the theme's ink, moved round the wheel when it is too near the accent, and darkened or lightened until it has a contrast of 4.5 on the paper and on a selection. A program's words inside a block of code all have one colour.

## Colour

Settled in Phase 3.2, 2026-12-28, by looking at the real app. All of it is **now**.

There are five themes, and people can make and share their own: [THEMES.md](THEMES.md). Bordeaux Heritage came with the owner's design in Phase 6 and is the default. The other four are from Phase 3.2, under new names. The brief for that phase asked for one direction out of three. The owner chose all of them, and asked for themes that anyone can read, edit, share and install.

![The five themes, with selected text](images/color/themes.png)

- **Bordeaux Heritage**, the default. Warm cream, brown ink, a Bordeaux ribbon and accent.
- **Florence Atelier**, once European Atelier. Soft ivory, warm-black ink, a wine accent.
- **Kyoto Stationery**, once Japanese Stationery. Paper white, blue-black ink, a teal accent.
- **Zurich Studio**, once Contemporary Minimalism. Neutral white and grey, an indigo accent. The least character, on purpose.
- **Oxford Original**, once Original. The colours of the first version, with selected text and marks made easier to read.

![Before and after](images/color/before-after.png)

### Roles

The code names what a colour is for, never what it is. A theme file sets the first eleven; the app works out the rest.

| Role | For | Bordeaux light | Bordeaux dark |
| --- | --- | --- | --- |
| `paper` | The page | `#fcf8ef` | `#24201e` |
| `list` | The list, blocks of code | `#f7f1e6` | `#1e1a19` |
| `row` | What is chosen in a panel | `#ebe1d2` | `#352d29` |
| `ink` | Writing | `#38261f` | `#efe2cd` |
| `heading` | Headings | `#38261f` | `#efe2cd` |
| `soft` | Code, quotes, dates, icons | `#795f4e` | `#c8ae92` |
| `faint` | Marks, hints | `#7a604f` | `#bfa68c` |
| `accent` | Links, buttons, the caret | `#912737` | `#ee8d87` |
| `selection` | Selected text | `#f2e2dc` | `#4c3331` |
| `ribbon` | The ribbon | `#8b1b30` | `#bd515b` |
| `line` | Thin lines, at a fifth of this | `#937659` | `#d3b696` |
| Idle selection | The same, window not in front | `#efe9df` | `#39322d` |
| Hover | Under the pointer | `#f1e9dc` | `#2a2421` |
| Notice | A quiet message | `#f0ebe3` | `#302c29` |
| Alarm | Words that aren't in their file | `#a63c06`, white text | `#f2a65a`, `#1c1410` text |

The other themes' values are in [their files](../crates/app/themes). Every colour but the thin lines is solid, so the numbers below are what is on screen.

### Contrast

Calculated with the WCAG 2 formula, from the theme files. "Lowest" is the worst pairing of any text colour with anything it can sit on, which is always marks or links on selected text.

| | Ink | Ink, selected | Heading | Soft | Faint | Accent | Lowest | Alarm text | Alarm on paper |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Bordeaux, light | 13.5 | 11.4 | 13.5 | 5.6 | 5.5 | 7.8 | 4.5 | 6.4 | 6.1 |
| Bordeaux, dark | 12.6 | 9.0 | 12.6 | 7.6 | 7.0 | 6.8 | 4.8 | 9.0 | 8.0 |
| Florence, light | 14.1 | 11.7 | 16.7 | 7.2 | 5.8 | 8.8 | 4.8 | 6.4 | 6.0 |
| Florence, dark | 12.4 | 8.4 | 14.1 | 8.0 | 6.8 | 8.0 | 4.6 | 9.0 | 8.1 |
| Kyoto, light | 13.7 | 11.4 | 15.5 | 6.6 | 5.4 | 7.0 | 4.5 | 6.4 | 6.1 |
| Kyoto, dark | 12.5 | 8.0 | 14.3 | 8.3 | 7.4 | 8.3 | 4.8 | 9.0 | 8.2 |
| Zurich, light | 14.4 | 11.7 | 18.0 | 7.1 | 5.6 | 8.5 | 4.6 | 6.4 | 6.3 |
| Zurich, dark | 13.2 | 8.7 | 15.7 | 8.4 | 7.5 | 8.8 | 4.9 | 9.0 | 8.7 |
| Oxford, light | 15.2 | 12.0 | 15.2 | 7.2 | 5.9 | 9.0 | 4.6 | 6.4 | 6.2 |
| Oxford, dark | 12.5 | 8.3 | 12.5 | 8.3 | 6.8 | 8.5 | 4.5 | 9.0 | 8.8 |

The ribbon is at least 3:1 with the paper: 8.6 in the light and 3.5 in the dark.

**Below 3:1, on purpose.** Selected text beside the paper (1.2 to 1.6), what is chosen in a panel (1.1 to 1.3) and the thin lines are quiet. Nothing is told by a thin line alone, and screen readers are told what is chosen. Someone who can't see a faint tint may still find a selection hard to spot. The system's increased contrast setting answers that.

### Increased contrast

When the system asks for more contrast, every theme gets a clearer version, worked out by the app. It is looked up at launch and each time the window comes to the front. macOS only.

- All text reaches 7:1 on every surface it appears on, or as near as black or white on that surface can get.
- Tints keep their colour and gain an edge of at least 3:1: under selected text, around blocks of code, and beside quotes.
- The theme's file isn't touched, and no message appears.

![As usual, and with increased contrast](images/markdown/contrast.png)

### Rules

- Ink at least 7:1 in our own themes. All other text at least 4.5:1, on every surface it appears on. Tests check both.
- A theme file can't break the second rule. Colours that fall short are moved until they don't, and the app says so.
- **No theme can touch a warning.** Alarm is burnt orange or amber, whichever stands out more from the paper, and it fills the strip. Nothing else in the app is a filled band of strong colour, so it can't be taken for the wine accent.
- Colour is never the only sign of anything.
- Light and dark follow the system. A theme always has both.
- Themes hold colours and nothing else. Type has its own settings.

![Warnings, and themes that try to hide them](images/color/warnings.png)

## Layout

Chosen by the owner and built in Phase 6, 2026-12-28. The [Binding Ribbon gallery](images/binding-ribbon/README.md) shows it, and it replaces every earlier layout. All of it is **now**.

The window has three parts: a row at the top, the list and the page. Thin lines part them, nothing is boxed, and nothing sits over the text.

| | |
| --- | --- |
| Top row | 50 high, and empty in the middle: nothing there takes attention, and the window is moved by it. Left arranges the window: the button for the list, the open book for a second page, and the gear for Settings, only while the list is hidden. Right is about the note: outline and backlinks, *Aa* and Focus |
| List | 324 wide until its edge is dragged, under a head of 108 with search, a new note and the three views as index tabs. With side tabs they are a strip of 36 at its left |
| Page | The text starts 72 from the list in a window of 1200, and nearer in a narrow one |
| Ribbon | Hangs from the top row, 24 wide and 72 long, 23 from the list |
| A narrow window | A list wider than 324 gets smaller first. Then it lies over the page, when the text would have less than 320 |

**Every command, by name** (2026-12-29). ⇧⌘P opens a panel near the top and in the middle, with commands and their shortcuts. Before a word is typed it shows those the owner listed, in that order. Only what can be done now is there. *Switch Theme* opens it with the themes, and the window wears the one that is chosen until Return keeps it or Esc doesn't. Shortcuts stand beside commands in menus and under signs, always the ones in use.

**The keyboard comes back** to where it was when a panel, a menu or Settings closes. Esc goes one step back at a time. The edge of the list can be moved with the arrow keys, and ⌃↩ opens the menu at the caret. In Settings, Tab scrolls to what it reaches.

The menu bar holds every general command. A pointer that rests on a sign is told what it is, and its shortcut.

### The right-click menu

Asked for and approved by the owner on 2026-12-29. It holds what is used most, and must stay short.

- **On words:** Cut, Copy, Paste, the other way to paste; Format, Paragraph, Link; Change Case, Find Selected Words. A right-click on a word that isn't selected selects it.
- **On an empty place:** Paste, the other way to paste, Select All, Insert.
- **Where the Markdown shows** there is one Paste. In a table there is no Paragraph. The small fields have Cut, Copy, Paste and Select All.
- Format, Paragraph, Change Case and Insert open a second menu beside their row, on the side with room. A tick says what the words already have.
- The arrows, Return, Esc and first letters work in it. A press beside it only closes it.
- What is typed is never sent out, so there is no *Search with Google*.

- **On a note of the list:** open it here, beside or in a tab; Bookmark, Rename, Version History, Save as Template, Export as PDF, Move to Trash.

Order of attention: the text, the caret, the note's place in the list, then everything else.

### Focus

⇧⌘E, or its sign at the right. The list, the ribbon and the formatting bar go, and the column stands in the middle. The way out is a sign, two arrows that meet, and says *Exit Focus* and its key to a pointer that rests on it. Esc puts back what was there. If finding in the note is open, Esc closes that first.

When words are selected the formatting bar fades in under the page, whether it is shown otherwise or not, and fades out when nothing is selected any more (the owner, 2026-12-29). Its row at the foot of the window is kept free in Focus, so it moves nothing and never lies over a word.

### Two notes side by side

Asked for and chosen by the owner from mock-ups on 2026-12-29: named pages, with tabs on top.

- **One note open:** nothing is different. There is no tab, only an open book in the top row that asks which note to put beside this one.
- **Two pages at most,** each with its own tabs. Both are on the same paper, just as easy to read. The page that is written on has its tab at full strength, and the other page's is fainter. The formatting bar, Focus, the writing statistics and the ribbon at full strength follow the one that is written on.
- **A note opens beside** from the open book, the small book beside its name in the list, a right-click, ⌘↩ in the list, or by dragging it from the list onto a side. A mark shows where it will land.
- **One note can be on both pages** (the owner, 2026-12-30), for example as Markdown on one and formatted on the other. It is still one note with one file: what is written on one page is on the other at once, and undo takes back what was written on either. Each page keeps its own caret and place. All the ways to open a note beside do this for the open one too.
- **A page has a note once.** Asking plainly for a note that is open goes to it.
- **Each tab has its own Markdown, on or off** (the owner, 2026-12-30). *Markdown* and ⌘/ are about the tab that is written in, and only its page fades over. A new tab starts as the last choice was.
- **Tabs** are as long as their names. When there are many the long ones are cut, but never under 136, and then the row scrolls. They are dragged to another place or to the other page: a tab moves, while a note from the list opens there as well. ⌘T, or ⌘ and a press in the list, opens a new one. A page whose last tab closes gives its room to the other.
- **The line between** is dragged, moved by the arrow keys, or pressed twice to make both the same. No page gets under 360.
- **A narrow window** folds the other page into a strip of 44 with its name, read from below. A press on it changes places.
- **What is wrong with a note**, such as a change made elsewhere, is said over its own page.
- What is open, which tabs show Markdown, the place in each, and how the room is shared, is in `state.toml` and is there again the next time.

### The width of the list

Its edge can be dragged, from 240 to 520, and stays under the pointer: that isn't animated. It can't be dragged so far that the page has no room. Two presses on the edge, or *Reset Sidebar Width* in the View menu, bring back 324, and that glides. The width is in `state.toml`. A small window makes the list smaller without forgetting the width that was chosen. The owner asked for all of this on 2026-12-29.

### The ribbon

A press, or ⌘D, puts the open note in Bookmarks or takes it out. The choice is in `state.toml` and never in the file. It follows a note that is renamed or moved in notanib, and one renamed elsewhere loses it.

Without a bookmark the ribbon is tucked away: its tail, 16 long and at half strength, stays under the top row, so there is always something to press and nothing to discover. It is at full strength under the pointer. A press lets the ribbon down out of the binding. It goes a twenty-fifth past its length, about 3 points, and settles. Another press draws it back, without a bounce. The owner chose this on 2026-12-29, from mock-ups of an outline, a button in the top row and a ribbon hidden until the pointer comes near.

It hangs 23 from the line beside the list, the same as the dates on the other side of that line, at every width of the window and in both views (the owner, 2026-12-29). Measured in the drawn window: 23.5 and 23.5. When the list is hidden it is as close to the window's edge. 12 was too close and 30 too far. It used to hang at 16 beside the Markdown, and closer in a narrow window. Now in a narrow margin the ribbon gets smaller and stays 8 from the words.

## The list

One list with three views. Their names are always in sight, and one press changes them. Changing the view leaves the note and the caret alone. The owner chose this on 2026-12-29 from mock-ups, in place of one name with a menu, and then chose tabs for the names, in two styles:

- **Index tabs**, the default. Three tabs across the head, like the ones in a card index. The head is a shade deeper than the list, and the chosen tab has the list's own ground and runs into it.
- **Side tabs.** The same three down the left edge, read from below, as on the side of a notebook. The names of notes start 36 further in.
- **Every word has the same space on both sides,** so a longer word has a longer tab (the owner, 2026-12-30: *Bookmarks* was close to its edges when all three were alike). It is 8 on each side at the usual width and 5 in the narrowest list. Down the side it is 20.
- In a narrow list the words get smaller, so that all three fit. A long folder or tag name is cut short.
- **Their order is the writer's.** A tab is dragged past its neighbours, which slide aside, and settles where it is let go. A press that moves less than a few points is still a press. Without a mouse: ⌥ and an arrow, on the tab that has the keyboard. Both styles share one order, kept in `state.toml`.

- **The line under the tabs** (the owner, 2026-12-30) is 46 high with a hairline under it, and stays while the list scrolls. It has one word and a menu: *Manage* for the folders, *Sort* for the other two. A search closes it up.
- **Timeline.** Every note, with its day. Newest change first, but the note being written holds its place until it is left. *Sort* has Newest first, Oldest first and Name, A to Z, and whether the day is when a note was last edited or created. One folder or tag can be shown on its own, and its name then stands in the place of *Timeline*. A press on it brings back every note.
- **Folders.** [Your folders](FOLDERS.md) in the order they were added, and what is in them as it is on disk, opened and closed by a press or by ← and →. Inside one, the folder with the newest change is first, and the notes go by name.
- **Bookmarks.** The notes with a ribbon, in *My order* unless *Sort* says otherwise. There a bookmark is dragged up and down, or moved with ⌥↑ and ⌥↓, and a new one comes first. Dragged over the page it opens there, as any note does, and keeps its place.

Search is a line to write on, always there above the views. While it has the keyboard an accent line lies under it, and a cross empties it once something is typed. Its results take the place of the notes, from every view, and choosing a view ends it. ↓ and ↑ go through them, Return opens one, Esc brings back the view there was. Started from Focus, it goes back to Focus.

The open note has a stroke of the accent beside it, not a band. ⌘1 goes to the list, ↑ and ↓ open the note beside, Return or Esc goes back to the page. Home, End, Page Up and Page Down work too.

A new note goes into the highlighted folder, or the open note's, when Folders is shown. Otherwise it goes into the folder being shown on its own, or [the one for new notes](FOLDERS.md#where-new-notes-go).

### Settings

Added 2026-12-28, after the owner tried Phase 6. *Settings*, with a gear, is a row of 50 under the notes, whatever the list shows (the owner, 2026-12-30: too many buttons at the top right). While the list is hidden the gear is in the top row, after the open book. It, ⌘, and the menu open one screen in place of the list and the page. Done or Esc goes back. *Notes* leads back from the same spot (the owner, 2026-12-30), and *Done* at the top right and Esc do too.

It is laid out like a page of contents, as the notes are (the owner, 2026-12-29, from mock-ups). What there are settings for is on the left, on the list's ground, with a stroke of the accent beside the chosen one. The settings are on a page beside it, each a row with its name on the left and what it is set with on the right. There are seven parts, in the owner's order (2026-12-30), with the newest before the last: **General**, **Folders**, **Appearance**, **Editing**, **Templates**, **Version History** and **Shortcuts**. It opens on the first.

- **Folders** has the folder for new notes and all the others, with *Add Folder…* always in sight at the top right. [How it works](FOLDERS.md).
- **Theme.** Each is a small window in its own colours over its name, light or dark as the window is.
- **Light and dark.** Light, System or Dark. System is in the middle, as it can be either (the owner, 2026-12-30). It is the default and follows the computer. The other two hold for notanib alone. The choice is in `state.toml`.
- **Sidebar tabs.** Index tabs or Side tabs, in `state.toml` too.
- **Font.** Eight first, drawn in themselves: Source Serif 4, and seven that come with a Mac, read well at length and have every Vietnamese letter. Everything else installed comes after them.
- **Text size, space between lines** (Close 1.4, Normal 1.57, Open 1.8) **and line length** (Short 60, Medium 75, Long 93). Words, not numbers, except the size. A value set by hand that is none of these leaves all three unmarked.
- **A few lines below, set as a note is**, so a change is seen where it is made. The screen's own words stay in Source Serif 4, so no font can hide the way back.
- **Shortcuts** is the list of all shortcuts and the place to change them, in one. The search has the keyboard, and ↑ and ↓ go through the commands, so it works like the panel of commands. Two columns where there is room. A changed one is in the accent. Under a command that waits for keys is what can be done, each with its own key. Whoever changes a shortcut never needs the file.
- **Save Quick Note with**, in Editing: *⌘Return*, the default, or *Return*. Under it is what the other one does then. The Save button on the card shows the chosen key.
- **Default Pasting**, in Editing. *Paste as Plain Text* is the default: only the words. *Paste and Match Style* keeps headings, bold, lists and links, in the note's own fonts and colours. One line under it shows what was copied and what comes into the note. It is kept low, because more settings will stand under it. It is what ⌘V, Edit and the right-click menu do, and both menus offer the other one.
- **Writing Statistics**, in Editing: Words and Characters, each with a switch of its own. Both can be chosen (the owner, 2026-12-30). None is the default.
- **Open when your Mac starts**, the first thing in General, which is for the app and not for notes (the owner, 2026-12-29). Off is the default. The Mac itself keeps this and lists it under Login Items, so notanib asks it each time. If it was switched off there, the row says so and opens that page.
- **Use the original settings** appears at the foot of the left side once something differs. It then offers Undo. The order of the tabs isn't touched by it.
- **Date format and number format**, in General (the owner, 2026-12-30). Month, day or year first, and 1,234.5 or 1.234,5. The American way is the default. An example is under each. They hold wherever the app writes a date or a number itself, and never change what is already in a note.
- **Templates** has the default template for Quick Note, and a list of all of them to put in order, change, duplicate or delete. Six dots at the left of a row say that it can be dragged, and a small arrow over and under them moves it by one. They are always there and read as one quiet sign (the owner, 2026-12-30, who found large arrows beside the buttons intrusive). The arrow that leads nowhere is dimmed. In a narrow window the words for the rest go under the name. [How they work](TEMPLATES.md).
- **Version History** has whether versions are kept, for how long, how many there are, and deleting them. [How it works](HISTORY.md#how-long).
- **Quiet cards** (the owner, 2026-12-30, from mock-ups after Linear's settings). Rows lie on a card a little lighter than the page, with a hairline round it and between them. What is yes or no is a switch with the word *On* or *Off* beside it, so it never has to be guessed from the colour. A choice between a few things is a small button that says what is chosen and opens a menu, with a tick at the chosen one. It opens upwards where there is no room below. The filled slips and boxes from before are gone.
- **From the keyboard:** Tab goes from one to the next, Space or Return turns a switch or opens a menu, ↑ and ↓ go through it, and Esc shuts only the menu.
- In a window under 900 the left side is 200 wide, not 270. Under 640 it becomes a line above the page, without its signs, and in two rows when they don't fit in one, and controls without room go under their names.
- The font for code isn't here. It means nothing to most people, and it is still in the file.

### Where the app differs from the pictures

- There is a row for Settings under the notes. The pictures had Settings in the menu only.
- The ribbon is 24 wide, not 16, and hangs 23 from the list, not 24 (the owner, 2026-12-29).
- There is no wordmark in the top row (the owner, 2026-12-29). It did nothing there but take up space and attention.
- Focus has a sign in place of the words *Exit Focus* (the owner, 2026-12-29).

Measured on both appearances at 2x, 2026-12-28. Nearly everything is within a point, and the colours are the same.

- Long rows of text end about 3 points further right over 727, which is 0.4%. The system sets the letters, and it spaces them a hair wider than the program that made the pictures.
- Rows are 31 points apart, not 31.33. We keep them on whole points, so that nothing shakes while scrolling.
- A title is about a point wider.

## Finding

Settled in Phase 4. All of it is **now**.

- **One search** (the owner, 2026-12-30), in the field above the list. ⌘P and ⇧⌘F go to it, and bring the list if it was away. Current notes come first, by name or by words, and previous versions below them.
- ↑ and ↓ look at what was found, one after the other. Return goes to it, and Esc goes back to the note and the very place in it. A list that was away goes again.
- A panel near the top chooses a folder or tag to show, or a note for a new tab, the other page or a link. A click outside or Esc closes it and changes nothing. Before a word is typed it lists the notes used last.
- Each note found there shows its name, its folder, its age in plain words ("3 years ago") and the line it was found in, without its marks, with the words in bold.
- Old results stay until the new ones are there, so nothing flickers. Return pressed too early waits for them.
- Opening a note goes to the words and selects them.
- Find in a note is a strip above the text, in the same place as a notice.
- **Replacing** is a second row under it (the owner, 2026-12-30), opened by the word *Replace* or ⌥⌘F. If there is something to look for, the keyboard goes straight to it. There Return replaces one and ⌘Return all of them. After *Replace All* the count says how many, with *Undo* beside it, and ⌘Z in the bar takes back what was replaced from it, step by step. *Match case* and *whole words* are left out on purpose.


## Empty screens

Settled in Phase 3.3. All of it is **now**. With nothing open, the page says so where a note would start, in the same type and on the same edges: a heading, a sentence, one action and its shortcut. There are three: no folder yet, which asks [where the notes should live](FOLDERS.md#what-it-looks-like), a folder with no notes, and no note open.

![Empty screens](images/markdown/empty.png)

## Caret and selection

- The caret is 2 px wide, 1.13 times the size of the letters beside it, so it is taller in a heading, in the accent colour. It is lit at once by every key, blinks ten times and then rests. It doesn't blink in a window that isn't in front.
- It moves instantly. A gliding caret adds delay to the one thing that must have none.
- A Shift-click goes on by words or paragraphs if the click before it chose them. Clicking under the last line goes to the end.
- The selection is a quiet tint of the accent, and grey when the window is inactive. Ink on it stays above 7:1, and everything else above 4.5:1.

## Feedback and motion

- A press shows in the next frame. Hover only changes a background, softly.
- Saving is silent. Anything that puts words at risk is said once, in a strip filled with the alarm colour above the text, in plain words with the choices beside it. It stays until it is settled and goes away when it is. Smaller news, such as a mistake in the settings or a theme, is a quiet strip that can be dismissed. It never takes the place of the first kind.
- Keyboard focus is visible on every control: a 2 px accent ring.
- Scrolling is the trackpad's own movement, nothing added. Everything on the page moves by the same whole number of screen pixels, so nothing shakes. A key or a click stops the page from coasting.
- The page moves only when asked. Changing the window's width or the text size keeps the caret's row still, or the top row if the caret is out of view.
- The scroll bar keeps one size for a note and can be pulled.

### Writing statistics

Chosen by the owner from mock-ups on 2026-12-29. Off until someone asks for it in Settings.

- Small and slanted at the foot of the page on the right, as a page number is, in the soft colour: *65 words, 312 characters*, or any part of that, always in this order. In a narrow page the line gets a little smaller before anything is cut.
- With words selected it says *12 of 65 words*.
- It has a place of its own under the page, 40 high, and words going under it fade into the paper. It stays in Focus.
- It counts what a reader sees. Markdown's marks, bullets and pictures aren't counted. [The rules](EDITOR.md#counting-words).

### Quick Note

A card over whatever is on screen, 640 wide and 14% down (the owner, 2026-12-30, "Named card" from mock-ups after Linear's window for a new issue). It took the place of a slip of paper with a ribbon, which marked nothing there.

- **The top line** says *Quick Note* and the template it starts from, *Blank* at first. Pressing that name opens the menu of templates. At the right, one sign goes on with the note in notanib and one closes.
- **The words** are 18 on 28, as in a note unless the writer chose otherwise there, with *Start writing* before there are any. The card is as high as they are, from three lines to 394 points, and then they scroll.
- **Save** is filled with the ribbon's colour, darkened until white is clear on it, and faint until there is something to save. *Close* is a quiet word at the left.
- **In the menu bar**, the nib alone, with a slit wide enough to see at that size. In a ribbon it couldn't be made out (the owner, 2026-12-30). The system colours it.

### Outline and backlinks

*Right panel*, chosen by the owner on 2026-12-30. 290 wide, on the list's ground, with a line on its left.

- **The headings**, each under its own one step further in. The one being read has the stroke: the heading over the caret, or after scrolling away from it, the last one that came within 150 of the top. They are read again when nothing was typed for 0.18 seconds.
- **The backlinks**: the notes with a link here, one entry each, with the sentence around the first link in it and the link's words in ink.
- A press on a heading goes there, 40 from the top, with the caret at its end. A press on a backlink opens its note, and with ⌘ beside this one.
- **Room.** It stands beside the pages if each keeps 440. Otherwise it lies over them, with a shadow. With two notes open the list of notes makes room for it, and bringing the list back closes it. In a narrow window only one of the two is open, and choosing something closes it. It is remembered, but the app doesn't open with it over the page. Focus and Version History don't have it.
- **Keyboard.** *Outline and Backlinks* is in the View menu and the command palette, and comes without keys. It opens it with the keyboard on the current heading. ↑ and ↓ move, Return goes there, ⌘Return opens a backlink beside, Esc is back in the writing. The same command again closes it.

### What moves

Since 2026-12-29, from the owner's list. Times are until 1% of the way is left.

| | | |
| --- | --- | --- |
| The ribbon | Comes down, gives a little and settles. Goes back without a bounce | 220 ms to its lowest point, still after 400. Back in 220 |
| The list | Slides in and out from under the window's edge. The text glides to its new place, and its lines break once, at the start | 200 ms |
| Focus | The same, while the ribbon goes into the binding and the top row's signs give way to one | 250 ms |
| Another note | Comes up from a quarter of its strength, never from a blank page | 120 ms |
| Folders | Rows are uncovered as the ones below make room | 180 ms |
| A folder that was added, or was there already | It is lit in the accent, and the light fades | 1.8 s |
| Manage, Sort | The line closes up for a search and opens again after it. Its menu comes as the right-click menu does, and the word changes with the tab | 160 and 130 ms |
| A new order in Sort | The rows glide to their new places | 200 ms |
| A bookmark being dragged | It is lifted over the others, which slide aside, and settles into its place | 200 ms |
| A note that moved | The others part and close | 200 ms |
| A deleted note | Fades as the list closes over it | 180 ms |
| Search | The line under it is drawn from its sign to the end, and goes back. Its cross fades in with the first letter | 160 and 100 ms |
| The formatting bar | Rises and fades in. In Focus it only fades | 140 ms |
| Its tools, as the window gets narrower or wider | Close up and open out, and the others move over | 100 ms |
| The list, back to our width | Its edge glides, and the text with it | 200 ms |
| Hover | The background comes and goes | 100 ms |
| The stroke beside the open note | Glides to the next note, and stretches a little on the way | 200 ms |
| Timeline, Folders, Bookmarks | The tab's ground goes over to the chosen one. The old list fades with a short step aside, and the new one comes in | 260 ms |
| A tab being dragged | It goes with the pointer. The others slide aside, and it settles into its place | 200 ms |
| Index tabs, Side tabs | One kind closes up as the other opens, and the list moves over | 260 ms |
| Their words, chosen or under the pointer | The colour goes over to the ink | 200 ms |
| A template in Settings, dragged or sent up or down | It is lifted over the others, which slide aside, and it settles into its place. The lines between them go while it moves | 200 and 100 ms |
| A second page | Comes in from its side as the first makes room, and goes out the same way | 200 ms |
| The row of tabs | Comes down from the top row with the second tab or page, and goes back with it | 140 ms |
| A tab of a page | Opens from nothing to its width, and closes up. Dragged, the others slide aside | 200 ms |
| The page that is written on | Both tabs and both ribbons go over to their new strength | 200 ms |
| Where a dragged note will land | The mark comes and goes, and slides from place to place | 100 ms |
| The other page, folded or given room | Closes to its strip, or opens from it | 200 ms |
| Settings | The page gives way and the settings rise a little. The top row's signs change with it | 250 ms |
| General, Folders, Appearance, Editing, Templates, Version History, Shortcuts | The stroke slides to the word. The old settings fade with a short step, and the new ones come in | 200 and 120 ms |
| A switch | Its knob slides and the ground goes over to the accent, while *On* and *Off* fade into each other | 120 ms |
| A menu in Settings | Comes a few points out of its button. What the button says fades over to the new choice, and so does the example beside it | 130 and 160 ms |
| The list of notes after `[[`, and the card at a link | Come a few points out of where they belong. The list grows and closes up as it is narrowed | 130 ms |
| The line under a link | Gets stronger under the pointer | 100 ms |
| Choose a Template | Comes down like the panel ⇧⌘P opens. The ring goes to the next sheet | 140 and 120 ms |
| The menu under the plus | As the right-click menu. The plus stays lit while it is open | 130 ms |
| The strip over a template | Uncovered from the top row, and the page makes room | 180 ms |
| Theme, light and dark | Every colour in the window goes over to the new one, and the ring moves to its card | 240 ms |
| Text size, space between lines, line length | The text grows or closes up | 200 ms |
| Font | The old words fade and the new ones come | 120 ms |
| Previous versions that were found | Fade in and out below the notes, which make room for them | 160 ms |
| Version History | The versions come in from 14 points to the right as the notes go, and the page fades from the note to the version. The bar over it is uncovered from the top row | 260, 120 and 180 ms |
| Another version | The stroke glides to it, and the page fades over | 200 and 120 ms |
| A paragraph that came back, while comparing | Its tint fades | 1.8 s |
| A question before deleting | Rises a little, as what is behind it dims | 140 ms |
| Menus, and the panel ⇧⌘P opens | Come down a few points, or up from the formatting bar, and cover what is under them early | 130 and 140 ms |
| The right-click menu, and the menus beside it | Come a few points out of where they belong. One fades as the next comes | 130 ms |
| The outline and backlinks | Slide in from the right edge, and the page makes room. With two notes open the list goes as they come | 200 ms |
| A note's pages, on the way to a PDF | Come as the settings do. With another paper, or without numbers, they fade over | 250 and 120 ms |
| The gear in the top row | Comes up 5 points as the list goes, and leaves as it returns | 160 ms |
| *Notes*, the way out of the settings | Comes and goes with them, on the spot of the way in: under the list, or in the top row while the list is away | 250 ms |
| The heading being read | Its stroke grows out of its middle, and its words go over to the ink | 200 ms |
| Going to a heading | The page glides there, from no further than a page and a half away. The heading's tint fades | 260 ms and 1.8 s |
| The Find and link bars | Uncovered from the top row, and the page makes room. The row for replacing comes the same way, as the word *Replace* above it closes up | 180 ms |
| Messages, search results, an empty list or page | Fade, and what is below makes room | 180 ms |
| Writing statistics | They fade at the first key, and are back, counted again, once nothing was typed for 0.9 seconds. They ride on the formatting bar | 180 ms |
| Quick Note | Hangs down from above. Put away, it goes back a little. Saved, it goes up and out | 240 ms, 140 |
| Its template | The menu comes a few points out of the name, which fades over to the new one. The card grows or closes up to fit | 130, 160 and 200 ms |
| Why it couldn't be saved | Unfolds under the words, and closes up again | 180 ms |
| Its Save button | Comes to its full strength with the first word | 100 ms |
| What became of a Quick Note, near the menu bar | Fades in, and away after seven seconds | 180 ms |
| Checkboxes, the formatting bar's buttons, the scrollbar, tooltips, ⌘/ | Fade | 100 to 130 ms |

- **One kind of movement.** Each is a spring worked out from the clock (`motion.rs`), so it is the same at any number of frames a second. Only the ribbon goes past its mark.
- **It can be turned round at any moment**, and goes on from where it is and as fast as it was.
- **Nothing waits for it.** What was asked for has already happened, and the keyboard is already where it goes. A key makes a page that is fading in whole at once.
- **Never moved:** letters as they are typed, the caret, the selection, undo and redo, ordinary editing, and the marks on what Find found, which must keep up with typing. The ring that shows where the keyboard is also moves at once: someone going by keyboard has to know where they are straight away. So does everything that follows the window's edge, the list's, or the line between two pages, while it is dragged.
- **Two texts are never read through each other.** The first is nearly gone before the second comes.
- **At rest nothing is drawn**, and tests hold it to that. With *Reduce motion* on, everything takes its place at once.
- Going through notes quickly doesn't start the fade again for each. Dragging the window narrow moves the list at once.

## Icons

Since Phase 6, one set of thin outlines drawn for notanib (`icons.rs`), in the soft colour. Each button has a name for screen readers. The app's own icon is a nib cut out of the ribbon, chosen by the owner on 2026-12-28: [the files](../assets/icon/README.md).

## Accessibility

- Everything works from the keyboard, with visible focus.
- Every control has a name and a role. The list is a list, and says which note is selected.
- Text scales with ⌘+ and ⌘-. Layout holds at twice the default size.
- Meet the contrast rules above, and follow the system's increased contrast setting.

## Native habits

Each system's own shortcuts, menus, dialogs, window buttons, scroll feel, input methods and trash. When a system's habit and our preference differ, the system wins.

### On Windows

Chosen by the owner from mock-ups on 2026-12-30: *One button*, and *Yes, stay ready*. What isn't said here is as on a Mac. `cfg!(windows)` keeps it from the others.

- **One top row,** 48 high, with Windows' own places for minimize, maximize and close, each 46 wide. The rest of the row moves the window, and Windows does what it does with any: snapping, its menu, a double-click. While another window is in front the row is paler. In Focus only the way out and the three buttons are there.
- **Three lines at the left unfold into the menus,** in their place in the row: File, Edit, Format, Insert, View, Go, Help. Alt does the same, and underlines the letters. The arrows go through them, and a letter does what it is under. When nothing in them is chosen any more, the signs are back.
- **They fit the smallest window,** 420 wide, with narrower gaps and without the signs at the right. Below 470 the gear isn't in the row either: Settings is in File.
- **Windows' words:** *Open when Windows starts*, File Explorer, Recycle Bin, Exit, "this PC". Its own windows for folders and saving.
- **The writing fonts offered first** come with Windows and have every Vietnamese letter. Its Georgia lacks 93 of them, so it is only in the rest of the list.
- **[Waiting beside the clock](QUICK-NOTE.md#beside-the-clock-on-windows)** after the window is closed.

## What we looked at

On 2026-12-28, one Mobbin search of note and document editors, among them Craft, Notion, Evernote, Matter and Fabric. We took principles only. Those that read best give the page one narrow column, a clear step between heading and text, and a list quieter than the page. The common costs are floating toolbars, several sidebars and prompts inside the text. notanib has none of these and should keep it that way.

Zed, Bear, iA Writer, Typora and Obsidian are references for principle, named by the owner. They were not examined side by side for this page. Do that at the start of Phase 3, and copy nothing.
