//! The structural diff on crafted cases: reformatting changes nothing, a
//! rename marks the names, a comment marks its changed words, moved code
//! reads as moved, brackets go in pairs, and the rows keep every line.

use craft_diff::syntax::{line_starts, structure, language_for, Structure, SyntaxAtoms};
use craft_diff::{diff_texts, layout, layout_with, split_lines, LineSpans, RowKind, Side};
use craft_syntax::Document;

/// Parses and diffs two texts of the language of `path`.
fn diff(path: &str, before: &str, after: &str) -> Structure {
    let lang = language_for(path).unwrap();
    let (b, a) = (Document::parse(lang.clone(), before), Document::parse(lang, after));
    let (d, _) = diff_texts(before.as_bytes(), after.as_bytes());
    structure(&b, &a, &d)
}

/// The changed text per side: each changed token (or its changed words).
fn changed(s: &Structure, before: &str, after: &str) -> [Vec<String>; 2] {
    let texts = [before, after];
    core::array::from_fn(|i| s.marks[i].iter().filter(|m| !m.moved).flat_map(|m| m.changed().map(|r| texts[i][r].to_string()).collect::<Vec<_>>()).collect())
}

fn moved(s: &Structure, before: &str, after: &str) -> [Vec<String>; 2] {
    let texts = [before, after];
    core::array::from_fn(|i| s.marks[i].iter().filter(|m| m.moved).map(|m| texts[i][m.range.clone()].to_string()).collect())
}

#[test]
fn reindenting_changes_nothing() {
    let before = "fn f(x: u32) -> u32 {\n    let y = x + 1;\n    if y > 2 {\n        return y;\n    }\n    y * 2\n}\n";
    let after = "fn f(x: u32) -> u32 {\n  let y = x + 1;\n  if y > 2 {\n    return y;\n  }\n  y * 2\n}\n";
    let s = diff("a.rs", before, after);
    assert_eq!(s.marks, [vec![], vec![]], "{s:?}");
}

#[test]
fn rewrapping_changes_nothing() {
    let before = "fn f() {\n    let v = call(first_argument, second_argument, third(argument));\n    g();\n}\n";
    let after = "fn f() {\n    let v = call(\n        first_argument,\n        second_argument,\n        third(argument)\n    );\n    g();\n}\n";
    let s = diff("a.rs", before, after);
    assert_eq!(s.marks, [vec![], vec![]], "{s:?}");
    // JSON too: an object written on one line, then on several.
    let s = diff("a.json", "{\"a\": [1, 2, {\"b\": null}], \"c\": \"d\"}\n", "{\n  \"a\": [\n    1,\n    2,\n    {\"b\": null}\n  ],\n  \"c\": \"d\"\n}\n");
    assert_eq!(s.marks, [vec![], vec![]], "{s:?}");
}

#[test]
fn reindenting_into_a_block_marks_only_the_block() {
    let before = "fn f() {\n    a(1);\n    b(2);\n}\n";
    let after = "fn f() {\n    if ok {\n        a(1);\n        b(2);\n    }\n}\n";
    let s = diff("a.rs", before, after);
    assert_eq!(changed(&s, before, after), [vec![], vec!["if".to_string(), "ok".into(), "{".into(), "}".into()]]);
}

#[test]
fn a_rename_marks_the_names() {
    let before = "fn area(width: u32, height: u32) -> u32 {\n    let size = width * height;\n    size\n}\n";
    let after = "fn area(w: u32, height: u32) -> u32 {\n    let size = w * height;\n    size\n}\n";
    let s = diff("a.rs", before, after);
    assert_eq!(changed(&s, before, after), [vec!["width".to_string(), "width".into()], vec!["w".to_string(), "w".into()]]);
}

#[test]
fn a_comment_marks_its_changed_words() {
    let before = "// The quick brown fox jumps.\nfn f() {}\n";
    let after = "// The quick red fox jumps.\nfn f() {}\n";
    let s = diff("a.rs", before, after);
    assert_eq!(changed(&s, before, after), [vec!["brown".to_string()], vec!["red".to_string()]]);
    // A string literal likewise.
    let s = diff("a.rs", "fn f() { g(\"hello there world\"); }\n", "fn f() { g(\"hello here world\"); }\n");
    assert_eq!(changed(&s, "fn f() { g(\"hello there world\"); }\n", "fn f() { g(\"hello here world\"); }\n"), [vec!["there".to_string()], vec!["here".to_string()]]);
}

