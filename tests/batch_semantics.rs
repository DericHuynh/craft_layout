//! Checks that the Batch solver produces the geometry a layout author would
//! expect, using hand-computed rectangles rather than comparing against the
//! default solver. Every scenario runs the Batch scheduler itself: the first
//! `solve_layout*` call is served by the default solver, so `solve`
//! invalidates and solves again, and asserts that the Batch graph did the work.
use craft_layout::{BoxRules, ChildrenParams, ItemParams, Measure, NodeParams};
use craft_layout::Factor;
use craft_layout::Lu;

use craft_layout::{
    measure_monospace_text, Anchor, Arrange, Axis, BatchLayoutStats, ChildId, ChildrenLayout,
    Destination, LayoutParams, LayoutTree, MainAxisCellSize, NodeId, Pos, Size,
    TextContent, Xy,
};

type Tree = LayoutTree<&'static str>;

const WINDOW: Xy<Lu> = Xy { x: Lu::px(800), y: Lu::px(600) };
const CHAR: Lu = Lu::from_px(7.2);
const LINE: Lu = Lu::from_px(14.4);

/// Solves with the Batch API until the Batch graph has computed the frame.
fn solve(tree: &mut Tree, window: Xy<Lu>) -> BatchLayoutStats {
    let mut stats = tree.solve_layout_with_measure(window, measure_monospace_text).unwrap();
    if stats == BatchLayoutStats::default() {
        tree.invalidate();
        stats = tree.solve_layout_with_measure(window, measure_monospace_text).unwrap();
        assert!(stats.rebuilt_graph && stats.computed > 0, "Batch graph did not run: {stats:?}");
    }
    assert!(tree.warnings().is_empty(), "unexpected warnings: {:?}", tree.warnings());
    stats
}

/// Solves an edited frame. It must stay on the Batch path.
fn resolve(tree: &mut Tree, window: Xy<Lu>) -> BatchLayoutStats {
    let stats = tree.solve_layout_with_measure(window, measure_monospace_text).unwrap();
    assert!(tree.warnings().is_empty(), "unexpected warnings: {:?}", tree.warnings());
    stats
}

/// `[x0, y0, x1, y1]` in absolute coordinates.
fn rect(tree: &Tree, node: &NodeId) -> [Lu; 4] {
    let r = tree.layout(node).unwrap();
    [r.x[0], r.y[0], r.x[1], r.y[1]]
}

#[track_caller]
fn assert_rect(tree: &Tree, node: &NodeId, expected: [Lu; 4]) {
    let actual = rect(tree, node);
    let close = actual.iter().zip(expected).all(|(a, e)| (*a - e).abs() < Lu::from_px(1e-3));
    assert!(close, "expected {expected:?}, got {actual:?}");
}

fn px(w: Lu, h: Lu) -> LayoutParams {
    LayoutParams { rules: BoxRules { size: Xy::new(Size::Pixels(w), Size::Pixels(h)), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }
}

/// Pins a root child to the window's top-left corner.
fn top_left(params: LayoutParams) -> LayoutParams {
    LayoutParams {
        item: ItemParams { position: Xy::new(Pos::Start, Pos::Start), anchor: Xy::new(Anchor::Start, Anchor::Start), ..params.item },
        ..params
    }
}

fn stack(axis: Axis, arrange: Arrange, spacing: Lu, size: Xy<Size>) -> LayoutParams {
    LayoutParams {
        rules: BoxRules { size, ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis, arrange, spacing, lines: None }, ..LayoutParams::DEFAULT.layout },
        ..LayoutParams::DEFAULT
    }
}

fn pad(params: LayoutParams, all: Lu) -> LayoutParams {
    LayoutParams { rules: BoxRules { padding: Xy::new([all; 2], [all; 2]), ..params.rules }, ..params }
}

fn child(tree: &mut Tree, parent: &NodeId, params: LayoutParams) -> ChildId {
    tree.add_node(parent, params).unwrap()
}

#[test]
fn root_fills_window_and_default_child_is_centered() {
    let mut tree = Tree::new();
    let root = tree.root();
    let boxed = child(&mut tree, &root, px(Lu::px(200), Lu::px(100)));
    solve(&mut tree, WINDOW);
    assert_rect(&tree, &root, [Lu::ZERO, Lu::ZERO, Lu::px(800), Lu::px(600)]);
    // Default position and anchor are Center.
    assert_rect(&tree, &boxed, [Lu::px(300), Lu::px(250), Lu::px(500), Lu::px(350)]);
}

