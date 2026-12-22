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

/// A walk from any node, at the corner the whole walk gives it, places its
/// subtree as the whole walk does: in a column of rows, a wrap of
/// centered boxes and a grid.
#[test]
fn a_walk_from_a_node_places_its_subtree_as_the_whole_walk() {
    use craft_flat::{Align, Grid};
    let window = [400 * PX, 600 * PX];
    let (mut tree, _) = list(30);
    let root = tree.root();
    let wrap = tree.add(root, None, Stack { axis: 0, gap: 3 * PX, wrap: Some(5 * PX), ..Stack::DEFAULT }).unwrap();
    for i in 0..12 {
        let item = Item { align: [Align::Center; 2], ..Item::default() };
        tree.add(wrap, None, craft_flat::Spec { decl: craft_flat::Decl::Leaf(Leaf { frame: Frame { size: [Size::Px((17 + i * 7) * PX + 3), Size::Px((5 + i % 4) * PX + 1)], ..Frame::DEFAULT }, content: None }), item }).unwrap();
    }
    let grid = tree.add(root, None, Grid { columns: 3, ..Grid::DEFAULT }).unwrap();
    for i in 0..7 { tree.add(grid, None, Leaf { frame: Frame { size: [Size::Px((10 + i) * PX), Size::Px(9 * PX)], ..Frame::DEFAULT }, content: None }).unwrap(); }
    tree.solve(window);
    let mut all = std::collections::BTreeMap::new();
    tree.walk(|n, r| { all.insert(n.slot(), (n, r)); });
    for (_, &(node, rect)) in &all {
        let mut seen = 0;
        tree.walk_from(node, [rect[0], rect[2]], |n, r| { seen += 1; assert_eq!(all[&n.slot()].1, r, "slot {} from {}", n.slot(), node.slot()); });
        assert!(seen >= 1);
    }
}

#[test]
fn a_staircase_found_by_bisection_is_the_one_greedy_breaking_gives() {
    use craft_flat::{break_lines, shape, shape_sized};
    let words: Vec<Len> = [30, 12, 45, 8, 8, 60, 21, 33, 5, 17].iter().map(|w| w * PX + 3).collect();
    let (space, line) = (4 * PX, 14 * PX);
    let exact = shape(|wrap| { let (lines, widest, next) = break_lines(&words, space, wrap); (widest, line * lines as Len, next) });
    let found = shape_sized(1000, |wrap| { let (lines, widest, _) = break_lines(&words, space, wrap.unwrap_or(Len::MAX)); [widest, line * lines as Len] }).unwrap();
    assert_eq!(found, exact);
    assert!(exact.len() > 5);
}

#[test]
fn staircases_found_by_bisection_equal_greedy_breaking_on_random_texts() {
    use craft_flat::{break_lines, shape, shape_sized};
    let mut seed = 7u64;
    let mut next = || { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (seed >> 33) as i64 };
    let (mut all_calls, mut all_steps) = (0, 0);
    for _ in 0..300 {
        let n = 1 + next() % 30;
        let words: Vec<Len> = (0..n).map(|_| (next() % 80) * PX + next() % PX).collect();
        let (space, line) = ((next() % 8) * PX, 14 * PX);
        let mut calls = 0;
        let exact = shape(|wrap| { let (lines, widest, next) = break_lines(&words, space, wrap); (widest, line * lines as Len, next) });
        let found = shape_sized(4096, |wrap| { calls += 1; let (lines, widest, _) = break_lines(&words, space, wrap.unwrap_or(Len::MAX)); [widest, line * lines as Len] }).unwrap();
        assert_eq!(found, exact, "{words:?} {space}");
        all_calls += calls;
        all_steps += exact.len();
    }
    println!("{all_calls} measures for {all_steps} steps");
    assert!(all_calls <= 6 * all_steps, "{all_calls} measures for {all_steps} steps");
}

/// A root that fits its content grows with a new child: the children that
/// fill across it (virtual, following its room) and theirs are laid out
/// again, as from scratch.
#[test]
fn a_root_grown_by_a_child_gives_its_fills_their_room() {
    use craft_flat::{Decl, Spec};
    let stack = |axis, size: [Size; 2], pad: i64| Spec { decl: Decl::Stack(Stack { frame: Frame { size, padding: [[pad * PX; 2]; 2], ..Frame::DEFAULT }, axis, ..Stack::DEFAULT }), item: Item::default() };
    let window = [800 * PX, 600 * PX];
    let (mut tree, root) = Tree::new(stack(1, [Size::Fit, Size::Fit], 1));
    let row = tree.add(root, None, stack(0, [Size::Fill, Size::Fit], 2)).unwrap();
    let inner = tree.add(row, None, stack(0, [Size::Fill, Size::Fit], 1)).unwrap();
    tree.solve(window);
    tree.add(root, None, stack(0, [Size::Fit, Size::Fit], 3)).unwrap();
    tree.solve(window);
    let incremental = [tree.size_of(row), tree.size_of(inner)];
    tree.solve_from_scratch(window);
    assert_eq!(incremental, [tree.size_of(row), tree.size_of(inner)]);
    assert_eq!(incremental[1][0], 2 * PX);
}

#[test]
fn nested_visibility_batches_keep_mixed_fill_shares_equal_to_a_fresh_solve() {
    let window = [520 * PX, 720 * PX];
    let (mut tree, root) = Tree::new(Stack { frame: Frame { size: [Size::Fill; 2], ..Frame::DEFAULT }, ..Stack::DEFAULT });
    let group = |hidden| Stack { frame: Frame { hidden, ..Frame::DEFAULT }, ..Stack::DEFAULT };
    let row = |hidden| Stack { axis: 0, gap: 5 * PX, ..group(hidden) };
    let sidebar = tree.add(root, None, group(false)).unwrap();
    let mut rows = Vec::new();
    for _ in 0..24 {
        let entry = tree.add(sidebar, None, row(false)).unwrap();
        rows.push(entry);
        for size in [Size::Px(30 * PX), Size::Fill, Size::Px(10 * PX), Size::Fill] {
            let frame = Frame { size: [size, Size::Px(24 * PX)], ..Frame::DEFAULT };
            tree.add(entry, None, Leaf { frame, content: None }).unwrap();
        }
    }
    let snapshot = |tree: &Tree| {
        let mut rects = Vec::new();
        tree.walk(|node, rect| rects.push((node.slot(), rect)));
        rects
    };
    tree.solve(window);
    let shown = snapshot(&tree);
    for hidden in [true, false, true, false] {
        // Several roots overlap, and the same root changes twice before
        // the solve. The final visible children must receive equal shares.
        assert!(tree.set(sidebar, group(hidden)));
        for &entry in &rows {
            assert!(tree.set(entry, row(hidden)));
            assert!(tree.set(entry, row(!hidden)));
            assert!(tree.set(entry, row(hidden)));
        }
        let mut changed = Vec::new();
        tree.solve_changes(window, &mut changed);
        assert!(changed.windows(2).all(|pair| pair[0] < pair[1]));
        let actual = snapshot(&tree);
        if !hidden { assert_eq!(actual, shown); }
        tree.solve_from_scratch(window);
        assert_eq!(actual, snapshot(&tree));
    }
}
