#!/bin/sh
# Verifies craft_planes' Verus models:
#   VERUS=/path/to/verus-x86-linux ./verus/check.sh
set -eu
here=$(cd "$(dirname "$0")" && pwd)
export PATH="${VERUS:-$HOME/git/FeroVCS/.tools/verus-pilot/verus-x86-linux}:$PATH"
export RUSTUP_TOOLCHAIN=${RUSTUP_TOOLCHAIN:-1.99.1}
for model in pull folds chunks holds present edges map_folds sorted progress consistency rounds sort_by; do
    verus --edition 2024 --no-cheating --triggers-mode silent --crate-type lib "$here/$model.rs" 2>&1 | grep -E "^error|verification results" || true
    verus --edition 2024 --no-cheating --triggers-mode silent --crate-type lib "$here/$model.rs" >/dev/null 2>&1 || { echo "$model: failed"; exit 1; }
done
echo "verus: the pull (no clean reader of a marked source; writes, check walks, runs), folds by differences, value chunks, holds revealed together, present marks against values, edges and slot reuse, folds over maps, the sorted key index, holds ending, from-scratch consistency and no glitches, the round limit and binding order, SortedBy's comparator pointer"
