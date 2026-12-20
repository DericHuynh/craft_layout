//! Memory and allocations, measured by a counting allocator:
//! `cargo run --release --example memory`.
//!
//! Bytes are what the heap holds afterwards (spare capacity of growing
//! arenas included, which is real memory); allocations are calls to the
//! allocator. Each figure is over many items, divided.

use dioxus_signals::{ReadableExt, Signal, WritableExt};
use dioxus_stores::Store as DxStore;
use reactive_compare::*;
use reactive_graph::{computed::Memo, effect::{ImmediateEffect, batch}, owner::Owner, signal::RwSignal, traits::*};
use reactive_stores::Store as LxStore;
use std::alloc::{GlobalAlloc, Layout, System};
use std::hint::black_box;
use std::sync::atomic::{AtomicIsize, AtomicUsize, Ordering::Relaxed};

struct Counting;
static LIVE: AtomicIsize = AtomicIsize::new(0);
static CALLS: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 { LIVE.fetch_add(l.size() as isize, Relaxed); CALLS.fetch_add(1, Relaxed); unsafe { System.alloc(l) } }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) { LIVE.fetch_sub(l.size() as isize, Relaxed); unsafe { System.dealloc(p, l) } }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        LIVE.fetch_add(n as isize - l.size() as isize, Relaxed); CALLS.fetch_add(1, Relaxed); unsafe { System.realloc(p, l, n) }
    }
}

#[global_allocator]
static A: Counting = Counting;

/// Heap bytes and allocator calls `f` leaves behind / makes.
fn measure<R>(f: impl FnOnce() -> R) -> (isize, usize, R) {
    let (b, c) = (LIVE.load(Relaxed), CALLS.load(Relaxed));
    let r = f();
    (LIVE.load(Relaxed) - b, CALLS.load(Relaxed) - c, r)
}

const N: usize = 100_000;
const K: usize = 1_000;

