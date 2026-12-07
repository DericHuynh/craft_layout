//! Effects that write, and reads that do not track.

use std::cell::RefCell;
use std::rc::Rc;

/// An effect's apply writes a cell another effect reads: both run in the
/// same flush, the second (made after) seeing the write already, once, as
/// craft_reactive's.
#[test]
fn an_effect_writes_a_cell_another_reads() {
    craft_planes::root(|cx| {
        let log = Rc::new(RefCell::new(Vec::new()));
        let x = cx.input(1u64);
        let doubled = cx.input(0u64);
        let l = log.clone();
        cx.effect(move |cx| cx[x], move |cx, v| { l.borrow_mut().push(("first", v)); cx[doubled] = v * 2; });
        let l = log.clone();
        cx.effect(move |cx| cx[doubled], move |_, v| l.borrow_mut().push(("second", v)));
        cx.flush();
        assert_eq!(*log.borrow(), [("first", 1), ("second", 2)]);
        log.borrow_mut().clear();
        cx.transaction(|cx| cx[x] = 5);
        assert_eq!(*log.borrow(), [("first", 5), ("second", 10)]);
    });
}

/// An effect writing what it reads until it settles.
#[test]
fn an_effect_may_write_what_it_reads_until_it_settles() {
    craft_planes::root(|cx| {
        let x = cx.input(0u64);
        cx.effect(move |cx| cx[x], move |cx, v| if v < 10 { cx[x] = v + 1; });
        cx.flush();
        assert_eq!(cx[x], 10);
    });
}

/// Effects that keep writing what they read are a bug: a panic.
#[test]
#[should_panic(expected = "effects keep writing what they read")]
fn an_effect_that_never_settles_panics() {
    craft_planes::root(|cx| {
        let x = cx.input(0u64);
        cx.effect(move |cx| cx[x], move |cx, v| cx[x] = v + 1);
        cx.flush();
    });
}

/// The panic leaves the graph sound: caught, a later write reaches the
/// effect again. A raised limit lets a chain that ends run through.
#[test]
fn the_round_limit_is_a_setting_and_its_panic_leaves_the_graph_sound() {
    craft_planes::root(|cx| {
        let x = cx.input(0u64);
        let runs = Rc::new(std::cell::Cell::new(0u32));
        let r = runs.clone();
        // Counts up to 100, one round each.
        cx.effect(move |cx| cx[x], move |cx, v| { r.set(r.get() + 1); if v < 100 { cx[x] = v + 1 } });
        let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| cx.flush()));
        assert!(caught.is_err());
        assert_eq!(runs.get(), craft_planes::DEFAULT_ROUND_LIMIT);
        cx.set_round_limit(1000);
        cx[x] = 0;
        cx.flush();
        assert_eq!(cx[x], 100);
        assert_eq!(runs.get(), craft_planes::DEFAULT_ROUND_LIMIT + 101, "it runs again after the panic");
    });
}

/// A rule reading a cell untracked does not run again when it changes.
#[test]
fn an_untracked_read_is_no_dependency() {
    let runs = Rc::new(std::cell::Cell::new(0));
    craft_planes::root(|cx| {
        let (a, b) = (cx.input(1u64), cx.input(10u64));
        let doubled_b = cx.derive(move |cx| cx[b] * 2);
        let r = runs.clone();
        let d = cx.derive(move |cx| { r.set(r.get() + 1); cx[a] + cx.untrack(|cx| cx[doubled_b]) });
        assert_eq!(cx[d], 21);
        cx[b] = 20;
        assert_eq!(cx[d], 21, "b is not a dependency");
        assert_eq!(runs.get(), 1);
        cx[a] = 2;
        assert_eq!(cx[d], 42, "a is, and the untracked read is fresh");
        assert_eq!(runs.get(), 2);
    });
}
