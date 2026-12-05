use craft_layout::{BoxRules, ChildrenParams, ItemParams, Measure, NodeParams};
use craft_layout::Factor;
use craft_layout::Lu;
use craft_layout::{
    Arrange, Axis, BatchLayoutError, BatchLayoutStats, ChildrenLayout, ContentMeasure,
    ContentMeasureInput, Destination, LayoutParams, LayoutTree, MainAxisCellSize, Margin, NodeId,
    Pos, Size, TextContent, Xy, XyRect,
};

/// How many `per` fit in `total`, rounded up (both positive), in pixels.
fn ceil_div(total: Lu, per: Lu) -> Lu {
    Lu::px(((total.units() + per.units() - 1) / per.units()) as i32)
}

fn pixels(width: Lu, height: Lu) -> LayoutParams {
    LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Pixels(width), Size::Pixels(height)), ..LayoutParams::DEFAULT.rules },
        ..LayoutParams::DEFAULT
    }
}

fn text(_: NodeId, value: Option<&mut usize>, _: Option<Lu>) -> Xy<Lu> {
    Xy::new(value.map_or(Lu::ZERO, |value| Lu::px(*value as i32)), Lu::px(4))
}

fn words(rect: XyRect) -> [[i64; 2]; 2] {
    [rect.x.map(Lu::units), rect.y.map(Lu::units)]
}

fn capture_batch<T>(tree: &mut LayoutTree<T>, window: Xy<Lu>) {
    capture_batch_with(tree, |tree| tree.solve_layout(window));
}

/// A cold frame captures the scheduler's graph.
fn assert_cold_frame(stats: BatchLayoutStats) {
    assert!(stats.rebuilt_graph, "{stats:?}");
}

fn capture_batch_with<T>(
    tree: &mut LayoutTree<T>,
    mut solve: impl FnMut(&mut LayoutTree<T>) -> Result<BatchLayoutStats, BatchLayoutError>,
) {
    assert_cold_frame(solve(tree).unwrap());
}

/// A cyclic frame succeeds, reports the cycle on `node`, and matches a fresh
/// full solve of the same tree.
fn cyclic_frame<T: Clone>(
    tree: &mut LayoutTree<T>,
    window: Xy<Lu>,
    node: &NodeId,
    mut measure: impl FnMut(NodeId, Option<&mut T>, Option<Lu>) -> Xy<Lu>,
) {
    tree.solve_layout_with_measure(window, &mut measure).unwrap();
    assert!(
        tree.warnings().iter().any(|warning| matches!(warning,
            craft_layout::LayoutWarning::Cycle { node: n, .. }
            | craft_layout::LayoutWarning::AspectRatioOnBothAxes { node: n } if n == node)),
        "{:?}",
        tree.warnings()
    );
    matches_full(tree, window, measure);
}

fn matches_full<T: Clone>(
    tree: &LayoutTree<T>,
    window: Xy<Lu>,
    measure: impl FnMut(NodeId, Option<&mut T>, Option<Lu>) -> Xy<Lu>,
) {
    let mut full = tree.clone();
    full.invalidate();
    full.solve_layout_with_measure(window, measure).unwrap();
    let mut nodes = vec![(tree.root(), full.root())];
    while let Some((left, right)) = nodes.pop() {
        assert_eq!(
            tree.layout(&left).map(words),
            full.layout(&right).map(words)
        );
        let left = tree.children(&left).unwrap().collect::<Vec<_>>();
        let right = full.children(&right).unwrap().collect::<Vec<_>>();
        assert_eq!(left.len(), right.len());
        nodes.extend(
            left.into_iter()
                .zip(right)
                .map(|(a, b)| (a.into(), b.into())),
        );
    }
}

#[test]
fn first_stack_solve_checks_an_inexact_allocation_range() {
    for move_first in [false, true] {
        let mut tree = LayoutTree::<()>::new();
        let root = tree.root();
        let stack = tree
            .add_node(
                &root,
                LayoutParams {
                    layout: ChildrenParams {
                        arrangement: ChildrenLayout::Sequence {
                            axis: Axis::X,
                            arrange: Arrange::Start,
                            spacing: Lu::ZERO,
                            lines: None,
                        },
                        ..(pixels(Lu::px(1600), Lu::px(40))).layout
                    },
                    ..pixels(Lu::px(1600), Lu::px(40))
                },
            )
            .unwrap();
        let other = tree.add_node(&root, pixels(Lu::px(20), Lu::px(40))).unwrap();
        let leaf = pixels(Lu::px(10), Lu::px(10));
        let first = tree.add_node(&stack, leaf).unwrap();
        for index in 1..128 {
            if index == 48 {
                tree.add_node(&other, leaf).unwrap();
            }
            tree.add_node(&stack, leaf).unwrap();
        }
        if move_first {
            tree.move_node(&first, Destination::LastChildOf(&stack))
                .unwrap();
        }
        let viewport = Xy::new(Lu::px(1600), Lu::px(100));
        assert_cold_frame(tree.solve_layout(viewport).unwrap());
        matches_full(&tree, viewport, |_, _, _| Xy::new_symm(Lu::ZERO));
    }
}

