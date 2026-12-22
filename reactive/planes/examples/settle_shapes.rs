//! `settle` on several threads against reads on one, by the graph's shape:
//! where cells are cheap and wait on each other, threads have little to do
//! at once and much to tell each other.
//! `cargo run --release --features std --example settle_shapes [threads]`

use craft_planes::{Cx, Derived, Shared};
use std::hint::black_box;
use std::time::Instant;

fn spin(seed: u64, work: u32) -> u64 {
    let mut a = seed;
    for _ in 0..work { a = black_box(a.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407)); }
    a
}

/// `layers` of `width` cells, each reading `reads` of the layer before
/// (the first: an input).
fn layered(width: usize, layers: usize, reads: usize, work: u32) -> (Cx<Shared>, craft_planes::Input<u64>, Vec<Derived<u64>>) {
    let mut cx = Cx::<Shared>::new();
    let x = cx.input(1u64);
    let mut all: Vec<Derived<u64>> = Vec::new();
    for l in 0..layers {
        for i in 0..width {
            let from: Vec<_> = if l == 0 { vec![] } else { (0..reads).map(|r| all[(l - 1) * width + (i + r * 7) % width]).collect() };
            let c = cx.derive(move |cx| { let mut a = 0; if from.is_empty() { a = cx[x].wrapping_mul(2 * i as u64 + 1); } for f in &from { a = a.wrapping_add(cx[*f]); } spin(a, work) });
            all.push(c);
        }
    }
    (cx, x, all)
}

fn main() {
    let threads: usize = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(4);
    println!("{:44} {:>9} {:>9} {:>7}", "ns per cell", "reads", format!("{threads} thr"), "ratio");
    for (name, width, layers, reads) in [("wide: one layer", 40_000, 1, 1), ("grid: 40 layers of 1,000", 1_000, 40, 2), ("grid: 400 layers of 100", 100, 400, 2), ("narrow: 10,000 layers of 4", 4, 10_000, 2), ("one chain of 20,000", 1, 20_000, 1), ("small: 4 layers of 100", 100, 4, 2), ("small: one layer of 300", 300, 1, 1)] {
        for work in [1, 30, 300, 3000] {
            if work == 3000 && width * layers > 1000 { continue; }
            let cells = (width * layers) as f64;
            let mut best = [f64::MAX; 2];
            for (k, best) in best.iter_mut().enumerate() {
                let (mut cx, x, all) = layered(width, layers, reads, work);
                for &d in &all { black_box(cx[d]); }
                for r in 0..if work < 300 { 15 } else { 6 } {
                    cx[x] = r + 2;
                    let t = Instant::now();
                    if k == 1 { cx.settle_on(threads); }
                    for &d in &all { black_box(cx[d]); }
                    *best = best.min(t.elapsed().as_nanos() as f64 / cells);
                }
            }
            println!("{:44} {:9.1} {:9.1} {:6.2}x", format!("{name}, {work} steps"), best[0], best[1], best[0] / best[1]);
        }
    }
}
