//! Random graphs against a model, checking runs as well as values: rules
//! read inputs, other rules, family members, a family as a group
//! (`depend_on`), a collection (iterated, a key present or missing,
//! `depend_on`), untracked cells, keys computed from a cell (missing
//! keys' slots freed when nothing reads them, and reused), and `which`
//! asked of fixed and computed keys (its members reused likewise). After
//! every write each rule's value
//! is the model's; every run of a rule has a cause (something it read last
//! time differs now); and none is missed (after the rules are read, what
//! each read last time is what it reads now). Locally and with `settle`'s
//! threads.

use craft_planes::{Cx, Derived, Family, Input, Keyed, Local, Map, Mode, Projection, Shared, Which};
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

const KEYS: u32 = 6;
/// Keys read through a cell's value: `HIGH + value % 4`, mostly missing
/// (inserted now and then).
const HIGH: u32 = 10;
/// `which`'s source: cell 0's value modulo this.
const CHOICES: u64 = 4;

#[derive(Clone, Debug)]
enum Term {
    Cell(usize),
    Member(u32),
    FamDepend,
    Iter,
    Get(u32),
    ColDepend,
    /// Read untracked: no dependency, not in the value.
    Untracked(usize),
    /// The map over the collection: one entry, all of them, as a group.
    MapGet(u32),
    MapIter,
    MapDepend,
    /// Key `k` of a collected chain over the collection (a filter reading
    /// input 0).
    ProjGet(u32),
    /// The collected chain's entries.
    ProjIter,
    /// Key `k` of the map over the map.
    Map2Get(u32),
    /// The map over the map, whole.
    Map2Iter,
    /// Key `k` of the map over the collected chain.
    PMapGet(u32),
    /// Member `k` of the map over the family.
    FMap(u32),
    /// The sum of the map's members (a fold over the map).
    MapSum,
    /// The largest member of the map over the map (`k * 10 + v`, or 99).
    Map2Max,
    /// The sum of the map over the collected chain's members.
    PMapSum,
    /// Key `HIGH + cell % 4` of the collection.
    GetAt(usize),
    /// Whether `which` (cell 0 modulo `CHOICES`) is key `k`.
    Is(u64),
    /// The same, of the key `cell % CHOICES`.
    IsAt(usize),
    /// If cell `0` is even the first term, else the second.
    Choose(usize, Box<Term>, Box<Term>),
}

#[derive(Clone, Debug)]
enum Op { Set(usize, u64), Assign(usize, u64), Insert(u32, u64), Update(u32, u64), Remove(u32), Member(u32), Txn(Vec<Op>) }

#[derive(Debug)]
struct Program { inputs: Vec<u64>, rules: Vec<Vec<Term>>, effects: Vec<usize>, ops: Vec<Op> }

fn term(rng: &mut StdRng, cells: usize, depth: u32) -> Term {
    match rng.random_range(0..if depth > 0 { 10 } else { 9 }) {
        8 => match rng.random_range(0..10) {
            0 => Term::GetAt(rng.random_range(0..cells)),
            1 => Term::Is(rng.random_range(0..CHOICES + 2)),
            2 => Term::IsAt(rng.random_range(0..cells)),
            3 => Term::Map2Get(rng.random_range(0..KEYS)),
            4 => Term::Map2Iter,
            5 => Term::PMapGet(rng.random_range(0..KEYS)),
            6 => Term::FMap(rng.random_range(0..KEYS)),
            7 => Term::MapSum,
            8 => Term::Map2Max,
            _ => Term::PMapSum,
        },
        7 => match rng.random_range(0..5) { 0 => Term::MapGet(rng.random_range(0..KEYS)), 1 => Term::MapIter, 2 => Term::MapDepend, 3 => Term::ProjGet(rng.random_range(0..KEYS)), _ => Term::ProjIter },
        0 | 1 => Term::Cell(rng.random_range(0..cells)),
        2 => Term::Member(rng.random_range(0..KEYS)),
        3 => Term::FamDepend,
        4 => if rng.random_bool(0.5) { Term::Iter } else { Term::ColDepend },
        5 => Term::Get(rng.random_range(0..KEYS)),
        6 => Term::Untracked(rng.random_range(0..cells)),
        _ => Term::Choose(rng.random_range(0..cells), Box::new(term(rng, cells, depth - 1)), Box::new(term(rng, cells, depth - 1))),
    }
}

