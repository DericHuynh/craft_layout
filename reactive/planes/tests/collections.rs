//! Families, collections, sums, state cells, `on_change`, transactions and
//! failures, case by case.

use std::cell::{Cell, RefCell};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::rc::Rc;

fn counter() -> (Rc<Cell<u32>>, Rc<Cell<u32>>) { let c = Rc::new(Cell::new(0)); (c.clone(), c) }

// ------------------------------------------------------------ families

/// A member is computed on its first read, once; it runs again only when
/// what it read changes, and each member alone.
#[test]
fn members_are_lazy_and_apart() {
    let (runs, r) = counter();
    craft_planes::root(|cx| {
        let (a, b) = (cx.input(1u64), cx.input(10u64));
        let fam = cx.family(move |cx, &k: &u32| { r.set(r.get() + 1); if k == 0 { cx[a] } else { cx[b] } });
        assert_eq!(runs.get(), 0);
        assert_eq!(*cx.at(fam, &0), 1);
        assert_eq!(*cx.at(fam, &0), 1);
        assert_eq!(runs.get(), 1);
        assert_eq!(*cx.at(fam, &1), 10);
        assert_eq!(runs.get(), 2);
        cx[a] = 2;
        assert_eq!(*cx.at(fam, &1), 10);
        assert_eq!(runs.get(), 2, "member 1 does not read a");
        assert_eq!(*cx.at(fam, &0), 2);
        assert_eq!(runs.get(), 3);
    });
}

/// A rule reading members runs again only for the members it read.
#[test]
fn a_rule_reads_some_members() {
    let (runs, r) = counter();
    craft_planes::root(|cx| {
        let inputs: Vec<_> = (0..4u64).map(|i| cx.input(i)).collect();
        let ins = inputs.clone();
        let fam = cx.family(move |cx, &k: &usize| cx[ins[k]] * 10);
        let d = cx.derive(move |cx| { r.set(r.get() + 1); *cx.at(fam, &1) + *cx.at(fam, &2) });
        assert_eq!(cx[d], 30);
        cx[inputs[0]] = 100;
        cx[inputs[3]] = 100;
        assert_eq!(cx[d], 30);
        assert_eq!(runs.get(), 1);
        cx[inputs[2]] = 5;
        assert_eq!(cx[d], 60);
        assert_eq!(runs.get(), 2);
    });
}

/// `depend_on` a family through a chain of rules: a member made deep in a
/// rule's reads is its own doing, a member made elsewhere is not.
#[test]
fn members_made_under_a_group_reader() {
    let (runs, r) = counter();
    craft_planes::root(|cx| {
        let n = cx.input(1u64);
        let fam = cx.family(|_, &k: &u64| k * 2);
        let inner = cx.derive(move |cx| (0..cx[n]).map(|k| *cx.at(fam, &k)).sum::<u64>());
        let d = cx.derive(move |cx| { r.set(r.get() + 1); cx.depend_on(fam); cx[inner] });
        assert_eq!(cx[d], 0);
        assert_eq!(runs.get(), 1);
        cx[n] = 3;
        assert_eq!(cx[d], 6);
        assert_eq!(runs.get(), 2, "inner changed; members 1 and 2 made under d's own read");
        assert_eq!(cx[d], 6);
        assert_eq!(runs.get(), 2);
        let _ = cx.at(fam, &7);
        assert_eq!(cx[d], 6);
        assert_eq!(runs.get(), 3, "member 7 made by another read");
    });
}

// ------------------------------------------------------------ collections

/// Insert, get, get_mut, remove; a key removed and inserted again takes
/// its slot back; iteration is in slot order (first insertion).
#[test]
fn collection_basics() {
    craft_planes::root(|cx| {
        let c = cx.keyed::<&'static str, u32>();
        assert_eq!(cx.get(c, &"a"), None);
        cx.insert(c, "b", 2);
        cx.insert(c, "a", 1);
        assert_eq!(cx.get(c, &"a"), Some(&1));
        *cx.get_mut(c, &"a").unwrap() += 10;
        assert_eq!(cx.get(c, &"a"), Some(&11));
        assert!(cx.get_mut(c, &"z").is_none());
        assert_eq!(cx.iter(c).collect::<Vec<_>>(), vec![(&"b", &2), (&"a", &11)]);
        assert_eq!(cx.remove(c, &"b"), Some(2));
        assert_eq!(cx.remove(c, &"b"), None);
        assert_eq!(cx.iter(c).count(), 1);
        cx.insert(c, "c", 3);
        cx.insert(c, "b", 4);
        assert_eq!(cx.iter(c).collect::<Vec<_>>(), vec![(&"c", &3), (&"a", &11), (&"b", &4)], "c took b's place");
        assert_eq!(cx.keys_in_order(c), ["a", "b", "c"]);
    });
}

