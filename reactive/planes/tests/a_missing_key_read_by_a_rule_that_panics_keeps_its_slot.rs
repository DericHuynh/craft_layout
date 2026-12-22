//! A slot made for a rule that then panicked is another key's to take.
#![allow(unused_imports)]
use craft_planes::*;
use std::{cell::{Cell, RefCell}, rc::Rc};
use std::panic::{AssertUnwindSafe, catch_unwind};

#[test]
fn l1_missing_key_read_by_rule_that_panics() {
    root(|cx| {
        let k = cx.input(0u32);
        let c = cx.keyed::<u32, u32>();
        let w = cx.which(|_| 0u32);
        let d = cx.derive(move |cx| { let n = cx[k]; if cx.get(c, &n).is_none() && !w.is(cx, &(n + 1)) { panic!("no such") } 1 });
        for i in 0..1000 { cx[k] = i; let _ = catch_unwind(AssertUnwindSafe(|| cx[d])); }
        eprintln!("slots {:?}", cx.__slots());
        assert!(cx.__slots().0 < 100);
    });
}