#[test]
fn forced_stack_recompute_uses_the_new_sibling_weight_order() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    tree.update_node_params(
        &root,
        LayoutParams {
            layout: ChildrenParams {
                arrangement: ChildrenLayout::Sequence {
                    axis: Axis::X,
                    arrange: Arrange::Start,
                    spacing: Lu::ZERO,
                    lines: None,
                },
                ..LayoutParams::DEFAULT.layout
            },
            ..LayoutParams::DEFAULT
        },
    )
    .unwrap();
    let fill = LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(8))), ..LayoutParams::DEFAULT.rules },
        ..LayoutParams::DEFAULT
    };
    let first = tree.add_node(&root, fill).unwrap();
    let second = tree.add_node(&root, fill).unwrap();
    tree.add_node(
        &root,
        LayoutParams {
            item: ItemParams { fill_weight: Factor::whole(16777216), ..fill.item },
            ..fill
        },
    )
    .unwrap();
    let viewport = Xy::new(Lu::px(16777216), Lu::px(100));
    capture_batch(&mut tree, viewport);
    tree.invalidate();
    assert!(!tree.solve_layout(viewport).unwrap().rebuilt_graph);
    // Weights sum exactly in layout units, in any sibling order: the share
    // of 2^24 px over 2^24 + 2 is a whole pixel to the unit.
    assert_eq!(tree.layout(&second).unwrap().x, [Lu::ONE, Lu::px(2)]);

    tree.move_node(&first, Destination::LastChildOf(&root))
        .unwrap();
    tree.invalidate();
    assert!(!tree.solve_layout(viewport).unwrap().rebuilt_graph);
    assert_eq!(tree.layout(&second).unwrap().x, [Lu::ZERO, Lu::ONE]);
    matches_full(&tree, viewport, |_, _, _| Xy::new_symm(Lu::ZERO));
}

#[test]
fn warm_stack_runs_rebind_prepared_sizes_and_margins() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    tree.update_node_params(
        &root,
        LayoutParams {
            rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), ..LayoutParams::DEFAULT.rules },
            layout: ChildrenParams {
                arrangement: ChildrenLayout::Sequence {
                    axis: Axis::Y,
                    arrange: Arrange::Start,
                    spacing: Lu::HALF,
                    lines: None,
                },
                ..LayoutParams::DEFAULT.layout
            },
            ..LayoutParams::DEFAULT
        },
    )
    .unwrap();
    let child = LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(8))), ..LayoutParams::DEFAULT.rules },
        ..LayoutParams::DEFAULT
    };
    let first = tree.add_node(&root, child).unwrap();
    for _ in 0..11 {
        tree.add_node(&root, child).unwrap();
    }
    let viewport = Xy::new(Lu::px(320), Lu::px(160));
    capture_batch(&mut tree, viewport);
    tree.invalidate();
    assert!(!tree.solve_layout(viewport).unwrap().rebuilt_graph);

    let edited = LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(14))), ..child.rules },
        item: ItemParams { margin: Xy::new([Margin::px(Lu::from_px(3.25)).unwrap(); 2], child.item.margin.y), ..child.item },
        ..child
    };
    for style in [edited, child] {
        tree.update_node_params(&first, style).unwrap();
        tree.invalidate();
        assert!(!tree.solve_layout(viewport).unwrap().rebuilt_graph);
        matches_full(&tree, viewport, |_, _, _| Xy::new_symm(Lu::ZERO));
    }
}

