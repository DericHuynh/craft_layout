//! The structural diff kept through edits equals the diff from scratch,
//! over random edits of either side, Rust and JSON; its `Members` sets
//! answer as the structure does; and rows reading them rerun only when
//! their own answer flips.

mod support;
use craft_diff::syntax::{line_starts, structure, LiveSyntax};
use craft_diff::{diff_texts, Side};
use craft_syntax::langs::{json, rust};
use craft_syntax::{Document, Language};
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use support::{seeds, Rng};

const RUST: &str = "//! A module.\nuse std::collections::HashMap;\n\n/// A point.\n#[derive(Debug)]\npub struct Point { pub x: u32, y: u32 }\n\nimpl Point {\n    pub fn len(&self) -> u32 {\n        let (a, b) = (self.x, self.y);\n        if a > b { return a - b; }\n        match a { 0 => b, n => n * 2 + b }\n    }\n\n    fn helper(v: &[u32]) -> u32 {\n        v.iter().map(|x| x * 2).sum()\n    }\n}\n\nfn main() {\n    let mut m: HashMap<&str, Vec<u8>> = HashMap::new();\n    m.entry(\"a\").or_default().push(1); // note\n    println!(\"{:?}\", Point { x: 1, y: 2 }.len());\n}\n";
const RUST_SNIPPETS: &[&str] = &["{", "}", "(", ")", ";", ",", "\n", "    ", " ", "x", "self.x", "fn f() {}\n", "let z = 1;\n", "// c\n", "/* b */", "\"s\"", "if a { b }", "match x { _ => 1 }", "Vec<u8>", "\n    fn helper(v: &[u32]) -> u32 {\n        v.iter().map(|x| x * 2).sum()\n    }\n"];
const JSON: &str = "{\n  \"name\": \"craft\",\n  \"list\": [1, 2.5, true, null],\n  \"nested\": {\"a\": {\"b\": [{\"c\": \"d\"}, []]}, \"e\": {}},\n  \"s\": \"x y z\"\n}\n";
const JSON_SNIPPETS: &[&str] = &["{", "}", "[", "]", ",", ":", "\"k\"", "1", "true", "null", "{\"a\": 1}", "[1, [2]]", " ", "\n", "\n  ", "\"x y\""];

fn floor(s: &str, mut i: usize) -> usize { i = i.min(s.len()); while !s.is_char_boundary(i) { i -= 1; } i }

fn random_edit(rng: &mut Rng, text: &str, snippets: &[&str]) -> (std::ops::Range<usize>, String) {
    let at = floor(text, rng.below(text.len() as u64 + 1) as usize);
    let len = if rng.chance(80) { rng.below(4) } else { rng.below(40) } as usize;
    let end = floor(text, at + len);
    let with = match rng.below(4) {
        0 => String::new(),
        1 => text[floor(text, rng.below(text.len() as u64 + 1) as usize)..].chars().take(rng.below(30) as usize).collect(),
        _ => snippets[rng.below(snippets.len() as u64) as usize].to_string(),
    };
    (at..end, with)
}

fn fresh(lang: &Arc<Language>, before: &str, after: &str) -> craft_diff::syntax::Structure {
    let (b, a) = (Document::parse(lang.clone(), before), Document::parse(lang.clone(), after));
    let (d, _) = diff_texts(before.as_bytes(), after.as_bytes());
    structure(&b, &a, &d)
}

