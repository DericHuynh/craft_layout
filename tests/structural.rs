use craft_layout::*;

/// How many `per` fit in `total`, rounded up (both positive), in pixels.
fn ceil_div(total: Lu, per: Lu) -> Lu {
    Lu::px(((total.units() + per.units() - 1) / per.units()) as i32)
}

const WINDOW: Xy<Lu> = Xy::new(Lu::px(640), Lu::px(480));

#[test]
fn fixed_fill_group_matches_the_general_path_on_both_axes() {
    for axis in [Axis::X, Axis::Y] {
        let make_tree = |disabled_child| {
            let mut tree = LayoutTree::<()>::new();
            let root = tree.root();
            tree.update_node_params(&root, LayoutParams {
                rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(320)), Size::Pixels(Lu::px(96))), ..LayoutParams::DEFAULT.rules },
                layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None }, ..LayoutParams::DEFAULT.layout },
                ..LayoutParams::DEFAULT
            }).unwrap();
            let children = [Factor::whole(16777216), Factor::ONE, Factor::whole(2), Factor::whole(4096)].map(|fill_weight| {
                tree.add_node(&root, LayoutParams { item: ItemParams { fill_weight, ..LayoutParams::DEFAULT.item }, ..LayoutParams::DEFAULT }).unwrap()
            });
            if disabled_child {
                tree.add_node(&root, LayoutParams { node: NodeParams { disabled: true, ..LayoutParams::DEFAULT.node }, ..LayoutParams::DEFAULT }).unwrap();
            }
            (tree, children)
        };
        let (mut fast, fast_children) = make_tree(false);
        let (mut general, general_children) = make_tree(true);
        for weight in [Factor::ONE, Factor::whole(8)] {
            for (tree, child) in [(&mut fast, &fast_children[1]), (&mut general, &general_children[1])] {
                tree.update_node_params(child, LayoutParams { item: ItemParams { fill_weight: weight, ..LayoutParams::DEFAULT.item }, ..LayoutParams::DEFAULT }).unwrap();
                tree.solve_layout(WINDOW).unwrap();
                assert!(tree.warnings().is_empty());
            }
            for (a, b) in fast_children.iter().zip(&general_children) {
                let a = fast.layout(a).unwrap();
                let b = general.layout(b).unwrap();
                assert_eq!(a.x.map(Lu::units), b.x.map(Lu::units));
                assert_eq!(a.y.map(Lu::units), b.y.map(Lu::units));
            }
        }
    }
}

#[test]
fn warm_unit_fill_rechecks_current_count_and_weights() {
    let make = |disabled_child| {
        let mut tree = LayoutTree::<()>::new();
        let root = tree.root();
        tree.update_node_params(&root, LayoutParams {
            rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(320)), Size::Pixels(Lu::px(96))), ..LayoutParams::DEFAULT.rules },
            layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None }, ..LayoutParams::DEFAULT.layout },
            ..LayoutParams::DEFAULT
        }).unwrap();
        let children = (0..128).map(|_| tree.add_node(&root, LayoutParams::DEFAULT).unwrap()).collect::<Vec<_>>();
        if disabled_child {
            tree.add_node(&root, LayoutParams { node: NodeParams { disabled: true, ..LayoutParams::DEFAULT.node }, ..LayoutParams::DEFAULT }).unwrap();
        }
        (tree, root, children)
    };
    let (mut fast, fast_root, mut fast_ids) = make(false);
    let (mut general, general_root, mut general_ids) = make(true);
    for frame in 0..4 {
        for (tree, root, children) in [(&mut fast, &fast_root, &mut fast_ids), (&mut general, &general_root, &mut general_ids)] {
            if frame == 2 {
                children.push(tree.add_node(root, LayoutParams::DEFAULT).unwrap());
            }
            if frame == 3 {
                tree.update_node_params(&children[83], LayoutParams { item: ItemParams { fill_weight: Factor::whole(2), ..LayoutParams::DEFAULT.item }, ..LayoutParams::DEFAULT }).unwrap();
            }
            tree.invalidate();
            tree.solve_layout(WINDOW).unwrap();
            assert!(tree.warnings().is_empty());
        }
        for (fast_id, general_id) in fast_ids.iter().zip(&general_ids) {
            let a = fast.layout(fast_id).unwrap();
            let b = general.layout(general_id).unwrap();
            assert_eq!(a.x.map(Lu::units), b.x.map(Lu::units));
            assert_eq!(a.y.map(Lu::units), b.y.map(Lu::units));
        }
    }
}