fn program(seed: u64) -> Program {
    let mut rng = StdRng::seed_from_u64(seed);
    let inputs: Vec<u64> = (0..rng.random_range(1..5)).map(|_| rng.random_range(0..4)).collect();
    // Inputs, the collection's sum, its mapped sum, a filtered count, a
    // sorted first, then the rules.
    let mut cells = inputs.len() + 4;
    let rules = (0..rng.random_range(1..10)).map(|_| {
        let ts = (0..rng.random_range(1..4)).map(|_| term(&mut rng, cells, 1)).collect();
        cells += 1;
        ts
    }).collect();
    let effects = (0..rng.random_range(0..4)).map(|_| rng.random_range(0..cells)).collect();
    let n = inputs.len();
    // Writes only in a transaction: a read between two writes may see a
    // value that goes back (A, B, A), and a cell's change marks its readers
    // dirty then (they run again though what they read is back to A).
    let op = |rng: &mut StdRng, reads: bool| match rng.random_range(0..if reads { 8 } else { 7 }) {
        0 | 1 => Op::Set(rng.random_range(0..n), rng.random_range(0..4)),
        2 => Op::Assign(rng.random_range(0..n), rng.random_range(0..4)),
        3 | 4 => Op::Insert(if rng.random_range(0..4) == 0 { HIGH + rng.random_range(0..4) } else { rng.random_range(0..KEYS) }, rng.random_range(0..4)),
        5 => Op::Update(rng.random_range(0..KEYS), rng.random_range(0..4)),
        6 => Op::Remove(if rng.random_range(0..3) == 0 { HIGH + rng.random_range(0..4) } else { rng.random_range(0..KEYS) }),
        _ => Op::Member(rng.random_range(0..KEYS)),
    };
    let ops = (0..rng.random_range(1..30)).map(|_| if rng.random_range(0..6) == 0 { Op::Txn((0..rng.random_range(2..5)).map(|_| op(&mut rng, false)).collect()) } else { op(&mut rng, true) }).collect();
    Program { inputs, rules, effects, ops }
}

/// The test's side of the graph: versions of what has no value compare
/// (an input assigned, a collection's entries), members made, and each
/// rule's last snapshot and runs.
#[derive(Default)]
struct St {
    input_ver: Vec<u64>,
    col_ver: u64,
    key_ver: BTreeMap<u32, u64>,
    made: BTreeSet<u32>,
    snaps: Vec<Option<Vec<Vec<u64>>>>,
    runs: Vec<u32>,
    bad: Vec<String>,
    /// The oracle's audit runs rules again: they compute only.
    auditing: bool,
}

#[derive(Clone, Copy)]
enum H { I(Input<u64>), D(Derived<u64>) }

#[derive(Clone)]
struct World { st: Arc<Mutex<St>>, cells: Vec<H>, fam: Family<u32, u64>, col: Keyed<u32, u64>, map: Map<u32, u64>, proj: Projection<u32, u64>, which: Which<u64>, map2: Map<u32, u64>, pmap: craft_planes::ProjectedMap<u32, u64>, fmap: Family<u32, u64>, folds: [Derived<u64>; 3] }

fn read<M: Mode>(cx: &Cx<M>, h: H) -> u64 { match h { H::I(h) => cx[h], H::D(h) => cx[h] } }

fn combine(acc: u64, t: u64) -> u64 { (acc * 3 + t) % 7 }

