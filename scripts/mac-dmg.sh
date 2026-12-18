#!/usr/bin/env bash
# Puts Soundcrate.app from scripts/mac-app.sh in a disk image (DMG) with the usual
# "drag to Applications" window.
# Needs dmgbuild (pip install dmgbuild); without it the DMG has no window layout.
# Usage: scripts/mac-dmg.sh OUT_DIR   (the folder that holds Soundcrate.app)
set -euo pipefail
out="${1:-build}"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
app="$out/Soundcrate.app"
dmg="$out/Soundcrate-$version-mac-apple-silicon.dmg"
[ -d "$app" ] || { echo "$app is missing; run scripts/mac-app.sh first"; exit 1; }
rm -f "$dmg"

# One TIFF with both sizes, so the window is sharp on Retina screens.
background="$out/dmg-background.tiff"
tiffutil -cathidpicheck packaging/macos/dmg-background.png packaging/macos/dmg-background@2x.png \
  -out "$background"

if command -v dmgbuild >/dev/null; then
  dmgbuild -s packaging/macos/dmg-settings.py \
    -D app="$app" -D background="$background" -D icon=assets/icons/soundcrate.icns \
    "Soundcrate" "$dmg"
else
  echo "dmgbuild missing, plain disk image instead"
  hdiutil create -volname Soundcrate -srcfolder "$app" -ov -format UDZO "$dmg"
fi
hdiutil verify "$dmg"
echo "Built $dmg"
