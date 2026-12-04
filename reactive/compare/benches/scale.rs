//! Graph shapes and sizes, per library, with a plain-Rust baseline that
//! recomputes by hand what the reactive graph recomputes:
//! `cargo bench --bench scale`.
//!
//! Dioxus's scheduler queue is drained outside the timed part, as in `ops`.
//! Dioxus is left out of the chain and the diamond: a memo reading other
//! memos reads stale until the scheduler runs, so it would do less work
//! and give an old answer (`examples/counts`).

use criterion::{BenchmarkGroup, Criterion, criterion_group, criterion_main, measurement::WallTime};
use dioxus_signals::{ReadableExt, Signal, WritableExt};
use dioxus_stores::Store as DxStore;
use reactive_compare::*;
use reactive_graph::{computed::Memo, owner::Owner, signal::RwSignal, traits::*};
use reactive_stores::Store as LxStore;
use std::hint::black_box;
use std::time::{Duration, Instant};

type DxMemo<T> = dioxus_signals::Memo<T>;

const CRAFT: &str = "craft_reactive";
const GRAPH: &str = "reactive_graph";
const STORES: &str = "reactive_stores";
const DIOXUS: &str = "dioxus-stores";
const PLAIN: &str = "plain Rust";

fn owner() -> Owner { let owner = Owner::new(); owner.set(); owner }

fn dioxus_bench(g: &mut BenchmarkGroup<WallTime>, setup: impl Fn() -> Box<dyn FnMut()>) {
    g.bench_function(DIOXUS, |b| {
        let mut dom = dioxus_dom();
        let mut step = dom.in_scope(dioxus_core::ScopeId::ROOT, &setup);
        b.iter_custom(|iters| {
            let (mut total, mut left) = (Duration::ZERO, iters);
            while left > 0 {
                let n = left.min(1024);
                let start = Instant::now();
                dom.in_scope(dioxus_core::ScopeId::ROOT, || for _ in 0..n { step() });
                total += start.elapsed();
                dom.process_events();
                left -= n;
            }
            total
        });
    });
}

const CELLS: usize = 100_000;

fn create_and_drop(c: &mut Criterion) {
    let mut g = c.benchmark_group("a make and drop 100,000 cells, each with a read reader");
    g.sample_size(10);
    g.bench_function(CRAFT, |b| b.iter(|| craft_reactive::root(|cx| {
        let v: Vec<_> = (0..CELLS as u64).map(|i| { let x = cx.input(i); cx.derive(move |cx| cx[x] * 2) }).collect();
        for &d in &v { black_box(cx[d]); }
    })));
    g.bench_function(GRAPH, |b| b.iter(|| {
        let o = Owner::new();
        o.with(|| { let v: Vec<_> = (0..CELLS as u64).map(|i| { let x = RwSignal::new(i); Memo::new(move |_| x.get() * 2) }).collect(); for d in &v { black_box(d.get()); } });
        o.cleanup();
    }));
    g.bench_function(DIOXUS, |b| b.iter(|| {
        let dom = dioxus_dom();
        dom.in_scope(dioxus_core::ScopeId::ROOT, || { let v: Vec<_> = (0..CELLS as u64).map(|i| { let x = Signal::new(i); DxMemo::new(move || x.cloned() * 2) }).collect(); for d in &v { black_box(d.cloned()); } });
        drop(dom);
    }));
    g.bench_function(PLAIN, |b| b.iter(|| { let v: Vec<(u64, u64)> = (0..CELLS as u64).map(|i| (i, i * 2)).collect(); black_box(v); }));
    g.finish();
}

