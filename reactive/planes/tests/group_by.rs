//! `group_by` and a map's `collect`, against the same worked out anew.

use craft_planes::root;
use std::collections::BTreeMap;

struct Rng(u64);
impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }
}

fn seeds() -> u64 { std::env::var("SEEDS").ok().and_then(|s| s.parse().ok()).unwrap_or(if cfg!(miri) { 2 } else { 60 }) }

/// Every sink of `group_by`, the group read from a cell and items moving
/// between groups, some reads skipped so changes pile up.
#[test]
fn groups_match_a_fresh_grouping() {
    for seed in 1..=seeds() {
        let mut rng = Rng(seed.wrapping_mul(0x9e3779b97f4a7c15) | 1);
        root(|cx| {
            let rows = cx.keyed::<u32, i64>();
            let width = cx.input(4i64);
            let least = cx.input(-50i64);
            let kept = move || rows.incremental_iter().filter(move |cx, _, v| *v >= cx[least]);
            macro_rules! by { () => { kept().group_by(move |cx, _, v| v.rem_euclid(cx[width])) } }
            let sum = by!().sum(cx);
            let floats = kept().map(|_, _, v| if *v == 13 { f64::INFINITY } else { *v as f64 * 0.1 }).group_by(|_, k, _| k % 3).sum(cx);
            let count = by!().count(cx);
            let (max, min) = (by!().max(cx), by!().min(cx));
            let fold = by!().fold(cx, 0, |a, b| a.wrapping_add(*b));
            let reduce = by!().reduce(cx, |a, b| *a.max(b));
            let lists = by!().collect(cx);
            // On from there: how many groups are of each size.
            let sizes = count.incremental_iter().group_by(|_, _, n| *n).count(cx);
            let ranked = sum.incremental_iter().sort_by_key(|_, _, s| -*s).take(2).collect(cx);
            let mut model = BTreeMap::new();
            for step in 0..60 {
                for _ in 0..rng.below(4) {
                    let k = rng.below(12) as u32;
                    match rng.below(12) {
                        0..=2 => { cx.remove(rows, &k); model.remove(&k); }
                        3 => { let w = 1 + rng.below(5) as i64; cx.set(width, w); }
                        4 => { let l = rng.below(60) as i64 - 50; cx.set(least, l); }
                        5 => if let Some(v) = cx.get_mut(rows, &k) { *v += 1; *model.get_mut(&k).unwrap() += 1; },
                        _ => { let v = rng.below(100) as i64 - 50; cx.insert(rows, k, v); model.insert(k, v); }
                    }
                }
                let (w, l) = (cx[width], cx[least]);
                let mut want = BTreeMap::<i64, Vec<(u32, i64)>>::new();
                for (&k, &v) in &model { if v >= l { want.entry(v.rem_euclid(w)).or_default().push((k, v)); } }
                let at = format!("seed {seed}, step {step}");
                macro_rules! same { ($got:expr, $f:expr) => { if rng.below(3) != 0 {
                    let got: BTreeMap<_, _> = cx.iter($got).map(|(k, v)| (*k, v.clone())).collect();
                    let want: BTreeMap<i64, _> = want.iter().map(|(g, items)| (*g, $f(items))).collect();
                    assert_eq!(got, want, "{} at {at}", stringify!($got));
                } } }
                same!(sum, |i: &Vec<(u32, i64)>| i.iter().map(|x| x.1).sum::<i64>());
                same!(count, |i: &Vec<(u32, i64)>| i.len());
                same!(max, |i: &Vec<(u32, i64)>| i.iter().copied().max_by_key(|x| (x.1, x.0)).unwrap());
                same!(min, |i: &Vec<(u32, i64)>| i.iter().copied().min_by_key(|x| (x.1, x.0)).unwrap());
                same!(fold, |i: &Vec<(u32, i64)>| i.iter().map(|x| x.1).sum::<i64>());
                same!(reduce, |i: &Vec<(u32, i64)>| i.iter().map(|x| x.1).max().unwrap());
                same!(lists, Clone::clone);
                let mut of_size = BTreeMap::new();
                for items in want.values() { *of_size.entry(items.len()).or_insert(0usize) += 1; }
                assert_eq!(cx.iter(sizes).map(|(k, v)| (*k, *v)).collect::<BTreeMap<_, _>>(), of_size, "sizes at {at}");
                let mut best: Vec<_> = want.iter().map(|(g, i)| (*g, i.iter().map(|x| x.1).sum::<i64>())).collect();
                best.sort_by_key(|(g, s)| (-*s, *g));
                best.truncate(2);
                assert_eq!(cx[ranked], best, "ranked at {at}");
                // An infinity leaves its group's sum with its entry.
                for g in 0..3 {
                    let items: Vec<f64> = model.iter().filter(|(k, v)| *k % 3 == g && **v >= l).map(|(_, v)| if *v == 13 { f64::INFINITY } else { *v as f64 * 0.1 }).collect();
                    match cx.get(floats, &g) {
                        None => assert!(items.is_empty(), "group {g} missing at {at}"),
                        Some(got) => { let want: f64 = items.iter().sum(); assert!(!items.is_empty() && (*got == want || (got - want).abs() < 1e-9), "{got} for {want} at {at}"); }
                    }
                }
            }
        });
    }
}

