//! Scope-owned input values must go before anything they may borrow.

use craft_planes::{Cx, Local, fresh};
use std::{cell::RefCell, rc::Rc};

type Log = Rc<RefCell<Vec<&'static str>>>;

struct Allocation(Log);
impl Drop for Allocation {
    fn drop(&mut self) {
        self.0.borrow_mut().push("allocation");
    }
}

struct Borrower<'a> {
    _allocation: &'a Allocation,
    log: Log,
    name: &'static str,
}

impl Drop for Borrower<'_> {
    fn drop(&mut self) {
        // Observe order without dereferencing an expired allocation if
        // teardown regresses.
        self.log.borrow_mut().push(self.name);
    }
}

#[test]
fn child_inputs_drop_once_before_their_allocations_and_slots_are_reused() {
    let log = Log::default();
    fresh(|cx| {
        let before = cx.__slots().0;
        for _ in 0..3 {
            let (scope, ()) = cx.scope(|cx| {
                let allocation = cx.alloc(Allocation(log.clone()));
                let value = |name| Borrower {
                    _allocation: allocation,
                    log: log.clone(),
                    name,
                };
                let input = cx.input(value("old"));
                cx[input] = value("current");
                assert_eq!(cx[input].name, "current");
            });
            assert_eq!(*log.borrow(), ["old"]);
            cx.dispose(scope);
            cx.dispose(scope);
            assert_eq!(*log.borrow(), ["old", "current", "allocation"]);
            assert_eq!(cx.__slots(), (before + 1, 1));
            log.borrow_mut().clear();
        }
    });
    assert!(log.borrow().is_empty());
}

#[test]
fn fresh_root_drops_live_inputs_and_skips_holes() {
    let log = Log::default();
    fresh(|cx| {
        let allocation = cx.alloc(Allocation(log.clone()));
        cx.input(Borrower {
            _allocation: allocation,
            log: log.clone(),
            name: "root",
        });
        let (child, ()) = cx.scope(|cx| {
            cx.input(Borrower {
                _allocation: allocation,
                log: log.clone(),
                name: "child",
            });
        });
        cx.dispose(child);
        assert_eq!(*log.borrow(), ["child"]);
    });
    assert_eq!(*log.borrow(), ["child", "root", "allocation"]);
}

#[test]
fn disposal_during_delivery_keeps_inputs_and_allocations_alive_until_burial() {
    let log = Log::default();
    fresh(|cx| {
        let (scope, ()) = cx.scope(|cx| {
            let allocation = cx.alloc(Allocation(log.clone()));
            cx.input(Borrower {
                _allocation: allocation,
                log: log.clone(),
                name: "input",
            });
        });
        let observed = log.clone();
        cx.effect(
            |_| (),
            move |cx, ()| {
                cx.dispose(scope);
                assert!(observed.borrow().is_empty());
            },
        );
        cx.flush();
        assert_eq!(*log.borrow(), ["input", "allocation"]);
    });
    assert_eq!(*log.borrow(), ["input", "allocation"]);
}

craft_planes::brand!(PersistentInputs);

#[test]
fn persistent_inputs_keep_their_values_until_reuse_or_context_drop() {
    macro_rules! check {
        ($brand:ty) => {{
            let log = Log::default();
            {
                let mut cx = Cx::<Local, $brand>::new();
                let (scope, old) = cx.scope(|cx| cx.input(Allocation(log.clone())));
                cx.dispose(scope);
                assert!(log.borrow().is_empty());
                assert!(Rc::ptr_eq(&cx[old].0, &log));
                let (scope, new) = cx.scope(|cx| cx.input(Allocation(log.clone())));
                assert_eq!(*log.borrow(), ["allocation"]);
                assert!(std::ptr::eq(&cx[old], &cx[new]));
                cx.dispose(scope);
                assert_eq!(*log.borrow(), ["allocation"]);
            }
            assert_eq!(*log.borrow(), ["allocation", "allocation"]);
        }};
    }
    check!(craft_planes::Dynamic);
    check!(PersistentInputs);
}

#[cfg(feature = "std")]
#[test]
fn async_reads_track_fresh_inputs_after_slot_reuse() {
    fresh(|cx| {
        for name in ["first", "second"] {
            let (scope, ()) = cx.scope(|cx| {
                let input = cx.input(name.to_owned());
                let derived = cx.derive(move |_| async move {
                    std::future::ready(()).await;
                    (input.get(), input.with(String::len))
                });
                assert_eq!(cx[derived], (name.to_owned(), name.len()));
                cx.set(input, "updated".to_owned());
                assert_eq!(cx[derived], ("updated".to_owned(), 7));
            });
            cx.dispose(scope);
        }
    });
}

#[test]
fn holes_in_multiple_words_leave_adjacent_values_live() {
    let log = Log::default();
    fresh(|cx| {
        let mut children = Vec::new();
        for _ in 0..70 {
            cx.input(Allocation(log.clone()));
            let (scope, ()) = cx.scope(|cx| {
                cx.input(Allocation(log.clone()));
            });
            children.push(scope);
        }
        for child in children {
            cx.dispose(child);
        }
        assert_eq!(log.borrow().len(), 70);
        for _ in 0..5 {
            cx.input(Allocation(log.clone()));
        }
        assert_eq!(log.borrow().len(), 70);
    });
    assert_eq!(log.borrow().len(), 145);
}
