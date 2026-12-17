//! The tree as craft_planes cells: highlight spans kept per chunk node,
//! run again only for the nodes an edit made; changed nodes as members.

mod common;
use common::*;
use craft_syntax::highlight::Highlighter;
use craft_syntax::langs::rust;
use craft_syntax::reactive::Syntax;
use craft_syntax::Document;
use std::cell::Cell;
use std::rc::Rc;

/// Rust source of `n` functions, each a few hundred bytes.
fn functions(n: usize) -> String {
    let mut s = String::from("//! Functions.\nuse std::fmt;\n\n");
    for i in 0..n {
        s.push_str(&format!(
            "/// Number {i}.\npub fn f{i}(x: u32, name: &str) -> Option<String> {{\n    let v: Vec<u8> = vec![1, 2, {i}];\n    if x > {i} && !name.is_empty() {{ return Some(format!(\"{{name}} {{}}\", v.len())); }}\n    match x {{ 0 => None, _ => Some(String::from(\"f{i}\")) }}\n}}\n\n"
        ));
    }
    s
}

#[test]
fn an_edit_in_one_function_matches_only_its_chunks_again() {
    craft_planes::root(|cx| {
        let text = functions(40);
        let syntax = Syntax::new(cx, rust::language(), rust::HIGHLIGHTS, text.clone()).unwrap();
        let spans = syntax.spans();
        let first = cx[spans].clone();
        let all = syntax.take_matched();
        assert!(all.len() > 40, "every chunk at first: {}", all.len());
        // Type into function 17's body.
        let at = text.find("pub fn f17(").unwrap();
        let at = at + text[at..].find("let v").unwrap();
        let c = syntax.edit(cx, at..at, "let w = 3; ");
        let after = cx[spans].clone();
        assert_ne!(first, after);
        let matched = syntax.take_matched();
        let doc = syntax.document();
        let tree = doc.tree();
        // Only chunks over the edit: f17's, and the root's own patterns.
        let shown: Vec<_> = matched.iter().filter_map(|id| tree.node(*id)).map(|n| format!("{:?}", n)).collect();
        assert!(!matched.is_empty() && matched.len() <= 3, "matched {} chunks: {shown:?}, reused {}, added {}", matched.len(), c.reused, c.added.len());
        for id in &matched {
            let n = tree.node(*id).expect("a live chunk");
            assert!(n.start() <= at && at < n.end(), "{n:?} does not cover the edit at {at}");
        }
        // And the spans are those of highlighting the new text from scratch.
        let h = Highlighter::new(rust::language(), rust::HIGHLIGHTS).unwrap();
        let fresh = Document::parse(rust::language(), doc.text());
        assert_eq!(*after, h.spans(fresh.tree(), doc.text()));
    });
}

#[test]
fn spans_after_random_edits_are_a_fresh_highlight() {
    let h = Highlighter::new(rust::language(), rust::HIGHLIGHTS).unwrap();
    for seed in 0..seeds(6) {
        craft_planes::root(|cx| {
            let mut rng = Rng::new(seed);
            let syntax = Syntax::new(cx, rust::language(), rust::HIGHLIGHTS, functions(12)).unwrap();
            for step in 0..40 {
                let (range, with) = random_edit(&mut rng, syntax.document().text(), &["{", "}", "fn g() {}", "\"s\"", "// c\n", "0x1f", "'a", "Vec<u8>"]);
                syntax.edit(cx, range, &with);
                let got = cx[syntax.spans()].clone();
                let doc = syntax.document();
                let fresh = Document::parse(rust::language(), doc.text());
                assert_eq!(*got, h.spans(fresh.tree(), doc.text()), "seed {seed} step {step}");
            }
        });
    }
}

#[test]
fn changed_nodes_as_members() {
    craft_planes::root(|cx| {
        let text = functions(5);
        let syntax = Syntax::new(cx, rust::language(), rust::HIGHLIGHTS, text.clone()).unwrap();
        let ids: Vec<_> = syntax.document().tree().root().named_children().map(|n| n.id()).collect();
        let changed = syntax.changed();
        let runs = Rc::new(Cell::new(0));
        let asks: Vec<_> = ids.iter().map(|&id| { let runs = runs.clone(); cx.derive(move |cx| { runs.set(runs.get() + 1); changed.is(cx, &id) }) }).collect();
        assert!(asks.iter().all(|&a| !cx[a]));
        let before = runs.get();
        // An edit in the third function: the old nodes are not among the
        // made, so no asking rule runs again.
        let at = text.find("pub fn f2(").unwrap() + 7;
        let c = syntax.edit(cx, at..at, "x");
        assert!(asks.iter().all(|&a| !cx[a]));
        assert_eq!(runs.get(), before, "no answer moved");
        // The new function node is among them.
        let doc = syntax.document();
        let new_f2 = doc.tree().root().named_children().find(|n| n.start() <= at && at < n.end()).unwrap().id();
        drop(doc);
        assert!(c.added.contains(&new_f2));
        let ask = cx.derive(move |cx| changed.is(cx, &new_f2));
        assert!(cx[ask]);
        // After an edit elsewhere it no longer is.
        syntax.edit(cx, 0..0, " ");
        assert!(!cx[ask]);
    });
}

/// Members of chunks an edit replaced are dropped once the spans no
/// longer read them: after many edits the family holds about the live
/// chunks, not every chunk ever made.
#[test]
fn members_of_gone_chunks_are_dropped() {
    craft_planes::root(|cx| {
        let text = functions(30);
        let syntax = Syntax::new(cx, rust::language(), rust::HIGHLIGHTS, text.clone()).unwrap();
        let _ = cx[syntax.spans()].clone();
        let live = |s: &Syntax| { let d = s.document(); s.highlighter().chunks(d.tree()).len() };
        let mut rng = Rng::new(3);
        let mut last = live(&syntax);
        for _ in 0..300 {
            // A space after a `;` or a newline: the code stays valid.
            let spots: Vec<usize> = syntax.document().text().match_indices([';', '\n']).map(|(i, _)| i + 1).collect();
            let at = spots[rng.below(spots.len())];
            syntax.edit(cx, at..at, " ");
            let _ = cx[syntax.spans()].clone();
            // At most the chunks of this tree and the last one's.
            assert!(syntax.kept() <= live(&syntax) + last, "kept {} for {} live chunks", syntax.kept(), live(&syntax));
            last = live(&syntax);
        }
        // An edit after the spans ran on this tree: what they no longer
        // read goes (a reparse makes a new root and the containers above
        // the edit, read until the spans run again).
        syntax.edit(cx, 0..0, " ");
        let _ = cx[syntax.spans()].clone();
        syntax.edit(cx, 0..1, "");
        let _ = cx[syntax.spans()].clone();
        assert!(syntax.kept() <= live(&syntax) + 4, "kept {} for {} live chunks", syntax.kept(), live(&syntax));
    });
}
