#!/bin/bash
# Wraps the debug or release binary as target/BerangSpike.app so `open` can start it as a
# background app, which is how AGENTS.md says to test. The bundle ID differs from Berang's,
# so the spike never touches the installed app's settings.
set -euo pipefail
cd "$(dirname "$0")"
profile="${1:-debug}"
app="target/BerangSpike.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS"
cp "target/$profile/gpui-windows" "$app/Contents/MacOS/gpui-windows"
cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleExecutable</key><string>gpui-windows</string>
  <key>CFBundleIdentifier</key><string>dev.berang.gpui-spike</string>
  <key>CFBundleName</key><string>BerangSpike</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>LSUIElement</key><true/>
  <key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
codesign --force --sign - "$app" >/dev/null 2>&1 || true
echo "$app"
