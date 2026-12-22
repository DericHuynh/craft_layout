#!/bin/sh
# Serve the interactive WebGPU pages on localhost or HTTPS:
#   ./build.sh                  # www/index.html
#   APP=triage ./build.sh       # www/triage.html
#   python3 -m http.server -d www
#
# The automated input, pixel and replay checks use a separate fixture:
#   ./build.sh headless
#   python3 -m http.server -d headless
set -eu
cd "$(dirname "$0")"
module=craft_ui_wasm_demo
out=www
case "${APP:-showcase}:${1:-webgpu}" in
    showcase:webgpu) set -- ;;
    triage:webgpu) module=triage; set -- --features triage ;;
    showcase:headless) out=headless; set -- --no-default-features ;;
    *) echo "Usage: ./build.sh [headless] or APP=triage ./build.sh" >&2; exit 1 ;;
esac
cargo build --locked --release --target wasm32-unknown-unknown "$@"
# Retain the generated JS imports, including the WebGPU bindings.
wasm-bindgen --target web --no-typescript --remove-name-section --remove-producers-section \
    --out-dir "$out" --out-name "$module" \
    "${CARGO_TARGET_DIR:-target}/wasm32-unknown-unknown/release/craft_ui_wasm_demo.wasm"
cp ../web/craft-canvas.js "$out/"
if [ "$out" = headless ]; then
    cp ../web/craft-headless.js "$out/"
fi
ls -l "$out"