#[test]
fn warm_fill_pair_rechecks_the_current_siblings() {
    for axis in [Axis::X, Axis::Y] {
        let make = |disabled_child| {
            let mut tree = LayoutTree::<()>::new();
            let root = tree.root();
            let panel = tree.add_node(&root, LayoutParams {
                rules: BoxRules { size: Xy::new(Size::Pixels(Lu::from_px(103.25)), Size::Pixels(Lu::from_px(85.5))), ..LayoutParams::DEFAULT.rules },
                layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None }, ..LayoutParams::DEFAULT.layout },
                item: ItemParams { position: Xy::new_symm(Pos::Start), ..LayoutParams::DEFAULT.item },
                ..LayoutParams::DEFAULT
            }).unwrap();
            let children = [Factor::ONE, Factor::from_f64(2.25)].map(|fill_weight| {
                tree.add_node(&panel, LayoutParams {
                    item: ItemParams { fill_weight, position: Xy::new_symm(Pos::Start), ..LayoutParams::DEFAULT.item },
                    ..LayoutParams::DEFAULT
                }).unwrap()
            });
            if disabled_child {
                tree.add_node(&panel, LayoutParams { node: NodeParams { disabled: true, ..LayoutParams::DEFAULT.node }, ..LayoutParams::DEFAULT }).unwrap();
            }
            (tree, panel, children)
        };
        let (mut fast, fast_panel, fast_children) = make(false);
        let (mut general, general_panel, general_children) = make(true);
        for frame in 0..4 {
            for (tree, panel, children) in [(&mut fast, &fast_panel, &fast_children), (&mut general, &general_panel, &general_children)] {
                if frame == 2 {
                    tree.update_node_params(&children[1], LayoutParams {
                        item: ItemParams { fill_weight: Factor::from_f64(13.25), position: Xy::new_symm(Pos::Start), ..LayoutParams::DEFAULT.item },
                        ..LayoutParams::DEFAULT
                    }).unwrap();
                } else if frame == 3 {
                    tree.add_node(panel, LayoutParams::DEFAULT).unwrap();
                }
                tree.invalidate();
                tree.solve_layout(WINDOW).unwrap();
                assert!(tree.warnings().is_empty());
            }
            for (a, b) in fast_children.iter().zip(&general_children) {
                let a = fast.layout(a).unwrap();
                let b = general.layout(b).unwrap();
                assert_eq!(a.x.map(Lu::units), b.x.map(Lu::units));
                assert_eq!(a.y.map(Lu::units), b.y.map(Lu::units));
            }
        }
    }
}

fn row() -> LayoutParams {
    LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(180)), Size::Pixels(Lu::px(80))), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: Lu::px(2), lines: None }, ..LayoutParams::DEFAULT.layout },
        item: ItemParams { position: Xy::new_symm(Pos::Start), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    }
}

fn label() -> LayoutParams {
    LayoutParams {
        rules: BoxRules { size: Xy::new(Size::FitContent, Size::FitContent), ..LayoutParams::DEFAULT.rules },
        measure: Measure { custom: ContentMeasure::HeightForWidth, ..LayoutParams::DEFAULT.measure },
        item: ItemParams { position: Xy::new_symm(Pos::Start), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    }
}

fn solve(tree: &mut LayoutTree<u32>, window: Xy<Lu>) -> (Result<BatchLayoutStats, BatchLayoutError>, Vec<NodeId>) {
    let mut calls = Vec::new();
    let outcome = tree.solve_layout_with_content_measure(window, |node, context, input| {
        calls.push(node);
        let width = Lu::px(*context.unwrap() as i32);
        let available = input.known_dimensions.x.unwrap_or(width).max(Lu::ONE);
        Xy::new(width, ceil_div(width, available) * Lu::px(11))
    });
    (outcome, calls)
}

fn compare_full(tree: &mut LayoutTree<u32>, window: Xy<Lu>) -> (Result<BatchLayoutStats, BatchLayoutError>, Vec<NodeId>) {
    let mut reference = tree.clone();
    reference.invalidate();
    let (full, _) = solve(&mut reference, window);
    assert!(full.is_ok(), "{full:?}");
    let result = solve(tree, window);
    assert_same_view(tree, &reference);
    result
}

fn assert_same_view<T>(tree: &LayoutTree<T>, reference: &LayoutTree<T>) {
    let mut nodes = vec![(tree.root(), reference.root())];
    while let Some((id, other_id)) = nodes.pop() {
        match (tree.layout(&id), reference.layout(&other_id)) {
            (Ok(a), Ok(b)) => {
                assert_eq!(a.x.map(Lu::units), b.x.map(Lu::units), "x on {id:?}");
                assert_eq!(a.y.map(Lu::units), b.y.map(Lu::units), "y on {id:?}");
            }
            (Err(TreeError::LayoutUnavailable), Err(TreeError::LayoutUnavailable)) => {}
            (a, b) => panic!("different layout availability on {id:?}: {a:?} vs {b:?}"),
        }
        let mut children = tree.children(&id).unwrap();
        let mut other_children = reference.children(&other_id).unwrap();
        loop {
            match (children.next(), other_children.next()) {
                (Some(child), Some(other_child)) => nodes.push((child.into(), other_child.into())),
                (None, None) => break,
                _ => panic!("different child counts on {id:?}"),
            }
        }
    }
}

#[test]
fn adjacent_aspect_ratio_edits_select_the_same_bound_as_a_full_solve() {
    let mut tree = LayoutTree::new();
    let root = tree.root();
    let mut params = LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(10)), Size::AspectRatio(Factor::ZERO)), min: Xy::new(None, Some(Size::Pixels(Lu::ONE))), max: Xy::new(None, Some(Size::Pixels(Lu::px(20)))), ..LayoutParams::DEFAULT.rules },
        item: ItemParams { position: Xy::new_symm(Pos::Start), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    };
    let leaf = tree.add_node(&root, params).unwrap();
    // Keep the change under the incremental work budget.
    for _ in 0..12 { tree.add_node(&root, LayoutParams::DEFAULT).unwrap(); }
    tree.solve_layout(WINDOW).unwrap();
    assert_eq!(tree.layout(&leaf).unwrap().y, [Lu::ZERO, Lu::px(20)]);
    // One unit below zero is an unbounded negative height (the minimum);
    // zero an unbounded one (the maximum).
    for (ratio, height) in [(Factor::from_units(-1), Lu::ONE), (Factor::ZERO, Lu::px(20))] {
        params.rules.size.y = Size::AspectRatio(ratio);
        tree.update_node_params(&leaf, params).unwrap();
        let (outcome, _) = compare_full(&mut tree, WINDOW);
        assert!(matches!(outcome, Ok(_)), "{outcome:?}");
        assert_eq!(tree.layout(&leaf).unwrap().y, [Lu::ZERO, height]);
    }
}

