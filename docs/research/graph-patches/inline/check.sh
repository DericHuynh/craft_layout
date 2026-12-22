#!/bin/sh
# Compile two independent crate revisions. Inspect the caller's actual text.
set -eu
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work"
rustc --version --verbose
cat >consumer.rs <<'RS'
// SAFETY: this test owns the only export with this name in its object.
#[unsafe(no_mangle)]
pub extern "C" fn amount(x: u32) -> u32 { engine::subtotal(x) }
RS
for mode in always never generic; do
    for factor in 3 4; do
        if [ "$mode" = generic ]; then
            cat >engine.rs <<RS
#[inline(never)]
pub fn subtotal<T: Into<u32>>(x: T) -> u32 { x.into().wrapping_mul($factor) }
RS
            section='.text.*subtotal*'
        else
            cat >engine.rs <<RS
#[inline($mode)]
pub fn subtotal(x: u32) -> u32 { x.wrapping_mul($factor) }
RS
            section=.text.amount
        fi
        set -- --edition=2024 -Dwarnings -Copt-level=3 -Ccodegen-units=1 -Clto=off -Cpanic=abort
        rustc "$@" --crate-type=rlib engine.rs -o libengine.rlib
        rustc "$@" --crate-type=lib --emit=obj --extern engine=libengine.rlib consumer.rs -o "$mode-$factor.o"
        echo "$mode-$factor"
        nm -CS "$mode-$factor.o"
        objcopy --only-section="$section" -O binary "$mode-$factor.o" "$mode-$factor.bin"
        test -s "$mode-$factor.bin"
        wc -c "$mode-$factor.bin"
    done
    if cmp -s "$mode-3.bin" "$mode-4.bin"; then
        echo 'selected consumer section identical'
    else
        echo 'selected consumer section differs'
    fi
done
