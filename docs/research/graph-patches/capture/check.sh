#!/bin/sh
set -eu
cd "$(dirname "$0")"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cp example.rs "$work/before.rs"
cd "$work"
rustc -Vv
sed 's/price \* 2 + fee/fee * 2 + price/' before.rs > after.rs
for stage in before after; do
    cp "$stage.rs" capture.rs
    rustc --edition=2024 --emit=link,mir,llvm-ir capture.rs
    echo "$stage"
    ./capture
    cp capture.mir "$stage.mir"
    cp capture.ll "$stage.ll"
done
for ext in mir ll; do
    diff -u "before.$ext" "after.$ext" || [ "$?" -eq 1 ]
done
