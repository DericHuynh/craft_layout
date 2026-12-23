//! Keyed collections of odd key and value types against a map.
//! `SEEDS` runs more of them (`FROM` the first).
#![allow(clippy::all)]
use craft_planes::host::PersistentSet;
use craft_planes::*;
use std::collections::{BTreeMap, BTreeSet};
struct Rng(u64);
impl Rng { fn below(&mut self, n: u64) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 % n } }

fn run<K: std::hash::Hash + Ord + Clone + std::fmt::Debug + Send + Sync + 'static, V: Ord + Clone + std::fmt::Debug + Send + Sync + 'static>(seed: u64, dense: Option<fn(&K) -> u32>, key: impl Fn(&mut Rng) -> K, val: impl Fn(&mut Rng) -> V, num: fn(&V) -> i32) {
    root(|cx| {
        let r = &mut Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let c = match dense { Some(n) => cx.keyed_dense::<K, V>(n), None => cx.keyed::<K, V>() };
        let mut t: BTreeMap<K, V> = BTreeMap::new();
        let pivot = cx.input(0i32); let mut pv = 0;
        let ks: Vec<K> = (0..6).map(|_| key(r)).collect();
        // sinks
        let sum = c.incremental_iter().map(move |_, _, v| num(v) as i8 as i64).sum(cx);
        let small = c.incremental_iter().map(move |_, _, v| (num(v) % 3) as i8).filter(move |cx, _, v| *v as i32 >= cx[pivot]).count(cx);
        let min = c.incremental_iter().min(cx); let max = c.incremental_iter().max(cx);
        let unit = c.incremental_iter().map(|_, _, _| ()).collect(cx);
        let units = unit.incremental_iter().count(cx);
        let copy = match dense {
            Some(n) => cx.project_dense(n, move |cx, out: &mut Draft<'_, K, V, _, _>| match out.changed(cx, c) { Some(ks) => for k in ks { match cx.get(c, &k) { Some(v) if num(v) >= 3 => out.insert(k, v.clone()), _ => out.remove(&k) } }, None => out.reconcile(cx.iter(c).filter(|e| num(e.1) >= 3).map(|(k, v)| (k.clone(), v.clone()))) }),
            None => cx.project(move |cx, out: &mut Draft<'_, K, V, _, _>| { let p = cx[pivot]; out.reconcile(cx.iter(c).filter(|e| num(e.1) >= p).map(|(k, v)| (k.clone(), v.clone()))) }),
        };
        let kept = c.incremental_iter().filter(move |cx, _, v| num(v) >= cx[pivot]).collect(cx);
        let mirrored = kept.incremental_iter().sort_by(|a: &V, b: &V| b.cmp(a)).skip(1).take(4).collect(cx);
        let sorted = c.incremental_iter().sort_by_key(move |_, _, v| num(v) / 4).rev().skip(1).take(5).collect(cx);
        let place = c.incremental_iter().sort_by_key(|_, _, v| v.clone()).position_of(cx, ks[0].clone());
        let byk = c.incremental_iter().unordered().collect(cx);
        let last = c.incremental_iter().last(cx); let third = c.incremental_iter().nth(cx, 2);
        let m = cx.map(c, move |cx, _, v| (num(v) + cx[pivot], v.clone()));
        let mm = cx.map(m, |_, k: &K, v| (k.clone(), v.0));
        let mfold = mm.incremental_iter().fold(cx, (ks[0].clone(), 0), |a, b| (a.0.clone().max(b.0.clone()), a.1.wrapping_add(b.1)));
        let mcount = m.incremental_iter().count(cx);
        let gets: Vec<_> = ks.iter().map(|k| { let k = k.clone(); cx.derive(move |cx| (cx.get(c, &k).cloned(), cx.map_get(m, &k).map(|v| v.0), cx.get(kept, &k).is_some())) }).collect();
        let mem = cx.members(move |cx| cx.iter(kept).map(|e| e.0.clone()).collect::<BTreeSet<K>>());
        let pmem = cx.members(move |cx| { let mut s = PersistentSet::new(); for (k, _) in cx.iter(kept) { s.insert(k.clone()); } s });
        let isin: Vec<_> = ks.iter().map(|k| { let k = k.clone(); cx.derive(move |cx| (mem.is(cx, &k), pmem.is(cx, &k))) }).collect();
        let order = cx.derive(move |cx| cx.keys_in_order(c));
        let len = cx.derive(move |cx| (cx.len(c), cx.len(kept) == 0));
        let (mut cp, mut since) = (BTreeMap::new(), 0);
        for step in 0..60 {
            let at = format!("{} {} seed {seed} step {step}", std::any::type_name::<K>(), std::any::type_name::<V>());
            let many = r.below(5) == 0;
            let n = if many { 40 } else { 1 + r.below(4) };
            let tx = r.below(2) == 0;
            let mut body = |cx: &mut Cx| for _ in 0..n {
                let k = key(r); let v = val(r);
                match r.below(12) {
                    0..5 => { cx.insert(c, k.clone(), v.clone()); t.insert(k, v); }
                    5..8 => assert_eq!(cx.remove(c, &k), t.remove(&k), "{at}"),
                    8 => { let ks: Vec<K> = (0..r.below(6)).map(|_| key(r)).collect(); let vs: Vec<V> = ks.iter().map(|_| val(r)).collect(); let mut i = 0; cx.update_keys(c, &ks, |_, x| { *x = vs[i].clone(); i += 1; }); let mut i = 0; for k in &ks { if let Some(x) = t.get_mut(k) { *x = vs[i].clone(); i += 1; } } }
                    9 => { pv = r.below(6) as i32 - 1; cx.set(pivot, pv); }
                    10 => { let p = val(r); cx.retain(c, |_, v| *v != p); t.retain(|_, v| *v != p); }
                    _ => { if let Some(x) = cx.get_mut(c, &k) { *x = v.clone(); } if let Some(x) = t.get_mut(&k) { *x = v; } }
                }
            };
            if tx { cx.transaction(|cx| body(cx)) } else { body(cx) }
            if r.below(3) == 0 { continue; }
            let items: Vec<(K, V)> = t.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
            macro_rules! ck { ($a:expr, $b:expr) => { if r.below(4) > 0 { assert_eq!($a, $b, "{} {at}", stringify!($a)); } } }
            let kp: BTreeMap<K, V> = t.iter().filter(|e| num(e.1) >= pv).map(|(k, v)| (k.clone(), v.clone())).collect();
            ck!(cx[sum], items.iter().map(|e| num(&e.1) as i8 as i64).sum::<i64>());
            ck!(cx[small], items.iter().filter(|e| num(&e.1) % 3 >= pv).count());
            ck!(cx[min], items.iter().min_by(|a, b| a.1.cmp(&b.1)).cloned()); ck!(cx[max], items.iter().max_by(|a, b| a.1.cmp(&b.1)).cloned());
            ck!(cx[units], t.len()); ck!(cx.iter(unit).count(), t.len());
            ck!(cx.iter(copy).map(|(k, v)| (k.clone(), v.clone())).collect::<BTreeMap<_, _>>(), if dense.is_some() { t.iter().filter(|e| num(e.1) >= 3).map(|(k, v)| (k.clone(), v.clone())).collect() } else { kp.clone() });
            ck!(cx.iter(kept).map(|(k, v)| (k.clone(), v.clone())).collect::<BTreeMap<_, _>>(), kp);
            let mut d: Vec<_> = kp.clone().into_iter().collect(); d.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
            ck!(cx[mirrored], d.into_iter().skip(1).take(4).collect::<Vec<_>>());
            let mut d = items.clone(); d.sort_by(|a, b| (num(&a.1) / 4, &a.0).cmp(&(num(&b.1) / 4, &b.0)));
            ck!(cx[sorted], d.into_iter().rev().skip(1).take(5).collect::<Vec<_>>());
            let mut d = items.clone(); d.sort_by(|a, b| (&a.1, &a.0).cmp(&(&b.1, &b.0)));
            ck!(cx[place], d.iter().position(|e| e.0 == ks[0]));
            ck!(cx[byk].iter().cloned().collect::<BTreeMap<_, _>>(), t); ck!(cx[last], items.last().cloned()); ck!(cx[third], items.get(2).cloned());
            ck!(cx[mfold].1, items.iter().fold(0i32, |a, e| a.wrapping_add(num(&e.1) + pv))); ck!(cx[mcount], t.len());
            for (i, k) in ks.iter().enumerate() { ck!(cx[gets[i]], (t.get(k).cloned(), t.get(k).map(|v| num(v) + pv), kp.contains_key(k))); ck!(cx[isin[i]], (kp.contains_key(k), kp.contains_key(k))); }
            ck!(cx[order], t.keys().cloned().collect::<Vec<_>>()); ck!(cx[len], (t.len(), kp.is_empty()));
            if r.below(3) == 0 { let (ch, now) = cx.changed_since(c, since); match ch { Some(ks) => for k in ks { match cx.get(c, &k) { Some(v) => { cp.insert(k, v.clone()); } None => { cp.remove(&k); } } }, None => cp = t.clone() } since = now; assert_eq!(cp, t, "log {at}"); }
            #[cfg(feature = "oracle")] if r.below(6) == 0 { let _ = cx[isin[0]]; let bad: Vec<_> = cx.__oracle().into_iter().filter(|b| !b.contains("not its rule")).collect(); assert!(bad.is_empty(), "{at}: {bad:?}"); }
        }
    });
}

#[test]
fn shapes() {
    let e = |n: &str, d: u64| std::env::var(n).ok().and_then(|s| s.parse().ok()).unwrap_or(d);
    for seed in e("FROM", 1)..e("FROM", 1) + e("SEEDS", 12) {
        let span = [3u64, 12, 200][seed as usize % 3];
        run::<u32, ()>(seed, None, |r| r.below(span) as u32, |_| (), |_| 1);
        run::<(), u32>(seed, None, |_| (), |r| r.below(9) as u32, |v| *v as i32);
        run::<(), ()>(seed, None, |_| (), |_| (), |_| 0);
        run::<String, String>(seed, None, |r| format!("k{}", r.below(span)), |r| "x".repeat(r.below(20) as usize), |v| v.len() as i32);
        run::<u32, [u64; 40]>(seed, None, |r| r.below(span) as u32, |r| [r.below(10); 40], |v| v[7] as i32);
        run::<u32, u32>(seed, Some(|k| *k), |r| r.below(span) as u32, |r| r.below(30) as u32, |v| *v as i32);
        run::<(u8, i8), Vec<u8>>(seed, None, |r| (r.below(5) as u8, r.below(span) as i8), |r| vec![1; r.below(6) as usize], |v| v.len() as i32);
    }
}
