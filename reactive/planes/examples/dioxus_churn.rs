//! Churn, Dioxus against craft_reactive and craft_planes, ns per row:
//! `cargo run --release --features dioxus --example dioxus_churn`.
//!
//! Mount and unmount: a round mounts 1,000 rows, each its own signal, a
//! memo over it and a shared signal, and an effect over the memo; runs
//! them; then unmounts them all. Dioxus: rows are child components, mounted
//! and unmounted by rendering (`render_immediate`), their tasks run by
//! `process_events`, their hooks freed with their scopes. Ours: a row is a
//! scope, disposed.
//!
//! Dependency churn: 1,000 memos (and effects) each read one of two
//! signals by a third; every write of the third switches them all.

include!("common/dioxus.rs");

use dioxus_core::{DynamicNode, NoOpMutations, Template, TemplateNode, VComponent, use_hook};
use std::cell::Cell;
use std::hint::black_box;
use std::time::Instant;

const ROWS: usize = 1_000;
const ROUNDS: usize = 20;

/// Best of five runs of `f`, in ns per op.
fn time(ops: usize, mut f: impl FnMut()) -> f64 {
    (0..5).map(|_| { let t = Instant::now(); f(); t.elapsed().as_nanos() as f64 / ops as f64 }).fold(f64::INFINITY, f64::min)
}

thread_local! {
    static SHARED: Cell<Option<Signal<u64>>> = const { Cell::new(None) };
    static SHOWN: Cell<Option<Signal<bool>>> = const { Cell::new(None) };
    /// Rows rendered, effects run, rows' memos alive: the sanity check.
    static RENDERS: Cell<usize> = const { Cell::new(0) };
    static RUNS: Cell<usize> = const { Cell::new(0) };
    static ALIVE: Cell<isize> = const { Cell::new(0) };
}

/// Counts the rows alive: made in a row's hook, dropped with its scope.
struct Alive;
impl Alive { fn new() -> Alive { ALIVE.with(|a| a.set(a.get() + 1)); Alive } }
impl Drop for Alive { fn drop(&mut self) { ALIVE.with(|a| a.set(a.get() - 1)); } }

static ONE: Template = Template { roots: &[TemplateNode::Dynamic { id: 0 }], node_paths: &[&[0]], attr_paths: &[] };

/// A row: its signal, a memo over it and the shared one, an effect.
fn row() -> Element {
    let shared = SHARED.with(|s| s.get().unwrap());
    let own = use_hook(|| Signal::new(1u64));
    let memo = use_hook(|| Memo::new(move || shared() + own()));
    use_hook(|| effect(move || { RUNS.with(|r| r.set(r.get() + 1)); black_box(memo()); }));
    use_hook(|| std::rc::Rc::new(Alive::new()));
    RENDERS.with(|r| r.set(r.get() + 1));
    VNode::empty()
}

/// The app: `ROWS` rows while shown.
fn rows() -> Element {
    let shown = use_hook(|| { let s = Signal::new(false); SHOWN.with(|c| c.set(Some(s))); SHARED.with(|c| c.set(Some(Signal::new(1)))); s });
    if !shown() { return VNode::empty(); }
    let children: Vec<VNode> = (0..ROWS).map(|i| VNode::new(Some(i.to_string()), ONE, Box::new([DynamicNode::Component(VComponent::new(row, (), "row"))]), Box::new([]))).collect();
    Ok(VNode::new(None, ONE, Box::new([DynamicNode::Fragment(children)]), Box::new([])))
}