/// Term `t`'s value, read tracked (the rule's reads).
fn eval<M: Mode>(cx: &Cx<M>, w: &World, t: &Term) -> u64 {
    match t {
        Term::Cell(i) => read(cx, w.cells[*i]),
        Term::Member(k) => *cx.at(w.fam, k),
        Term::FamDepend => { cx.depend_on(w.fam); 0 }
        Term::Iter => cx.iter(w.col).map(|(_, v)| *v).sum::<u64>() % 7,
        Term::Get(k) => cx.get(w.col, k).copied().unwrap_or(5),
        Term::ColDepend => { cx.depend_on(w.col); 0 }
        Term::Untracked(i) => { let _ = cx.untrack(|cx| read(cx, w.cells[*i])); 0 }
        Term::MapGet(k) => cx.map_get(w.map, k).copied().unwrap_or(5),
        Term::MapIter => cx.map_iter(w.map).map(|(_, v)| *v).sum::<u64>() % 7,
        Term::MapDepend => { cx.depend_on(w.map); 0 }
        Term::ProjGet(k) => cx.get(w.proj, k).copied().unwrap_or(5),
        Term::ProjIter => cx.iter(w.proj).map(|(k, v)| *k as u64 + *v).sum::<u64>() % 7,
        Term::Map2Get(k) => cx.map_get(w.map2, k).copied().unwrap_or(5),
        Term::Map2Iter => cx.map_iter(w.map2).map(|(_, v)| *v).sum::<u64>() % 7,
        Term::PMapGet(k) => cx.map_get(w.pmap, k).copied().unwrap_or(5),
        Term::FMap(k) => *cx.at(w.fmap, k),
        Term::MapSum => cx[w.folds[0]],
        Term::Map2Max => cx[w.folds[1]],
        Term::PMapSum => cx[w.folds[2]],
        Term::GetAt(c) => { let k = HIGH + (read(cx, w.cells[*c]) % 4) as u32; cx.get(w.col, &k).copied().unwrap_or(5) }
        Term::Is(k) => w.which.is(cx, k) as u64,
        Term::IsAt(c) => { let k = read(cx, w.cells[*c]) % CHOICES; w.which.is(cx, &k) as u64 }
        Term::Choose(c, a, b) => if read(cx, w.cells[*c]) % 2 == 0 { eval(cx, w, a) } else { eval(cx, w, b) },
    }
}

