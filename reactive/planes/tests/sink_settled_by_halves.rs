//! A sink over an entry written settles the cells its stages read before
//! it folds by differences. One of their rules panics: the sink must look
//! at them again when it next runs, or it takes the entry off, and leaves
//! the others in, by values it never added.
use craft_planes::*;
use std::{cell::Cell, panic::{AssertUnwindSafe, catch_unwind}, rc::Rc};

#[test]
fn a_rule_a_stage_reads_panics_once() {
    root(|cx| {
        let rows = cx.keyed::<u32, i64>();
        for k in 0..3 { cx.insert(rows, k, 1); }
        let rate = cx.input(1i64);
        let fails = Rc::new(Cell::new(false));
        let lit = fails.clone();
        let tax = cx.derive(move |cx| { let r = cx[rate]; if lit.get() { panic!("no rate") } r * 10 });
        let stage = move |cx: &Cx, _: &u32, v: &i64| v * cx[tax];
        let sum = rows.incremental_iter().map(stage).sum(cx);
        let groups = rows.incremental_iter().map(stage).group_by(|_, _, _| 0).sum(cx);
        let most = rows.incremental_iter().map(stage).max(cx);
        assert_eq!((cx[sum], cx.get(groups, &0).copied(), cx[most]), (30, Some(30), Some((2, 10))));

        cx.insert(rows, 0, 2);
        cx[rate] = 2;
        fails.set(true);
        assert!(catch_unwind(AssertUnwindSafe(|| cx[sum])).is_err());
        assert!(catch_unwind(AssertUnwindSafe(|| cx.len(groups))).is_err());
        assert!(catch_unwind(AssertUnwindSafe(|| cx[most])).is_err());
        fails.set(false);
        cx[rate] = 3;
        // 2 * 30 + 30 + 30
        assert_eq!((cx[sum], cx.get(groups, &0).copied(), cx[most]), (120, Some(120), Some((0, 60))));
    });
}
