//! One keystroke in a large Rust file: the structural diff kept through
//! the edit (`LiveSyntax::edit`: reparse, line splice, the groups the edit
//! reached matched again) against diffing from scratch (two parses, the
//! line diff, the structural diff).
//!
//! The file: this repository's `ui/src` Rust sources joined until 20,000
//! lines; the after side changes one line in every 400, so the diff has
//! about 50 groups. Each keystroke types a letter at a random place of the
//! after side, then the next deletes it. Median of 200.

use craft_diff::syntax::{line_starts, structure, LiveSyntax, Matcher, SideText};
use craft_diff::{diff_texts, Side};
use craft_syntax::langs::rust;
use craft_syntax::Document;
use std::time::{Duration, Instant};

fn median(mut v: Vec<Duration>) -> Duration { v.sort(); v[v.len() / 2] }

fn main() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui/src");
    let mut files: Vec<_> = std::fs::read_dir(&root).unwrap().filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "rs")).collect();
    files.sort();
    let mut before = String::new();
    for f in files {
        before.push_str(&std::fs::read_to_string(f).unwrap());
        if before.lines().count() >= 20_000 { break; }
    }
    let after: String = before.lines().enumerate().map(|(i, l)| if i % 400 == 7 { format!("{}  // edited\n", l.replace("self", "this")) } else { format!("{l}\n") }).collect();
    let lang = rust::language();
    println!("{} lines, {} bytes", before.lines().count(), before.len());

    // From scratch.
    let mut scratch = Vec::new();
    let mut structural_only = Vec::new();
    let mut cached = Vec::new();
    for _ in 0..5 {
        let t = Instant::now();
        let (b, a) = (Document::parse(lang.clone(), before.as_str()), Document::parse(lang.clone(), after.as_str()));
        let (d, _) = diff_texts(before.as_bytes(), after.as_bytes());
        let s = structure(&b, &a, &d);
        scratch.push(t.elapsed());
        std::hint::black_box(&s);
        let starts = [line_starts(before.as_bytes()), line_starts(after.as_bytes())];
        let hunks = d.hunks();
        let sides = [SideText { text: b.text(), tree: b.tree(), starts: &starts[0] }, SideText { text: a.text(), tree: a.tree(), starts: &starts[1] }];
        let mut matcher = Matcher::new();
        let t = Instant::now();
        let s = matcher.diff(sides, &hunks);
        structural_only.push(t.elapsed());
        std::hint::black_box(&s);
        let t = Instant::now();
        let s = matcher.diff(sides, &hunks);
        cached.push(t.elapsed());
        std::hint::black_box(&s);
    }

    craft_planes::root(|cx| {
        let mut live = LiveSyntax::new(cx, lang.clone(), &before, &after);
        let groups = live.work().groups;
        let mut times = Vec::new();
        let (mut tokens, mut matched) = (0, 0);
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        let mut typed: Option<usize> = None;
        for _ in 0..400 {
            let t = Instant::now();
            match typed.take() {
                Some(at) => live.edit(cx, Side::After, at..at + 1, ""),
                None => {
                    seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17;
                    let text = live.doc(Side::After).text();
                    let mut at = (seed % text.len() as u64) as usize;
                    while !text.is_char_boundary(at) { at -= 1; }
                    live.edit(cx, Side::After, at..at, "x");
                    typed = Some(at);
                }
            }
            times.push(t.elapsed());
            tokens += live.work().tokens;
            matched += live.work().matched;
        }
        let m = median(times);
        let s = median(scratch.clone());
        println!("groups in the diff: {groups}");
        println!("keystroke, kept through the edit: {m:?} (groups matched again {:.2}, tokens {:.1} per edit)", matched as f64 / 400.0, tokens as f64 / 400.0);
        println!("from scratch (parse both, line diff, structural): {s:?} ({:.0}x)", s.as_secs_f64() / m.as_secs_f64());
        println!("structural diff alone from scratch (trees given): {:?}", median(structural_only.clone()));
        println!("structural diff with every group cached (the pass's fixed cost): {:?}", median(cached.clone()));
        // The parse's own share: the same keystrokes on a document alone.
        let mut doc = Document::parse(lang.clone(), after.as_str());
        let mut times = Vec::new();
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        for _ in 0..200 {
            seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17;
            let mut at = (seed % doc.text().len() as u64) as usize;
            while !doc.text().is_char_boundary(at) { at -= 1; }
            let t = Instant::now();
            doc.edit(at..at, "x");
            doc.reparse();
            times.push(t.elapsed());
            doc.edit(at..at + 1, "");
            doc.reparse();
        }
        println!("of which the reparse alone (craft_syntax): {:?}", median(times));
    });
}
