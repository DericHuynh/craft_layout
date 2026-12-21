//! The prototype against craft_reactive: the same random graphs (inputs,
//! derived cells with dynamic dependencies, effects, a collection with a
//! mapped sum and key reads, a family) and the same random writes give the
//! same values, and every effect the same deliveries.

use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use std::cell::RefCell;
use std::rc::Rc;

/// A derived cell's rule as data: if `sel` is even read `a`, else `b`; plus
/// the `extra` cells.
#[derive(Clone)]
struct Rule { sel: usize, a: usize, b: usize, extra: Vec<usize> }

/// What the random program does.
#[derive(Clone)]
enum Op {
    Write(usize, u64),
    Insert(u32, u64),
    Bump(u32),
    Remove(u32),
    Begin,
    End,
}

struct Program {
    inputs: Vec<u64>,
    rules: Vec<Rule>,
    effects: Vec<usize>,
    keys: Vec<(u32, u64)>,
    reads: Vec<u32>,
    family_keys: Vec<u32>,
    ops: Vec<Op>,
}

fn program(seed: u64) -> Program {
    let mut rng = StdRng::seed_from_u64(seed);
    let inputs: Vec<u64> = (0..rng.random_range(2..8)).map(|_| rng.random_range(0..6)).collect();
    let mut cells = inputs.len();
    let rules: Vec<Rule> = (0..rng.random_range(1..12)).map(|_| {
        let r = Rule { sel: rng.random_range(0..cells), a: rng.random_range(0..cells), b: rng.random_range(0..cells), extra: (0..rng.random_range(0..3)).map(|_| rng.random_range(0..cells)).collect() };
        cells += 1;
        r
    }).collect();
    let effects = (0..rng.random_range(0..6)).map(|_| rng.random_range(0..cells)).collect();
    let keys = (0..rng.random_range(0..10)).map(|_| (rng.random_range(0..12), rng.random_range(0..9))).collect();
    let reads = (0..rng.random_range(0..4)).map(|_| rng.random_range(0..12)).collect();
    let family_keys = (0..rng.random_range(0..5)).map(|_| rng.random_range(0..8)).collect();
    let mut depth = 0;
    let mut ops: Vec<Op> = (0..rng.random_range(1..40)).map(|_| match rng.random_range(0..10) {
        0..=4 => Op::Write(rng.random_range(0..inputs.len()), rng.random_range(0..6)),
        5 => Op::Insert(rng.random_range(0..12), rng.random_range(0..9)),
        6 => Op::Bump(rng.random_range(0..12)),
        9 => Op::Remove(rng.random_range(0..12)),
        7 if depth == 0 => { depth += 1; Op::Begin }
        8 if depth > 0 => { depth -= 1; Op::End }
        _ => Op::Write(0, rng.random_range(0..6)),
    }).collect();
    if depth > 0 { ops.push(Op::End); }
    Program { inputs, rules, effects, keys, reads, family_keys, ops }
}

/// Everything observed after each step.
#[derive(Debug, PartialEq, Clone)]
struct Seen { cells: Vec<u64>, sum: u64, sinks: (usize, Option<(u32, u64)>, Vec<(u32, u64)>, bool, Option<(u32, u64)>), reads: Vec<Option<u64>>, family: Vec<u64>, effects: Vec<(u64, u64)>, order: Vec<usize> }

fn value(rule: &Rule, read: &dyn Fn(usize) -> u64) -> u64 {
    let base = if read(rule.sel) % 2 == 0 { read(rule.a) } else { read(rule.b) };
    rule.extra.iter().fold(base, |acc, &c| acc.wrapping_mul(3).wrapping_add(read(c))) % 1000
}

