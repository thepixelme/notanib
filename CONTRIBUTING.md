# Contributing

Thank you for helping. notanib is small on purpose, so for anything beyond a fix, open an issue before writing the code. [The roadmap](docs/ROADMAP.md) says what is planned and what isn't.

## Setting up

Install Rust 1.101 or later. `rustup` picks the rest up.

- **macOS:** Xcode.
- **Windows:** the Windows SDK, and Git for Windows, whose Git Bash runs the scripts.
- **Linux:** not ready. It builds with the Wayland, X11 and font development packages, but was only started there, and nothing checks it.

```sh
NOTANIB_HOME=/tmp/notanib cargo run -- path/to/sample/notes
```

`NOTANIB_HOME` keeps your real settings and state out of it. `RUST_LOG=info` prints more.

## Sending a change

1. Fork notanib on GitHub, and make a branch there.
2. Keep it to one thing.
3. Add a test. For a bug, one that fails without the fix.
4. Run `scripts/check.sh`. It does every check there is and says what it skipped. On Windows, run it in Git Bash.
5. Try it in the app, and say which system you tried it on.
6. Update the doc it affects. Use a conventional commit message, such as `fix: keep the caret in view after paste`.
7. Open a pull request.

If it could affect speed, measure before and after ([how](docs/PERFORMANCE.md)). A new dependency needs a reason and an entry in [DEPENDENCIES](docs/DEPENDENCIES.md).

Don't bring in code, designs or assets from other editors. Contributions are under [GPL-3.0-or-later](LICENSE), as notanib is. There is no agreement to sign.

A commit shows your email address to everyone. GitHub can give you [a private one](https://docs.github.com/en/account-and-profile/setting-up-and-managing-your-personal-account-on-github/managing-email-preferences/setting-your-commit-email-address).

## What happens then

- Someone reads your change before GitHub runs anything for it. That is why the checks wait at first, and again after each new commit.
- The checks run on a Mac and on Windows while the pull request is open: formatting, the code, all tests, the build and the licences of what it uses. A change to text alone gets a short one.
- *Checks passed* has to be green, and your branch up to date with `main`, before it can be merged. If it isn't, the log says which command failed, and `scripts/check.sh` runs the same one for you.
- Nobody pushes to `main`, the maintainer included. Everything goes through a pull request, and the maintainer merges it. Not every change is taken, however good it is: notanib leaves [a lot out](docs/VISION.md#what-we-leave-out) on purpose.

Found a way to harm someone through notanib? Don't open an issue: [SECURITY](SECURITY.md). Be kind to each other: [how](CODE_OF_CONDUCT.md).
