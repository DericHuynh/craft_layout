//! The engine kept through edits against the diff from scratch: after each
//! of thousands of random splices, on either side, the matching, the moves
//! and the changed and moved sets are exactly those of `LineDiff::new` over
//! the texts as they now are. And `Members` rows rerun only where their
//! answer flips.

mod support;
use craft_diff::*;
use std::cell::Cell;
use std::rc::Rc;
use support::{line, seeds, text, Rng};

/// The engine's state against a diff from scratch of its texts.
fn check(e: &Engine, seed: u64, step: usize) {
    let ids = [e.ids(Side::Before), e.ids(Side::After)];
    let fresh = LineDiff::new(&ids[0], &ids[1], e.interner());
    let kept = e.line_diff();
    assert_eq!(kept.pairs, fresh.pairs, "seed {seed} step {step}: matching");
    assert_eq!(kept.moved, fresh.moved, "seed {seed} step {step}: moves");
    let partners = fresh.partners();
    for (s, side) in [Side::Before, Side::After].into_iter().enumerate() {
        let changed: Vec<u64> = e.order(side).iter().enumerate().filter(|(i, _)| partners[s][*i].is_none()).map(|(_, (k, _))| k).collect();
        let mut sorted = changed.clone();
        sorted.sort();
        assert_eq!(e.changed(side).iter().copied().collect::<Vec<_>>(), sorted, "seed {seed} step {step}: changed set");
    }
    let mut moved: Vec<u64> = [Side::Before, Side::After].into_iter().enumerate()
        .flat_map(|(s, side)| e.order(side).iter().enumerate().filter(|(i, _)| fresh.moved[s][*i]).map(|(_, (k, _))| k).collect::<Vec<_>>()).collect();
    moved.sort();
    assert_eq!(e.moved().iter().copied().collect::<Vec<_>>(), moved, "seed {seed} step {step}: moved set");
}

/// A random splice: lines in, out, replaced, or a block moved.
fn edit(rng: &mut Rng, e: &mut Engine, unique: u64) {
    let side = if rng.chance(50) { Side::Before } else { Side::After };
    let len = e.order(side).len();
    let at = rng.below(len as u64 + 1) as usize;
    match rng.below(6) {
        // Move a block: out here, in elsewhere.
        0 if len > 2 => {
            let n = (1 + rng.below(4) as usize).min(len - at.min(len - 1));
            let at = at.min(len - n);
            let lines: Vec<Vec<u8>> = e.order(side).keys_at(at, at + n).iter().map(|&k| e.text(side, k).unwrap().to_vec()).collect();
            e.splice(side, at, n, &[]);
            let to = rng.below(e.order(side).len() as u64 + 1) as usize;
            let refs: Vec<&[u8]> = lines.iter().map(Vec::as_slice).collect();
            e.splice(side, to, 0, &refs);
        }
        // Copy a line of the other side (makes and breaks unique pairs).
        1 => {
            let other = e.order(side.other());
            if let Some(k) = other.key_at(rng.below(other.len() as u64) as usize) {
                let l = e.text(side.other(), k).unwrap().to_vec();
                e.splice(side, at, 0, &[&l]);
            }
        }
        _ => {
            let out = (rng.below(4) as usize).min(len - at);
            let ins: Vec<Vec<u8>> = (0..rng.below(4)).map(|_| line(rng, unique)).collect();
            let refs: Vec<&[u8]> = ins.iter().map(Vec::as_slice).collect();
            e.splice(side, at, out, &refs);
        }
    }
}

