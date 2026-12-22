//! Async cells: `derive` of a rule returning a future.

use craft_planes::{Async, Cx, Derived, Input, Shared};
use rand::{Rng, SeedableRng, rngs::StdRng};
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

/// Requests held until the test lets them go: what a future awaits.
#[derive(Clone, Default)]
struct Server(Arc<Mutex<Inner>>);

#[derive(Default)]
struct Inner { next: u64, waiting: BTreeMap<u64, (Option<Waker>, bool)>, started: u64, dropped: u64, done: u64 }

impl Server {
    /// A request: pending until released.
    fn wait(&self) -> Wait {
        let mut i = self.0.lock().unwrap();
        let id = i.next;
        i.next += 1;
        i.started += 1;
        i.waiting.insert(id, (None, false));
        Wait { server: self.clone(), id, finished: false }
    }
    /// Lets every request in flight go (waking their futures); how many.
    fn release_all(&self) -> usize {
        let mut i = self.0.lock().unwrap();
        let mut n = 0;
        for (w, released) in i.waiting.values_mut() {
            if !*released { *released = true; n += 1; if let Some(w) = w.take() { w.wake(); } }
        }
        n
    }
    /// Lets the requests in flight go, each with probability one half.
    fn release_some(&self, rng: &mut StdRng) {
        let mut i = self.0.lock().unwrap();
        for (w, released) in i.waiting.values_mut() {
            if !*released && rng.random_bool(0.5) { *released = true; if let Some(w) = w.take() { w.wake(); } }
        }
    }
    fn in_flight(&self) -> usize { self.0.lock().unwrap().waiting.len() }
    fn started(&self) -> u64 { self.0.lock().unwrap().started }
    fn dropped(&self) -> u64 { self.0.lock().unwrap().dropped }
}

struct Wait { server: Server, id: u64, finished: bool }

impl Future for Wait {
    type Output = ();
    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        let mut i = self.server.0.lock().unwrap();
        let entry = i.waiting.get_mut(&self.id).expect("a request polled after it finished");
        if entry.1 {
            i.waiting.remove(&self.id);
            i.done += 1;
            drop(i);
            self.finished = true;
            Poll::Ready(())
        } else {
            entry.0 = Some(cx.waker().clone());
            Poll::Pending
        }
    }
}

impl Drop for Wait {
    fn drop(&mut self) {
        if !self.finished {
            let mut i = self.server.0.lock().unwrap();
            i.waiting.remove(&self.id);
            i.dropped += 1;
        }
    }
}

/// Polls until nothing is in flight: every request released as it comes.
fn settle_all(cx: &mut Cx, server: &Server) {
    for _ in 0..1000 {
        server.release_all();
        cx.poll_ready();
        if server.in_flight() == 0 { return; }
    }
    panic!("futures never settle");
}

#[test]
fn a_future_that_does_not_wait_answers_at_once() {
    craft_planes::root(|cx| {
        let x = cx.input(2u64);
        let a: Async<u64> = cx.derive(move |cx| { let v = cx[x]; async move { v * 10 } });
        assert_eq!(cx[a], 20);
        assert!(!cx.is_pending(a));
        cx[x] = 3;
        assert_eq!(cx[a], 30);
    });
}

#[test]
fn an_answer_lands_and_readers_follow() {
    let server = Server::default();
    let log = Arc::new(Mutex::new(Vec::new()));
    craft_planes::root(|cx| {
        let x = cx.input(2u64);
        let s = server.clone();
        let a = cx.derive(move |cx| { let v = cx[x]; let w = s.wait(); async move { w.await; v * 10 } });
        let d = cx.derive(move |cx| cx[a] + 1);
        let l = log.clone();
        cx.effect(move |cx| cx[d], move |_, v| l.lock().unwrap().push(v));
        cx.flush();
        // The effect waits: nothing delivered, the cell pending.
        assert!(log.lock().unwrap().is_empty());
        assert!(cx.is_pending(a) && cx.is_pending(d));
        assert_eq!(cx.latest(a), None);
        assert_eq!(cx.try_read(|cx| cx[d]), None);
        assert_eq!(server.release_all(), 1);
        assert_eq!(cx.poll_ready(), 1);
        assert_eq!(*log.lock().unwrap(), [21]);
        assert_eq!(cx[d], 21);
        assert!(!cx.is_pending(d));
    });
}