#[test]
fn fixed_leaf_edits_and_host_measurements_survive_pending_full_invalidation() {
    let mut tree = LayoutTree::new();
    let root = tree.root();
    let mut pixels = LayoutParams {
        rules: BoxRules { size: Xy::new_symm(Size::Pixels(Lu::px(10))), ..LayoutParams::DEFAULT.rules },
        item: ItemParams { position: Xy::new_symm(Pos::Start), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    };
    let box_id = tree.add_node(&root, pixels).unwrap();
    let measured = tree.add_node_with_context(&root, label(), 24).unwrap();
    solve(&mut tree, WINDOW).0.unwrap();

    tree.invalidate();
    pixels.rules.size.x = Size::Pixels(Lu::px(37));
    tree.update_node_params(&box_id, pixels).unwrap();
    let (outcome, calls) = solve(&mut tree, WINDOW);
    assert!(outcome.is_ok());
    assert_eq!(tree.layout(&box_id).unwrap().x, [Lu::ZERO, Lu::px(37)]);
    assert!(calls.contains(&measured));

    tree.invalidate();
    pixels.rules.max.x = Some(Size::Pixels(Lu::px(9)));
    tree.update_node_params(&box_id, pixels).unwrap();
    solve(&mut tree, WINDOW).0.unwrap();
    assert_eq!(tree.layout(&box_id).unwrap().x, [Lu::ZERO, Lu::px(9)]);
}

fn compare_structural(tree: &mut LayoutTree<u32>, window: Xy<Lu>) -> Vec<NodeId> {
    let (outcome, measured) = compare_full(tree, window);
    assert!(matches!(outcome, Ok(_)), "{outcome:?}");
    measured
}

fn independent_panels() -> (LayoutTree<u32>, ChildId, ChildId) {
    let mut tree = LayoutTree::new();
    let root = tree.root();
    let hot = tree.add_node(&root, row()).unwrap();
    let cold = tree.add_node(&root, row()).unwrap();
    let cold_label = tree.add_node_with_context(&cold, label(), 48).unwrap();
    for _ in 0..80 {
        tree.add_node_with_context(&cold, label(), 3).unwrap();
    }
    (tree, hot, cold_label)
}

#[test]
fn a_structural_batch_includes_content_edits_in_either_order() {
    for content_first in [true, false] {
        let (mut tree, row, other_label) = independent_panels();
        tree.add_node(&tree.root(), LayoutParams {
            layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: Lu::ZERO, lines: Some(craft_layout::Lines::new(Lu::ZERO)) }, ..LayoutParams::DEFAULT.layout },
            ..LayoutParams::DEFAULT
        }).unwrap();
        solve(&mut tree, WINDOW).0.unwrap();
        if content_first { tree.update_node_context(&other_label, Some(90)).unwrap(); }
        let inserted = tree.add_node_with_context(&row, label(), 16).unwrap();
        if !content_first { tree.update_node_context(&other_label, Some(90)).unwrap(); }
        let (outcome, measured) = compare_full(&mut tree, WINDOW);
        assert!(matches!(outcome, Ok(_)));
        assert!(measured.contains(&other_label) && measured.contains(&inserted));
    }
}

#[test]
fn insert_reorder_and_remove_preserve_unrelated_measurements() {
    let (mut tree, row, cold_label) = independent_panels();
    let left = tree.add_node_with_context(&row, label(), 27).unwrap();
    let fill = tree.add_node(&row, LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(7))), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }).unwrap();
    solve(&mut tree, WINDOW).0.unwrap();

    let right = tree.add_node_with_context(&row, label(), 42).unwrap();
    let (outcome, measured) = compare_full(&mut tree, WINDOW);
    assert!(matches!(outcome, Ok(_)), "{outcome:?}");
    assert!(measured.contains(&right));
    assert!(!measured.contains(&cold_label));
    assert_eq!(tree.layout(&fill).unwrap().x, [Lu::px(29), Lu::px(136)]);

    tree.move_node(&right, Destination::Before(&left)).unwrap();
    let (outcome, measured) = compare_full(&mut tree, WINDOW);
    assert!(matches!(outcome, Ok(_)), "{outcome:?}");
    assert!(!measured.contains(&cold_label));
    assert_eq!(tree.layout(&left).unwrap().x, [Lu::px(44), Lu::px(71)]);

    tree.remove(&left).unwrap();
    let (outcome, measured) = compare_full(&mut tree, WINDOW);
    assert!(matches!(outcome, Ok(_)), "{outcome:?}");
    assert!(!measured.contains(&cold_label));
    assert_eq!(tree.layout(&fill).unwrap().x, [Lu::px(44), Lu::px(180)]);
}

