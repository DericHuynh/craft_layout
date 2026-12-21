//! cargo run --release --example fanout > fanout.csv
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

fn graph(
    rows: &[Row],
    changed: &[Row],
    round: usize,
    steps: usize,
    expected: [Stats; 2],
    pair: bool,
) {
    let mut cx = Cx::new();
    let table = cx.keyed_dense::<u32, Row>(|&k| k);
    for (i, row) in rows.iter().enumerate() {
        cx.insert(table, i as u32, *row);
    }
    let chain = || {
        table
            .incremental()
            .map(|_: &Cx, _: &u32, r: &Row| parse(r))
            .filter(|_, _, x| *x > 0)
    };
    let stats = if pair {
        chain().fold_with(&mut cx, sum().fanout(count()))
    } else {
        let total = chain().sum(&mut cx);
        let n = chain().count(&mut cx);
        cx.derive(move |cx| (cx[total], cx[n]))
    };
    assert_eq!(cx[stats], expected[1]);
    let k = changed.len();
    time(
        if pair { "craft_pair" } else { "craft_separate" },
        rows.len(),
        k,
        round,
        steps,
        expected,
        |dir| {
            let updates = if dir == 0 { changed } else { &rows[..k] };
            cx.transaction(|cx| {
                for (i, row) in updates.iter().enumerate() {
                    *cx.get_mut(table, &(i as u32)).unwrap() = *row;
                }
            });
            cx[stats]
        },
    );
}

fn main() {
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
            let steps = 2 * (32768 / k).clamp(4, 10000);
            for round in 0..9 {
                for j in 0..4 {
                    match (j + round) % 4 {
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
                        v => graph(&rows, &changed, round, steps, expected, v == 2),
                    }
                }
            }
        }
    }
}
