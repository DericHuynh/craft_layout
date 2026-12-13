#!/usr/bin/env bash
# Verifies every Verus root of the repository concurrently, largest first:
#   VERUS=/path/to/verus proofs/verify_all.sh
# Run from anywhere; JOBS (default: the number of cores) bounds concurrency.
# Prints one line per root and exits non-zero if any root fails.
set -u
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
verus=${VERUS:-verus}
export RUSTUP_TOOLCHAIN=${RUSTUP_TOOLCHAIN:-1.100.1}
jobs=${JOBS:-$(nproc)}
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT

# The release build (`-C debug-assertions=off`) of `proofs/view.rs` differs
# from the debug build only in `Configured`, the depth of the native visit
# chain in `src/sizing_stack/native.rs`, so it verifies that module alone.
# --no-cheating needs a whole-crate run; the debug run checks the same text.
# Fail if `debug_assertions` reaches any other file the root compiles.
"$verus" --edition 2024 --crate-type lib --no-verify --emit=dep-info="$out/view.d" proofs/view.rs >/dev/null 2>&1
flagged=$(tr ' ' '\n' < "$out/view.d" | grep '\.rs$' | sort -u \
    | xargs grep -l 'debug_assertions\|debug_assert' \
    | grep -v -e 'src/sizing_stack/native.rs$' -e 'src/sizing_finish/intrinsic.rs$')
if [ -n "$flagged" ]; then
    echo "debug_assertions in files the release check skips: $flagged"; exit 1
fi
# intrinsic.rs only switches `inline` attributes and code outside Verus.
if grep -n 'debug_assert' src/sizing_finish/intrinsic.rs | grep -v -e 'not(verus_keep_ghost), debug_assertions' -e 'inline' >/dev/null; then
    echo "src/sizing_finish/intrinsic.rs: new debug_assertions use"; exit 1
fi

# name|threads|arguments, largest first.
{
    echo "view|4|--no-cheating --crate-type lib proofs/view.rs"
    echo "robust_order|2|--no-cheating --crate-type lib proofs/robust_order.rs"
    echo "view_release|1|--crate-type lib -C debug-assertions=off --verify-module dependencies::sizing_stack::native proofs/view.rs"
    echo "repaint|1|--no-cheating --crate-type lib ui/proofs/repaint.rs"
    echo "vertices|1|--no-cheating --crate-type lib proofs/vertices.rs"
    echo "geometry|1|--no-cheating proofs/geometry.rs"
    echo "glyph_sweep|1|--no-cheating --crate-type lib ui/proofs/glyph_sweep.rs"
    echo "shaped_lines|1|--no-cheating proofs/shaped_lines.rs"
    echo "arena|1|--no-cheating --crate-type lib proofs/arena.rs"
    for model in reactive/planes/verus/*.rs reactive/verus/*.rs; do
        case $(basename "$model" .rs) in run|spec|todo|tree) continue;; esac
        echo "$(echo "$model" | cut -d/ -f2)_$(basename "$model" .rs)|1|--no-cheating --triggers-mode silent --crate-type lib $model"
    done
} > "$out/jobs"

run() {
    IFS='|' read -r name threads args <<< "$1"
    start=$(date +%s)
    # shellcheck disable=SC2086
    # The view root is the critical path; the rest fill the spare cores.
    nice=10; [ "$name" = view ] && nice=0
    if nice -n "$nice" "$verus" --edition 2024 --num-threads "$threads" $args > "$out/$name.log" 2>&1; then status=ok; else status=FAILED; fi
    echo "$status $name $(( $(date +%s) - start ))s $(grep -o 'verification results::.*' "$out/$name.log" | tail -1)"
    [ "$status" = ok ]
}
export -f run
export verus out

start=$(date +%s)
if tr '\n' '\0' < "$out/jobs" | xargs -0 -P "$jobs" -I{} bash -c 'run "$1"' _ {}; then
    echo "all roots verified in $(( $(date +%s) - start ))s"
else
    for log in "$out"/*.log; do grep -q '^error' "$log" && { echo "== $log"; grep -A6 '^error' "$log" | head -40; }; done
    echo "verification failed after $(( $(date +%s) - start ))s"; exit 1
fi