fn random_access(c: &mut Criterion) {
    let mut g = c.benchmark_group("b random write+read across 100,000 cells and readers");
    g.bench_function(CRAFT, |b| craft_reactive::root(|cx| {
        let v: Vec<_> = (0..CELLS as u64).map(|i| { let x = cx.input(i); (x, cx.derive(move |cx| cx[x] * 2)) }).collect();
        for &(_, d) in &v { black_box(cx[d]); }
        let mut r = Rng(0x2545F4914F6CDD1D);
        b.iter(|| { let (x, d) = v[r.below(CELLS)]; cx[x] += 1; black_box(cx[d]) });
    }));
    g.bench_function(GRAPH, |b| {
        let _o = owner();
        let v: Vec<_> = (0..CELLS as u64).map(|i| { let x = RwSignal::new(i); (x, Memo::new(move |_| x.get() * 2)) }).collect();
        for (_, d) in &v { black_box(d.get()); }
        let mut r = Rng(0x2545F4914F6CDD1D);
        b.iter(|| { let (x, d) = v[r.below(CELLS)]; x.update(|x| *x += 1); black_box(d.get()) });
    });
    dioxus_bench(&mut g, || {
        let v: Vec<_> = (0..CELLS as u64).map(|i| { let x = Signal::new(i); (x, DxMemo::new(move || x.cloned() * 2)) }).collect();
        for (_, d) in &v { black_box(d.cloned()); }
        let mut r = Rng(0x2545F4914F6CDD1D);
        Box::new(move || { let (mut x, d) = v[r.below(CELLS)]; *x.write() += 1; black_box(d.cloned()); })
    });
    g.bench_function(PLAIN, |b| {
        let mut v: Vec<(u64, u64)> = (0..CELLS as u64).map(|i| (i, i * 2)).collect();
        let mut r = Rng(0x2545F4914F6CDD1D);
        b.iter(|| { let i = r.below(CELLS); v[i].0 += 1; v[i].1 = v[i].0 * 2; black_box(v[i].1) });
    });
    g.finish();
}

fn scopes(c: &mut Criterion) {
    let mut g = c.benchmark_group("c make and end a scope with a cell and a read reader");
    g.bench_function(CRAFT, |b| craft_reactive::root(|cx| b.iter(|| {
        let (child, _) = cx.scope(|s| { let x = s.input(1u64); let d = s.derive(move |cx| cx[x] + 1); black_box(s[d]); });
        cx.dispose_scope(child);
    })));
    g.bench_function(GRAPH, |b| { let o = owner(); b.iter(|| {
        let child = o.child();
        child.with(|| { let x = RwSignal::new(1u64); let d = Memo::new(move |_| x.get() + 1); black_box(d.get()); });
        child.cleanup();
    }); });
    g.finish();
}

const DEPTH: usize = 1_000;

fn chain(c: &mut Criterion) {
    let mut g = c.benchmark_group("d chain of 1,000 readers: write the head, read the tail");
    g.bench_function(CRAFT, |b| craft_reactive::root(|cx| {
        let head = cx.input(0u64);
        let mut last = cx.derive(move |cx| cx[head] + 1);
        for _ in 1..DEPTH { let prev = last; last = cx.derive(move |cx| cx[prev] + 1); }
        b.iter(|| { cx[head] += 1; black_box(cx[last]) });
    }));
    g.bench_function(GRAPH, |b| {
        let _o = owner();
        let head = RwSignal::new(0u64);
        let mut last = Memo::new(move |_| head.get() + 1);
        for _ in 1..DEPTH { let prev = last; last = Memo::new(move |_| prev.get() + 1); }
        b.iter(|| { head.update(|h| *h += 1); black_box(last.get()) });
    });
    // Dioxus: not timed. A memo over memos reads stale until the
    // VirtualDom's scheduler runs (examples/counts: the diamond's sink).
    g.bench_function(PLAIN, |b| {
        let mut head = 0u64;
        let mut values = vec![0u64; DEPTH];
        b.iter(|| { head += 1; let mut v = head; for slot in values.iter_mut() { v += 1; *slot = v; } black_box(values[DEPTH - 1]) });
    });
    g.finish();
}

const WIDTH: usize = 100;

fn diamond(c: &mut Criterion) {
    let mut g = c.benchmark_group("e diamond: 1 source, 100 middles, 1 sink summing them");
    g.bench_function(CRAFT, |b| craft_reactive::root(|cx| {
        let src = cx.input(0u64);
        let mids: Vec<_> = (0..WIDTH as u64).map(|k| cx.derive(move |cx| cx[src] + k)).collect();
        let sink = cx.derive(move |cx| mids.iter().map(|&m| cx[m]).sum::<u64>());
        b.iter(|| { cx[src] += 1; black_box(cx[sink]) });
    }));
    g.bench_function(GRAPH, |b| {
        let _o = owner();
        let src = RwSignal::new(0u64);
        let mids: Vec<_> = (0..WIDTH as u64).map(|k| Memo::new(move |_| src.get() + k)).collect();
        let sink = Memo::new(move |_| mids.iter().map(|m| m.get()).sum::<u64>());
        b.iter(|| { src.update(|s| *s += 1); black_box(sink.get()) });
    });
    // Dioxus: not timed. A memo over memos reads stale until the
    // VirtualDom's scheduler runs (examples/counts: the diamond's sink).
    g.bench_function(PLAIN, |b| {
        let mut src = 0u64;
        let mut mids = vec![0u64; WIDTH];
        b.iter(|| { src += 1; for (k, m) in mids.iter_mut().enumerate() { *m = src + k as u64; } black_box(mids.iter().sum::<u64>()) });
    });
    g.finish();
}