#[test]
fn free_placement_positions_and_anchors() {
    let mut tree = Tree::new();
    let root = tree.root();
    let at = |x, y, ax, ay| LayoutParams {
        item: ItemParams { position: Xy::new(x, y), anchor: Xy::new(ax, ay), ..(px(Lu::px(100), Lu::px(50))).item },
        ..px(Lu::px(100), Lu::px(50))
    };
    let tl = child(&mut tree, &root, at(Pos::Start, Pos::Start, Anchor::Start, Anchor::Start));
    let br = child(&mut tree, &root, at(Pos::End, Pos::End, Anchor::End, Anchor::End));
    let pixel = child(&mut tree, &root, at(Pos::Pixels(Lu::px(40)), Pos::Pixels(Lu::px(30)), Anchor::Start, Anchor::Start));
    let frac = child(&mut tree, &root, at(Pos::Frac(Factor::from_f64(0.25)), Pos::Frac(Factor::HALF), Anchor::Start, Anchor::Center));
    solve(&mut tree, WINDOW);
    assert_rect(&tree, &tl, [Lu::ZERO, Lu::ZERO, Lu::px(100), Lu::px(50)]);
    assert_rect(&tree, &br, [Lu::px(700), Lu::px(550), Lu::px(800), Lu::px(600)]);
    assert_rect(&tree, &pixel, [Lu::px(40), Lu::px(30), Lu::px(140), Lu::px(80)]);
    assert_rect(&tree, &frac, [Lu::px(200), Lu::px(275), Lu::px(300), Lu::px(325)]);
}

#[test]
fn row_divides_free_space_by_fill_weight() {
    let mut tree = Tree::new();
    let root = tree.root();
    let row = child(
        &mut tree,
        &root,
        top_left(pad(stack(Axis::X, Arrange::Start, Lu::px(10), Xy::new(Size::Pixels(Lu::px(500)), Size::Pixels(Lu::px(100)))), Lu::px(20))),
    );
    let row_id: NodeId = (*row).clone();
    let a = child(&mut tree, &row_id, LayoutParams { rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(50)), Size::Fill), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT });
    let b = child(&mut tree, &row_id, LayoutParams::DEFAULT);
    let c = child(&mut tree, &row_id, LayoutParams { item: ItemParams { fill_weight: Factor::whole(3), ..LayoutParams::DEFAULT.item }, ..LayoutParams::DEFAULT });
    let d = child(&mut tree, &row_id, LayoutParams { rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(30)), Size::Fill), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT });
    solve(&mut tree, WINDOW);
    // Inner width 460, three gaps of 10, fixed 80: 350 free, split 1:3.
    assert_rect(&tree, &row, [Lu::ZERO, Lu::ZERO, Lu::px(500), Lu::px(100)]);
    assert_rect(&tree, &a, [Lu::px(20), Lu::px(20), Lu::px(70), Lu::px(80)]);
    assert_rect(&tree, &b, [Lu::px(80), Lu::px(20), Lu::from_px(167.5), Lu::px(80)]);
    assert_rect(&tree, &c, [Lu::from_px(177.5), Lu::px(20), Lu::px(440), Lu::px(80)]);
    assert_rect(&tree, &d, [Lu::px(450), Lu::px(20), Lu::px(480), Lu::px(80)]);
}

