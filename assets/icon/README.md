# The app's icon

A nib cut out of the ribbon. The owner chose the drawing and the ribbon's width on 2026-12-28. Use the files as they are: don't redraw, resize or recolour them.

- `notanib-logo.svg` is the master drawing.
- `notanib.xcassets` holds the ten Mac sizes. Those of 16 to 128 pixels are drawn on their own to stay sharp, so never make them from the large one. `scripts/bundle-macos.sh` puts them in the app.
- `notanib.icns` holds the same pictures for programs that read only that. To make it again, copy the PNGs into a folder named `notanib.iconset` and run `iconutil -c icns notanib.iconset -o notanib.icns`.
- `notanib-full.svg` and `notanib-full-1024.png` are square, for stores that round the corners themselves.
- `make.py` writes the drawings.
- On Windows `crates/app/build.rs` puts the Mac pictures of 16 to 256 pixels into the program as they are.

Why not the `.icns` alone: `iconutil` changes the see-through pixels at the edge of the two smallest pictures, and macOS 27 then puts a grey plate behind them on screens that aren't Retina.
