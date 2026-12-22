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

/// Choices asking others made before and after them, at random: the rows
/// are what the choices computed from the inputs say, read or settled.
#[test]
fn choices_made_in_any_order() {
    for seed in 1..=(if cfg!(miri) { 3 } else { 200u64 }) {
        let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let mut next = move |n: usize| { state ^= state << 13; state ^= state >> 7; state ^= state << 17; (state >> 20) as usize % n };
        let n = 2 + next(6);
        let mut cx = Cx::<Shared>::new();
        let xs: Vec<_> = (0..3).map(|_| cx.input(0u32)).collect();
        let all = cx.input(vec![None::<Which<u32>>; n]);
        // Choice `i` asks one or two below it (0: an input alone).
        let asks: Vec<Vec<(usize, u32)>> = (0..n).map(|i| (0..if i == 0 { 0 } else { 1 + next(2) }).map(|_| (next(i), next(3) as u32)).collect()).collect();
        let of: Vec<usize> = (0..n).map(|_| next(3)).collect();
        let mut order: Vec<usize> = (0..n).collect();
        for i in (1..n).rev() { order.swap(i, next(i + 1)); }
        for &i in &order {
            let (asks, x) = (asks[i].clone(), xs[of[i]]);
            let w = cx.which(move |cx| (cx[x] + asks.iter().filter(|&&(j, k)| cx[all][j].is_some_and(|w| w.is(cx, &k))).count() as u32) % 3);
            cx[all][i] = Some(w);
        }
        let rows: Vec<Vec<_>> = (0..n).map(|i| (0..3u32).map(|k| cx.derive(move |cx| cx[all][i].is_some_and(|w| w.is(cx, &k)))).collect()).collect();
        for step in 0..12 {
            let mut vals = [0u32; 3];
            for (v, &x) in vals.iter_mut().zip(&xs) { if next(2) == 0 { cx.set(x, next(3) as u32); } *v = cx[x]; }
            let mut choice = vec![0u32; n];
            for i in 0..n { choice[i] = (vals[of[i]] + asks[i].iter().filter(|&&(j, k)| choice[j] == k).count() as u32) % 3; }
            match next(3) { 0 => cx.settle_on(1), 1 => cx.__settle_with(2, 0), _ => {} }
            let from = next(n);
            for i in (0..n).map(|i| (i + from) % n) { for k in 0..3 { assert_eq!(cx[rows[i][k as usize]], choice[i] == k, "seed {seed}, step {step}, choice {i}, key {k}"); } }
        }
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
