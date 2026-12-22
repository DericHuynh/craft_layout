//! An effect whose second part panicked has had its value: it runs again when
//! there is another.
use craft_planes::*;
use std::{cell::Cell, rc::Rc};
use std::panic::{AssertUnwindSafe, catch_unwind};

#[test]
fn with_its_next_value() {
    root(|cx| {
        let x = cx.input(1);
        let runs = Rc::new(Cell::new(0));
        let r = runs.clone();
        cx.effect(move |cx| cx[x], move |_, _| { r.set(r.get() + 1); if r.get() == 1 { panic!("once") } });
        assert!(catch_unwind(AssertUnwindSafe(|| cx.flush())).is_err());
        cx.flush();
        assert_eq!(runs.get(), 1);
        cx[x] = 2;
        cx.flush();
        assert_eq!(runs.get(), 2);
    });
}
