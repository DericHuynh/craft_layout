//! Grid track templates (`MainAxisCellSize::Tracks`): fixed, `fr` and
//! `minmax` tracks, spans, placement at the track offsets and a grid sized
//! by its content. Every frame is also solved from scratch, with and without
//! ordered frames, and compared bit for bit.
use craft_layout::{BoxRules, ChildrenParams, ItemParams};
use craft_layout::Factor;
use craft_layout::Lu;

use craft_layout::{
    Anchor, Axis, ChildId, ChildrenLayout, GridTracks, LayoutParams, LayoutTree, MainAxisCellSize, NodeId, Pos, Size,
    Track, Xy,
};

type Tree = LayoutTree<()>;

const WINDOW: Xy<Lu> = Xy { x: Lu::px(800), y: Lu::px(600) };

fn solve(tree: &mut Tree) {
    tree.solve_layout(WINDOW).unwrap();
    assert!(tree.warnings().is_empty(), "unexpected warnings: {:?}", tree.warnings());
    for ordered in [false, true] {
        let mut fresh = tree.clone();
        fresh.set_ordered_frames(ordered).unwrap();
        fresh.invalidate();
        fresh.solve_layout(WINDOW).unwrap();
        assert_eq!(view(&fresh), view(tree), "ordered frames {ordered}");
    }
}

fn view(tree: &Tree) -> Vec<[i64; 4]> {
    let mut out = Vec::new();
    let mut next = vec![tree.root()];
    while let Some(node) = next.pop() {
        let r = tree.layout(&node).unwrap();
        out.push([r.x[0].units(), r.x[1].units(), r.y[0].units(), r.y[1].units()]);
        next.extend(tree.children(&node).unwrap().map(NodeId::from));
    }
    out
}

/// `[x0, x1]` of each node.
fn columns(tree: &Tree, nodes: &[ChildId]) -> Vec<[Lu; 2]> {
    nodes.iter().map(|node| tree.layout(node).unwrap().x).collect()
}

fn grid(width: Size, tracks: &[Track], spacing: Lu) -> LayoutParams {
    let tracks = if tracks.is_empty() { &[Track::fr(Factor::ONE)][..] } else { tracks };
    LayoutParams {
        rules: BoxRules { size: Xy::new(width, Size::FitContent), padding: Xy::new([Lu::px(5), Lu::px(5)], [Lu::ZERO, Lu::ZERO]), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams {
            arrangement: ChildrenLayout::Grid {
                columns: MainAxisCellSize::Tracks(GridTracks::new(tracks).unwrap()),
                spacing_x: spacing, spacing_y: Lu::px(2), main_axis: Axis::X, backfill: false, lanes: false
            },
            ..LayoutParams::DEFAULT.layout
        },
        item: ItemParams { position: Xy::new(Pos::Start, Pos::Start), anchor: Xy::new(Anchor::Start, Anchor::Start), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    }
}

fn cell(span: u16) -> LayoutParams {
    LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(10))), ..LayoutParams::DEFAULT.rules }, item: ItemParams { grid_span: Xy::new(span, 1), ..LayoutParams::DEFAULT.item }, ..LayoutParams::DEFAULT }
}

#[test]
fn fixed_and_flexible_tracks() {
    let mut tree = Tree::new();
    let root = tree.root();
    // 510 wide, 5 padding each side, two 10 gaps: 480 for tracks.
    let g = tree.add_node(&root, grid(Size::Pixels(Lu::px(510)), &[Track::px(Lu::px(100)), Track::fr(Factor::ONE), Track::fr(Factor::whole(3))], Lu::px(10))).unwrap();
    let items: Vec<ChildId> = (0..6).map(|_| tree.add_node(&g, cell(1)).unwrap()).collect();
    solve(&mut tree);
    // 380 shared 1:3 after the fixed 100.
    let row = [[Lu::px(5), Lu::px(105)], [Lu::px(115), Lu::px(210)], [Lu::px(220), Lu::px(505)]];
    assert_eq!(columns(&tree, &items), [row, row].concat());
    // The second row sits one row height and the row gap lower.
    assert_eq!(tree.layout(&items[3]).unwrap().y, [Lu::px(12), Lu::px(22)]);
    assert_eq!(tree.layout(&g).unwrap().y[1] - tree.layout(&g).unwrap().y[0], Lu::px(22));
}

