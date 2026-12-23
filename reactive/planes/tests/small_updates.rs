//! Small keyed updates use the same dependencies and rounds as bulk updates.

use craft_planes::{
    reducers::{Reducer, count, sum},
    root,
};
use std::{cell::RefCell, rc::Rc};

#[test]
fn an_unobserved_fold_can_gain_dependencies_and_then_observers() {
    root(|cx| {
        let table = cx.keyed_dense::<u32, i64>(|&key| key);
        cx.insert(table, 0, 2);
        cx.insert(table, 1, 3);
        let multiplier = cx.input(2_i64);
        let stats = table
            .incremental_iter()
            .map(move |cx, _, &v| if v < 0 { -v * cx[multiplier] } else { v })
            .fold_with(cx, sum().fanout(count()));
        assert_eq!(cx[stats], (5, 2));
        cx.transaction(|cx| cx.update_keys(table, &[1], |_, v| *v = -3));
        assert_eq!(cx[stats], (8, 2));
        cx.transaction(|cx| cx[multiplier] = 4);
        assert_eq!(cx[stats], (14, 2));

        let log = Rc::new(RefCell::new(Vec::new()));
        let events = Rc::clone(&log);
        let handle = cx.effect(
            move |cx| cx[stats],
            move |_, pair| events.borrow_mut().push(pair),
        );
        cx.flush();
        cx.transaction(|cx| cx.update_keys(table, &[0, 1, 0], |_, v| *v += 1));
        cx.transaction(|cx| cx.update_keys(table, &[1], |_, v| *v = -2));
        cx.transaction(|cx| cx[multiplier] = 5);
        assert_eq!(*log.borrow(), [(14, 2), (12, 2), (14, 2)]);
        cx.dispose(handle);
        cx.transaction(|cx| cx.update_keys(table, &[0], |_, v| *v = 7));
        assert_eq!(cx[stats], (17, 2));
        assert_eq!(log.borrow().len(), 3);
        #[cfg(feature = "oracle")]
        assert!(cx.__oracle().is_empty());
    });
}

#[test]
fn a_single_high_pending_word_goes_on_after_a_panic() {
    root(|cx| {
        let slow = cx.input(0);
        let fast = cx.input(0);
        let value = cx.derive(move |cx| cx[fast] / 2);
        let log = Rc::new(RefCell::new(Vec::new()));
        let mut effects = Vec::new();
        for i in 0..68 {
            let log = Rc::clone(&log);
            effects.push(cx.effect(
                move |cx| if i < 64 { cx[slow] } else { cx[value] },
                move |_, v| {
                    log.borrow_mut().push((i, v));
                    if i == 65 && v == 1 {
                        panic!("stop in the middle of the word");
                    }
                },
            ));
        }
        cx.flush();
        log.borrow_mut().clear();
        cx.transaction(|cx| cx[fast] = 1);
        assert!(log.borrow().is_empty());
        cx[fast] = 2;
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| cx.flush()));
        assert!(result.is_err());
        cx.dispose(effects[66]);
        cx.flush();
        // Each once, in the flush that panicked; the next has nothing to do.
        assert_eq!(*log.borrow(), [(64, 1), (65, 1), (66, 1), (67, 1)]);
    });
}

#[test]
fn an_empty_transaction_still_checks_the_host_round_hook() {
    static ROUNDS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    use std::sync::atomic::Ordering;
    root(|cx| {
        cx.on_round(|_| {
            ROUNDS.fetch_add(1, Ordering::Relaxed);
        });
        cx.transaction(|cx| cx.transaction(|_| ()));
        assert_eq!(ROUNDS.load(Ordering::Relaxed), 1);
    });
}
