//! Sparse updates in a mostly idle graph. Run with `cargo run --release --example graph_scaling`.

use std::{cell::Cell, hint::black_box, rc::Rc, time::Instant};

fn report(workload: &str, slots: usize, affected: usize, mut update: impl FnMut(u64)) {
    let steps = 2_000;
    for version in 1..=20 { update(version); }
    let mut version = 20;
    let mut batches = [0.; 9];
    for batch in &mut batches {
        let start = Instant::now();
        for _ in 0..steps {
            version += 1;
            update(version);
        }
        *batch = start.elapsed().as_secs_f64() * 1e9 / f64::from(steps);
    }
    batches.sort_by(f64::total_cmp);
    let median = batches[batches.len() / 2];
    println!("{workload:<19} n={slots:>7} k={affected:>5}: {median:>10.1} ns/update, {:>8.1} ns/affected", median / affected as f64);
}

fn effects(slots: usize, affected: usize) {
    craft_planes::root(|cx| {
        let hot = cx.input(0u64);
        let idle = cx.input(0u64);
        let observed = Rc::new(Cell::new(0));
        let stride = slots / affected;
        for slot in 0..slots {
            let input = if slot % stride == 0 { hot } else { idle };
            let observed = observed.clone();
            cx.effect(move |cx| cx[input], move |_, value| observed.set(black_box(value)));
        }
        cx.flush();
        report("effect delivery", slots, affected, |version| {
            cx[hot] = version;
            cx.flush();
            assert_eq!(observed.get(), version);
        });
    });
}

fn readers_after_churn(slots: usize, affected: usize) {
    craft_planes::root(|cx| {
        let hot = cx.input(0u64);
        let idle = cx.input(0u64);
        let stride = slots / affected;
        let readers: Vec<_> = (0..slots).map(|_| {
            let active = cx.input(true);
            let reader = cx.derive(move |cx| if cx[active] { cx[hot] } else { cx[idle] });
            black_box(cx[reader]);
            (active, reader)
        }).collect();
        let mut remaining = Vec::with_capacity(affected);
        for (slot, (active, reader)) in readers.into_iter().enumerate() {
            if (slot + 1) % stride == 0 { remaining.push(reader); }
            else { cx[active] = false; black_box(cx[reader]); }
        }
        report("readers after churn", slots, affected, |version| {
            cx[hot] = version;
            for &reader in &remaining { assert_eq!(black_box(cx[reader]), version); }
        });
    });
}

fn main() {
    for n in [1_024, 16_384, 262_144] {
        for k in [1, 8, 64] { effects(n, k); }
        effects(n, n.min(1_024));
        for k in [1, 8, 64] { readers_after_churn(n, k); }
    }
}
