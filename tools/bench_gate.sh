#!/bin/sh
# The performance gate (ui/ROADMAP.md, section 2): the instructions that the
# engine's and the UI's operations take, and the size of the gallery's
# WebAssembly, against the numbers kept in bench_gate.txt.
#
#   tools/bench_gate.sh                      all; fails where one grew over 5%
#   tools/bench_gate.sh engine ui size       only these
#   tools/bench_gate.sh --renew [engine ..]  keeps what it measures instead
#
# callgrind counts the same from run to run on one build, unlike a clock. The
# counts do move with the compiler (hence rust-toolchain.toml's), and a
# little with the C library and the CPU's vector width, which choose memcpy.
# Needs valgrind, and python3 and 11 GB of memory (rustc's) for the size.
set -eu
cd "$(dirname "$0")/.."
root=$PWD
kept=$root/tools/bench_gate.txt
percent=5

renew=
[ "${1:-}" != --renew ] || { renew=1; shift; }
[ $# -gt 0 ] || set -- engine ui size
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

# built <crate> <file under target/>: where cargo put it.
built() { echo "${CARGO_TARGET_DIR:-$root/$1/target}/$2"; }

grind() {
  valgrind --tool=callgrind --callgrind-out-file="$tmp/out" "$@" > "$tmp/log" 2>&1 || { cat "$tmp/log" >&2; exit 1; }
}

# Each prints lines of a name and a number.
engine() {
  (cd reactive/planes && cargo build --quiet --release --locked --example profile) >&2
  for case in scalar diamond chain insert effects members map mapwrite mapfold sum which selectall; do
    PROFILE=$case grind "$(built reactive/planes release/examples/profile)"
    awk -v n="engine/$case" '/^(summary|totals):/ { v = $2 } END { print n, v }' "$tmp/out"
  done
}
ui() {
  (cd ui && cargo build --quiet --release --locked --example bench_gate) >&2
  CRAFT_THREADS=1 grind "$(built ui release/examples/bench_gate)"
  # The counts of each operation with what it calls. (Not by toggling the
  # collection at one: a generic function made for it has its name too, and
  # toggles it off again unless it was inlined.)
  callgrind_annotate --inclusive=yes --threshold=100 "$tmp/out" |
    sed -n 's/^ *\([0-9,]*\) .*:bench_gate::gate_\([a-z0-9_]*\)\( .*\)\{0,1\}$/ui\/\2 \1/p' | tr -d , | sort -u
}
size() {
  # As gallery/build.sh has it, before wasm-bindgen and wasm-opt.
  (cd ui/gallery && cargo build --quiet --release --target wasm32-unknown-unknown --features gpu) >&2
  # Without the custom sections (names, wasm-bindgen's notes): not shipped.
  python3 - "$(built ui/gallery wasm32-unknown-unknown/release/craft_ui_gallery.wasm)" <<'PY'
import sys
b = open(sys.argv[1], "rb").read()
at, total = 8, 8
while at < len(b):
    start, kind, n, shift = at, b[at], 0, 0
    at += 1
    while True:
        n |= (b[at] & 127) << shift
        shift += 7
        at += 1
        if b[at - 1] < 128: break
    at += n
    if kind: total += at - start
print("size/gallery_wasm", total)
PY
}

# keep <part>: its new lines in the place of the old, the other parts as they are.
keep() {
  {
    echo "# What tools/bench_gate.sh compares with: instructions, and bytes for size."
    echo "# Written by tools/bench_gate.sh --renew with $(rustc --version | cut -d' ' -f1,2)."
    for p in engine ui size; do
      if [ "$p" = "$1" ]; then cat "$tmp/$p"; elif [ -f "$kept" ]; then sed -n "/^$p\//p" "$kept"; fi
    done
  } > "$tmp/kept"
  cp "$tmp/kept" "$kept"
}

for part; do
  "$part" > "$tmp/$part"
  [ -s "$tmp/$part" ] || { echo "$part measured nothing" >&2; exit 1; }
  [ -z "$renew" ] || keep "$part"
done

for part; do cat "$tmp/$part"; sed -n "s|^$part/|was &|p" "$kept"; done | awk -v percent=$percent '
  $1 == "was" { was[$2] = $3; if (!($2 in now)) { print $2 " is not measured any more"; bad = 1 }; next }
  { now[$1] = $2; order[++n] = $1 }
  END {
    for (i = 1; i <= n; i++) {
      k = order[i]
      if (!(k in was)) { printf "%-22s %14.0f  not kept yet\n", k, now[k]; bad = 1; continue }
      d = 100 * (now[k] / was[k] - 1)
      note = d > percent ? "  TOO MUCH" : d < -percent ? "  better: renew the numbers" : ""
      if (d > percent) bad = 1
      printf "%-22s %14.0f %14.0f %+7.2f%%%s\n", k, was[k], now[k], d, note
    }
    if (bad) print "\nIf this is meant: tools/bench_gate.sh --renew"
    exit bad
  }'
