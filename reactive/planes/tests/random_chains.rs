//! Every sink over every kind of source, stages that read cells, families,
//! and their own source, with panics at random moments.
#![allow(clippy::all)]
use craft_planes::*;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
struct Rng(u64);
impl Rng { fn below(&mut self, n: u64) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 % n } }
thread_local!(static FUSE: Cell<i64> = const { Cell::new(-1) });
fn tick() { let n = FUSE.get(); if n < 0 { return } if n == 0 { FUSE.set(-1); std::panic::resume_unwind(Box::new(())) } FUSE.set(n - 1) }

#[derive(Clone, PartialEq, Debug, Default)]
struct Row { a: i64, g: u32, link: u32, name: String }
#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Capped(i64);
impl std::ops::Add for Capped { type Output = Capped; fn add(self, o: Capped) -> Capped { Capped((self.0 + o.0).min(60)) } }
impl std::ops::Sub for Capped { type Output = Capped; fn sub(self, o: Capped) -> Capped { Capped((self.0 - o.0).max(0)) } }

#[derive(Clone, Default, Debug)]
struct Model { rows: BTreeMap<u32, Row>, other: BTreeMap<u32, i64>, x: i64, y: i64 }
type Items = BTreeMap<u32, i64>;
type Check = (String, Box<dyn Fn(&Cx, &Model) -> Result<(), String>>);
fn same<T: PartialEq + std::fmt::Debug>(got: T, want: T) -> Result<(), String> { if got == want { Ok(()) } else { Err(format!("got {got:?}\nwant {want:?}")) } }
fn f(v: i64) -> f64 { if v == 7 { f64::NAN } else if v == 8 { f64::INFINITY } else if v == 9 { -f64::INFINITY } else if v == 10 { 1e300 } else { v as f64 * 0.25 } }
fn samef(got: f64, want: f64) -> bool { got == want || (got.is_nan() && want.is_nan()) || (got - want).abs() < 1e-9 || (got.abs() > 1e299 && (got - want).abs() / want.abs() < 1e-9) }

fn sources(m: &Model) -> [BTreeMap<u32, Row>; 7] {
    let kept: BTreeMap<_, _> = m.rows.iter().filter(|(_, r)| r.a >= m.x / 4).map(|(k, r)| (*k, r.clone())).collect();
    let up = |s: &BTreeMap<u32, Row>| -> BTreeMap<u32, Row> { s.iter().map(|(k, r)| (*k, Row { a: r.a + m.other.get(&r.link).copied().unwrap_or(0) + m.y, ..r.clone() })).collect() };
    let made: BTreeMap<_, _> = m.rows.iter().filter(|(k, r)| (r.a + m.y) % 3 != 0 || **k == 1).map(|(k, r)| (*k, r.clone())).collect();
    let (mr, mk) = (up(&m.rows), up(&kept));
    let mm = up(&mr);
    [m.rows.clone(), kept, made, mr.clone(), mk, mm, mr]
}

struct Env { rows: Keyed<u32, Row>, other: Keyed<u32, i64>, x: Input<i64>, y: Input<i64>, half: Derived<i64>, fam: Family<u32, i64> }

