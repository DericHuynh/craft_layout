//! Randomized checks of collections against `BTreeMap` references: keyed
//! collections, chained `filter_map`s whose maps read a cell, draft and
//! reconciled projections, folds, per-key readers (minimal: a reader of one
//! key re-runs only when that key's value or presence changed), and family
//! garbage collection.

use craft_reactive::Chain;
use craft_reactive::root;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 }
    fn below(&mut self, n: u64) -> u64 { self.next() % n.max(1) }
    fn chance(&mut self, percent: u64) -> bool { self.below(100) < percent }
}

/// Iterations per seed.
fn scale(normal: usize, miri: usize) -> usize { if cfg!(miri) { miri } else { normal } }

/// Seeds: `FUZZ_SCALE=50 cargo test --release --test fuzz_*` soaks with 50
/// times as many (the work grows linearly).
fn seeds(normal: usize, miri: usize) -> u64 {
    if cfg!(miri) { return miri as u64; }
    (normal * std::env::var("FUZZ_SCALE").ok().and_then(|s| s.parse().ok()).unwrap_or(1)) as u64
}

/// The reference: what every derived collection should hold.
struct Model { items: BTreeMap<u32, i64>, limit: i64 }

impl Model {
    fn small(&self) -> BTreeMap<u32, i64> { self.items.iter().filter(|(_, v)| **v < self.limit).map(|(&k, &v)| (k, v * 2)).collect() }
    fn odd(&self) -> BTreeMap<u32, i64> { self.small().into_iter().filter(|(_, v)| (v / 2) % 2 != 0).map(|(k, v)| (k, v + k as i64)).collect() }
    fn groups(&self) -> BTreeMap<i64, Vec<u32>> {
        let mut g = BTreeMap::<i64, Vec<u32>>::new();
        for (&k, &v) in &self.items { g.entry(v.rem_euclid(5)).or_default().push(k); }
        g
    }
}

#[test]
fn collections_match_references_and_key_readers_are_minimal() {
    for seed in 0..seeds(80, 2) {
        let mut rng = Rng(0x1234567 ^ (seed + 1).wrapping_mul(0x9e3779b97f4a7c15));
        let mut m = Model { items: BTreeMap::new(), limit: 10 };
        // Per (collection, key): bumped whenever the reference value or
        // presence at that key changes; readers check their runs against it.
        let versions: RefCell<BTreeMap<(u8, i64), u64>> = RefCell::new(BTreeMap::new());
        let unjustified: RefCell<Vec<String>> = RefCell::new(Vec::new());
        root(|cx| {
            let items = cx.keyed::<u32, i64>();
            let limit = cx.input(10i64);
            let small = items.incremental().filter_map(|cx, _, &v| (v < cx[limit]).then_some(v * 2)).collect(cx);
            let odd = small.incremental().filter_map(|_, &k, &v| ((v / 2) % 2 != 0).then_some(v + k as i64)).collect(cx);
            let groups = cx.project(|cx, out| {
                let mut g = BTreeMap::<i64, Vec<u32>>::new();
                for (&k, &v) in cx.iter(items) { g.entry(v.rem_euclid(5)).or_default().push(k); }
                out.reconcile(g);
            });
            // A draft edited incrementally: the largest item, one key.
            let largest = cx.project(|cx, out| {
                out.clear();
                if let Some((&k, &v)) = cx.iter(items).max_by_key(|(k, v)| (**v, std::cmp::Reverse(**k))) { out.insert(k, v); }
            });
            let total = odd.incremental().sum(cx);
            let count = items.incremental().map(|_, _, _| 1i64).sum(cx);
            // Per-key readers over the outputs, for keys present or not.
            let mut readers = Vec::new();
            for r in 0..scale(12, 4) {
                let key = rng.below(20) as u32;
                let which = rng.below(3) as u8;
                let (versions, unjustified) = (&versions, &unjustified);
                let last: RefCell<Option<u64>> = RefCell::new(None);
                let reader = cx.derive(move |cx| {
                    let now = versions.borrow().get(&(which, key as i64)).copied().unwrap_or(0);
                    if last.borrow().is_some_and(|l| l == now) {
                        unjustified.borrow_mut().push(format!("reader {r} of key {key} in output {which} re-ran with the key unchanged"));
                    }
                    *last.borrow_mut() = Some(now);
                    match which {
                        0 => cx.get(small, &key).copied(),
                        1 => cx.get(odd, &key).copied(),
                        _ => cx.get(groups, &(key as i64 % 5)).map(|g| g.len() as i64),
                    }
                });
                readers.push((reader, which, key));
            }
            for step in 0..scale(250, 25) {
                let before = (m.small(), m.odd(), m.groups());
                match rng.below(6) {
                    0 | 1 => { let k = rng.below(20) as u32; let v = rng.below(20) as i64; cx.insert(items, k, v); m.items.insert(k, v); }
                    2 => { let k = rng.below(20) as u32; cx.remove(items, &k); m.items.remove(&k); }
                    3 => { let k = rng.below(20) as u32; if let Some(v) = cx.get_mut(items, &k) { *v += 1; *m.items.get_mut(&k).unwrap() += 1; } }
                    4 => { let l = rng.below(20) as i64; cx[limit] = l; m.limit = l; }
                    _ => cx.transaction(|cx| for _ in 0..3 {
                        let k = rng.below(20) as u32;
                        let v = rng.below(20) as i64;
                        cx.insert(items, k, v);
                        m.items.insert(k, v);
                    }),
                }
                // Versions per key, from the reference.
                let after = (m.small(), m.odd(), m.groups());
                for k in 0..20u32 {
                    let mut v = versions.borrow_mut();
                    if before.0.get(&k) != after.0.get(&k) { *v.entry((0, k as i64)).or_default() += 1; }
                    if before.1.get(&k) != after.1.get(&k) { *v.entry((1, k as i64)).or_default() += 1; }
                }
                for g in 0..5i64 {
                    if before.2.get(&g).map(Vec::len) != after.2.get(&g).map(Vec::len) {
                        // Group readers read the group's list; any change to it counts.
                        *versions.borrow_mut().entry((2, g)).or_default() += 1;
                    } else if before.2.get(&g) != after.2.get(&g) {
                        *versions.borrow_mut().entry((2, g)).or_default() += 1;
                    }
                }
                // Group readers are keyed by `key % 5`: alias the versions.
                for k in 0..20i64 {
                    let v = versions.borrow().get(&(2, k % 5)).copied().unwrap_or(0);
                    if k >= 5 { versions.borrow_mut().insert((2, k), v); }
                }
                if step % 3 == 0 || rng.chance(30) {
                    let small_now: BTreeMap<u32, i64> = cx.iter(small).map(|(&k, &v)| (k, v)).collect();
                    assert_eq!(small_now, m.small(), "seed {seed} step {step}: small");
                    let odd_now: BTreeMap<u32, i64> = cx.iter(odd).map(|(&k, &v)| (k, v)).collect();
                    assert_eq!(odd_now, m.odd(), "seed {seed} step {step}: odd");
                    assert_eq!(cx.len(odd), m.odd().len());
                    assert_eq!(cx.keys(small).copied().collect::<Vec<_>>(), m.small().keys().copied().collect::<Vec<_>>());
                    let groups_now: BTreeMap<i64, Vec<u32>> = cx.iter(groups).map(|(&k, v)| (k, v.clone())).collect();
                    assert_eq!(groups_now, m.groups(), "seed {seed} step {step}: groups");
                    let want_largest = m.items.iter().max_by_key(|(k, v)| (**v, std::cmp::Reverse(**k))).map(|(&k, &v)| (k, v));
                    assert_eq!(cx.iter(largest).map(|(&k, &v)| (k, v)).next(), want_largest, "seed {seed} step {step}: largest");
                    assert_eq!(cx[total], m.odd().values().sum::<i64>(), "seed {seed} step {step}: fold");
                    assert_eq!(cx[count], m.items.len() as i64);
                }
                for &(reader, which, key) in &readers {
                    if rng.chance(40) {
                        let want = match which {
                            0 => m.small().get(&key).copied(),
                            1 => m.odd().get(&key).copied(),
                            _ => m.groups().get(&(key as i64 % 5)).map(|g| g.len() as i64),
                        };
                        assert_eq!(cx[reader], want, "seed {seed} step {step}: reader of {key} in output {which}");
                    }
                }
            }
        });
        assert!(unjustified.borrow().is_empty(), "seed {seed}: {:?}", unjustified.borrow());
    }
}

