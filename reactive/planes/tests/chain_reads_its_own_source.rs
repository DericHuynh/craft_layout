//! An incremental chain whose stage asks its own source for a key it does
//! not have. The missing key gets a slot, the source's vectors grow and
//! move, and the engine goes on over the old ones: the loop of the first
//! (or whole) run, and the key it files the answer under. The stage itself
//! keeps no borrow over the read (the same cause as the `&V` that dangles in
//! a rule, but here safe code has nothing it could have done otherwise).
use craft_planes::{Cx, root};

const KEYS: u64 = 40;
fn name(k: u64) -> String { format!("a name too long for anything inline {k}") }

#[test]
fn a_collect() {
    root(|cx| {
        let c = cx.keyed::<String, String>();
        for k in 0..KEYS { cx.insert(c, name(k), name(k)); }
        let out = c.incremental_iter().map(move |cx: &Cx, k: &String, v: &String| {
            let (k, v) = (k.clone(), v.clone());
            (0..8).filter(|n| cx.get(c, &format!("missing {n} {k}")).is_some()).count() + v.len()
        }).collect(cx);
        assert_eq!(cx.len(out), KEYS as usize);
        for k in 0..KEYS { assert_eq!(cx.get(out, &name(k)), Some(&name(k).len())); }
    });
}

#[test]
fn a_sum() {
    root(|cx| {
        let c = cx.keyed::<String, String>();
        for k in 0..KEYS { cx.insert(c, name(k), name(k)); }
        let out = c.incremental_iter().map(move |cx: &Cx, k: &String, v: &String| {
            let (k, v) = (k.clone(), v.clone());
            ((0..8).filter(|n| cx.get(c, &format!("missing {n} {k}")).is_some()).count() + v.len()) as u64
        }).sum(cx);
        assert_eq!(cx[out], (0..KEYS).map(|k| name(k).len() as u64).sum::<u64>());
    });
}

/// The known one, for the same patch: a rule keeps a `&V` over the read.
#[test]
fn a_borrow_kept_in_a_rule() {
    root(|cx| {
        let c = cx.keyed::<u64, String>();
        cx.insert(c, 0, name(0));
        let d = cx.derive(move |cx| {
            let v: &String = cx.get(c, &0).unwrap();
            for k in 1..200 { assert!(cx.get(c, &k).is_none()); }
            v.clone()
        });
        assert_eq!(cx[d], name(0));
    });
}
