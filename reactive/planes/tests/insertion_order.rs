//! A collection iterates in the order its entries were added, whatever was
//! removed and whoever has the slots now. A key that comes back comes last;
//! a write moves nothing; a key read while missing counts from its
//! insertion. A projection: the order its keys came in.
//! `SEEDS` runs more of the random ones (`FROM` the first).
#![allow(clippy::all)]
use craft_planes::*;
use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

fn keys<C: Collection<Dynamic>>(cx: &Cx, c: C) -> Vec<C::K> where C::K: Ord + Clone { cx.keys(c).cloned().collect() }
fn oracle(_cx: &Cx) {
    #[cfg(feature = "oracle")]
    { let bad = _cx.__oracle(); assert!(bad.is_empty(), "{bad:?}"); }
}

#[test]
fn after_removals() {
    root(|cx| {
        let c = cx.keyed::<u32, u32>();
        let twice = cx.map(c, |_, _, v| v * 2);
        let more = cx.map(twice, |_, k, v| v + k);
        let all = cx.derive(move |cx| cx.map_iter(more).map(|(k, _)| *k).collect::<Vec<_>>());
        for k in [5, 1, 9, 3] { cx.insert(c, k, k); }
        cx.remove(c, &1);
        cx.insert(c, 7, 7);
        cx.insert(c, 0, 0);
        cx.insert(c, 1, 11);
        *cx.get_mut(c, &9).unwrap() = 90;
        cx.insert(c, 5, 50);
        let want = [5, 9, 3, 7, 0, 1];
        assert_eq!(keys(cx, c), want);
        assert_eq!(cx[all], want);
        assert_eq!(cx.iter(c).map(|(k, v)| (*k, *v)).collect::<Vec<_>>(), [(5, 50), (9, 90), (3, 3), (7, 7), (0, 0), (1, 11)]);
        // By `next` as by `fold`, and stopped halfway.
        let mut it = cx.map_iter(more);
        assert_eq!(it.next(), Some((&5, &105)));
        assert_eq!(it.map(|(_, v)| *v).collect::<Vec<_>>(), [189, 9, 21, 0, 23]);
        let mut it = cx.iter(c);
        it.nth(1);
        assert_eq!(it.fold(vec![], |mut l, (k, _)| { l.push(*k); l }), want[2..]);
        assert!(cx.iter(c).size_hint().1.is_some_and(|n| n >= 6));
        assert_eq!(cx.keys_in_order(c), [0, 1, 3, 5, 7, 9]);
        oracle(cx);
        // Visited in the same order; emptied and filled again.
        let mut seen = vec![];
        cx.retain(c, |k, _| { seen.push(*k); k % 3 == 0 });
        assert_eq!(seen, want);
        assert_eq!(keys(cx, c), [9, 3, 0]);
        cx.retain(c, |_, _| false);
        assert_eq!((keys(cx, c), cx.iter(c).next(), cx.len(c)), (vec![], None, 0));
        for k in (0..100).rev() { cx.insert(c, k, k); }
        assert!(cx.keys(c).copied().eq((0..100).rev()));
        assert_eq!(cx[all], (0..100).rev().collect::<Vec<_>>());
        oracle(cx);
    });
}

#[test]
fn a_queue() {
    root(|cx| {
        let c = cx.keyed::<u64, ()>();
        for k in 0..500 {
            cx.insert(c, k * 7919 % 1009, ());
            if k >= 9 { cx.remove(c, &((k - 9) * 7919 % 1009)); }
            assert!(cx.keys(c).copied().eq((k.saturating_sub(8)..=k).map(|k| k * 7919 % 1009)));
        }
        oracle(cx);
    });
}

/// A missing key a rule read has a slot before those of keys inserted
/// before it.
#[test]
fn a_missing_key_read_first() {
    root(|cx| {
        let c = cx.keyed::<u32, u32>();
        let asked = cx.derive(move |cx| (0..70).filter_map(|k| cx.get(c, &k).copied()).sum::<u32>());
        assert_eq!(cx[asked], 0);
        for k in [66, 3, 68, 2] { cx.insert(c, k, 1); }
        assert_eq!((keys(cx, c), cx[asked]), (vec![66, 3, 68, 2], 4));
        cx.remove(c, &3);
        assert_eq!(cx[asked], 3);
        cx.insert(c, 200, 1);
        cx.insert(c, 3, 1);
        assert_eq!((keys(cx, c), cx[asked]), (vec![66, 68, 2, 200, 3], 4));
        oracle(cx);
    });
}

