//! Each chain method against std's own over the same items in key order:
//! random inserts, removals and edits, read after random batches.

use craft_reactive::{root, Chain};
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

#[test]
fn every_method_matches_std() {
    for seed in 1..=seeds(25, 2) {
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let inspected = Cell::new(0u32);
        root(|cx| {
            let items = cx.keyed::<u32, i64>();
            let limit = cx.input(10i64);
            let inspected = &inspected;
            let any_big = items.incremental().any(cx, move |cx, _, &v| v > cx[limit]);
            let all_small = items.incremental().all(cx, |_, _, &v| v < 18);
            let found = items.incremental().find(cx, |_, _, &v| v % 7 == 0);
            let found_map = items.incremental().find_map(cx, |_, _, &v| (v % 5 == 0).then_some(v * 2));
            let pos = items.incremental().position(cx, move |cx, _, &v| v > cx[limit]);
            let pos_of = items.incremental().position_of(cx, 7);
            let max_key = items.incremental().max_by_key(cx, |&v| v % 6);
            let min_key = items.incremental().min_by_key(cx, |&v| v % 6);
            let max_cmp = items.incremental().map(|_, _, &v| v as f64 / 4.0).max_by(cx, |a, b| a.total_cmp(b));
            let min_cmp = items.incremental().map(|_, _, &v| v as f64 / 4.0).min_by(cx, |a, b| a.total_cmp(b));
            let folded = items.incremental().fold(cx, 0, |a, b| a + b);
            let reduced = items.incremental().reduce(cx, |a, b| *a.max(b));
            let product = items.incremental().map(|_, _, &v| v % 3 + 1).product(cx);
            let (evens, odds) = items.incremental().partition(cx, |_, _, &v| v % 2 == 0);
            let (halves, doubles) = items.incremental().map(|_, _, &v| (v / 2, v * 2)).unzip(cx);
            let by_float = items.incremental().map(|_, _, &v| v as f64 / 3.0).sort_by(|a, b| b.total_cmp(a)).take(4).collect(cx);
            let back = items.incremental().rev().take(3).collect(cx);
            let page = items.incremental().skip(2).take(3).collect(cx);
            let back_page = items.incremental().rev().skip(1).take(2).collect(cx);
            let last_skipped = items.incremental().skip(3).last(cx);
            let rev_first = items.incremental().rev().first(cx);
            let rev_nth = items.incremental().sort_by_key(|_, _, &v| v).rev().nth(cx, 1);
            let skipped_count = items.incremental().skip(2).count(cx);
            let looked = items.incremental().inspect(move |_, _, _| inspected.set(inspected.get() + 1)).count(cx);
            let mut model: BTreeMap<u32, i64> = BTreeMap::new();
            for _ in 0..if cfg!(miri) { 40 } else { 600 } {
                let k = rng.below(25) as u32;
                match rng.below(10) {
                    0..=3 => { let v = rng.below(20) as i64; cx.insert(items, k, v); model.insert(k, v); }
                    4..=6 => { cx.remove(items, &k); model.remove(&k); }
                    7..=8 => if let Some(v) = cx.get_mut(items, &k) { *v = (*v + 3) % 20; *model.get_mut(&k).unwrap() = *v; },
                    _ => cx[limit] = rng.below(20) as i64,
                }
                if rng.below(3) != 0 { continue; }
                let lim = cx[limit];
                let it = || model.iter().map(|(&k, &v)| (k, v));
                let m = |what: &str| format!("seed {seed}: {what}");
                assert_eq!(cx[any_big], it().any(|(_, v)| v > lim), "{}", m("any"));
                assert_eq!(cx[all_small], it().all(|(_, v)| v < 18), "{}", m("all"));
                assert_eq!(cx[found], it().find(|(_, v)| v % 7 == 0), "{}", m("find"));
                assert_eq!(cx[found_map], it().find_map(|(k, v)| (v % 5 == 0).then_some((k, v * 2))), "{}", m("find_map"));
                assert_eq!(cx[pos], it().position(|(_, v)| v > lim), "{}", m("position"));
                assert_eq!(cx[pos_of], model.keys().position(|&k| k == 7), "{}", m("position_of"));
                assert_eq!(cx[max_key], it().max_by_key(|(_, v)| v % 6), "{}", m("max_by_key"));
                assert_eq!(cx[min_key], it().min_by_key(|(_, v)| v % 6), "{}", m("min_by_key"));
                assert_eq!(cx[max_cmp], it().map(|(k, v)| (k, v as f64 / 4.0)).max_by(|a, b| a.1.total_cmp(&b.1)), "{}", m("max_by"));
                assert_eq!(cx[min_cmp], it().map(|(k, v)| (k, v as f64 / 4.0)).min_by(|a, b| a.1.total_cmp(&b.1)), "{}", m("min_by"));
                assert_eq!(cx[folded], it().map(|(_, v)| v).sum::<i64>(), "{}", m("fold"));
                assert_eq!(cx[reduced], it().map(|(_, v)| v).reduce(i64::max), "{}", m("reduce"));
                assert_eq!(cx[product], it().map(|(_, v)| v % 3 + 1).product::<i64>(), "{}", m("product"));
                let (e, o): (BTreeMap<u32, i64>, BTreeMap<u32, i64>) = it().partition(|(_, v)| v % 2 == 0);
                assert_eq!(cx.iter(evens).map(|(&k, &v)| (k, v)).collect::<BTreeMap<_, _>>(), e, "{}", m("partition yes"));
                assert_eq!(cx.iter(odds).map(|(&k, &v)| (k, v)).collect::<BTreeMap<_, _>>(), o, "{}", m("partition no"));
                assert_eq!(cx.iter(halves).map(|(&k, &v)| (k, v)).collect::<Vec<_>>(), it().map(|(k, v)| (k, v / 2)).collect::<Vec<_>>(), "{}", m("unzip a"));
                assert_eq!(cx.iter(doubles).map(|(&k, &v)| (k, v)).collect::<Vec<_>>(), it().map(|(k, v)| (k, v * 2)).collect::<Vec<_>>(), "{}", m("unzip b"));
                let mut floats: Vec<(u32, f64)> = it().map(|(k, v)| (k, v as f64 / 3.0)).collect();
                floats.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
                assert_eq!(cx[by_float], floats.into_iter().take(4).collect::<Vec<_>>(), "{}", m("sort_by"));
                assert_eq!(cx[back], it().rev().take(3).collect::<Vec<_>>(), "{}", m("rev take"));
                assert_eq!(cx[page], it().skip(2).take(3).collect::<Vec<_>>(), "{}", m("skip take"));
                assert_eq!(cx[back_page], it().rev().skip(1).take(2).collect::<Vec<_>>(), "{}", m("rev skip take"));
                assert_eq!(cx[last_skipped], it().skip(3).last(), "{}", m("skip last"));
                assert_eq!(cx[rev_first], it().next_back(), "{}", m("rev first"));
                let mut by_value: Vec<(u32, i64)> = it().collect();
                by_value.sort_by_key(|&(k, v)| (v, k));
                assert_eq!(cx[rev_nth], by_value.iter().rev().nth(1).copied(), "{}", m("sort rev nth"));
                assert_eq!(cx[skipped_count], it().skip(2).count(), "{}", m("skip count"));
                assert_eq!(cx[looked], model.len(), "{}", m("inspect"));
            }
        });
        assert!(inspected.get() > 0);
    }
}