fn restructure(c: &mut Criterion) {
    let mut g = c.benchmark_group("f restructuring: a reader of the first n of 100 cells, n between 10 and 90");
    g.bench_function(CRAFT, |b| craft_reactive::root(|cx| {
        let xs: Vec<_> = (0..WIDTH as u64).map(|i| cx.input(i)).collect();
        let n = cx.input(10usize);
        let d = cx.derive(move |cx| xs[..cx[n]].iter().map(|&x| cx[x]).sum::<u64>());
        b.iter(|| { cx[n] = 100 - cx[n]; black_box(cx[d]) });
    }));
    g.bench_function(GRAPH, |b| {
        let _o = owner();
        let xs: Vec<_> = (0..WIDTH as u64).map(RwSignal::new).collect();
        let n = RwSignal::new(10usize);
        let d = Memo::new(move |_| xs[..n.get()].iter().map(|x| x.get()).sum::<u64>());
        b.iter(|| { n.update(|n| *n = 100 - *n); black_box(d.get()) });
    });
    dioxus_bench(&mut g, || {
        let xs: Vec<_> = (0..WIDTH as u64).map(Signal::new).collect();
        let mut n = Signal::new(10usize);
        let d = DxMemo::new(move || xs[..n.cloned()].iter().map(|x| x.cloned()).sum::<u64>());
        Box::new(move || { let m = 100 - n.cloned(); n.set(m); black_box(d.cloned()); })
    });
    g.bench_function(PLAIN, |b| {
        let xs: Vec<u64> = (0..WIDTH as u64).collect();
        let mut n = 10usize;
        b.iter(|| { n = 100 - n; black_box(xs[..n].iter().sum::<u64>()) });
    });
    g.finish();
}

fn nested(c: &mut Criterion) {
    let mut g = c.benchmark_group("g nested model, 4 levels: write the deepest field, read its reader, a sibling's and the whole's");
    g.bench_function(CRAFT, |b| craft_reactive::root(|cx| {
        let m = cx.model(CraftL1::default());
        let x = cx.derive(move |cx| cx[m.l2.l3.l4.x]);
        let y = cx.derive(move |cx| cx[m.l2.l3.l4.y]);
        let whole = cx.derive(move |cx| { let m = &cx[m]; m.v + m.l2.w + m.l2.l3.z + m.l2.l3.l4.x });
        b.iter(|| { cx[m.l2.l3.l4.x] += 1; black_box((cx[x], cx[y], cx[whole])) });
    }));
    g.bench_function(STORES, |b| {
        let _o = owner();
        let m = LxStore::new(LeptosL1::default());
        let x = Memo::new(move |_| m.l2().l3().l4().x().get());
        let y = Memo::new(move |_| m.l2().l3().l4().y().get());
        let whole = Memo::new(move |_| m.with(|m| m.v + m.l2.w + m.l2.l3.z + m.l2.l3.l4.x));
        b.iter(|| { *m.l2().l3().l4().x().write() += 1; black_box((x.get(), y.get(), whole.get())) });
    });
    dioxus_bench(&mut g, || {
        let m = DxStore::new(DioxusL1::default());
        let x = DxMemo::new(move || m.l2().l3().l4().x().cloned());
        let y = DxMemo::new(move || m.l2().l3().l4().y().cloned());
        let whole = DxMemo::new(move || { let m = m.read(); m.v + m.l2.w + m.l2.l3.z + m.l2.l3.l4.x });
        Box::new(move || { *m.l2().l3().l4().x().write() += 1; black_box((x.cloned(), y.cloned(), whole.cloned())); })
    });
    g.bench_function(PLAIN, |b| {
        let mut m = LeptosL1::default();
        b.iter(|| { m.l2.l3.l4.x += 1; let x = m.l2.l3.l4.x; let whole = m.v + m.l2.w + m.l2.l3.z + x; black_box((x, m.l2.l3.l4.y, whole)) });
    });
    g.finish();
}

fn all(c: &mut Criterion) {
    create_and_drop(c);
    random_access(c);
    scopes(c);
    chain(c);
    diamond(c);
    restructure(c);
    nested(c);
}

criterion_group! {
    name = benches;
    config = Criterion::default().warm_up_time(Duration::from_millis(500)).measurement_time(Duration::from_secs(2));
    targets = all
}
criterion_main!(benches);
