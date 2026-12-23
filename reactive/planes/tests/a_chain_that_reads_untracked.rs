//! A chain whose stages read a cell untracked is as a rule that does: it
//! does not run when the cell moves, and goes by the cell as it then is
//! when an entry changes. (A sink that took off an entry's part by working
//! it out again took off what it had not put in.)
use craft_planes::*;

#[test]
fn each_sink_goes_by_the_cell_as_it_is_when_it_runs() {
    for threads in if cfg!(feature = "std") { 0..4 } else { 0..1 } { let mut cx: Cx<Shared> = Cx::new(); let cx = &mut cx;
        let rows = cx.keyed::<u32, u32>();
        let x = cx.input(1u32);
        for i in 0..6 { cx.insert(rows, i, i); }
        let sum = rows.incremental_iter().filter(move |cx, _, v| *v >= *cx.untracked(x)).sum(cx);
        let mapped = rows.incremental_iter().map(move |cx, _, v| *v + cx.untracked(x)).sum(cx);
        let count = rows.incremental_iter().filter(move |cx, _, v| *v >= *cx.untracked(x)).count(cx);
        let most = rows.incremental_iter().map(move |cx, _, v| *v * cx.untracked(x)).max(cx);
        let sorted = rows.incremental_iter().sort_by_key(move |cx, _, v| (*v + 3 * cx.untracked(x)) % 7).collect(cx);
        let all = move |cx: &mut Cx<Shared>| {
            #[cfg(feature = "std")]
            if threads > 0 { cx.settle_on(threads); }
            (cx[sum], cx[mapped], cx[count], cx[most].map(|m| m.1), cx[sorted].iter().map(|e| e.0).collect::<Vec<_>>())
        };
        let want = |v: &[(u32, u32)], x: u32| {
            let kept = || v.iter().filter(move |e| e.1 >= x);
            let mut order = v.to_vec();
            order.sort_by_key(|e| ((e.1 + 3 * x) % 7, e.0));
            (kept().map(|e| e.1).sum::<u32>(), v.iter().map(|e| e.1 + x).sum::<u32>(), kept().count(), v.iter().map(|e| e.1 * x).max(), order.iter().map(|e| e.0).collect::<Vec<_>>())
        };
        let mut v: Vec<(u32, u32)> = (0..6).map(|i| (i, i)).collect();
        assert_eq!(all(cx), want(&v, 1));
        cx[x] = 3;
        assert_eq!(all(cx), want(&v, 1), "the cell alone runs nothing");
        cx.insert(rows, 1, 5);
        v[1].1 = 5;
        assert_eq!(all(cx), want(&v, 3));
        cx[x] = 2;
        cx.remove(rows, &3);
        v.remove(3);
        assert_eq!(all(cx), want(&v, 2));
    }
}

/// One that reads untracked only for some entries, met later.
#[test]
fn a_stage_that_reads_untracked_late() {
    root(|cx| {
        let (rows, x) = (cx.keyed::<u32, u32>(), cx.input(1u32));
        for i in 0..4 { cx.insert(rows, i, i); }
        let sum = rows.incremental_iter().map(move |cx, _, v| if *v > 9 { *v + cx.untracked(x) } else { *v }).sum(cx);
        assert_eq!(cx[sum], 6);
        cx.insert(rows, 0, 10);
        assert_eq!(cx[sum], 17);
        cx[x] = 5;
        cx.insert(rows, 0, 1);
        assert_eq!(cx[sum], 7);
    })
}
