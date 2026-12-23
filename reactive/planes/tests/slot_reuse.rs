//! A removed key's slot goes to another key: a collection takes room for
//! the entries it has at once, not for every key it ever held. Whatever
//! folds, maps, reads or logs the collection must never take the new
//! entry for the old.
use craft_planes::{Cx, Derived, Keyed, root};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

struct Counting;
thread_local!(static LIVE: Cell<isize> = const { Cell::new(0) });
fn grew(by: isize) { let _ = LIVE.try_with(|l| l.set(l.get() + by)); }
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 { grew(l.size() as isize); unsafe { System.alloc(l) } }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) { grew(-(l.size() as isize)); unsafe { System.dealloc(p, l) } }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 { grew(n as isize - l.size() as isize); unsafe { System.realloc(p, l, n) } }
}
#[global_allocator]
static ALLOC: Counting = Counting;

/// The bytes `rounds` of `step` leave behind, after as many to warm up.
fn growth(cx: &mut Cx, rounds: u64, mut step: impl FnMut(&mut Cx, u64)) -> isize {
    for i in 0..rounds { step(cx, i); }
    let before = LIVE.get();
    for i in rounds..2 * rounds { step(cx, i); }
    LIVE.get() - before
}

/// Keys come and go, ten there at once.
fn turn(cx: &mut Cx, c: Keyed<u64, u64>, i: u64) {
    cx.insert(c, i, i);
    if i >= 10 { cx.remove(c, &(i - 10)); }
}

const N: u64 = 20_000;
/// Far under a byte a key.
const LITTLE: isize = 8 << 10;

#[test]
fn a_collection_alone() {
    root(|cx| {
        let c = cx.keyed();
        let grew = growth(cx, N, |cx, i| turn(cx, c, i));
        assert!(grew < LITTLE, "{grew} bytes for {N} keys");
    });
}

#[test]
fn under_sinks_read_each_time() {
    root(|cx| {
        let c = cx.keyed();
        let sum = c.incremental_iter().sum(cx);
        let all = c.incremental_iter().sort_by_key(|_, k, _| *k).collect(cx);
        let map = cx.map(c, |_, _, v| v * 2);
        let over = cx.map(map, |_, _, v| v + 1);
        let doubled = over.incremental_iter().sum(cx);
        let most = map.incremental_iter().max(cx);
        let grew = growth(cx, N / 4, |cx, i| {
            turn(cx, c, i);
            let n = 10.min(i + 1);
            assert_eq!(cx[sum], (i + 1 - n..=i).sum::<u64>());
            assert_eq!(cx[doubled], 2 * cx[sum] + n);
            assert_eq!(cx[most], Some((i, 2 * i)));
            assert_eq!(cx[all].len() as u64, n);
        });
        assert!(grew < LITTLE, "{grew} bytes for {} keys", N / 4);
    });
}

/// Sinks nobody reads owe what they folded: past a limit they start over.
#[test]
fn under_sinks_read_once() {
    root(|cx| {
        let c = cx.keyed();
        for i in 0..10 { cx.insert(c, 1 << 40 | i, 1); }
        let sum = c.incremental_iter().sum(cx);
        let all = c.incremental_iter().collect(cx);
        let map = cx.map(c, |_, _, v| v * 2);
        let doubled = map.incremental_iter().sum(cx);
        assert_eq!((cx[sum], cx[doubled], cx.iter(all).count()), (10, 20, 10));
        let grew = growth(cx, N, |cx, i| turn(cx, c, i));
        assert!(grew < 4 * LITTLE, "{grew} bytes for {N} keys");
        let left: u64 = cx.iter(c).map(|(_, v)| v).sum();
        assert_eq!((cx[sum], cx[doubled], cx.iter(all).count()), (left, 2 * left, 20));
    });
}

