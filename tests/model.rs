//! The node spec API (`docs/history/LAYOUT.md` §2.5): parts by owner, items checked
//! against their parent's layout, typed handles; trees built from specs lay
//! out exactly as the same trees in `LayoutParams`.

use craft_layout::*;

fn rects(tree: &LayoutTree, nodes: &[NodeId]) -> Vec<XyRect> {
    nodes.iter().map(|n| tree.layout(n).unwrap()).collect()
}

const WINDOW: Xy<Lu> = Xy { x: Lu::px(400), y: Lu::px(300) };

#[test]
fn specs_lay_out_as_their_params() {
    // A row with a fixed child, a growing child and one out of the flow;
    // inside it a wrapping, balanced sequence and a grid with a spanning item.
    let mut a = LayoutTree::<()>::new();
    let root = a.set_root(BoxRules::FILL, Measure::NONE, Sequence::ROW.gap(Lu::px(4))).unwrap();
    let fixed = a.add_child(&root, BoxRules::sized(Size::Pixels(Lu::px(50)), Size::Pixels(Lu::px(20))), Measure::NONE, Overlay::default(), SequenceItem::DEFAULT).unwrap();
    let grow = a.add_child(&root, BoxRules::sized(Size::Fill, Size::Fill), Measure::NONE, Sequence::COLUMN.wrap(Lu::px(3)), SequenceItem { weight: Factor::whole(2), ..SequenceItem::DEFAULT }).unwrap();
    let free = a.add_free(&root, BoxRules::sized(Size::Pixels(Lu::px(10)), Size::Pixels(Lu::px(10))), Measure::NONE, Overlay::default(),
        OverlayItem { place: Xy::new(Place { pos: Pos::PixelsFromEnd(Lu::px(5)), anchor: Anchor::End }, Place::START), ..OverlayItem::DEFAULT }).unwrap();
    let grid = a.add_child(&grow, BoxRules::sized(Size::Fill, Size::FitContent), Measure::NONE,
        Grid { gap: Xy::new(Lu::px(2), Lu::px(2)), ..Grid::columns(GridTemplate::repeat(3, Track::fr(Factor::ONE))) }, SequenceItem::DEFAULT).unwrap();
    let cells: Vec<_> = (0..4).map(|i| {
        let span = if i == 1 { 2 } else { 1 };
        a.add_child(&grid, BoxRules::sized(Size::Fill, Size::Pixels(Lu::px(10))), Measure::NONE, Overlay::default(), GridItem { span: Xy::new(span, 1), ..GridItem::DEFAULT }).unwrap()
    }).collect();
    a.solve_layout(WINDOW).unwrap();

    let mut b = LayoutTree::<()>::new();
    let broot = b.root();
    let row = |spacing| LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Fill, Size::Fill), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing, lines: None }, ..LayoutParams::DEFAULT.layout },
        item: ItemParams { position: Xy::new_symm(Pos::Start), anchor: Xy::new_symm(Anchor::Start), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    };
    b.update_node_params(&broot, row(Lu::px(4))).unwrap();
    let start = |p: LayoutParams| LayoutParams { item: ItemParams { position: Xy::new_symm(Pos::Start), anchor: Xy::new_symm(Anchor::Start), ..p.item }, ..p };
    let bfixed = b.add_node(&broot, start(LayoutParams { rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(50)), Size::Pixels(Lu::px(20))), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT })).unwrap();
    let bgrow = b.add_node(&broot, start(LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Fill, Size::Fill), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::ZERO, lines: Some(craft_layout::Lines::new(Lu::px(3))) }, ..LayoutParams::DEFAULT.layout },
        item: ItemParams { fill_weight: Factor::whole(2), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    })).unwrap();
    let bfree = b.add_node(&broot, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(10)), Size::Pixels(Lu::px(10))), ..LayoutParams::DEFAULT.rules },
        item: ItemParams { free_placement: true, position: Xy::new(Pos::PixelsFromEnd(Lu::px(5)), Pos::Start), anchor: Xy::new(Anchor::End, Anchor::Start), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let bgrid = b.add_node(&bgrow, start(LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Grid { columns: MainAxisCellSize::Count(3), spacing_x: Lu::px(2), spacing_y: Lu::px(2), main_axis: Axis::X, backfill: false, lanes: false }, ..LayoutParams::DEFAULT.layout },
        ..LayoutParams::DEFAULT
    })).unwrap();
    let bcells: Vec<_> = (0..4).map(|i| b.add_node(&bgrid, start(LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(10))), ..LayoutParams::DEFAULT.rules }, item: ItemParams { grid_span: Xy::new(if i == 1 { 2 } else { 1 }, 1), ..LayoutParams::DEFAULT.item }, ..LayoutParams::DEFAULT })).unwrap()).collect();
    b.solve_layout(WINDOW).unwrap();

    let ours: Vec<NodeId> = [root.id(), fixed.id(), grow.id(), free.id(), grid.id()].into_iter().cloned().chain(cells.iter().map(|c| c.id().clone())).collect();
    let theirs: Vec<NodeId> = [broot, (*bfixed).clone(), (*bgrow).clone(), (*bfree).clone(), (*bgrid).clone()].into_iter().chain(bcells.iter().map(|c| (**c).clone())).collect();
    assert_eq!(rects(&a, &ours), rects(&b, &theirs));
    assert_eq!(a.layout(free.id()).unwrap().x, [Lu::px(385), Lu::px(395)], "out of the flow, 5 in from the right");
    // Each spec reads back as written.
    let spec = a.spec(cells[1].id()).unwrap();
    assert_eq!(spec.item, Item::Grid(GridItem { span: Xy::new(2, 1), ..GridItem::DEFAULT }));
    assert_eq!(a.spec(grow.id()).unwrap().layout, Layout::Sequence(Sequence::COLUMN.wrap(Lu::px(3))));
    assert_eq!(a.spec(free.id()).unwrap().lower(), *a.params(free.id()).unwrap());
}

