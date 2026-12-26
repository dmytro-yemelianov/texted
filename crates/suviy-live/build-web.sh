#!/bin/sh
# Builds the engine for a browser into web/, which then needs no other tool.
set -eu
cd "$(dirname "$0")/../.."
target=${CARGO_TARGET_DIR:-target}
cargo rustc --locked --release -p suviy-live --lib --crate-type cdylib --target wasm32-unknown-unknown \
    -- -C strip=symbols -C opt-level=s
cp "$target/wasm32-unknown-unknown/release/suviy_live.wasm" crates/suviy-live/web/
