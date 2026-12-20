//! `settle` on several threads against reads on one.
//! `cargo run --release --features std --example parallel`

use craft_planes::{Cx, Shared};
use std::hint::black_box;
use std::time::Instant;

/// A rule costing about `work` multiply-adds.
fn spin(seed: u64, work: u32) -> u64 {
    let mut a = seed;
    for _ in 0..work { a = black_box(a.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407)); }
    a
}

fn bench(cells: usize, work: u32, threads: &[usize]) {
    let t = Instant::now();
    for i in 0..10_000 { black_box(spin(i, work)); }
    let rule = t.elapsed().as_nanos() as f64 / 10_000.0;
    let name = format!("{cells} cells, a {rule:.0} ns rule");
    let make = || {
        let mut cx = Cx::<Shared>::new();
        let x = cx.input(1u64);
        let ds: Vec<_> = (0..cells as u64).map(|i| cx.derive(move |cx| spin(cx[x] ^ i, work))).collect();
        (cx, x, ds)
    };
    let per = |t: std::time::Duration| t.as_nanos() as f64 / cells as f64;
    let mut line = format!("{name:44}");
    // Reads on one thread.
    {
        let (mut cx, x, ds) = make();
        for &d in &ds { black_box(cx[d]); }
        let mut best = f64::MAX;
        for r in 0..5u64 {
            cx[x] = r + 2;
            let t = Instant::now();
            for &d in &ds { black_box(cx[d]); }
            best = best.min(per(t.elapsed()));
        }
        line += &format!(" {best:8.1}");
    }
    for &n in threads {
        let (mut cx, x, ds) = make();
        cx.settle_on(n);
        let mut best = f64::MAX;
        for r in 0..5u64 {
            cx[x] = r + 2;
            let t = Instant::now();
            cx.settle_on(n);
            for &d in &ds { black_box(cx[d]); }
            best = best.min(per(t.elapsed()));
        }
        line += &format!(" {best:8.1}");
    }
    println!("{line}");
}

/// Effects over one input, each compute a rule of `work`: a transaction
/// (`flush`) against `flush_in` on a pool.
fn bench_effects(cells: usize, work: u32, threads: &[usize]) {
    let make = || {
        let mut cx = Cx::<Shared>::new();
        let x = cx.input(1u64);
        for i in 0..cells as u64 { cx.effect(move |cx| spin(cx[x] ^ i, work), |_, v| { black_box(v); }); }
        cx.flush();
        (cx, x)
    };
    let per = |t: std::time::Duration| t.as_nanos() as f64 / cells as f64;
    let t = Instant::now();
    for i in 0..10_000 { black_box(spin(i, work)); }
    let rule = t.elapsed().as_nanos() as f64 / 10_000.0;
    let mut line = format!("{:44}", format!("{cells} effects, a {rule:.0} ns compute"));
    {
        let (mut cx, x) = make();
        let mut best = f64::MAX;
        for r in 0..5u64 { cx[x] = r + 2; let t = Instant::now(); cx.flush(); best = best.min(per(t.elapsed())); }
        line += &format!(" {best:8.1}");
    }
    for &n in threads {
        let pool = craft_planes::Pool::new(n);
        let (mut cx, x) = make();
        let mut best = f64::MAX;
        for r in 0..5u64 { cx[x] = r + 2; let t = Instant::now(); cx.flush_in(&pool); best = best.min(per(t.elapsed())); }
        line += &format!(" {best:8.1}");
    }
    println!("{line}");
}

fn main() {
    let max = std::thread::available_parallelism().map_or(1, |n| n.get());
    let threads = [1, 2, 4, 8, max];
    println!("ns per cell, then read all          {:>8}{}", "reads", threads.iter().map(|t| format!(" {:>8}", format!("{t} thr"))).collect::<String>());
    bench(10_000, 1, &threads);
    bench(100_000, 1, &threads);
    bench(10_000, 30, &threads);
    bench(100_000, 30, &threads);
    bench(10_000, 300, &threads);
    bench(1_000, 3000, &threads);
    println!("ns per effect, write + flush            {:>8}{}", "flush", threads.iter().map(|t| format!(" {:>8}", format!("{t} thr"))).collect::<String>());
    bench_effects(100_000, 1, &threads);
    bench_effects(10_000, 300, &threads);
}
