//! The structural diff on real changes (this repository's history, see
//! `support/corpus.rs`): every token it marks lies on a line the line diff
//! changed, brackets inside a changed region are marked as pairs, and
//! reformatting real files marks nothing. Prints how much less it marks
//! than the line diff.

mod support;
use craft_diff::syntax::{line_starts, structure, SyntaxAtoms, Structure};
use craft_diff::{diff_texts, layout, layout_with, split_lines, LineDiff, Region, RowKind, Words};
use craft_syntax::langs::rust;
use craft_syntax::{Document, Node};
use std::collections::HashMap;

struct Diffed { docs: [Document; 2], diff: LineDiff, s: Structure, starts: [Vec<usize>; 2] }

fn diffed(before: &str, after: &str) -> Diffed {
    let lang = rust::language();
    let docs = [Document::parse(lang.clone(), before), Document::parse(lang, after)];
    let (diff, _) = diff_texts(before.as_bytes(), after.as_bytes());
    let s = structure(&docs[0], &docs[1], &diff);
    Diffed { starts: [line_starts(before.as_bytes()), line_starts(after.as_bytes())], docs, diff, s }
}

fn line_of(starts: &[usize], b: usize) -> usize { starts.partition_point(|&x| x <= b).saturating_sub(1) }

/// Every token with bytes, in order.
fn tokens(doc: &Document) -> Vec<(std::ops::Range<usize>, bool)> { doc.tree().leaves().filter(|l| !l.range().is_empty()).map(|l| (l.range(), l.is_extra())).collect() }

/// Bytes a row paints: its spans, or the whole line when it has none.
fn painted(regions: &[Region], lines: [&[&[u8]]; 2]) -> usize {
    regions.iter().flat_map(|r| &r.rows).map(|row| {
        let (s, l) = match row.kind { RowKind::Same => return 0, RowKind::Deleted => (0, row.old.unwrap()), RowKind::Added => (1, row.new.unwrap()) };
        let text = craft_diff::display(lines[s][l as usize]);
        let solid = |t: &[u8]| t.iter().filter(|b| !b.is_ascii_whitespace()).count();
        match &row.spans { Some(v) => v.iter().map(|r| solid(&text[r.clone()])).sum(), None => solid(text) }
    }).sum()
}

/// Per changed row, its painted bytes under two layouts of the same rows:
/// how many rows each marks less.
fn fewer(a: &[Region], b: &[Region], lines: [&[&[u8]]; 2]) -> (usize, usize) {
    let rows = |r: &[Region]| r.iter().flat_map(|g| g.rows.iter().cloned()).collect::<Vec<_>>();
    let (ra, rb) = (rows(a), rows(b));
    let (mut x, mut y) = (0, 0);
    for (p, q) in ra.iter().zip(&rb) {
        let one = |row: &craft_diff::Row| painted(&[Region { rows: vec![row.clone()], skipped: 0, before: [0, 0] }], lines);
        let (pa, pb) = (one(p), one(q));
        if pa < pb { x += 1 } else if pb < pa { y += 1 }
    }
    (x, y)
}