fn run_craft(p: &Program) -> Vec<Seen> {
    use craft_reactive::{root, Chain, Derived, Input};
    #[derive(Clone, Copy)]
    enum H<'s> { I(&'s Input<'s, u64>), D(&'s Derived<'s, u64>) }
    let log = Rc::new(RefCell::new(vec![(0u64, 0u64); p.effects.len()]));
    let order = Rc::new(RefCell::new(Vec::<usize>::new()));
    root(|cx| {
        let mut cells: Vec<H> = p.inputs.iter().map(|&v| H::I(cx.input(v))).collect();
        for rule in &p.rules {
            let rule = rule.clone();
            let seen = cells.clone();
            let d = cx.derive(move |cx| value(&rule, &|c| match seen[c] { H::I(h) => cx[h], H::D(h) => cx[h] }));
            cells.push(H::D(d));
        }
        for (k, &c) in p.effects.iter().enumerate() {
            let h = cells[c];
            let (log, order) = (log.clone(), order.clone());
            // Two closure types, alternating: two families made interleaved,
            // delivered in creation order all the same.
            if k % 2 == 0 {
                cx.effect(move |cx| match h { H::I(h) => cx[h], H::D(h) => cx[h] }, move |_, v| { let mut l = log.borrow_mut(); l[k].0 += 1; l[k].1 = v; order.borrow_mut().push(k); });
            } else {
                cx.effect(move |cx| match h { H::I(h) => cx[h] + 0, H::D(h) => cx[h] + 0 }, move |_, v| { let mut l = log.borrow_mut(); l[k].0 += 1; l[k].1 = v; order.borrow_mut().push(k); });
            }
        }
        let factor = match cells[0] { H::I(h) => h, _ => unreachable!() };
        let items = cx.keyed::<u32, u64>();
        for &(k, v) in &p.keys { cx.insert(items, k, v); }
        let sum = items.incremental().map(move |cx, &k, &v| v * cx[factor] + k as u64).sum(cx);
        let even = items.incremental().filter(move |cx, _, &v| (v + cx[factor]) % 2 == 0).count(cx);
        let max = items.incremental().map(move |cx, _, &v| v % (cx[factor] + 2)).max(cx);
        let low = items.incremental().sort_by_key(move |cx, &k, &v| (v + cx[factor]) % 5 + k as u64 % 2).take(3).collect(cx);
        let any = items.incremental().any(cx, move |cx, _, &v| v == cx[factor]);
        let last = items.incremental().filter(|_, &k, _| k % 3 != 0).last(cx);
        let reads: Vec<_> = p.reads.iter().map(|&k| cx.derive(move |cx| cx.get(items, &k).copied())).collect();
        let shared = match cells[1] { H::I(h) => h, _ => unreachable!() };
        let family = cx.family(move |cx, &k: &u32| cx[shared] * 10 + k as u64);
        cx.flush();
        macro_rules! observe { ($cx:expr, $cells:expr) => {{
            $cx.flush();
            Seen {
                cells: $cells.iter().map(|h| match *h { H::I(h) => $cx[h], H::D(h) => $cx[h] }).collect(),
                sum: $cx[sum],
                sinks: ($cx[even], $cx[max], $cx[low].clone(), $cx[any], $cx[last]),
                reads: reads.iter().map(|&r| $cx[r]).collect(),
                family: p.family_keys.iter().map(|k| *$cx.at(family, k)).collect(),
                effects: log.borrow().clone(),
                order: core::mem::take(&mut *order.borrow_mut()),
            }
        }}}
        let mut seen = vec![observe!(cx, &cells)];
        let mut depth = 0;
        for op in &p.ops {
            match *op {
                Op::Write(i, v) => { if let H::I(h) = cells[i] { cx[h] = v; } }
                Op::Insert(k, v) => { cx.insert(items, k, v); }
                Op::Bump(k) => { if let Some(v) = cx.get_mut(items, &k) { *v += 1; } }
                Op::Remove(k) => { cx.remove(items, &k); }
                Op::Begin => { depth += 1; }
                Op::End => { depth -= 1; }
            }
            if depth == 0 { seen.push(observe!(cx, &cells)); }
        }
        seen
    })
}