#[test]
fn a_new_structural_dependency_repairs_the_retained_order() {
    let mut tree = LayoutTree::<()>::new();
    // The Pearce-Kelly repair is the scheduler's: schedule this tree.
    tree.set_ordered_frames(false).unwrap();
    let root = tree.root();
    let first = tree.add_node(&root, pixels(Lu::px(25), Lu::px(20))).unwrap();
    let second = tree.add_node(&root, pixels(Lu::px(30), Lu::px(10))).unwrap();
    let window = Xy::new(Lu::px(200), Lu::px(100));
    capture_batch(&mut tree, window);
    let fit = LayoutParams {
        rules: BoxRules { size: Xy::new(Size::FitContent, Size::Fill), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams {
            arrangement: ChildrenLayout::Sequence {
                axis: Axis::X,
                arrange: Arrange::Start,
                spacing: Lu::px(2),
                lines: None,
            },
            ..LayoutParams::DEFAULT.layout
        },
        ..LayoutParams::DEFAULT
    };
    tree.update_node_params(&root, fit).unwrap();
    let repaired = tree.solve_layout(window).unwrap();
    assert!(repaired.rebuilt_graph && repaired.repaired_intervals > 0);
    assert_eq!(tree.layout(&root).unwrap().x, [Lu::ZERO, Lu::px(57)]);
    matches_full(&tree, window, |_, _, _| Xy::new_symm(Lu::ZERO));

    tree.move_node(&second, Destination::Before(&first))
        .unwrap();
    assert!(!tree.solve_layout(window).unwrap().rebuilt_graph);
    matches_full(&tree, window, |_, _, _| Xy::new_symm(Lu::ZERO));
    tree.remove(&first).unwrap();
    tree.add_node(&root, pixels(Lu::px(44), Lu::px(14))).unwrap();
    assert!(tree.solve_layout(window).unwrap().rebuilt_graph);
    matches_full(&tree, window, |_, _, _| Xy::new_symm(Lu::ZERO));
}

#[test]
fn the_cold_frame_captures_an_order_that_later_edits_can_repair() {
    let mut tree = LayoutTree::<()>::new();
    // The Pearce-Kelly repair is the scheduler's: schedule this tree.
    tree.set_ordered_frames(false).unwrap();
    let root = tree.root();
    tree.update_node_params(
        &root,
        LayoutParams {
            rules: BoxRules { size: Xy::new(Size::AspectRatio(Factor::from_f64(1.25)), Size::Fill), ..LayoutParams::DEFAULT.rules },
            ..LayoutParams::DEFAULT
        },
    )
    .unwrap();
    let child = tree.add_node(&root, pixels(Lu::px(25), Lu::px(20))).unwrap();
    let window = Xy::new(Lu::px(200), Lu::px(100));
    let zero = |_: NodeId, _: Option<&mut ()>, _: Option<Lu>| Xy::new_symm(Lu::ZERO);
    let cold = tree.solve_layout(window).unwrap();
    assert_cold_frame(cold);
    matches_full(&tree, window, zero);

    // A pixel value edit reseeds its producer and keeps the captured graph.
    let fixed = pixels(Lu::px(25), Lu::px(22));
    tree.update_node_params(&child, fixed).unwrap();
    let edited = tree.solve_layout(window).unwrap();
    assert!(!edited.rebuilt_graph, "{edited:?}");
    matches_full(&tree, window, zero);

    // The child's Regular width was dormant on the first solve. The new
    // intrinsic root needs it before the root's existing width producers.
    let fit = LayoutParams {
        rules: BoxRules { size: Xy::new(Size::FitContent, Size::Fill), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams {
            arrangement: ChildrenLayout::Sequence {
                axis: Axis::X,
                arrange: Arrange::Start,
                spacing: Lu::ZERO,
                lines: None,
            },
            ..LayoutParams::DEFAULT.layout
        },
        ..LayoutParams::DEFAULT
    };
    tree.update_node_params(&root, fit).unwrap();
    let repaired = tree.solve_layout(window).unwrap();
    assert!(repaired.rebuilt_graph && repaired.repaired_intervals > 0);
    assert_eq!(tree.layout(&root).unwrap().x, [Lu::ZERO, Lu::px(25)]);
    matches_full(&tree, window, zero);

    let before = [
        tree.layout(&root).map(words),
        tree.layout(&child).map(words),
    ];
    tree.update_node_params(
        &child,
        LayoutParams {
            rules: BoxRules { size: Xy::new_symm(Size::AspectRatio(Factor::ONE)), ..fixed.rules },
            ..fixed
        },
    )
    .unwrap();
    let resized = Xy::new(Lu::px(210), Lu::px(108));
    cyclic_frame(&mut tree, resized, &child, zero);
    assert_ne!(
        [
            tree.layout(&root).map(words),
            tree.layout(&child).map(words)
        ],
        before,
    );
    tree.update_node_params(&child, fixed).unwrap();
    assert!(tree.solve_layout(resized).unwrap().rebuilt_graph);
    matches_full(&tree, resized, zero);
}

#[test]
fn a_content_edit_uses_the_retained_order_and_leaves_unrelated_text_cached() {
    let mut tree = LayoutTree::<usize>::new();
    let root = tree.root();
    let style = LayoutParams {
        rules: BoxRules { size: Xy::new(Size::FitContent, Size::Pixels(Lu::px(4))), ..LayoutParams::DEFAULT.rules },
        measure: Measure { text: TextContent::Fixed, ..LayoutParams::DEFAULT.measure },
        ..LayoutParams::DEFAULT
    };
    let edited = tree.add_node_with_context(&root, style, 8).unwrap();
    tree.add_node_with_context(&root, style, 19).unwrap();
    let window = Xy::new(Lu::px(114), Lu::px(45));
    let captured = tree.solve_layout_with_measure(window, text).unwrap();
    assert_cold_frame(captured);
    let idle = tree
        .solve_layout_with_measure(window, |_, _, _| panic!("an idle frame measured text"))
        .unwrap();
    assert!(!idle.rebuilt_graph && idle.computed == 0, "{idle:?}");

    // Each content edit reuses the captured order and measures only the
    // edited text.
    for value in [11, 26] {
        tree.update_node_context(&edited, Some(value)).unwrap();
        let mut measured = 0;
        let warm = tree
            .solve_layout_with_measure(window, |id, value, width| {
                measured += 1;
                text(id, value, width)
            })
            .unwrap();
        assert!(!warm.rebuilt_graph && warm.computed < captured.computed, "{warm:?}");
        assert_eq!(measured, 1);
        let idle = tree
            .solve_layout_with_measure(window, |_, _, _| panic!("an idle frame measured text"))
            .unwrap();
        assert!(!idle.rebuilt_graph && idle.computed == 0);
    }
    matches_full(&tree, window, text);
}

#[test]
fn a_returning_wrap_width_reuses_height_until_the_content_changes() {
    let mut tree = LayoutTree::<usize>::new();
    let root = tree.root();
    let node = tree
        .add_node_with_context(
            &root,
            LayoutParams {
                rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), ..LayoutParams::DEFAULT.rules },
                measure: Measure { text: TextContent::Wrapping, ..LayoutParams::DEFAULT.measure },
                ..LayoutParams::DEFAULT
            },
            70,
        )
        .unwrap();
    let measure = |_: NodeId, size: Option<&mut usize>, width: Option<Lu>| {
        let size = Lu::px(*size.unwrap() as i32);
        Xy::new(size, ceil_div(size, width.unwrap()) * Lu::px(10))
    };
    let initial = tree
        .solve_layout_with_measure(Xy::new(Lu::px(100), Lu::px(200)), measure)
        .unwrap();
    assert_cold_frame(initial);
    tree.invalidate();
    for (width, calls) in [(Lu::px(100), 1), (Lu::px(50), 1), (Lu::px(100), 0)] {
        let mut actual_calls = 0;
        let window = Xy::new(width, Lu::px(200));
        tree.solve_layout_with_measure(window, |id, size, width| {
            actual_calls += 1;
            measure(id, size, width)
        })
        .unwrap();
        assert_eq!(actual_calls, calls);
        matches_full(&tree, window, measure);
    }
    tree.update_node_context(&node, Some(170)).unwrap();
    let window = Xy::new(Lu::px(100), Lu::px(200));
    tree.solve_layout_with_measure(window, measure)
        .unwrap();
    let [start, end] = tree.layout(&node).unwrap().y;
    assert_eq!(end - start, Lu::px(20));
    matches_full(&tree, window, measure);
}

