//! `settle` on several threads against reads on one: twin contexts get the
//! same random graph and writes; one settles (forced parallel, 4 threads),
//! the other is read lazily; every value and effect delivery is compared.

use craft_planes::{Cx, Derived, Family, Input, Keyed, Shared};
use rand::{Rng, SeedableRng, rngs::StdRng};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy)]
enum Src { I(Input<u64>), D(Derived<u64>), M(Family<u64, u64>, u64), K(Keyed<u64, u64>, u64) }

fn read(cx: &Cx<Shared>, s: Src) -> u64 {
    match s {
        Src::I(h) => cx[h],
        Src::D(h) => cx[h],
        Src::M(f, k) => *cx.at(f, &k),
        Src::K(c, k) => cx.get(c, &k).copied().unwrap_or(7),
    }
}

/// One rule type for all derived cells: one big family. `deps[0]` picks
/// which of the others are read (dynamic dependencies); `untracked` reads
/// its last one untracked (`cx.untrack`).
fn rule(deps: Vec<Src>, untracked: bool, m: u64) -> impl Fn(&Cx<Shared>) -> u64 + Send + 'static {
    move |cx| {
        let sel = read(cx, deps[0]);
        let mut acc = sel;
        let (from, to) = if sel % 2 == 0 { (1, deps.len()) } else { (1, deps.len().min(2)) };
        for &d in &deps[from..to] { acc = acc.wrapping_mul(31).wrapping_add(read(cx, d)); }
        if untracked && let Some(&Src::I(h)) = deps.last() { acc = acc.wrapping_add(cx.untrack(|cx| cx[h])); }
        acc % m
    }
}

struct Twin { cx: Cx<Shared>, inputs: Vec<Input<u64>>, derived: Vec<Derived<u64>>, fam: Family<u64, u64>, keyed: Keyed<u64, u64>, log: Arc<Mutex<Vec<(usize, u64)>>> }

fn build(seed: u64, n_in: usize, n_der: usize, n_eff: usize) -> Twin {
    let mut r = StdRng::seed_from_u64(seed);
    let mut cx = Cx::<Shared>::new();
    let inputs: Vec<_> = (0..n_in).map(|i| cx.input(i as u64)).collect();
    let first = inputs[0];
    let fam = cx.family(move |cx, k: &u64| cx[first] % 5 + k);
    let keyed = cx.keyed::<u64, u64>();
    for k in 0..8 { cx.insert(keyed, k * 2, k); }
    let mut derived: Vec<Derived<u64>> = Vec::new();
    for _ in 0..n_der {
        let n = r.random_range(1..5);
        let deps: Vec<Src> = (0..n).map(|_| match r.random_range(0..10) {
            0..4 => Src::I(inputs[r.random_range(0..n_in)]),
            4..8 if !derived.is_empty() => Src::D(derived[r.random_range(derived.len().saturating_sub(64)..derived.len())]),
            8 => Src::M(fam, r.random_range(0..12)),
            _ => Src::K(keyed, r.random_range(0..20)),
        }).collect();
        let untracked = r.random_range(0..8) == 0;
        let m = [3, 50, 1 << 30][r.random_range(0..3)];
        derived.push(cx.derive(rule(deps, untracked, m)));
    }
    let log = Arc::new(Mutex::new(Vec::new()));
    // Effects that write `echo` (read by the logging effects only): their
    // deliveries make a second round.
    let echo = cx.input(0u64);
    for e in 0..n_eff {
        let d = derived[r.random_range(0..derived.len())];
        let l = log.clone();
        if e % 4 == 0 {
            cx.effect(move |cx| cx[d], move |cx, v| { l.lock().unwrap().push((e, v)); cx[echo] = v % 5; });
        } else {
            cx.effect(move |cx| (cx[d], cx[echo]), move |_, (v, w)| l.lock().unwrap().push((e, v * 10 + w)));
        }
    }
    Twin { cx, inputs, derived, fam, keyed, log }
}

