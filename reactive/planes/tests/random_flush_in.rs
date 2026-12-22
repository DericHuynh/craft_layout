//! Random writes, answers, reloads over resources, a plain async cell, a
//! boundary and effects, delivered by `flush` (par 0), `flush_in` (1) and
//! with `settle` between (2): no effect sees a new input with an old
//! answer, and at rest each saw the last state.
#![cfg(feature = "oracle")]
use craft_planes::*;
use rand::{rngs::StdRng, Rng, SeedableRng};
use std::sync::{Arc, Mutex};
use std::future::Future; use std::pin::Pin; use std::task::{Context, Poll, Waker};
type A = (u32, u32);
#[derive(Default)] struct Sv { waiting: Vec<(u64, Waker)>, open: std::collections::BTreeSet<u64>, next: u64 }
#[derive(Clone, Default)] struct S(Arc<Mutex<Sv>>);
struct W(S, u64);
impl Future for W { type Output = (); fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> { let mut v = self.0.0.lock().unwrap(); if v.open.remove(&self.1) { Poll::Ready(()) } else { v.waiting.push((self.1, cx.waker().clone())); Poll::Pending } } }
impl S { fn wait(&self) -> W { let mut v = self.0.lock().unwrap(); v.next += 1; W(self.clone(), v.next) }
  fn release(&self, k: usize) -> usize { let ws: Vec<_> = { let mut v = self.0.lock().unwrap(); let k = k.min(v.waiting.len()); let ws: Vec<_> = v.waiting.drain(..k).collect(); for w in &ws { v.open.insert(w.0); } ws }; let n = ws.len(); for w in ws { w.1.wake() } n } }
fn run(seed: u64, par: u32) -> Result<(), String> {
    let mut rng = StdRng::seed_from_u64(seed);
    let mut cx: Cx<Shared> = Cx::new(); let cx = &mut cx; let s = S::default();
    let x: Vec<Input<u32>> = (0..3).map(|_| cx.input(0u32)).collect(); let (x0, x1, x2) = (x[0], x[1], x[2]);
    let (a, b, c, d) = (s.clone(), s.clone(), s.clone(), s.clone());
    let r0 = cx.resource(move |cx| cx[x0], move |q| { let w = a.wait(); async move { w.await; (q, 0) } });
    let r1 = cx.resource(move |cx| cx[x1], move |q| { let w = b.wait(); async move { w.await; (q, 1) } });
    let r2 = cx.resource(move |cx| cx[r0].0 + cx[x2] * 10, move |q| { let w = c.wait(); async move { w.await; (q, 2) } });
    let plain = cx.derive(move |cx| { let q = cx[x2]; let w = d.wait(); async move { w.await; (q, 3) } });
    let sum = cx.derive(move |cx| (cx[x0], cx[r0], cx[r2], cx[x2]));
    let load = cx.loading(move |cx| (cx[x1], cx[r1]), move |cx| (99, (cx[x0] * 0, 0)));
    let log: Arc<Mutex<Vec<(u32, u32, A, A, u32)>>> = Default::default();
    let (l1, l2, l3, l4) = (log.clone(), log.clone(), log.clone(), log.clone());
    cx.effect(move |cx| cx[sum], move |_, (x, a, b, y)| l1.lock().unwrap().push((0, x, a, b, y)));
    cx.effect(move |cx| cx[load], move |_, (x, a)| l2.lock().unwrap().push((1, x, a, a, 0)));
    cx.effect(move |cx| (cx[x2], cx[plain]), move |_, (x, a)| l3.lock().unwrap().push((2, x, a, a, 0)));
    let kept: Vec<Derived<u32>> = (0..70).map(|i| cx.derive(move |cx| cx[sum].0 * i + cx[load].0)).collect(); let last = kept[69];
    cx.effect(move |cx| cx[last], move |_, v| l4.lock().unwrap().push((3, v, (0, 0), (0, 0), 0)));
    let mut vals = [0u32; 3]; let mut hist = vec![];
    let flush = |cx: &mut Cx<Shared>| if par == 0 { cx.flush() } else { cx.__flush_with(2, 1) };
    for _ in 0..rng.random_range(3..25) {
        let op = rng.random_range(0..6); hist.push(op);
        match op { 0 | 1 => { let i = rng.random_range(0..3); vals[i] = rng.random_range(0..5); cx[x[i]] = vals[i]; if rng.random_bool(0.5) { flush(cx) } }
            2 | 3 => { s.release(rng.random_range(0..3)); cx.poll_ready(); }
            4 => { let r = [r0, r1, r2][rng.random_range(0..3)]; cx.reload(r); flush(cx) }
            _ => if par > 1 { cx.__settle_with(2, 1) } else { flush(cx) } }
        cx.__oracle();
    }
    for _ in 0..20 { flush(cx); let n = s.release(100); cx.poll_ready(); if n == 0 { break } }
    flush(cx);
    let log = log.lock().unwrap(); 
    for e in log.iter() { let bad = match e.0 { 0 => e.2.0 != e.1 || e.3.0 != e.1 + e.4 * 10, 1 => e.1 != 99 && e.1 != e.2.0, 2 => e.1 != e.2.0, _ => false }; if bad { return Err(format!("torn {e:?} hist {hist:?}")) } }
    let end = |k: u32| log.iter().rev().find(|e| e.0 == k).copied();
    let q2 = vals[0] + vals[2] * 10;
    let want = [(0, vals[0], (vals[0], 0), (q2, 2), vals[2]), (1, vals[1], (vals[1], 1), (vals[1], 1), 0), (2, vals[2], (vals[2], 3), (vals[2], 3), 0), (3, vals[0] * 69 + vals[1], (0, 0), (0, 0), 0)];
    for w in want { if end(w.0) != Some(w) { return Err(format!("end {:?} want {w:?} hist {hist:?}", end(w.0))) } }
    Ok(())
}
#[test] fn random() {
    let n: u64 = std::env::var("N").ok().and_then(|v| v.parse().ok()).unwrap_or(300);
    std::panic::set_hook(Box::new(|i| { *LAST.lock().unwrap() = i.to_string() })); static LAST: Mutex<String> = Mutex::new(String::new());
    let mut out = vec![];
    for par in 0..3 { let (mut fails, mut best) = (0, None::<(usize, u64, String)>);
    for seed in 0..n { let r = std::panic::catch_unwind(|| run(seed, par)).unwrap_or_else(|_| Err(format!("panic {}", LAST.lock().unwrap())));
        if let Err(e) = r { fails += 1; best = Some((e.len(), seed, e)); break } }
    if let Some(b) = best { out.push(format!("par {par}: {fails}/{n} fail; seed {}: {}", b.1, b.2)) } }
    let _ = std::panic::take_hook(); if !out.is_empty() { panic!("{}", out.join("\n")) }
}