/// A projection's entries come and go while it is pulled by the sink over
/// it: that sink's own run, under way, keeps no slot it owes nothing for.
#[test]
fn under_each_sink_of_a_projection() {
    type Read = Box<dyn Fn(&Cx) -> u64>;
    type Make = fn(&mut Cx, craft_planes::Projection<u64, u64>) -> Read;
    let sinks: [(&str, Make); 7] = [
        ("count", |cx, p| { let n = p.incremental_iter().count(cx); Box::new(move |cx| cx[n] as u64) }),
        ("sum", |cx, p| { let n = p.incremental_iter().sum(cx); Box::new(move |cx| cx[n]) }),
        ("max", |cx, p| { let n = p.incremental_iter().max(cx); Box::new(move |cx| cx[n].map_or(0, |m| m.1)) }),
        ("collect", |cx, p| { let q = p.incremental_iter().map(|_, _, v| v + 1).collect(cx); Box::new(move |cx| cx.len(q) as u64) }),
        ("sorted", |cx, p| { let q = p.incremental_iter().sort_by_key(|_, _, v| *v).take(3).collect(cx); Box::new(move |cx| cx[q].len() as u64) }),
        ("map, sum", |cx, p| { let m = cx.map(p, |_, _, v| v + 1); let n = m.incremental_iter().sum(cx); Box::new(move |cx| cx[n]) }),
        ("map of a map, max", |cx, p| { let m = cx.map(p, |_, _, v| v + 1); let m = cx.map(m, |_, _, v| v + 1); let n = m.incremental_iter().max(cx); Box::new(move |cx| cx[n].map_or(0, |m| m.1)) }),
    ];
    let mut grown = vec![];
    for (name, make) in sinks {
        root(|cx| {
            let c = cx.keyed();
            let even = c.incremental_iter().filter(|_, _, v| v % 2 == 0).collect(cx);
            let read = make(cx, even);
            let grew = growth(cx, N / 4, |cx, i| { turn(cx, c, i); read(cx); });
            if grew >= LITTLE { grown.push((name, grew)); }
        });
    }
    assert!(grown.is_empty(), "bytes for {} keys: {grown:?}", N / 4);
}

/// The slot a key leaves goes to another in the very write that empties
/// it: a fold over the projection, pulling it, has the old one yet to take
/// off, by its key. (One fold at a time: another keeps the slot for both.)
#[test]
fn a_projections_slot_changes_keys_under_a_fold() {
    use rand::{Rng, SeedableRng, rngs::StdRng};
    type Read = Box<dyn Fn(&Cx) -> Option<(u64, u64)>>;
    type Make = fn(&mut Cx, craft_planes::Projection<u64, u64>) -> Read;
    let folds: [(&str, Make); 3] = [
        ("max", |cx, p| { let m = p.incremental_iter().max(cx); Box::new(move |cx| cx[m]) }),
        ("map, max", |cx, p| { let m = cx.map(p, |_, _, v| *v); let m = m.incremental_iter().max(cx); Box::new(move |cx| cx[m]) }),
        ("sorted", |cx, p| { let t = p.incremental_iter().sort_by_key(|_, k, v| std::cmp::Reverse((*v, *k))).take(1).collect(cx); Box::new(move |cx| cx[t].first().copied()) }),
    ];
    for (name, make) in folds {
        for seed in 0..40 {
            let mut rng = StdRng::seed_from_u64(seed);
            root(|cx| {
                let c = cx.keyed::<u64, u64>();
                let p = c.incremental_iter().filter(|_, _, v| v % 3 != 0).collect(cx);
                let most = make(cx, p);
                let mut now = BTreeMap::new();
                for step in 0..100 {
                    cx.transaction(|cx| for _ in 0..rng.random_range(1..5) {
                        let k = rng.random_range(0..12u64);
                        if rng.random() { let v = rng.random_range(0..20); now.insert(k, v); cx.insert(c, k, v); } else { now.remove(&k); cx.remove(c, &k); }
                    });
                    if rng.random_range(0..4) == 0 { continue; }
                    let want = now.iter().filter(|(_, v)| *v % 3 != 0).map(|(k, v)| (*k, *v)).max_by_key(|(k, v)| (*v, *k));
                    assert_eq!(most(cx), want, "{name}, seed {seed}, step {step}");
                }
            });
        }
    }
}

#[test]
fn under_a_log_and_a_projection() {
    root(|cx| {
        let c = cx.keyed();
        let shown = cx.project(move |cx, out| out.reconcile(cx.iter(c).map(|(k, v)| (*k, *v))));
        let mut seen = 0;
        let grew = growth(cx, N / 4, |cx, i| {
            turn(cx, c, i);
            assert_eq!(cx.get(shown, &i), Some(&i));
            seen = cx.changed_since(c, seen).1;
        });
        // The log keeps a thousand or so keys gone.
        assert!(grew < 3 * LITTLE, "{grew} bytes for {} keys", N / 4);
    });
}

