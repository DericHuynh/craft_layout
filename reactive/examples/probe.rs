//! One scenario at a time, for callgrind: `PROBE=<name> N=<iterations>
//! target/release/examples/probe`. N=0 runs the setup alone, so the
//! difference over N is the cost per iteration.

use craft_reactive::{model, root};
use std::hint::black_box;

model! {
    #[derive(Clone, PartialEq, Debug, Default)]
    pub struct M: MCells { pub a: u64, pub b: u64 }
}

fn main() {
    let probe = std::env::var("PROBE").unwrap_or_default();
    let n: u64 = std::env::var("N").ok().and_then(|n| n.parse().ok()).unwrap_or(100_000);
    root(|cx| match probe.as_str() {
        // A field written, its reader and a sibling's read back.
        "field" => {
            let m = cx.model(M::default());
            let (a, b) = (cx.derive(move |cx| cx[m.a]), cx.derive(move |cx| cx[m.b]));
            black_box((cx[a], cx[b]));
            for _ in 0..n { cx[m.a] += 1; black_box((cx[a], cx[b])); }
        }
        // A write, then a reader that reads it once.
        "tracked" => {
            let x = cx.input(0u64);
            let d = cx.derive(move |cx| cx[x]);
            black_box(cx[d]);
            for _ in 0..n { cx[x] += 1; black_box(cx[d]); }
        }
        // A chain of 1,000 readers: write the head, read the tail.
        "chain" => {
            let head = cx.input(0u64);
            let mut last = cx.derive(move |cx| cx[head] + 1);
            for _ in 1..1000 { let prev = last; last = cx.derive(move |cx| cx[prev] + 1); }
            black_box(cx[last]);
            for _ in 0..n / 1000 { cx[head] += 1; black_box(cx[last]); }
        }
        // 100 readers of one cell and a sink over them.
        "diamond" => {
            let src = cx.input(0u64);
            let mids: Vec<_> = (0..100u64).map(|k| cx.derive(move |cx| cx[src] + k)).collect();
            let sink = cx.derive(move |cx| mids.iter().map(|&m| cx[m]).sum::<u64>());
            black_box(cx[sink]);
            for _ in 0..n / 100 { cx[src] += 1; black_box(cx[sink]); }
        }
        // Making cells and readers (N of them), read once.
        "create" => {
            let v: Vec<_> = (0..n).map(|i| { let x = cx.input(i); cx.derive(move |cx| cx[x] * 2) }).collect();
            for &d in &v { black_box(cx[d]); }
        }
        // A reader whose dependencies change: the first 10 or 90 of 100.
        "restructure" => {
            let xs: Vec<_> = (0..100u64).map(|i| cx.input(i)).collect();
            let k = cx.input(10usize);
            let d = cx.derive(move |cx| xs[..cx[k]].iter().map(|&x| cx[x]).sum::<u64>());
            black_box(cx[d]);
            for _ in 0..n / 100 { cx[k] = 100 - cx[k]; black_box(cx[d]); }
        }
        // An effect over two cells, ten writes per transaction.
        "transaction" => {
            let m = cx.model(M::default());
            cx.effect(move |cx| cx[m.a] + cx[m.b], |_, s| { black_box(s); });
            for _ in 0..n / 10 { cx.transaction(|cx| for i in 0..10 { if i % 2 == 0 { cx[m.a] += 1 } else { cx[m.b] += 1 } }); }
        }
        other => panic!("unknown probe {other:?}"),
    });
}