#[test]
fn arrange_modes_distribute_free_space() {
    // A 300 px row with three 50 px children leaves 150 px free.
    let cases = [
        (Arrange::Start, [Lu::ZERO, Lu::px(50), Lu::px(100)]),
        (Arrange::End, [Lu::px(150), Lu::px(200), Lu::px(250)]),
        (Arrange::Center, [Lu::px(75), Lu::px(125), Lu::px(175)]),
        (Arrange::SpaceBetween, [Lu::ZERO, Lu::px(125), Lu::px(250)]),
        (Arrange::SpaceAround, [Lu::px(25), Lu::px(125), Lu::px(225)]),
        (Arrange::SpaceEvenly, [Lu::from_px(37.5), Lu::px(125), Lu::from_px(212.5)]),
    ];
    for (arrange, starts) in cases {
        let mut tree = Tree::new();
        let root = tree.root();
        let row = child(&mut tree, &root, top_left(stack(Axis::X, arrange, Lu::ZERO, Xy::new(Size::Pixels(Lu::px(300)), Size::Pixels(Lu::px(40))))));
        let row_id: NodeId = (*row).clone();
        let kids: Vec<_> = (0..3).map(|_| child(&mut tree, &row_id, px(Lu::px(50), Lu::px(40)))).collect();
        solve(&mut tree, WINDOW);
        for (kid, start) in kids.iter().zip(starts) {
            let r = rect(&tree, kid);
            assert!((r[0] - start).abs() < Lu::from_px(1e-3), "{arrange:?}: expected x {start}, got {r:?}");
        }
    }
}

#[test]
fn fit_content_column_wraps_children_and_centers_cross_axis() {
    let mut tree = Tree::new();
    let root = tree.root();
    let col = child(
        &mut tree,
        &root,
        top_left(pad(stack(Axis::Y, Arrange::Start, Lu::px(5), Xy::new(Size::FitContent, Size::FitContent)), Lu::px(10))),
    );
    let col_id: NodeId = (*col).clone();
    let wide = child(&mut tree, &col_id, px(Lu::px(100), Lu::px(20)));
    let narrow = child(&mut tree, &col_id, px(Lu::px(60), Lu::px(30)));
    let left = child(&mut tree, &col_id, LayoutParams { item: ItemParams { position: Xy::new(Pos::Start, Pos::Center), anchor: Xy::new(Anchor::Start, Anchor::Center), ..(px(Lu::px(40), Lu::px(10))).item }, ..px(Lu::px(40), Lu::px(10)) });
    solve(&mut tree, WINDOW);
    assert_rect(&tree, &col, [Lu::ZERO, Lu::ZERO, Lu::px(120), Lu::px(90)]);
    assert_rect(&tree, &wide, [Lu::px(10), Lu::px(10), Lu::px(110), Lu::px(30)]);
    assert_rect(&tree, &narrow, [Lu::px(30), Lu::px(35), Lu::px(90), Lu::px(65)]);
    assert_rect(&tree, &left, [Lu::px(10), Lu::px(70), Lu::px(50), Lu::px(80)]);
}

#[test]
fn frac_is_a_fraction_of_the_parent_content_box() {
    let mut tree = Tree::new();
    let root = tree.root();
    let panel = child(&mut tree, &root, top_left(pad(px(Lu::px(400), Lu::px(200)), Lu::px(20))));
    let panel_id: NodeId = (*panel).clone();
    let quarter = child(&mut tree, &panel_id, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Frac(Factor::from_f64(0.25)), Size::Frac(Factor::HALF)), ..LayoutParams::DEFAULT.rules },
        item: ItemParams { position: Xy::new(Pos::Start, Pos::Start), anchor: Xy::new(Anchor::Start, Anchor::Start), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    });
    solve(&mut tree, WINDOW);
    // Fractions apply to the parent's content box (360x160), placed inside the padding.
    assert_rect(&tree, &quarter, [Lu::px(20), Lu::px(20), Lu::px(110), Lu::px(100)]);
}

