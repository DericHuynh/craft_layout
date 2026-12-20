//! A projection given its source's changes (`Draft::changed`, FAMILIES.md
//! step 4), against one that reads the source whole.

use craft_reactive::root;
use std::cell::Cell;
use std::collections::BTreeMap;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 }
    fn below(&mut self, n: u64) -> u64 { self.next() % n }
}

/// Random writes, removals and batches: the delta-driven projection holds
/// what the whole one does, and its rule sees only the keys that changed.
#[test]
fn a_projection_from_deltas_matches_one_from_scratch() {
    let seen = Cell::new(0usize);
    root(|cx| {
        let mut rng = Rng(0x5eed_1234_abcd_0001);
        let items = cx.keyed::<u32, i64>();
        for k in 0..50 { cx.insert(items, k, k as i64); }
        let seen = &seen;
        let delta = cx.project(move |cx, out| match out.changed(cx, items) {
            Some(keys) => {
                seen.set(seen.get() + keys.len());
                for k in keys { match cx.get(items, &k) { Some(&v) if v % 3 != 0 => out.insert(k, v * 10), _ => out.remove(&k) } }
            }
            None => out.reconcile(cx.iter(items).filter(|(_, v)| **v % 3 != 0).map(|(k, v)| (*k, *v * 10))),
        });
        macro_rules! scratch { ($cx:expr) => { $cx.iter(items).filter(|(_, v)| **v % 3 != 0).map(|(k, v)| (*k, *v * 10)).collect::<BTreeMap<u32, i64>>() } }
        assert_eq!(cx.iter(delta).map(|(&k, &v)| (k, v)).collect::<BTreeMap<_, _>>(), scratch!(cx));
        for step in 0..if cfg!(miri) { 40 } else { 2_000 } {
            seen.set(0);
            let mut touched = std::collections::BTreeSet::new();
            let writes = if rng.below(5) == 0 { 1 + rng.below(8) } else { 1 };
            cx.transaction(|cx| for _ in 0..writes {
                let k = rng.below(60) as u32;
                touched.insert(k);
                match rng.below(4) { 0 => { cx.remove(items, &k); } _ => { cx.insert(items, k, rng.below(30) as i64); } }
            });
            assert_eq!(cx.iter(delta).map(|(&k, &v)| (k, v)).collect::<BTreeMap<_, _>>(), scratch!(cx), "step {step}");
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
        let out = cx.project(move |cx, out| {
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