/// What term `t` depended on, as it is now (read untracked). `prev`: the
/// snapshot of its last run, which says which branch and whether a key was
/// there.
fn snap<M: Mode>(cx: &Cx<M>, w: &World, t: &Term, prev: Option<&[u64]>) -> Vec<u64> {
    cx.untrack(|cx| match t {
        Term::Cell(i) => match w.cells[*i] {
            H::I(h) => vec![w.st.lock().unwrap().input_ver[*i], cx[h]],
            H::D(h) => vec![cx[h]],
        },
        Term::Member(k) => vec![*cx.at(w.fam, k)],
        Term::FamDepend => {
            let made: Vec<u32> = w.st.lock().unwrap().made.iter().copied().collect();
            made.iter().flat_map(|k| [*k as u64, *cx.at(w.fam, k)]).collect()
        }
        Term::Iter | Term::ColDepend => vec![w.st.lock().unwrap().col_ver],
        Term::Get(k) => {
            let st = w.st.lock().unwrap();
            // The entry, present or missing (a missing key read in a rule
            // keeps a slot of its own).
            let present = match prev { Some(p) => p[0] == 1, None => cx.get(w.col, k).is_some() };
            vec![present as u64, st.key_ver.get(k).copied().unwrap_or(0)]
        }
        // As the map's: present, the member's value; missing, the whole.
        Term::Map2Get(k) => {
            let present = match prev { Some(p) => p[0] == 1, None => cx.map_get(w.map2, k).is_some() };
            match (present, cx.map_get(w.map2, k)) {
                (true, Some(v)) => vec![1, *v],
                _ => vec![0, w.st.lock().unwrap().col_ver],
            }
        }
        Term::Map2Iter => {
            let mut v = vec![w.st.lock().unwrap().col_ver];
            v.extend(cx.map_iter(w.map2).flat_map(|(k, v)| [*k as u64, *v]));
            v
        }
        // Present: the member's value; missing: the collected entries (a
        // whole read of the projection).
        Term::PMapGet(k) => {
            let present = match prev { Some(p) => p[0] == 1, None => cx.map_get(w.pmap, k).is_some() };
            match (present, cx.map_get(w.pmap, k)) {
                (true, Some(v)) => vec![1, *v],
                _ => { let mut v = vec![0]; v.extend(cx.iter(w.proj).flat_map(|(k, v)| [*k as u64, *v])); v }
            }
        }
        Term::FMap(k) => vec![*cx.at(w.fmap, k)],
        Term::MapSum => vec![cx[w.folds[0]]],
        Term::Map2Max => vec![cx[w.folds[1]]],
        Term::PMapSum => vec![cx[w.folds[2]]],
        // The cell (its snapshot), then the key read last time (from the
        // cell then): its presence and version.
        Term::GetAt(c) => {
            let cell = snap(cx, w, &Term::Cell(*c), None);
            let (k, present) = match prev {
                Some(p) => (p[cell.len()] as u32, p[cell.len() + 1] == 1),
                None => { let k = HIGH + (read(cx, w.cells[*c]) % 4) as u32; (k, cx.get(w.col, &k).is_some()) }
            };
            let mut v = cell;
            v.extend([k as u64, present as u64, w.st.lock().unwrap().key_ver.get(&k).copied().unwrap_or(0)]);
            v
        }
        // The answer for the key (it reruns only when that answer moves).
        Term::Is(k) => vec![(read(cx, w.cells[0]) % CHOICES == *k) as u64],
        Term::IsAt(c) => {
            let cell = snap(cx, w, &Term::Cell(*c), None);
            let k = match prev { Some(p) => p[cell.len()], None => read(cx, w.cells[*c]) % CHOICES };
            let mut v = cell;
            v.extend([k, (read(cx, w.cells[0]) % CHOICES == k) as u64]);
            v
        }
        Term::Untracked(_) => vec![],
        // A collected entry: its item (written only when it differs).
        Term::ProjGet(k) => match cx.get(w.proj, k) { Some(v) => vec![1, *v], None => vec![0] },
        // The collected entries (a whole read: any write to them).
        Term::ProjIter => cx.iter(w.proj).flat_map(|(k, v)| [*k as u64, *v]).collect(),
        // Present when read: the member's value (it reruns on a write to
        // the entry, and its readers only if the value moved); missing: the
        // whole collection.
        Term::MapGet(k) => {
            let present = match prev { Some(p) => p[0] == 1, None => cx.map_get(w.map, k).is_some() };
            match (present, cx.map_get(w.map, k)) {
                (true, Some(v)) => vec![1, *v],
                _ => vec![0, w.st.lock().unwrap().col_ver],
            }
        }
        // The collection read whole (any write), and each member's value.
        Term::MapIter | Term::MapDepend => {
            let mut v = vec![w.st.lock().unwrap().col_ver];
            v.extend(cx.map_iter(w.map).flat_map(|(k, v)| [*k as u64, *v]));
            v
        }
        // The selector now, then the branch taken last time.
        // The branch taken last time, the selector as a cell read, then
        // that branch.
        Term::Choose(c, a, b) => {
            let cell = snap(cx, w, &Term::Cell(*c), None);
            let sel = prev.map_or(read(cx, w.cells[*c]) % 2, |p| p[0]);
            let mut v = vec![sel];
            let inner = prev.map(|p| &p[1 + cell.len()..]);
            v.extend(cell);
            v.extend(snap(cx, w, if sel == 0 { a } else { b }, inner));
            v
        }
    })
}