#[test]
fn max_size_caps_fill_and_redistributes() {
    let mut tree = Tree::new();
    let root = tree.root();
    let row = child(&mut tree, &root, top_left(stack(Axis::X, Arrange::Start, Lu::ZERO, Xy::new(Size::Pixels(Lu::px(400)), Size::Pixels(Lu::px(40))))));
    let row_id: NodeId = (*row).clone();
    let capped = child(&mut tree, &row_id, LayoutParams { rules: BoxRules { max: Xy::new(Some(Size::Pixels(Lu::px(100))), None), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT });
    let rest = child(&mut tree, &row_id, LayoutParams::DEFAULT);
    solve(&mut tree, WINDOW);
    assert_rect(&tree, &capped, [Lu::ZERO, Lu::ZERO, Lu::px(100), Lu::px(40)]);
    assert_rect(&tree, &rest, [Lu::px(100), Lu::ZERO, Lu::px(400), Lu::px(40)]);
}

#[test]
fn min_size_floors_fill() {
    let mut tree = Tree::new();
    let root = tree.root();
    let row = child(&mut tree, &root, top_left(stack(Axis::X, Arrange::Start, Lu::ZERO, Xy::new(Size::Pixels(Lu::px(400)), Size::Pixels(Lu::px(40))))));
    let row_id: NodeId = (*row).clone();
    let floored = child(&mut tree, &row_id, LayoutParams { rules: BoxRules { min: Xy::new(Some(Size::Pixels(Lu::px(300))), None), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT });
    let rest = child(&mut tree, &row_id, LayoutParams::DEFAULT);
    solve(&mut tree, WINDOW);
    assert_rect(&tree, &floored, [Lu::ZERO, Lu::ZERO, Lu::px(300), Lu::px(40)]);
    assert_rect(&tree, &rest, [Lu::px(300), Lu::ZERO, Lu::px(400), Lu::px(40)]);
}

#[test]
fn aspect_ratio_follows_other_axis() {
    let mut tree = Tree::new();
    let root = tree.root();
    let row = child(&mut tree, &root, top_left(stack(Axis::X, Arrange::Start, Lu::ZERO, Xy::new(Size::FitContent, Size::Pixels(Lu::px(120))))));
    let row_id: NodeId = (*row).clone();
    let thumb = child(&mut tree, &row_id, LayoutParams { rules: BoxRules { size: Xy::new(Size::AspectRatio(Factor::from_f64(1.5)), Size::Fill), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT });
    solve(&mut tree, WINDOW);
    let r = rect(&tree, &thumb);
    assert_eq!(r[3] - r[1], Lu::px(120));
    // Width / height = 1.5 is the conventional reading.
    assert!((r[2] - r[0] - Lu::px(180)).abs() < Lu::from_px(1e-3), "aspect width {}", r[2] - r[0]);
    assert_rect(&tree, &row, [Lu::ZERO, Lu::ZERO, Lu::px(180), Lu::px(120)]);
}

#[test]
fn wrapping_text_reflows_with_width() {
    // 10 words of 4 letters: "word word ..." is 49 chars on one line.
    const TEXT: &str = "word word word word word word word word word word";
    let mut tree = Tree::new();
    let root = tree.root();
    let col = child(&mut tree, &root, top_left(stack(Axis::Y, Arrange::Start, Lu::ZERO, Xy::new(Size::Pixels(Lu::px(200)), Size::FitContent))));
    let col_id: NodeId = (*col).clone();
    let para = tree.add_node_with_context(&col_id, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), ..LayoutParams::DEFAULT.rules },
        measure: Measure { text: TextContent::Wrapping, ..LayoutParams::DEFAULT.measure },
        ..LayoutParams::DEFAULT
    }, TEXT).unwrap();
    solve(&mut tree, WINDOW);
    // 200 / 7.2 = 27 chars per line: 5 words (24 chars) per line, 2 lines.
    assert_rect(&tree, &para, [Lu::ZERO, Lu::ZERO, Lu::px(200), Lu::px(2) * LINE]);
    assert_rect(&tree, &col, [Lu::ZERO, Lu::ZERO, Lu::px(200), Lu::px(2) * LINE]);

    // Narrow the column: 100 / 7.2 = 13 chars, 2 words (9 chars) per line, 5 lines.
    tree.update_node_params(&col_id, top_left(stack(Axis::Y, Arrange::Start, Lu::ZERO, Xy::new(Size::Pixels(Lu::px(100)), Size::FitContent)))).unwrap();
    resolve(&mut tree, WINDOW);
    assert_rect(&tree, &para, [Lu::ZERO, Lu::ZERO, Lu::px(100), Lu::px(5) * LINE]);
    assert_rect(&tree, &col, [Lu::ZERO, Lu::ZERO, Lu::px(100), Lu::px(5) * LINE]);
}

