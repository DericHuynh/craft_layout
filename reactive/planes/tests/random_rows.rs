//! Rows, sites and bindings, with panics and without.
//! `SEEDS` runs more of them (`FROM` the first).
#![allow(clippy::all)]
use craft_planes::host::{Binding, SharedCompute};
use craft_planes::*;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
struct Rng(u64);
impl Rng { fn below(&mut self, n: u64) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 % n } }
thread_local!(static LIVE: Cell<i64> = const { Cell::new(0) }; static FUSE: Cell<i64> = const { Cell::new(-1) });
fn tick() { let n = FUSE.get(); if n < 0 { return } if n == 0 { FUSE.set(-1); std::panic::resume_unwind(Box::new(())) } FUSE.set(n - 1) }
struct D { id: u32, last: Option<i64>, log: Rc<RefCell<HashMap<u32, i64>>>, times: Rc<RefCell<HashMap<u32, u32>>> }
impl D { fn new(id: u32, l: &Logs) -> D { LIVE.set(LIVE.get() + 1); D { id, last: None, log: l.0.clone(), times: l.1.clone() } } }
impl Drop for D { fn drop(&mut self) { LIVE.set(LIVE.get() - 1); self.log.borrow_mut().remove(&self.id); } }
type Logs = (Rc<RefCell<HashMap<u32, i64>>>, Rc<RefCell<HashMap<u32, u32>>>);
#[derive(PartialEq, Clone, Debug)] struct Val(Box<i64>);
impl Val { fn new(v: i64) -> Val { LIVE.set(LIVE.get() + 1); Val(Box::new(v)) } }
impl Drop for Val { fn drop(&mut self) { LIVE.set(LIVE.get() - 1) } }

