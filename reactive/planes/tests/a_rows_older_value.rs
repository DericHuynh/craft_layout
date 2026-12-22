//! Row sites that keep no copy (`site(table, false, ..)`): computed values
//! wait on a list while effects are pending. Taking one off it swaps the
//! last into its place, so another row's newest value can come before an
//! older one of its own: that row is given the older one, and shows it for
//! good. (Taking one also walks the whole list: quadratic in the rows.)
use craft_planes::root;
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

#[test]
fn a_row_shows_its_last_value() {
    root(|cx| {
        let c = cx.keyed::<u32, u32>();
        for i in 0..2 { cx.insert(c, i, 0); }
        let step = cx.input(0);
        // Effects of several rounds, each before the rows deliver.
        cx.effect(move |cx| cx[step], move |cx, n| {
            if n == 1 { cx.insert(c, 0, 10); cx.insert(c, 1, 10); }
            if n == 3 { cx.insert(c, 1, 20); }
            if n > 0 && n < 4 { cx[step] = n + 1; }
        });
        let table = cx.row_table();
        let site = cx.site(table, false, move |cx, _, (k, _): &(u32, Rc<Cell<u32>>)| cx.get(c, k).copied().unwrap(), |_, (_, shows), v| shows.set(*v));
        let shows: Vec<_> = (0..2).map(|k| {
            let shows = Rc::new(Cell::new(99));
            let row = cx.add_row(table, |cx| { cx.get(c, &k); });
            cx.put_member(site, row, (k, shows.clone()));
            shows
        }).collect();
        cx.flush();
        cx[step] = 1;
        cx.flush();
        assert_eq!((shows[0].get(), shows[1].get()), (10, 20));
    });
}

#[test]
fn rows_that_wait_for_an_effect() {
    let time = |n: u32| (0..3).map(|_| root(|cx| {
        let c = cx.keyed::<u32, u32>();
        for i in 0..n { cx.insert(c, i, 0); }
        let step = cx.input(0);
        cx.effect(move |cx| cx[step], move |cx, s| if s == 1 { cx[step] = 2; });
        let table = cx.row_table();
        let site = cx.site(table, false, move |cx, _, k: &u32| cx.get(c, k).copied().unwrap(), |_, _, _| ());
        for i in 0..n { let row = cx.add_row(table, |cx| { cx.get(c, &i); }); cx.put_member(site, row, i); }
        cx.flush();
        for i in 0..n { cx.insert(c, i, 1); }
        cx[step] = 1;
        let t = Instant::now();
        cx.flush();
        t.elapsed()
    })).min().unwrap();
    let (few, many): (Duration, Duration) = (time(1_000), time(20_000));
    assert!(many < few * 120, "{few:?} for 1000 rows, {many:?} for 20000");
}
