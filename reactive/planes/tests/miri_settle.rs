//! `settle` and `flush_in` under Miri: small graphs, 2 and 3 threads,
//! values on the heap (a value read while written, or after it went, is
//! caught, and a data race). Natively they run too, in a moment.
//!
//! ```sh
//! MIRIFLAGS="-Zmiri-tree-borrows -Zmiri-ignore-leaks -Zmiri-many-seeds=0..8" \
//!     cargo +nightly miri test --locked --features oracle --test miri_settle
//! ```
//!
//! Tree Borrows, as `crossbeam-epoch` (under `rayon`) breaks Stacked
//! Borrows; leaks ignored, as the pools (statics) are never joined, which
//! Miri counts as a leak.
#![cfg(feature = "std")]

use craft_planes::{Cx, Derived, Family, Input, Keyed, Pool, Shared};
use rand::{Rng, SeedableRng, rngs::StdRng};
use std::sync::{Arc, Mutex};

const STEPS: usize = if cfg!(miri) { 3 } else { 12 };
const SEEDS: u64 = if cfg!(miri) { 1 } else { 300 };

fn s(v: u64) -> String { format!("value number {v}") }
fn n(v: &str) -> u64 { v["value number ".len()..].parse().unwrap() }

#[derive(Clone, Copy)]
enum Src { I(Input<String>), D(Derived<String>), M(Family<u64, String>, u64), K(Keyed<u64, String>, u64), S(Derived<u64>) }

fn read(cx: &Cx<Shared>, src: Src) -> u64 {
    match src {
        Src::I(h) => n(&cx[h]),
        Src::D(h) => n(&cx[h]),
        Src::M(f, k) => n(cx.at(f, &k)),
        Src::K(c, k) => cx.get(c, &k).map_or(7, |v| n(v)),
        Src::S(h) => cx[h],
    }
}

type Log = Arc<Mutex<Vec<(usize, u64)>>>;
struct Twin { cx: Cx<Shared>, inputs: Vec<Input<String>>, keyed: Keyed<u64, String>, derived: Vec<Derived<String>>, log: Log }

/// A random graph: cells over inputs, each other (a borrow of the first
/// held across the reads after it), members, entries missing or there, and
/// a sum; which are read depends on the first; some reads untracked.
fn build(seed: u64, n_in: usize, n_der: usize, n_eff: usize) -> Twin {
    let mut r = StdRng::seed_from_u64(seed);
    let mut cx = Cx::<Shared>::new();
    let inputs: Vec<_> = (0..n_in).map(|i| cx.input(s(i as u64))).collect();
    let first = inputs[0];
    let fam = cx.family(move |cx, k: &u64| s(n(&cx[first]) % 5 + k));
    let keyed = cx.keyed::<u64, String>();
    for k in 0..3 { cx.insert(keyed, k * 2, s(k)); }
    let total = keyed.incremental_iter().map(|_: &Cx<Shared>, _, v| n(v)).sum(&mut cx);
    let mut derived: Vec<Derived<String>> = Vec::new();
    for _ in 0..n_der {
        let deps: Vec<Src> = (0..r.random_range(1..4)).map(|_| match r.random_range(0..12) {
            0..3 => Src::I(inputs[r.random_range(0..n_in)]),
            3..9 if !derived.is_empty() => Src::D(derived[r.random_range(0..derived.len())]),
            9 => Src::M(fam, r.random_range(0..4)),
            10 => Src::S(total),
            _ => Src::K(keyed, r.random_range(0..6)),
        }).collect();
        let untracked = seed % 2 == 0 && r.random_range(0..4) == 0;
        let m = [3, 50][r.random_range(0..2)];
        derived.push(cx.derive(move |cx| {
            let held = match deps[0] { Src::D(h) => Some(&cx[h]), _ => None };
            let sel = read(cx, deps[0]);
            let mut acc = sel;
            let to = if sel % 2 == 0 { deps.len() } else { deps.len().min(2) };
            for &d in &deps[1..to] { acc = acc * 31 + read(cx, d); }
            if untracked { acc += cx.untrack(|cx| n(&cx[first])); }
            if let Some(held) = held { assert_eq!(n(held), sel); }
            s(acc % m)
        }));
    }
    let log: Log = Arc::default();
    let echo = cx.input(0u64);
    for e in 0..n_eff {
        let d = derived[r.random_range(0..derived.len())];
        let l = log.clone();
        if e % 3 == 0 { cx.effect(move |cx| cx[d].clone(), move |cx, v| { l.lock().unwrap().push((e, n(&v))); cx[echo] = n(&v) % 5; }); }
        else { cx.effect(move |cx| (cx[d].clone(), cx[echo]), move |_, (v, w)| l.lock().unwrap().push((e, n(&v) * 10 + w))); }
    }
    Twin { cx, inputs, keyed, derived, log }
}

