//! A multi-level DAG with lateral, cross-level and dynamic reads (the
//! wasm-bench `dag` shape): `flush` against `flush_in` on a pool.
//! `cargo run --release --features std --example dag -- layers width work threads`
use craft_planes::{Cx, Derived, Input, Shared};
use std::hint::black_box;
use std::time::Instant;

fn spin(seed: u32, work: u32) -> u32 { let mut a = seed; for _ in 0..work { a = black_box(a.wrapping_mul(1664525).wrapping_add(1013904223)); } a }
struct Rng(u32);
impl Rng { fn next(&mut self) -> u32 { let mut s = self.0; s ^= s << 13; s ^= s >> 17; s ^= s << 5; self.0 = s; s } }
#[derive(Clone, Copy)]
enum Src { I(Input<u32>), D(Derived<u32>) }
fn get(cx: &Cx<Shared>, s: Src) -> u32 { match s { Src::I(x) => cx[x], Src::D(d) => cx[d] } }

fn main() {
    let a: Vec<u32> = std::env::args().skip(1).map(|a| a.parse().unwrap()).collect();
    let (layers, width, work, threads, inputs) = (a[0], a[1], a[2], a[3] as usize, 8u32);
    let mut cx = Cx::<Shared>::new();
    let xs: Vec<_> = (0..inputs).map(|_| cx.input(0u32)).collect();
    let mut all: Vec<Src> = xs.iter().map(|&x| Src::I(x)).collect();
    let mut r = Rng(12345);
    let cell = |l: u32, i: u32| inputs + l * width + i;
    for l in 0..layers {
        for i in 0..width {
            let ra = if l == 0 { r.next() % inputs } else { cell(l - 1, r.next() % width) };
            let rb = if l > 1 { let ll = r.next() % (l - 1); Some(cell(ll, r.next() % width)) } else { None };
            let rl = if i > 0 { Some(cell(l, r.next() % i)) } else { None };
            let mut pick = || if l == 0 { r.next() % inputs } else { let ll = r.next() % l; cell(ll, r.next() % width) };
            let (c1, c2) = (pick(), pick());
            let id = cell(l, i);
            let (sa, sb, sl, s1, s2) = (all[ra as usize], rb.map(|b| all[b as usize]), rl.map(|b| all[b as usize]), all[c1 as usize], all[c2 as usize]);
            let d = cx.derive(move |cx| {
                let va = get(cx, sa);
                let mut v = va ^ id;
                if let Some(b) = sb { v ^= get(cx, b).rotate_left(7); }
                if let Some(b) = sl { v ^= get(cx, b).rotate_left(13); }
                v ^= if va & 1 == 1 { get(cx, s1) } else { get(cx, s2) }.rotate_left(21);
                spin(v, work)
            });
            all.push(Src::D(d));
        }
    }
    let sum = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
    for i in 0..width {
        let Src::D(d) = all[cell(layers - 1, i) as usize] else { unreachable!() };
        let sum = sum.clone();
        cx.effect(move |cx| cx[d], move |_, v| { sum.fetch_add(v as u64, std::sync::atomic::Ordering::Relaxed); });
    }
    cx.flush();
    let pool = craft_planes::Pool::new(threads.max(1));
    let mut times = Vec::new();
    for v in 1..=16u32 {
        cx.set(xs[(v % inputs) as usize], v);
        let t = Instant::now();
        if threads > 1 { cx.flush_in(&pool) } else if threads == 0 { cx.__flush_with(1, 0) } else { cx.flush() }
        times.push(t.elapsed().as_secs_f64() * 1e3);
    }
    times.sort_by(|a, b| a.partial_cmp(b).unwrap());
    println!("dag {layers}x{width} work {work} threads {threads}: median {:.3} ms, sum {}", times[times.len() / 2], sum.load(std::sync::atomic::Ordering::Relaxed));
}
