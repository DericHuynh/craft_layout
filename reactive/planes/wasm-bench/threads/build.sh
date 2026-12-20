#!/bin/sh
# The threaded module: wasm atomics on one shared, imported memory; std
# rebuilt with them. Each worker sets its own stack and thread-locals.
set -e
cd "$(dirname "$0")"
export RUSTFLAGS="-C target-feature=+atomics,+bulk-memory,+mutable-globals,+simd128,+exception-handling \
 -C panic=unwind -C link-arg=--shared-memory -C link-arg=--import-memory \
 -C link-arg=--initial-memory=67108864 -C link-arg=--max-memory=2147483648 \
 -C link-arg=--export=__stack_pointer -C link-arg=--export=__wasm_init_tls \
 -C link-arg=--export=__tls_size -C link-arg=--export=__tls_align"
cargo +nightly-2026-08-29 build --release --target wasm32-unknown-unknown -Z build-std=std,panic_unwind