/// A rule's snapshot: each term's.
fn snaps<M: Mode>(cx: &Cx<M>, w: &World, ts: &[Term], prev: Option<&Vec<Vec<u64>>>) -> Vec<Vec<u64>> {
    ts.iter().enumerate().map(|(i, t)| snap(cx, w, t, prev.map(|p| p[i].as_slice()))).collect()
}

/// A rule's body: checks its run had a cause, evaluates, snapshots.
fn rule<M: Mode>(cx: &Cx<M>, w: &World, r: usize, ts: &[Term]) -> u64 {
    if w.st.lock().unwrap().auditing { return ts.iter().fold(0, |acc, t| combine(acc, eval(cx, w, t))); }
    let prev = w.st.lock().unwrap().snaps[r].clone();
    if let Some(prev) = &prev {
        let now = snaps(cx, w, ts, Some(prev));
        if now == *prev { w.st.lock().unwrap().bad.push(format!("rule {r} ran with nothing it read changed: {ts:?} {prev:?}")); }
    }
    let v = ts.iter().fold(0, |acc, t| combine(acc, eval(cx, w, t)));
    let s = snaps(cx, w, ts, None);
    let mut st = w.st.lock().unwrap();
    st.snaps[r] = Some(s);
    st.runs[r] += 1;
    v
}

/// The model's values.
fn model(p: &Program, inputs: &[u64], col: &BTreeMap<u32, u64>) -> Vec<u64> {
    let member = |k: u32| (inputs[k as usize % inputs.len()] + k as u64) % 3;
    let mut cells: Vec<u64> = inputs.to_vec();
    cells.push(col.values().sum());
    cells.push(col.iter().map(|(k, v)| mapped(*k, *v, inputs[0])).sum());
    cells.push(col.values().filter(|&&v| (v + inputs[0]) % 2 == 0).count() as u64);
    let mut order: Vec<(u64, u32, u64)> = col.iter().filter(|(k, _)| *k % 2 == 0).map(|(&k, &v)| ((v + inputs[0]) % 4, k, v)).collect();
    order.sort();
    cells.push(order.first().map(|&(_, k, v)| k as u64 * 10 + v).unwrap_or(99));
    for ts in &p.rules {
        fn ev(t: &Term, cells: &[u64], member: &dyn Fn(u32) -> u64, col: &BTreeMap<u32, u64>) -> u64 {
            let i0 = cells[0];
            match t {
                Term::Cell(i) => cells[*i],
                Term::Member(k) => member(*k),
                Term::FamDepend | Term::ColDepend | Term::Untracked(_) => 0,
                Term::Iter => col.values().sum::<u64>() % 7,
                Term::MapGet(k) => col.get(k).map(|v| (v + i0) % 3).unwrap_or(5),
                Term::MapIter => col.values().map(|v| (v + i0) % 3).sum::<u64>() % 7,
                Term::MapDepend => 0,
                Term::ProjGet(k) => col.get(k).and_then(|&v| proj(v, i0)).unwrap_or(5),
                Term::ProjIter => col.iter().filter_map(|(&k, &v)| proj(v, i0).map(|p| k as u64 + p)).sum::<u64>() % 7,
                Term::Get(k) => col.get(k).copied().unwrap_or(5),
                Term::Map2Get(k) => col.get(k).map(|v| ((v + i0) % 3 + *k as u64) % 5).unwrap_or(5),
                Term::Map2Iter => col.iter().map(|(k, v)| ((v + i0) % 3 + *k as u64) % 5).sum::<u64>() % 7,
                Term::PMapGet(k) => col.get(k).and_then(|&v| proj(v, i0)).map(|p| p % 4).unwrap_or(5),
                Term::FMap(k) => member(*k) + 1,
                Term::MapSum => col.values().map(|v| (v + i0) % 3).sum(),
                Term::Map2Max => col.iter().map(|(k, v)| (((v + i0) % 3 + *k as u64) % 5, *k)).max().map(|(v, k)| k as u64 * 10 + v).unwrap_or(99),
                Term::PMapSum => col.values().filter_map(|&v| proj(v, i0)).map(|p| p % 4).sum(),
                Term::GetAt(c) => col.get(&(HIGH + (cells[*c] % 4) as u32)).copied().unwrap_or(5),
                Term::Is(k) => (cells[0] % CHOICES == *k) as u64,
                Term::IsAt(c) => (cells[0] % CHOICES == cells[*c] % CHOICES) as u64,
                Term::Choose(c, a, b) => if cells[*c] % 2 == 0 { ev(a, cells, member, col) } else { ev(b, cells, member, col) },
            }
        }
        let v = ts.iter().fold(0, |acc, t| combine(acc, ev(t, &cells, &member, col)));
        cells.push(v);
    }
    cells
}

