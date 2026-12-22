//! The rule choosing a `which`'s key (or a `members`' set) panics when read
//! from outside every rule: the context stays "inside" that rule. Its
//! choice is never computed again, and later reads are taken for its own.
use craft_planes::{Cx, root};
use std::cell::Cell;
use std::collections::BTreeSet;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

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

/// Rows whose reads panic, over and over, take no more places than one does:
/// a row not made is not left behind. (In a flush too, and at a stop.)
#[test]
fn rows_whose_reads_panicked_leave_no_place_taken() {
    root(|cx| {
        let n = cx.input(7u32);
        let d = cx.derive(move |cx| { assert!(cx[n] != 7, "not yet"); cx[n] });
        let table = cx.row_table();
        let told = Rc::new(Cell::new(0));
        let t = told.clone();
        let site = cx.site(table, true, move |cx, _, k: &u32| cx[d] + k, move |_, _, v| t.set(t.get() + v));
        let row = cx.add_row(table, |cx| { let _ = cx[n]; });
        let slots = cx.__slots();
        let fail = move |cx: &mut Cx| assert!(catch_unwind(AssertUnwindSafe(|| cx.add_row(table, |cx| { let _ = cx[n]; let _ = cx[d]; }))).is_err());
        for _ in 0..100 { fail(cx); }
        assert_eq!((cx.__slots().0 - slots.0, cx.__slots().1 - slots.1), (1, 1), "slots made, and free");
        cx.transaction(|cx| for _ in 0..100 { fail(cx); });
        let go = cx.input(0u32);
        let e = cx.effect(move |cx| cx[go], move |cx, _| { for _ in 0..100 { fail(cx); } });
        cx.flush();
        cx.dispose(e);
        let after = cx.__slots();
        for _ in 0..100 { fail(cx); }
        assert_eq!(cx.__slots(), after);
        #[cfg(feature = "oracle")]
        assert!(cx.__oracle().is_empty(), "{:?}", cx.__oracle());
        // The place works for the next row; a row whose reads panicked as it
        // changed key is the row it was.
        cx[n] = 1;
        let next = cx.add_row(table, |cx| { let _ = cx[d]; });
        cx.put_member(site, next, 10);
        cx.put_member(site, row, 100);
        assert_eq!(told.replace(0), 11 + 101);
        cx[n] = 7;
        for _ in 0..3 { assert!(catch_unwind(AssertUnwindSafe(|| cx.rekey_row(table, next, |cx| { let _ = cx[d]; }))).is_err()); }
        assert_eq!(told.get(), 0);
        cx[n] = 2;
        cx.flush();
        assert_eq!(told.replace(0), 12 + 102);
        cx.rekey_row(table, next, |_| {});
        cx.end_row(table, row);
        cx.end_row(table, next);
        #[cfg(feature = "oracle")]
        assert!(cx.__oracle().is_empty(), "{:?}", cx.__oracle());
    });
}