#[test]
#[should_panic(expected = "an async cell read before it answered")]
fn a_top_level_read_before_an_answer_panics() {
    let server = Server::default();
    craft_planes::root(|cx| {
        let s = server.clone();
        let a = cx.derive(move |_| { let w = s.wait(); async move { w.await; 1u64 } });
        let _ = cx[a];
    });
}

#[test]
#[should_panic(expected = "an async cell read before it answered")]
fn a_top_level_read_through_a_derived_cell_panics() {
    let server = Server::default();
    craft_planes::root(|cx| {
        let s = server.clone();
        let a = cx.derive(move |_| { let w = s.wait(); async move { w.await; 1u64 } });
        let d = cx.derive(move |cx| cx[a] + 1);
        let _ = cx[d];
    });
}

/// A source change while a future is in flight: the next pull runs the
/// rule again; the old future is dropped (cancelled) and its answer, if it
/// comes, is not taken.
#[test]
fn a_new_run_cancels_the_future_in_flight() {
    let server = Server::default();
    craft_planes::root(|cx| {
        let x = cx.input(1u64);
        let s = server.clone();
        let a = cx.derive(move |cx| { let v = cx[x]; let w = s.wait(); async move { w.await; v } });
        assert_eq!(cx.latest(a), None);
        assert_eq!(server.started(), 1);
        cx[x] = 2;
        assert_eq!(cx.latest(a), None);
        assert_eq!((server.started(), server.dropped()), (2, 1));
        server.release_all();
        cx.poll_ready();
        assert_eq!(cx[a], 2);
    });
}

/// A blocked first load still has an observer. Its request may never wake,
/// so a new input must reach the waiting effect through each stopped frame.
#[test]
fn waiting_effects_restart_their_requests_on_input_change() {
    let server = Server::default();
    craft_planes::root(|cx| {
        let query = cx.input(1u64);
        let request = |cx: &mut Cx| {
            let server = server.clone();
            cx.derive(move |cx| {
                let value = cx[query];
                let wait = server.wait();
                async move { wait.await; value }
            })
        };
        let reply = request(cx);
        let _unread = request(cx);
        let message = cx.derive(move |cx| cx[reply] + 1);
        let seen = Arc::new(Mutex::new(Vec::new()));
        // Enough subscribers in the same family to exercise the packed path.
        for i in 0..130u64 {
            let log = seen.clone();
            cx.effect(move |cx| cx[message] + i, move |_, v| log.lock().unwrap().push(v));
        }
        cx.flush();
        assert_eq!((server.started(), server.dropped()), (1, 0));
        cx.transaction(|cx| {
            cx[query] = 2;
            cx[query] = 3;
        });
        cx.flush();
        assert_eq!((server.started(), server.dropped()), (2, 1));
        assert!(seen.lock().unwrap().is_empty());
        settle_all(cx, &server);
        assert_eq!(*seen.lock().unwrap(), (4..134).collect::<Vec<_>>());
        assert_eq!(server.started(), 2, "unobserved request stays lazy");
    });
}

/// The original request can still be pending when a branch no longer
/// needs it. Changing an unrelated input must leave the blocked rule alone.
#[test]
fn a_waiting_effect_can_switch_away_from_a_stalled_request() {
    let server = Server::default();
    craft_planes::root(|cx| {
        let branch = cx.input(true);
        let unrelated = cx.input(0);
        let s = server.clone();
        let request = cx.derive(move |_| {
            let wait = s.wait();
            async move { wait.await; 100 }
        });
        let calls = Arc::new(Mutex::new(0));
        let count = calls.clone();
        let value = cx.derive(move |cx| {
            *count.lock().unwrap() += 1;
            if cx[branch] { cx[request] } else { 7 }
        });
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        cx.effect(move |cx| cx[value], move |_, v| log.lock().unwrap().push(v));
        cx.flush();
        cx.transaction(|cx| cx[unrelated] += 1);
        assert_eq!(*calls.lock().unwrap(), 1);
        cx.transaction(|cx| cx[branch] = false);
        assert_eq!(*seen.lock().unwrap(), [7]);
        assert_eq!(server.in_flight(), 1);
        settle_all(cx, &server);
        assert_eq!(*calls.lock().unwrap(), 2);
        assert_eq!(*seen.lock().unwrap(), [7]);
    });
}

