//! Dioxus' signals against craft_planes in ns per operation.
//! `cargo run --release --features dioxus --example dioxus_compare`.
//!
//! Dioxus runs as an app does: a write, then the scheduler's queued tasks
//! (`process_events`: memos recompute, effects run), then the reads. Craft
//! pulls on read and flushes effects at the end of a transaction.

include!("common/dioxus.rs");

use std::hint::black_box;
use std::time::Instant;

/// Best of five runs of `f`, in ns per op.
fn time(ops: u64, mut f: impl FnMut()) -> f64 {
    (0..5).map(|_| { let t = Instant::now(); f(); t.elapsed().as_nanos() as f64 / ops as f64 }).fold(f64::INFINITY, f64::min)
}

/// Measure the same workload on Dioxus and Craft.
macro_rules! row {
    ($name:expr, $ops:expr, $dx:expr, |$cx:ident| { $($setup:tt)* } => $run:block) => {{
        let name = $name;
        if std::env::var("BENCH").map_or(true, |b| name.contains(b.as_str())) {
            let dioxus: f64 = $dx;
            let planes = craft_planes::root(|$cx| { $($setup)* time($ops, || $run) });
            println!("{:<52} {:>9.1} {:>12.1} {:>9.1}x", name, dioxus, planes, dioxus / planes);
        }
    }};
}

/// One of 64 different memos (`N`), and the same rule of craft_planes.
fn memo<const N: u64>(a: Signal<u64>, i: u64) -> Memo<u64> { Memo::new(move || a() * i + N) }
fn rule<const N: u64>(cx: &mut craft_planes::Cx, a: craft_planes::Input<u64>, i: u64) -> craft_planes::Derived<u64> { cx.derive(move |cx| cx[a] * i + N) }
macro_rules! of_64 { ($f:ident: $($n:literal)*) => { [$($f::<$n>, $f::<{ $n + 16 }>, $f::<{ $n + 32 }>, $f::<{ $n + 48 }>),*] }; }
const MEMOS: [fn(Signal<u64>, u64) -> Memo<u64>; 64] = of_64!(memo: 0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15);
type Rule = fn(&mut craft_planes::Cx, craft_planes::Input<u64>, u64) -> craft_planes::Derived<u64>;
const RULES: [Rule; 64] = of_64!(rule: 0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15);

