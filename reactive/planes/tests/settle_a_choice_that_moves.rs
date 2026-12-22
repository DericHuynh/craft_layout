#![cfg(feature = "std")]
//! The choice of a `which` (or the set of a `members`) that asks another,
//! made after it. The choices were looked at once, in the order made: the
//! first did not see the second move. A read gave the old answer, an effect
//! was not told, and `settle` left cells to be run. Two that move each
//! other kept `settle` going for ever.
use craft_planes::{Cx, Model, Derived, Input, Members, Pool, Shared, Which, root};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

const N: usize = 4;

/// `N` choices, each reading the one made after it (the last an input), by
/// `which` or `members`; per choice, `rows` cells asking whether they are
/// chosen. Every rule counts its runs.
struct Chain { cx: Cx<Shared>, x: Input<u32>, rows: Vec<Derived<u32>>, ran: Arc<AtomicU64> }

fn chain(rows: u32, sets: bool) -> Chain {
    let mut cx = Cx::<Shared>::new();
    let ran = Arc::new(AtomicU64::new(0));
    let x = cx.input(0u32);
    let which = cx.input(Vec::<Which<u32>>::new());
    let members = cx.input(Vec::<Members<u32, BTreeSet<u32>>>::new());
    let mut cells = Vec::new();
    for i in 0..N {
        // The next one's answer (none made yet: the first's, for now).
        let next = move |cx: &Cx<Shared>| if i + 1 == N { cx[x] } else if sets { cx[members].get(i + 1).is_some_and(|m| m.is(cx, &1)) as u32 } else { cx[which].get(i + 1).is_some_and(|w| w.is(cx, &1)) as u32 };
        let r = ran.clone();
        if sets { let m = cx.members(move |cx| { r.fetch_add(1, Relaxed); BTreeSet::from([next(cx)]) }); cx[members].push(m); }
        else { let w = cx.which(move |cx| { r.fetch_add(1, Relaxed); next(cx) }); cx[which].push(w); }
        for k in 0..rows {
            let r = ran.clone();
            let asks = cx.derive(move |cx| { r.fetch_add(1, Relaxed); if sets { cx[members][i].is(cx, &k) as u32 } else { cx[which][i].is(cx, &k) as u32 } });
            let r = ran.clone();
            cells.push(asks);
            cells.push(cx.derive(move |cx| { r.fetch_add(1, Relaxed); cx[asks] * 10 + k }));
        }
    }
    Chain { cx, x, rows: cells, ran }
}

impl Chain {
    /// The rows read; none of their rules runs, and all are right.
    #[track_caller]
    fn settled(&mut self, chosen: u32, what: &str) {
        let ran = self.ran.load(Relaxed);
        let rows = self.rows.len() / (2 * N);
        for (i, &d) in self.rows.clone().iter().enumerate() {
            let k = (i / 2 % rows) as u32;
            let asks = (k == chosen) as u32;
            assert_eq!(self.cx[d], if i % 2 == 0 { asks } else { asks * 10 + k }, "{what}, cell {i}");
        }
        assert_eq!(self.ran.load(Relaxed), ran, "{what}: rules run by reads");
    }
}
#[test]
fn a_read_and_an_effect_see_the_choice_that_moved() {
    root(|cx| {
        let x = cx.input(0u32);
        let later = cx.input(None::<Which<u32>>);
        let first = cx.which(move |cx| cx[later].is_some_and(|w| w.is(cx, &1)) as u32);
        let second = cx.which(move |cx| cx[x]);
        cx[later] = Some(second);
        let asks = [0, 1].map(|k| cx.derive(move |cx| first.is(cx, &k)));
        assert_eq!(asks.map(|d| cx[d]), [true, false]);
        cx.set(x, 1);
        assert!(cx[asks[1]]);
        assert!(!cx[asks[0]]);
        let told = Rc::new(RefCell::new(Vec::new()));
        let t = told.clone();
        cx.effect(move |cx| cx[asks[1]], move |_, v| t.borrow_mut().push(v));
        cx.flush();
        cx.set(x, 0);
        cx.flush();
        cx.transaction(|cx| cx.set(x, 1));
        assert_eq!(*told.borrow(), [true, false, true]);
    });
}

