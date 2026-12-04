//! Randomized checks of the real engine against from-scratch references,
//! for what the Verus models leave out: the Rust scheduler itself (the
//! subscriber index, cursor tracking, dynamic reads), aspects, effect
//! delivery, panics in rules, and cycles.
//!
//! Each test checks the contract on the engine, not a model:
//! - consistent: every read equals a from-scratch evaluation;
//! - minimal: every run of a rule is justified: its first run, or a cell it
//!   read last time has been written, or recomputed to a different value,
//!   since (tracked here with our own version counters);
//! - effects: `apply` runs at most once per transaction, and after each
//!   transaction holds the from-scratch value.

use craft_reactive::{model, root, Cx, Derived, Input};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::panic::{catch_unwind, AssertUnwindSafe};

/// A small deterministic generator.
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

/// A rule that reads cells dynamically: `sel`, then `a` if it was even, or
/// `b` and `c` if odd, and combines them. It panics when its result is a
/// multiple of `panic_on` (if set), to exercise recovery.
#[derive(Clone, Copy, Debug)]
struct Prog { sel: usize, a: usize, b: usize, c: usize, op: u8, panic_on: Option<i64> }

impl Prog {
    fn random(rng: &mut Rng, below: usize, panics: bool) -> Prog {
        let mut pick = || rng.below(below as u64) as usize;
        let (sel, a, b, c) = (pick(), pick(), pick(), pick());
        let op = rng.below(3) as u8;
        let panic_on = if panics && rng.chance(15) { Some(7 + rng.below(5) as i64) } else { None };
        Prog { sel, a, b, c, op, panic_on }
    }

    /// Runs the rule with `read`; `None` if it panics.
    fn eval(&self, mut read: impl FnMut(usize) -> Option<i64>) -> Option<i64> {
        let s = read(self.sel)?;
        let v = if s.rem_euclid(2) == 0 { read(self.a)?.wrapping_add(1) } else {
            let (x, y) = (read(self.b)?, read(self.c)?);
            match self.op { 0 => x.wrapping_add(y), 1 => x.wrapping_mul(y) % 1000, _ => x.max(y) }
        };
        let v = v.rem_euclid(97);
        if let Some(k) = self.panic_on && v != 0 && v % k == 0 { return None; }
        Some(v)
    }
}

/// From-scratch evaluation of cell `i`: inputs as given, rules recursively.
fn reference(inputs: &[i64], progs: &[Prog], i: usize) -> Option<i64> {
    if i < inputs.len() { return Some(inputs[i]); }
    progs[i - inputs.len()].eval(|j| reference(inputs, progs, j))
}

#[derive(Clone, Copy)]
enum Handle<'s> { In(&'s Input<'s, i64>), Der(&'s Derived<'s, i64>) }

fn get<'s>(cx: &Cx<'s, '_>, h: Handle<'s>) -> i64 {
    match h { Handle::In(i) => cx[i], Handle::Der(d) => cx[d] }
}

/// Instrumentation shared by the rules: versions as the contract defines
/// them, and what each rule read last time.
#[derive(Default)]
struct Log {
    /// Per cell: bumped on every write of an input, and when a rule's run
    /// gives a value different from its previous one.
    version: RefCell<Vec<u64>>,
    /// Per derived cell: its last value and the versions it read.
    last: RefCell<BTreeMap<usize, (i64, Vec<(usize, u64)>)>>,
    runs: Cell<u64>,
    unjustified: RefCell<Vec<String>>,
}

impl Log {
    /// At the start of a run of `cell`: a run must be justified.
    fn start(&self, cell: usize) {
        self.runs.set(self.runs.get() + 1);
        if let Some((_, seen)) = self.last.borrow().get(&cell) {
            let version = self.version.borrow();
            if seen.iter().all(|&(c, v)| version[c] == v) {
                self.unjustified.borrow_mut().push(format!("cell {cell} re-ran though nothing it read moved: {seen:?}"));
            }
        }
    }

    /// At the end of a successful run: record what it read and its value.
    fn end(&self, cell: usize, value: i64, read: Vec<usize>) {
        let mut version = self.version.borrow_mut();
        let previous = self.last.borrow().get(&cell).map(|l| l.0);
        if previous.is_some_and(|p| p != value) { version[cell] += 1; }
        let seen = read.iter().map(|&c| (c, version[c])).collect();
        self.last.borrow_mut().insert(cell, (value, seen));
    }
}

