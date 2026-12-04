//! The routes by which a cycle can form. Each read that closes one panics.

use craft_reactive::{root, Derived};
use std::cell::Cell;
use std::rc::Rc;

// 1. A handle stored in an input.
#[test]
#[should_panic(expected = "cycle")]
fn through_an_input() {
    root(|cx| {
        let target = cx.input(None::<&Derived<i32>>);
        let a = cx.derive(|cx| match cx[target] { Some(d) => cx[d] + 1, None => 0 });
        cx[target] = Some(a);
        let _ = cx[a];
    });
}

// 2. A handle smuggled through shared interior mutability the rule captures.
#[test]
#[should_panic(expected = "cycle")]
fn through_a_captured_cell() {
    root(|cx| {
        let x = cx.input(0);
        let slot: Rc<Cell<Option<&Derived<i32>>>> = Rc::new(Cell::new(None));
        let seen = slot.clone();
        let a = cx.derive(move |cx| cx[x] + seen.get().map_or(0, |d| cx[d]));
        let b = cx.derive(|cx| cx[a] + 1);
        slot.set(Some(b));
        cx[x] += 1;
        let _ = cx[b]; // a reads b, which reads a
    });
}

mod scoped {
    //! A higher-kinded scoped thread-local, as in the `scoped-tls-hkt`
    //! crate. Sound in isolation: `with` lends the callback only while `set`
    //! runs.
    use std::cell::Cell;
    thread_local!(static SLOT: Cell<Option<*const (dyn Fn() + 'static)>> = const { Cell::new(None) });
    pub fn set<R>(f: &dyn Fn(), body: impl FnOnce() -> R) -> R {
        struct Reset(Option<*const (dyn Fn() + 'static)>);
        impl Drop for Reset { fn drop(&mut self) { SLOT.with(|s| s.set(self.0)) } }
        let p: *const (dyn Fn() + '_) = f;
        // SAFETY: only the lifetime is erased; `with` lends it for less than `set`.
        let p: *const (dyn Fn() + 'static) = unsafe { core::mem::transmute(p) };
        let _reset = Reset(SLOT.with(|s| s.replace(Some(p))));
        body()
    }
    pub fn with(g: impl FnOnce(&dyn Fn())) {
        // SAFETY: the pointer is live while the enclosing `set` runs.
        if let Some(p) = SLOT.with(|s| s.get()) { g(unsafe { &*p }) }
    }
}

// 3. A suspended outer rule's context, used inside the rule it is waiting
// on. When cyclic reads returned the old value, `out` kept a reference to
// `low`'s old string past `low`'s rewrite: a use-after-free (Miri).
#[test]
#[should_panic(expected = "cycle")]
fn through_a_suspended_rules_context() {
    root(|cx| {
        let go = cx.input(0);
        let trigger = cx.input(0);
        let low = cx.derive(|cx| { scoped::with(|f| f()); format!("low {}", cx[trigger]) });
        let high = cx.derive(|cx| {
            let _ = cx[go];
            let out: Cell<Option<&String>> = Cell::new(None);
            let callback = || out.set(Some(&cx[low]));
            scoped::set(&callback, || cx[low].len());
            out.get().map(|s| s.clone()).unwrap_or_default()
        });
        cx[go] += 1;
        cx[trigger] += 1;
        let _ = cx[high];
    });
}

/// A cycle's panic names the loop, cell by cell, and in a debug build
/// where each of its cells was made.
#[test]
fn a_cycle_names_its_loop_and_where_its_cells_were_made() {
    let message = std::panic::catch_unwind(|| root(|cx| {
        let x = cx.input(0);
        let slot: Rc<Cell<Option<&Derived<i32>>>> = Rc::new(Cell::new(None));
        let seen = slot.clone();
        let a = cx.derive(move |cx| cx[x] + seen.get().map_or(0, |d| cx[d]));
        let b = cx.derive(|cx| cx[a] + 1);
        slot.set(Some(b));
        cx[x] += 1;
        let _ = cx[b];
    })).unwrap_err();
    let message = message.downcast_ref::<String>().expect("a formatted message");
    assert!(message.starts_with("cycle: cell "), "{message}");
    assert!(message.contains(" -> "), "the loop, cell by cell: {message}");
    if cfg!(debug_assertions) {
        assert!(message.matches("made at tests/probe_cycles.rs:").count() == 2, "both cells' lines: {message}");
    }
}