/// An effect can already have a successful delivery when checking one of
/// its dependencies starts a first load. The check stack must be retryable too.
#[test]
fn a_previously_settled_chain_can_restart_its_first_request() {
    let server = Server::default();
    craft_planes::root(|cx| {
        let enabled = cx.input(false);
        let query = cx.input(1);
        let s = server.clone();
        let request = cx.derive(move |cx| {
            let value = cx[query];
            let wait = s.wait();
            async move { wait.await; value }
        });
        let selected = cx.derive(move |cx| if cx[enabled] { cx[request] } else { 0 });
        let message = cx.derive(move |cx| cx[selected] + 1);
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        cx.effect(move |cx| cx[message], move |_, v| log.lock().unwrap().push(v));
        cx.flush();
        cx.transaction(|cx| cx[enabled] = true);
        assert_eq!((server.started(), server.dropped()), (1, 0));
        cx.transaction(|cx| cx[query] = 2);
        assert_eq!((server.started(), server.dropped()), (2, 1));
        assert_eq!(*seen.lock().unwrap(), [1]);
        settle_all(cx, &server);
        assert_eq!(*seen.lock().unwrap(), [1, 3]);
    });
}

/// After an answer, a source change keeps the answer readable while the
/// new future is in flight (stale while revalidating), pending meanwhile.
#[test]
fn the_last_answer_stays_while_a_new_one_is_in_flight() {
    let server = Server::default();
    craft_planes::root(|cx| {
        let x = cx.input(1u64);
        let s = server.clone();
        let a = cx.derive(move |cx| { let v = cx[x]; let w = s.wait(); async move { w.await; v * 100 } });
        let _ = cx.latest(a);
        settle_all(cx, &server);
        assert_eq!(cx[a], 100);
        cx[x] = 2;
        assert_eq!(cx[a], 100, "the last answer, a new future started");
        assert!(cx.is_pending(a));
        settle_all(cx, &server);
        assert_eq!(cx[a], 200);
        assert!(!cx.is_pending(a));
    });
}

/// What a future reads after an `await` is tracked: its change runs the
/// cell again.
#[test]
fn reads_after_an_await_are_tracked() {
    let server = Server::default();
    craft_planes::root(|cx| {
        let x = cx.input(1u64);
        let later = cx.input(10u64);
        let s = server.clone();
        let a = cx.derive(move |cx| {
            let v = cx[x];
            let w = s.wait();
            async move { w.await; v + later.get() + later.with(|l| *l) }
        });
        let _ = cx.latest(a);
        settle_all(cx, &server);
        assert_eq!(cx[a], 21);
        cx[later] = 20;
        assert_eq!(cx.latest(a), Some(&21));
        assert!(cx.is_pending(a));
        settle_all(cx, &server);
        assert_eq!(cx[a], 41);
    });
}

/// A source the future read (after an await) changing while it is still
/// in flight: the woken future's cell runs again instead of answering.
#[test]
fn a_change_while_in_flight_restarts_at_the_wake() {
    let server = Server::default();
    craft_planes::root(|cx| {
        let later = cx.input(1u64);
        let s = server.clone();
        let a = cx.derive(move |_| {
            let (w1, s) = (s.wait(), s.clone());
            // The second request is made after the read, in the future.
            async move { w1.await; let v = later.get(); s.wait().await; v }
        });
        let _ = cx.latest(a);
        server.release_all();
        cx.poll_ready();
        // It read `later` and waits on the second request.
        assert!(cx.is_pending(a));
        cx[later] = 5;
        settle_all(cx, &server);
        assert_eq!(cx[a], 5);
    });
}

