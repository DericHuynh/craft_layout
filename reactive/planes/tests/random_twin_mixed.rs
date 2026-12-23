#![cfg(feature = "oracle")]
//! Twin contexts, one settled on threads, one flushed and read plainly, over
//! programs that mix collections, chains, groups, maps, models, families,
//! `which`, caught cycles, scopes that end, async cells and rules that panic.
use craft_planes::*;
use rand::{Rng, SeedableRng, rngs::StdRng};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex};

#[derive(Model, Clone, PartialEq, Debug)]
struct Mo { a: i64, b: String }
type C = Cx<Shared>;
type D = Derived<i64>;
#[derive(Clone, Copy)]
enum S { I(Input<i64>), D(D), F(Family<u32, i64>, u32), R(Family<u32, i64>, u32), K(Keyed<u32, i64>, u32), Len(Keyed<u32, i64>), All(Keyed<u32, i64>),
    G(Projection<i64, i64>, i64), GAll(Projection<i64, i64>), P(Projection<u32, i64>, u32), Pp(Map<u32, i64>, u32), W(Which<i64>, i64), Ent(Keyed<u32, Mo>, u32), A(Async<i64>), Lat(Async<i64>), Pend(Async<i64>), Try(Async<i64>), Cyc(Family<u32, i64>, u32), Catch(D), FAll(Family<u32, i64>), Unt(D), Str(Derived<Arc<String>>) }

fn rd(cx: &C, s: S) -> i64 { match s {
    S::I(h) => cx[h], S::D(h) => cx[h], S::F(f, k) | S::R(f, k) => *cx.at(f, &k),
    S::K(c, k) => cx.get(c, &k).copied().unwrap_or(-7), S::Len(c) => cx.len(c) as i64,
    S::All(c) => cx.iter(c).map(|(k, v)| *k as i64 * 3 + v).sum(),
    S::G(c, k) => cx.get(c, &k).copied().unwrap_or(-5), S::GAll(c) => cx.iter(c).map(|(k, v)| k * 3 + v).sum(),
    S::P(c, k) => cx.get(c, &k).copied().unwrap_or(-5),
    S::Pp(c, k) => cx.map_get(c, &k).copied().unwrap_or(-5),
    S::W(w, k) => w.is(cx, &k) as i64,
    S::Ent(c, k) => if cx.get(c, &k).is_some() { let e = cx.cells_of(c, &k); cx[e.a] + cx[e.b].len() as i64 } else { -9 },
    S::A(h) => cx[h], S::Lat(h) => cx.latest(h).copied().unwrap_or(-3), S::Pend(h) => cx.is_pending(h) as i64,
    S::Try(h) => cx.try_read(|cx| cx[h]).unwrap_or(-4),
    S::Cyc(f, k) => cx.catch_cycle(|cx| *cx.at(f, &k)).unwrap_or(-100),
    S::Catch(d) => match catch_unwind(AssertUnwindSafe(|| cx[d])) { Ok(v) => v, Err(_) => -55 },
    S::FAll(f) => { cx.depend_on(f); 0 },
    S::Unt(d) => cx.untrack(|cx| cx[d]) * 0,
    S::Str(d) => cx[d].len() as i64,
} }

fn show(s: S) -> String { match s {
    S::I(h) => format!("I {h:?}"), S::D(h) => format!("D {h:?}"), S::F(f, k) | S::R(f, k) => format!("F {f:?} {k}"), S::K(_, k) => format!("K {k}"), S::Len(_) => "Len".into(), S::All(_) => "All".into(), S::G(g, k) => format!("G {g:?} {k}"), S::GAll(g) => format!("GAll {g:?}"), S::P(_, k) => format!("P {k}"), S::Pp(m, k) => format!("Pp {m:?} {k}"), S::W(_, k) => format!("W {k}"), S::Ent(_, k) => format!("Ent {k}"), S::A(_) => "A".into(), S::Lat(_) => "Lat".into(), S::Pend(_) => "Pend".into(), S::Try(_) => "Try".into(), S::Cyc(_, k) => format!("Cyc {k}"), S::Catch(d) => format!("Catch {d:?}"), S::FAll(_) => "FAll".into(), S::Unt(_) => "Unt".into(), S::Str(d) => format!("Str {d:?}") } }

#[derive(Clone, Copy)]
struct Conf { panics: bool, asyncs: bool, cycles: bool, filler: usize }