/// A rule reading a key runs again when that entry changes, goes or comes,
/// not for other entries: a missing key read in a rule keeps a slot (no
/// value) the rule reads.
#[test]
fn a_key_read_present_then_missing() {
    let (runs, r) = counter();
    craft_planes::root(|cx| {
        let c = cx.keyed::<u32, u64>();
        cx.insert(c, 1, 10);
        let d = cx.derive(move |cx| { r.set(r.get() + 1); cx.get(c, &1).copied() });
        assert_eq!(cx[d], Some(10));
        cx.insert(c, 2, 20);
        assert_eq!(cx[d], Some(10));
        assert_eq!(runs.get(), 1, "another entry");
        *cx.get_mut(c, &1).unwrap() = 11;
        assert_eq!(cx[d], Some(11));
        assert_eq!(runs.get(), 2);
        cx.remove(c, &1);
        assert_eq!(cx[d], None);
        assert_eq!(runs.get(), 3);
        cx.insert(c, 3, 30);
        assert_eq!(cx[d], None);
        assert_eq!(runs.get(), 3, "missing: its own slot, not the collection");
        cx.insert(c, 1, 12);
        assert_eq!(cx[d], Some(12));
        assert_eq!(runs.get(), 4);
        cx.insert(c, 4, 40);
        assert_eq!(cx[d], Some(12));
        assert_eq!(runs.get(), 4, "present again: the entry alone");
        let e = cx.derive(move |cx| cx.get(c, &9).copied());
        assert_eq!(cx[e], None);
        cx.insert(c, 9, 90);
        assert_eq!(cx[e], Some(90), "a key never there arrives");
    });
}

/// A freed slot read again in a run is not reused by a later missing key
/// of the same run (the read is not subscribed until the run ends): the
/// first key keeps its slot, and its insert wakes the rule. (Found by
/// `tests/model.rs`, seed 8404.)
#[test]
fn a_freed_slot_read_again_in_a_run_is_kept() {
    craft_planes::root(|cx| {
        let c = cx.keyed::<u32, u64>();
        let (at, other) = (cx.input(11u32), cx.input(20u32));
        let d = cx.derive(move |cx| (cx.get(c, &cx[at]).copied(), cx.get(c, &cx[other]).copied()));
        assert_eq!(cx[d], (None, None));
        // Key 11's slot freed (now 12 is read).
        cx[at] = 12;
        assert_eq!(cx[d], (None, None));
        // 11 read again, then a key never read (21) in the same run.
        cx.transaction(|cx| { cx[at] = 11; cx[other] = 21; });
        assert_eq!(cx[d], (None, None));
        cx.insert(c, 11, 7);
        assert_eq!(cx[d], (Some(7), None), "key 11 kept its slot");
    });
}

/// A missing key's slot goes when nothing reads it: a rule asking for a
/// new missing key each run keeps two slots, not one per key, and a key
/// that arrives in a reused slot is found, its readers woken.
#[test]
fn slots_of_missing_keys_nothing_reads_are_reused() {
    craft_planes::root(|cx| {
        let c = cx.keyed::<u32, u64>();
        let at = cx.input(1000u32);
        let d = cx.derive(move |cx| cx.get(c, &cx[at]).copied());
        for k in 1000..1200 { cx[at] = k; assert_eq!(cx[d], None); }
        assert!(cx.__census().inputs <= 4, "slots: {}", cx.__census().inputs);
        // The key read now is still found (its slot kept).
        cx.insert(c, 1199, 7);
        assert_eq!(cx[d], Some(7));
        // Keys inserted take freed slots; every one is found.
        for k in 0..100u32 { cx.insert(c, k, k as u64); }
        for k in 0..100u32 { assert_eq!(cx.get(c, &k), Some(&(k as u64))); }
        for k in 1000..1199u32 { assert_eq!(cx.get(c, &k), None, "{k}"); }
        assert_eq!(cx.iter(c).count(), 101);
        // A rule reading a key that comes later is woken in its slot.
        cx[at] = 50_000;
        assert_eq!(cx[d], None);
        cx[at] = 50_001;
        assert_eq!(cx[d], None);
        cx.insert(c, 50_001, 1);
        assert_eq!(cx[d], Some(1));
    });
}

/// Iterating runs again on any insert, write or removal.
#[test]
fn iterating_reads_every_write() {
    let (runs, r) = counter();
    craft_planes::root(|cx| {
        let c = cx.keyed::<u32, u64>();
        let d = cx.derive(move |cx| { r.set(r.get() + 1); cx.iter(c).map(|(_, v)| *v).max() });
        assert_eq!(cx[d], None);
        cx.insert(c, 1, 5);
        assert_eq!(cx[d], Some(5));
        cx.insert(c, 2, 3);
        assert_eq!(cx[d], Some(5));
        *cx.get_mut(c, &1).unwrap() = 1;
        assert_eq!(cx[d], Some(3));
        cx.remove(c, &2);
        assert_eq!(cx[d], Some(1));
        assert_eq!(runs.get(), 5);
    });
}

