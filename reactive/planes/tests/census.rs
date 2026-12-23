//! The census counts what is there.
use craft_planes::root;

#[test]
fn a_removed_entry_is_not_live() {
    root(|cx| {
        let c = cx.keyed::<u32, u64>();
        for k in 0..10 { cx.insert(c, k, 1); }
        assert_eq!(cx.__census().inputs, 10);
        for k in 0..10 { cx.remove(c, &k); }
        assert_eq!(cx.__census().inputs, 0);
    });
}

#[test]
fn a_disposed_sum_is_not_live() {
    root(|cx| {
        let c = cx.keyed::<u32, u64>();
        cx.insert(c, 1, 1);
        let (scope, s) = cx.scope(|cx| c.incremental_iter().sum(cx));
        assert_eq!(cx[s], 1);
        assert_eq!(cx.__census().derived.iter().map(|d| d.1).sum::<usize>(), 1);
        cx.dispose(scope);
        assert_eq!(cx.__census().derived.iter().map(|d| d.1).sum::<usize>(), 0);
    });
}

#[test]
fn a_disposed_map_is_not_live() {
    root(|cx| {
        let c = cx.keyed::<u32, u64>();
        cx.insert(c, 1, 1);
        let live = |cx: &craft_planes::Cx| cx.__census().derived.iter().map(|d| d.1).sum::<usize>();
        let (scope, s) = cx.scope(|cx| { let m = cx.map(c, |_, _, v| v + 1); (m.incremental_iter().sum(cx), cx.project::<u32, u64, _>(move |cx, d| { d.insert(1, cx.len(c) as u64); }), c.incremental_iter().map(|_, _, v| v + 1).collect(cx)) });
        assert_eq!(cx[s.0] + *cx.get(s.1, &1).unwrap() + *cx.get(s.2, &1).unwrap(), 5);
        assert!(live(cx) > 0);
        cx.dispose(scope);
        assert_eq!(live(cx), 0);
        assert_eq!(cx.__census().inputs, 1);
    });
}

#[test]
fn a_removed_entrys_member_is_not_live() {
    root(|cx| {
        let c = cx.keyed::<u32, u64>();
        cx.insert(c, 1, 1); cx.insert(c, 2, 1);
        let m = cx.map(c, |_, _, v| v + 1);
        let s = m.incremental_iter().sum(cx);
        assert_eq!(cx[s], 4);
        cx.remove(c, &1);
        assert_eq!(cx[s], 2);
        // The other's, and the sum.
        assert_eq!(cx.__census().derived.iter().map(|d| d.1).sum::<usize>(), 2);
    });
}
#[cfg(feature = "std")]
#[test]
fn async_cells_are_cells() {
    root(|cx| {
        let a = cx.input(1u64);
        let d = cx.derive(move |cx| { let v = cx[a]; async move { v + 1 } });
        let _ = cx.is_pending(d);
        assert_eq!(cx.__census().derived.iter().map(|d| d.1).sum::<usize>(), 1);
    });
}