struct W { cx: C, s: St }
struct St { r: StdRng, conf: Conf, ins: Vec<Input<i64>>, k: Keyed<u32, i64>, next: Keyed<u32, u32>, ents: Keyed<u32, Mo>, pool: Vec<S>, cells: Vec<D>, scopes: Vec<(Scope, Vec<D>)>, log: Arc<Mutex<Vec<(usize, i64)>>>, made: usize, effects: usize, echo: Input<i64>, runs: Arc<Mutex<Vec<usize>>> }

impl St {
    fn cell(&mut self, cx: &mut C) -> D {
        let n = self.r.random_range(1..5);
        let mut src: Vec<S> = (0..n).map(|_| self.src()).collect();
        if self.r.random_range(0..3) == 0 { src.insert(0, S::I(self.ins[self.r.random_range(0..self.ins.len())])); }
        let m = [3i64, 50, 1 << 30][self.r.random_range(0..3)];
        let boom = self.conf.panics && self.r.random_range(0..12) == 0;
        let id = self.made; self.made += 1;
        let runs = self.runs.clone();
        let shown = src.iter().map(|s| show(*s)).collect::<Vec<_>>().join(", ");
        let f = move |cx: &C| {
            runs.lock().unwrap().push(id);
            let sel = rd(cx, src[0]);
            let to = if sel % 2 == 0 { src.len() } else { src.len().min(2) };
            let mut acc = sel;
            for &s in &src[1..to] { acc = acc.wrapping_mul(31).wrapping_add(rd(cx, s)); }
            if boom && acc.rem_euclid(5) == 2 { std::panic::resume_unwind(Box::new("boom")); }
            acc % m
        };
        // Four kinds of cell: four families.
        let out = self.kind(cx, f);
        if std::env::var("SHOW").is_ok() { println!("{out:?} = cell {id} boom {boom} m {m} of {shown}"); }
        out
    }
    fn kind(&mut self, cx: &mut C, f: impl Fn(&C) -> i64 + Send + 'static) -> D {
        match self.r.random_range(0..8) {
            0 => cx.derive_in_place(0i64, move |cx, v| { let n = f(cx); let c = *v != n; *v = n; c }),
            1 => { let s = cx.derive(move |cx| Arc::new("x".repeat(f(cx).rem_euclid(7) as usize))); self.pool.push(S::Str(s)); cx.derive(move |cx| cx[s].len() as i64 * 2) }
            2 | 3 => { let g = f; cx.derive(move |cx| g(cx) + 1) }
            _ => cx.derive(f),
        }
    }
    fn src(&mut self) -> S {
        if self.r.random_range(0..3) == 0 && !self.cells.is_empty() { let i = self.r.random_range(self.cells.len().saturating_sub(12)..self.cells.len()); return S::D(self.cells[i]); }
        if self.r.random_range(0..4) == 0 { return S::I(self.ins[self.r.random_range(0..self.ins.len())]); }
        let i = self.r.random_range(0..self.pool.len());
        let k = self.r.random_range(0..9u32);
        match self.pool[i] { S::F(f, _) => S::F(f, k), S::R(f, _) => S::R(f, k), S::K(c, _) => S::K(c, k), S::G(c, _) => S::G(c, k as i64 % 4), S::P(c, _) => S::P(c, k), S::Pp(c, _) => S::Pp(c, k), S::W(w, _) => S::W(w, k as i64 % 5), S::Ent(c, _) => S::Ent(c, k), S::Cyc(f, _) => S::Cyc(f, k), s => s }
    }
    fn effect(&mut self, cx: &mut C) {
        let s = if self.r.random_bool(0.5) { S::D(self.cells[self.r.random_range(0..self.cells.len())]) } else { self.src() };
        let (l, e, echo) = (self.log.clone(), self.effects, self.echo);
        self.effects += 1;
        if std::env::var("SHOW").is_ok() { println!("effect {e} of {}", show(s)); }
        let quiet = self.conf.asyncs;
        if e % 5 == 0 { cx.effect(move |cx| rd(cx, s), move |cx, v| { l.lock().unwrap().push((e, v)); if !quiet { cx.set(echo, v % 3); } }); }
        else if e % 5 == 1 { cx.effect(move |cx| (rd(cx, s), cx[echo]), move |_, (v, w)| l.lock().unwrap().push((e, v * 10 + w))); }
        else { cx.effect(move |cx| rd(cx, s), move |_, v| l.lock().unwrap().push((e, v))); }
    }
}