fn differential(seed: u64, n_in: usize, n_der: usize, steps: usize) {
    let (mut a, mut b) = (build(seed, n_in, n_der, 20), build(seed, n_in, n_der, 20));
    let _ = (a.fam, b.fam);
    let mut r = StdRng::seed_from_u64(seed ^ 0x9e37);
    for step in 0..steps {
        // Writes, the same to both.
        for _ in 0..r.random_range(1..6) {
            let i = r.random_range(0..n_in);
            let v = r.random_range(0..40);
            a.cx[a.inputs[i]] = v;
            b.cx[b.inputs[i]] = v;
        }
        if r.random_range(0..4) == 0 {
            let (k, v) = (r.random_range(0..20), r.random_range(0..9));
            a.cx.insert(a.keyed, k, v);
            b.cx.insert(b.keyed, k, v);
        }
        // Settle then flush, or the effects computed on the threads too.
        if step % 2 == 0 { a.cx.__settle_with(4, 0); a.cx.flush(); } else { a.cx.__flush_with(4, 0); }
        b.cx.flush();
        assert_eq!(*a.log.lock().unwrap(), *b.log.lock().unwrap(), "seed {seed} step {step}: effect deliveries");
        // Every step reads everything: a rule reading untracked takes the
        // value at its run, so the lazy twin must run when the other does.
        {
            for (i, (&x, &y)) in a.derived.iter().zip(&b.derived).enumerate() {
                assert_eq!(a.cx[x], b.cx[y], "seed {seed} step {step}: cell {i}");
            }
        }
    }
}

#[test]
fn settle_matches_lazy_reads() {
    let seeds: u64 = std::env::var("SEEDS").map_or(200, |s| s.parse().unwrap());
    for seed in 0..seeds { differential(seed, 12, 400, 12); }
    let (ran, stopped, waited) = craft_planes::__parallel_runs();
    println!("rules run on threads: {ran}, stopped to run alone: {stopped}, to wait for a later level: {waited}");
    assert!(ran > 0 && stopped > 0 && waited > 0);
}

#[test]
fn settle_matches_lazy_reads_large() {
    for seed in 0..4 { differential(1000 + seed, 64, 20_000, 8); }
}

/// A level of 10,000 cells over one input, on 8 threads: each claimed
/// block computed once, readers told.
#[test]
fn a_wide_level() {
    craft_planes::__always_on_threads();
    let mut cx = Cx::<Shared>::new();
    let x = cx.input(1u64);
    let cells: Vec<_> = (0..10_000u64).map(|i| cx.derive(move |cx| cx[x] * i)).collect();
    let total = { let c = cells.clone(); cx.derive(move |cx| c.iter().map(|&d| cx[d]).sum::<u64>()) };
    cx.settle_on(8);
    assert_eq!(cx[total], (0..10_000u64).sum::<u64>());
    cx[x] = 3;
    cx.settle_on(8);
    assert_eq!(cx[total], 3 * (0..10_000u64).sum::<u64>());
    for (i, &d) in cells.iter().enumerate() { assert_eq!(cx[d], 3 * i as u64); }
}

/// A rule panicking on a thread: the panic reaches `settle`'s caller, and
/// the cells that ran are committed (a later read is right).
#[test]
fn a_panic_in_a_rule_reaches_the_caller() {
    craft_planes::__always_on_threads();
    let mut cx = Cx::<Shared>::new();
    let x = cx.input(1u64);
    let cells: Vec<_> = (0..1000u64).map(|i| cx.derive(move |cx| { let v = cx[x]; assert!(!(v == 2 && i == 500), "boom"); v + i })).collect();
    cx.settle_on(4);
    cx[x] = 2;
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| cx.__settle_with(4, 0)));
    assert!(r.is_err());
    cx[x] = 4;
    cx.settle_on(4);
    for (i, &d) in cells.iter().enumerate() { assert_eq!(cx[d], 4 + i as u64); }
}

