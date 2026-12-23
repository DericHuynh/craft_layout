//! A chain's stage reads a cell named by the entry. The entry goes on to
//! name others: what the sink read for it before is let go in time, so
//! memory follows the entries there are, not every edit there was.
use craft_planes::*;

/// One row, naming a new note each time; a note's cell is forgotten when
/// nothing reads it.
#[test]
fn a_familys_members_are_forgotten() {
    root(|cx| {
        let rows = cx.keyed::<u32, u32>();
        let twice = cx.family(|_, n: &u32| n * 2);
        cx.forget_when_unread(twice);
        cx.insert(rows, 0, 0);
        let stage = move |cx: &Cx, _: &u32, n: &u32| *cx.at(twice, n);
        let sum = rows.incremental_iter().map(stage).sum(cx);
        let groups = rows.incremental_iter().map(stage).group_by(|_, _, _| 0).sum(cx);
        let kept = rows.incremental_iter().map(stage).collect(cx);
        cx.effect(move |cx| (cx[sum], cx.get(groups, &0).copied(), cx.get(kept, &0).copied()), |_, _| ());
        for n in 0..5_000 { cx.insert(rows, 0, n); cx.flush(); }
        let read = (0..5_000).filter(|n| cx.cell_of(twice, n).is_some_and(|c| cx.is_observed(c))).count();
        assert!(read < 100, "{read} members are read for one row");
        assert_eq!((cx[sum], cx.get(groups, &0).copied(), cx.get(kept, &0).copied()), (9_998, Some(9_998), Some(9_998)));
    });
}

/// The rows as many, each cell read by one: the whole collection is not
/// looked at for every few edits.
#[test]
fn folding_everything_again_is_paid_for() {
    root(|cx| {
        const ROWS: u32 = 2_000;
        let rows = cx.keyed::<u32, u32>();
        let twice = cx.family(|_, n: &u32| n * 2);
        let runs = std::rc::Rc::new(std::cell::Cell::new(0u32));
        let ran = runs.clone();
        for k in 0..ROWS { cx.insert(rows, k, 0); }
        // Only row 0 reads a cell.
        let sum = rows.incremental_iter().map(move |cx, k, n| { ran.set(ran.get() + 1); if *k == 0 { *cx.at(twice, n) } else { 0 } }).sum(cx);
        assert_eq!(cx[sum], 0);
        runs.set(0);
        const EDITS: u32 = 10_000;
        for n in 1..=EDITS { cx.insert(rows, 0, n); assert_eq!(cx[sum], 2 * n); }
        assert!(runs.get() < 4 * EDITS, "{} items looked at for {EDITS} edits", runs.get());
    });
}
