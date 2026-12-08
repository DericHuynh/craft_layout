#!/bin/sh
# The benchmark module as browsers run it (WebAssembly SIMD), and Solid.
set -e
cd "$(dirname "$0")"
RUSTFLAGS="-C target-feature=+simd128" cargo +nightly-2026-08-29 build --release --target wasm32-unknown-unknown
(cd js && npm install --no-audit --no-fund >/dev/null)
