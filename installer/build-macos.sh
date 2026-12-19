#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
cargo test --release
cargo build --release
mkdir -p dist/Nightwell-Installer.app/Contents/MacOS
cp target/release/nightwell-installer dist/Nightwell-Installer.app/Contents/MacOS/Nightwell-Installer
cat >dist/Nightwell-Installer.app/Contents/Info.plist <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>Nightwell-Installer</string>
<key>CFBundleIdentifier</key><string>fun.nightwell.installer</string>
<key>CFBundleName</key><string>Nightwell Installer</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleVersion</key><string>1</string>
<key>CFBundleShortVersionString</key><string>0.1.0</string>
</dict></plist>
PLIST
if [ -f Nightwell-Music.ipa ]; then cp Nightwell-Music.ipa dist/Nightwell-Installer.app/Contents/MacOS/; fi
codesign --force --sign - dist/Nightwell-Installer.app
echo "Ready: dist/Nightwell-Installer.app"
