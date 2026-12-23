//! A chain whose stage reads a cell of each entry (a family's member, a key
//! of another collection) lets go of those of entries gone.
use craft_planes::*;

#[test]
fn a_family_told_to_forget_keeps_what_the_chain_reads() {
    root(|cx| {
        let rows = cx.keyed::<u32, u32>();
        let price = cx.family(|_, k: &u32| k * 10);
        cx.forget_when_unread(price);
        let total = rows.incremental_iter().map(move |cx, k, v| v + cx.at(price, k)).sum(cx);
        for i in 0..3000u32 {
            cx.insert(rows, i, 1);
            if i >= 5 { cx.remove(rows, &(i - 5)); }
            assert_eq!(cx[total], (i.saturating_sub(4)..=i).map(|k| k * 10 + 1).sum::<u32>());
            cx.flush();
        }
        let kept = (0..3000).filter(|k| cx.cell_of(price, k).is_some()).count();
        assert!(kept < 200, "5 rows, {kept} members kept");
    });
}

#[test]
fn keys_missing_from_another_collection_do_not_gather() {
    root(|cx| {
        let rows = cx.keyed::<u32, u32>();
        let notes = cx.keyed::<u32, u32>();
        let total = rows.incremental_iter().filter(move |cx, k, _| cx.get(notes, k).is_none()).count(cx);
        for i in 0..3000u32 {
            cx.insert(rows, i, 1);
            if i >= 5 { cx.remove(rows, &(i - 5)); }
            assert_eq!(cx[total], 5.min(i as usize + 1));
        }
        assert!(cx.__slots().0 < 300, "5 rows, no notes, {:?} slots", cx.__slots());
    });
}