/// Two collections of the same types are apart.
#[test]
fn collections_of_one_type_are_apart() {
    let (runs, r) = counter();
    craft_planes::root(|cx| {
        let (a, b) = (cx.keyed::<u32, u64>(), cx.keyed::<u32, u64>());
        let d = cx.derive(move |cx| { r.set(r.get() + 1); cx.iter(a).count() });
        assert_eq!(cx[d], 0);
        cx.insert(b, 1, 1);
        assert_eq!(cx[d], 0);
        assert_eq!(runs.get(), 1);
        assert_eq!(cx.get(a, &1), None);
    });
}

// ------------------------------------------------------------ sums

/// A sum follows inserts, writes (several before a read: the first old
/// value counts) and removals, and a reinserted key.
#[test]
fn a_sum_follows_every_write() {
    craft_planes::root(|cx| {
        let c = cx.keyed::<u32, i64>();
        let s = c.incremental().sum(cx);
        assert_eq!(cx[s], 0);
        cx.insert(c, 1, 5);
        cx.insert(c, 2, 7);
        assert_eq!(cx[s], 12);
        *cx.get_mut(c, &1).unwrap() = 1;
        *cx.get_mut(c, &1).unwrap() = 2;
        cx.insert(c, 1, 3);
        assert_eq!(cx[s], 10);
        cx.remove(c, &2);
        assert_eq!(cx[s], 3);
        cx.insert(c, 2, -3);
        assert_eq!(cx[s], 0);
        cx.remove(c, &1);
        cx.remove(c, &2);
        assert_eq!(cx[s], 0);
    });
}

/// A mapped sum whose map reads a cell: the cell's change folds again.
#[test]
fn a_mapped_sum_reading_a_cell() {
    craft_planes::root(|cx| {
        let c = cx.keyed::<u32, u64>();
        let scale = cx.input(1u64);
        let s = c.incremental().map(move |cx: &craft_planes::Cx, k: &u32, v: &u64| *k as u64 + v * cx[scale]).sum(cx);
        cx.insert(c, 1, 10);
        cx.insert(c, 2, 20);
        assert_eq!(cx[s], 33);
        cx[scale] = 2;
        assert_eq!(cx[s], 63);
        cx.insert(c, 3, 1);
        assert_eq!(cx[s], 68);
        cx[scale] = 0;
        cx.remove(c, &1);
        assert_eq!(cx[s], 5);
    });
}

/// A rule reading a sum runs only when the total changes.
#[test]
fn a_sums_readers_run_on_total_changes() {
    let (runs, r) = counter();
    craft_planes::root(|cx| {
        let c = cx.keyed::<u32, u64>();
        let s = c.incremental().sum(cx);
        let d = cx.derive(move |cx| { r.set(r.get() + 1); cx[s] });
        cx.insert(c, 1, 2);
        cx.insert(c, 2, 3);
        assert_eq!(cx[d], 5);
        assert_eq!(runs.get(), 1);
        cx.insert(c, 1, 3);
        cx.insert(c, 2, 2);
        assert_eq!(cx[d], 5);
        assert_eq!(runs.get(), 1, "the same total");
    });
}

// ------------------------------------------------------------ cells

/// `set` compares: an equal value changes nothing; `cx[h] = v` always
/// changes.
#[test]
fn set_compares_assign_does_not() {
    let (runs, r) = counter();
    craft_planes::root(|cx| {
        let a = cx.input(1u64);
        let d = cx.derive(move |cx| { r.set(r.get() + 1); cx[a] });
        let _ = cx[d];
        cx.set(a, 1);
        let _ = cx[d];
        assert_eq!(runs.get(), 1);
        cx[a] = 1;
        let _ = cx[d];
        assert_eq!(runs.get(), 2);
    });
}

/// A state cell starts at its default; `set` writes it.
#[test]
fn state_cells() {
    craft_planes::root(|cx| {
        let s = cx.state::<String>();
        let d = cx.derive(move |cx| cx[s].len());
        assert_eq!(cx[d], 0);
        cx.set(s, "four".to_string());
        assert_eq!(cx[d], 4);
        cx.set(s, "four!".to_string());
        assert_eq!(cx[d], 5);
        cx.set(s, String::new());
        assert_eq!(cx[d], 0);
    });
}

/// A derived cell's readers run only when its value changes.
#[test]
fn equal_values_stop_propagation() {
    let (runs, r) = counter();
    craft_planes::root(|cx| {
        let a = cx.input(4u64);
        let even = cx.derive(move |cx| cx[a] % 2 == 0);
        let d = cx.derive(move |cx| { r.set(r.get() + 1); cx[even] });
        assert!(cx[d]);
        for v in [6, 8, 10] { cx[a] = v; assert!(cx[d]); }
        assert_eq!(runs.get(), 1);
        cx[a] = 3;
        assert!(!cx[d]);
        assert_eq!(runs.get(), 2);
    });
}

// ------------------------------------------------------------ on_change, transactions