/// Rules reading a key by name keep hearing of that key, whoever has its
/// old slot.
#[test]
fn readers_by_key_follow_the_key() {
    root(|cx| {
        let c = cx.keyed::<u64, u64>();
        cx.insert(c, 1, 10);
        let one = cx.derive(move |cx| cx.get(c, &1).copied());
        let two = cx.derive(move |cx| cx.get(c, &2).copied());
        assert_eq!((cx[one], cx[two]), (Some(10), None));
        cx.remove(c, &1);
        for i in 100..200 { cx.insert(c, i, i); }
        assert_eq!((cx[one], cx[two]), (None, None));
        cx.insert(c, 2, 20);
        cx.insert(c, 1, 11);
        assert_eq!((cx[one], cx[two]), (Some(11), Some(20)));
    });
}

/// A value is dropped as its entry goes, once.
#[test]
fn values_are_dropped_once() {
    let held = Rc::new(());
    root(|cx| {
        let c = cx.keyed::<u32, Rc<()>>();
        let map = cx.map(c, |_, _, v| v.clone());
        let n = cx.input(0u32);
        let seen = cx.derive(move |cx| { cx[n]; cx.map_get(map, &(cx[n] % 7)).is_some() });
        for i in 0..500u32 {
            cx.insert(c, i % 13, held.clone());
            if i % 2 == 0 { let _ = cx[seen]; }
            cx[n] = i;
            cx.remove(c, &((i * 5) % 13));
        }
        for i in 0..13 { cx.remove(c, &i); }
        let _ = cx[seen];
    });
    assert_eq!(Rc::strong_count(&held), 1);
}

struct Rng(u64);
impl Rng {
    fn below(&mut self, n: u64) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 % n }
}

type All = Vec<(u64, u64)>;