#[test]
fn fixed_text_sizes_to_its_content() {
    let mut tree = Tree::new();
    let root = tree.root();
    let label = tree.add_node_with_context(&root, top_left(LayoutParams {
        rules: BoxRules { size: Xy::new(Size::FitContent, Size::FitContent), padding: Xy::new([Lu::px(4); 2], [Lu::px(2); 2]), ..LayoutParams::DEFAULT.rules },
        measure: Measure { text: TextContent::Fixed, ..LayoutParams::DEFAULT.measure },
        ..LayoutParams::DEFAULT
    }), "Save file").unwrap();
    solve(&mut tree, WINDOW);
    assert_rect(&tree, &label, [Lu::ZERO, Lu::ZERO, Lu::px(9) * CHAR + Lu::px(8), LINE + Lu::px(4)]);
}

#[test]
fn wrap_breaks_lines_on_overflow() {
    let mut tree = Tree::new();
    let root = tree.root();
    let wrap = child(&mut tree, &root, top_left(LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(300)), Size::FitContent), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: Lu::px(10), lines: Some(craft_layout::Lines::new(Lu::px(5))) }, ..LayoutParams::DEFAULT.layout },
        ..LayoutParams::DEFAULT
    }));
    let wrap_id: NodeId = (*wrap).clone();
    let kids: Vec<_> = (0..7).map(|_| child(&mut tree, &wrap_id, px(Lu::px(80), Lu::px(20)))).collect();
    solve(&mut tree, WINDOW);
    // 3 per line (260 px), lines at y = 0, 25, 50.
    for (i, kid) in kids.iter().enumerate() {
        let (line, col) = (Lu::px((i / 3) as i32), Lu::px((i % 3) as i32));
        assert_rect(&tree, kid, [col * Lu::px(90), line * Lu::px(25), col * Lu::px(90) + Lu::px(80), line * Lu::px(25) + Lu::px(20)]);
    }
    assert_rect(&tree, &wrap, [Lu::ZERO, Lu::ZERO, Lu::px(300), Lu::px(70)]);
}

#[test]
fn grid_count_divides_width_into_equal_cells() {
    let mut tree = Tree::new();
    let root = tree.root();
    let grid = child(&mut tree, &root, top_left(LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(320)), Size::FitContent), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams {
            arrangement: ChildrenLayout::Grid {
                columns: MainAxisCellSize::Count(3),
                spacing_x: Lu::px(10),
                spacing_y: Lu::px(10),
                main_axis: Axis::X,
                backfill: false, lanes: false
            },
            ..LayoutParams::DEFAULT.layout
        },
        ..LayoutParams::DEFAULT
    }));
    let grid_id: NodeId = (*grid).clone();
    let cells: Vec<_> = (0..5).map(|_| child(&mut tree, &grid_id, LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(40))), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT })).collect();
    solve(&mut tree, WINDOW);
    for (i, cell) in cells.iter().enumerate() {
        let (row, col) = (Lu::px((i / 3) as i32), Lu::px((i % 3) as i32));
        assert_rect(&tree, cell, [col * Lu::px(110), row * Lu::px(50), col * Lu::px(110) + Lu::px(100), row * Lu::px(50) + Lu::px(40)]);
    }
    assert_rect(&tree, &grid, [Lu::ZERO, Lu::ZERO, Lu::px(320), Lu::px(90)]);
}

