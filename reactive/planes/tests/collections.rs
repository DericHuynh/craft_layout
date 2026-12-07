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
        assert_eq!(cx.iter(c).collect::<Vec<_>>(), vec![(&"b", &4), (&"a", &11), (&"c", &3)]);
    });
}

/// A rule reading a present key runs again when that entry changes or
/// goes, not for other entries; once it is missing, any write runs it.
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
        assert_eq!(runs.get(), 4, "missing: the whole collection is read");
        cx.insert(c, 1, 12);
        assert_eq!(cx[d], Some(12));
        assert_eq!(runs.get(), 5);
        cx.insert(c, 4, 40);
        assert_eq!(cx[d], Some(12));
        assert_eq!(runs.get(), 5, "present again: the entry alone");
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
        let s = c.iter().sum(cx);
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
        let s = c.iter().map(move |cx: &craft_planes::Cx, k: &u32, v: &u64| *k as u64 + v * cx[scale]).sum(cx);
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
        let s = c.iter().sum(cx);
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