#[test]
fn incremental_equals_from_scratch() {
    let mut edits = 0;
    let (mut rematched, mut total) = (0usize, 0usize);
    for (lang, start, snippets, n) in [(rust::language(), RUST, RUST_SNIPPETS, 40), (json::language(), JSON, JSON_SNIPPETS, 40)] {
        for seed in 0..seeds(n) {
            let mut rng = Rng::new(seed);
            craft_planes::root(|cx| {
                let mut live = LiveSyntax::new(cx, lang.clone(), start, start);
                for step in 0..40 {
                    let side = if rng.chance(70) { Side::After } else { Side::Before };
                    let (range, with) = random_edit(&mut rng, live.doc(side).text(), snippets);
                    live.edit(cx, side, range, &with);
                    edits += 1;
                    let (b, a) = (live.doc(Side::Before).text().to_string(), live.doc(Side::After).text().to_string());
                    let what = format!("{} seed {seed} step {step}", lang.name());
                    assert_eq!(live.starts(Side::Before), &line_starts(b.as_bytes())[..], "{what}: line starts");
                    assert_eq!(live.starts(Side::After), &line_starts(a.as_bytes())[..], "{what}: line starts");
                    assert_eq!(live.lines.engine().hunks(), live.lines.engine().line_diff().hunks(), "{what}: hunks");
                    let want = fresh(&lang, &b, &a);
                    assert_eq!(live.structure().without_ids(), want.without_ids(), "{what}\n--- before\n{b}\n--- after\n{a}");
                    // The sets answer as the structure does.
                    for s in 0..2 {
                        for m in &live.structure().marks[s] {
                            let set = if m.moved { live.moved[s] } else { live.changed[s] };
                            assert!(set.is(cx, &m.id.0), "{what}: mark in its set");
                        }
                        let doc = live.doc(if s == 0 { Side::Before } else { Side::After });
                        let marked: std::collections::HashSet<u64> = live.structure().marks[s].iter().map(|m| m.id.0).collect();
                        for leaf in doc.tree().leaves().filter(|l| !marked.contains(&l.id().0)) {
                            assert!(!live.changed[s].is(cx, &leaf.id().0) && !live.moved[s].is(cx, &leaf.id().0), "{what}: unmarked token in no set");
                        }
                    }
                    let w = live.work();
                    rematched += w.tokens;
                    total += live.structure().marks.iter().map(Vec::len).sum::<usize>();
                }
            });
        }
    }
    eprintln!("{edits} edits checked against the diff from scratch; tokens matched again per edit {:.1} (marks per edit {:.1})", rematched as f64 / edits as f64, total as f64 / edits as f64);
}

/// Lines holding a truly changed token, as `LiveSyntax` keeps them.
fn changed_lines(live: &LiveSyntax, side: Side) -> std::collections::HashSet<u64> {
    let s = side as usize;
    let starts = live.starts(side);
    let line_of = |b: usize| starts.partition_point(|&x| x <= b).saturating_sub(1);
    let e = live.lines.engine();
    let mut out = std::collections::HashSet::new();
    for m in live.structure().marks[s].iter().filter(|m| !m.moved) {
        for r in m.changed() {
            for l in line_of(r.start)..=line_of(r.end - 1) {
                let k = e.order(side).key_at(l).unwrap();
                if e.changed(side).contains(&k) { out.insert(k); }
            }
        }
    }
    out
}

#[test]
fn rows_rerun_only_where_their_answer_flips() {
    let (mut reruns, mut rows_total) = (0u64, 0u64);
    for seed in 0..seeds(20) {
        let mut rng = Rng::new(seed);
        craft_planes::root(|cx| {
            let mut live = LiveSyntax::new(cx, rust::language(), RUST, RUST);
            // A row per before line (before is never edited below).
            let keys: Vec<u64> = live.lines.engine().order(Side::Before).iter().map(|(k, _)| k).collect();
            let runs: Rc<Vec<Cell<u32>>> = Rc::new(keys.iter().map(|_| Cell::new(0)).collect());
            let set = live.changed_lines[0];
            let rows: Vec<_> = keys.iter().enumerate().map(|(r, &k)| {
                let runs = runs.clone();
                cx.derive(move |cx| { runs[r].set(runs[r].get() + 1); set.is(cx, &k) })
            }).collect();
            let mut was: Vec<bool> = rows.iter().map(|&h| cx[h]).collect();
            rows_total += rows.len() as u64;
            for step in 0..30 {
                let before_runs: Vec<u32> = runs.iter().map(Cell::get).collect();
                let (range, with) = random_edit(&mut rng, live.doc(Side::After).text(), RUST_SNIPPETS);
                live.edit(cx, Side::After, range, &with);
                let now: Vec<bool> = rows.iter().map(|&h| cx[h]).collect();
                let truth = changed_lines(&live, Side::Before);
                for r in 0..keys.len() {
                    assert_eq!(now[r], truth.contains(&keys[r]), "seed {seed} step {step} row {r}");
                    let ran = runs[r].get() != before_runs[r];
                    assert_eq!(ran, now[r] != was[r], "seed {seed} step {step} row {r}: reran only if its answer flipped");
                    reruns += ran as u64;
                }
                was = now;
            }
        });
    }
    eprintln!("{reruns} row reruns over {rows_total} rows x 30 edits");
}
