//! A destructor that panics in `forget_unread` leaves the family's policy as it was.
#![allow(unused_imports)]
use craft_planes::*;
use std::{cell::{Cell, RefCell}, rc::Rc};
use std::panic::{AssertUnwindSafe, catch_unwind};

#[test]
fn f1_forget_unread_panic() {
    struct D(u32, Rc<Cell<bool>>);
    impl PartialEq for D { fn eq(&self, o: &D) -> bool { self.0 == o.0 } }
    impl Drop for D { fn drop(&mut self) { if self.0 == 5 && self.1.replace(false) { panic!("drop") } } }
    root(|cx| {
        let armed = Rc::new(Cell::new(true));
        let a = armed.clone();
        let f = cx.family(move |_, k: &u32| D(*k, a.clone()));
        for k in 0..10 { cx.at(f, &k); }
        assert!(catch_unwind(AssertUnwindSafe(|| cx.forget_unread(f))).is_err());
        cx.forget_when_unread(f);
        for k in 0..10 { cx.at(f, &k); }
        cx.flush();
        assert!((0..10).all(|k| cx.cell_of(f, &k).is_none()));
    });
}
