//! Owner restoration across delivery, nested transactions and unwinding.
use craft_planes::fresh;
use std::{
    cell::Cell,
    panic::{AssertUnwindSafe, catch_unwind},
    rc::Rc,
};

#[test]
fn nested_work_stays_with_the_effect_or_watch_that_started_it() {
    let deliveries = Cell::new(0);
    let cleanups = Cell::new(0);
    let deliveries = &deliveries;
    let cleanups = &cleanups;
    fresh(|cx| {
        let count = cx.input(0);
        let (child, ()) = cx.scope(|cx| {
            cx.effect(
                move |cx| cx[count],
                move |cx, _| {
                    assert!(cx.this().is_some());
                    cx.on_cleanup(move |_| cleanups.set(cleanups.get() + 1));
                    cx.on_change(count, move |_| deliveries.set(deliveries.get() + 1));
                },
            );
            cx.on_change(count, move |cx| {
                assert!(cx.this().is_some());
                cx.on_cleanup(move |_| cleanups.set(cleanups.get() + 1));
            });
        });
        cx.flush();
        cx.transaction(|cx| cx[count] += 1);
        assert_eq!(deliveries.get(), 1);
        assert_eq!(cleanups.get(), 0);
        cx.dispose(child);
        assert_eq!(cleanups.get(), 3);
        cx.transaction(|cx| cx[count] += 1);
        assert_eq!(deliveries.get(), 1);
    });
}

#[test]
fn panic_in_a_transaction_preserves_writes_and_does_not_strand_future_rounds() {
    let seen = Cell::new(0);
    fresh(|cx| {
        let count = cx.input(0);
        cx.effect(move |cx| cx[count], |_, n| seen.set(n));
        cx.flush();
        let failed = catch_unwind(AssertUnwindSafe(|| {
            cx.transaction(|cx| {
                cx.transaction(|cx| {
                    cx[count] = 1;
                    panic!("interrupted");
                })
            });
        }));
        assert!(failed.is_err());
        assert_eq!(cx[count], 1);
        assert_eq!(seen.get(), 0);
        cx.transaction(|_| {});
        assert_eq!(seen.get(), 1);
        cx.transaction(|cx| cx[count] = 2);
        assert_eq!(seen.get(), 2);
    });
}

#[test]
fn unwinding_an_apply_restores_the_scope_that_requested_the_flush() {
    fresh(|cx| {
        let fail = cx.input(true);
        cx.effect(move |cx| cx[fail], |_, fail| assert!(!fail));
        let (child, ()) = cx.scope(|cx| {
            assert!(catch_unwind(AssertUnwindSafe(|| cx.flush())).is_err());
            assert!(cx.this().is_some());
            cx.transaction(|cx| cx.set(fail, false));
            assert!(cx.this().is_some());
        });
        assert!(cx.this().is_none());
        cx.dispose(child);
    });
}

#[cfg(feature = "std")]
#[test]
fn a_panicking_mailbox_edit_releases_both_delivery_guards() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
    craft_planes::root(|cx| {
        let seen = Arc::new(AtomicU32::new(0));
        let output = seen.clone();
        let count = cx.input(0);
        cx.effect(move |cx| cx[count], move |_, n| output.store(n, Relaxed));
        cx.flush();
        let sender = cx.writer();
        sender.send(|_| panic!("aborted mailbox edit"));
        assert!(catch_unwind(AssertUnwindSafe(|| cx.flush())).is_err());
        sender.write(count, 42);
        cx.transaction(|_| {});
        assert_eq!(seen.load(Relaxed), 42);
    });
}

#[test]
fn a_private_family_releases_its_capture_before_scope_storage() {
    struct Log(Rc<Cell<u8>>, u8);
    impl Drop for Log {
        fn drop(&mut self) {
            self.0.set(self.0.get() * 10 + self.1);
        }
    }
    let log = Rc::new(Cell::new(0));
    fresh(|cx| {
        let (child, ()) = cx.scope(|cx| {
            let storage = cx.alloc_owned(Log(log.clone(), 2));
            let capture = Log(log.clone(), 1);
            let _family = cx.family(move |_, _: &u32| {
                let _ = &capture;
                storage.1
            });
        });
        cx.dispose(child);
        assert_eq!(log.get(), 12);
    });
    assert_eq!(log.get(), 12);
}

