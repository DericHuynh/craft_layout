#!/bin/sh
# VERUS=/path/to/verus-x86-linux ./verus/check.sh [--release]
set -eu
here=$(cd "$(dirname "$0")" && pwd)
if [ -n "${VERUS:-}" ]; then export PATH="$VERUS:$PATH"; fi
export RUSTUP_TOOLCHAIN=${RUSTUP_TOOLCHAIN:-1.100.1}
case "$*" in
    "") set -- ;;
    --release) set -- -C debug-assertions=off ;;
    *) echo 'usage: check.sh [--release]' >&2; exit 2 ;;
esac
# delivery depends on the production bit operations in shipped. Every
# other .rs file here is a root, including newly added proofs.
grep -Eq '^mod delivery;' "$here/shipped.rs" || {
    echo 'shipped.rs must include delivery.rs' >&2
    exit 1
}
for file in "$here"/*.rs; do
    model=$(basename "$file" .rs)
    if [ "$model" = delivery ]; then continue; fi
    report=$(verus --edition 2024 --no-cheating --triggers-mode silent --crate-type lib "$@" "$file" 2>&1) || {
        printf '%s\n' "$model: failed" "$report" >&2
        exit 1
    }
    printf '%s ' "$model"
    printf '%s\n' "$report" | grep -E '^verification results:: [1-9][0-9]* verified, 0 errors'
done
echo "All craft_planes verification roots passed."
