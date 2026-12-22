//! Effects that write, and reads that do not track.

use std::cell::RefCell;
use std::rc::Rc;

/// An effect's apply writes a cell another effect reads: both run in the
/// same flush. The second sees the new value exactly once.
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

#[test]
fn sparse_pending_effects_deliver_once_in_creation_order_after_disposal() {
    use craft_planes::{Cx, Effect, Input};

    fn observe(cx: &mut Cx, source: Input<u64>, index: usize, log: Rc<RefCell<Vec<usize>>>) -> Effect {
        cx.effect(move |cx| cx[source], move |_, _| log.borrow_mut().push(index))
    }

    craft_planes::root(|cx| {
        let log = Rc::new(RefCell::new(Vec::new()));
        let sources: Vec<_> = (0..130).map(|_| cx.input(0u64)).collect();
        let effects: Vec<_> = sources.iter().enumerate()
            .map(|(i, &source)| observe(cx, source, i, log.clone())).collect();
        cx.flush();
        log.borrow_mut().clear();

        cx.transaction(|cx| {
            cx[sources[129]] = 1;
            cx[sources[64]] = 1;
            cx[sources[0]] = 1;
            cx.dispose(effects[64]);
            cx[sources[65]] = 1;
            cx[sources[129]] = 2;
        });
        assert_eq!(*log.borrow(), [0, 65, 129]);

        log.borrow_mut().clear();
        observe(cx, sources[64], 130, log.clone());
        cx[sources[129]] = 3;
        cx.flush();
        assert_eq!(*log.borrow(), [129, 130]);
    });
}

