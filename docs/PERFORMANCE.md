# Performance

Measured, not estimated. One Mac so far, and nothing on Windows or Linux.

## Goals and results

2026-12-27, notanib 0.1.0 at `6673b5b`, release build (thin LTO, one codegen unit, stripped), Rust 1.101.0, GPUI 0.3.0.
MacBook Pro with Apple M4 Pro, 14 cores, 48 GB, macOS 27.2.1, built-in display at 2x.

| | Goal | Measured | |
| --- | --- | --- | --- |
| Start, cold | < 500 ms | 237–271 ms | First run of a fresh copy. **Not a true cold start**, see below |
| Start, warm | < 200 ms | 166 ms median | 8 runs, 162–216 ms |
| Memory at rest | < 100 MB | 55 MB | Resident size 96 MB |
| CPU at rest | < 0.5% | 0.00% | Over 10 s, once the caret stops blinking. About 0.7% while it blinks |
| Typing to frame | < 16 ms | 5.8 ms typical, 10.2 ms at worst | Handling plus drawing, 200 keys, 10 KB note |
| Open an ordinary note | < 50 ms | Not timed to the frame | Reading and styling 128 KB takes about 1 ms, see [Files](#files) |
| Search 10,000 notes | < 50 ms | 4–25 ms | For each letter typed, see [After Phase 4](#after-phase-4) |
| Download | < 30 MB | 3.6 MB | Zipped macOS app for Apple silicon |

Typing in larger notes, in milliseconds:

| Note | Handle a key, p50 / p99 | Then to the frame, p50 / p99 / max |
| --- | --- | --- |
| 10 KB | 0.26 / 0.40 | 5.5 / 9.7 / 9.8 |
| 1 MB | 0.31 / 0.48 | 5.3 / 9.2 / 10.1 |
| 10 MB | 1.21 / 1.58 | 1.9 / 8.1 / 10.6 |

Most of that is waiting for the display's next refresh. Drawing itself takes about 1 ms.

## After the type changed

2026-12-28, Phase 3.1, both versions built and run on the same Mac within an hour or two. Milliseconds.

| | Before | After |
| --- | --- | --- |
| Start, first run of a copy | 308, 266, 275 | 411, 291, 296 |
| Start, warm, median at 10 KB / 1 MB / 10 MB | 178 / 183 / 201 | 183 / 172 / 179 |
| Memory at rest, resident | 55 MB, 96 MB | 55 MB, 97 MB |
| CPU at rest | 0.00% | 0.00% |
| Key to frame, 10 KB, p50 / p99 / max | 4.9 / 9.5 / 9.6 | 5.0 / 8.7 / 8.8 |
| Key to frame, 1 MB | 5.5 / 8.7 / 8.7 | 5.6 / 8.6 / 9.5 |
| Key to frame, 10 MB | 2.5 / 8.0 / 9.2 | 3.3 / 8.0 / 8.1 |
| Draw a frame while turning pages of prose, p50 | 0.30, 0.31 | 0.34, 0.35 |
| The same, every line full of inline code | 0.35, 0.36 | 0.90, 1.66 |
| Draw a frame while typing there, p50 | 0.53, 0.52 | 0.63, 0.65 |

Only the last two rows show a real cost: joining sizes takes work for each line of code that comes into view. The worst page still draws in a fifth of a 120 Hz frame (p99 5.0 in one run, 1.2 in the other). The rest is within what two runs of the same program differ by.

Turning pages needs `NOTANIB_BENCH_DO=pages` beside `NOTANIB_BENCH_KEYS=200`, in the `profiler` build. `arrows` and `scroll` are there too. `scroll` sends the events a trackpad would, not a real one's.

## After themes

2026-12-28, Phase 3.2, against a build of 3.1, one after the other on the same Mac. Milliseconds.

| | Before | After |
| --- | --- | --- |
| Start, first run of a copy | 437, 255, 258 | 292, 287, 281 |
| Start, warm, median at 10 KB / 1 MB / 10 MB | 172 / 175 / 178 | 171 / 170 / 180 |
| Memory at rest, resident | 55 MB, 97 MB | 55 MB, 97 MB |
| CPU at rest | 0.00% | 0.00% |
| Key to frame, 10 KB, p50 / p99 / max | 5.4 / 9.7 / 10.0 | 5.4 / 9.8 / 9.8 |
| Key to frame, 1 MB | 5.3 / 9.1 / 9.2 | 5.2 / 9.2 / 10.5 |
| Key to frame, 10 MB | 1.8 / 7.1 / 7.3 | 1.7 / 7.9 / 10.7 |
| Draw a frame while turning pages of prose, p50 | 0.63, 0.67 | 0.72, 0.65 |
| The same, every line full of inline code | 3.16, 3.27 | 3.18, 3.56 |

No difference beyond what two runs of the same program show.

- **100 theme files installed** start in 172 and 180, against 176 and 172 with none (medians of 10).
- **Changing theme** takes about 3 to handle, 6 at worst. The new colours then reach the screen in 5 typically and 21 at worst, over 100 changes in a 10 KB note, and no slower in a 1 MB one.
- **The system changing between light and dark** takes about 2.5 to handle, and 4 more to the screen, 12 at worst. Both were timed with a temporary build that is not in the repository.

## After Phase 3.3

2026-12-28, against a build of 3.2, one after the other on the same Mac. Milliseconds.

| | Before | After |
| --- | --- | --- |
| Start, first run of a copy | 312, 319, 275 | 287, 283, 271 |
| Start, warm, median at 10 KB / 1 MB / 10 MB | 180 / 166 / 186 | 177 / 175 / 177 |
| Memory at rest, resident | 56 MB, 97 MB | 55 MB, 97 MB |
| CPU at rest | 0.00% | 0.00% |
| Key to frame, 10 KB, p50 / p99 / max | 5.6 / 9.6 / 10.9 | 5.5 / 9.6 / 9.8 |
| Key to frame, 1 MB | 5.2 / 9.0 / 9.1 | 5.3 / 9.2 / 9.3 |
| Key to frame, 10 MB | 1.8 / 6.2 / 6.4 | 2.0 / 7.8 / 8.6 |
| Draw a frame while turning pages of prose, p50 | 0.67, 0.66 | 0.73, 0.69 |
| The same, every line full of inline code | 3.32, 3.34 | 3.34, 3.34 |

Turning pages of prose may cost a few hundredths of a millisecond more. Nothing else differs beyond what two runs of the same program show.

## After Phase 3.4

2026-12-28, against a build of 3.3 with the same bench, one after the other on the same Mac at 120 Hz. Milliseconds from the event to the screen, p50 / p99, 200 events each. "Long" is a 1 MB note of very long paragraphs.

| | Before | After |
| --- | --- | --- |
| Typing, 10 KB | 5.4 / 9.9 | 5.1 / 9.7 |
| Typing, 120 KB | 4.7 / 9.0 | 4.8 / 8.5 |
| Typing, 1 MB | 5.8 / 8.6 | 5.8 / 8.7 |
| Typing, 10 MB | 3.0 / 7.9 | 3.7 / 8.0 |
| Typing, long | 5.5 / 9.1 | 5.4 / 9.0 |
| Scrolling, 120 KB | 5.5 / 8.3 | 5.5 / 9.4 |
| Scrolling, 10 MB | 7.6 / 9.3 | 6.3 / 10.8 |
| Scrolling, long, middle of four runs | 6.3 / 11.0 | 6.6 / 11.4 |
| Arrow keys, 10 MB | 8.1 / 10.1 | 5.9 / 9.7 |
| Turning pages, 10 MB | 4.9 / 10.0 | 4.9 / 8.8 |
| Start, warm, median of 20, 10 KB / 10 MB | 178 / 246 | 177 / 237 |
| Memory at rest, footprint | 55 MB | 55 MB |
| CPU at rest | 0.00% | 0.00% |

No difference beyond what two runs of the same program show. The phase changed what happens, not how fast:

| | Before | After |
| --- | --- | --- |
| Key presses that differ from Apple's text view, of 363 | 96 | 0 |
| A space typed at the end of a full row | The word before it jumps to the next row | Nothing moves |
| Half-typed `#`, `-` or a fence | Text around it changes size | Text past the next blank line stays |

## After Phase 4

2026-12-28, 10,000 made-up notes, 29.4 MB, English and Vietnamese, in folders, dated over five years. Same Mac, files already in memory.

| In the running app, for each letter, until the results are ready | Median | Worst |
| --- | --- | --- |
| "never learned to swim" | 7.6 ms | 14.0 ms |
| "con thuyen giay troi" | 4.8 ms | 11.8 ms |
| "xin loi" | 11.8 ms | 14.2 ms |
| "light", in 3,543 notes | 8.7 ms | 11.5 ms |
| "e", the most there can be | 24.4 ms | |

Drawing the results isn't in these: the screen was locked, and macOS gives a locked screen no frames. The slowest single search in the core alone took 26.2 ms.

| Ways to do it, in the core | |
| --- | --- |
| Read every file for each search, on several threads | 94 ms, too slow |
| Read them once, keep them in memory | 94 ms once, in the background |
| Look for changed files again | 2.2 ms |

| Memory at rest, footprint | Before | After |
| --- | --- | --- |
| A folder of 10 notes | 38 MB | 46 MB |
| 10,000 notes | 45 MB | 96 MB |

One run each, with the screen locked, so compare them with each other and not with the figures above. **Not measured again:** start, typing and scrolling to the frame, for the same reason.

```sh
NOTANIB_HOME=$(mktemp -d) NOTANIB_BENCH_FIND="some words" target/release/notanib some-folder/note.md
cargo run --release -p notanib-core --example search -- some-folder some words
```

## Files

2026-12-28, `notanib-core` called directly from a small release program outside the repository, same Mac, internal disk, files already in memory. Median and worst, in milliseconds.

| Note | Load | Style the whole note | Safe save, flushed to disk |
| --- | --- | --- | --- |
| 10 KB | 0.02 / 0.11 | 0.05 / 0.20 | 9.9 / 23.0 |
| 128 KB | 0.11 / 0.31 | 0.85 / 1.15 | 10.0 / 14.0 |
| 1 MB | 0.60 / 1.47 | 4.1 / 6.0 | 11.0 / 13.0 |
| 10 MB | 2.9 / 4.8 | 33 / 40 | 21 / 35 |

Over 10,000 notes of about 2 KB in 50 folders: listing them takes 16 ms (22 at worst), and reading and searching them all on one thread takes 151 ms (160 at worst). A first read from disk, and other disks, will be slower and haven't been measured.

## A slow disk

2026-12-28, the real app writing in, opening, making and renaming notes, with every file operation on a note made to take one second. The longest the window was held up was 9.4 ms, and 9.2 ms on the disk as it is. This pretends: no real network folder or sleeping disk has been tried.

```sh
NOTANIB_HOME=$(mktemp -d) NOTANIB_SLOW_DISK=1000 NOTANIB_BENCH_WALK=1 target/release/notanib some-folder/note.md
```

It needs the `profiler` build and a folder of throwaway notes, and prints "main thread waits" if anything does.

Measured again after this change: warm start 176 ms, typing to frame 5.0 ms typical and 9.7 at worst (10 KB), 55 MB, no CPU at rest. The first run of a fresh copy took 278 to 509 ms just after 100 windows had been killed, so that one is not comparable.

## How

```sh
cargo build --release && cp target/release/notanib target/plain
cargo build --release --features profiler
scripts/measure.py target/plain target/release/notanib
```

It takes about a minute. Leave the windows uncovered.

- **Start** runs from spawning the process to the frame after the first, by the clock.
- **Cold** runs a copy the system has never seen, so it is checked and loaded afresh. Its libraries and fonts are already in memory. A real cold start needs a restart of the machine and hasn't been measured. An earlier round, on a busier machine, gave 234–557 ms.
- **Memory** is macOS's `footprint`, 14 s after launch with a 10 KB note. For some seconds after drawing it reads about 170 MB, because the graphics system holds more. The 100 MB goal is met only at rest.
- **CPU** is processor time used over 10 s.
- **Typing** sends keys through the app every 25 ms and times two things: handling the key, and from there until the frame is handed to the system. It leaves out the keyboard, the system's input handling and the screen, so what a person feels is longer.

## Keeping it fast

- Lay out only what is in view. Never compute a whole note's height.
- Nothing on the main thread may grow with the size of the note without a limit.
- Draw nothing when nothing changes.
- Measure before and after any change that could matter, and update this page with the date and commit.

## After Phase 5

2026-12-28, against a build of Phase 4, one after the other on the same Mac, in a window drawn off screen with the real fonts. Milliseconds to handle a key and lay out and draw the whole window, p50 / p99. This is notanib's own work, without the wait for the display, so compare the columns with each other and not with the tables above. "Dense" is 616 KB with twelve pieces of code and many other marks in every line.

| | Phase 4 | Phase 5, formatted |
| --- | --- | --- |
| Typing, 10 KB, 300 keys | 0.59 / 1.69 | 1.42 / 2.76 |
| Typing, 1 MB | 0.53 / 0.78 | 0.70 / 1.05 |
| Typing, 10 MB | 2.09 / 2.51 | 3.20 / 3.82 |
| Typing, dense | 1.89 / 2.29 | 4.29 / 5.20 |
| Turning pages, 10 KB, 100 pages | 0.70 / 1.36 | 0.95 / 2.16 |
| Turning pages, 1 MB | 1.26 / 2.48 | 1.30 / 1.93 |
| Turning pages, 10 MB, a second run | 1.28 / 1.86 | 1.40 / 2.16 |
| Turning pages, dense | 4.20 / 5.61 | 5.40 / 5.95 |
| Switching views, 10 KB / 1 MB / 10 MB / dense, p50 | | 1.79 / 2.06 / 2.15 / 4.25 |
| Most memory used, 10 KB / 10 MB | 21 MB / 136 MB | 21 MB / 155 MB |

It costs more: 0.2 to 2.4 ms for a key. The slowest key took 8.0 ms, in the 10 MB note, just inside one frame at 120 Hz. In the first run, turning pages in the 10 MB note gave 0.39 for Phase 4, which didn't repeat.

**Not measured:** start, and the time from a key to the screen itself. Both need windows in front of everything else, and the Mac was in use.

## After Phase 6

2026-12-28, against a build of Phase 5, one after the other on the same Mac, in a window of 1200 × 800 drawn off screen with the real fonts. Milliseconds to handle a key and lay out and draw the whole window, p50 / p99, as [above](#after-phase-5). The notes were written anew, with varied paragraphs, so the figures aren't comparable with the earlier tables. The page of Phase 6 also shows wider rows and larger letters.

| | Phase 5 | Phase 6 |
| --- | --- | --- |
| Typing, in a notebook of 10,000 notes | 3.06 / 3.88 | 2.53 / 2.93 |
| Moving the caret there | 3.20 / 4.41 | 2.58 / 3.25 |
| Typing, 10 KB, one note in the folder | 1.85 / 2.35 | 2.05 / 2.44 |
| Typing, 1 MB | 0.95 / 2.11 | 1.02 / 2.24 |
| Typing, 10 MB | 1.60 / 2.08 | 1.65 / 2.05 |
| Typing, dense | 2.27 / 2.82 | 1.96 / 2.55 |
| Turning pages, 10 KB | 1.82 / 5.14 | 2.01 / 4.95 |
| Turning pages, 1 MB | 3.09 / 5.02 | 3.21 / 6.65 |
| Turning pages, 10 MB | 3.07 / 4.27 | 3.17 / 4.71 |
| Turning pages, dense | 4.85 / 6.28 | 3.48 / 5.19 |
| Starting on 10,000 notes, drawing once off screen and quitting, p50 of 15 | 218 | 215 |
| Timeline to Folders with 50 folders open, 10,000 notes | | 3.53 / 5.55 |
| Most memory used, 10 KB | 24 MB | 24 MB |

It is faster where there are many notes in the list or many styles on the page, since lines that didn't change aren't shaped again. In a folder with a single note it costs up to 0.2 ms more: the window has more in it. Two runs of the same build differ by about as much.

The 1 MB, 10 MB and dense rows were taken before the wordmark was made cheaper, and weren't repeated.

**Not measured:** start as a person sees it, and the time from a key to the screen itself.

## After the animations

2026-12-29, against the build just before them, in turns on the same Mac, 12 runs of each, drawn off screen as above. Milliseconds to handle a key and draw the whole window: the middle run's p50 / p99.

| | Before | After |
| --- | --- | --- |
| Typing, 10 KB | 1.75 / 2.37 | 1.85 / 2.47 |
| Typing, 1 MB | 0.67 / 0.95 | 0.69 / 0.99 |
| Typing, 10 MB | 2.82 / 3.58 | 2.83 / 3.59 |
| Typing, dense | 2.03 / 2.75 | 1.99 / 2.65 |

A key costs up to 0.1 ms more in a short note, about 1% of a frame at 120 Hz, and the same in the others. The processor's own speed changes the figures more than that: the same build gave 0.5 to 1.9 for the 10 KB note on different runs.

Later that day everything else that jumped was given its movement. Again in turns, 8 runs each, against the build before any animation:

| | Before | After |
| --- | --- | --- |
| Typing, 10 KB | 1.80 / 2.31 | 1.98 / 2.72 |
| Typing, 1 MB | 0.80 / 1.08 | 0.81 / 1.17 |
| Typing, 10 MB | 2.52 / 3.12 | 2.54 / 3.29 |
| Typing, dense | 1.79 / 2.34 | 1.84 / 2.46 |

In a short note that is 0.2 ms more for a key, and 0.4 for the slowest in a hundred. It can be measured, but it is a fiftieth to a twentieth of a frame at 120 Hz.

**At rest** no frame is asked for. A test sets off every movement, counts frames until nothing asks for another, and fails if it goes on.

**Not measured:** movement on a real display, at 60 or 120 Hz, and the processor at rest in a real window since this change.

## After the rest of Markdown

2026-12-29, against the build just before it, in turns, 5 runs each:

| | Before | After |
| --- | --- | --- |
| Typing, 10 KB | 1.92 / 2.86 | 2.02 / 3.05 |
| Typing, 10 MB | 2.64 / 3.57 | 2.80 / 3.69 |
| Typing, dense | 2.19 / 2.85 | 1.99 / 2.57 |

Typing in a 1 MB note was measured shortly before the last change, at 0.80 before and 0.68 after. Reading a whole note again takes about a fifth to a half longer in long notes, 32 ms instead of 26 for 10 MB. It happens in the background there. **Not measured:** a note with a very long table or many large pictures.

## Markdown as plain text

2026-12-29, off screen, 300 keys, median of six runs, in milliseconds for a key and its frame, with the Markdown showing. Before is with styled text, after is with colour alone.

| Note | Before | After |
| --- | ---: | ---: |
| 10 KB | 1.75 | 1.70 |
| 1 MB | 0.66 | 0.66 |
| 10 MB | 2.75 | 2.73 |
| Marks in every word | 1.86 | 2.02 |

## After the width of the list and the whole formatting bar

2026-12-29, off screen in a window of 1200, 300 keys, median of five runs (three for 10 MB), p50 / p99 in milliseconds for a key and its frame.

| Note | Before | After |
| --- | ---: | ---: |
| 10 KB | 2.02 / 2.62 | 2.01 / 2.58 |
| 10 KB, with the formatting bar | 2.63 / 3.33 | 2.89 / 3.50 |
| 10 MB, with the bar | 2.77 / 3.42 | 2.79 / 3.46 |
| Marks in every word, with the bar | 1.97 / 2.64 | 2.07 / 2.57 |

With the bar, a window that wide now has two more things in it. Dragging the edge of the list takes 0.6 to 1.1 a step in notes from 10 KB to 10 MB, and 4.2 for the slowest.

## After our own fonts and the three views

2026-12-29, off screen in a window of 1200, 300 keys, p50 / p99 in milliseconds for a key and its frame. Median of twelve runs for 10 KB, eight for the marks and five for 10 MB.

| Note | Before | After |
| --- | ---: | ---: |
| 10 KB | 1.97 / 2.98 | 2.17 / 3.38 |
| 10 MB | 2.97 / 3.73 | 3.06 / 3.80 |
| Marks in every word | 1.94 / 2.40 | 1.96 / 2.50 |

The fifth of a millisecond is the search field and the views, which are now in every frame. The start is the same, 211 before and 209 after. The fonts add 3 MB to the program.

## After Quick Note

2026-12-29, in the real window, nobody at the Mac. Before is the build without the global shortcut and the menu bar icon. The owner agreed to both if they slow nothing down.

| | Before | After |
| --- | ---: | ---: |
| First frame, median of ten | 181 ms | 181 ms |
| Idle for 20 seconds, three times | 0, 0, 0% | 0.05, 0, 0% |
| Memory at rest (footprint) | 65 MB | 67 MB |
| The program | 17.3 MB | 17.9 MB |
| A key in 10 KB, p50 / p99, two runs | 0.35 / 2.50, 0.38 / 2.52 ms | 0.35 / 2.46, 0.35 / 1.79 ms |
| Drawing its frame | 1.84 / 2.80, 1.95 / 3.16 ms | 1.84 / 3.10, 2.06 / 3.89 ms |
| A key in 1 MB | 0.34 / 0.68, 0.34 / 0.78 ms | 0.34 / 0.84, 0.34 / 0.82 ms |

The differences between the two are no larger than between two runs of one. The icon and the shortcut are set up a quarter of a second after the first frame, so that the window doesn't wait for them.

It is on screen and has the keyboard about 60 ms after it is asked for, with the window open (63) or closed (59). The words are counted on another thread after a pause, as all the writing statistics are.

## After two pages

2026-12-29, off screen, three runs taken in turn, 400 letters in a window of 1280 × 800. Each figure is a key handled and its frame drawn, with one more drawing forced, so it is higher than in the real window.

| | p50 | p99 |
| --- | ---: | ---: |
| Before | 2.49 to 2.52 ms | 3.28 to 3.44 ms |
| After, one note open | 2.57 to 2.62 ms | 3.16 to 3.41 ms |
| After, two notes side by side | 2.97 to 3.13 ms | 3.97 to 4.10 ms |

The first build cost 0.36 ms more with one note open. Every row of the list had springs and a small book of its own, and every key draws the list. Now only the row under the pointer has them (`Few` in `ease.rs`). What is left, about 0.1 ms, is the row's own answers to dragging and the right-click.

**Not measured:** the real window, because the Mac's screen was locked. A frame at 120 Hz has 8.3 ms.

One note on both pages, formatted and as Markdown, 2026-12-30, the same way but with the Mac in use, so the runs differ a lot:

| | p50 | p99 |
| --- | ---: | ---: |
| Before, one note open | 1.02 to 1.70 ms | 2.98 to 3.37 ms |
| After, one note open | 1.09 to 1.75 ms | 3.18 to 3.76 ms |
| After, two notes | 1.28 to 2.22 ms | 3.71 to 3.99 ms |
| After, one note on both pages | 2.37 to 2.73 ms | 4.30 to 4.53 ms |

A letter is laid out on both pages, which is what the last row pays for. With one note open there is no difference that these runs can show.

## What the six features cost

2026-12-30, 10,000 made-up notes, files already in memory.

**Search through time,** with 120,000 versions of them, 81.6 MB on disk (`--example past`). The Mac was in use.

| | |
| --- | --- |
| Reading all versions, once, in the background | 1.2 s |
| Looking again when nothing changed | 14.5 ms |
| A search, p50 of the slowest of six | 11.7 ms |
| A search, the slowest | 14.3 ms |
| Writing one version, on its own thread | 5 ms, 222 at worst |

**Links,** with five in every note (`--example links`), three runs.

| | |
| --- | --- |
| Reading the notes, links and all | 84 to 89 ms |
| What links to a note | 5.5 to 6.9 ms |
| What a rename would leave wrong | 13.3 to 17.9 ms |

### PDF

2026-12-30, release build. From the text to the finished file:

| | Pages set | File written |
| --- | ---: | ---: |
| A note of 3 pages, with pictures and a table | 36 ms | 171 ms |
| 120 KB | 22 ms | 116 ms |
| 1 MB, 861 pages | 80 ms | 868 ms |

The program is 22.2 MB instead of 20.1, and 9.8 instead of 8.8 compressed.

### All six together

2026-12-30, before the first of them and after the last, in turns, off screen in a window of 1200 × 800, 300 keys. A key and its frame, p50 / p99, the median of four runs, three for 10 MB. The Mac was in use.

| | Before | After |
| --- | ---: | ---: |
| 10 KB | 3.10 / 4.06 ms | 3.12 / 4.18 ms |
| 10 KB, with the outline open | | 3.30 / 4.82 ms |
| 1 MB | 1.04 / 1.52 ms | 1.01 / 1.49 ms |
| 10 MB | 2.91 / 3.58 ms | 2.95 / 3.51 ms |
| Starting, drawing once and quitting, p50 of 15, twice | 211, 209 ms | 211, 211 ms |

**Not measured:** the real window, since that takes the keyboard from whoever is at the Mac.

## After several folders

Measured 2026-12-30 off screen, before and after, with a note of 10 KB among 500, typing 300 keys, four times each, with Folders shown and with Timeline. A key took 3.1 ms before and 3.2 ms after at the middle, and 4.1 to 5.1 ms against 4.6 to 5.1 ms at the slowest hundredth. The goal is under 16 ms.

## After the audit

2026-12-30, on macOS 27.2.1, off screen with the Mac's own letters, the two versions one after the other. The main thread's part of a key and its frame, at the middle.

| | Before | After |
| --- | ---: | ---: |
| *Show Folder or Tag*, 10,000 notes in 50 folders | 60 ms | 5.7 ms |
| The same in 500 folders | 539 ms | 8.3 ms |
| A key with the Find bar open, 100 KB, 2,765 places | 2.3 ms | 1.4 ms |
| 500 KB, 13,825 places | 10.1 ms | 0.4 ms |
| 500 KB with marks, 34,482 places | 27.2 ms | 0.8 ms |
| 10 MB with marks, when the search is done | 74 ms | nothing |
| A frame with three pictures that aren't there, on a disk that takes 50 ms to answer | 1,010 ms | 0.2 ms |
| Opening with three folders and twenty tabs, on a disk that takes a second to answer | 23.2 s | 0.6 s |

Between 128 and 512 KB a new find is marked a moment after the key and not with it, as in larger notes before. On an ordinary disk the questions at the start take 0.5 ms. The slow disk is pretended: no real drive that doesn't answer was tried.