#[test]
fn edits_update_geometry_on_the_batch_path() {
    let mut tree = Tree::new();
    let root = tree.root();
    // A full-window app shell: header, body row (sidebar + content), footer.
    let shell = child(&mut tree, &root, stack(Axis::Y, Arrange::Start, Lu::ZERO, Xy::new(Size::Fill, Size::Fill)));
    let shell_id: NodeId = (*shell).clone();
    let header = child(&mut tree, &shell_id, LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(40))), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT });
    let body = child(&mut tree, &shell_id, stack(Axis::X, Arrange::Start, Lu::ZERO, Xy::new(Size::Fill, Size::Fill)));
    let footer = child(&mut tree, &shell_id, LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(20))), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT });
    let body_id: NodeId = (*body).clone();
    let sidebar = child(&mut tree, &body_id, LayoutParams { rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(200)), Size::Fill), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT });
    let content = child(&mut tree, &body_id, LayoutParams::DEFAULT);
    solve(&mut tree, WINDOW);
    assert_rect(&tree, &header, [Lu::ZERO, Lu::ZERO, Lu::px(800), Lu::px(40)]);
    assert_rect(&tree, &sidebar, [Lu::ZERO, Lu::px(40), Lu::px(200), Lu::px(580)]);
    assert_rect(&tree, &content, [Lu::px(200), Lu::px(40), Lu::px(800), Lu::px(580)]);
    assert_rect(&tree, &footer, [Lu::ZERO, Lu::px(580), Lu::px(800), Lu::px(600)]);

    // Resize the window.
    resolve(&mut tree, Xy::new(Lu::px(1000), Lu::px(500)));
    assert_rect(&tree, &content, [Lu::px(200), Lu::px(40), Lu::px(1000), Lu::px(480)]);
    assert_rect(&tree, &footer, [Lu::ZERO, Lu::px(480), Lu::px(1000), Lu::px(500)]);

    // Widen the sidebar.
    let sidebar_id: NodeId = (*sidebar).clone();
    tree.update_node_params(&sidebar_id, LayoutParams { rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(300)), Size::Fill), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }).unwrap();
    resolve(&mut tree, Xy::new(Lu::px(1000), Lu::px(500)));
    assert_rect(&tree, &sidebar, [Lu::ZERO, Lu::px(40), Lu::px(300), Lu::px(480)]);
    assert_rect(&tree, &content, [Lu::px(300), Lu::px(40), Lu::px(1000), Lu::px(480)]);

    // Move the sidebar to the right of the content.
    tree.move_node(&sidebar, Destination::LastChildOf(&body_id)).unwrap();
    resolve(&mut tree, Xy::new(Lu::px(1000), Lu::px(500)));
    assert_rect(&tree, &content, [Lu::ZERO, Lu::px(40), Lu::px(700), Lu::px(480)]);
    assert_rect(&tree, &sidebar, [Lu::px(700), Lu::px(40), Lu::px(1000), Lu::px(480)]);

    // Hide the sidebar: content takes the whole row.
    tree.update_node_params(&sidebar_id, LayoutParams { rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(300)), Size::Fill), ..LayoutParams::DEFAULT.rules }, node: NodeParams { disabled: true, ..LayoutParams::DEFAULT.node }, ..LayoutParams::DEFAULT }).unwrap();
    resolve(&mut tree, Xy::new(Lu::px(1000), Lu::px(500)));
    assert_rect(&tree, &content, [Lu::ZERO, Lu::px(40), Lu::px(1000), Lu::px(480)]);

    // Show it again.
    tree.update_node_params(&sidebar_id, LayoutParams { rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(300)), Size::Fill), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }).unwrap();
    resolve(&mut tree, Xy::new(Lu::px(1000), Lu::px(500)));
    assert_rect(&tree, &content, [Lu::ZERO, Lu::px(40), Lu::px(700), Lu::px(480)]);
    assert_rect(&tree, &sidebar, [Lu::px(700), Lu::px(40), Lu::px(1000), Lu::px(480)]);

    // Remove the footer: the body grows down.
    tree.remove(&footer).unwrap();
    resolve(&mut tree, Xy::new(Lu::px(1000), Lu::px(500)));
    assert_rect(&tree, &content, [Lu::ZERO, Lu::px(40), Lu::px(700), Lu::px(500)]);

    // Insert a toolbar between the header and the body.
    let toolbar = tree.add_node(&shell_id, LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(30))), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }).unwrap();
    tree.move_node(&toolbar, Destination::Before(&body)).unwrap();
    resolve(&mut tree, Xy::new(Lu::px(1000), Lu::px(500)));
    assert_rect(&tree, &toolbar, [Lu::ZERO, Lu::px(40), Lu::px(1000), Lu::px(70)]);
    assert_rect(&tree, &content, [Lu::ZERO, Lu::px(70), Lu::px(700), Lu::px(500)]);
}

