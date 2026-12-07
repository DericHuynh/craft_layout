//! Chains over collections: stages (`map`, `filter`, `filter_map`,
//! `inspect`) and sinks (`sum`, `count`, `any`, `all`, `min`, `max`, and in
//! an order `first`, `last`, `nth`, `position_of`, `collect`, windows),
//! against what a computation from scratch gives. Ported from
//! craft_reactive's `tests/chains.rs`.

use craft_planes::{root, Cx};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::collections::BTreeMap;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 }
    fn below(&mut self, n: u64) -> u64 { self.next() % n.max(1) }
}

fn seeds(normal: u64, miri: u64) -> u64 {
    if cfg!(miri) { return miri; }
    std::env::var("SEEDS").ok().and_then(|s| s.parse().ok()).unwrap_or(normal)
}

/// Stages compose into one call per entry and may read cells. A sink folds
/// by differences: an entry written runs its stages on its value before
/// (taken off) and now (added); a cell the stages read folds everything
/// again.
#[test]
fn stages_compose_and_read_cells() {
    let runs = Rc::new(Cell::new(0));
    root(|cx| {
        let items = cx.keyed::<u32, u32>();
        for k in 0..10 { cx.insert(items, k, k); }
        let factor = cx.input(2u32);
        let r = runs.clone();
        let total = items.iter()
            .map(move |cx: &Cx, _: &u32, &v: &u32| { r.set(r.get() + 1); v * cx[factor] })
            .filter(|_, &k, _| k % 2 == 0)
            .filter_map(|_, _, &v| (v != 8).then_some(v + 1))
            .sum(cx);
        // Keys 0, 2, 6, 8 (4 gives 8, left out): 1 + 5 + 13 + 17.
        assert_eq!(cx[total], 36);
        assert_eq!(runs.get(), 10, "each entry's stages once");
        *cx.get_mut(items, &3).unwrap() = 30;
        assert_eq!(cx[total], 36, "an odd key is filtered out");
        assert_eq!(runs.get(), 12, "the entry written: before and now");
        cx[factor] = 3;
        assert_eq!(cx[total], 1 + 7 + 13 + 19 + 25);
        assert_eq!(runs.get(), 22, "every entry read the factor");
        assert_eq!(cx[total], 65, "nothing changed: nothing ran");
        assert_eq!(runs.get(), 22);
    });
}

#[test]
fn counts_sums_and_extremes() {
    root(|cx| {
        let items = cx.keyed::<u32, i64>();
        for (k, v) in [(1, 5), (2, -3), (3, 5), (4, 0)] { cx.insert(items, k, v); }
        let count = items.iter().count(cx);
        let pos = items.iter().filter(|_: &Cx, _, &v| v > 0).count(cx);
        let sum = items.iter().sum(cx);
        let max = items.iter().max(cx);
        let min = items.iter().map(|_: &Cx, _, &v: &i64| v.abs()).min(cx);
        let any_neg = items.iter().any(cx, |_, _, &v| v < 0);
        let all_small = items.iter().all(cx, |_, _, &v| v < 9);
        assert_eq!((cx[count], cx[pos], cx[sum], cx[max], cx[min]), (4, 2, 7, Some((3, 5)), Some((4, 0))));
        assert_eq!((cx[any_neg], cx[all_small]), (true, true));
        cx.remove(items, &1);
        cx.insert(items, 4, 9);
        assert_eq!((cx[count], cx[pos], cx[sum], cx[max], cx[min]), (3, 2, 11, Some((4, 9)), Some((2, 3))));
        assert_eq!((cx[any_neg], cx[all_small]), (true, false));
        cx.remove(items, &2);
        assert_eq!((cx[count], cx[any_neg]), (2, false));
        cx.remove(items, &3);
        cx.remove(items, &4);
        assert_eq!((cx[count], cx[sum], cx[max], cx[min], cx[any_neg], cx[all_small]), (0, 0, None, None, false, true));
    });
}

