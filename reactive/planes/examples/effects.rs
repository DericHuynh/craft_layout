//! Effects over one input on a pool: ns per effect, median of `reps` writes.
//! `cargo run --release --features std --example effects -- 100000 1 4 50`
//! (cells, work, threads, reps; threads 0 = `flush` on this thread).

use craft_planes::{Cx, Shared};
use std::hint::black_box;
use std::time::Instant;

fn spin(seed: u64, work: u32) -> u64 {
    let mut a = seed;
    for _ in 0..work { a = black_box(a.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407)); }
    a
}

fn main() {
    let a: Vec<usize> = std::env::args().skip(1).map(|s| s.parse().unwrap()).collect();
    let (cells, work, threads, reps) = (a.first().copied().unwrap_or(100_000), a.get(1).copied().unwrap_or(1) as u32, a.get(2).copied().unwrap_or(4), a.get(3).copied().unwrap_or(50));
    let mut cx = Cx::<Shared>::new();
    let x = cx.input(1u64);
    for i in 0..cells as u64 { cx.effect(move |cx| spin(cx[x] ^ i, work), |_, v| { black_box(v); }); }
    cx.flush();
    let pool = (threads > 0).then(|| craft_planes::Pool::new(threads));
    let mut t = Vec::new();
    for r in 0..reps as u64 + 5 {
        cx[x] = r + 2;
        let s = Instant::now();
        match &pool { Some(p) => cx.flush_in(p), None => cx.flush() }
        if r >= 5 { t.push(s.elapsed().as_nanos() as f64 / cells as f64); }
    }
    t.sort_by(|a, b| a.partial_cmp(b).unwrap());
    println!("{cells} effects, work {work}, threads {threads}: {:.1} ns per effect (median), {:.1} best", t[t.len() / 2], t[0]);
}