/// A loop over a collection, and over a map of it, whose rule asks for keys
/// that are not there: they get slots under the loop.
#[test]
fn missing_keys_read_in_the_loop() {
    root(|cx| {
        let c = cx.keyed::<u32, u32>();
        for k in 0..40 { cx.insert(c, k, k); }
        for k in 0..20 { cx.remove(c, &(k * 2)); }
        for k in 0..30 { cx.insert(c, 100 + k, k); }
        let m = cx.map(c, move |cx, k, v| { cx.get(c, &(k + 1000)); *v });
        let go = cx.input(0);
        let seen = cx.derive(move |cx| {
            let at = cx[go] * 10_000 + 5000;
            let mut l = vec![];
            for (k, _) in cx.iter(c) { cx.get(c, &(k + at)); l.push(*k); }
            for (k, _) in cx.map_iter(m) { cx.get(c, &(k + at + 1000)); l.push(*k); }
            for k in cx.keys(c) { cx.get(c, &(k + at + 2000)); l.push(*k); }
            l
        });
        for round in 0..4 {
            cx[go] = round;
            let want = keys(cx, c);
            assert_eq!(want.len(), 50 + round as usize);
            assert_eq!(cx[seen], want.repeat(3));
            // One that was asked for, last.
            cx.insert(c, 5001 + round * 10_000, 0);
            assert_eq!(keys(cx, c).last(), Some(&(5001 + round * 10_000)));
            assert_eq!(cx[seen], keys(cx, c).repeat(3));
        }
        oracle(cx);
    });
}

#[derive(Model, Clone, PartialEq, Debug)]
pub struct Rec { pub n: u32 }

/// Cells asked for of a key without an entry have a slot of its; a field's
/// write moves nothing.
#[test]
fn entries_with_cells() {
    root(|cx| {
        let c = cx.keyed::<u32, Rec>();
        let asked = cx.derive(move |cx| cx.get(c, &9).map(|r| r.n));
        assert_eq!(cx[asked], None);
        let nine = cx.cells_of(c, &9);
        for k in [4, 9, 2] { cx.insert(c, k, Rec { n: k }); }
        cx[nine.n] = 90;
        assert_eq!(cx[asked], Some(90));
        let four = cx.cells_of(c, &4);
        cx[four.n] = 40;
        assert_eq!(cx.iter(c).map(|(k, v)| (*k, v.n)).collect::<Vec<_>>(), [(4, 40), (9, 90), (2, 2)]);
        cx.remove(c, &4);
        cx.insert(c, 8, Rec { n: 8 });
        cx.insert(c, 4, Rec { n: 4 });
        assert_eq!(keys(cx, c), [9, 2, 8, 4]);
        oracle(cx);
    });
}

/// The keys a projection keeps keep their places; those that come go last,
/// in the order they come.
#[test]
fn projections() {
    root(|cx| {
        let c = cx.keyed::<u32, u32>();
        for k in [8, 3, 6, 1, 7] { cx.insert(c, k, k); }
        cx.remove(c, &3);
        cx.insert(c, 2, 2);
        let cut = cx.input(0u32);
        let shown = c.incremental_iter().filter(move |cx, _, v| *v > cx[cut]).collect(cx);
        let whole = cx.project(move |cx, out| out.reconcile(cx.iter(c).filter(|e| *e.1 > cx[cut]).map(|(k, v)| (*k, *v))));
        let seen: Rc<RefCell<Vec<u32>>> = Rc::default();
        let was = seen.clone();
        let edited = cx.project(move |cx, out| {
            was.replace(out.iter().map(|(k, _)| *k).collect());
            for (k, v) in cx.iter(c) { if *v > cx[cut] { out.insert(*k, *v) } else { out.remove(k) } }
        });
        let of = cx.map(edited, |_, _, v| v + 1);
        for p in [shown, whole, edited] { assert_eq!(keys(cx, p), [8, 6, 1, 7, 2]); }
        cx[cut] = 2;
        for p in [shown, whole, edited] { assert_eq!(keys(cx, p), [8, 6, 7]); }
        assert_eq!(*seen.borrow(), [8, 6, 1, 7, 2]);
        cx.insert(c, 5, 5);
        for p in [shown, whole, edited] { assert_eq!(keys(cx, p), [8, 6, 7, 5]); }
        cx[cut] = 0;
        for p in [shown, whole, edited] { assert_eq!(keys(cx, p), [8, 6, 7, 5, 1, 2]); }
        assert!(cx.map_iter(of).map(|(k, v)| (*k, *v)).eq([(8, 9), (6, 7), (7, 8), (5, 6), (1, 2), (2, 3)]));
        assert_eq!(keys(cx, c), [8, 6, 1, 7, 2, 5]);
        oracle(cx);
    });
}