/// `on_change` calls back when a cell's value changes, once per flush.
#[test]
fn on_change_once_per_change() {
    let (calls, c) = counter();
    craft_planes::root(|cx| {
        let a = cx.input(1u64);
        let half = cx.derive(move |cx| cx[a] / 2);
        cx.on_change(half, move |_| c.set(c.get() + 1));
        cx.flush();
        let first = calls.get();
        cx[a] = 2;
        cx.flush();
        assert_eq!(calls.get(), first + 1);
        cx[a] = 3;
        cx.flush();
        assert_eq!(calls.get(), first + 1, "3 / 2 == 2 / 2");
        cx.transaction(|cx| { cx[a] = 10; cx[a] = 11; });
        assert_eq!(calls.get(), first + 2, "one call for the transaction");
    });
}

/// An effect delivers each settled value once; a transaction's
/// intermediate values are not seen.
#[test]
fn effects_see_settled_values() {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let s2 = seen.clone();
    craft_planes::root(|cx| {
        let (a, b) = (cx.input(1u64), cx.input(1u64));
        let sum = cx.derive(move |cx| cx[a] + cx[b]);
        cx.effect(move |cx| cx[sum], move |_, v| s2.borrow_mut().push(v));
        cx.flush();
        cx.transaction(|cx| { cx[a] = 5; cx[b] = 5; cx[a] = 2; });
        cx.transaction(|cx| { cx[a] = 3; cx[b] = 4; });
        cx.flush();
    });
    assert_eq!(*seen.borrow(), vec![2, 7]);
}

// ------------------------------------------------------------ failures

/// A rule that panics leaves the graph sound: the panic reaches the
/// reader, and the rule runs again on the next read.
#[test]
fn a_panicking_rule_runs_again() {
    craft_planes::root(|cx| {
        let a = cx.input(0u64);
        let d = cx.derive(move |cx| { let v = cx[a]; assert!(v != 1, "one"); v * 2 });
        assert_eq!(cx[d], 0);
        cx[a] = 1;
        assert!(catch_unwind(AssertUnwindSafe(|| cx[d])).is_err());
        cx[a] = 2;
        assert_eq!(cx[d], 4);
    });
}

/// A panic deep in a chain of rules, caught outside: the chain and
/// unrelated cells read soundly afterwards, before and after the fix.
#[test]
fn a_panic_deep_in_a_chain() {
    craft_planes::root(|cx| {
        let a = cx.input(0u64);
        let other = cx.input(5u64);
        let inner = cx.derive(move |cx| { let v = cx[a]; assert!(v != 1, "inner"); v + 1 });
        let mid = cx.derive(move |cx| cx[inner] * 10);
        let outer = cx.derive(move |cx| cx[mid] + cx[other]);
        let unrelated = cx.derive(move |cx| cx[other] * 2);
        assert_eq!(cx[outer], 15);
        cx[a] = 1;
        assert!(catch_unwind(AssertUnwindSafe(|| cx[outer])).is_err());
        assert_eq!(cx[unrelated], 10, "read outside any rule: no stale frame");
        assert!(catch_unwind(AssertUnwindSafe(|| cx[mid])).is_err(), "still panics, no false cycle");
        cx[a] = 2;
        assert_eq!(cx[outer], 35);
        cx[other] = 1;
        assert_eq!(cx[outer], 31);
        assert_eq!(cx[unrelated], 2);
    });
}

/// An effect whose compute panics in `flush`: caught, fixed, flushed
/// again, it delivers.
#[test]
fn an_effect_panics_in_flush() {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let s2 = seen.clone();
    craft_planes::root(|cx| {
        let a = cx.input(0u64);
        cx.effect(move |cx| { let v = cx[a]; assert!(v != 1, "effect"); v }, move |_, v| s2.borrow_mut().push(v));
        cx.flush();
        cx.set(a, 1);
        assert!(catch_unwind(AssertUnwindSafe(|| cx.flush())).is_err());
        cx.set(a, 2);
        cx.flush();
    });
    assert_eq!(*seen.borrow(), vec![0, 2]);
}

// ------------------------------------------------------------ maps

/// A map's member is computed when read, once, and again only when its
/// entry is written or a cell it read changes; one entry's write runs
/// that member alone.
#[test]
fn a_map_runs_per_entry() {
    let (runs, r) = counter();
    craft_planes::root(|cx| {
        let c = cx.keyed::<u32, u64>();
        cx.insert(c, 1, 10);
        cx.insert(c, 2, 20);
        let m = cx.map(c, move |_, k: &u32, v: &u64| { r.set(r.get() + 1); v + *k as u64 });
        assert_eq!(runs.get(), 0);
        assert_eq!(cx.map_get(m, &1), Some(&11));
        assert_eq!(cx.map_get(m, &2), Some(&22));
        assert_eq!(cx.map_get(m, &1), Some(&11));
        assert_eq!(runs.get(), 2);
        *cx.get_mut(c, &2).unwrap() = 30;
        assert_eq!(cx.map_get(m, &1), Some(&11));
        assert_eq!(runs.get(), 2, "entry 1 untouched");
        assert_eq!(cx.map_get(m, &2), Some(&32));
        assert_eq!(runs.get(), 3);
        assert_eq!(cx.map_get(m, &3), None);
    });
}

