//! Keyed cells (collections and families) and folds.

use craft_reactive::Chain;
use craft_reactive::root;
use std::cell::{Cell, RefCell};

#[test]
fn a_collection_reads_and_writes_by_key() {
    root(|cx| {
        let tasks = cx.keyed::<u32, String>();
        assert_eq!(cx.insert(tasks, 2, "b".into()), None);
        cx.insert(tasks, 1, "a".into());
        assert_eq!(cx.get(tasks, &1).map(String::as_str), Some("a"));
        cx.get_mut(tasks, &1).unwrap().push('!');
        assert_eq!(cx.iter(tasks).map(|(k, v)| (*k, v.clone())).collect::<Vec<_>>(), vec![(1, "a!".to_string()), (2, "b".to_string())]);
        assert_eq!(cx.remove(tasks, &1).as_deref(), Some("a!"));
        assert_eq!(cx.remove(tasks, &1), None);
        assert_eq!(cx.len(tasks), 1);
        assert_eq!(cx.keys(tasks).copied().collect::<Vec<_>>(), vec![2]);
        assert!(cx.get_mut(tasks, &1).is_none());
    });
}

#[test]
fn a_reader_of_one_key_reruns_only_for_that_key() {
    let runs = Cell::new(0);
    root(|cx| {
        let tasks = cx.keyed::<u32, bool>();
        for i in 0..100 { cx.insert(tasks, i, false); }
        let readers: Vec<_> = (0..100u32).map(|i| {
            let runs = &runs;
            cx.derive(move |cx| { runs.set(runs.get() + 1); cx.get(tasks, &i).copied() })
        }).collect();
        runs.set(0);
        *cx.get_mut(tasks, &7).unwrap() = true;
        for r in &readers { let _ = cx[*r]; }
        assert_eq!(runs.get(), 1);
        assert_eq!(cx[readers[7]], Some(true));
    });
}

#[test]
fn a_reader_of_an_absent_key_sees_it_arrive_and_leave() {
    root(|cx| {
        let tasks = cx.keyed::<u32, i32>();
        let three = cx.derive(|cx| cx.get(tasks, &3).copied());
        assert_eq!(cx[three], None);
        cx.insert(tasks, 3, 30);
        assert_eq!(cx[three], Some(30));
        cx.remove(tasks, &3);
        assert_eq!(cx[three], None);
        cx.insert(tasks, 3, 31);
        assert_eq!(cx[three], Some(31));
    });
}

#[test]
fn structure_readers_ignore_value_changes() {
    let runs = Cell::new(0);
    root(|cx| {
        let tasks = cx.keyed::<u32, i32>();
        cx.insert(tasks, 1, 0);
        let len = cx.derive(|cx| { runs.set(runs.get() + 1); cx.len(tasks) });
        *cx.get_mut(tasks, &1).unwrap() += 1;
        cx.insert(tasks, 1, 5);
        assert_eq!(cx[len], 1);
        assert_eq!(runs.get(), 1, "only the creation run");
        cx.insert(tasks, 2, 0);
        assert_eq!(cx[len], 2);
    });
}

#[test]
fn effects_watch_a_collection() {
    let seen = RefCell::new(Vec::new());
    root(|cx| {
        let tasks = cx.keyed::<u32, i32>();
        cx.effect(|cx| cx.iter(tasks).map(|(_, v)| *v).sum::<i32>(), |_, sum| seen.borrow_mut().push(sum));
        cx.transaction(|cx| { cx.insert(tasks, 1, 1); cx.insert(tasks, 2, 2); });
        cx.transaction(|cx| { *cx.get_mut(tasks, &1).unwrap() = 10; });
    });
    assert_eq!(*seen.borrow(), vec![0, 3, 12]);
}

