# MEMORY

What a newcomer can't see from the code: where things stand, what was decided and why, what surprised us.

## Where things stand (2026-12-27)

Phase 1 works on macOS. What is left of it is in [docs/PLAN.md](docs/PLAN.md): Vietnamese typed with a real input method, VoiceOver, and any run on Windows or Linux.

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

## Learned the hard way

- `KeyBinding::new` panics on GPUI's `secondary-` prefix. Use `main_key!` in `keys.rs`.
- A mouse press can be over before the next frame. Mouse listeners registered only "while dragging" missed the release, and the app crashed as you typed. No test had caught it; typing in the real window did. Fixed in `6673b5b`.
- A covered window gets no frames on macOS, so screenshots of it show old content and typing can't be timed there.
- Building GPUI's shaders ahead of time needs Xcode's separate Metal Toolchain. We use `runtime_shaders` instead, which compiles them at launch. Start time meets its goal anyway.
- Right after drawing, macOS counts about 110 MB more graphics memory for the app, and lets go of it within seconds. Measure memory at rest.
- SQLite's `remove_diacritics 2` finds "viết" for "viet" but not "đẹp" for "dep" (tried on 3.54.1). Search will need its own folding of đ.
