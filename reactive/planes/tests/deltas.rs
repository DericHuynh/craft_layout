//! A projection given its source's changes (`Draft::changed`), and
//! `changed_since`, against what reads the source whole. Ported from
//! craft_reactive's `tests/deltas.rs` and its chains' tally test.

use craft_planes::{root, Cx, Draft, Keyed};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 }
    fn below(&mut self, n: u64) -> u64 { self.next() % n }
}

/// Random writes, removals and batches: the delta-driven projection holds
/// what the whole one does, and its rule sees only the keys that changed.
#[test]
fn a_projection_from_deltas_matches_one_from_scratch() {
    let seen = Rc::new(Cell::new(0usize));
    root(|cx| {
        let mut rng = Rng(0x5eed_1234_abcd_0001);
        let items = cx.keyed::<u32, i64>();
        for k in 0..50 { cx.insert(items, k, k as i64); }
        let s = seen.clone();
        let delta = cx.project(move |cx: &Cx, out: &mut Draft<'_, u32, i64>| match out.changed(cx, items) {
            Some(keys) => {
                s.set(s.get() + keys.len());
                for k in keys { match cx.get(items, &k) { Some(&v) if v % 3 != 0 => out.insert(k, v * 10), _ => out.remove(&k) } }
            }
            None => out.reconcile(cx.iter(items).filter(|(_, v)| **v % 3 != 0).map(|(k, v)| (*k, *v * 10))),
        });
        let scratch = |cx: &Cx, items: Keyed<u32, i64>| cx.iter(items).filter(|(_, v)| **v % 3 != 0).map(|(k, v)| (*k, *v * 10)).collect::<BTreeMap<u32, i64>>();
        assert_eq!(cx.iter(delta).map(|(&k, &v)| (k, v)).collect::<BTreeMap<_, _>>(), scratch(cx, items));
        for step in 0..2_000 {
            seen.set(0);
            let mut touched = std::collections::BTreeSet::new();
            let writes = if rng.below(5) == 0 { 1 + rng.below(8) } else { 1 };
            cx.transaction(|cx| for _ in 0..writes {
                let k = rng.below(60) as u32;
                touched.insert(k);
                match rng.below(4) { 0 => { cx.remove(items, &k); } _ => { cx.insert(items, k, rng.below(30) as i64); } }
            });
            assert_eq!(cx.iter(delta).map(|(&k, &v)| (k, v)).collect::<BTreeMap<_, _>>(), scratch(cx, items), "step {step}");
            assert!(seen.get() <= touched.len(), "step {step}: the rule saw {} keys for {} touched", seen.get(), touched.len());
        }
    });
}

/// A run that panics reads the same changes again.
#[test]
fn a_panicking_run_sees_its_changes_again() {
    root(|cx| {
        let items = cx.keyed::<u32, u32>();
        cx.insert(items, 1, 1);
        let fail = cx.input(false);
        let out = cx.project(move |cx: &Cx, out: &mut Draft<'_, u32, u32>| {
            let keys = out.changed(cx, items);
            if cx[fail] { panic!("this run fails"); }
            match keys {
                Some(keys) => for k in keys { match cx.get(items, &k) { Some(&v) => out.insert(k, v), None => out.remove(&k) } },
                None => out.reconcile(cx.iter(items).map(|(k, v)| (*k, *v))),
            }
        });
        assert_eq!(cx.get(out, &1), Some(&1));
        cx.transaction(|cx| { cx[fail] = true; cx.insert(items, 2, 2); });
        let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| { let _ = cx.get(out, &2); }));
        assert!(caught.is_err());
        cx[fail] = false;
        assert_eq!(cx.get(out, &2), Some(&2), "the failed run's change is seen again");
    });
}

/// A rule that keeps its own index of a collected chain by its changes
/// follows insertions (craft_reactive's chains: a tally over a collect).
#[test]
fn a_tally_over_a_collect_follows_insertions() {
    let state = Rc::new(RefCell::new((0u64, BTreeMap::<u32, u32>::new())));
    let shown = Rc::new(RefCell::new(Vec::<u32>::new()));
    root(|cx| {
        let items = cx.keyed::<u32, (bool, u32)>();
        cx.insert(items, 1, (false, 10));
        cx.insert(items, 2, (false, 20));
        let ranks = items.incremental().filter_map(|_: &Cx, _, v: &(bool, u32)| (!v.0).then_some(v.1)).collect(cx);
        let (st, sh) = (state.clone(), shown.clone());
        cx.effect(move |cx| {
            let mut st = st.borrow_mut();
            let (changed, now) = cx.changed_since(ranks, st.0);
            st.0 = now;
            match changed {
                Some(ks) => for k in ks { match cx.get(ranks, &k) { Some(&v) => { st.1.insert(k, v); } None => { st.1.remove(&k); } } },
                None => { st.1 = cx.iter(ranks).map(|(&k, &v)| (k, v)).collect(); }
            }
            st.1.keys().copied().collect::<Vec<_>>()
        }, move |_, keys| *sh.borrow_mut() = keys);
        cx.flush();
        assert_eq!(*shown.borrow(), [1, 2]);
        cx.transaction(|cx| cx.get_mut(items, &1).unwrap().0 = true);
        assert_eq!(*shown.borrow(), [2]);
        cx.transaction(|cx| cx.get_mut(items, &2).unwrap().1 = 21);
        cx.transaction(|cx| { cx.insert(items, 3, (false, 30)); });
        assert_eq!(*shown.borrow(), [2, 3]);
        cx.transaction(|cx| { cx.insert(items, 4, (false, 40)); });
        assert_eq!(*shown.borrow(), [2, 3, 4]);
    });
}