macro_rules! sinks { ($cx:ident, $checks:ident, $e:ident, $src:expr, $i:expr, $pick:expr) => {{
    let (other, half, x, fam, own) = ($e.other, $e.half, $e.x, $e.fam, $e.rows);
    let (_, _) = (x, own);
    let style = $pick;
    // The stages.
    macro_rules! ch { () => { $src.incremental_iter()
        .filter(move |cx, _, r: &Row| { tick(); style & 1 == 0 || r.a % 5 != cx[half] % 5 })
        .map(move |cx, k, r: &Row| { tick(); let mut a = r.a; if style & 2 != 0 { a += cx.at(fam, &r.link) } if style & 4 != 0 { a += cx.get(other, &r.link).copied().unwrap_or(1) } if style & 8 != 0 { a += cx.get(own, &(*k ^ 1)).map_or(0, |r| r.a) } a })
    } }
    let stage = move |m: &Model| -> Items { sources(m)[$i].iter().filter(|(_, r)| style & 1 == 0 || r.a % 5 != (m.x / 2) % 5).map(|(k, r)| { let mut a = r.a;
        if style & 2 != 0 { a += r.link as i64 * m.y + m.other.get(&r.link).copied().unwrap_or(0) } if style & 4 != 0 { a += m.other.get(&r.link).copied().unwrap_or(1) } if style & 8 != 0 { a += m.rows.get(&(*k ^ 1)).map_or(0, |r| r.a) } (*k, a) }).collect() };
    macro_rules! val { ($n:literal, $h:expr, $w:expr) => {{ let h = $h; $checks.push((format!("{} src {} style {style}", $n, $i), Box::new(move |cx: &Cx, m: &Model| { let got = cx[h].clone(); let w = $w; same(got, w(&stage(m), m)) }))); }} }
    val!("sum", ch!().sum($cx), |i: &Items, _m: &Model| i.values().sum::<i64>());
    val!("sum i128", ch!().map(|_, _, v| *v as i128 * (1 << 80)).sum($cx), |i: &Items, _m: &Model| i.values().map(|v| *v as i128 * (1 << 80)).sum::<i128>());
    { let h = ch!().map(|_, _, v| f(*v)).sum($cx); $checks.push((format!("sumf src {} style {style}", $i), Box::new(move |cx: &Cx, m: &Model| { let got = cx[h]; let i = stage(m); let want: f64 = i.values().map(|v| f(*v)).sum(); if samef(got, want) { Ok(()) } else { Err(format!("{got} {want} {i:?}")) } }))); }
    { let h = ch!().map(|_, _, v| f(*v) as f32).group_by(|_, _, v| { tick(); v.to_bits() % 3 }).sum($cx); $checks.push((format!("group sumf src {} style {style}", $i), Box::new(move |cx: &Cx, m: &Model| {
        let got: BTreeMap<u32, f32> = cx.iter(h).map(|(k, v)| (*k, *v)).collect(); let i = stage(m); let mut want = BTreeMap::<u32, f32>::new(); for v in i.values() { let v = f(*v) as f32; *want.entry(v.to_bits() % 3).or_insert(0.0) += v; }
        if got.len() == want.len() && got.iter().zip(&want).all(|(a, b)| a.0 == b.0 && (a.1 == b.1 || (a.1.is_nan() && b.1.is_nan()) || (a.1 - b.1).abs() < 1e-3)) { Ok(()) } else { Err(format!("{got:?} {want:?} {i:?}")) } }))); }
    val!("capped", ch!().map(|_, _, v| Capped(v.abs().min(60))).sum($cx), |i: &Items, _m: &Model| Capped(i.values().map(|v| v.abs().min(60)).sum::<i64>().min(60)));
    val!("count", ch!().count($cx), |i: &Items, _m: &Model| i.len());
    val!("any", ch!().any($cx, move |cx, _, v| { tick(); *v > cx[half] }), |i: &Items, m: &Model| { let hv = m.x / 2; i.values().any(|v| *v > hv) });
    val!("all", ch!().all($cx, move |cx, _, v| { tick(); *v > cx[half] }), |i: &Items, m: &Model| { let hv = m.x / 2; i.values().all(|v| *v > hv) });
    val!("max", ch!().max($cx), |i: &Items, _m: &Model| i.iter().map(|(k, v)| (*k, *v)).max_by_key(|e| (e.1, e.0)));
    val!("min", ch!().min($cx), |i: &Items, _m: &Model| i.iter().map(|(k, v)| (*k, *v)).min_by_key(|e| (e.1, e.0)));
    val!("first", ch!().first($cx), |i: &Items, _m: &Model| i.iter().map(|(k, v)| (*k, *v)).next());
    val!("last", ch!().last($cx), |i: &Items, _m: &Model| i.iter().map(|(k, v)| (*k, *v)).last());
    val!("nth", ch!().nth($cx, 2), |i: &Items, _m: &Model| i.iter().map(|(k, v)| (*k, *v)).nth(2));
    val!("pos", ch!().sort_by_key(|_, _, v| { tick(); v % 4 }).rev().skip(1).position_of($cx, 3), |i: &Items, _m: &Model| { let mut l: Vec<_> = i.iter().map(|(k, v)| (*k, *v)).collect(); l.sort_by_key(|e| (e.1 % 4, e.0)); l.reverse(); l.iter().skip(1).position(|e| e.0 == 3) });
    val!("fold", ch!().fold($cx, 0, |a, b| { tick(); a.wrapping_add(*b) }), |i: &Items, _m: &Model| i.values().sum::<i64>());
    val!("reduce", ch!().reduce($cx, |a, b| { tick(); *a.max(b) }), |i: &Items, _m: &Model| i.values().copied().max());
    val!("product", ch!().map(|_, _, v| std::num::Wrapping(*v)).product($cx), |i: &Items, _m: &Model| i.values().map(|v| std::num::Wrapping(*v)).product::<std::num::Wrapping<i64>>());
    val!("sorted", ch!().sort_by_key(move |cx, _, v| { tick(); (v + cx[half]) % 4 }).map(|_, k, v| (*v, *k)).filter(|_, _, v| { tick(); v.0 % 3 != 1 }).skip(1).take(4).rev().take(3).collect($cx), |i: &Items, m: &Model| { let hv = m.x / 2; { let mut l: Vec<_> = i.iter().map(|(k, v)| (*k, (*v, *k))).collect(); l.sort_by_key(|e| ((e.1.0 + hv) % 4, e.0)); l.into_iter().filter(|e| e.1.0 % 3 != 1).skip(1).take(4).collect::<Vec<_>>().into_iter().rev().take(3).collect::<Vec<_>>() } });
    val!("sort_by", ch!().sort_by(|a, b| { tick(); (b / 2).cmp(&(a / 2)) }).rev().filter_map(|_, _, v| (v % 2 == 0).then_some(v + 1)).collect($cx), |i: &Items, _m: &Model| { let mut l: Vec<_> = i.iter().map(|(k, v)| (*k, *v)).collect(); l.sort_by_key(|e| (std::cmp::Reverse(e.1 / 2), e.0)); l.into_iter().rev().filter(|e| e.1 % 2 == 0).map(|e| (e.0, e.1 + 1)).collect::<Vec<_>>() });
    val!("bag", ch!().unordered().collect($cx), |i: &Items, _m: &Model| i.iter().map(|(k, v)| (*k, *v)).collect::<Vec<_>>());
    macro_rules! col { ($n:literal, $h:expr, $w:expr) => {{ let h = $h; $checks.push((format!("{} src {} style {style}", $n, $i), Box::new(move |cx: &Cx, m: &Model| { let got: BTreeMap<_, _> = cx.iter(h).map(|(k, v)| (*k, v.clone())).collect(); let w = $w; same(got, w(&stage(m), m)) }))); }} }
    col!("collect", ch!().collect($cx), |i: &Items, _m: &Model| i.clone());
    macro_rules! g { ($n:literal, $h:expr, $w:expr) => { col!($n, $h, |i: &Items, m: &Model| { let hv = m.x / 2; { let mut g = BTreeMap::<i64, Vec<(u32, i64)>>::new(); for (k, v) in i { g.entry((v + hv).rem_euclid(4)).or_default().push((*k, *v)); } g.iter().map(|(k, v)| (*k, $w(v))).collect::<BTreeMap<_, _>>() } }) } }
    macro_rules! by { () => { ch!().group_by(move |cx, _, v| { tick(); (v + cx[half]).rem_euclid(4) }) } }
    type L = Vec<(u32, i64)>;
    g!("g sum", by!().sum($cx), |v: &L| v.iter().map(|e| e.1).sum::<i64>());
    g!("g count", by!().count($cx), |v: &L| v.len());
    g!("g max", by!().max($cx), |v: &L| v.iter().copied().max_by_key(|e| (e.1, e.0)).unwrap());
    g!("g min", by!().min($cx), |v: &L| v.iter().copied().min_by_key(|e| (e.1, e.0)).unwrap());
    g!("g fold", by!().fold($cx, 0, |a, b| { tick(); a + b }), |v: &L| v.iter().map(|e| e.1).sum::<i64>());
    g!("g reduce", by!().reduce($cx, |a, b| { tick(); *a.min(b) }), |v: &L| v.iter().map(|e| e.1).min().unwrap());
    g!("g collect", by!().collect($cx), |v: &L| v.clone());
    { // On from groups: a map over them, its chain grouped and sorted.
        let sums = by!().sum($cx);
        let m1 = $cx.map(sums, move |cx, g, s| { tick(); s + g + cx.get(other, &(*g as u32)).copied().unwrap_or(0) });
        let again = m1.incremental_iter().group_by(|_, _, s| s.rem_euclid(3)).max($cx);
        let top = m1.incremental_iter().sort_by_key(|_, _, s| -*s).take(2).collect($cx);
        let all = m1.incremental_iter().collect($cx);
        let msum = m1.incremental_iter().sum($cx);
        let mfold = m1.incremental_iter().reduce($cx, |a, b| { tick(); a + b });
        $checks.push((format!("on src {} style {style}", $i), Box::new(move |cx: &Cx, m: &Model| {
            let hv = m.x / 2; let mut g = BTreeMap::<i64, i64>::new(); for v in stage(m).values() { *g.entry((v + hv).rem_euclid(4)).or_default() += v; }
            let one: BTreeMap<i64, i64> = g.iter().map(|(g, s)| (*g, s + g + m.other.get(&(*g as u32)).copied().unwrap_or(0))).collect();
            let mut two = BTreeMap::<i64, (i64, i64)>::new(); for (k, s) in &one { let e = two.entry(s.rem_euclid(3)).or_insert((*k, *s)); if (*s, *k) > (e.1, e.0) { *e = (*k, *s) } }
            same(cx.iter(again).map(|(k, v)| (*k, *v)).collect(), two)?;
            let mut l: Vec<_> = one.iter().map(|(k, v)| (*k, *v)).collect(); l.sort_by_key(|e| (-e.1, e.0)); l.truncate(2);
            same(cx[top].clone(), l)?;
            same(cx.iter(all).map(|(k, v)| (*k, *v)).collect(), one.clone())?;
            same(cx[mfold], one.values().copied().reduce(|a, b| a + b))?;
            same(cx[msum], one.values().sum())
        })));
    }
}} }

