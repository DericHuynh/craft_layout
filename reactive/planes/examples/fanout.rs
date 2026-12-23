//! cargo run --release --example fanout > fanout.csv
//! Add -- --observers to measure effect delivery against direct writes.
//! Time parsing and maintenance only. Inputs and edit streams are prepared
//! before timing. Each batch alternates two valid versions of the same rows.
use craft_planes::{
    Cx,
    reducers::{FoldWith, Reducer, Retract, count, sum},
};
use std::{hint::black_box, time::Instant};

type Stats = (i64, usize);
#[derive(Clone, Copy)]
pub struct Row {
    cents: [u8; 8],
    adjustment: i32,
}

fn dataset(n: usize) -> Vec<Row> {
    let mut seed = 271828u32;
    (0..n)
        .map(|_| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let mut x = seed % 100_000_000;
            let mut cents = [0; 8];
            for d in cents.iter_mut().rev() {
                *d = b'0' + (x % 10) as u8;
                x /= 10;
            }
            Row {
                cents,
                adjustment: 50_000_000,
            }
        })
        .collect()
}

// Source format guarantees eight ASCII digits. Subtract the adjustment
// before deciding whether to include the row.
#[inline]
fn parse(row: &Row) -> i64 {
    row.cents
        .iter()
        .fold(0i64, |v, d| 10 * v + i64::from(*d - b'0'))
        - i64::from(row.adjustment)
}

#[inline]
fn accepted(row: &Row) -> Option<i64> {
    let x = parse(row);
    (x > 0).then_some(x)
}

// Stable symbol names for inspecting the optimized loops with objdump.
#[unsafe(no_mangle)]
#[inline(never)]
pub fn dashboard_hand(rows: &[Row]) -> Stats {
    let (mut total, mut n) = (0, 0);
    for row in rows {
        let x = parse(row);
        if x > 0 {
            total += x;
            n += 1;
        }
    }
    (total, n)
}
#[unsafe(no_mangle)]
#[inline(never)]
pub fn dashboard_pair(rows: &[Row]) -> Stats {
    rows.iter()
        .map(parse)
        .filter(|x| *x > 0)
        .fold_with(sum().fanout(count()))
}
#[unsafe(no_mangle)]
#[inline(never)]
pub fn dashboard_separate(rows: &[Row]) -> Stats {
    let values = rows.iter().map(parse).filter(|x| *x > 0);
    (values.clone().sum(), values.count())
}