#[test]
fn an_equal_answer_wakes_nothing() {
    let server = Server::default();
    let runs = Arc::new(Mutex::new(0));
    craft_planes::root(|cx| {
        let x = cx.input(1u64);
        let s = server.clone();
        let a = cx.derive(move |cx| { let v = cx[x] / 10; let w = s.wait(); async move { w.await; v } });
        let r = runs.clone();
        cx.effect(move |cx| cx[a], move |_, _| *r.lock().unwrap() += 1);
        cx.flush();
        settle_all(cx, &server);
        assert_eq!(*runs.lock().unwrap(), 1);
        cx.transaction(|cx| cx[x] = 2);
        settle_all(cx, &server);
        assert_eq!(*runs.lock().unwrap(), 1, "the same answer");
    });
}

/// An effect reading two async cells applies once both have answered.
#[test]
fn an_effect_applies_once_every_source_answered() {
    let server = Server::default();
    let log = Arc::new(Mutex::new(Vec::new()));
    craft_planes::root(|cx| {
        let x = cx.input(1u64);
        let (s1, s2) = (server.clone(), server.clone());
        let a = cx.derive(move |cx| { let v = cx[x]; let w = s1.wait(); async move { w.await; v } });
        let b = cx.derive(move |cx| { let v = cx[x]; let w = s2.wait(); async move { w.await; v * 10 } });
        let l = log.clone();
        cx.effect(move |cx| (cx[a], cx[b]), move |_, v| l.lock().unwrap().push(v));
        cx.flush();
        // Release only the first request: the effect still waits.
        {
            let i = server.0.lock().unwrap();
            let first = *i.waiting.keys().next().unwrap();
            drop(i);
            let mut i = server.0.lock().unwrap();
            let (w, released) = i.waiting.get_mut(&first).unwrap();
            *released = true;
            if let Some(w) = w.take() { w.wake(); }
        }
        cx.poll_ready();
        assert!(log.lock().unwrap().is_empty());
        settle_all(cx, &server);
        assert_eq!(*log.lock().unwrap(), [(1, 10)]);
    });
}

/// Async cells reading async cells: in the rule (`cx[a]`, it stops until
/// `a` answers) and in the future (`a.get()`).
#[test]
fn async_cells_read_async_cells() {
    let server = Server::default();
    craft_planes::root(|cx| {
        let x = cx.input(1u64);
        let s = server.clone();
        let a = cx.derive(move |cx| { let v = cx[x]; let w = s.wait(); async move { w.await; v + 1 } });
        let s = server.clone();
        let b = cx.derive(move |cx| { let v = cx[a]; let w = s.wait(); async move { w.await; v * 2 } });
        let s = server.clone();
        let c = cx.derive(move |_| { let w = s.wait(); async move { w.await; a.get() + 100 } });
        let d = cx.derive(move |cx| cx[b] + cx[c]);
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sn = seen.clone();
        cx.effect(move |cx| cx[d], move |_, v| sn.lock().unwrap().push(v));
        cx.flush();
        settle_all(cx, &server);
        assert_eq!(cx[d], 4 + 102);
        cx.transaction(|cx| cx[x] = 2);
        settle_all(cx, &server);
        assert_eq!(cx[d], 6 + 103);
        assert_eq!(seen.lock().unwrap().last(), Some(&109));
    });
}

/// Disposing a scope drops its futures in flight; a late wake does nothing,
/// and the slot is reused.
#[test]
fn disposal_drops_the_future_in_flight() {
    let server = Server::default();
    craft_planes::root(|cx| {
        let x = cx.input(1u64);
        for round in 0..100u64 {
            let s = server.clone();
            let (scope, a) = cx.scope(|cx| cx.derive(move |cx| { let v = cx[x]; let w = s.wait(); async move { w.await; v + round } }));
            let _ = cx.latest(a);
            if round % 2 == 0 {
                cx.dispose(scope);
                assert_eq!(server.in_flight(), 0, "dropped");
                server.release_all();
                cx.poll_ready();
            } else {
                settle_all(cx, &server);
                assert_eq!(cx[a], 1 + round);
                cx.dispose(scope);
            }
        }
        assert_eq!(server.dropped(), 50);
        let (slots, _) = cx.__slots();
        assert!(slots < 16, "slots reused: {slots}");
    });
}

