//! The engine against a plain evaluator that starts over every time.

use craft_sheet::{Fault, Formula, Ref, Sheet, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

fn at(name: &str) -> Ref {
    Ref::parse(name).unwrap()
}

fn sheet(cells: &[(&str, &str)]) -> Sheet {
    let mut s = Sheet::new();
    s.load(cells.iter().map(|(r, t)| (at(r), Formula::parse(t).map(Arc::new))).collect());
    s
}

fn num(s: &Sheet, name: &str) -> f64 {
    match s.value(at(name)) {
        Value::Number(n) => n,
        v => panic!("{name} is {v:?}"),
    }
}

#[test]
fn an_edit_evaluates_only_what_it_reaches() {
    let mut s = sheet(&[("A1", "1"), ("A2", "2"), ("B1", "=A1*10"), ("B2", "=A2*10"), ("C1", "=B1+B2"), ("D1", "=IF(B1>5,\"big\",\"small\")"), ("E1", "=D1&\"!\"")]);
    assert_eq!(num(&s, "C1"), 30.0);
    let before = s.evaluated();
    s.set(at("A1"), "3");
    assert_eq!((num(&s, "C1"), s.value(at("E1")).to_string()), (50.0, "big!".into()));
    // B1, C1 and D1. D1 is still "big", so E1 is not evaluated.
    assert_eq!(s.evaluated() - before, 3);
}

#[test]
fn a_branch_not_taken_is_not_a_dependency() {
    let mut s = sheet(&[("A1", "TRUE"), ("A2", "1"), ("A3", "2"), ("B1", "=IF(A1,A2,A3)")]);
    let before = s.evaluated();
    s.set(at("A3"), "9");
    assert_eq!((num(&s, "B1"), s.evaluated() - before), (1.0, 0));
    s.set(at("A1"), "FALSE");
    assert_eq!(num(&s, "B1"), 9.0);
}

#[test]
fn cycles_come_and_go() {
    let cycle = Value::Error(Fault::Cycle);
    let mut s = sheet(&[("A1", "=B1"), ("B1", "=C1"), ("C1", "7"), ("D1", "=A1+1")]);
    assert_eq!(num(&s, "D1"), 8.0);
    s.set(at("C1"), "=A1");
    for name in ["A1", "B1", "C1", "D1"] {
        assert_eq!(s.value(at(name)), cycle, "{name}");
    }
    // Two cycles through B1; ending one leaves the other.
    s.set(at("B1"), "=C1+B2");
    s.set(at("B2"), "=B1");
    s.set(at("C1"), "1");
    assert_eq!((s.value(at("A1")), s.value(at("B2")), num(&s, "C1")), (cycle.clone(), cycle.clone(), 1.0));
    s.set(at("B2"), "2");
    assert_eq!((num(&s, "A1"), num(&s, "D1")), (3.0, 4.0));
    s.set(at("E1"), "=SUM(E1:E3)");
    assert_eq!(s.value(at("E1")), cycle);
    assert!(s.undo());
    assert_eq!(s.value(at("E1")), Value::Empty);
}

#[test]
fn a_long_chain_loads_updates_and_rewires() {
    const N: u32 = 200_000;
    let mut s = Sheet::new();
    let mut cells = vec![(at("A1"), Formula::parse("1").map(Arc::new))];
    cells.extend((1..N).map(|row| (Ref::new(0, row), Formula::parse(&format!("=A{row}+1")).map(Arc::new))));
    s.load(cells);
    s.watch(Ref::new(0, N - 1));
    s.set(at("A1"), "10");
    s.set(at("A2"), "=A1*2");
    let last: Vec<String> = s.changes().into_iter().map(|c| c.1.to_string()).collect();
    assert_eq!(last, [N, N + 9, N + 18].map(|n| n.to_string()));
}

#[test]
fn a_batch_that_ends_where_it_began_is_not_an_undo_step() {
    let mut s = sheet(&[("B1", "1")]);
    s.set(at("A1"), "2");
    let f = |t: &str| (at("A1"), Formula::parse(t).map(Arc::new));
    s.edit(vec![f("3"), f("2")]);
    assert!(s.undo());
    assert_eq!(s.value(at("A1")), Value::Empty);
}

#[test]
fn watchers_see_a_batch_once_and_only_changes() {
    let mut s = sheet(&[("A1", "1"), ("A2", "2"), ("B1", "=A1+A2")]);
    s.watch(at("B1"));
    s.changes();
    s.edit(vec![(at("A1"), Formula::parse("5").map(Arc::new)), (at("A2"), Formula::parse("6").map(Arc::new))]);
    assert_eq!(s.changes(), [(at("B1"), Value::Number(11.0))]);
    s.edit(vec![(at("A1"), Formula::parse("6").map(Arc::new)), (at("A2"), Formula::parse("5").map(Arc::new))]);
    assert_eq!(s.changes(), []);
    assert!(s.undo() && s.undo());
    assert_eq!(s.changes(), [(at("B1"), Value::Number(3.0))]);
    assert!(s.unwatch(at("B1")));
    s.set(at("A1"), "100");
    assert_eq!(s.changes(), []);
}

/// Every value from scratch, by recursion over the formulas.
fn fresh(cells: &BTreeMap<Ref, Arc<Formula>>) -> BTreeMap<Ref, Value> {
    fn reaches(cells: &BTreeMap<Ref, Arc<Formula>>, from: Ref, to: Ref) -> bool {
        let (mut seen, mut stack) = (BTreeSet::new(), vec![from]);
        while let Some(r) = stack.pop() {
            if let Some(f) = cells.get(&r) {
                let mut hit = false;
                f.each_ref(&mut |r| {
                    hit |= r == to;
                    if seen.insert(r) {
                        stack.push(r)
                    }
                });
                if hit {
                    return true;
                }
            }
        }
        false
    }
    fn value(cells: &BTreeMap<Ref, Arc<Formula>>, cyclic: &BTreeSet<Ref>, r: Ref) -> Value {
        match cells.get(&r) {
            None => Value::Empty,
            Some(_) if cyclic.contains(&r) => Value::Error(Fault::Cycle),
            Some(f) => f.eval(&|r| value(cells, cyclic, r)),
        }
    }
    let cyclic = cells.keys().copied().filter(|&r| reaches(cells, r, r)).collect();
    cells.keys().map(|&r| (r, value(cells, &cyclic, r))).collect()
}

struct Rng(u64);
impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }
}