#[test]
fn corpus_marks_are_on_changed_lines_brackets_pair_and_fewer_are_marked() {
    let pairs = support::corpus::rust_pairs(support::corpus::size(300));
    if pairs.is_empty() { eprintln!("no corpus: git or its history is missing"); return; }
    let (mut line_tokens, mut changed_tokens, mut moved_tokens) = (0usize, 0usize, 0usize);
    let (mut plain_bytes, mut words_bytes, mut fine_bytes) = (0usize, 0usize, 0usize);
    let (mut brackets, mut errors, mut reformat_only) = (0usize, 0usize, 0usize);
    let (mut words_less, mut fine_less) = (0usize, 0usize);
    let t = std::time::Instant::now();
    for p in &pairs {
        let d = diffed(&p.before, &p.after);
        if d.docs[0].tree().has_error() || d.docs[1].tree().has_error() { errors += 1; }
        let partners = d.diff.partners();
        let texts = [p.before.as_str(), p.after.as_str()];
        let hunks = d.diff.hunks();
        for s in 0..2 {
            // Marks lie on changed lines.
            let changed_line = |b: usize| partners[s][line_of(&d.starts[s], b)].is_none();
            for m in &d.s.marks[s] {
                assert!((line_of(&d.starts[s], m.range.start)..=line_of(&d.starts[s], m.range.end - 1)).any(|l| partners[s][l].is_none()), "{}: {:?} marked on unchanged lines", p.name, &texts[s][m.range.clone()]);
            }
            // What a line diff marks: every token touching a changed line.
            let toks = tokens(&d.docs[s]);
            line_tokens += toks.iter().filter(|(r, _)| (line_of(&d.starts[s], r.start)..=line_of(&d.starts[s], r.end - 1)).any(|l| partners[s][l].is_none())).count();
            let _ = changed_line;
            changed_tokens += d.s.marks[s].iter().filter(|m| !m.moved).count();
            moved_tokens += d.s.marks[s].iter().filter(|m| m.moved).count();
            // Brackets of a node wholly inside one hunk are marked alike.
            let marks: HashMap<usize, bool> = d.s.marks[s].iter().map(|m| (m.range.start, m.moved)).collect();
            let ranges: Vec<std::ops::Range<usize>> = hunks.iter().map(|h| if s == 0 { h.before.clone() } else { h.after.clone() }).filter(|r| !r.is_empty())
                .map(|r| d.starts[s][r.start]..d.starts[s].get(r.end).copied().unwrap_or(texts[s].len())).collect();
            let mut stack: Vec<Node> = vec![d.docs[s].tree().root()];
            while let Some(n) = stack.pop() {
                let kids: Vec<Node> = n.children().map(|(c, _)| c).filter(|c| !c.range().is_empty()).collect();
                let real: Vec<&Node> = kids.iter().filter(|c| !c.is_extra()).collect();
                if real.len() >= 2 && ranges.iter().any(|r| r.start <= n.range().start && n.range().end <= r.end) {
                    let (o, c) = (real[0], real[real.len() - 1]);
                    let (ot, ct) = (o.text(texts[s]), c.text(texts[s]));
                    if o.child_count() == 0 && c.child_count() == 0 && matches!((ot, ct), ("(", ")") | ("[", "]") | ("{", "}")) {
                        brackets += 1;
                        assert_eq!(marks.get(&o.start()), marks.get(&c.start()), "{}: brackets of {:?} marked apart", p.name, n);
                    }
                }
                stack.extend(kids);
            }
        }
        if d.s.marks.iter().all(|m| m.iter().all(|x| x.moved)) { reformat_only += 1; }
        // Bytes painted by the rows: whole lines, words, structure.
        let lines = [split_lines(p.before.as_bytes()), split_lines(p.after.as_bytes())];
        let lines = [&lines[0][..], &lines[1][..]];
        let atoms = SyntaxAtoms::new((&p.before, d.docs[0].tree()), (&p.after, d.docs[1].tree()));
        let words = layout(&d.diff, lines, 0, [&[], &[]], &Words);
        let finer = d.s.lines([p.before.as_bytes(), p.after.as_bytes()], [&d.starts[0], &d.starts[1]]);
        let fine = layout_with(&d.diff, lines, 0, [&[], &[]], &atoms, Some(&finer));
        let shape = |r: &Vec<Region>| r.iter().flat_map(|g| g.rows.iter().map(|x| (x.kind, x.old, x.new))).collect::<Vec<_>>();
        assert_eq!(shape(&words), shape(&fine), "{}: the same rows", p.name);
        plain_bytes += words.iter().flat_map(|r| &r.rows).filter(|r| r.kind != RowKind::Same).map(|row| {
            let (s, l) = if row.kind == RowKind::Deleted { (0, row.old.unwrap()) } else { (1, row.new.unwrap()) };
            craft_diff::display(lines[s][l as usize]).iter().filter(|b| !b.is_ascii_whitespace()).count()
        }).sum::<usize>();
        words_bytes += painted(&words, lines);
        let (w, f) = fewer(&words, &fine, lines);
        words_less += w;
        fine_less += f;
        fine_bytes += painted(&fine, lines);
    }
    assert!(changed_tokens <= line_tokens);
    let pct = |a: usize, b: usize| 100.0 * a as f64 / b.max(1) as f64;
    eprintln!("corpus: {} pairs ({} with parse errors), {} with nothing changed but moves, {:.1?}", pairs.len(), errors, reformat_only, t.elapsed());
    eprintln!("tokens on changed lines (a line diff marks them all): {line_tokens}");
    eprintln!("structural: changed {changed_tokens} ({:.1}%), moved {moved_tokens} ({:.1}%)", pct(changed_tokens, line_tokens), pct(moved_tokens, line_tokens));
    eprintln!("bytes painted: whole lines {plain_bytes}, words (intraline) {words_bytes} ({:.1}%), structural {fine_bytes} ({:.1}%)", pct(words_bytes, plain_bytes), pct(fine_bytes, plain_bytes));
    eprintln!("changed rows marked less: structural {fine_less}, words {words_less}");
    eprintln!("bracket pairs checked: {brackets}");
}