#[test]
fn spans_take_their_tracks_and_the_gaps_between() {
    let mut tree = Tree::new();
    let root = tree.root();
    let g = tree.add_node(&root, grid(Size::Pixels(Lu::px(510)), &[Track::px(Lu::px(100)), Track::fr(Factor::ONE), Track::fr(Factor::whole(3))], Lu::px(10))).unwrap();
    let wide = tree.add_node(&g, cell(2)).unwrap();
    let last = tree.add_node(&g, cell(1)).unwrap();
    let all = tree.add_node(&g, cell(3)).unwrap();
    solve(&mut tree);
    assert_eq!(columns(&tree, &[wide, last, all]), [[Lu::px(5), Lu::px(210)], [Lu::px(220), Lu::px(505)], [Lu::px(5), Lu::px(505)]]);
}

#[test]
fn minmax_tracks_freeze_at_their_base() {
    let mut tree = Tree::new();
    let root = tree.root();
    let g = tree.add_node(&root, grid(Size::Pixels(Lu::px(210)), &[Track::minmax(Lu::px(150), Factor::ONE), Track::fr(Factor::ONE)], Lu::ZERO)).unwrap();
    let items: Vec<ChildId> = (0..2).map(|_| tree.add_node(&g, cell(1)).unwrap()).collect();
    solve(&mut tree);
    assert_eq!(columns(&tree, &items), [[Lu::px(5), Lu::px(155)], [Lu::px(155), Lu::px(205)]], "frozen at 150, the other takes 50");
    tree.update_node_params(&g, grid(Size::Pixels(Lu::px(410)), &[Track::minmax(Lu::px(150), Factor::ONE), Track::fr(Factor::ONE)], Lu::ZERO)).unwrap();
    solve(&mut tree);
    assert_eq!(columns(&tree, &items), [[Lu::px(5), Lu::px(205)], [Lu::px(205), Lu::px(405)]], "with room, even shares");
}

#[test]
fn a_content_sized_grid_fits_its_widest_item_per_fr() {
    let mut tree = Tree::new();
    let root = tree.root();
    let g = tree.add_node(&root, grid(Size::FitContent, &[Track::px(Lu::px(40)), Track::fr(Factor::ONE), Track::fr(Factor::whole(2))], Lu::px(4))).unwrap();
    let fixed = |w| LayoutParams { rules: BoxRules { size: Xy::new(Size::Pixels(w), Size::Pixels(Lu::px(10))), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT };
    let a = tree.add_node(&g, fixed(Lu::px(20))).unwrap();
    let b = tree.add_node(&g, fixed(Lu::px(30))).unwrap();
    let c = tree.add_node(&g, fixed(Lu::px(25))).unwrap();
    solve(&mut tree);
    // The widest item is 30: fr tracks 30 and 60, the fixed track 40.
    let outer = tree.layout(&g).unwrap();
    assert_eq!(outer.x[1] - outer.x[0], Lu::px(40) + Lu::px(4) + Lu::px(30) + Lu::px(4) + Lu::px(60) + Lu::px(10));
    // Cells [5, 45], [49, 79] and [83, 143]; each item centered in its cell.
    assert_eq!([tree.layout(&a).unwrap().x[0], tree.layout(&b).unwrap().x[0], tree.layout(&c).unwrap().x[0]], [Lu::px(15), Lu::px(49), Lu::from_px(100.5)]);
}

#[test]
fn flipped_grids_place_from_the_end_and_edits_resize() {
    let mut tree = Tree::new();
    let root = tree.root();
    let mut params = grid(Size::Pixels(Lu::px(310)), &[Track::px(Lu::px(100)), Track::fr(Factor::ONE)], Lu::ZERO);
    params.layout.origin_flipped = Xy::new(true, false);
    let g = tree.add_node(&root, params).unwrap();
    let items: Vec<ChildId> = (0..2).map(|_| tree.add_node(&g, cell(1)).unwrap()).collect();
    solve(&mut tree);
    assert_eq!(columns(&tree, &items), [[Lu::px(205), Lu::px(305)], [Lu::px(5), Lu::px(205)]]);
    // A new template re-sizes the children on the next frame.
    params = grid(Size::Pixels(Lu::px(310)), &[Track::fr(Factor::ONE), Track::fr(Factor::ONE)], Lu::ZERO);
    tree.update_node_params(&g, params).unwrap();
    solve(&mut tree);
    assert_eq!(columns(&tree, &items), [[Lu::px(5), Lu::px(155)], [Lu::px(155), Lu::px(305)]]);
}

fn width_grid(columns: MainAxisCellSize) -> LayoutParams {
    LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(310)), Size::FitContent), padding: Xy::new([Lu::px(5), Lu::px(5)], [Lu::ZERO, Lu::ZERO]), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Grid { columns, spacing_x: Lu::ZERO, spacing_y: Lu::ZERO, main_axis: Axis::X, backfill: false, lanes: false }, ..LayoutParams::DEFAULT.layout },
        item: ItemParams { position: Xy::new(Pos::Start, Pos::Start), anchor: Xy::new(Anchor::Start, Anchor::Start), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    }
}