fn build(seed: u64, conf: Conf) -> W {
    let mut cx = C::new();
    let ins: Vec<_> = (0..5).map(|i| cx.input(i as i64)).collect();
    let (i0, i1, i2, i3) = (ins[0], ins[1], ins[2], ins[3]);
    let k = cx.keyed::<u32, i64>();
    let next = cx.keyed::<u32, u32>();
    let ents = cx.keyed::<u32, Mo>();
    for j in 0..5 { cx.insert(k, j * 2, j as i64); cx.insert(ents, j * 2, Mo { a: j as i64, b: "z".repeat(j as usize) }); }
    for j in 0..8 { cx.insert(next, j, j + 1); }
    let echo = cx.input(0i64);
    let fam = cx.family(move |cx, n: &u32| cx[i0] % 5 + *n as i64);
    let steps = cx.recursive_family(move |cx, me, n: &u32| match cx.get(next, n) { Some(t) if *t < 8 => 1 + *cx.at(me, t) % 9, Some(_) => cx[i3] % 3, None => 0 });
    let w = cx.which(move |cx| cx[i1] % 5);
    let fw = cx.family(move |cx, n: &u32| *n as i64 + w.is(cx, &(*n as i64)) as i64 + *cx.at(fam, &(n / 2)));
    let map = cx.map(k, move |cx, key, v| v * 2 + cx[i2] % 3 + *key as i64);
    let map2 = cx.map(map, move |cx, _, v| v + *cx.at(fam, &1) % 2);
    let sum = k.incremental_iter().filter(move |cx, _, v| *v % 4 != cx[i1] % 4).map(|_, _, v| *v).sum(&mut cx);
    let sm = map.incremental_iter().map(|_, _, v| *v).sum(&mut cx);
    let sm2 = map2.incremental_iter().filter(|_, _, v| v % 3 != 0).map(|_, _, v| *v).sum(&mut cx);
    let grp = k.incremental_iter().group_by(move |cx, key, v| (*key as i64 + v + cx[i2]).rem_euclid(4)).sum(&mut cx);
    let grpm = map.incremental_iter().group_by(move |_, _, v| v.rem_euclid(4)).sum(&mut cx);
    let gg = grp.incremental_iter().map(|_, _, v| *v).sum(&mut cx);
    let max = map.incremental_iter().map(|_, _, v| *v).max(&mut cx);
    let top = k.incremental_iter().sort_by_key(|_, _, v| -*v).take(3).collect(&mut cx);
    let proj = cx.project::<u32, i64, _>(move |cx, d| { let n = cx[i0].rem_euclid(6) as u32; d.reconcile((0..n).map(|j| (j, j as i64 + cx.get(k, &j).copied().unwrap_or(0)))); });
    let ap: Async<i64> = cx.derive(move |cx| { let v = cx[i3]; async move { v } });
    let topd = cx.derive(move |cx| cx[top].iter().map(|(k, v)| *k as i64 * 7 + v).sum::<i64>());
    let maxd = cx.derive(move |cx| cx[max].as_ref().map_or(-1, |v| v.1));
    let mut pool = vec![S::F(fam, 0), S::R(fw, 0), S::K(k, 0), S::Len(k), S::All(k), S::G(grp, 0), S::GAll(grp), S::GAll(grpm), S::G(grpm, 0), S::P(proj, 0), S::Pp(map, 0), S::Pp(map2, 0), S::W(w, 0), S::Ent(ents, 0), S::D(sum), S::D(sm), S::D(sm2), S::D(gg), S::D(maxd), S::D(topd)];
    if std::env::var("FALL").is_ok() { pool.push(S::FAll(fam)); }
    if conf.asyncs { pool.extend([S::Lat(ap), S::Pend(ap), S::Try(ap), S::A(ap)]); }
    if conf.cycles { pool.extend([S::Cyc(steps, 0), S::Cyc(steps, 0), S::Cyc(steps, 0)]); }
    let cells = vec![sum, topd];
    let mut st = St { r: StdRng::seed_from_u64(seed), conf, ins, k, next, ents, pool, cells, scopes: vec![], log: Default::default(), made: 0, effects: 0, echo, runs: Default::default() };
    for _ in 0..40 { let c = st.cell(&mut cx); st.cells.push(c); }
    if conf.panics { let c = st.cells[20]; st.pool.push(S::Catch(c)); }
    for _ in 0..12 { st.effect(&mut cx); }
    for i in 0..conf.filler as i64 { let (a, d) = (st.ins[i as usize % 5], st.cells[i as usize % 40]); if i % 2 == 0 { st.cells.push(cx.derive(move |cx| cx[a] + i)); } else if !conf.panics && !conf.asyncs { st.cells.push(cx.derive(move |cx| cx[d] + i)); } }
    let mut cells = st.cells.split_off(42); cells.append(&mut st.cells); st.cells = cells;
    W { cx, s: st }
}