#[test]
fn a_family_creates_a_cell_per_key_on_first_read() {
    let runs = RefCell::new(Vec::new());
    root(|cx| {
        let prices = cx.keyed::<u32, i64>();
        cx.insert(prices, 1, 10);
        cx.insert(prices, 2, 20);
        let with_tax = cx.family(|cx, id: &u32| { runs.borrow_mut().push(*id); cx.get(prices, id).map(|p| p * 11 / 10) });
        assert!(runs.borrow().is_empty(), "nothing is created before it is read");
        let total = cx.derive(|cx| cx.at(with_tax, &1).unwrap_or(0) + cx.at(with_tax, &2).unwrap_or(0));
        assert_eq!(cx[total], 33);
        assert_eq!(*runs.borrow(), vec![1, 2]);
        assert_eq!(*cx.at(with_tax, &1), Some(11), "shared with the derive's reader");
        *cx.get_mut(prices, &2).unwrap() = 30;
        assert_eq!(cx[total], 44);
        assert_eq!(*runs.borrow(), vec![1, 2, 2], "only key 2 re-ran");
    });
}

/// An attribute over a tree: each node's depth is its parent's plus one.
/// Moving a subtree updates only the depths below it.
#[test]
fn a_recursive_family_defines_attributes_over_a_tree() {
    let runs = Cell::new(0);
    root(|cx| {
        let parent = cx.keyed::<u32, Option<u32>>();
        for (n, p) in [(1, None), (2, Some(1)), (3, Some(2)), (4, Some(2)), (5, Some(1))] { cx.insert(parent, n, p); }
        let depth = cx.recursive_family(|cx, depth, n: &u32| {
            runs.set(runs.get() + 1);
            match cx.get(parent, n).copied().flatten() { Some(p) => cx.at(depth, &p) + 1, None => 0 }
        });
        assert_eq!([3, 4, 5].map(|n| *cx.at(depth, &n)), [2, 2, 1]);
        runs.set(0);
        cx.insert(parent, 2, Some(5));
        assert_eq!([3, 4, 5].map(|n| *cx.at(depth, &n)), [3, 3, 1]);
        assert_eq!(runs.get(), 3, "node 2, then 3 and 4 below it");
    });
}

#[test]
#[should_panic(expected = "cycle")]
fn a_recursive_family_that_reaches_itself_panics() {
    root(|cx| {
        let parent = cx.keyed::<u32, u32>();
        cx.insert(parent, 1, 2);
        cx.insert(parent, 2, 1);
        let depth = cx.recursive_family(|cx, depth, n: &u32| cx.at(depth, &cx.get(parent, n).copied().unwrap()) + 1);
        let _ = cx.at(depth, &1);
    });
}

#[test]
fn a_fold_counts_without_rescanning() {
    let visited = Cell::new(0);
    root(|cx| {
        let messages = cx.keyed::<u32, u32>();
        let unread = messages.incremental().map(|_, _, &m| { visited.set(visited.get() + 1); (m % 2 == 0) as usize }).sum(cx);
        for m in 0..1000 {
            cx.insert(messages, m, m);
            assert_eq!(cx[unread], (m as usize) / 2 + 1);
        }
        assert_eq!(visited.get(), 1000, "one visit per insert");
        cx.remove(messages, &0);
        *cx.get_mut(messages, &1).unwrap() = 2;
        assert_eq!(cx[unread], 500);
        assert_eq!(visited.get(), 1001);
    });
}

/// A total of two numbers, summed as std sums: `Sum` for the empty total,
/// `+=` and `-=` by reference for an entry in and out.
#[derive(Clone, PartialEq, Debug)]
struct Stock { count: i64, value: i64 }

impl core::iter::Sum for Stock {
    fn sum<I: Iterator<Item = Stock>>(items: I) -> Stock { items.fold(Stock { count: 0, value: 0 }, |mut a, b| { a += &b; a }) }
}
impl core::ops::AddAssign<&Stock> for Stock {
    fn add_assign(&mut self, other: &Stock) { self.count += other.count; self.value += other.value; }
}
impl core::ops::SubAssign<&Stock> for Stock {
    fn sub_assign(&mut self, other: &Stock) { self.count -= other.count; self.value -= other.value; }
}