/// Random churn over few and many keys, every consumer read now and then,
/// each compared with one from scratch.
#[test]
fn every_consumer_against_one_from_scratch() {
    for seed in 1..=60u64 {
        root(|cx| {
            let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
            let mut truth = BTreeMap::<u64, u64>::new();
            let mut order = Vec::<u64>::new();
            let c = cx.keyed::<u64, u64>();
            let k = cx.input(3u64);
            let sum = c.incremental_iter().map(move |cx, _, v| v * cx[k]).sum(cx);
            let odd = c.incremental_iter().filter(|_, _, v| v % 2 == 1).count(cx);
            let most = c.incremental_iter().max(cx);
            let folded = c.incremental_iter().sort_by_key(|_, _, v| *v).take(5).collect(cx);
            let by_key = c.incremental_iter().filter(move |cx, _, v| *v > cx[k]).collect(cx);
            let map = cx.map(c, move |cx, _, v| v * cx[k]);
            let over = cx.map(map, |_, key, v| v + key);
            let over_sum = over.incremental_iter().sum(cx);
            let over_max = over.incremental_iter().max(cx);
            let shown = cx.project(move |cx, out| match out.changed(cx, c) {
                Some(keys) => for key in keys { match cx.get(c, &key) { Some(v) => out.insert(key, v + 1), None => out.remove(&key) } },
                None => out.reconcile(cx.iter(c).map(|(key, v)| (*key, v + 1))),
            });
            let shown_map = cx.map(shown, |_, _, v| v * 2);
            let shown_sum = shown_map.incremental_iter().sum(cx);
            let watched: Vec<_> = (0..6u64).map(|key| (key, cx.derive(move |cx| cx.get(c, &key).copied()), cx.derive(move |cx| cx.map_get(over, &key).copied()))).collect();
            let told = Rc::new(RefCell::new(BTreeMap::new()));
            let tell = told.clone();
            cx.effect(move |cx| cx.keys_in_order(c), move |_, keys| { tell.borrow_mut().insert(0, keys.clone()); });
            // A reader of the log that keeps its own copy.
            let (mut copy, mut since) = (BTreeMap::new(), 0);
            let span = [8, 40, 100_000][seed as usize % 3];
            let read_every = [1, 3, 12, 200][seed as usize % 4];
            let mut factor = 3;
            for step in 0..400u64 {
                cx.transaction(|cx| for _ in 0..rng.below(6) {
                    let key = rng.below(span);
                    match rng.below(10) {
                        0..5 => { let v = rng.below(50); cx.insert(c, key, v); if truth.insert(key, v).is_none() { order.push(key); } }
                        5..8 => { let key = if rng.below(2) == 0 { truth.keys().next().copied().unwrap_or(key) } else { key }; assert_eq!(cx.remove(c, &key), truth.remove(&key)); order.retain(|k| *k != key); }
                        8 => if let Some(v) = cx.get_mut(c, &key) { *v += 1; *truth.get_mut(&key).unwrap() += 1; },
                        _ => { assert_eq!(cx.map_get(over, &key).copied(), truth.get(&key).map(|v| v * factor + key)); }
                    }
                });
                if rng.below(20) == 0 { factor = rng.below(5); cx[k] = factor; }
                let ask = |rng: &mut Rng| rng.below(read_every) == 0;
                let from = |f: &dyn Fn(&u64, &u64) -> u64| truth.iter().map(|(k, v)| f(k, v)).sum::<u64>();
                let at = format!("seed {seed} step {step}");
                if ask(&mut rng) { assert_eq!(cx[sum], from(&|_, v| v * factor), "sum, {at}"); }
                if ask(&mut rng) { assert_eq!(cx[odd], truth.values().filter(|v| *v % 2 == 1).count(), "count, {at}"); }
                if ask(&mut rng) { assert_eq!(cx[most].map(|m| m.1), truth.values().max().copied(), "max, {at}"); }
                if ask(&mut rng) {
                    let mut want: Vec<u64> = truth.values().copied().collect(); want.sort(); want.truncate(5);
                    assert_eq!(cx[folded].iter().map(|e| e.1).collect::<Vec<_>>(), want, "sorted, {at}");
                    for (key, v) in &cx[folded] { assert_eq!(truth.get(key), Some(v), "sorted, {at}"); }
                }
                if ask(&mut rng) {
                    let mut got: All = cx.iter(by_key).map(|(k, v)| (*k, *v)).collect(); got.sort();
                    assert_eq!(got, truth.iter().filter(|e| *e.1 > factor).map(|(k, v)| (*k, *v)).collect::<All>(), "collect, {at}");
                }
                if ask(&mut rng) { assert_eq!(cx[over_sum], from(&|k, v| v * factor + k), "map sum, {at}"); }
                if ask(&mut rng) { assert_eq!(cx[over_max].map(|m| m.1), truth.iter().map(|(k, v)| v * factor + k).max(), "map max, {at}"); }
                if ask(&mut rng) {
                    let mut got: All = cx.iter(shown).map(|(k, v)| (*k, *v)).collect(); got.sort();
                    assert_eq!(got, truth.iter().map(|(k, v)| (*k, v + 1)).collect::<All>(), "projection, {at}");
                }
                if ask(&mut rng) { assert_eq!(cx[shown_sum], from(&|_, v| (v + 1) * 2), "projection map sum, {at}"); }
                for &(key, one, mapped) in &watched {
                    if ask(&mut rng) { assert_eq!(cx[one], truth.get(&key).copied(), "get {key}, {at}"); }
                    if ask(&mut rng) { assert_eq!(cx[mapped], truth.get(&key).map(|v| v * factor + key), "map get {key}, {at}"); }
                }
                if ask(&mut rng) {
                    let (changed, now) = cx.changed_since(c, since);
                    match changed {
                        Some(keys) => {
                            assert_eq!(keys.iter().collect::<BTreeSet<_>>().len(), keys.len(), "each key once, {at}");
                            for key in keys { match cx.get(c, &key) { Some(v) => { copy.insert(key, *v); } None => { copy.remove(&key); } } }
                        }
                        None => copy = cx.iter(c).map(|(k, v)| (*k, *v)).collect(),
                    }
                    since = now;
                    assert_eq!(copy, truth, "changed_since, {at}");
                }
                if ask(&mut rng) { cx.flush(); assert_eq!(told.borrow()[&0], truth.keys().copied().collect::<Vec<_>>(), "effect, {at}"); }
                assert_eq!(cx.iter(c).map(|(k, v)| (*k, *v)).collect::<All>(), order.iter().map(|k| (*k, truth[k])).collect::<All>(), "iter, {at}");
            }
        });
    }
}

/// A rule holding a key's slot (it read the key before it was removed) at
/// the moment another key looks for one.
#[test]
fn a_rule_reads_missing_keys_while_slots_are_free() {
    root(|cx| {
        let c = cx.keyed::<u64, u64>();
        let go = cx.input(0u64);
        let many: Derived<Vec<Option<u64>>> = cx.derive(move |cx| { let g = cx[go]; (0..40).map(|i| cx.get(c, &(g * 7 + i)).copied()).collect::<Vec<_>>() });
        for round in 0..200u64 {
            for i in 0..20 { cx.insert(c, round * 7 + i * 3, i); }
            for i in 0..20 { if i % 3 != 0 { cx.remove(c, &(round * 7 + i * 3)); } }
            cx[go] = round;
            let want: Vec<_> = (0..40).map(|i| cx.iter(c).find(|e| *e.0 == round * 7 + i).map(|e| *e.1)).collect();
            assert_eq!(cx[many], want, "round {round}");
        }
    });
}