/// A map's members through every step a collection's chain has, the map
/// over a collection and over a projection.
#[test]
fn a_maps_chains_match_its_members() {
    for seed in 1..=seeds() {
        let mut rng = Rng(seed.wrapping_mul(0xd1342543de82ef95) | 1);
        root(|cx| {
            let rows = cx.keyed::<u32, i64>();
            let scale = cx.input(2i64);
            let extra = cx.keyed::<u32, i64>();
            let made = rows.incremental_iter().filter(|_, _, v| v % 2 == 0).collect(cx);
            let plain = cx.map(rows, move |cx, k, v| v * cx[scale] + cx.get(extra, k).copied().unwrap_or(0));
            let over = cx.map(made, move |cx, k, v| v * cx[scale] + cx.get(extra, k).copied().unwrap_or(0));
            macro_rules! sinks { ($m:expr) => { (
                $m.incremental_iter().collect(cx),
                $m.incremental_iter().filter(|_, _, v| *v > 0).sort_by_key(|_, _, v| -*v).take(3).collect(cx),
                $m.incremental_iter().group_by(|_, _, v| v.rem_euclid(3)).sum(cx),
                $m.incremental_iter().map(|_, _, v| v + 1).sum(cx),
                $m.incremental_iter().take(2).collect(cx),
            ) } }
            let a = sinks!(plain);
            let b = sinks!(over);
            let (mut model, mut more) = (BTreeMap::new(), BTreeMap::new());
            for step in 0..60 {
                for _ in 0..rng.below(4) {
                    let k = rng.below(10) as u32;
                    let v = rng.below(40) as i64 - 20;
                    match rng.below(10) {
                        0..=1 => { cx.remove(rows, &k); model.remove(&k); }
                        2 => cx.set(scale, v),
                        3 => { cx.insert(extra, k, v); more.insert(k, v); }
                        4 => { cx.remove(extra, &k); more.remove(&k); }
                        _ => { cx.insert(rows, k, v); model.insert(k, v); }
                    }
                }
                let s = cx[scale];
                let at = format!("seed {seed}, step {step}");
                for (sinks, even) in [(a, false), (b, true)] {
                    if rng.below(3) == 0 { continue; }
                    let want: BTreeMap<u32, i64> = model.iter().filter(|(_, v)| !even || **v % 2 == 0).map(|(k, v)| (*k, v * s + more.get(k).copied().unwrap_or(0))).collect();
                    assert_eq!(cx.iter(sinks.0).map(|(k, v)| (*k, *v)).collect::<BTreeMap<_, _>>(), want, "collect at {at}");
                    let mut top: Vec<_> = want.iter().map(|(k, v)| (*k, *v)).filter(|x| x.1 > 0).collect();
                    top.sort_by_key(|(k, v)| (-*v, *k));
                    top.truncate(3);
                    assert_eq!(cx[sinks.1], top, "sorted at {at}");
                    let mut groups = BTreeMap::new();
                    for v in want.values() { *groups.entry(v.rem_euclid(3)).or_insert(0) += v; }
                    assert_eq!(cx.iter(sinks.2).map(|(k, v)| (*k, *v)).collect::<BTreeMap<_, _>>(), groups, "groups at {at}");
                    assert_eq!(cx[sinks.3], want.values().map(|v| v + 1).sum::<i64>(), "sum at {at}");
                    assert_eq!(cx[sinks.4], want.iter().map(|(k, v)| (*k, *v)).take(2).collect::<Vec<_>>(), "take at {at}");
                }
            }
        });
    }
}