#[test]
fn a_fold_over_existing_entries_and_its_cutoff() {
    let downstream = Cell::new(0);
    root(|cx| {
        let stock = cx.keyed::<&str, (i64, i64)>();
        cx.insert(stock, "a", (2, 5));
        cx.insert(stock, "b", (1, 7));
        let value = stock.incremental().map(|_, _, &(n, price)| Stock { count: n, value: n * price }).sum(cx);
        assert_eq!(cx[value], Stock { count: 3, value: 17 });
        let any = cx.derive(|cx| { downstream.set(downstream.get() + 1); cx[value].count > 0 });
        cx.insert(stock, "a", (2, 5));
        assert!(cx[any]);
        assert_eq!(downstream.get(), 1, "an equal total stops propagation");
    });
}

/// Folds, families and collection readers against recomputing from scratch.
#[test]
fn matches_a_from_scratch_reference() {
    let mut seed = 0x2545f4914f6cdd1du64;
    let mut next = move |n: u64| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed % n };
    for _ in 0..if cfg!(miri) { 4 } else { 100 } {
        let steps: Vec<(u64, u64, u64)> = (0..60).map(|_| (next(4), next(12), next(100))).collect();
        root(|cx| {
            let model = RefCell::new(std::collections::BTreeMap::<u64, i64>::new());
            let items = cx.keyed::<u64, i64>();
            let sum = items.incremental().sum(cx);
            let count = items.incremental().map(|_, k, &v| (k % 2 == 0 && v > 50) as u32).sum(cx);
            let doubled = cx.family(|cx, k: &u64| cx.get(items, k).map(|v| v * 2));
            let listing = cx.derive(|cx| cx.iter(items).map(|(k, v)| (*k, *v)).collect::<Vec<_>>());
            for &(op, key, value) in &steps {
                let value = value as i64;
                match op {
                    0 | 1 => { cx.insert(items, key, value); model.borrow_mut().insert(key, value); }
                    2 => { cx.remove(items, &key); model.borrow_mut().remove(&key); }
                    _ => if let Some(v) = cx.get_mut(items, &key) { *v -= value; *model.borrow_mut().get_mut(&key).unwrap() -= value; },
                }
                // Read one reader per step, so the others go stale between reads.
                let m = model.borrow();
                match (key + value as u64) % 4 {
                    0 => assert_eq!(cx[sum], m.values().sum::<i64>()),
                    1 => assert_eq!(cx[count], m.iter().filter(|(k, v)| *k % 2 == 0 && **v > 50).count() as u32),
                    2 => assert_eq!(*cx.at(doubled, &key), m.get(&key).map(|v| v * 2)),
                    _ => assert_eq!(cx[listing], m.iter().map(|(k, v)| (*k, *v)).collect::<Vec<_>>()),
                }
            }
        });
    }
}

/// Messages grouped by channel, ordered by time: one entry per channel.
fn by_channel<'s>(cx: &craft_reactive::Cx<'s, '_>, out: &mut craft_reactive::Draft<'_, char, Vec<u32>>, messages: &'s craft_reactive::Keyed<'s, u32, (char, u32)>) {
    let mut groups = std::collections::BTreeMap::<char, Vec<(u32, u32)>>::new();
    for (&id, &(ch, at)) in cx.iter(messages) { groups.entry(ch).or_default().push((at, id)); }
    out.reconcile(groups.into_iter().map(|(ch, mut v)| { v.sort(); (ch, v.into_iter().map(|(_, id)| id).collect()) }));
}