fn main() {
    stale_reads();
    println!("{:<52} {:>9} {:>12} {:>10}", "ns per op", "dioxus", "craft_planes", "dx/planes");

    row!("scalar write + read through one memo", 100_000, {
        let mut dx = Dx::new();
        let (mut a, d) = dx.in_app(|| { let a = Signal::new(0u64); (a, Memo::new(move || a() + 1)) });
        let _g = dx.guard();
        let mut i = 0;
        time(100_000, || for _ in 0..100_000 { i += 1; a.set(i); dx.process(); black_box(d()); })
    }, |cx| { let a = cx.input(0u64); let d = cx.derive(move |cx| cx[a] + 1); let mut i = 0; } => {
        for _ in 0..100_000 { i += 1; cx[a] = i; black_box(cx[d]); }
    });

    row!("scalar, scheduler run once per 1,000 writes", 100_000, {
        let mut dx = Dx::new();
        let (mut a, d) = dx.in_app(|| { let a = Signal::new(0u64); (a, Memo::new(move || a() + 1)) });
        let _g = dx.guard();
        let mut i = 0;
        time(100_000, || for k in 0..100_000 { i += 1; a.set(i); black_box(d()); if k % 1_000 == 0 { dx.process(); } })
    }, |cx| { let a = cx.input(0u64); let d = cx.derive(move |cx| cx[a] + 1); let mut i = 0; } => {
        for _ in 0..100_000 { i += 1; cx[a] = i; black_box(cx[d]); }
    });

    row!("1,000 memos over one signal: write, read all (/memo)", 1_000 * 200, {
        let mut dx = Dx::new();
        let (mut a, ds) = dx.in_app(|| { let a = Signal::new(0u64); (a, (0..1_000u64).map(|i| Memo::new(move || a() * i)).collect::<Vec<_>>()) });
        let _g = dx.guard();
        let mut i = 0;
        time(1_000 * 200, || for _ in 0..200 { i += 1; a.set(i); dx.process(); for d in &ds { black_box(d()); } })
    }, |cx| { let a = cx.input(0u64); let ds: Vec<_> = (0..1_000u64).map(|i| cx.derive(move |cx| cx[a] * i)).collect(); let mut i = 0; } => {
        for _ in 0..200 { i += 1; cx[a] = i; for &d in &ds { black_box(cx[d]); } }
    });

    row!("10,000 memos over one signal: write, read all (/memo)", 10_000 * 20, {
        let mut dx = Dx::new();
        let (mut a, ds) = dx.in_app(|| { let a = Signal::new(0u64); (a, (0..10_000u64).map(|i| Memo::new(move || a() * i)).collect::<Vec<_>>()) });
        let _g = dx.guard();
        let mut i = 0;
        time(10_000 * 20, || for _ in 0..20 { i += 1; a.set(i); dx.process(); for d in &ds { black_box(d()); } })
    }, |cx| { let a = cx.input(0u64); let ds: Vec<_> = (0..10_000u64).map(|i| cx.derive(move |cx| cx[a] * i)).collect(); let mut i = 0; } => {
        for _ in 0..20 { i += 1; cx[a] = i; for &d in &ds { black_box(cx[d]); } }
    });

    // The rows above give all their memos one closure, which an app does
    // not: craft_planes keeps the cells of one closure together, and runs
    // them in a row. Here they are of 64 closures, in turn: each its own
    // code and its own column.
    for n in [1_000usize, 10_000] {
        let writes = 200_000 / n as u64;
        row!(format!("{n} memos of 64 different closures (/memo)"), n as u64 * writes, {
            let mut dx = Dx::new();
            let (mut a, ds) = dx.in_app(|| { let a = Signal::new(0u64); (a, (0..n).map(|i| MEMOS[i % 64](a, i as u64)).collect::<Vec<_>>()) });
            let _g = dx.guard();
            let mut i = 0;
            time(n as u64 * writes, || for _ in 0..writes { i += 1; a.set(i); dx.process(); for d in &ds { black_box(d()); } })
        }, |cx| { let a = cx.input(0u64); let ds: Vec<_> = (0..n).map(|i| RULES[i % 64](cx, a, i as u64)).collect(); let mut i = 0; } => {
            for _ in 0..writes { i += 1; cx[a] = i; for &d in &ds { black_box(cx[d]); } }
        });
    }

    // What a screen of an app is like: each of 1,000 rows its own signal and
    // three memos (of 64 closures, two reading what they share), an effect a
    // row, and one row's signal written.
    row!("1,000 rows of 3 memos and an effect: write one row", 100_000, {
        let mut dx = Dx::new();
        let mut rows = dx.in_app(|| {
            let shared = Signal::new(1u64);
            (0..1_000usize).map(|i| {
                let own = Signal::new(i as u64);
                let (b, c) = (MEMOS[i % 64](own, 1), MEMOS[(i + 1) % 64](shared, 2));
                let sum = Memo::new(move || b() + c());
                effect(move || { black_box(sum()); });
                own
            }).collect::<Vec<_>>()
        });
        let _g = dx.guard();
        dx.process();
        let mut i = 0u64;
        time(100_000, || for _ in 0..100_000 { i += 1; rows[(i * 7 % 1_000) as usize].set(i); dx.process(); })
    }, |cx| {
        let shared = cx.input(1u64);
        let rows: Vec<_> = (0..1_000usize).map(|i| {
            let own = cx.input(i as u64);
            let (b, c) = (RULES[i % 64](cx, own, 1), RULES[(i + 1) % 64](cx, shared, 2));
            let sum = cx.derive(move |cx| cx[b] + cx[c]);
            cx.effect(move |cx| cx[sum], |_, v| { black_box(v); });
            own
        }).collect();
        cx.flush();
        let mut i = 0u64;
    } => { for _ in 0..100_000 { i += 1; let row = rows[(i * 7 % 1_000) as usize]; cx.transaction(|cx| cx[row] = i); } });

    row!("deep chain of 1,000: write + read end (/node)", 1_000 * 20, {
        let mut dx = Dx::new();
        let (mut a, end) = dx.in_app(|| {
            let a = Signal::new(0u64);
            let mut m = Memo::new(move || a() + 1);
            for _ in 1..1_000 { let p = m; m = Memo::new(move || p() + 1); }
            (a, m)
        });
        let _g = dx.guard();
        let mut i = 0;
        time(1_000 * 20, || for _ in 0..20 { i += 1; a.set(i); dx.process(); assert_eq!(end(), i + 1_000); })
    }, |cx| {
        let a = cx.input(0u64);
        let mut m = cx.derive(move |cx| cx[a] + 1);
        for _ in 1..1_000 { let p = m; m = cx.derive(move |cx| cx[p] + 1); }
        let mut i = 0;
    } => { for _ in 0..20 { i += 1; cx[a] = i; assert_eq!(cx[m], i + 1_000); } });

    row!("10,000 effects over one signal: write + run (/effect)", 10_000 * 20, {
        let mut dx = Dx::new();
        let seen = std::rc::Rc::new(std::cell::Cell::new(0u64));
        let mut a = dx.in_app(|| {
            let a = Signal::new(0u64);
            for _ in 0..10_000 { let s = seen.clone(); effect(move || s.set(s.get() + a())); }
            a
        });
        let _g = dx.guard();
        dx.process();
        let mut i = 0;
        time(10_000 * 20, || for _ in 0..20 { i += 1; a.set(i); dx.process(); })
    }, |cx| {
        let a = cx.input(0u64);
        let seen = std::rc::Rc::new(std::cell::Cell::new(0u64));
        for _ in 0..10_000 { let s = seen.clone(); cx.effect(move |cx| cx[a], move |_, v| s.set(s.get() + v)); }
        cx.flush();
        let mut i = 0;
    } => { for _ in 0..20 { i += 1; cx.transaction(|cx| cx[a] = i); } });

    row!("diamond through an effect, per transaction", 100_000, {
        let mut dx = Dx::new();
        let mut n = dx.in_app(|| {
            let n = Signal::new(0u64);
            let doubled = Memo::new(move || n() * 2);
            let tripled = Memo::new(move || n() * 3);
            let sum = Memo::new(move || doubled() + tripled());
            effect(move || { black_box(sum()); });
            n
        });
        let _g = dx.guard();
        dx.process();
        let mut i = 0;
        time(100_000, || for _ in 0..100_000 { i += 1; n.set(i); dx.process(); })
    }, |cx| {
        let n = cx.input(0u64);
        let doubled = cx.derive(move |cx| cx[n] * 2);
        let tripled = cx.derive(move |cx| cx[n] * 3);
        let sum = cx.derive(move |cx| cx[doubled] + cx[tripled]);
        cx.effect(move |cx| cx[sum], move |_, v| { black_box(v); });
        cx.flush();
        let mut i = 0;
    } => { for _ in 0..100_000 { i += 1; cx.transaction(|cx| cx[n] = i); } });

    row!("same value written: write + read through one memo", 100_000, {
        let mut dx = Dx::new();
        let (mut a, d) = dx.in_app(|| { let a = Signal::new(7u64); (a, Memo::new(move || a() + 1)) });
        let _g = dx.guard();
        time(100_000, || for _ in 0..100_000 { a.set(7); dx.process(); black_box(d()); })
    }, |cx| { let a = cx.input(7u64); let d = cx.derive(move |cx| cx[a] + 1); } => {
        for _ in 0..100_000 { cx[a] = 7; black_box(cx[d]); }
    });

    row!("making a signal and a memo over it (/pair)", 100_000, {
        // A fresh app each run: what is made lives as long as its scope.
        (0..5).map(|_| {
            let dx = Dx::new();
            let t = Instant::now();
            dx.in_app(|| for i in 0..100_000u64 { let a = Signal::new(i); black_box(Memo::new(move || a() + 1)); });
            t.elapsed().as_nanos() as f64 / 100_000.0
        }).fold(f64::INFINITY, f64::min)
    }, |cx| { } => { for i in 0..100_000u64 { let a = cx.input(i); black_box(cx.derive(move |cx| cx[a] + 1)); } });
}

/// Dioxus' memos are told of a change one link at a time, as each
/// recomputes: read straight after a write (no `process_events`), the end
/// of a chain of two is stale; ours pull, and are not.
fn stale_reads() {
    let dx = Dx::new();
    let (mut a, end) = dx.in_app(|| { let a = Signal::new(1u64); let b = Memo::new(move || a() * 10); (a, Memo::new(move || b() + 1)) });
    let _g = dx.guard();
    a.set(2);
    let dioxus = end();
    let ours = craft_planes::root(|cx| { let a = cx.input(1u64); let b = cx.derive(move |cx| cx[a] * 10); let end = cx.derive(move |cx| cx[b] + 1); black_box(cx[end]); cx[a] = 2; cx[end] });
    println!("a chain of two memos, read right after a write (want 21): dioxus {dioxus}, planes {ours}\n");
}
