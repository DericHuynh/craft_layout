//! Random resources (some asking about another's answer), plain async
//! cells, scopes disposed in flight, reloads, actions, instant answers:
//! no effect sees an input with the answer to another question, and at
//! rest all is as computed from scratch, nothing pending, nothing left.
//! FEAT picks the features (bits), FROM and N the seeds, OPS the length.
#![cfg(feature = "oracle")]
#![allow(dead_code)]
use craft_planes::*;
use rand::{rngs::StdRng, Rng, SeedableRng, seq::{SliceRandom, IndexedRandom}};
use std::cell::{Cell, RefCell};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

/// Answer: (resource, question, db when asked)
type Ans = (u32, u32, u32);
#[derive(Default)] struct Sv { dead: std::collections::BTreeSet<usize>,  waiting: Vec<(u64, Waker)>, open: std::collections::BTreeSet<u64>, next: u64, db: u32, instant: bool, live: i64 }
type Server = Rc<RefCell<Sv>>;
struct Wait { s: Server, id: u64, instant: bool }
fn wait(s: &Server) -> Wait { let mut v = s.borrow_mut(); v.next += 1; v.live += 1; let (id, instant) = (v.next, v.instant); drop(v); Wait { s: s.clone(), id, instant } }
impl Future for Wait { type Output = (); fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
    if self.instant { return Poll::Ready(()) }
    let mut v = self.s.borrow_mut(); if v.open.remove(&self.id) { return Poll::Ready(()) }
    let id = self.id; v.waiting.retain(|w| w.0 != id); v.waiting.push((id, cx.waker().clone())); Poll::Pending } }
impl Drop for Wait { fn drop(&mut self) { let mut v = self.s.borrow_mut(); let id = self.id; v.live -= 1; v.open.remove(&id); if v.next % 3 != 0 { v.waiting.retain(|w| w.0 != id) } } }
fn release(s: &Server, rng: &mut StdRng, all: bool) { let mut w = { let mut v = s.borrow_mut(); let k = if all { v.waiting.len() } else { rng.random_range(0..=v.waiting.len().min(3)) }; v.waiting.shuffle(rng); let ws: Vec<_> = v.waiting.drain(..k).collect(); for x in &ws { v.open.insert(x.0); } ws }; for x in w.drain(..) { x.1.wake() } }

#[derive(Copy, Clone)] enum Src { R(usize, Resource<Ans>), A(usize, Async<Ans>) }
#[derive(Clone)] struct Fx { log: Rc<RefCell<Vec<(Vec<u32>, Vec<Ans>)>>>, xs: Vec<usize>, rs: Vec<usize>, live: Rc<Cell<bool>>, plain: bool }

#[derive(Clone)] enum Q { X(usize), Two(usize, usize), Chain(usize) }

