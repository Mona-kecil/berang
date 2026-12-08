#!/bin/sh
# Check that a built Berang.app is one that today's Swift installs may update to: the same signing identity, so macOS
# keeps the Accessibility and Screen Recording permissions (they follow the designated requirement), the same
# Info.plist apart from the version, the same entitlements, and everything the app loads at run time inside the bundle.
# usage: check-bundle.sh path/to/Berang.app [bundle ID, if it is a test build]
set -eu
app=${1:?usage: check-bundle.sh Berang.app [bundle ID]}
id=${2:-io.github.mona-kecil.berang}
root=$(cd "$(dirname "$0")/../../.." && pwd)
swift=$root/mac/App

# The Berang certificate's leaf hash, in the designated requirement of every release so far (0.1.15 included). A
# different certificate would make macOS ask for each permission again.
leaf=88d75215f34036c49cd26eded6b5806d782ef039
want="designated => identifier \"$id\" and certificate leaf = H\"$leaf\""
got=$(codesign -d -r- "$app" 2>&1 | grep '^designated' || true)
[ "$got" = "$want" ] || { printf 'designated requirement\n  wanted %s\n  got    %s\n' "$want" "$got" >&2; exit 1; }

codesign --verify --deep --strict "$app"
flags=$(codesign -d --verbose=2 "$app" 2>&1 | sed -n 's/^CodeDirectory .*flags=0x[0-9a-f]*(\(.*\)).*/\1/p')
[ "$flags" = runtime ] || { echo "the app isn't signed with the hardened runtime ($flags)" >&2; exit 1; }

# Info.plist: the keys of the Swift app's, and its values, except the version and what a test build overrides.
plist() { plutil -convert json -o - "$1" | jq -S "del(.CFBundleShortVersionString, .CFBundleVersion, .CFBundleIdentifier, .SUFeedURL, .SUPublicEDKey)"; }
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
plist "$swift/Info.plist" > "$scratch/swift.json"
plist "$app/Contents/Info.plist" > "$scratch/app.json"
diff "$scratch/swift.json" "$scratch/app.json" >&2 || { echo "Info.plist differs from mac/App/Info.plist" >&2; exit 1; }
[ "$(plutil -extract CFBundleIdentifier raw "$app/Contents/Info.plist")" = "$id" ] || { echo "wrong bundle ID" >&2; exit 1; }

entitlements() { jq -S . ; }
[ "$(codesign -d --entitlements - --xml "$app" 2>/dev/null | plutil -convert json -o - - | entitlements)" = \
  "$(plutil -convert json -o - "$swift/Berang.entitlements" | entitlements)" ] ||
  { echo "the entitlements differ from mac/App/Berang.entitlements" >&2; exit 1; }

# What the app loads at run time: Sparkle for updates, ONNX Runtime for Kitten and Pocket, both signed with the app's
# identity. The app starts Sparkle by its path in Frameworks and finds ONNX Runtime there.
for part in Contents/Frameworks/Sparkle.framework Contents/Frameworks/libonnxruntime.dylib; do
  [ -e "$app/$part" ] || { echo "$part is missing" >&2; exit 1; }
  codesign --verify --strict "$app/$part"
done
[ -z "$(find "$app/Contents/Frameworks/Sparkle.framework" -name XPCServices)" ] || { echo "Sparkle's XPC services are bundled" >&2; exit 1; }
[ "$(lipo -archs "$app/Contents/MacOS/Berang")" = arm64 ] || { echo "the program isn't arm64 only, which the feed's hardware requirement says" >&2; exit 1; }
# Nothing is linked from outside the system and the bundle.
outside=$(otool -L "$app/Contents/MacOS/Berang" | tail -n +2 | awk '{print $1}' | grep -v '^/usr/lib/\|^/System/\|^@rpath/\|^@executable_path/' || true)
[ -z "$outside" ] || { printf 'the program links libraries from outside the app:\n%s\n' "$outside" >&2; exit 1; }
echo "$app: the designated requirement, Info.plist, entitlements, and bundled libraries match the Swift app's"