#[test]
fn items_must_fit_their_parents_layout() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    tree.set_root(BoxRules::FILL, Measure::NONE, Sequence::ROW).unwrap();
    let grid_item = NodeSpec::new(BoxRules::FIT, Layout::Overlay(Overlay::default()), Item::Grid(GridItem::DEFAULT));
    assert_eq!(tree.add(&root, grid_item), Err(TreeError::ItemMismatch), "a grid item in a row");
    let a = tree.add(&root, NodeSpec::new(BoxRules::FIT, Layout::Overlay(Overlay::default()), Item::Sequence(SequenceItem::DEFAULT))).unwrap();
    let free = tree.add(&root, NodeSpec::new(BoxRules::FIT, Layout::Overlay(Overlay::default()), Item::Overlay(OverlayItem::DEFAULT))).unwrap();
    assert_eq!(tree.set_item(&a, Item::Grid(GridItem::DEFAULT)), Err(TreeError::ItemMismatch));
    // Row to column keeps the items; row to grid needs new ones.
    tree.set_layout(&root, Layout::Sequence(Sequence::COLUMN)).unwrap();
    let to_grid = Layout::Grid(Grid::columns(GridTemplate::repeat(2, Track::fr(Factor::ONE))));
    assert_eq!(tree.set_layout(&root, to_grid), Err(TreeError::ItemMismatch), "the children's sequence items do not fit a grid");
    let before = *tree.params(&a).unwrap();
    tree.set_layout_with(&root, to_grid, |child| if **child == *free { Item::Overlay(OverlayItem::DEFAULT) } else { Item::Grid(GridItem { span: Xy::new(2, 1), ..GridItem::DEFAULT }) }).unwrap();
    assert_eq!(tree.layout_kind(&root), Ok(LayoutKind::Grid));
    assert_eq!(tree.spec(&a).unwrap().item, Item::Grid(GridItem { span: Xy::new(2, 1), ..GridItem::DEFAULT }));
    assert_ne!(*tree.params(&a).unwrap(), before);
    tree.set_rules(&a, BoxRules::sized(Size::Fill, Size::Pixels(Lu::px(10)))).unwrap();
    assert_eq!(tree.spec(&a).unwrap().item, Item::Grid(GridItem { span: Xy::new(2, 1), ..GridItem::DEFAULT }), "changing its rules keeps its item");
    tree.solve_layout(WINDOW).unwrap();
    assert_eq!(tree.layout(&a).unwrap().x, [Lu::ZERO, Lu::px(400)], "stretched across both columns it spans");
}

