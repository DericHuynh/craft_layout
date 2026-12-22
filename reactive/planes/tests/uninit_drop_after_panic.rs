//! A rule panics on its first run and the panic is caught where no frame
//! guard is: by a rule reading it, by `settle`'s caller (few cells to
//! settle), or by `is_pending`'s. The slot keeps `PRESENT` with no value
//! ever written, and the context drops it: a drop of uninitialized memory.
#![cfg(feature = "std")]
use craft_planes::{Cx, Shared};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicI64, Ordering::SeqCst};
use std::sync::Arc;

/// Counts its live values: a drop of one never made goes below zero.
/// (No pointer in it: nothing worse than the count natively. Under Miri,
/// `cargo miri test`, a `String` in its place is reported at the drop.)
static LIVE: [AtomicI64; 3] = [const { AtomicI64::new(0) }; 3];
struct Value<const N: usize>;
impl<const N: usize> Value<N> { fn new() -> Self { LIVE[N].fetch_add(1, SeqCst); Value } }
impl<const N: usize> Drop for Value<N> { fn drop(&mut self) { LIVE[N].fetch_sub(1, SeqCst); } }
impl<const N: usize> PartialEq for Value<N> { fn eq(&self, _: &Self) -> bool { false } }

fn panics<R>(f: impl FnOnce() -> R) -> bool { catch_unwind(AssertUnwindSafe(f)).is_err() }

#[test]
fn a_rule_catches_its_sources_panic() {
    let mut cx: Cx = Cx::new();
    let bad = cx.derive(|_| -> Value<0> { if true { panic!("boom") } Value::new() });
    let guard = cx.derive(move |cx| panics(|| { let _ = &cx[bad]; }));
    assert!(cx[guard]);
    drop(cx);
    assert_eq!(LIVE[0].load(SeqCst), 0, "a value never made was dropped");
}

#[test]
fn settle_of_few_cells_panics() {
    craft_planes::__always_on_threads();
    let mut cx = Cx::<Shared>::new();
    cx.derive(|_| -> Value<1> { if true { panic!("boom") } Value::new() });
    assert!(panics(|| cx.settle_on(1)));
    drop(cx);
    assert_eq!(LIVE[1].load(SeqCst), 0, "a value never made was dropped");
}

#[test]
fn is_pending_panics() {
    let mut cx: Cx = Cx::new();
    let bad = cx.derive(|_| -> Value<2> { if true { panic!("boom") } Value::new() });
    assert!(panics(|| cx.is_pending(bad)));
    drop(cx);
    assert_eq!(LIVE[2].load(SeqCst), 0, "a value never made was dropped");
}

/// The frames left behind also break what runs after: the cell that
/// panicked reads as a cycle for good.
#[test]
fn a_cell_that_panicked_in_settle_runs_again() {
    craft_planes::__always_on_threads();
    let mut cx = Cx::<Shared>::new();
    let x = cx.input(1u64);
    let a = cx.derive(move |cx| -> String { assert!(cx[x] != 1, "boom"); "fine".into() });
    let all = Arc::new(());
    assert!(panics(|| cx.settle_on(1)));
    cx[x] = 2;
    assert_eq!(cx[a], "fine");
    drop(all);
}
