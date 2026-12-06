//! Chains over collections: `iter()` and `sorted_iter(by)`, their adapters
//! and consumers, against what a computation from scratch gives.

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

/// Adapters compose into one closure per entry, and may read cells: an
/// entry re-runs when its source entry or a cell it read changes, and
/// only then.
#[test]
fn adapters_compose_and_read_cells() {
    let runs = Cell::new(0);
    root(|cx| {
        let items = cx.keyed::<u32, u32>();
        for k in 0..10 { cx.insert(items, k, k); }
        let factor = cx.input(2u32);
        let runs = &runs;
        let chain = items.iter()
            .map(move |cx, _, &v| { runs.set(runs.get() + 1); v * cx[factor] })
            .filter(|_, &k, _| k % 2 == 0)
            .filter_map(|_, _, &v| (v != 8).then_some(v + 1));
        let out = chain.collect(cx);
        let total = out.iter().sum(cx);
        // Keys 0, 2, 6, 8 (4 gives 8, left out): 1 + 5 + 13 + 17.
        assert_eq!(cx[total], 36);
        assert_eq!(runs.get(), 10, "each entry's adapters once");
        *cx.get_mut(items, &3).unwrap() = 30;
        assert_eq!(cx[total], 36, "an odd key is filtered out");
        assert_eq!(runs.get(), 11, "one entry ran");
        cx[factor] = 3;
        assert_eq!(cx[total], 1 + 7 + 13 + 19 + 25);
        assert_eq!(runs.get(), 21, "every entry read the factor");
        assert_eq!(cx.get(out, &4).copied(), Some(13));
    });
}

#[test]
fn counts_sums_and_extremes() {
    root(|cx| {
        let items = cx.keyed::<u32, i64>();
        for (k, v) in [(1, 5), (2, -3), (3, 5), (4, 0)] { cx.insert(items, k, v); }
        let count = items.iter().count(cx);
        let pos = items.iter().filter(|_, _, &v| v > 0).count(cx);
        let sum = items.iter().sum(cx);
        let max = items.iter().max(cx);
        let min = items.iter().map(|_, _, &v| v.abs()).min(cx);
        assert_eq!((cx[count], cx[pos], cx[sum], cx[max], cx[min]), (4, 2, 7, Some((1, 5)), Some((4, 0))));
        cx.remove(items, &1);
        cx.insert(items, 4, 9);
        assert_eq!((cx[count], cx[pos], cx[sum], cx[max], cx[min]), (3, 2, 11, Some((4, 9)), Some((2, 3))));
    });
}

/// Consumers made in a scope go with it; the collection forgets them.
#[test]
fn consumers_in_a_scope() {
    root(|cx| {
        let items = cx.keyed::<u32, u32>();
        for k in 0..20 { cx.insert(items, k, k * 7 % 13); }
        for _ in 0..10 {
            let (child, (sum, first)) = cx.scope(|cx| {
                let sum = items.iter().sum(cx);
                let first = items.sorted_iter(|_, _, &v| v).first(cx);
                (cx[sum], cx[first])
            });
            assert_eq!(sum, cx.iter(items).map(|(_, v)| *v).sum::<u32>());
            assert_eq!(first, Some((0, 0)));
            cx.dispose_scope(child);
            cx.insert(items, 3, 1);
        }
    });
}

/// `first`, `last` and `take(n)` in a sort key's order, through random
/// inserts, removals and edits, against a sort from scratch.
#[test]
fn sorted_matches_a_sort_from_scratch() {
    for seed in 1..=seeds(30, 2) {
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        root(|cx| {
            let items = cx.keyed::<u32, u32>();
            let shift = cx.input(0u32);
            macro_rules! sorted { () => { items.sorted_iter(move |cx, _, &v| (v + cx[shift]) % 7) } }
            let first = sorted!().first(cx);
            let last = sorted!().last(cx);
            let top = sorted!().take(4).collect(cx);
            let doubled_first = sorted!().filter(|_, &k, _| k % 3 != 0).map(|_, _, &v| v * 2).first(cx);
            let mut model = BTreeMap::new();
            for _ in 0..if cfg!(miri) { 40 } else { 800 } {
                let k = rng.below(30) as u32;
                match rng.below(9) {
                    0..=3 => { let v = rng.below(20) as u32; cx.insert(items, k, v); model.insert(k, v); }
                    4..=5 => { cx.remove(items, &k); model.remove(&k); }
                    6..=7 => if let Some(v) = cx.get_mut(items, &k) { *v += 1; *model.get_mut(&k).unwrap() += 1; },
                    _ => cx[shift] = rng.below(7) as u32,
                }
                if rng.below(3) == 0 {
                    let s = cx[shift];
                    let mut order: Vec<(u32, u32, u32)> = model.iter().map(|(&k, &v)| ((v + s) % 7, k, v)).collect();
                    order.sort();
                    assert_eq!(cx[first], order.first().map(|&(_, k, v)| (k, v)), "seed {seed}");
                    assert_eq!(cx[last], order.last().map(|&(_, k, v)| (k, v)), "seed {seed}");
                    let want: BTreeMap<u32, u32> = order.iter().take(4).map(|&(_, k, v)| (k, v)).collect();
                    assert_eq!(cx.iter(top).map(|(&k, &v)| (k, v)).collect::<BTreeMap<_, _>>(), want, "seed {seed}");
                    let kept = order.iter().find(|&&(_, k, _)| k % 3 != 0).map(|&(_, k, v)| (k, v * 2));
                    assert_eq!(cx[doubled_first], kept, "seed {seed}");
                }
            }
        });
    }
}

/// A key outside the window: its reader does not re-run while the top
/// changes elsewhere.
#[test]
fn a_take_window_marks_only_what_enters_or_leaves() {
    let runs = Cell::new(0);
    root(|cx| {
        let items = cx.keyed::<u32, u32>();
        for k in 0..100 { cx.insert(items, k, k); }
        let low3 = items.sorted_iter(|_, _, &v| v).take(3).collect(cx);
        let runs = &runs;
        let one = cx.derive(move |cx| { runs.set(runs.get() + 1); cx.get(low3, &1).copied() });
        assert_eq!(cx[one], Some(1));
        for k in 50..100 { *cx.get_mut(items, &k).unwrap() += 1; let _ = cx[one]; }
        assert_eq!(runs.get(), 1, "changes outside the window");
        cx.insert(items, 200, 0);
        assert_eq!(cx.keys(low3).copied().collect::<Vec<_>>(), [0, 1, 200]);
        assert_eq!(cx[one], Some(1));
        cx.insert(items, 201, 0);
        assert_eq!(cx[one], None, "1 left the window");
        assert_eq!(runs.get(), 2);
    });
}