#[derive(Clone, Default, PartialEq, Debug, Model)]
struct Row { chosen: bool, size: u32 }

/// What refreshes a cell without reading it, a write over its value or a
/// look at its answer, sees the choice move as a read does.
#[test]
fn a_write_or_a_look_sees_the_choice_that_moved() {
    root(|cx| {
        let x = cx.input(0u32);
        let w = cx.which(move |cx| cx[x]);
        let draft = cx.writable(move |cx| w.is(cx, &1));
        assert!(!cx[draft]);
        // It is true now: false is a change.
        cx.set(x, 1);
        cx.set(draft, false);
        assert!(!cx[draft]);
        // Written whole, and by a field: the write holds.
        cx.set(x, 0);
        cx[draft] = true;
        assert!(cx[draft]);
        let row = cx.writable(move |cx| Row { chosen: w.is(cx, &1), size: 1 });
        assert_eq!(cx[row], Row { chosen: false, size: 1 });
        cx.set(x, 1);
        *cx.fields(row).size = 7;
        assert_eq!(cx[row], Row { chosen: true, size: 7 });
    });
    root(|cx| {
        let x = cx.input(0u32);
        let w = cx.which(move |cx| cx[x]);
        let answer = cx.derive(move |cx| { let v = w.is(cx, &1); async move { v } });
        assert_eq!(cx.latest(answer), Some(&false));
        cx.set(x, 1);
        assert_eq!(cx.latest(answer), Some(&true));
        let waits = cx.derive(move |cx| { let v = w.is(cx, &1); async move { if !v { std::future::pending::<()>().await } v } });
        assert_eq!((cx.latest(waits), cx.is_fetching(waits)), (Some(&true), false));
        cx.set(x, 0);
        assert!(cx.is_fetching(waits));
        // Asked again: what it asks now, once.
        let asked = Rc::new(RefCell::new(Vec::new()));
        let a = asked.clone();
        let r = cx.resource(move |cx| w.is(cx, &1), move |v| { a.borrow_mut().push(v); async move { v } });
        cx.flush();
        cx.set(x, 1);
        cx.reload(r);
        cx.flush();
        assert_eq!(*asked.borrow(), [false, true]);
        cx.transaction(|cx| { cx.set(x, 0); cx.reset(r); });
        cx.flush();
        assert_eq!(*asked.borrow(), [false, true, false]);
    });
}

/// A choice asked while on its way: it answered by a value it had only until
/// the one it asks was looked at, and came back to where it was.
#[test]
fn a_choice_that_goes_and_comes_back() {
    #[derive(Clone, Copy)]
    enum Choice { One(Which<u32>), Set(Members<u32, BTreeSet<u32>>) }
    impl PartialEq for Choice { fn eq(&self, _: &Choice) -> bool { false } }
    for sets in [false, true] {
        root(|cx| {
            let x = cx.input(0u32);
            let all = cx.input(Vec::<Choice>::new());
            let is = move |cx: &Cx, i: usize, k: u32| cx[all].get(i).is_some_and(|c| match c { Choice::One(w) => w.is(cx, &k), Choice::Set(m) => m.is(cx, &k) });
            let ran = Rc::new(std::cell::Cell::new(0));
            let r = ran.clone();
            // As `x` goes to 1: the last is 0, 1 till the second is looked
            // at, and 0. The first asks it then, and not before.
            let rules: [Box<dyn Fn(&Cx) -> u32>; 3] = [
                Box::new(move |cx| { r.set(r.get() + 1); if cx[x] == 1 { is(cx, 2, 0) as u32 } else { 2 } }),
                Box::new(move |cx| cx[x]),
                Box::new(move |cx| cx[x] ^ is(cx, 1, 1) as u32),
            ];
            for rule in rules {
                let c = if sets { Choice::Set(cx.members(move |cx| BTreeSet::from([rule(cx)]))) } else { Choice::One(cx.which(rule)) };
                cx[all].push(c);
            }
            let first = [0, 1, 2].map(|k| cx.derive(move |cx| is(cx, 0, k)));
            assert_eq!(first.map(|d| cx[d]), [false, false, true]);
            ran.set(0);
            cx.set(x, 1);
            assert_eq!(first.map(|d| cx[d]), [false, true, false], "sets {sets}");
            assert!(ran.get() <= 3, "it ran {} times", ran.get());
        });
    }
}

