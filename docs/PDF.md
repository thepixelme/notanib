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

Making it smaller with the compiler's own setting for size changed nothing (47.9 MB). Most of it is data: signs, styles and tables of letters.

- **Licences:** everything is as permissive as what we have, but for one thing: it carries 3 MB of citation styles under CC BY-SA 3.0, as files of their own. The credits have to name them.
- **Upkeep:** a company and a large community, a release every few months, and each may change how it is called. We would stay on one version until there is a reason to move.
- **Starting:** nothing of it runs until a PDF is made, so the start should stay the same. That was not measured.

**Recommended: Typst.** It is the only one that makes the page beautiful by itself. The price is a program two and a half times as large.
