//! Chains over collections: `incremental()`, its stages (`sort_by`, `unordered`, adapters)
//! and consumers, against what a computation from scratch gives.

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
        let chain = items.incremental()
            .map(move |cx, _, &v| { runs.set(runs.get() + 1); v * cx[factor] })
            .filter(|_, &k, _| k % 2 == 0)
            .filter_map(|_, _, &v| (v != 8).then_some(v + 1));
        let out = chain.collect(cx);
        let total = out.incremental().sum(cx);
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
        let count = items.incremental().count(cx);
        let pos = items.incremental().filter(|_, _, &v| v > 0).count(cx);
        let sum = items.incremental().sum(cx);
        let max = items.incremental().max(cx);
        let min = items.incremental().map(|_, _, &v| v.abs()).min(cx);
        assert_eq!((cx[count], cx[pos], cx[sum], cx[max], cx[min]), (4, 2, 7, Some((3, 5)), Some((4, 0))));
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
                let sum = items.incremental().sum(cx);
                let first = items.incremental().sort_by_key(|_, _, &v| v).first(cx);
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
            macro_rules! sorted { () => { items.incremental().sort_by_key(move |cx, _, &v| (v + cx[shift]) % 7) } }
            let first = sorted!().first(cx);
            let last = sorted!().last(cx);
            let top = sorted!().take(4).collect(cx);
            let doubled_first = sorted!().filter(|_, &k, _| k % 3 != 0).map(|_, _, &v| v * 2).first(cx);
            let third = sorted!().nth(cx, 2);
            let where5 = sorted!().position_of(cx, 5);
            // Sorted after a stage: by the stage's item.
            let by_double = items.incremental().map(|_, _, &v| v * 2).sort_by_key(|_, &k, &w| (w % 5, k)).take(3).collect(cx);
            // Key order positions.
            let lowest_key = items.incremental().first(cx);
            let keys3 = items.incremental().take(3).collect(cx);
            let key_last = items.incremental().filter(|_, _, &v| v % 2 == 0).last(cx);
            // Unordered: a bag, and extremes by value.
            let bag = items.incremental().unordered().collect(cx);
            let odd_bag = items.incremental().filter(|_, _, &v| v % 2 == 1).unordered().collect(cx);
            let any_max = items.incremental().unordered().max(cx);
            let any_min = items.incremental().map(|_, _, &v| v / 3).unordered().min(cx);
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
                    let want: Vec<(u32, u32)> = order.iter().take(4).map(|&(_, k, v)| (k, v)).collect();
                    assert_eq!(cx[top], want, "seed {seed}");
                    assert_eq!(cx[third], order.get(2).map(|&(_, k, v)| (k, v)), "seed {seed}");
                    assert_eq!(cx[where5], order.iter().position(|&(_, k, _)| k == 5), "seed {seed}");
                    let mut doubled: Vec<(u32, u32, u32)> = model.iter().map(|(&k, &v)| ((v * 2) % 5, k, v * 2)).collect();
                    doubled.sort();
                    assert_eq!(cx[by_double], doubled.iter().take(3).map(|&(_, k, w)| (k, w)).collect::<Vec<_>>(), "seed {seed}");
                    assert_eq!(cx[lowest_key], model.iter().next().map(|(&k, &v)| (k, v)), "seed {seed}");
                    assert_eq!(cx[keys3], model.iter().take(3).map(|(&k, &v)| (k, v)).collect::<Vec<_>>(), "seed {seed}");
                    assert_eq!(cx[key_last], model.iter().filter(|(_, v)| **v % 2 == 0).last().map(|(&k, &v)| (k, v)), "seed {seed}");
                    let as_set = |v: &Vec<(u32, u32)>| v.iter().copied().collect::<BTreeMap<_, _>>();
                    assert_eq!(cx[bag].len(), model.len(), "seed {seed}");
                    assert_eq!(as_set(&cx[bag]), model, "seed {seed}");
                    assert_eq!(as_set(&cx[odd_bag]), model.iter().filter(|(_, v)| **v % 2 == 1).map(|(&k, &v)| (k, v)).collect(), "seed {seed}");
                    assert_eq!(cx[any_max].map(|(k, v)| (model[&k], v)), model.values().max().map(|&v| (v, v)), "seed {seed}");
                    assert_eq!(cx[any_min].map(|(k, v)| (model[&k] / 3, v)), model.values().map(|v| v / 3).min().map(|v| (v, v)), "seed {seed}");
                    let kept = order.iter().find(|&&(_, k, _)| k % 3 != 0).map(|&(_, k, v)| (k, v * 2));
                    assert_eq!(cx[doubled_first], kept, "seed {seed}");
                }
            }
        });
    }
}

