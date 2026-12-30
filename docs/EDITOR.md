# Editor

The editor edits Markdown source. There is no second document model: what you see is a drawing of the file's text, with its marks or without them.

## Text

- A rope of UTF-8 (`crop`). Every position is a **byte offset** on a character boundary.
- Cheap to copy, so parsing and saving work on snapshots.
- The note's own line endings are kept, and pasted text is given the same ones.
- An edit replaces one range. It returns enough to move other positions along.
- Undo joins typing into steps, which end when the caret moves. An input method's composition is one step.

## Caret and selection

- A selection is an anchor and a head. The caret is a selection of nothing.
- Left, right and delete move by **grapheme**: `ế` or a family emoji is one step, however it is encoded. Backspace removes a whole one.
- Up and down follow the rows on screen and remember their column.
- On a Mac every key does what it does in Apple's text view. `scripts/appkit-keys.swift` presses keys in a real one and writes down where the selection goes, in `editor/appkit.txt`. A test presses the same keys here.
- At a wrap, one offset has two places: the end of one row and the start of the next. The view remembers which (`upstream`).

## Drawing

- Each line of the file is laid out by the system's own text engine, wrapped at a comfortable width.
- Only lines in view are laid out. The scroll position is a line and a distance into it, so a note's length doesn't matter, and an edit above the view doesn't move it.
- GPUI sets a line in one size. A line with code in it is shaped a piece at a time, joined, and wrapped by us, asking GPUI where each row may break (`editor/part.rs`). Every other line goes the ordinary way. A title's letters are then moved a little closer, since GPUI has no setting for it.
- What was shaped for the last frame is kept until the next (`Parts`), and used again when the text, its styles, sizes and width are the same. A key shapes the view twice, to place it and to draw it, and mostly one line has changed.
- Spaces at the end of a row hang past the edge, and the caret stops at it. GPUI moves a word down when only the space after it doesn't fit, so such a line is wrapped by us.
- The top of the view is on a whole screen pixel when drawn. GPUI rounds letters and rectangles one by one, and they would shake against each other otherwise. The scroll position itself keeps the fraction.
- When the width or type changes, the caret's row is put back where it was, or the top row if the caret is out of view.
- GPUI doesn't say whether a scroll event is a finger or the page coasting. Movement after the fingers lift is coasting, and a key or click ends it until the next touch or a pause of 100 ms.
- Every row stands on a baseline worked out from the writing font, so other fonts in it can't move the words.
- Caret places come from the glyphs. Within a ligature such as "fi" they are spaced evenly.
- The mouse is read against the last frame drawn. The text may have changed since, so those offsets are always snapped to it.
- A right-click selects the word under it, unless it is inside the selection, and asks the window for its menu. While that is open it has the keyboard, and the editor keeps its selection as it was.

## Finding

`editor/find.rs` marks every place the words are found and moves the marks along with edits. It looks in the background. Case, accents, line breaks and emphasis marks don't count, as in the search of all notes. The chosen place is an ordinary selection, underlined in the accent. Closing the bar leaves it selected.

## Replacing

- **What is replaced is just what was typed.** Finding is generous, and finds "đẹp" for "dep". Replacing isn't: accents, spaces and marks count. Only capitals and the shape of quotes don't.
- **Capitals follow the words.** If both were typed in small letters, "Colour" becomes "Color" and "COLOUR" becomes "COLOR". Otherwise the new words go in as they were typed.
- **One at a time:** the first press only goes to the next place, so nobody replaces what they haven't seen.
- **All at once** is one step to undo, and the page stays where it is.
- **In the formatted view** marks aren't words. They stay whole, as when someone types over the words, and what isn't on the page, such as a link's address, is left alone. In Markdown everything in the file counts.

## Input methods

`editor/input.rs` is the only place that speaks UTF-16. It handles both ways of typing Vietnamese:

- **Marked text:** the word is underlined while it is composed, then committed.
- **Replacement:** letters go straight in, and the keyboard replaces the last few to add an accent.

Tests simulate both. A real Vietnamese keyboard is still to be tried ([PLAN](PLAN.md)).

## Markdown

`pulldown-cmark` gives exact source ranges. Whatever is not text in its output is syntax, and is drawn quieter. Spans carry styles that combine, such as strong inside a link.