#[test]
fn rearranging_a_typed_node_gives_a_handle_of_its_new_layout() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.set_root(BoxRules::FILL, Measure::NONE, Sequence::COLUMN).unwrap();
    let kids: Vec<_> = (0..3).map(|_| tree.add_child(&root, BoxRules::sized(Size::Fill, Size::Pixels(Lu::px(10))), Measure::NONE, Overlay::default(), SequenceItem::DEFAULT).unwrap()).collect();
    let grid: Handle<Grid> = tree.rearrange(root, Grid::columns(GridTemplate::repeat(3, Track::fr(Factor::ONE))), |_| GridItem::DEFAULT).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    let xs: Vec<Lu> = kids.iter().map(|k| tree.layout(k.id()).unwrap().x[0]).collect();
    assert!((xs[1] - Lu::from_px(133.333)).abs() < Lu::from_px(0.01) && (xs[2] - Lu::from_px(266.667)).abs() < Lu::from_px(0.01), "three columns: {xs:?}");
    let _more = tree.add_child(&grid, BoxRules::FIT, Measure::NONE, Overlay::default(), GridItem::DEFAULT).unwrap();
}

/// Change detection per part (`docs/history/LAYOUT.md` §2.5): a setter writes its own
/// part of a node, so what the other parts hold stays, and each edit of a
/// solved tree lays out as a tree built that way.
#[test]
fn a_part_edit_keeps_the_other_parts_and_relays_out() {
    fn build(rules: BoxRules, layout: Sequence, item: SequenceItem, measure: Measure) -> (LayoutTree, Vec<NodeId>) {
        let mut tree = LayoutTree::<()>::new();
        let root = tree.set_root(BoxRules::FILL, Measure::NONE, layout).unwrap();
        let first = tree.add_child(&root, rules, measure, Overlay::default(), item).unwrap();
        let second = tree.add_child(&root, BoxRules::sized(Size::Fill, Size::Pixels(Lu::px(30))), Measure::NONE, Overlay::default(), SequenceItem::DEFAULT).unwrap();
        // What no part of the spec holds: its shape, set through its parameters.
        let shaped = LayoutParams { node: NodeParams { outline: Outline::Capsule, ..(*tree.params(first.id()).unwrap()).node }, ..*tree.params(first.id()).unwrap() };
        tree.update_node_params(first.id(), shaped).unwrap();
        let ids = vec![root.id().clone(), first.id().clone(), second.id().clone()];
        (tree, ids)
    }
    let rules = BoxRules::sized(Size::Pixels(Lu::px(40)), Size::Pixels(Lu::px(20)));
    let item = SequenceItem::DEFAULT;
    let margin = Xy::new([Margin::px(Lu::px(6)).unwrap(), Margin::ZERO], [Margin::ZERO; 2]);
    let wider = BoxRules::sized(Size::Pixels(Lu::px(90)), Size::Pixels(Lu::px(20))).padded(Lu::px(2));
    let moved = SequenceItem { weight: Factor::whole(3), cross: Place::CENTER, margin };
    let image = Measure { image: Some(Xy::new(Lu::px(12), Lu::px(34))), ..Measure::NONE };
    let column = Sequence::COLUMN.gap(Lu::px(5));

    let (mut tree, ids) = build(rules, Sequence::ROW.gap(Lu::px(4)), item, Measure::NONE);
    tree.solve_layout(WINDOW).unwrap();
    // Rules.
    tree.set_rules(&ids[1], wider).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    let (mut fresh, fresh_ids) = build(wider, Sequence::ROW.gap(Lu::px(4)), item, Measure::NONE);
    fresh.solve_layout(WINDOW).unwrap();
    assert_eq!(rects(&tree, &ids), rects(&fresh, &fresh_ids), "rules");
    assert_eq!(tree.params(&ids[1]).unwrap().node.outline, Outline::Capsule, "its shape stays");
    // Item.
    tree.set_item(&ids[1], Item::Sequence(moved)).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    let (mut fresh, fresh_ids) = build(wider, Sequence::ROW.gap(Lu::px(4)), moved, Measure::NONE);
    fresh.solve_layout(WINDOW).unwrap();
    assert_eq!(rects(&tree, &ids), rects(&fresh, &fresh_ids), "item");
    assert_eq!(tree.params(&ids[1]).unwrap().rules.padding, wider.padding, "its rules stay");
    // Measure.
    tree.set_measure(&ids[1], image).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    let (mut fresh, fresh_ids) = build(wider, Sequence::ROW.gap(Lu::px(4)), moved, image);
    fresh.solve_layout(WINDOW).unwrap();
    assert_eq!(rects(&tree, &ids), rects(&fresh, &fresh_ids), "measure");
    // Layout, of the parent: its children's items fit the new one.
    tree.set_layout(&ids[0], Layout::Sequence(column)).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    let (mut fresh, fresh_ids) = build(wider, column, moved, image);
    fresh.solve_layout(WINDOW).unwrap();
    assert_eq!(rects(&tree, &ids), rects(&fresh, &fresh_ids), "layout");
    let params = *tree.params(&ids[1]).unwrap();
    assert_eq!((params.node.outline, params.item.fill_weight, params.measure.image), (Outline::Capsule, Factor::whole(3), Some(Xy::new(Lu::px(12), Lu::px(34)))));
    // The same part written again changes nothing.
    tree.set_rules(&ids[1], wider).unwrap();
    assert!(!tree.solve_layout(WINDOW).unwrap().rebuilt_graph);
}