/// A window's readers re-run when the window changes, not when entries
/// outside it do.
#[test]
fn a_take_window_changes_only_when_its_items_do() {
    let runs = Cell::new(0);
    root(|cx| {
        let items = cx.keyed::<u32, u32>();
        for k in 0..100 { cx.insert(items, k, k); }
        let low3 = items.incremental().sort_by_key(|_, _, &v| v).take(3).collect(cx);
        let runs = &runs;
        let keys = cx.derive(move |cx| { runs.set(runs.get() + 1); cx[low3].iter().map(|&(k, _)| k).collect::<Vec<_>>() });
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

/// A chain into a sink makes no node per entry; an entry whose run reads a
/// cell gets a slot reader then (a rule part, no node), and only such
/// entries re-run when that cell changes.
#[test]
fn entries_get_readers_only_when_they_read_a_cell() {
    let runs = Cell::new(0);
    root(|cx| {
        let items = cx.keyed::<u32, u32>();
        for k in 0..1000 { cx.insert(items, k, k); }
        let before = cx.__node_count();
        let doubled = items.incremental().map(|_, _, &v| v * 2).sum(cx);
        assert_eq!(cx[doubled], 999 * 1000);
        assert!(cx.__node_count() - before < 10, "no node per entry: {} made", cx.__node_count() - before);
        // Only multiples of 100 read the factor.
        let factor = cx.input(1u32);
        let runs = &runs;
        let (before, readers) = (cx.__node_count(), cx.__slot_readers());
        let scaled = items.incremental().map(move |cx, _, &v| { runs.set(runs.get() + 1); if v % 100 == 0 { v * cx[factor] } else { v } }).sum(cx);
        assert_eq!(cx[scaled], 999 * 500);
        assert!(cx.__node_count() - before < 10, "no node per entry: {} made", cx.__node_count() - before);
        assert_eq!(cx.__slot_readers() - readers, 10, "a reader for each of the 10 entries that read");
        let ran = runs.get();
        cx[factor] = 2;
        assert_eq!(cx[scaled], 999 * 500 + (0..1000).step_by(100).sum::<u32>());
        assert_eq!(runs.get() - ran, 10, "only the entries that read the factor");
        *cx.get_mut(items, &7).unwrap() = 70;
        assert_eq!(cx[scaled], 999 * 500 + 4500 + 63);
        assert_eq!(runs.get() - ran, 11, "and the changed one");
    });
}

/// A sink fed by a projection costs the keys its run changed: its entries
/// do not each read the projection's rule.
#[test]
fn a_sum_over_a_projection_costs_what_it_changed() {
    let runs = Cell::new(0);
    root(|cx| {
        let at = cx.input(0u32);
        let window = cx.project(move |cx, out| { let i = cx[at]; out.insert(i % 1000, i); });
        let runs = &runs;
        let total = window.incremental().map(move |_, _, &v| { runs.set(runs.get() + 1); v as u64 }).sum(cx);
        // The projection runs when read: read each step.
        for i in 0..1000 { cx[at] = i; let _ = cx[total]; }
        assert_eq!(cx[total], (0..1000u64).sum());
        let ran = runs.get();
        for i in 1000..1100 { cx[at] = i; let _ = cx[total]; }
        assert_eq!(runs.get() - ran, 100, "one entry a step, of 1,000");
        assert_eq!(cx[total], (100..1100u64).sum());
    });
}

/// Lazy entries' nodes go with a scope's chain.
#[test]
fn lazy_nodes_go_with_their_scope() {
    root(|cx| {
        let items = cx.keyed::<u32, u32>();
        for k in 0..200 { cx.insert(items, k, k); }
        let factor = cx.input(1u32);
        let mut nodes = None;
        for round in 0..20u32 {
            let (child, total) = cx.scope(|cx| {
                let total = items.incremental().map(move |cx, _, &v| v * cx[factor]).sum(cx);
                cx[total]
            });
            assert_eq!(total, (0..200).sum::<u32>() * (1 + round % 2));
            cx.dispose_scope(child);
            cx[factor] = 1 + (round + 1) % 2;
            let now = cx.__node_count();
            assert!(nodes.is_none_or(|n| now <= n), "freed ids are reused: {now} after {nodes:?}");
            nodes.get_or_insert(now);
        }
    });
}

/// A scope's chain whose entries read a cell of the same scope: the scope's
/// end frees the cell while the entries' slot readers still read it (an
/// edge from a node to a slot reader is unlinked from the reader's side,
/// which is a rule part, not a node).
#[test]
fn entries_reading_their_scopes_cell_go_with_it() {
    root(|cx| {
        let items = cx.keyed::<u32, u32>();
        for k in 0..5 { cx.insert(items, k, k); }
        for round in 0..4u32 {
            let (child, total) = cx.scope(|cx| {
                let factor = cx.input(2 + round);
                let total = items.incremental().map(move |cx, _, &v| v * cx[factor]).sum(cx);
                cx[total]
            });
            assert_eq!(total, (0..5).sum::<u32>() * (2 + round));
            cx.dispose_scope(child);
            cx.flush();
        }
    });
}

/// A rule that reads a `collect` output's changes, then a key it never read
/// (which gives that entry its node), still re-runs on later insertions:
/// the entry's first run does not mark what the rule already read (it once
/// queued the entry with the driver, which marked the output's flags under
/// the running rule and left it clean above them).
#[test]
fn a_tally_over_a_collect_follows_insertions() {
    let state = std::cell::RefCell::new((0u64, BTreeMap::<u32, u32>::new()));
    let shown = std::cell::RefCell::new(Vec::<u32>::new());
    root(|cx| {
        let (state, shown) = (&state, &shown);
        let items = cx.keyed::<u32, (bool, u32)>();
        cx.insert(items, 1, (false, 10));
        cx.insert(items, 2, (false, 20));
        let ranks = items.incremental().filter_map(|_, _, v: &(bool, u32)| (!v.0).then_some(v.1)).collect(cx);
        cx.effect(move |cx| {
            let mut st = state.borrow_mut();
            let (changed, now) = cx.changed_since(ranks, st.0);
            st.0 = now;
            match changed {
                Some(ks) => for k in ks { match cx.get(ranks, &k) { Some(&v) => { st.1.insert(k, v); } None => { st.1.remove(&k); } } },
                None => { st.1 = cx.iter(ranks).map(|(&k, &v)| (k, v)).collect(); }
            }
            st.1.keys().copied().collect::<Vec<_>>()
        }, move |_, keys| *shown.borrow_mut() = keys);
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