Three things differ from Markdown, because they would change the page around someone still typing: `#` alone is not a heading until a space follows, one or two `-` or `=` under a line don't make it a heading (three do), and a block of code nothing closes ends at the first blank line. Only the drawing is affected, never the file.

Notes up to 128 KB are reparsed on every edit. Larger ones are parsed in the background, and the old spans move with the text until the new ones arrive.

## One note on two pages

Two editors, one text. `Buffer::share` gives a second buffer with the same rope, which costs nothing to copy, and the same undo history. After each edit an editor calls `follow` on its twin, which takes the new text and moves its own caret, place and marked words along. The twin says nothing about it, so a change is heard of once and saved once: the workspace has one `OpenNote` with one version and one file, and a `Twin` for the other page's editor.

## An earlier version

`past.rs` makes an editor that only shows a text. `set_past` gives it the words to tint and what stands beside or under its paragraphs, and from then on `replace`, the one way every edit goes, does nothing. Moving, selecting, copying and finding work as ever.

`level` ties two of them together for comparing. Each is told which lines belong in one row, and leaves room so that both rows start at one height. Scrolling one scrolls the other.

The note itself is another editor all along. `put` writes a paragraph into it as one undo step, and `take_back` undoes that if nothing else was written since.

## Formatted and Markdown

One flag on the editor, `formatted`, so each tab has its own. The text, the selection, the undo steps and the file are the same in both views, so switching changes nothing but the drawing. The caret keeps its place, moving only off a mark that is no longer there to stand in.

- `core/formatted.rs` says, for a line, what isn't shown: the marks before its words and the marks among them. `Hidden` turns a place in the file into a place on the page and back.
- The caret steps over hidden marks. At the edge of bold words it has one place, not two, and typing there goes on in the style of the letter before it.
- Something can stand in place of what is hidden: the sign for `&copy;`, a number for `[^note]`. It is drawn, never written.
- The line under an underlined heading, and the one under the first row of a table, take no room. The caret goes over them.
- HTML is read for the few things Markdown has no marks for: underlined, highlighted, raised and lowered words, keys, and `<br>`. All other HTML, front matter, and marks that aren't finished are shown as written.
- Dots, boxes and lines are painted. They are not text, can't be selected, and a screen reader is told what they are.

With the Markdown showing, the keyboard edits nothing by itself: Return is a new line, Tab a tab, Backspace one letter. What follows is the formatted view's, and the menus' in both.

**Every automatic edit is one ordinary edit**, worked out in `core/format.rs` as a range and its new text. One undo takes it back.

- Return goes on with a list, a task or a quote. On an empty item it steps out. Tab and Shift-Tab move an item with everything in it.
- Backspace at the start of an item, a heading or a quote takes off what it is, and keeps the words.
- A style over part of a word, several lines or other styles gets marks that Markdown will read as meant. The lines are read into letters and written back. If that doesn't give the same bytes before anything is changed, the command does nothing.
- `---` typed under words puts an empty line between them first. Markdown would make the words a heading.
- In a table Tab goes to the next cell, and past the last one adds a row. Return goes down. A bar typed in a cell is written `\|`.
- With nothing selected, a style applies to the word around the caret, or to what is typed next.
- In the formatted view, a tab or a fourth space before words does nothing. Markdown would turn the words into code.

Copying in the formatted view gives other programs plain words, with list marks kept. The Markdown goes along for pasting in notanib.

There are two ways to paste, and `Pasting` in `config.rs` says which one ⌘V is:

- **Plain text**, the default, puts in the words as they are, also when they were copied here. Marks among them count as Markdown, as if typed.
- **Match style** puts in Markdown: what was copied here, or what other programs leave as HTML (`html.rs` in the core), or as RTF, which macOS turns into HTML first. Fonts, sizes and colours are dropped. It never goes to the network. Where nothing has a style, or it came from a code editor, the words go in plain.

Pictures come in both ways. A web address pasted over words makes them a link. Only `http`, `https` and `mailto` addresses are ever opened.

Finding looks through what is shown, line by line, in notes up to 512 KB. In larger ones it looks in the file and leaves out what is hidden, so a phrase that runs across a mark in the middle of a word is missed.

## Tables