/// A shared context: futures woken from other threads, the host told by
/// `on_wake`.
#[test]
fn futures_woken_on_other_threads() {
    let woken = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    craft_planes::root_shared(|cx: &mut Cx<Shared>| {
        let w = woken.clone();
        cx.on_wake(move || { w.fetch_add(1, std::sync::atomic::Ordering::Relaxed); });
        let x = cx.input(3u64);
        let cells: Vec<Async<u64, craft_planes::Dynamic>> = (0..8u64).map(|i| cx.derive(move |cx| {
            let v = cx[x];
            async move {
                // Answers from another thread, after a while.
                let (tx, rx) = std::sync::mpsc::channel::<u64>();
                std::thread::spawn(move || { std::thread::sleep(std::time::Duration::from_millis(5)); tx.send(v * i).unwrap(); });
                Thread { rx, spawned: false }.await
            }
        })).collect();
        for &c in &cells { let _ = cx.latest(c); }
        let t = std::time::Instant::now();
        while cells.iter().any(|&c| cx.is_pending(c)) {
            assert!(t.elapsed().as_secs() < 10, "answers never came");
            std::thread::sleep(std::time::Duration::from_millis(1));
            cx.poll_ready();
        }
        for (i, &c) in cells.iter().enumerate() { assert_eq!(cx[c], 3 * i as u64); }
    });
    assert!(woken.load(std::sync::atomic::Ordering::Relaxed) >= 8);
}

/// A future answering from a channel another thread sends on: it wakes
/// itself from a helper thread that waits on the channel.
struct Thread { rx: std::sync::mpsc::Receiver<u64>, spawned: bool }

impl Future for Thread {
    type Output = u64;
    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<u64> {
        if let Ok(v) = self.rx.try_recv() { return Poll::Ready(v); }
        if !self.spawned {
            self.spawned = true;
            let waker = cx.waker().clone();
            std::thread::spawn(move || { std::thread::sleep(std::time::Duration::from_millis(10)); waker.wake(); });
        } else {
            let waker = cx.waker().clone();
            std::thread::spawn(move || { std::thread::sleep(std::time::Duration::from_millis(2)); waker.wake(); });
        }
        Poll::Pending
    }
}

#[test]
#[should_panic(expected = "outside a future polled by its context")]
fn get_outside_a_poll_panics() {
    craft_planes::root(|cx| {
        let x = cx.input(1u64);
        let _ = x.get();
    });
}

#[test]
#[should_panic(expected = "a handle used with a context other than its own")]
fn a_foreign_handle_in_a_future_panics() {
    let other: Input<u64> = craft_planes::root(|cx| cx.input(5u64));
    craft_planes::root(|cx| {
        let a = cx.derive(move |_| async move { other.get() });
        let _ = cx[a];
    });
}

/// `settle` with async cells among its derived cells: what reads one with
/// no answer waits, and all is right once the answers land.
#[test]
fn settle_with_async_cells() {
    let server = Server::default();
    craft_planes::root_shared(|cx: &mut Cx<Shared>| {
        let x = cx.input(1u64);
        let s = server.clone();
        let a = cx.derive(move |cx| { let v = cx[x]; let w = s.wait(); async move { w.await; v * 7 } });
        let cells: Vec<Derived<u64, craft_planes::Dynamic>> = (0..2000u64).map(|i| cx.derive(move |cx| cx[a] + i)).collect();
        cx.__settle_with(4, 0);
        for _ in 0..100 { server.release_all(); cx.poll_ready(); if server.in_flight() == 0 { break; } }
        cx.__settle_with(4, 0);
        for (i, &c) in cells.iter().enumerate() { assert_eq!(cx[c], 7 + i as u64); }
        cx[x] = 2;
        cx.__settle_with(4, 0);
        for _ in 0..100 { server.release_all(); cx.poll_ready(); if server.in_flight() == 0 { break; } }
        cx.__settle_with(4, 0);
        for (i, &c) in cells.iter().enumerate() { assert_eq!(cx[c], 14 + i as u64); }
    });
}

// ---------------------------------------------------------------- random

