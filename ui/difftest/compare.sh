#!/bin/sh
# Compare this build of craft_ui with a baseline copy, seed by seed.
#   compare.sh BASELINE_UI_DIR FIRST_SEED LAST_SEED STEPS
# Prints the first differing step of each seed that differs.
set -eu
base="$1"; first="$2"; last="$3"; steps="$4"
here="$(cd "$(dirname "$0")" && pwd)"
out="${TMPDIR:-/tmp}/craft-difftest"
mkdir -p "$out"
cargo build --release --quiet --manifest-path "$here/Cargo.toml"
cargo build --release --quiet --manifest-path "$base/difftest/Cargo.toml"
new="$here/target/release/craft_ui_difftest"
old="$base/difftest/target/release/craft_ui_difftest"
differ=0
seed="$first"
while [ "$seed" -le "$last" ]; do
  "$old" "$seed" "$steps" > "$out/old-$seed.txt" 2>"$out/old-$seed.err" || echo "seed $seed: baseline exited $?"
  "$new" "$seed" "$steps" > "$out/new-$seed.txt" 2>"$out/new-$seed.err" || echo "seed $seed: new build exited $?"
  if ! cmp -s "$out/old-$seed.txt" "$out/new-$seed.txt"; then
    differ=$((differ + 1))
    step=$(diff "$out/old-$seed.txt" "$out/new-$seed.txt" | head -1)
    echo "seed $seed differs (first diff at line ${step%%[acd]*}); see $out/old-$seed.txt $out/new-$seed.txt"
  fi
  seed=$((seed + 1))
done
echo "$((last - first + 1)) seeds x $steps steps: $differ differ"
