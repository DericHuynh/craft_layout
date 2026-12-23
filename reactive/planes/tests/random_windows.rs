//! Chains in an order, of filters, maps and windows mixed at random, are
//! what the same steps of an `Iterator` give of the sorted entries: over a
//! collection, a map and a projection changing at random, the closures
//! reading cells and panicking at random.
use craft_planes::{Cx, Derived, root};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};

struct Rng(u64);
impl Rng { fn below(&mut self, n: u64) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 % n } }
thread_local!(static FUSE: Cell<i64> = const { Cell::new(-1) });
fn tick() { let n = FUSE.get(); if n < 0 { return } if n == 0 { FUSE.set(-1); std::panic::resume_unwind(Box::new(())) } FUSE.set(n - 1) }

type Item = (u32, i64);
/// `Filter`, `FilterMap` and `Map` by a number: what they do and read.
#[derive(Clone, Copy, Debug)]
enum Step { Skip(usize), Take(usize), Rev, Filter(u32), FilterMap(u32), Map(u32), Inspect }
#[derive(Clone, Copy, Debug)]
enum Sort { Key, By(u32), Compare }
#[derive(Clone, Copy, Debug)]
enum End { Collect, First, Last, Nth(usize), Position(u32) }
#[derive(Clone, Copy, Debug)]
enum Shown { Items(Derived<Vec<Item>>), One(Derived<Option<Item>>), Place(Derived<Option<usize>>) }
#[derive(PartialEq, Debug)]
enum Value { Items(Vec<Item>), One(Option<Item>), Place(Option<usize>) }

// What the closures do, of the entry, the item, and what they read (`x`).
fn keep(n: u32, k: u32, v: i64, x: i64) -> bool { (v + x + (n / 4) as i64 * k as i64).rem_euclid(2 + n as i64 % 3) != 0 }
fn change(n: u32, k: u32, v: i64, x: i64) -> i64 { if n / 4 % 2 == 0 { v / 2 + x } else { x - v + k as i64 } }
fn key(n: u32, k: u32, v: i64, x: i64) -> i64 { if n / 4 % 2 == 0 { (v + x).rem_euclid(5) } else { (x - v) * (k % 2) as i64 } }

/// The chain `$o` with the steps to come, up to as many closures as `$left`
/// has.
macro_rules! go {
    ($cx:ident, $o:expr, $steps:ident, $end:ident, $read:ident, [$($left:tt)*]) => {{
        let mut o = $o;
        while let Some(s) = $steps.first().copied() {
            o = match s { Step::Skip(n) => o.skip(n), Step::Take(n) => o.take(n), Step::Rev => o.rev(), _ => break };
            $steps = &$steps[1..];
        }
        go!(@closure $cx, o, $steps, $end, $read, [$($left)*])
    }};
    (@closure $cx:ident, $o:ident, $steps:ident, $end:ident, $read:ident, []) => { go!(@end $cx, $o, $steps, $end) };
    (@closure $cx:ident, $o:ident, $steps:ident, $end:ident, $read:ident, [. $($left:tt)*]) => {
        match $steps.split_first() {
            None => go!(@end $cx, $o, $steps, $end),
            Some((&s, rest)) => {
                let mut rest = rest;
                match s {
                    Step::Filter(n) => go!($cx, $o.filter(move |cx, k, v| { tick(); keep(n, *k, *v, $read(cx, n, *k)) }), rest, $end, $read, [$($left)*]),
                    Step::FilterMap(n) => go!($cx, $o.filter_map(move |cx, k, v| { tick(); let x = $read(cx, n, *k); keep(n, *k, *v, x).then(|| change(n, *k, *v, x)) }), rest, $end, $read, [$($left)*]),
                    Step::Map(n) => go!($cx, $o.map(move |cx, k, v| { tick(); change(n, *k, *v, $read(cx, n, *k)) }), rest, $end, $read, [$($left)*]),
                    Step::Inspect => go!($cx, $o.inspect(|_, _, _| tick()), rest, $end, $read, [$($left)*]),
                    _ => unreachable!(),
                }
            }
        }
    };
    (@end $cx:ident, $o:ident, $steps:ident, $end:ident) => {{
        assert!($steps.is_empty());
        match $end {
            End::Collect => Shown::Items($o.collect($cx)),
            End::First => Shown::One($o.first($cx)),
            End::Last => Shown::One($o.last($cx)),
            End::Nth(i) => Shown::One($o.nth($cx, i)),
            End::Position(k) => Shown::Place($o.position_of($cx, k)),
        }
    }};
}
/// How many closures a chain has at most: in the keys' order and by a
/// comparator, and by a sort key.
const CLOSURES: (u64, u64) = (2, 3);

