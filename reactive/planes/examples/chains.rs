//! Deep chains: `flush` on one thread against `flush_in` on a pool.
//! `cargo run --release --features std --example chains`
use craft_planes::{Cx, Shared};
use std::hint::black_box;
use std::time::Instant;

fn spin(seed: u32, work: u32) -> u32 { let mut a = seed; for _ in 0..work { a = black_box(a.wrapping_mul(1664525).wrapping_add(1013904223)); } a }

fn main() {
    let args: Vec<u32> = std::env::args().skip(1).map(|a| a.parse().unwrap()).collect();
    let (chains, depth, work, threads) = (args[0], args[1], args[2], args[3] as usize);
    let mut cx = Cx::<Shared>::new();
    let x = cx.input(0u32);
    for c in 0..chains {
        let first = c * depth;
        let mut prev = cx.derive(move |cx| spin(cx[x] ^ first, work));
        for k in 1..depth { let p = prev; let seed = first + k; prev = cx.derive(move |cx| spin(cx[p] ^ seed, work)); }
        let last = prev;
        cx.effect(move |cx| cx[last], |_, v| { black_box(v); });
    }
    cx.flush();
    let pool = craft_planes::Pool::new(threads.max(1));
    for v in 1..4 {
        cx.set(x, v);
        let t = Instant::now();
        if threads > 1 { cx.flush_in(&pool) } else if threads == 0 { cx.__flush_with(1, 0) } else { cx.flush() }
        println!("{:?} runs {:?}", t.elapsed(), craft_planes::__parallel_runs());
    }
}
