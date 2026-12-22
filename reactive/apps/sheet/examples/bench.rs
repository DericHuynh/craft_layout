//! Edits to large sheets, against evaluating every formula again.
//!
//! `cargo run --release --example bench`

use craft_sheet::{Formula, Ref, Sheet, Value};
use std::collections::HashMap;
use std::hint::black_box;
use std::sync::Arc;
use std::time::Instant;

type Cells = Vec<(Ref, Option<Arc<Formula>>)>;

fn put(cells: &mut Cells, col: u32, row: u32, text: String) {
    cells.push((Ref::new(col, row), Formula::parse(&text).map(Arc::new)));
}

/// Rows of price, quantity, net, tax and gross; a total for each ten rows
/// and a grand total of those.
fn invoice(rows: u32) -> (Cells, Ref) {
    let mut c = Vec::new();
    for r in 0..rows {
        let n = r + 1;
        put(&mut c, 0, r, format!("{}", r % 97 + 1));
        put(&mut c, 1, r, format!("{}", r % 7 + 1));
        put(&mut c, 2, r, format!("=A{n}*B{n}"));
        put(&mut c, 3, r, format!("=ROUND(C{n}*0.2,2)"));
        put(&mut c, 4, r, format!("=C{n}+D{n}"));
        if r % 10 == 0 {
            put(&mut c, 5, r / 10, format!("=SUM(E{n}:E{})", n + 9));
        }
    }
    put(&mut c, 6, 0, format!("=SUM(F1:F{})", rows / 10));
    (c, Ref::new(6, 0))
}

/// Each cell one more than the cell above.
fn chain(rows: u32) -> (Cells, Ref) {
    let mut c = Vec::new();
    put(&mut c, 0, 0, "1".into());
    (1..rows).for_each(|r| put(&mut c, 0, r, format!("=A{r}+1")));
    (c, Ref::new(0, rows - 1))
}

/// Every formula once, sources before readers: the cells above are in such
/// an order already but for the totals, which come last.
fn from_scratch(cells: &Cells, end: Ref) -> Value {
    let mut values: HashMap<Ref, Value> = HashMap::with_capacity(cells.len());
    for pass in [false, true] {
        for (at, f) in cells {
            if (at.col >= 5) == pass {
                let v = f.as_ref().unwrap().eval(&|r| values.get(&r).cloned().unwrap_or(Value::Empty));
                values.insert(*at, v);
            }
        }
    }
    values.remove(&end).unwrap()
}

fn main() {
    println!("{:<22} {:>9} {:>10} {:>12} {:>12} {:>11} {:>10} {:>10}", "sheet", "formulas", "load ms", "edit µs", "evaluated", "scratch µs", "settle1 ms", "settle4 ms");
    for (name, (cells, end)) in [("invoice 10k rows", invoice(10_000)), ("invoice 100k rows", invoice(100_000)), ("chain 100k", chain(100_000))] {
        let formulas = cells.iter().filter(|c| matches!(c.1.as_deref(), Some(Formula::Expr(_)))).count();
        let mut s = Sheet::new();
        let t = Instant::now();
        s.load(cells.clone());
        black_box(s.value(end));
        let load = t.elapsed().as_secs_f64() * 1e3;
        let a1 = Ref::new(0, 0);
        let constant = |n: u32| Some(Arc::new(Formula::Constant(Value::Number(n as f64))));

        let (mut edits, before) = (Vec::new(), s.evaluated());
        for i in 0..200 {
            let t = Instant::now();
            s.edit(vec![(a1, constant(i % 50 + 100))]);
            black_box(s.value(end));
            edits.push(t.elapsed().as_secs_f64() * 1e6);
        }
        let evaluated = (s.evaluated() - before) as f64 / 200.0;
        edits.sort_by(f64::total_cmp);

        let mut now = cells.clone();
        now[0].1 = s.formula(a1).cloned().map(Arc::new);
        let mut scratch: Vec<f64> = (0..9)
            .map(|_| {
                let t = Instant::now();
                assert_eq!(from_scratch(&now, end), s.value(end));
                t.elapsed().as_secs_f64() * 1e6
            })
            .collect();
        scratch.sort_by(f64::total_cmp);

        // Every constant of the first column changed at once.
        let mut settle = |threads: usize| {
            let mut times: Vec<f64> = (0..7)
                .map(|i| {
                    let all = cells.iter().filter(|c| c.0.col == 0 && matches!(c.1.as_deref(), Some(Formula::Constant(_))));
                    s.edit(all.map(|c| (c.0, constant(c.0.row % 89 + i * 100 + threads as u32))).collect());
                    let t = Instant::now();
                    s.settle(threads);
                    t.elapsed().as_secs_f64() * 1e3
                })
                .collect();
            times.sort_by(f64::total_cmp);
            times[3]
        };
        let (one, four) = (settle(1), settle(4));
        println!("{name:<22} {formulas:>9} {load:>10.1} {:>12.1} {evaluated:>12} {:>11.0} {one:>10.2} {four:>10.2}", edits[100], scratch[4]);
    }
}
