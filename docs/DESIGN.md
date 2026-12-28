# Design

How notanib should look and behave. The reasons behind it are in [VISION.md](VISION.md), and what we found in today's app is in [EXPERIENCE-AUDIT.md](EXPERIENCE-AUDIT.md).

Values here have one of three standings:

- **Now**: in the code today.
- **Proposed**: reasoned but not built.
- **Checked**: measured or seen, with how.

The type, page and colours below went into the app on 2026-12-28. The owner accepted them as a starting point, not as finished. The type and the page were settled in Phase 3.1. The colours are Phase 3.2's to settle. All of it stays open to what a day of real writing shows.

## Principles

1. **The text is the interface.** It has the strongest contrast. Everything else is quieter.
2. **Space before lines, lines before boxes.** No shadows or borders where spacing does the job.
3. **One accent**, used for the caret, selection, links and actions, and nothing else.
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
| Headings | H1 1.5, H2 1.25, H3 1.1 times the text; H4 to H6 the size of text. All bold. The space between rows is the same 12 px as in text | The same sizes, with space that grew with the letters |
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

Markdown marks stay visible and quiet, in the faint colour. Making them step back is Phase 5 work and starts with a prototype.

## Colour

Ink on paper: dark text with a little blue in it, on a surface that is close to white without glare. In the dark, soft light text on a deep neutral, never white on black.

| Role | Light | Dark |
| --- | --- | --- |
| Paper | `#fbfaf7` | `#15181d` |
| List and code surface | `#f3f2ee` | `#111317` |
| Selected row | `#e5e5e3` | `#242932` |
| Ink | `#1a2233` | `#d5d8dd` |
| Soft ink: list, quotes, code | `#4f586a` | `#a3aab6` |
| Faint ink: marks, hints | `#646c7b` | `#8a92a0` |
| Accent | `#27457f` | `#94aee0` |
| Text selection | accent, 18% | accent, 26% |

Contrast, calculated with the WCAG 2 formula:

| | Light | Dark |
| --- | --- | --- |
| Ink on paper | 15.2 | 12.5 |
| Soft ink on paper | 6.9 | 7.6 |
| Faint ink on paper | 5.1 | 5.7 |
| Faint ink on the list | 4.7 | 5.9 |
| Accent on paper | 9.0 | 8.0 |
| Ink on selected text | 11.2 | 7.4 |

**Why these.** The first light paper was a cool, near-pure white. This one is slightly warm, by a few steps, so that a long session is easier and the blue in the ink shows. It must read as white, not cream. The accent is a deeper blue-black in place of a brighter interface blue. The faint ink is above 4.5, the usual minimum for text, because marks and hints are text.

**Rules.** Ink at least 7:1, all other text at least 4.5:1, on every surface it appears on. On a selected row, secondary text uses the soft ink, because faint ink there falls to 4.2. Colour is never the only sign of anything. Follow the system's appearance. No theme picker.

**Other inks**, for the identity work in Phase 6, each at least 8:1 on the paper: blue-black `#1f3a5f`, indigo `#3a3f8f`, midnight `#22305c`, dark teal `#1f5257`, graphite `#3d434d`. One will be chosen. They are not options for the reader to set.

## Layout

Spacing comes in steps of 4: 4, 8, 12, 16, 24, 32, 48, 72. The window has two parts, the list and the page. There is no toolbar and no status bar. The menu bar holds every general command.

Order of attention: the text, the caret, the note's place in the list, then everything else.

## The list

| | Now | Proposed |
| --- | --- | --- |
| Width | 240 | 240, narrower only if a trial shows it helps |
| Row | 30 high, corner 6, one line, cut with "…" | The same |
| Order | Newest change first. Moves as soon as a note saves | Newest first, but the note you are writing holds its place until you leave it |
| Making a note | The word "New" in the accent colour | The same until Phase 6 |
| Keyboard | ⌘1 goes to the list, ↑ and ↓ open the note beside, Return or Esc goes back to the page | The same |

## Caret and selection

- The caret is 2 px wide, 1.25 times the font size high, in the accent colour. It blinks ten times and then rests. Both are **now**, and stay.
- It moves instantly. A gliding caret adds delay to the one thing that must have none.
- The selection is a quiet tint, greyer when the window is inactive. Text on it stays above 7:1.

## Feedback and motion

- A press shows in the next frame. Hover only changes a background.
- Saving is silent. Failing to save is said once, in a strip above the text, in plain words with the choices beside it. It stays until it is settled and goes away when it is.
- Keyboard focus is visible on every control: a 2 px accent ring.
- Nothing is animated today. Anything added later lasts at most 120 ms, never delays input, and is off when the system asks for reduced motion.

## Icons

None in the window today, and words are clearer for so few actions. If icons come, one set at one weight, each with a name for screen readers. The app's own icon is Phase 6 work and must not be a pen drawing by default.

## Accessibility

- Everything works from the keyboard, with visible focus.
- Every control has a name and a role. The list is a list, and says which note is selected.
- Text scales with ⌘+ and ⌘-. Layout holds at twice the default size.
- Meet the contrast rules above, and try the system's increased contrast setting.

## Native habits

Each system's own shortcuts, menus, dialogs, window buttons, scroll feel, input methods and trash. When a system's habit and our preference differ, the system wins.

## What we looked at

On 2026-12-28, one Mobbin search of note and document editors, among them Craft, Notion, Evernote, Matter and Fabric. We took principles only. Those that read best give the page one narrow column, a clear step between heading and text, and a list quieter than the page. The common costs are floating toolbars, several sidebars and prompts inside the text. notanib has none of these and should keep it that way.

Zed, Bear, iA Writer, Typora and Obsidian are references for principle, named by the owner. They were not examined side by side for this page. Do that at the start of Phase 3, and copy nothing.