/// A map over a map: member `k` reads the source's member `k`, so a write
/// to entry `k` runs both members `k` alone; entries that come and go
/// come and go in both.
#[test]
fn a_map_over_a_map() {
    let (runs, r) = counter();
    craft_planes::root(|cx| {
        let c = cx.keyed::<u32, u64>();
        let scale = cx.input(10u64);
        cx.insert(c, 1, 1);
        cx.insert(c, 2, 2);
        let a = cx.map(c, move |cx, _: &u32, v: &u64| v * cx[scale]);
        let b = cx.map(a, move |_, k: &u32, w: &u64| { r.set(r.get() + 1); w + *k as u64 });
        let total = cx.derive(move |cx| cx.map_iter(b).map(|(_, v)| *v).sum::<u64>());
        assert_eq!(cx[total], 11 + 22);
        assert_eq!(runs.get(), 2);
        *cx.get_mut(c, &2).unwrap() = 3;
        assert_eq!(cx.map_get(b, &2), Some(&32));
        assert_eq!(cx[total], 11 + 32);
        assert_eq!(runs.get(), 3, "member 2 alone");
        cx[scale] = 100;
        assert_eq!(cx[total], 101 + 302);
        cx.insert(c, 3, 1);
        cx.remove(c, &1);
        assert_eq!(cx.map_get(b, &1), None);
        assert_eq!(cx.map_get(b, &3), Some(&103));
        assert_eq!(cx[total], 302 + 103);
    });
}

/// A map over a projection: a member reads the producer first, so a rule
/// reading it sees entries the producer writes (and removes) when the
/// projection's own source changes.
#[test]
fn a_map_over_a_projection() {
    craft_planes::root(|cx| {
        let c = cx.keyed::<u32, u64>();
        let floor = cx.input(2u64);
        for k in 0..5 { cx.insert(c, k, k as u64); }
        let big = c.incremental().filter(move |cx: &craft_planes::Cx, _: &u32, v: &u64| *v >= cx[floor]).collect(cx);
        let doubled = cx.map(big, |_, _: &u32, v: &u64| v * 2);
        let one = cx.derive(move |cx| cx.map_get(doubled, &3).copied());
        let all = cx.derive(move |cx| cx.map_iter(doubled).map(|(k, v)| (*k, *v)).collect::<Vec<_>>());
        assert_eq!(cx[one], Some(6));
        assert_eq!(cx[all], [(2, 4), (3, 6), (4, 8)]);
        cx[floor] = 4;
        assert_eq!(cx[one], None, "entry 3 left the projection");
        assert_eq!(cx[all], [(4, 8)]);
        *cx.get_mut(c, &3).unwrap() = 9;
        assert_eq!(cx[one], Some(18));
        assert_eq!(cx.map_get(doubled, &3), Some(&18), "read at the top");
    });
}

/// A map over a family is a family: member `k` reads the source's `k`.
#[test]
fn a_map_over_a_family() {
    let (runs, r) = counter();
    craft_planes::root(|cx| {
        let a = cx.input(1u64);
        let f = cx.family(move |cx, k: &u32| cx[a] * *k as u64);
        let g = cx.map(f, move |_, _: &u32, v: &u64| { r.set(r.get() + 1); v + 1 });
        assert_eq!((*cx.at(g, &2), *cx.at(g, &3)), (3, 4));
        cx[a] = 2;
        assert_eq!(*cx.at(g, &2), 5);
        assert_eq!(runs.get(), 3);
        cx.set(a, 2);
        assert_eq!(*cx.at(g, &3), 7);
        assert_eq!(runs.get(), 4);
    });
}

/// A fold over a map (FAMILIES.md step D): kept by differences of the
/// members whose values changed. A cell one member reads changes: that
/// member runs, the others do not, and the sum moves by its difference.
#[test]
fn a_fold_over_a_map_by_differences() {
    let (runs, r) = counter();
    craft_planes::root(|cx| {
        let c = cx.keyed::<u32, u64>();
        let weights: Vec<_> = (0..4).map(|i| cx.input(i as u64 + 1)).collect();
        for k in 0..4u32 { cx.insert(c, k, 10); }
        let w = weights.clone();
        let m = cx.map(c, move |cx, k: &u32, v: &u64| { r.set(r.get() + 1); v * cx[w[*k as usize % 4]] });
        let total = m.incremental().sum(cx);
        let most = m.incremental().max(cx);
        let n = m.incremental().count(cx);
        assert_eq!((cx[total], cx[most], cx[n]), (100, Some((3, 40)), 4));
        assert_eq!(runs.get(), 4);
        cx[weights[1]] = 7;
        assert_eq!(cx[total], 100 - 20 + 70);
        assert_eq!(runs.get(), 5, "the member reading weight 1 alone");
        assert_eq!(cx[most], Some((1, 70)));
        // Entries come and go.
        // Key 9 reads weight 1 (9 % 4): 1 * 7.
        cx.insert(c, 9, 1);
        assert_eq!((cx[total], cx[n]), (157, 5));
        cx.remove(c, &1);
        assert_eq!((cx[total], cx[most], cx[n]), (87, Some((3, 40)), 4));
        *cx.get_mut(c, &0).unwrap() = 50;
        assert_eq!((cx[total], cx[most]), (127, Some((0, 50))));
        cx.insert(c, 1, 1);
        assert_eq!(cx[total], 134);
        let folded = m.incremental().fold(cx, 0, |a, b| a + b);
        assert_eq!(cx[folded], 134);
    });
}

