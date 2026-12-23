//! Compare execution plans for the weighted sum in examples/profile.rs.
//! All plans use the same keyed collection, weights and edits. Change only
//! how the result is maintained. Run with cargo run --release --example query_plans.
use craft_planes::{Cx, Derived, Draft, Input, Keyed, Projection};
use std::{cell::RefCell, hint::black_box, time::Instant};

const GROUPS: usize = 100;
type Rows = Keyed<u32, u64>;
type Weights = [Input<u64>; GROUPS];

fn group(k: u32) -> usize {
    k as usize % GROUPS
}

// This transformation is specific to a sum of products over bounded
// integers. A missing term contributes zero. Keys in this benchmark are
// dense and bounded by n. Preserve the original table for other readers.
fn subtotals(cx: &mut Cx, rows: Rows, n: usize, adaptive: bool) -> Projection<usize, u64> {
    let previous = RefCell::new(vec![0; n]);
    cx.project(move |cx, out: &mut Draft<'_, usize, u64>| {
        // changed() subscribes once to the collection. The following
        // lookups don't need an additional dependency for every row.
        // Try the UI tally's existing one-eighth rebuild heuristic.
        // The log still has to enumerate the keys before we can decide.
        let changes = out
            .changed(cx, rows)
            .filter(|keys| !adaptive || keys.len() * 8 < n);
        let mut previous = previous.borrow_mut();
        cx.untrack(|cx| {
            if let Some(keys) = changes {
                for key in keys {
                    let next = cx.get(rows, &key).copied().unwrap_or(0);
                    let old = std::mem::replace(&mut previous[key as usize], next);
                    if old != next {
                        let g = group(key);
                        let sum = out.get(&g).copied().unwrap_or(0);
                        out.insert(g, sum - old + next);
                    }
                }
            } else {
                previous.fill(0);
                let mut sums = [0; GROUPS];
                for (&key, &value) in cx.iter(rows) {
                    previous[key as usize] = value;
                    sums[group(key)] += value;
                }
                for (g, sum) in sums.into_iter().enumerate() {
                    out.insert(g, sum);
                }
            }
        });
    })
}

#[derive(Clone, Copy, Debug)]
enum Plan {
    Scan,
    MapFold,
    Fused,
    Projected,
    Factored,
    Adaptive,
}
const PLANS: [Plan; 6] = [
    Plan::Scan,
    Plan::MapFold,
    Plan::Fused,
    Plan::Projected,
    Plan::Factored,
    Plan::Adaptive,
];

fn query(cx: &mut Cx, rows: Rows, w: Weights, n: usize, plan: Plan) -> Derived<u64> {
    let weight = move |cx: &Cx, k: &u32, v: &u64| *v * cx[w[group(*k)]];
    match plan {
        Plan::Scan => {
            cx.derive(move |cx| cx.iter(rows).map(|(k, v)| weight(cx, k, v)).sum::<u64>())
        }
        Plan::MapFold => cx.map(rows, weight).incremental_iter().sum(cx),
        Plan::Fused => rows.incremental_iter().map(weight).sum(cx),
        Plan::Projected => rows.incremental_iter().map(weight).collect(cx).incremental_iter().sum(cx),
        Plan::Factored | Plan::Adaptive => subtotals(cx, rows, n, matches!(plan, Plan::Adaptive))
            .incremental_iter()
            .map(move |cx: &Cx, g: &usize, sum: &u64| *sum * cx[w[*g]])
            .sum(cx),
    }
}

struct Case {
    cx: Cx,
    rows: Rows,
    w: Weights,
    total: Derived<u64>,
    n: usize,
}
impl Case {
    fn new(n: usize, plan: Plan) -> (Self, u128) {
        let mut cx = Cx::new();
        let rows = cx.keyed::<u32, u64>();
        for k in 0..n as u32 {
            cx.insert(rows, k, k as u64);
        }
        let w = std::array::from_fn(|i| cx.input(i as u64));
        let start = Instant::now();
        let total = query(&mut cx, rows, w, n, plan);
        black_box(cx[total]);
        let cold = start.elapsed().as_nanos();
        (
            Self {
                cx,
                rows,
                w,
                total,
                n,
            },
            cold,
        )
    }

