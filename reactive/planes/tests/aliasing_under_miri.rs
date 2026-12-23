//! Borrows of the graph kept across another look at it, and a `&` to a
//! future that borrows from itself. Each passes natively and fails under
//!
//! ```sh
//! cargo +nightly miri test --features std --test aliasing_under_miri
//! ```
use craft_planes::root;
use std::cell::RefCell;
use std::future::poll_fn;
use std::rc::Rc;
use std::task::{Poll, Waker};

/// `Cx::left_slot`: `&mut fams[f]` used after `slot_owed` read the graph.
#[test]
fn a_slot_a_removed_key_left() {
    root(|cx| {
        let c = cx.keyed::<u32, u64>();
        for k in 0..3 { cx.insert(c, k, k as u64); }
        cx.remove(c, &1);
        cx.insert(c, 9, 9);
        assert_eq!(cx.get(c, &9), Some(&9));
    });
}

/// `Cx::member_made`: `g()` used after `proxy_of` read the graph.
#[test]
fn a_member_made_under_a_group_reader() {
    root(|cx| {
        let f = cx.family(|_, k: &u32| *k);
        let group = cx.derive(move |cx| cx.depend_on(f));
        let _ = cx[group];
        let one = cx.derive(move |cx| *cx.at(f, &1));
        assert_eq!(cx[one], 1);
    });
}

/// `AsyncCol::poll`, `current_run`: `(*futs.at(s)).is_none()` between two
/// polls of an async block holding a `&mut` to its own variable.
#[test]
fn a_future_that_borrows_from_itself() {
    root(|cx| {
        let wake: Rc<RefCell<Option<Waker>>> = Rc::default();
        let w = wake.clone();
        let a = cx.derive(move |_| {
            let w = w.clone();
            async move {
                let mut polls = 0u32;
                let count = &mut polls;
                poll_fn(|t| { *count += 1; if *count == 1 { w.replace(Some(t.waker().clone())); Poll::Pending } else { Poll::Ready(()) } }).await;
                polls
            }
        });
        assert_eq!(cx.latest(a), None);
        wake.take().unwrap().wake();
        cx.poll_ready();
        assert_eq!(cx[a], 2);
    });
}

// (A default context refuses the handle.)
craft_planes::brand!(Later);

/// `Cx::bury`: `Fam::vals` points into the column `clear(&mut self)` had
/// whole; a read after the scope's end still goes through it.
#[test]
fn a_cell_of_an_ended_scope_read_again() {
    let cx = &mut craft_planes::Cx::<craft_planes::Local, Later>::new();
    {
        let go = cx.input(0u32);
        let (s, sum) = cx.scope(|cx| { let c = cx.keyed::<u32, u32>(); cx.insert(c, 1, 1); c.incremental_iter().sum(cx) });
        cx.effect(move |cx| cx[go], move |cx, n| if n == 1 { cx.dispose(s); });
        let seen = Rc::new(RefCell::new(Vec::new()));
        let tell = seen.clone();
        cx.effect(move |cx| (cx[go], cx[sum]), move |_, v| tell.borrow_mut().push(v));
        cx.flush();
        cx[go] = 1;
        cx.flush();
        cx[go] = 2;
        cx.flush();
        assert_eq!(seen.borrow()[0], (0, 1));
    }
}

/// A map's rule, and one over that map, that ask their own collection for
/// keys that are not there: its index is written (its blocks split) while
/// the rule has the entry.
#[test]
fn a_maps_rule_asks_its_collection_for_missing_keys() {
    root(|cx| {
        let c = cx.keyed::<u32, u32>();
        for k in 0..100 { cx.insert(c, k, k); }
        let m = cx.map(c, move |cx, k, v: &u32| { cx.get(c, &(k + 1000)); k + v });
        let mm = cx.map(m, move |cx, k, v: &u32| { cx.get(c, &(k + 2000)); k + v });
        assert_eq!(cx.map_iter(mm).map(|(_, v)| *v).sum::<u32>(), 3 * 4950);
    });
}

/// An iterator passed on once the loop has asked for missing keys: each of
/// what it borrows is looked at again as it moves.
#[test]
fn an_iterator_moved_after_a_missing_key_is_read() {
    for reused in [false, true] {
        root(|cx| {
            let c = cx.keyed::<u32, u32>();
            for k in 0..100 { cx.insert(c, k, k); }
            if reused { cx.remove(c, &0); cx.insert(c, 100, 0); }
            let m = cx.map(c, |_, _, v| *v);
            let sum = cx.derive(move |cx| {
                let (mut all, mut keys, mut mapped) = (cx.iter(c), cx.keys(c), cx.map_iter(m));
                let first = all.next().unwrap().1 + keys.next().unwrap() + mapped.next().unwrap().1;
                for k in 0..150 { cx.get(c, &(1000 + k)); }
                first + all.map(|(_, v)| *v).sum::<u32>() + keys.sum::<u32>() + mapped.map(|(_, v)| *v).sum::<u32>()
            });
            assert_eq!(cx[sum], if reused { 2 * 4950 + 5050 } else { 3 * 4950 });
        });
    }
}
