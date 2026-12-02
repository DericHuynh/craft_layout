//! The node spec API (`LAYOUT.md` §2.5): parts by owner, items checked
//! against their parent's layout, typed handles; trees built from specs lay
//! out exactly as the same trees in `LayoutParams`.

use craft_layout::*;

fn rects(tree: &LayoutTree, nodes: &[NodeId]) -> Vec<XyRect> {
    nodes.iter().map(|n| tree.layout(n).unwrap()).collect()
}

const WINDOW: Xy<f32> = Xy { x: 400.0, y: 300.0 };

#[test]
fn specs_lay_out_as_their_params() {
    // A row with a fixed child, a growing child and one out of the flow;
    // inside it a wrapping, balanced sequence and a grid with a spanning item.
    let mut a = LayoutTree::<()>::new();
    let root = a.set_root(BoxRules::FILL, Measure::NONE, Sequence::ROW.gap(4.0)).unwrap();
    let fixed = a.add_child(&root, BoxRules::sized(Size::Pixels(50.0), Size::Pixels(20.0)), Measure::NONE, Overlay::default(), SequenceItem::DEFAULT).unwrap();
    let grow = a.add_child(&root, BoxRules::sized(Size::Fill, Size::Fill), Measure::NONE, Sequence::COLUMN.wrap(3.0), SequenceItem { weight: 2.0, ..SequenceItem::DEFAULT }).unwrap();
    let free = a.add_free(&root, BoxRules::sized(Size::Pixels(10.0), Size::Pixels(10.0)), Measure::NONE, Overlay::default(),
        OverlayItem { place: Xy::new(Place { pos: Pos::PixelsFromEnd(5.0), anchor: Anchor::End }, Place::START), ..OverlayItem::DEFAULT }).unwrap();
    let grid = a.add_child(&grow, BoxRules::sized(Size::Fill, Size::FitContent), Measure::NONE,
        Grid { gap: Xy::new(2.0, 2.0), ..Grid::columns(GridTemplate::repeat(3, Track::fr(1.0))) }, SequenceItem::DEFAULT).unwrap();
    let cells: Vec<_> = (0..4).map(|i| {
        let span = if i == 1 { 2 } else { 1 };
        a.add_child(&grid, BoxRules::sized(Size::Fill, Size::Pixels(10.0)), Measure::NONE, Overlay::default(), GridItem { span: Xy::new(span, 1), ..GridItem::DEFAULT }).unwrap()
    }).collect();
    a.solve_layout(WINDOW).unwrap();

    let mut b = LayoutTree::<()>::new();
    let broot = b.root();
    let row = |spacing| LayoutParams { size: Xy::new(Size::Fill, Size::Fill), position: Xy::new_symm(Pos::Start), anchor: Xy::new_symm(Anchor::Start),
        children_layout: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing, lines: None }, ..LayoutParams::DEFAULT };
    b.update_node_params(&broot, row(4.0)).unwrap();
    let start = |p: LayoutParams| LayoutParams { position: Xy::new_symm(Pos::Start), anchor: Xy::new_symm(Anchor::Start), ..p };
    let bfixed = b.add_node(&broot, start(LayoutParams { size: Xy::new(Size::Pixels(50.0), Size::Pixels(20.0)), ..LayoutParams::DEFAULT })).unwrap();
    let bgrow = b.add_node(&broot, start(LayoutParams { size: Xy::new(Size::Fill, Size::Fill), fill_weight: 2.0,
        children_layout: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: 0.0, lines: Some(craft_layout::Lines::new(3.0)) }, ..LayoutParams::DEFAULT })).unwrap();
    let bfree = b.add_node(&broot, LayoutParams { size: Xy::new(Size::Pixels(10.0), Size::Pixels(10.0)), free_placement: true,
        position: Xy::new(Pos::PixelsFromEnd(5.0), Pos::Start), anchor: Xy::new(Anchor::End, Anchor::Start), ..LayoutParams::DEFAULT }).unwrap();
    let bgrid = b.add_node(&bgrow, start(LayoutParams { size: Xy::new(Size::Fill, Size::FitContent),
        children_layout: ChildrenLayout::Grid { columns: MainAxisCellSize::Count(3), spacing_x: 2.0, spacing_y: 2.0, main_axis: Axis::X, backfill: false, lanes: false },
        ..LayoutParams::DEFAULT })).unwrap();
    let bcells: Vec<_> = (0..4).map(|i| b.add_node(&bgrid, start(LayoutParams { size: Xy::new(Size::Fill, Size::Pixels(10.0)), grid_span: Xy::new(if i == 1 { 2 } else { 1 }, 1), ..LayoutParams::DEFAULT })).unwrap()).collect();
    b.solve_layout(WINDOW).unwrap();

    let ours: Vec<NodeId> = [root.id(), fixed.id(), grow.id(), free.id(), grid.id()].into_iter().cloned().chain(cells.iter().map(|c| c.id().clone())).collect();
    let theirs: Vec<NodeId> = [broot, (*bfixed).clone(), (*bgrow).clone(), (*bfree).clone(), (*bgrid).clone()].into_iter().chain(bcells.iter().map(|c| (**c).clone())).collect();
    assert_eq!(rects(&a, &ours), rects(&b, &theirs));
    assert_eq!(a.layout(free.id()).unwrap().x, [385.0, 395.0], "out of the flow, 5 in from the right");
    // Each spec reads back as written.
    let spec = a.spec(cells[1].id()).unwrap();
    assert_eq!(spec.item, Item::Grid(GridItem { span: Xy::new(2, 1), ..GridItem::DEFAULT }));
    assert_eq!(a.spec(grow.id()).unwrap().layout, Layout::Sequence(Sequence::COLUMN.wrap(3.0)));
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
    let to_grid = Layout::Grid(Grid::columns(GridTemplate::repeat(2, Track::fr(1.0))));
    assert_eq!(tree.set_layout(&root, to_grid), Err(TreeError::ItemMismatch), "the children's sequence items do not fit a grid");
    let before = *tree.params(&a).unwrap();
    tree.set_layout_with(&root, to_grid, |child| if **child == *free { Item::Overlay(OverlayItem::DEFAULT) } else { Item::Grid(GridItem { span: Xy::new(2, 1), ..GridItem::DEFAULT }) }).unwrap();
    assert_eq!(tree.layout_kind(&root), Ok(LayoutKind::Grid));
    assert_eq!(tree.spec(&a).unwrap().item, Item::Grid(GridItem { span: Xy::new(2, 1), ..GridItem::DEFAULT }));
    assert_ne!(*tree.params(&a).unwrap(), before);
    tree.set_rules(&a, BoxRules::sized(Size::Fill, Size::Pixels(10.0))).unwrap();
    assert_eq!(tree.spec(&a).unwrap().item, Item::Grid(GridItem { span: Xy::new(2, 1), ..GridItem::DEFAULT }), "changing its rules keeps its item");
    tree.solve_layout(WINDOW).unwrap();
    assert_eq!(tree.layout(&a).unwrap().x, [0.0, 400.0], "stretched across both columns it spans");
}

