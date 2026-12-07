//! How much an edit costs a solve: a list of rows, as a UI's, edited one row
//! at a time, laid out again only where the edit reaches.

use craft_flat::{Frame, Leaf, Len, PX, Size, Stack, Text, Tree, Item};

/// A column of `n` rows, each a wrapping text that fills the row and a
/// 24 px icon, in a 400 px window.
fn list(n: usize) -> (Tree, Vec<craft_flat::Node>) {
    let (mut tree, root) = Tree::new(Stack { frame: Frame { size: [Size::Fill, Size::Fill], ..Frame::DEFAULT }, ..Stack::DEFAULT });
    let column = tree.add(root, None, Stack::DEFAULT).unwrap();
    let mut texts = Vec::new();
    for i in 0..n {
        let row = tree.add(column, None, Stack { axis: 0, gap: 8 * PX, ..Stack::DEFAULT }).unwrap();
        let words: Vec<Len> = (0..4 + i % 5).map(|w| PX * (20 + ((i + w) % 30) as i64)).collect();
        texts.push(tree.add_text(row, None, Text { frame: Frame { size: [Size::Fill, Size::Fit], ..Frame::DEFAULT }, ..Text::DEFAULT }, Item::default(), &words).unwrap());
        tree.add(row, None, Leaf { frame: Frame { size: [Size::Px(24 * PX), Size::Px(24 * PX)], ..Frame::DEFAULT }, content: None }).unwrap();
    }
    (tree, texts)
}

#[test]
fn an_edit_lays_out_what_it_reaches() {
    let window = [400 * PX, 600 * PX];
    let (mut tree, texts) = list(1000);
    let all = tree.solve(window);
    // A text edited to as many lines: its row keeps its height, so nothing
    // above or beside it is laid out again.
    let words = tree.words(texts[500]);
    let mut same = words.clone();
    same[0] += PX;
    tree.set_words(texts[500], &same);
    let edited = tree.solve(window);
    // A text edited to more lines: its row grows, and the column's height
    // with it, but no other row.
    let long: Vec<Len> = (0..40).map(|w| PX * (30 + w % 7)).collect();
    tree.set_words(texts[700], &long);
    let grown = tree.solve(window);
    println!("full solve: {all} nodes; an edit to as many lines: {edited}; to more lines: {grown}");
    assert!(edited <= 4, "{edited}");
    assert!(grown <= 8, "{grown}");
    // As a solve from scratch gives it.
    let incremental: Vec<[Len; 2]> = texts.iter().map(|&t| tree.size_of(t)).collect();
    tree.solve_from_scratch(window);
    assert_eq!(incremental, texts.iter().map(|&t| tree.size_of(t)).collect::<Vec<_>>());
}
