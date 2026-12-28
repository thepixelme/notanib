# Design

How notanib should look and behave. The reasons behind it are in [VISION.md](VISION.md), and what we found in today's app is in [EXPERIENCE-AUDIT.md](EXPERIENCE-AUDIT.md).

Values here have one of three standings:

- **Now**: in the code today.
- **Proposed**: a starting point, reasoned but not built or tried. Nobody has seen it on a screen yet.
- **Checked**: measured or seen, with how.

A proposal becomes a decision only after someone has written with it. Update this page then.

## Principles

1. **The text is the interface.** It has the strongest contrast. Everything else is quieter.
2. **Space before lines, lines before boxes.** No shadows or borders where spacing does the job.
3. **One accent**, used for the caret, selection, links and actions, and nothing else.
4. **Every state is designed**: empty, focused, hovered, selected, inactive, failed.
5. **Nothing moves by itself**, and nothing you are reading jumps.
6. **Native first.** The system's fonts for controls, its menus, keys, dialogs and appearance.
7. **No decoration.** Never gold, leather, paper texture or pens.

## Type

| | Now | Proposed |
| --- | --- | --- |
| Writing | Georgia 18 (Mac, Windows), DejaVu Serif (Linux) | The same |
| Line height | 1.6 | The same |
| Line length | 68, counted in widths of "0". **Checked: 80 to 90 real characters** | 66 real characters, about 32 times the font size (576 px at 18) |
| Headings | Same size as text, bold | H1 1.5, H2 1.25, H3 1.1 times the text; H4 to H6 the same size as text. All bold |
| Code | Menlo or Consolas or DejaVu Sans Mono, same size as text. **Checked: looks larger than Georgia** | 0.88 times the text |
| Controls | System font 13 | The same; 11 to 12 for secondary details |

**Why Georgia.** It is on every Mac and Windows machine, was drawn for screens, and has a sturdy regular weight. Checked on macOS: it sets stacked Vietnamese accents cleanly in roman, bold and italic, where Palatino, Charter and Iowan Old Style collide. Its numerals drop below the line, which suits prose and not tables. We bundle no fonts.

**Why a shorter line.** Common typographic advice for continuous reading is 45 to 75 characters. Past that the eye loses its place on the way back. The setting should count what people think of as characters, so measure an average over ordinary lowercase text instead of "0", which is wide in Georgia.

**Why modest headings.** They should help you find your way in a long note, not shout. Today only the number of `#` marks tells one level from another. Rows of different heights affect scrolling, hit-testing and caret movement, so this needs care and a measurement.

**International text.** Mixed scripts fall back to the system's fonts, checked for Chinese, Cyrillic, Greek and emoji. Line height has to fit the tallest accents a language stacks. Text direction is a known limit ([risks](PLAN.md#risks)).

## The writing surface

| | Now | Proposed |
| --- | --- | --- |
| Side margin | 48 | 48, down to 24 in a narrow window |
| Top margin | 72 | 72 |
| While scrolling | Text runs to the top edge, under the window buttons | A 38 px strip in the paper colour that text passes behind |
| Writing at the end | The caret sits on the last row of the window | Keep the caret above the bottom quarter while typing |
| Wrapped list items | Return to the margin | Line up under the item's first word |
| Smallest window | 420 × 320 | The same, with the list hidden automatically when the text would have less than about 320 px |

The column is centred in the space it has. Blank lines in the file are the space between paragraphs: we show what is there and don't add space that isn't.

Markdown marks stay visible and quiet, in the faint colour. Making them step back is Phase 5 work and starts with a prototype.

## Colour

Ink on paper: dark text with a little blue in it, on a surface that is close to white without glare. In the dark, soft light text on a deep neutral, never white on black.

| Role | Light, now | Light, proposed | Dark, now | Dark, proposed |
| --- | --- | --- | --- | --- |
| Paper | `#fdfdfe` | `#fbfaf7` | `#14171c` | `#15181d` |
| List and code surface | `#f4f5f8` | `#f3f2ee` | `#101216` | `#111317` |
| Selected row | `#e4e7ef` | `#e5e5e3` | `#232833` | `#242932` |
| Ink | `#1b2230` | `#1a2233` | `#d8dce3` | `#d5d8dd` |
| Soft ink: list, quotes, code | `#545d70` | `#4f586a` | `#a0a7b5` | `#a3aab6` |
| Faint ink: marks, hints | `#767e90` | `#646c7b` | `#7f8797` | `#8a92a0` |
| Accent | `#2b4c9b` | `#27457f` | `#8facf2` | `#94aee0` |
| Text selection | accent, 18% | the same | accent, 26% | the same |

Contrast, calculated with the WCAG 2 formula:

| | Light, now | Light, proposed | Dark, now | Dark, proposed |
| --- | --- | --- | --- | --- |
| Ink on paper | 15.7 | 15.2 | 13.1 | 12.5 |
| Soft ink on paper | 6.5 | 6.9 | 7.4 | 7.6 |
| Faint ink on paper | **4.0** | 5.1 | 5.0 | 5.7 |
| Faint ink on the list | | 4.7 | | 5.9 |
| Accent on paper | 7.9 | 9.0 | 8.0 | 8.0 |
| Ink on selected text | | 11.2 | | 7.4 |

**Why these.** Today's light paper is a cool, near-pure white. The proposal is slightly warm, by a few steps, so that a long session is easier and the blue in the ink shows. It must read as white, not cream. The accent becomes a deeper blue-black in place of a brighter interface blue. The faint ink rises above 4.5, the usual minimum for text, because marks and hints are text.

**Rules.** Ink at least 7:1, all other text at least 4.5:1, on every surface it appears on. On a selected row, secondary text uses the soft ink, because faint ink there falls to 4.2. Colour is never the only sign of anything. Follow the system's appearance. No theme picker.

**Other inks**, for the identity work in Phase 6, each at least 8:1 on the proposed paper: blue-black `#1f3a5f`, indigo `#3a3f8f`, midnight `#22305c`, dark teal `#1f5257`, graphite `#3d434d`. One will be chosen. They are not options for the reader to set.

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
| Keyboard | Previous and next note only | Reachable, arrow keys, Return to open |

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