/// Entries let in by one run come as they did to the source, whichever was
/// written first and wherever its slot is: a chain's, a map's.
#[test]
fn let_in_together() {
    root(|cx| {
        for reused in [false, true] {
            let c = cx.keyed::<u32, u32>();
            for k in [9, 4, 7, 2, 5] { cx.insert(c, k, 0); }
            if reused { cx.remove(c, &4); cx.insert(c, 1, 0); cx.insert(c, 4, 0); }
            let mut order = keys(cx, c);
            let shown = c.incremental_iter().filter(|_, _, v| *v > 0).collect(cx);
            let mapped = cx.map(c, |_, _, v| *v).incremental_iter().filter(|_, _, v| *v > 0).collect(cx);
            assert_eq!((cx.len(shown), cx.len(mapped)), (0, 0));
            cx.transaction(|cx| { for k in [2, 5, 9, 4] { *cx.get_mut(c, &k).unwrap() = 1; } });
            let first: Vec<u32> = order.iter().filter(|k| [2, 5, 9, 4].contains(k)).copied().collect();
            for p in [shown, mapped] { assert_eq!(keys(cx, p), first, "reused: {reused}"); }
            // With new ones, a key gone and back among them.
            cx.transaction(|cx| { cx.remove(c, &7); cx.insert(c, 30, 1); cx.insert(c, 7, 1); cx.insert(c, 20, 1); });
            order = first.iter().copied().chain([30, 7, 20]).collect();
            assert_eq!(keys(cx, shown), order, "reused: {reused}");
            // (The map's items, which the filter is over, had 7 all along.)
            order = first.into_iter().chain([7, 30, 20]).collect();
            assert_eq!(keys(cx, mapped), order, "reused: {reused}");
        }
        oracle(cx);
    });
}

/// Groups come as they first have an item, those of one run in their keys'
/// order; a map's items as the entries did.
#[test]
fn groups_and_a_maps_items() {
    root(|cx| {
        let c = cx.keyed::<u32, u32>();
        for (k, g) in [(1, 7), (2, 3), (3, 7)] { cx.insert(c, k, g); }
        let groups = c.incremental_iter().group_by(|_, _, g| *g).count(cx);
        let m = cx.map(c, |_, _, g| g + 1);
        let items = m.incremental_iter().collect(cx);
        assert_eq!((keys(cx, groups), keys(cx, items)), (vec![3, 7], vec![1, 2, 3]));
        cx.remove(c, &2);
        assert_eq!((keys(cx, groups), keys(cx, items)), (vec![7], vec![1, 3]));
        cx.insert(c, 9, 5);
        assert_eq!((keys(cx, groups), keys(cx, items)), (vec![7, 5], vec![1, 3, 9]));
        cx.insert(c, 2, 3);
        assert_eq!((keys(cx, groups), keys(cx, items)), (vec![7, 5, 3], vec![1, 3, 9, 2]));
        *cx.get_mut(c, &2).unwrap() = 7;
        *cx.get_mut(c, &9).unwrap() = 3;
        assert_eq!((keys(cx, groups), keys(cx, items)), (vec![7, 3], vec![1, 3, 9, 2]));
        // Several at once, and one that left and is back.
        cx.transaction(|cx| { for k in [8, 5, 7] { cx.insert(c, k, 0); } cx.remove(c, &1); cx.remove(c, &9); for k in [6, 1, 4] { cx.insert(c, k, 0); } });
        assert_eq!(keys(cx, items), [1, 3, 2, 8, 5, 7, 6, 4]);
        let again = m.incremental_iter().filter(|_, k, _| k % 5 != 0).collect(cx);
        assert_eq!((keys(cx, c), keys(cx, again)), (vec![3, 2, 8, 5, 7, 6, 1, 4], vec![3, 2, 8, 7, 6, 1, 4]));
        // The same over a projection.
        let some = c.incremental_iter().filter(|_, k, _| *k != 2).collect(cx);
        let over = cx.map(some, |_, k, v: &u32| k + v).incremental_iter().collect(cx);
        assert_eq!(keys(cx, over), [3, 8, 5, 7, 6, 1, 4]);
        cx.transaction(|cx| { for k in [20, 12, 15] { cx.insert(c, k, 0); } cx.remove(c, &8); });
        assert_eq!((keys(cx, some), keys(cx, over)), (vec![3, 5, 7, 6, 1, 4, 20, 12, 15], vec![3, 5, 7, 6, 1, 4, 20, 12, 15]));
        oracle(cx);
    });
}

