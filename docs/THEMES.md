# Themes

A theme sets notanib's colours. It is one small text file: you can read it, change it in any editor, and send it to someone. It works the same on every system, needs no account and no connection, and holds only colours, so there is nothing in it to run.

Five come with the app: **Bordeaux Heritage** (the default), **Florence Atelier**, **Kyoto Stationery**, **Zurich Studio** and **Oxford Original**. Each has a light and a dark side, and notanib follows the system between them.

![The five themes](images/color/themes.png)

The last four had other names until Phase 6: European Atelier, Japanese Stationery, Contemporary Minimalism and Original. Only the names changed. Whoever had chosen one still has it, and their files and the names in `state.toml` are the same.

## Use one

**Settings** shows every theme in its own colours, and a press on one uses it. The same names are under **View, Theme** on a Mac, with two more things:

| | |
| --- | --- |
| Pick a name | Changes the colours at once. notanib remembers it |
| Add a Theme… | Copies a theme file someone gave you into the themes folder, and uses it. Settings has this too |
| Show Added Themes | Opens the folder. Put files in, take them out, or copy one to share it |

Adding never replaces a file: a second theme with the same name gets a number. The folder is `themes`, beside [the settings file](ARCHITECTURE.md#where-things-are-kept).

The menu isn't drawn on Windows or Linux yet. There, put the file in the folder and name it in `state.toml` while notanib is closed: `theme = "pine.toml"`, or `theme = "original"` for one of ours.

## Make one

This part is for people who are at home in a text file. The app doesn't send anyone here.

Copy [one of ours](../crates/app/themes), or the example below, into the folder that **Show Added Themes** opens. Give it a name of its own, open it in a text editor and choose it in Settings. Change a colour, save, and come back to notanib to see it.

This is a whole theme:

```toml
notanib-theme = 1
name = "Pine"

[light]
paper = "#fbfcfa"
ink = "#1f2a24"
accent = "#1f5a3c"

[dark]
paper = "#18201c"
ink = "#dfe5dc"
accent = "#8fc4a4"
```

It is written in [TOML](https://toml.io): `name = value` on each line, words and colours in quotes, and anything after `#` outside quotes is a note to yourself.

### At the top

| | |
| --- | --- |
| `notanib-theme` | **Needed.** The version of this format, which is 1. It isn't your theme's version |
| `name` | **Needed.** What the menu shows |
| `version`, `author`, `description`, `license` | Optional, for people. notanib doesn't show them |

### In `[light]` and `[dark]`

A theme with only one of the two uses it for both. Colours are six digits, like `#1f2a24`.

| | |
| --- | --- |
| `paper` | **Needed.** The page |
| `ink` | **Needed.** What you write |
| `accent` | **Needed.** Links, buttons and the caret |
| `list` | The list of notes, and blocks of code |
| `row` | What is chosen in a panel, and the line beside quotes |
| `heading` | Headings |
| `soft` | Code, quotes, and the dates and icons beside the notes |
| `faint` | Markdown marks and hints |
| `selection` | Selected text |
| `ribbon` | The ribbon of a note in Bookmarks. Without it, the accent |
| `line` | Thin lines, drawn at a fifth of their strength. Without it, `soft` |

The colours of bold, italics, code and links in the Markdown view aren't in the file. notanib works them out from `ink` and `accent`.

Leave out any that isn't needed and notanib works it out from the three that are. That is a good way to start.

### What makes one good

- Text should have a contrast of at least 4.5 with everything behind it, and your ink at least 7 with the paper. Any WCAG contrast checker gives the number.
- Check `faint` and `accent` on `selection`. That is where themes fail first.
- Keep `list` and `row` close to the paper, so the page stays the brightest thing.
- One accent. A theme with three reads as an app, not a page.

## What a theme can't do

- **Hide words.** A colour too close to what is behind it is moved until it reaches 4.5. notanib says so, and names them in its log. The file isn't touched.
- **Stand in the way of more contrast.** When the system asks for increased contrast, notanib draws a clearer version of any theme. The file isn't touched.
- **Change a warning.** Words that aren't saved are announced in burnt orange or amber, whichever stands out more from the paper. Themes have no say in it.
- **Do anything.** There are no scripts, links, fonts, images or sizes. An unknown line is a mistake, not ignored.

## When a file is wrong

notanib says that the theme can't be used. Start it from a terminal to read what and where, such as *line 5: "fafaf1" isn't a colour. Write it like #2b2623.* If the theme was in use, its last good colours stay until the file is fixed. If it was wrong at launch, you get Bordeaux Heritage. The menu marks the file "(can't be used)", and Settings leaves it out.

A file has to be plain UTF-8 text, end in `.toml` and be no bigger than 64 KB. The first 100 in the folder are listed.

## The format's promise

A theme for format 1 keeps working. If a later notanib needs something this can't say, it will be format 2, and notanib will still read 1. An older notanib that meets a newer format says so and leaves it alone.
