#![cfg(feature = "std")]
//! `flush_in` is `flush` with the computes on a pool: after a panic, and
//! with a host's round hook.
use craft_planes::{Pool, root_shared, Cx, Shared, Input};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, atomic::{AtomicU64, Ordering::Relaxed}};

#[test]
fn a_panicking_effect_does_not_stop_later_deliveries() {
    craft_planes::__always_on_threads();
    root_shared(|cx| {
        let a = cx.input(1u64);
        let b = cx.input(1u64);
        let seen = Arc::new(AtomicU64::new(0));
        let s = seen.clone();
        cx.effect(move |cx| cx[a], |_, v| if v == 2 { panic!("an effect") });
        cx.effect(move |cx| cx[b], move |_, v| s.store(v, Relaxed));
        cx.flush_in(Pool::of(2));
        cx[a] = 2;
        assert!(catch_unwind(AssertUnwindSafe(|| cx.flush_in(Pool::of(2)))).is_err());
        cx.transaction(|cx| cx[b] = 7);
        assert_eq!(seen.load(Relaxed), 7, "a transaction's end delivers");
        let (scope, held) = cx.scope(|cx| { let held = Arc::new(()); let h = held.clone(); cx.derive(move |_| Arc::strong_count(&h)); held });
        cx.dispose(scope);
        assert_eq!(Arc::strong_count(&held), 1, "a disposed scope frees what it held");
    });
}

/// An effect of the root delivered while a child is built makes the root's
/// cells, not the child's.
#[test]
fn an_effect_makes_cells_in_its_own_scope() {
    craft_planes::__always_on_threads();
    craft_planes::fresh_shared(|cx| {
        let log = cx.input(0u64);
        let made = cx.input(None);
        cx.effect(move |cx| cx[log], move |cx, v| if v > 0 { let new = cx.input(v); cx[made] = Some(new); });
        cx.flush_in(Pool::of(2));
        let (child, ()) = cx.scope(|cx| { cx[log] = 3; cx.flush_in(Pool::of(2)); });
        cx.dispose(child);
        let new = cx[made].unwrap();
        assert_eq!(cx[new], 3);
    });
}

static LAYOUT: AtomicU64 = AtomicU64::new(0);
static CELLS: std::sync::Mutex<Option<(Input<u64>, Input<u64>)>> = std::sync::Mutex::new(None);

fn hook(cx: &mut Cx<Shared>) {
    LAYOUT.fetch_add(1, Relaxed);
    let (tree, layout) = CELLS.lock().unwrap().unwrap();
    let size = cx[tree] * 2;
    cx.set(layout, size);
}

#[test]
fn the_round_hook_runs() {
    craft_planes::__always_on_threads();
    root_shared(|cx| {
        let (tree, layout) = (cx.input(1u64), cx.input(0u64));
        *CELLS.lock().unwrap() = Some((tree, layout));
        let seen = Arc::new(AtomicU64::new(0));
        let s = seen.clone();
        cx.effect(move |cx| cx[layout], move |_, v| s.store(v, Relaxed));
        cx.on_round(hook);
        cx.flush_in(Pool::of(2));
        assert_eq!(seen.load(Relaxed), 2);
        cx[tree] = 5;
        cx.flush_in(Pool::of(2));
        assert_eq!(seen.load(Relaxed), 10);
    });
}

/// The same for a borrow (`alloc`): safe code would read freed memory.
#[test]
fn an_effects_allocation_lives_as_long_as_its_borrow() {
    craft_planes::__always_on_threads();
    let held = Arc::new(());
    let h = held.clone();
    craft_planes::fresh_shared(|cx| {
        let log = cx.input(0u64);
        let kept: Input<Option<&Arc<()>>, _> = cx.input(None);
        cx.effect(move |cx| cx[log], move |cx, v| if v > 0 { let new = cx.alloc_owned(h.clone()); cx[kept] = Some(new); });
        cx.flush_in(Pool::of(2));
        let (child, ()) = cx.scope(|cx| { cx[log] = 3; cx.flush_in(Pool::of(2)); });
        cx.dispose(child);
        assert!(cx[kept].is_some());
        assert_eq!(Arc::strong_count(&held), 3, "`kept` still borrows the root's allocation");
    });
}