/// An optimistic write is over a cell, never in a collection: one that shows
/// a list without a key gives way to the collection's own order. What an
/// action does to the collection itself stays done, cancelled or not.
#[test]
fn an_action_taken_back() {
    root(|cx| {
        let c = cx.keyed::<u32, u32>();
        for k in [4, 1, 3] { cx.insert(c, k, k); }
        cx.remove(c, &4);
        cx.insert(c, 2, 2);
        let list = cx.optimistic(move |cx| cx.keys(c).copied().collect::<Vec<_>>());
        assert_eq!(cx[list], [1, 3, 2]);
        let action = cx.action(|cx| { cx.set_optimistic(list, vec![1, 2]); std::future::pending::<()>() }, |_, ()| {});
        assert_eq!(cx[list], [1, 2]);
        cx.insert(c, 0, 0);
        cx.cancel_action(action);
        assert_eq!(cx[list], [1, 3, 2, 0]);
        let action = cx.action(|cx| { cx.remove(c, &3); cx.insert(c, 9, 9); std::future::pending::<()>() }, |_, ()| {});
        cx.cancel_action(action);
        assert_eq!(cx[list], [1, 2, 0, 9]);
        let failed = catch_unwind(AssertUnwindSafe(|| { cx.action(|cx| { cx.remove(c, &1); if cx.len(c) == 3 { panic!("no") } std::future::ready(()) }, |_, ()| {}); }));
        assert!(failed.is_err());
        cx.insert(c, 1, 1);
        assert_eq!(cx[list], [2, 0, 9, 1]);
        oracle(cx);
    });
}

/// A collection that ends empties entry by entry; one at its place starts
/// afresh.
#[test]
fn an_ended_collection() {
    root(|cx| {
        for round in 0..3 {
            let (scope, c) = cx.scope(|cx| { let c = cx.keyed::<u32, u32>(); for k in [3, 1, 2] { cx.insert(c, k, k); } cx.remove(c, &3); cx.insert(c, 0, 0); c });
            let copy = cx.derive(move |cx| cx.keys(c).copied().collect::<Vec<_>>());
            assert_eq!(cx[copy], [1, 2, 0], "round {round}");
            cx.dispose(scope);
            oracle(cx);
        }
    });
}

#[cfg(feature = "std")]
#[test]
fn read_on_threads() {
    // (Rules past one block of 64: a thread takes a whole one.)
    let (n, rules, rounds) = if cfg!(miri) { (5, 130, 2) } else { (100, 300, 8) };
    let mut cx = Cx::<Shared>::new();
    let c = cx.keyed::<u32, u32>();
    for k in 0..3 * n { cx.insert(c, k, k); }
    for k in 0..n { cx.remove(c, &(k * 3)); }
    for k in 0..2 * n { cx.insert(c, 10 * n - k, k); }
    let m = cx.map(c, |_, k, v| k ^ v);
    let go = cx.input(0u32);
    let rules: Vec<_> = (0..rules).map(|i| cx.derive(move |cx| {
        let n = cx[go];
        cx.iter(c).map(|(k, _)| *k).chain(cx.map_iter(m).map(|(k, _)| *k)).fold(i + n, |h, k| h.wrapping_mul(31).wrapping_add(k))
    })).collect();
    let mut want: Vec<u32> = (0..3 * n).filter(|k| k % 3 != 0).chain((8 * n + 1..=10 * n).rev()).collect();
    for round in 0..rounds {
        cx.settle_on(4);
        for (i, &r) in rules.iter().enumerate() { assert_eq!(cx[r], want.iter().chain(&want).fold(i as u32 + round, |h, k| h.wrapping_mul(31).wrapping_add(*k))); }
        cx[go] = round + 1;
        let first = want.remove(0);
        cx.remove(c, &first);
        cx.insert(c, 5000 + round, 0);
        want.push(5000 + round);
    }
}

