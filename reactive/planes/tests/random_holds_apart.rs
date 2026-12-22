//! Random async cells with holds that join and part: questions that depend
//! on a switch, effects and derived cells over several, scopes that end,
//! answers in any order or never, reads from outside and in applies. After
//! each step, what no fetch in flight can reach shows its newest value,
//! and every delivery is of answers to the inputs it came with.
//! FEAT picks the features (bits; 5: a value delivered twice in a row is let pass).
#![cfg(feature = "oracle")]
use craft_planes::*;
use rand::{rngs::StdRng, Rng, SeedableRng, seq::IndexedRandom};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

/// Answer: the question.
#[derive(Default)] struct Sv { next: u64, waits: BTreeMap<u64, (usize, u32, Option<Waker>, bool)>, instant: bool }
type Server = Rc<RefCell<Sv>>;
struct Wait { s: Server, id: u64, q: u32, now: bool }
fn ask(s: &Server, cell: usize, q: u32) -> Wait { let mut v = s.borrow_mut(); v.next += 1; let id = v.next; let now = v.instant; if !now { v.waits.insert(id, (cell, q, None, false)); } drop(v); Wait { s: s.clone(), id, q, now } }
impl Future for Wait { type Output = u32; fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<u32> {
    if self.now { return Poll::Ready(self.q) }
    let mut v = self.s.borrow_mut(); let w = v.waits.get_mut(&self.id).unwrap();
    if w.3 { Poll::Ready(self.q) } else { w.2 = Some(cx.waker().clone()); Poll::Pending } } }
impl Drop for Wait { fn drop(&mut self) { self.s.borrow_mut().waits.remove(&self.id); } }

#[derive(Copy, Clone)] enum H { R(Resource<u32>), A(Async<u32>) }
impl H { fn read(self, cx: &Cx) -> u32 { match self { H::R(r) => cx[r], H::A(a) => cx[a] } } fn cell(self) -> Async<u32> { match self { H::R(r) => r.cell(), H::A(a) => a } } }
/// `x[sw] % 2 == 0 ? x[a] : 7`, or of another's answer.
#[derive(Copy, Clone, Debug)] enum Q { X(usize), Sw(usize, usize), Chain(usize, usize) }
struct Ac { h: H, q: Q, live: Rc<Cell<bool>> }
struct Fx { xs: Vec<usize>, rs: Vec<usize>, log: Rc<RefCell<Vec<(Vec<u32>, Vec<u32>)>>>, live: Rc<Cell<bool>> }
struct De { d: Derived<(Vec<u32>, Vec<u32>)>, p: Derived<(Vec<u32>, Vec<u32>)>, xs: Vec<usize>, rs: Vec<usize>, live: Rc<Cell<bool>>, seen: bool }

const NX: usize = 4;
fn q_of(q: Q, v: &[u32], acs: &[Ac]) -> u32 { match q { Q::X(a) => v[a], Q::Sw(s, a) => if v[s] % 2 == 0 { v[a] } else { 7 }, Q::Chain(k, a) => q_of(acs[k].q, v, acs) * 10 + v[a] } }
/// The inputs the question reads now.
fn reads(q: Q, v: &[u32], acs: &[Ac], out: &mut Vec<usize>) { match q { Q::X(a) => out.push(a), Q::Sw(s, a) => { out.push(s); if v[s] % 2 == 0 { out.push(a) } } Q::Chain(k, a) => { out.push(a); reads(acs[k].q, v, acs, out) } } }

struct W { s: Server, x: Vec<Input<u32>>, acs: Vec<Ac>, fxs: Vec<Fx>, des: Vec<De> }