/// Choices asking others made before and after them, at random, some ended
/// and made again: the rows and effects are what the choices computed from
/// the inputs say, read, settled or delivered, and no read after a settle
/// runs a rule.
#[test]
fn choices_made_in_any_order() {
    #[derive(Clone, Copy)]
    enum Choice { One(Which<u32>), Set(Members<u32, BTreeSet<u32>>) }
    impl PartialEq for Choice { fn eq(&self, _: &Choice) -> bool { false } }
    impl Choice { fn is(&self, cx: &Cx<Shared>, k: u32) -> bool { match self { Choice::One(w) => w.is(cx, &k), Choice::Set(m) => m.is(cx, &k) } } }
    let pool = Pool::new(2);
    for seed in 1..=(if cfg!(miri) { 3 } else { 400u64 }) {
        let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let mut next = move |n: usize| { state ^= state << 13; state ^= state >> 7; state ^= state << 17; (state >> 20) as usize % n };
        let n = 2 + next(7);
        let ran = Arc::new(AtomicU64::new(0));
        let mut cx = Cx::<Shared>::new();
        let xs: Vec<_> = (0..3).map(|_| cx.input(0u32)).collect();
        let all = cx.input(vec![None::<Choice>; n]);
        // Choice `i` asks some below it, and an input.
        let asks: Vec<Vec<(usize, u32)>> = (0..n).map(|i| (0..if i == 0 { 0 } else { next(3) }).map(|_| (next(i), next(3) as u32)).collect()).collect();
        let of: Vec<usize> = (0..n).map(|_| next(3)).collect();
        let how: Vec<(bool, bool)> = (0..n).map(|_| (next(2) == 0, next(2) == 0)).collect();
        let make = |cx: &mut Cx<Shared>, i: usize| {
            let (asks, x, r) = (asks[i].clone(), xs[of[i]], ran.clone());
            let rule = move |cx: &Cx<Shared>| { r.fetch_add(1, Relaxed); (cx[x] + asks.iter().filter(|&&(j, k)| cx[all][j].is_some_and(|c| c.is(cx, k))).count() as u32) % 3 };
            let (scope, c) = cx.scope(|cx| {
                // Through a cell, or its own rule.
                let d = cx.derive(rule.clone());
                match how[i] {
                    (true, true) => Choice::One(cx.which(move |cx| cx[d])),
                    (true, false) => Choice::One(cx.which(rule)),
                    (false, true) => Choice::Set(cx.members(move |cx| BTreeSet::from([cx[d], 7]))),
                    (false, false) => Choice::Set(cx.members(move |cx| BTreeSet::from([rule(cx)]))),
                }
            });
            cx[all][i] = Some(c);
            scope
        };
        let mut order: Vec<usize> = (0..n).collect();
        for i in (1..n).rev() { order.swap(i, next(i + 1)); }
        let mut scopes: Vec<_> = (0..n).map(|_| None).collect();
        for &i in &order { scopes[i] = Some(make(&mut cx, i)); }
        let r = &ran;
        let rows: Vec<Vec<_>> = (0..n).map(|i| (0..3u32).map(|k| { let r = r.clone(); cx.derive(move |cx| { r.fetch_add(1, Relaxed); cx[all][i].is_some_and(|c| c.is(cx, k)) }) }).collect()).collect();
        let told = Arc::new(std::sync::Mutex::new(vec![[false; 3]; n]));
        for i in 0..n {
            for k in 0..3 {
                let (d, t, asks) = (rows[i][k], told.clone(), next(2) == 0);
                cx.effect(move |cx| if asks { cx[all][i].is_some_and(|c| c.is(cx, k as u32)) } else { cx[d] }, move |_, v| t.lock().unwrap()[i][k] = v);
            }
        }
        for step in 0..12 {
            if next(5) == 0 { let i = next(n); cx.dispose(scopes[i].take().unwrap()); cx[all][i] = None; scopes[i] = Some(make(&mut cx, i)); }
            let mut vals = [0u32; 3];
            for (v, &x) in vals.iter_mut().zip(&xs) { if next(2) == 0 { cx.set(x, next(3) as u32); } *v = cx[x]; }
            let mut choice = vec![0u32; n];
            for i in 0..n { choice[i] = (vals[of[i]] + asks[i].iter().filter(|&&(j, k)| choice[j] == k).count() as u32) % 3; }
            let way = next(7);
            match way {
                0 => cx.settle_on(1),
                1 => cx.__settle_with(2, 0),
                2 => cx.settle_for(&pool, rows.iter().flatten().copied()),
                3 => cx.flush(),
                4 => cx.flush_in(&pool),
                5 => cx.__flush_with(2, 0),
                _ => {}
            }
            let (what, from, before) = (format!("seed {seed}, step {step}, way {way}"), next(n), ran.load(Relaxed));
            if (3..6).contains(&way) { for (i, t) in told.lock().unwrap().iter().enumerate() { assert_eq!(*t, [0, 1, 2].map(|k| choice[i] == k), "{what}, effects of {i}"); } }
            for i in (0..n).map(|i| (i + from) % n) { for k in 0..3 { assert_eq!(cx[rows[i][k as usize]], choice[i] == k, "{what}, choice {i}, key {k}"); } }
            if way < 3 { assert_eq!(ran.load(Relaxed), before, "{what}: rules run by reads"); }
        }
        #[cfg(feature = "oracle")]
        { cx.flush(); assert!(cx.__oracle().is_empty(), "seed {seed}: {:?}", cx.__oracle()); }
    }
}

