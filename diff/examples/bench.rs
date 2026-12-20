//! A single-line edit in a 100,000-line file: the engine's splice against
//! diffing again from scratch.
//!
//! `cargo run --release --example bench`

use craft_diff::{Engine, LineDiff, LiveDiff, Side};
use std::time::{Duration, Instant};

/// A file shaped like code: mostly distinct statements, with blank lines,
/// braces and repeated returns between.
fn file(n: usize) -> Vec<Vec<u8>> {
    (0..n).map(|i| match i % 8 {
        3 => b"\n".to_vec(),
        5 => b"}\n".to_vec(),
        7 => b"    return result;\n".to_vec(),
        _ => format!("    let value_{i} = compute(input, {});\n", i % 13).into_bytes(),
    }).collect()
}

fn median(mut v: Vec<Duration>) -> Duration { v.sort(); v[v.len() / 2] }

fn main() {
    let n = 100_000;
    let before = file(n);
    let refs: Vec<&[u8]> = before.iter().map(Vec::as_slice).collect();
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut next = move || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed };

    let t = Instant::now();
    let mut engine = Engine::new(&refs, &refs);
    let build = t.elapsed();

    // Edits: replace one line at a random place, each time a new text.
    let rounds = 200;
    let mut splice = Vec::new();
    let mut lines = 0;
    for r in 0..rounds {
        let at = (next() % n as u64) as usize;
        let text = format!("    let edited_{r} = other(input);\n");
        let t = Instant::now();
        engine.splice(Side::After, at, 1, &[text.as_bytes()]);
        splice.push(t.elapsed());
        lines += engine.work().lines;
    }

    // From scratch, on the same edited texts: the line diff alone (lines
    // already interned), and a whole engine.
    let ids = [engine.ids(Side::Before), engine.ids(Side::After)];
    let mut full = Vec::new();
    for _ in 0..5 {
        let t = Instant::now();
        let d = LineDiff::new(&ids[0], &ids[1], engine.interner());
        full.push(t.elapsed());
        assert_eq!(d.pairs, engine.line_diff().pairs, "the engine's diff is the diff from scratch");
    }
    let after: Vec<Vec<u8>> = engine.order(Side::After).iter().map(|(k, _)| engine.text(Side::After, k).unwrap().to_vec()).collect();
    let arefs: Vec<&[u8]> = after.iter().map(Vec::as_slice).collect();
    let mut rebuild = Vec::new();
    for _ in 0..3 {
        let t = Instant::now();
        let e = Engine::new(&refs, &arefs);
        rebuild.push(t.elapsed());
        std::hint::black_box(e);
    }

    // The same edits through a craft_planes context, rows asking.
    let live_splice = craft_planes::root(|cx| {
        let text: Vec<u8> = before.concat();
        let mut live = LiveDiff::new(cx, &text, &text);
        let keys: Vec<u64> = live.engine().order(Side::After).keys_at(0, 2_000);
        let changed = live.changed_after;
        let rows: Vec<_> = keys.iter().map(|&k| cx.derive(move |cx| changed.is(cx, &k))).collect();
        for &r in &rows { std::hint::black_box(cx[r]); }
        let mut times = Vec::new();
        for r in 0..rounds {
            let at = (next() % n as u64) as usize;
            let text = format!("    let live_{r} = other(input);\n");
            let t = Instant::now();
            live.splice(cx, Side::After, at, 1, &[text.as_bytes()]);
            for &r in &rows { std::hint::black_box(cx[r]); }
            times.push(t.elapsed());
        }
        median(times)
    });

    let (s, f, b) = (median(splice), median(full), median(rebuild));
    println!("{n} lines, {rounds} single-line edits (median)");
    println!("  engine build from scratch     {:>10.2?}", build);
    println!("  splice (incremental)          {:>10.2?}   ({:.1} lines re-diffed per edit)", s, lines as f64 / rounds as f64);
    println!("  line diff from scratch        {:>10.2?}   ({:.0}x the splice)", f, f.as_secs_f64() / s.as_secs_f64());
    println!("  engine rebuilt from scratch   {:>10.2?}   ({:.0}x the splice)", b, b.as_secs_f64() / s.as_secs_f64());
    println!("  splice in a context, 2,000 rows reading Members: {:.2?}", live_splice);
}