fn build(cx: &mut Cx, rng: &mut StdRng, w: &mut W, live: &Rc<Cell<bool>>, plain: bool, applies: bool) {
    for _ in 0..rng.random_range(1..3) {
        let i = w.acs.len(); let x = w.x.clone(); let s = w.s.clone();
        let up: Vec<usize> = (0..i).filter(|&k| w.acs[k].live.get()).collect();
        let q = match rng.random_range(0..6) { 0 | 1 => Q::X(rng.random_range(0..NX)), 2 if !up.is_empty() => Q::Chain(*up.choose(rng).unwrap(), rng.random_range(0..NX)), _ => Q::Sw(rng.random_range(0..NX), rng.random_range(0..NX)) };
        let of = match q { Q::Chain(k, _) => Some(w.acs[k].h), _ => None };
        let rule = move |cx: &Cx| match q { Q::X(a) => cx[x[a]], Q::Sw(s, a) => if cx[x[s]] % 2 == 0 { cx[x[a]] } else { 7 }, Q::Chain(_, a) => of.unwrap().read(cx) * 10 + cx[x[a]] };
        let h = if plain && rng.random_bool(0.5) { H::A(cx.derive(move |cx| { let q = rule(cx); ask(&s, i, q) })) } else { H::R(cx.resource(rule, move |q| ask(&s, i, q))) };
        w.acs.push(Ac { h, q, live: live.clone() });
    }
    for _ in 0..rng.random_range(1..4) {
        let up: Vec<usize> = (0..w.acs.len()).filter(|&k| w.acs[k].live.get()).collect();
        let n = rng.random_range(0..3); let rs: Vec<usize> = up.choose_multiple(rng, n).copied().collect();
        let xs: Vec<usize> = (0..NX).filter(|_| rng.random_bool(0.3)).collect();
        let hs: Vec<Input<u32>> = xs.iter().map(|&i| w.x[i]).collect(); let ss: Vec<H> = rs.iter().map(|&i| w.acs[i].h).collect();
        let read = move |cx: &Cx| (hs.iter().map(|h| cx[*h]).collect::<Vec<_>>(), ss.iter().map(|s| s.read(cx)).collect::<Vec<_>>());
        if rng.random_bool(0.3) {
            let d = cx.derive(read); let p = cx.derive(move |cx| cx[d].clone());
            w.des.push(De { d, p, xs, rs, live: live.clone(), seen: false });
        } else {
            let look: Vec<_> = if applies { w.des.iter().filter(|d| d.live.get() && Rc::ptr_eq(&d.live, live)).map(|d| (d.d, d.p)).collect() } else { vec![] };
            let log = Rc::new(RefCell::new(vec![])); let l = log.clone();
            let apply = move |cx: &mut Cx, v| { l.borrow_mut().push(v); if let Some(&(d, p)) = look.first() { cx.try_read(|cx| { let _ = &cx[d]; let _ = &cx[p]; }); } };
            if rng.random_bool(0.4) { let d = cx.derive(read); cx.effect(move |cx| cx[d].clone(), apply); } else { cx.effect(read, apply); }
            w.fxs.push(Fx { xs, rs, log, live: live.clone() });
        }
    }
}

fn want(xs: &[usize], rs: &[usize], v: &[u32], acs: &[Ac]) -> (Vec<u32>, Vec<u32>) { (xs.iter().map(|&i| v[i]).collect(), rs.iter().map(|&i| q_of(acs[i].q, v, acs)).collect()) }