fn build(cx: &mut Cx, rng: &mut StdRng, s: &Server, x: &[Input<u32>], res: &mut Vec<Option<(Src, Q)>>, fxs: &mut Vec<Fx>, live: &Rc<Cell<bool>>, plain_ok: bool) {
    let x: Vec<_> = x.to_vec();
    let n = rng.random_range(1..4);
    for _ in 0..n {
        let i = res.len();
        let alive: Vec<usize> = (0..i).filter(|&k| res[k].is_some()).collect();
        let q = match rng.random_range(0..4) { 0 | 1 => Q::X(rng.random_range(0..x.len())), 2 => Q::Two(rng.random_range(0..x.len()), rng.random_range(0..x.len())),
            _ => match alive.choose(rng) { Some(&k) => Q::Chain(k), None => Q::X(0) } };
        let ask: Rc<dyn Fn(&Cx) -> u32> = match q.clone() {
            Q::X(a) => { let h = x[a]; Rc::new(move |cx| cx[h]) }
            Q::Two(a, b) => { let (h, k) = (x[a], x[b]); Rc::new(move |cx| cx[h] * 100 + cx[k]) }
            Q::Chain(k) => match res[k].as_ref().unwrap().0 { Src::R(_, r) => Rc::new(move |cx| cx[r].1), Src::A(_, r) => Rc::new(move |cx| cx[r].1) } };
        let sv = s.clone();
        let steps = rng.random_range(1..3);
        let src = if !plain_ok || rng.random_bool(0.7) {
            Src::R(i, cx.resource(move |cx| ask(cx), move |q| { let db = sv.borrow().db; let ws: Vec<_> = (0..steps).map(|_| wait(&sv)).collect(); if std::env::var("TR").is_ok() { eprintln!("  ask {i} q {q} waits {:?}", ws.iter().map(|w| w.id).collect::<Vec<_>>()); } async move { for w in ws { w.await } (i as u32, q, db) } }))
        } else {
            let late = match q { Q::Chain(k) if rng.random_bool(0.6) => Some(match res[k].as_ref().unwrap().0 { Src::R(_, r) => r.cell(), Src::A(_, a) => a }), _ => None };
            Src::A(i, cx.derive(move |cx| { let q = if late.is_some() { 0 } else { ask(cx) }; let ws: Vec<_> = (0..steps).map(|_| wait(&sv)).collect(); async move { for w in ws { w.await } let q = late.map_or(q, |h| { let v = h.get(); assert!(v.0 < 1000 && v.1 < 1000, "uninitialized {v:?}"); v.1 }); (i as u32, q, 0) } }))
        };
        res.push(Some((src, q)));
    }
    for _ in 0..rng.random_range(1..4) {
        let alive: Vec<usize> = (0..res.len()).filter(|&k| res[k].is_some()).collect();
        let mut rs: Vec<usize> = alive.choose_multiple(rng, 2).copied().collect(); if rng.random_bool(0.3) { rs.clear() }
        let xs: Vec<usize> = (0..x.len()).filter(|_| rng.random_bool(0.5)).collect();
        let hs: Vec<_> = xs.iter().map(|&i| x[i]).collect();
        let ss: Vec<Src> = rs.iter().map(|&i| res[i].as_ref().unwrap().0).collect();
        let log = Rc::new(RefCell::new(Vec::new())); let l = log.clone(); if std::env::var("TR").is_ok() { eprintln!("  effect {} xs {xs:?} rs {rs:?}", fxs.len()); }
        let read = move |cx: &Cx| (hs.iter().map(|h| cx[*h]).collect::<Vec<_>>(), ss.iter().map(|s| match *s { Src::R(_, r) => cx[r], Src::A(_, a) => cx[a] }).collect::<Vec<_>>());
        if rng.random_bool(0.5) { let d = cx.derive(read); cx.effect(move |cx| cx[d].clone(), move |_, v| l.borrow_mut().push(v)); }
        else { cx.effect(read, move |_, v| l.borrow_mut().push(v)); }
        let plain = rs.iter().any(|&i| matches!(res[i].as_ref().unwrap().0, Src::A(..)));
        fxs.push(Fx { log, xs, rs, live: live.clone(), plain });
    }
}

fn question(q: &Q, vals: &[u32], res: &[Option<(Src, Q)>]) -> u32 { match q { Q::X(a) => vals[*a], Q::Two(a, b) => vals[*a] * 100 + vals[*b], Q::Chain(k) => question(&res[*k].as_ref().unwrap().1, vals, res) } }

fn rest(cx: &mut Cx, s: &Server, rng: &mut StdRng, res: &[Option<(Src, Q)>]) { for _ in 0..60 { cx.flush(); for r in res.iter().flatten() { if let Src::A(_, a) = r.0 { cx.latest(a); } } if s.borrow().waiting.is_empty() && !cx.has_ready_tasks() { break } release(s, rng, true); cx.poll_ready(); } cx.flush(); }

