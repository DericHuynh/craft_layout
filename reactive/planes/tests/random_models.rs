//! Models, field cells, chains, maps, projections and logs, against plain maps.
//! `SEEDS` runs more of them (`FROM` the first).
#![allow(clippy::all)]
use craft_planes::*;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

#[derive(PartialEq, Clone, Debug, Model)]
pub struct Inner { pub x: u32, pub flag: bool }
#[derive(PartialEq, Clone, Debug, Model)]
pub struct Mid { pub m: u8, #[model] pub deep: Inner, pub z: () }
#[derive(PartialEq, Clone, Debug, Model)]
pub struct Rec { pub a: i64, #[model] pub inner: Inner, pub name: String, #[model] pub mid: Mid }

struct Rng(u64);
impl Rng { fn below(&mut self, n: u64) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 % n } }
fn rec(r: &mut Rng) -> Rec { Rec { a: r.below(9) as i64, inner: Inner { x: r.below(5) as u32, flag: r.below(2) == 0 }, name: "ab"[..r.below(3) as usize].into(), mid: Mid { m: r.below(3) as u8, deep: Inner { x: r.below(4) as u32, flag: r.below(2) == 0 }, z: () } } }

type T = BTreeMap<u32, Rec>;
struct Check { name: String, get: Box<dyn Fn(&Cx) -> String>, want: Box<dyn Fn(&T, i64) -> String> }
fn s<X: std::fmt::Debug>(x: X) -> String { format!("{x:?}") }

fn consumers(cx: &mut Cx, rows: Keyed<u32, Rec>, k: Input<i64>, out: &mut Vec<Check>, tag: &str, r: &mut Rng) {
    macro_rules! ck { ($n:expr, $c:expr, $w:expr) => {{ let c = $c; out.push(Check { name: format!("{tag}{}", $n), get: Box::new(move |cx| s(&cx[c])), want: Box::new($w) }); }} }
    let mut on = |p: u64| r.below(100) < p;
    let p = 40;
    if on(p) { ck!("sum", rows.incremental_iter().map(|_, _, v: &Rec| v.a).sum(cx), |t, _| s(t.values().map(|v| v.a).sum::<i64>())); }
    if on(p) { ck!("fsum", rows.incremental_iter().map(|_, _, v: &Rec| v.a as f64 * 0.5).sum(cx), |t, _| s(t.values().map(|v| v.a as f64 * 0.5).sum::<f64>() + 0.0)); }
    if on(p) { ck!("sumk", rows.incremental_iter().map(move |cx, _, v: &Rec| v.a * cx[k]).sum(cx), |t, k| s(t.values().map(|v| v.a * k).sum::<i64>())); }
    if on(p) { ck!("count", rows.incremental_iter().filter(|_, _, v| v.inner.flag).count(cx), |t, _| s(t.values().filter(|v| v.inner.flag).count())); }
    if on(p) { ck!("any", rows.incremental_iter().any(cx, move |cx, _, v| v.a == cx[k]), |t, k| s(t.values().any(|v| v.a == k))); }
    if on(p) { ck!("all", rows.incremental_iter().all(cx, |_, _, v| v.a > 1), |t, _| s(t.values().all(|v| v.a > 1))); }
    if on(p) { ck!("max", rows.incremental_iter().filter_map(|_, _, v: &Rec| v.inner.flag.then_some(v.a)).max(cx), |t, _| s(t.iter().filter(|(_, v)| v.inner.flag).map(|(k, v)| (*k, v.a)).max_by_key(|&(k, a)| (a, k)))); }
    if on(p) { ck!("min", rows.incremental_iter().map(|_, _, v: &Rec| v.name.clone()).min(cx), |t, _| s(t.iter().map(|(k, v)| (*k, v.name.clone())).min_by_key(|(k, a)| (a.clone(), *k)))); }
    if on(p) { ck!("sorted", rows.incremental_iter().sort_by_key(|_, _, v| std::cmp::Reverse(v.inner.x)).map(|_, _, v: &Rec| v.inner.x).skip(1).take(3).collect(cx), |t, _| { let mut v: Vec<_> = t.iter().map(|(k, v)| (*k, v.inner.x)).collect(); v.sort_by_key(|&(k, x)| (std::cmp::Reverse(x), k)); s(v.into_iter().skip(1).take(3).collect::<Vec<_>>()) }); }
    if on(p) { ck!("sortedk", rows.incremental_iter().sort_by_key(move |cx, _, v| (v.a - cx[k]).abs()).filter(|_, k, _| k % 3 != 0).map(|_, _, v: &Rec| v.a).collect(cx), |t, k| { let mut v: Vec<_> = t.iter().map(|(k, v)| (*k, v.a)).collect(); v.sort_by_key(|&(key, x)| ((x - k).abs(), key)); s(v.into_iter().filter(|v| v.0 % 3 != 0).collect::<Vec<_>>()) }); }
    if on(p) { ck!("sortby", rows.incremental_iter().map(|_, _, v: &Rec| (v.mid.m, v.a)).sort_by(|a, b| b.cmp(a)).rev().last(cx), |t, _| { let mut v: Vec<_> = t.iter().map(|(k, v)| (*k, (v.mid.m, v.a))).collect(); v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0))); s(v.first().cloned()) }); }
    if on(p) { ck!("first", rows.incremental_iter().filter(|_, _, v| v.a > 4).map(|_, _, v: &Rec| v.a).first(cx), |t, _| s(t.iter().filter(|v| v.1.a > 4).map(|(k, v)| (*k, v.a)).next())); }
    if on(p) { ck!("last", rows.incremental_iter().filter(|_, _, v| v.a > 4).map(|_, _, v: &Rec| v.a).last(cx), |t, _| s(t.iter().filter(|v| v.1.a > 4).map(|(k, v)| (*k, v.a)).last())); }
    if on(p) { ck!("nth", rows.incremental_iter().map(|_, _, v: &Rec| v.mid.deep.x).nth(cx, 2), |t, _| s(t.iter().map(|(k, v)| (*k, v.mid.deep.x)).nth(2))); }
    if on(p) { ck!("pos", rows.incremental_iter().filter(|_, _, v| v.inner.flag).position_of(cx, 3), |t, _| s(t.iter().filter(|v| v.1.inner.flag).position(|(k, _)| *k == 3))); }
    if on(p) { ck!("fold", rows.incremental_iter().filter(|_, _, v| v.inner.flag).map(|_, _, v: &Rec| BTreeSet::from([v.a])).fold(cx, BTreeSet::new(), |a, b| a | b), |t, _| s(t.values().filter(|v| v.inner.flag).map(|v| v.a).collect::<BTreeSet<_>>())); }
    if on(p) { ck!("reduce", rows.incremental_iter().map(|_, k, v: &Rec| (v.a, *k)).reduce(cx, |a, b| *a.max(b)), |t, _| s(t.iter().map(|(k, v)| (v.a, *k)).max())); }
    if on(p) { ck!("product", rows.incremental_iter().map(|_, _, v: &Rec| std::num::Wrapping(v.a)).product(cx), |t, _| s(t.values().map(|v| std::num::Wrapping(v.a)).product::<std::num::Wrapping<i64>>())); }
    if on(p) { ck!("fanout", rows.incremental_iter().map(|_, _, v: &Rec| v.a).fold_with(cx, craft_planes::reducers::Reducer::fanout(craft_planes::reducers::sum::<i64>(), craft_planes::reducers::count())), |t, _| s((t.values().map(|v| v.a).sum::<i64>(), t.len()))); }
    if on(p) {
        let c = rows.incremental_iter().filter(move |cx, _, v| v.a >= cx[k]).map(|_, _, v: &Rec| v.inner.clone()).collect(cx);
        ck!("collect-sum", c.incremental_iter().map(|_, _, i: &Inner| i.x).sum(cx), |t, k| s(t.values().filter(|v| v.a >= k).map(|v| v.inner.x).sum::<u32>()));
        let again = c.incremental_iter().filter_map(|_, k, i: &Inner| i.flag.then_some(i.x + k)).collect(cx);
        out.push(Check { name: format!("{tag}collect2"), get: Box::new(move |cx| s(cx.iter(again).map(|(k, v)| (*k, *v)).collect::<BTreeMap<_, _>>())), want: Box::new(|t, k| s(t.iter().filter(|(_, v)| v.a >= k && v.inner.flag).map(|(k, v)| (*k, v.inner.x + k)).collect::<BTreeMap<_, _>>())) });
        let n = cx.derive(move |cx| cx.len(c));
        ck!("collect-len", n, |t, k| s(t.values().filter(|v| v.a >= k).count()));
        let g = cx.derive(move |cx| cx.get(c, &2).cloned());
        ck!("collect-get", g, |t, k| s(t.get(&2).filter(|v| v.a >= k).map(|v| v.inner.clone())));
    }
    if on(p) {
        // stage reads an entry of a projection of the collection by key
        let other = rows.incremental_iter().map(|_, _, v: &Rec| v.a).collect(cx);
        ck!("cross", rows.incremental_iter().map(move |cx, key, v: &Rec| v.a + cx.get(other, &(key / 2)).copied().unwrap_or(0)).sum(cx), |t, _| s(t.iter().map(|(k, v)| v.a + t.get(&(k / 2)).map_or(0, |o| o.a)).sum::<i64>()));
    }
    if on(p) {
        let m = cx.map(rows, move |cx, key, v| v.a * cx[k] + *key as i64);
        ck!("map-sum", m.incremental_iter().sum(cx), |t, k| s(t.iter().map(|(key, v)| v.a * k + *key as i64).sum::<i64>()));
        ck!("map-max", m.incremental_iter().max(cx), |t, k| s(t.iter().map(|(key, v)| (*key, v.a * k + *key as i64)).max_by_key(|&(k, a)| (a, k))));
        ck!("map-count", m.incremental_iter().count(cx), |t, _| s(t.len()));
        let mm = cx.map(m, move |cx, key, v| if v % 2 == 0 { *v } else { cx[k] + *key as i64 });
        ck!("map-map-reduce", mm.incremental_iter().reduce(cx, |a, b| *a.min(b)), |t, k| s(t.iter().map(|(key, v)| { let v = v.a * k + *key as i64; if v % 2 == 0 { v } else { k + *key as i64 } }).min()));
        let g = cx.derive(move |cx| (cx.map_get(m, &1).copied(), cx.map_iter(mm).map(|e| *e.1).sum::<i64>()));
        ck!("map-reads", g, |t, k| { let f = |key: u32, v: &Rec| v.a * k + key as i64; s((t.get(&1).map(|v| f(1, v)), t.iter().map(|(key, v)| { let v = f(*key, v); if v % 2 == 0 { v } else { k + *key as i64 } }).sum::<i64>())) });
    }
    if on(p) {
        let shown = cx.project(move |cx, d| match d.changed(cx, rows) {
            Some(keys) => for key in keys { match cx.get(rows, &key) { Some(v) => { d.set(key % 4 * 100 + key, v.a + 1); } None => d.remove(&(key % 4 * 100 + key)) } },
            None => d.reconcile(cx.iter(rows).map(|(k, v)| (k % 4 * 100 + k, v.a + 1))),
        });
        ck!("proj-sum", shown.incremental_iter().sum(cx), |t, _| s(t.values().map(|v| v.a + 1).sum::<i64>()));
        let pm = cx.map(shown, |_, _, v| v * 2);
        ck!("projmap-max", pm.incremental_iter().max(cx), |t, _| s(t.iter().map(|(k, v)| (k % 4 * 100 + k, 2 * (v.a + 1))).max_by_key(|&(k, a)| (a, k))));
        out.push(Check { name: format!("{tag}proj"), get: Box::new(move |cx| s(cx.keys_in_order(shown).into_iter().map(|k| (k, *cx.get(shown, &k).unwrap())).collect::<Vec<_>>())), want: Box::new(|t, _| s(t.iter().map(|(k, v)| (k % 4 * 100 + k, v.a + 1)).collect::<BTreeMap<_, _>>().into_iter().collect::<Vec<_>>())) });
    }
    if on(p) {
        let ks = cx.derive(move |cx| { let mut v: Vec<u32> = cx.keys(rows).copied().collect(); v.sort(); (v, cx.len(rows)) });
        ck!("keys", ks, |t, _| s((t.keys().copied().collect::<Vec<_>>(), t.len())));
        let mem = cx.members(move |cx| cx.iter(rows).filter(|(_, v)| v.a > cx[k]).map(|(k, _)| *k).collect::<BTreeSet<u32>>());
        let is: Vec<_> = (0..8u32).map(|i| cx.derive(move |cx| mem.is(cx, &i))).collect();
        out.push(Check { name: format!("{tag}members"), get: Box::new(move |cx| s(is.iter().map(|d| cx[*d]).collect::<Vec<_>>())), want: Box::new(|t, k| s((0..8u32).map(|i| t.get(&i).is_some_and(|v| v.a > k)).collect::<Vec<_>>())) });
        let w = cx.which(move |cx| cx.iter(rows).map(|e| *e.0).max().unwrap_or(99));
        let is: Vec<_> = (0..8u32).map(|i| cx.derive(move |cx| w.is(cx, &i))).collect();
        out.push(Check { name: format!("{tag}which"), get: Box::new(move |cx| s(is.iter().map(|d| cx[*d]).collect::<Vec<_>>())), want: Box::new(|t, _| s((0..8u32).map(|i| t.keys().last() == Some(&i)).collect::<Vec<_>>())) });
    }
}

