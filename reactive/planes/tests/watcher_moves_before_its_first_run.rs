//! A watcher whose cell goes before its first run does not watch what takes the place.
#![allow(unused_imports)]
use craft_planes::*;
use std::{cell::{Cell, RefCell}, rc::Rc};
use std::panic::{AssertUnwindSafe, catch_unwind};

#[test]
fn w1_watcher_before_first_flush() {
    root(|cx| {
        let (scope, a) = cx.scope(|cx| cx.input(1u64));
        let told = Rc::new(Cell::new(0));
        let n = told.clone();
        cx.on_change(a, move |_| n.set(n.get() + 1));
        cx.dispose(scope);
        let b = cx.input(10u64);
        cx.flush();
        cx[b] = 11;
        cx.flush();
        assert_eq!(told.get(), 0);
    });
}

#[test]
fn w2_watcher_forgotten() {
    root(|cx| {
        let src = cx.input(1u32);
        let f = cx.family(move |cx, k: &u32| if *k == 2 { cx[src] } else { 0 });
        cx.at(f, &1);
        let one = cx.cell_of(f, &1).unwrap();
        let told = Rc::new(Cell::new(0));
        let n = told.clone();
        cx.on_change(one, move |_| n.set(n.get() + 1));
        cx.forget_unread(f);
        cx.at(f, &2);
        cx.flush();
        cx[src] = 2;
        cx.at(f, &2);
        cx.flush();
        assert_eq!(told.get(), 0);
    });
}

#[test]
fn w3_watcher_entry_removed() {
    root(|cx| {
        let c = cx.keyed::<u32, u32>();
        cx.insert(c, 1, 1);
        let one = cx.cell_of(c, &1).unwrap();
        let told = Rc::new(Cell::new(0));
        let n = told.clone();
        cx.on_change(one, move |_| n.set(n.get() + 1));
        cx.remove(c, &1);
        cx.insert(c, 2, 2);
        cx.flush();
        cx.insert(c, 2, 3);
        cx.flush();
        assert_eq!(told.get(), 0);
    });
}
