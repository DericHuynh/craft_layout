//! A cleanup that panics leaves its scope ended (`is_live` says no) with
//! its cells still in the graph: its effects run on, nothing can stop them,
//! and its other cleanups never run.
use craft_planes::root;
use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

#[test]
fn the_scope_ends_whole() {
    root(|cx| {
        let x = cx.input(0);
        let (ran, cleaned) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
        let (parent, _) = cx.scope(|cx| {
            let r = ran.clone();
            cx.effect(move |cx| cx[x], move |_, _| r.set(r.get() + 1));
            let c = cleaned.clone();
            cx.on_cleanup(move |_| c.set(c.get() + 1));
            for bad in [false, true] {
                let (r, c) = (ran.clone(), cleaned.clone());
                cx.scope(|cx| {
                    cx.effect(move |cx| cx[x], move |_, _| r.set(r.get() + 1));
                    cx.on_cleanup(move |_| c.set(c.get() + 1));
                    if bad { cx.on_cleanup(|_| panic!("a cleanup panics")); }
                });
            }
        });
        cx.flush();
        assert_eq!(ran.get(), 3);
        assert!(catch_unwind(AssertUnwindSafe(|| cx.dispose(parent))).is_err());
        assert!(!cx.is_live(parent));
        cx[x] = 1;
        cx.flush();
        assert_eq!(ran.get(), 3, "an effect of an ended scope ran");
        assert_eq!(cleaned.get(), 3, "each cleanup runs");
    });
}
