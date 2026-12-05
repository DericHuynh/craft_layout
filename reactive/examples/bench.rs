//! The §21 workloads: `cargo run --release --example bench`
//! (`BENCH=keyed` for the workloads whose names contain it).

use craft_reactive::{root, Cx};
use std::hint::black_box;
use std::time::Instant;

/// `BENCH=<part of a name>` runs only the matching workloads' timed parts
/// (their setup still runs), for profiling one at a time.
#[inline(never)]
fn time(name: &str, ops: u64, f: impl FnOnce()) {
    if let Ok(only) = std::env::var("BENCH") && !name.contains(only.as_str()) { return; }
    let start = Instant::now();
    f();
    let ns = start.elapsed().as_nanos() as f64 / ops as f64;
    println!("{name:<44} {ns:>9.1} ns/op");
}

fn main() {
    let (node, edge) = Cx::__sizes();
    println!("node {node} B, edge {edge} B, handle {} B\n", std::mem::size_of::<&craft_reactive::Input<u32>>());
    root(|cx| {
        let a = cx.input(0u64);
        let d = cx.derive(|cx| cx[a] + 1);
        time("scalar write + read through one derive", 1_000_000, || for i in 0..1_000_000 { cx[a] = i; black_box(cx[d]); });
        let v = cx.input(Vec::<u64>::new());
        let len = cx.derive(|cx| cx[v].len());
        time("in-place vector push + read", 1_000_000, || for i in 0..1_000_000 { cx[v].push(i); black_box(cx[len]); });
    });
    root(|cx| {
        let inputs: Vec<_> = (0..10_000u64).map(|i| cx.input(i)).collect();
        let derived: Vec<_> = inputs.iter().map(|&i| cx.derive(move |cx| cx[i] * 2)).collect();
        time("10,000 independent bindings: write all, read all", 10_000, || {
            for (k, &i) in inputs.iter().enumerate() { cx[i] = k as u64 + 1; }
            for &d in &derived { black_box(cx[d]); }
        });
    });
    root(|cx| {
        // Past the caches: 200,000 inputs and as many derived cells.
        let inputs: Vec<_> = (0..200_000u64).map(|i| cx.input(i)).collect();
        let derived: Vec<_> = inputs.iter().map(|&i| cx.derive(move |cx| cx[i] * 2)).collect();
        time("200,000 independent bindings: write all, read all", 200_000 * 5, || for round in 0..5 {
            for (k, &i) in inputs.iter().enumerate() { cx[i] = k as u64 + round; }
            for &d in &derived { black_box(cx[d]); }
        });
    });
    root(|cx| {
        let shared = cx.input(0u64);
        let derived: Vec<_> = (0..10_000u64).map(|k| cx.derive(move |cx| cx[shared] + k)).collect();
        time("10,000 shared bindings: one write, read all", 10_000, || {
            cx[shared] += 1;
            for &d in &derived { black_box(cx[d]); }
        });
    });
    root(|cx| {
        let inputs: Vec<_> = (0..10_000u64).map(|i| cx.input(i)).collect();
        let read = inputs.clone();
        let sum = cx.derive(move |cx| read.iter().map(|&i| cx[i]).sum::<u64>());
        time("one rule reading 10,000 inputs (per read)", 10_000 * 100, || for k in 0..100 { cx[inputs[k]] += 1; black_box(cx[sum]); });
    });
    root(|cx| {
        let head = cx.input(0u64);
        let mut last = cx.derive(|cx| cx[head] + 1);
        for _ in 0..999 { let prev = last; last = cx.derive(move |cx| cx[prev] + 1); }
        time("deep chain of 1,000: write + read end (per node)", 1000 * 100, || for i in 0..100 { cx[head] = i; black_box(cx[last]); });
    });
    let delivered = std::cell::Cell::new(0u64);
    root(|cx| {
        let n = cx.input(0u64);
        let doubled = cx.derive(|cx| cx[n] * 2);
        let tripled = cx.derive(|cx| cx[n] * 3);
        let sum = cx.derive(|cx| cx[doubled] + cx[tripled]);
        let delivered = &delivered;
        cx.effect(|cx| cx[sum], move |_, v| delivered.set(v));
        time("diamond through an effect, per transaction", 1_000_000, || for i in 0..1_000_000 { cx.transaction(|cx| cx[n] = i); });
        black_box(delivered.get());
    });
    root(|cx| {
        let flag = cx.input(true);
        let a = cx.input(1u64);
        let b = cx.input(2u64);
        let pick = cx.derive(|cx| if cx[flag] { cx[a] } else { cx[b] });
        time("dependency switching", 1_000_000, || for _ in 0..1_000_000 { cx[flag] = !cx[flag]; black_box(cx[pick]); });
    });
    root(|cx| {
        let rows = cx.keyed::<u32, u64>();
        time("keyed insertion", 100_000, || for k in 0..100_000 { cx.insert(rows, k, 0); });
        // Filtered out (`BENCH`), the rows are still needed below.
        if cx.get(rows, &0).is_none() { for k in 0..100_000 { cx.insert(rows, k, 0); } }
        let total = cx.fold(rows, |_, v| *v);
        let one = cx.derive(|cx| cx.get(rows, &500).copied());
        time("row mutation + fold + key reader", 1_000_000, || for i in 0..1_000_000u64 {
            *cx.get_mut(rows, &((i % 1000) as u32)).unwrap() += 1;
            black_box((cx[total], cx[one]));
        });
    });
    root(|cx| {
        let items = cx.keyed::<u32, u32>();
        for k in 0..10_000 { cx.insert(items, k, k % 100); }
        let size_of_7 = cx.project(|cx, out| out.reconcile([((), cx.iter(items).filter(|(_, g)| **g == 7).count())]));
        let size = cx.derive(|cx| cx.get(size_of_7, &()).copied().unwrap_or(0));
        time("regroup one of 10,000 entries + read a group (full re-run)", 100_000, || for i in 0..100_000u32 {
            *cx.get_mut(items, &(i % 10_000)).unwrap() = (i / 10_000 + i) % 100;
            black_box(cx[size]);
        });
    });
    root(|cx| {
        let items = cx.keyed::<u32, u32>();
        for k in 0..10_000 { cx.insert(items, k, k % 100); }
        let in_7 = cx.filter_map(items, |_, _, &g| (g == 7).then_some(()));
        let size = cx.fold(in_7, |_, _| 1usize);
        time("regroup one of 10,000 entries + read a group (filter_map + fold)", 1_000_000, || for i in 0..1_000_000u32 {
            *cx.get_mut(items, &(i % 10_000)).unwrap() = (i / 10_000 + i) % 100;
            black_box(cx[size]);
        });
        let doubled = cx.filter_map(items, |_, _, &g| Some(g * 2));
        let one = cx.derive(|cx| cx.get(doubled, &500).copied());
        time("filter_map: one entry changed + key reader", 1_000_000, || for i in 0..1_000_000u32 {
            *cx.get_mut(items, &(i % 10_000)).unwrap() += 1;
            black_box(cx[one]);
        });
    });
        time("root setup and teardown (100 cells)", 10_000, || for _ in 0..10_000 {
        root(|cx| { let a = cx.input(0); for _ in 0..50 { let _ = cx.derive(move |cx| cx[a] + 1); } let _ = cx.input(1); });
    });
}