#[test]
fn a_function_moved_and_reindented_reads_as_moved() {
    let before = "fn helper(x: u32) -> u32 {\n    x * 2 + 1\n}\n\nstruct S;\n\nimpl S {\n    fn other(&self) {}\n}\n";
    let after = "struct S;\n\nimpl S {\n    fn other(&self) {}\n\n    fn helper(x: u32) -> u32 {\n        x * 2 + 1\n    }\n}\n";
    let s = diff("a.rs", before, after);
    let c = changed(&s, before, after);
    assert_eq!(c, [Vec::<String>::new(), vec![]], "{s:?}");
    let m = moved(&s, before, after);
    assert!(m[0].contains(&"helper".to_string()) && m[1].contains(&"helper".to_string()), "{m:?}");
}

#[test]
fn json_members_reordered_read_as_moved() {
    let before = "{\n  \"name\": \"craft\",\n  \"version\": [1, 2, 3],\n  \"tags\": [\"a\", \"b\"]\n}\n";
    let after = "{\n  \"tags\": [\"a\", \"b\"],\n  \"name\": \"craft\",\n  \"version\": [1, 2, 3]\n}\n";
    let s = diff("a.json", before, after);
    let c = changed(&s, before, after);
    // Only the comma that moved with the reordering may be marked.
    assert!(c.iter().flatten().all(|t| t == ","), "{c:?}");
    assert!(!moved(&s, before, after)[0].is_empty());
}

#[test]
fn brackets_match_as_pairs() {
    // Token by token, `f(a, g(b))` keeps `f ( a , g ( b )` of `f(a), g(b)`;
    // but `f`'s `(` and `)` are a pair, and in the new text `f`'s `)` is
    // another, so both pairs show as changed.
    let before = "fn m() {\n    f(a, g(b));\n}\n";
    let after = "fn m() {\n    (f(a), g(b));\n}\n";
    let s = diff("a.rs", before, after);
    let c = changed(&s, before, after);
    let count = |v: &Vec<String>, t: &str| v.iter().filter(|x| *x == t).count();
    for side in 0..2 { assert_eq!(count(&c[side], "("), count(&c[side], ")"), "{c:?}"); }
    // The unchanged call `g(b)` keeps its brackets.
    assert!(c[0].len() <= 2 && c[1].len() <= 4, "{c:?}");
}

#[test]
fn rows_keep_every_line_and_mark_only_changed_tokens() {
    let before = "fn f() {\n    let a = 1;\n    let b = 2;\n}\n";
    let after = "fn f() {\n  let a = 1;\n  let b = 3;\n}\n";
    let lang = language_for("x.rs").unwrap();
    let (bd, ad) = (Document::parse(lang.clone(), before), Document::parse(lang, after));
    let (d, _) = diff_texts(before.as_bytes(), after.as_bytes());
    let s = structure(&bd, &ad, &d);
    let lines = [split_lines(before.as_bytes()), split_lines(after.as_bytes())];
    let starts = [line_starts(before.as_bytes()), line_starts(after.as_bytes())];
    let finer = s.lines([before.as_bytes(), after.as_bytes()], [&starts[0], &starts[1]]);
    let atoms = SyntaxAtoms::new((before, bd.tree()), (after, ad.tree()));
    let plain = layout(&d, [&lines[0], &lines[1]], 3, [&[], &[]], &atoms);
    let fine = layout_with(&d, [&lines[0], &lines[1]], 3, [&[], &[]], &atoms, Some(&finer));
    let shape = |r: &Vec<craft_diff::Region>| r.iter().flat_map(|g| g.rows.iter().map(|x| (x.kind, x.old, x.new))).collect::<Vec<_>>();
    assert_eq!(shape(&plain), shape(&fine));
    // Only `2` and `3` are marked; the reindented line marks nothing.
    for row in fine.iter().flat_map(|g| &g.rows) {
        if row.kind == RowKind::Same { continue; }
        let (side, line) = if row.kind == RowKind::Deleted { (0, row.old.unwrap()) } else { (1, row.new.unwrap()) };
        let text = std::str::from_utf8(craft_diff::display(lines[side][line as usize])).unwrap();
        let marked: Vec<&str> = row.spans.as_ref().unwrap().iter().map(|r| &text[r.clone()]).collect();
        let want: Vec<&str> = if text.contains("let b") { vec![if side == 0 { "2" } else { "3" }] } else { vec![] };
        assert_eq!(marked, want, "{text:?}");
    }
    assert_eq!(finer.line(Side::After, 1).unwrap().spans, vec![]);
}
