//! Exercise the unwind path joining the packed snapshot proof to real callbacks.
use std::{
    cell::RefCell,
    panic::{AssertUnwindSafe, catch_unwind},
    rc::Rc,
};

#[test]
fn interrupted_delivery_preserves_overlapping_and_unrelated_callback_writes() {
    // One word, several words, then a set large enough for multiple reader batches.
    for n in [64, 194, 1100] {
        craft_planes::root(|cx| {
            let input = cx.input(0);
            let read = cx.derive(move |cx| cx[input] % 2);
            let bonus = cx.input(0);
            let log = Rc::new(RefCell::new(Vec::new()));
            let mut handles = Vec::new();
            for i in 0..n {
                let log = log.clone();
                handles.push(cx.effect(
                    move |cx| {
                        let a = if i % 3 != 1 { cx[read] } else { 0 };
                        let b = if i % 4 != 0 { cx[bonus] } else { 0 };
                        a + b
                    },
                    move |cx, value| {
                        log.borrow_mut().push((i, value));
                        if i == 63 && value == 1 {
                            cx[bonus] = 10;
                            panic!("interrupted after writing");
                        }
                    },
                ));
            }
            cx.flush();
            log.borrow_mut().clear();

            cx[input] = 1;
            let failed = catch_unwind(AssertUnwindSafe(|| cx.flush()));
            assert!(failed.is_err());
            let mut expected = (0..=63)
                .filter(|i| i % 3 != 1)
                .map(|i| (i, 1))
                .collect::<Vec<_>>();
            assert_eq!(*log.borrow(), expected);

            // Remove previously visited, still pending and callback-only slots.
            let disposed = [0, 1, 64, 65, 127, 129, 193];
            for i in disposed.into_iter().filter(|&i| i < n) {
                cx.dispose(handles[i]);
            }
            cx.flush();
            // Recompute each live observer directly. An already delivered
            // observer runs again only if the callback changed its value.
            for i in (0..n).filter(|i| !disposed.contains(i)) {
                let a = i32::from(i % 3 != 1);
                let b = 10 * i32::from(i % 4 != 0);
                let shown = if i <= 63 { a } else { 0 };
                if a + b != shown {
                    expected.push((i, a + b));
                }
            }
            assert_eq!(*log.borrow(), expected);
            cx.flush();
            assert_eq!(*log.borrow(), expected);

            // A later mixed transaction must still reach every live reader.
            log.borrow_mut().clear();
            cx.transaction(|cx| {
                cx[input] = 2;
                cx[bonus] = 0;
            });
            let reset = (0..n)
                .filter(|i| !disposed.contains(i) && (i % 3 != 1 || i % 4 != 0))
                .map(|i| (i, 0));
            assert!(log.borrow().iter().copied().eq(reset));
        });
    }
}

#[test]
fn a_host_panic_in_the_binding_round_preserves_deferred_families() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static ROUNDS: AtomicUsize = AtomicUsize::new(0);
    craft_planes::root(|cx| {
        let input = cx.input(0);
        let log = Rc::new(RefCell::new(Vec::new()));
        let output = log.clone();
        cx.effect(
            move |cx| cx[input],
            move |cx, value| {
                output.borrow_mut().push(value);
                if value == 0 {
                    cx[input] = 1;
                }
            },
        );
        cx.set_round_limit(1);
        cx.defer_past_round_limit(true);
        cx.on_round(|_| {
            if ROUNDS.fetch_add(1, Ordering::Relaxed) == 1 {
                panic!("host interrupted the final binding round");
            }
        });
        assert!(catch_unwind(AssertUnwindSafe(|| cx.flush())).is_err());
        assert_eq!(*log.borrow(), [0]);
        cx.set_round_limit(4);
        cx.flush();
        assert_eq!(*log.borrow(), [0, 1]);
        cx.transaction(|cx| cx[input] = 2);
        assert_eq!(*log.borrow(), [0, 1, 2]);
    });
}

#[test]
fn a_compute_panic_during_round_limit_cleanup_preserves_unfinished_slots() {
    craft_planes::root(|cx| {
        let input = cx.input(0);
        let log = Rc::new(RefCell::new(Vec::new()));
        for i in 0..130 {
            let log = log.clone();
            let fail = std::cell::Cell::new(i == 64);
            cx.effect(
                move |cx| {
                    let n = cx[input];
                    if n == 1 && fail.replace(false) {
                        panic!("interrupted during cleanup");
                    }
                    n
                },
                move |cx, value| {
                    log.borrow_mut().push((i, value));
                    if i == 129 && value == 0 {
                        cx[input] = 1;
                    }
                },
            );
        }
        cx.set_round_limit(1);
        assert!(catch_unwind(AssertUnwindSafe(|| cx.flush())).is_err());
        assert!(log.borrow().iter().copied().eq((0..130).map(|i| (i, 0))));
        log.borrow_mut().clear();

        // Earlier slots were refreshed and deliberately suppressed at
        // the limit. The interrupted slot and untouched tail still need
        // a turn. A later write must reach all observers normally.
        cx.set_round_limit(4);
        cx.flush();
        assert!(log.borrow().iter().copied().eq((64..130).map(|i| (i, 1))));
        log.borrow_mut().clear();
        cx.transaction(|cx| cx[input] = 2);
        assert!(log.borrow().iter().copied().eq((0..130).map(|i| (i, 2))));
    });
}
