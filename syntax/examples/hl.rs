//! Where highlighting's time goes: `hl <file.rs>`.
use craft_syntax::highlight::{paint, Highlighter};
use craft_syntax::{langs::rust, Document};
use std::time::Instant;

fn main() {
    let text = std::fs::read_to_string(std::env::args().nth(1).unwrap()).unwrap();
    let doc = Document::parse(rust::language(), text.as_str());
    let tree = doc.tree();
    let h = Highlighter::new(rust::language(), rust::HIGHLIGHTS).unwrap();
    let t = Instant::now();
    let mut n = 0;
    let mut stack = vec![tree.root()];
    while let Some(x) = stack.pop() { n += 1; stack.extend(x.children().map(|(c, _)| c)); }
    println!("walk {n} nodes: {:?}", t.elapsed());
    let t = Instant::now();
    let m = h.query().matches(tree, &text);
    println!("matches {}: {:?}", m.len(), t.elapsed());
    let t = Instant::now();
    let chunks = h.chunks(tree);
    println!("chunks {}: {:?}", chunks.len(), t.elapsed());
    let t = Instant::now();
    let caps: Vec<_> = chunks.iter().map(|c| h.chunk_captures(tree.node(c.node).unwrap(), c.whole, &text)).collect();
    println!("chunk captures {}: {:?}", caps.iter().map(Vec::len).sum::<usize>(), t.elapsed());
    let t = Instant::now();
    let spans = paint(chunks.iter().zip(caps.iter().map(|v| &v[..])));
    println!("paint {}: {:?}", spans.len(), t.elapsed());
}
