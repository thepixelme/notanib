# Links between notes

Asked for by the owner on 2026-12-30. How links look, are read, written and kept right.

## In the file

- **What notanib writes is Markdown's own link:** `[Website redesign](../Work/Website%20redesign.md)`. The address counts from the note it is in, so other programs can follow it. Letters of any language stay as they are, and only what would end an address or mean something in it is coded.
- **`[[Website redesign]]` is understood,** with a folder, a heading (`#`) or other words (`|`), as some programs write it. It is never turned into the other form. When its note gets another name, only the name inside the brackets changes.
- **Where an address goes:** first from the note it is in, then from the top of the folder, which is how some programs write it. The ending `.md` can be left out, and capitals don't count, unless two notes differ in nothing else. A name in brackets is looked for beside the note first, then in the same [folder of notes](FOLDERS.md), then in the others, and the one nearest the top wins.
- Links inside code are words. Links to the web are left out of all this. So are links written as HTML, and addresses with HTML's own codes in them (`&amp;`): they are read but never written.

**Known limit:** an accent can be stored in a name as one letter or as two. Both look the same, but a link only finds a note if it is written the way the name is. What notanib writes always is.

## When a note is renamed or moved

The links to it are written anew, and so are its own links and pictures if it goes to another folder. `relink` writes in files nobody has open, so:

- each file is read again first, and only the addresses that would be wrong change;
- a file that another program changes in the meantime is left alone, and reported;
- the text from before goes into the note's [versions](HISTORY.md);
- all of it can be taken back at once. A note that says something else by then keeps what it says.

A note that is open is changed through its editor, so it is one step for ⌘Z there and is saved as usual. The app says *Updated links in 3 notes.* with *Undo* beside it, and says so when a note couldn't be updated. A note moved by another program isn't followed.

## What it looks like

*Underline*, chosen by the owner on 2026-12-30.

- **A link to a note looks like any link.** Its line gets stronger under the pointer. If its note is gone, the words are soft and the line is dashed.
- **`[[` opens a list of notes** at the caret, below it, or above it where there is no room. Typing narrows it, ↑ and ↓ move, Return or Tab chooses, Esc leaves what is typed as it is. The last row makes a new note, beside this one, unless a note has exactly that name. Choosing writes the link and a space after it, as one step. The list doesn't come in code.
- **A press opens the note**, and with ⌘ it opens beside this one. A note that is already open there is only gone to. Where Markdown is on, a press puts the caret there, as text should, and ⌘ is needed.
- **A pointer that rests on a link** for 0.42 seconds shows a card: the note's name, how it begins, *Open* and *Open Beside*. It goes when the pointer leaves it, when the page scrolls or when anything is typed.
- **A link to nothing** shows a card at once when it is pressed. It can create the note, link another one, or remove the link and keep its words. If the note was just moved to the trash, it can be put back.
- **From the keyboard:** *Open Link*, *Open Link Beside* and *Go Back* are in the menus and the command palette. They come without keys, and can be given some. *Go Back* returns through the last 50 notes that a link was followed from.
- **What links here** is in the panel on the right, under the outline. [How it works](DESIGN.md#outline-and-backlinks).

**Known limit:** only the note that was moved to the trash last, since the app was opened, is known to be there. Of any other the card says that it no longer exists.
