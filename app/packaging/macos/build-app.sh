#!/bin/sh
# Build build/Berang.app from the GPUI app, with Sparkle embedded, and sign it as mac/build-app.sh signs the Swift app.
# It takes the Swift app's Info.plist, so the bundle ID, SUFeedURL, and SUPublicEDKey stay the same, and an installed
# Berang updates to this build through the same feed.
# Signs with SIGN_IDENTITY if set, else the Berang certificate that releases use, else a Developer ID, else an
# Apple Development certificate, else ad hoc. VERSION, if set, becomes the app's version.
# BINARY=path uses a binary that is already built, instead of running `cargo build --release`.
# Testing an update without touching the installed Berang's settings: TEST_BUNDLE_ID, TEST_FEED_URL, and
# TEST_PUBLIC_ED_KEY replace the Info.plist's bundle ID, feed, and update key. A release leaves them unset.
# ONNX Runtime, which Kitten and Pocket load, goes in Contents/Frameworks beside Sparkle (core/fetch-onnx-runtime.sh).
# The app finds it there when ORT_DYLIB_PATH is unset.
set -e
cd "$(dirname "$0")"
root=$(cd ../../.. && pwd)
mac=$root/mac/App

if [ -z "${BINARY:-}" ]; then
  # Match the Swift package's minimum macOS version when building C dependencies.
  export MACOSX_DEPLOYMENT_TARGET=${MACOSX_DEPLOYMENT_TARGET:-15.0}
  (cd "$root/app" && cargo build --locked --release)
  BINARY=$(cd "$root/app" && cargo metadata --locked --no-deps --format-version 1 | jq -r '.target_directory')/release/berang-app
fi
[ -f "$BINARY" ] || { echo "no binary at $BINARY" >&2; exit 1; }

# The release workflow downloads this same tarball, with the same checksum, for generate_appcast, and
# mac/Package.swift pins the same version.
sparkle_version=2.10.1
sparkle_sha=1a856d2a9edb8e628de88121d7be04cf0e2167f8641650b78fca00b14244cf27
cache=build/sparkle
mkdir -p "$cache"
tarball=$cache/Sparkle-$sparkle_version.tar.xz
verify() {
  printf '%s  %s\n' "$sparkle_sha" "$1" | shasum -a 256 -c >/dev/null
}
if [ ! -f "$tarball" ] || ! verify "$tarball"; then
  curl -fsSL --retry 3 -o "$cache/download.tar.xz" \
    "https://github.com/sparkle-project/Sparkle/releases/download/$sparkle_version/Sparkle-$sparkle_version.tar.xz"
  verify "$cache/download.tar.xz"
  mv "$cache/download.tar.xz" "$tarball"
fi
rm -rf "$cache/extracted"
mkdir "$cache/extracted"
tar -xf "$tarball" -C "$cache/extracted" ./Sparkle.framework

app=build/Berang.app
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$app/Contents/Frameworks"
cp "$mac/Info.plist" "$app/Contents/"
plist=$app/Contents/Info.plist
# Open With and a double-click in Finder offer Berang only for the types this lists (PDF, EPUB, images, plain text),
# and the app handles them in main.rs with on_open_urls.
/usr/libexec/PlistBuddy -c "Print :CFBundleDocumentTypes:0:LSItemContentTypes" "$plist" >/dev/null ||
  { echo "Info.plist declares no document types, so Finder can't open files with Berang" >&2; exit 1; }
if [ -n "${VERSION:-}" ]; then
  /usr/libexec/PlistBuddy -c "Set :CFBundleShortVersionString $VERSION" \
    -c "Set :CFBundleVersion $(git rev-list --count HEAD)" "$plist"
fi
[ -z "${TEST_BUNDLE_ID:-}" ] || /usr/libexec/PlistBuddy -c "Set :CFBundleIdentifier $TEST_BUNDLE_ID" "$plist"
[ -z "${TEST_FEED_URL:-}" ] || /usr/libexec/PlistBuddy -c "Set :SUFeedURL $TEST_FEED_URL" "$plist"
[ -z "${TEST_PUBLIC_ED_KEY:-}" ] || /usr/libexec/PlistBuddy -c "Set :SUPublicEDKey $TEST_PUBLIC_ED_KEY" "$plist"
cp "$BINARY" "$app/Contents/MacOS/Berang"
strip -S -x "$app/Contents/MacOS/Berang"
cp "$mac/Brand/AppIcon.icns" "$app/Contents/Resources/"

# Sparkle, which updates the app. Berang isn't sandboxed, so it needs none of Sparkle's XPC services. The app loads
# the framework by its path in Contents/Frameworks when it starts.
sparkle=$app/Contents/Frameworks/Sparkle.framework
ditto "$cache/extracted/Sparkle.framework" "$sparkle"
rm -rf "$sparkle/XPCServices" "$sparkle/Versions/B/XPCServices"
"$root/core/fetch-onnx-runtime.sh" "$app/Contents/Frameworks"
onnx=$app/Contents/Frameworks/libonnxruntime.dylib
mv "$app/Contents/Frameworks/"ONNX-Runtime-*.txt "$app/Contents/Resources/"

identities=$(security find-identity -v -p codesigning)
# The Berang certificate is self-signed, so macOS lists it as not trusted, which codesign accepts.
berang=$(security find-identity -p codesigning | grep -m1 -o '"Berang"' | tr -d '"' || true)
identity=${SIGN_IDENTITY:-$berang}
identity=${identity:-$(echo "$identities" | grep -m1 -o '"Developer ID Application: [^"]*"' | tr -d '"')}
identity=${identity:-$(echo "$identities" | grep -m1 -o '"Apple Development: [^"]*"' | tr -d '"')}
identity=${identity:--}
case $identity in
  "Developer ID"*) timestamp=--timestamp ;;
  *) timestamp=--timestamp=none ;;
esac
# Sparkle's helpers first, then Sparkle, then the app, as Sparkle's documentation does it, without --deep.
for part in "$sparkle/Versions/B/Autoupdate" "$sparkle/Versions/B/Updater.app" "$sparkle" "$onnx"; do
  codesign --force --options runtime $timestamp --sign "$identity" "$part"
done
# Library validation loads only frameworks from the app's own Apple team. The Berang certificate has no team, so
# it would refuse Sparkle, signed by the same certificate.
codesign --force --options runtime $timestamp --entitlements "$mac/Berang.entitlements" --sign "$identity" "$app"
codesign --verify --strict "$app"
codesign --verify --strict "$onnx"
echo "$app signed by $identity"
