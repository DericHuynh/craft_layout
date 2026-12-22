//! Row sites that keep no copy (`site(table, false, ..)`), computed on
//! `flush_in`'s threads: each run pushes its value on the column's one
//! list, with no lock. A data race from safe code: values lost (rows that
//! show an old one), or the heap broken.
#![cfg(feature = "std")]
use craft_planes::{Cx, Pool, Shared, root_shared};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

#[test]
fn rows_computed_on_threads() {
    craft_planes::__always_on_threads();
    const N: u32 = 20_000;
    let pool = Pool::new(4);
    root_shared(|cx| {
        let c = cx.keyed::<u32, u32>();
        for i in 0..N { cx.insert(c, i, 0); }
        let table = cx.row_table();
        let site = cx.site(table, false, move |cx: &Cx<Shared>, _, (k, _): &(u32, Arc<AtomicU32>)| cx.get(c, k).copied().unwrap(), |_: &mut Cx<Shared>, (_, shows), v| shows.store(*v, Relaxed));
        let shows: Vec<_> = (0..N).map(|k| {
            let shows = Arc::new(AtomicU32::new(u32::MAX));
            let row = cx.add_row(table, |cx| { cx.get(c, &k); });
            cx.put_member(site, row, (k, shows.clone()));
            shows
        }).collect();
        cx.flush_in(&pool);
        for round in 1..20 {
            for i in 0..N { cx.insert(c, i, round); }
            cx.flush_in(&pool);
            let wrong = shows.iter().filter(|s| s.load(Relaxed) != round).count();
            assert_eq!(wrong, 0, "round {round}");
        }
    });
}
