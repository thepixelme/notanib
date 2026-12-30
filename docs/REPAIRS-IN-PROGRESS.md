# Repairs in progress

For whoever goes on with this branch. Delete this file before merging into main. The gaps (W, B, S, T, D) are listed in [AUDIT-PHASE-7.md](AUDIT-PHASE-7.md).

Stopped on 2026-12-30, 08:50, for a restart of the Mac.

## Done

- T1: the tests that guard closing and quitting, each seen to fail with its line broken. All 358 app tests passed.

## Written, never compiled to the end or tested

- W1: a Quick Note stays open while its words can't be written down, using the line it already has: "Not saved: … Your words are still here." Quitting, ⌘⇧W and going elsewhere all ask first. The line unfolds like the notices.
- W2: the words on the alarm strip use `on_alarm`. Its test on contrast isn't written.
- W3: a damaged `quick-note.toml` is set aside, by `config::set_aside`.
- W4: `config::write` flushes to the disk and has a temporary file of its own each time.

`cargo test -p notanib slip` ran for ten minutes without an answer and was stopped. Its output was lost, so it may be slow compiling or a test that never ends. Begin there, one test at a time and with a time limit.

## Next

- Flushing takes 5.7 ms instead of 1.0 (medians of 60). `State::save` is called on the main thread by `remember`, so write it in the background, the newest last, and wait for it only when closing.
- B1: read `state.toml` key by key, so that one unknown value costs only itself, and set the old file aside.
- W5: `NoteFile` remembers the newest version in the recovery folder. An older save neither replaces nor clears it.
- W6: escape line breaks in the first line of a recovery copy. The file's name, a sum of the path, tells old copies from new.
- W7: `discard` clears the recovery copy only once the history has the words.
- Then B2 to B8, S1 to S4 with times before and after, T2 to T5, D1, and the walk through every changed path.

Tests from the audit to reuse are in `target/kept-for-restart/audit`, which isn't in git.