struct Row { name: &'static str, craft: String, graph: String, stores: String, dioxus: String, plain: String }

fn per(bytes: isize, calls: usize, n: usize) -> String { format!("{:.1} B, {:.2} allocs", bytes as f64 / n as f64, calls as f64 / n as f64) }

fn main() {
    let _owner = Owner::new();
    _owner.set();
    let dom = dioxus_dom();
    let dx = |f: &mut dyn FnMut()| dom.in_scope(dioxus_core::ScopeId::ROOT, || f());
    let mut rows = Vec::new();

    // A signal (u64), made and kept.
    let craft = craft_reactive::root(|cx| { let (b, c, v) = measure(|| (0..N as u64).map(|i| cx.input(i)).collect::<Vec<_>>()); let vb = (v.capacity() * 8) as isize; per(b - vb, c - 1, N) });
    let graph = { let (b, c, v) = measure(|| (0..N as u64).map(RwSignal::new).collect::<Vec<_>>()); let vb = (v.capacity() * size_of::<RwSignal<u64>>()) as isize; per(b - vb, c - 1, N) };
    let mut dioxus = String::new();
    dx(&mut || { let (b, c, v) = measure(|| (0..N as u64).map(Signal::new).collect::<Vec<_>>()); let vb = (v.capacity() * size_of::<Signal<u64>>()) as isize; dioxus = per(b - vb, c - 1, N); std::mem::forget(v); });
    let plain = { let (b, c, v) = measure(|| (0..N as u64).collect::<Vec<_>>()); let _ = v; per(b, c, N) };
    rows.push(Row { name: "per signal (u64)", craft, graph: graph.clone(), stores: graph, dioxus, plain });

    // A derived value reading one signal, after its first read.
    let craft = craft_reactive::root(|cx| { let x = cx.input(1u64); let (b, c, v) = measure(|| { let v: Vec<_> = (0..N as u64).map(|k| cx.derive(move |cx| cx[x] + k)).collect(); for &d in &v { black_box(cx[d]); } v }); let vb = (v.capacity() * 8) as isize; per(b - vb, c - 1, N) });
    let graph = { let x = RwSignal::new(1u64); let (b, c, v) = measure(|| { let v: Vec<_> = (0..N as u64).map(|k| Memo::new(move |_| x.get() + k)).collect(); for d in &v { black_box(d.get()); } v }); let vb = (v.capacity() * size_of::<Memo<u64>>()) as isize; per(b - vb, c - 1, N) };
    let mut dioxus = String::new();
    dx(&mut || { let x = Signal::new(1u64); let (b, c, v) = measure(|| { let v: Vec<_> = (0..N as u64).map(|k| dioxus_signals::Memo::new(move || x.cloned() + k)).collect(); for d in &v { black_box(d.cloned()); } v }); let vb = (v.capacity() * size_of::<dioxus_signals::Memo<u64>>()) as isize; dioxus = per(b - vb, c - 1, N); std::mem::forget(v); });
    rows.push(Row { name: "per derived value (1 dependency)", craft, graph: graph.clone(), stores: graph, dioxus, plain: "—".into() });

    // A dependency edge: a memo reading K signals against one reading 1.
    let edge = |one: (isize, usize), many: (isize, usize)| per(many.0 - one.0, many.1 - one.1, K - 1);
    let craft = craft_reactive::root(|cx| {
        let xs: Vec<_> = (0..K as u64).map(|i| cx.input(i)).collect();
        let x0 = xs[0];
        let (b1, c1, _) = measure(|| { let d = cx.derive(move |cx| cx[x0]); black_box(cx[d]); });
        let xs2 = xs.clone();
        let (bk, ck, _) = measure(|| { let d = cx.derive(move |cx| xs2.iter().map(|&x| cx[x]).sum::<u64>()); black_box(cx[d]); });
        // The closure's own Vec of handles is not an edge.
        edge((b1, c1), (bk - (xs.capacity() * 8) as isize, ck - 1))
    });
    let graph = {
        let xs: Vec<_> = (0..K as u64).map(RwSignal::new).collect();
        let x0 = xs[0];
        let (b1, c1, m1) = measure(|| { let d = Memo::new(move |_| x0.get()); black_box(d.get()); d });
        let xs2 = xs.clone();
        let (bk, ck, mk) = measure(|| { let d = Memo::new(move |_| xs2.iter().map(|x| x.get()).sum::<u64>()); black_box(d.get()); d });
        black_box((m1, mk));
        edge((b1, c1), (bk - (xs.capacity() * size_of::<RwSignal<u64>>()) as isize, ck - 1))
    };
    let stores = {
        let s = LxStore::new(LeptosModel::default());
        let (b1, c1, m1) = measure(|| { let d = Memo::new(move |_| s.a().get()); black_box(d.get()); d });
        let (bk, ck, mk) = measure(|| { let d = Memo::new(move |_| (0..K).map(|i| if i % 2 == 0 { s.a().get() } else { s.b().get() }).sum::<u64>()); black_box(d.get()); d });
        black_box((m1, mk));
        format!("{} ¹", edge((b1, c1), (bk, ck)))
    };
    let mut dioxus = String::new();
    dx(&mut || {
        let xs: Vec<_> = (0..K as u64).map(Signal::new).collect();
        let x0 = xs[0];
        let (b1, c1, m1) = measure(|| { let d = dioxus_signals::Memo::new(move || x0.cloned()); black_box(d.cloned()); d });
        let xs2 = xs.clone();
        let (bk, ck, mk) = measure(|| { let d = dioxus_signals::Memo::new(move || xs2.iter().map(|x| x.cloned()).sum::<u64>()); black_box(d.cloned()); d });
        std::mem::forget((m1, mk));
        dioxus = edge((b1, c1), (bk - (xs.capacity() * size_of::<Signal<u64>>()) as isize, ck - 1));
    });
    rows.push(Row { name: "per dependency edge", craft, graph, stores, dioxus, plain: "—".into() });

    // A million live cells, each with a reader.
    let million = 1_000_000usize;
    let craft = craft_reactive::root(|cx| { let (b, c, _) = measure(|| { let v: Vec<_> = (0..million as u64).map(|i| { let x = cx.input(i); (x, cx.derive(move |cx| cx[x] * 2)) }).collect(); for &(_, d) in &v { black_box(cx[d]); } v.len() }); format!("{:.1} MB, {} allocs", b as f64 / 1e6, c) });
    let graph = { let (b, c, v) = measure(|| { let v: Vec<_> = (0..million as u64).map(|i| { let x = RwSignal::new(i); (x, Memo::new(move |_| x.get() * 2)) }).collect(); for (_, d) in &v { black_box(d.get()); } v }); black_box(&v); format!("{:.1} MB, {} allocs", b as f64 / 1e6, c) };
    let mut dioxus = String::new();
    dx(&mut || { let (b, c, v) = measure(|| { let v: Vec<_> = (0..million as u64).map(|i| { let x = Signal::new(i); (x, dioxus_signals::Memo::new(move || x.cloned() * 2)) }).collect(); for (_, d) in &v { black_box(d.cloned()); } v }); dioxus = format!("{:.1} MB, {} allocs", b as f64 / 1e6, c); std::mem::forget(v); });
    let plain = { let (b, c, v) = measure(|| (0..million as u64).map(|i| (i, i * 2)).collect::<Vec<_>>()); black_box(&v); format!("{:.1} MB, {} allocs", b as f64 / 1e6, c) };
    rows.push(Row { name: "1,000,000 cells with a reader each", craft, graph: graph.clone(), stores: graph, dioxus, plain });

    // Allocations per steady-state operation (after warm-up), over 10,000.
    const OPS: usize = 10_000;
    let steady = |calls: usize| format!("{:.2}", calls as f64 / OPS as f64);
    let craft = craft_reactive::root(|cx| {
        let m = cx.model(CraftModel::default());
        let (ra, rb) = (cx.derive(move |cx| cx[m.a]), cx.derive(move |cx| cx[m.b]));
        let flag = cx.input(false);
        let dynd = cx.derive(move |cx| if cx[flag] { cx[m.a] } else { cx[m.b] });
        cx.effect(move |cx| cx[m.a] + cx[m.b], |_, s| { black_box(s); });
        for _ in 0..100 { cx[m.a] += 1; black_box((cx[ra], cx[rb])); cx[flag] = !cx[flag]; black_box(cx[dynd]); cx.transaction(|cx| { cx[m.a] += 1; cx[m.b] += 1; }); }
        let (_, w, _) = measure(|| for _ in 0..OPS { cx[m.a] += 1; black_box((cx[ra], cx[rb])); });
        let (_, d, _) = measure(|| for _ in 0..OPS { cx[flag] = !cx[flag]; black_box(cx[dynd]); });
        let (_, t, _) = measure(|| for _ in 0..OPS { cx.transaction(|cx| { cx[m.a] += 1; cx[m.b] += 1; }); });
        format!("{} / {} / {}", steady(w), steady(d), steady(t))
    });
    let graph = {
        let m = RwSignal::new(LeptosModel::default());
        let (ra, rb) = (Memo::new(move |_| m.with(|m| m.a)), Memo::new(move |_| m.with(|m| m.b)));
        let flag = RwSignal::new(false);
        let (x, y) = (RwSignal::new(1u64), RwSignal::new(2u64));
        let dynd = Memo::new(move |_| if flag.get() { x.get() } else { y.get() });
        let _e = ImmediateEffect::new(move || { black_box(m.with(|m| m.a + m.b)); });
        for _ in 0..100 { m.update(|m| m.a += 1); black_box((ra.get(), rb.get())); flag.update(|f| *f = !*f); black_box(dynd.get()); }
        let (_, w, _) = measure(|| for _ in 0..OPS { m.update(|m| m.a += 1); black_box((ra.get(), rb.get())); });
        let (_, d, _) = measure(|| for _ in 0..OPS { flag.update(|f| *f = !*f); black_box(dynd.get()); });
        let (_, t, _) = measure(|| for _ in 0..OPS { batch(|| { m.update(|m| m.a += 1); m.update(|m| m.b += 1); }); });
        format!("{} / {} / {}", steady(w), steady(d), steady(t))
    };
    let stores = {
        let m = LxStore::new(LeptosModel::default());
        let (ra, rb) = (Memo::new(move |_| m.a().get()), Memo::new(move |_| m.b().get()));
        let flag = RwSignal::new(false);
        let dynd = Memo::new(move |_| if flag.get() { m.a().get() } else { m.b().get() });
        let _e = ImmediateEffect::new(move || { black_box(m.a().get() + m.b().get()); });
        for _ in 0..100 { *m.a().write() += 1; black_box((ra.get(), rb.get())); flag.update(|f| *f = !*f); black_box(dynd.get()); }
        let (_, w, _) = measure(|| for _ in 0..OPS { *m.a().write() += 1; black_box((ra.get(), rb.get())); });
        let (_, d, _) = measure(|| for _ in 0..OPS { flag.update(|f| *f = !*f); black_box(dynd.get()); });
        let (_, t, _) = measure(|| for _ in 0..OPS { batch(|| { *m.a().write() += 1; *m.b().write() += 1; }); });
        format!("{} / {} / {}", steady(w), steady(d), steady(t))
    };
    let mut dioxus = String::new();
    dx(&mut || {
        let mut m = DxStore::new(DioxusModel::default());
        let (ra, rb) = (dioxus_signals::Memo::new(move || m.a().cloned()), dioxus_signals::Memo::new(move || m.b().cloned()));
        let mut flag = Signal::new(false);
        let dynd = dioxus_signals::Memo::new(move || if flag.cloned() { m.a().cloned() } else { m.b().cloned() });
        for _ in 0..100 { *m.a().write() += 1; black_box((ra.cloned(), rb.cloned())); let f = !flag.cloned(); flag.set(f); black_box(dynd.cloned()); }
        let (_, w, _) = measure(|| for _ in 0..OPS { *m.a().write() += 1; black_box((ra.cloned(), rb.cloned())); });
        let (_, d, _) = measure(|| for _ in 0..OPS { let f = !flag.cloned(); flag.set(f); black_box(dynd.cloned()); });
        dioxus = format!("{} / {} / —", steady(w), steady(d));
    });
    rows.push(Row { name: "allocs per op: field write+read / dependency switch / transaction", craft, graph, stores, dioxus, plain: "0 / 0 / 0".into() });

    let (node, edge_b) = craft_reactive::Cx::__sizes();
    println!("craft_reactive's own sizes: node {node} B, edge {edge_b} B, handle {} B\n", size_of::<&craft_reactive::Input<u64>>());
    println!("| measure | craft_reactive | reactive_graph | reactive_stores | dioxus-stores | plain Rust |");
    println!("|---|---|---|---|---|---|");
    for r in rows { println!("| {} | {} | {} | {} | {} | {} |", r.name, r.craft, r.graph, r.stores, r.dioxus, r.plain); }
    println!("\n¹ a store's fields are one node per path: reading `a` and `b` 1,000 times is 2 subscriptions, not 1,000.");
    let _ = dom;
}
