//! Threads: `cargo run --release --example threads`.
//!
//! craft_reactive's graph is single-threaded (`Cx` is not `Send`): threads
//! each run a graph of their own, and share data by message. reactive_graph's
//! signals are `Send + Sync`: threads can share one. Dioxus's memos keep
//! unsynchronized storage, so they are left out.
//!
//! Each thread does 2,000,000 writes of a cell and reads of a reader of it
//! (the shared column: writes alone); the figure is total operations per
//! second over all threads.

use reactive_graph::{computed::Memo, owner::Owner, signal::RwSignal, traits::*};
use std::hint::black_box;
use std::time::Instant;

const OPS: u64 = 2_000_000;

fn run(threads: usize, work: impl Fn() + Send + Sync + Copy + 'static) -> f64 {
    let start = Instant::now();
    let handles: Vec<_> = (0..threads).map(|_| std::thread::spawn(move || work())).collect();
    for h in handles { h.join().unwrap(); }
    (threads as u64 * OPS) as f64 / start.elapsed().as_secs_f64() / 1e6
}

fn craft_own() {
    craft_reactive::root(|cx| {
        let x = cx.input(0u64);
        let d = cx.derive(move |cx| cx[x] * 2);
        for _ in 0..OPS { cx[x] += 1; black_box(cx[d]); }
    });
}

fn graph_own() {
    let owner = Owner::new();
    owner.set();
    let x = RwSignal::new(0u64);
    let d = Memo::new(move |_| x.get() * 2);
    for _ in 0..OPS { x.update(|v| *v += 1); black_box(d.get()); }
}

fn main() {
    let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
    println!("{cores} hardware threads; million operations per second over all threads\n");
    println!("| threads | craft_reactive (a graph each) | reactive_graph (signals each) | reactive_graph (one shared signal, writes only) |");
    println!("|---|---|---|---|");
    // Kept to the end: a new owner is a child of the one set before it.
    let mut owners = Vec::new();
    for threads in [1, 2, 4, 8] {
        let craft = run(threads, craft_own);
        let graph = run(threads, graph_own);
        // One signal, written by every thread. (Writing and reading it
        // from two threads panics: a read tries its lock without waiting,
        // and reports a held lock as a disposed value.)
        let owner = Owner::new();
        owner.set();
        let x = RwSignal::new(0u64);
        owners.push(owner);
        let start = Instant::now();
        std::thread::scope(|s| for _ in 0..threads { s.spawn(move || for _ in 0..OPS { x.update(|v| *v += 1); }); });
        let shared = (threads as u64 * OPS) as f64 / start.elapsed().as_secs_f64() / 1e6;
        assert_eq!(x.get_untracked(), threads as u64 * OPS, "every shared write landed");
        println!("| {threads} | {craft:.1} | {graph:.1} | {shared:.1} |");
    }
}
