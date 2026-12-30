# Making PDFs

Compared on 2026-12-30 for *Beautiful PDF export*. **Nothing is added yet.** It has to work offline, set justified and hyphenated text, tables, footnotes and code, keep them together across pages, and read Vietnamese.

| | Licence | What it does for us | What we would write |
| --- | --- | --- | --- |
| **`typst` 0.15** | Apache-2.0 | All of it: lines broken by paragraph, hyphens, tables, footnotes, contents, page numbers, tagged PDFs | Turning Markdown into its markup, and the styles |
| `krilla` 0.8 with `parley` 0.14 | MIT or Apache-2.0 | Letters into a PDF, and lines | Pages, tables, footnotes, hyphens, everything between |
| `printpdf` 0.14 | MIT and BSD-3-Clause | Puts things at places on a page | The same, and more |
| `genpdf` 0.2 | Apache-2.0 or MIT | Simple documents | Nobody has kept it up since 2021 |
| The Mac's own Core Text | None needed | Letters, lines and the file | The same as krilla, in `unsafe` code, again for each system |

## Typst, measured

Built into a copy of notanib outside this repository, with the app's own fonts. Release build, M-series Mac.

| | |
| --- | --- |
| The program | 18.7 MB becomes 47.7 MB. Compressed, as downloaded, 8.3 becomes 20.5 |
| Its first page, from nothing | 20 to 41 ms |
| 35 pages, with tables, code and footnotes | 140 ms |
| 116 pages | 482 ms, 329 MB of memory at most, for the whole program |
| New crates | About 130, nearly all by the Typst project or already common |
| Fonts | Given by us from memory. It looks for none itself, and goes to no network |

**Starting and memory,** the same notanib with and without it, in turns, real window, the Mac locked and nobody at it:

| | Without | With |
| --- | ---: | ---: |
| First frame, median of 15 | 138 ms (136 to 142) | 140 ms (134 to 156) |
| Memory at rest, three times | 44, 44, 44 MB | 46, 46, 45 MB |

Nothing of Typst runs until a PDF is made. Typing wasn't measured again.

**Making it smaller.** Typst has no switches to leave parts out. About 16 of the 29 MB are code, 8 are data.

| Tried | The program | Compressed |
| --- | ---: | ---: |
| As it is | 47.7 MB | 20.5 MB |
| Its largest parts compiled for size | 47.9 MB | 19.5 MB |
| Without the citation styles | 44.9 MB | 20.2 MB |
| The same, and linked with `lto = "fat"` | 41.5 MB | 19.4 MB |

Leaving the styles out takes a changed copy of one of its crates, `hayagriva`, to be looked after at every update. That isn't worth 3 MB. `lto = "fat"` needs no such copy, but changes all of notanib and makes a build take three times as long. It could be tried on its own.

- **Licences:** everything is as permissive as what we have, but for one thing: it carries 3 MB of citation styles under CC BY-SA 3.0, as files of their own. The credits have to name them.
- **Upkeep:** a company and a large community, a release every few months, and each may change how it is called. We would stay on one version until there is a reason to move.

**For the three designed styles, Typst.** It is the only one that makes such pages by itself. The price is a program two and a half times as large.

## With only one style, "As written"

The owner chose this on 2026-12-30: one page style that follows the app, on US Letter or A4, with or without page numbers. It isn't justified or hyphenated, which was most of what Typst was for. notanib already breaks the lines, sets the headings, tables, pictures and code, and knows where every letter goes. So **`krilla` alone is enough**: it writes the letters we have placed into a file.

Measured in a program of its own outside this repository, built like a release:

| | krilla 0.8.2 | Typst 0.15 |
| --- | ---: | ---: |
| Added to the program | 2.5 MB | 29 MB |
| Added when compressed | 1.2 MB | 12 MB |
| New crates | 11 | about 130 |
| 116 pages | 149 ms, one plain line after another | 482 ms, real notes |

The file it made was read back: Vietnamese comes out as it went in and can be selected, a web link works, and only the letters that were used of the font are inside. It runs on Windows and Linux too. All MIT or Apache-2.0. Typst itself writes its files with it.

**What we would write:** where a page ends (a heading stays with what follows, no single line alone, a table repeats its head, a picture isn't cut), footnotes at the foot of their page, page numbers, and the tags for screen readers. Not yet tried: taking the letters from the app's own lines, and typefaces the writer chose that aren't ours, whose files have to be found first.

**Recommended: krilla.** If a designed style such as Book is wanted later, Typst can be looked at again.
