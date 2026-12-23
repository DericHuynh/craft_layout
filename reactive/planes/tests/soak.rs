//! A long-running program in small: rows come and go under keys never used
//! twice, sessions open and close (each a scope with cells of every kind,
//! some over what is outside it), and what is shown is checked against the
//! same worked out afresh. Every so often everything is closed, and the
//! heap must be back where it was: memory follows what there is, not how
//! long the program has run.
//!
//! A few seconds of it run with the other tests; for longer:
//! `SOAK_SECS=600 cargo test --release --features oracle --test soak`
//! (`SOAK_SEED` picks the run).
#![cfg(feature = "std")]
use craft_planes::*;
use rand::{Rng, SeedableRng, rngs::StdRng};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

struct Counting;
thread_local! { static LIVE: Cell<isize> = const { Cell::new(0) }; }
fn count(n: isize) { let _ = LIVE.try_with(|l| l.set(l.get() + n)); }
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 { count(l.size() as isize); unsafe { System.alloc(l) } }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) { count(-(l.size() as isize)); unsafe { System.dealloc(p, l) } }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 { count(n as isize - l.size() as isize); unsafe { System.realloc(p, l, n) } }
}
#[global_allocator]
static A: Counting = Counting;

#[derive(Clone, PartialEq, Debug)]
struct Row { group: u32, price: i64, weight: f64, name: String }

/// What a session shows, by its effect.
type Shown = Rc<RefCell<(i64, usize, String)>>;
struct Session { scope: Scope, factor: Input<i64>, at: Input<u64>, group: u32, shown: Shown, picked: Which<u64>, inner: Option<Scope> }

#[test]
fn memory_follows_what_there_is() {
    let secs = std::env::var("SOAK_SECS").ok().and_then(|s| s.parse().ok()).unwrap_or(3);
    let seed = std::env::var("SOAK_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(1);
    let mut rng = StdRng::seed_from_u64(seed);
    let end = Instant::now() + Duration::from_secs(secs);
    let mut cx = Cx::new();
    let cx = &mut cx;
    let rows = cx.keyed::<u64, Row>();
    let rate = cx.input(1i64);
    // Kept for the whole run, over the rows.
    let total = rows.incremental_iter().map(|_, _, r| r.price).sum(cx);
    let weight = rows.incremental_iter().map(|_, _, r| r.weight).sum(cx);
    let cheap = rows.incremental_iter().filter(|_, _, r| r.price < 50).collect(cx);
    let top = rows.incremental_iter().sort_by_key(|_, _, r| -r.price).take(3).collect(cx);
    let taxed = cx.map(rows, move |cx, _, r| r.price * cx[rate]);
    let due = taxed.incremental_iter().sum(cx);
    // Per key asked for, and only while something asks.
    let label = cx.family(move |cx, k: &u64| cx.get(rows, k).map_or(String::new(), |r| format!("{} x{}", r.name, cx[rate])));
    cx.forget_when_unread(label);
    let log = cx.project::<u64, i64, _>(move |cx, d| match d.changed(cx, rows) {
        Some(keys) => for k in keys { match cx.get(rows, &k) { Some(r) => d.insert(k, r.price), None => d.remove(&k) } },
        None => { let all: Vec<_> = cx.iter(rows).map(|(k, r)| (*k, r.price)).collect(); d.reconcile(all) }
    });

    let mut now = BTreeMap::new();
    let mut open: Vec<Session> = Vec::new();
    let (mut key, mut rate_now) = (0u64, 1);
    let (mut heap, mut steps) = (Vec::new(), 0u64);
    while Instant::now() < end || heap.len() < 16 {
        for _ in 0..400 {
            steps += 1;
            match rng.random_range(0..100) {
                0..30 => {
                    let r = Row { group: rng.random_range(0..5), price: rng.random_range(0..200), weight: if rng.random_range(0..50) == 0 { 1e17 } else { rng.random_range(0.0..5.0) }, name: format!("row {key}") };
                    now.insert(key, r.clone());
                    cx.insert(rows, key, r);
                    key += 1;
                }
                30..55 => if let Some(k) = pick(&mut rng, &now) { now.remove(&k); cx.remove(rows, &k); },
                55..70 => if let Some(k) = pick(&mut rng, &now) {
                    let p = rng.random_range(0..200);
                    now.get_mut(&k).unwrap().price = p;
                    cx.get_mut(rows, &k).unwrap().price = p;
                },
                70..73 => { rate_now = rng.random_range(1..4); cx[rate] = rate_now; }
                73..80 => if open.len() < 8 { open.push(session(cx, &mut rng, rows, taxed, label, cheap)); },
                80..86 => if !open.is_empty() { let s = open.swap_remove(rng.random_range(0..open.len())); cx.dispose(s.scope); },
                86..96 => if !open.is_empty() {
                    let i = rng.random_range(0..open.len());
                    let s = &mut open[i];
                    if rng.random() { cx[s.factor] = rng.random_range(0..5); }
                    cx[s.at] = pick(&mut rng, &now).unwrap_or(0);
                    // A dialog of the session's, opened and closed.
                    match s.inner.take() {
                        Some(d) => cx.dispose(d),
                        None => { let (at, picked) = (s.at, s.picked); s.inner = Some(cx.scope_in(s.scope, |cx| {
                            let marks = cx.map(rows, move |cx, k, _| picked.is(cx, k));
                            let n = marks.incremental_iter().fold(cx, false, |a, b| *a | *b);
                            cx.effect(move |cx| (cx[n], cx.at(label, &cx[at]).len()), |_, _| {});
                        }).0); }
                    }
                },
                _ => cx.flush(),
            }
        }
        cx.flush();
        assert_eq!(cx[total], now.values().map(|r| r.price).sum::<i64>());
        assert_eq!(cx[due], now.values().map(|r| r.price * rate_now).sum::<i64>());
        let exact: f64 = now.values().map(|r| r.weight).sum();
        assert!((cx[weight] - exact).abs() <= 1e-9 * now.values().map(|r| r.weight).sum::<f64>(), "{} for {exact}", cx[weight]);
        assert!(now.iter().filter(|(_, r)| r.price < 50).eq(sorted(cx, cheap)));
        assert!(now.iter().map(|(k, r)| (*k, r.price)).eq(sorted(cx, log).map(|(k, p)| (*k, *p))));
        let mut best: Vec<_> = now.iter().map(|(k, r)| (-r.price, *k)).collect();
        best.sort();
        assert!(best.iter().take(3).map(|b| b.1).eq(cx[top].iter().map(|t| t.0)));
        for s in &open {
            let f = cx[s.factor];
            let of = || now.values().filter(|r| r.group == s.group);
            let name = now.get(&cx[s.at]).map_or(String::new(), |r| format!("{} x{rate_now}", r.name));
            assert_eq!(*s.shown.borrow(), (of().map(|r| r.price * f).sum(), now.values().filter(|r| r.price < 50).count(), name));
        }
        #[cfg(feature = "oracle")]
        cx.__oracle();
        // Everything closed: back to the start.
        for s in open.drain(..) { cx.dispose(s.scope); }
        for k in std::mem::take(&mut now).into_keys() { cx.remove(rows, &k); }
        cx.flush();
        (cx[total], cx[due], cx[weight], cx.len(cheap), cx[top].len(), cx.len(log));
        cx.flush();
        // (Less this list, which does grow with the run.)
        heap.push(LIVE.with(|l| l.get()) - (heap.capacity() * size_of::<isize>()) as isize);
    }
    // As much as the most there ever was at once: a peak is reached early,
    // or a little is added now and then as a larger one is. The last half
    // may not add an eighth to the first's.
    let max = |h: &[isize]| h.iter().copied().max().unwrap();
    let (first, last) = heap.split_at(heap.len() / 2);
    println!("{steps} steps, {key} keys, {} times emptied: {} bytes at most in the first half, {} in the second", heap.len(), max(first), max(last));
    assert!(max(last) <= max(first) + max(first) / 8, "it grows: {:?}", heap.chunks(heap.len().div_ceil(16)).map(max).collect::<Vec<_>>());
}

fn pick(rng: &mut StdRng, now: &BTreeMap<u64, Row>) -> Option<u64> {
    if now.is_empty() { return None; }
    let i = rng.random_range(0..now.len());
    now.keys().nth(i).copied()
}

/// A projection's entries by key.
fn sorted<V: PartialEq + 'static>(cx: &Cx, p: Projection<u64, V>) -> impl Iterator<Item = (&u64, &V)> {
    let mut all: Vec<_> = cx.iter(p).collect();
    all.sort_by_key(|e| e.0);
    all.into_iter()
}

