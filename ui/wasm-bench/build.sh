#!/bin/sh
# Build the benchmark module as browsers run it (WebAssembly SIMD) and finish
# it with wasm-bindgen (the CLI at the version in Cargo.lock). Prints the
# path to pass to bench.mjs.
set -e
cd "$(dirname "$0")"
RUSTFLAGS="-C target-feature=+simd128" cargo build --release --target wasm32-unknown-unknown
wasm-bindgen --target web --no-typescript --out-dir target/bindgen "${CARGO_TARGET_DIR:-target}/wasm32-unknown-unknown/release/craft_ui_wasm_bench.wasm"
echo "$(pwd)/target/bindgen/craft_ui_wasm_bench_bg.wasm"
