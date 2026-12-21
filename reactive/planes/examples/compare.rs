//! craft_reactive's bench workloads (`examples/bench.rs`) on both engines:
//! `cargo run --release --example compare` (`BENCH=<part of a name>`).

use craft_reactive::Chain;
use std::hint::black_box;
use std::time::Instant;

/// Best of five runs of `f`, in ns per op.
fn time(ops: u64, mut f: impl FnMut()) -> f64 {
    (0..5).map(|_| { let t = Instant::now(); f(); t.elapsed().as_nanos() as f64 / ops as f64 }).fold(f64::INFINITY, f64::min)
}

macro_rules! both {
    ($name:expr, $ops:expr, |$cx:ident| { $($setup:tt)* } => $run:block) => {{
        if std::env::var("BENCH").map_or(true, |b| $name.contains(b.as_str())) {
            let theirs = craft_reactive::root(|$cx| { $($setup)* time($ops, || $run) });
            let ours = craft_planes::root(|$cx| { $($setup)* time($ops, || $run) });
            println!("{:<62} {:>9.1} {:>9.1} {:>6.2}x", $name, theirs, ours, theirs / ours);
        }
    }};
}

fn main() {
    println!("{:<62} {:>9} {:>9} {:>7}", "ns per op", "reactive", "planes", "faster");
    both!("shared cell read by 10,000 chain entries: write + sum (/entry)", 10_000 * 100, |cx| {
        let items = cx.keyed::<u32, u64>();
        for k in 0..10_000u32 { cx.insert(items, k, k as u64); }
        let factor = cx.input(1u64);
        let total = items.incremental().map(move |cx, _, &v| v * cx[factor]).sum(cx);
        black_box(cx[total]);
    } => { for i in 0..100 { cx[factor] = 2 + i; black_box(cx[total]); } });
    both!("shared cell read by 10,000 family members: write + sum (/member)", 10_000 * 100, |cx| {
        let factor = cx.input(1u64);
        let members = cx.family(move |cx, &k: &u32| cx[factor] * k as u64);
        let all = cx.derive(move |cx| (0..10_000u32).map(|k| *cx.at(members, &k)).sum::<u64>());
        black_box(cx[all]);
    } => { for i in 0..100 { cx[factor] = 2 + i; black_box(cx[all]); } });
    both!("shared cell read by 10,000 effects: write + flush (/effect)", 10_000 * 100, |cx| {
        let theme = cx.input(0u64);
        let seen = std::rc::Rc::new(std::cell::Cell::new(0u64));
        for k in 0..10_000u64 { let seen = seen.clone(); cx.effect(move |cx| cx[theme] + k, move |_, v| seen.set(seen.get().wrapping_add(v))); }
        cx.flush();
        let mut n = 0;
    } => { for _ in 0..100 { n += 1; cx.transaction(|cx| cx[theme] = n); } });
    both!("scalar write + read through one derive", 1_000_000, |cx| {
        let a = cx.input(0u64);
        let d = cx.derive(move |cx| cx[a] + 1);
        let mut n = 0;
    } => { for _ in 0..1_000_000 { n += 1; cx[a] = n; black_box(cx[d]); } });
    both!("in-place vector push + read", 1_000_000, |cx| {
        let v = cx.input(Vec::<u64>::new());
        let len = cx.derive(move |cx| cx[v].len());
    } => { for i in 0..1_000_000 { cx[v].push(i); black_box(cx[len]); } cx[v].clear(); });
    both!("10,000 independent bindings: write all, read all (/binding)", 10_000, |cx| {
        let inputs: Vec<_> = (0..10_000u64).map(|i| cx.input(i)).collect();
        let derived: Vec<_> = inputs.iter().map(|&i| cx.derive(move |cx| cx[i] * 2)).collect();
        let mut round = 0;
    } => { round += 1; for (k, &i) in inputs.iter().enumerate() { cx[i] = k as u64 + round; } for &d in &derived { black_box(cx[d]); } });
    both!("200,000 independent bindings: write all, read all (/binding)", 200_000, |cx| {
        let inputs: Vec<_> = (0..200_000u64).map(|i| cx.input(i)).collect();
        let derived: Vec<_> = inputs.iter().map(|&i| cx.derive(move |cx| cx[i] * 2)).collect();
        let mut round = 0;
    } => { round += 1; for (k, &i) in inputs.iter().enumerate() { cx[i] = k as u64 + round; } for &d in &derived { black_box(cx[d]); } });
    both!("10,000 shared bindings: one write, read all (/binding)", 10_000, |cx| {
        let shared = cx.input(0u64);
        let derived: Vec<_> = (0..10_000u64).map(|k| cx.derive(move |cx| cx[shared] + k)).collect();
    } => { cx[shared] += 1; for &d in &derived { black_box(cx[d]); } });
    both!("one rule reading 10,000 inputs (/input read)", 10_000 * 100, |cx| {
        let inputs: Vec<_> = (0..10_000u64).map(|i| cx.input(i)).collect();
        let read = inputs.clone();
        let sum = cx.derive(move |cx| read.iter().map(|&i| cx[i]).sum::<u64>());
    } => { for k in 0..100 { cx[inputs[k]] += 1; black_box(cx[sum]); } });
    both!("deep chain of 1,000: write + read end (/node)", 1000 * 100, |cx| {
        let head = cx.input(0u64);
        let mut last = cx.derive(move |cx| cx[head] + 1);
        for _ in 0..999 { let prev = last; last = cx.derive(move |cx| cx[prev] + 1); }
        let mut n = 0;
    } => { for _ in 0..100 { n += 1; cx[head] = n; black_box(cx[last]); } });
    both!("diamond through an effect, per transaction", 1_000_000, |cx| {
        let n = cx.input(0u64);
        let doubled = cx.derive(move |cx| cx[n] * 2);
        let tripled = cx.derive(move |cx| cx[n] * 3);
        let sum = cx.derive(move |cx| cx[doubled] + cx[tripled]);
        let delivered = std::rc::Rc::new(std::cell::Cell::new(0u64));
        let d = delivered.clone();
        cx.effect(move |cx| cx[sum], move |_, v| d.set(v));
        cx.flush();
        let mut i = 0;
    } => { for _ in 0..1_000_000 { i += 1; cx.transaction(|cx| cx[n] = i); } black_box(delivered.get()); });
    both!("dependency switching", 1_000_000, |cx| {
        let flag = cx.input(true);
        let a = cx.input(1u64);
        let b = cx.input(2u64);
        let pick = cx.derive(move |cx| if cx[flag] { cx[a] } else { cx[b] });
    } => { for _ in 0..1_000_000 { let f = !cx[flag]; cx[flag] = f; black_box(cx[pick]); } });
    both!("keyed insertion (/insert)", 100_000, |cx| {
        let mut base = 0u32;
    } => { let rows = cx.keyed::<u32, u64>(); for k in 0..100_000 { cx.insert(rows, base + k, 0); } base += 100_000; });
    both!("row mutation + fold + key reader", 1_000_000, |cx| {
        let rows = cx.keyed::<u32, u64>();
        for k in 0..100_000 { cx.insert(rows, k, 0); }
        let total = rows.incremental().sum(cx);
        let one = cx.derive(move |cx| cx.get(rows, &500).copied());
        black_box(cx[total]);
    } => { for i in 0..1_000_000u64 { *cx.get_mut(rows, &((i % 1000) as u32)).unwrap() += 1; black_box((cx[total], cx[one])); } });
    // Writing the value a cell already has: craft_reactive's write and
    // ours by `cx[a] = v` count it as a change (the reader reruns, its
    // cutoff stops there); ours by `set` compares and marks nothing.
    both!("same-value write + read through one derive", 1_000_000, |cx| {
        let a = cx.input(7u64);
        let d = cx.derive(move |cx| cx[a] + 1);
    } => { for _ in 0..1_000_000 { cx[a] = 7; black_box(cx[d]); } });
    {
        let ours = |same: bool| craft_planes::root(|cx| {
            let a = cx.input(7u64);
            let d = cx.derive(move |cx| cx[a] + 1);
            let mut n = 7;
            time(1_000_000, || for _ in 0..1_000_000 { if !same { n += 1; } cx.set(a, n); black_box(cx[d]); })
        });
        println!("{:<62} {:>9} {:>9.1}", "  ours by `set`, the same value", "", ours(true));
        println!("{:<62} {:>9} {:>9.1}", "  ours by `set`, a new value each time", "", ours(false));
    }
    both!("making 100,000 inputs and derives (/pair)", 100_000, |cx| {
    } => { for i in 0..100_000u64 { let x = cx.input(i); let d = cx.derive(move |cx| cx[x] + 1); black_box(d); } });
}
