//! A family's members let go of (`forget`, `forget_unread`,
//! `forget_when_unread`), one key's cell (`cell_of`), and `at_root` in a
//! default context.
use craft_planes::*;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

struct Counting;
thread_local! { static LIVE: Cell<isize> = const { Cell::new(0) }; }
fn count(n: isize) { let _ = LIVE.try_with(|l| l.set(l.get() + n)); }
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 { count(l.size() as isize); unsafe { System.alloc(l) } }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) { count(-(l.size() as isize)); unsafe { System.dealloc(p, l) } }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 { count(n as isize - l.size() as isize); unsafe { System.realloc(p, l, n) } }
}
#[global_allocator]
static A: Counting = Counting;

#[test]
fn a_family_told_to_keeps_only_the_members_read() {
    root(|cx| {
        let page = cx.input(0u64);
        let rate = cx.input(2u64);
        let made = Rc::new(Cell::new(0));
        let n = made.clone();
        let priced = cx.family(move |cx, k: &u64| { n.set(n.get() + 1); vec![k * cx[rate]; 100] });
        cx.forget_when_unread(priced);
        let shown = Rc::new(RefCell::new(0));
        let out = shown.clone();
        cx.effect(move |cx| (0..10).map(|i| cx.at(priced, &(cx[page] * 10 + i))[0]).sum::<u64>(), move |_, v| *out.borrow_mut() = v);
        cx.flush();
        let mut half = 0;
        for i in 1..2000u64 {
            cx[page] = i;
            cx.flush();
            assert_eq!(*shown.borrow(), (0..10).map(|k| (i * 10 + k) * 2).sum::<u64>());
            if i == 1000 { half = LIVE.with(|l| l.get()); }
        }
        assert_eq!(LIVE.with(|l| l.get()), half, "2000 pages take what one does");
        // Those shown are there and up to date; the others are not.
        let before = made.get();
        assert_eq!(cx.at(priced, &19990)[0], 39980);
        assert_eq!(made.get(), before);
        assert!(cx.cell_of(priced, &5).is_none());
        cx[rate] = 3;
        cx.flush();
        assert_eq!(made.get(), before + 10);
    });
}

/// A member read from outside rules lives to the end of the next flush, and
/// a borrow of it is good while it can be held.
#[test]
fn a_member_read_from_outside_goes_at_the_next_flush() {
    root(|cx| {
        let f = cx.family(|_, k: &u32| k.to_string());
        cx.forget_when_unread(f);
        {
            let one = cx.at(f, &1);
            for k in 2..100 { cx.at(f, &k); }
            assert_eq!(one, "1");
        }
        assert!(cx.cell_of(f, &1).is_some());
        cx.flush();
        assert!(cx.cell_of(f, &1).is_none());
        assert_eq!(cx.at(f, &1), "1");
    });
}

/// Members read only by a member that goes, go with it.
#[test]
fn a_chain_of_members_goes_together() {
    root(|cx| {
        let sum = cx.recursive_family(|cx, sum, k: &u32| if *k == 0 { 0u64 } else { *k as u64 + *cx.at(sum, &(k - 1)) });
        let top = cx.input(50u32);
        let shown = cx.derive(move |cx| *cx.at(sum, &cx[top]));
        assert_eq!(cx[shown], 1275);
        cx.at(sum, &80);
        assert_eq!(cx.forget_unread(sum), 30);
        assert_eq!(cx.forget_unread(sum), 0);
        cx[top] = 10;
        assert_eq!(cx[shown], 55);
        assert_eq!(cx.forget_unread(sum), 40);
        assert_eq!(*cx.at(sum, &50), 1275);
        // The policy does the same as flushes end.
        cx.forget_when_unread(sum);
        cx.flush();
        assert!(cx.cell_of(sum, &11).is_none() && cx.cell_of(sum, &10).is_some());
        let scope = cx.scope(|cx| cx.effect(move |cx| *cx.at(sum, &60), |_, _| {})).0;
        cx.flush();
        assert!(cx.cell_of(sum, &60).is_some());
        cx.dispose(scope);
        cx.flush();
        assert!(cx.cell_of(sum, &11).is_none() && cx.cell_of(sum, &10).is_some());
    });
}

/// Its scope ended, a family told to forget is off the graph's list.
#[test]
fn a_family_told_to_forget_ends() {
    root(|cx| {
        for i in 0..50u32 {
            let (scope, v) = cx.scope(|cx| {
                let f = cx.family(move |_, k: &u32| k + i);
                cx.forget_when_unread(f);
                *cx.at(f, &1)
            });
            assert_eq!(v, i + 1);
            cx.dispose(scope);
            cx.flush();
        }
    });
}

#[test]
fn a_cell_of_each_kind() {
    root(|cx| {
        let rows = cx.keyed::<u32, u64>();
        for k in 0..3 { cx.insert(rows, k, k as u64); }
        let twice = cx.map(rows, |_, _, v| v * 2);
        let kept = rows.incremental_iter().filter(|_, _, v| *v > 0).collect(cx);
        assert!(cx.cell_of(rows, &7).is_none() && cx.cell_of(kept, &0).is_none());
        let one = cx.cell_of(rows, &1).unwrap();
        let shown = cx.derive(move |cx| cx.map_get(twice, &1).copied().unwrap_or(0) + cx.get(kept, &2).copied().unwrap_or(0));
        assert_eq!(cx[shown], 4);
        assert!(cx.is_observed(one), "through the map");
        assert!(!cx.is_observed(cx.cell_of(rows, &7).unwrap_or(cx.cell_of(kept, &1).unwrap())));
        assert!(cx.is_observed(cx.cell_of(kept, &2).unwrap()));
        let member = cx.cell_of(twice, &1).unwrap();
        assert!(cx.is_observed(member) && cx.dependencies(shown).reads(member));
        // Told of one entry's changes.
        let changes = Rc::new(Cell::new(0));
        let n = changes.clone();
        cx.on_change(one, move |_| n.set(n.get() + 1));
        cx.flush();
        cx.insert(rows, 2, 9);
        cx.flush();
        assert_eq!(changes.get(), 0);
        cx.insert(rows, 1, 9);
        cx.flush();
        assert_eq!(changes.get(), 1);
        #[cfg(feature = "diagnostics")]
        {
            let f = cx_family(cx);
            cx.at(f, &3);
            assert!(!cx.is_observed(cx.cell_of(f, &3).unwrap()));
            let report = cx.explain(member);
            assert_eq!(report.target, cx.cell_id(member));
        }
    });
}

#[cfg(feature = "diagnostics")]
fn cx_family(cx: &mut Cx) -> Family<u32, u32> { cx.family(|_, k: &u32| *k) }

#[test]
fn a_forgotten_members_cell_is_refused() {
    root(|cx| {
        let f = cx.family(|_, k: &u32| *k);
        cx.at(f, &1);
        let one = cx.cell_of(f, &1).unwrap();
        assert!(!cx.is_observed(one));
        assert!(cx.forget(f, &1));
        cx.at(f, &2);
        assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| cx.is_observed(one))).is_err());
    });
}

#[test]
fn what_is_made_at_the_root_outlives_the_scope() {
    root(|cx| {
        let (scope, (kept, own)) = cx.scope(|cx| {
            let kept = cx.at_root(|cx| { let a = cx.input(1); cx.derive(move |cx| cx[a] + 1) });
            (kept, cx.input(0))
        });
        cx.dispose(scope);
        assert_eq!(cx[kept], 2);
        assert!(!cx.is_alive(own));
    });
}