#[test]
fn a_pixel_value_edit_reseeds_the_prepared_producer_without_rebuilding() {
    let mut tree = LayoutTree::<()>::new();
    let parent = tree.add_node(&tree.root(), pixels(Lu::px(62), Lu::px(20))).unwrap();
    let child = tree
        .add_node(
            &parent,
            LayoutParams {
                rules: BoxRules { size: Xy::new(Size::Frac(Factor::HALF), Size::Pixels(Lu::px(10))), ..LayoutParams::DEFAULT.rules },
                ..LayoutParams::DEFAULT
            },
        )
        .unwrap();
    let window = Xy::new(Lu::px(300), Lu::px(200));
    capture_batch(&mut tree, window);
    tree.update_node_params(&parent, pixels(Lu::px(90), Lu::px(20)))
        .unwrap();
    let stats = tree.solve_layout(window).unwrap();
    assert!(!stats.rebuilt_graph && stats.computed > 0);
    let rect = tree.layout(&child).unwrap();
    assert_eq!(rect.x[1] - rect.x[0], Lu::px(45));
    matches_full(&tree, window, |_, _, _| Xy::new_symm(Lu::ZERO));
}

#[test]
fn visibility_reuses_a_complete_schedule_and_reseeds_a_reopened_subtree() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    let parent = tree.add_node(&root, pixels(Lu::px(100), Lu::px(35))).unwrap();
    let child = tree.add_node(&parent, pixels(Lu::px(20), Lu::px(10))).unwrap();
    let fractional = tree
        .add_node(
            &child,
            LayoutParams {
                rules: BoxRules { size: Xy::new(Size::Frac(Factor::HALF), Size::Pixels(Lu::px(10))), ..LayoutParams::DEFAULT.rules },
                ..LayoutParams::DEFAULT
            },
        )
        .unwrap();
    let window = Xy::new(Lu::px(200), Lu::px(150));
    capture_batch(&mut tree, window);
    tree.update_node_params(
        &parent,
        LayoutParams {
            node: NodeParams { disabled: true, ..(pixels(Lu::px(100), Lu::px(35))).node },
            ..pixels(Lu::px(100), Lu::px(35))
        },
    )
    .unwrap();
    let hidden = tree.solve_layout(window).unwrap();
    assert!(!hidden.rebuilt_graph && tree.layout(&fractional).is_err());
    tree.update_node_params(&child, pixels(Lu::px(48), Lu::px(10))).unwrap();
    tree.solve_layout(window).unwrap();
    tree.update_node_params(&parent, pixels(Lu::px(100), Lu::px(35)))
        .unwrap();
    let restored = tree.solve_layout(window).unwrap();
    assert!(!restored.rebuilt_graph);
    let [left, right] = tree.layout(&fractional).unwrap().x;
    assert_eq!(right - left, Lu::px(24));
    matches_full(&tree, window, |_, _, _| Xy::new_symm(Lu::ZERO));
}

#[test]
fn reenabled_text_reuses_unwrapped_width_until_its_context_changes() {
    let mut tree = LayoutTree::<usize>::new();
    let style = LayoutParams {
        rules: BoxRules { size: Xy::new(Size::FitContent, Size::Pixels(Lu::px(4))), ..LayoutParams::DEFAULT.rules },
        measure: Measure { text: TextContent::Fixed, ..LayoutParams::DEFAULT.measure },
        ..LayoutParams::DEFAULT
    };
    let node = tree.add_node_with_context(&tree.root(), style, 12).unwrap();
    let window = Xy::new(Lu::px(114), Lu::px(45));
    capture_batch_with(&mut tree, |tree| {
        tree.solve_layout_with_measure(window, text)
    });
    let hidden = LayoutParams {
        node: NodeParams { disabled: true, ..style.node },
        ..style
    };
    tree.update_node_params(&node, hidden).unwrap();
    tree.solve_layout_with_measure(window, text).unwrap();
    tree.update_node_params(&node, style).unwrap();
    let window = Xy::new(Lu::px(127), Lu::px(45));
    let stats = tree
        .solve_layout_with_measure(window, |_, _, _| {
            panic!("a returning node with unchanged text was remeasured")
        })
        .unwrap();
    assert!(!stats.rebuilt_graph);

    tree.update_node_params(&node, hidden).unwrap();
    tree.update_node_context(&node, Some(24)).unwrap();
    tree.solve_layout_with_measure(window, text).unwrap();
    tree.update_node_params(&node, style).unwrap();
    tree.solve_layout_with_measure(window, text).unwrap();
    let [start, end] = tree.layout(&node).unwrap().x;
    assert_eq!(end - start, Lu::px(24));
    matches_full(&tree, window, text);
}

#[test]
fn visibility_recomputes_a_stack_fraction_when_its_parent_keeps_the_same_size() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    tree.update_node_params(
        &root,
        LayoutParams {
            layout: ChildrenParams {
                arrangement: ChildrenLayout::Sequence {
                    axis: Axis::X,
                    arrange: Arrange::Start,
                    spacing: Lu::px(10),
                    lines: None,
                },
                ..LayoutParams::DEFAULT.layout
            },
            ..LayoutParams::DEFAULT
        },
    )
    .unwrap();
    let fractional = tree
        .add_node(
            &root,
            LayoutParams {
                rules: BoxRules { size: Xy::new(Size::Frac(Factor::HALF), Size::Pixels(Lu::px(10))), ..LayoutParams::DEFAULT.rules },
                ..LayoutParams::DEFAULT
            },
        )
        .unwrap();
    let sibling = tree.add_node(&root, pixels(Lu::px(40), Lu::px(10))).unwrap();
    let window = Xy::new(Lu::px(200), Lu::px(150));
    capture_batch(&mut tree, window);
    let [left, right] = tree.layout(&fractional).unwrap().x;
    assert_eq!(right - left, Lu::px(95));

    tree.update_node_params(
        &sibling,
        LayoutParams {
            node: NodeParams { disabled: true, ..(pixels(Lu::px(40), Lu::px(10))).node },
            ..pixels(Lu::px(40), Lu::px(10))
        },
    )
    .unwrap();
    assert!(!tree.solve_layout(window).unwrap().rebuilt_graph);
    let [left, right] = tree.layout(&fractional).unwrap().x;
    assert_eq!(right - left, Lu::px(100));
    matches_full(&tree, window, |_, _, _| Xy::new_symm(Lu::ZERO));
}

