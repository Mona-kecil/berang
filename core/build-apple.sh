#!/bin/sh
# Build the Rust core for the Mac app: the static library for Apple silicon, its Swift bindings, and the
# XCFramework that mac/Package.swift links. Everything lands in mac/Generated, which git ignores. Run it before
# `swift test` or `xcodebuild`; mac/build-app.sh does. Berang is arm64 only.
set -e
core=$(cd "$(dirname "$0")" && pwd)
out=$core/../mac/Generated
target=aarch64-apple-darwin
# Match the Swift package's minimum macOS version when building the core's C dependencies.
export MACOSX_DEPLOYMENT_TARGET=${MACOSX_DEPLOYMENT_TARGET:-15.0}
cd "$core"

# rustup doesn't install the toolchain that rust-toolchain.toml names on its own.
cargo --version > /dev/null 2>&1 || rustup toolchain install

cargo build --release --package berang-ffi --target $target
lib=target/$target/release/libberang_core.a

stage=$out.new
rm -rf "$stage"
mkdir -p "$stage/BerangCore" "$stage/headers/berang_coreFFI"
cargo run --quiet --package berang-ffi --no-default-features --features bindgen --bin uniffi-bindgen -- \
  generate --no-format --language swift --out-dir "$stage/headers/berang_coreFFI" "$lib"
mv "$stage/headers/berang_coreFFI/berang_core.swift" "$stage/BerangCore/"
# Namespace the module map because Xcode copies XCFramework headers into a shared directory.
mv "$stage/headers/berang_coreFFI/berang_coreFFI.modulemap" "$stage/headers/berang_coreFFI/module.modulemap"
xcodebuild -create-xcframework -library "$lib" -headers "$stage/headers" -output "$stage/BerangCoreFFI.xcframework" > /dev/null
rm -rf "$stage/headers"

# Swap the new build in only if it differs, so an unchanged core doesn't make Swift rebuild.
if diff -rq "$out" "$stage" > /dev/null 2>&1; then
  rm -rf "$stage"
else
  rm -rf "$out"
  mv "$stage" "$out"
fi
