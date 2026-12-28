# MEMORY

What a newcomer can't see from the code: where things stand, what was decided and why, what surprised us.

## Where things stand (2026-12-28)

The foundation works on macOS. Phase 1 (vision, design direction, audit) is written. **The look went into the app on 2026-12-28 as a starting point**. **Phase 2 has started**, on macOS only: its list is in [docs/PLAN.md](docs/PLAN.md). Never tried: a real Vietnamese keyboard, VoiceOver, Windows, Linux.

## Decisions

- **GPUI 0.3 from crates.io** (2026-12-27). It became its own project that month, so there is no need to depend on Zed's repository. It is pre-1.0: expect breaking upgrades.
- **Two crates.** The core has no GPUI in it, so the rules about people's text can be tested alone and would survive a change of interface.
- **`crop` for text**, for its line, UTF-16 and grapheme support and cheap snapshots. **`pulldown-cmark` for Markdown**, for exact source ranges.
- **Reparse the whole note** on every change: at once up to 128 KB, in the background above that. Simpler than incremental parsing, and fast enough (docs/PERFORMANCE.md).
- **No document height.** The scroll position is a line and an offset into it, and only lines in view are laid out. The scrollbar is an estimate.
- **A new note is a file straight away**, `Untitled.md`. There is no unsaved, nameless state to lose.
- **Autosave with a check before every write.** If the file isn't what we last saw, nothing is written and the writer chooses.
- **Settings and state are separate files.** The app never rewrites the settings file.
- **Georgia is the Mac default** (2026-12-27). Palatino, Charter and Iowan Old Style let stacked Vietnamese accents collide ("ồn", "Viết"), seen side by side.
- **The caret stops blinking after ten blinks**, so a window left alone draws nothing.
- **Deleting notes is not offered yet.** It wasn't asked for, and it should go through the system trash.

- **A writing instrument, with a fountain pen's standards** (the owner, 2026-12-28). The pen is a measure of quality, never a decoration: [VISION](docs/VISION.md).
- **New phase numbers** (the owner, 2026-12-28). Ten phases to 1.0, trust before features. Notes from before that call the foundation "Phase 1".
- **Design values are proposals until someone has written with them** (2026-12-28). The interface was deliberately left as it was in Phase 1.
- **macOS first** (the owner, 2026-12-28). Windows and Linux wait, in CI too.
- **Up to five seconds of typing lost in a crash is acceptable** (the owner, 2026-12-28).

## Learned the hard way

- `KeyBinding::new` panics on GPUI's `secondary-` prefix. Use `main_key!` in `keys.rs`.
- A mouse press can be over before the next frame. Mouse listeners registered only "while dragging" missed the release, and the app crashed as you typed. No test had caught it; typing in the real window did. Fixed in `6673b5b`.
- A covered window gets no frames on macOS, so screenshots of it show old content and typing can't be timed there.
- Building GPUI's shaders ahead of time needs Xcode's separate Metal Toolchain. We use `runtime_shaders` instead, which compiles them at launch. Start time meets its goal anyway.
- Right after drawing, macOS counts about 110 MB more graphics memory for the app, and lets go of it within seconds. Measure memory at rest.
- SQLite's `remove_diacritics 2` finds "viết" for "viet" but not "đẹp" for "dep" (tried on 3.54.1). Search will need its own folding of đ.
- The line length setting counts widths of "0". Georgia's is wide, so 68 gives 80 to 90 real characters.
- The random test of the text buffer found, on about its tenth run, that undo could lose text when a replacement touched a deletion. The editor never makes that edit. Failing cases are kept in `crates/core/proptest-regressions`.
- To see the light appearance without changing the system, launch with `-NSRequiresAquaSystemAppearance YES` after the path.
- A failed recovery copy used to turn an open conflict into an ordinary failed save, and the next autosave then replaced the other program's version unasked. Shown by a test on the old code and fixed 2026-12-28. A choice, once open, ends only when the writer makes it.
- GPUI 0.3 doesn't tell macOS what has the keyboard, so VoiceOver would only hear "the window". `main.rs` has two workarounds. Check both at every GPUI upgrade ([EDITOR](docs/EDITOR.md#screen-readers)).
- The app's accessibility tree is empty until something asks for it, and needs a drawn frame. With the Mac's screen locked it can't be read at all, and the app appears to contain itself.
- Don't retry a failed save on folder events. The failed attempt can touch the folder itself, and it would never stop. Use the timer.
