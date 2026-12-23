//! Panics from the caller's clones, comparisons, destructors and rules at
//! random moments: after each, everything reads as a fresh computation would.
//! `SEEDS` runs more of them (`FROM` the first).
#![allow(clippy::all)]
use craft_planes::*;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

thread_local! {
    static FUSE: Cell<i64> = const { Cell::new(-1) };
    static KINDS: Cell<u32> = const { Cell::new(0) };
    static LIVE: RefCell<HashSet<u64>> = RefCell::default();
    static NEXT: Cell<u64> = const { Cell::new(1) };
    static BAD: RefCell<Vec<String>> = RefCell::default();
}
const CLONE: u32 = 1; const CMP: u32 = 2; const DROP: u32 = 4; const RULE: u32 = 8;
struct Fuse;
fn tick(kind: u32) {
    if KINDS.get() & kind == 0 || std::thread::panicking() { return; }
    let n = FUSE.get(); if n < 0 { return; }
    if n == 0 { FUSE.set(-1); if std::env::var("BT").is_ok() { eprintln!("PANIC kind {kind}\n{}", std::backtrace::Backtrace::force_capture()); } std::panic::resume_unwind(Box::new(Fuse)); }
    FUSE.set(n - 1);
}
fn bad(s: String) { BAD.with_borrow_mut(|b| b.push(s)); }
fn born() -> u64 { let n = NEXT.get(); NEXT.set(n + 1); LIVE.with_borrow_mut(|l| l.insert(n)); n }
macro_rules! tracked { ($T:ident) => {
    #[derive(Debug)] struct $T { v: u32, id: u64, heap: Box<u32> }
    impl $T { fn new(v: u32) -> Self { $T { v, id: born(), heap: Box::new(v) } } fn look(&self) -> u32 { if !LIVE.with_borrow(|l| l.contains(&self.id)) { bad(format!("{} read after drop: id {}", stringify!($T), self.id)); } else { assert_eq!(*self.heap, self.v); } self.v } }
    impl Clone for $T { fn clone(&self) -> Self { tick(CLONE); $T::new(self.look()) } }
    impl Drop for $T { fn drop(&mut self) { if !LIVE.with_borrow_mut(|l| l.remove(&self.id)) { bad(format!("{} dropped twice: id {}", stringify!($T), self.id)); std::mem::forget(std::mem::replace(&mut self.heap, Box::new(0))); return; } tick(DROP); } }
    impl PartialEq for $T { fn eq(&self, o: &Self) -> bool { tick(CMP); self.look() == o.look() } }
    impl Eq for $T {}
    impl PartialOrd for $T { fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> { Some(self.cmp(o)) } }
    impl Ord for $T { fn cmp(&self, o: &Self) -> std::cmp::Ordering { tick(CMP); self.look().cmp(&o.look()) } }
    impl Default for $T { fn default() -> Self { $T::new(0) } }
} }
tracked!(K); tracked!(V);

