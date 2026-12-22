//! A rule reads `d`, which depends on a whole family (`cx.depend_on(family)`),
//! and then a member of that family not asked for before. The member made marks
//! `d` stale, and the rule running, which read `d`, ends clean over it: `d` is
//! stale already at the next write to what it reads, so the rule is not told,
//! then or ever. No threads needed.
use craft_planes::root;

#[test]
fn a_member_made_after_a_read_of_its_family() {
    root(|cx| {
        let x = cx.input(1i64);
        let fam = cx.family(|_, n: &i64| *n);
        let d = cx.derive(move |cx| { cx.depend_on(fam); cx[x] });
        let c = cx.derive(move |cx| cx[d] * 10 + *cx.at(fam, &3));
        assert_eq!(cx[c], 13);
        cx[x] = 2;
        assert_eq!(cx[c], 23);
        cx[x] = 3;
        assert_eq!(cx[c], 33);
    });
}

#[test]
fn seen_by_an_effect() {
    use std::{cell::Cell, rc::Rc};
    root(|cx| {
        let x = cx.input(1i64);
        let seen = Rc::new(Cell::new(0));
        let fam = cx.family(|_, n: &i64| *n);
        let d = cx.derive(move |cx| { cx.depend_on(fam); cx[x] });
        let s = seen.clone();
        cx.effect(move |cx| cx[d] * 10 + *cx.at(fam, &3), move |_, v| s.set(v));
        cx.flush();
        assert_eq!(seen.get(), 13);
        cx.transaction(|cx| cx[x] = 2);
        assert_eq!(seen.get(), 23);
    });
}
