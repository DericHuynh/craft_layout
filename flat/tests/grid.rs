//! Grids by their declarations: items spanning and placed, row templates,
//! a subgrid on its parent's rows, and the tracks and cells laid out.

use craft_flat::{Decl, Frame, Grid, Item, Leaf, Len, Node, PX, Size, Spec, Stack, Track, Tracks, Tree};

/// A `w` by `h` px leaf in a grid: `span` columns and rows, from `start`.
fn leaf(w: i64, h: i64, span: [u16; 2], start: [u16; 2]) -> Spec {
    let frame = Frame { size: [Size::Px(w * PX), Size::Px(h * PX)], ..Frame::DEFAULT };
    Spec { decl: Decl::Leaf(Leaf { frame, content: None }), item: Item { span, start, ..Item::default() } }
}

/// Each node's rect, `[left, right, top, bottom]` in window coordinates.
fn rects(tree: &Tree) -> std::collections::BTreeMap<usize, [Len; 4]> {
    let mut all = std::collections::BTreeMap::new();
    tree.walk(|n: Node, r| { all.insert(n.slot(), r); });
    all
}

fn px(tracks: &[[Len; 2]]) -> Vec<[i64; 2]> { tracks.iter().map(|t| t.map(|l| l / PX)).collect() }

/// A spanning item takes its columns; an item placed at a column and row
/// takes them first; the rest follow in order where they fit.
#[test]
fn items_span_and_are_placed_on_the_templates_tracks() {
    let (mut tree, root) = Tree::new(Stack::DEFAULT);
    let grid = tree.add(root, None, Grid {
        frame: Frame { size: [Size::Px(200 * PX), Size::Px(100 * PX)], ..Frame::DEFAULT },
        template: Tracks::new(&[Track::Px(20 * PX), Track::Fr(1), Track::Fr(1)]),
        rows: Tracks::new(&[Track::Px(10 * PX), Track::Fr(1)]),
        ..Grid::DEFAULT
    }).unwrap();
    let wide = tree.add(grid, None, leaf(5, 5, [2, 1], [0, 0])).unwrap();
    let placed = tree.add(grid, None, leaf(5, 5, [1, 1], [1, 2])).unwrap();
    let next = tree.add(grid, None, leaf(5, 5, [1, 1], [0, 0])).unwrap();
    tree.solve([400 * PX, 400 * PX]);
    let [columns, rows] = tree.grid_tracks(grid).unwrap();
    assert_eq!(px(&columns), [[0, 20], [20, 110], [110, 200]]);
    assert_eq!(px(&rows), [[0, 10], [10, 100]]);
    assert_eq!(tree.grid_cell(wide), Some([0, 0]));
    assert_eq!(tree.grid_cell(placed), Some([0, 1]));
    assert_eq!(tree.grid_cell(next), Some([2, 0]));
    let r = rects(&tree);
    assert_eq!([r[&placed.slot()][0], r[&placed.slot()][2]], [0, 10 * PX]);
    assert_eq!([r[&next.slot()][0], r[&next.slot()][2]], [110 * PX, 0]);
}

/// A subgrid's rows are the rows of its parent it spans, with its parent's
/// gap: its items line up with its siblings.
#[test]
fn a_subgrid_lays_its_items_on_its_parents_rows() {
    let (mut tree, root) = Tree::new(Stack::DEFAULT);
    let outer = tree.add(root, None, Grid {
        frame: Frame { size: [Size::Px(100 * PX), Size::Px(100 * PX)], ..Frame::DEFAULT },
        columns: 2,
        gap: [0, 4 * PX],
        rows: Tracks::new(&[Track::Px(30 * PX), Track::Fr(1)]),
        ..Grid::DEFAULT
    }).unwrap();
    let sibling = tree.add(outer, None, leaf(5, 5, [1, 1], [1, 2])).unwrap();
    let inner = tree.add(outer, None, Spec {
        decl: Decl::Grid(Grid { columns: 1, gap: [0, 50 * PX], subgrid_rows: true, ..Grid::DEFAULT }),
        item: Item { span: [1, 2], start: [2, 1], ..Item::default() },
    }).unwrap();
    let first = tree.add(inner, None, leaf(5, 5, [1, 1], [0, 0])).unwrap();
    let second = tree.add(inner, None, leaf(5, 5, [1, 1], [0, 0])).unwrap();
    tree.solve([400 * PX, 400 * PX]);
    assert_eq!(tree.grid_cell(inner), Some([1, 0]));
    assert_eq!(px(&tree.grid_tracks(outer).unwrap()[1]), [[0, 30], [34, 100]]);
    let rows = tree.grid_tracks(inner).unwrap()[1].clone();
    assert_eq!(rows[1][0] - rows[0][0], 34 * PX);
    let r = rects(&tree);
    assert_eq!(r[&first.slot()][2], r[&inner.slot()][2]);
    assert_eq!(r[&second.slot()][2], r[&sibling.slot()][2]);
}

/// Lanes over a template: each item takes the lanes that end highest, and
/// is as wide as their tracks; a square is as tall as its lane is wide, so
/// the next item's lane follows from the widths before it.
#[test]
fn lanes_over_a_template_size_each_item_by_its_lane() {
    let (mut tree, root) = Tree::new(Stack::DEFAULT);
    let grid = tree.add(root, None, Grid {
        frame: Frame { size: [Size::Px(300 * PX), Size::Fit], ..Frame::DEFAULT },
        template: Tracks::new(&[Track::Px(100 * PX), Track::Px(200 * PX)]),
        lanes: true,
        ..Grid::DEFAULT
    }).unwrap();
    let square = Frame { size: [Size::Fill, Size::Aspect(PX)], ..Frame::DEFAULT };
    let items: Vec<Node> = (0..5).map(|_| tree.add(grid, None, Leaf { frame: square, content: None }).unwrap()).collect();
    tree.solve([400 * PX, 600 * PX]);
    let r = rects(&tree);
    let at = |n: Node| r[&n.slot()].map(|l| l / PX);
    assert_eq!(at(items[0]), [0, 100, 0, 100]);
    assert_eq!(at(items[1]), [100, 300, 0, 200]);
    assert_eq!(at(items[2]), [0, 100, 100, 200], "the narrow lane ended first");
    assert_eq!(at(items[3]), [0, 100, 200, 300], "a tie: the earliest lane");
    assert_eq!(at(items[4]), [100, 300, 200, 400], "the wide lane ended first");
    assert_eq!(tree.size_of(grid)[1], 400 * PX, "the tallest lane");
    // Laid out again from scratch, the same.
    tree.solve_from_scratch([400 * PX, 600 * PX]);
    assert_eq!(rects(&tree), r);
}