// ------------------------------------------------------------ at random

thread_local! { static FUSE: Cell<i64> = const { Cell::new(-1) }; static DROPS: Cell<bool> = const { Cell::new(false) }; }
fn tick() {
    let n = FUSE.get();
    if n < 0 || std::thread::panicking() { return; }
    FUSE.set(n - 1);
    if n == 0 { std::panic::resume_unwind(Box::new("fuse")); }
}
/// `f`, cut short by the user's code after `fuse` steps of it (< 0: not);
/// whether it went through.
fn cut(fuse: i64, f: impl FnOnce()) -> bool {
    FUSE.set(fuse);
    let ok = catch_unwind(AssertUnwindSafe(f)).is_ok();
    FUSE.set(-1);
    ok
}

#[derive(Debug)]
struct K(u32);
impl Clone for K { fn clone(&self) -> Self { tick(); K(self.0) } }
impl PartialEq for K { fn eq(&self, o: &Self) -> bool { tick(); self.0 == o.0 } }
impl Eq for K {}
impl PartialOrd for K { fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> { Some(self.cmp(o)) } }
impl Ord for K { fn cmp(&self, o: &Self) -> std::cmp::Ordering { tick(); self.0.cmp(&o.0) } }
#[derive(Debug, Model)]
pub struct V { pub n: u32 }
impl Clone for V { fn clone(&self) -> Self { tick(); V { n: self.n } } }
impl PartialEq for V { fn eq(&self, o: &Self) -> bool { tick(); self.n == o.n } }
impl Drop for V { fn drop(&mut self) { if DROPS.get() { tick() } } }

struct Rng(u64);
impl Rng { fn below(&mut self, n: u64) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 % n } }

/// What a write does to the entries, a step at a time: `None` takes the key
/// out.
type Step = (u32, Option<u32>);
/// The plain model: the entries in order, after `steps`.
fn after(t: &[(u32, u32)], steps: &[Step]) -> Vec<(u32, u32)> {
    let mut t = t.to_vec();
    for &(k, v) in steps {
        match (t.iter().position(|e| e.0 == k), v) {
            (Some(i), Some(v)) => t[i].1 = v,
            (Some(i), None) => { t.remove(i); }
            (None, Some(v)) => t.push((k, v)),
            (None, None) => {}
        }
    }
    t
}

