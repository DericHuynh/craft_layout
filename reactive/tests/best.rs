//! `max_by` and `min_by`: the best entry, the first of equal ones in key
//! order, always what a scan from scratch gives; and a change that leaves
//! the winner alone runs no scan.

use craft_reactive::Chain;
use craft_reactive::root;
use std::cell::Cell;
use std::collections::BTreeMap;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 }
    fn below(&mut self, n: u64) -> u64 { self.next() % n.max(1) }
}

fn seeds(normal: usize, miri: usize) -> u64 {
    if cfg!(miri) { return miri as u64; }
    (normal * std::env::var("FUZZ_SCALE").ok().and_then(|s| s.parse().ok()).unwrap_or(1)) as u64
}

/// What std gives over the items in key order: `max` the last best, `min`
/// the first.
fn scan(items: &BTreeMap<u32, u32>, f: impl Fn(u32, u32) -> u32, max: bool) -> Option<(u32, u32)> {
    let mut best: Option<(u32, u32)> = None;
    for (&k, &v) in items {
        let c = f(k, v);
        if best.is_none_or(|(_, b)| if max { c >= b } else { c < b }) { best = Some((k, c)); }
    }
    best
}

#[test]
fn ties_go_as_std_and_the_next_takes_over() {
    root(|cx| {
        let scores = cx.keyed::<u32, u32>();
        let top = scores.incremental().max(cx);
        let low = scores.incremental().min(cx);
        assert_eq!((cx[top], cx[low]), (None, None));
        for (k, v) in [(5, 3), (9, 7), (2, 1), (7, 7), (4, 7)] { cx.insert(scores, k, v); }
        // As std: `max` keeps the last of equal items, `min` the first.
        assert_eq!((cx[top], cx[low]), (Some((9, 7)), Some((2, 1))));
        cx.remove(scores, &9);
        assert_eq!(cx[top], Some((7, 7)), "the nearest tie before the old winner");
        cx.insert(scores, 8, 7);
        assert_eq!(cx[top], Some((8, 7)), "a later tie wins");
        *cx.get_mut(scores, &8).unwrap() = 2;
        assert_eq!(cx[top], Some((7, 7)));
        cx.remove(scores, &7);
        cx.remove(scores, &4);
        assert_eq!(cx[top], Some((5, 3)), "the best gone: scanned again");
        cx.remove(scores, &2);
        assert_eq!(cx[low], Some((8, 2)));
        cx.transaction(|cx| { for k in [8, 5] { cx.remove(scores, &k); } });
        assert_eq!((cx[top], cx[low]), (None, None));
    });
}

/// A change that leaves the winner alone does not re-run its reader, and
/// does not call `key` for other entries.
#[test]
fn a_change_away_from_the_winner_costs_one_call() {
    let calls = Cell::new(0);
    let runs = Cell::new(0);
    root(|cx| {
        let items = cx.keyed::<u32, u32>();
        for k in 0..1000 { cx.insert(items, k, k % 100); }
        let calls = &calls;
        let top = items.incremental().map(move |_, _, &v| { calls.set(calls.get() + 1); v }).max(cx);
        let shown = cx.derive(|cx| { runs.set(runs.get() + 1); cx[top] });
        assert_eq!(cx[shown], Some((999, 99)), "the last of equal items, as std");
        let (c, r) = (calls.get(), runs.get());
        for k in 0..99 { *cx.get_mut(items, &k).unwrap() = 50; let _ = cx[shown]; }
        assert_eq!(calls.get() - c, 99, "one call a change");
        assert_eq!(runs.get(), r, "the winner never changed");
        cx.remove(items, &999);
        assert_eq!(cx[shown], Some((899, 99)), "the nearest tie, found without calling `key`");
        assert_eq!(calls.get() - c, 99);
    });
}

#[test]
fn over_a_projection_and_in_a_scope() {
    root(|cx| {
        let items = cx.keyed::<u32, u32>();
        for k in 0..20 { cx.insert(items, k, k * 3 % 11); }
        let even = items.incremental().filter_map(|_, &k, &v| (k % 2 == 0).then_some(v)).collect(cx);
        let top = even.incremental().max(cx);
        let reference = |items: &BTreeMap<u32, u32>| scan(&items.iter().filter(|(k, _)| *k % 2 == 0).map(|(&k, &v)| (k, v)).collect(), |_, v| v, true);
        let mut model: BTreeMap<u32, u32> = (0..20).map(|k| (k, k * 3 % 11)).collect();
        assert_eq!(cx[top], reference(&model));
        for k in [4, 10, 12] { cx.remove(items, &k); model.remove(&k); assert_eq!(cx[top], reference(&model)); }
        // A scoped one, freed with its scope; the collection forgets it.
        let (child, first) = cx.scope(|cx| { let low = items.incremental().min(cx); cx[low] });
        assert_eq!(first, scan(&model, |_, v| v, false));
        cx.dispose_scope(child);
        cx.insert(items, 3, 0);
        model.insert(3, 0);
        assert_eq!(cx[top], reference(&model));
    });
}

/// Random inserts, removals and edits over few values (many ties), read
/// after a random number of changes, against a scan from scratch.
#[test]
fn matches_a_scan_from_scratch() {
    for seed in 1..=seeds(40, 2) {
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        root(|cx| {
            let items = cx.keyed::<u32, u32>();
            let top = items.incremental().map(|_, &k, &v| v ^ (k & 1)).max(cx);
            let low = items.incremental().map(|_, &k, &v| v ^ (k & 1)).min(cx);
            let mut model = BTreeMap::new();
            for _ in 0..if cfg!(miri) { 60 } else { 2000 } {
                let k = rng.below(40) as u32;
                match rng.below(10) {
                    0..=3 => { let v = rng.below(6) as u32; cx.insert(items, k, v); model.insert(k, v); }
                    4..=6 => { cx.remove(items, &k); model.remove(&k); }
                    7..=8 => if let Some(v) = cx.get_mut(items, &k) { *v = (*v + 1) % 6; *model.get_mut(&k).unwrap() = *v; },
                    _ => {
                        let n = rng.below(5);
                        cx.transaction(|cx| for _ in 0..n {
                            let k = rng.below(40) as u32;
                            if rng.below(2) == 0 { cx.remove(items, &k); model.remove(&k); } else { let v = rng.below(6) as u32; cx.insert(items, k, v); model.insert(k, v); }
                        });
                    }
                }
                if rng.below(3) == 0 {
                    assert_eq!(cx[top], scan(&model, |k, v| v ^ (k & 1), true), "seed {seed}");
                    assert_eq!(cx[low], scan(&model, |k, v| v ^ (k & 1), false), "seed {seed}");
                }
            }
        });
    }
}
