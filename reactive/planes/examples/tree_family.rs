//! A tree's inherited values as one family (each member reads its parent's
//! member and its own style), settled on one thread and on a pool, against a
//! plain walk. `cargo run --release --features std --example tree_family`

use craft_planes::{Cx, Shared};
use std::hint::black_box;
use std::time::Instant;

fn step(parent: u64, own: u64, work: u32) -> u64 {
    let mut a = parent ^ own;
    for _ in 0..work { a = black_box(a.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407)); }
    a
}

fn main() {
    let threads: Vec<usize> = vec![1, 2, 4];
    for &(n, fan, work) in &[(50_000usize, 20usize, 20u32), (50_000, 20, 200), (5_000, 10, 200)] {
        // Parent of i: (i - 1) / fan (the root, 0).
        let parent = move |i: u64| (i > 0).then(|| (i - 1) / fan as u64);
        let make = || {
            let mut cx = Cx::<Shared>::new();
            let root = cx.input(1u64);
            let styles = cx.keyed::<u64, u64>();
            cx.transaction(|cx| for i in 0..n as u64 { cx.insert(styles, i, i * 7); });
            // The family reads its own members: its handle, set once made.
            let me = std::sync::Arc::new(std::sync::OnceLock::new());
            let m = me.clone();
            let fam = cx.family(move |cx: &Cx<Shared>, &i: &u64| {
                let own = *cx.get(styles, &i).unwrap();
                let p = match parent(i) { None => cx[root], Some(p) => *cx.at(*m.get().unwrap(), &p) };
                step(p, own, work)
            });
            me.set(fam).unwrap();
            (cx, root, fam)
        };
        let mut line = format!("{n} elements, fan {fan}, work {work}:");
        // A walk: parents first.
        {
            let mut vals = vec![0u64; n];
            let t = Instant::now();
            for r in 0..5u64 { for i in 0..n { vals[i] = step(parent(i as u64).map_or(r, |p| vals[p as usize]), i as u64 * 7, work); } }
            line += &format!(" walk {:6.1}ns", t.elapsed().as_nanos() as f64 / (5 * n) as f64);
        }
        for &t_n in &threads {
            let (mut cx, root, fam) = make();
            for i in 0..n as u64 { black_box(cx.at(fam, &i)); }
            let mut best = f64::MAX;
            for r in 0..5u64 {
                cx[root] = r + 2;
                let t = Instant::now();
                cx.settle_on(t_n);
                for i in (0..n as u64).step_by(97) { black_box(cx.at(fam, &i)); }
                best = best.min(t.elapsed().as_nanos() as f64 / n as f64);
            }
            line += &format!(" settle({t_n}) {best:6.1}ns");
        }
        println!("{line}  runs {:?}", craft_planes::__parallel_runs());
    }
}