/// The same of the sorted items.
fn want(mut items: Vec<Item>, sort: Sort, steps: &[Step], end: End, read: &dyn Fn(u32, u32) -> i64) -> Value {
    match sort {
        Sort::Key => {}
        Sort::By(n) => items.sort_by_key(|&(k, v)| key(n, k, v, read(n, k))),
        Sort::Compare => items.sort_by_key(|&(_, v)| std::cmp::Reverse(v / 3)),
    }
    let mut it: Box<dyn Iterator<Item = Item> + '_> = Box::new(items.into_iter());
    for s in steps {
        it = match *s {
            Step::Skip(n) => Box::new(it.skip(n)),
            Step::Take(n) => Box::new(it.take(n)),
            Step::Rev => Box::new(it.collect::<Vec<_>>().into_iter().rev()),
            Step::Filter(n) => Box::new(it.filter(move |&(k, v)| keep(n, k, v, read(n, k)))),
            Step::FilterMap(n) => Box::new(it.filter_map(move |(k, v)| { let x = read(n, k); keep(n, k, v, x).then(|| (k, change(n, k, v, x))) })),
            Step::Map(n) => Box::new(it.map(move |(k, v)| (k, change(n, k, v, read(n, k))))),
            Step::Inspect => it,
        };
    }
    match end {
        End::Collect => Value::Items(it.collect()),
        End::First => Value::One(it.next()),
        End::Last => Value::One(it.last()),
        End::Nth(i) => Value::One(it.nth(i)),
        End::Position(k) => Value::Place(it.position(|e| e.0 == k)),
    }
}

