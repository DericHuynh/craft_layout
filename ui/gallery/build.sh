#!/bin/sh
# Build the gallery and assemble www/: the page, the canvas host and the
# module. It draws with WebGPU (craft_ui_gpu on wgpu) where the browser has it and
# with the 2D canvas otherwise (or with `?renderer=2d`). Serve www/ over
# HTTP, for example with `node serve.mjs`.
set -e
cd "$(dirname "$0")"
# Extra features as arguments. The gallery lays out on craft_scene with
# craft_flat, craft_ui's only layout.
cargo build --release --target wasm32-unknown-unknown --features "gpu $*"
# The module cargo just built, wherever its target directory is.
wasm-bindgen --target web --no-typescript --remove-name-section --remove-producers-section --out-dir www "${CARGO_TARGET_DIR:-target}/wasm32-unknown-unknown/release/craft_ui_gallery.wasm"
rm -f www/craft_ui_gallery.wasm
cp ../web/craft-canvas.js www/
# Smaller still with binaryen's wasm-opt, where it is installed.
if command -v wasm-opt > /dev/null; then
  wasm-opt -Oz www/craft_ui_gallery_bg.wasm -o www/craft_ui_gallery_bg.wasm
else
  echo "warning: wasm-opt (binaryen) is not on PATH: the module is not size-optimized (about 1.4 MB larger)" >&2
fi
ls -l www
# The module's size, against the 3 MB budget (ROADMAP §6).
wc -c < www/craft_ui_gallery_bg.wasm | awk '{ printf "craft_ui_gallery_bg.wasm: %.2f MB\n", $1 / 1000000 }'
