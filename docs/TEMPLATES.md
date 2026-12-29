# Journal and templates

Both are ordinary notes in the notes folder. Any program can read and change them.

## Today's entry

⌘J opens today's entry, from anywhere in the notes. If there isn't one yet, it is made from the *Journal* template and the caret waits in the first empty place.

- It is `Journal/2026-12-29.md`: year, month, day, so files sort by date in every program. The date inside is written in the first language of the Mac, the way its region writes it.
- What is there is never written over. An entry someone made in another program, or in a folder called `journal`, is that day's entry.

## Templates

⇧⌘N starts a note from a template. notanib brings three: Journal, Meeting and Project. The new note is named after its template, and goes where a new note would. Choosing Journal opens today's entry.

To make your own, write a note and choose **File, Save as Template**. To change one, choose **File, Edit Template**. A template can have these in it:

| In the template | In the note |
| --- | --- |
| `{{date}}` | Today's date |
| `{{time}}` | The time |
| `{{title}}` | The note's name |

Obsidian's own templates use the same three. Anything else in braces stays as it is.

Templates are the notes in the `Templates` folder. notanib's three become files there when one is first edited, or beside the first one you save. Until then nothing is put among the notes. Delete all of them and notanib offers its own again.

They are under *Folders* like any note. They stay out of the Timeline, search, tags and ⌘P, where they would be in the way of what was written. A template with a bookmark is under *Bookmarks*.
