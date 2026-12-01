//! Grid track templates (`MainAxisCellSize::Tracks`): fixed, `fr` and
//! `minmax` tracks, spans, placement at the track offsets and a grid sized
//! by its content. Every frame is also solved from scratch, with and without
//! ordered frames, and compared bit for bit.

use craft_layout::{
    Anchor, Axis, ChildId, ChildrenLayout, GridTracks, LayoutParams, LayoutTree, MainAxisCellSize, NodeId, Pos, Size,
    Track, Xy,
};

type Tree = LayoutTree<()>;

const WINDOW: Xy<f32> = Xy { x: 800.0, y: 600.0 };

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

fn view(tree: &Tree) -> Vec<[u32; 4]> {
    let mut out = Vec::new();
    let mut next = vec![tree.root()];
    while let Some(node) = next.pop() {
        let r = tree.layout(&node).unwrap();
        out.push([r.x[0].to_bits(), r.x[1].to_bits(), r.y[0].to_bits(), r.y[1].to_bits()]);
        next.extend(tree.children(&node).unwrap().map(NodeId::from));
    }
    out
}

/// `[x0, x1]` of each node.
fn columns(tree: &Tree, nodes: &[ChildId]) -> Vec<[f32; 2]> {
    nodes.iter().map(|node| tree.layout(node).unwrap().x).collect()
}

fn grid(width: Size, tracks: &[Track], spacing: f32) -> LayoutParams {
    let tracks = if tracks.is_empty() { &[Track::fr(1.0)][..] } else { tracks };
    LayoutParams {
        size: Xy::new(width, Size::FitContent),
        position: Xy::new(Pos::Start, Pos::Start),
        anchor: Xy::new(Anchor::Start, Anchor::Start),
        padding: Xy::new([5.0, 5.0], [0.0, 0.0]),
        children_layout: ChildrenLayout::Grid {
            columns: MainAxisCellSize::Tracks(GridTracks::new(tracks).unwrap()),
            spacing_x: spacing, spacing_y: 2.0, main_axis: Axis::X, backfill: false, lanes: false
        },
        ..LayoutParams::DEFAULT
    }
}

fn cell(span: u16) -> LayoutParams {
    LayoutParams { size: Xy::new(Size::Fill, Size::Pixels(10.0)), grid_span: Xy::new(span, 1), ..LayoutParams::DEFAULT }
}

#[test]
fn fixed_and_flexible_tracks() {
    let mut tree = Tree::new();
    let root = tree.root();
    // 510 wide, 5 padding each side, two 10 gaps: 480 for tracks.
    let g = tree.add_node(&root, grid(Size::Pixels(510.0), &[Track::px(100.0), Track::fr(1.0), Track::fr(3.0)], 10.0)).unwrap();
    let items: Vec<ChildId> = (0..6).map(|_| tree.add_node(&g, cell(1)).unwrap()).collect();
    solve(&mut tree);
    // 380 shared 1:3 after the fixed 100.
    let row = [[5.0, 105.0], [115.0, 210.0], [220.0, 505.0]];
    assert_eq!(columns(&tree, &items), [row, row].concat());
    // The second row sits one row height and the row gap lower.
    assert_eq!(tree.layout(&items[3]).unwrap().y, [12.0, 22.0]);
    assert_eq!(tree.layout(&g).unwrap().y[1] - tree.layout(&g).unwrap().y[0], 22.0);
}

#[test]
fn spans_take_their_tracks_and_the_gaps_between() {
    let mut tree = Tree::new();
    let root = tree.root();
    let g = tree.add_node(&root, grid(Size::Pixels(510.0), &[Track::px(100.0), Track::fr(1.0), Track::fr(3.0)], 10.0)).unwrap();
    let wide = tree.add_node(&g, cell(2)).unwrap();
    let last = tree.add_node(&g, cell(1)).unwrap();
    let all = tree.add_node(&g, cell(3)).unwrap();
    solve(&mut tree);
    assert_eq!(columns(&tree, &[wide, last, all]), [[5.0, 210.0], [220.0, 505.0], [5.0, 505.0]]);
}

#[test]
fn minmax_tracks_freeze_at_their_base() {
    let mut tree = Tree::new();
    let root = tree.root();
    let g = tree.add_node(&root, grid(Size::Pixels(210.0), &[Track::minmax(150.0, 1.0), Track::fr(1.0)], 0.0)).unwrap();
    let items: Vec<ChildId> = (0..2).map(|_| tree.add_node(&g, cell(1)).unwrap()).collect();
    solve(&mut tree);
    assert_eq!(columns(&tree, &items), [[5.0, 155.0], [155.0, 205.0]], "frozen at 150, the other takes 50");
    tree.update_node_params(&g, grid(Size::Pixels(410.0), &[Track::minmax(150.0, 1.0), Track::fr(1.0)], 0.0)).unwrap();
    solve(&mut tree);
    assert_eq!(columns(&tree, &items), [[5.0, 205.0], [205.0, 405.0]], "with room, even shares");
}

