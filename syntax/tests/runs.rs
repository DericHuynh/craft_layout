//! Long lists are kept as balanced runs: a reparse equals a fresh parse,
//! reuses O(log n) pieces of a long list, keeps it balanced over many
//! edits, and reports the root's children as splices that replay.

mod common;
use common::*;
use craft_syntax::langs::{json, rust};
use craft_syntax::{Document, NodeId, Splice};

/// `n` Rust functions, with doc comments between them.
fn functions(n: usize) -> String {
    let mut s = String::from("//! Many functions.\n");
    for i in 0..n {
        s.push_str(&format!("/// Number {i}.\nfn f{i}(x: u32) -> u32 {{ let y = x + {i}; y * 2 }}\n// after {i}\n"));
    }
    s
}

fn json_array(n: usize) -> String {
    let mut s = String::from("[");
    for i in 0..n { if i > 0 { s.push_str(", "); } if i % 3 == 0 { s.push_str(&format!("{{\"k\": {i}}}")); } else { s.push_str(&i.to_string()); } }
    s.push(']');
    s
}

#[test]
fn long_lists_reparse_to_a_fresh_parse() {
    for seed in 0..seeds(4) {
        check_random_edits(&rust::language(), &functions(300), &["fn g() {}", "}", "{", "// c\n", "/* x */", ";", "x", "\n"], seed, 60);
        check_random_edits(&json::language(), &json_array(2000), &["1", ",", "[", "]", "{\"a\": 2}", " ", "\""], seed, 60);
    }
}

#[test]
fn a_keystroke_in_a_long_list_reuses_few_pieces() {
    let text = functions(5000);
    let mut doc = Document::parse(rust::language(), text.as_str());
    let (kids, deepest, runs) = doc.tree().shape();
    assert!(runs > 5000 / 16, "runs {runs}");
    assert!(kids < 64 && deepest <= 4, "root kids {kids}, deepest {deepest}");
    // Inside a name, so the text stays valid.
    let at = text.find("fn f2500(").unwrap() + "fn f2500(x: u32) -> u32 { let ".len();
    for i in 0..10 {
        if i % 2 == 0 { doc.edit(at..at, "z"); } else { doc.edit(at..at + 1, ""); }
        let c = doc.reparse();
        assert!(c.reused < 200, "reused {} pieces", c.reused);
        assert!(c.added.len() < 60, "made {} nodes", c.added.len());
    }
    let fresh = Document::parse(rust::language(), doc.text());
    assert_eq!(doc.tree().to_sexp(), fresh.tree().to_sexp());
}

#[test]
fn many_edits_keep_lists_balanced() {
    let mut rng = Rng::new(11);
    let mut doc = Document::parse(json::language(), json_array(20_000));
    for step in 0..400 {
        // Insertions and deletions of whole elements, anywhere.
        let text = doc.text().to_string();
        let commas: Vec<usize> = text.match_indices(", ").map(|(i, _)| i).collect();
        let at = commas[rng.below(commas.len())];
        if rng.chance(0.5) {
            let n = 1 + rng.below(40);
            let ins: String = (0..n).map(|k| format!(", {k}")).collect();
            doc.edit(at..at, &ins);
        } else {
            let next = text[at + 2..].find(", ").map_or(text.len() - 1, |j| at + 2 + j);
            doc.edit(at..next, "");
        }
        let c = doc.reparse();
        assert!(c.reused < 600, "step {step}: reused {}", c.reused);
        let (kids, deepest, _) = doc.tree().shape();
        assert!(kids < 200 && deepest <= 8, "step {step}: root kids {kids}, deepest {deepest}");
    }
    let fresh = Document::parse(json::language(), doc.text());
    assert_eq!(doc.tree().to_sexp(), fresh.tree().to_sexp());
}

/// The ids of the top level's list: the document's only child (JSON's
/// array) or the root's children (Rust).
fn top(doc: &Document) -> Vec<NodeId> { doc.tree().root().children().map(|(c, _)| c.id()).collect() }

#[test]
fn root_splices_replay() {
    let mut rng = Rng::new(3);
    let mut doc = Document::parse(rust::language(), functions(400));
    let mut list = top(&doc);
    for step in 0..150 {
        let (range, with) = random_edit(&mut rng, doc.text(), &["fn g() {}\n", "/// d\n", "}", "{", "struct S;", "\n"]);
        doc.edit(range, &with);
        let c = doc.reparse();
        for s in c.top {
            match s { Splice::Out(i) => { list.remove(i); } Splice::In(i, id) => list.insert(i, id) }
        }
        assert_eq!(list, top(&doc), "step {step}");
    }
}

#[test]
fn walks_through_runs_agree() {
    let mut doc = Document::parse(json::language(), json_array(3000));
    let mut rng = Rng::new(5);
    for round in 0..6 {
        let tree = doc.tree();
        let array = tree.root().children().next().unwrap().0;
        let kids: Vec<_> = array.children().collect();
        assert_eq!(kids.len(), array.child_count());
        for (k, _) in &kids { assert_eq!(k.parent().map(|p| p.id()), Some(array.id())); }
        for _ in 0..200 {
            let at = rng.below(doc.text().len() + 2);
            let want: Vec<_> = kids.iter().filter(|(c, _)| c.end() > at).map(|(c, f)| (c.id(), *f)).collect();
            let got: Vec<_> = array.children_from(at).map(|(c, f)| (c.id(), f)).collect();
            assert_eq!(got, want, "round {round} at {at}");
        }
        check_ids(tree);
        let (range, with) = random_edit(&mut rng, doc.text(), &[", 7", "[1, 2]", ","]);
        doc.edit(range, &with);
        doc.reparse();
    }
}
