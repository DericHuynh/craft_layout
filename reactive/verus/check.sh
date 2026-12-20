#!/bin/sh
# Verifies the Verus specs and examples, checks that the cycle attempts are
# rejected, then compiles the verified code against the engine and runs it.
#   VERUS=/path/to/verus-x86-linux ./verus/check.sh
set -eu
here=$(cd "$(dirname "$0")" && pwd)
out=${TMPDIR:-/tmp}/craft_reactive_verus
mkdir -p "$out"
export PATH="${VERUS:-$HOME/git/FeroVCS/.tools/verus-pilot/verus-x86-linux}:$PATH"
export RUSTUP_TOOLCHAIN=${RUSTUP_TOOLCHAIN:-1.99.1}
verus --edition 2024 --no-cheating --crate-type lib "$here/scheduler.rs"
for proof in semantics queue holds slots disposal planes aspects; do
    verus --edition 2024 --no-cheating --crate-type lib "$here/$proof.rs"
done
# The engine names its derive crate: build that with the same toolchain.
RUSTFLAGS= CARGO_ENCODED_RUSTFLAGS= CARGO_BUILD_RUSTFLAGS= CARGO_TARGET_DIR="$out/macros-target" cargo --config "build.rustflags=[]" build --release --quiet --manifest-path "$here/../macros/Cargo.toml"
macros=$(ls "$out"/macros-target/release/deps/libcraft_macros-*.so | head -n 1)
rustc --edition 2024 --crate-type rlib --crate-name craft_reactive "$here/../src/lib.rs" --out-dir "$out" \
    --extern "craft_macros=$macros" -L "dependency=$out/macros-target/release/deps"
lib="craft_reactive=$out/libcraft_reactive.rlib"
deps="dependency=$out/macros-target/release/deps"
verus --edition 2024 --crate-type bin "$here/run.rs" --extern "$lib" -L "$deps" --compile -o "$out/run"
for case in cycle slot unchecked; do
    if verus --edition 2024 --crate-type bin "$here/run.rs" --extern "$lib" -L "$deps" --cfg "feature=\"$case\"" >"$out/$case.log" 2>&1; then
        echo "expected the '$case' attempt to fail verification"; exit 1
    fi
    grep -q "precondition not satisfied" "$out/$case.log" || { cat "$out/$case.log"; exit 1; }
done
"$out/run"
echo "verus: scheduler, the contract (consistent, minimal), queue, holds, slots, disposal, planes and leaf sets proved; specs verified, cycle attempts rejected, examples ran"