#[test]
fn reparent_and_coalesced_edits_preserve_subsequent_dependencies() {
    let (mut tree, first, cold_label) = independent_panels();
    let grid = tree.add_node(&tree.root(), LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Frac(Factor::HALF), Size::Pixels(Lu::px(45))), ..(row()).rules },
        layout: ChildrenParams {
            arrangement: ChildrenLayout::Grid {
                columns: MainAxisCellSize::Count(3), main_axis: Axis::X,
                spacing_x: Lu::from_px(2.5), spacing_y: Lu::px(3), backfill: true, lanes: false
            },
            ..(row()).layout
        },
        ..row()
    }).unwrap();
    let item = tree.add_node(&first, LayoutParams { rules: BoxRules { size: Xy::new_symm(Size::Fill), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }).unwrap();
    let child = tree.add_node_with_context(&item, label(), 33).unwrap();
    let neighbor = tree.add_node_with_context(&grid, label(), 9).unwrap();
    tree.set_pixel_scale(Some(PixelScale::new(Factor::from_f64(1.5)).unwrap()));
    solve(&mut tree, WINDOW).0.unwrap();

    tree.move_node(&item, Destination::Before(&neighbor)).unwrap();
    tree.add_node_with_context(&first, label(), 41).unwrap();
    tree.update_node_context(&child, Some(67)).unwrap();
    let measured = compare_structural(&mut tree, WINDOW);
    assert!(measured.contains(&child));

    let mut changed = *tree.params(&item).unwrap();
    changed.item.grid_span.x = 2;
    tree.update_node_params(&item, changed).unwrap();
    compare_full(&mut tree, WINDOW).0.unwrap();
    tree.update_node_context(&neighbor, Some(51)).unwrap();
    compare_full(&mut tree, Xy::new(Lu::px(517), Lu::px(480))).0.unwrap();

    tree.move_node(&item, Destination::LastChildOf(&first)).unwrap();
    let (outcome, measured) = compare_full(&mut tree, Xy::new(Lu::px(517), Lu::px(480)));
    assert!(matches!(outcome, Ok(_)), "{outcome:?}");
    assert!(!measured.contains(&cold_label));
}

#[test]
fn pending_edits_in_a_removed_subtree_do_not_reach_reused_slots() {
    let (mut tree, panel, _) = independent_panels();
    let group = tree.add_node(&panel, row()).unwrap();
    let text = tree.add_node_with_context(&group, label(), 13).unwrap();
    solve(&mut tree, WINDOW).0.unwrap();

    tree.update_node_context(&text, Some(28)).unwrap();
    let mut style = *tree.params(&group).unwrap();
    style.rules.size.x = Size::Pixels(Lu::px(37));
    tree.update_node_params(&group, style).unwrap();
    tree.add_node_with_context(&group, label(), 7).unwrap();
    tree.remove(&group).unwrap();
    let replacement = tree.add_node_with_context(&panel, label(), 61).unwrap();
    assert_ne!(replacement, group);
    assert_ne!(replacement, text);
    compare_structural(&mut tree, WINDOW);
    assert_eq!(tree.layout(&replacement).unwrap().x, [Lu::ZERO, Lu::px(61)]);

    tree.update_node_context(&replacement, Some(75)).unwrap();
    compare_full(&mut tree, WINDOW).0.unwrap();
    assert_eq!(tree.layout(&replacement).unwrap().x, [Lu::ZERO, Lu::px(75)]);
}

#[test]
fn a_structural_edit_can_introduce_and_remove_a_sizing_cycle() {
    let (mut tree, panel, _) = independent_panels();
    solve(&mut tree, WINDOW).0.unwrap();
    let cyclic = tree.add_node(&panel, LayoutParams {
        rules: BoxRules { size: Xy::new_symm(Size::AspectRatio(Factor::from_f64(1.5))), ..LayoutParams::DEFAULT.rules },
        ..LayoutParams::DEFAULT
    }).unwrap();
    compare_structural(&mut tree, WINDOW);
    assert!(tree.warnings().contains(&LayoutWarning::AspectRatioOnBothAxes { node: cyclic.clone().into() }));
    assert!(tree.warnings().iter().any(|warning| matches!(warning, LayoutWarning::Cycle { node, .. } if node == &*cyclic)));

    let sibling = tree.add_node_with_context(&panel, label(), 5).unwrap();
    compare_structural(&mut tree, WINDOW);
    tree.remove(&sibling).unwrap();
    tree.remove(&cyclic).unwrap();
    compare_structural(&mut tree, WINDOW);
    assert!(tree.warnings().is_empty());
    assert!(matches!(solve(&mut tree, WINDOW).0, Ok(BatchLayoutStats { computed: 0, .. })));
    let replacement = tree.add_node_with_context(&panel, label(), 25).unwrap();
    let (outcome, _) = compare_full(&mut tree, WINDOW);
    assert!(matches!(outcome, Ok(_)), "{outcome:?}");
    assert_eq!(tree.layout(&replacement).unwrap().x, [Lu::ZERO, Lu::px(25)]);
}

#[test]
fn moving_a_cyclic_leaf_replays_the_full_axis_order() {
    let window = Xy::new(Lu::px(100), Lu::px(80));
    let mut tree = LayoutTree::<()>::new();
    let fixed_parent = LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(31)), Size::Pixels(Lu::px(18))), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Free, ..LayoutParams::DEFAULT.layout },
        item: ItemParams { position: Xy::new_symm(Pos::Start), anchor: Xy::new_symm(Anchor::Start), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    };
    let first = tree.add_node(&tree.root(), fixed_parent).unwrap();
    let second = tree.add_node(&tree.root(), LayoutParams {
        item: ItemParams { position: Xy::new(Pos::Pixels(Lu::px(43)), Pos::Pixels(Lu::px(17))), ..fixed_parent.item },
        ..fixed_parent
    }).unwrap();
    let leaf = tree.add_node(&first, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::AspectRatio(Factor::whole(2)), Size::AspectRatio(Factor::whole(4))), min: Xy::new(Some(Size::Pixels(Lu::px(7))), Some(Size::Pixels(Lu::ONE))), ..LayoutParams::DEFAULT.rules },
        item: ItemParams { position: Xy::new_symm(Pos::Start), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    }).unwrap();

    tree.solve_layout(window).unwrap();
    assert_eq!(tree.layout(&leaf).unwrap(), Xy::new([Lu::ZERO, Lu::px(7)], [Lu::ZERO, Lu::ONE]));
    tree.move_node(&leaf, Destination::LastChildOf(&second)).unwrap();
    let mut full = tree.clone();
    full.invalidate();
    full.solve_layout(window).unwrap();
    assert!(matches!(
        tree.solve_layout(window),
        Ok(_)
    ));
    // Starting with Y would read the completed X minimum in the ratio and
    // produce height 7/4. Starting with X sees the provisional X value in Y.
    assert_eq!(tree.layout(&leaf).unwrap(), Xy::new([Lu::px(43), Lu::px(50)], [Lu::px(17), Lu::px(18)]));
    assert_same_view(&tree, &full);
}