/// Lines starting inside a token (a multi-line string or comment).
fn inside_tokens(doc: &Document, starts: &[usize]) -> Vec<bool> {
    let mut inside = vec![false; starts.len()];
    for (r, _) in tokens(doc) {
        for (l, &s) in starts.iter().enumerate() { if r.start < s && s < r.end { inside[l] = true; } }
    }
    inside
}

#[test]
fn reformatting_real_files_marks_nothing() {
    let pairs = support::corpus::rust_pairs(support::corpus::size(300));
    let mut seen = std::collections::HashSet::new();
    let (mut files, mut moved) = (0, 0);
    for p in pairs.iter().filter(|p| seen.insert(p.name.split(':').nth(1).unwrap().to_string())).take(40) {
        let lang = rust::language();
        let doc = Document::parse(lang, p.after.as_str());
        if doc.tree().has_error() { continue; }
        let starts = line_starts(p.after.as_bytes());
        let inside = inside_tokens(&doc, &starts);
        // Reindented: two more spaces on every line not inside a token.
        let mut reindented = String::new();
        for (l, &s) in starts.iter().enumerate() {
            let e = starts.get(l + 1).copied().unwrap_or(p.after.len());
            if !inside[l] && !p.after[s..e].trim().is_empty() { reindented.push_str("  "); }
            reindented.push_str(&p.after[s..e]);
        }
        // Rewrapped: a line break for the space after every comma token.
        let mut rewrapped = p.after.clone().into_bytes();
        for l in doc.tree().leaves() {
            if l.text(&p.after) == "," && rewrapped.get(l.range().end) == Some(&b' ') { rewrapped[l.range().end] = b'\n'; }
        }
        let rewrapped = String::from_utf8(rewrapped).unwrap();
        for (what, text) in [("reindented", &reindented), ("rewrapped", &rewrapped)] {
            let d = diffed(&p.after, text);
            let changed: Vec<&str> = (0..2).flat_map(|s| d.s.marks[s].iter().filter(|m| !m.moved).map(move |m| &[p.after.as_str(), text.as_str()][s][m.range.clone()])).collect();
            assert!(changed.is_empty(), "{} {what}: {changed:?}", p.name);
            moved += d.s.marks[0].len() + d.s.marks[1].len();
        }
        files += 1;
    }
    eprintln!("reformatted {files} files two ways: nothing changed, {moved} tokens moved");
}
