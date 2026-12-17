//! The core pieces against simple models: Myers' diff is a longest common
//! subsequence, the histogram diff a valid matching, the order and the
//! persistent set a `Vec` and a `BTreeSet`, the patch arithmetic git's.

mod support;
use craft_diff::*;
use std::collections::BTreeSet;
use support::{seeds, Rng};

fn lcs_len(a: &[u32], b: &[u32]) -> usize {
    let mut t = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() { for j in (0..b.len()).rev() { t[i][j] = if a[i] == b[j] { t[i + 1][j + 1] + 1 } else { t[i + 1][j].max(t[i][j + 1]) }; } }
    t[0][0]
}

fn valid(a: &[u32], b: &[u32], pairs: &[(u32, u32)]) {
    for w in pairs.windows(2) { assert!(w[0].0 < w[1].0 && w[0].1 < w[1].1, "rising: {pairs:?}"); }
    for &(i, j) in pairs { assert_eq!(a[i as usize], b[j as usize]); }
}

#[test]
fn myers_finds_a_longest_common_subsequence() {
    for seed in 0..seeds(3000) {
        let mut rng = Rng::new(seed);
        let k = 1 + rng.below(5);
        let a: Vec<u32> = (0..rng.below(30)).map(|_| rng.below(k) as u32).collect();
        let b: Vec<u32> = (0..rng.below(30)).map(|_| rng.below(k) as u32).collect();
        let mut pairs = Vec::new();
        myers::diff(&a, &b, 0, 0, &mut pairs);
        valid(&a, &b, &pairs);
        assert_eq!(pairs.len(), lcs_len(&a, &b), "seed {seed}: {a:?} {b:?}");
    }
}

#[test]
fn histogram_matches_validly_and_keeps_unique_runs() {
    for seed in 0..seeds(3000) {
        let mut rng = Rng::new(seed);
        let k = 1 + rng.below(40);
        let a: Vec<u32> = (0..rng.below(60)).map(|_| rng.below(k) as u32).collect();
        let b: Vec<u32> = (0..rng.below(60)).map(|_| rng.below(k) as u32).collect();
        let mut pairs = Vec::new();
        histogram::diff(&a, &b, 0, 0, &mut pairs);
        valid(&a, &b, &pairs);
    }
    // Identical inputs match whole; a run inserted in the middle is one hunk.
    let (d, _) = diff_texts(b"a\nb\nc\nd\n", b"a\nb\nx\ny\nc\nd\n");
    assert_eq!(d.hunks(), vec![Hunk { before: 2..2, after: 2..4 }]);
}

#[test]
fn a_block_moved_intact_is_moved_not_deleted_and_added() {
    let before = b"fn alpha() {\n    first_statement_here();\n    second_statement_here();\n}\nfn beta() {}\nfn gamma() {}\n";
    let after = b"fn beta() {}\nfn gamma() {}\nfn alpha() {\n    first_statement_here();\n    second_statement_here();\n}\n";
    let (d, _) = diff_texts(before, after);
    let changed: Vec<usize> = (0..d.lens[0]).filter(|&i| !d.pairs.iter().any(|p| p.0 as usize == i)).collect();
    assert!(!changed.is_empty());
    for i in changed { assert!(d.moved[0][i], "before line {i} moved"); }
    // A blank line recurring is no move.
    let (d, _) = diff_texts(b"a1\n\nb2\n", b"b2\n\na1x\n");
    assert!(d.moved[0].iter().chain(&d.moved[1]).all(|m| !m));
}