/// Builds a random graph of `n_in` inputs and `n_der` dynamic rules.
fn build<'s>(cx: &mut Cx<'s, '_>, rng: &mut Rng, log: &'s Log, values: &[i64], n_der: usize, panics: bool) -> (Vec<Handle<'s>>, Vec<Prog>) {
    let n_in = values.len();
    log.version.borrow_mut().resize(n_in + n_der, 0);
    let mut cells: Vec<Handle<'s>> = values.iter().map(|&v| Handle::In(cx.input(v))).collect();
    let mut progs = Vec::new();
    for j in 0..n_der {
        let id = n_in + j;
        let prog = Prog::random(rng, id, panics);
        progs.push(prog);
        let earlier = cells.clone();
        let d = cx.derive(move |cx| {
            log.start(id);
            let mut read = Vec::new();
            let v = prog.eval(|c| { read.push(c); Some(get(cx, earlier[c])) });
            match v {
                Some(v) => { log.end(id, v, read); v }
                None => panic!("rule {id} refuses its value"),
            }
        });
        cells.push(Handle::Der(d));
    }
    (cells, progs)
}

/// Writes, reads, `set`s and transactions in random order; every read is
/// compared with the reference, and every run checked for a cause.
#[test]
fn dynamic_graphs_are_consistent_and_minimal() {
    for seed in 0..seeds(150, 3) {
        let mut rng = Rng(0x9e3779b97f4a7c15 ^ (seed + 1).wrapping_mul(0x2545f4914f6cdd1d));
        let n_in = 2 + rng.below(4) as usize;
        let n_der = 3 + rng.below(if cfg!(miri) { 5 } else { 25 }) as usize;
        let mut values: Vec<i64> = (0..n_in).map(|_| rng.below(20) as i64).collect();
        let log = Log::default();
        root(|cx| {
            // Built without panics here (a creation run must not panic).
            let (cells, progs) = build(cx, &mut rng, &log, &values, n_der, false);
            for _ in 0..scale(200, 25) {
                match rng.below(5) {
                    0 | 1 => {
                        let i = rng.below(n_in as u64) as usize;
                        let v = rng.below(20) as i64;
                        let Handle::In(h) = cells[i] else { unreachable!() };
                        cx[h] = v;
                        values[i] = v;
                        log.version.borrow_mut()[i] += 1;
                    }
                    2 => {
                        // `set` skips an equal value: no version bump then.
                        let i = rng.below(n_in as u64) as usize;
                        let v = if rng.chance(50) { values[i] } else { rng.below(20) as i64 };
                        let Handle::In(h) = cells[i] else { unreachable!() };
                        if v != values[i] { log.version.borrow_mut()[i] += 1; }
                        cx.set(h, v);
                        values[i] = v;
                    }
                    3 => {
                        // Several writes in one transaction.
                        cx.transaction(|cx| for _ in 0..1 + rng.below(3) {
                            let i = rng.below(n_in as u64) as usize;
                            let v = rng.below(20) as i64;
                            let Handle::In(h) = cells[i] else { unreachable!() };
                            cx[h] = v;
                            values[i] = v;
                            log.version.borrow_mut()[i] += 1;
                        });
                    }
                    _ => {
                        for _ in 0..1 + rng.below(4) {
                            let i = rng.below(cells.len() as u64) as usize;
                            let got = get(cx, cells[i]);
                            assert_eq!(Some(got), reference(&values, &progs, i), "seed {seed}: cell {i}");
                        }
                    }
                }
            }
            // Finally every cell.
            for i in 0..cells.len() { assert_eq!(Some(get(cx, cells[i])), reference(&values, &progs, i), "seed {seed}: cell {i}"); }
        });
        let unjustified = log.unjustified.borrow();
        assert!(unjustified.is_empty(), "seed {seed}: {unjustified:?}");
    }
}