#[test]
fn moving_a_cyclic_subtree_uses_the_new_fixed_parent_boundary() {
    let window = Xy::new(Lu::px(160), Lu::px(80));
    let mut tree = LayoutTree::<()>::new();
    let fixed = LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(30)), Size::Pixels(Lu::px(18))), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Free, ..LayoutParams::DEFAULT.layout },
        item: ItemParams { position: Xy::new_symm(Pos::Start), anchor: Xy::new_symm(Anchor::Start), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    };
    let first = tree.add_node(&tree.root(), fixed).unwrap();
    let second = tree.add_node(&tree.root(), LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(60)), Size::Pixels(Lu::px(18))), ..fixed.rules },
        item: ItemParams { position: Xy::new(Pos::Pixels(Lu::px(43)), Pos::Pixels(Lu::px(17))), ..fixed.item },
        ..fixed
    }).unwrap();
    let region = tree.add_node(&first, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Frac(Factor::HALF), Size::FitContent), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Free, ..LayoutParams::DEFAULT.layout },
        item: ItemParams { position: Xy::new_symm(Pos::Start), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    }).unwrap();
    tree.add_node(&region, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::AspectRatio(Factor::whole(2)), Size::AspectRatio(Factor::whole(4))), min: Xy::new(Some(Size::Pixels(Lu::px(7))), Some(Size::Pixels(Lu::ONE))), ..LayoutParams::DEFAULT.rules },
        ..LayoutParams::DEFAULT
    }).unwrap();

    tree.solve_layout(window).unwrap();
    assert_eq!(tree.layout(&region).unwrap().x, [Lu::ZERO, Lu::px(15)]);
    tree.move_node(&region, Destination::LastChildOf(&second)).unwrap();
    let mut full = tree.clone();
    full.invalidate();
    full.solve_layout(window).unwrap();
    assert!(matches!(
        tree.solve_layout(window),
        Ok(_)
    ));
    assert_eq!(tree.layout(&region).unwrap().x, [Lu::px(43), Lu::px(73)]);
    assert_same_view(&tree, &full);
}

#[test]
fn edits_below_a_disabled_parent_take_effect_when_reenabled() {
    let (mut tree, panel, _) = independent_panels();
    let child = tree.add_node_with_context(&panel, label(), 35).unwrap();
    solve(&mut tree, WINDOW).0.unwrap();

    let mut style = *tree.params(&panel).unwrap();
    style.node.disabled = true;
    tree.update_node_params(&panel, style).unwrap();
    tree.update_node_context(&child, Some(51)).unwrap();
    let new = tree.add_node_with_context(&panel, label(), 23).unwrap();
    let calls = compare_structural(&mut tree, WINDOW);
    assert!(!calls.contains(&child));
    assert!(!calls.contains(&new));

    style.node.disabled = false;
    tree.update_node_params(&panel, style).unwrap();
    compare_structural(&mut tree, WINDOW);
    assert_eq!(tree.layout(&child).unwrap().x, [Lu::ZERO, Lu::px(51)]);
    assert_eq!(tree.layout(&new).unwrap().x, [Lu::px(53), Lu::px(76)]);
}

/// A node disabled by its own params stays disabled when a hidden ancestor
/// shows again, and one moved out from under a hidden ancestor shows.
#[test]
fn own_disabled_nodes_stay_disabled_when_an_ancestor_shows_again() {
    let (mut tree, panel, _) = independent_panels();
    let first = tree.add_node_with_context(&panel, label(), 10).unwrap();
    let gone = tree.add_node_with_context(&panel, LayoutParams { node: NodeParams { disabled: true, ..(label()).node }, ..label() }, 20).unwrap();
    let inner = tree.add_node_with_context(&gone, label(), 5).unwrap();
    let last = tree.add_node_with_context(&panel, label(), 30).unwrap();
    compare_structural(&mut tree, WINDOW);
    let before = tree.layout(&last).unwrap().x;
    assert_eq!(before, [Lu::px(12), Lu::px(42)], "the disabled node takes no spacing");

    let mut style = *tree.params(&panel).unwrap();
    style.node.disabled = true;
    tree.update_node_params(&panel, style).unwrap();
    compare_structural(&mut tree, WINDOW);
    style.node.disabled = false;
    tree.update_node_params(&panel, style).unwrap();
    compare_structural(&mut tree, WINDOW);
    assert!(tree.params(&gone).unwrap().node.disabled && tree.params(&inner).unwrap().node.disabled);
    assert!(!tree.params(&first).unwrap().node.disabled);
    assert_eq!(tree.layout(&last).unwrap().x, before);

    // Hidden by its own params while the ancestor is hidden: still so after.
    style.node.disabled = true;
    tree.update_node_params(&panel, style).unwrap();
    tree.update_node_params(&first, LayoutParams { node: NodeParams { disabled: true, ..(label()).node }, ..label() }).unwrap();
    style.node.disabled = false;
    tree.update_node_params(&panel, style).unwrap();
    compare_structural(&mut tree, WINDOW);
    assert!(tree.params(&first).unwrap().node.disabled);
    assert_eq!(tree.layout(&last).unwrap().x, [Lu::ZERO, Lu::px(30)]);

    // Moved out from under a hidden ancestor, a node shows.
    style.node.disabled = true;
    tree.update_node_params(&panel, style).unwrap();
    tree.move_node(&last, Destination::LastChildOf(&tree.root())).unwrap();
    compare_structural(&mut tree, WINDOW);
    assert!(!tree.params(&last).unwrap().node.disabled);
}

