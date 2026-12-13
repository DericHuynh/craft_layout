#!/bin/sh
# Verifies craft_planes' Verus models:
#   VERUS=/path/to/verus-x86-linux ./verus/check.sh
set -eu
here=$(cd "$(dirname "$0")" && pwd)
export PATH="${VERUS:-$HOME/git/FeroVCS/.tools/verus-pilot/verus-x86-linux}:$PATH"
export RUSTUP_TOOLCHAIN=${RUSTUP_TOOLCHAIN:-1.100.1}
for model in shipped pull folds holds present edges map_folds sorted progress consistency rounds sort_by dynamic settle inbox fields disposal window links runs scatter; do
    verus --edition 2024 --no-cheating --triggers-mode silent --crate-type lib "$here/$model.rs" 2>&1 | grep -E "^error|verification results" || true
    verus --edition 2024 --no-cheating --triggers-mode silent --crate-type lib "$here/$model.rs" >/dev/null 2>&1 || { echo "$model: failed"; exit 1; }
done
echo "verus: shipped (locate, chunk_len, the segment tree, hold grouping, settle's level cuts); models: pull, folds, holds, present marks, edges and slot reuse, map folds, the sorted index, holds ending, from-scratch consistency, round limit and binding order, SortedBy, changing dependencies, settle, the Writer inbox, field marking, disposal, the space's links (a list per parent, depth = parent's + 1) and SlotRuns' law (base + shift = value), and the pool's in-place writes (runs partition the positions; distinct slots never alias; ascending slots cut `out` in order)"
