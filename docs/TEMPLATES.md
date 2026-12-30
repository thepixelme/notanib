# Templates

A template is what a new note begins with. It is an ordinary Markdown file, so any program can read and change it.

## Starting a note

- **The plus** over the list opens a menu: *Blank Note*, *Choose a Template…*, up to eight templates by name, and *Manage Templates…*.
- **⇧⌘N** opens *Choose a Template*, where each is a small sheet that shows what is in it. The arrows go through them in every direction, typing finds one by name, Return starts the note, and Esc closes.
- **⌘N** starts a blank note at once. While it is empty, a quiet line under its first line offers the templates: *Start with* and their names, as many as fit, then *Templates…* for all of them. Choosing one fills that same note. ↓ goes to the line, ← and → along it, Return chooses, and ↑ or Esc goes back.

The new note is named after its template, and goes where a new note would. An empty note that is filled gets that name too, if it was still called *Untitled*. One with a name keeps it. ⌘Z empties it again.

The line is no part of the note. It goes as soon as something is written, and a note with anything in it is never filled. Focus doesn't show it. All templates are alike: none is chosen beforehand, and each starts a new note every time.

## Making and changing them

**Settings, Templates** has them all, with *Change*, *Duplicate* and *Delete* beside each, and *New template…* under them. Dragging a row by its dots or its name puts it elsewhere, and so do its arrows. From the keyboard, ⌥↑ and ⌥↓ move the row that has the focus. Esc puts a row that is being dragged back.

That order is the order everywhere: ⇧⌘N, the plus, the line on an empty note, and Quick Note. A new template goes last, a copy goes under its original, and another name changes nothing. The order is in `state.toml`, not in the files.

Above them is the template that each [Quick Note](QUICK-NOTE.md) starts with.

Any note can become one, too: **Save as Template**, in File and in the right-click menu.

A template is changed on the page, like a note. The strip over it has its name, *Insert date*, *Duplicate*, *Delete* and the way back to Settings, and so does Esc.

These become words when a note is started. In the formatted view they look like small labels:

| In the file | On the page | In the new note |
| --- | --- | --- |
| `{{date}}` | Today's date | The date, as Settings, General has it |
| `{{time}}` | Time | The time |
| `{{title}}` | Name of the note | The note's name |

Obsidian's own templates use the same three. Anything else in braces stays as it is. In an ordinary note, **Insert, Date** puts in the date itself.

## Where they are

Templates are the notes in the `Templates` folder. notanib brings three: Journal, Meeting and Project. They become files there when one is first changed, or beside the first one that is made. Until then nothing is put among the notes. Once the folder is there, what is in it is all there is.

They are under *Folders* like any note. They stay out of the Timeline, search, tags and ⌘P, where they would be in the way of what was written. A template with a bookmark is under *Bookmarks*.
