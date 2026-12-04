//! Each operation, timed per library: `cargo bench --bench ops`.
//!
//! The work each one does was checked by `examples/counts.rs` (the
//! readers that run, the observer runs per commit). Readers are each
//! library's lazy derived value (`cx.derive`, `Memo`), read back after
//! the write, so a time is the write plus what it makes recompute.
//!
//! Dioxus memos also queue a wake-up per write for the VirtualDom's
//! scheduler. Its queue is drained every 1,024 iterations, outside the
//! timed part, so memory stays flat; the time is the synchronous path
//! (write, then a read that recomputes the dirty memo).

use criterion::{BenchmarkGroup, Criterion, criterion_group, criterion_main, measurement::WallTime};
use dioxus_signals::{ReadableExt, Signal, WritableExt};
use dioxus_stores::Store as DxStore;
use reactive_compare::*;
use reactive_graph::{computed::Memo, effect::{ImmediateEffect, batch}, owner::Owner, signal::RwSignal, traits::*};
use reactive_stores::Store as LxStore;
use std::hint::black_box;
use std::time::{Duration, Instant};

type DxMemo<T> = dioxus_signals::Memo<T>;

const CRAFT: &str = "craft_reactive";
const GRAPH: &str = "reactive_graph";
const STORES: &str = "reactive_stores";
const DIOXUS: &str = "dioxus-stores";

