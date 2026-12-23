//! Maintenance across a tree capacity boundary, block splits, and removals.
//! Run with cargo run --release --example ordered_costs
use craft_planes::{Cx, host::Ranked};
use std::{cell::Cell, hint::black_box, rc::Rc, time::Instant};

fn main() {
    println!("case,n,round,ns_per_edit,joins");
    for n in [4096u32, 65536, 262144] {
        for round in 0..7 {
            let mut cx: Cx = Cx::new();
            let rows = cx.keyed_dense::<u32, u64>(|i| *i);
            let calls = Rc::new(Cell::new(0usize));
            let count = calls.clone();
            let total = rows.incremental_iter().fold(&mut cx, 0, move |a, b| {
                count.set(count.get() + 1);
                a + b
            });
            // Reserve source slots first to isolate fold storage growth.
            for i in 0..=n {
                cx.insert(rows, i, 1);
            }
            cx.remove(rows, &n);
            assert_eq!(cx[total], n as u64);
            calls.set(0);
            let t = Instant::now();
            cx.insert(rows, n, 1);
            let v = black_box(cx[total]);
            let ns = t.elapsed().as_nanos();
            assert_eq!(v, n as u64 + 1);
            println!("grow,{n},{round},{ns},{}", calls.get());
            let mut ranked = Ranked::from_sorted((0..n).map(|i| i * 2));
            let t = Instant::now();
            for i in 0..n {
                assert!(ranked.insert(i * 2 + 1));
            }
            println!(
                "rank_insert,{n},{round},{:.2},0",
                t.elapsed().as_nanos() as f64 / n as f64
            );
            assert_eq!(ranked.nth(n as usize), Some(&n));
            let t = Instant::now();
            for i in 0..n {
                assert!(ranked.remove(&i));
            }
            println!(
                "rank_remove,{n},{round},{:.2},0",
                t.elapsed().as_nanos() as f64 / n as f64
            );
            assert!(ranked.iter().copied().eq(n..2 * n));
        }
    }
}