type Edit<'a> = (Option<&'a Row>, Option<&'a Row>);
#[inline(never)]
fn hand_batch(state: &mut Stats, edits: &[Edit<'_>]) -> Stats {
    let mut s = *state;
    for &(old, new) in edits {
        if let Some(v) = old.and_then(accepted) {
            s.0 -= v;
            s.1 -= 1;
        }
        if let Some(v) = new.and_then(accepted) {
            s.0 += v;
            s.1 += 1;
        }
    }
    *state = s;
    s
}

// Keep the concrete function item type. Coercing it to a function pointer
// would turn the caller's transform into a runtime dispatch.
#[inline(never)]
fn paired_batch<R, F>(
    live: &mut craft_planes::reducers::Maintained<R, F, Row>,
    edits: &[Edit<'_>],
) -> Stats
where
    R: Retract<Item = i64, State = Stats>,
    F: Fn(&Row) -> Option<i64>,
{
    live.apply(edits.iter().copied())
}

fn time(
    plan: &str,
    n: usize,
    k: usize,
    round: usize,
    steps: usize,
    expected: [Stats; 2],
    mut run: impl FnMut(usize) -> Stats,
) {
    for i in 0..4 {
        assert_eq!(run(i % 2), expected[i % 2]);
    }
    let start = Instant::now();
    let mut last = (0, 0);
    for i in 0..steps {
        last = black_box(run(i % 2));
    }
    let ns = start.elapsed().as_nanos() as f64 / steps as f64;
    assert_eq!(last, expected[1]);
    println!(
        "{plan},{n},{k},{round},{steps},{ns:.3},{},{}",
        last.0, last.1
    );
}

// Unlike batch_hand, own the live rows and pay for reading and replacing
// them. Like the graph, accept dense keys and publish once per batch.
#[inline(never)]
fn hand_table(table: &mut [Row], state: &mut Stats, keys: &[u32], updates: &[Row]) -> Stats {
    let mut s = *state;
    for &key in keys {
        let i = key as usize;
        let new = updates[i];
        let old = std::mem::replace(&mut table[i], new);
        if let Some(v) = accepted(&old) {
            s.0 -= v;
            s.1 -= 1;
        }
        if let Some(v) = accepted(&new) {
            s.0 += v;
            s.1 += 1;
        }
    }
    *state = s;
    s
}

#[derive(Clone, Copy)]
enum GraphPlan {
    Pair,
    Separate,
    Keys,
}

fn graph(
    rows: &[Row],
    changed: &[Row],
    round: usize,
    steps: usize,
    expected: [Stats; 2],
    plan: GraphPlan,
    keys: &[u32],
) {
    let mut cx = Cx::new();
    let table = cx.keyed_dense::<u32, Row>(|&k| k);
    for (i, row) in rows.iter().enumerate() {
        cx.insert(table, i as u32, *row);
    }
    let chain = || {
        table
            .incremental_iter()
            .map(|_: &Cx, _: &u32, r: &Row| parse(r))
            .filter(|_, _, x| *x > 0)
    };
    let stats = if !matches!(plan, GraphPlan::Separate) {
        chain().fold_with(&mut cx, sum().fanout(count()))
    } else {
        let total = chain().sum(&mut cx);
        let n = chain().count(&mut cx);
        cx.derive(move |cx| (cx[total], cx[n]))
    };
    assert_eq!(cx[stats], expected[1]);
    let k = changed.len();
    time(
        match plan {
            GraphPlan::Pair => "craft_pair",
            GraphPlan::Separate => "craft_separate",
            GraphPlan::Keys => "craft_keys",
        },
        rows.len(),
        k,
        round,
        steps,
        expected,
        |dir| {
            let updates = if dir == 0 { changed } else { &rows[..k] };
            cx.transaction(|cx| {
                if matches!(plan, GraphPlan::Keys) {
                    cx.update_keys(table, keys, |&key, row| *row = updates[key as usize]);
                } else {
                    for (i, row) in updates.iter().enumerate() {
                        *cx.get_mut(table, &(i as u32)).unwrap() = *row;
                    }
                }
            });
            cx[stats]
        },
    );
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--observers") {
        return observers();
    }
    println!("plan,rows,edits,round,steps,ns_per_batch,sum,count");
    for n in [4096, 100_000] {
        let rows = dataset(n);
        let initial = dashboard_hand(&rows);
        let plans = [
            ("hand", dashboard_hand as fn(&[Row]) -> Stats),
            ("pair", dashboard_pair),
            ("separate", dashboard_separate),
        ];
        for round in 0..9 {
            for j in 0..3 {
                let (name, f) = plans[(j + round) % 3];
                time(name, n, 0, round, 2 * (500_000 / n), [initial; 2], |_| {
                    f(black_box(&rows))
                });
            }
        }
        for k in [1, 32, 1024, 8192].into_iter().filter(|k| *k <= n) {
            let mut changed = rows[..k].to_vec();
            for row in &mut changed {
                row.adjustment = 25_000_000;
            }
            let version = changed
                .iter()
                .chain(&rows[k..])
                .copied()
                .collect::<Vec<_>>();
            let expected = [dashboard_hand(&version), initial];
            let forward = rows
                .iter()
                .zip(&changed)
                .map(|(a, b)| (Some(a), Some(b)))
                .collect::<Vec<_>>();
            let reverse = forward.iter().map(|(a, b)| (*b, *a)).collect::<Vec<_>>();
            let edits = [forward.as_slice(), reverse.as_slice()];
            let keys: Vec<u32> = (0..k as u32).collect();
            let steps = 2 * (32768 / k).clamp(4, 10000);
            for round in 0..9 {
                for j in 0..6 {
                    match (j + round) % 6 {
                        0 => {
                            let mut live = sum().fanout(count()).maintain(accepted);
                            assert_eq!(live.apply(rows.iter().map(|r| (None, Some(r)))), initial);
                            time("batch_pair", n, k, round, steps, expected, |d| {
                                paired_batch(&mut live, black_box(edits[d]))
                            });
                        }
                        1 => {
                            let mut state = initial;
                            time("batch_hand", n, k, round, steps, expected, |d| {
                                hand_batch(&mut state, black_box(edits[d]))
                            });
                        }
                        2 => {
                            let mut live = rows.clone();
                            let mut state = initial;
                            time("hand_table", n, k, round, steps, expected, |d| {
                                let updates = if d == 0 { &changed[..] } else { &rows[..k] };
                                hand_table(&mut live, &mut state, &keys, updates)
                            });
                            black_box(&live);
                        }
                        v => {
                            let plan =
                                [GraphPlan::Pair, GraphPlan::Separate, GraphPlan::Keys][v - 3];
                            graph(&rows, &changed, round, steps, expected, plan, &keys);
                        }
                    }
                }
            }
        }
    }
}

// Force a different pair even for the one-row batch. Each observer
// writes to its own cell, and must receive exactly one update per step.
fn observers() {
    use std::{cell::Cell, rc::Rc};

    println!("plan,rows,edits,round,steps,ns_per_batch,sum,count");
    let n = 100_000;
    let rows = dataset(n);
    let initial = dashboard_hand(&rows);
    for k in [1, 32, 1024] {
        let mut changed = rows.clone();
        for r in &mut changed[..k] {
            r.adjustment = -25_000_000;
        }
        let expected = [dashboard_hand(&changed), initial];
        assert_ne!(expected[0], expected[1]);
        let versions = [&changed[..k], &rows[..k]];
        let keys: Vec<u32> = (0..k as u32).collect();
        let steps = 2 * (16384 / k).min(2000);
        for watchers in [0, 1, 8, 64] {
            let mut cx = Cx::new();
            let table = cx.keyed_dense::<u32, Row>(|&k| k);
            for (i, &row) in rows.iter().enumerate() {
                cx.insert(table, i as u32, row);
            }
            let stats = table
                .incremental_iter()
                .map(|_: &Cx, _: &u32, r: &Row| parse(r))
                .filter(|_, _, x| *x > 0)
                .fold_with(&mut cx, sum().fanout(count()));
            let watch = || {
                (0..watchers)
                    .map(|_| Rc::new(Cell::new((initial, 0usize))))
                    .collect::<Vec<_>>()
            };
            let reactive = watch();
            for c in &reactive {
                let c = Rc::clone(c);
                cx.effect(
                    move |cx| cx[stats],
                    move |_, value| {
                        c.set((value, c.get().1 + 1));
                    },
                );
            }
            cx.flush();
            assert_eq!(cx[stats], initial);
            let callbacks = watch();
            let mut table_hand = rows.clone();
            let mut state = initial;
            for round in 0..9 {
                for j in 0..2 {
                    if (round + j) % 2 == 0 {
                        time(
                            &format!("graph_{watchers}"),
                            n,
                            k,
                            round,
                            steps,
                            expected,
                            |d| {
                                cx.transaction(|cx| {
                                    cx.update_keys(table, &keys, |&key, r| {
                                        *r = versions[d][key as usize]
                                    })
                                });
                                cx[stats]
                            },
                        );
                        for c in &reactive {
                            assert_eq!(c.get(), (initial, 1 + (round + 1) * (4 + steps)));
                        }
                    } else {
                        time(
                            &format!("hand_{watchers}"),
                            n,
                            k,
                            round,
                            steps,
                            expected,
                            |d| {
                                let old = state;
                                let value =
                                    hand_table(&mut table_hand, &mut state, &keys, versions[d]);
                                if old != value {
                                    for c in &callbacks {
                                        c.set((value, c.get().1 + 1));
                                    }
                                }
                                value
                            },
                        );
                        for c in &callbacks {
                            assert_eq!(c.get(), (initial, (round + 1) * (4 + steps)));
                        }
                    }
                }
            }
            black_box(&table_hand);
        }
    }
}