/// Rules that panic for some values: a read panics exactly when the
/// reference does, and the graph stays consistent and minimal afterwards.
#[test]
fn panicking_rules_recover() {
    for seed in 0..seeds(100, 2) {
        let mut rng = Rng(0x51afd7ed558ccd ^ (seed + 7).wrapping_mul(0x9e3779b97f4a7c15));
        let n_in = 3;
        let mut values: Vec<i64> = (0..n_in).map(|_| 1 + rng.below(3) as i64 * 2).collect();
        let log = Log::default();
        root(|cx| {
            // Panicking rules, created over values where none panics yet:
            // build first with panics, and retry the creation values until
            // the reference does not panic anywhere.
            let n_der = 3 + rng.below(if cfg!(miri) { 4 } else { 12 }) as usize;
            let mut progs: Vec<Prog> = Vec::new();
            let mut cells: Vec<Handle> = values.iter().map(|&v| Handle::In(cx.input(v))).collect();
            log.version.borrow_mut().resize(n_in + n_der, 0);
            for j in 0..n_der {
                let id = n_in + j;
                let prog = loop {
                    let p = Prog::random(&mut rng, id, true);
                    let mut all = progs.clone();
                    all.push(p);
                    if reference(&values, &all, id).is_some() { break p; }
                };
                progs.push(prog);
                let earlier = cells.clone();
                let log = &log;
                let d = cx.derive(move |cx| {
                    log.start(id);
                    let mut read = Vec::new();
                    match prog.eval(|c| { read.push(c); Some(get(cx, earlier[c])) }) {
                        Some(v) => { log.end(id, v, read); v }
                        None => panic!("rule {id} refuses its value"),
                    }
                });
                cells.push(Handle::Der(d));
            }
            for _ in 0..scale(200, 20) {
                if rng.chance(50) {
                    let i = rng.below(n_in as u64) as usize;
                    let v = rng.below(30) as i64;
                    let Handle::In(h) = cells[i] else { unreachable!() };
                    cx[h] = v;
                    values[i] = v;
                    log.version.borrow_mut()[i] += 1;
                } else {
                    let i = rng.below(cells.len() as u64) as usize;
                    let got = catch_unwind(AssertUnwindSafe(|| get(cx, cells[i]))).ok();
                    assert_eq!(got, reference(&values, &progs, i), "seed {seed}: cell {i} with inputs {values:?}");
                }
            }
        });
        assert!(log.unjustified.borrow().is_empty(), "seed {seed}: {:?}", log.unjustified.borrow());
    }
}

/// Effects over random graphs: `apply` runs at most once per transaction,
/// and after every transaction each effect holds the from-scratch value.
#[test]
fn effects_apply_once_per_transaction_with_consistent_values() {
    for seed in 0..seeds(120, 2) {
        let mut rng = Rng(0xabcdef12345 ^ (seed + 3).wrapping_mul(0x2545f4914f6cdd1d));
        let n_in = 2 + rng.below(3) as usize;
        let mut values: Vec<i64> = (0..n_in).map(|_| rng.below(20) as i64).collect();
        let log = Log::default();
        let applied: RefCell<Vec<(usize, u64, i64)>> = RefCell::new(Vec::new());
        let tx = Cell::new(0u64);
        root(|cx| {
            let n_der = 2 + rng.below(if cfg!(miri) { 4 } else { 15 }) as usize;
            let (cells, progs) = build(cx, &mut rng, &log, &values, n_der, false);
            let n_fx = 1 + rng.below(4) as usize;
            let watched: Vec<usize> = (0..n_fx).map(|_| rng.below(cells.len() as u64) as usize).collect();
            for (e, &i) in watched.iter().enumerate() {
                let (applied, tx, h) = (&applied, &tx, cells[i]);
                cx.effect(move |cx| get(cx, h), move |_, v| applied.borrow_mut().push((e, tx.get(), v)));
            }
            for _ in 0..scale(150, 15) {
                tx.set(tx.get() + 1);
                cx.transaction(|cx| for _ in 0..rng.below(4) {
                    let i = rng.below(n_in as u64) as usize;
                    let v = rng.below(20) as i64;
                    let Handle::In(h) = cells[i] else { unreachable!() };
                    cx[h] = v;
                    values[i] = v;
                    log.version.borrow_mut()[i] += 1;
                });
                let applied = applied.borrow();
                for (e, &i) in watched.iter().enumerate() {
                    let this_tx = applied.iter().filter(|&&(a, t, _)| a == e && t == tx.get()).count();
                    assert!(this_tx <= 1, "seed {seed}: effect {e} applied {this_tx} times in one transaction");
                    let last = applied.iter().rev().find(|&&(a, _, _)| a == e).map(|a| a.2);
                    assert_eq!(last, reference(&values, &progs, i), "seed {seed}: effect {e} on cell {i}");
                }
            }
        });
        assert!(log.unjustified.borrow().is_empty(), "seed {seed}");
    }
}