fn run(seed: u64, feat: u32) -> Result<(), String> {
    let rng = &mut StdRng::seed_from_u64(seed); let on = |b: u32| feat >> b & 1 == 1;
    let mut cx: Cx = Cx::new(); let cx = &mut cx;
    let mut v = vec![0u32; NX]; let x: Vec<_> = (0..NX).map(|_| cx.input(0u32)).collect();
    let mut w = W { s: Default::default(), x, acs: vec![], fxs: vec![], des: vec![] };
    let forever = Rc::new(Cell::new(true));
    build(cx, rng, &mut w, &forever, on(0), on(1));
    let mut scopes: Vec<(Scope, Rc<Cell<bool>>)> = vec![]; let mut hist: Vec<String> = vec![];
    for _ in 0..rng.random_range(2..40) {
        match rng.random_range(0..10) {
            0..=2 => { let (i, n) = (rng.random_range(0..NX), rng.random_range(0..5)); v[i] = n; cx[w.x[i]] = n; hist.push(format!("x{i}={n}")); }
            3 => { let n: Vec<u32> = (0..NX).map(|_| rng.random_range(0..5)).collect(); hist.push(format!("xs={n:?}")); cx.transaction(|cx| for i in 0..NX { if cx[w.x[i]] != n[i] { cx[w.x[i]] = n[i] } }); v = n; }
            4..=6 => { let ids: Vec<u64> = w.s.borrow().waits.keys().copied().collect(); if let Some(id) = ids.choose(rng) { let k = { let mut s = w.s.borrow_mut(); let e = s.waits.get_mut(id).unwrap(); e.3 = true; hist.push(format!("answer {} q{}", e.0, e.1)); e.2.take() }; if let Some(k) = k { k.wake() } } }
            7 => if on(2) { let l = Rc::new(Cell::new(true)); let sc = cx.scope(|cx| build(cx, rng, &mut w, &l, on(0), on(1))).0; scopes.push((sc, l)); hist.push("scope".into()); }
            8 => if let Some((sc, l)) = scopes.pop() { l.set(false); cx.dispose(sc); hist.push("dispose".into()); }
            _ => if on(3) { let i = !w.s.borrow().instant; w.s.borrow_mut().instant = i; hist.push(format!("instant {i}")); }
        }
        if on(4) { for d in &w.des { if d.live.get() && rng.random_bool(0.4) { let (d, p) = (d.d, d.p); let two = rng.random_bool(0.5); cx.try_read(|cx| { if two { let _ = &cx[d]; } let _ = &cx[p]; }); } } }
        // To rest: all asked, all that landed delivered.
        for _ in 0..4 { cx.flush(); for a in &w.acs { if a.live.get() { cx.latest(a.h.cell()); } } cx.poll_ready(); }
        cx.flush();
        cx.__oracle();
        let err = |e: String| Err(format!("{e} v {v:?} hist {hist:?} qs {:?}", w.acs.iter().map(|a| (a.q, a.live.get(), matches!(a.h, H::R(_)))).collect::<Vec<_>>()));
        // What the fetches in flight reach: joined by anything over both.
        let n = w.acs.len(); let live = |i: usize| w.acs[i].live.get();
        let mut busy: Vec<bool> = (0..n).map(|i| live(i) && w.s.borrow().waits.values().any(|x| x.0 == i)).collect();
        let flight = busy.clone();
        let mut joins: Vec<Vec<usize>> = w.fxs.iter().filter(|f| f.live.get()).map(|f| f.rs.clone()).chain(w.des.iter().filter(|d| d.live.get()).map(|d| d.rs.clone())).collect();
        for i in 0..n { if live(i) && let Q::Chain(k, _) = w.acs[i].q { joins.push(vec![i, k]); } }
        // (What reads one that asks about another is over both.)
        loop { let mut more = false; for j in &joins { if j.iter().any(|&i| busy[i]) { for &i in j { if !busy[i] { busy[i] = true; more = true; } } } } if !more { break } }
        let mut asked = vec![false; NX];
        for i in 0..n { if busy[i] { let mut r = vec![]; reads(w.acs[i].q, &v, &w.acs, &mut r); for a in r { asked[a] = true; } } }
        // (What reads a cell whose question reads an input another asked about waits with it.)
        let free = |xs: &[usize], rs: &[usize]| xs.iter().all(|&i| !asked[i]) && rs.iter().all(|&i| { let mut its = vec![]; reads(w.acs[i].q, &v, &w.acs, &mut its); !busy[i] && its.iter().all(|&i| !asked[i]) });
        for i in 0..n { if !live(i) { continue }
            let (p, now) = (cx.is_pending(w.acs[i].h.cell()), cx.try_read(|cx| w.acs[i].h.read(cx)));
            if flight[i] && !p { return err(format!("cell {i} in flight, not pending")) }
            if !busy[i] && (p && free(&[], &[i]) || now != Some(q_of(w.acs[i].q, &v, &w.acs))) { return err(format!("cell {i} at rest: {now:?} pending {p}")) } }
        for (k, f) in w.fxs.iter().enumerate() { let l = f.log.borrow();
            if f.live.get() && free(&f.xs, &f.rs) && l.last() != Some(&want(&f.xs, &f.rs, &v, &w.acs)) { return err(format!("effect {k} {:?} {:?} free, last {:?}", f.xs, f.rs, l.last())) }
            for (xs, rs) in l.iter() { for (j, &r) in f.rs.iter().enumerate() { let mut t = vec![99; NX]; for (n, &i) in f.xs.iter().enumerate() { t[i] = xs[n]; }
                if !matches!(w.acs[r].h, H::R(_)) { continue }
                let mut need = vec![]; reads(w.acs[r].q, &t, &w.acs, &mut need); if need.iter().all(|&i| t[i] != 99) && q_of(w.acs[r].q, &t, &w.acs) != rs[j] { return err(format!("effect {k} torn {:?}={xs:?} {:?}={rs:?}", f.xs, f.rs)) } } }
            if let Some(p) = l.windows(2).position(|p| p[0] == p[1]) && !on(5) { return err(format!("effect {k} {:?} {:?} twice at {p}: {l:?}", f.xs, f.rs)) } }
        for (k, d) in w.des.iter_mut().enumerate() { if !d.live.get() || !free(&d.xs, &d.rs) { continue }
            if !d.seen && rng.random_bool(0.5) { continue } d.seen = true;
            let (e, two) = (want(&d.xs, &d.rs, &v, &w.acs), rng.random_bool(0.5)); let (a, b) = (d.d, d.p);
            if two && cx[a] != e { let g = cx[a].clone(); return Err(format!("derived {k} {g:?} want {e:?} hist {hist:?}")) }
            if cx[b] != e { let g = cx[b].clone(); return Err(format!("over derived {k} {g:?} want {e:?} hist {hist:?}")) } }
    }
    Ok(())
}

#[test] fn random() {
    let e = |k: &str, d: u64| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
    let (feat, n, from) = (e("FEAT", 63) as u32, e("N", 3000), e("FROM", 0));
    thread_local!(static LAST: RefCell<String> = Default::default());
    std::panic::set_hook(Box::new(|i| { LAST.with(|l| *l.borrow_mut() = i.to_string()) }));
    let (mut fails, mut best) = (0, None::<(usize, u64, String)>);
    for seed in from..from + n {
        let r = std::panic::catch_unwind(|| run(seed, feat)).unwrap_or_else(|_| Err(format!("panic {}", LAST.with(|l| l.borrow().clone()))));
        if let Err(e) = r { fails += 1; if best.as_ref().is_none_or(|b| e.len() < b.0) { best = Some((e.len(), seed, e)) } } }
    let _ = std::panic::take_hook();
    if let Some(b) = best { panic!("{fails}/{n} fail; shortest seed {}: {}", b.1, b.2) }
}