#[test]
fn initially_hidden_subtree_can_reuse_the_all_visible_schedule() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    let style = LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Frac(Factor::HALF), Size::Pixels(Lu::px(10))), ..LayoutParams::DEFAULT.rules },
        ..LayoutParams::DEFAULT
    };
    let hidden = tree
        .add_node(
            &root,
            LayoutParams {
                node: NodeParams { disabled: true, ..style.node },
                ..style
            },
        )
        .unwrap();
    let window = Xy::new(Lu::px(200), Lu::px(150));
    capture_batch(&mut tree, window);
    assert!(tree.layout(&hidden).is_err());
    tree.update_node_params(&hidden, style).unwrap();
    let shown = tree.solve_layout(window).unwrap();
    assert!(!shown.rebuilt_graph);
    assert_eq!(tree.layout(&hidden).unwrap().x, [Lu::px(50), Lu::px(150)]);
    matches_full(&tree, window, |_, _, _| Xy::new_symm(Lu::ZERO));
}

#[test]
fn hidden_sizing_cycle_falls_back_to_the_visible_requests() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    let style = LayoutParams {
        rules: BoxRules { size: Xy::new_symm(Size::AspectRatio(Factor::ONE)), ..LayoutParams::DEFAULT.rules },
        ..LayoutParams::DEFAULT
    };
    let hidden = tree
        .add_node(
            &root,
            LayoutParams {
                node: NodeParams { disabled: true, ..style.node },
                ..style
            },
        )
        .unwrap();
    let window = Xy::new(Lu::px(200), Lu::px(150));
    capture_batch(&mut tree, window);
    assert!(tree.layout(&hidden).is_err());
    let previous = tree.layout(&root).unwrap();
    tree.update_node_params(&hidden, style).unwrap();
    cyclic_frame(&mut tree, window, &hidden, |_, _, _| Xy::new_symm(Lu::ZERO));
    // The cycle collapses the node to zero, so the root keeps its size.
    assert_eq!(tree.layout(&root).unwrap(), previous);
}

#[test]
fn dependent_content_reads_the_current_prepared_width() {
    let mut tree = LayoutTree::<Lu>::new();
    let mut style = LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(32)), Size::FitContent), padding: Xy::new([Lu::ONE; 2], [Lu::px(2); 2]), max: Xy::new(None, Some(Size::Pixels(Lu::px(55)))), ..LayoutParams::DEFAULT.rules },
        measure: Measure { custom: ContentMeasure::HeightForWidth, ..LayoutParams::DEFAULT.measure },
        ..LayoutParams::DEFAULT
    };
    let child = tree
        .add_node_with_context(&tree.root(), style, Lu::px(2))
        .unwrap();
    let window = Xy::new_symm(Lu::px(100));
    let no_text = |_, _: Option<&mut Lu>, _| Xy::new_symm(Lu::ZERO);
    let measure = |_, factor: Option<&mut Lu>, input: ContentMeasureInput| {
        assert_eq!(input.axis, Axis::Y);
        assert_eq!(input.max_size.y, Some(Lu::px(51)));
        Xy::new(Lu::ZERO, input.known_dimensions.x.unwrap() / *factor.unwrap())
    };

    capture_batch_with(&mut tree, |tree| {
        tree.solve_layout_with_measurers(window, no_text, measure)
    });
    assert_eq!(tree.layout(&child).unwrap().y, [Lu::from_px(40.5), Lu::from_px(59.5)]);
    style.rules.size.x = Size::Pixels(Lu::px(42));
    tree.update_node_params(&child, style).unwrap();
    tree.update_node_context(&child, Some(Lu::px(4))).unwrap();
    let stats = tree
        .solve_layout_with_measurers(window, no_text, measure)
        .unwrap();
    assert!(!stats.rebuilt_graph && stats.computed > 0);
    assert_eq!(tree.layout(&child).unwrap().y, [Lu::px(43), Lu::px(57)]);

    let mut full = tree.clone();
    full.invalidate();
    full.solve_layout_with_measurers(window, no_text, measure).unwrap();
    let full_child = full.children(&full.root()).unwrap().next().unwrap();
    assert_eq!(
        tree.layout(&child).map(words),
        full.layout(&full_child).map(words)
    );
}

#[test]
fn wrap_resize_replaces_old_line_boundaries() {
    let mut tree = LayoutTree::<()>::new();
    let wrap = tree
        .add_node(
            &tree.root(),
            LayoutParams {
                rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), ..LayoutParams::DEFAULT.rules },
                layout: ChildrenParams {
                    arrangement: ChildrenLayout::Sequence {
                        axis: Axis::X,
                        arrange: Arrange::Start,
                        spacing: Lu::px(2),
                        lines: Some(craft_layout::Lines::new(Lu::px(3))),
                    },
                    ..LayoutParams::DEFAULT.layout
                },
                ..LayoutParams::DEFAULT
            },
        )
        .unwrap();
    for width in [Lu::px(18), Lu::px(42), Lu::px(30), Lu::px(22), Lu::px(49)] {
        tree.add_node(&wrap, pixels(width, Lu::px(11))).unwrap();
    }
    // Resizes of an unedited tree are full solves. After the capture, the
    // batch scheduler resizes the retained graph.
    capture_batch(&mut tree, Xy::new(Lu::px(100), Lu::px(300)));
    for width in [Lu::px(48), Lu::px(195), Lu::px(125), Lu::px(52), Lu::px(195)] {
        let window = Xy::new(width, Lu::px(300));
        let stats = tree.solve_layout(window).unwrap();
        assert!(!stats.rebuilt_graph && stats.computed > 0);
        matches_full(&tree, window, |_, _, _| Xy::new_symm(Lu::ZERO));
    }
}