/// Times `step` in a Dioxus scope, draining the scheduler's queue every
/// 1,024 iterations outside the timed part.
fn dioxus_bench(g: &mut BenchmarkGroup<WallTime>, setup: impl Fn() -> Box<dyn FnMut()>) {
    g.bench_function(DIOXUS, |b| {
        let mut dom = dioxus_dom();
        let mut step = dom.in_scope(dioxus_core::ScopeId::ROOT, &setup);
        b.iter_custom(|iters| {
            let mut total = Duration::ZERO;
            let mut left = iters;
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

fn owner() -> Owner { let owner = Owner::new(); owner.set(); owner }

fn untracked_read(c: &mut Criterion) {
    let mut g = c.benchmark_group("1 untracked read");
    g.bench_function(CRAFT, |b| craft_reactive::root(|cx| {
        let m = cx.model(CraftModel { a: 7, b: 0 });
        b.iter(|| black_box(cx[m.a]));
    }));
    g.bench_function(GRAPH, |b| { let _o = owner(); let x = RwSignal::new(7u64); b.iter(|| black_box(x.get_untracked())); });
    g.bench_function(STORES, |b| { let _o = owner(); let m = LxStore::new(LeptosModel { a: 7, b: 0 }); b.iter(|| black_box(m.a().get_untracked())); });
    dioxus_bench(&mut g, || { let m = DxStore::new(DioxusModel { a: 7, b: 0 }); Box::new(move || { black_box(*m.a().peek()); }) });
    g.finish();
}

fn tracked_read(c: &mut Criterion, name: &str, reads: usize) {
    let mut g = c.benchmark_group(name);
    g.bench_function(CRAFT, |b| craft_reactive::root(|cx| {
        let m = cx.model(CraftModel::default());
        let d = cx.derive(move |cx| (0..reads).map(|_| cx[m.a]).sum::<u64>());
        b.iter(|| { cx[m.a] += 1; black_box(cx[d]) });
    }));
    g.bench_function(GRAPH, |b| {
        let _o = owner();
        let x = RwSignal::new(0u64);
        let d = Memo::new(move |_| (0..reads).map(|_| x.get()).sum::<u64>());
        b.iter(|| { x.update(|v| *v += 1); black_box(d.get()) });
    });
    g.bench_function(STORES, |b| {
        let _o = owner();
        let m = LxStore::new(LeptosModel::default());
        let d = Memo::new(move |_| (0..reads).map(|_| m.a().get()).sum::<u64>());
        b.iter(|| { *m.a().write() += 1; black_box(d.get()) });
    });
    dioxus_bench(&mut g, || {
        let mut m = DxStore::new(DioxusModel::default());
        let d = DxMemo::new(move || (0..reads).map(|_| m.a().cloned()).sum::<u64>());
        Box::new(move || { *m.a().write() += 1; black_box(d.cloned()); })
    });
    g.finish();
}

fn field_mutation(c: &mut Criterion) {
    let mut g = c.benchmark_group("4 field mutation");
    g.bench_function(CRAFT, |b| craft_reactive::root(|cx| {
        let m = cx.model(CraftModel::default());
        let (ra, rb) = (cx.derive(move |cx| cx[m.a]), cx.derive(move |cx| cx[m.b]));
        b.iter(|| { cx[m.a] += 1; black_box((cx[ra], cx[rb])) });
    }));
    g.bench_function(GRAPH, |b| {
        let _o = owner();
        let m = RwSignal::new(LeptosModel::default());
        let (ra, rb) = (Memo::new(move |_| m.with(|m| m.a)), Memo::new(move |_| m.with(|m| m.b)));
        b.iter(|| { m.update(|m| m.a += 1); black_box((ra.get(), rb.get())) });
    });
    g.bench_function(STORES, |b| {
        let _o = owner();
        let m = LxStore::new(LeptosModel::default());
        let (ra, rb) = (Memo::new(move |_| m.a().get()), Memo::new(move |_| m.b().get()));
        b.iter(|| { *m.a().write() += 1; black_box((ra.get(), rb.get())) });
    });
    dioxus_bench(&mut g, || {
        let mut m = DxStore::new(DioxusModel::default());
        let (ra, rb) = (DxMemo::new(move || m.a().cloned()), DxMemo::new(move || m.b().cloned()));
        Box::new(move || { *m.a().write() += 1; black_box((ra.cloned(), rb.cloned())); })
    });
    g.finish();
}

fn aggregate_mutation(c: &mut Criterion) {
    let mut g = c.benchmark_group("5 aggregate mutation");
    g.bench_function(CRAFT, |b| craft_reactive::root(|cx| {
        let m = cx.model(CraftModel::default());
        let (ra, rb, rw) = (cx.derive(move |cx| cx[m.a]), cx.derive(move |cx| cx[m.b]), cx.derive(move |cx| cx[m].a + cx[m].b));
        b.iter(|| { cx[m].a += 1; black_box((cx[ra], cx[rb], cx[rw])) });
    }));
    g.bench_function(GRAPH, |b| {
        let _o = owner();
        let m = RwSignal::new(LeptosModel::default());
        let (ra, rb, rw) = (Memo::new(move |_| m.with(|m| m.a)), Memo::new(move |_| m.with(|m| m.b)), Memo::new(move |_| m.with(|m| m.a + m.b)));
        b.iter(|| { m.update(|m| m.a += 1); black_box((ra.get(), rb.get(), rw.get())) });
    });
    g.bench_function(STORES, |b| {
        let _o = owner();
        let m = LxStore::new(LeptosModel::default());
        let (ra, rb, rw) = (Memo::new(move |_| m.a().get()), Memo::new(move |_| m.b().get()), Memo::new(move |_| m.with(|m| m.a + m.b)));
        b.iter(|| { m.update(|m| m.a += 1); black_box((ra.get(), rb.get(), rw.get())) });
    });
    dioxus_bench(&mut g, || {
        let mut m = DxStore::new(DioxusModel::default());
        let (ra, rb, rw) = (DxMemo::new(move || m.a().cloned()), DxMemo::new(move || m.b().cloned()), DxMemo::new(move || { let v = m.read(); v.a + v.b }));
        Box::new(move || { m.write().a += 1; black_box((ra.cloned(), rb.cloned(), rw.cloned())); })
    });
    g.finish();
}

fn no_change(c: &mut Criterion) {
    let mut g = c.benchmark_group("6 mutation with no value change");
    for checked in [false, true] {
        g.bench_function(if checked { "craft_reactive (cx.set)" } else { CRAFT }, |b| craft_reactive::root(|cx| {
            let m = cx.model(CraftModel { a: 4, b: 0 });
            let half = cx.derive(move |cx| cx[m.a] / 2);
            let next = cx.derive(move |cx| cx[half] + 1);
            b.iter(|| { if checked { cx.set(m.a, 4) } else { cx[m.a] = 4 }; black_box((cx[half], cx[next])) });
        }));
    }
    g.bench_function(GRAPH, |b| {
        let _o = owner();
        let x = RwSignal::new(4u64);
        let half = Memo::new(move |_| x.get() / 2);
        let next = Memo::new(move |_| half.get() + 1);
        b.iter(|| { x.set(4); black_box((half.get(), next.get())) });
    });
    g.bench_function(STORES, |b| {
        let _o = owner();
        let m = LxStore::new(LeptosModel { a: 4, b: 0 });
        let half = Memo::new(move |_| m.a().get() / 2);
        let next = Memo::new(move |_| half.get() + 1);
        b.iter(|| { m.a().set(4); black_box((half.get(), next.get())) });
    });
    dioxus_bench(&mut g, || {
        let mut m = DxStore::new(DioxusModel { a: 4, b: 0 });
        let half = DxMemo::new(move || m.a().cloned() / 2);
        let next = DxMemo::new(move || half.cloned() + 1);
        Box::new(move || { m.a().set(4); black_box((half.cloned(), next.cloned())); })
    });
    g.finish();
}

fn hundred_dependents(c: &mut Criterion) {
    let mut g = c.benchmark_group("7 mutation with 100 dependents");
    g.bench_function(CRAFT, |b| craft_reactive::root(|cx| {
        let m = cx.model(CraftModel::default());
        let ds: Vec<_> = (0..100u64).map(|k| cx.derive(move |cx| cx[m.a] + k)).collect();
        b.iter(|| { cx[m.a] += 1; for &d in &ds { black_box(cx[d]); } });
    }));
    g.bench_function(GRAPH, |b| {
        let _o = owner();
        let x = RwSignal::new(0u64);
        let ds: Vec<_> = (0..100u64).map(|k| Memo::new(move |_| x.get() + k)).collect();
        b.iter(|| { x.update(|v| *v += 1); for d in &ds { black_box(d.get()); } });
    });
    g.bench_function(STORES, |b| {
        let _o = owner();
        let m = LxStore::new(LeptosModel::default());
        let ds: Vec<_> = (0..100u64).map(|k| Memo::new(move |_| m.a().get() + k)).collect();
        b.iter(|| { *m.a().write() += 1; for d in &ds { black_box(d.get()); } });
    });
    dioxus_bench(&mut g, || {
        let mut m = DxStore::new(DioxusModel::default());
        let ds: Vec<_> = (0..100u64).map(|k| DxMemo::new(move || m.a().cloned() + k)).collect();
        Box::new(move || { *m.a().write() += 1; for d in &ds { black_box(d.cloned()); } })
    });
    g.finish();
}

fn dynamic_dependency(c: &mut Criterion) {
    let mut g = c.benchmark_group("8 dynamic dependency change");
    g.bench_function(CRAFT, |b| craft_reactive::root(|cx| {
        let m = cx.model(CraftModel { a: 1, b: 2 });
        let flag = cx.input(false);
        let d = cx.derive(move |cx| if cx[flag] { cx[m.a] } else { cx[m.b] });
        b.iter(|| { cx[flag] = !cx[flag]; black_box(cx[d]) });
    }));
    g.bench_function(GRAPH, |b| {
        let _o = owner();
        let (x, y, flag) = (RwSignal::new(1u64), RwSignal::new(2u64), RwSignal::new(false));
        let d = Memo::new(move |_| if flag.get() { x.get() } else { y.get() });
        b.iter(|| { flag.update(|f| *f = !*f); black_box(d.get()) });
    });
    g.bench_function(STORES, |b| {
        let _o = owner();
        let m = LxStore::new(LeptosModel { a: 1, b: 2 });
        let flag = RwSignal::new(false);
        let d = Memo::new(move |_| if flag.get() { m.a().get() } else { m.b().get() });
        b.iter(|| { flag.update(|f| *f = !*f); black_box(d.get()) });
    });
    dioxus_bench(&mut g, || {
        let m = DxStore::new(DioxusModel { a: 1, b: 2 });
        let mut flag = Signal::new(false);
        let d = DxMemo::new(move || if flag.cloned() { m.a().cloned() } else { m.b().cloned() });
        Box::new(move || { let f = !flag.cloned(); flag.set(f); black_box(d.cloned()); })
    });
    g.finish();
}

fn transaction(c: &mut Criterion) {
    let mut g = c.benchmark_group("9 transaction commit (10 writes, 1 observer)");
    g.bench_function(CRAFT, |b| craft_reactive::root(|cx| {
        let m = cx.model(CraftModel::default());
        cx.effect(move |cx| cx[m.a] + cx[m.b], |_, sum| { black_box(sum); });
        b.iter(|| cx.transaction(|cx| for i in 0..10 { if i % 2 == 0 { cx[m.a] += 1 } else { cx[m.b] += 1 } }));
    }));
    g.bench_function(GRAPH, |b| {
        let _o = owner();
        let m = RwSignal::new(LeptosModel::default());
        let _e = ImmediateEffect::new(move || { black_box(m.with(|m| m.a + m.b)); });
        b.iter(|| batch(|| for i in 0..10 { if i % 2 == 0 { m.update(|m| m.a += 1) } else { m.update(|m| m.b += 1) } }));
    });
    g.bench_function(STORES, |b| {
        let _o = owner();
        let m = LxStore::new(LeptosModel::default());
        let _e = ImmediateEffect::new(move || { black_box(m.a().get() + m.b().get()); });
        b.iter(|| batch(|| for i in 0..10 { if i % 2 == 0 { *m.a().write() += 1 } else { *m.b().write() += 1 } }));
    });
    g.finish();
}

fn all(c: &mut Criterion) {
    untracked_read(c);
    tracked_read(c, "2 tracked read (write, re-read a 1-read memo)", 1);
    tracked_read(c, "3 repeated tracked read (write, re-read a memo reading it 100 times)", 100);
    field_mutation(c);
    aggregate_mutation(c);
    no_change(c);
    hundred_dependents(c);
    dynamic_dependency(c);
    transaction(c);
}

criterion_group! {
    name = benches;
    config = Criterion::default().warm_up_time(Duration::from_millis(500)).measurement_time(Duration::from_secs(2));
    targets = all
}
criterion_main!(benches);
