//! `Node::children_from` agrees with walking the children from the start,
//! on fresh trees and after reparses.

mod common;
use common::*;
use craft_syntax::langs::{json, rust};
use craft_syntax::{Document, Node};

/// Checks every node of the tree at a few bytes in and around it.
fn check(doc: &Document) {
    let mut stack = vec![doc.tree().root()];
    while let Some(n) = stack.pop() {
        let all: Vec<Node> = n.children().map(|(c, _)| c).collect();
        let lo = all.first().map_or(n.start(), |c| c.end().saturating_sub(c.end() - c.start() + 1));
        for at in [0, lo, n.start(), (n.start() + n.end()) / 2, n.end().saturating_sub(1), n.end(), n.end() + 1] {
            let want: Vec<(usize, usize, u16)> = all.iter().filter(|c| c.end() > at).map(|c| (c.start(), c.end(), c.kind_id())).collect();
            let got: Vec<(usize, usize, u16)> = n.children_from(at).map(|(c, _)| (c.start(), c.end(), c.kind_id())).collect();
            assert_eq!(got, want, "{:?} from {at}", n);
        }
        stack.extend(all);
    }
}

#[test]
fn children_from_agrees_with_children() {
    for (lang, start) in [(json::language(), r#"{"a": [1, {"b": null}, "x"], "c": {"d": [true, false]}}"#), (rust::language(), "fn f(a: u8) -> u8 {\n    let x = [1, 2];\n    a + x[0] // two\n}\nstruct S { x: u8 }\n")] {
        for seed in 0..seeds(20) {
            let mut rng = Rng::new(seed);
            let mut doc = Document::parse(lang.clone(), start);
            check(&doc);
            for _ in 0..20 {
                let (range, with) = random_edit(&mut rng, doc.text(), &["{", "}", "[", "]", ",", "1", " ", "\n", "x"]);
                doc.edit(range, &with);
                doc.reparse();
                check(&doc);
            }
        }
    }
}