model! {
    #[derive(PartialEq, Clone, Debug)]
    pub struct Rec: RecCells { pub a: i64, pub b: i64, pub c: i64 }
}

/// Aspects: rules read random fields of models; a field write re-runs only
/// readers of that field; a whole-value write, readers of any field.
#[test]
fn field_reads_are_consistent_and_minimal() {
    for seed in 0..seeds(150, 3) {
        let mut rng = Rng(0x7f4a7c159e3779b9 ^ (seed + 11).wrapping_mul(0x9e3779b97f4a7c15));
        let n_models = 1 + rng.below(3) as usize;
        let mut model_values: Vec<[i64; 3]> = (0..n_models).map(|_| [rng.below(9) as i64, rng.below(9) as i64, rng.below(9) as i64]).collect();
        // Field versions: per model, per field.
        let versions: RefCell<Vec<[u64; 3]>> = RefCell::new(vec![[0; 3]; n_models]);
        let unjustified: RefCell<Vec<String>> = RefCell::new(Vec::new());
        root(|cx| {
            let models: Vec<_> = model_values.iter().map(|v| cx.model(Rec { a: v[0], b: v[1], c: v[2] })).collect();
            let n_readers = 2 + rng.below(8) as usize;
            let mut readers = Vec::new();
            let mut wanted: Vec<Vec<(usize, usize)>> = Vec::new();
            for r in 0..n_readers {
                let reads: Vec<(usize, usize)> = (0..1 + rng.below(3)).map(|_| (rng.below(n_models as u64) as usize, rng.below(3) as usize)).collect();
                wanted.push(reads.clone());
                let (models, versions, unjustified) = (models.clone(), &versions, &unjustified);
                let last: RefCell<Option<Vec<u64>>> = RefCell::new(None);
                readers.push(cx.derive(move |cx| {
                    let now: Vec<u64> = reads.iter().map(|&(m, f)| versions.borrow()[m][f]).collect();
                    if last.borrow().as_ref().is_some_and(|l| *l == now) {
                        unjustified.borrow_mut().push(format!("reader {r} re-ran with its fields unchanged"));
                    }
                    *last.borrow_mut() = Some(now);
                    reads.iter().map(|&(m, f)| match f { 0 => cx[models[m].a], 1 => cx[models[m].b], _ => cx[models[m].c] }).sum::<i64>()
                }));
            }
            for _ in 0..scale(200, 25) {
                let m = rng.below(n_models as u64) as usize;
                match rng.below(4) {
                    0 => {
                        let f = rng.below(3) as usize;
                        let v = rng.below(9) as i64;
                        match f { 0 => cx[models[m].a] = v, 1 => cx[models[m].b] = v, _ => cx[models[m].c] = v }
                        model_values[m][f] = v;
                        versions.borrow_mut()[m][f] += 1;
                    }
                    1 => {
                        // A whole-value write counts for every field.
                        let v = [rng.below(9) as i64, rng.below(9) as i64, rng.below(9) as i64];
                        cx[models[m]] = Rec { a: v[0], b: v[1], c: v[2] };
                        model_values[m] = v;
                        for f in 0..3 { versions.borrow_mut()[m][f] += 1; }
                    }
                    _ => {
                        let r = rng.below(n_readers as u64) as usize;
                        let want: i64 = wanted[r].iter().map(|&(m, f)| model_values[m][f]).sum();
                        assert_eq!(cx[readers[r]], want, "seed {seed}: reader {r}");
                    }
                }
            }
        });
        assert!(unjustified.borrow().is_empty(), "seed {seed}: {:?}", unjustified.borrow());
    }
}

model! {
    #[derive(PartialEq, Clone, Debug)]
    pub struct Pair: PairCells { pub x: i64, pub y: i64 }
}

