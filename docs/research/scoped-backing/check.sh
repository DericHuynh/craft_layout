#!/usr/bin/env sh
set -eu
cd "$(dirname "$0")"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
for probe in combined_repr recursive_repr cfg_backing noninjective generic_methods_self; do
    rustc --edition=2024 "$probe.rs" -o "$tmp/$probe"
    "$tmp/$probe"
done
rustc --edition=2024 --cfg 'feature="extra"' cfg_backing.rs -o "$tmp/cfg_extra"
"$tmp/cfg_extra"
if rustc --edition=2024 --cfg invalid combined_repr.rs -o "$tmp/invalid" 2>"$tmp/error"; then
    echo "ERROR: invalid backing constructor compiled" >&2
    exit 1
fi
grep -q 'error\[E0277\]' "$tmp/error"
if rustc --edition=2024 projection_e0207.rs -o "$tmp/invalid" 2>"$tmp/error"; then
    echo "ERROR: unconstrained generic impl compiled" >&2
    exit 1
fi
grep -q 'error\[E0207\]' "$tmp/error"
echo "All backing representation probes behaved as expected."