#[test]
fn forward_stack_placement_matches_full_across_size_and_style_edits() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    let mut root_style = LayoutParams {
        rules: BoxRules { padding: Xy::new([Lu::from_px(0.125), Lu::from_px(0.25)], [Lu::ZERO, Lu::from_px(1.5)]), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams {
            arrangement: ChildrenLayout::Sequence {
                axis: Axis::Y,
                arrange: Arrange::Start,
                spacing: Lu::from_px(0.375),
                lines: None,
            },
            ..LayoutParams::DEFAULT.layout
        },
        ..LayoutParams::DEFAULT
    };
    tree.update_node_params(&root, root_style).unwrap();
    let mut group_style = LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Pixels(Lu::from_px(62.5)), Size::FitContent), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams {
            arrangement: ChildrenLayout::Sequence {
                axis: Axis::X,
                arrange: Arrange::Start,
                spacing: Lu::from_px(0.625),
                lines: None,
            },
            ..LayoutParams::DEFAULT.layout
        },
        item: ItemParams {
            margin: Xy::new(
                [Margin::px(Lu::from_px(-0.625)).unwrap(), Margin::ZERO],
                [Margin::ZERO; 2],
            ),
            ..LayoutParams::DEFAULT.item
        },
        ..LayoutParams::DEFAULT
    };
    let group = tree.add_node(&root, group_style).unwrap();
    let child = tree.add_node(&group, pixels(Lu::from_px(9.25), Lu::from_px(11.75))).unwrap();
    tree.add_node(&group, pixels(Lu::from_px(10.5), Lu::from_px(12.75))).unwrap();
    tree.add_node(&root, pixels(Lu::from_px(23.75), Lu::from_px(17.5))).unwrap();
    let window = Xy::new(Lu::from_px(211.25), Lu::from_px(83.875));
    let zero = |_: NodeId, _: Option<&mut ()>, _: Option<Lu>| Xy::new_symm(Lu::ZERO);
    capture_batch(&mut tree, window);
    matches_full(&tree, window, zero);

    tree.update_node_params(&child, pixels(Lu::from_px(9.25), Lu::from_px(17.875)))
        .unwrap();
    assert!(!tree.solve_layout(window).unwrap().rebuilt_graph);
    matches_full(&tree, window, zero);

    group_style.item.position.x = Pos::Start;
    tree.update_node_params(&group, group_style).unwrap();
    assert!(!tree.solve_layout(window).unwrap().rebuilt_graph);
    matches_full(&tree, window, zero);

    root_style.layout.arrangement = ChildrenLayout::Sequence {
        axis: Axis::Y,
        arrange: Arrange::Center,
        spacing: Lu::from_px(0.375),
        lines: None,
    };
    tree.update_node_params(&root, root_style).unwrap();
    assert!(!tree.solve_layout(window).unwrap().rebuilt_graph);
    matches_full(&tree, window, zero);
}

#[test]
fn a_first_edit_cycle_is_reported_and_a_subsequent_edit_recovers() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    let baseline = Xy::new(Lu::px(80), Lu::px(100));
    tree.solve_layout(baseline).unwrap();
    let previous = words(tree.layout(&root).unwrap());
    let cycle = tree
        .add_node(
            &root,
            LayoutParams {
                rules: BoxRules { size: Xy::new_symm(Size::AspectRatio(Factor::ONE)), ..LayoutParams::DEFAULT.rules },
                ..LayoutParams::DEFAULT
            },
        )
        .unwrap();
    let changed = Xy::new(Lu::px(100), Lu::px(120));
    cyclic_frame(&mut tree, changed, &cycle.clone().into(), |_, _, _| Xy::new_symm(Lu::ZERO));
    assert_ne!(words(tree.layout(&root).unwrap()), previous);
    tree.update_node_params(&cycle, pixels(Lu::px(7), Lu::px(11))).unwrap();
    tree.solve_layout(changed).unwrap();
    assert!(tree.warnings().is_empty());
    matches_full(&tree, changed, |_, _, _| Xy::new_symm(Lu::ZERO));
}

#[test]
fn returning_to_a_window_republishes_the_same_view() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    let batch_window = Xy::new(Lu::px(80), Lu::px(100));
    capture_batch(&mut tree, batch_window);
    let expected = words(tree.layout(&root).unwrap());
    tree.solve_layout(Xy::new(Lu::px(92), Lu::px(116))).unwrap();
    assert_ne!(words(tree.layout(&root).unwrap()), expected);
    let batch = tree.solve_layout(batch_window).unwrap();
    assert!(!batch.rebuilt_graph);
    assert_eq!(words(tree.layout(&root).unwrap()), expected);
}

#[test]
fn returning_viewport_reuses_only_unchanged_measurements_and_declarations() {
    let mut tree = LayoutTree::<usize>::new();
    let root = tree.root();
    tree.update_node_params(
        &root,
        LayoutParams {
            layout: ChildrenParams {
                arrangement: ChildrenLayout::Sequence {
                    axis: Axis::Y,
                    arrange: Arrange::Start,
                    spacing: Lu::ONE,
                    lines: None,
                },
                ..LayoutParams::DEFAULT.layout
            },
            ..LayoutParams::DEFAULT
        },
    )
    .unwrap();
    let style = LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), ..LayoutParams::DEFAULT.rules },
        measure: Measure { text: TextContent::Fixed, ..LayoutParams::DEFAULT.measure },
        ..LayoutParams::DEFAULT
    };
    let child = tree.add_node_with_context(&root, style, 5).unwrap();
    let measure = |_: NodeId, context: Option<&mut usize>, _: Option<Lu>| {
        Xy::new(Lu::px(6), context.map_or(Lu::ZERO, |value| Lu::px(*value as i32)))
    };
    let narrow = Xy::new(Lu::px(40), Lu::px(100));
    let wide = Xy::new(Lu::px(90), Lu::px(100));
    capture_batch_with(&mut tree, |tree| {
        tree.solve_layout_with_measure(wide, measure)
    });
    tree.solve_layout_with_measure(narrow, measure)
        .unwrap();
    tree.solve_layout_with_measure(wide, measure).unwrap();
    let restored = tree
        .solve_layout_with_measure(narrow, measure)
        .unwrap();
    assert_eq!(restored.computed, 0);
    matches_full(&tree, narrow, measure);

    tree.update_node_context(&child, Some(9)).unwrap();
    let updated = tree.solve_layout_with_measure(wide, measure).unwrap();
    assert!(updated.computed > 0);
    matches_full(&tree, wide, measure);

    tree.update_node_params(
        &child,
        LayoutParams {
            rules: BoxRules { padding: Xy::new([Lu::ZERO; 2], [Lu::px(2), Lu::px(3)]), ..style.rules },
            ..style
        },
    )
    .unwrap();
    let changed = tree
        .solve_layout_with_measure(narrow, measure)
        .unwrap();
    assert!(changed.computed > 0 && !changed.rebuilt_graph);
    matches_full(&tree, narrow, measure);
}