#[test]
fn a_projection_groups_and_reruns_only_changed_groups() {
    let runs = RefCell::new(Vec::new());
    root(|cx| {
        let messages = cx.keyed::<u32, (char, u32)>();
        for (id, ch, at) in [(1, 'a', 30), (2, 'a', 10), (3, 'b', 20), (4, 'a', 20)] { cx.insert(messages, id, (ch, at)); }
        let channels = cx.project(move |cx, out| by_channel(cx, out, messages));
        let runs = &runs;
        let a = cx.derive(move |cx| { runs.borrow_mut().push('a'); cx.get(channels, &'a').cloned().unwrap_or_default() });
        let b = cx.derive(move |cx| { runs.borrow_mut().push('b'); cx.get(channels, &'b').cloned().unwrap_or_default() });
        let names = cx.derive(|cx| cx.keys(channels).copied().collect::<String>());
        assert_eq!((cx[a].clone(), cx[b].clone(), cx[names].clone()), (vec![2, 4, 1], vec![3], "ab".into()));
        runs.borrow_mut().clear();
        cx.insert(messages, 5, ('b', 5));
        assert_eq!((cx[a].clone(), cx[b].clone()), (vec![2, 4, 1], vec![5, 3]));
        assert_eq!(*runs.borrow(), vec!['b'], "channel a did not change");
        cx.get_mut(messages, &1).unwrap().0 = 'c';
        assert_eq!((cx[a].clone(), cx[names].clone()), (vec![2, 4], "abc".into()));
        cx.remove(messages, &3);
        cx.remove(messages, &5);
        assert_eq!((cx[b].clone(), cx[names].clone()), (vec![], "ac".into()));
        assert_eq!(cx.get(channels, &'z'), None);
    });
}

/// A selection: one entry for the selected row, so changing it re-runs
/// two rows, not every row.
#[test]
fn a_projection_is_a_selection() {
    let runs = Cell::new(0);
    root(|cx| {
        let selected = cx.input(Some(3u32));
        let is_selected = cx.project(|cx, out| out.reconcile(cx[selected].map(|id| (id, ()))));
        let rows: Vec<_> = (0..10u32).map(|i| {
            let runs = &runs;
            cx.derive(move |cx| { runs.set(runs.get() + 1); cx.get(is_selected, &i).is_some() })
        }).collect();
        runs.set(0);
        cx.set(selected, Some(7));
        let highlighted: Vec<bool> = rows.iter().map(|r| cx[*r]).collect();
        assert_eq!(highlighted.iter().filter(|&&h| h).count(), 1);
        assert!(highlighted[7]);
        assert_eq!(runs.get(), 2, "rows 3 and 7");
    });
}

#[test]
fn a_fold_over_a_projection() {
    root(|cx| {
        let tasks = cx.keyed::<u32, (bool, u32)>();
        for (id, done, hours) in [(1, false, 3), (2, true, 5), (3, false, 1)] { cx.insert(tasks, id, (done, hours)); }
        let open = tasks.incremental().filter_map(|_, _, &(done, h)| (!done).then_some(h)).collect(cx);
        let hours = open.incremental().sum(cx);
        assert_eq!(cx[hours], 4);
        cx.get_mut(tasks, &2).unwrap().0 = false;
        assert_eq!(cx[hours], 9);
        cx.remove(tasks, &1);
        assert_eq!((cx[hours], cx.len(open)), (6, 2));
    });
}

/// A projection's rule may read other cells, and projections compose.
#[test]
fn projections_read_cells_and_compose() {
    root(|cx| {
        let items = cx.keyed::<u32, u32>();
        for k in 0..10 { cx.insert(items, k, k); }
        let threshold = cx.input(5u32);
        let above = items.incremental().filter_map(|cx, _, &v| (v >= cx[threshold]).then_some(v)).collect(cx);
        let even = above.incremental().filter_map(|_, _, &v| (v % 2 == 0).then_some(v)).collect(cx);
        let count = cx.derive(|cx| (cx.len(above), cx.len(even)));
        assert_eq!(cx[count], (5, 2));
        cx[threshold] = 8;
        assert_eq!(cx[count], (2, 1));
        cx.insert(items, 20, 9);
        assert_eq!(cx[count], (3, 1));
    });
}

