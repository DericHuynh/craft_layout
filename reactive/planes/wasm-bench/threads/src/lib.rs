//! craft_planes' `flush_in` on a rayon pool whose threads are workers the
//! host starts (`spawn`, imported): each worker instantiates this module on
//! the same shared memory, gives itself a stack and thread-locals, and
//! runs its rayon thread (`worker_entry`). `bench.mjs` drives it.
#![cfg(target_arch = "wasm32")]

use craft_planes::{Cx, Input, Pool, Shared};
use std::hint::black_box;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

#[link(wasm_import_module = "env")]
unsafe extern "C" {
    fn now() -> f64;
    /// Starts a worker that will call `worker_entry(builder)`.
    fn spawn(builder: u32);
}

/// Memory for a worker's stack or thread-locals (never freed).
#[unsafe(no_mangle)]
pub extern "C" fn alloc(size: u32, align: u32) -> u32 {
    let layout = std::alloc::Layout::from_size_align(size as usize, align.max(16) as usize).unwrap();
    unsafe { std::alloc::alloc_zeroed(layout) as u32 }
}

/// A worker's body: its rayon thread, until the pool ends.
#[unsafe(no_mangle)]
pub extern "C" fn worker_entry(builder: u32) {
    let builder = unsafe { Box::from_raw(builder as *mut rayon_core::ThreadBuilder) };
    builder.run();
}

static POOL: OnceLock<Pool> = OnceLock::new();

/// The pool of `threads` workers (`spawn` called for each, here).
#[unsafe(no_mangle)]
pub extern "C" fn make_pool(threads: u32) {
    POOL.get_or_init(|| {
        let pool = rayon_core::ThreadPoolBuilder::new()
            .num_threads(threads as usize)
            .spawn_handler(|b| { unsafe { spawn(Box::into_raw(Box::new(b)) as u32) }; Ok(()) })
            .build()
            .expect("the pool");
        Pool::from_rayon(pool)
    });
}

/// Effect runs and the sum of what they saw, since `reset`.
static RUNS: AtomicU64 = AtomicU64::new(0);
static SUM: AtomicU64 = AtomicU64::new(0);
fn saw(v: u32) { RUNS.fetch_add(1, Relaxed); SUM.fetch_add(v as u64, Relaxed); }
#[unsafe(no_mangle)]
pub extern "C" fn reset() { RUNS.store(0, Relaxed); SUM.store(0, Relaxed); }
#[unsafe(no_mangle)]
pub extern "C" fn runs() -> f64 { RUNS.load(Relaxed) as f64 }
#[unsafe(no_mangle)]
pub extern "C" fn checksum() -> f64 { SUM.load(Relaxed) as f64 }

/// A rule of `work` steps of a 32-bit LCG (Math.imul on the Solid side).
fn spin(seed: u32, work: u32) -> u32 {
    let mut a = seed;
    for _ in 0..work { a = black_box(a.wrapping_mul(1664525).wrapping_add(1013904223)); }
    a
}

/// `cells` effects over one input, effect `i` computing `spin(x ^ i, work)`.
pub struct Graph { cx: Cx<Shared>, x: Input<u32> }

#[unsafe(no_mangle)]
pub extern "C" fn graph(cells: u32, work: u32) -> *mut Graph {
    let mut cx = Cx::<Shared>::new();
    let x = cx.input(0u32);
    for i in 0..cells { cx.effect(move |cx| spin(cx[x] ^ i, work), |_, v| saw(v)); }
    cx.flush();
    Box::into_raw(Box::new(Graph { cx, x }))
}

/// `chains` chains of `depth` derived cells over one input, cell `k` of
/// chain `c` computing `spin(prev ^ (c * depth + k), work)`, an effect on
/// each chain's last cell.
#[unsafe(no_mangle)]
pub extern "C" fn chains(chains: u32, depth: u32, work: u32) -> *mut Graph {
    let mut cx = Cx::<Shared>::new();
    let x = cx.input(0u32);
    for c in 0..chains {
        let first = c * depth;
        let mut prev = cx.derive(move |cx| spin(cx[x] ^ first, work));
        for k in 1..depth {
            let p = prev;
            let seed = first + k;
            prev = cx.derive(move |cx| spin(cx[p] ^ seed, work));
        }
        let last = prev;
        cx.effect(move |cx| cx[last], |_, v| saw(v));
    }
    cx.flush();
    Box::into_raw(Box::new(Graph { cx, x }))
}

#[unsafe(no_mangle)]
pub extern "C" fn drop_graph(g: *mut Graph) { drop(unsafe { Box::from_raw(g) }); }

/// `iters` writes from `from`, each delivered: on the pool with `pooled`,
/// else on this thread (`flush`). Milliseconds.
#[unsafe(no_mangle)]
pub extern "C" fn run(g: *mut Graph, from: u32, iters: u32, pooled: u32) -> f64 {
    let g = unsafe { &mut *g };
    let pool = (pooled != 0).then(|| POOL.get().expect("make_pool first"));
    let t = unsafe { now() };
    for i in 0..iters {
        g.cx.set(g.x, from + i + 1);
        match pool { Some(p) => g.cx.flush_in(p), None => g.cx.flush() }
    }
    unsafe { now() - t }
}

