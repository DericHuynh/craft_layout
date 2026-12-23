//! What a scope made is taken off its readers' source lists one slot at a
//! time, each search going through the reader's whole list: quadratic when
//! one reader read it all (a total over a list's cells, a family read as a
//! group, a fold over a map).
mod steady;
use craft_planes::{Cx, root};
use std::time::{Duration, Instant};

fn time(n: usize, make: impl Fn(&mut Cx, usize) -> craft_planes::Scope) -> Duration {
    (0..3).map(|_| root(|cx| {
        let s = make(cx, n);
        let t = Instant::now();
        cx.dispose(s);
        t.elapsed()
    })).min().unwrap()
}

fn grows_with_its_size(make: impl Fn(&mut Cx, usize) -> craft_planes::Scope) {
    steady::grows_less(300, || time(2_000, &make), || time(64_000, &make));
}

#[test]
fn cells_one_rule_read() {
    grows_with_its_size(|cx, n| {
        let (s, v) = cx.scope(|cx| (0..n).map(|i| cx.input(i)).collect::<Vec<_>>());
        let total = cx.derive(move |cx| v.iter().map(|&i| cx[i]).sum::<usize>());
        let _ = cx[total];
        s
    });
}

#[test]
fn a_family_read_as_a_group() {
    grows_with_its_size(|cx, n| cx.scope(|cx| {
        let f = cx.family(|_, k: &usize| *k);
        for i in 0..n { cx.at(f, &i); }
        let ran = cx.derive(move |cx| { cx.depend_on(f); 0 });
        let _ = cx[ran];
    }).0);
}

#[test]
fn a_map_folded_outside() {
    grows_with_its_size(|cx, n| {
        let c = cx.keyed::<usize, usize>();
        for i in 0..n { cx.insert(c, i, i); }
        let (s, map) = cx.scope(|cx| cx.map(c, |_, _, v| v + 1));
        let sum = map.incremental_iter().sum(cx);
        let _ = cx[sum];
        s
    });
}