/// Chains a thread follows link by link inside one level, with an equality
/// cutoff part way down (a link that does not change: the rest of its chain
/// is checked, not run) and a fan-in at the end (a reader of two links,
/// left to the next level): the same effects as `flush` on one thread.
#[test]
fn chains_followed() {
    use std::sync::{Arc, Mutex};
    let make = |log: Arc<Mutex<Vec<(u32, u64)>>>| {
        let mut cx = Cx::<Shared>::new();
        let x = cx.input(1u64);
        let mut ends = Vec::new();
        for c in 0..300u32 {
            let mut prev = cx.derive(move |cx| cx[x] + c as u64);
            for k in 1..30u32 {
                let p = prev;
                // Link 10 of the odd chains cuts the change off.
                if k == 10 && c % 2 == 1 { prev = cx.derive(move |cx| cx[p] / 1_000_000); }
                else { prev = cx.derive(move |cx| cx[p].wrapping_mul(31).wrapping_add(k as u64)); }
            }
            ends.push(prev);
        }
        for (c, pair) in ends.chunks(2).enumerate() {
            let (a, b) = (pair[0], pair[1]);
            let both = cx.derive(move |cx| cx[a] ^ cx[b]);
            let log = log.clone();
            cx.effect(move |cx| cx[both], move |_, v| log.lock().unwrap().push((c as u32, v)));
        }
        cx.flush();
        (cx, x)
    };
    let (la, lb) = (Arc::new(Mutex::new(Vec::new())), Arc::new(Mutex::new(Vec::new())));
    let (mut a, xa) = make(la.clone());
    let (mut b, xb) = make(lb.clone());
    for v in 2..12u64 {
        a.set(xa, v); b.set(xb, v);
        a.__flush_with(4, 0);
        b.flush();
        assert_eq!(*la.lock().unwrap(), *lb.lock().unwrap(), "write {v}");
        assert_eq!(la.lock().unwrap().len(), 150 * (v as usize - 1) + 150);
    }
}

/// `fill` writes each part in place, in order, on several threads; a part
/// left short panics and leaves the vector as it was.
#[test]
fn fill_writes_disjoint_parts_in_order() {
    let pool = craft_planes::Pool::new(4);
    let lengths = [3usize, 0, 1000, 7, 250];
    let mut out: Vec<String> = vec!["head".to_string()];
    pool.fill(&mut out, &lengths, |k, part| { for i in 0..lengths[k] { part.push(format!("{k}:{i}")); } assert_eq!(part.len(), part.capacity()); });
    let want: Vec<String> = std::iter::once("head".to_string()).chain(lengths.iter().enumerate().flat_map(|(k, &n)| (0..n).map(move |i| format!("{k}:{i}")))).collect();
    assert_eq!(out, want);
    for threads in [1, 4] {
        let pool = craft_planes::Pool::new(threads);
        let mut v: Vec<String> = vec!["x".into()];
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| pool.fill(&mut v, &[2, 3], |k, part| { part.push("a".into()); if k == 0 { part.push("b".into()); } })));
        assert!(r.is_err(), "a short part panics");
        assert_eq!(v, vec!["x".to_string()]);
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| pool.fill(&mut v, &[1], |_, part| { part.push("a".into()); part.push("b".into()); })));
        assert!(r.is_err(), "pushing past a part panics");
        assert_eq!(v, vec!["x".to_string()]);
    }
}

/// `map_with` keeps one state per run and gives `map`'s answers; `scope`
/// runs uneven tasks over disjoint parts of one slice.
#[test]
fn map_with_and_scope() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let pool = craft_planes::Pool::new(4);
    let items: Vec<u64> = (0..10_000).collect();
    let inits = AtomicUsize::new(0);
    let got = pool.map_with(&items, 64, || { inits.fetch_add(1, Ordering::Relaxed); Vec::<u64>::new() }, |buf, &x| { buf.clear(); buf.push(x); buf[0] * 3 });
    assert_eq!(got, items.iter().map(|x| x * 3).collect::<Vec<_>>());
    assert!(inits.load(Ordering::Relaxed) <= 16, "a state per run, not per item");
    let mut data = vec![0u32; 1000];
    let sizes = [1usize, 600, 2, 397];
    pool.scope(|s| {
        let mut rest = &mut data[..];
        for (k, &n) in sizes.iter().enumerate() {
            let (part, tail) = std::mem::take(&mut rest).split_at_mut(n);
            rest = tail;
            s.spawn(move |s| {
                let (a, b) = part.split_at_mut(n / 2);
                s.spawn(move |_| for x in a { *x = k as u32 + 1; });
                for x in b { *x = k as u32 + 1; }
            });
        }
    });
    let mut at = 0;
    for (k, &n) in sizes.iter().enumerate() { assert!(data[at..at + n].iter().all(|&x| x == k as u32 + 1)); at += n; }
}

