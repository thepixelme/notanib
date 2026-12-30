# Vision

Why notanib exists and what it should be. It changes rarely. How it looks is in [DESIGN.md](DESIGN.md); what happens next is in [PLAN.md](PLAN.md).

> Build a writing instrument that people look forward to using.
> The performance of a modern native Rust application.
> The permanence of plain Markdown files.
> The pleasure of writing with a fine fountain pen.
> The software should be exceptionally fast. The experience should invite you to slow down.

## The name

*Nota* is Italian for note. A *nib* is the point of a pen, where ink meets paper. Read together, notanib also says "not a nib", which is true: it is software. Always lowercase.

## The pen

notanib comes from someone who writes with fountain pens. A good one is a plain object made with great care. It starts at the first touch, asks for no pressure, and after a minute you stop noticing it. People keep one for decades.

That is the quality we are after. It is a standard, not a style. There is no gold, leather, paper grain or drawing of a pen in notanib, and no pen, ink or paper maker's name or design.

| In the pen | In notanib |
| --- | --- |
| The nib: it responds at once and goes where you mean | Speed, and exact editing |
| The ink: colour with depth, easy to read | A dark text colour with a little colour in it, brown in the default theme, and one accent |
| The paper: it takes the ink and stays out of the way | Type, line length, spacing and a calm surface |
| The body: balanced in the hand | Layout, native behaviour, and every state finished, including the empty and the broken ones |
| The making: the parts you never see are finished too | Tests, careful file handling, honest measurements |
| The notebook: it is yours and it lasts | Plain files in a folder you chose |

## How it should feel

Quiet, precise, effortless, dependable. Personal, because the words and the files are yours. Timeless, because nothing in it follows a fashion.

You open it and the page is there. You write for three hours and remember the writing, not the program. You close it without wondering whether it saved.

Luxury here means that the ordinary things are done properly. It never means more things.

## Principles

1. **Never lose a word.** Trust comes before every feature.
2. **The files belong to the writer.** Plain Markdown, in ordinary folders, readable by anything, changed only where the writer changed them.
3. **Respond at once.** A delay you can feel is a defect.
4. **The text comes first.** Everything else on the screen has to justify being there.
5. **Belong on the machine.** Follow each system's keys, menus and habits.
6. **Work for every writer.** All languages, any input method, the keyboard alone, a screen reader.
7. **Say what is true.** In the interface, the docs and the numbers.

## Before adding anything

1. Does it improve writing, reading, finding or protecting notes?
2. Does it make notanib more pleasant to use?
3. Can it be done without slowing anything down?
4. Do the files stay plain Markdown that the writer owns?
5. Is it worth the complexity it brings?
6. Does the interface stay quiet and easy to understand?

A "no" to any of these means not adding it, or finding a better way.

## Who it is for

People who write a lot and care how it feels: writers, students, researchers, developers, people who keep a journal. Someone who has never heard of Markdown should be able to open it and write. Someone who knows it well should find nothing in the way.

It is not for teams editing together, or for running a project or a database out of notes.

## What makes it different

Many apps have one or two of these. notanib is an attempt at all of them together: native and fast, free and open source, plain files with no library of its own, first-class Vietnamese and other scripts, and care over type and detail that is usually found in paid apps.

## What quality means

- It does what the writer expects, including when the disk is full or the file has changed.
- It meets its [performance goals](PERFORMANCE.md), measured on real machines.
- It is comfortable after hours, not just impressive in a minute.
- No state is unfinished.
- Claims about it can be checked.

## Where it is going

Version 1.0 is ready when a person can install it easily, open a folder they already have, start writing at once, enjoy it for hours, find any note quickly, close it with confidence, and open the same notes in another editor with nothing lost. All of it works offline, to the same standard on every platform we support. The steps are in the [roadmap](ROADMAP.md).

After that it should stay small, stay fast, and still open the first note anyone wrote in it.

## What we leave out

AI assistants, cloud sync, accounts, social features, collaboration, plugin marketplaces, graph views, elaborate knowledge management, endless customisation, mobile apps, telemetry, and formats of our own. Some of these are good ideas for other programs. Here each would cost quiet, speed or ownership. Notes are plain files, so any sync service already works with them.