/// A reader of one group runs again only for that group.
#[test]
fn a_group_wakes_its_own_readers() {
    root(|cx| {
        let rows = cx.keyed::<u32, i64>();
        for k in 0..9 { cx.insert(rows, k, k as i64); }
        let sums = rows.incremental_iter().group_by(|_, k, _| k % 3).sum(cx);
        let runs = std::rc::Rc::new(std::cell::Cell::new(0));
        let ran = runs.clone();
        let one = cx.derive(move |cx| { ran.set(ran.get() + 1); cx.get(sums, &1).copied() });
        assert_eq!((cx[one], runs.get()), (Some(1 + 4 + 7), 1));
        cx.insert(rows, 3, 100);
        assert_eq!((cx[one], runs.get()), (Some(12), 1));
        cx.insert(rows, 4, 5);
        assert_eq!((cx[one], runs.get()), (Some(13), 2));
        for k in [1, 4, 7] { cx.remove(rows, &k); }
        assert_eq!((cx[one], runs.get()), (None, 3));
    });
}

/// Made in a scope, a map's collection goes with it.
#[test]
fn a_scopes_groups_end_with_it() {
    root(|cx| {
        let rows = cx.keyed::<u32, i64>();
        for k in 0..20 { cx.insert(rows, k, k as i64); }
        let twice = cx.map(rows, |_, _, v| v * 2);
        let mut most = 0;
        for round in 0..if cfg!(miri) { 5 } else { 200 } {
            let (scope, first) = cx.scope(|cx| {
                let g = twice.incremental_iter().filter(|_, k, _| k % 2 == 0).group_by(|_, k, _| k % 4).sum(cx);
                assert_eq!(cx.get(g, &0), Some(&(2 * (4 + 8 + 12 + 16))));
                // (Made last: its place is past the ones above.)
                format!("{:?}", cx.input(0)).len()
            });
            cx.dispose(scope);
            cx.insert(rows, 1, round);
            if round == 0 { most = first; }
            assert_eq!(first, most);
        }
    });
}

/// The same on `settle`'s threads, with effects over them.
#[cfg(feature = "std")]
#[test]
fn groups_settle_on_threads() {
    craft_planes::__always_on_threads();
    use craft_planes::{Cx, Pool, Shared};
    use std::sync::{Arc, Mutex};
    let pool = Pool::new(3);
    for seed in 1..=seeds() / 6 + 1 {
        let mut rng = Rng(seed.wrapping_mul(0x9e3779b97f4a7c15) | 1);
        let mut cx = Cx::<Shared>::new();
        let rows = cx.keyed::<u32, i64>();
        let scale = cx.input(1i64);
        for k in 0..300 { cx.insert(rows, k, k as i64); }
        let scaled = cx.map(rows, move |cx, _, v| v * cx[scale]);
        let sums = scaled.incremental_iter().group_by(|_, _, v| v.rem_euclid(7)).sum(&mut cx);
        let largest = rows.incremental_iter().group_by(|_, k, _| k % 5).max(&mut cx);
        let far = cx.map(sums, |_, g, s| g + s);
        let total = far.incremental_iter().filter(|_, _, v| v % 2 == 0).sum(&mut cx);
        let seen = Arc::new(Mutex::new((0, Vec::new())));
        let to = seen.clone();
        cx.effect(move |cx| (cx[total], (0..5).map(|g| cx.get(largest, &g).copied()).collect::<Vec<_>>()), move |_, v| *to.lock().unwrap() = v);
        let mut model: BTreeMap<u32, i64> = (0..300).map(|k| (k, k as i64)).collect();
        for step in 0..40 {
            for _ in 0..rng.below(80) {
                let (k, v) = (rng.below(300) as u32, rng.below(1000) as i64);
                if v < 200 { cx.remove(rows, &k); model.remove(&k); } else { cx.insert(rows, k, v); model.insert(k, v); }
            }
            if rng.below(4) == 0 { let s = 1 + rng.below(3) as i64; cx.set(scale, s); }
            let s = cx[scale];
            if rng.below(2) == 0 { cx.flush_in(&pool) } else { cx.settle_in(&pool); cx.flush() }
            let mut groups = BTreeMap::new();
            for v in model.values() { *groups.entry((v * s).rem_euclid(7)).or_insert(0) += v * s; }
            let want = groups.iter().map(|(g, s)| g + s).filter(|v| v % 2 == 0).sum::<i64>();
            let most: Vec<_> = (0..5).map(|g| model.iter().filter(|(k, _)| *k % 5 == g).map(|(k, v)| (*k, *v)).max_by_key(|x| (x.1, x.0))).collect();
            assert_eq!(*seen.lock().unwrap(), (want, most), "seed {seed}, step {step}");
        }
    }
}