fn run_planes(p: &Program) -> Vec<Seen> {
    use craft_planes::{root, Derived, Input};
    #[derive(Clone, Copy)]
    enum H { I(Input<u64>), D(Derived<u64>) }
    let log = Rc::new(RefCell::new(vec![(0u64, 0u64); p.effects.len()]));
    let order = Rc::new(RefCell::new(Vec::<usize>::new()));
    root(|cx| {
        let mut cells: Vec<H> = p.inputs.iter().map(|&v| H::I(cx.input(v))).collect();
        for rule in &p.rules {
            let rule = rule.clone();
            let seen = cells.clone();
            let d = cx.derive(move |cx| value(&rule, &|c| match seen[c] { H::I(h) => cx[h], H::D(h) => cx[h] }));
            cells.push(H::D(d));
        }
        for (k, &c) in p.effects.iter().enumerate() {
            let h = cells[c];
            let (log, order) = (log.clone(), order.clone());
            // Two closure types, alternating: two families made interleaved,
            // delivered in creation order all the same.
            if k % 2 == 0 {
                cx.effect(move |cx| match h { H::I(h) => cx[h], H::D(h) => cx[h] }, move |_, v| { let mut l = log.borrow_mut(); l[k].0 += 1; l[k].1 = v; order.borrow_mut().push(k); });
            } else {
                cx.effect(move |cx| match h { H::I(h) => cx[h] + 0, H::D(h) => cx[h] + 0 }, move |_, v| { let mut l = log.borrow_mut(); l[k].0 += 1; l[k].1 = v; order.borrow_mut().push(k); });
            }
        }
        let factor = match cells[0] { H::I(h) => h, _ => unreachable!() };
        let items = cx.keyed::<u32, u64>();
        for &(k, v) in &p.keys { cx.insert(items, k, v); }
        let sum = items.incremental().map(move |cx, &k, &v| v * cx[factor] + k as u64).sum(cx);
        let even = items.incremental().filter(move |cx, _, &v| (v + cx[factor]) % 2 == 0).count(cx);
        let max = items.incremental().map(move |cx, _, &v| v % (cx[factor] + 2)).max(cx);
        let low = items.incremental().sort_by_key(move |cx, &k, &v| (v + cx[factor]) % 5 + k as u64 % 2).take(3).collect(cx);
        let any = items.incremental().any(cx, move |cx, _, &v| v == cx[factor]);
        let last = items.incremental().filter(|_, &k, _| k % 3 != 0).last(cx);
        let reads: Vec<_> = p.reads.iter().map(|&k| cx.derive(move |cx| cx.get(items, &k).copied())).collect();
        let shared = match cells[1] { H::I(h) => h, _ => unreachable!() };
        let family = cx.family(move |cx, &k: &u32| cx[shared] * 10 + k as u64);
        cx.flush();
        macro_rules! observe { ($cx:expr, $cells:expr) => {{
            $cx.flush();
            Seen {
                cells: $cells.iter().map(|h| match *h { H::I(h) => $cx[h], H::D(h) => $cx[h] }).collect(),
                sum: $cx[sum],
                sinks: ($cx[even], $cx[max], $cx[low].clone(), $cx[any], $cx[last]),
                reads: reads.iter().map(|&r| $cx[r]).collect(),
                family: p.family_keys.iter().map(|k| *$cx.at(family, k)).collect(),
                effects: log.borrow().clone(),
                order: core::mem::take(&mut *order.borrow_mut()),
            }
        }}}
        let mut seen = vec![observe!(cx, &cells)];
        let mut depth = 0;
        for op in &p.ops {
            match *op {
                Op::Write(i, v) => { if let H::I(h) = cells[i] { cx[h] = v; } }
                Op::Insert(k, v) => { cx.insert(items, k, v); }
                Op::Bump(k) => { if let Some(v) = cx.get_mut(items, &k) { *v += 1; } }
                Op::Remove(k) => { cx.remove(items, &k); }
                Op::Begin => { depth += 1; }
                Op::End => { depth -= 1; }
            }
            if depth == 0 { seen.push(observe!(cx, &cells)); }
        }
        seen
    })
}

#[test]
fn the_prototype_agrees_with_craft_reactive() {
    let seeds = std::env::var("SEEDS").ok().and_then(|s| s.parse().ok()).unwrap_or(3000u64);
    for seed in 0..seeds {
        let p = program(seed);
        if std::env::var("TRACE").is_ok() { eprintln!("seed {seed}"); }
        let (theirs, ours) = (run_craft(&p), run_planes(&p));
        for (step, (a, b)) in theirs.iter().zip(&ours).enumerate() {
            assert_eq!(b, a, "seed {seed}, observation {step}: ours (left) against craft_reactive (right)");
        }
    }
}

#[test]
#[ignore]
fn show() {
    let seed: u64 = std::env::var("SEED").unwrap().parse().unwrap();
    let p = program(seed);
    println!("inputs {:?}", p.inputs);
    for (k, r) in p.rules.iter().enumerate() { println!("cell {}: sel {} a {} b {} extra {:?}", p.inputs.len() + k, r.sel, r.a, r.b, r.extra); }
    println!("effects on {:?}\nkeys {:?}", p.effects, p.keys);
    let (a, b) = (run_craft(&p), run_planes(&p));
    let mut at = 0;
    println!("obs 0: craft {:?}\n       ours  {:?}", a[0].effects, b[0].effects);
    let mut depth = 0;
    for op in &p.ops {
        let name = match op { Op::Write(i, v) => format!("write {i}={v}"), Op::Insert(k, v) => format!("insert {k}={v}"), Op::Bump(k) => format!("bump {k}"), Op::Remove(k) => format!("remove {k}"), Op::Begin => "begin".into(), Op::End => "end".into() };
        match op { Op::Begin => depth += 1, Op::End => depth -= 1, _ => {} }
        if depth == 0 { at += 1; println!("{name}\nobs {at}: craft {:?} {:?} sum {}\n        ours  {:?} {:?} sum {}", a[at].cells, a[at].effects, a[at].sum, b[at].cells, b[at].effects, b[at].sum); } else { println!("{name}"); }
    }
}

#[test]
#[should_panic(expected = "cycle")]
fn a_rule_reading_itself_stops() {
    craft_planes::root(|cx| {
        let slot = std::rc::Rc::new(std::cell::Cell::new(None::<craft_planes::Derived<u64>>));
        let me = slot.clone();
        let d = cx.derive(move |cx| me.get().map_or(0, |d| cx[d] + 1));
        slot.set(Some(d));
        std::hint::black_box(cx[d]);
    });
}