fn run(seed: u64, panics: bool) -> Result<(), String> {
    LIVE.set(0);
    let out = RefCell::new(None);
    root(|cx| {
        let r = &mut Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let logs: Logs = Default::default();
        let rows = cx.keyed::<u32, i64>();
        let mut t: BTreeMap<u32, i64> = BTreeMap::new();
        let n = cx.input(1i64); let mut nv = 1;
        let mk = cx.derive(move |cx| cx[n] / 2);
        let keys: Rc<RefCell<HashMap<u32, u32>>> = Rc::default();
        // An effect that writes what others read: rounds.
        let echo = cx.input(0i64);
        cx.effect(move |cx| cx[n] * 10, move |cx, v| cx.set(echo, v));
        let echoed = Rc::new(Cell::new(0)); let e2 = echoed.clone();
        cx.effect(move |cx| cx[echo] + 1, move |_, v| e2.set(v));
        let table = cx.row_table();
        // Two sites (kept, not), a third made late.
        let deliver = |_: &mut Cx, d: &mut D, v: &Val| { d.last = Some(*v.0); d.log.borrow_mut().insert(d.id, *v.0); *d.times.borrow_mut().entry(d.id).or_default() += 1; };
        let k1 = keys.clone();
        let s1 = cx.site::<Val, D>(table, true, move |cx, row, _| { tick(); let k = k1.borrow()[&row]; Val::new(cx.get(rows, &k).copied().unwrap_or(-1) * 2 + cx[mk]) }, deliver);
        let k2 = keys.clone();
        let s2 = cx.site::<Val, D>(table, false, move |cx, row, _| { tick(); let k = k2.borrow()[&row]; let v = cx.get(rows, &k).copied().unwrap_or(-1); Val::new(if v % 2 == 0 { v } else { v + cx[echo] }) }, deliver);
        let bf = cx.bindings::<Val, D>(|_, d, v| { d.last = Some(*v.0); d.log.borrow_mut().insert(d.id, *v.0); *d.times.borrow_mut().entry(d.id).or_default() += 1; });
        struct Row { slot: u32, key: u32, a: u32, b: Option<u32> }
        let mut live: Vec<Row> = vec![];
        let mut next = 0u32;
        // Bindings: own (id, key, handle) and shared.
        let mut binds: Vec<(u32, u32, Binding, Option<usize>)> = vec![];
        let mut scopes: Vec<(Scope, Vec<(u32, u32)>)> = vec![];
        let mut shares: Vec<(Option<SharedCompute<Val, D>>, i64)> = vec![];
        let keyof: Rc<RefCell<HashMap<u32, u32>>> = Rc::default();
        for step in 0..80 {
            let at = format!("seed {seed} step {step}");
            macro_rules! must { ($c:expr, $($m:tt)*) => { if !$c { *out.borrow_mut() = Some(format!($($m)*)); return; } } }
            let inside = r.below(3) == 0;
            let ops = 1 + r.below(5);
            let mut body = |cx: &mut Cx| for _ in 0..ops {
                let key = r.below(8) as u32; let val = r.below(20) as i64;
                match r.below(16) {
                    0..3 => { cx.insert(rows, key, val); t.insert(key, val); }
                    3 => { cx.remove(rows, &key); t.remove(&key); }
                    4 => { if let Some(v) = cx.get_mut(rows, &key) { *v += 1; *t.get_mut(&key).unwrap() += 1; } }
                    5 => { cx.set(n, val); nv = val; }
                    6..8 => {
                        let fail = panics && r.below(4) == 0;
                        let slot = catch_unwind(AssertUnwindSafe(|| cx.add_row(table, |cx| { let _ = cx.get(rows, &key); if fail { std::panic::resume_unwind(Box::new(())) } })));
                        let Ok(slot) = slot else { continue };
                        keys.borrow_mut().insert(slot, key);
                        next += 2;
                        cx.put_member(s1, slot, D::new(next, &logs));
                        let b = (r.below(3) > 0).then(|| { cx.put_member(s2, slot, D::new(next + 1, &logs)); next + 1 });
                        live.push(Row { slot, key, a: next, b });
                    }
                    8 if !live.is_empty() => { let i = r.below(live.len() as u64) as usize; let row = live.swap_remove(i); cx.end_row(table, row.slot); }
                    9..11 if !live.is_empty() => { let i = r.below(live.len() as u64) as usize; live[i].key = key; keys.borrow_mut().insert(live[i].slot, key); cx.rekey_row(table, live[i].slot, |cx| { let _ = cx.get(rows, &key); }); }
                    11 => { next += 2; let b = cx.bind(bf, D::new(next, &logs), move |cx| { tick(); Val::new(cx.get(rows, &key).copied().unwrap_or(-1) + cx[mk]) }); binds.push((next, key, b, None)); }
                    12 => {
                        if shares.is_empty() || r.below(4) == 0 { let c = val; let ko = keyof.clone(); let sh = cx.share::<Val, D>(bf, move |cx, d| { tick(); let k = ko.borrow()[&d.id]; Val::new(cx.get(rows, &k).copied().unwrap_or(-1) * 3 + cx[echo] + c) }); shares.push((Some(sh), c)); }
                        let i = r.below(shares.len() as u64) as usize;
                        if let Some(sh) = shares[i].0 { next += 2; keyof.borrow_mut().insert(next, key); let b = cx.bind_shared(sh, D::new(next, &logs)); binds.push((next, key, b, Some(i))); }
                    }
                    13 if !shares.is_empty() => { let i = r.below(shares.len() as u64) as usize; if let Some(sh) = shares[i].0.take() { cx.unshare(sh); } }
                    14 if !binds.is_empty() => { let i = r.below(binds.len() as u64) as usize; let b = binds.swap_remove(i); cx.dispose(b.2); }
                    15 => if scopes.is_empty() || r.below(2) == 0 { let mut mine = vec![]; let (s, _) = cx.scope(|cx| for _ in 0..3 { next += 2; let k = next % 8; cx.bind(bf, D::new(next, &logs), move |cx| { tick(); Val::new(cx.get(rows, &k).copied().unwrap_or(-1) + cx[mk]) }); mine.push((next, k)); }); scopes.push((s, mine)); } else { let i = r.below(scopes.len() as u64) as usize; let s = scopes.swap_remove(i); cx.dispose(s.0); },
                    _ => {}
                }
            };
            if inside { cx.transaction(|cx| body(cx)) } else { body(cx) }
            if panics && r.below(3) == 0 { FUSE.set(r.below(12) as i64); let _ = catch_unwind(AssertUnwindSafe(|| cx.flush())); FUSE.set(-1); }
            cx.flush();
            let mut want: BTreeMap<u32, i64> = BTreeMap::new();
            let v = |k: &u32| t.get(k).copied().unwrap_or(-1);
            must!(echoed.get() == nv * 10 + 1, "echo {at}");
            for row in &live { want.insert(row.a, v(&row.key) * 2 + nv / 2); if let Some(b) = row.b { let v = v(&row.key); want.insert(b, if v % 2 == 0 { v } else { v + nv * 10 }); } }
            for b in &binds { want.insert(b.0, match b.3 { None => v(&b.1) + nv / 2, Some(i) => v(&b.1) * 3 + nv * 10 + shares[i].1 }); }
            for s in &scopes { for b in &s.1 { want.insert(b.0, v(&b.1) + nv / 2); } }
            let got: BTreeMap<u32, i64> = logs.0.borrow().iter().map(|(k, v)| (*k, *v)).collect();
            must!(got == want, "{at}: got {got:?}\nwant {want:?}");
            // One delivery a target a flush at most (all made and settled in one).
            if inside && !panics { for (k, n) in logs.1.borrow().iter() { must!(*n == 1 || !want.contains_key(k), "{at}: {k} delivered {n} times"); } }
            logs.1.borrow_mut().clear();
            let kept = live.len() + binds.len() + scopes.iter().map(|s| s.1.len()).sum::<usize>();
            let targets = want.len();
            must!(LIVE.get() == (kept + targets) as i64 || panics, "{at}: {} live, {kept} values {targets} targets", LIVE.get());
            #[cfg(feature = "oracle")] { let bad: Vec<_> = cx.__oracle().into_iter().filter(|b| !b.contains("not its rule")).collect(); must!(bad.is_empty(), "{at}: {bad:?}"); }
        }
    });
    if let Some(e) = out.take() { return Err(e); }
    if !panics && LIVE.get() != 0 { return Err(format!("seed {seed}: {} left at the end", LIVE.get())); }
    Ok(())
}

#[test]
fn rows() {
    let e = |n: &str, d: u64| std::env::var(n).ok().and_then(|s| s.parse().ok()).unwrap_or(d);
    let mut found = 0;
    for seed in e("FROM", 1)..e("FROM", 1) + e("SEEDS", 80) { for p in [false, true] {
        match catch_unwind(|| run(seed, p)) { Ok(Ok(())) => {} Ok(Err(m)) => { found += 1; eprintln!("FAIL panics {p} {m}"); } Err(e) => { found += 1; eprintln!("FAIL panic seed {seed} panics {p}: {:?}", e.downcast_ref::<String>().map(|s| s.as_str()).or(e.downcast_ref::<&str>().copied())); } }
        if found > 6 { panic!("enough"); }
    } }
    assert_eq!(found, 0);
}