#[test]
fn fit_width_lets_few_items_take_the_row() {
    for (columns, expected) in [
        (MainAxisCellSize::Width(Lu::px(50)), [[Lu::px(5), Lu::px(55)], [Lu::px(55), Lu::px(105)]]),
        (MainAxisCellSize::FitWidth(Lu::px(50)), [[Lu::px(5), Lu::px(155)], [Lu::px(155), Lu::px(305)]]),
    ] {
        let mut tree = Tree::new();
        let root = tree.root();
        let g = tree.add_node(&root, width_grid(columns)).unwrap();
        let items: Vec<ChildId> = (0..2).map(|_| tree.add_node(&g, cell(1)).unwrap()).collect();
        solve(&mut tree);
        assert_eq!(columns_of(&tree, &items), expected, "{columns:?}");
    }
}

#[test]
fn fit_width_counts_spans_and_matches_width_when_full() {
    let mut tree = Tree::new();
    let root = tree.root();
    let g = tree.add_node(&root, width_grid(MainAxisCellSize::FitWidth(Lu::px(50)))).unwrap();
    // Spans 3 and 1: four of the six tracks, 75 each.
    let wide = tree.add_node(&g, cell(3)).unwrap();
    let one = tree.add_node(&g, cell(1)).unwrap();
    solve(&mut tree);
    assert_eq!(columns_of(&tree, &[wide.clone(), one.clone()]), [[Lu::px(5), Lu::px(230)], [Lu::px(230), Lu::px(305)]]);
    // An item spanning every track: as many tracks as `Width` would have.
    let all = tree.add_node(&g, cell(6)).unwrap();
    solve(&mut tree);
    assert_eq!(columns_of(&tree, &[all]), [[Lu::px(5), Lu::px(305)]]);
    assert_eq!(columns_of(&tree, &[one]), [[Lu::px(155), Lu::px(205)]], "six tracks of 50");
}

fn columns_of(tree: &Tree, nodes: &[ChildId]) -> Vec<[Lu; 2]> { columns(tree, nodes) }

#[test]
fn bases_that_overflow_shrink_when_the_template_asks() {
    for (shrink, expected) in [(false, [[Lu::px(5), Lu::px(205)], [Lu::px(205), Lu::px(305)]]), (true, [[Lu::px(5), Lu::px(105)], [Lu::px(105), Lu::px(155)]])] {
        let mut tree = Tree::new();
        let root = tree.root();
        let tracks = GridTracks::new(&[Track::px(Lu::px(200)), Track::minmax(Lu::px(100), Factor::ONE)]).unwrap();
        let tracks = if shrink { tracks.shrink_bases() } else { tracks };
        let mut params = grid(Size::Pixels(Lu::px(160)), &[], Lu::ZERO);
        params.layout.arrangement = ChildrenLayout::Grid {
            columns: MainAxisCellSize::Tracks(tracks), spacing_x: Lu::ZERO, spacing_y: Lu::ZERO, main_axis: Axis::X, backfill: false, lanes: false
        };
        let g = tree.add_node(&root, params).unwrap();
        let items: Vec<ChildId> = (0..2).map(|_| tree.add_node(&g, cell(1)).unwrap()).collect();
        solve(&mut tree);
        assert_eq!(columns(&tree, &items), expected, "shrink {shrink}");
    }
}

