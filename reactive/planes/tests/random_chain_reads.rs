//! Panics in the rules a chain's stages read (computed cells in two
//! layers, a projection read by key, a map, a choice), sinks of every
//! column, plain rows.
#![cfg(feature = "oracle")]
#![allow(clippy::all)]
use craft_planes::*;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
struct Rng(u64);
impl Rng { fn below(&mut self, n: u64) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 % n } }
thread_local!(static FUSE: Cell<i64> = const { Cell::new(-1) });
fn tick() { let n = FUSE.get(); if n < 0 { return } if n == 0 { FUSE.set(-1); std::panic::resume_unwind(Box::new(())) } FUSE.set(n - 1) }
fn run(seed: u64) { root(|cx| {
    let r = &mut Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let (rows, notes) = (cx.keyed::<u32, i64>(), cx.keyed::<u32, i64>());
    let (x, y) = (cx.input(0i64), cx.input(0i64));
    let a = cx.derive(move |cx| { tick(); cx[x] / 2 });
    let b = cx.derive(move |cx| { tick(); cx[a] + cx[y] });
    let c = cx.derive(move |cx| { tick(); cx[y] % 2 });
    let p = cx.project(move |cx, out: &mut Draft<'_, u32, i64>| { tick(); let c = cx[c]; out.reconcile(cx.iter(notes).map(|(k, v)| (*k, v + c))) });
    let sum_p = p.incremental_iter().filter(move |cx, _, _| { tick(); cx[a] != 3 }).sum(cx);
    let map = cx.map(notes, move |cx, _, v| { tick(); v * 2 + cx[c] });
    let sel = cx.which(move |cx| { cx[a] as u32 });
    let mode = r.below(64);
    let on = move |n: u64| mode >> n & 1 != 0;
    let stage = move |cx: &Cx, k: &u32, v: &i64| { tick(); let mut t = *v; let n = (*v).rem_euclid(5) as u32;
        if on(0) { t += cx[b] } if on(1) { t += cx.get(p, &n).copied().unwrap_or(1) } if on(2) { t += cx[sum_p] } if on(3) { t += cx.map_get(map, &n).copied().unwrap_or(2) } if on(4) && sel.is(cx, k) { t += 100 } if on(5) { t += cx[c] } t };
    // Over the rows, or over what a chain made of them.
    let made = rows.incremental_iter().map(move |cx, _, v| { tick(); v + cx[c] }).collect(cx);
    macro_rules! sinks { ($s:expr) => { ( $s.incremental_iter().map(stage).sum(cx), $s.incremental_iter().map(stage).group_by(|_, _, t| t.rem_euclid(3)).fold(cx, 0, |a, b| { tick(); a + b }), $s.incremental_iter().map(stage).collect(cx), $s.incremental_iter().map(stage).sort_by_key(|_, _, t| -*t).take(3).collect(cx), $s.incremental_iter().map(stage).fold(cx, 0, |a, b| { tick(); a + b })) } }
    let s = (sinks!(rows), sinks!(made));
    let extra = cx.derive(move |cx| (cx[b], cx.len(p), cx[sum_p], cx.map_iter(map).count()));
    for step in 0..60 {
        for _ in 0..r.below(4) { let (k, v) = (r.below(6) as u32, r.below(20) as i64 - 4); match r.below(9) { 0 => { cx.remove(rows, &k); } 1..=3 => cx.insert(rows, k, v), 4 => cx.insert(notes, k, v), 5 => { cx.remove(notes, &k); } 6 => cx.set(x, v.abs() % 12), _ => cx.set(y, v) } }
        if r.below(3) == 0 { let _ = cx[extra]; }
        for (i, s) in [s.0, s.1].into_iter().enumerate() { for which in 0..5 {
            if r.below(3) == 0 { continue; }
            let got = |cx: &Cx| -> BTreeMap<i64, i64> { match which { 0 => [(0, cx[s.0])].into(), 1 => cx.iter(s.1).map(|(k, v)| (*k, *v)).collect(), 2 => cx.iter(s.2).map(|(k, v)| (*k as i64, *v)).collect(), 3 => cx[s.3].iter().enumerate().map(|(n, e)| (n as i64 * 1000 + e.0 as i64, e.1)).collect(), _ => [(0, cx[s.4])].into() } };
            if r.below(2) == 0 { FUSE.set(r.below(14) as i64); let _ = catch_unwind(AssertUnwindSafe(|| got(cx))); FUSE.set(-1); if r.below(2) == 0 { continue; } }
            let have = got(cx);
            let items: BTreeMap<u32, i64> = cx.iter(rows).map(|(k, v)| (*k, *v)).map(|(k, v)| (k, if i == 0 { v } else { v + cx[y] % 2 })).map(|(k, v)| {
                let (a, c) = (cx[x] / 2, cx[y] % 2); let n = v.rem_euclid(5) as u32; let note = cx.get(notes, &n).copied(); let mut t = v;
                if on(0) { t += a + cx[y] } if on(1) { t += note.map_or(1, |v| v + c) } if on(2) { t += if a != 3 { cx.iter(notes).map(|(_, v)| v + c).sum() } else { 0 } } if on(3) { t += note.map_or(2, |v| v * 2 + c) } if on(4) && a as u32 == k { t += 100 } if on(5) { t += c } (k, t) }).collect();
            let want: BTreeMap<i64, i64> = match which { 0 | 4 => [(0, items.values().sum())].into(), 1 => { let mut g = BTreeMap::new(); for t in items.values() { *g.entry(t.rem_euclid(3)).or_insert(0) += t; } g } 2 => items.iter().map(|(k, v)| (*k as i64, *v)).collect(), _ => { let mut l: Vec<_> = items.iter().map(|(k, v)| (*k as i64, *v)).collect(); l.sort_by_key(|e| (-e.1, e.0)); l.iter().take(3).enumerate().map(|(n, e)| (n as i64 * 1000 + e.0, e.1)).collect() } };
            assert_eq!(have, want, "seed {seed} step {step} source {i} sink {which} mode {mode:b}");
        } }
        let _ = cx[extra]; let bad = cx.__audit(); assert!(bad.is_empty(), "seed {seed} step {step} mode {mode:b}: {bad:?} x {} y {} a {} b {} c {} notes {:?}", cx[x], cx[y], cx[a], cx[b], cx[c], cx.iter(notes).map(|(k, v)| (*k, *v)).collect::<BTreeMap<_, _>>());
    }
}) }
#[test] fn holes() { let g = |n: &str, d| std::env::var(n).ok().and_then(|s| s.parse().ok()).unwrap_or(d); let from = g("FROM", 1); for s in from..from + g("SEEDS", 200) { run(s) } }