type Want = Box<dyn Fn(&[(u32, u32)], u32) -> Vec<u32>>;
/// A projection, the keys it had when last read, and those it is to have, in
/// the order a run finds them (`any`: one after the first may find new ones
/// in another).
struct Out { ran: bool, name: &'static str, p: Projection<K, V>, had: Vec<u32>, want: Want, any: bool }

fn run(seed: u64) {
    DROPS.set(seed % 3 == 0);
    root(|cx| {
        let r = &mut Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let c = if seed % 7 == 0 { cx.keyed_dense::<K, V>(|k| k.0) } else { cx.keyed::<K, V>() };
        let mut t: Vec<(u32, u32)> = vec![];
        let low = cx.input(10u32);
        let mut lowest = 10;
        let span = [4u64, 9, 40, 150][seed as usize % 4];
        let on = |r: &mut Rng| r.below(3) != 0;
        let m = cx.map(c, move |cx, _, v: &V| { tick(); v.n + cx[low] });
        let mm = cx.map(m, |_, k, v| { tick(); v ^ k.0 });
        let listed = on(r).then(|| cx.derive(move |cx| { tick(); cx.iter(c).map(|(k, v)| (k.0, v.n)).collect::<Vec<_>>() }));
        let named = on(r).then(|| cx.derive(move |cx| { tick(); cx.keys(c).map(|k| k.0).collect::<Vec<_>>() }));
        let mapped = on(r).then(|| cx.derive(move |cx| { tick(); cx.map_iter(mm).map(|(k, v)| (k.0, *v)).collect::<Vec<_>>() }));
        // Asks for keys that are not there as it goes.
        let ask = cx.input(0u32);
        let asked = on(r).then(|| cx.derive(move |cx| { tick(); let mut l = vec![]; for (k, _) in cx.iter(c) { if k.0 % 5 == cx[ask] % 5 { cx.get(c, &K((k.0 + cx[ask]) % 200)); } l.push(k.0); } l }));
        let sum = on(r).then(|| c.incremental_iter().map(|_, _, v: &V| { tick(); v.n }).sum(cx));
        let top = on(r).then(|| c.incremental_iter().sort_by_key(|_, _, v: &V| { tick(); v.n }).take(3).collect(cx));
        let shown = cx.optimistic(move |cx| cx.keys(c).map(|k| k.0).collect::<Vec<_>>());
        let above = |t: &[(u32, u32)], low: u32| t.iter().filter(|e| e.1 > low).map(|e| e.0).collect::<Vec<_>>();
        let mut outs: Vec<Out> = vec![];
        let mut out = |name, p, want, any| outs.push(Out { ran: false, name, p, had: vec![], want, any });
        if on(r) { out("collect", c.incremental_iter().filter(move |cx, _, v: &V| { tick(); v.n > cx[low] }).collect(cx), Box::new(above), false); }
        if on(r) { out("reconcile", cx.project(move |cx, out| { tick(); out.reconcile(cx.iter(c).filter(|e| e.1.n > cx[low]).map(|(k, v)| (k.clone(), v.clone()))) }), Box::new(above), false); }
        if on(r) { out("changed", cx.project(move |cx, out: &mut Draft<'_, K, V, _, _>| match out.changed(cx, c) {
            Some(l) => for k in l { match cx.get(c, &k) { Some(v) => out.insert(k, v.clone()), None => out.remove(&k) } },
            None => out.reconcile(cx.iter(c).map(|(k, v)| (k.clone(), v.clone()))),
        }), Box::new(|t, _| t.iter().map(|e| e.0).collect()), true); }
        if on(r) { out("groups", c.incremental_iter().group_by(|_, _, v: &V| { tick(); K(v.n % 6) }).fold(cx, V { n: 0 }, |a, b| { tick(); V { n: a.n + b.n } }), Box::new(|t, _| { let mut l: Vec<u32> = t.iter().map(|e| e.1 % 6).collect(); l.sort(); l.dedup(); l }), false); }
        if on(r) { out("a map's", m.incremental_iter().map(|_, _, n: &u32| V { n: *n }).collect(cx), Box::new(|t, _| t.iter().map(|e| e.0).collect()), false); }
        let mut actions = vec![];
        for step in 0..50 {
            let at = format!("seed {seed} step {step}");
            for _ in 0..r.below(5) {
                let (mut key, n) = (r.below(span) as u32, r.below(24) as u32);
                let fuse = if r.below(3) == 0 { r.below([3, 12, 60][step % 3]) as i64 } else { -1 };
                let op = r.below(16);
                // The oldest or the newest: a queue, a stack.
                if op == 8 && let (Some(a), Some(b)) = (t.first(), t.last()) { key = if n % 2 == 0 { a.0 } else { b.0 }; }
                let there = t.iter().any(|e| e.0 == key);
                let (k, v) = (K(key), V { n });
                let mut steps: Vec<Step> = vec![];
                let ok = match op {
                    0..6 => { steps.push((key, Some(n))); cut(fuse, || cx.insert(c, k, v)) }
                    6..9 => { steps.push((key, None)); cut(fuse, || drop(cx.remove(c, &k))) }
                    9 | 10 => { if there { steps.push((key, Some(n))); } cut(fuse, || if let Some(v) = cx.get_mut(c, &k) { v.n = n }) }
                    11 => {
                        let keep = |k: u32| n % 12 != 0 && k % 5 != n % 5;
                        steps.extend(t.iter().filter(|e| !keep(e.0)).map(|e| (e.0, None)));
                        cut(fuse, || { cx.retain(c, |k, _| { tick(); keep(k.0) }); })
                    }
                    12 => {
                        let mut cells = None;
                        let ok = cut(fuse, || cells = Some(cx.cells_of(c, &k)));
                        if let Some(e) = cells && there { steps.push((key, Some(n))); cx[e.n] = n; }
                        ok
                    }
                    13 => { steps.extend([(key, None), (key + 1, Some(n)), (key, Some(n))]); cut(fuse, || cx.transaction(|cx| { cx.remove(c, &k); cx.insert(c, K(key + 1), v.clone()); cx.insert(c, k, v); })) }
                    14 => {
                        // What an action writes to the collection stays; what
                        // it shows in its place goes with it.
                        steps.push((key, (!there).then_some(n)));
                        actions.push(cx.action(|cx| { cx.set_optimistic(shown, vec![key]); if there { cx.remove(c, &k); } else { cx.insert(c, k, v); } std::future::pending::<()>() }, |_, ()| {}));
                        assert_eq!(cx[shown], [key], "{at}");
                        true
                    }
                    _ => { cx[low] = n; lowest = n; true }
                };
                let got: Vec<_> = cx.iter(c).map(|(k, v)| (k.0, v.n)).collect();
                // Cut short, it did its first steps or none.
                let from = if ok { steps.len() } else { 0 };
                assert!((from..=steps.len()).any(|n| after(&t, &steps[..n]) == got), "op {op} on {key}, {at}, whole {ok}: {t:?} became {got:?} by {steps:?}");
                t = got;
            }
            if r.below(4) == 0 { cx[ask] = r.below(300) as u32; }
            if r.below(3) == 0 && let Some(a) = actions.pop() { cx.cancel_action(a); }
            let want: Vec<u32> = t.iter().map(|e| e.0).collect();
            if actions.is_empty() { assert_eq!(cx[shown], want, "{at}"); }
            let reads = |cx: &Cx| {
                if let Some(d) = listed { assert_eq!(cx[d], t, "listed, {at}"); }
                if let Some(d) = named { assert_eq!(cx[d], want, "keys, {at}"); }
                if let Some(d) = mapped { assert_eq!(cx[d], t.iter().map(|e| (e.0, (e.1 + lowest) ^ e.0)).collect::<Vec<_>>(), "mapped, {at}"); }
                if let Some(d) = asked { assert_eq!(cx[d], want, "with missing keys, {at}"); }
                if let Some(d) = sum { assert_eq!(cx[d], t.iter().map(|e| e.1).sum::<u32>(), "sum, {at}"); }
                if let Some(d) = top { let mut l: Vec<_> = t.iter().map(|e| (e.1, e.0)).collect(); l.sort(); l.truncate(3); assert_eq!(cx[d].iter().map(|e| (e.1.n, e.0.0)).collect::<Vec<_>>(), l, "sorted, {at}"); }
            };
            if r.below(2) == 0 { if r.below(2) == 0 { cut(r.below(60) as i64, || reads(cx)); } reads(cx); }
            for o in &mut outs {
                if r.below(2) == 0 { continue; }
                if r.below(3) == 0 { cut(r.below(40) as i64, || { let _ = cx.len(o.p); }); }
                let want = (o.want)(&t, lowest);
                let mut all: Vec<u32> = o.had.iter().filter(|k| want.contains(k)).copied().collect();
                let kept = all.len();
                all.extend(want.iter().filter(|k| !o.had.contains(k)));
                o.had = cx.keys(o.p).map(|k| k.0).collect();
                assert!(cx.iter(o.p).map(|(k, _)| &k.0).eq(&o.had), "{}, {at}", o.name);
                let mut got = o.had.clone();
                if o.any && o.ran && got.len() == all.len() { got[kept..].sort(); all[kept..].sort(); }
                o.ran = true;
                assert_eq!(got, all, "{}, {at}, {kept} kept", o.name);
            }
            // (What else a panic leaves is `random_panics.rs`'s to say.)
            #[cfg(feature = "oracle")]
            { let bad: Vec<_> = cx.__oracle().into_iter().filter(|b| b.contains("order:")).collect(); assert!(bad.is_empty(), "{bad:?}, {at}"); }
        }
    });
}

#[test]
fn at_random() {
    let e = |n: &str, d: u64| std::env::var(n).ok().and_then(|s| s.parse().ok()).unwrap_or(d);
    for seed in e("FROM", 1)..e("FROM", 1) + e("SEEDS", if cfg!(miri) { 2 } else { 150 }) { run(seed); }
}
