//! Screens (scopes) made and ended from the outside, effects, handlers and
//! cleanups; what outlives them watches and reads them.
#![allow(clippy::all)]
use craft_planes::*;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

#[derive(PartialEq, Clone, Debug, Model)]
pub struct Inner { pub x: u32, pub y: u32 }
#[derive(PartialEq, Clone, Debug, Model)]
pub struct Rec { pub a: u32, #[model] pub inner: Inner, pub n: u32 }

struct Rng(u64);
impl Rng { fn below(&mut self, n: u64) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 11) % n } }

#[derive(Clone, Copy)]
struct H { scope: Scope, a: Input<u32>, m: RecCells<Rec>, c: Keyed<u32, Rec>, sum: Derived<u32>, p: Projection<u32, u32>, fam: Family<u32, u32>, wh: Which<u32>, col: Projection<u32, u32>, map: Map<u32, u32>, kill: Handler<u32>, d: Derived<u32> , big: Derived<u64>}

#[derive(Clone)]
struct T { a: u32, m: Rec, c: BTreeMap<u32, Rec>, parent: Option<usize>, alive: bool, since: u64, copy: BTreeMap<u32, Rec>, link: Option<usize>, ls: Option<Scope> }

struct Shared { ended: RefCell<Vec<usize>>, live: Cell<i64> }

fn screen(cx: &mut Cx, i: usize, sh: Rc<Shared>, ends: Input<Vec<usize>>, t: &T, r: &mut Rng) -> H {
    let scope = cx.this().unwrap();
    let (e, l) = (sh.clone(), sh.clone());
    sh.live.set(sh.live.get() + 1);
    // A cleanup may end another screen: its parent, a child, any.
    if let Some(s) = t.ls { cx.on_cleanup(move |cx| cx.dispose(s)); }
    cx.on_cleanup(move |cx| { e.ended.borrow_mut().push(i); cx[ends].push(i); l.live.set(l.live.get() - 1); });
    let a = cx.input(t.a);
    let m = cx.model(t.m.clone());
    let c = cx.keyed::<u32, Rec>();
    let forget = r.below(2) == 0;
    let sum = c.incremental_iter().map(|_, _, v| v.a + v.inner.x).sum(cx);
    let p = cx.project(move |cx, out: &mut Draft<u32, u32>| match out.changed(cx, c) {
        None => { let all: Vec<_> = cx.iter(c).map(|(k, v)| (*k, v.inner.y)).collect(); out.reconcile(all) }
        Some(ks) => for k in ks { match cx.get(c, &k) { Some(v) => out.insert(k, v.inner.y), None => out.remove(&k) } }
    });
    let fam = cx.family(move |cx, k: &u32| cx[a] + k + cx[m.n]);
    if forget { cx.forget_when_unread(fam); }
    let wh = cx.which(move |cx| cx[a] % 5);
    let col = c.incremental_iter().filter(|_, _, v| v.a % 2 == 0).map(move |cx, k, v| v.a + k + cx[m.a]).collect(cx);
    let map = cx.map(c, move |cx, k, v| v.n + k + cx[a]);
    let kill = cx.handler(move |cx, v: &u32| { cx[a] = *v; cx.dispose(scope); });
    let d = cx.derive(move |cx| cx[m.inner.x] + cx[sum]);
    let big = cx.derive(move |cx| big(cx, a, m, c, p, fam, wh, col, map));
    for (k, v) in &t.c { cx.insert(c, *k, v.clone()); }
    H { scope, a, m, c, sum, p, fam, wh, col, map, kill, d, big }
}
fn mix(h: u64, v: u64) -> u64 { (h ^ v).wrapping_mul(0x100000001b3).rotate_left(17) }
fn big(cx: &Cx, a: Input<u32>, m: RecCells<Rec>, c: Keyed<u32, Rec>, p: Projection<u32, u32>, fam: Family<u32, u32>, wh: Which<u32>, col: Projection<u32, u32>, map: Map<u32, u32>) -> u64 {
    let mut h = cx[a] as u64;
    h = mix(h, cx[m.inner.y] as u64);
    for k in cx.keys_in_order(c) { let e = cx.cells_of(c, &k); h = mix(h, (k * 100 + cx[e.inner.x]) as u64); }
    for k in cx.keys_in_order(p) { h = mix(h, (k * 100 + cx.get(p, &k).unwrap()) as u64); }
    for k in cx.keys_in_order(col) { h = mix(h, (k * 100 + cx.get(col, &k).unwrap()) as u64); }
    for k in 0..6 { h = mix(h, cx.map_get(map, &k).map_or(7, |v| *v as u64)); }
    for k in [cx[a], 3] { h = mix(h, *cx.at(fam, &k) as u64); }
    for k in 0..5 { h = mix(h, wh.is(cx, &k) as u64); }
    h
}
fn want(t: &T) -> u64 {
    let mut h = t.a as u64;
    h = mix(h, t.m.inner.y as u64);
    for (k, v) in &t.c { h = mix(h, (k * 100 + v.inner.x) as u64); }
    for (k, v) in &t.c { h = mix(h, (k * 100 + v.inner.y) as u64); }
    for (k, v) in &t.c { if v.a % 2 == 0 { h = mix(h, (k * 100 + v.a + k + t.m.a) as u64); } }
    for k in 0..6 { h = mix(h, t.c.get(&k).map_or(7, |v| (v.n + k + t.a) as u64)); }
    for k in [t.a, 3] { h = mix(h, (t.a + k + t.m.n) as u64); }
    for k in 0..5 { h = mix(h, (t.a % 5 == k) as u64); }
    h
}
fn rec(r: &mut Rng) -> Rec { Rec { a: r.below(7) as u32, inner: Inner { x: r.below(5) as u32, y: r.below(5) as u32 }, n: r.below(4) as u32 } }

