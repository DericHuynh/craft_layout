//! cargo run --release --example notifications > notifications.csv
//! Time invalidation and flushing separately. A direct effect reads the
//! input, a derived effect reads its identity projection, and an unchanged
//! projection suppresses delivery. Watch uses on_change on the projection.
//! The clock overhead matters for small subscriber counts.
use craft_planes::Cx;
use std::{cell::Cell, hint::black_box, rc::Rc, time::Instant};

fn main() {
    println!("observers,plan,round,mark,flush");
    for n in [1, 8, 32, 64, 512, 4096] {
        for plan in ["direct", "derived", "unchanged", "watch"] {
            let mut cx: Cx = Cx::new();
            let input = cx.input(0u64);
            let mask = black_box(if plan == "unchanged" { 0 } else { u64::MAX });
            let cell = cx.derive(move |cx| cx[input] & mask);
            let counter = Rc::new(Cell::new(0u64));
            for _ in 0..n {
                let count = counter.clone();
                match plan {
                    "direct" => {
                        cx.effect(move |cx| cx[input], move |_, x| count.set(count.get() + x))
                    }
                    "watch" => cx.on_change(cell, move |cx| count.set(count.get() + cx[cell])),
                    _ => cx.effect(move |cx| cx[cell], move |_, x| count.set(count.get() + x)),
                };
            }
            cx.flush();
            let steps = (131072 / n).min(4096);
            for round in 0..10 {
                let mut mark = 0;
                let mut flush = 0;
                counter.set(0);
                for i in 1..=steps {
                    let start = Instant::now();
                    cx[input] = i;
                    let mid = Instant::now();
                    cx.flush();
                    flush += mid.elapsed().as_nanos();
                    mark += (mid - start).as_nanos();
                }
                assert_eq!(
                    counter.get(),
                    if plan == "unchanged" {
                        0
                    } else {
                        n * steps * (steps + 1) / 2
                    }
                );
                if round != 0 {
                    println!(
                        "{n},{plan},{round},{},{}",
                        mark as f64 / steps as f64,
                        flush as f64 / steps as f64
                    );
                }
            }
        }
    }
}