#[test]
fn a_projection_matches_a_from_scratch_grouping() {
    let mut seed = 0x853c49e6748fea9bu64;
    let mut next = move |n: u64| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed % n };
    for _ in 0..if cfg!(miri) { 3 } else { 60 } {
        // Read one random group per step, so groups go stale between reads.
        let steps: Vec<(u64, u64, u64, u64)> = (0..50).map(|_| (next(3), next(15), next(40), next(4))).collect();
        root(|cx| {
            let mut model = std::collections::BTreeMap::<u64, u64>::new();
            let items = cx.keyed::<u64, u64>();
            let by_tens = cx.project(|cx, out| {
                let mut groups = std::collections::BTreeMap::<u64, Vec<(u64, u64)>>::new();
                for (&k, &v) in cx.iter(items) { groups.entry(v / 10).or_default().push((v, k)); }
                out.reconcile(groups.into_iter().map(|(g, mut v)| { v.sort(); (g, v.into_iter().map(|(_, k)| k).collect::<Vec<_>>()) }));
            });
            let readers: Vec<_> = (0..4u64).map(|g| cx.derive(move |cx| cx.get(by_tens, &g).cloned().unwrap_or_default())).collect();
            for &(op, key, value, g) in &steps {
                match op {
                    0 | 1 => { cx.insert(items, key, value); model.insert(key, value); }
                    _ => { cx.remove(items, &key); model.remove(&key); }
                }
                let mut want: Vec<(u64, u64)> = model.iter().filter(|(_, v)| *v / 10 == g).map(|(k, v)| (*v, *k)).collect();
                want.sort();
                assert_eq!(cx[readers[g as usize]], want.into_iter().map(|(_, k)| k).collect::<Vec<_>>());
            }
        });
    }
}

/// `filter_map` re-runs only the entries that changed, or whose map read a
/// cell that changed.
#[test]
fn filter_map_reruns_only_changed_entries() {
    let calls = RefCell::new(Vec::new());
    root(|cx| {
        let items = cx.keyed::<u32, u32>();
        for k in 0..100 { cx.insert(items, k, k); }
        let bonus = cx.input(0u32);
        let calls = &calls;
        let mapped = items.incremental().filter_map(move |cx, &k, &v| {
            calls.borrow_mut().push(k);
            // Only key 7 reads the bonus.
            let v = if k == 7 { v + cx[bonus] } else { v };
            (v % 2 == 0).then_some(v)
        }).collect(cx);
        let total = mapped.incremental().map(|_, _, &v| v as u64).sum(cx);
        assert_eq!(cx[total], (0..100).filter(|v| v % 2 == 0).sum::<u64>());
        calls.borrow_mut().clear();
        *cx.get_mut(items, &4).unwrap() = 5;
        assert_eq!(cx[total], (0..100).filter(|v| v % 2 == 0).sum::<u64>() - 4);
        assert_eq!(*calls.borrow(), vec![4]);
        calls.borrow_mut().clear();
        cx[bonus] = 1;
        assert_eq!(cx.get(mapped, &7), Some(&8));
        assert_eq!(*calls.borrow(), vec![7]);
        calls.borrow_mut().clear();
        cx.insert(items, 500, 2);
        cx.remove(items, &0);
        assert_eq!((cx.get(mapped, &500), cx.get(mapped, &0)), (Some(&2), None));
        // A removed entry drops out without calling `map`.
        assert_eq!(*calls.borrow(), vec![500]);
    });
}