struct Watch { target: usize, kind: u32, key: u32, told: Rc<Cell<u32>>, last: Option<u64>, e: Effect, dead: bool }
fn watched(t: &T, kind: u32, key: u32) -> Option<u64> {
    let sum = t.c.values().map(|v| v.a + v.inner.x).sum::<u32>();
    Some(match kind { 0 => t.a as u64, 1 => t.m.inner.x as u64, 2 => sum as u64, 3 => (t.m.inner.x + sum) as u64, 4 => want(t), 5 => t.m.a as u64 | (t.m.inner.x as u64) << 8 | (t.m.inner.y as u64) << 16 | (t.m.n as u64) << 24, 6 => t.c.get(&key)?.inner.y as u64, _ => unreachable!() })
}

fn run(seed: u64) {
    let r = &mut Rng(seed.wrapping_mul(0x9E3779B97F4A7C15) | 1);
    for _ in 0..5 { r.below(2); }
    let steps = 40 + r.below(80);
    root(|cx| {
        let sh = Rc::new(Shared { ended: RefCell::default(), live: Cell::new(0) });
        let ends = cx.input(Vec::<usize>::new());
        let mut hs: Vec<H> = vec![]; let mut ts: Vec<T> = vec![];
        // An effect at the root that ends scopes asked of it, and makes one.
        let ask = cx.input(None::<Scope>);
        cx.effect(move |cx| cx[ask].map(|s| (s,)).map(|s| Same(s.0)), move |cx, s| if let Some(s) = s { cx.dispose(s.0); });
        // One that ends a screen, uses it once more, and makes another in its place.
        let swap = cx.input(None::<(H2, usize, u64)>);
        let made: Rc<RefCell<Option<(H, T)>>> = Rc::default();
        let (mk, s3) = (made.clone(), sh.clone());
        cx.effect(move |cx| cx[swap].map(|s| SameS(s.0, s.1, s.2)), move |cx, s| if let Some(SameS(H2(h), i, seed)) = s {
            let r = &mut Rng(seed | 1);
            cx.dispose(h.scope);
            // What a flush keeps until its end.
            cx.insert(h.c, 1, rec(r)); cx.insert(h.c, 7, rec(r)); cx.remove(h.c, &1);
            cx[h.a] = 5; cx[h.m.inner.x] = 7;
            let mut t = T { a: r.below(9) as u32, m: rec(r), c: BTreeMap::new(), parent: None, alive: true, since: 0, copy: BTreeMap::new(), link: None, ls: None };
            for _ in 0..r.below(4) { t.c.insert(r.below(6) as u32, rec(r)); }
            let new = cx.scope(|cx| screen(cx, i, s3.clone(), ends, &t, r)).1;
            if r.below(2) == 0 { cx.insert(h.c, 2, rec(r)); cx[h.m.n] = 3; let _ = cx.changed_since(h.c, 0); }
            assert!(!cx.is_alive(h.a) && cx.is_alive(new.a));
            *mk.borrow_mut() = Some((new, t));
        });
        let told_ends = Rc::new(RefCell::new(vec![]));
        let te = told_ends.clone();
        cx.effect(move |cx| cx[ends].clone(), move |_, v| *te.borrow_mut() = v);
        let mut watches: Vec<Watch> = vec![];
        let current = cx.input(None::<H2>);
        // A survivor that reads whatever screen is shown.
        let shown = cx.derive(move |cx| match cx[current] { Some(H2(h)) if cx.is_alive(h.a) => Some(mix(cx[h.big], cx[h.d] as u64)), _ => None });
        let mut cur: Option<usize> = None;
        let mut clean = true;
        for step in 0..steps {
            let at = format!("seed {seed} step {step}");
            let tx = r.below(3) == 0;
            let n_ops = if tx { 1 + r.below(5) } else { 1 };
            let mut body = |cx: &mut Cx, r: &mut Rng, hs: &mut Vec<H>, ts: &mut Vec<T>, watches: &mut Vec<Watch>, cur: &mut Option<usize>| for _ in 0..n_ops {
                let live: Vec<usize> = (0..ts.len()).filter(|&i| ts[i].alive).collect();
                let kill = |ts: &mut Vec<T>, i: usize| { ts[i].alive = false; loop { let mut more = false; for j in 0..ts.len() { if ts[j].alive && (ts[j].parent.is_some_and(|p| !ts[p].alive) || (0..ts.len()).any(|k| !ts[k].alive && ts[k].link == Some(j))) { ts[j].alive = false; more = true; } } if !more { break; } } };
                let op = r.below(20);
                if live.is_empty() || (op < 3 && live.len() < 6) {
                    let parent = if live.is_empty() || r.below(2) == 0 { None } else { Some(live[r.below(live.len() as u64) as usize]) };
                    let mut t = T { a: r.below(9) as u32, m: rec(r), c: BTreeMap::new(), parent, alive: true, since: 0, copy: BTreeMap::new(), link: None, ls: None };
                    for _ in 0..r.below(4) { t.c.insert(r.below(6) as u32, rec(r)); }
                    let i = ts.len(); let s2 = sh.clone();
                    if !live.is_empty() && r.below(4) == 0 { let j = live[r.below(live.len() as u64) as usize]; t.link = Some(j); t.ls = Some(hs[j].scope); }
                    let h = match parent { None => cx.scope(|cx| screen(cx, i, s2, ends, &t, r)).1, Some(p) => { let ps = hs[p].scope; if r.below(2) == 0 { cx.scope_in(ps, |cx| screen(cx, i, s2, ends, &t, r)).1 } else { cx.enter(ps, |cx| cx.scope(|cx| screen(cx, i, s2, ends, &t, r)).1).unwrap() } } };
                    hs.push(h); ts.push(t);
                    continue;
                }
                let i = live[r.below(live.len() as u64) as usize];
                let h = hs[i];
                match op {
                    3 if !tx && r.below(2) == 0 => { cx[swap] = Some((H2(h), ts.len(), r.below(1 << 40))); cx.flush(); kill(ts, i); let (h, t) = made.borrow_mut().take().unwrap(); hs.push(h); ts.push(t); }
                    0..4 => { match r.below(3) { 0 => cx.dispose(h.scope), 1 => { assert!(cx.call(h.kill, &3)); } _ => { cx[ask] = Some(h.scope); if tx || true { /* ends at the flush */ if !tx { cx.flush(); } else { cx.dispose(h.scope) } } } } kill(ts, i); }
                    4 => { let v = r.below(9) as u32; if r.below(2) == 0 { cx.set(h.a, v) } else { cx[h.a] = v } ts[i].a = v; }
                    5 => { let v = r.below(5) as u32; cx.set(h.m.inner.x, v); ts[i].m.inner.x = v; }
                    6 => { let v = rec(r); cx[h.m] = v.clone(); ts[i].m = v; }
                    7 => { let mut f = cx.fields(h.m); *f.n += 1; *f.inner.y ^= 1; drop(f); ts[i].m.n += 1; ts[i].m.inner.y ^= 1; }
                    8..11 => { let (k, v) = (r.below(6) as u32, rec(r)); cx.insert(h.c, k, v.clone()); ts[i].c.insert(k, v); }
                    11..13 => { let k = r.below(6) as u32; assert_eq!(cx.remove(h.c, &k), ts[i].c.remove(&k)); }
                    13 => { let k = r.below(6) as u32; if let Some(v) = ts[i].c.get_mut(&k) { let e = cx.cells_of(h.c, &k); let y = r.below(5) as u32; cx[e.inner.y] = y; v.inner.y = y; } }
                    14 | 15 => {
                        let kind = r.below(7) as u32; let key = r.below(6) as u32;
                        if kind == 6 && !ts[i].c.contains_key(&key) { continue; }
                        let told = Rc::new(Cell::new(0)); let n = told.clone(); let f = move |_: &mut Cx| n.set(n.get() + 1);
                        let e = match kind { 0 => cx.on_change(h.a, f), 1 => cx.on_change(h.m.inner.x, f), 2 => cx.on_change(h.sum, f), 3 => cx.on_change(h.d, f), 4 => cx.on_change(h.big, f), 5 => cx.on_change(h.m.__whole, f), _ => { let e = cx.cells_of(h.c, &key); cx.on_change(e.inner.y, f) } };
                        watches.push(Watch { target: i, kind, key, told, last: None, e, dead: false });
                    }
                    16 => { *cur = Some(i); cx[current] = Some(H2(h)); }
                    17 => if !watches.is_empty() { let w = r.below(watches.len() as u64) as usize; let w = watches.swap_remove(w); cx.dispose(w.e); }
                    18 => { cx.forget_unread(h.fam); }
                    _ => { let (ch, now) = cx.changed_since(h.c, ts[i].since); let t = &mut ts[i]; match ch { Some(ks) => for k in ks { match cx.get(h.c, &k) { Some(v) => { t.copy.insert(k, v.clone()); } None => { t.copy.remove(&k); } } }, None => t.copy = cx.iter(h.c).map(|(k, v)| (*k, v.clone())).collect() } t.since = now; assert_eq!(t.copy, t.c, "{at}"); }
                }
            };
            if tx { cx.transaction(|cx| body(cx, r, &mut hs, &mut ts, &mut watches, &mut cur)); } else { body(cx, r, &mut hs, &mut ts, &mut watches, &mut cur); if r.below(2) == 0 { cx.flush(); } else { clean = false; continue; } }
            // Flushed.
            cx.flush();
            for (i, t) in ts.iter().enumerate() {
                assert_eq!(cx.is_live(hs[i].scope), t.alive, "{at}");
                assert_eq!(cx.is_alive(hs[i].a), t.alive, "{at} a of {i}");
                assert_eq!(cx.is_alive(hs[i].c), t.alive, "{at} c of {i}");
                assert_eq!(cx.is_alive(hs[i].m.inner.x), t.alive, "{at}");
                assert_eq!(cx.has_handler(hs[i].kill), t.alive, "{at}");
                assert_eq!(sh.ended.borrow().iter().filter(|&&j| j == i).count(), !t.alive as usize, "{at}");
                if t.alive && r.below(3) == 0 { let h = hs[i]; assert_eq!(cx[h.big], want(t), "{at} big of {i}"); assert_eq!(cx[h.d] as u64, watched(t, 3, 0).unwrap(), "{at}"); }
            }
            assert_eq!(*told_ends.borrow(), *sh.ended.borrow(), "{at}");
            assert_eq!(sh.live.get() as usize, ts.iter().filter(|t| t.alive).count());
            if let Some(c) = cur && ts[c].alive { assert_eq!(cx[shown], Some(mix(want(&ts[c]), watched(&ts[c], 3, 0).unwrap())), "{at}"); }
            for w in &mut watches {
                let t = &ts[w.target]; let n = w.told.replace(0);
                let now = if t.alive && !w.dead { watched(t, w.kind, w.key) } else { None };
                if w.kind == 6 { if now.is_none() { w.dead = true; } if w.dead { w.last = None; continue; } }
                if now.is_none() { assert_eq!(n, if w.last.is_none() { 0 } else { n }, "{at}: told of a cell gone"); w.last = None; assert!(n <= 1); if !t.alive && w.dead { assert_eq!(n, 0, "{at}"); } w.dead = true; continue; }
                if let Some(last) = w.last { if Some(last) != now { assert!(n >= 1, "{at}: kind {} missed", w.kind); } else if clean && !tx && matches!(w.kind, 2 | 3 | 4) { assert!(n == 0, "{at}: kind {} told of nothing", w.kind); } }
                w.last = now;
            }
            clean = true;
            #[cfg(feature = "oracle")]
            if r.below(6) == 0 && cur.is_none_or(|c| ts[c].alive) { let bad = cx.__oracle(); assert!(bad.is_empty(), "{at}: {bad:?}"); }
        }
    });
}
#[derive(Clone, Copy)] struct H2(H);
#[derive(Clone, Copy)] struct Same(Scope);
#[derive(Clone, Copy)] struct SameS(H2, usize, u64);
impl PartialEq for SameS { fn eq(&self, _: &Self) -> bool { false } }
impl PartialEq for Same { fn eq(&self, _: &Self) -> bool { false } }

#[test]
fn life() {
    let n = |k: &str, d: u64| std::env::var(k).ok().and_then(|s| s.parse().ok()).unwrap_or(d);
    let from = n("FROM", 0);
    for seed in from..from + n("SEEDS", 300) { run(seed); }
}