/// One twin settles on `threads`, the other is read on one.
fn differential(seed: u64, threads: usize) {
    let (mut a, mut b) = (build(seed, 3, 14, 4), build(seed, 3, 14, 4));
    let mut r = StdRng::seed_from_u64(seed ^ 0x9e37);
    for step in 0..STEPS {
        for _ in 0..r.random_range(1..4) {
            let (i, v) = (r.random_range(0..a.inputs.len()), r.random_range(0..40));
            a.cx[a.inputs[i]] = s(v);
            b.cx[b.inputs[i]] = s(v);
        }
        let (k, v) = (r.random_range(0..6), r.random_range(0..9));
        match r.random_range(0..3) {
            0 => { a.cx.insert(a.keyed, k, s(v)); b.cx.insert(b.keyed, k, s(v)); }
            1 => { a.cx.remove(a.keyed, &k); b.cx.remove(b.keyed, &k); }
            _ => {}
        }
        if step % 2 == 0 { a.cx.__settle_with(threads, 0); a.cx.flush(); } else { a.cx.__flush_with(threads, 0); }
        b.cx.flush();
        assert_eq!(*a.log.lock().unwrap(), *b.log.lock().unwrap(), "seed {seed} step {step}: deliveries");
        for (i, (&x, &y)) in a.derived.iter().zip(&b.derived).enumerate() { assert_eq!(a.cx[x], b.cx[y], "seed {seed} step {step}: cell {i}"); }
        // (It runs every rule again: one that read untracked may differ.)
        #[cfg(feature = "oracle")]
        if seed % 2 == 1 { assert_eq!(a.cx.__oracle(), [""; 0], "seed {seed} step {step}"); assert_eq!(b.cx.__oracle(), [""; 0]); }
    }
}

#[test]
fn random_graphs_on_two_threads() { for seed in 0..SEEDS { differential(seed, 2); } }

#[test]
fn random_graphs_on_three_threads() { for seed in 1000..1000 + SEEDS { differential(seed, 3); } }

/// Every link reads the one before and the first: threads pull, wait for
/// each other's, and steal.
#[test]
fn a_chain_with_a_shared_source() {
    let mut cx = Cx::<Shared>::new();
    let x = cx.input(s(1));
    let first = cx.derive(move |cx| s(n(&cx[x]) + 1));
    let mut ends = Vec::new();
    for c in 0..4u64 {
        let mut prev = first;
        for _ in 0..3 { let p = prev; prev = cx.derive(move |cx| { let f = &cx[first]; let v = n(&cx[p]); s(n(f) + v + c) }); }
        ends.push(prev);
    }
    let e = ends.clone();
    let all = cx.derive(move |cx| s(e.iter().map(|&d| n(&cx[d])).sum()));
    for v in 1..3 {
        cx.set(x, s(v));
        cx.__settle_with(3, 0);
        // (v+1) * 4 + 3c for chain c.
        assert_eq!(n(&cx[all]), (v + 1) * 16 + 18);
    }
}

/// A rule panics on a thread: the panic reaches the caller, no value is
/// lost or dropped twice, and the next settle is right.
#[test]
fn a_panic_on_a_thread() {
    let mut cx = Cx::<Shared>::new();
    let x = cx.input(1u64);
    let cells: Vec<_> = (0..6u64).map(|i| cx.derive(move |cx| { let v = cx[x]; assert!(!(v == 2 && i == 3), "boom"); s(v + i) })).collect();
    let over: Vec<_> = cells.iter().map(|&c| cx.derive(move |cx| s(n(&cx[c]) + 1))).collect();
    cx.__settle_with(2, 0);
    cx[x] = 2;
    assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| cx.__settle_with(2, 0))).is_err());
    cx[x] = 4;
    cx.__settle_with(2, 0);
    for (i, &d) in over.iter().enumerate() { assert_eq!(n(&cx[d]), 5 + i as u64); }
}

/// The pool's own helpers: their disjoint writes, and a short part.
#[test]
fn pool_helpers() {
    let pool = Pool::new(2);
    let items: Vec<u64> = (0..12).collect();
    let want: Vec<String> = items.iter().map(|&i| s(i)).collect();
    assert_eq!(pool.map(&items, 1, |&i| s(i)), want);
    assert_eq!(pool.map_with(&items, 1, || 0u64, |c, &i| { *c += 1; s(i) }), want);
    let mut out = vec![s(9)];
    pool.fill(&mut out, &[2, 0, 3], |k, part| while part.len() < part.capacity() { part.push(s(k as u64)) });
    assert_eq!(out, [9, 0, 0, 2, 2, 2].map(s));
    assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| pool.fill(&mut out, &[2, 2], |k, part| for _ in 0..=k { part.push(s(1)) }))).is_err());
    assert_eq!(out.len(), 6);
    let mut col: Vec<String> = (0..12).map(s).collect();
    pool.each_sorted(&[0, 3, 4, 11], &mut col, 1, |i, v| *v = s(i as u64 * 2));
    assert!(pool.each_distinct_checked(&[7, 1, 10, 2], &mut col, 1, |i, v| *v = s(i as u64 * 3)));
    assert_eq!(col, [0, 3, 6, 6, 8, 5, 6, 21, 8, 9, 30, 22].map(s));
}