/// A fold over a map over a projection: the producer's writes reach it.
#[test]
fn a_fold_over_a_projected_map() {
    craft_planes::root(|cx| {
        let c = cx.keyed::<u32, u64>();
        let floor = cx.input(2u64);
        for k in 0..5 { cx.insert(c, k, k as u64); }
        let big = c.incremental().filter(move |cx: &craft_planes::Cx, _: &u32, v: &u64| *v >= cx[floor]).collect(cx);
        let doubled = cx.map(big, |_, _: &u32, v: &u64| v * 2);
        let total = doubled.incremental().sum(cx);
        assert_eq!(cx[total], 4 + 6 + 8);
        cx[floor] = 4;
        assert_eq!(cx[total], 8);
        cx[floor] = 0;
        assert_eq!(cx[total], 2 * (1 + 2 + 3 + 4));
        cx.insert(c, 7, 7);
        assert_eq!(cx[total], 2 * (1 + 2 + 3 + 4 + 7));
    });
}

/// A rule reading one entry of a map runs again only when that member's
/// value changes.
#[test]
fn a_rule_reading_one_member() {
    let (runs, r) = counter();
    craft_planes::root(|cx| {
        let c = cx.keyed::<u32, u64>();
        cx.insert(c, 1, 4);
        cx.insert(c, 2, 5);
        let m = cx.map(c, |_, _: &u32, v: &u64| v / 2);
        let d = cx.derive(move |cx| { r.set(r.get() + 1); cx.map_get(m, &1).copied() });
        assert_eq!(cx[d], Some(2));
        cx.insert(c, 2, 50);
        cx.insert(c, 3, 1);
        assert_eq!(cx[d], Some(2));
        assert_eq!(runs.get(), 1, "other entries");
        cx.insert(c, 1, 5);
        assert_eq!(cx[d], Some(2));
        assert_eq!(runs.get(), 1, "5 / 2 == 4 / 2");
        cx.insert(c, 1, 6);
        assert_eq!(cx[d], Some(3));
        assert_eq!(runs.get(), 2);
        cx.remove(c, &1);
        assert_eq!(cx[d], None);
        cx.insert(c, 1, 8);
        assert_eq!(cx[d], Some(4));
    });
}

/// A map's members read cells: a cell's change reruns them, iteration sees
/// entries come and go.
#[test]
fn a_map_reading_a_cell_iterated() {
    craft_planes::root(|cx| {
        let c = cx.keyed::<&'static str, u64>();
        let scale = cx.input(1u64);
        let m = cx.map(c, move |cx, _: &&str, v: &u64| v * cx[scale]);
        let total = cx.derive(move |cx| cx.map_iter(m).map(|(_, v)| *v).sum::<u64>());
        assert_eq!(cx[total], 0);
        cx.insert(c, "a", 1);
        cx.insert(c, "b", 2);
        assert_eq!(cx[total], 3);
        cx[scale] = 10;
        assert_eq!(cx[total], 30);
        cx.remove(c, &"a");
        assert_eq!(cx[total], 20);
        assert_eq!(cx.map_iter(m).map(|(k, v)| (*k, *v)).collect::<Vec<_>>(), vec![("b", 20)]);
        cx.insert(c, "a", 3);
        // Slot order: "a" takes its slot back (first inserted).
        assert_eq!(cx.map_iter(m).map(|(k, v)| (*k, *v)).collect::<Vec<_>>(), vec![("a", 30), ("b", 20)]);
    });
}

/// `depend_on` a map: entries coming, going, or a member's value moving
/// rerun the rule; a member recomputing to the same value does not.
#[test]
fn depend_on_a_map() {
    let (runs, r) = counter();
    craft_planes::root(|cx| {
        let c = cx.keyed::<u32, u64>();
        let m = cx.map(c, |_, _: &u32, v: &u64| v % 2);
        let d = cx.derive(move |cx| { r.set(r.get() + 1); cx.depend_on(m); 0u8 });
        let _ = cx[d];
        cx.insert(c, 1, 1);
        let _ = cx[d];
        assert_eq!(runs.get(), 2, "an entry came");
        cx.remove(c, &1);
        let _ = cx[d];
        assert_eq!(runs.get(), 3, "it went");
    });
}