fn run(seed: u64, panics: bool) {
    root(|cx| {
        let r = &mut Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut m = Model::default();
        let e = { let (rows, other) = (cx.keyed::<u32, Row>(), cx.keyed::<u32, i64>()); let (x, y) = (cx.input(0i64), cx.input(0i64)); let half = cx.derive(move |cx| cx[x] / 2);
            let fam = cx.family(move |cx, k: &u32| { tick(); *k as i64 * cx[y] + cx.get(other, k).copied().unwrap_or(0) }); if r.below(2) == 0 { cx.forget_when_unread(fam); } Env { rows, other, x, y, half, fam } };
        let (rows, other, x, y) = (e.rows, e.other, e.x, e.y);
        let kept = rows.incremental_iter().filter(move |cx, _, v| { tick(); v.a >= cx[x] / 4 }).collect(cx);
        let made = cx.project(move |cx, out: &mut Draft<'_, u32, Row>| { tick(); let y = cx[y]; out.reconcile(cx.iter(rows).filter(|(k, v)| (v.a + y) % 3 != 0 || **k == 1).map(|(k, v)| { tick(); (*k, v.clone()) })) });
        let up = move |cx: &Cx, _: &u32, r: &Row| { tick(); Row { a: r.a + cx.get(other, &r.link).copied().unwrap_or(0) + cx[y], ..r.clone() } };
        let mr = cx.map(rows, up); let mk = cx.map(kept, up); let mm = cx.map(mr, up);
        let mc = mr.incremental_iter().collect(cx);
        let mut checks: Vec<Check> = vec![];
        let mut open: Vec<(Scope, Vec<Check>)> = vec![];
        fn add(cx: &mut Cx, e: &Env, checks: &mut Vec<Check>, i: usize, style: u32, h: &(Projection<u32, Row>, Projection<u32, Row>, Map<u32, Row>, ProjectedMap<u32, Row>, Map<u32, Row>, Projection<u32, Row>)) {
            match i {
                0 => sinks!(cx, checks, e, e.rows, 0, style), 1 => sinks!(cx, checks, e, h.0, 1, style), 2 => sinks!(cx, checks, e, h.1, 2, style), 3 => sinks!(cx, checks, e, h.2, 3, style),
                4 => sinks!(cx, checks, e, h.3, 4, style), 5 => sinks!(cx, checks, e, h.4, 5, style), _ => sinks!(cx, checks, e, h.5, 6, style),
            }
        }
        let h = (kept, made, mr, mk, mm, mc);
        for _ in 0..2 { let (i, s) = (r.below(7) as usize, r.below(16) as u32); add(cx, &e, &mut checks, i, s, &h); }
        let span = [6, 12, 400][r.below(3) as usize];
        let links = [3, 8, 1000][r.below(3) as usize];
        for step in 0..50 {
            if r.below(10) == 0 { let mut l = vec![]; let (i, s) = (r.below(7) as usize, r.below(16) as u32); let (sc, _) = cx.scope(|cx| add(cx, &e, &mut l, i, s, &h)); open.push((sc, l)); }
            if r.below(10) == 0 && !open.is_empty() { let i = r.below(open.len() as u64) as usize; let (s, _) = open.swap_remove(i); cx.dispose(s); }
            for _ in 0..r.below(6) {
                let k = if span == 400 && r.below(2) == 0 && !m.rows.is_empty() { *m.rows.keys().nth(r.below(m.rows.len() as u64) as usize).unwrap() } else { r.below(span) as u32 };
                match r.below(16) {
                    0..=3 => { cx.remove(rows, &k); m.rows.remove(&k); }
                    4 => { let v = r.below(20) as i64; cx.set(x, v); m.x = v; }
                    5 => { let v = r.below(4) as i64; cx.set(y, v); m.y = v; }
                    6 | 7 => { let (k, v) = (r.below(links) as u32, r.below(20) as i64); cx.insert(other, k, v); m.other.insert(k, v); }
                    8 => { let k = r.below(links) as u32; cx.remove(other, &k); m.other.remove(&k); }
                    9 => { if let Some(v) = cx.get_mut(rows, &k) { v.a += 1; v.link = (v.link + 1) % links as u32; } if let Some(v) = m.rows.get_mut(&k) { v.a += 1; v.link = (v.link + 1) % links as u32; } }
                    10 => { let ks = [k, k + 1, k, k + 2]; cx.update_keys(rows, &ks, |_, v| v.a += 3); for k in ks { if let Some(v) = m.rows.get_mut(&k) { v.a += 3 } } }
                    11 if r.below(4) == 0 => { let a = r.below(20) as i64; cx.retain(rows, |_, v| v.a < a); m.rows.retain(|_, v| v.a < a); }
                    _ => { let v = Row { a: r.below(30) as i64 - 6, g: r.below(4) as u32, link: r.below(links) as u32, name: format!("n{k}") }; cx.insert(rows, k, v.clone()); m.rows.insert(k, v); }
                }
            }
            
            let all: Vec<&Check> = checks.iter().chain(open.iter().flat_map(|o| &o.1)).collect();
            
            for (name, check) in all {
                if r.below(4) == 0 { continue; }
                if panics && r.below(5) == 0 { FUSE.set(r.below(30) as i64); let _ = catch_unwind(AssertUnwindSafe(|| check(cx, &m))); FUSE.set(-1); }
                if r.below(6) == 0 { continue; }
                if let Err(e) = check(cx, &m) { panic!("seed {seed} step {step}: {name}: {e}"); }
            }
            #[cfg(feature = "oracle")]
            if step % 10 == 0 && std::env::var("ORACLE").is_ok() { let bad = cx.__oracle(); assert!(bad.is_empty(), "seed {seed} step {step}: {bad:?}"); }
        }
    });
}
fn seeds() -> std::ops::Range<u64> { let g = |n: &str, d| std::env::var(n).ok().and_then(|s| s.parse().ok()).unwrap_or(d); let from = g("FROM", 1); from..from + g("SEEDS", 60) }
#[test] fn calm() { for s in seeds() { run(s, false) } }
#[test] fn panicking() { for s in seeds() { run(s, true) } }