#[test]
fn a_content_sized_grid_fits_its_widest_item_per_fr() {
    let mut tree = Tree::new();
    let root = tree.root();
    let g = tree.add_node(&root, grid(Size::FitContent, &[Track::px(40.0), Track::fr(1.0), Track::fr(2.0)], 4.0)).unwrap();
    let fixed = |w| LayoutParams { size: Xy::new(Size::Pixels(w), Size::Pixels(10.0)), ..LayoutParams::DEFAULT };
    let a = tree.add_node(&g, fixed(20.0)).unwrap();
    let b = tree.add_node(&g, fixed(30.0)).unwrap();
    let c = tree.add_node(&g, fixed(25.0)).unwrap();
    solve(&mut tree);
    // The widest item is 30: fr tracks 30 and 60, the fixed track 40.
    let outer = tree.layout(&g).unwrap();
    assert_eq!(outer.x[1] - outer.x[0], 40.0 + 4.0 + 30.0 + 4.0 + 60.0 + 10.0);
    // Cells [5, 45], [49, 79] and [83, 143]; each item centered in its cell.
    assert_eq!([tree.layout(&a).unwrap().x[0], tree.layout(&b).unwrap().x[0], tree.layout(&c).unwrap().x[0]], [15.0, 49.0, 100.5]);
}

#[test]
fn flipped_grids_place_from_the_end_and_edits_resize() {
    let mut tree = Tree::new();
    let root = tree.root();
    let mut params = grid(Size::Pixels(310.0), &[Track::px(100.0), Track::fr(1.0)], 0.0);
    params.children_origin_flipped = Xy::new(true, false);
    let g = tree.add_node(&root, params).unwrap();
    let items: Vec<ChildId> = (0..2).map(|_| tree.add_node(&g, cell(1)).unwrap()).collect();
    solve(&mut tree);
    assert_eq!(columns(&tree, &items), [[205.0, 305.0], [5.0, 205.0]]);
    // A new template re-sizes the children on the next frame.
    params = grid(Size::Pixels(310.0), &[Track::fr(1.0), Track::fr(1.0)], 0.0);
    tree.update_node_params(&g, params).unwrap();
    solve(&mut tree);
    assert_eq!(columns(&tree, &items), [[5.0, 155.0], [155.0, 305.0]]);
}

fn width_grid(columns: MainAxisCellSize) -> LayoutParams {
    LayoutParams {
        size: Xy::new(Size::Pixels(310.0), Size::FitContent),
        position: Xy::new(Pos::Start, Pos::Start),
        anchor: Xy::new(Anchor::Start, Anchor::Start),
        padding: Xy::new([5.0, 5.0], [0.0, 0.0]),
        children_layout: ChildrenLayout::Grid { columns, spacing_x: 0.0, spacing_y: 0.0, main_axis: Axis::X, backfill: false, lanes: false },
        ..LayoutParams::DEFAULT
    }
}

