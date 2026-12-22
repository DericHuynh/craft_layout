//! A Fresh allocation must outlive references in the graph and on the stack.
use craft_planes::fresh;
use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};

type Log = RefCell<Vec<&'static str>>;

struct Mark<'a>(&'static str, &'a Log);

impl Drop for Mark<'_> {
    fn drop(&mut self) {
        self.1.borrow_mut().push(self.0);
    }
}

// The external log lets a regression fail without dereferencing freed memory.
struct Capture<'a>(Mark<'a>, &'a Mark<'a>);

impl Capture<'_> {
    fn touch(&self) {
        std::hint::black_box((&self.0, self.1));
    }
}

#[test]
fn cleanups_and_cell_captures_drop_before_reverse_order_allocations() {
    let log = &Log::default();
    fresh(|cx| {
        let (scope, ()) = cx.scope(|cx| {
            cx.on_cleanup(move |_| log.borrow_mut().push("cleanup"));
            let first = cx.alloc(Mark("first", log));
            cx.alloc(Capture(Mark("second", log), first));
            let value = Capture(Mark("derived", log), first);
            cx.derive(move |_| value.touch());
            let value = Capture(Mark("effect", log), first);
            cx.effect(|_| (), move |_, ()| value.touch());
        });
        cx.flush();
        cx.dispose(scope);
        assert_eq!(
            *log.borrow(),
            ["cleanup", "derived", "effect", "second", "first"]
        );
    });
}

#[test]
fn self_disposal_pins_build_and_enter_but_not_unrelated_children() {
    let log = &Log::default();
    fresh(|cx| {
        let (child, ()) = cx.scope(|cx| {
            let me = cx.this().unwrap();
            let mark = cx.alloc(Mark("build", log));
            let (other, ()) = cx.scope(|cx| {
                cx.alloc(Mark("other", log));
            });
            cx.dispose(other);
            assert_eq!(*log.borrow(), ["other"]);
            cx.enter(me, |cx| {
                cx.dispose(me);
                assert!(!cx.is_live(me));
                assert!(cx.enter(me, |_| ()).is_none());
            })
            .unwrap();
            assert_eq!(*log.borrow(), ["other"]);
            assert_eq!(mark.0, "build");
        });
        assert_eq!(*log.borrow(), ["other", "build"]);
        cx.dispose(child);
        assert_eq!(log.borrow().len(), 2);
    });
}

#[test]
fn handler_can_end_its_parent_without_losing_borrowed_captures() {
    let log = &Log::default();
    fresh(|cx| {
        let (_, handler) = cx.scope(|cx| {
            let parent = cx.this().unwrap();
            let outer = cx.alloc(Mark("parent", log));
            let (_, h) = cx.scope(|cx| {
                let inner = cx.alloc(Mark("child", log));
                let capture = Capture(Mark("handler", log), outer);
                cx.handler(move |cx, _: &()| {
                    cx.enter_outer(parent, |cx| cx.dispose(parent)).unwrap();
                    assert!(log.borrow().is_empty());
                    capture.touch();
                    assert_eq!(inner.0, "child");
                })
                .unscoped()
            });
            h
        });
        assert!(cx.call(handler, &()));
        assert!(!cx.has_handler(handler));
        assert!(!cx.call(handler, &()));
        assert_eq!(*log.borrow(), ["handler", "child", "parent"]);
    });
}

#[test]
fn unwinding_restores_owner_and_drops_self_disposed_callback_first() {
    let log = &Log::default();
    fresh(|cx| {
        let (_, handler) = cx.scope(|cx| {
            let me = cx.this().unwrap();
            assert!(
                catch_unwind(AssertUnwindSafe(|| {
                    cx.at_root(|_| panic!("root"));
                }))
                .is_err()
            );
            assert!(cx.this().is_some());
            let capture = Capture(Mark("capture", log), cx.alloc(Mark("owner", log)));
            cx.handler(move |cx, _: &()| {
                capture.touch();
                cx.dispose(me);
                panic!("stopped");
            })
            .unscoped()
        });
        assert!(catch_unwind(AssertUnwindSafe(|| cx.call(handler, &()))).is_err());
        assert!(cx.this().is_none());
        assert_eq!(*log.borrow(), ["capture", "owner"]);
        assert!(
            catch_unwind(AssertUnwindSafe(|| {
                cx.scope(|_| panic!("build"));
            }))
            .is_err()
        );
        assert!(cx.this().is_none());
        let (next, ()) = cx.scope(|cx| {
            cx.alloc(Mark("next", log));
        });
        cx.dispose(next);
        assert_eq!(*log.borrow(), ["capture", "owner", "next"]);
    });
}

#[test]
fn late_registrations_cannot_attach_to_a_reused_slot() {
    let log = &Log::default();
    fresh(|cx| {
        cx.scope(|cx| {
            let me = cx.this().unwrap();
            let value = cx.alloc(Mark("original", log));
            cx.dispose(me);
            let (other, ()) = cx.at_root(|cx| {
                cx.scope(|cx| {
                    cx.alloc(Mark("other", log));
                })
            });
            assert!(
                catch_unwind(AssertUnwindSafe(|| {
                    cx.handler(move |_, _: &()| {
                        std::hint::black_box(value);
                    });
                }))
                .is_err()
            );
            assert!(
                catch_unwind(AssertUnwindSafe(|| {
                    cx.alloc(Mark("rejected", log));
                }))
                .is_err()
            );
            assert!(
                catch_unwind(AssertUnwindSafe(|| {
                    let capture = Capture(Mark("derived", log), value);
                    cx.derive(move |_| capture.touch());
                }))
                .is_err()
            );
            cx.at_root(|cx| cx.dispose(other));
            assert!(!log.borrow().contains(&"original"));
        });
        assert_eq!(log.borrow().last(), Some(&"original"));
        assert!(log.borrow().contains(&"derived"));
        assert!(log.borrow().contains(&"rejected"));
    });
}
