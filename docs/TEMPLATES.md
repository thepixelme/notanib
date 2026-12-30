# Templates

A template is what a new note begins with. It is an ordinary Markdown file, so any program can read and change it.

## Starting a note

- **The plus** over the list opens a menu: *Blank Note*, *Choose a Template…*, up to eight templates by name, and *Manage Templates…*.
- **⇧⌘N** opens *Choose a Template*, where each is a small sheet that shows what is in it. The arrows go through them in every direction, typing finds one by name, Return starts the note, and Esc closes.
- ⌘N still starts a blank note at once.

The new note is named after its template, and goes where a new note would.

## The daily note

One template is the daily one. The menu and the sheets say which. There is one such note for each day: choosing the template opens today's if it is there, and makes it if it isn't. Journal is the daily one until another is chosen, in **Settings, Templates**.

- It is `Journal/2026-12-29.md`: year, month, day, so files sort by date in every program. The date format in Settings doesn't change that, and neither does the template.
- In notanib it is called by its date, "Tuesday, December 29", in the order chosen in Settings, and with its year when that is another one. That is so in the list, the tabs, search, ⌘P, the window's title and messages. Only a real date, in the `Journal` folder at the top, is read as one.
- Typing `2026-12-29`, "December 29" or "Dec 29" finds it. Renaming shows the name of the file, since that is what changes.
- These names are in English, as the rest of the app is. The date a template writes into the note is in the writer's language.
- What is there is never written over. A note someone made in another program, or in a folder called `journal`, is that day's note.
- *Today's Note* in the menu bar opens the same one, and [Quick Capture](QUICK-CAPTURE.md) adds to it.
- If the daily template is deleted, the next one takes its place, and a message says so. Renamed, it stays the daily one. With no templates left, the day's note starts with its date, and the next template that is made becomes the daily one.

There used to be a separate command for it, on ⌘J. The owner had it made one of the templates on 2026-12-30.

## Making and changing them

**Settings, Templates** has them all, with *Change*, *Duplicate* and *Delete* beside each, and *New template…* under them. Any note can become one, too: **Save as Template**, in File and in the right-click menu.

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

Which one is the daily one is `daily-template` in `settings.toml`.
