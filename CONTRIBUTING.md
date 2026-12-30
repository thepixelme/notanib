# Contributing

Thank you for helping. notanib is small on purpose, so for anything beyond a fix, open an issue before writing the code. [The roadmap](docs/ROADMAP.md) says what is planned and what isn't.

## Setting up

Install Rust 1.101 or later. `rustup` picks the rest up.

- **macOS:** Xcode.
- **Windows and Linux:** not tried yet. GPUI needs the Windows SDK there, or the Wayland, X11 and font development packages on Linux. If you get it running, please send what you had to install.

```sh
NOTANIB_HOME=/tmp/notanib cargo run -- path/to/sample/notes
```

`NOTANIB_HOME` keeps your real settings and state out of it. `RUST_LOG=info` prints more.

## Sending a change

1. Keep it to one thing.
2. Add a test. For a bug, one that fails without the fix.
3. Run `cargo fmt --check`, `cargo clippy --all-targets --all-features` and `cargo test`. If you touch saving, also `cargo test -- --include-ignored`, which fills a small disk image (macOS).
4. Try it in the app, and say which system you tried it on.
5. Update the doc it affects. Use a conventional commit message, such as `fix: keep the caret in view after paste`.

If it could affect speed, measure before and after ([how](docs/PERFORMANCE.md)). A new dependency needs a reason and an entry in [DEPENDENCIES](docs/DEPENDENCIES.md).

Don't bring in code, designs or assets from other editors. Contributions are under [GPL-3.0-or-later](LICENSE), as notanib is.