#[test]
fn reader_index_tracks_only_subscribers_after_slots_and_families_leave() {
    const SLOTS: usize = 1280;
    craft_planes::root(|cx| {
        let source = cx.input(0u64);
        let alternate = cx.input(0u64);
        let deliveries = Rc::new(RefCell::new(Vec::new()));
        let mut switches = Vec::new();
        for index in 0..SLOTS {
            let switched = cx.input(false);
            switches.push(switched);
            let deliveries = deliveries.clone();
            cx.effect(move |cx| if cx[switched] { cx[alternate] } else { cx[source] },
                move |_, _| deliveries.borrow_mut().push(index));
        }
        // Each expansion has a distinct compute site, placing it in its own family.
        macro_rules! observers {
            ($($index:literal),*) => { [$(cx.effect(move |cx| (cx[source], SLOTS + $index), {
                let deliveries = deliveries.clone();
                move |_, (_, index)| deliveries.borrow_mut().push(index)
            })),*] };
        }
        let other_families = observers!(0, 1, 2, 3, 4, 5, 6, 7, 8, 9);
        cx.flush();
        deliveries.borrow_mut().clear();
        cx.transaction(|cx| cx[source] = 1);
        assert!(deliveries.borrow().iter().copied().eq(0..SLOTS + 10));

        cx.transaction(|cx| {
            for (index, switched) in switches.iter().copied().enumerate() {
                if index != 127 && index != SLOTS - 1 { cx[switched] = true; }
            }
            for &effect in &other_families[..9] { cx.dispose(effect); }
        });
        deliveries.borrow_mut().clear();

        cx.transaction(|cx| cx[source] = 2);
        assert_eq!(*deliveries.borrow(), [127, SLOTS - 1, SLOTS + 9]);

        cx.transaction(|cx| {
            cx[switches[127]] = true;
            cx.dispose(other_families[9]);
        });
        deliveries.borrow_mut().clear();
        cx.transaction(|cx| cx[source] = 3);
        assert_eq!(*deliveries.borrow(), [SLOTS - 1]);

        cx.transaction(|cx| cx[switches[0]] = false);
        deliveries.borrow_mut().clear();
        cx.transaction(|cx| cx[source] = 4);
        assert_eq!(*deliveries.borrow(), [0, SLOTS - 1]);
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

/// Deferred past the limit (a host that flushes once a frame): no panic;
/// the effect waits for the next flush, bindings deliver now, and the host
/// is told once.
#[test]
fn past_a_deferring_limit_effects_wait_for_the_next_flush() {
    craft_planes::root(|cx| {
        cx.defer_past_round_limit(true);
        let x = cx.input(0u64);
        let runs = Rc::new(std::cell::Cell::new(0u32));
        let r = runs.clone();
        cx.effect(move |cx| cx[x], move |cx, v| { r.set(r.get() + 1); cx[x] = v + 1 });
        let shown = Rc::new(std::cell::Cell::new(0u64));
        let family = cx.bindings(|_: &mut craft_planes::Cx, target: &mut Rc<std::cell::Cell<u64>>, v: &u64| target.set(*v));
        // Binding flushes too (a transaction): one deferral already.
        cx.bind(family, shown.clone(), move |cx| cx[x]);
        assert!(cx.take_deferred());
        runs.set(0);
        cx.flush();
        let first = runs.get();
        assert!(first > 0 && first <= craft_planes::DEFAULT_ROUND_LIMIT, "{first}");
        assert!(cx.take_deferred(), "the host is told");
        assert!(!cx.take_deferred(), "once");
        assert!(shown.get() > 0, "the binding delivered meanwhile");
        cx.flush();
        assert!(runs.get() > first, "the next flush goes on");
    });
}

/// An effect whose apply opens a transaction (making a binding, ending a
/// scope) does not flush inside the flush: what it made pending is the
/// next round's, so nothing recurses.
#[test]
fn a_transaction_inside_an_apply_does_not_nest_a_flush() {
    craft_planes::root(|cx| {
        let x = cx.input(0u64);
        let depth = Rc::new(std::cell::Cell::new(0u32));
        let deepest = Rc::new(std::cell::Cell::new(0u32));
        let (d, m) = (depth.clone(), deepest.clone());
        cx.effect(move |cx| cx[x], move |cx, v| {
            d.set(d.get() + 1);
            m.set(m.get().max(d.get()));
            if v < 20 { cx.transaction(|cx| cx[x] = v + 1); }
            d.set(d.get() - 1);
        });
        cx.flush();
        assert_eq!(cx[x], 20);
        assert_eq!(deepest.get(), 1, "each run is its own round");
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

#[test]
fn promoting_scheduled_effects_does_not_consume_another_round() {
    for n in [1, 2, 8, 31, 32, 64, 129, 1100] {
        craft_planes::root(|cx| {
            let input = cx.input(0);
            let parity = cx.derive(move |cx| cx[input] % 2);
            let log = Rc::new(RefCell::new(Vec::new()));
            for i in 0..n {
                let log = log.clone();
                cx.effect(move |cx| cx[parity], move |_, value| log.borrow_mut().push((i, value)));
            }
            cx.flush();
            log.borrow_mut().clear();
            // One delivery round and the final check for more work.
            cx.set_round_limit(2);
            cx.transaction(|cx| cx[input] = 1);
            assert!(log.borrow().iter().copied().eq((0..n).map(|i| (i, 1))));
            log.borrow_mut().clear();
            cx.transaction(|cx| cx[input] = 3);
            assert!(log.borrow().is_empty());
            cx.transaction(|cx| cx[input] = 4);
            assert!(log.borrow().iter().copied().eq((0..n).map(|i| (i, 0))));
        });
    }
}

#[test]
fn already_delivered_effects_requeue_when_an_apply_changes_the_source() {
    craft_planes::root(|cx| {
        let input = cx.input(0);
        let value = cx.derive(move |cx| cx[input]);
        let log = Rc::new(RefCell::new(Vec::new()));
        for i in 0..130 {
            let log = log.clone();
            cx.effect(move |cx| cx[value], move |cx, v| {
                log.borrow_mut().push((i, v));
                if i == 64 && v == 1 { cx[input] = 2; }
            });
        }
        cx.flush();
        log.borrow_mut().clear();
        cx.transaction(|cx| cx[input] = 1);
        let expected = (0..65).map(|i| (i, 1))
            .chain((65..130).map(|i| (i, 2)))
            .chain((0..65).map(|i| (i, 2)));
        assert!(log.borrow().iter().copied().eq(expected));
    });
}

/// One effect's panic is the flush's, once the others have been delivered.
#[test]
fn a_panicking_apply_stops_no_other_effect() {
    craft_planes::root(|cx| {
        let input = cx.input(0);
        let value = cx.derive(move |cx| cx[input]);
        let after = cx.input(0);
        let log = Rc::new(RefCell::new(Vec::new()));
        for i in 0..130 {
            let log = log.clone();
            cx.effect(move |cx| cx[value], move |cx, v| {
                log.borrow_mut().push(i);
                if v == 1 && i == 60 { cx[after] = 1; }
                if v == 1 && (i == 62 || i == 90) { panic!("effect {i} failed"); }
            });
        }
        let late = log.clone();
        cx.effect(move |cx| cx[after], move |_, v| late.borrow_mut().push(1000 + v));
        cx.flush();
        log.borrow_mut().clear();
        cx[input] = 1;
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| cx.flush()));
        // The first one's.
        assert_eq!(result.unwrap_err().downcast_ref::<String>().unwrap(), "effect 62 failed");
        // Every other, and the round their writes made.
        assert!(log.borrow().iter().copied().eq((0..130).chain([1001])));
        // Delivered, if not to the end: not again.
        cx.flush();
        assert_eq!(log.borrow().len(), 131);
        cx.transaction(|cx| cx[input] = 2);
        assert!(log.borrow()[131..].iter().copied().eq(0..130));
    });
}

/// A compute's panic: the effect tries again at the next flush, the others
/// do not wait for it.
#[test]
fn a_panicking_compute_is_tried_again_alone() {
    craft_planes::root(|cx| {
        let (input, broken) = (cx.input(0), cx.input(false));
        let log = Rc::new(RefCell::new(Vec::new()));
        let mut handles = Vec::new();
        for i in 0..5 {
            let log = log.clone();
            handles.push(cx.effect(move |cx| { let v = cx[input]; assert!(!(cx[broken] && i % 2 == 1), "effect {i}"); v }, move |_, v| log.borrow_mut().push((i, v))));
        }
        cx.flush();
        log.borrow_mut().clear();
        let flush = |cx: &mut craft_planes::Cx| std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| cx.flush())).is_err();
        cx[broken] = true;
        cx[input] = 1;
        assert!(flush(cx));
        assert_eq!(*log.borrow(), [(0, 1), (2, 1), (4, 1)]);
        assert!(flush(cx), "still broken");
        cx.dispose(handles[3]);
        cx[broken] = false;
        assert!(!flush(cx));
        assert_eq!(*log.borrow(), [(0, 1), (2, 1), (4, 1), (1, 1)]);
        // Nothing is stuck: a transaction delivers, a scope is dropped.
        let held = Rc::new(());
        let h = held.clone();
        let (s, _) = cx.scope(|cx| { cx.effect(|_| 0, move |_, _| { let _ = &h; }); });
        cx.dispose(s);
        assert_eq!(Rc::strong_count(&held), 1);
        cx.transaction(|cx| cx[input] = 2);
        assert_eq!(log.borrow().len(), 8);
    });
}