impl W {
    fn act(&mut self, op: u32, k: u32, v: i64) {
        if std::env::var("SKIP").is_ok_and(|s| s.split(',').any(|o| o.parse() == Ok(op))) { return; }
        let W { cx, s } = self;
        match op {
            0..=3 => { let i = s.ins[k as usize % 5]; cx[i] = v; }
            4 | 5 => cx.insert(s.k, k, v % 9),
            6 => { cx.remove(s.k, &k); }
            7 => if let Some(x) = cx.get_mut(s.k, &k) { *x += 1; },
            8 => { cx.insert(s.ents, k, Mo { a: v, b: "q".repeat(v as usize % 4) }); }
            9 => { cx.remove(s.ents, &k); }
            10 => if cx.get(s.ents, &k).is_some() { let e = cx.cells_of(s.ents, &k); cx[e.a] = v; },
            11 => if s.conf.cycles { cx.insert(s.next, k, v as u32 % 11); },
            12 | 13 => {
                // A scope of cells and effects, read by nothing outside.
                let (cells, pool) = (s.cells.len(), s.pool.len());
                let (sc, mine) = cx.scope(|cx| (0..1 + v % 6).map(|_| { let c = s.cell(cx); s.cells.push(c); if s.r.random_bool(0.5) { s.effect(cx); } c }).collect::<Vec<_>>());
                s.cells.truncate(cells); s.pool.truncate(pool);
                s.scopes.push((sc, mine));
            }
            14 | 15 => if !s.scopes.is_empty() { let i = k as usize % s.scopes.len(); let (d, _) = s.scopes.swap_remove(i); cx.dispose(d); },
            _ => { cx.poll_ready(); }
        }
    }
    fn all(&mut self) -> Vec<Result<i64, ()>> {
        let W { cx, s } = self;
        let mut out = vec![];
        for c in s.cells.iter().chain(s.scopes.iter().flat_map(|s| &s.1)) {
            let stops = s.conf.asyncs;
            out.push(catch_unwind(AssertUnwindSafe(|| if stops { cx.try_read(|cx| cx[*c]).unwrap_or(-77) } else { cx[*c] })).map_err(|_| ()));
        }
        out
    }
}

/// An effect's deliveries, those equal to the one before left out.
fn all_seen(log: &Mutex<Vec<(usize, i64)>>) -> std::collections::BTreeMap<usize, Vec<i64>> {
    let mut m = std::collections::BTreeMap::<usize, Vec<i64>>::new();
    for &(e, v) in log.lock().unwrap().iter() { let l = m.entry(e).or_default(); if l.last() != Some(&v) { l.push(v); } }
    m
}

fn seen_as(log: &Mutex<Vec<(usize, i64)>>, last: bool) -> std::collections::BTreeMap<usize, Vec<i64>> { let mut m = all_seen(log); if last { for v in m.values_mut() { v.drain(..v.len() - 1); } } m }