fn random_formula(g: &mut Rng) -> String {
    let cell = |g: &mut Rng| format!("{}{}", ["A", "B", "C", "D"][g.below(4) as usize], g.below(5) + 1);
    let (a, b, c) = (cell(g), cell(g), cell(g));
    match g.below(14) {
        0..=3 => g.below(4).to_string(),
        4 => "word".into(),
        5 => String::new(),
        6 => format!("={a}+{b}"),
        7 => format!("={a}*{b}-{c}"),
        8 => format!("=IF({a}>1,{b},{c})"),
        9 => format!("=SUM({a}:{b})"),
        10 => format!("=IFERROR({a}/{b},{c})"),
        11 => format!("=COUNT({a}:{b})&{c}"),
        12 => format!("=INDEX(A1:D5,{a}+1)"),
        _ => format!("=SUMIF({a}:{b},{c},A1:B3)"),
    }
}

#[test]
fn random_edits_agree_with_a_fresh_evaluation() {
    let seeds = std::env::var("SEEDS").map_or(400, |s| s.parse().unwrap());
    let mut cycles = 0;
    for seed in 1..=seeds {
        let mut g = Rng(u64::wrapping_mul(seed, 0x9e37_79b9_7f4a_7c15));
        let (mut s, mut model) = (Sheet::new(), BTreeMap::<Ref, Arc<Formula>>::new());
        let (mut past, mut watched) = (vec![model.clone()], BTreeMap::new());
        for r in ["A1", "C3", "D5"] {
            s.watch(at(r));
        }
        for step in 0..40 {
            if g.below(6) == 0 && past.len() > 1 {
                past.pop();
                assert!(s.undo());
                model = past.last().unwrap().clone();
            } else {
                let edits: Vec<_> = (0..1 + g.below(4))
                    .map(|_| (Ref::new(g.below(4) as u32, g.below(5) as u32), Formula::parse(&random_formula(&mut g)).map(Arc::new)))
                    .collect();
                for (r, f) in &edits {
                    match f {
                        Some(f) => model.insert(*r, f.clone()),
                        None => model.remove(r),
                    };
                }
                s.edit(edits);
                if past.last() != Some(&model) {
                    past.push(model.clone());
                }
            }
            if g.below(4) == 0 {
                s.settle(2);
            }
            watched.extend(s.changes());
            let want = fresh(&model);
            cycles += want.values().filter(|v| **v == Value::Error(Fault::Cycle)).count();
            for (r, v) in &want {
                assert_eq!(s.formula(*r), Some(&*model[r]), "seed {seed} step {step} {r}");
                assert_eq!(&s.value(*r), v, "seed {seed} step {step} {r}: {}", model[r]);
            }
            for (r, seen) in &watched {
                assert_eq!(*seen, want.get(r).cloned().unwrap_or(Value::Empty), "seed {seed} step {step}: watcher of {r}");
            }
        }
    }
    assert!(cycles > 1000, "the generator makes cycles: {cycles}");
}
