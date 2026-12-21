//! Broadcast edges (FAMILIES.md §3.2): the slots of a family that read a
//! cell whole share one edge, a subset of bits; a write ORs its words into
//! the family's planes. Everything here is checked against a computation
//! from scratch, and runs against what changed.

use craft_reactive::{root, Chain, Model};
use std::cell::Cell;

#[derive(PartialEq, Clone, Debug, Model)]
pub struct Cfg { pub scale: u64, pub bias: u64 }

/// Entries reading a shared cell share a subset; one write re-runs exactly
/// them, and entries that stop reading it leave it.
#[test]
fn entries_reading_one_cell_share_a_subset() {
    let runs = Cell::new(0u32);
    root(|cx| {
        let items = cx.keyed::<u32, u64>();
        for k in 0..300 { cx.insert(items, k, k as u64); }
        let factor = cx.input(1u64);
        let mode = cx.input(0u64);
        let runs = &runs;
        // Entries whose value is a multiple of 3 read `factor` only when
        // `mode` is 0; every entry reads `mode`.
        let total = items.incremental().map(move |cx, _, &v| { runs.set(runs.get() + 1); if v % 3 == 0 && cx[mode] == 0 { v * cx[factor] } else { v + cx[mode] } }).sum(cx);
        let scratch = |factor: u64, mode: u64| (0..300u64).map(|v| if v % 3 == 0 && mode == 0 { v * factor } else { v + mode }).sum::<u64>();
        assert_eq!(cx[total], scratch(1, 0));
        assert!(cx.__subsets() >= 2, "factor and mode each have a subset: {}", cx.__subsets());
        runs.set(0);
        cx[factor] = 2;
        assert_eq!(cx[total], scratch(2, 0));
        assert_eq!(runs.get(), 100, "the hundred readers of factor");
        runs.set(0);
        cx[mode] = 1;
        assert_eq!(cx[total], scratch(2, 1));
        assert_eq!(runs.get(), 300, "every entry reads mode");
        runs.set(0);
        cx[factor] = 3;
        assert_eq!(cx[total], scratch(3, 1));
        assert_eq!(runs.get(), 0, "none reads factor now: they left its subset");
        cx[mode] = 0;
        assert_eq!(cx[total], scratch(3, 0));
        runs.set(0);
        cx[factor] = 4;
        assert_eq!(cx[total], scratch(4, 0));
        assert_eq!(runs.get(), 100, "back in");
        // Entries removed leave it too.
        for k in 0..150 { cx.remove(items, &k); }
        runs.set(0);
        cx[factor] = 5;
        assert_eq!(cx[total], (150..300u64).map(|v| if v % 3 == 0 { v * 5 } else { v }).sum::<u64>());
        assert_eq!(runs.get(), 50);
    });
}

/// A field write reaches only the subset's slots that read the field (or
/// the whole value); slots that read the whole value share the subset.
#[test]
fn a_field_write_reruns_the_slots_that_read_it() {
    let runs = Cell::new(0u32);
    root(|cx| {
        let items = cx.keyed::<u32, u64>();
        for k in 0..64 { cx.insert(items, k, k as u64); }
        let cfg = cx.model(Cfg { scale: 2, bias: 1 });
        let runs = &runs;
        // Even entries read the whole value, odd ones a field.
        let total = items.incremental().map(move |cx, _, &v| { runs.set(runs.get() + 1); if v % 2 == 0 { v * cx[cfg].scale } else { v + cx[cfg.bias] } }).sum(cx);
        let scratch = |scale: u64, bias: u64| (0..64u64).map(|v| if v % 2 == 0 { v * scale } else { v + bias }).sum::<u64>();
        assert_eq!(cx[total], scratch(2, 1));
        runs.set(0);
        cx[cfg.scale] = 3;
        assert_eq!(cx[total], scratch(3, 1));
        assert_eq!(runs.get(), 32, "the whole-value readers, not the bias readers");
        runs.set(0);
        cx[cfg.bias] = 5;
        assert_eq!(cx[total], scratch(3, 5));
        assert_eq!(runs.get(), 64, "both");
    });
}

/// Bindings reading a shared cell share a subset; unbound ones leave it.
#[test]
fn bindings_share_a_subset_and_leave_it() {
    std::thread_local! { static DELIVERED: Cell<u32> = const { Cell::new(0) }; }
    struct Delivered;
    impl Delivered { fn get(&self) -> u32 { DELIVERED.with(Cell::get) } }
    let delivered = Delivered;
    root(|cx| {
        let theme = cx.input(0u64);
        let family = cx.bindings(|_, _: &mut u32, _: &u64| { });
        let counted = cx.bindings(|_, _: &mut (), _: &u64| DELIVERED.with(|d| d.set(d.get() + 1)));
        let mut bound = Vec::new();
        for k in 0..40u64 { bound.push(counted.bind(cx, (), move |cx| cx[theme] + k)); family.bind(cx, k as u32, move |cx| cx[theme]); }
        assert_eq!(delivered.get(), 40);
        assert!(cx.__subsets() >= 2);
        cx[theme] = 1;
        cx.flush();
        assert_eq!(delivered.get(), 80);
        for b in bound.drain(..30) { counted.unbind(cx, b); }
        cx[theme] = 2;
        cx.flush();
        assert_eq!(delivered.get(), 90, "the ten still bound");
        for b in bound.drain(..) { counted.unbind(cx, b); }
        cx[theme] = 3;
        cx.flush();
        assert_eq!(delivered.get(), 90);
    });
    let _ = delivered;
}

/// A scope's chain whose entries read a root cell through a subset: the
/// scope's end frees the entries' readers, and the subset with them.
#[test]
fn a_scopes_family_takes_its_subset_with_it() {
    root(|cx| {
        let items = cx.keyed::<u32, u64>();
        for k in 0..50 { cx.insert(items, k, k as u64); }
        let factor = cx.input(2u64);
        let (child, seen) = cx.scope(|s| { let total = items.incremental().map(move |cx, _, &v| v * cx[factor]).sum(s); s.effect(move |cx| cx[total], |_, _| {}); 0 });
        let _ = seen;
        cx.flush();
        assert_eq!(cx.__subsets(), 1);
        cx.dispose_scope(child);
        cx.flush();
        assert_eq!(cx.__subsets(), 0, "gone with its readers");
        cx[factor] = 3;
        cx.flush();
        let total = items.incremental().map(move |cx, _, &v| v * cx[factor]).sum(cx);
        assert_eq!(cx[total], (0..50u64).map(|v| v * 3).sum::<u64>());
        assert_eq!(cx.__subsets(), 1, "a new family makes its own");
    });
}