fn run(seed: u64, feat: u32) -> Result<(), String> {
    let mut rng = StdRng::seed_from_u64(seed); let rng = &mut rng;
    let on = |b: u32| feat >> b & 1 == 1;
    let s: Server = Default::default();
    let mut cx: Cx = Cx::new(); let cx = &mut cx;
    let x: Vec<Input<u32>> = (0..3).map(|_| cx.input(0u32)).collect();
    let mut vals = vec![0u32; 3];
    let base = cx.input(0u32); let mut basev = 0;
    let opt = cx.optimistic(move |cx| cx[base]);
    let mut overlay: Vec<(u32, u32)> = vec![]; let ended: Rc<RefCell<Vec<u32>>> = Default::default();
    let mut acts: Vec<(u32, Action)> = vec![]; let mut nact = 0;
    let mut res = vec![]; let mut fxs = vec![];
    let forever = Rc::new(Cell::new(true));
    build(cx, rng, &s, &x, &mut res, &mut fxs, &forever, on(0));
    let mut scopes: Vec<(Scope, Rc<Cell<bool>>, std::ops::Range<usize>)> = vec![];
    let mut hist = vec![]; if std::env::var("TR").is_ok() { eprintln!("built"); }
    let most: usize = std::env::var("OPS").ok().and_then(|v| v.parse().ok()).unwrap_or(60); let most = rng.random_range(3..most);
    for _ in 0..most {
        let op = rng.random_range(0..14); hist.push(op);
        match op {
            0..=2 => { let i = rng.random_range(0..3); let v = rng.random_range(0..4); vals[i] = v; cx[x[i]] = v; if rng.random_bool(0.6) { cx.flush() } }
            3 => { let v: Vec<u32> = (0..3).map(|_| rng.random_range(0..4)).collect(); vals = v.clone(); cx.transaction(|cx| for i in 0..3 { cx[x[i]] = v[i] }); }
            4 | 5 => { release(&s, rng, false); if on(1) && rng.random_bool(0.3) { cx.poll_ready_budget(1); } else { cx.poll_ready(); } }
            6 => cx.flush(),
            7 => if on(2) { s.borrow_mut().db += 1; let r = res.iter().flatten().filter_map(|r: &(Src, Q)| match r.0 { Src::R(_, r) => Some(r), _ => None }).collect::<Vec<_>>(); if let Some(r) = r.choose(rng) { cx.reload(*r); if rng.random_bool(0.5) { cx.flush() } } }
            8 => if on(3) { let l = Rc::new(Cell::new(true)); let a = res.len(); let (sc, _) = cx.scope(|cx| build(cx, rng, &s, &x, &mut res, &mut fxs, &l, on(0))); scopes.push((sc, l, a..res.len())); }
            9 => if on(3) && !scopes.is_empty() {
                // not one that is read by later chains/effects: dispose newest only
                let (sc, l, range) = scopes.pop().unwrap(); l.set(false); cx.dispose(sc); for i in range { res[i] = None; s.borrow_mut().dead.insert(i); } if rng.random_bool(0.5) { cx.flush() } }
            10 | 11 => if on(4) {
                nact += 1; let (id, val) = (nact, rng.random_range(100..200)); overlay.push((id, val));
                let r = res.iter().flatten().filter_map(|r: &(Src, Q)| match r.0 { Src::R(i, r) => Some((i, r)), _ => None }).collect::<Vec<_>>(); let r = r.choose(rng).copied(); let mode = rng.random_range(0..4);
                let (w, e) = (wait(&s), ended.clone());
                let (sv, sv2) = (s.clone(), s.clone());
                let a = cx.action(|cx| { cx.set_optimistic(opt, val); if mode == 1 && let Some((_, r)) = r { sv.borrow_mut().db += 1; cx.reload(r) } w }, move |cx, _| { let _ = (&e, id); if mode == 2 && let Some((i, r)) = r && !sv2.borrow().dead.contains(&i) { cx.reload(r) } });
                acts.push((id, a)); }
            12 => if on(4) && !acts.is_empty() { let k = rng.random_range(0..acts.len()); let (id, a) = acts.remove(k); cx.cancel_action(a); overlay.retain(|o| o.0 != id);
                let _ = id; }
            _ => { if on(5) { let v = !s.borrow().instant; s.borrow_mut().instant = v; } if rng.random_bool(0.3) { basev = rng.random_range(0..100); cx[base] = basev; } }
        }
        if on(6) { for r in res.iter().flatten() { if rng.random_bool(0.2) { match r.0 { Src::R(_, r) => match rng.random_range(0..3) { 0 => { cx.is_pending(r); } 1 => { cx.latest(r.cell()); } _ => { cx.try_read(|cx| cx[r]); } }, Src::A(_, a) => { cx.latest(a); } } } } }
        if std::env::var("TR").is_ok() { eprintln!("op {op} vals {vals:?} inst {} qs {:?} waiting {:?}", s.borrow().instant, res.iter().map(|r| r.as_ref().map(|r| (matches!(r.1, Q::Chain(..)), question(&r.1, &vals, &res)))).collect::<Vec<_>>(), s.borrow().waiting.iter().map(|w| w.0).collect::<Vec<_>>()); }
        cx.__oracle();
        // consistency: an effect's inputs agree with its resources' questions
        for (k, f) in fxs.iter().enumerate() { if f.plain { continue }
            for (xs, rs) in f.log.borrow().iter() { for (n, a) in rs.iter().enumerate() {
                let Some(Some((_, q))) = res.get(f.rs[n]) else { continue };
                let get = |i: usize| f.xs.iter().position(|&x| x == i).map(|p| xs[p]);
                fn want(q: &Q, get: &dyn Fn(usize) -> Option<u32>, res: &[Option<(Src, Q)>]) -> Option<u32> { match q { Q::X(a) => get(*a), Q::Two(a, b) => Some(get(*a)? * 100 + get(*b)?), Q::Chain(k) => want(&res[*k].as_ref()?.1, get, res) } }
                if let Some(w) = want(q, &get, &res) && w != a.1 { return Err(format!("torn effect {k}: x{:?}={xs:?} answers {rs:?} (question {w}) hist {hist:?}", f.xs)); }
            } } }
    }
    rest(cx, &s, rng, &res);
    for (i, r) in res.iter().enumerate() { if let Some((src, q)) = r { let w = question(q, &vals, &res);
        let (got, p) = match *src { Src::R(_, r) => (cx.try_read(|cx| cx[r]), cx.is_pending(r)), Src::A(_, a) => (cx.try_read(|cx| cx[a]), cx.is_pending(a)) };
        if got.map(|g| g.1) != Some(w) || p { return Err(format!("rest {i}: {got:?} want {w} pending {p} hist {hist:?}")); } } }
    for (k, f) in fxs.iter().enumerate() { if !f.live.get() { continue }
        let want: Vec<u32> = f.xs.iter().map(|&i| vals[i]).collect(); let l = f.log.borrow(); let Some(last) = l.last() else { return Err(format!("effect {k} never ran {hist:?}")) };
        if last.0 != want { return Err(format!("effect {k} xs {:?} last {last:?} want {want:?} hist {hist:?}", f.xs)); }
        for (n, a) in last.1.iter().enumerate() { let (src, _) = res[f.rs[n]].as_ref().unwrap(); let now = match *src { Src::R(_, r) => cx[r], Src::A(_, a) => cx[a] }; if *a != now { return Err(format!("effect {k} last {last:?} cell {now:?} hist {hist:?}")); } }
        for w in l.windows(2) { if !on(0) && w[0] == w[1] { return Err(format!("effect {k} repeated {:?} hist {hist:?}", w[0])); } } }
    if cx[opt] != basev { return Err(format!("optimistic left: {} base {basev} hist {hist:?}", cx[opt])); }
    if s.borrow().live != 0 { return Err(format!("futures left {}", s.borrow().live)); }
    cx.__oracle();
    Ok(())
}

#[test] fn random() {
    let feat: u32 = std::env::var("FEAT").ok().and_then(|v| v.parse().ok()).unwrap_or(127);
    let n: u64 = std::env::var("N").ok().and_then(|v| v.parse().ok()).unwrap_or(3000);
    let from: u64 = std::env::var("FROM").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    std::panic::set_hook(Box::new(|i| { LAST.with(|l| *l.borrow_mut() = i.to_string()) }));
    thread_local!(static LAST: RefCell<String> = Default::default());
    let (mut fails, mut best) = (0, None::<(usize, u64, String)>);
    for seed in from..from + n { 
        let r = std::panic::catch_unwind(|| run(seed, feat)).unwrap_or_else(|_| Err(format!("panic {}", LAST.with(|l| l.borrow().clone()))));
        if let Err(e) = r { fails += 1; if best.as_ref().is_none_or(|b| e.len() < b.0) { best = Some((e.len(), seed, e)) } } }
    let _ = std::panic::take_hook();
    if let Some(b) = best { panic!("{fails}/{n} fail; shortest seed {}: {}", b.1, b.2) }
}