#[test]
fn rearranging_a_typed_node_gives_a_handle_of_its_new_layout() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.set_root(BoxRules::FILL, Measure::NONE, Sequence::COLUMN).unwrap();
    let kids: Vec<_> = (0..3).map(|_| tree.add_child(&root, BoxRules::sized(Size::Fill, Size::Pixels(10.0)), Measure::NONE, Overlay::default(), SequenceItem::DEFAULT).unwrap()).collect();
    let grid: Handle<Grid> = tree.rearrange(root, Grid::columns(GridTemplate::repeat(3, Track::fr(1.0))), |_| GridItem::DEFAULT).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    let xs: Vec<f32> = kids.iter().map(|k| tree.layout(k.id()).unwrap().x[0]).collect();
    assert!((xs[1] - 133.333).abs() < 0.01 && (xs[2] - 266.667).abs() < 0.01, "three columns: {xs:?}");
    let _more = tree.add_child(&grid, BoxRules::FIT, Measure::NONE, Overlay::default(), GridItem::DEFAULT).unwrap();
}

/// Change detection per part (`LAYOUT.md` §2.5): a setter writes its own
/// part of a node, so what the other parts hold stays, and each edit of a
/// solved tree lays out as a tree built that way.
#[test]
fn a_part_edit_keeps_the_other_parts_and_relays_out() {
    fn build(rules: BoxRules, layout: Sequence, item: SequenceItem, measure: Measure) -> (LayoutTree, Vec<NodeId>) {
        let mut tree = LayoutTree::<()>::new();
        let root = tree.set_root(BoxRules::FILL, Measure::NONE, layout).unwrap();
        let first = tree.add_child(&root, rules, measure, Overlay::default(), item).unwrap();
        let second = tree.add_child(&root, BoxRules::sized(Size::Fill, Size::Pixels(30.0)), Measure::NONE, Overlay::default(), SequenceItem::DEFAULT).unwrap();
        // What no part of the spec holds: its shape, set through its parameters.
        let shaped = LayoutParams { outline: Outline::Capsule, ..*tree.params(first.id()).unwrap() };
        tree.update_node_params(first.id(), shaped).unwrap();
        let ids = vec![root.id().clone(), first.id().clone(), second.id().clone()];
        (tree, ids)
    }
    let rules = BoxRules::sized(Size::Pixels(40.0), Size::Pixels(20.0));
    let item = SequenceItem::DEFAULT;
    let margin = Xy::new([Margin::px(6.0).unwrap(), Margin::ZERO], [Margin::ZERO; 2]);
    let wider = BoxRules::sized(Size::Pixels(90.0), Size::Pixels(20.0)).padded(2.0);
    let moved = SequenceItem { weight: 3.0, cross: Place::CENTER, margin };
    let image = Measure { image: Some(Xy::new(12.0, 34.0)), ..Measure::NONE };
    let column = Sequence::COLUMN.gap(5.0);

    let (mut tree, ids) = build(rules, Sequence::ROW.gap(4.0), item, Measure::NONE);
    tree.solve_layout(WINDOW).unwrap();
    // Rules.
    tree.set_rules(&ids[1], wider).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    let (mut fresh, fresh_ids) = build(wider, Sequence::ROW.gap(4.0), item, Measure::NONE);
    fresh.solve_layout(WINDOW).unwrap();
    assert_eq!(rects(&tree, &ids), rects(&fresh, &fresh_ids), "rules");
    assert_eq!(tree.params(&ids[1]).unwrap().outline, Outline::Capsule, "its shape stays");
    // Item.
    tree.set_item(&ids[1], Item::Sequence(moved)).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    let (mut fresh, fresh_ids) = build(wider, Sequence::ROW.gap(4.0), moved, Measure::NONE);
    fresh.solve_layout(WINDOW).unwrap();
    assert_eq!(rects(&tree, &ids), rects(&fresh, &fresh_ids), "item");
    assert_eq!(tree.params(&ids[1]).unwrap().padding, wider.padding, "its rules stay");
    // Measure.
    tree.set_measure(&ids[1], image).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    let (mut fresh, fresh_ids) = build(wider, Sequence::ROW.gap(4.0), moved, image);
    fresh.solve_layout(WINDOW).unwrap();
    assert_eq!(rects(&tree, &ids), rects(&fresh, &fresh_ids), "measure");
    // Layout, of the parent: its children's items fit the new one.
    tree.set_layout(&ids[0], Layout::Sequence(column)).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    let (mut fresh, fresh_ids) = build(wider, column, moved, image);
    fresh.solve_layout(WINDOW).unwrap();
    assert_eq!(rects(&tree, &ids), rects(&fresh, &fresh_ids), "layout");
    let params = *tree.params(&ids[1]).unwrap();
    assert_eq!((params.outline, params.fill_weight, params.image), (Outline::Capsule, 3.0, Some(Xy::new(12.0, 34.0))));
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
    let leaf = tree.add_child(&group, BoxRules::sized(Size::Pixels(10.0), Size::Pixels(10.0)), Measure::NONE, Overlay::default(), SequenceItem::DEFAULT).unwrap();
    let hidden = LayoutParams { disabled: true, ..*tree.params(group.id()).unwrap() };
    tree.update_node_params(group.id(), hidden).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    // Edited while hidden by its parent.
    tree.set_rules(leaf.id(), BoxRules::sized(Size::Pixels(25.0), Size::Pixels(10.0))).unwrap();
    let shown = LayoutParams { disabled: false, ..*tree.params(group.id()).unwrap() };
    tree.update_node_params(group.id(), shown).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    assert!(!tree.params(leaf.id()).unwrap().disabled, "shown again with its parent");
    assert_eq!(tree.layout(leaf.id()).unwrap().x, [0.0, 25.0]);
}