#[test]
fn a_subgrid_lines_up_with_the_tracks_it_spans() {
    let mut tree = Tree::new();
    let root = tree.root();
    // Outer tracks 100 | 95 | 285 (as in `fixed_and_flexible_tracks`).
    let g = tree.add_node(&root, grid(Size::Pixels(Lu::px(510)), &[Track::px(Lu::px(100)), Track::fr(Factor::ONE), Track::fr(Factor::whole(3))], Lu::px(10))).unwrap();
    let _first = tree.add_node(&g, cell(1)).unwrap();
    // A subgrid spanning the last two columns.
    let sub = tree.add_node(&g, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams {
            arrangement: ChildrenLayout::Grid {
                columns: MainAxisCellSize::Subgrid, spacing_x: Lu::px(99), spacing_y: Lu::ZERO, main_axis: Axis::X, backfill: false, lanes: false
            },
            ..LayoutParams::DEFAULT.layout
        },
        item: ItemParams { grid_span: Xy::new(2, 1), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let inner: Vec<ChildId> = (0..3).map(|_| tree.add_node(&sub, cell(1)).unwrap()).collect();
    solve(&mut tree);
    assert_eq!(tree.layout(&sub).unwrap().x, [Lu::px(115), Lu::px(505)]);
    // Its cells are the outer columns 2 and 3, with the outer gap (not its own 99).
    assert_eq!(columns(&tree, &inner), [[Lu::px(115), Lu::px(210)], [Lu::px(220), Lu::px(505)], [Lu::px(115), Lu::px(210)]]);
}

#[test]
fn a_subgrid_of_a_uniform_grid_keeps_its_cells() {
    let mut tree = Tree::new();
    let root = tree.root();
    let mut outer = grid(Size::Pixels(Lu::px(310)), &[], Lu::ZERO);
    outer.layout.arrangement = ChildrenLayout::Grid {
        columns: MainAxisCellSize::Count(3), spacing_x: Lu::px(5), spacing_y: Lu::ZERO, main_axis: Axis::X, backfill: false, lanes: false
    };
    let g = tree.add_node(&root, outer).unwrap();
    let sub = tree.add_node(&g, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams {
            arrangement: ChildrenLayout::Grid {
                columns: MainAxisCellSize::Subgrid, spacing_x: Lu::ZERO, spacing_y: Lu::ZERO, main_axis: Axis::X, backfill: false, lanes: false
            },
            ..LayoutParams::DEFAULT.layout
        },
        item: ItemParams { grid_span: Xy::new(3, 1), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let inner: Vec<ChildId> = (0..3).map(|_| tree.add_node(&sub, cell(1)).unwrap()).collect();
    solve(&mut tree);
    // 300 inner, two 5 gaps: three cells of 96.666…, as the outer grid's.
    let c = (Lu::px(300) - Lu::px(10)) / Lu::px(3);
    let expected = [[Lu::px(5), Lu::px(5) + c], [Lu::px(5) + c + Lu::px(5), Lu::px(5) + Lu::px(2) * c + Lu::px(5)], [Lu::px(5) + Lu::px(2) * c + Lu::px(10), Lu::px(305)]];
    for (got, want) in columns(&tree, &inner).iter().zip(expected) {
        assert!((got[0] - want[0]).abs() < Lu::from_px(1e-3) && (got[1] - want[1]).abs() < Lu::from_px(1e-3), "{got:?} vs {want:?}");
    }
}

#[test]
fn grid_geometry_reports_the_tracks_and_cells() {
    let mut tree = Tree::new();
    let root = tree.root();
    let g = tree.add_node(&root, grid(Size::Pixels(Lu::px(510)), &[Track::px(Lu::px(100)), Track::fr(Factor::ONE), Track::fr(Factor::whole(3))], Lu::px(10))).unwrap();
    let items: Vec<ChildId> = (0..4).map(|_| tree.add_node(&g, cell(1)).unwrap()).collect();
    solve(&mut tree);
    let geometry = tree.view(&g).unwrap().grid_geometry().unwrap();
    assert_eq!(geometry.columns, [[Lu::px(5), Lu::px(105)], [Lu::px(115), Lu::px(210)], [Lu::px(220), Lu::px(505)]]);
    assert_eq!(geometry.rows, [[Lu::ZERO, Lu::px(10)], [Lu::px(12), Lu::px(22)]]);
    assert_eq!(tree.view(&items[3]).unwrap().grid_cell(), Some([0, 1]));
    assert_eq!(tree.view(&items[2]).unwrap().grid_cell(), Some([2, 0]));
}
