//! Group keys, items and sort keys whose clones, comparisons and
//! destructors panic, in every fold of `group_by` and after it.
#![allow(clippy::all, unused)]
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
tracked!(G); tracked!(V);
struct Rng(u64);
impl Rng { fn below(&mut self, n: u64) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 % n } }
type M = BTreeMap<u32, u32>;
type Check = (&'static str, Box<dyn Fn(&Cx, &M, u32) -> Result<(), String>>);
fn groups(m: &M, w: u32) -> BTreeMap<u32, Vec<(u32, u32)>> { let mut g = BTreeMap::<u32, Vec<(u32, u32)>>::new(); for (k, v) in m { if v % 5 != 4 { g.entry((v + w) % 4).or_default().push((*k, *v)); } } g }
fn same<T: PartialEq + std::fmt::Debug>(got: T, want: T) -> Result<(), String> { if got == want { Ok(()) } else { Err(format!("got {got:?} want {want:?}")) } }
fn run(seed: u64) {
    LIVE.with_borrow_mut(|l| l.clear()); FUSE.set(-1); KINDS.set(0);
    root(|cx| {
        let r = &mut Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let rows = cx.keyed::<u32, V>();
        let w = cx.input(0u32);
        let mut m = M::new(); let mut wv = 0;
        let mut checks: Vec<Check> = vec![];
        let map = cx.map(rows, |_, _, v: &V| { tick(RULE); V::new(v.look()) });
        macro_rules! all { ($s:expr) => {{
            macro_rules! by { () => { $s.incremental_iter().filter(|_, _, v: &V| { tick(RULE); v.look() % 5 != 4 }).group_by(move |cx, _, v: &V| { tick(RULE); G::new((v.look() + cx[w]) % 4) }) } }
            macro_rules! g { ($n:literal, $h:expr, $got:expr, $want:expr) => {{ let h = $h; checks.push(($n, Box::new(move |cx, m, w| { let got: BTreeMap<u32, _> = cx.iter(h).map(|(g, v)| (g.look(), $got(v))).collect(); same(got, groups(m, w).iter().map(|(g, l)| (*g, $want(l))).collect()) }))) }} }
            type L = Vec<(u32, u32)>;
            g!("count", by!().count(cx), |v: &usize| *v, |l: &L| l.len());
            g!("max", by!().max(cx), |v: &(u32, V)| (v.0, v.1.look()), |l: &L| *l.iter().max_by_key(|e| (e.1, e.0)).unwrap());
            g!("min", by!().min(cx), |v: &(u32, V)| (v.0, v.1.look()), |l: &L| *l.iter().min_by_key(|e| (e.1, e.0)).unwrap());
            g!("fold", by!().fold(cx, V::new(0), |a, b| { tick(RULE); V::new(a.look() + b.look()) }), |v: &V| v.look(), |l: &L| l.iter().map(|e| e.1).sum::<u32>());
            g!("reduce", by!().reduce(cx, |a, b| { tick(RULE); V::new(a.look() ^ b.look()) }), |v: &V| v.look(), |l: &L| l.iter().map(|e| e.1).fold(0, |a, b| a ^ b));
            g!("collect", by!().collect(cx), |v: &Vec<(u32, V)>| v.iter().map(|e| (e.0, e.1.look())).collect::<Vec<_>>(), |l: &L| l.clone());
            let lists = by!().fold(cx, V::new(0), |a, b| V::new(a.look() + b.look()));
            let on = lists.incremental_iter().sort_by_key(|_, g, v| { tick(RULE); V::new(1000 - v.look()) }).map(|_, _, v| V::new(v.look() + 1)).take(3).collect(cx);
            let on2 = lists.incremental_iter().sort_by(|a, b| b.cmp(a)).skip(1).collect(cx);
            checks.push(("on", Box::new(move |cx, m, w| { let mut l: Vec<_> = groups(m, w).iter().map(|(g, l)| (*g, l.iter().map(|e| e.1).sum::<u32>())).collect(); l.sort_by_key(|e| (1000 - e.1, e.0));
                same(cx[on2].iter().map(|e| (e.0.look(), e.1.look())).collect::<Vec<_>>(), l.iter().skip(1).copied().collect())?;
                same(cx[on].iter().map(|e| (e.0.look(), e.1.look())).collect::<Vec<_>>(), l.into_iter().take(3).map(|e| (e.0, e.1 + 1)).collect()) })));
        }} }
        all!(rows); all!(map);
        let c = map.incremental_iter().collect(cx);
        checks.push(("map collect", Box::new(move |cx, m, _| same(cx.iter(c).map(|(k, v)| (*k, v.look())).collect::<M>(), m.clone()))));
        for step in 0..60 {
            for _ in 0..r.below(4) {
                let (k, v) = (r.below(9) as u32, r.below(12) as u32);
                match r.below(8) { 0..=2 => { cx.remove(rows, &k); m.remove(&k); } 3 => { wv = v % 3; cx.set(w, wv); } _ => { cx.insert(rows, k, V::new(v)); m.insert(k, v); } }
            }
            for (name, check) in &checks {
                if r.below(3) == 0 { continue; }
                if r.below(3) == 0 { KINDS.set(1 + r.below(15) as u32); FUSE.set(r.below(60) as i64); let _ = catch_unwind(AssertUnwindSafe(|| check(cx, &m, wv))); FUSE.set(-1); KINDS.set(0); }
                if r.below(4) == 0 { continue; }
                let got = check(cx, &m, wv);
                BAD.with_borrow_mut(|b| assert!(b.is_empty(), "seed {seed} step {step} {name}: {b:?}"));
                if let Err(e) = got { panic!("seed {seed} step {step} {name}: {e}"); }
            }
        }
    });
    BAD.with_borrow_mut(|b| assert!(b.is_empty(), "seed {seed} at the end: {b:?}"));
}
#[test] fn panics() { let g = |n: &str, d| std::env::var(n).ok().and_then(|s| s.parse().ok()).unwrap_or(d); let from = g("FROM", 1); for s in from..from + g("SEEDS", 100) { run(s) } }