#[test]
fn disposing_a_live_frame_cannot_redirect_writes_into_the_root() {
    fresh(|cx| {
        cx.scope(|cx| {
            let old = cx.input(1u32);
            let this = cx.this().unwrap();
            cx.dispose(this);
            let current = cx.at_root(|root| root.input(2u32));
            let rejected = catch_unwind(AssertUnwindSafe(|| cx[old] = 3));
            assert!(rejected.is_err());
            assert_eq!(cx[current], 2);
        });
    });
}

#[test]
fn action_undo_skips_targets_owned_by_an_ended_scope() {
    fresh(|cx| {
        cx.action(
            |cx| {
                let (child, ()) = cx.scope(|cx| {
                    let value = cx.optimistic(|_| 0u32);
                    cx.set_optimistic(value, 1);
                    assert_eq!(cx[value], 1);
                });
                cx.dispose(child);
                async {}
            },
            |_, ()| {},
        );
    });
}

#[test]
fn self_disposal_cannot_resubscribe_a_detached_family() {
    fresh(|cx| {
        let source = cx.input(42u32);
        cx.scope(|cx| {
            let family = cx.family(move |cx, key: &u32| cx[source] + key);
            let values = cx.keyed::<u32, u32>();
            assert_eq!(*cx.at(family, &1), 43);
            let this = cx.this().unwrap();
            cx.dispose(this);
            assert!(catch_unwind(AssertUnwindSafe(|| cx.insert(values, 2, 3))).is_err());
            assert!(catch_unwind(AssertUnwindSafe(|| *cx.at(family, &2))).is_err());
        });
        assert!(!cx.is_observed(source));
        cx.transaction(|cx| cx.set(source, 7));
    });
}

#[test]
fn a_disposed_state_cannot_change_the_next_slots_default() {
    fresh(|cx| {
        cx.scope(|cx| {
            let old = cx.state::<u32>();
            let this = cx.this().unwrap();
            cx.dispose(this);
            assert!(catch_unwind(AssertUnwindSafe(|| cx.set(old, 3))).is_err());
            assert!(catch_unwind(AssertUnwindSafe(|| cx[old])).is_err());
        });
        let current = cx.state::<u32>();
        assert_eq!(cx[current], 0);
    });
}

#[test]
fn fields_of_a_detached_collection_cannot_access_the_old_storage() {
    #[derive(Clone, PartialEq, craft_planes::Model)]
    struct Record {
        title: String,
    }
    fresh(|cx| {
        cx.scope(|cx| {
            let values = cx.keyed::<u32, Record>();
            cx.insert(
                values,
                1,
                Record {
                    title: "Hello".into(),
                },
            );
            let row = cx.cells_of(values, &1);
            assert_eq!(cx[row.title], "Hello");
            let this = cx.this().unwrap();
            cx.dispose(this);
            assert!(catch_unwind(AssertUnwindSafe(|| cx[row.title].clone())).is_err());
        });
    });
}

#[test]
fn child_cleanup_never_delivers_to_a_parent_being_removed() {
    let parent_count = Cell::new(0);
    let remaining = Cell::new(0);
    fresh(|cx| {
        let n = cx.input(0);
        cx.effect(move |cx| cx[n], |_, value| remaining.set(value));
        let (outer, ()) = cx.scope(|cx| {
            cx.effect(
                move |cx| cx[n],
                |_, _| parent_count.set(parent_count.get() + 1),
            );
            cx.scope(|cx| cx.on_cleanup(move |cx| cx[n] += 1));
            cx.scope(|cx| cx.on_cleanup(move |cx| cx[n] += 1));
        });
        cx.flush();
        cx.dispose(outer);
        assert_eq!(parent_count.get(), 1);
        assert_eq!(remaining.get(), 2);
    });
}
