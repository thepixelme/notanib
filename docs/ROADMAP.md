# Roadmap

The way to version 1.0. The current phase is in the [plan](PLAN.md), in detail. The later ones are direction: their order and "done when" are meant, and their contents will be settled when we get there. No dates.

Performance goals, accessibility, and never losing words apply in every phase, not only in the one that names them. Work is on macOS only for now. Windows and Linux come later (the owner, 2026-12-28).

| Phase | | Done when |
| --- | --- | --- |
| 1 | Vision and foundations | The direction is written down and agreed |
| 2 | [Reliability and trust](PLAN.md#done-phase-2-reliability-and-trust) | We tried to make it lose words on macOS, and couldn't |
| 3 | Premium writing experience | People choose it for a long day of writing |
| 4 | Everyday notebook | Any note is found in seconds, and the keyboard is enough |
| 5 | Seamless Markdown editing | Someone who doesn't know Markdown can write a list and a heading |
| 6 | Visual identity | It is recognisably notanib in every state |
| 7 | Cross-platform polish | It feels at home on each system |
| 8 | Private alpha | A small group uses it daily, and nothing serious is open |
| 9 | Public beta | A stranger can install it without warnings or help |
| 10 | Version 1.0 | The ten points below are true |

## Phase 3: premium writing experience

Line length, margins, vertical rhythm, headings, lists that wrap well, code, caret comfort at the end of a note, scrolling, light and dark surfaces, font rendering, writing without distraction, and type for other languages. Starts with audit findings 9 to 16 and the proposals in [DESIGN](DESIGN.md), and with a side-by-side look at the reference apps.

In parts. 3.1, typography and the writing surface, is [done](PLAN.md#done-phase-31-typography-and-the-writing-surface). 3.2, colour and themes, is [done](PLAN.md#done-phase-32-ink-and-paper). 3.3, Markdown, the list and empty screens, is [done](PLAN.md#done-phase-33-markdown-the-list-and-empty-screens). 3.4, the feel of writing, is [done](PLAN.md#done-phase-34-the-feel-of-writing). Writing without distraction came in Phase 6, as Focus.

- Every proposed value in DESIGN is accepted or replaced after real use, in both appearances.
- Three people write for two hours and report no discomfort we can fix.
- Typing stays under 16 ms with headings and indents of different sizes.

## Phase 4: everyday notebook

[Done](PLAN.md#done-phase-4-the-everyday-notebook) on macOS, 2026-12-28.

Find in a note, search across notes, quick open, the system trash, remembering caret and scroll, restoring the window as it was, managing notes and moving between them by keyboard.

- Search answers in under 50 ms over 10,000 notes. "dep" finds "đẹp".
- We measure a plain search of the files first. An index is added only if it is needed, and can always be deleted and rebuilt.
- A deleted note can be put back from the system's trash.
- Reopening returns to the same note, caret and scroll.

## Phase 5: seamless Markdown editing

[Done](PLAN.md#done-phase-5-seamless-markdown-editing) on macOS, 2026-12-28. VoiceOver and a real Vietnamese keyboard are still to be tried.

Continuing and indenting lists, tasks, quotes, formatting shortcuts, links, code blocks, and a formatted view without marks. Plain source editing always remains.

- The file holds exactly what the writer sees and typed. No reformatting, proven by tests.
- Every automatic edit is undone by one undo.
- Works with Vietnamese input methods and with VoiceOver.

## Phase 6: visual identity

An original icon, the lowercase wordmark, the list, the empty, failed and recovery states, feedback, and full keyboard operation and accessibility.

[Built](PLAN.md#built-phase-6-the-binding-ribbon) on macOS to the owner's own design, 2026-12-28.


- Every state in DESIGN is built and has been looked at in both appearances.
- Contrast rules pass in tests.
- The icon is original and reads at 16 px.

## Phase 7: cross-platform polish

Each system's habits, shortcuts, scaling, type, accessibility and packages. Compatibility is watched from Phase 2 on; this is the finish.

- All hand checks pass on macOS, Windows and Linux, at 100%, 150% and 200% scaling where the system has them.
- Every performance goal is measured on each.
- Narrator and Orca are tried, and the results written down.

## Phase 8: private alpha

- At least five people, on all three systems, use it for their own writing for two weeks.
- No known way to lose words. Every serious report is fixed or explained.

## Phase 9: public beta

- Signed and notarized on macOS, a signed installer on Windows, a Flatpak or AppImage on Linux, built by CI.
- Every download carries its third-party licence notices, made by `cargo-about`.
- Downloads stay under 30 MB.
- Install instructions, a changelog, notanib.com, and a place to report problems.

## Phase 10: version 1.0

A person can:

1. install it easily on a supported system;
2. open a folder of notes they already have;
3. start writing at once;
4. enjoy writing for hours;
5. find any note quickly;
6. keep full ownership of their files;
7. close it with confidence;
8. open the same notes in another editor with nothing lost;
9. do all of it offline;
10. expect the same quality on every supported system.

None of this should need any knowledge of Markdown.

## Asked for by the owner

**2026-12-30, approved and being built, before Phase 7:** [version history](HISTORY.md), search through time, find and replace, an outline of the note, links between notes with what links here, and export to PDF. *Every new feature has to earn its place* (the owner).

2026-12-28, for later: a focus mode, links between notes, and images in notes. Tags and folders came in Phase 4, and styling text and switching between formatted and Markdown editing in Phase 5.

## Ideas, not promises

Any of these may change or never happen. Each has to pass [the questions in VISION](VISION.md#before-adding-anything).

- Paper and ink chosen apart: papers such as White, Natural, Ivory and Midnight, with inks such as Carbon, Blue-black, Indigo, Pine and Walnut. Theme files can already do this by hand. Any picker has to keep every pair readable
- Tables drawn in place
- Export to HTML
- Spelling, using the system's dictionaries
- Several windows
- Right-to-left text done properly

## Not planned

See [what we leave out](VISION.md#what-we-leave-out).