#[test]
fn width_grid_memo_keeps_visibility_and_content_in_its_inputs() {
    let mut tree = LayoutTree::<usize>::new();
    let root = tree.root();
    tree.update_node_params(
        &root,
        LayoutParams {
            layout: ChildrenParams {
                arrangement: ChildrenLayout::Sequence {
                    axis: Axis::Y,
                    arrange: Arrange::Start,
                    spacing: Lu::from_px(1.25),
                    lines: None,
                },
                ..LayoutParams::DEFAULT.layout
            },
            ..LayoutParams::DEFAULT
        },
    )
    .unwrap();
    let banner_style = LayoutParams {
        layout: ChildrenParams {
            arrangement: ChildrenLayout::Sequence {
                axis: Axis::X,
                arrange: Arrange::Start,
                spacing: Lu::ONE,
                lines: Some(craft_layout::Lines::new(Lu::ONE)),
            },
            ..(pixels(Lu::px(8), Lu::px(4))).layout
        },
        ..pixels(Lu::px(8), Lu::px(4))
    };
    let banner = tree.add_node(&root, banner_style).unwrap();
    let grid = tree
        .add_node(
            &root,
            LayoutParams {
                rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), ..LayoutParams::DEFAULT.rules },
                layout: ChildrenParams {
                    arrangement: ChildrenLayout::Grid {
                        main_axis: Axis::X,
                        columns: MainAxisCellSize::Width(Lu::px(25)),
                        spacing_x: Lu::px(2),
                        spacing_y: Lu::ONE,
                        backfill: false, lanes: false
                    },
                    ..LayoutParams::DEFAULT.layout
                },
                ..LayoutParams::DEFAULT
            },
        )
        .unwrap();
    let style = LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), ..LayoutParams::DEFAULT.rules },
        measure: Measure { text: TextContent::Wrapping, ..LayoutParams::DEFAULT.measure },
        ..LayoutParams::DEFAULT
    };
    let child = tree.add_node_with_context(&grid, style, 80).unwrap();
    for _ in 0..8 {
        tree.add_node_with_context(&grid, style, 45).unwrap();
    }
    let measure = |_: NodeId, context: Option<&mut usize>, width: Option<Lu>| {
        let size = context.map_or(Lu::ZERO, |value| Lu::px(*value as i32));
        Xy::new(size, ceil_div(size, width.unwrap_or(size).max(Lu::ONE)))
    };
    let wide = Xy::new(Lu::px(97), Lu::px(70));
    let narrow = Xy::new(Lu::px(54), Lu::px(70));
    capture_batch_with(&mut tree, |tree| {
        tree.solve_layout_with_measure(wide, measure)
    });
    let first = tree
        .solve_layout_with_measure(narrow, measure)
        .unwrap();
    tree.solve_layout_with_measure(wide, measure).unwrap();
    let cached = tree
        .solve_layout_with_measure(narrow, measure)
        .unwrap();
    assert!(cached.computed < first.computed);
    matches_full(&tree, narrow, measure);

    // Reusing the Grid's solved dimensions must respect its current origin.
    tree.update_node_params(
        &banner,
        LayoutParams {
            rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(8)), Size::Pixels(Lu::from_px(9.375))), ..banner_style.rules },
            ..banner_style
        },
    )
    .unwrap();
    tree.solve_layout_with_measure(wide, measure).unwrap();
    assert_eq!(tree.layout(&grid).unwrap().y[0], Lu::from_px(10.625));
    matches_full(&tree, wide, measure);
    tree.set_pixel_scale(craft_layout::PixelScale::new(Factor::from_f64(1.25)));
    tree.solve_layout_with_measure(narrow, measure)
        .unwrap();
    matches_full(&tree, narrow, measure);
    tree.set_pixel_scale(None);

    tree.update_node_params(
        &child,
        LayoutParams {
            node: NodeParams { disabled: true, ..style.node },
            ..style
        },
    )
    .unwrap();
    tree.solve_layout_with_measure(wide, measure).unwrap();
    matches_full(&tree, wide, measure);
    tree.update_node_context(&child, Some(180)).unwrap();
    tree.update_node_params(&child, style).unwrap();
    tree.solve_layout_with_measure(narrow, measure)
        .unwrap();
    matches_full(&tree, narrow, measure);
}