/// Maps settle on `settle`'s threads.
#[test]
fn maps_settle() {
    craft_planes::root_shared(|cx| {
        let c = cx.keyed::<u32, u64>();
        for k in 0..300 { cx.insert(c, k, k as u64); }
        let scale = cx.input(1u64);
        let m = cx.map(c, move |cx: &craft_planes::Cx<craft_planes::Shared>, _: &u32, v: &u64| v * cx[scale]);
        let cells: Vec<_> = (0..300u32).map(|k| cx.derive(move |cx| cx.map_get(m, &k).copied())).collect();
        cx.__settle_with(4, 0);
        for (k, &d) in cells.iter().enumerate() { assert_eq!(cx[d], Some(k as u64)); }
        cx[scale] = 3;
        cx.__settle_with(4, 0);
        for (k, &d) in cells.iter().enumerate() { assert_eq!(cx[d], Some(3 * k as u64)); }
    });
}

// ------------------------------------------------------------ recursive families

/// An attribute over a tree: each node's depth is its parent's plus one.
/// Moving a subtree updates only the depths below it.
#[test]
fn a_recursive_family_defines_attributes_over_a_tree() {
    let (runs, r) = counter();
    craft_planes::root(|cx| {
        let parent = cx.keyed::<u32, Option<u32>>();
        for (n, p) in [(1, None), (2, Some(1)), (3, Some(2)), (4, Some(2)), (5, Some(1))] { cx.insert(parent, n, p); }
        let depth = cx.recursive_family(move |cx, depth, n: &u32| {
            r.set(r.get() + 1);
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
    craft_planes::root(|cx| {
        let parent = cx.keyed::<u32, u32>();
        cx.insert(parent, 1, 2);
        cx.insert(parent, 2, 1);
        let depth = cx.recursive_family(move |cx, depth, n: &u32| cx.at(depth, &cx.get(parent, n).copied().unwrap()) + 1);
        let _ = cx.at(depth, &1);
    });
}

/// A member whose first run panicked (a cycle) runs again once the cycle
/// is gone.
#[test]
fn a_member_whose_creation_panicked_is_created_again() {
    craft_planes::root(|cx| {
        let links = cx.keyed::<u32, Option<u32>>();
        cx.insert(links, 0, Some(1));
        cx.insert(links, 1, Some(0));
        let depth = cx.recursive_family(move |cx, this, &k: &u32| match cx.get(links, &k).copied().flatten() {
            Some(j) => cx.at(this, &j) + 1,
            None => 0u32,
        });
        assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| *cx.at(depth, &0))).is_err(), "0 -> 1 -> 0 is a cycle");
        cx.insert(links, 1, None);
        assert_eq!(*cx.at(depth, &0), 1, "the cycle is gone");
        assert_eq!(*cx.at(depth, &1), 0);
    });
}

/// Random links (chains and cycles): each key's sum along its chain, or
/// none for a cycle, against a walk.
#[test]
fn recursive_sums_along_random_links() {
    use std::panic::{catch_unwind, AssertUnwindSafe};
    let mut x = 0x2545f4914f6cdd1du64;
    let mut below = move |n: u64| { x ^= x << 13; x ^= x >> 7; x ^= x << 17; x % n };
    for seed in 0..60 {
        let n = 2 + below(8) as usize;
        let base: Vec<i64> = (0..n).map(|_| below(20) as i64).collect();
        let mut next: Vec<Option<usize>> = (0..n).map(|_| if below(10) < 6 { Some(below(n as u64) as usize) } else { None }).collect();
        let reference = |next: &[Option<usize>], k: usize| -> Option<i64> {
            let (mut seen, mut at, mut sum) = (vec![false; next.len()], k, 0);
            loop {
                if seen[at] { return None; }
                seen[at] = true;
                sum += base[at];
                match next[at] { Some(j) => at = j, None => return Some(sum) }
            }
        };
        craft_planes::root(|cx| {
            let links = cx.keyed::<usize, Option<usize>>();
            for (k, &l) in next.iter().enumerate() { cx.insert(links, k, l); }
            let b = base.clone();
            let sums = cx.recursive_family(move |cx, this, &k: &usize| -> Option<i64> {
                match cx.get(links, &k).copied().flatten() { Some(j) => cx.at(this, &j).map(|s| s + b[k]), None => Some(b[k]) }
            });
            for _ in 0..60 {
                if below(10) < 3 {
                    let k = below(n as u64) as usize;
                    let l = if below(10) < 6 { Some(below(n as u64) as usize) } else { None };
                    cx.insert(links, k, l);
                    next[k] = l;
                } else {
                    let k = below(n as u64) as usize;
                    let got = catch_unwind(AssertUnwindSafe(|| *cx.at(sums, &k))).ok().flatten();
                    assert_eq!(got, reference(&next, k), "seed {seed}: key {k}, links {next:?}");
                }
            }
        });
    }
}

/// A scope's recursive family goes with it.
#[test]
fn a_scoped_recursive_family_goes_with_its_scope() {
    craft_planes::root(|cx| {
        for round in 0..50u32 {
            let (child, d) = cx.scope(|cx| {
                let depth = cx.recursive_family(|cx, this, k: &u32| if *k == 0 { 0u32 } else { cx.at(this, &(k - 1)) + 1 });
                *cx.at(depth, &(round % 7))
            });
            assert_eq!(d, round % 7);
            cx.dispose(child);
        }
    });
}

/// Reading a collection's keys or length reads its members: an entry
/// arriving or going runs the rule again, an edit to one does not (a
/// list of ids stays put while a note is typed in).
#[test]
fn keys_and_len_follow_members_not_values() {
    let (runs, r) = counter();
    craft_planes::root(|cx| {
        let c = cx.keyed::<u32, String>();
        cx.insert(c, 1, "a".into());
        cx.insert(c, 2, "b".into());
        let keys = cx.derive(move |cx| { r.set(r.get() + 1); (cx.keys(c).copied().collect::<Vec<_>>(), cx.len(c)) });
        assert_eq!(cx[keys], (vec![1, 2], 2));
        assert_eq!(runs.get(), 1);
        // An edit: no run.
        cx.insert(c, 1, "edited".into());
        cx.get_mut(c, &2).unwrap().push('!');
        assert_eq!(cx[keys], (vec![1, 2], 2));
        assert_eq!(runs.get(), 1, "an edit leaves the keys");
        // An arrival and a removal: a run each.
        cx.insert(c, 3, "c".into());
        assert_eq!(cx[keys], (vec![1, 2, 3], 3));
        assert_eq!(runs.get(), 2);
        cx.remove(c, &1);
        assert_eq!(cx[keys], (vec![2, 3], 2));
        assert_eq!(runs.get(), 3);
        // Back in its old slot.
        cx.insert(c, 1, "again".into());
        assert_eq!(cx[keys].1, 3);
        assert_eq!(runs.get(), 4);
    });
}

/// A source whose values live outside the graph: rules read its keys (no
/// value: each takes a member), and `touch` wakes the readers of the keys
/// it names alone.
#[test]
fn touched_keys_wake_their_readers() {
    let (runs, r) = counter();
    craft_planes::root(|cx| {
        let src: craft_planes::Keyed<u32, ()> = cx.keyed_dense(|&k| k);
        let outside = Rc::new(Cell::new(1u32));
        let o = outside.clone();
        let rule = cx.derive(move |cx| { r.set(r.get() + 1); let _ = cx.get(src, &5); let _ = cx.get(src, &7); o.get() });
        assert_eq!(cx[rule], 1);
        assert_eq!(runs.get(), 1);
        outside.set(2);
        cx.touch(src, [6u32, 100]);
        assert_eq!(cx[rule], 1, "keys it did not read: not run");
        assert_eq!(runs.get(), 1);
        cx.touch(src, [7u32]);
        assert_eq!(cx[rule], 2);
        assert_eq!(runs.get(), 2);
    });
}

/// A collect whose stages read a cell per entry (a join): a change to one
/// such cell runs that entry's stages alone; a cell every entry reads
/// runs them all; the entries read stay right through both.
#[test]
fn a_collect_runs_only_the_entries_that_read_a_changed_cell() {
    let (runs, r) = counter();
    craft_planes::root(|cx| {
        let c = cx.keyed::<u32, u64>();
        let n = 40u32;
        let weights: Vec<_> = (0..n).map(|i| cx.input(i as u64)).collect();
        let floor = cx.input(0u64);
        for k in 0..n { cx.insert(c, k, 1); }
        let w = weights.clone();
        let p = c.incremental().filter_map(move |cx: &craft_planes::Cx, k: &u32, v: &u64| {
            r.set(r.get() + 1);
            let x = v * cx[w[*k as usize]];
            (x >= cx[floor]).then_some(x)
        }).collect(cx);
        let three = cx.derive(move |cx| cx.get(p, &3).copied());
        let len = cx.derive(move |cx| cx.len(p));
        assert_eq!((cx[three], cx[len]), (Some(3), 40));
        assert_eq!(runs.get(), n);
        cx[weights[3]] = 30;
        assert_eq!(cx[three], Some(30));
        assert_eq!(runs.get(), n + 1, "the one entry that read it");
        cx[weights[7]] = 70;
        cx[weights[9]] = 90;
        assert_eq!(cx[len], 40);
        assert_eq!(runs.get(), n + 3);
        cx[floor] = 31;
        assert_eq!((cx[three], cx[len]), (None, 9 + 2), "read by all: all again");
        assert_eq!(runs.get(), 2 * n + 3);
        // Moved by the full run, entry 3 still answers to its own cell.
        cx[weights[3]] = 40;
        assert_eq!((cx[three], cx[len]), (Some(40), 12));
        assert_eq!(runs.get(), 2 * n + 4);
        // An entry rewritten reads again what it reads now.
        *cx.get_mut(c, &5).unwrap() = 10;
        assert_eq!(cx[len], 13);
        cx[weights[5]] = 6;
        assert_eq!(cx[len], 13);
        assert_eq!(cx.get(p, &5).copied(), Some(60));
        assert_eq!(runs.get(), 2 * n + 6);
    });
}