/// Sinks made in a scope go with it; the collection forgets them.
#[test]
fn sinks_in_a_scope() {
    root(|cx| {
        let items = cx.keyed::<u32, u32>();
        for k in 0..20 { cx.insert(items, k, k * 7 % 13); }
        for _ in 0..10 {
            let (child, (sum, first)) = cx.scope(|cx| {
                let sum = items.iter().sum(cx);
                let first = items.iter().sort_by_key(|_: &Cx, _, &v: &u32| v).first(cx);
                (cx[sum], cx[first])
            });
            assert_eq!(sum, cx.iter(items).map(|(_, v)| *v).sum::<u32>());
            assert_eq!(first, Some((0, 0)));
            cx.dispose(child);
            cx.insert(items, 3, 1);
        }
    });
}

/// Ordered sinks through random inserts, removals and edits, the sort key
/// reading a cell, against a sort from scratch.
#[test]
fn ordered_sinks_match_a_sort_from_scratch() {
    for seed in 1..=seeds(30, 2) {
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        root(|cx| {
            let items = cx.keyed::<u32, u32>();
            let shift = cx.input(0u32);
            macro_rules! sorted { () => { items.iter().sort_by_key(move |cx: &Cx, _: &u32, &v: &u32| (v + cx[shift]) % 7) } }
            let first = sorted!().first(cx);
            let last = sorted!().last(cx);
            let top = sorted!().take(4).collect(cx);
            let top_last = sorted!().take(4).last(cx);
            let back = sorted!().rev().skip(1).take(3).collect(cx);
            let doubled_first = sorted!().filter(|_, &k, _| k % 3 != 0).map(|_, _, &v| v * 2).first(cx);
            let third = sorted!().nth(cx, 2);
            let where5 = sorted!().position_of(cx, 5);
            // Sorted after a stage: by the stage's item.
            let by_double = items.iter().map(|_: &Cx, _, &v: &u32| v * 2).sort_by_key(|_, &k, &w| (w % 5, k)).take(3).collect(cx);
            // Key order.
            let lowest_key = items.iter().first(cx);
            let highest_key = items.iter().last(cx);
            let keys3 = items.iter().take(3).collect(cx);
            let skip2 = items.iter().skip(2).collect(cx);
            let key_last = items.iter().filter(|_: &Cx, _, &v: &u32| v % 2 == 0).last(cx);
            let key_where = items.iter().position_of(cx, 7);
            // Unordered: a bag, and extremes by value.
            let bag = items.iter().unordered().collect(cx);
            let odd_bag = items.iter().filter(|_: &Cx, _, &v: &u32| v % 2 == 1).unordered().collect(cx);
            let any_max = items.iter().unordered().max(cx);
            let any_min = items.iter().map(|_: &Cx, _, &v: &u32| v / 3).unordered().min(cx);
            // A comparator (descending), stages after it; folds by a tree.
            let by_cmp = items.iter().sort_by(|a: &u32, b: &u32| b.cmp(a)).filter(|_, &k, _| k % 4 != 1).take(4).collect(cx);
            let cmp_last = items.iter().sort_by(|a: &u32, b: &u32| (a % 3).cmp(&(b % 3))).last(cx);
            let product = items.iter().map(|_: &Cx, _, &v: &u32| (v % 4 + 1) as u64).product(cx);
            let folded = items.iter().fold(cx, 0u32, |a, b| *a.max(b));
            let reduced = items.iter().map(move |cx: &Cx, &k: &u32, &v: &u32| (v + cx[shift]) * 100 + k).reduce(cx, |a, b| *a.min(b));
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
                    let kv = |e: &(u32, u32, u32)| (e.1, e.2);
                    assert_eq!(cx[first], order.first().map(kv), "seed {seed}");
                    assert_eq!(cx[last], order.last().map(kv), "seed {seed}");
                    assert_eq!(cx[top], order.iter().take(4).map(kv).collect::<Vec<_>>(), "seed {seed}");
                    assert_eq!(cx[top_last], order.iter().take(4).last().map(kv), "seed {seed}");
                    assert_eq!(cx[back], order.iter().rev().skip(1).take(3).map(kv).collect::<Vec<_>>(), "seed {seed}");
                    assert_eq!(cx[third], order.get(2).map(kv), "seed {seed}");
                    assert_eq!(cx[where5], order.iter().position(|&(_, k, _)| k == 5), "seed {seed}");
                    let mut doubled: Vec<(u32, u32, u32)> = model.iter().map(|(&k, &v)| ((v * 2) % 5, k, v * 2)).collect();
                    doubled.sort();
                    assert_eq!(cx[by_double], doubled.iter().take(3).map(kv).collect::<Vec<_>>(), "seed {seed}");
                    assert_eq!(cx[lowest_key], model.iter().next().map(|(&k, &v)| (k, v)), "seed {seed}");
                    assert_eq!(cx[highest_key], model.iter().next_back().map(|(&k, &v)| (k, v)), "seed {seed}");
                    assert_eq!(cx[keys3], model.iter().take(3).map(|(&k, &v)| (k, v)).collect::<Vec<_>>(), "seed {seed}");
                    assert_eq!(cx[skip2], model.iter().skip(2).map(|(&k, &v)| (k, v)).collect::<Vec<_>>(), "seed {seed}");
                    assert_eq!(cx[key_last], model.iter().filter(|(_, v)| **v % 2 == 0).last().map(|(&k, &v)| (k, v)), "seed {seed}");
                    assert_eq!(cx[key_where], model.keys().position(|&k| k == 7), "seed {seed}");
                    let as_set = |v: &Vec<(u32, u32)>| v.iter().copied().collect::<BTreeMap<_, _>>();
                    assert_eq!(cx[bag].len(), model.len(), "seed {seed}");
                    assert_eq!(as_set(&cx[bag]), model, "seed {seed}");
                    assert_eq!(as_set(&cx[odd_bag]), model.iter().filter(|(_, v)| **v % 2 == 1).map(|(&k, &v)| (k, v)).collect(), "seed {seed}");
                    assert_eq!(cx[any_max].map(|(k, v)| (model[&k], v)), model.values().max().map(|&v| (v, v)), "seed {seed}");
                    assert_eq!(cx[any_min].map(|(k, v)| (model[&k] / 3, v)), model.values().map(|v| v / 3).min().map(|v| (v, v)), "seed {seed}");
                    let mut desc: Vec<(std::cmp::Reverse<u32>, u32, u32)> = model.iter().map(|(&k, &v)| (std::cmp::Reverse(v), k, v)).collect();
                    desc.sort();
                    assert_eq!(cx[by_cmp], desc.iter().filter(|e| e.1 % 4 != 1).take(4).map(|e| (e.1, e.2)).collect::<Vec<_>>(), "seed {seed}");
                    let mut by3: Vec<(u32, u32, u32)> = model.iter().map(|(&k, &v)| (v % 3, k, v)).collect();
                    by3.sort();
                    assert_eq!(cx[cmp_last], by3.last().map(kv), "seed {seed}");
                    assert_eq!(cx[product], model.values().map(|&v| (v % 4 + 1) as u64).product::<u64>(), "seed {seed}");
                    assert_eq!(cx[folded], model.values().copied().max().unwrap_or(0), "seed {seed}");
                    assert_eq!(cx[reduced], model.iter().map(|(&k, &v)| (v + s) * 100 + k).min(), "seed {seed}");
                    let kept = order.iter().find(|&&(_, k, _)| k % 3 != 0).map(|&(_, k, v)| (k, v * 2));
                    assert_eq!(cx[doubled_first], kept, "seed {seed}");
                }
            }
        });
    }
}

