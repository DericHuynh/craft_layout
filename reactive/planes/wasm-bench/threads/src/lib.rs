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