#[test]
fn fit_width_lets_few_items_take_the_row() {
    for (columns, expected) in [
        (MainAxisCellSize::Width(50.0), [[5.0, 55.0], [55.0, 105.0]]),
        (MainAxisCellSize::FitWidth(50.0), [[5.0, 155.0], [155.0, 305.0]]),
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
    let g = tree.add_node(&root, width_grid(MainAxisCellSize::FitWidth(50.0))).unwrap();
    // Spans 3 and 1: four of the six tracks, 75 each.
    let wide = tree.add_node(&g, cell(3)).unwrap();
    let one = tree.add_node(&g, cell(1)).unwrap();
    solve(&mut tree);
    assert_eq!(columns_of(&tree, &[wide.clone(), one.clone()]), [[5.0, 230.0], [230.0, 305.0]]);
    // An item spanning every track: as many tracks as `Width` would have.
    let all = tree.add_node(&g, cell(6)).unwrap();
    solve(&mut tree);
    assert_eq!(columns_of(&tree, &[all]), [[5.0, 305.0]]);
    assert_eq!(columns_of(&tree, &[one]), [[155.0, 205.0]], "six tracks of 50");
}

fn columns_of(tree: &Tree, nodes: &[ChildId]) -> Vec<[f32; 2]> { columns(tree, nodes) }

#[test]
fn bases_that_overflow_shrink_when_the_template_asks() {
    for (shrink, expected) in [(false, [[5.0, 205.0], [205.0, 305.0]]), (true, [[5.0, 105.0], [105.0, 155.0]])] {
        let mut tree = Tree::new();
        let root = tree.root();
        let tracks = GridTracks::new(&[Track::px(200.0), Track::minmax(100.0, 1.0)]).unwrap();
        let tracks = if shrink { tracks.shrink_bases() } else { tracks };
        let mut params = grid(Size::Pixels(160.0), &[], 0.0);
        params.children_layout = ChildrenLayout::Grid {
            columns: MainAxisCellSize::Tracks(tracks), spacing_x: 0.0, spacing_y: 0.0, main_axis: Axis::X, backfill: false, lanes: false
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
    let g = tree.add_node(&root, grid(Size::Pixels(510.0), &[Track::px(100.0), Track::fr(1.0), Track::fr(3.0)], 10.0)).unwrap();
    let _first = tree.add_node(&g, cell(1)).unwrap();
    // A subgrid spanning the last two columns.
    let sub = tree.add_node(&g, LayoutParams {
        size: Xy::new(Size::Fill, Size::FitContent),
        grid_span: Xy::new(2, 1),
        children_layout: ChildrenLayout::Grid {
            columns: MainAxisCellSize::Subgrid, spacing_x: 99.0, spacing_y: 0.0, main_axis: Axis::X, backfill: false, lanes: false
        },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let inner: Vec<ChildId> = (0..3).map(|_| tree.add_node(&sub, cell(1)).unwrap()).collect();
    solve(&mut tree);
    assert_eq!(tree.layout(&sub).unwrap().x, [115.0, 505.0]);
    // Its cells are the outer columns 2 and 3, with the outer gap (not its own 99).
    assert_eq!(columns(&tree, &inner), [[115.0, 210.0], [220.0, 505.0], [115.0, 210.0]]);
}

#[test]
fn a_subgrid_of_a_uniform_grid_keeps_its_cells() {
    let mut tree = Tree::new();
    let root = tree.root();
    let mut outer = grid(Size::Pixels(310.0), &[], 0.0);
    outer.children_layout = ChildrenLayout::Grid {
        columns: MainAxisCellSize::Count(3), spacing_x: 5.0, spacing_y: 0.0, main_axis: Axis::X, backfill: false, lanes: false
    };
    let g = tree.add_node(&root, outer).unwrap();
    let sub = tree.add_node(&g, LayoutParams {
        size: Xy::new(Size::Fill, Size::FitContent),
        grid_span: Xy::new(3, 1),
        children_layout: ChildrenLayout::Grid {
            columns: MainAxisCellSize::Subgrid, spacing_x: 0.0, spacing_y: 0.0, main_axis: Axis::X, backfill: false, lanes: false
        },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let inner: Vec<ChildId> = (0..3).map(|_| tree.add_node(&sub, cell(1)).unwrap()).collect();
    solve(&mut tree);
    // 300 inner, two 5 gaps: three cells of 96.666…, as the outer grid's.
    let c = (300.0f32 - 10.0) / 3.0;
    let expected = [[5.0, 5.0 + c], [5.0 + c + 5.0, 5.0 + 2.0 * c + 5.0], [5.0 + 2.0 * c + 10.0, 305.0]];
    for (got, want) in columns(&tree, &inner).iter().zip(expected) {
        assert!((got[0] - want[0]).abs() < 1e-3 && (got[1] - want[1]).abs() < 1e-3, "{got:?} vs {want:?}");
    }
}

#[test]
fn grid_geometry_reports_the_tracks_and_cells() {
    let mut tree = Tree::new();
    let root = tree.root();
    let g = tree.add_node(&root, grid(Size::Pixels(510.0), &[Track::px(100.0), Track::fr(1.0), Track::fr(3.0)], 10.0)).unwrap();
    let items: Vec<ChildId> = (0..4).map(|_| tree.add_node(&g, cell(1)).unwrap()).collect();
    solve(&mut tree);
    let geometry = tree.view(&g).unwrap().grid_geometry().unwrap();
    assert_eq!(geometry.columns, [[5.0, 105.0], [115.0, 210.0], [220.0, 505.0]]);
    assert_eq!(geometry.rows, [[0.0, 10.0], [12.0, 22.0]]);
    assert_eq!(tree.view(&items[3]).unwrap().grid_cell(), Some([0, 1]));
    assert_eq!(tree.view(&items[2]).unwrap().grid_cell(), Some([2, 0]));
}