/// A reader of one key of a `filter_map` re-runs only for that key, also
/// for a key that is not there yet.
#[test]
fn filter_map_readers_are_per_key() {
    let runs = Cell::new(0);
    root(|cx| {
        let items = cx.keyed::<u32, u32>();
        for k in 0..10 { cx.insert(items, k, k); }
        let doubled = items.incremental().filter_map(|_, _, &v| Some(v * 2)).collect(cx);
        let runs = &runs;
        let three = cx.derive(move |cx| { runs.set(runs.get() + 1); cx.get(doubled, &3).copied() });
        let later = cx.derive(move |cx| { runs.set(runs.get() + 1); cx.get(doubled, &20).copied() });
        assert_eq!((cx[three], cx[later]), (Some(6), None));
        runs.set(0);
        *cx.get_mut(items, &5).unwrap() = 50;
        cx.insert(items, 11, 1);
        assert_eq!((cx[three], cx[later]), (Some(6), None));
        assert_eq!(runs.get(), 0);
        cx.insert(items, 20, 4);
        assert_eq!((cx[three], cx[later]), (Some(6), Some(8)));
        assert_eq!(runs.get(), 1);
    });
}

/// A draft edited incrementally, as in Solid: the rule remembers the
/// previous selection and moves one key.
#[test]
fn a_draft_is_edited_in_place() {
    let runs = Cell::new(0);
    root(|cx| {
        let selected = cx.input(3u32);
        let previous = Cell::new(None::<u32>);
        let is_selected = cx.project(move |cx, out| {
            if let Some(old) = previous.get() { out.remove(&old); }
            out.insert(cx[selected], ());
            previous.set(Some(cx[selected]));
        });
        let rows: Vec<_> = (0..10u32).map(|i| {
            let runs = &runs;
            cx.derive(move |cx| { runs.set(runs.get() + 1); cx.get(is_selected, &i).is_some() })
        }).collect();
        runs.set(0);
        cx[selected] = 7;
        assert_eq!(rows.iter().map(|r| cx[*r]).filter(|&h| h).count(), 1);
        assert!(cx[rows[7]]);
        assert_eq!(runs.get(), 2, "rows 3 and 7");
    });
}

/// `filter_map` chains against a from-scratch model, under random edits.
#[test]
fn filter_map_matches_a_from_scratch_model() {
    let mut seed = 0x2545f4914f6cdd1du64;
    let mut next = move |n: u64| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed % n };
    for _ in 0..if cfg!(miri) { 2 } else { 40 } {
        let steps: Vec<(u64, u64, u64)> = (0..60).map(|_| (next(5), next(20), next(50))).collect();
        root(|cx| {
            let mut model = std::collections::BTreeMap::<u64, u64>::new();
            let items = cx.keyed::<u64, u64>();
            let limit = cx.input(25u64);
            let small = items.incremental().filter_map(|cx, _, &v| (v < cx[limit]).then_some(v)).collect(cx);
            let odd = small.incremental().filter_map(|_, &k, &v| (v % 2 == 1).then_some(k + v)).collect(cx);
            let sum = odd.incremental().sum(cx);
            let keys = cx.derive(|cx| cx.keys(odd).copied().collect::<Vec<_>>());
            let mut lim = 25;
            for &(op, key, value) in &steps {
                match op {
                    0 | 1 => { cx.insert(items, key, value); model.insert(key, value); }
                    2 => { cx.remove(items, &key); model.remove(&key); }
                    3 => { if let Some(v) = cx.get_mut(items, &key) { *v = value; model.insert(key, value); } }
                    _ => { lim = value; cx[limit] = value; }
                }
                let want: Vec<(u64, u64)> = model.iter().filter(|(_, v)| **v < lim && **v % 2 == 1).map(|(&k, &v)| (k, k + v)).collect();
                assert_eq!(cx[keys], want.iter().map(|p| p.0).collect::<Vec<_>>());
                assert_eq!(cx[sum], want.iter().map(|p| p.1).sum::<u64>());
                assert_eq!(cx.get(odd, &key).copied(), want.iter().find(|p| p.0 == key).map(|p| p.1));
            }
        });
    }
}

