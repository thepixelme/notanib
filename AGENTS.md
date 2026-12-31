# AGENTS

Instructions for coding agents. People should start with [CONTRIBUTING.md](CONTRIBUTING.md).

Read [MEMORY.md](MEMORY.md) first: it says where the work stands. Then the doc for what you are changing: [ARCHITECTURE](docs/ARCHITECTURE.md), [EDITOR](docs/EDITOR.md), [PERFORMANCE](docs/PERFORMANCE.md), [DEPENDENCIES](docs/DEPENDENCIES.md).

Before any significant product or interface decision, read [VISION](docs/VISION.md) and [DESIGN](docs/DESIGN.md). Values marked "proposed" in DESIGN are not decisions yet. Work only on the current phase in [PLAN](docs/PLAN.md).

## What must stay true

1. The name is **notanib**, lowercase, everywhere.
2. Markdown files are the source of truth. Never lose or silently change what someone wrote: no overwriting an outside change, no reformatting, no normalising line endings or accents.
3. `notanib-core` never depends on GPUI. Text, Markdown and file logic goes there, with tests.
4. No WebView, JavaScript runtime, server, account, telemetry or network use.
5. Ideas come from other apps. Code, designs and assets do not.
6. Ask the owner before changing the stack, the licence, the scope or what the product is. Decide the rest and record why in MEMORY.md. The same goes for a decision there that says *the owner*.

## Before a commit

```sh
scripts/check.sh
```

It runs every check on this computer, says what it skipped, and never pushes. Look through `git status --ignored` as well: a file git ignores could make the checks pass here only.

- One coherent change per commit, with a conventional message: `feat`, `fix`, `docs`, `test`, `refactor`, `perf`, `chore`.
- A bug gets a test that failed before the fix.
- Never say something passed, was measured or works on a platform unless you ran it there. Write down what you didn't check.
- Never commit secrets, private notes, anyone's email address or anything from someone's own notes folder. Write decisions down in your own words, not as quotes of what somebody said.
- Never push to `main` and never merge. Work on a branch and open a pull request: [how](CONTRIBUTING.md#sending-a-change). The maintainer merges. Never change GitHub's settings.

## Working on it

- Run the app with `NOTANIB_HOME` set to a scratch folder, on sample notes.
- Tests drive the real views without a window (`crates/app/src/editor/tests.rs`, `workspace_tests.rs`). They miss what depends on real frames and events, so also try the app by hand.
- Keep offsets in UTF-8 bytes. UTF-16 stays inside `editor/input.rs`.
- Offsets worked out from the last drawn frame may be stale. Snap them to the text before use.
- `unsafe` is denied. If something truly needs it, allow it on that item and explain why it is sound.
- A new dependency needs an entry in docs/DEPENDENCIES.md.
- Upgrade `gpui` and `gpui_platform` together, on their own, and rerun the hand checks in docs/PLAN.md.

## Writing

Plain, short sentences in docs, comments and the interface. Comments say why. Update the doc in the same commit as the change. Durable decisions and surprises go in MEMORY.md, dated.
