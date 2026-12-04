//! What each library recomputes for each operation, once: the work the
//! benches time. `cargo run --release --example counts`.

use dioxus_signals::*;
use dioxus_stores::Store as DxStore;
use reactive_compare::*;
use reactive_graph::{computed::Memo, effect::{ImmediateEffect, batch}, owner::Owner, signal::RwSignal, traits::*};
use reactive_stores::Store as LxStore;
use std::sync::Arc;

fn row(op: &str, craft: String, graph: String, stores: String, dioxus: String) {
    println!("| {op:<34} | {craft:<16} | {graph:<16} | {stores:<16} | {dioxus:<16} |");
}

fn main() {
    let owner = Owner::new();
    owner.set();
    let dom = dioxus_dom();
    println!("Reader runs after the operation (field reader a, field reader b, whole reader, ...).\n");
    println!("| {:<34} | {:<16} | {:<16} | {:<16} | {:<16} |", "operation", "craft_reactive", "reactive_graph", "reactive_stores", "dioxus-stores");
    println!("|{}|{}|{}|{}|{}|", "-".repeat(36), "-".repeat(18), "-".repeat(18), "-".repeat(18), "-".repeat(18));

    // Field and aggregate mutation: readers of a, of b, of the whole.
    let craft = |whole: bool| { let (ra, rb, rw) = (Runs::default(), Runs::default(), Runs::default()); craft_reactive::root(|cx| {
        let m = cx.model(CraftModel::default());
        let a = cx.derive(|cx| { ra.hit(); cx[m.a] });
        let b = cx.derive(|cx| { rb.hit(); cx[m.b] });
        let w = cx.derive(|cx| { rw.hit(); cx[m].a + cx[m].b });
        let _ = (cx[a], cx[b], cx[w]);
        if whole { cx[m].a += 1; } else { cx[m.a] += 1; }
        let _ = (cx[a], cx[b], cx[w]);
        format!("{} {} {}", ra.get() - 1, rb.get() - 1, rw.get() - 1)
    }) };
    let graph = |whole: bool| {
        let (ra, rb, rw) = (Arc::new(Runs::default()), Arc::new(Runs::default()), Arc::new(Runs::default()));
        let m = RwSignal::new(LeptosModel::default());
        let (x, y, z) = (ra.clone(), rb.clone(), rw.clone());
        let a = Memo::new(move |_| { x.hit(); m.with(|m| m.a) });
        let b = Memo::new(move |_| { y.hit(); m.with(|m| m.b) });
        let w = Memo::new(move |_| { z.hit(); m.with(|m| m.a + m.b) });
        let _ = (a.get(), b.get(), w.get());
        let _ = whole;
        m.update(|m| m.a += 1);
        let _ = (a.get(), b.get(), w.get());
        format!("{} {} {}", ra.get() - 1, rb.get() - 1, rw.get() - 1)
    };
    let stores = |whole: bool| {
        let (ra, rb, rw) = (Arc::new(Runs::default()), Arc::new(Runs::default()), Arc::new(Runs::default()));
        let m = LxStore::new(LeptosModel::default());
        let (x, y, z) = (ra.clone(), rb.clone(), rw.clone());
        let a = Memo::new(move |_| { x.hit(); m.a().get() });
        let b = Memo::new(move |_| { y.hit(); m.b().get() });
        let w = Memo::new(move |_| { z.hit(); m.with(|m| m.a + m.b) });
        let _ = (a.get(), b.get(), w.get());
        if whole { m.update(|m| m.a += 1); } else { *m.a().write() += 1; }
        let _ = (a.get(), b.get(), w.get());
        format!("{} {} {}", ra.get() - 1, rb.get() - 1, rw.get() - 1)
    };
    let dioxus = |whole: bool| dom.in_scope(dioxus_core::ScopeId::ROOT, || {
        let (ra, rb, rw) = (std::rc::Rc::new(Runs::default()), std::rc::Rc::new(Runs::default()), std::rc::Rc::new(Runs::default()));
        let mut m = DxStore::new(DioxusModel::default());
        let (x, y, z) = (ra.clone(), rb.clone(), rw.clone());
        let a = dioxus_signals::Memo::new(move || { x.hit(); m.a().cloned() });
        let b = dioxus_signals::Memo::new(move || { y.hit(); m.b().cloned() });
        let w = dioxus_signals::Memo::new(move || { z.hit(); let v = m.read(); v.a + v.b });
        let _ = (a.cloned(), b.cloned(), w.cloned());
        if whole { m.write().a += 1; } else { *m.a().write() += 1; }
        let _ = (a.cloned(), b.cloned(), w.cloned());
        format!("{} {} {}", ra.get() - 1, rb.get() - 1, rw.get() - 1)
    });
    row("field mutation (a b whole)", craft(false), graph(false), stores(false), dioxus(false));
    row("aggregate mutation (a b whole)", craft(true), graph(true), stores(true), dioxus(true));

    // No value change: x = x; a reader of x (x / 2) and one downstream of it.
    let craft_same = |checked: bool| { let (r1, r2) = (Runs::default(), Runs::default()); craft_reactive::root(|cx| {
        let x = cx.input(4u64);
        let half = cx.derive(|cx| { r1.hit(); cx[x] / 2 });
        let next = cx.derive(|cx| { r2.hit(); cx[half] + 1 });
        let _ = cx[next];
        if checked { cx.set(x, 4); } else { cx[x] = 4; }
        let _ = (cx[half], cx[next]);
        format!("{} {}", r1.get() - 1, r2.get() - 1)
    }) };
    let graph_same = {
        let (r1, r2) = (Arc::new(Runs::default()), Arc::new(Runs::default()));
        let x = RwSignal::new(4u64);
        let (p, q) = (r1.clone(), r2.clone());
        let half = Memo::new(move |_| { p.hit(); x.get() / 2 });
        let next = Memo::new(move |_| { q.hit(); half.get() + 1 });
        let _ = next.get();
        x.set(4);
        let _ = (half.get(), next.get());
        format!("{} {}", r1.get() - 1, r2.get() - 1)
    };
    let stores_same = {
        let (r1, r2) = (Arc::new(Runs::default()), Arc::new(Runs::default()));
        let m = LxStore::new(LeptosModel { a: 4, b: 0 });
        let (p, q) = (r1.clone(), r2.clone());
        let half = Memo::new(move |_| { p.hit(); m.a().get() / 2 });
        let next = Memo::new(move |_| { q.hit(); half.get() + 1 });
        let _ = next.get();
        m.a().set(4);
        let _ = (half.get(), next.get());
        format!("{} {}", r1.get() - 1, r2.get() - 1)
    };
    let dioxus_same = dom.in_scope(dioxus_core::ScopeId::ROOT, || {
        let (r1, r2) = (std::rc::Rc::new(Runs::default()), std::rc::Rc::new(Runs::default()));
        let m = DxStore::new(DioxusModel { a: 4, b: 0 });
        let (p, q) = (r1.clone(), r2.clone());
        let half = dioxus_signals::Memo::new(move || { p.hit(); m.a().cloned() / 2 });
        let next = dioxus_signals::Memo::new(move || { q.hit(); half.cloned() + 1 });
        let _ = next.cloned();
        m.a().set(4);
        let _ = (half.cloned(), next.cloned());
        format!("{} {}", r1.get() - 1, r2.get() - 1)
    });
    row("no value change (reader, next)", craft_same(false), graph_same, stores_same, dioxus_same);
    row("  craft cx.set (compares first)", craft_same(true), "-".into(), "-".into(), "-".into());

    // Transaction: 10 writes, an eager observer of their sum.
    let craft_tx = craft_reactive::root(|cx| {
        let runs = std::rc::Rc::new(Runs::default());
        let xs: Vec<_> = (0..10).map(|_| cx.input(0u64)).collect();
        let r = runs.clone();
        let xs2 = xs.clone();
        cx.effect(move |cx| xs2.iter().map(|&x| cx[x]).sum::<u64>(), move |_, _| r.hit());
        let before = runs.get();
        cx.transaction(|cx| for &x in &xs { cx[x] += 1; });
        format!("{}", runs.get() - before)
    });
    let graph_tx = {
        let runs = Arc::new(Runs::default());
        let xs: Vec<_> = (0..10).map(|_| RwSignal::new(0u64)).collect();
        let (r, xs2) = (runs.clone(), xs.clone());
        let _e = ImmediateEffect::new(move || { let _: u64 = xs2.iter().map(|x| x.get()).sum(); r.hit(); });
        let before = runs.get();
        batch(|| for x in &xs { x.update(|v| *v += 1); });
        let n = runs.get() - before;
        let before = runs.get();
        for x in &xs { x.update(|v| *v += 1); }
        format!("{n} (unbatched {})", runs.get() - before)
    };
    row("transaction: observer runs", craft_tx, graph_tx.clone(), graph_tx, "no API".into());
    let _ = dom;
}