/// A `map` that panics leaves its entry to run again on the next read.
#[test]
fn filter_map_recovers_from_a_panicking_map() {
    root(|cx| {
        let items = cx.keyed::<u32, u32>();
        for k in 0..4 { cx.insert(items, k, k); }
        let mapped = items.incremental().filter_map(|_, _, &v| { assert!(v != 99, "bad value"); Some(v + 1) }).collect(cx);
        *cx.get_mut(items, &1).unwrap() = 99;
        *cx.get_mut(items, &2).unwrap() = 20;
        let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| { let _ = cx.get(mapped, &0); }));
        assert!(caught.is_err());
        *cx.get_mut(items, &1).unwrap() = 10;
        assert_eq!(cx.iter(mapped).map(|(_, v)| *v).collect::<Vec<_>>(), vec![1, 11, 21, 4]);
    });
}

/// Found by fuzzing: a reader of a key absent from a `filter_map` re-ran
/// when the key arrived in the source filtered out, its value unchanged.
#[test]
fn a_key_arriving_filtered_out_reruns_no_reader() {
    let runs = Cell::new(0);
    root(|cx| {
        let items = cx.keyed::<u32, u32>();
        let even = items.incremental().filter_map(|_, _, &v| (v % 2 == 0).then_some(v)).collect(cx);
        let runs = &runs;
        let reader = cx.derive(move |cx| { runs.set(runs.get() + 1); cx.get(even, &7).copied() });
        assert_eq!(cx[reader], None);
        cx.insert(items, 7, 3); // arrives, filtered out
        assert_eq!(cx[reader], None);
        assert_eq!(runs.get(), 1, "nothing the reader saw changed");
        *cx.get_mut(items, &7).unwrap() = 4;
        assert_eq!(cx[reader], Some(4));
        assert_eq!(runs.get(), 2);
    });
}

/// A collection's entry as a place: `cx[entry]` reads it and tracks that
/// key only; `cx[entry].f = ..` writes it, as cells are read and written
/// (indexing has one impl, over `Place`).
#[test]
fn an_entry_is_a_place() {
    craft_reactive::root(|cx| {
        let tasks = cx.keyed::<u32, (String, bool)>();
        cx.insert(tasks, 1, ("write".into(), false));
        cx.insert(tasks, 2, ("ship".into(), false));
        let one = craft_reactive::Entry::new(tasks, 1);
        let two = craft_reactive::Entry::new(tasks, 2);
        let flag = cx.input(0u32);
        let runs = std::rc::Rc::new(std::cell::Cell::new(0));
        let r = runs.clone();
        // A cell handle (`flag`) and an entry, read side by side.
        let title = cx.derive(move |cx| { r.set(r.get() + 1); format!("{} {}", cx[&one].0, cx[flag]) });
        let one = craft_reactive::Entry::new(tasks, 1);
        assert_eq!(cx[title], "write 0");
        cx[&two].1 = true;
        assert_eq!((cx[title].as_str(), runs.get()), ("write 0", 1), "another key's write re-runs nothing");
        cx[&one].0.push('!');
        assert_eq!((cx[title].as_str(), runs.get()), ("write! 0", 2), "its own key's write does");
        assert_eq!(cx.get(tasks, &1).map(|t| t.0.as_str()), Some("write!"), "written in the collection");
        assert_eq!(*one.key(), 1);
    });
}

