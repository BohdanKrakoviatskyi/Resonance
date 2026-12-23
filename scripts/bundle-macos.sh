#!/bin/bash
# Builds "target/Resonance GPUI.app". Usage: scripts/bundle-macos.sh [debug|release]
set -euo pipefail
cd "$(dirname "$0")/.."
profile="${1:-release}"
if [ "$profile" = release ]; then cargo build --release; else cargo build; fi

app="target/Resonance GPUI.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "target/$profile/resonance" "$app/Contents/MacOS/resonance"

icons="$(mktemp -d)/resonance.iconset"
mkdir -p "$icons"
for size in 16 32 128 256 512; do
  sips -z $size $size scripts/app-icon.png --out "$icons/icon_${size}x${size}.png" >/dev/null
  double=$((size * 2))
  sips -z $double $double scripts/app-icon.png --out "$icons/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$icons" -o "$app/Contents/Resources/resonance.icns"

version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
cat > "$app/Contents/Info.plist" <<P
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>Resonance GPUI</string>
  <key>CFBundleDisplayName</key><string>Resonance GPUI</string>
  <key>CFBundleIdentifier</key><string>local.resonance.gpui</string>
  <key>CFBundleExecutable</key><string>resonance</string>
  <key>CFBundleIconFile</key><string>resonance</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>LSMinimumSystemVersion</key><string>12.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict></plist>
P
codesign --force --sign - "$app"
echo "$app"
