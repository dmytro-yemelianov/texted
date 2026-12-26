#!/bin/bash
# Builds the editor for the device or simulator Xcode asks for.
set -euo pipefail
case "$PLATFORM_NAME" in
  iphoneos) target=aarch64-apple-ios ;;
  iphonesimulator) target=aarch64-apple-ios-sim ;;
  *) echo "error: no editor for $PLATFORM_NAME"; exit 1 ;;
esac
root="$(cd "$SRCROOT/../.." && pwd)"
target_dir="${SUVIY_TARGET_DIR:-$root/target}"
cd "$root"
# Xcode's own variables describe the iPhone, but the crates' build scripts run on this Mac.
env -i HOME="$HOME" DEVELOPER_DIR="$DEVELOPER_DIR" \
  PATH="$HOME/.cargo/bin:/usr/bin:/bin:/usr/sbin:/sbin:/opt/homebrew/bin:/usr/local/bin" \
  cargo build --locked --release -p suviy-ios --target "$target" --target-dir "$target_dir"
mkdir -p "$DERIVED_FILE_DIR"
cp "$target_dir/$target/release/libsuviy_ios.a" "$DERIVED_FILE_DIR/"