#[test]
fn models_and_chains() {
    let from: u64 = std::env::var("FROM").ok().and_then(|s| s.parse().ok()).unwrap_or(1);
    let n: u64 = std::env::var("SEEDS").ok().and_then(|s| s.parse().ok()).unwrap_or(60);
    for seed in from..from + n {
        root(|cx| {
            let r = &mut Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
            let span = [6u32, 12, 90][seed as usize % 3];
            let use_cells = seed % 4 != 0;
            let rows = if seed % 5 == 0 { cx.keyed_dense::<u32, Rec>(|k| *k) } else { cx.keyed::<u32, Rec>() };
            let k = cx.input(3i64); let mut kv = 3i64; let dummy = cx.derive(move |cx| cx[k]);
            let mut t = T::new();
            if r.below(2) == 0 { for i in 0..span / 2 { let v = rec(r); t.insert(i, v.clone()); cx.insert(rows, i, v); } }
            let mut checks = Vec::new();
            consumers(cx, rows, k, &mut checks, "", r);
            // field readers per key
            let mut runs: Vec<(u32, usize, Rc<Cell<u32>>, u32, String)> = vec![];
            type F = fn(&Cx, <Rec as Model>::Cells<Rec, Dynamic>) -> String;
            type W = fn(&Rec) -> String;
            let fields: [(F, W); 7] = [(|cx, c| s(&cx[c.a]), |r| s(&r.a)), (|cx, c| s(&cx[c.inner]), |r| s(&r.inner)), (|cx, c| s(&cx[c.inner.x]), |r| s(&r.inner.x)), (|cx, c| s(&cx[c.name]), |r| s(&r.name)), (|cx, c| s(&cx[c.mid.deep.flag]), |r| s(&r.mid.deep.flag)), (|cx, c| s(&cx[c.mid]), |r| s(&r.mid)), (|cx, c| s(&cx[c]), |r| s(&r))];
            let mut readers = vec![];
            let told: Rc<RefCell<BTreeMap<(u32, usize), Vec<String>>>> = Rc::default();
            if use_cells { for key in 0..6u32 { for f in 0..7 { if r.below(3) == 0 {
                let run = Rc::new(Cell::new(0)); let rr = run.clone(); let get = fields[f].0;
                let d = cx.derive(move |cx| { rr.set(rr.get() + 1); if cx.len(rows) > 1000 { return String::new(); } if cx.get(rows, &(key + 1000)).is_some() { return String::new(); }
                    let there = cx.untrack(|cx| cx.get(rows, &key).is_some());
                    // presence tracked through keys
                    let _ = cx.keys(rows).count();
                    if there { get(cx, cx.cells_of(rows, &key)) } else { "gone".into() } });
                readers.push((key, f, d));
                runs.push((key, f, run, 0, String::new()));
                if r.below(2) == 0 { let told = told.clone(); cx.effect(move |cx| cx[d].clone(), move |_, v| told.borrow_mut().entry((key, f)).or_default().push(v)); }
            } } } }
            let mut scopes: Vec<(Scope, Vec<Check>)> = vec![];
            let (mut copy, mut since) = (T::new(), 0);
            let read_every = [1, 2, 5, 40][seed as usize / 3 % 4];
            for step in 0..150 {
                let at = format!("seed {seed} step {step}");
                let ops = r.below(5);
                let tx = r.below(2) == 0;
                let mut body = |cx: &mut Cx, r: &mut Rng| for _ in 0..ops {
                    let key = r.below(span as u64) as u32;
                    match r.below(16) {
                        0..3 => { let v = rec(r); cx.insert(rows, key, v.clone()); t.insert(key, v); }
                        3..5 => { assert_eq!(cx.remove(rows, &key), t.remove(&key)); }
                        5 => { if let Some(v) = cx.get_mut(rows, &key) { v.a += 1; t.get_mut(&key).unwrap().a += 1; } }
                        6 => { let ks: Vec<u32> = (0..r.below(5)).map(|_| r.below(span as u64) as u32).collect(); cx.update_keys(rows, &ks, |_, v| v.inner.x += 1); for k in ks { if let Some(v) = t.get_mut(&k) { v.inner.x += 1; } } }
                        7 => { let m = r.below(9) as i64; if r.below(6) == 0 { let n = cx.retain(rows, |_, v| v.a != m); let b = t.len(); t.retain(|_, v| v.a != m); assert_eq!(n, b - t.len()); } }
                        8 if use_cells => if let Some(m) = t.get_mut(&key) { let c = cx.cells_of(rows, &key); cx[c.a] = r.below(9) as i64; m.a = cx[c.a]; }
                        9 if use_cells => if let Some(m) = t.get_mut(&key) { let c = cx.cells_of(rows, &key); let v = Inner { x: r.below(5) as u32, flag: r.below(2) == 0 }; if r.below(2) == 0 { cx[c.inner] = v.clone(); } else { cx.set(c.inner.__whole, v.clone()); } m.inner = v; }
                        10 if use_cells => if let Some(m) = t.get_mut(&key) { let c = cx.cells_of(rows, &key); let v = r.below(2) == 0; cx.set(c.mid.deep.flag, v); m.mid.deep.flag = v; }
                        11 if use_cells => if let Some(m) = t.get_mut(&key) { let c = cx.cells_of(rows, &key);
                            let RecMut { mut a, inner: InnerMut { mut flag, .. }, mut name, mid: MidMut { m: mut mm, deep: _, .. } } = cx.fields(c);
                            if *a > 3 { *a = 0; } if name.len() > 1 { name.clear() } *flag = !*flag; if *flag { *mm += 1; }
                            m.a = *a; m.name = name.clone(); m.inner.flag = *flag; m.mid.m = *mm; }
                        12 if use_cells => if let Some(m) = t.get_mut(&key) { let c = cx.cells_of(rows, &key); let v = rec(r); cx[c] = v.clone(); *m = v; }
                        13 => { kv = r.below(6) as i64; cx.set(k, kv); }
                        14 => { cx.touch(rows, [key]); }
                        _ => { if let Some(v) = cx.get(rows, &key) { assert_eq!(v, &t[&key]); } else { assert!(!t.contains_key(&key)); } }
                    }
                };
                if tx { cx.transaction(|cx| body(cx, r)); } else { body(cx, r); }
                let scoped = r.below(12);
                if scoped == 0 { let mut v = vec![]; let (sc, _) = cx.scope(|cx| consumers(cx, rows, k, &mut v, "scoped ", r)); scopes.push((sc, v)); }
                if scoped == 1 && !scopes.is_empty() { let i = r.below(scopes.len() as u64) as usize; let (sc, _) = scopes.swap_remove(i); cx.dispose(sc); }
                for c in checks.iter().chain(scopes.iter().flat_map(|e| &e.1)) { if r.below(read_every) == 0 { assert_eq!((c.get)(cx), (c.want)(&t, kv), "{} {at}", c.name); } }
                for (i, (key, f, d)) in readers.iter().enumerate() { if r.below(read_every) == 0 { assert_eq!(cx[*d], t.get(key).map_or("gone".into(), |v| fields[*f].1(v)), "field {f} of {key} {at}"); let _ = &runs[i]; } }
                if r.below(read_every) == 0 {
                    let (changed, now) = cx.changed_since(rows, since);
                    match changed { Some(ks) => for k in ks { match cx.get(rows, &k) { Some(v) => { copy.insert(k, v.clone()); } None => { copy.remove(&k); } } }, None => copy = cx.iter(rows).map(|(k, v)| (*k, v.clone())).collect() }
                    since = now; assert_eq!(copy, t, "log {at}");
                }
                if r.below(read_every) == 0 { cx.flush(); for ((key, f), v) in told.borrow().iter() { assert_eq!(v.last().unwrap(), &t.get(key).map_or("gone".into(), |v| fields[*f].1(v)), "effect {f} of {key} {at}"); assert!(v.windows(2).all(|w| w[0] != w[1]), "twice {at}"); } }
                #[cfg(feature = "oracle")]
                if r.below(8) == 0 { let _ = cx[dummy]; let bad = cx.__oracle(); assert!(bad.is_empty(), "{at}: {bad:?}"); }
            }
        });
    }
}