#[test]
fn isolated_tail_edits_reuse_the_batch_order_across_visibility_and_resizes() {
    for scale in [None, craft_layout::PixelScale::new(Factor::from_f64(1.3))] {
        let mut tree = LayoutTree::<usize>::new();
        tree.set_pixel_scale(scale);
        let root = tree.root();
        tree.update_node_params(
            &root,
            LayoutParams {
                layout: ChildrenParams {
                    arrangement: ChildrenLayout::Sequence {
                        axis: Axis::Y,
                        spacing: Lu::from_px(1.375),
                        arrange: Arrange::Start,
                        lines: None,
                    },
                    ..LayoutParams::DEFAULT.layout
                },
                ..LayoutParams::DEFAULT
            },
        )
        .unwrap();
        let fixed = pixels(Lu::from_px(34.375), Lu::from_px(19.125));
        let toggle = tree
            .add_node(
                &root,
                LayoutParams {
                    node: NodeParams { disabled: true, ..fixed.node },
                    ..fixed
                },
            )
            .unwrap();
        tree.add_node(&root, fixed).unwrap();
        let mut window = Xy::new(Lu::from_px(121.25), Lu::from_px(74.875));
        capture_batch_with(&mut tree, |tree| {
            tree.solve_layout_with_measure(window, text)
        });
        for revision in 0..3 {
            let branch = tree
                .add_node(
                    &root,
                    LayoutParams {
                        rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), ..LayoutParams::DEFAULT.rules },
                        layout: ChildrenParams {
                            arrangement: ChildrenLayout::Sequence {
                                axis: Axis::Y,
                                spacing: Lu::from_px(2.875),
                                arrange: Arrange::Center,
                                lines: None,
                            },
                            ..LayoutParams::DEFAULT.layout
                        },
                        ..LayoutParams::DEFAULT
                    },
                )
                .unwrap();
            let label = tree
                .add_node_with_context(
                    &branch,
                    LayoutParams {
                        rules: BoxRules { size: Xy::new(Size::FitContent, Size::FitContent), ..LayoutParams::DEFAULT.rules },
                        measure: Measure { text: TextContent::Fixed, ..LayoutParams::DEFAULT.measure },
                        ..LayoutParams::DEFAULT
                    },
                    revision + 12,
                )
                .unwrap();
            tree.update_node_params(&toggle, fixed).unwrap();
            let added = tree.solve_layout_with_measure(window, text).unwrap();
            assert!(!added.rebuilt_graph && added.computed > 0);
            matches_full(&tree, window, text);

            window.x += Lu::from_px(11.375);
            tree.solve_layout_with_measure(window, text).unwrap();
            matches_full(&tree, window, text);
            assert!(tree.layout(&label).is_ok());

            tree.remove(&branch).unwrap();
            tree.update_node_params(
                &toggle,
                LayoutParams {
                    node: NodeParams { disabled: true, ..fixed.node },
                    ..fixed
                },
            )
            .unwrap();
            let removed = tree.solve_layout_with_measure(window, text).unwrap();
            assert!(!removed.rebuilt_graph);
            assert!(tree.layout(&label).is_err());
            matches_full(&tree, window, text);
        }
    }
}

#[test]
fn localized_batch_tail_respects_cyclic_and_dependent_boundaries() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    let window = Xy::new_symm(Lu::px(160));
    capture_batch(&mut tree, window);
    let previous = tree.layout(&root).unwrap();
    let branch = tree
        .add_node(
            &root,
            LayoutParams {
                rules: BoxRules { size: Xy::new_symm(Size::AspectRatio(Factor::ONE)), ..LayoutParams::DEFAULT.rules },
                ..LayoutParams::DEFAULT
            },
        )
        .unwrap();
    cyclic_frame(&mut tree, window, &branch.clone().into(), |_, _, _| Xy::new_symm(Lu::ZERO));
    assert_eq!(tree.layout(&root).unwrap(), previous);
    tree.update_node_params(&branch, pixels(Lu::px(23), Lu::px(12)))
        .unwrap();
    tree.solve_layout(window).unwrap();
    tree.update_node_params(
        &root,
        LayoutParams {
            layout: ChildrenParams {
                arrangement: ChildrenLayout::Sequence {
                    axis: Axis::Y,
                    spacing: Lu::px(6),
                    arrange: Arrange::Start,
                    lines: None,
                },
                ..LayoutParams::DEFAULT.layout
            },
            ..LayoutParams::DEFAULT
        },
    )
    .unwrap();
    let child = tree
        .add_node(
            &root,
            LayoutParams {
                rules: BoxRules { size: Xy::new(Size::Fill, Size::Frac(Factor::HALF)), ..LayoutParams::DEFAULT.rules },
                ..LayoutParams::DEFAULT
            },
        )
        .unwrap();
    tree.solve_layout(window).unwrap();
    let before = tree.layout(&child).unwrap().y;
    tree.add_node(&root, pixels(Lu::px(8), Lu::px(4))).unwrap();
    // A scheduled frame rebuilds here (the parent's Frac child reads the
    // gap count); an ordered frame splices the new row in (`batch::splice`).
    let stats = tree.solve_layout(window).unwrap();
    assert!(stats.rebuilt_graph || stats.ordered, "{stats:?}");
    assert_ne!(tree.layout(&child).unwrap().y, before);
    matches_full(&tree, window, |_, _, _| Xy::new_symm(Lu::ZERO));
}

#[test]
fn removing_a_reordered_fragment_refreshes_its_actual_predecessor() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    let window = Xy::new_symm(Lu::px(120));
    let first = tree.add_node(&root, pixels(Lu::px(30), Lu::px(24))).unwrap();
    capture_batch(&mut tree, window);
    let tail = tree.add_node(&root, pixels(Lu::px(14), Lu::px(12))).unwrap();
    assert!(!tree.solve_layout(window).unwrap().rebuilt_graph);

    tree.move_node(&tail, Destination::Before(&first)).unwrap();
    assert!(!tree.solve_layout(window).unwrap().rebuilt_graph);
    tree.remove(&tail).unwrap();
    // A scheduled frame rebuilds; an ordered one splices the removal out.
    let stats = tree.solve_layout(window).unwrap();
    assert!(stats.rebuilt_graph || stats.ordered, "{stats:?}");
    matches_full(&tree, window, |_, _, _| Xy::new_symm(Lu::ZERO));
}
