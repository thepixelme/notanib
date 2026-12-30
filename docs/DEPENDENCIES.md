# Dependencies

Few direct ones, each with a reason. Versions are pinned by `Cargo.lock`. Checked 2026-12-27.

## Core

| Crate | For | Licence | Instead of |
| --- | --- | --- | --- |
| `crop` 0.4 | The text rope, with lines, UTF-16 and graphemes | MIT | `ropey`: indexes by character, no grapheme support |
| `pulldown-cmark` 0.13 | Markdown with exact source ranges | MIT | `comrak`: builds a whole tree, which we don't need yet; `tree-sitter-md`: incremental, but a C library and not a full CommonMark parser |
| `unicode-segmentation` 1 | Graphemes and words | MIT or Apache-2.0 | `icu_segmenter`: better for Thai, Chinese and Japanese words, but carries more data |
| `notify` 9 | Watching the folder | CC0-1.0 | Polling |
| `rustix`, `xattr` (Unix) | Flushing, permissions and attributes when saving | MIT or Apache-2.0 | `atomic-write-file`: doesn't do our conflict check or attributes |

## App

| Crate | For | Licence | Instead of |
| --- | --- | --- | --- |
| `gpui`, `gpui_platform` 0.3 | Windows, input, text layout, drawing | Apache-2.0 | See [ARCHITECTURE](ARCHITECTURE.md#why-gpui). `gpui-ce` is a community fork, if we ever need one |
| `accesskit_macos` 0.26 (macOS) | Tells VoiceOver what has the keyboard. The version GPUI already brings, and must stay the same one | MIT or Apache-2.0 | Waiting for GPUI |
| `global-hotkey` 0.11 (macOS) | The shortcut that works in every program | MIT or Apache-2.0 | Calling Carbon ourselves, which needs `unsafe` |
| `tray-icon` 0.29 (macOS) | The nib in the menu bar and its menu | MIT or Apache-2.0 | Calling AppKit ourselves, the same |
| `serde`, `toml` | Settings and state | MIT or Apache-2.0 | |
| `dirs` | Where those files belong | MIT or Apache-2.0 | |
| `unicode-segmentation` 1 | Letters as people see them, as in the core | MIT or Apache-2.0 | |
| `futures`, `smallvec` | Used with GPUI, which already brings them | MIT or Apache-2.0 | |
| `krilla` 0.8, without its extra parts but pictures | Writes a PDF. Only `print/pdf.rs` knows it: [how to use another](PDF.md#writing-it-with-something-else) | MIT or Apache-2.0 | `typst`: 14 times the size, for page styles we don't have; `pdf-writer`: leaves fonts and tags to us |
| `log`, `env_logger` | Diagnostics, printed locally | MIT or Apache-2.0 | |

The owner agreed to `global-hotkey` and `tray-icon` on 2026-12-29 if they are well maintained and slow nothing down. Both come from the Tauri project: eleven million and thirty million downloads, releases in every one of the last three months, work within the last week. They have 66 and 57 open issues, mostly about Linux and Windows. They bring four more small crates: `muda` from the same project, `keyboard-types`, `dpi` and `crossbeam-channel`. [What they cost](PERFORMANCE.md#after-quick-note). The icon has to be made and dropped on the main thread, and `ready.rs` keeps it there.

The owner agreed to `krilla` on 2026-12-30, if it is easy to replace. It brings `pdf-writer`, `subsetter`, `xmp-writer`, `imagesize` and newer copies of `skrifa`, `read-fonts` and `base64`, all MIT or Apache-2.0. [What it costs](PERFORMANCE.md#pdf).

For tests only: `proptest`, `tempfile`, and on a Mac `gpui_platform_apple`, which GPUI already brings.

GPUI brings most of the few hundred crates in the tree. That is the largest cost of using it: build time, and trust.

## Licences

notanib is GPL-3.0-or-later since 2026-12-30 (before that, MIT). What it is made of keeps its own licence, and all of it may be part of such an app: that was checked for every crate on macOS, Windows and Linux, the three fonts (SIL Open Font License), and the icon, signs and themes, which are our own. A crate that is only under GPL-2.0, or under Apache-1.1 or a licence with a limit on use, can't come in.

Everything it links to is permissive, apart from two small MPL-2.0 crates: `option-ext`, and `dwrote` on Windows. MPL-2.0 covers changes to their own files, and we make none. Neither says that it can't be combined with the GPL. A third, `cbindgen`, is used only while building. `scripts/check.sh` checks this, known security problems and where crates come from with `cargo-deny`, by the rules in `deny.toml`, for macOS only so far. Linux waits for [a repaired `zbus`](PLAN.md).

Downloads must include the notices of what they contain, GPUI's Apache-2.0 licence among them. **The bundle script doesn't do that yet**, so don't hand out its builds. It is in [the roadmap](ROADMAP.md#phase-9-public-beta).

## Upgrading

Upgrade `gpui` and `gpui_platform` together and alone. Read the changes, run the tests, do the [hand checks](PLAN.md#hand-checks), and measure again.