/// Rules that start reading a derived cell they never read (a stop on a
/// pool thread: it unwinds), settled with `pooled` or on this thread: the
/// sum of their values, the same both ways.
#[unsafe(no_mangle)]
pub extern "C" fn stops(pooled: u32) -> f64 {
    let mut cx = Cx::<Shared>::new();
    let x = cx.input(0u32);
    let base: Vec<_> = (0..2000u32).map(|i| cx.derive(move |cx| cx[x].wrapping_mul(7) ^ i)).collect();
    let tops: Vec<_> = (0..2000usize).map(|i| { let b = base[(i * 7) % 2000]; cx.derive(move |cx| if cx[x] > 0 { cx[b].wrapping_add(i as u32) } else { 1 }) }).collect();
    for &t in &tops { black_box(cx[t]); }
    cx.set(x, 3);
    match (pooled != 0).then(|| POOL.get().expect("make_pool first")) { Some(p) => cx.settle_in(p), None => cx.settle_on(1) }
    tops.iter().map(|&t| cx[t] as f64).sum()
}

/// The graph generator's xorshift (the same in `threads.mjs`).
struct Rng(u32);
impl Rng { fn next(&mut self) -> u32 { let mut s = self.0; s ^= s << 13; s ^= s >> 17; s ^= s << 5; self.0 = s; s } }

/// A cell's reads: `a` (gates the dynamic read), `b` across layers, `lat`
/// in its own layer, `c1`/`c2` the dynamic pair; inputs are ids
/// `0..inputs`, cell (l, i) is `inputs + l * width + i`.
#[derive(Clone, Copy)]
pub struct Reads { a: u32, b: Option<u32>, lat: Option<u32>, c1: u32, c2: u32 }

/// The DAG's reads, layer by layer (see `threads.mjs`'s `dagReads`).
pub fn dag_reads(layers: u32, width: u32, inputs: u32, seed: u32) -> Vec<Reads> {
    let mut r = Rng(seed);
    let mut out = Vec::with_capacity((layers * width) as usize);
    let cell = |l: u32, i: u32| inputs + l * width + i;
    for l in 0..layers {
        for i in 0..width {
            let a = if l == 0 { r.next() % inputs } else { cell(l - 1, r.next() % width) };
            let b = if l > 1 { let ll = r.next() % (l - 1); Some(cell(ll, r.next() % width)) } else { None };
            let lat = if i > 0 { Some(cell(l, r.next() % i)) } else { None };
            let pick = |r: &mut Rng| if l == 0 { r.next() % inputs } else { let ll = r.next() % l; cell(ll, r.next() % width) };
            let c1 = pick(&mut r);
            let c2 = pick(&mut r);
            out.push(Reads { a, b, lat, c1, c2 });
        }
    }
    out
}

#[derive(Clone, Copy)]
enum Src { I(Input<u32>), D(craft_planes::Derived<u32>) }
fn get(cx: &Cx<Shared>, s: Src) -> u32 { match s { Src::I(x) => cx[x], Src::D(d) => cx[d] } }

/// A multi-level DAG over `inputs` inputs: each cell reads the layer
/// before, a cell of an earlier layer, an earlier cell of its own layer,
/// and one of two earlier cells chosen by a value it read (dynamic);
/// effects on the last layer.
pub struct Dag { cx: Cx<Shared>, xs: Vec<Input<u32>> }

#[unsafe(no_mangle)]
pub extern "C" fn dag(layers: u32, width: u32, inputs: u32, work: u32, seed: u32) -> *mut Dag {
    let mut cx = Cx::<Shared>::new();
    let xs: Vec<_> = (0..inputs).map(|_| cx.input(0u32)).collect();
    let mut all: Vec<Src> = xs.iter().map(|&x| Src::I(x)).collect();
    for (k, rd) in dag_reads(layers, width, inputs, seed).into_iter().enumerate() {
        let id = inputs + k as u32;
        let (a, b, lat, c1, c2) = (all[rd.a as usize], rd.b.map(|b| all[b as usize]), rd.lat.map(|l| all[l as usize]), all[rd.c1 as usize], all[rd.c2 as usize]);
        let d = cx.derive(move |cx| {
            let va = get(cx, a);
            let mut v = va ^ id;
            if let Some(b) = b { v ^= get(cx, b).rotate_left(7); }
            if let Some(l) = lat { v ^= get(cx, l).rotate_left(13); }
            v ^= if va & 1 == 1 { get(cx, c1) } else { get(cx, c2) }.rotate_left(21);
            spin(v, work)
        });
        all.push(Src::D(d));
    }
    for i in 0..width {
        let Src::D(d) = all[(inputs + (layers - 1) * width + i) as usize] else { unreachable!() };
        cx.effect(move |cx| cx[d], |_, v| saw(v));
    }
    cx.flush();
    Box::into_raw(Box::new(Dag { cx, xs }))
}

#[unsafe(no_mangle)]
pub extern "C" fn drop_dag(g: *mut Dag) { drop(unsafe { Box::from_raw(g) }); }

/// `iters` writes from `from`: write `v` sets input `v % inputs` to `v`.
#[unsafe(no_mangle)]
pub extern "C" fn run_dag(g: *mut Dag, from: u32, iters: u32, pooled: u32) -> f64 {
    let g = unsafe { &mut *g };
    let pool = (pooled != 0).then(|| POOL.get().expect("make_pool first"));
    let n = g.xs.len() as u32;
    let t = unsafe { now() };
    for i in 0..iters {
        let v = from + i + 1;
        g.cx.set(g.xs[(v % n) as usize], v);
        match pool { Some(p) => g.cx.flush_in(p), None => g.cx.flush() }
    }
    unsafe { now() - t }
}
