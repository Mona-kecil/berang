#!/bin/sh
# Extract the official ONNX Runtime arm64 library and its notices from Microsoft's wheel.
set -eu
dest=${1:?usage: fetch-onnx-runtime.sh DESTINATION}
core=$(cd "$(dirname "$0")" && pwd)
version=1.32.0
sha=d52510bbbcc880c13b826f7d75cdf33ac5cf0bb864d960000fc29ce73f0cb83e
url=https://files.pythonhosted.org/packages/6f/a4/480cd367bc135dd9951c89d461cc6af6be9302cd2ce91e231f6cb0e7ee1b/onnxruntime-1.32.0-cp312-cp312-macosx_14_0_arm64.whl
cache=$core/target/onnxruntime
mkdir -p "$cache"
wheel=$cache/$version.whl
stage=$(mktemp -d "$cache/.extract.XXXXXX")
trap 'rm -rf "$stage"' EXIT
verify() {
  printf '%s  %s\n' "$sha" "$1" | shasum -a 256 -c >/dev/null
}
if [ ! -f "$wheel" ] || ! verify "$wheel"; then
  curl -fsSL --retry 3 "$url" -o "$stage/download.whl"
  verify "$stage/download.whl"
  mv "$stage/download.whl" "$wheel"
fi

mkdir -p "$dest"
unzip -p "$wheel" "onnxruntime/capi/libonnxruntime.$version.dylib" > "$stage/libonnxruntime.dylib"
unzip -p "$wheel" onnxruntime/LICENSE > "$stage/ONNX-Runtime-LICENSE.txt"
unzip -p "$wheel" onnxruntime/ThirdPartyNotices.txt > "$stage/ONNX-Runtime-ThirdPartyNotices.txt"
mv "$stage"/libonnxruntime.dylib "$stage"/*.txt "$dest/"