/// A lens is a place for part of another: reading and writing it reads and
/// writes that part, of a cell or of a collection's entry.
#[test]
fn a_lens_reads_and_writes_a_part() {
    craft_reactive::root(|cx| {
        let tasks = cx.keyed::<u32, (String, bool)>();
        cx.insert(tasks, 1, ("write".into(), false));
        let one = craft_reactive::Entry::new(tasks, 1);
        let title = craft_reactive::lens(&one, |t| &t.0, |t| &mut t.0);
        cx[&title].push_str(" docs");
        assert_eq!(cx.get(tasks, &1).map(|t| t.0.as_str()), Some("write docs"));
        let pair = cx.input((1, 2));
        let second = craft_reactive::lens(pair, |p| &p.1, |p| &mut p.1);
        cx[&second] += 40;
        assert_eq!(cx[pair], (1, 42));
    });
}

/// `changed_since` lists the keys changed since a count, each once however
/// often it changed, removals included, for a collection and a projection;
/// a reader of it re-runs on any change.
#[test]
fn changed_since_lists_each_changed_key_once() {
    craft_reactive::root(|cx| {
        let tasks = cx.keyed::<u32, u32>();
        for k in 0..5 { cx.insert(tasks, k, k); }
        let (all, mut since) = cx.changed_since(tasks, 0);
        assert!(all.is_none(), "the first call reads everything");
        cx.insert(tasks, 1, 10);
        cx.insert(tasks, 3, 30);
        cx.insert(tasks, 1, 11);
        cx.remove(tasks, &4);
        let (keys, now) = cx.changed_since(tasks, since);
        assert_eq!(keys, Some(vec![3, 1, 4]), "in order of their last change, once each");
        since = now;
        assert_eq!(cx.changed_since(tasks, since).0, Some(vec![]));

        // A projection logs the keys whose output changed.
        let odd = tasks.incremental().filter_map(|_, _, v| (v % 2 == 1).then_some(*v)).collect(cx);
        let (_, mut seen) = cx.changed_since(odd, 0);
        cx.insert(tasks, 2, 21);
        cx.insert(tasks, 0, 2);
        let (keys, now) = cx.changed_since(odd, seen);
        assert_eq!(keys, Some(vec![2]), "an edit that keeps the output out is no change");
        seen = now;

        // A rule reading it re-runs on a change and sees only that key.
        let since = std::rc::Rc::new(std::cell::Cell::new(seen));
        let s = since.clone();
        let last = cx.derive(move |cx| { let (keys, now) = cx.changed_since(odd, s.get()); s.set(now); keys });
        assert_eq!(cx[last], Some(vec![]));
        cx.insert(tasks, 0, 7);
        assert_eq!(cx[last], Some(vec![0]));
    });
}

/// An entry gets a graph node only when a rule reads it: inserting,
/// iterating, counting and reading outside a rule make none, and a rule
/// reading one key follows that key's writes from then on.
#[test]
fn an_entry_gets_a_node_when_a_rule_first_reads_it() {
    craft_reactive::root(|cx| {
        let keyed = cx.keyed::<u32, u64>();
        let before = cx.__node_count();
        for k in 0..1000 { cx.insert(keyed, k, k as u64); }
        let total = cx.derive(move |cx| cx.iter(keyed).map(|(_, v)| *v).sum::<u64>());
        assert_eq!(cx[total], 499_500);
        assert_eq!(cx.get(keyed, &7), Some(&7));
        assert_eq!(cx.__node_count() - before, 1, "the sum's own node, none per entry");
        let runs = std::rc::Rc::new(std::cell::Cell::new(0));
        let r = runs.clone();
        let seven = cx.derive(move |cx| { r.set(r.get() + 1); *cx.get(keyed, &7).unwrap() * 2 });
        assert_eq!((cx[seven], runs.get()), (14, 1));
        assert_eq!(cx.__node_count() - before, 3, "the reader and key 7's node");
        cx.insert(keyed, 8, 0);
        assert_eq!((cx[seven], runs.get()), (14, 1), "another key: not run");
        cx.insert(keyed, 7, 10);
        assert_eq!((cx[seven], runs.get()), (20, 2), "its key: run");
        assert_eq!(cx[total], 499_500 - 7 - 8 + 10);
    });
}