fn run(seed: u64) {
    root(|cx| {
        let r = &mut Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let (rows, other) = (cx.keyed::<u32, i64>(), cx.keyed::<u32, i64>());
        let x = cx.input(0i64);
        let half = cx.derive(move |cx| cx[x] / 2);
        // A closure's `n` says what it reads: a cell, a computed one, an
        // entry by key, or nothing.
        let read = move |cx: &Cx, n: u32, k: u32| match n % 4 { 0 => cx[half], 1 => cx.get(other, &k).copied().unwrap_or(1), 2 => cx[x], _ => 0 };
        let map = cx.map(rows, move |cx, k, v| { tick(); v + cx.get(other, k).copied().unwrap_or(0) });
        let kept = rows.incremental_iter().filter(move |cx, _, v| { tick(); *v >= cx[half] }).collect(cx);
        let span = [6, 20][r.below(2) as usize];
        let mut chains = vec![];
        for i in 0..4 {
            let sort = match r.below(6) { 0 => Sort::Key, 1 => Sort::Compare, _ => Sort::By(r.below(16) as u32) };
            let mut left = if let Sort::By(_) = sort { CLOSURES.1 } else { CLOSURES.0 };
            let steps: Vec<Step> = (0..r.below(8)).map(|_| {
                let n = r.below(16) as u32;
                let closure = left > 0 && r.below(2) == 0;
                if closure { left -= 1; }
                match (closure, r.below(6)) {
                    (true, 0..=2) => Step::Filter(n), (true, 3) => Step::FilterMap(n), (true, 4) => Step::Map(n), (true, _) => Step::Inspect,
                    (_, 0 | 1) => Step::Rev, (_, 2 | 3) => Step::Skip(r.below(4) as usize), _ => Step::Take(r.below(span) as usize),
                }
            }).collect();
            let end = match r.below(8) { 0 => End::First, 1 => End::Last, 2 => End::Nth(r.below(4) as usize), 3 => End::Position(r.below(span) as u32), _ => End::Collect };
            let source = r.below(3);
            let make = |cx: &mut Cx| {
                macro_rules! from { ($chain:ident => $sorted:expr) => { match source { 0 => { let $chain = rows.incremental_iter(); $sorted } 1 => { let $chain = map.incremental_iter(); $sorted } _ => { let $chain = kept.incremental_iter(); $sorted } } } }
                let compare = |a: &i64, b: &i64| { tick(); (b / 3).cmp(&(a / 3)) };
                let mut todo = &steps[..];
                match sort {
                    Sort::Key => go!(cx, from!(c => c.rev().rev()), todo, end, read, [. .]),
                    Sort::Compare => go!(cx, from!(c => c.sort_by(compare)), todo, end, read, [. .]),
                    Sort::By(n) => {
                        let by = move |cx: &Cx, k: &u32, v: &i64| { tick(); key(n, *k, *v, read(cx, n, *k)) };
                        go!(cx, from!(c => c.sort_by_key(by)), todo, end, read, [. . .])
                    }
                }
            };
            // The last one is a scope's, which ends midway.
            let (scope, shown) = if i == 3 { let (s, h) = cx.scope(make); (Some(s), h) } else { (None, make(cx)) };
            chains.push((shown, source, sort, steps, end, scope));
        }
        let (mut m, mut o, mut xv) = (BTreeMap::<u32, i64>::new(), BTreeMap::<u32, i64>::new(), 0i64);
        for step in 0..40 {
            if step == 30 { let gone = chains.pop().unwrap(); cx.dispose(gone.5.unwrap()); }
            for _ in 0..r.below(5) {
                let (k, v) = (r.below(span) as u32, r.below(40) as i64 - 10);
                match r.below(16) {
                    0..=3 => { cx.remove(rows, &k); m.remove(&k); }
                    4 => { xv = v; cx.set(x, v); }
                    5 => { cx.insert(other, k, v); o.insert(k, v); }
                    6 => { cx.remove(other, &k); o.remove(&k); }
                    7 if r.below(8) == 0 => { cx.retain(rows, |_, w| *w < v); m.retain(|_, w| *w < v); }
                    _ => { cx.insert(rows, k, v); m.insert(k, v); }
                }
            }
            for (shown, source, sort, steps, end, _) in &chains {
                if r.below(4) == 0 { continue; }
                let get = |cx: &Cx| match shown { Shown::Items(h) => Value::Items(cx[*h].clone()), Shown::One(h) => Value::One(cx[*h]), Shown::Place(h) => Value::Place(cx[*h]) };
                if r.below(5) == 0 { FUSE.set(r.below(60) as i64); let _ = catch_unwind(AssertUnwindSafe(|| get(cx))); FUSE.set(-1); if r.below(3) == 0 { continue; } }
                let items: Vec<Item> = m.iter().filter(|(_, v)| *source < 2 || **v >= xv / 2).map(|(k, v)| (*k, if *source == 1 { v + o.get(k).copied().unwrap_or(0) } else { *v })).collect();
                let read = |n: u32, k: u32| match n % 4 { 0 => xv / 2, 1 => o.get(&k).copied().unwrap_or(1), 2 => xv, _ => 0 };
                assert_eq!(get(cx), want(items, *sort, steps, *end, &read), "seed {seed} step {step}: source {source}, {sort:?} {steps:?} {end:?}");
            }
        }
    });
}

#[test]
fn as_an_iterators() {
    let of = |n: &str, d| std::env::var(n).ok().and_then(|s| s.parse().ok()).unwrap_or(d);
    let from: u64 = of("FROM", 1);
    for s in from..from + of("SEEDS", 100) { run(s) }
}
