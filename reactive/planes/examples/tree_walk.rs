//! Transaction to observed root. The ordered summary records newlines
//! and the last line's width. Concatenation is associative, not commutative.
//!
//! Run with `cargo run --release --example tree_walk -- keyed`.
//! Use `point` to time individual lookups or `dense` for direct indexing.
use craft_planes::{Cx, Derived, Keyed};
use std::{cell::Cell, hint::black_box, rc::Rc, time::Instant};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Span {
    lines: u64,
    tail: u64,
}
fn concat(a: &Span, b: &Span) -> Span {
    Span {
        lines: a.lines + b.lines,
        tail: if b.lines == 0 {
            a.tail + b.tail
        } else {
            b.tail
        },
    }
}
fn value(i: usize) -> Span {
    Span {
        lines: (i % 17 == 0) as u64,
        tail: (i % 31) as u64,
    }
}
struct Case {
    cx: Cx,
    rows: Keyed<u32, Span>,
    root: Derived<Span>,
    count: Rc<Cell<usize>>,
}
impl Case {
    fn new<const COUNT: bool>(n: usize, dense: bool) -> Self {
        let mut cx = Cx::new();
        let rows = if dense {
            cx.keyed_dense::<u32, Span>(|i| *i)
        } else {
            cx.keyed()
        };
        for k in 0..n {
            cx.insert(rows, k as u32, value(k));
        }
        let count = Rc::new(Cell::new(0));
        let calls = count.clone();
        let root = rows.incremental_iter().fold(&mut cx, Span::default(), move |a, b| {
            if COUNT {
                calls.set(calls.get() + 1);
            }
            concat(a, b)
        });
        black_box(cx[root]);
        count.set(0);
        Self {
            cx,
            rows,
            root,
            count,
        }
    }
    fn step<const BULK: bool>(&mut self, keys: &[u32], t: u64) -> Span {
        let Self { cx, rows, root, .. } = self;
        cx.transaction(|cx| {
            let update = |&key: &u32, v: &mut Span| {
                v.lines ^= 1;
                v.tail = t + u64::from(key % 23);
            };
            if BULK {
                cx.update_keys(*rows, keys, update);
            } else {
                for key in keys {
                    update(key, cx.get_mut(*rows, key).unwrap());
                }
            }
        });
        cx[*root]
    }
    fn check(&self) {
        let expected = self
            .cx
            .iter(self.rows)
            .fold(Span::default(), |s, (_, v)| concat(&s, v));
        assert_eq!(self.cx[self.root], expected);
    }
}

fn main() {
    match std::env::args().nth(1).as_deref() {
        None | Some("keyed") => run::<true>(false),
        Some("point") => run::<false>(false),
        Some("dense") => run::<false>(true),
        _ => panic!("expected keyed, point or dense"),
    }
}

fn run<const BULK: bool>(dense: bool) {
    println!("n,k,layout,round,steps,joins,ns_per_batch,lines,tail");
    for n in [4096, 65536] {
        let mut sizes = vec![1, 32, 1024, n / 4, n];
        sizes.dedup();
        for k in sizes {
            for layout in ["cluster", "spread", "shuffled"] {
                if k == 1 && layout != "cluster" || k == n && layout == "spread" {
                    continue;
                }
                let mut keys: Vec<_> = (0..k)
                    .map(|j| match layout {
                        "cluster" => (n - k) / 2 + j,
                        _ => j * (n / k),
                    } as u32)
                    .collect();
                if layout == "shuffled" {
                    let mut seed = 12345u32;
                    for j in (1..k).rev() {
                        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                        keys.swap(j, seed as usize % (j + 1));
                    }
                }
                let mut instrumented = Case::new::<true>(n, dense);
                instrumented.step::<BULK>(&keys, 1);
                instrumented.check();
                let joins = instrumented.count.get();
                drop(instrumented);
                // Independent check of the exact union of ancestor paths.
                let mut seen = vec![false; n];
                for &key in &keys {
                    let mut i = (n + key as usize) / 2;
                    while i > 0 && !seen[i] {
                        seen[i] = true;
                        i /= 2;
                    }
                }
                assert_eq!(joins, seen.iter().filter(|&&b| b).count());
                let mut case = Case::new::<false>(n, dense);
                let steps = (32768 / k).clamp(2, 10000);
                for t in 0..3 {
                    black_box(case.step::<BULK>(&keys, t));
                }
                for round in 0..7 {
                    let start = Instant::now();
                    for step in 0..steps {
                        black_box(case.step::<BULK>(&keys, (round * steps + step) as u64));
                    }
                    let ns = start.elapsed().as_nanos() as f64 / steps as f64;
                    case.check();
                    let v = case.cx[case.root];
                    println!(
                        "{n},{k},{layout},{round},{steps},{joins},{ns:.2},{},{}",
                        v.lines, v.tail
                    );
                }
            }
        }
    }
}
