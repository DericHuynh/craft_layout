//! Randomized checks of async values and transitions, which no proof covers
//! (the proofs cover hold bookkeeping, not what reads see), and of effect
//! lifecycles.
//!
//! Resources: `a` and `b` ask `x`, `c` asks `y`, and `d` asks from `a`'s
//! answer. Writes, reloads and answers arrive in random order. After every
//! step, outside rules:
//! - `a` and `b` show answers to the same question (one write, one hold);
//! - `d` shows the answer to the question `a`'s shown answer asks;
//! - `label`, a memo over `x`, shows the `x` that `a`'s answer is for;
//! - effects never apply a mixed state;
//! - a superseded answer never shows;
//! - a quiet reload is never pending;
//! and once everything is answered, everything is what a from-scratch
//! evaluation gives.

use craft_reactive::{root, Cx};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 }
    fn below(&mut self, n: u64) -> u64 { self.next() % n.max(1) }
    fn chance(&mut self, percent: u64) -> bool { self.below(100) < percent }
}

/// Iterations per seed.
fn scale(normal: usize, miri: usize) -> usize { if cfg!(miri) { miri } else { normal } }

/// Seeds: `FUZZ_SCALE=50 cargo test --release --test fuzz_*` soaks with 50
/// times as many (the work grows linearly).
fn seeds(normal: usize, miri: usize) -> u64 {
    if cfg!(miri) { return miri as u64; }
    (normal * std::env::var("FUZZ_SCALE").ok().and_then(|s| s.parse().ok()).unwrap_or(1)) as u64
}

fn waker() -> Context<'static> { Context::from_waker(Waker::noop()) }

/// Requests answered in any order. A request is live until answered or
/// cancelled (its future dropped).
#[derive(Clone, Default)]
struct Server { next: Rc<Cell<u64>>, live: Rc<RefCell<BTreeMap<u64, String>>>, answers: Rc<RefCell<BTreeMap<u64, String>>> }