model! {
    #[derive(PartialEq, Clone, Debug)]
    pub struct Nest: NestCells { pub a: i64, #[model] pub p: Pair, pub b: i64, #[model] pub q: Pair }
}

/// Nested models: leaves are a, p.x, p.y, b, q.x, q.y. Readers read leaves
/// or a nested model whole; writes go to a leaf, a nested model whole, or
/// the whole. A reader runs again only when something it read was written
/// (a leaf, or a whole that contains it), and always reads the reference.
#[test]
fn nested_field_reads_are_consistent_and_minimal() {
    // What a read or write covers: leaf indices.
    const READS: [&[usize]; 8] = [&[0], &[1], &[2], &[3], &[4], &[5], &[1, 2], &[4, 5]];
    for seed in 0..seeds(150, 3) {
        let mut rng = Rng(0x94d049bb133111eb ^ (seed + 3).wrapping_mul(0x9e3779b97f4a7c15));
        let mut leaves = [0i64; 6];
        let versions: RefCell<[u64; 6]> = RefCell::new([0; 6]);
        let unjustified: RefCell<Vec<String>> = RefCell::new(Vec::new());
        root(|cx| {
            let m = cx.model(Nest { a: 0, p: Pair { x: 0, y: 0 }, b: 0, q: Pair { x: 0, y: 0 } });
            let n_readers = 2 + rng.below(8) as usize;
            let mut readers = Vec::new();
            let mut wanted = Vec::new();
            for r in 0..n_readers {
                let reads: Vec<usize> = (0..1 + rng.below(3)).map(|_| rng.below(READS.len() as u64) as usize).collect();
                wanted.push(reads.clone());
                let (versions, unjustified) = (&versions, &unjustified);
                let last: RefCell<Option<Vec<u64>>> = RefCell::new(None);
                readers.push(cx.derive(move |cx| {
                    let now: Vec<u64> = reads.iter().flat_map(|&k| READS[k].iter().map(|&l| versions.borrow()[l])).collect();
                    if last.borrow().as_ref().is_some_and(|l| *l == now) {
                        unjustified.borrow_mut().push(format!("reader {r} re-ran with what it read unchanged"));
                    }
                    *last.borrow_mut() = Some(now);
                    reads.iter().map(|&k| match k {
                        0 => cx[m.a], 1 => cx[m.p.x], 2 => cx[m.p.y], 3 => cx[m.b], 4 => cx[m.q.x], 5 => cx[m.q.y],
                        6 => { let p = &cx[m.p]; p.x + p.y }
                        _ => { let q = &cx[m.q]; q.x + q.y }
                    }).sum::<i64>()
                }));
            }
            for _ in 0..scale(200, 25) {
                let v = rng.below(9) as i64;
                let written: &[usize] = match rng.below(6) {
                    0 => { let l = rng.below(6) as usize; match l { 0 => cx[m.a] = v, 1 => cx[m.p.x] = v, 2 => cx[m.p.y] = v, 3 => cx[m.b] = v, 4 => cx[m.q.x] = v, _ => cx[m.q.y] = v } leaves[l] = v; &[[0], [1], [2], [3], [4], [5]][l] }
                    1 => { cx[m.p] = Pair { x: v, y: v + 1 }; leaves[1] = v; leaves[2] = v + 1; &[1, 2] }
                    2 => { cx[m.q].y = v; leaves[5] = v; &[4, 5] }
                    3 => { cx[m].b = v; leaves[3] = v; &[0, 1, 2, 3, 4, 5] }
                    _ => {
                        let r = rng.below(n_readers as u64) as usize;
                        let want: i64 = wanted[r].iter().flat_map(|&k| READS[k].iter().map(|&l| leaves[l])).sum();
                        assert_eq!(cx[readers[r]], want, "seed {seed}: reader {r}");
                        &[]
                    }
                };
                for &l in written { versions.borrow_mut()[l] += 1; }
            }
        });
        assert!(unjustified.borrow().is_empty(), "seed {seed}: {:?}", unjustified.borrow());
    }
}

/// Model entries of a collection: as `nested_field_reads_are_consistent_and_minimal`,
/// over three keys, with whole-entry writes and a key removed and inserted
/// again (every field of it changes).
#[test]
fn entry_field_reads_are_consistent_and_minimal() {
    const READS: [&[usize]; 8] = [&[0], &[1], &[2], &[3], &[4], &[5], &[1, 2], &[4, 5]];
    let fresh = |v: i64| Nest { a: v, p: Pair { x: v, y: v }, b: v, q: Pair { x: v, y: v } };
    for seed in 0..seeds(150, 3) {
        let mut rng = Rng(0xbf58476d1ce4e5b9 ^ (seed + 7).wrapping_mul(0x9e3779b97f4a7c15));
        let mut leaves = [[0i64; 6]; 3];
        let versions: RefCell<[[u64; 6]; 3]> = RefCell::new([[0; 6]; 3]);
        let unjustified: RefCell<Vec<String>> = RefCell::new(Vec::new());
        root(|cx| {
            let coll = cx.keyed::<u32, Nest>();
            for k in 0..3 { cx.insert(coll, k, fresh(0)); }
            let es: Vec<_> = (0..3u32).map(|k| cx.entry(coll, k)).collect();
            let n_readers = 2 + rng.below(8) as usize;
            let mut readers = Vec::new();
            let mut wanted = Vec::new();
            for r in 0..n_readers {
                let reads: Vec<(usize, usize)> = (0..1 + rng.below(3)).map(|_| (rng.below(3) as usize, rng.below(READS.len() as u64) as usize)).collect();
                wanted.push(reads.clone());
                let (versions, unjustified, es) = (&versions, &unjustified, es.clone());
                let last: RefCell<Option<Vec<u64>>> = RefCell::new(None);
                readers.push(cx.derive(move |cx| {
                    let now: Vec<u64> = reads.iter().flat_map(|&(e, k)| READS[k].iter().map(move |&l| versions.borrow()[e][l])).collect();
                    if last.borrow().as_ref().is_some_and(|l| *l == now) {
                        unjustified.borrow_mut().push(format!("reader {r} re-ran with what it read unchanged"));
                    }
                    *last.borrow_mut() = Some(now);
                    reads.iter().map(|&(e, k)| { let m = es[e]; match k {
                        0 => cx[m.a], 1 => cx[m.p.x], 2 => cx[m.p.y], 3 => cx[m.b], 4 => cx[m.q.x], 5 => cx[m.q.y],
                        6 => { let p = &cx[m.p]; p.x + p.y }
                        _ => { let q = &cx[m.q]; q.x + q.y }
                    }}).sum::<i64>()
                }));
            }
            for _ in 0..scale(200, 25) {
                let e = rng.below(3) as usize;
                let m = es[e];
                let v = rng.below(9) as i64;
                let written: Vec<usize> = match rng.below(6) {
                    0 => { let l = rng.below(6) as usize; match l { 0 => cx[m.a] = v, 1 => cx[m.p.x] = v, 2 => cx[m.p.y] = v, 3 => cx[m.b] = v, 4 => cx[m.q.x] = v, _ => cx[m.q.y] = v } leaves[e][l] = v; vec![l] }
                    1 => { cx[m.p] = Pair { x: v, y: v + 1 }; leaves[e][1] = v; leaves[e][2] = v + 1; vec![1, 2] }
                    2 => { cx[m].b = v; leaves[e][3] = v; (0..6).collect() }
                    3 => { cx.remove(coll, &(e as u32)); cx.insert(coll, e as u32, fresh(v)); leaves[e] = [v; 6]; (0..6).collect() }
                    _ => {
                        let r = rng.below(n_readers as u64) as usize;
                        let want: i64 = wanted[r].iter().flat_map(|&(e, k)| READS[k].iter().map(move |&l| (e, l))).map(|(e, l)| leaves[e][l]).sum();
                        assert_eq!(cx[readers[r]], want, "seed {seed}: reader {r}");
                        vec![]
                    }
                };
                for l in written { versions.borrow_mut()[e][l] += 1; }
            }
        });
        assert!(unjustified.borrow().is_empty(), "seed {seed}: {:?}", unjustified.borrow());
    }
}

/// Cycles through a recursive family: a read panics exactly when the
/// reference finds a cycle, never hangs, and the graph stays usable.
#[test]
fn cycles_panic_and_the_graph_stays_usable() {
    for seed in 0..seeds(150, 3) {
        let mut rng = Rng(0x2545f4914f6cdd1d ^ (seed + 5).wrapping_mul(0x51afd7ed558ccd));
        let n = 2 + rng.below(10) as usize;
        // Key k reads `next[k]` (if any) plus its own base.
        let mut next: Vec<Option<usize>> = (0..n).map(|_| if rng.chance(70) { Some(rng.below(n as u64) as usize) } else { None }).collect();
        let base: Vec<i64> = (0..n).map(|_| rng.below(10) as i64).collect();
        let reference = |next: &[Option<usize>], k: usize| -> Option<i64> {
            let (mut seen, mut at, mut sum) = (vec![false; n], k, 0);
            loop {
                if seen[at] { return None; }
                seen[at] = true;
                sum += base[at];
                match next[at] { Some(j) => at = j, None => return Some(sum) }
            }
        };
        root(|cx| {
            let links = cx.keyed::<usize, Option<usize>>();
            for (k, &l) in next.iter().enumerate() { cx.insert(links, k, l); }
            let base_ref = &base;
            let sums = cx.recursive_family(move |cx, this, &k: &usize| -> Option<i64> {
                match cx.get(links, &k).copied().flatten() { Some(j) => cx.at(this, &j).map(|s| s + base_ref[k]), None => Some(base_ref[k]) }
            });
            for _ in 0..scale(60, 10) {
                if rng.chance(30) {
                    let k = rng.below(n as u64) as usize;
                    let l = if rng.chance(60) { Some(rng.below(n as u64) as usize) } else { None };
                    cx.insert(links, k, l);
                    next[k] = l;
                } else {
                    let k = rng.below(n as u64) as usize;
                    let got = catch_unwind(AssertUnwindSafe(|| *cx.at(sums, &k))).ok().flatten();
                    assert_eq!(got, reference(&next, k), "seed {seed}: key {k}, links {next:?}");
                }
            }
        });
    }
}

/// Writable derives: a write holds until a source moves; then the rule's
/// value replaces it. Checked against a reference that tracks both.
#[test]
fn writable_derives_hold_writes_until_a_source_moves() {
    for seed in 0..seeds(150, 3) {
        let mut rng = Rng(0x1f2e3d4c ^ (seed + 1).wrapping_mul(0x9e3779b97f4a7c15));
        root(|cx| {
            let a = cx.input(rng.below(10) as i64);
            let b = cx.input(rng.below(10) as i64);
            let w = cx.writable(move |cx| cx[a] * 10 + cx[b]);
            let reader = cx.derive(move |cx| cx[w] + 1);
            let (mut av, mut bv) = (cx[a], cx[b]);
            let mut written: Option<i64> = None;
            for step in 0..scale(200, 25) {
                match rng.below(5) {
                    0 => { av = rng.below(10) as i64; cx[a] = av; written = None; }
                    1 => { bv = rng.below(10) as i64; cx[b] = bv; written = None; }
                    2 => { let v = rng.below(500) as i64; cx[w] = v; written = Some(v); }
                    3 => {
                        // An equal `set` on a source is not a change: the write holds.
                        cx.set(a, av);
                    }
                    _ => {}
                }
                let want = written.unwrap_or(av * 10 + bv);
                assert_eq!((cx[w], cx[reader]), (want, want + 1), "seed {seed} step {step}");
            }
        });
    }
}

/// Effects that write inputs: each round's writes start the next, and the
/// transaction ends at the fixpoint, which a reference computes.
#[test]
fn effect_feedback_settles_to_the_fixpoint() {
    for seed in 0..seeds(150, 3) {
        let mut rng = Rng(0x77aa55cc ^ (seed + 1).wrapping_mul(0x2545f4914f6cdd1d));
        let n = 2 + rng.below(5) as usize;
        // Stage i+1 is written by an effect over stage i: stage[i+1] = f(stage[i]).
        let mul: Vec<i64> = (0..n).map(|_| 1 + rng.below(3) as i64).collect();
        root(|cx| {
            let stages: Vec<_> = (0..n).map(|_| cx.input(0i64)).collect();
            for i in 0..n - 1 {
                let (from, to, m) = (stages[i], stages[i + 1], mul[i]);
                cx.effect(move |cx| cx[from], move |cx, v| cx.set(to, (v * m + 1) % 1000));
            }
            for step in 0..scale(80, 10) {
                let v = rng.below(50) as i64;
                cx.transaction(|cx| cx[stages[0]] = v);
                let mut want = v;
                for i in 0..n {
                    assert_eq!(cx[stages[i]], want, "seed {seed} step {step}: stage {i}");
                    want = (want * mul[i] + 1) % 1000;
                }
                assert!(cx.take_diagnostics().is_empty());
            }
        });
    }
}
