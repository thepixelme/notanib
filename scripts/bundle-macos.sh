#!/bin/sh
# Builds dist/notanib.app and a zip of it. Signed only for this Mac: giving it
# to other people needs a Developer ID and notarization.
set -eu
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
cargo build --release --locked
app=dist/notanib.app
rm -rf "$app" dist/notanib.zip
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp target/release/notanib "$app/Contents/MacOS/"
cp LICENSE "$app/Contents/Resources/"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleExecutable</key><string>notanib</string>
  <key>CFBundleIdentifier</key><string>com.notanib.notanib</string>
  <key>CFBundleName</key><string>notanib</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.productivity</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
codesign --force --sign - "$app"
ditto -c -k --keepParent "$app" dist/notanib.zip
du -sh "$app" dist/notanib.zip