fn session(cx: &mut Cx, rng: &mut StdRng, rows: Keyed<u64, Row>, taxed: Map<u64, i64>, label: Family<u64, String>, cheap: Projection<u64, Row>) -> Session {
    let group = rng.random_range(0..5);
    let shown = Shown::default();
    let out = shown.clone();
    let (scope, (factor, at, picked)) = cx.scope(|cx| {
        let factor = cx.input(rng.random_range(0..5));
        let at = cx.input(0u64);
        let mine = rows.incremental_iter().filter(move |_, _, r| r.group == group).map(|_, _, r| r.price).sum(cx);
        let few = cheap.incremental_iter().count(cx);
        let picked = cx.which(move |cx| cx[at]);
        // What only this session has, some never read.
        let notes = cx.keyed::<String, String>();
        for i in 0..rng.random_range(0..20) { cx.insert(notes, format!("note {i}"), "text".repeat(i)); }
        let long = notes.incremental_iter().filter(|_, _, t| t.len() > 20).count(cx);
        let state = cx.state::<bool>();
        let draft = cx.writable(move |cx| cx.at(label, &cx[at]).clone());
        cx.map(taxed, move |cx, _, t| t * cx[factor]);
        let gone = Rc::new(());
        cx.on_cleanup(move |_| drop(gone));
        cx.effect(move |cx| (cx[mine] * cx[factor], cx[few], cx[draft].clone()), move |_, v| *out.borrow_mut() = v);
        cx.effect(move |cx| (cx[long], cx[state]), |_, _| {});
        cx.on_change(factor, |_| {});
        (factor, at, picked)
    });
    Session { scope, factor, at, group, shown, picked, inner: None }
}