`core/table.rs` finds the cells and works out every change to rows and columns. A row of a table is one line of the file, so it is one `Line` with the cells beside each other, each wrapped in its own column. Its rows are those of every cell in turn, and each knows its cell and its height in the line.

Columns are as wide as their words. When the page is too narrow, the widest give way first. The widths come from the first 60 rows and are kept until the text there changes. The bars in the file are never lined up again: that would rewrite rows nobody touched.

## Pictures

A picture on a line of its own is drawn, at its own size or as large as the page allows. `editor/picture.rs` reads the file once its line is on screen, and lets go of pictures some time after they leave it.

- It is looked for from the note's folder, then from the folders around it, so a note that was moved still finds its pictures.
- **Pictures on the web are not fetched.** notanib never uses the network, and a note from someone else could tell its sender that it was opened. Their name is shown, and ⌘-click opens them in the browser.
- One put in from the menu, pasted or dropped is copied to `Pictures` in the opened folder, never over another file. One that is already among the notes stays where it is.
- When a picture opens, the caret's row stays where it was.
- A picture inside a sentence is shown as its words.

## Screen readers

The note is a text area with its visible lines, caret and selection, and a screen reader can move both. The list is a list, with each note's name, folder, place and whether it is open.

Checked on 2026-12-28 by asking macOS what it tells a screen reader, in the running app. **VoiceOver itself has not been tried.** Two things GPUI 0.3 gets wrong, both worked around in `main.rs`:

- It never says what has the keyboard, only "the window". We add the missing answer with `accesskit_macos`. That, asking macOS for its contrast setting (`contrast.rs`) its clipboard for HTML and RTF (`clipboard.rs`), its trash (`trash.rs` in the core), the date in the writer's language (`dates.rs`) and words without spaces (`count.rs` in the core) are the only places we use unsafe code.
- A window focused as it opens is never reported as focused. We open it first and focus it after.

Every character also has its place on screen, in physical pixels, so a reader or a magnifier can point at it. Checked by clicking through accessibility in the running app: the caret landed on the letter.

What is left: only what is on screen can be read. A long note is read a screenful at a time, and rows of the list that are scrolled away don't exist for a screen reader.

## Not right yet

- Maths, diagrams, `==highlights==` and definition lists are not standard Markdown, and are shown as written.
- HEIC photos can't be shown. The app says so when one is put in.
- Right-to-left and mixed-direction text shows, but its caret and selection are in the wrong places. Code beside it is the size of the text.
- A single line of several megabytes is laid out whole, and will be slow.
- The scroll bar's place and size come from the length of the text, not its height.
- An opening fence typed above other blocks of code pairs with the next fence until it is closed, so the text between looks like code for that moment.
- macOS can ask for a caret that doesn't blink. The app doesn't follow it.

## Counting words

`count.rs` in the core counts what the formatted view shows, so the numbers are the same with Markdown on. Left out are marks, bullets and numbers of lists, lines across the page, addresses behind links, and pictures.

- **A word** is what has spaces around it, as in most writing programs. "don't" and "well-known" are one each. So is each syllable of Vietnamese. A long dash parts words.
- **Chinese and Japanese:** each character is one.
- **Thai, Lao, Khmer and Burmese:** the Mac's own dictionary finds the words. Other systems get a rougher number for now.
- **A character** is what looks like one, whatever it is made of. Spaces count, and line breaks don't.

### How hard it is to read

`reading.rs` in the core works out the Flesch-Kincaid school year from the length of sentences and words, and the page says it in words:

| School year | It says |
| --- | --- |
| Under 5.5 | Very easy to read |
| Under 7.5 | Easy to read |
| Under 9.5 | Easy for most adults |
| Under 12.5 | Fairly hard to read |
| Under 15.5 | Hard to read |
| More | Very hard to read |

- **English only.** The measure means nothing in other languages, so there it says nothing. A note is English if at least 22 in 100 of its words are among the commonest in English prose. A list of names or things in English can fall under that, and then it says nothing either.
- **Thirty words at least.** Fewer say too little.
- Only sentences are read: paragraphs, quotes and lists, and not headings, tables or code.
- Syllables are worked out from spelling, which is right for most words. The level is a guide, not a mark.

Both read the whole note on another thread, 0.9 seconds after the last key, and never while someone types.