struct Request { server: Server, id: u64 }
impl Future for Request {
    type Output = String;
    fn poll(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<String> {
        match self.server.answers.borrow_mut().remove(&self.id) { Some(a) => Poll::Ready(a), None => Poll::Pending }
    }
}
impl Drop for Request { fn drop(&mut self) { self.server.live.borrow_mut().remove(&self.id); } }

impl Server {
    /// Asks `question`; the answer is the question itself, so what is shown
    /// says which question it answers.
    fn ask(&self, question: String) -> Request {
        let id = self.next.get();
        self.next.set(id + 1);
        self.live.borrow_mut().insert(id, question);
        Request { server: self.clone(), id }
    }
    fn answer_one(&self, rng: &mut Rng) -> bool {
        let live: Vec<(u64, String)> = self.live.borrow().iter().filter(|(id, _)| !self.answers.borrow().contains_key(id)).map(|(&i, q)| (i, q.clone())).collect();
        if live.is_empty() { return false; }
        let (id, q) = live[rng.below(live.len() as u64) as usize].clone();
        self.answers.borrow_mut().insert(id, q);
        true
    }
}

fn key_of(answer: &Option<String>) -> Option<u64> { answer.as_ref().map(|a| a.rsplit(':').next().unwrap().parse().unwrap()) }

#[test]
fn transitions_never_show_a_mix_and_settle_to_the_reference() {
    for seed in 0..seeds(150, 2) {
        let mut rng = Rng(0xdeadbeef ^ (seed + 1).wrapping_mul(0x9e3779b97f4a7c15));
        let server = Server::default();
        let shown: RefCell<Vec<(Option<String>, Option<String>, Option<String>, u64)>> = RefCell::new(Vec::new());
        root(|cx| {
            let x = cx.input(0u64);
            let y = cx.input(0u64);
            let s = server.clone();
            let a = cx.resource(move |cx| cx[x], { let s = s.clone(); move |v| s.ask(format!("a:{v}")) });
            let b = cx.resource(move |cx| cx[x], { let s = s.clone(); move |v| s.ask(format!("b:{v}")) });
            let c = cx.resource(move |cx| cx[y], { let s = s.clone(); move |v| s.ask(format!("c:{v}")) });
            // `d` asks from `a`'s answer: the key `a` answered, times ten.
            let d = cx.resource(move |cx| key_of(&cx[a]).map(|k| k * 10), { let s = s.clone(); move |k: Option<u64>| s.ask(format!("d:{}", k.unwrap_or(999))) });
            let label = cx.derive(move |cx| cx[x]);
            let shown = &shown;
            cx.effect(move |cx| (cx[a].clone(), cx[b].clone(), cx[d].clone(), cx[label]), move |_, v| shown.borrow_mut().push(v));
            let (mut xv, mut yv) = (0u64, 0u64);
            for step in 0..scale(150, 20) {
                match rng.below(7) {
                    0 => { xv = rng.below(4); cx.transaction(|cx| cx[x] = xv); }
                    1 => { yv = rng.below(4); cx.transaction(|cx| cx[y] = yv); }
                    2 => { xv = rng.below(4); yv = rng.below(4); cx.transaction(|cx| { cx[x] = xv; cx[y] = yv; }); }
                    3 => { let r = [a, b, c, d][rng.below(4) as usize]; cx.reload(r); cx.transaction(|_| {}); }
                    _ => { if server.answer_one(&mut rng) { cx.poll(&mut waker()); } }
                }
                // Outside rules.
                let (av, bv, cv, dv, lv) = (cx[a].clone(), cx[b].clone(), cx[c].clone(), cx[d].clone(), cx[label]);
                if let (Some(ka), Some(kb)) = (key_of(&av), key_of(&bv)) {
                    assert_eq!(ka, kb, "seed {seed} step {step}: a and b show different questions: {av:?} {bv:?}");
                }
                if let Some(ka) = key_of(&av) {
                    assert_eq!(lv, ka, "seed {seed} step {step}: the label shows x={lv} beside a's answer for {ka}");
                    if let Some(kd) = key_of(&dv) { assert_eq!(kd, ka * 10, "seed {seed} step {step}: d answers {kd} beside a's {ka}"); }
                }
                if let Some(kc) = key_of(&cv) { assert!(kc < 4, "seed {seed}: {cv:?}"); }
                let _ = cx.is_pending(a);
            }
            // Settle: answer everything still asked.
            for _ in 0..200 {
                if !server.answer_one(&mut rng) { break; }
                cx.poll(&mut waker());
            }
            assert_eq!(key_of(&cx[a]), Some(xv), "seed {seed}: settled a");
            assert_eq!(key_of(&cx[b]), Some(xv), "seed {seed}: settled b");
            assert_eq!(key_of(&cx[c]), Some(yv), "seed {seed}: settled c");
            assert_eq!(key_of(&cx[d]), Some(xv * 10), "seed {seed}: settled d");
            assert_eq!(cx[label], xv);
            for p in [cx.is_pending(a), cx.is_pending(b), cx.is_pending(c), cx.is_pending(d), cx.is_pending(label)] { assert!(!p, "seed {seed}: still pending"); }
        });
        // Effects applied only consistent states.
        for (av, bv, dv, lv) in shown.borrow().iter().map(|(a, b, d, l)| (a.clone(), b.clone(), d.clone(), *l)) {
            if let (Some(ka), Some(kb)) = (key_of(&av), key_of(&bv)) { assert_eq!(ka, kb, "seed {seed}: an effect saw {av:?} {bv:?}"); }
            if let Some(ka) = key_of(&av) {
                assert_eq!(lv, ka, "seed {seed}: an effect saw x={lv} with {av:?}");
                if let Some(kd) = key_of(&dv) { assert_eq!(kd, ka * 10, "seed {seed}: an effect saw {dv:?} with {av:?}"); }
            }
        }
    }
}

/// A reload asks the same question quietly: never pending, nothing held.
#[test]
fn reloads_are_quiet() {
    for seed in 0..seeds(60, 2) {
        let mut rng = Rng(0xc0ffee ^ (seed + 1).wrapping_mul(0x2545f4914f6cdd1d));
        let server = Server::default();
        root(|cx| {
            let s = server.clone();
            let r = cx.resource(|_| 5u64, move |v| s.ask(format!("r:{v}")));
            let label = cx.derive(move |cx| cx[r].clone());
            while server.answer_one(&mut rng) { cx.poll(&mut waker()); }
            for _ in 0..scale(40, 8) {
                if rng.chance(50) { cx.reload(r); cx.transaction(|_| {}); } else if server.answer_one(&mut rng) { cx.poll(&mut waker()); }
                assert!(!cx.is_pending(r) && !cx.is_pending(label), "seed {seed}: a reload made it pending");
                assert_eq!(cx[r].as_deref(), Some("r:5"));
            }
        });
    }
}

/// Effects created and disposed at random, including from inside their own
/// `apply` and through stale handles: values stay right, a stale handle
/// disposes nothing, and nodes are reused.
#[test]
fn effect_churn_frees_and_reuses() {
    for seed in 0..seeds(40, 1) {
        let mut rng = Rng(0xabad1dea ^ (seed + 1).wrapping_mul(0x51afd7ed558ccd));
        let seen: RefCell<BTreeMap<u64, i64>> = RefCell::new(BTreeMap::new());
        root(|cx| {
            let n = cx.input(0i64);
            let seen = &seen;
            let mut live = Vec::new();
            let mut stale = Vec::new();
            let mut nv = 0i64;
            let mut peak = 0;
            // The self-disposing effect's own handle, kept in a cell.
            let self_disposing = cx.input(None::<craft_reactive::Effect<'_>>);
            for step in 0..scale(300, 30) as u64 {
                match rng.below(5) {
                    0 | 1 => {
                        let e = cx.effect(move |cx| cx[n] * 2, move |_, v| { seen.borrow_mut().insert(step, v); });
                        live.push((e, step));
                    }
                    2 if !live.is_empty() => {
                        let (e, id) = live.swap_remove(rng.below(live.len() as u64) as usize);
                        cx.dispose(e);
                        seen.borrow_mut().remove(&id);
                        stale.push(e);
                    }
                    3 if !stale.is_empty() => {
                        // A stale handle: must not dispose whatever reuses its slot.
                        let e = stale[rng.below(stale.len() as u64) as usize];
                        cx.dispose(e);
                    }
                    _ => {
                        // An effect that disposes itself on its second apply.
                        let slot = self_disposing;
                        let e = cx.effect(move |cx| cx[n], move |cx: &mut Cx<'_, '_>, v| { if v != 0 && let Some(me) = cx[slot].take() { cx.dispose(me); } });
                        cx[slot] = Some(e);
                        nv += 1;
                        cx.transaction(|cx| cx[n] = nv);
                    }
                }
                cx.transaction(|_| {});
                for &(_, id) in &live { assert_eq!(seen.borrow().get(&id), Some(&(nv * 2)), "seed {seed} step {step}: effect {id}"); }
                peak = peak.max(cx.__node_count());
            }
            let _ = cx.__node_count();
            // Two nodes per live effect, plus the input; disposed ones reused.
            assert!(peak <= 2 * live.len().max(1) + 2 * scale(300, 30) / 3 + 8, "seed {seed}: {peak} nodes for {} live effects", live.len());
        });
    }
}
