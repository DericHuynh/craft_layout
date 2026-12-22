//! A filter after a window (`take(3).filter(..)`) was applied before it:
//! the first three that pass, not those of the first three that pass, as
//! the same words mean of an `Iterator`. It is refused.
use craft_planes::{Cx, Keyed, root};

fn rows(cx: &mut Cx) -> Keyed<u32, u32> {
    let rows = cx.keyed::<u32, u32>();
    for k in 0..10 { cx.insert(rows, k, 100 - k); }
    rows
}

#[test]
#[should_panic(expected = "`filter` after `take` or `skip`")]
fn a_filter_after_a_take_is_refused() {
    root(|cx| { rows(cx).incremental().sort_by_key(|_, _, v| *v).take(3).filter(|_, _, v| v % 2 == 0).collect(cx); });
}

#[test]
#[should_panic(expected = "`filter_map` after `take` or `skip`")]
fn so_is_a_filter_map_after_a_skip() {
    root(|cx| { rows(cx).incremental().skip(3).filter_map(|_, _, v| (v % 2 == 0).then_some(*v)).collect(cx); });
}

#[test]
fn before_it_or_in_a_rule() {
    root(|cx| {
        let rows = rows(cx);
        let even = rows.incremental().sort_by_key(|_, _, v| *v).rev().filter(|_, _, v| v % 2 == 0).take(2).collect(cx);
        assert_eq!(cx[even], [(0, 100), (2, 98)]);
        let least = rows.incremental().sort_by_key(|_, _, v| *v).take(3).collect(cx);
        let of_them = cx.derive(move |cx| cx[least].iter().filter(|e| e.1 % 2 == 0).copied().collect::<Vec<_>>());
        assert_eq!(cx[of_them], [(8, 92)]);
    });
}
