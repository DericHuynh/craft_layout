//! Scope boundaries follow owner order and never replay an expired child.
#![cfg(all(feature = "hot-reload", debug_assertions, not(target_family = "wasm")))]

use craft_planes::{fresh, hot, root};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[test]
fn outer_replacement_retires_children_once_and_preserves_parent_state() {
    root(|cx| {
        let log = Rc::new(RefCell::new(Vec::new()));
        let outer = log.clone();
        let state = cx.input(0);
        let sibling = cx.scope(|cx| cx.input(8)).1;
        let owner = cx.live_scope(move |cx| {
            outer.borrow_mut().push("build parent");
            let drop_parent = outer.clone();
            cx.on_cleanup(move |_| drop_parent.borrow_mut().push("drop parent"));
            let inner = outer.clone();
            cx.live_scope(move |cx| {
                inner.borrow_mut().push("build child");
                let drop_child = inner.clone();
                cx.on_cleanup(move |_| drop_child.borrow_mut().push("drop child"));
            });
        });
        cx.flush();
        cx[state] = 7;
        hot::request_reload();
        hot::request_reload();
        cx.flush();
        assert_eq!(cx[state] + cx[sibling], 15);
        assert_eq!(
            *log.borrow(),
            [
                "build parent",
                "build child",
                "drop child",
                "drop parent",
                "build parent",
                "build child"
            ]
        );
        cx.dispose(owner);
        hot::request_reload();
        cx.flush();
        assert_eq!(log.borrow().len(), 8);
        assert_eq!(Rc::strong_count(&log), 1);
    });

    fresh(|cx| {
        let builds = cx.alloc(Cell::new(0));
        let owner = cx.live_scope(move |cx| {
            builds.set(builds.get() + 1);
            let local = cx.input(42);
            assert_eq!(cx[local], 42);
        });
        cx.flush();
        hot::request_reload();
        cx.flush();
        assert_eq!(builds.get(), 2);
        cx.dispose(owner);
    });

    // A transaction can flush during a mount. Never dispose the scope
    // currently on the stack or leave an extra generation attached.
    root(|cx| {
        let counts = Rc::new(Cell::new((0, 0)));
        let built = counts.clone();
        let owner = cx.live_scope(move |cx| {
            let (opens, closes) = built.get();
            built.set((opens + 1, closes));
            let dropped = built.clone();
            cx.on_cleanup(move |_| {
                let (opens, closes) = dropped.get();
                dropped.set((opens, closes + 1));
            });
            if opens == 0 {
                hot::request_reload();
                cx.transaction(|_| {});
                assert_eq!(
                    built.get(),
                    (1, 0),
                    "a builder must finish before replacement"
                );
            }
        });
        cx.flush();
        assert_eq!(counts.get(), (2, 1));
        cx.dispose(owner);
        assert_eq!(counts.get(), (2, 2));
    });
}
