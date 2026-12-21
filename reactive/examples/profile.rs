//! One workload per run, for `valgrind --tool=callgrind`:
//! `cargo build --release --example profile && valgrind --tool=callgrind target/release/examples/profile <workload>`.

use craft_reactive::Chain;
use craft_reactive::root;
use std::hint::black_box;

fn main() {
    let workload = std::env::args().nth(1).unwrap_or_default();
    let n = 100_000u64;
    root(|cx| match workload.as_str() {
        "derive" => {
            let a = cx.input(0u64);
            let d = cx.derive(|cx| cx[a] + 1);
            for i in 0..n { cx[a] = i; black_box(cx[d]); }
        }
        "chain" => {
            let head = cx.input(0u64);
            let mut last = cx.derive(|cx| cx[head] + 1);
            for _ in 0..99 { let prev = last; last = cx.derive(move |cx| cx[prev] + 1); }
            for i in 0..n / 100 { cx[head] = i; black_box(cx[last]); }
        }
        "effect" => {
            let a = cx.input(0u64);
            let d = cx.derive(|cx| cx[a] * 2);
            cx.effect(|cx| cx[d], |_, v| { black_box(v); });
            for i in 0..n { cx.transaction(|cx| cx[a] = i); }
        }
        "fold" => {
            let rows = cx.keyed::<u32, u64>();
            for k in 0..1000 { cx.insert(rows, k, 0); }
            let total = rows.incremental().sum(cx);
            for i in 0..n { *cx.get_mut(rows, &((i % 1000) as u32)).unwrap() += 1; black_box(cx[total]); }
        }
        "group" => {
            let items = cx.keyed::<u32, u32>();
            for k in 0..10_000 { cx.insert(items, k, k % 100); }
            let size_of_7 = cx.project(|cx, out| out.reconcile([((), cx.iter(items).filter(|(_, g)| **g == 7).count())]));
            let size = cx.derive(|cx| cx.get(size_of_7, &()).copied().unwrap_or(0));
            for i in 0..n as u32 { *cx.get_mut(items, &(i % 10_000)).unwrap() = (i / 10_000 + i) % 100; black_box(cx[size]); }
        }
        "insert" => {
            let rows = cx.keyed::<u32, u64>();
            for k in 0..n as u32 { cx.insert(rows, k, 0); }
        }
        _ => eprintln!("workloads: derive chain effect fold group insert"),
    });
}