#[test]
fn resizing_a_large_fill_group_reuses_unchanged_intrinsic_measurements() {
    let mut tree = LayoutTree::new();
    let root = tree.root();
    tree.update_node_params(&root, LayoutParams {
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None }, ..(*tree.params(&root).unwrap()).layout },
        ..*tree.params(&root).unwrap()
    }).unwrap();
    let item = LayoutParams {
        rules: BoxRules { size: Xy::new(Size::FitContent, Size::Fill), ..(label()).rules },
        measure: Measure { custom: ContentMeasure::Independent, ..(label()).measure },
        ..label()
    };
    for _ in 0..1024 {
        tree.add_node_with_context(&root, item, 15).unwrap();
    }
    solve(&mut tree, WINDOW).0.unwrap();
    let inserted = tree.add_node_with_context(&root, item, 27).unwrap();
    let measured = compare_structural(&mut tree, WINDOW);
    assert_eq!(measured, [NodeId::from(inserted.clone())]);

    tree.remove(&inserted).unwrap();
    assert!(compare_structural(&mut tree, WINDOW).is_empty());
}

#[test]
fn stack_tail_batches_cross_the_zero_share_boundary() {
    let mut tree = LayoutTree::new();
    let root = tree.root();
    let stack = tree.add_node(&root, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(80)), Size::Pixels(Lu::px(10))), ..(row()).rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::from_px(3.5), lines: None }, ..(row()).layout },
        ..row()
    }).unwrap();
    let item = LayoutParams { rules: BoxRules { size: Xy::new(Size::FitContent, Size::Fill), ..(label()).rules }, ..label() };
    let stretch = LayoutParams { rules: BoxRules { size: Xy::new_symm(Size::Fill), ..item.rules }, ..item };
    let first = tree.add_node_with_context(&stack, stretch, 12).unwrap();
    tree.add_node_with_context(&stack, item, 13).unwrap();
    let third = tree.add_node_with_context(&stack, item, 14).unwrap();
    solve(&mut tree, WINDOW).0.unwrap();
    assert_eq!(tree.layout(&first).unwrap().y, [Lu::ZERO, Lu::ONE]);

    let fourth = tree.add_node_with_context(&stack, item, 15).unwrap();
    let fifth = tree.add_node_with_context(&stack, stretch, 16).unwrap();
    assert_eq!(compare_structural(&mut tree, WINDOW), [NodeId::from(fourth.clone())]);
    assert_eq!(tree.layout(&first).unwrap().y, [Lu::ZERO, Lu::ZERO]);
    assert_eq!(tree.layout(&fifth).unwrap().y, [Lu::px(14), Lu::px(14)]);

    tree.remove(&fifth).unwrap();
    let (outcome, calls) = compare_full(&mut tree, WINDOW);
    // The removed item is not the scheduler's tracked tail, so the graph is
    // captured again; no content is measured again.
    assert!(outcome.is_ok(), "{outcome:?}");
    assert!(calls.is_empty());

    tree.remove(&fourth).unwrap();
    tree.remove(&third).unwrap();
    let replacement = tree.add_node_with_context(&stack, LayoutParams { item: ItemParams { fill_weight: Factor::whole(2), ..item.item }, ..item }, 17).unwrap();
    assert_eq!(compare_structural(&mut tree, WINDOW), [NodeId::from(replacement.clone())]);
    assert_eq!(tree.layout(&first).unwrap().y, [Lu::ZERO, Lu::from_px(0.75)]);
    assert_eq!(tree.layout(&replacement).unwrap().y, [Lu::from_px(8.5), Lu::px(10)]);

    let old = *tree.params(&first).unwrap();
    tree.update_node_params(&first, LayoutParams { rules: BoxRules { min: Xy::new(None, Some(Size::Pixels(Lu::px(2)))), ..old.rules }, ..old }).unwrap();
    tree.remove(&replacement).unwrap();
    compare_structural(&mut tree, WINDOW);
}

#[test]
fn changing_a_stack_tail_redistributes_space_around_pixel_bounds() {
    let mut tree = LayoutTree::new();
    let root = tree.root();
    tree.update_node_params(&root, LayoutParams {
        rules: BoxRules { size: Xy::new_symm(Size::Pixels(Lu::px(100))), ..(row()).rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None }, ..(row()).layout },
        ..row()
    }).unwrap();
    let item = LayoutParams { rules: BoxRules { size: Xy::new(Size::FitContent, Size::Fill), ..(label()).rules }, ..label() };
    tree.add_node_with_context(&root, LayoutParams { rules: BoxRules { min: Xy::new(None, Some(Size::Pixels(Lu::px(60)))), ..item.rules }, ..item }, 1).unwrap();
    tree.add_node_with_context(&root, LayoutParams { rules: BoxRules { max: Xy::new(None, Some(Size::Pixels(Lu::px(10)))), ..item.rules }, ..item }, 2).unwrap();
    let flexible = tree.add_node_with_context(&root, item, 3).unwrap();
    solve(&mut tree, WINDOW).0.unwrap();
    assert_eq!(tree.layout(&flexible).unwrap().y, [Lu::px(70), Lu::px(100)]);

    let added = tree.add_node_with_context(&root, item, 4).unwrap();
    assert_eq!(compare_structural(&mut tree, WINDOW), [NodeId::from(added.clone())]);
    assert_eq!(tree.layout(&flexible).unwrap().y, [Lu::px(70), Lu::px(85)]);
    tree.remove(&added).unwrap();
    assert!(compare_structural(&mut tree, WINDOW).is_empty());
    assert_eq!(tree.layout(&flexible).unwrap().y, [Lu::px(70), Lu::px(100)]);
}