    fn reference(&self) -> u64 {
        self.cx
            .iter(self.rows)
            .map(|(&k, &v)| v * self.cx[self.w[group(k)]])
            .sum()
    }

    fn step(&mut self, edits: Edit, i: usize) -> u64 {
        let Self {
            cx,
            rows,
            w,
            total,
            n,
        } = self;
        cx.transaction(|cx| {
            if matches!(edits, Edit::Weight | Edit::Mixed) {
                cx[w[i % GROUPS]] = 1000 + i as u64;
            }
            let changes = match edits {
                Edit::Weight => 0,
                Edit::Row => 1,
                Edit::Mixed => 32,
                Edit::Quarter => *n / 4,
                Edit::All => *n,
            };
            for j in 0..changes {
                let key = ((i * 701 + j) % *n) as u32;
                *cx.get_mut(*rows, &key).unwrap() += 1;
            }
        });
        cx[*total]
    }
}

#[derive(Clone, Copy, Debug)]
enum Edit {
    Row,
    Weight,
    Mixed,
    Quarter,
    All,
}
const EDITS: [Edit; 5] = [
    Edit::Row,
    Edit::Weight,
    Edit::Mixed,
    Edit::Quarter,
    Edit::All,
];

fn verify() {
    for plan in PLANS {
        let (mut case, _) = Case::new(257, plan);
        let mut seed = 17u32;
        for step in 0..1000 {
            // Vary the number of writes between demands. Include repeated
            // keys, zero, membership changes, and simultaneous weight edits.
            let batch = if step % 53 == 0 { 128 } else { 1 + step % 9 };
            for _ in 0..batch {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let k = (seed >> 12) % 257;
                match seed % 6 {
                    0 => {
                        case.cx.remove(case.rows, &k);
                    }
                    1 => case.cx[case.w[group(k)]] = (seed % 500) as u64,
                    2 => {
                        case.cx.insert(case.rows, k, 0);
                        case.cx.insert(case.rows, k, 12);
                    }
                    _ => case.cx.insert(case.rows, k, (seed % 1000) as u64),
                }
            }
            assert_eq!(
                case.cx[case.total],
                case.reference(),
                "{plan:?} step {step}"
            );
        }
    }
}
#[test]
fn plans_match_recomputation() {
    verify()
}

fn main() {
    verify();
    println!("rows,round,plan,operation,steps,build_first_read_ns,ns_per_step,checksum");
    for n in [1000, 10_000, 100_000] {
        for (ei, edit) in EDITS.into_iter().enumerate() {
            let steps = match edit {
                Edit::All | Edit::Quarter => {
                    if n == 100_000 {
                        3
                    } else {
                        10
                    }
                }
                _ => {
                    if n == 100_000 {
                        100
                    } else {
                        300
                    }
                }
            };
            for round in 0..PLANS.len() {
                let mut expected = None;
                for offset in 0..PLANS.len() {
                    let plan = PLANS[(round + offset + ei) % PLANS.len()];
                    let (mut case, cold) = Case::new(n, plan);
                    for i in 0..4 {
                        black_box(case.step(edit, i));
                    }
                    let start = Instant::now();
                    let mut checksum = 0u64;
                    for i in 4..steps + 4 {
                        checksum = checksum
                            .wrapping_mul(31)
                            .wrapping_add(black_box(case.step(edit, i)));
                    }
                    let elapsed = start.elapsed().as_nanos();
                    assert_eq!(case.cx[case.total], case.reference());
                    assert_eq!(
                        *expected.get_or_insert(checksum),
                        checksum,
                        "{plan:?} {edit:?}"
                    );
                    println!(
                        "{n},{round},{plan:?},{edit:?},{steps},{cold},{:.2},{checksum}",
                        elapsed as f64 / steps as f64
                    );
                }
            }
        }
    }
}