/// Random graphs of sync and async cells over inputs, and effects; random
/// writes, releases (of some requests), pulls and polls. At rest (every
/// request released and polled) every cell equals its formula computed
/// directly, every effect's last delivery its cell's value, and nothing is
/// left in flight. Async cells read sources in the rule and, after their
/// await, in the future.
#[test]
fn random_async_graphs() {
    let seeds: u64 = std::env::var("SEEDS").map_or(500, |s| s.parse().unwrap());
    let (mut started, mut dropped) = (0, 0);
    for seed in 0..seeds { let (s, d) = random(seed); started += s; dropped += d; }
    println!("requests started {started}, cancelled {dropped}");
    assert!(started > seeds && dropped > 0);
}

#[derive(Clone, Copy)]
enum Src { In(usize), Cell(usize) }

struct Model { now: Vec<Src>, later: Vec<Src>, add: u64, is_async: bool }

#[derive(Clone, Copy)]
enum H { Sync(Derived<u64>), Async(Async<u64>) }

fn eval(models: &[Model], ins: &[u64], k: usize) -> u64 {
    let m = &models[k];
    let get = |s: &Src| match *s { Src::In(i) => ins[i], Src::Cell(j) => eval(models, ins, j) };
    m.now.iter().chain(&m.later).map(get).fold(m.add, u64::wrapping_add) % 1000
}

