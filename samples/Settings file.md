# Where things are kept

The application stores its settings in `settings.toml` and automatically saves each Markdown document. Your notes stay in the folder you chose. Delete `state.toml` and only the window's place is forgotten.

Run `notanib ~/Notes/Journal.md` to open one note, or set `NOTANIB_HOME` first to keep everything in one folder. A longer call, such as `cargo test --workspace --all-features -- --include-ignored`, has to wrap somewhere.

In Vietnamese: gõ `Quyển_Một.md` rồi nhấn phím `Enter`; ghi chú tên `Buổi sáng.md` sẽ mở ra. **Bold with `code` inside**, *italic with `code` inside*, and a link to [the `gpui` crate](https://crates.io/crates/gpui).

## The `line-height` setting

```toml
font-family = "Georgia"
font-size = 18
# A comment that is long enough to reach past the edge of the column and wrap onto a second row
line-height = 1.6
```

1. Open `settings.toml`.
2. Change `font-size`, save, and come back to the window. The new size applies at once, and nothing else in the list moves, even when the item needs a second row.
3. That is all.

- [x] `parse()` returns a `Result`
- [ ] say so when it fails