/// A window's readers run again when the window changes, not when entries
/// outside it do.
#[test]
fn a_take_window_changes_only_when_its_items_do() {
    let runs = Rc::new(Cell::new(0));
    root(|cx| {
        let items = cx.keyed::<u32, u32>();
        for k in 0..100 { cx.insert(items, k, k); }
        let low3 = items.iter().sort_by_key(|_: &Cx, _, &v: &u32| v).take(3).collect(cx);
        let r = runs.clone();
        let keys = cx.derive(move |cx| { r.set(r.get() + 1); cx[low3].iter().map(|&(k, _)| k).collect::<Vec<_>>() });
        assert_eq!(cx[keys], [0, 1, 2]);
        for k in 50..100 { *cx.get_mut(items, &k).unwrap() += 1; let _ = cx[keys]; }
        assert_eq!(runs.get(), 1, "changes outside the window");
        cx.insert(items, 200, 0);
        assert_eq!(cx[keys], [0, 200, 1]);
        cx.insert(items, 201, 0);
        assert_eq!(cx[keys], [0, 200, 201]);
        assert_eq!(runs.get(), 3);
    });
}

/// `inspect` sees each item the sink folds; a sum over a filtered chain in
/// an effect is delivered once per change.
#[test]
fn inspect_and_effects() {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let shown = Rc::new(RefCell::new(Vec::new()));
    root(|cx| {
        let (s1, s2) = (seen.clone(), shown.clone());
        let items = cx.keyed::<u32, u32>();
        for k in 0..4 { cx.insert(items, k, k * 10); }
        let big = items.iter().inspect(move |_: &Cx, &k, _| s1.borrow_mut().push(k)).filter(|_, _, &v| v >= 20).sum(cx);
        cx.effect(move |cx| cx[big], move |_, v| s2.borrow_mut().push(v));
        cx.flush();
        assert_eq!(*seen.borrow(), [0, 1, 2, 3]);
        assert_eq!(*shown.borrow(), [50]);
        cx.transaction(|cx| *cx.get_mut(items, &0).unwrap() = 5);
        assert_eq!(*shown.borrow(), [50], "a filtered-out change shows nothing");
        cx.transaction(|cx| { cx.insert(items, 9, 1); *cx.get_mut(items, &1).unwrap() = 40; });
        assert_eq!(*shown.borrow(), [50, 90]);
        assert_eq!(*seen.borrow(), [0, 1, 2, 3, 0, 0, 9, 1, 1], "in write order: an entry written, before and now; a new one, now");
    });
}

