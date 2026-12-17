#!/usr/bin/env bash
# Builds a universal Soundcrate.app for testing, signed ad hoc only.
# Usage: scripts/mac-app.sh OUT_DIR
set -euo pipefail
out="${1:-build}"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
for target in aarch64-apple-darwin x86_64-apple-darwin; do
  rustup target add "$target" >/dev/null
  cargo build --release --locked -p soundcrate-desktop --target "$target"
done
app="$out/Soundcrate.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS"
lipo -create -output "$app/Contents/MacOS/soundcrate-desktop" \
  target/aarch64-apple-darwin/release/soundcrate-desktop \
  target/x86_64-apple-darwin/release/soundcrate-desktop
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Soundcrate</string>
  <key>CFBundleDisplayName</key><string>Soundcrate</string>
  <key>CFBundleIdentifier</key><string>io.github.muchhugo.Soundcrate</string>
  <key>CFBundleExecutable</key><string>soundcrate-desktop</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>${version}</string>
  <key>CFBundleVersion</key><string>1</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>LSApplicationCategoryType</key><string>public.app-category.music</string>
</dict>
</plist>
PLIST
codesign --force --sign - "$app"
lipo -info "$app/Contents/MacOS/soundcrate-desktop"
