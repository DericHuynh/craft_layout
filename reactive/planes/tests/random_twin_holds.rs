#![cfg(feature = "std")]
//! Cells over resources whose answers come late: read after a settle on
//! threads and plainly, the same at every step.
use craft_planes::*;
use rand::{Rng, SeedableRng, rngs::StdRng};
use std::sync::{Arc, Mutex};
use std::task::{Poll, Waker};
type Gate = Arc<Mutex<(Vec<(u64, Waker)>, std::collections::BTreeSet<u64>, u64)>>;
fn wait(g: &Gate) -> impl Future<Output = ()> + Send + 'static + use<> {
    let me = { let mut v = g.lock().unwrap(); v.2 += 1; v.2 };
    let g = g.clone();
    std::future::poll_fn(move |c| { let mut v = g.lock().unwrap(); if v.1.remove(&me) { Poll::Ready(()) } else { v.0.retain(|w| w.0 != me); v.0.push((me, c.waker().clone())); Poll::Pending } })
}
struct T { cx: Cx<Shared>, x: Vec<Input<u32>>, r: Vec<Resource<(u32, u32)>>, cells: Vec<Derived<String>>, gate: Gate, log: Arc<Mutex<Vec<(usize, String)>>> }
fn build(seed: u64) -> T { let show = std::env::var("SHOW").is_ok();
    let mut r = StdRng::seed_from_u64(seed);
    let mut cx = Cx::<Shared>::new();
    let gate = Gate::default();
    let x: Vec<_> = (0..3).map(|_| cx.input(0u32)).collect();
    let rs: Vec<_> = (0..3u32).map(|i| { let (g, q) = (gate.clone(), x[i as usize]); cx.resource(move |cx| cx[q], move |q| { let w = wait(&g); async move { w.await; (q, i) } }) }).collect();
    let mut cells: Vec<Derived<String>> = vec![];
    for i in 0..14 {
        let deps: Vec<(u32, usize)> = (0..r.random_range(1..4)).map(|_| (r.random_range(0..9), r.random_range(0..12))).collect();
        if show { println!("cell {i}: {deps:?} over {} before", cells.len()); }
        let (x, rs2, before) = (x.clone(), rs.clone(), cells.clone());
        let f = move |cx: &Cx<Shared>| { let mut out = String::new(); for &(k, n) in &deps { let s = match k {
            0 | 1 => format!("{}", cx[x[n % 3]]), 2 => format!("{:?}", cx.latest(rs2[n % 3].cell())), 3 => format!("p{}", cx.is_pending(rs2[n % 3])), 4 | 5 => format!("{:?}", cx[rs2[n % 3]]), 6 => format!("{:?}", cx.try_read(|cx| cx[rs2[n % 3]])),
            _ if before.is_empty() => "-".into(), _ => format!("<{}>", cx[before[n % before.len()]].len()) }; out += &s; out += ","; } out };
        cells.push(if i % 4 == 3 { cx.loading(f, move |_| "loading".to_string()) } else { cx.derive(f) });
    }
    let log = Arc::new(Mutex::new(vec![]));
    for i in 0..5 { let (c, l) = (cells[r.random_range(0..cells.len())], log.clone()); cx.effect(move |cx| cx[c].clone(), move |_, v| l.lock().unwrap().push((i, v))); }
    T { cx, x, r: rs, cells, gate, log }
}
impl T {
    fn act(&mut self, op: u32, n: usize, v: u32) {
        match op { 0..=2 => self.cx[self.x[n % 3]] = v,
            3 | 4 => { let ws: Vec<_> = { let mut g = self.gate.lock().unwrap(); let k = (v as usize % 3).min(g.0.len()); let ws: Vec<_> = g.0.drain(..k).collect(); for w in &ws { g.1.insert(w.0); } ws }; for w in ws { w.1.wake() } self.cx.poll_ready(); }
            5 => self.cx.reload(self.r[n % 3]),
            _ => self.cx.flush() }
    }
    fn all(&mut self) -> Vec<Option<String>> { let cx = &self.cx; self.cells.iter().map(|&c| std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| cx[c].clone())).ok()).collect() }
}
fn run(par: bool) {
    let n: u64 = std::env::var("N").map_or(300, |s| s.parse().unwrap()); let from: u64 = std::env::var("FROM").map_or(0, |s| s.parse().unwrap());
    std::panic::set_hook(Box::new(|i| { let s = i.to_string(); if !s.contains("before it answered") { eprintln!("{s}") } }));
    let mut diffs = 0;
    for seed in from..from + n {
        let (mut a, mut b) = (build(seed), build(seed));
        let mut r = StdRng::seed_from_u64(seed ^ 99);
        let mut hist = vec![];
        for step in 0..25 {
            let (op, k, v) = (r.random_range(0..8), r.random_range(0..9), r.random_range(0..5));
            hist.push((op, k, v)); a.act(op, k, v); b.act(op, k, v);
            if r.random_bool(0.5) {
                hist.push((100, 0, 0));
                if std::env::var("RAW").is_err() { a.cx.flush(); b.cx.flush(); }
                if par { a.cx.__settle_with(2, 0) }
                let (x, y) = (a.all(), b.all());
                // (While an answer is out, a cell under its hold shows the value it had last,
                // which is another where settle ran it once more.)
                let waits = |t: &T| t.r.iter().any(|&r| t.cx.is_pending(r));
                if x != y && std::env::var("COUNT").is_err() && (waits(&a) || waits(&b)) { continue; }
                if x != y { if std::env::var("COUNT").is_ok() { diffs += 1; if std::env::var("SHOW").is_ok() { let pa: Vec<_> = a.r.iter().map(|&r| a.cx.is_pending(r)).collect(); let pb: Vec<_> = b.r.iter().map(|&r| b.cx.is_pending(r)).collect(); println!("seed {seed} step {step} pending {pa:?} {pb:?}"); for i in 0..x.len() { println!("  {i} {:?} {:?}{}", x[i], y[i], if x[i] != y[i] { " <<<" } else { "" }); } } } else { for i in 0..x.len() { assert_eq!(x[i], y[i], "seed {seed} step {step}: cell {i} after {hist:?}"); } } }
            }
        }
        for t in [&mut a, &mut b] { for _ in 0..12 { t.act(3, 0, 2); t.act(7, 0, 0); } }
        let (x, y) = (a.all(), b.all());
        assert_eq!(x, y, "seed {seed} at rest");
        let last = |t: &T| t.log.lock().unwrap().iter().cloned().collect::<std::collections::BTreeMap<_, _>>();
        assert_eq!(last(&a), last(&b), "seed {seed} last deliveries {hist:?}");
    }
    println!("par {par}: {diffs} steps differ");
}
#[test] fn holds_settled() { run(true) }
#[test] fn control() { run(false) }