/// A shared context's chain sinks hold only `Send` pieces, and work.
#[test]
fn chains_in_a_shared_context() {
    let mut cx = Cx::<craft_planes::Shared>::new();
    let items = cx.keyed::<u32, u64>();
    for k in 0..100 { cx.insert(items, k, k as u64); }
    let a = cx.input(2u64);
    let s = items.iter().map(move |cx: &Cx<craft_planes::Shared>, _, &v: &u64| v * cx[a]).sum(&mut cx);
    let top = items.iter().sort_by_key(|_: &Cx<craft_planes::Shared>, _, &v: &u64| std::cmp::Reverse(v)).take(2).collect(&mut cx);
    assert_eq!(cx[s], 9900);
    assert_eq!(cx[top], [(99, 99), (98, 98)]);
    let cx = std::thread::spawn(move || { let mut cx = cx; cx[a] = 1; assert_eq!(cx[s], 4950); cx }).join().unwrap();
    assert_eq!(cx[s], 4950);
}

/// `par()` sinks equal the sequential ones: sweeps of 20,000 entries
/// (combined across threads), then single writes and a cell the stages
/// read.
#[test]
fn par_sinks_match_sequential_ones() {
    root(|cx| {
        let items = cx.keyed::<u32, u64>();
        for k in 0..20_000 { cx.insert(items, k, k as u64 % 97); }
        let f = cx.input(1u64);
        let par_sum = items.iter().map(move |cx: &Cx, _, &v: &u64| v * cx[f]).par().sum(cx);
        let seq_sum = items.iter().map(move |cx: &Cx, _, &v: &u64| v * cx[f]).sum(cx);
        let par_count = items.iter().filter(|_: &Cx, _, &v: &u64| v % 2 == 0).par().count(cx);
        let par_any = items.iter().par().any(cx, move |cx, _, &v| v == 50 * cx[f]);
        let par_all = items.iter().par().all(cx, |_, _, &v| v < 97);
        let mut rng = Rng(7);
        for step in 0..300 {
            match rng.below(4) {
                0 => cx[f] = 1 + rng.below(3),
                1 => { cx.remove(items, &(rng.below(20_000) as u32)); }
                _ => cx.insert(items, rng.below(20_000) as u32, rng.below(97)),
            }
            let fv = cx[f];
            let model: Vec<u64> = cx.iter(items).map(|(_, &v)| v).collect();
            assert_eq!(cx[par_sum], cx[seq_sum], "step {step}");
            assert_eq!(cx[par_count], model.iter().filter(|v| *v % 2 == 0).count(), "step {step}");
            assert_eq!(cx[par_any], model.iter().any(|&v| v == 50 * fv), "step {step}");
            assert_eq!(cx[par_all], true, "step {step}");
        }
    });
}
