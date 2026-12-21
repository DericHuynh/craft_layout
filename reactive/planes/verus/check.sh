#!/bin/sh
# Verifies craft_planes' Verus models:
#   VERUS=/path/to/verus-x86-linux ./verus/check.sh
set -eu
here=$(cd "$(dirname "$0")" && pwd)
export PATH="${VERUS:-$HOME/git/FeroVCS/.tools/verus-pilot/verus-x86-linux}:$PATH"
export RUSTUP_TOOLCHAIN=${RUSTUP_TOOLCHAIN:-1.100.1}
for model in shipped incremental reducers pull folds holds present edges map_folds sorted progress consistency rounds sort_by dynamic settle inbox fields disposal window links runs scatter; do
    report=$(verus --edition 2024 --no-cheating --triggers-mode silent --crate-type lib "$here/$model.rs" 2>&1) || {
        printf '%s\n' "$model: failed" "$report" >&2
        exit 1
    }
    printf '%s ' "$model"
    printf '%s\n' "$report" | grep '^verification results'
done
echo "All craft_planes verification roots passed."
