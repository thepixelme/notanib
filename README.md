<div align="center">

<img src="assets/icon/notanib-logo.svg" width="112" alt="The notanib icon, a nib cut out of a ribbon">

# notanib

**A fine writing instrument for the digital world.**

</div>

A good fountain pen starts at the first touch. It asks for no pressure, and after a minute you stop noticing it.

notanib is a notes app made by someone who writes with one, and wanted software that feels the same: exceptionally fast, so that you can slow down. You open it and the page is there. You write for three hours, and remember the writing, not the program.

*Nota* is Italian for note. A *nib* is the tip of a fountain pen. Read together they also say *not a nib*, which is only fair. It's software.

[Why notanib exists](docs/VISION.md)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/readme/hero-dark.png">
  <img src="docs/images/readme/hero-light.png" alt="A note called The slow hour open in notanib, with a ribbon at the top of the page and the list of notes beside it">
</picture>

## As fast as ink

Ready in about a fifth of a second. Search ten thousand notes, and the answers come as you type.[^speed]

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/readme/search-dark.png">
  <img src="docs/images/readme/search-light.png" alt="Typing the word blue into the search, and the list answering after each letter">
</picture>

## Find what you deleted

Search looks through what your notes used to say, too. Open the old version, and put back a paragraph or all of it.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/readme/history-dark.png">
  <img src="docs/images/readme/history-light.png" alt="A deleted paragraph found in an earlier version of a note, with Restore beside it">
</picture>

## Markdown, out of your way

Write on a finished page, or see every mark. Here is one note both ways, side by side. The file is always plain Markdown, in a folder you chose.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/readme/markdown-dark.png">
  <img src="docs/images/readme/markdown-light.png" alt="The same recipe on two pages, formatted on the left and as Markdown on the right">
</picture>

## Only the page

One press, and everything else steps aside.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/readme/focus-dark.png">
  <img src="docs/images/readme/focus-light.png" alt="The list sliding away until only the page is left, and coming back">
</picture>

## Five themes, light and dark

Each has its own ink and paper. Or [make your own](docs/THEMES.md).

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/readme/themes-dark.png">
  <img src="docs/images/readme/themes-light.png" alt="The same note in Zurich Studio, light, Florence Atelier and Kyoto Stationery, dark, and Oxford Original, light">
</picture>

## A thought, from anywhere

Quick Note comes up over any program. Write it down, and go on with what you were doing.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/readme/quick-note-dark.png">
  <img src="docs/images/readme/quick-note-light.png" alt="The Quick Note card, with one line written on it" width="600">
</picture>

---

No account, no telemetry, no network. [Everything else it does](docs/FEATURES.md) is one page away, and its shortcuts are in the app.

## Build it

notanib runs on macOS and Windows. Install [Rust](https://rustup.rs), and Xcode on a Mac or the Windows SDK on Windows. Then:

```sh
cargo run --release
```

[Contributing](CONTRIBUTING.md) has the rest, and is where to start if you'd like to help.

## Licence

Free software under the [GNU General Public License](LICENSE), version 3 or later. The fonts and components [keep their own](docs/DEPENDENCIES.md#licences).

[^speed]: On a MacBook Pro with an M4 Pro. [How it was measured](docs/PERFORMANCE.md).