#[test]
fn a_settle_leaves_nothing_to_run() {
    for sets in [false, true] {
        for rows in [2, 100] {
            for threads in [1, 3] {
                let what = format!("sets {sets}, {rows} rows, {threads} threads");
                let mut c = chain(rows, sets);
                c.cx.settle_on(threads);
                c.settled(0, &what);
                for v in [1, 0, 1] {
                    let x = c.x;
                    c.cx.set(x, v);
                    c.cx.settle_on(threads);
                    c.settled(v, &what);
                    // On threads, whatever there is.
                    c.cx.set(x, 1 - v);
                    c.cx.__settle_with(threads, 0);
                    c.settled(1 - v, &what);
                    c.cx.set(x, v);
                    c.cx.settle();
                    c.settled(v, &what);
                }
            }
        }
    }
}

/// `settle_for`: the cells asked for, and what they read. `flush_in`: what
/// the effects need, before any is delivered (none runs a rule).
#[test]
fn for_some_cells_and_for_effects() {
    let pool = Pool::new(2);
    for sets in [false, true] {
        let mut c = chain(2, sets);
        c.cx.settle();
        let x = c.x;
        for v in [1, 0] {
            c.cx.set(x, v);
            let rows = c.rows.clone();
            c.cx.settle_for(&pool, rows);
            c.settled(v, "settle_for");
        }
        // Each effect notes how many rules had run as it was delivered.
        let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
        for &d in &c.rows.clone() {
            let (s, r) = (seen.clone(), c.ran.clone());
            c.cx.effect(move |cx| cx[d], move |_, _| s.lock().unwrap().push(r.load(Relaxed)));
        }
        c.cx.flush_in(&pool);
        seen.lock().unwrap().clear();
        c.cx.set(x, 1);
        c.cx.flush_in(&pool);
        let seen = seen.lock().unwrap().clone();
        assert_eq!(seen.len(), N * 4, "every row's answer changed");
        assert!(seen.iter().all(|&n| n == seen[0]), "rules run between deliveries: {seen:?}");
        c.settled(1, "flush_in");
    }
}

