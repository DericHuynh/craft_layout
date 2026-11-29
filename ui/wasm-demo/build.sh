#!/bin/sh
# Build the demo and assemble www/: the page, the canvas renderer and the
# wasm module. Serve www/ over HTTP (wasm needs it), for example with
# `python3 -m http.server -d www`.
set -e
cd "$(dirname "$0")"
cargo build --release --target wasm32-unknown-unknown
# The exports are declared with wasm-bindgen: its CLI (the version in
# Cargo.lock) finishes the module. The pages load it with craft-canvas.js,
# which supplies the one import wasm-bindgen adds; the JS glue is not needed.
out=$(mktemp -d)
wasm-bindgen --target web --no-typescript --remove-name-section --remove-producers-section --out-dir "$out" target/wasm32-unknown-unknown/release/craft_ui_wasm_demo.wasm
cp "$out/craft_ui_wasm_demo_bg.wasm" www/craft_ui_wasm_demo.wasm
rm -r "$out"
cp ../web/craft-canvas.js www/
ls -l www
