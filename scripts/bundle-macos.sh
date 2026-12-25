#!/usr/bin/env bash
# Builds target/release/eay-notch.app. Signs ad hoc unless SIGN_IDENTITY names a
# "Developer ID Application" certificate, which notarization needs.
set -euo pipefail
cd "$(dirname "$0")/.."

export MACOSX_DEPLOYMENT_TARGET=13.0
cargo build --release --locked
version=$(cargo pkgid | sed 's/.*[#@]//')
app=target/release/eay-notch.app

rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp target/release/eay-notch "$app/Contents/MacOS/"
cp assets/eay-notch.icns LICENSE "$app/Contents/Resources/"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleExecutable</key><string>eay-notch</string>
  <key>CFBundleIdentifier</key><string>com.eaycorp.eay-notch</string>
  <key>CFBundleName</key><string>eay-notch</string>
  <key>CFBundleDisplayName</key><string>eay-notch</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleIconFile</key><string>eay-notch</string>
  <key>CFBundleShortVersionString</key><string>${version}</string>
  <key>CFBundleVersion</key><string>${version%%-*}</string>
  <key>LSMinimumSystemVersion</key><string>${MACOSX_DEPLOYMENT_TARGET}</string>
  <key>LSUIElement</key><true/>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSAppleEventsUsageDescription</key><string>eay-notch shows and controls the song in Spotify or Music, and asks System Events to lock the screen or switch dark mode.</string>
</dict>
</plist>
PLIST

identity="${SIGN_IDENTITY:--}"
sign=(--force --options runtime --entitlements packaging/macos/entitlements.plist --sign "$identity")
[ "$identity" = "-" ] || sign+=(--timestamp)
codesign "${sign[@]}" "$app"
codesign --verify --strict "$app"
echo "$app"