#[test]
fn text_edit_grows_fit_content_parents() {
    let mut tree = Tree::new();
    let root = tree.root();
    let card = child(&mut tree, &root, top_left(pad(stack(Axis::Y, Arrange::Start, Lu::ZERO, Xy::new(Size::Pixels(Lu::px(160)), Size::FitContent)), Lu::px(8))));
    let card_id: NodeId = (*card).clone();
    let body = tree.add_node_with_context(&card_id, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), ..LayoutParams::DEFAULT.rules },
        measure: Measure { text: TextContent::Wrapping, ..LayoutParams::DEFAULT.measure },
        ..LayoutParams::DEFAULT
    }, "short").unwrap();
    let below = child(&mut tree, &root, LayoutParams {
        item: ItemParams { position: Xy::new(Pos::Start, Pos::Start), anchor: Xy::new(Anchor::Start, Anchor::Start), ..(px(Lu::px(10), Lu::px(10))).item },
        ..px(Lu::px(10), Lu::px(10))
    });
    solve(&mut tree, WINDOW);
    assert_rect(&tree, &card, [Lu::ZERO, Lu::ZERO, Lu::px(160), LINE + Lu::px(16)]);
    assert_rect(&tree, &below, [Lu::ZERO, Lu::ZERO, Lu::px(10), Lu::px(10)]);

    // 144 / 7.2 = 20 chars per line; "aaaa " x 8 wraps into 4 words per line, 2 lines.
    let body_id: NodeId = (*body).clone();
    tree.update_node_context(&body_id, Some("aaaa aaaa aaaa aaaa aaaa aaaa aaaa aaaa")).unwrap();
    resolve(&mut tree, WINDOW);
    assert_rect(&tree, &body, [Lu::px(8), Lu::px(8), Lu::px(152), Lu::px(8) + Lu::px(2) * LINE]);
    assert_rect(&tree, &card, [Lu::ZERO, Lu::ZERO, Lu::px(160), Lu::px(2) * LINE + Lu::px(16)]);
}

#[test]
fn hidden_child_leaves_no_extra_gap() {
    let mut tree = Tree::new();
    let root = tree.root();
    let row = child(&mut tree, &root, top_left(stack(Axis::X, Arrange::Start, Lu::px(10), Xy::new(Size::FitContent, Size::Pixels(Lu::px(20))))));
    let row_id: NodeId = (*row).clone();
    let a = child(&mut tree, &row_id, px(Lu::px(50), Lu::px(20)));
    let b = child(&mut tree, &row_id, px(Lu::px(50), Lu::px(20)));
    let c = child(&mut tree, &row_id, px(Lu::px(50), Lu::px(20)));
    solve(&mut tree, WINDOW);
    assert_rect(&tree, &row, [Lu::ZERO, Lu::ZERO, Lu::px(170), Lu::px(20)]);
    assert_rect(&tree, &c, [Lu::px(120), Lu::ZERO, Lu::px(170), Lu::px(20)]);

    tree.update_node_params(&b, LayoutParams { node: NodeParams { disabled: true, ..(px(Lu::px(50), Lu::px(20))).node }, ..px(Lu::px(50), Lu::px(20)) }).unwrap();
    resolve(&mut tree, WINDOW);
    assert_rect(&tree, &a, [Lu::ZERO, Lu::ZERO, Lu::px(50), Lu::px(20)]);
    assert_rect(&tree, &c, [Lu::px(60), Lu::ZERO, Lu::px(110), Lu::px(20)]);
    assert_rect(&tree, &row, [Lu::ZERO, Lu::ZERO, Lu::px(110), Lu::px(20)]);
}

#[test]
fn fill_never_goes_negative_when_fixed_children_overflow() {
    let mut tree = Tree::new();
    let root = tree.root();
    let row = child(&mut tree, &root, top_left(stack(Axis::X, Arrange::Start, Lu::ZERO, Xy::new(Size::Pixels(Lu::px(400)), Size::Pixels(Lu::px(20))))));
    let row_id: NodeId = (*row).clone();
    let a = child(&mut tree, &row_id, px(Lu::px(300), Lu::px(20)));
    let fill = child(&mut tree, &row_id, LayoutParams::DEFAULT);
    let b = child(&mut tree, &row_id, px(Lu::px(300), Lu::px(20)));
    solve(&mut tree, WINDOW);
    // Fill collapses to zero and fixed children keep their size, overflowing the row.
    assert_rect(&tree, &a, [Lu::ZERO, Lu::ZERO, Lu::px(300), Lu::px(20)]);
    assert_rect(&tree, &fill, [Lu::px(300), Lu::ZERO, Lu::px(300), Lu::px(20)]);
    assert_rect(&tree, &b, [Lu::px(300), Lu::ZERO, Lu::px(600), Lu::px(20)]);
}

