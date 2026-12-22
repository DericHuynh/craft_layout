//! Writable models written by field, by loan and whole.
//! `SEEDS` runs more of them (`FROM` the first).
#![allow(clippy::all)]
use craft_planes::*;
use std::{cell::RefCell, rc::Rc};
#[derive(PartialEq, Clone, Debug, Model)]
pub struct Inner { pub x: i64, pub flag: bool }
#[derive(PartialEq, Clone, Debug, Model)]
pub struct Rec { pub a: i64, #[model] pub inner: Inner, pub name: String }
struct Rng(u64);
impl Rng { fn below(&mut self, n: u64) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 % n } }
fn make(m: i64, z: i64) -> Rec { Rec { a: m, inner: Inner { x: m * z, flag: m % 2 == 0 }, name: format!("{}", m % 3) } }
#[test]
fn writable_models() {
    let e = |n: &str, d: u64| std::env::var(n).ok().and_then(|s| s.parse().ok()).unwrap_or(d);
    for seed in e("FROM", 1)..e("FROM", 1) + e("SEEDS", 600) { root(|cx| {
        let r = &mut Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let (n, z) = (cx.input(4i64), cx.input(1i64)); let (mut nv, mut zv) = (4i64, 1i64);
        let mid = cx.derive(move |cx| cx[n] / 2);
        let w = cx.writable(move |cx| make(cx[mid], cx[z])); let mut cur = make(2, 1); let (mut ran, mut zd) = (2i64, false);
        macro_rules! pull { () => { if zd || nv / 2 != ran { cur = make(nv / 2, zv); ran = nv / 2; zd = false; } } }
        let whole = cx.derive(move |cx| cx[w].clone());
        let fa = cx.derive(move |cx| cx[w].a); let fx = cx.derive(move |cx| cx[w].inner.x); let fi = cx.derive(move |cx| cx[w].inner.clone()); let fnm = cx.derive(move |cx| cx[w].name.clone());
        let told: Rc<RefCell<Vec<i64>>> = Rc::default(); let t2 = told.clone();
        cx.effect(move |cx| cx[w].inner.x, move |_, v| t2.borrow_mut().push(v));
        cx.flush(); let mut last = cur.inner.x; told.borrow_mut().clear();
        for step in 0..60 {
            let tx = r.below(3) == 0; let k = 1 + r.below(3);
            // Written before its rule ran again: the rule's value first.
            let mut body = |cx: &mut Cx| for _ in 0..k { let v = r.below(9) as i64; let o = r.below(9); if std::env::var("DBG").is_ok() { eprintln!("   op {o} v {v}"); } match o {
                0 | 1 => { cx.set(n, v); nv = v; }
                2 => { if v % 3 != zv { zd = true; } zv = v % 3; cx.set(z, zv); }
                3 => { pull!(); cur.a = v; cx[w].a = v; }
                4 => { pull!(); cur.inner.x = v; cx[w].inner.x = v; }
                5 => { pull!(); cur.name = v.to_string(); *cx.fields(w).name = v.to_string(); }
                6 => { pull!(); cur = make(v, 7); if v % 2 == 0 { cx.set(w, cur.clone()); } else { cx[w] = cur.clone(); } }
                7 => { pull!(); cur.inner = Inner { x: v, flag: true }; cx[w].inner = cur.inner.clone(); }
                _ => { pull!(); let mut f = cx.fields(w); *f.name = "f".into(); if v % 2 == 0 { *f.a += 1; cur.a += 1; } cur.name = "f".into(); }
            } };
            if tx { cx.transaction(|cx| body(cx)) } else { body(cx) }
            if std::env::var("DBG").is_ok() { eprintln!("{step} n {nv} z {zv} tx {tx} {cur:?}"); }
            let at = format!("seed {seed} step {step}"); if tx { pull!(); } if r.below(4) == 0 { continue; } pull!();
            if r.below(3) > 0 { assert_eq!(cx[fx], cur.inner.x, "x {at}"); }
            if r.below(2) == 0 { assert_eq!(cx[whole], cur, "whole {at}"); }
            assert_eq!(cx[fa], cur.a, "a {at}"); assert_eq!(cx[fi], cur.inner, "inner {at}"); assert_eq!(cx[fnm], cur.name, "name {at}");
            if r.below(2) == 0 { cx.flush(); if cur.inner.x != last { assert_eq!(told.borrow().last(), Some(&cur.inner.x), "told {at}"); } last = cur.inner.x; told.borrow_mut().clear(); }
            #[cfg(feature = "oracle")] { let bad = cx.__oracle(); assert!(bad.is_empty() || bad.iter().all(|b| b.contains("not its rule")), "{at} {bad:?}"); }
        }
    }) }
}