fn differential(seed: u64, conf: Conf, steps: usize) {
    let (mut a, mut b) = (build(seed, conf), build(seed, conf));
    let mut r = StdRng::seed_from_u64(seed ^ 0x77);
    let pool = Pool::of(3);
    let mut hist = vec![];
    for step in 0..steps {
        for _ in 0..r.random_range(1..5) {
            let (op, k, v) = (r.random_range(0..17), r.random_range(0..9), r.random_range(0..40));
            hist.push((op, k, v));
            a.act(op, k, v); b.act(op, k, v);
        }
        let how = r.random_range(0..8); let how = std::env::var("HOW").map_or(how, |s| s.parse().unwrap());
        hist.push((100 + how, 0, 0));
        a.s.runs.lock().unwrap().clear(); b.s.runs.lock().unwrap().clear();
        let ra = catch_unwind(AssertUnwindSafe(|| match how {
            0 => { let _ = catch_unwind(AssertUnwindSafe(|| a.cx.__settle_with(3, 0))); a.cx.flush(); }
            1 => { let _ = catch_unwind(AssertUnwindSafe(|| a.cx.__settle_with(1, 0))); a.cx.flush(); }
            2 => a.cx.__flush_with(3, 0),
            3 => a.cx.__flush_with(1, 0),
            4 => { let _ = catch_unwind(AssertUnwindSafe(|| a.cx.settle_in(pool))); a.cx.flush(); }
            5 => a.cx.flush_in(pool),
            6 => { let some: Vec<D> = (0..4).map(|_| a.s.cells[r.random_range(0..a.s.cells.len())]).collect(); let _ = catch_unwind(AssertUnwindSafe(|| a.cx.settle_for(pool, some))); a.cx.flush(); }
            _ => a.cx.flush(),
        })).is_err();
        let rb = catch_unwind(AssertUnwindSafe(|| b.cx.flush())).is_err();
        if conf.asyncs { for cx in [&mut a.cx, &mut b.cx] { for _ in 0..3 { cx.poll_ready(); let _ = catch_unwind(AssertUnwindSafe(|| cx.flush())); } } }
        #[cfg(feature = "oracle")]
        if !conf.asyncs && !conf.panics && !conf.cycles && std::env::var("ORA").is_ok() { assert_eq!((a.cx.__oracle(), b.cx.__oracle()), (vec![], vec![]), "seed {seed} step {step} oracle, how {how}: {hist:?}"); }
        if std::env::var("SHOW").is_ok() && seen_as(&a.s.log, conf.asyncs) != seen_as(&b.s.log, conf.asyncs) {
            let ids: Vec<D> = a.s.cells.clone();
            if !conf.panics { println!("  o {:?}", (a.cx.__oracle(), b.cx.__oracle())); }
            let strs: Vec<S> = a.s.pool.iter().filter(|s| matches!(s, S::Str(_))).copied().collect();
            for t in strs { println!("  {} {:?} {:?}", show(t), catch_unwind(AssertUnwindSafe(|| a.cx.try_read(|cx| rd(cx, t)))).is_ok(), catch_unwind(AssertUnwindSafe(|| b.cx.try_read(|cx| rd(cx, t)))).is_ok()); }
            for (i, (x, y)) in a.all().iter().zip(&b.all()).enumerate() { if i < ids.len() { println!("  {:?}: {x:?} {y:?} {}", ids[i], if x != y { "<<<<" } else { "" }); } }
            for cx in [&mut a.cx, &mut b.cx] { let _ = catch_unwind(AssertUnwindSafe(|| cx.flush())); } println!("  now {:?}\n   vs {:?}", seen_as(&a.s.log, true), seen_as(&b.s.log, true));
        }
        assert_eq!(seen_as(&a.s.log, conf.asyncs), seen_as(&b.s.log, conf.asyncs), "seed {seed} step {step}: deliveries by {how} {hist:?}");
        if step % 3 != 2 { continue; }
        assert_eq!(ra, rb, "seed {seed} step {step}: a panic of the flush, {hist:?}");
        assert_eq!(seen_as(&a.s.log, conf.asyncs), seen_as(&b.s.log, conf.asyncs), "seed {seed} step {step}: deliveries {hist:?}");
        let (va, vb) = (a.all(), b.all());
        if va != vb && std::env::var("SHOW").is_ok() {
            #[cfg(feature = "oracle")]
            for (n, cx) in [("A", &a.cx), ("B", &b.cx)] { println!("  {n} audit {:?}", catch_unwind(AssertUnwindSafe(|| cx.__oracle())).map_err(|_| "A CLEAN RULE PANICS")); }
            for (i, d) in a.s.cells.iter().chain(a.s.scopes.iter().flat_map(|s| &s.1)).enumerate() { println!("  {d:?} {:?} {:?} {}", va[i], vb[i], if va[i] != vb[i] { "<<<<" } else { "" }); }
        }
        for (i, (x, y)) in va.iter().zip(&vb).enumerate() { assert_eq!(x, y, "seed {seed} step {step} how {how}: cell {i} of {} {hist:?}", a.s.cells.len()); }
        #[cfg(feature = "oracle")]
        if !conf.asyncs && !conf.panics && !conf.cycles { assert_eq!(a.cx.__oracle(), [""; 0], "seed {seed} step {step} {hist:?}"); }
    }
}

fn many(conf: Conf) {
    let (n, from) = (std::env::var("N").map_or(150, |s| s.parse().unwrap()), std::env::var("FROM").map_or(0, |s| s.parse().unwrap()));
    for seed in from..from + n { differential(seed, conf, 15); }
}
const PLAIN: Conf = Conf { panics: false, asyncs: false, cycles: false, filler: 0 };
#[test] fn plain() { many(PLAIN); }
#[test] fn with_panics() { many(Conf { panics: true, ..PLAIN }); }
#[test] fn with_asyncs() { many(Conf { asyncs: true, ..PLAIN }); }
#[test] fn with_cycles() { many(Conf { cycles: true, ..PLAIN }); }
#[test] fn looked_at() { many(Conf { filler: 400, ..PLAIN }); }
#[test] fn looked_at_panics() { many(Conf { filler: 700, panics: true, ..PLAIN }); }
#[test] fn looked_at_asyncs() { many(Conf { filler: 700, asyncs: true, ..PLAIN }); }
#[test] fn looked_at_cycles() { many(Conf { filler: 400, cycles: true, ..PLAIN }); }
