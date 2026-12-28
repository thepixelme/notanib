# Design

How notanib should look and behave. The reasons behind it are in [VISION.md](VISION.md), and what we found in today's app is in [EXPERIENCE-AUDIT.md](EXPERIENCE-AUDIT.md).

Values here have one of three standings:

- **Now**: in the code today.
- **Proposed**: reasoned but not built.
- **Checked**: measured or seen, with how.

The type, page and colours below went into the app on 2026-12-28. The owner accepted them as a starting point, not as finished. The type and the page were settled in Phase 3.1, the colours in 3.2, and how Markdown, the list and the empty screens look in 3.3. All of it stays open to what a day of real writing shows.

## Principles

1. **The text is the interface.** It has the strongest contrast. Everything else is quieter.
2. **Space before lines, lines before boxes.** No shadows or borders where spacing does the job.
3. **One accent**, used for the caret, links and actions, with a tint of it behind selected text.
4. **Every state is designed**: empty, focused, hovered, selected, inactive, failed.
5. **Nothing moves by itself**, and nothing you are reading jumps.
6. **Native first.** The system's fonts for controls, its menus, keys, dialogs and appearance.
7. **No decoration.** Never gold, leather, paper texture or pens.

## Type

Settled in Phase 3.1, 2026-12-28, by looking at the real app. All of it is **now**.