#[test]
fn fill_in_fit_content_parent_takes_sibling_extent() {
    // A FitContent column whose width comes from its widest fixed child:
    // a Fill-width divider should stretch to match, not collapse.
    let mut tree = Tree::new();
    let root = tree.root();
    let col = child(&mut tree, &root, top_left(stack(Axis::Y, Arrange::Start, Lu::ZERO, Xy::new(Size::FitContent, Size::FitContent))));
    let col_id: NodeId = (*col).clone();
    child(&mut tree, &col_id, px(Lu::px(120), Lu::px(20)));
    let divider = child(&mut tree, &col_id, LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::ONE)), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT });
    child(&mut tree, &col_id, px(Lu::px(80), Lu::px(20)));
    solve(&mut tree, WINDOW);
    assert_rect(&tree, &col, [Lu::ZERO, Lu::ZERO, Lu::px(120), Lu::px(41)]);
    assert_rect(&tree, &divider, [Lu::ZERO, Lu::px(20), Lu::px(120), Lu::px(21)]);
}

/// Builds a wrapping card in a Fill column: resizing the window changes the
/// text's wrap width without touching the card's own parameters.
fn reflow_tree() -> (Tree, ChildId) {
    let mut tree = Tree::new();
    let root = tree.root();
    let col = child(&mut tree, &root, top_left(stack(Axis::Y, Arrange::Start, Lu::ZERO, Xy::new(Size::Fill, Size::FitContent))));
    let col_id: NodeId = (*col).clone();
    let para = tree.add_node_with_context(&col_id, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), ..LayoutParams::DEFAULT.rules },
        measure: Measure { text: TextContent::Wrapping, ..LayoutParams::DEFAULT.measure },
        ..LayoutParams::DEFAULT
    }, "word word word word word word word word word word").unwrap();
    (tree, para)
}

fn full_svg(tree: &Tree, window: Xy<Lu>) -> String {
    let mut full = tree.clone();
    full.invalidate();
    full.solve_layout_with_measure(window, measure_monospace_text).unwrap();
    full.to_svg_with_text()
}

#[test]
fn svg_after_batch_resize_uses_the_new_window_and_wrap_width() {
    let (mut tree, para) = reflow_tree();
    solve(&mut tree, Xy::new(Lu::px(400), Lu::px(300)));
    let narrow = Xy::new(Lu::px(100), Lu::px(200));
    let stats = resolve(&mut tree, narrow);
    assert!(stats.computed > 0, "resize stayed off the Batch path: {stats:?}");
    // 100 / 7.2 = 13 chars per line: 5 lines.
    assert_rect(&tree, &para, [Lu::ZERO, Lu::ZERO, Lu::px(100), Lu::px(5) * LINE]);
    let svg = tree.to_svg_with_text();
    assert!(svg.contains("width=\"100\" height=\"200\""), "stale SVG canvas");
    assert_eq!(svg, full_svg(&tree, narrow));
}

#[test]
fn clone_of_batch_tree_draws_the_batch_layout() {
    let (mut tree, _) = reflow_tree();
    solve(&mut tree, Xy::new(Lu::px(400), Lu::px(300)));
    let narrow = Xy::new(Lu::px(100), Lu::px(200));
    resolve(&mut tree, narrow);
    let cloned = tree.clone();
    assert_eq!(cloned.to_svg_with_text(), tree.to_svg_with_text());
    assert_eq!(cloned.to_svg_with_text(), full_svg(&tree, narrow));
}

#[test]
fn default_solver_after_batch_frames_matches_a_full_solve() {
    let (mut tree, para) = reflow_tree();
    solve(&mut tree, Xy::new(Lu::px(400), Lu::px(300)));
    resolve(&mut tree, Xy::new(Lu::px(100), Lu::px(200)));
    // Return to the original window with the default solver.
    tree.solve_layout_with_measure(Xy::new(Lu::px(400), Lu::px(300)), measure_monospace_text).unwrap();
    // 400 / 7.2 = 55 chars: the 49-char text fits on one line.
    assert_rect(&tree, &para, [Lu::ZERO, Lu::ZERO, Lu::px(400), LINE]);
    assert_eq!(tree.to_svg_with_text(), full_svg(&tree, Xy::new(Lu::px(400), Lu::px(300))));
}