fn random(seed: u64) -> (u64, u64) {
    let debug = std::env::var("DEBUG").is_ok();
    let mut r = StdRng::seed_from_u64(seed);
    let server = Server::default();
    let n_in = r.random_range(1..5);
    let n_cells = r.random_range(1..14);
    let models: Vec<Model> = (0..n_cells).map(|k| {
        let pick = |r: &mut StdRng| if k > 0 && r.random_bool(0.5) { Src::Cell(r.random_range(0..k)) } else { Src::In(r.random_range(0..n_in)) };
        let is_async = r.random_bool(0.5);
        let now = (0..r.random_range(0..3)).map(|_| pick(&mut r)).collect();
        let later = if is_async { (0..r.random_range(0..3)).map(|_| pick(&mut r)).collect() } else { Vec::new() };
        Model { now, later, add: r.random_range(0..50), is_async }
    }).collect();
    let mut ins: Vec<u64> = (0..n_in).map(|i| i as u64).collect();
    if debug {
        for (k, m) in models.iter().enumerate() {
            let f = |v: &Vec<Src>| v.iter().map(|s| match s { Src::In(i) => format!("in{i}"), Src::Cell(j) => format!("c{j}") }).collect::<Vec<_>>().join(",");
            eprintln!("c{k}: {} now [{}] later [{}] +{}", if m.is_async { "async" } else { "sync" }, f(&m.now), f(&m.later), m.add);
        }
    }
    let n_effects = r.random_range(0..4);
    let effect_cells: Vec<usize> = (0..n_effects).map(|_| r.random_range(0..n_cells)).collect();
    let delivered = Arc::new(Mutex::new(vec![None::<u64>; n_effects]));
    craft_planes::root(|cx| {
        let inputs: Vec<Input<u64>> = ins.iter().map(|&v| cx.input(v)).collect();
        let mut cells: Vec<H> = Vec::new();
        for m in &models {
            let h = |s: &Src, cells: &Vec<H>| match *s { Src::In(i) => Err(inputs[i]), Src::Cell(j) => Ok(cells[j]) };
            let now: Vec<Result<H, Input<u64>>> = m.now.iter().map(|s| h(s, &cells)).collect();
            let later: Vec<Result<H, Input<u64>>> = m.later.iter().map(|s| h(s, &cells)).collect();
            let add = m.add;
            if m.is_async {
                let s = server.clone();
                cells.push(H::Async(cx.derive(move |cx| {
                    let v = now.iter().map(|s| match *s { Err(i) => cx[i], Ok(H::Sync(d)) => cx[d], Ok(H::Async(a)) => cx[a] }).fold(add, u64::wrapping_add);
                    let later = later.clone();
                    let w = s.wait();
                    async move {
                        w.await;
                        later.iter().map(|s| match *s { Err(i) => i.get(), Ok(H::Sync(d)) => d.get(), Ok(H::Async(a)) => a.get() }).fold(v, u64::wrapping_add) % 1000
                    }
                })));
            } else {
                cells.push(H::Sync(cx.derive(move |cx| now.iter().map(|s| match *s { Err(i) => cx[i], Ok(H::Sync(d)) => cx[d], Ok(H::Async(a)) => cx[a] }).fold(add, u64::wrapping_add) % 1000)));
            }
        }
        for (e, &k) in effect_cells.iter().enumerate() {
            let d = delivered.clone();
            match cells[k] {
                H::Sync(h) => cx.effect(move |cx| cx[h], move |_, v| d.lock().unwrap()[e] = Some(v)),
                H::Async(h) => cx.effect(move |cx| cx[h], move |_, v| d.lock().unwrap()[e] = Some(v)),
            };
        }
        cx.flush();
        for step in 0..40 {
            match r.random_range(0..11) {
                0..4 => {
                    let i = r.random_range(0..n_in);
                    let v = r.random_range(0..20);
                    ins[i] = v;
                    if debug { eprintln!("write in{i} = {v}"); }
                    cx.transaction(|cx| cx[inputs[i]] = v);
                }
                4..6 => { server.release_some(&mut r); let n = cx.poll_ready(); if debug { eprintln!("release some, polled {n}"); } }
                6..8 => {
                    // Pull a random cell (it may start futures, or stop).
                    let k = r.random_range(0..n_cells);
                    let got = cx.try_read(|cx| match cells[k] { H::Sync(h) => cx[h], H::Async(h) => cx[h] });
                    if debug { eprintln!("pull c{k}: {got:?} (model {})", eval(&models, &ins, k)); }
                }
                // An action declaring it changes a cell (Solid's `affects`):
                // that cell is pending until the action's work lands.
                10 => {
                    let k = r.random_range(0..n_cells);
                    let s = server.clone();
                    cx.action(|cx| { match cells[k] { H::Sync(h) => cx.affects(h), H::Async(h) => cx.affects(h) }; s.wait() }, |_, ()| {});
                    let pending = match cells[k] { H::Sync(h) => cx.is_pending(h), H::Async(h) => cx.is_pending(h) };
                    assert!(pending, "seed {seed}: c{k} declared, not pending");
                    if debug { eprintln!("action affects c{k}"); }
                }
                _ => { let n = cx.poll_ready(); if debug { eprintln!("poll {n}"); } }
            }
            let _ = step;
        }
        // At rest: a pull of every cell starts nothing (a cell made stale by
        // an answer landing after it ran revalidates when pulled) and
        // nothing is pending.
        for _ in 0..200 {
            for k in 0..n_cells { let _ = cx.try_read(|cx| match cells[k] { H::Sync(h) => cx[h], H::Async(h) => cx[h] }); }
            if server.in_flight() == 0 && cells.iter().all(|&c| match c { H::Sync(h) => !cx.is_pending(h), H::Async(h) => !cx.is_pending(h) }) { break; }
            server.release_all();
            cx.poll_ready();
        }
        assert_eq!(server.in_flight(), 0, "seed {seed}: futures left in flight");
        for k in 0..n_cells {
            let pending = match cells[k] { H::Sync(h) => cx.is_pending(h), H::Async(h) => cx.is_pending(h) };
            assert!(!pending, "seed {seed}: c{k} pending at rest (an action's `affects` outlived it)");
        }
        // The models' invariants on the real graph (`oracle`), at rest.
        #[cfg(feature = "oracle")]
        {
            let found = cx.__oracle();
            assert!(found.is_empty(), "seed {seed}: oracle: {found:?}");
        }
        if debug { for k in 0..n_cells { eprintln!("c{k} = {:?} model {}", match cells[k] { H::Sync(h) => cx[h], H::Async(h) => cx[h] }, eval(&models, &ins, k)); } }
        for k in 0..n_cells {
            let got = match cells[k] { H::Sync(h) => cx[h], H::Async(h) => cx[h] };
            assert_eq!(got, eval(&models, &ins, k), "seed {seed}: cell {k}");
        }
        cx.flush();
        for (e, &k) in effect_cells.iter().enumerate() {
            assert_eq!(delivered.lock().unwrap()[e], Some(eval(&models, &ins, k)), "seed {seed}: effect {e} on cell {k}");
        }
    });
    (server.started(), server.dropped())
}

#[test]
#[ignore]
fn one_seed() { random(std::env::var("SEED").unwrap().parse().unwrap()); }
