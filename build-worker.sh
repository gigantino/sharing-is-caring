#!/bin/sh
set -eu
worker-build --profile worker --locked
cargo build --locked --profile worker --target wasm32-unknown-unknown -p sharing-links --features browser
wasm-bindgen --target web --no-typescript --out-dir assets/pkg --out-name links \
    "${CARGO_TARGET_DIR:-target}/wasm32-unknown-unknown/worker/sharing_links.wasm"
