//! `take` and `skip` before a `rev`: the window is taken from the other end
//! (`take(3).rev()` is the last three, not the first three turned around),
//! silently: the chain's methods are `Iterator`'s names, and `rev().take(3)`
//! means what it says.
use craft_planes::root;

#[test]
fn a_window_turned_around() {
    root(|cx| {
        let rows = cx.keyed::<u32, u32>();
        let first = rows.incremental_iter().take(3).rev().collect(cx);
        let after = rows.incremental_iter().skip(2).rev().collect(cx);
        let last = rows.incremental_iter().rev().take(3).rev().collect(cx);
        let mid = rows.incremental_iter().sort_by_key(|_, _, v| *v).skip(1).take(4).rev().skip(1).take(2).rev().collect(cx);
        let one = rows.incremental_iter().take(3).rev().first(cx);
        let end = rows.incremental_iter().take(3).rev().last(cx);
        let nth = rows.incremental_iter().rev().skip(1).take(3).rev().nth(cx, 1);
        let place = rows.incremental_iter().skip(1).rev().position_of(cx, 1);
        let keys = |v: &Vec<(u32, u32)>| v.iter().map(|e| e.0).collect::<Vec<_>>();
        for n in 0..12u32 {
            cx.insert(rows, n, n * 10);
            let all: Vec<u32> = (0..=n).collect();
            let it = || all.iter().copied();
            // (std's `take(n).rev()` is over the items there are.)
            let taken = |v: Vec<u32>, n: usize| { let mut v = v; v.truncate(n); v };
            let rev = |mut v: Vec<u32>| { v.reverse(); v };
            assert_eq!(keys(&cx[first]), rev(taken(it().collect(), 3)), "take(3).rev() of {n}");
            assert_eq!(keys(&cx[after]), rev(it().skip(2).collect()), "skip(2).rev()");
            assert_eq!(keys(&cx[last]), rev(taken(it().rev().collect(), 3)), "rev().take(3).rev()");
            let m = rev(taken(it().skip(1).collect(), 4));
            assert_eq!(keys(&cx[mid]), rev(taken(m.into_iter().skip(1).collect(), 2)), "in the middle");
            assert_eq!(cx[one].map(|e| e.0), rev(taken(it().collect(), 3)).first().copied());
            assert_eq!(cx[end].map(|e| e.0), Some(0));
            assert_eq!(cx[nth].map(|e| e.0), rev(taken(it().rev().skip(1).collect(), 3)).get(1).copied());
            assert_eq!(cx[place], rev(it().skip(1).collect()).iter().position(|k| *k == 1));
        }
    });
}
