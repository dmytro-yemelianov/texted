#!/bin/sh
# Builds the engine for a browser into web/, which then needs no other tool.
set -eu
cd "$(dirname "$0")/../.."
target=${CARGO_TARGET_DIR:-target}
# The file goes to strangers, so it must not name the folders of whoever built it.
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=~ --remap-path-prefix=$PWD=suviy"
cargo rustc --locked --release -p suviy-live --lib --crate-type cdylib --target wasm32-unknown-unknown \
    -- -C strip=symbols -C opt-level=s
cp "$target/wasm32-unknown-unknown/release/suviy_live.wasm" crates/suviy-live/web/