#[test]
fn edits_agree_with_the_diff_from_scratch() {
    let mut steps = 0;
    for seed in 0..seeds(120) {
        let mut rng = Rng::new(seed);
        let unique = 20 + rng.below(200);
        let n = rng.below(80) as usize;
        let before = text(&mut rng, n, unique);
        let mut after = before.clone();
        for _ in 0..rng.below(6) { let at = rng.below(after.len() as u64 + 1) as usize; after.insert(at, line(&mut rng, unique)); }
        fn refs(t: &[Vec<u8>]) -> Vec<&[u8]> { t.iter().map(Vec::as_slice).collect() }
        let mut e = Engine::new(&refs(&before), &refs(&after));
        // From scratch, the engine is the slice diff.
        check(&e, seed, 0);
        for step in 1..=60 {
            edit(&mut rng, &mut e, unique);
            check(&e, seed, step);
            steps += 1;
        }
    }
    eprintln!("{steps} random edits checked");
}

/// A single-line edit in a long file with a unique line every few lines
/// diffs again only a few lines.
#[test]
fn a_local_edit_rediffs_a_local_region() {
    let before: Vec<Vec<u8>> = (0..20_000).map(|i| if i % 4 == 3 { b"}\n".to_vec() } else { format!("line {i}\n").into_bytes() }).collect();
    let refs: Vec<&[u8]> = before.iter().map(Vec::as_slice).collect();
    let mut e = Engine::new(&refs, &refs);
    e.splice(Side::After, 10_001, 1, &[b"line edited\n"]);
    let w = e.work();
    assert!(w.lines <= 16 && w.pairs <= 8, "{w:?}");
    assert_eq!(e.changed(Side::After).len(), 1);
    assert_eq!(e.changed(Side::Before).len(), 1);
}

/// Rows asking the `Members` sets rerun exactly when their own answer
/// flips, through random edits.
#[test]
fn rows_rerun_only_where_membership_flips() {
    let mut reruns = 0u64;
    let mut rows_total = 0u64;
    for seed in 0..seeds(30) {
        let mut rng = Rng::new(seed);
        let unique = 50 + rng.below(100);
        let before = support::join(&text(&mut rng, 60, unique));
        craft_planes::root(|cx| {
            let mut live = LiveDiff::new(cx, &before, &before);
            // A row per before line (those lines are never edited below, so
            // the rows live throughout): whether it is changed, and moved.
            let keys: Vec<u64> = live.engine().order(Side::Before).iter().map(|(k, _)| k).collect();
            let runs: Rc<Vec<Cell<u32>>> = Rc::new(keys.iter().map(|_| Cell::new(0)).collect());
            let (changed, moved) = (live.changed_before, live.moved);
            let rows: Vec<_> = keys.iter().enumerate().map(|(r, &k)| {
                let runs = runs.clone();
                cx.derive(move |cx| { runs[r].set(runs[r].get() + 1); (changed.is(cx, &k), moved.is(cx, &k)) })
            }).collect();
            let mut was: Vec<(bool, bool)> = rows.iter().map(|&h| cx[h]).collect();
            rows_total += rows.len() as u64;
            for step in 0..40 {
                let before_runs: Vec<u32> = runs.iter().map(Cell::get).collect();
                // Edit the after side only.
                let len = live.engine().order(Side::After).len();
                let at = rng.below(len as u64 + 1) as usize;
                let out = (rng.below(3) as usize).min(len - at);
                let ins: Vec<Vec<u8>> = (0..rng.below(3)).map(|_| line(&mut rng, unique)).collect();
                let refs: Vec<&[u8]> = ins.iter().map(Vec::as_slice).collect();
                live.splice(cx, Side::After, at, out, &refs);
                let now: Vec<(bool, bool)> = rows.iter().map(|&h| cx[h]).collect();
                for r in 0..keys.len() {
                    let want = (live.engine().changed(Side::Before).contains(&keys[r]), live.engine().moved().contains(&keys[r]));
                    assert_eq!(now[r], want, "seed {seed} step {step} row {r}");
                    let ran = runs[r].get() != before_runs[r];
                    assert_eq!(ran, now[r] != was[r], "seed {seed} step {step} row {r}: reran only if its answer flipped");
                    if ran { reruns += 1; }
                }
                was = now;
            }
        });
    }
    eprintln!("{reruns} row reruns over {rows_total} rows x 40 edits");
}
