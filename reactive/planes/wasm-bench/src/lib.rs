//! The js-reactivity-benchmark cases (its "kairo" set and cellx) on
//! craft_planes, exported for `bench.mjs`. Each export builds its graph in
//! a fresh context, warms it, then times its update loop with the host's
//! clock (`now`, imported) and returns the milliseconds; `checksum` then
//! gives what the effects saw, compared with the Solid side's.
#![cfg(target_arch = "wasm32")]
#![no_std]

extern crate alloc;

use alloc::vec::Vec;
use core::cell::Cell;
use core::hint::black_box;
use craft_planes::{Cx, root};

#[global_allocator]
static ALLOCATOR: dlmalloc::GlobalDlmalloc = dlmalloc::GlobalDlmalloc;

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! { core::arch::wasm32::unreachable() }

#[link(wasm_import_module = "env")]
unsafe extern "C" { fn now() -> f64; }

/// Effect runs and the sum of what they saw, since the last `reset`.
struct Sum(Cell<u64>, Cell<u64>);
unsafe impl Sync for Sum {}
static SEEN: Sum = Sum(Cell::new(0), Cell::new(0));
fn saw(v: i64) { SEEN.0.set(SEEN.0.get() + 1); SEEN.1.set(SEEN.1.get().wrapping_add(v as u64)); }

#[unsafe(no_mangle)]
pub extern "C" fn reset() { SEEN.0.set(0); SEEN.1.set(0); }
/// Effect runs since `reset`.
#[unsafe(no_mangle)]
pub extern "C" fn runs() -> f64 { SEEN.0.get() as f64 }
/// The sum of the values the effects saw since `reset` (low 52 bits).
#[unsafe(no_mangle)]
pub extern "C" fn checksum() -> f64 { (SEEN.1.get() & ((1 << 52) - 1)) as f64 }

/// `f`'s time in milliseconds.
fn timed(f: impl FnOnce()) -> f64 { let t = unsafe { now() }; f(); unsafe { now() - t } }

/// A write, then the effects delivered (Solid's `set` then `flush`).
macro_rules! write { ($cx:expr, $h:expr, $v:expr) => {{ $cx.set($h, $v); $cx.flush(); }} }

fn busy() -> i64 { let mut a = 0i64; for _ in 0..100 { a = black_box(a + 1); } a }