#[test]
fn fit_content_root_tracks_insertions_and_removals() {
    let mut tree = LayoutTree::new();
    let root = tree.root();
    tree.update_node_params(&root, LayoutParams { rules: BoxRules { size: Xy::new_symm(Size::FitContent), ..(row()).rules }, ..row() }).unwrap();
    tree.add_node_with_context(&root, label(), 21).unwrap();
    solve(&mut tree, WINDOW).0.unwrap();

    let second = tree.add_node_with_context(&root, label(), 37).unwrap();
    assert!(compare_structural(&mut tree, WINDOW).contains(&second));
    assert_eq!(tree.layout(&root).unwrap().x, [Lu::ZERO, Lu::px(60)]);
    tree.remove(&second).unwrap();
    assert!(compare_structural(&mut tree, WINDOW).is_empty());
    assert_eq!(tree.layout(&root).unwrap().x, [Lu::ZERO, Lu::px(21)]);
}

#[test]
fn structural_style_and_content_edits_use_the_new_window() {
    let (mut tree, panel, cold_label) = independent_panels();
    let mut style = *tree.params(&panel).unwrap();
    style.rules.size.x = Size::Frac(Factor::HALF);
    tree.update_node_params(&panel, style).unwrap();
    let child = tree.add_node_with_context(&panel, label(), 27).unwrap();
    solve(&mut tree, WINDOW).0.unwrap();

    tree.update_node_context(&child, Some(45)).unwrap();
    style.layout.arrangement = ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None };
    tree.update_node_params(&panel, style).unwrap();
    let measured = compare_structural(&mut tree, Xy::new(Lu::px(400), Lu::px(300)));
    assert!(measured.contains(&child));
    assert!(!measured.contains(&cold_label));
    let [left, right] = tree.layout(&panel).unwrap().x;
    assert_eq!(right - left, Lu::px(200));
}

#[test]
fn coupled_edits_recheck_wrapping_measurements_at_the_resolved_width() {
    let mut tree = LayoutTree::new();
    let root = tree.root();
    tree.update_node_params(&root, row()).unwrap();
    let item = LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), ..(label()).rules }, ..label() };
    let a = tree.add_node_with_context(&root, item, 93).unwrap();
    let b = tree.add_node_with_context(&root, item, 142).unwrap();
    solve(&mut tree, WINDOW).0.unwrap();

    tree.move_node(&b, Destination::Before(&a)).unwrap();
    let measured = compare_structural(&mut tree, WINDOW);
    assert!(!measured.contains(&a));

    let c = tree.add_node_with_context(&root, item, 215).unwrap();
    let measured = compare_structural(&mut tree, WINDOW);
    assert!(measured.contains(&a) && measured.contains(&b) && measured.contains(&c));
    tree.update_node_context(&b, Some(44)).unwrap();
    tree.move_node(&c, Destination::Before(&b)).unwrap();
    let measured = compare_structural(&mut tree, WINDOW);
    assert!(measured.contains(&b));
    assert!(!measured.contains(&a));
}

#[test]
fn a_clean_fixed_panel_keeps_its_internal_flow_and_measurements() {
    let mut tree = LayoutTree::new();
    let root = tree.root();
    tree.update_node_params(&root, row()).unwrap();
    let panel = tree.add_node(&root, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(68)), Size::Pixels(Lu::px(76))), ..(row()).rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None }, ..(row()).layout },
        ..row()
    }).unwrap();
    let container = tree.add_node_with_context(&panel, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), ..(label()).rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: Lu::ONE, lines: Some(craft_layout::Lines::new(Lu::px(2))) }, ..(label()).layout },
        ..label()
    }, 37).unwrap();
    tree.add_node_with_context(&container, label(), 41).unwrap();
    tree.add_node_with_context(&container, label(), 50).unwrap();
    let flex = tree.add_node(&root, LayoutParams::DEFAULT).unwrap();
    solve(&mut tree, WINDOW).0.unwrap();

    let added = tree.add_node(&root, LayoutParams::DEFAULT).unwrap();
    assert!(compare_structural(&mut tree, WINDOW).is_empty());
    assert_eq!(tree.layout(&flex).unwrap().x[1] - tree.layout(&flex).unwrap().x[0], Lu::px(54));

    tree.update_node_context(&container, Some(97)).unwrap();
    tree.remove(&added).unwrap();
    assert!(compare_structural(&mut tree, WINDOW).contains(&container));
    tree.add_node_with_context(&container, label(), 21).unwrap();
    compare_structural(&mut tree, WINDOW);
}

#[test]
fn reparenting_reuses_content_at_the_same_width_and_refreshes_changed_inputs() {
    let mut tree = LayoutTree::new();
    let root = tree.root();
    let mut panel = LayoutParams { layout: ChildrenParams { arrangement: ChildrenLayout::Free, ..(row()).layout }, ..row() };
    let first = tree.add_node(&root, panel).unwrap();
    let second = tree.add_node(&root, panel).unwrap();
    panel.rules.size.x = Size::Pixels(Lu::px(63));
    let narrow = tree.add_node(&root, panel).unwrap();
    let item = tree.add_node_with_context(&first, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), ..(label()).rules },
        ..label()
    }, 149).unwrap();
    solve(&mut tree, WINDOW).0.unwrap();

    tree.move_node(&item, Destination::LastChildOf(&second)).unwrap();
    assert!(compare_structural(&mut tree, WINDOW).is_empty());
    tree.move_node(&item, Destination::LastChildOf(&narrow)).unwrap();
    assert_eq!(compare_structural(&mut tree, WINDOW), [NodeId::from(item.clone())]);
    tree.move_node(&item, Destination::LastChildOf(&first)).unwrap();
    compare_structural(&mut tree, WINDOW);
    tree.update_node_context(&item, Some(215)).unwrap();
    tree.move_node(&item, Destination::LastChildOf(&second)).unwrap();
    assert_eq!(compare_structural(&mut tree, WINDOW), [NodeId::from(item.clone())]);
}