struct Rng(u64);
impl Rng { fn below(&mut self, n: u64) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 % n } }
type T = BTreeMap<u32, u32>;
struct Check { name: &'static str, get: Box<dyn Fn(&Cx) -> String>, want: Box<dyn Fn(&T, u32) -> String> }
fn s<X: std::fmt::Debug>(x: X) -> String { format!("{x:?}") }
fn pairs(t: &T, f: impl Fn(u32, u32) -> Option<u32>) -> Vec<(u32, u32)> { t.iter().filter_map(|(k, v)| f(*k, *v).map(|w| (*k, w))).collect() }

fn run(seed: u64, kinds: u32) -> Result<(), String> {
    KINDS.set(kinds); FUSE.set(-1);
    LIVE.with_borrow_mut(|l| l.clear()); BAD.with_borrow_mut(|b| b.clear());
    let err: RefCell<Option<String>> = RefCell::new(None);
    root(|cx| {
        let r = &mut Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let c = cx.keyed::<K, V>();
        let k = cx.input(3u32); let mut kv = 3u32;
        let mut t = T::new();
        let mut checks: Vec<Check> = vec![];
        macro_rules! ck { ($p:expr, $n:expr, $g:expr, $w:expr) => { checks.push(Check { name: $n, get: Box::new($g), want: Box::new($w) }) } }
        let p = |r: &mut Rng| r.below(100) < 45;
        if p(r) { let d = c.incremental_iter().map(|_, _, v: &V| { tick(RULE); v.look() }).sum(cx); ck!(0, "sum", move |cx| s(cx[d]), |t, _| s(t.values().sum::<u32>())); }
        if p(r) { let d = c.incremental_iter().filter(move |cx, _, v: &V| { tick(RULE); v.look() > cx[k] }).count(cx); ck!(0, "count", move |cx| s(cx[d]), |t, k| s(t.values().filter(|v| **v > k).count())); }
        if p(r) { let d = c.incremental_iter().max(cx); ck!(0, "max", move |cx| s(cx[d].as_ref().map(|(k, v)| (v.look(), k.look()))), |t, _| s(t.iter().map(|(k, v)| (*v, *k)).max())); }
        if p(r) { let d = c.incremental_iter().sort_by_key(|_, _, v: &V| { tick(RULE); v.clone() }).take(3).collect(cx); ck!(0, "sort", move |cx| s(cx[d].iter().map(|(k, v)| (v.look(), k.look())).collect::<Vec<_>>()), |t, _| { let mut v: Vec<_> = t.iter().map(|(k, v)| (*v, *k)).collect(); v.sort(); v.truncate(3); s(v) }); }
        if p(r) { let d = c.incremental_iter().sort_by(|a, b| { tick(RULE); b.cmp(a) }).collect(cx); ck!(0, "sort_by", move |cx| s(cx[d].iter().map(|(k, v)| (v.look(), k.look())).collect::<Vec<_>>()), |t, _| { let mut v: Vec<_> = t.iter().map(|(k, v)| (*v, *k)).collect(); v.sort_by_key(|e| (std::cmp::Reverse(e.0), e.1)); s(v) }); }
        if p(r) { let d = c.incremental_iter().reduce(cx, |a, b| { tick(RULE); V::new(a.look().wrapping_mul(1) ^ b.look()) }); ck!(0, "reduce", move |cx| s(cx[d].as_ref().map(|v| v.look())), |t, _| s(t.values().copied().reduce(|a, b| a ^ b))); }
        if p(r) { let d = c.incremental_iter().filter_map(|_, _, v: &V| { tick(RULE); (v.look() % 2 == 0).then(|| v.clone()) }).fold(cx, V::new(0), |a, b| { tick(RULE); V::new(a.look() + b.look()) }); ck!(0, "fold", move |cx| s(cx[d].look()), |t, _| s(t.values().filter(|v| *v % 2 == 0).sum::<u32>())); }
        if p(r) { let d = c.incremental_iter().map(|_, _, v: &V| { tick(RULE); v.look() as f64 }).sum(cx); ck!(0, "fsum", move |cx| s(cx[d]), |t, _| s(t.values().map(|v| *v as f64).sum::<f64>() + 0.0)); }
        if p(r) { let d = c.incremental_iter().filter_map(move |cx, _, v: &V| { tick(RULE); (v.look() >= cx[k]).then(|| v.clone()) }).collect(cx);
            ck!(0, "collect", move |cx| { let mut v: Vec<_> = cx.iter(d).map(|(k, v)| (k.look(), v.look())).collect(); v.sort(); s(v) }, |t, k| s(pairs(t, |_, v| (v >= k).then_some(v))));
            let e = d.incremental_iter().count(cx); ck!(0, "collect-count", move |cx| s(cx[e]), |t, k| s(t.values().filter(|v| **v >= k).count()));
            let m = cx.map(d, |_, _, v: &V| { tick(RULE); V::new(v.look() * 3) }); let q = m.incremental_iter().max(cx); ck!(0, "collect-map-max", move |cx| s(cx[q].as_ref().map(|(k, v)| (v.look(), k.look()))), |t, k| s(t.iter().filter(|e| *e.1 >= k).map(|(k, v)| (*v * 3, *k)).max())); }
        if p(r) { let m = cx.map(c, move |cx, _, v: &V| { tick(RULE); V::new(v.look() + cx[k]) });
            let d = m.incremental_iter().reduce(cx, |a, b| { tick(RULE); V::new(a.look() + b.look()) }); ck!(0, "map-reduce", move |cx| s(cx[d].as_ref().map(|v| v.look())), |t, k| s(t.values().map(|v| v + k).reduce(|a, b| a + b)));
            let d = m.incremental_iter().min(cx); ck!(0, "map-min", move |cx| s(cx[d].as_ref().map(|(k, v)| (v.look(), k.look()))), |t, k| s(t.iter().map(|(key, v)| (v + k, *key)).min()));
            let mm = cx.map(m, |_, _, v: &V| { tick(RULE); v.clone() }); ck!(0, "map-map", move |cx| { let mut v: Vec<_> = cx.map_iter(mm).map(|(k, v)| (k.look(), v.look())).collect(); v.sort(); s(v) }, |t, k| s(pairs(t, |_, v| Some(v + k)))); }
        if p(r) { let d = cx.project(move |cx, out: &mut Draft<'_, K, V, _, _>| { tick(RULE); match out.changed(cx, c) { Some(ks) => for key in ks { tick(RULE); match cx.get(c, &key) { Some(v) => out.insert(key, V::new(v.look() + 1)), None => out.remove(&key) } }, None => out.reconcile(cx.iter(c).map(|(k, v)| (k.clone(), V::new(v.look() + 1)))) } });
            ck!(0, "project", move |cx| { let mut v: Vec<_> = cx.iter(d).map(|(k, v)| (k.look(), v.look())).collect(); v.sort(); s(v) }, |t, _| s(pairs(t, |_, v| Some(v + 1))));
            let e = d.incremental_iter().map(|_, _, v: &V| v.look()).sum(cx); ck!(0, "project-sum", move |cx| s(cx[e]), |t, _| s(t.values().map(|v| v + 1).sum::<u32>())); }
        if p(r) { let d: Vec<_> = (0..4u32).map(|i| { let key = K::new(i); cx.derive(move |cx| { tick(RULE); cx.get(c, &key).cloned() }) }).collect(); ck!(0, "get", move |cx| s(d.iter().map(|d| cx[*d].as_ref().map(|v| v.look())).collect::<Vec<_>>()), |t, _| s((0..4).map(|i| t.get(&i).copied()).collect::<Vec<_>>())); }
        if p(r) { let d = cx.derive(move |cx| { tick(RULE); let mut v: Vec<u32> = cx.keys(c).map(|k| k.look()).collect(); v.sort(); (v, cx.len(c)) }); ck!(0, "keys", move |cx| s(&cx[d]), |t, _| s((t.keys().copied().collect::<Vec<_>>(), t.len()))); }
        if p(r) { let f = cx.family(move |cx, key: &K| { tick(RULE); V::new(cx.get(c, key).map_or(100, |v| v.look())) }); let d = cx.derive(move |cx| { tick(RULE); (0..6u32).map(|i| cx.at(f, &K::new(i)).look()).collect::<Vec<_>>() }); ck!(0, "family", move |cx| s(&cx[d]), |t, _| s((0..6).map(|i| t.get(&i).copied().unwrap_or(100)).collect::<Vec<_>>())); 
            ck!(0, "family-direct", move |cx| s((0..9u32).map(|i| cx.at(f, &K::new(i)).look()).collect::<Vec<_>>()), |t, _| s((0..9).map(|i| t.get(&i).copied().unwrap_or(100)).collect::<Vec<_>>())); }
        if p(r) { let m = cx.members(move |cx| { tick(RULE); cx.iter(c).filter(|(_, v)| v.look() > cx[k]).map(|(k, _)| k.clone()).collect::<BTreeSet<K>>() }); let d: Vec<_> = (0..5u32).map(|i| { let key = K::new(i); cx.derive(move |cx| { tick(RULE); m.is(cx, &key) }) }).collect(); ck!(0, "members", move |cx| s(d.iter().map(|d| cx[*d]).collect::<Vec<_>>()), |t, k| s((0..5).map(|i| t.get(&i).is_some_and(|v| *v > k)).collect::<Vec<_>>()));
            let w = cx.which(move |cx| { tick(RULE); cx.iter(c).map(|e| e.0.clone()).max().unwrap_or(K::new(77)) }); let d: Vec<_> = (0..5u32).map(|i| { let key = K::new(i); cx.derive(move |cx| { tick(RULE); w.is(cx, &key) }) }).collect(); ck!(0, "which", move |cx| s(d.iter().map(|d| cx[*d]).collect::<Vec<_>>()), |t, _| s((0..5).map(|i| t.keys().last() == Some(&i)).collect::<Vec<_>>())); }
        // Folds by group, over the entries and over a map's values.
        if p(r) {
            let by = move |cx: &Cx, _: &K, v: &V| { tick(RULE); K::new(v.look() % (cx[k] + 1)) };
            let grouped = |t: &T, k: u32| { let mut m = BTreeMap::<u32, Vec<(u32, u32)>>::new(); for (key, v) in t { m.entry(v % (k + 1)).or_default().push((*key, *v)); } m };
            let d = c.incremental_iter().group_by(by).count(cx);
            ck!(0, "group-count", move |cx| { let mut v: Vec<_> = cx.iter(d).map(|(g, n)| (g.look(), *n)).collect(); v.sort(); s(v) }, move |t, k| s(grouped(t, k).iter().map(|(g, i)| (*g, i.len())).collect::<Vec<_>>()));
            let d = c.incremental_iter().group_by(by).collect(cx);
            ck!(0, "group-collect", move |cx| { let mut v: Vec<_> = cx.iter(d).map(|(g, i)| (g.look(), i.iter().map(|(k, v)| (k.look(), v.look())).collect::<Vec<_>>())).collect(); v.sort(); s(v) }, move |t, k| s(grouped(t, k).into_iter().collect::<Vec<_>>()));

            let d = c.incremental_iter().group_by(by).max(cx);
            ck!(0, "group-max", move |cx| { let mut v: Vec<_> = cx.iter(d).map(|(g, (k, v))| (g.look(), v.look(), k.look())).collect(); v.sort(); s(v) }, move |t, k| s(grouped(t, k).iter().map(|(g, i)| { let (v, k) = i.iter().map(|(k, v)| (*v, *k)).max().unwrap(); (*g, v, k) }).collect::<Vec<_>>()));
        }
        if p(r) {
            let m = cx.map(c, move |cx, _, v: &V| { tick(RULE); V::new(v.look() + cx[k]) });
            let d = m.incremental_iter().collect(cx); ck!(0, "map-collect", move |cx| { let mut v: Vec<_> = cx.iter(d).map(|(k, v)| (k.look(), v.look())).collect(); v.sort(); s(v) }, |t, k| s(pairs(t, |_, v| Some(v + k))));
            let d = m.incremental_iter().sort_by_key(|_, _, v: &V| { tick(RULE); v.clone() }).take(3).collect(cx);
            ck!(0, "map-sort", move |cx| s(cx[d].iter().map(|(k, v)| (v.look(), k.look())).collect::<Vec<_>>()), |t, k| { let mut v: Vec<_> = t.iter().map(|(key, v)| (*v + k, *key)).collect(); v.sort(); v.truncate(3); s(v) });
        }
        // Filters after a window: what they leave out is in the order too.
        if p(r) {
            let sorted = |t: &T| { let mut v: Vec<_> = t.iter().map(|(k, v)| (*v, *k)).collect(); v.sort(); v };
            let d = c.incremental_iter().sort_by_key(|_, _, v: &V| { tick(RULE); v.clone() }).skip(1).filter(move |cx, _, v| { tick(RULE); v.look() > cx[k] }).take(3).filter_map(|_, _, v| { tick(RULE); (v.look() % 3 != 0).then(|| v.clone()) }).collect(cx);
            ck!(0, "cut", move |cx| s(cx[d].iter().map(|(k, v)| (v.look(), k.look())).collect::<Vec<_>>()), move |t, k| s(sorted(t).into_iter().skip(1).filter(|e| e.0 > k).take(3).filter(|e| e.0 % 3 != 0).collect::<Vec<_>>()));
            let m = cx.map(c, move |cx, _, v: &V| { tick(RULE); V::new(v.look() + cx[k]) });
            let d = m.incremental_iter().sort_by(|a, b| { tick(RULE); a.cmp(b) }).take(5).filter(|_, _, v| { tick(RULE); v.look() % 2 == 0 }).rev().skip(1).last(cx);
            ck!(0, "map-cut", move |cx| s(cx[d].as_ref().map(|(k, v)| (v.look(), k.look()))), move |t, k| s(sorted(t).into_iter().map(|e| (e.0 + k, e.1)).take(5).filter(|e| e.0 % 2 == 0).collect::<Vec<_>>().into_iter().rev().skip(1).last()));
        }
        // cells of V
        let inp = cx.input(V::new(1)); let mut iv = 1;
        let st: Vec<State<V>> = (0..70).map(|_| cx.state::<V>()).collect(); let mut sv = vec![0u32; 70];
        let w = cx.writable(move |cx| { tick(RULE); V::new(cx[inp].look() * 2) });
        // An effect and a binding: the last delivered is the value now.
        let told: Rc<RefCell<BTreeMap<&str, u32>>> = Rc::default();
        let a = told.clone(); cx.effect(move |cx| { tick(RULE); cx[inp].look() }, move |_, v| { a.borrow_mut().insert("effect", v); });
        type Tg = (Rc<RefCell<BTreeMap<&'static str, u32>>>, &'static str);
        let b = cx.bindings::<V, Tg>(|_, t, v| { t.0.borrow_mut().insert(t.1, v.look()); });
        let _ = catch_unwind(AssertUnwindSafe(|| { cx.bind(b, (told.clone(), "binding"), move |cx| { tick(RULE); V::new(cx[w].look() + 1) }); }));
        let dbg = std::env::var("DBG").is_ok();
        let span = [4u32, 10, 300][seed as usize % 3];
        let (mut copy, mut since) = (T::new(), 0);
        for step in 0..60 {
            let at = format!("seed {seed} kinds {kinds} step {step}");
            macro_rules! must { ($c:expr, $($m:tt)*) => { if !$c { *err.borrow_mut() = Some(format!($($m)*)); return; } } }
            for _ in 0..1 + r.below(4) {
                let key = r.below(span as u64) as u32; let val = r.below(50) as u32;
                let arm = if r.below(3) == 0 { r.below([4, 20, 80][step % 3]) as i64 } else { -1 };
                let before = t.clone();
                let mut touched = vec![key];
                let (kk, vv) = (K::new(key), V::new(val));
                let op = r.below(12); let i = r.below(70) as usize; let nk = r.below(8) as u32;
                let many: Vec<u32> = (0..4).map(|_| r.below(span as u64) as u32).collect();
                let ks: Vec<K> = many.iter().map(|k| K::new(*k)).collect();
                let tx = r.below(3) == 0;
                FUSE.set(arm);
                let go = AssertUnwindSafe(|| { let f = |cx: &mut Cx| match op {
                    0..4 => { cx.insert(c, kk, vv); }
                    4..6 => { let v = cx.remove(c, &kk); if v.is_some() { v.as_ref().unwrap().look(); } }
                    6 => { cx.update_keys(c, &ks, |_, v| { tick(RULE); *v = V::new(v.look() + 1); }); }
                    7 => { cx.set(k, nk); }
                    8 => { cx.set(st[i], vv); }
                    9 => { cx.set(inp, vv); }
                    10 => { cx.set(w, vv); }
                    _ => { cx.retain(c, |_, v| { tick(RULE); v.look() != val }); }
                }; if tx { cx.transaction(f) } else { f(cx) } });
                let ok = catch_unwind(go).is_ok(); if dbg { eprintln!("step {step} op {op} key {key} val {val} many {many:?} nk {nk} tx {tx} arm {arm} ok {ok}"); }
                let out = FUSE.get(); FUSE.set(-1); let _ = out;
                // What the graph holds now is the truth.
                t = cx.iter(c).map(|(k, v)| (k.look(), v.look())).collect();
                if op == 6 { touched.extend(&many); }
                if op == 11 { touched.extend(before.iter().filter(|e| *e.1 == val).map(|e| *e.0)); }
                for x in before.keys().chain(t.keys()) { if !touched.contains(x) { must!(before.get(x) == t.get(x), "entry {x} moved by op {op} on {key}, {at}"); } }
                match op { 0..4 => must!(if ok { t.get(&key) == Some(&val) } else { t.get(&key) == Some(&val) || t.get(&key) == before.get(&key) }, "insert, {at}: ok {ok} {:?}", t.get(&key)), 4..6 => must!(if ok { !t.contains_key(&key) } else { true }, "remove {at}"), _ => {} }
                kv = cx[k];
                if op == 8 && ok { sv[i] = val; }
                if op == 8 { let now = cx[st[i]].look(); must!(now == sv[i] || now == val, "state {i} is {now}, {at}"); sv[i] = now; }
                iv = cx[inp].look();
            }
            for (i, v) in sv.iter().enumerate() { let now = cx[st[i]].look(); must!(now == *v, "state {i}: {now}, not {v}, {at}"); }
            // Reads that may panic, then the same without.
            for c in &checks {
                if r.below(2) == 0 { continue; }
                if r.below(3) == 0 { FUSE.set(r.below(30) as i64); let x = catch_unwind(AssertUnwindSafe(|| (c.get)(cx))).is_ok(); if dbg { eprintln!("  read {} ok {x}", c.name); } FUSE.set(-1); }
                let got = catch_unwind(AssertUnwindSafe(|| (c.get)(cx))); if dbg { eprintln!("  {}: {got:?}", c.name); }
                let want = (c.want)(&t, kv);
                must!(got.as_ref().ok() == Some(&want), "{}: got {got:?}, want {want}, {at}", c.name);
            }
            if r.below(3) == 0 {
                FUSE.set(if r.below(2) == 0 { r.below(40) as i64 } else { -1 });
                let ch = catch_unwind(AssertUnwindSafe(|| cx.changed_since(c, since)));
                FUSE.set(-1);
                if let Ok((changed, now)) = ch {
                    match changed { Some(ks) => for k in ks { match cx.get(c, &k) { Some(v) => { copy.insert(k.look(), v.look()); } None => { copy.remove(&k.look()); } } }, None => copy = t.clone() }
                    since = now; must!(copy == t, "log {at}: {copy:?} {t:?}");
                }
            }
            if r.below(3) == 0 {
                if r.below(2) == 0 { FUSE.set(r.below(20) as i64); let _ = catch_unwind(AssertUnwindSafe(|| cx.flush())); FUSE.set(-1); }
                cx.flush();
                let wv = cx[w].look();
                must!(told.borrow().get("effect") == Some(&iv), "effect told {:?}, not {iv}, {at}", told.borrow());
                must!(told.borrow().get("binding") == Some(&(wv + 1)), "binding told {:?}, not {wv}+1, {at}", told.borrow());
            }
            if kinds & DROP == 0 { #[cfg(feature = "oracle")] { let e = cx.effect_free(); let _ = e; let bad = cx.__oracle(); let bad: Vec<_> = bad.into_iter().filter(|b| !b.contains("not its rule") && !b.contains("not indexed to it")).collect(); must!(bad.is_empty(), "oracle {at}: {bad:?}"); } }
            let b = BAD.with_borrow(|b| b.first().cloned()); must!(b.is_none(), "{} {at}", b.unwrap());
        }
    });
    if let Some(e) = err.take() { return Err(e); }
    let b = BAD.with_borrow(|b| b.first().cloned()); if let Some(b) = b { return Err(format!("{b} at the end, seed {seed} kinds {kinds}")); }
    Ok(())
}
trait Nop { fn effect_free(&self) {} } impl Nop for Cx {}

#[test]
fn panics_then_use() {
    let e = |n: &str, d: u64| std::env::var(n).ok().and_then(|s| s.parse().ok()).unwrap_or(d);
    let kinds = e("KINDS", 0) as u32;
    let mut found = 0;
    for seed in e("FROM", 1)..e("FROM", 1) + e("SEEDS", 60) {
        for kinds in if kinds == 0 { vec![CLONE, CMP, RULE, DROP] } else { vec![kinds] } {
            match catch_unwind(|| run(seed, kinds)) { Ok(Ok(())) => {} Ok(Err(m)) => { found += 1; eprintln!("FAIL {m}"); } Err(p) => { found += 1; eprintln!("FAIL panic seed {seed} kinds {kinds}: {:?}", p.downcast_ref::<String>().map(|s| s.as_str()).or(p.downcast_ref::<&str>().copied())); } }
            if found > e("MAX", 12) { panic!("enough"); }
        }
    }
    assert_eq!(found, 0);
}