#[unsafe(no_mangle)]
pub extern "C" fn avoidable_propagation(iters: u32) -> f64 {
    root(|cx| {
        let head = cx.input(0i64);
        let c1 = cx.derive(move |cx: &Cx| cx[head]);
        let c2 = cx.derive(move |cx: &Cx| { let _ = cx[c1]; 0i64 });
        let c3 = cx.derive(move |cx: &Cx| busy() + cx[c2] + 1);
        let c4 = cx.derive(move |cx: &Cx| cx[c3] + 2);
        let c5 = cx.derive(move |cx: &Cx| cx[c4] + 3);
        cx.effect(move |cx: &Cx| cx[c5], |_, v| saw(v));
        cx.flush();
        write!(cx, head, 1); write!(cx, head, 0);
        reset();
        timed(|| for i in 0..iters as i64 { write!(cx, head, i + 1); })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn broad_propagation(iters: u32) -> f64 {
    root(|cx| {
        let head = cx.input(0i64);
        for i in 0..50i64 {
            let c = cx.derive(move |cx: &Cx| cx[head] + i);
            let c2 = cx.derive(move |cx: &Cx| cx[c] + 1);
            cx.effect(move |cx: &Cx| cx[c2], |_, v| saw(v));
        }
        cx.flush();
        write!(cx, head, 1); write!(cx, head, 0);
        reset();
        timed(|| for i in 0..iters as i64 { write!(cx, head, i + 1); })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn deep_propagation(iters: u32) -> f64 {
    root(|cx| {
        let head = cx.input(0i64);
        let mut current = cx.derive(move |cx: &Cx| cx[head] + 1);
        for _ in 1..50 { let c = current; current = cx.derive(move |cx: &Cx| cx[c] + 1); }
        let last = current;
        cx.effect(move |cx: &Cx| cx[last], |_, v| saw(v));
        cx.flush();
        write!(cx, head, 1); write!(cx, head, 0);
        reset();
        timed(|| for i in 0..iters as i64 { write!(cx, head, i + 1); })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn diamond(iters: u32) -> f64 {
    root(|cx| {
        let head = cx.input(0i64);
        let arms: Vec<_> = (0..5).map(|_| cx.derive(move |cx: &Cx| cx[head] + 1)).collect();
        let sum = cx.derive(move |cx: &Cx| arms.iter().map(|&a| cx[a]).sum::<i64>());
        cx.effect(move |cx: &Cx| cx[sum], |_, v| saw(v));
        cx.flush();
        write!(cx, head, 1); write!(cx, head, 0);
        reset();
        timed(|| for i in 0..iters as i64 { write!(cx, head, i + 1); })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn mux(iters: u32) -> f64 {
    root(|cx| {
        let heads: Vec<_> = (0..100).map(|_| cx.input(0i64)).collect();
        let hs = heads.clone();
        let mux = cx.derive(move |cx: &Cx| hs.iter().map(|&h| cx[h]).collect::<Vec<i64>>());
        for i in 0..100 {
            let split = cx.derive(move |cx: &Cx| cx[mux][i]);
            let plus = cx.derive(move |cx: &Cx| cx[split] + 1);
            cx.effect(move |cx: &Cx| cx[plus], |_, v| saw(v));
        }
        cx.flush();
        reset();
        timed(|| for r in 0..iters as i64 {
            for (i, &h) in heads.iter().enumerate() { write!(cx, h, r * 1000 + i as i64 + 1); }
            for (i, &h) in heads.iter().enumerate() { write!(cx, h, r * 1000 + 2 * i as i64 + 1); }
        })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn repeated_observers(iters: u32) -> f64 {
    root(|cx| {
        let head = cx.input(0i64);
        let current = cx.derive(move |cx: &Cx| { let mut s = 0; for _ in 0..30 { s += cx[head]; } s });
        cx.effect(move |cx: &Cx| cx[current], |_, v| saw(v));
        cx.flush();
        write!(cx, head, 1); write!(cx, head, 0);
        reset();
        timed(|| for i in 0..iters as i64 { write!(cx, head, i + 1); })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn triangle(iters: u32) -> f64 {
    root(|cx| {
        let head = cx.input(0i64);
        let mut list = Vec::new();
        let mut current = cx.derive(move |cx: &Cx| cx[head]);
        for _ in 0..10 { let c = current; list.push(c); current = cx.derive(move |cx: &Cx| cx[c] + 1); }
        let sum = cx.derive(move |cx: &Cx| list.iter().map(|&x| cx[x]).sum::<i64>());
        cx.effect(move |cx: &Cx| cx[sum], |_, v| saw(v));
        cx.flush();
        write!(cx, head, 1); write!(cx, head, 0);
        reset();
        timed(|| for i in 0..iters as i64 { write!(cx, head, i + 1); })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn unstable(iters: u32) -> f64 {
    root(|cx| {
        let head = cx.input(0i64);
        let double = cx.derive(move |cx: &Cx| cx[head] * 2);
        let inverse = cx.derive(move |cx: &Cx| -cx[head]);
        let current = cx.derive(move |cx: &Cx| {
            let mut s = 0;
            for _ in 0..20 { s += if cx[head] % 2 != 0 { cx[double] } else { cx[inverse] }; }
            s
        });
        cx.effect(move |cx: &Cx| cx[current], |_, v| saw(v));
        cx.flush();
        write!(cx, head, 1); write!(cx, head, 0);
        reset();
        timed(|| for i in 0..iters as i64 { write!(cx, head, i + 1); })
    })
}

/// cellx: `layers` layers of four cells each reading the layer before;
/// an effect on every cell. Timed: building the layers and one batched
/// write of the four inputs (the effects then run).
#[unsafe(no_mangle)]
pub extern "C" fn cellx(layers: u32) -> f64 {
    reset();
    timed(|| root(|cx| {
        let start = [cx.input(1i64), cx.input(2i64), cx.input(3i64), cx.input(4i64)];
        let s = start;
        let mut layer = [
            cx.derive(move |cx: &Cx| cx[s[1]]),
            cx.derive(move |cx: &Cx| cx[s[0]] - cx[s[2]]),
            cx.derive(move |cx: &Cx| cx[s[1]] + cx[s[3]]),
            cx.derive(move |cx: &Cx| cx[s[2]]),
        ];
        for k in 0..4 { let c = layer[k]; cx.effect(move |cx: &Cx| cx[c], |_, v| saw(v)); }
        for _ in 1..layers {
            let m = layer;
            layer = [
                cx.derive(move |cx: &Cx| cx[m[1]]),
                cx.derive(move |cx: &Cx| cx[m[0]] - cx[m[2]]),
                cx.derive(move |cx: &Cx| cx[m[1]] + cx[m[3]]),
                cx.derive(move |cx: &Cx| cx[m[2]]),
            ];
            for k in 0..4 { let c = layer[k]; cx.effect(move |cx: &Cx| cx[c], |_, v| saw(v)); }
        }
        cx.flush();
        cx.transaction(|cx| { cx.set(start[0], 4); cx.set(start[1], 3); cx.set(start[2], 2); cx.set(start[3], 1); });
        cx.flush();
        let end = layer;
        for k in 0..4 { saw(cx[end[k]]); }
    }))
}

/// Creation: `n` signals, a memo over each, read once (no effects).
#[unsafe(no_mangle)]
pub extern "C" fn create(n: u32) -> f64 {
    reset();
    timed(|| root(|cx| {
        let mut sum = 0;
        for i in 0..n as i64 {
            let s = cx.input(i);
            let m = cx.derive(move |cx: &Cx| cx[s] * 2);
            sum += cx[m];
        }
        saw(sum);
    }))
}