#[test]
fn cyclic_column_region_keeps_full_placement() {
    let mut tree: LayoutTree<u32> = LayoutTree::new();
    let root = tree.root();
    tree.update_node_params(&root, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(200)), Size::Pixels(Lu::px(130))), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Free, ..LayoutParams::DEFAULT.layout },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let cold = tree.add_node_with_context(&root, label(), 37).unwrap();
    let parent = tree.add_node(&root, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(100)), Size::FitContent), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None }, ..LayoutParams::DEFAULT.layout },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let nested = tree.add_node(&parent, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Fill, Size::Fill), min: Xy::new(None, Some(Size::Frac(Factor::from_f64(0.65)))), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None }, ..LayoutParams::DEFAULT.layout },
        item: ItemParams { margin: Xy::new([Margin::ZERO; 2], [Margin::px(Lu::px(4)).unwrap(), Margin::px(Lu::px(-3)).unwrap()]), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    }).unwrap();
    tree.set_pixel_scale(Some(PixelScale::new(Factor::from_f64(1.25)).unwrap()));
    solve(&mut tree, WINDOW).0.unwrap();

    let cyclic = tree.add_node(&nested, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::AspectRatio(Factor::whole(2)), Size::AspectRatio(Factor::HALF)), min: Xy::new(Some(Size::Pixels(Lu::px(5))), Some(Size::Pixels(Lu::px(7)))), ..LayoutParams::DEFAULT.rules },
        item: ItemParams { margin: Xy::new([Margin::ZERO; 2], [Margin::px(Lu::from_px(8.5)).unwrap(), Margin::px(Lu::from_px(-2.25)).unwrap()]), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let measured = compare_structural(&mut tree, WINDOW);
    assert!(!measured.contains(&cold));
    assert!(tree.warnings().iter().any(|w| matches!(w, LayoutWarning::Cycle { node, .. } if node == &*cyclic)));
    // The separator pushes its following sibling down the column.
    let before = tree.layout(&cyclic).unwrap().y;

    let separator = tree.add_node(&nested, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::from_px(6.5))), ..LayoutParams::DEFAULT.rules },
        item: ItemParams { margin: Xy::new([Margin::ZERO; 2], [Margin::px(Lu::from_px(13.25)).unwrap(), Margin::px(Lu::px(5)).unwrap()]), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    }).unwrap();
    tree.move_node(&separator, Destination::Before(&cyclic)).unwrap();
    assert!(!compare_structural(&mut tree, WINDOW).contains(&cold));
    assert_ne!(before, tree.layout(&cyclic).unwrap().y);

    tree.remove(&cyclic).unwrap();
    assert!(!compare_structural(&mut tree, WINDOW).contains(&cold));
    assert!(tree.warnings().iter().all(|w| !matches!(w, LayoutWarning::Cycle { .. })));
}

#[test]
fn cyclic_stack_share_replays_declared_bounds_in_document_order() {
    let mut tree: LayoutTree<u32> = LayoutTree::new();
    let root = tree.root();
    tree.update_node_params(&root, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(200)), Size::Pixels(Lu::px(130))), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Free, ..LayoutParams::DEFAULT.layout },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let cold = tree.add_node_with_context(&root, label(), 37).unwrap();
    let stack = tree.add_node(&root, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::FitContent, Size::Pixels(Lu::px(20))), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: Lu::from_px(2.75), lines: None }, ..LayoutParams::DEFAULT.layout },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let fill = tree.add_node(&stack, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(8))), ..LayoutParams::DEFAULT.rules },
        item: ItemParams { fill_weight: Factor::whole(2), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    }).unwrap();
    tree.set_pixel_scale(Some(PixelScale::new(Factor::from_f64(1.25)).unwrap()));
    solve(&mut tree, WINDOW).0.unwrap();

    let cyclic = tree.add_node(&stack, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Fill, Size::AspectRatio(Factor::from_f64(0.75))), min: Xy::new(Some(Size::AspectRatio(Factor::from_f64(1.5))), Some(Size::Pixels(Lu::px(7)))), max: Xy::new(Some(Size::Pixels(Lu::px(42))), None), ..LayoutParams::DEFAULT.rules },
        item: ItemParams { margin: Xy::new([Margin::px(Lu::from_px(1.25)).unwrap(), Margin::px(-Lu::HALF).unwrap()], [Margin::ZERO; 2]), fill_weight: Factor::from_f64(1.5), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    }).unwrap();
    assert!(!compare_structural(&mut tree, WINDOW).contains(&cold));
    assert!(tree.warnings().contains(&LayoutWarning::Cycle { node: stack.clone().into(), axis: Axis::X }));
    let previous = tree.layout(&cyclic).unwrap().x;
    tree.move_node(&cyclic, Destination::Before(&fill)).unwrap();
    assert!(!compare_structural(&mut tree, WINDOW).contains(&cold));
    assert_ne!(previous, tree.layout(&cyclic).unwrap().x);

    tree.remove(&cyclic).unwrap();
    assert!(!compare_structural(&mut tree, WINDOW).contains(&cold));
    assert!(tree.warnings().iter().all(|w| !matches!(w, LayoutWarning::Cycle { .. })));
}