| | Now | Before |
| --- | --- | --- |
| Writing | Georgia 18 (Mac, Windows), DejaVu Serif (Linux) | The same |
| Line height | 1.65: 30 px | 1.6: 29 px |
| Line length | 68 average characters, 537 px at 18. Full rows hold about 66 in English and 63 in Vietnamese | 66, which held 63 and 62 |
| Headings | H1 1.5, H2 1.25, H3 1.1 times the text; H4 to H6 the size of text. All bold. The space between rows is the same 12 px as in text. Space above since 3.3, see [Markdown](#markdown-on-the-page) | The same sizes, with space that grew with the letters |
| Code in a sentence | Menlo, sized so that its x is as tall as Georgia's: 0.88, or 15.8 px beside 18. Worked out from the two fonts in use, between 0.75 and 1 | The size of the text |
| Code in a block | 0.88 of the text, letters and rows, on the list's colour with 4 px above and below | The same, with no space above and below |
| Controls | System font 13 | The same |

The writer's own font, size, line height and line length still win. There are no presets.

![Inline code, before and after](images/type/inline-code.png)

**Why Georgia.** Looked at in the app beside Charter, Iowan Old Style, Palatino, Baskerville and the system's sans, with the same notes. Georgia has every Vietnamese letter in every style. Charter and Iowan lack the 24 with ơ and ư and borrow them from another font, and in those two and Palatino stacked accents run into the next letter ("buổi", "viết"). The sans is clean but has no warmth. New York can't be asked for by name in GPUI 0.3. Georgia is also on every Mac and Windows machine, and was drawn for screens. Its numerals drop below the line, which suits prose and not tables. We bundle no fonts.

**Why these measures.** Three settings, with the same notes and window:

![Compact, balanced and spacious](images/type/configurations.png)

- *Compact*, 17 / 1.5 / 72: a page to read. Dense to write in, and Vietnamese accents come close to the row above.
- *Balanced*, 18 / 1.6 / 66: right in size, slightly short in the line, so more rows end early.
- *Spacious*, 19 / 1.7 / 64: rows start to come apart, and less of a thought is in view.

The choice is the balanced one with a little more air and a little more line. Common advice for long reading is 45 to 75 characters. Georgia's tallest Vietnamese capitals need 1.24 times the size (1.27 in bold), so nothing touches.

**Inline code.** Every letter stands on one baseline, so code never moves the words beside it or changes a row's height. Text that also runs right to left is still set in one size.

**International text.** Mixed scripts fall back to the system's fonts, checked for Chinese, Japanese, Korean, Cyrillic, Greek and emoji. Letters written with separate marks look and measure like the ready-made ones. Text direction is a known limit ([risks](PLAN.md#risks)).

## The writing surface

| | Now | Before |
| --- | --- | --- |
| Side margin | A twelfth of the page, between 24 and 48 at least | The same |
| Top margin | A tenth of the window's height, between 56 and 112. A note at its top stays there while the window changes | 72 |
| While scrolling | A 38 px strip in the paper colour that text passes behind | The same |
| Writing at the end | Typing keeps the caret above the bottom quarter. If you click lower and type, it stays there and the text moves up | The same |
| Wrapped list items and quotes | Line up under the first word | The same |
| Smallest window | 420 × 320. The list hides when the text would have less than 320 px, and ⌘\ still shows it | The same |

The column is centred in the space it has. Blank lines in the file are the space between paragraphs: we show what is there and don't add space that isn't.

## Formatted text

Settled in Phase 5, 2026-12-28. All of it is **now**, and it is what a new user sees. ⌘/ shows the Markdown instead.

![Formatted](images/light.png)

- Same type, same column and same row heights as the Markdown view, so the page barely moves when you switch.
- Marks are gone, not faint, and don't come back near the caret. Nothing on the page shifts while the caret passes.
- List items stand 1.75 times the text's size in, for each level: a dot, then a ring, then a dash. Numbers are right-aligned, so 9 and 10 line up.
- A task has a box to click. Done, it is filled with the accent and its words go soft.
- A quote has a line in the margin, one for each level.
- A block of code keeps its ground. The language is a small faint word at the top.
- `---` is a thin line across the column.
- What can't be drawn yet, such as a table or an image, is shown as written.

### The formatting bar

One row of words under the page, in the control type, with no icons and no border. It says what the caret is in: the open row's tint marks the active ones. On the right, *Markdown* switches the view. In a narrow window it keeps the few used most. View > Formatting Bar hides it for good, and the Format menu still has everything.

The address of a link is changed in a strip above the text, in the same place as finding.

## Markdown on the page

Settled in Phase 3.3, 2026-12-28, by looking at the real app. All of it is **now**, and since Phase 5 it is the view behind ⌘/. Every character of the file is on screen, in its order.

![Markdown](images/markdown.png)

![Before and after](images/markdown/before-after.png)

| | Now | Before |
| --- | --- | --- |
| Heading marks | Hang in the margin, so headings start where the text does. Where the margin is too narrow for `###`, they stay in the line | In the line, pushing the heading right |
| Space above a heading | H1 0.5, H2 0.4, the rest 0.2 of a row, besides the blank lines in the file. None at the top of a note | None |
| Marks | The faint colour, never bold and never struck through | Took on the style of the words |
| Links | The words are underlined in a lighter accent. The address is quiet | The accent alone |
| Nested items | Start to the right of the words of the item above | Started to the left of them, so depth was hard to see |
| Finished tasks | Soft ink | Like the rest |
| Quotes | Soft ink, with a 2 px line in the margin | Soft ink |
| Blocks of code | One rounded ground for the whole block, corner 6 | Square |

- The extra space above a heading belongs to it: a click there lands in the heading, and a selection covers it.
- A heading that wraps goes back to the text's edge.

## Colour

Settled in Phase 3.2, 2026-12-28, by looking at the real app. All of it is **now**.

There are four themes, and people can make and share their own: [THEMES.md](THEMES.md). The brief for this phase asked for one direction out of three. The owner chose all of them, with European Atelier as the default, and asked for themes that anyone can read, edit, share and install.

![The four themes, with selected text](images/color/themes.png)

- **European Atelier**, the default. Soft ivory, warm-black ink, a wine accent. The warmest of the four, and the furthest from a system app.
- **Japanese Stationery.** Paper white, blue-black ink, a teal accent.
- **Contemporary Minimalism.** Neutral white and grey, an indigo accent. The least character, on purpose.
- **Original.** The colours of the first version, with selected text and marks made easier to read.

![Before and after](images/color/before-after.png)

### Roles

The code names what a colour is for, never what it is. A theme file sets the first nine; the app works out the rest.

| Role | For | Atelier light | Atelier dark |
| --- | --- | --- | --- |
| `paper` | The page | `#faf8f1` | `#211f1d` |
| `list` | The list, blocks of code | `#f2efe6` | `#1b1918` |
| `row` | The open note | `#e4dfd3` | `#332f2c` |
| `ink` | Writing | `#2b2623` | `#e6dfd2` |
| `heading` | Headings | `#1c1715` | `#f3ede1` |
| `soft` | Code, quotes, other notes | `#5a524c` | `#bdb3a7` |
| `faint` | Marks, hints | `#6a6059` | `#b0a599` |
| `accent` | Links, buttons, the caret | `#74313f` | `#dda8a8` |
| `selection` | Selected text | `#eee1dc` | `#493734` |
| Idle selection | The same, window not in front | `#eae7e0` | `#35322f` |
| Hover | Under the pointer | `#ebe7dc` | `#272422` |
| Notice | A quiet message | `#eeebe5` | `#2d2b28` |
| Alarm | Words that aren't in their file | `#a63c06`, white text | `#f2a65a`, `#1c1410` text |

The other themes' values are in [their files](../crates/app/themes). Every colour is solid, so the numbers below are what is on screen.

### Contrast

Calculated with the WCAG 2 formula, from the theme files. "Lowest" is the worst pairing of any text colour with anything it can sit on, which is always marks or links on selected text.

| | Ink | Ink, selected | Heading | Soft | Faint | Accent | Lowest | Alarm text | Alarm on paper |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Atelier, light | 14.1 | 11.7 | 16.7 | 7.2 | 5.8 | 8.8 | 4.8 | 6.4 | 6.0 |
| Atelier, dark | 12.4 | 8.4 | 14.1 | 8.0 | 6.8 | 8.0 | 4.6 | 9.0 | 8.1 |
| Japanese, light | 13.7 | 11.4 | 15.5 | 6.6 | 5.4 | 7.0 | 4.5 | 6.4 | 6.1 |
| Japanese, dark | 12.5 | 8.0 | 14.3 | 8.3 | 7.4 | 8.3 | 4.8 | 9.0 | 8.2 |
| Minimalism, light | 14.4 | 11.7 | 18.0 | 7.1 | 5.6 | 8.5 | 4.6 | 6.4 | 6.3 |
| Minimalism, dark | 13.2 | 8.7 | 15.7 | 8.4 | 7.5 | 8.8 | 4.9 | 9.0 | 8.7 |
| Original, light | 15.2 | 12.0 | 15.2 | 7.2 | 5.9 | 9.0 | 4.6 | 6.4 | 6.2 |
| Original, dark | 12.5 | 8.3 | 12.5 | 8.3 | 6.8 | 8.5 | 4.5 | 9.0 | 8.8 |

**Below 3:1, on purpose.** The open row beside the list (1.1 to 1.3) and selected text beside the paper (1.2 to 1.6) are quiet tints. The open row's name also changes from soft ink to ink, and screen readers are told. Someone who can't see a faint tint may still find a selection hard to spot. The system's increased contrast setting answers that.

### Increased contrast

When the system asks for more contrast, every theme gets a clearer version, worked out by the app. It is looked up at launch and each time the window comes to the front. macOS only.

- All text reaches 7:1 on every surface it appears on, or as near as black or white on that surface can get.
- Tints keep their colour and gain an edge of at least 3:1: under selected text, around blocks of code, and beside quotes.
- The theme's file isn't touched, and no message appears.

![As usual, and with increased contrast](images/markdown/contrast.png)

### Rules

- Ink at least 7:1 in our own themes. All other text at least 4.5:1, on every surface it appears on. Tests check both.
- A theme file can't break the second rule. Colours that fall short are moved until they don't, and the app says which.
- **No theme can touch a warning.** Alarm is burnt orange or amber, whichever stands out more from the paper, and it fills the strip. Nothing else in the app is a filled band of strong colour, so it can't be taken for the wine accent.
- Colour is never the only sign of anything.
- Light and dark follow the system. A theme always has both.
- Themes hold colours and nothing else. Type has its own settings.

![Warnings, and themes that try to hide them](images/color/warnings.png)

## Layout

**Chosen for Phase 6, 2026-12-28.** Use the [Binding Ribbon gallery](images/binding-ribbon/README.md) for the window and sidebar. It supersedes earlier layout proposals. Centre the wordmark and keep one row of controls above the list. Search takes that row only when open. This leaves the page and the list in place as the writer changes views.

### Current layout

Spacing comes in steps of 4: 4, 8, 12, 16, 24, 32, 48, 72. The window has two parts, the list and the page. There is no toolbar over the text and no status bar. The [formatting bar](#the-formatting-bar) sits under the page and can be hidden. The menu bar holds every general command.

Order of attention: the text, the caret, the note's place in the list, then everything else.

## The list

| | Now | Proposed |
| --- | --- | --- |
| Width | 240 | 240, narrower only if a trial shows it helps |
| Names | The writing typeface at 14, on the same left edge as the folder's name at 17 | The same |
| Row | 32 high, one line, cut with "…" | The same |
| Open note | A band across the whole list with a 3 px stroke of the accent at its left edge, and ink in place of soft ink | The same |
| Order | Newest change first, but the note you are writing holds its place until you leave it | The same |
| Making a note | The word "New" in the accent colour | The same until Phase 6 |
| Keyboard | ⌘1 goes to the list, ↑ and ↓ open the note beside, Return or Esc goes back to the page. Home, End and Page Up and Down work too | The same |
| A folder or tag | Its name in place of the folder's. A click on the name, or ⇧⌘O, chooses another. Without folders or tags the name does nothing | The same |

Names, the open note and the folder were redrawn in Phase 3.3. The list was a system sidebar with a rounded pill, which is what made the app look like Apple's Notes.

## Finding

Settled in Phase 4. All of it is **now**.

- One panel, near the top and in the middle, for notes, folders and tags. It is there only while it is used. A click outside or Esc closes it and changes nothing.
- Before a word is typed it lists the notes used last, the one before this first, so ⌘P and Return go back and forth.
- Each note found shows its name, its folder, its age in plain words ("3 years ago") and the line it was found in, without its marks, with the words in bold.
- Old results stay until the new ones are there, so nothing flickers. Return pressed too early waits for them.
- Opening a note goes to the words and selects them.
- Find in a note is a strip above the text, in the same place as a notice.

![Finding a note](images/search.png)

## Empty screens

Settled in Phase 3.3. All of it is **now**. With nothing open, the page says so where a note would start, in the same type and on the same edges: a heading, a sentence, one action and its shortcut. There are three: no folder chosen, a folder with no notes, and no note open.

![Empty screens](images/markdown/empty.png)

## Caret and selection

- The caret is 2 px wide, 1.25 times the size of the letters beside it, so it is taller in a heading, in the accent colour. It is lit at once by every key, blinks ten times and then rests. It doesn't blink in a window that isn't in front.
- It moves instantly. A gliding caret adds delay to the one thing that must have none.
- A Shift-click goes on by words or paragraphs if the click before it chose them. Clicking under the last line goes to the end.
- The selection is a quiet tint of the accent, and grey when the window is inactive. Ink on it stays above 7:1, and everything else above 4.5:1.

## Feedback and motion

- A press shows in the next frame. Hover only changes a background.
- Saving is silent. Anything that puts words at risk is said once, in a strip filled with the alarm colour above the text, in plain words with the choices beside it. It stays until it is settled and goes away when it is. Smaller news, such as a mistake in the settings or a theme, is a quiet strip that can be dismissed. It never takes the place of the first kind.
- Keyboard focus is visible on every control: a 2 px accent ring.
- Scrolling is the trackpad's own movement, nothing added. Everything on the page moves by the same whole number of screen pixels, so nothing shakes. A key or a click stops the page from coasting.
- The page moves only when asked. Changing the window's width or the text size keeps the caret's row still, or the top row if the caret is out of view.
- The scroll bar keeps one size for a note and can be pulled.
- Nothing is animated today. Anything added later lasts at most 120 ms, never delays input, and is off when the system asks for reduced motion.

## Icons

None in the window today, and words are clearer for so few actions. If icons come, one set at one weight, each with a name for screen readers. The app's own icon is Phase 6 work and must not be a pen drawing by default.

## Accessibility

- Everything works from the keyboard, with visible focus.
- Every control has a name and a role. The list is a list, and says which note is selected.
- Text scales with ⌘+ and ⌘-. Layout holds at twice the default size.
- Meet the contrast rules above, and follow the system's increased contrast setting.

## Native habits

Each system's own shortcuts, menus, dialogs, window buttons, scroll feel, input methods and trash. When a system's habit and our preference differ, the system wins.

## What we looked at

On 2026-12-28, one Mobbin search of note and document editors, among them Craft, Notion, Evernote, Matter and Fabric. We took principles only. Those that read best give the page one narrow column, a clear step between heading and text, and a list quieter than the page. The common costs are floating toolbars, several sidebars and prompts inside the text. notanib has none of these and should keep it that way.

Zed, Bear, iA Writer, Typora and Obsidian are references for principle, named by the owner. They were not examined side by side for this page. Do that at the start of Phase 3, and copy nothing.
