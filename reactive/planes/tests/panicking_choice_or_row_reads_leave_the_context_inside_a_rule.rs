//! The rule choosing a `which`'s key (or a `members`' set) panics when read
//! from outside every rule: the context stays "inside" that rule. Its
//! choice is never computed again, and later reads are taken for its own.
use craft_planes::root;
use std::collections::BTreeSet;
use std::panic::{AssertUnwindSafe, catch_unwind};

#[test]
fn a_which_whose_choice_panicked_once() {
    root(|cx| {
        let choice = cx.input(0u32);
        let w = cx.which(move |cx| { assert!(cx[choice] != 7, "no such choice"); cx[choice] });
        let asks: Vec<_> = (0..3u32).map(|k| cx.derive(move |cx| w.is(cx, &k))).collect();
        assert!(cx[asks[0]]);
        cx[choice] = 7;
        assert!(catch_unwind(AssertUnwindSafe(|| cx[asks[1]])).is_err());
        cx[choice] = 1;
        assert_eq!((cx[asks[0]], cx[asks[1]]), (false, true));
        let other = cx.input(1u32);
        let twice = cx.derive(move |cx| cx[other] * 2);
        assert_eq!(cx[twice], 2);
        cx[other] = 2;
        assert_eq!(cx[twice], 4);
    });
}

#[test]
fn members_whose_set_panicked_once() {
    root(|cx| {
        let n = cx.input(1u32);
        let m = cx.members(move |cx| { assert!(cx[n] != 7, "no such set"); (0..cx[n]).collect::<BTreeSet<u32>>() });
        let asks: Vec<_> = (0..3u32).map(|k| cx.derive(move |cx| m.is(cx, &k))).collect();
        assert_eq!((cx[asks[0]], cx[asks[1]]), (true, false));
        cx[n] = 7;
        assert!(catch_unwind(AssertUnwindSafe(|| cx[asks[1]])).is_err());
        cx[n] = 2;
        assert_eq!((cx[asks[0]], cx[asks[1]]), (true, true));
    });
}

/// The same of a family that is depended on as a whole: a member made by a
/// read from outside, its rule panicking.
#[test]
fn a_member_of_a_family_read_whole_that_panicked_once() {
    root(|cx| {
        let n = cx.input(7u32);
        let f = cx.family(move |cx, k: &u32| { assert!(cx[n] != 7, "no such member"); cx[n] + k });
        let ran = std::rc::Rc::new(std::cell::Cell::new(0));
        let r = ran.clone();
        cx.effect(move |cx| { cx.depend_on(f); r.set(r.get() + 1); r.get() }, |_, _| {});
        cx.flush();
        assert!(catch_unwind(AssertUnwindSafe(|| *cx.at(f, &1))).is_err());
        cx[n] = 1;
        assert_eq!(*cx.at(f, &1), 2);
        assert_eq!(*cx.at(f, &2), 3);
        cx.flush();
        let before = ran.get();
        cx[n] = 2;
        cx.flush();
        assert_eq!(ran.get(), before + 1);
    });
}

/// And of what a table's row reads as it is added, or takes another key.
#[test]
fn a_row_whose_reads_panicked() {
    root(|cx| {
        let n = cx.input(7u32);
        let d = cx.derive(move |cx| { assert!(cx[n] != 7, "not yet"); cx[n] });
        let table = cx.row_table();
        assert!(catch_unwind(AssertUnwindSafe(|| cx.add_row(table, |cx| { let _ = cx[d]; }))).is_err());
        cx[n] = 1;
        assert_eq!(cx[d], 1);
        let row = cx.add_row(table, |cx| { let _ = cx[d]; });
        cx[n] = 7;
        assert!(catch_unwind(AssertUnwindSafe(|| cx.rekey_row(table, row, |cx| { let _ = cx[d]; }))).is_err());
        cx[n] = 2;
        assert_eq!(cx[d], 2);
        let twice = cx.derive(move |cx| cx[d] * 2);
        assert_eq!(cx[twice], 4);
        cx[n] = 3;
        assert_eq!(cx[twice], 6);
    });
}