/// The collected chain's item for an entry's value.
fn proj(v: u64, i0: u64) -> Option<u64> { ((v + i0) % 3 != 0).then_some(v * 2 + i0 % 2) }

/// The mapped sum's term for an entry.
fn mapped(k: u32, v: u64, i0: u64) -> u64 { v * k as u64 + i0 }

macro_rules! run_model {
    ($cx:expr, $m:ty, $p:expr, $seed:expr, $settle:expr) => {{
        let cx = $cx;
        let p: &Program = $p;
        let st = Arc::new(Mutex::new(St { input_ver: vec![0; p.inputs.len()], snaps: vec![None; p.rules.len()], runs: vec![0; p.rules.len()], ..St::default() }));
        let inputs: Vec<Input<u64>> = p.inputs.iter().map(|&v| cx.input(v)).collect();
        let n = inputs.len();
        let fam = {
            let (st, inputs) = (st.clone(), inputs.clone());
            cx.family(move |cx, &k: &u32| { st.lock().unwrap().made.insert(k); (cx[inputs[k as usize % n]] + k as u64) % 3 })
        };
        let col = cx.keyed::<u32, u64>();
        let sum = col.incremental_iter().sum(cx);
        let i0 = inputs[0];
        let msum = col.incremental_iter().map(move |cx: &Cx<$m>, k: &u32, v: &u64| mapped(*k, *v, cx[i0])).sum(cx);
        let map = cx.map(col, move |cx: &Cx<$m>, _: &u32, v: &u64| (v + cx[i0]) % 3);
        let even = col.incremental_iter().filter(move |cx: &Cx<$m>, _: &u32, v: &u64| (v + cx[i0]) % 2 == 0).count(cx);
        let even = cx.derive(move |cx| cx[even] as u64);
        let first = col.incremental_iter().sort_by_key(move |cx: &Cx<$m>, _: &u32, v: &u64| (v + cx[i0]) % 4).filter(|_, k: &u32, _| k % 2 == 0).first(cx);
        let first = cx.derive(move |cx| cx[first].map(|(k, v)| k as u64 * 10 + v).unwrap_or(99));
        let proj_h = col.incremental_iter().filter_map(move |cx: &Cx<$m>, _: &u32, &v: &u64| proj(v, cx[i0])).collect(cx);
        let which = cx.which(move |cx| cx[i0] % CHOICES);
        let map2 = cx.map(map, |_, k: &u32, w: &u64| (w + *k as u64) % 5);
        let pmap = cx.map(proj_h, |_, _: &u32, v: &u64| v % 4);
        let fmap = cx.map(fam, |_, _: &u32, v: &u64| v + 1);
        let f0 = map.incremental_iter().sum(cx);
        let f1 = map2.incremental_iter().max(cx);
        let f1 = cx.derive(move |cx| cx[f1].map(|(k, v)| k as u64 * 10 + v).unwrap_or(99));
        let f2 = pmap.incremental_iter().sum(cx);
        let folds = [f0, f1, f2];
        let mut w = World { st: st.clone(), cells: inputs.iter().map(|&h| H::I(h)).chain([H::D(sum), H::D(msum), H::D(even), H::D(first)]).collect(), fam, col, map, proj: proj_h, which, map2, pmap, fmap, folds };
        let mut rules = Vec::new();
        for (r, ts) in p.rules.iter().enumerate() {
            let (w2, ts) = (w.clone(), ts.clone());
            let d = cx.derive(move |cx| rule(cx, &w2, r, &ts));
            rules.push(d);
            w.cells.push(H::D(d));
        }
        // Effects: each delivery, per effect.
        let delivered: Arc<Mutex<Vec<Vec<u64>>>> = Arc::new(Mutex::new(vec![Vec::new(); p.effects.len()]));
        for (e, &c) in p.effects.iter().enumerate() {
            let (h, d) = (w.cells[c], delivered.clone());
            cx.effect(move |cx| read(cx, h), move |_, v| d.lock().unwrap()[e].push(v));
        }
        let mut vals = p.inputs.clone();
        let mut coll = BTreeMap::new();
        let mut rng = StdRng::seed_from_u64($seed ^ 0x5eed);
        let settle = $settle;
        let check = |cx: &mut Cx<$m>, vals: &[u64], coll: &BTreeMap<u32, u64>, step: usize, rng: &mut StdRng| {
            settle(&mut *cx);
            let mut order: Vec<usize> = (0..rules.len()).collect();
            for i in (1..order.len()).rev() { order.swap(i, rng.random_range(0..=i)); }
            for &r in &order { let _ = cx[rules[r]]; }
            for r in 0..rules.len() { let _ = cx[rules[r]]; }
            let want = model(p, vals, coll);
            let base = vals.len() + 4;
            assert_eq!((read(&*cx, w.cells[vals.len()]), read(&*cx, w.cells[vals.len() + 1])), (want[vals.len()], want[vals.len() + 1]), "seed {} step {step}: sums\n{p:?}", $seed);
            assert_eq!((read(&*cx, w.cells[vals.len() + 2]), read(&*cx, w.cells[vals.len() + 3])), (want[vals.len() + 2], want[vals.len() + 3]), "seed {} step {step}: count, first\n{p:?}", $seed);
            // The folds over maps, read directly (every other seed: the
            // others read them only through rules, lazily).
            let i0 = vals[0];
            let want_folds = [
                coll.values().map(|v| (v + i0) % 3).sum::<u64>(),
                coll.iter().map(|(k, v)| (((v + i0) % 3 + *k as u64) % 5, *k)).max().map(|(v, k)| k as u64 * 10 + v).unwrap_or(99),
                coll.values().filter_map(|&v| proj(v, i0)).map(|p| p % 4).sum::<u64>(),
            ];
            if $seed % 2 == 1 { assert_eq!(w.folds.map(|f| cx[f]), want_folds, "seed {} step {step}: folds over maps\n{p:?}", $seed); }
            cx.flush();
            for (e, &c) in p.effects.iter().enumerate() {
                let d = delivered.lock().unwrap()[e].clone();
                assert_eq!(d.last(), Some(&want[c]), "seed {} step {step}: effect {e} on cell {c} delivered {d:?}\n{p:?}", $seed);
                assert!(d.windows(2).all(|w| w[0] != w[1]), "seed {} step {step}: effect {e} delivered the same value twice {d:?}\n{p:?}", $seed);
            }
            for r in 0..rules.len() {
                assert_eq!(cx[rules[r]], want[base + r], "seed {} step {step}: rule {r} {:?}\n{p:?}", $seed, p.rules[r]);
                let prev = st.lock().unwrap().snaps[r].clone().unwrap();
                let now = snaps(&*cx, &w, &p.rules[r], Some(&prev));
                assert!(now == prev, "seed {} step {step}: rule {r} missed a run: {:?} {prev:?} now {now:?}\n{p:?}", $seed, p.rules[r]);
            }
            let bad = std::mem::take(&mut st.lock().unwrap().bad);
            assert!(bad.is_empty(), "seed {} step {step}: {bad:?}\n{p:?}", $seed);
            // The models' invariants on the real graph (`oracle`).
            #[cfg(feature = "oracle")]
            {
                st.lock().unwrap().auditing = true;
                let found = cx.__oracle();
                st.lock().unwrap().auditing = false;
                assert!(found.is_empty(), "seed {} step {step}: oracle: {found:?}\n{p:?}", $seed);
            }
        };
        check(cx, &vals, &coll, 0, &mut rng);
        let apply = |cx: &mut Cx<$m>, op: &Op, vals: &mut Vec<u64>, coll: &mut BTreeMap<u32, u64>| {
            match *op {
                Op::Set(i, v) => { if vals[i] != v { st.lock().unwrap().input_ver[i] += 1; } vals[i] = v; cx.set(inputs[i], v); }
                Op::Assign(i, v) => { st.lock().unwrap().input_ver[i] += 1; vals[i] = v; cx[inputs[i]] = v; }
                Op::Insert(k, v) => { { let mut s = st.lock().unwrap(); s.col_ver += 1; *s.key_ver.entry(k).or_default() += 1; } coll.insert(k, v); cx.insert(col, k, v); }
                Op::Update(k, v) => if coll.contains_key(&k) {
                    { let mut s = st.lock().unwrap(); s.col_ver += 1; *s.key_ver.entry(k).or_default() += 1; }
                    coll.insert(k, v);
                    *cx.get_mut(col, &k).unwrap() = v;
                } else { assert!(cx.get_mut(col, &k).is_none()); },
                Op::Remove(k) => {
                    if coll.remove(&k).is_some() { let mut s = st.lock().unwrap(); s.col_ver += 1; *s.key_ver.entry(k).or_default() += 1; }
                    let _ = cx.remove(col, &k);
                }
                Op::Member(k) => { let _ = *cx.at(fam, &k); }
                Op::Txn(_) => unreachable!(),
            }
        };
        for (step, op) in p.ops.iter().enumerate() {
            match op {
                // Several writes, one settle: effects deliver once.
                Op::Txn(ops) => cx.transaction(|cx| for o in ops { apply(cx, o, &mut vals, &mut coll) }),
                op => apply(cx, op, &mut vals, &mut coll),
            }
            check(cx, &vals, &coll, step + 1, &mut rng);
        }
        st.lock().unwrap().runs.iter().sum::<u32>()
    }};
}