/// A part edit under a disabled ancestor does not make the node's own
/// visibility that of its ancestor.
#[test]
fn a_part_edit_keeps_its_own_visibility() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.set_root(BoxRules::FILL, Measure::NONE, Sequence::ROW).unwrap();
    let group = tree.add_child(&root, BoxRules::FIT, Measure::NONE, Sequence::ROW, SequenceItem::DEFAULT).unwrap();
    let leaf = tree.add_child(&group, BoxRules::sized(Size::Pixels(Lu::px(10)), Size::Pixels(Lu::px(10))), Measure::NONE, Overlay::default(), SequenceItem::DEFAULT).unwrap();
    let hidden = LayoutParams { node: NodeParams { disabled: true, ..(*tree.params(group.id()).unwrap()).node }, ..*tree.params(group.id()).unwrap() };
    tree.update_node_params(group.id(), hidden).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    // Edited while hidden by its parent.
    tree.set_rules(leaf.id(), BoxRules::sized(Size::Pixels(Lu::px(25)), Size::Pixels(Lu::px(10)))).unwrap();
    let shown = LayoutParams { node: NodeParams { disabled: false, ..(*tree.params(group.id()).unwrap()).node }, ..*tree.params(group.id()).unwrap() };
    tree.update_node_params(group.id(), shown).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    assert!(!tree.params(leaf.id()).unwrap().node.disabled, "shown again with its parent");
    assert_eq!(tree.layout(leaf.id()).unwrap().x, [Lu::ZERO, Lu::px(25)]);
}