#[test]
fn order_is_a_vec_by_key() {
    for seed in 0..seeds(300) {
        let mut rng = Rng::new(seed);
        let n = rng.below(400) as u64;
        let mut model: Vec<u64> = (0..n).collect();
        let mut order = Order::from_lines(model.iter().map(|&k| (k, k * 10)));
        let mut next = n;
        let stamp = order.stamp();
        let mut replay = model.clone();
        for _ in 0..60 {
            let at = rng.below(model.len() as u64 + 1) as usize;
            let out = rng.below((model.len() - at) as u64 + 1).min(5) as usize;
            let big = rng.chance(10);
            let ins: Vec<u64> = (0..rng.below(if big { 300 } else { 5 })).map(|_| { next += 1; next }).collect();
            let gone = order.splice(at, out, ins.iter().map(|&k| (k, k * 10)));
            let model_gone: Vec<u64> = model.splice(at..at + out, ins.iter().copied()).collect();
            assert_eq!(gone.iter().map(|g| g.0).collect::<Vec<_>>(), model_gone);
        }
        assert_eq!(order.len(), model.len());
        assert_eq!(order.iter().map(|(k, &v)| { assert_eq!(v, k * 10); k }).collect::<Vec<_>>(), model);
        for (i, &k) in model.iter().enumerate() { assert_eq!(order.place(k), Some(i)); assert_eq!(order.key_at(i), Some(k)); }
        // The splice log replays to the order, when kept.
        if let (Some(ops), _) = order.splices(stamp) {
            for op in ops { match op { Splice::Out(i) => { replay.remove(i); } Splice::In(i, k) => replay.insert(i, k) } }
            assert_eq!(replay, model);
        }
    }
}

#[test]
fn line_set_is_a_btree_set_and_compares_by_shape() {
    for seed in 0..seeds(300) {
        let mut rng = Rng::new(seed);
        let mut set = LineSet::new();
        let mut model = BTreeSet::new();
        let mut versions = Vec::new();
        for _ in 0..200 {
            let k = rng.below(64);
            if rng.chance(55) { assert_eq!(set.insert(k), model.insert(k)); } else { assert_eq!(set.remove(&k), model.remove(&k)); }
            versions.push((set.clone(), model.clone()));
        }
        assert_eq!(set.iter().copied().collect::<Vec<_>>(), model.iter().copied().collect::<Vec<_>>());
        assert_eq!(set.len(), model.len());
        // Built in another order, equal; versions equal exactly when their keys are.
        let rebuilt: LineSet = model.iter().rev().copied().collect();
        assert_eq!(rebuilt, set);
        for (v, m) in versions.iter().step_by(17) { assert_eq!(*v == set, *m == model); }
    }
}

#[test]
fn hunk_headers_follow_git() {
    assert_eq!(patch::header(&Hunk { before: 4..6, after: 4..4 }), "@@ -5,2 +4,0 @@");
    assert_eq!(patch::header(&Hunk { before: 0..2, after: 0..0 }), "@@ -1,2 +0,0 @@");
    assert_eq!(patch::header(&Hunk { before: 3..3, after: 3..5 }), "@@ -3,0 +4,2 @@");
    assert_eq!(patch::header(&Hunk { before: 2..3, after: 2..3 }), "@@ -3 +3 @@");
    let map = PatchMap::new(vec![Hunk { before: 4..6, after: 4..4 }], [8, 6]).unwrap();
    assert_eq!(map.before(4), Ident { kind: Kind::Deleted, new: 5, old: Some(5) });
    assert_eq!(map.before(6), Ident { kind: Kind::Context, new: 5, old: Some(7) });
    assert_eq!(map.after(4), Ident { kind: Kind::Context, new: 5, old: Some(7) });
    // An empty after file: deletions stand at 0.
    let map = PatchMap::new(vec![Hunk { before: 0..3, after: 0..0 }], [3, 0]).unwrap();
    assert_eq!(map.before(1).new, 0);
    // Hunks that do not fit the files are refused.
    assert!(PatchMap::new(vec![Hunk { before: 4..6, after: 4..4 }], [8, 7]).is_none());
    assert_eq!(patch::parse_git(b"diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -5,2 +4,0 @@\n-a\n-b\n"), Some(vec![Hunk { before: 4..6, after: 4..4 }]));
    assert_eq!(patch::parse_git(b"Binary files a and b differ\n"), None);
}

#[test]
fn words_cover_the_line_and_paint_only_changed_atoms() {
    let mut out = Vec::new();
    Words.atoms(Side::Before, 0, "let x = foo(1, 2);", &mut out);
    assert_eq!(out.iter().map(|a| a.text).collect::<String>(), "let x = foo(1, 2);");
    let p = intraline::paint(&Words, (0, "let x = foo(1, 2);"), (0, "let x = bar(1, 2);"));
    assert_eq!(p.before, vec![8..11]);
    assert_eq!(p.after, vec![8..11]);
}