/// Runs `f`, which may never end, on a thread of its own.
fn ends(f: impl FnOnce() + Send + 'static) {
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    let t = std::thread::spawn(move || { let _done = tx; f() });
    if let Err(std::sync::mpsc::RecvTimeoutError::Timeout) = rx.recv_timeout(std::time::Duration::from_secs(if cfg!(miri) { 600 } else { 20 })) { panic!("it never ends") }
    if let Err(p) = t.join() { std::panic::resume_unwind(p) }
}

/// Two choices that move each other for ever: `settle` ends.
#[test]
fn choices_that_move_each_other() {
    ends(|| for (threads, least, rows) in [(1, 256, 2u32), (3, 0, 2), (1, 256, 200), (3, 256, 200)] {
        let mut cx = Cx::<Shared>::new();
        let on = cx.input(false);
        let both = cx.input(Vec::<Which<u32>>::new());
        // a = 2 if b is 1, else 1; b = 1 if a is 1, else 2.
        let a = cx.which(move |cx| if cx[on] && cx[both][1].is(cx, &1) { 2 } else { 1 });
        cx[both].push(a);
        let b = cx.which(move |cx| if cx[both][0].is(cx, &1) { 1 } else { 2 });
        cx[both].push(b);
        let asks: Vec<_> = (0..rows).map(|k| cx.derive(move |cx| (cx[both][0].is(cx, &k), cx[both][1].is(cx, &k)))).collect();
        cx.__settle_with(threads, least);
        cx.set(on, true);
        // (It may well say there is a cycle.)
        let _ = catch_unwind(AssertUnwindSafe(|| cx.__settle_with(threads, least)));
        cx.set(on, false);
        cx.__settle_with(threads, least);
        assert_eq!(cx[asks[1]], (true, true));
    });
}

/// A choice that panics, or stops at an async cell, as another's move
/// reaches it: the settle ends, what can be settled is, and once it gives a
/// choice again so are the rows.
#[test]
fn a_choice_that_gives_none() {
    ends(|| for stops in [false, true] {
        for (threads, least) in [(1, 256), (3, 0)] {
            let mut cx = Cx::<Shared>::new();
            let x = cx.input(0u32);
            let ran = Arc::new(AtomicU64::new(0));
            let never = cx.derive(|_| async { std::future::pending::<u32>().await });
            let later = cx.input(None::<Which<u32>>);
            let r = ran.clone();
            let a = cx.which(move |cx| { r.fetch_add(1, Relaxed); if cx[later].is_some_and(|w| w.is(cx, &1)) { if stops { cx[never] } else { panic!("no choice") } } else { 0 } });
            let b = cx.which(move |cx| cx[x]);
            cx[later] = Some(b);
            let asks: Vec<_> = (0..3).map(|k| cx.derive(move |cx| a.is(cx, &k))).collect();
            let others: Vec<_> = (0..3).map(|k| cx.derive(move |cx| (b.is(cx, &k), cx[x] + k))).collect();
            let what = format!("stops {stops}, {threads} threads");
            cx.__settle_with(threads, least);
            assert!(cx[asks[0]]);
            for _ in 0..3 {
                cx.set(x, 1);
                assert_eq!(catch_unwind(AssertUnwindSafe(|| cx.__settle_with(threads, least))).is_err(), !stops, "{what}");
                assert_eq!(cx.try_read(|cx| cx[others[1]]), Some((true, 2)));
                assert!(catch_unwind(AssertUnwindSafe(|| cx[asks[0]])).is_err(), "{what}");
                // Settled again, with nothing new.
                let _ = catch_unwind(AssertUnwindSafe(|| cx.__settle_with(threads, least)));
                cx.set(x, 0);
                cx.__settle_with(threads, least);
                let n = ran.load(Relaxed);
                assert!(cx[asks[0]] && !cx[asks[1]], "{what}");
                assert_eq!(ran.load(Relaxed), n);
            }
            assert!(ran.load(Relaxed) < 200, "{what}: {} runs", ran.load(Relaxed));
        }
    });
}
