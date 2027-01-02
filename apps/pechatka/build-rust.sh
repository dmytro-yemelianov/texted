#!/bin/bash
# Builds the desk and its door for agents, for the processors Xcode asks for.
set -euo pipefail
root="$(cd "$SRCROOT/../.." && pwd)"
target_dir="${RUKOPYS_TARGET_DIR:-$root/target}"
cd "$root"
mkdir -p "$DERIVED_FILE_DIR"
libraries=() doors=()
for arch in $ARCHS; do
  case "$arch" in
    arm64) target=aarch64-apple-darwin ;;
    x86_64) target=x86_64-apple-darwin ;;
    *) echo "error: no desk for $arch"; exit 1 ;;
  esac
  env -i HOME="$HOME" DEVELOPER_DIR="$DEVELOPER_DIR" MACOSX_DEPLOYMENT_TARGET="$MACOSX_DEPLOYMENT_TARGET" \
    PATH="$HOME/.cargo/bin:/usr/bin:/bin:/usr/sbin:/sbin:/opt/homebrew/bin:$PATH" \
    cargo build --locked --release -p pechatka -p pechatka-mcp --target "$target" --target-dir "$target_dir"
  libraries+=("$target_dir/$target/release/libpechatka.a")
  doors+=("$target_dir/$target/release/pechatka-mcp")
done
lipo -create "${libraries[@]}" -output "$DERIVED_FILE_DIR/libpechatka.a"
lipo -create "${doors[@]}" -output "$DERIVED_FILE_DIR/pechatka-mcp"