/// Families under churn: effects read random members and are disposed at
/// random; values stay right and unread members are collected (node ids are
/// reused, so the graph does not grow without bound).
#[test]
fn families_are_collected_under_churn() {
    for seed in 0..seeds(40, 1) {
        let mut rng = Rng(0xfeedbeef ^ (seed + 1).wrapping_mul(0x2545f4914f6cdd1d));
        let created = Cell::new(0u64);
        let seen_store: RefCell<BTreeMap<usize, i64>> = RefCell::new(BTreeMap::new());
        root(|cx| {
            let factor = cx.input(3i64);
            let created = &created;
            let squares = cx.family(move |cx, &k: &i64| { created.set(created.get() + 1); k * k * cx[factor] });
            let seen = &seen_store;
            let mut live = Vec::new();
            let mut f = 3i64;
            let mut peak = 0;
            for step in 0..scale(400, 30) {
                match rng.below(4) {
                    0 | 1 => {
                        let k = rng.below(50) as i64;
                        let slot = step;
                        let e = cx.effect(move |cx| *cx.at(squares, &k), move |_, v| { seen.borrow_mut().insert(slot, v); });
                        live.push((e, k, slot));
                    }
                    2 if !live.is_empty() => {
                        let i = rng.below(live.len() as u64) as usize;
                        let (e, _, slot) = live.swap_remove(i);
                        cx.dispose(e);
                        seen.borrow_mut().remove(&slot);
                    }
                    _ => { f = 1 + rng.below(5) as i64; cx.transaction(|cx| cx[factor] = f); }
                }
                cx.flush();
                for &(_, k, slot) in &live { assert_eq!(seen.borrow().get(&slot), Some(&(k * k * f)), "seed {seed} step {step}"); }
                peak = peak.max(cx.__node_count());
            }
            // Bounded: members of at most 50 keys, plus one node per effect
            // pair and the fixed cells; disposed ones are reused.
            assert!(peak <= 50 + 2 * scale(400, 30) / 2 + 16, "seed {seed}: {peak} nodes");
        });
    }
}
