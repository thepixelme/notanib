# Links between notes

Asked for by the owner on 2026-12-30. What it looks like is chosen separately. This is how links are read, written and kept right.

## In the file

- **What notanib writes is Markdown's own link:** `[Website redesign](../Work/Website%20redesign.md)`. The address counts from the note it is in, so other programs can follow it. Letters of any language stay as they are, and only what would end an address or mean something in it is coded.
- **`[[Website redesign]]` is understood,** with a folder, a heading (`#`) or other words (`|`), as some programs write it. It is never turned into the other form. When its note gets another name, only the name inside the brackets changes.
- **Where an address goes:** first from the note it is in, then from the top of the folder, which is how some programs write it. The ending `.md` can be left out, and capitals don't count. A name in brackets is looked for beside the note first, then anywhere, and the one nearest the top wins.
- Links inside code are words. Links to the web are left out of all this. So are links written as HTML, and addresses with HTML's own codes in them (`&amp;`): they are read but never written.

**Known limit:** an accent can be stored in a name as one letter or as two. Both look the same, but a link only finds a note if it is written the way the name is. What notanib writes always is.

## When a note is renamed or moved

The links to it are written anew, and so are its own links and pictures if it goes to another folder. `relink` writes in files nobody has open, so:

- each file is read again first, and only the addresses that would be wrong change;
- a file that another program changes in the meantime is left alone, and reported;
- the text from before goes into the note's [versions](HISTORY.md);
- all of it can be taken back at once. A note that says something else by then keeps what it says.

**Not connected yet.** The app doesn't do any of this until how it says so is chosen. A note that is open has to be changed through its editor, not its file. A note moved by another program isn't followed.