fn seeds() -> u64 { std::env::var("SEEDS").ok().and_then(|s| s.parse().ok()).unwrap_or(2000) }

#[test]
fn random_runs_against_the_model() {
    for seed in 0..seeds() {
        let p = program(seed);
        craft_planes::root(|cx| run_model!(cx, Local, &p, seed, |_: &mut Cx<Local>| {}));
    }
}

#[test]
fn random_runs_against_the_model_settled() {
    for seed in 0..seeds() / 4 {
        if std::env::var("ONLY").is_ok_and(|o| o != seed.to_string()) { continue; }
        let p = program(seed);
        craft_planes::root_shared(|cx| run_model!(cx, Shared, &p, seed, |cx: &mut Cx<Shared>| cx.__settle_with(3, 0)));
    }
}

#[test]
#[ignore]
fn one_seed() {
    let seed: u64 = std::env::var("SEED").unwrap().parse().unwrap();
    let p = program(seed);
    eprintln!("{p:#?}");
    if std::env::var("SETTLED").is_ok() { craft_planes::root_shared(|cx| run_model!(cx, Shared, &p, seed, |cx: &mut Cx<Shared>| cx.__settle_with(3, 0))); }
    else { craft_planes::root(|cx| run_model!(cx, Local, &p, seed, |_: &mut Cx<Local>| {})); }
}