fn mount_churn() -> (f64, f64, f64) {
    let dioxus = {
        let mut dom = VirtualDom::new(rows);
        dom.rebuild_in_place();
        let mut shown = SHOWN.with(|c| c.get().unwrap());
        let _g = RuntimeGuard::new(dom.runtime());
        let mut toggle = |dom: &mut VirtualDom, on: bool| { shown.set(on); dom.process_events(); dom.render_immediate(&mut NoOpMutations); dom.process_events(); };
        // Warm, and check: the rows render, their effects run, and their
        // hooks go with them.
        toggle(&mut dom, true);
        assert_eq!((RENDERS.with(Cell::get), RUNS.with(Cell::get), ALIVE.with(Cell::get)), (ROWS, ROWS, ROWS as isize));
        toggle(&mut dom, false);
        assert_eq!(ALIVE.with(Cell::get), 0, "unmounted rows' hooks dropped");
        time(ROWS * ROUNDS, || for _ in 0..ROUNDS { toggle(&mut dom, true); toggle(&mut dom, false); })
    };
    let reactive = craft_reactive::root(|cx| {
        let shared = cx.input(1u64);
        let mut round = || {
            let rows: Vec<_> = (0..ROWS).map(|_| cx.scope(|cx| {
                let own = cx.input(1u64);
                let memo = cx.derive(move |cx| cx[shared] + cx[own]);
                cx.effect(move |cx| cx[memo], |_, v| { black_box(v); });
            }).0).collect();
            cx.flush();
            for r in rows { cx.dispose_scope(r); }
            cx.flush();
        };
        round();
        time(ROWS * ROUNDS, || for _ in 0..ROUNDS { round(); })
    });
    let planes = craft_planes::root(|cx| {
        let shared = cx.input(1u64);
        let mut rows = Vec::with_capacity(ROWS);
        let mut round = |cx: &mut craft_planes::Cx| {
            rows.clear();
            for _ in 0..ROWS {
                rows.push(cx.scope(|cx| {
                    let own = cx.input(1u64);
                    let memo = cx.derive(move |cx| cx[shared] + cx[own]);
                    cx.effect(move |cx| cx[memo], |_, v| { black_box(v); });
                }).0);
            }
            cx.flush();
            for &r in &rows { cx.dispose(r); }
            cx.flush();
        };
        round(cx);
        time(ROWS * ROUNDS, || for _ in 0..ROUNDS { round(cx); })
    });
    (dioxus, reactive, planes)
}

/// Memos (and effects over them) switching source on every write.
fn switch_churn() -> (f64, f64, f64) {
    let dioxus = {
        let mut dx = Dx::new();
        let (mut sel, ms) = dx.in_app(|| {
            let (sel, a, b) = (Signal::new(false), Signal::new(1u64), Signal::new(2u64));
            let ms: Vec<Memo<u64>> = (0..ROWS as u64).map(|i| Memo::new(move || if sel() { a() + i } else { b() + i })).collect();
            for &m in &ms { effect(move || { black_box(m()); }); }
            (sel, ms)
        });
        let _g = dx.guard();
        dx.process();
        let mut on = false;
        time(ROWS * ROUNDS, || for _ in 0..ROUNDS { on = !on; sel.set(on); dx.process(); for m in &ms { black_box(m()); } })
    };
    let reactive = craft_reactive::root(|cx| {
        let (sel, a, b) = (cx.input(false), cx.input(1u64), cx.input(2u64));
        let ms: Vec<_> = (0..ROWS as u64).map(|i| cx.derive(move |cx| if cx[sel] { cx[a] + i } else { cx[b] + i })).collect();
        for &m in &ms { cx.effect(move |cx| cx[m], |_, v| { black_box(v); }); }
        cx.flush();
        let mut on = false;
        time(ROWS * ROUNDS, || for _ in 0..ROUNDS { on = !on; cx.transaction(|cx| cx[sel] = on); for &m in &ms { black_box(cx[m]); } })
    });
    let planes = craft_planes::root(|cx| {
        let (sel, a, b) = (cx.input(false), cx.input(1u64), cx.input(2u64));
        let ms: Vec<_> = (0..ROWS as u64).map(|i| cx.derive(move |cx| if cx[sel] { cx[a] + i } else { cx[b] + i })).collect();
        for &m in &ms { cx.effect(move |cx| cx[m], |_, v| { black_box(v); }); }
        cx.flush();
        let mut on = false;
        time(ROWS * ROUNDS, || for _ in 0..ROUNDS { on = !on; cx.transaction(|cx| cx[sel] = on); for &m in &ms { black_box(cx[m]); } })
    });
    (dioxus, reactive, planes)
}

fn main() {
    println!("{:<58} {:>9} {:>9} {:>9} {:>8}", "ns per row", "dioxus", "reactive", "planes", "planes");
    let (d, r, p) = mount_churn();
    println!("{:<58} {:>9.1} {:>9.1} {:>9.1} {:>7.1}x", "mount + run + unmount (signal, memo, effect)", d, r, p, d / p);
    let (d, r, p) = switch_churn();
    println!("{:<58} {:>9.1} {:>9.1} {:>9.1} {:>7.1}x", "dependency switch (memo + effect), write + run + read", d, r, p, d / p);
}