/// `flush_in` is `flush`, its computes on threads: the same limit on
/// rounds, the same wait past it, the same panics.
#[test]
fn flush_in_keeps_flushs_rules() {
    craft_planes::__always_on_threads();
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::sync::{Arc, Mutex};
    let pool = craft_planes::Pool::new(2);
    // Effects that keep writing what they read.
    for defer in [false, true] {
        let mut cx = craft_planes::Cx::<craft_planes::Shared>::new();
        let n = cx.input(0u32);
        cx.effect(move |cx| cx[n], move |cx, v| if v < 5000 { cx[n] = v + 1; });
        cx.set_round_limit(20);
        cx.defer_past_round_limit(defer);
        let panicked = catch_unwind(AssertUnwindSafe(|| cx.flush_in(&pool))).is_err();
        assert_eq!((panicked, cx[n], cx.take_deferred()), (!defer, 20, defer));
        if defer { cx.flush_in(&pool); assert_eq!(cx[n], 40); }
    }
    // A panic: the others are delivered, the context works on.
    let mut cx = craft_planes::Cx::<craft_planes::Shared>::new();
    let n = cx.input(0u32);
    let log = Arc::new(Mutex::new(Vec::new()));
    for i in 0..200u32 {
        let log = log.clone();
        let d = cx.derive(move |cx| { let v = cx[n]; assert!(!(v == 1 && i % 50 == 7), "cell {i}"); v });
        cx.effect(move |cx| cx[d], move |_, v| log.lock().unwrap().push((i, v)));
    }
    // One no effect reads: `flush` never runs it.
    cx.derive(move |cx| assert!(cx[n] != 1));
    cx.flush_in(&pool);
    log.lock().unwrap().clear();
    cx[n] = 1;
    assert!(catch_unwind(AssertUnwindSafe(|| cx.flush_in(&pool))).is_err());
    assert_eq!(log.lock().unwrap().drain(..).collect::<Vec<_>>(), (0..200).filter(|i| i % 50 != 7).map(|i| (i, 1)).collect::<Vec<_>>());
    cx[n] = 2;
    cx.flush_in(&pool);
    assert_eq!(log.lock().unwrap().drain(..).collect::<Vec<_>>(), (0..200).map(|i| (i, 2)).collect::<Vec<_>>());
    cx.transaction(|cx| cx[n] = 3);
    assert_eq!(log.lock().unwrap().len(), 200);
}

/// `flush_in` computes what the effects read, and no more: a cell nobody
/// reads is left as it is, as `flush` leaves it.
#[test]
fn flush_in_computes_only_what_effects_read() {
    craft_planes::__always_on_threads();
    use std::sync::atomic::{AtomicU32, Ordering};
    let mut cx = Cx::<Shared>::new();
    let cx = &mut cx;
    {
        let ran = Arc::new([AtomicU32::new(0), AtomicU32::new(0)]);
        let a = cx.input(1u64);
        let which = cx.input(0usize);
        let n = 3000;
        let make = |cx: &mut Cx<Shared>, side: usize| (0..n).map(|i| {
            let r = ran.clone();
            let below = cx.derive(move |cx| { r[side].fetch_add(1, Ordering::Relaxed); cx[a] + i });
            cx.derive(move |cx| cx[below] * 2)
        }).collect::<Vec<_>>();
        let cells = Arc::new([make(cx, 0), make(cx, 1)]);
        let total = Arc::new(AtomicU32::new(0));
        let (read, t) = (cells.clone(), total.clone());
        cx.effect(move |cx| read[cx[which]].iter().map(|&c| cx[c]).sum::<u64>(), move |_, v| t.store(v as u32, Ordering::Relaxed));
        let sum = |a: u64| ((0..n).map(|i| (a + i) * 2).sum::<u64>()) as u32;
        let count = || [ran[0].swap(0, Ordering::Relaxed), ran[1].swap(0, Ordering::Relaxed)];
        let pool = craft_planes::Pool::new(3);
        cx.flush_in(&pool);
        assert_eq!((total.load(Ordering::Relaxed), count()), (sum(1), [n as u32, 0]));
        cx[a] = 2;
        cx.flush_in(&pool);
        assert_eq!((total.load(Ordering::Relaxed), count()), (sum(2), [n as u32, 0]));
        // It reads the others now: theirs are computed, once.
        cx.transaction(|cx| cx[which] = 1);
        cx.flush_in(&pool);
        assert_eq!((total.load(Ordering::Relaxed), count()), (sum(2), [0, n as u32]));
        // `settle` computes all.
        cx[a] = 3;
        cx.settle_in(&pool);
        assert_eq!(count(), [n as u32, n as u32]);
    }
}