/// `inspect` runs per entry run: a change runs it once for that entry.
#[test]
fn inspect_runs_once_per_change() {
    let seen = Cell::new(0);
    root(|cx| {
        let items = cx.keyed::<u32, u32>();
        for k in 0..100 { cx.insert(items, k, k); }
        let seen = &seen;
        let total = items.incremental().inspect(move |_, _, _| seen.set(seen.get() + 1)).map(|_, _, &v| v).sum(cx);
        assert_eq!(cx[total], 4950);
        let before = seen.get();
        *cx.get_mut(items, &5).unwrap() = 0;
        assert_eq!(cx[total], 4945);
        assert_eq!(seen.get() - before, 1);
    });
}

/// Batches touching most entries take the bulk path (one sweep or sort per
/// consumer, not a change per entry); results stay std's.
#[test]
fn bulk_batches_match_std() {
    // Every rebuild split into random slot ranges whose totals are merged
    // (the chunked test executor, PIPELINES §6): a parallel sweep's merge,
    // checked without threads.
    craft_reactive::__chunked(true);
    for seed in 1..=seeds(6, 1) {
        let mut rng = Rng(seed.wrapping_mul(0x2545_f491_4f6c_dd1d));
        root(|cx| {
            let items = cx.keyed::<u32, u32>();
            let n = if cfg!(miri) { 80 } else { 300 };
            let sum = items.incremental().map(|_, _, &v| v as u64).sum(cx);
            let max = items.incremental().max(cx);
            let min = items.incremental().unordered().min(cx);
            let count = items.incremental().filter(|_, _, &v| v % 3 == 0).count(cx);
            let any = items.incremental().any(cx, |_, _, &v| v == 7);
            let all = items.incremental().all(cx, |_, _, &v| v < 95);
            let low = items.incremental().sort_by_key(|_, _, &v| v).take(5).collect(cx);
            let pos = items.incremental().position(cx, |_, _, &v| v > 90);
            let folded = items.incremental().map(|_, _, &v| v as u64).fold(cx, 0, |a, b| a + b);
            let mut model: BTreeMap<u32, u32> = BTreeMap::new();
            for _ in 0..if cfg!(miri) { 4 } else { 30 } {
                let share = 50 + rng.below(51);
                cx.transaction(|cx| for k in 0..n {
                    if rng.below(100) >= share { continue; }
                    if rng.below(5) == 0 { cx.remove(items, &k); model.remove(&k); }
                    else { let v = rng.below(100) as u32; cx.insert(items, k, v); model.insert(k, v); }
                });
                let it = || model.iter().map(|(&k, &v)| (k, v));
                assert_eq!(cx[sum], it().map(|(_, v)| v as u64).sum::<u64>(), "seed {seed}");
                assert_eq!(cx[max], it().max_by_key(|&(_, v)| v), "seed {seed}");
                assert_eq!(cx[min].map(|(_, v)| v), it().map(|(_, v)| v).min(), "seed {seed}");
                assert_eq!(cx[count], it().filter(|(_, v)| v % 3 == 0).count(), "seed {seed}");
                assert_eq!((cx[any], cx[all]), (it().any(|(_, v)| v == 7), it().all(|(_, v)| v < 95)), "seed {seed}");
                let mut sorted: Vec<(u32, u32)> = it().collect();
                sorted.sort_by_key(|&(k, v)| (v, k));
                assert_eq!(cx[low], sorted.into_iter().take(5).collect::<Vec<_>>(), "seed {seed}");
                assert_eq!(cx[pos], it().position(|(_, v)| v > 90), "seed {seed}");
                assert_eq!(cx[folded], it().map(|(_, v)| v as u64).sum::<u64>(), "seed {seed}");
            }
        });
    }
}
