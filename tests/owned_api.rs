use craft_layout::{BoxRules, ChildrenParams, ItemParams, Measure, NodeParams};
use craft_layout::Factor;
use craft_layout::{ChildrenLayout, Destination, BatchLayoutStats, LayoutParams, LayoutTree, Size, TextContent, TreeError, Xy};
use craft_layout::Lu;

/// How many `per` fit in `total`, rounded up (both positive), in pixels.
fn ceil_div(total: Lu, per: Lu) -> Lu {
    Lu::px(((total.units() + per.units() - 1) / per.units()) as i32)
}

#[test]
fn invalid_edits_leave_the_tree_unchanged() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    let left = tree.add_node(&root, LayoutParams::DEFAULT).unwrap();
    let right = tree.add_node(&root, LayoutParams::DEFAULT).unwrap();
    let nested = tree.add_node(&left, LayoutParams::DEFAULT).unwrap();
    let mut other = LayoutTree::<()>::new();
    let other_root = other.root();
    let foreign = other.add_node(&other_root, LayoutParams::DEFAULT).unwrap();

    assert!(root.as_child().is_none());
    assert_eq!(tree.move_node(&left, Destination::LastChildOf(&nested)), Err(TreeError::WouldCreateCycle));
    assert_eq!(tree.move_node(&left, Destination::Before(&nested)), Err(TreeError::WouldCreateCycle));
    assert_eq!(tree.move_node(&left, Destination::Before(&left)), Err(TreeError::BeforeSelf));
    assert_eq!(tree.move_node(&left, Destination::Before(&foreign)), Err(TreeError::ForeignNode));
    assert_eq!(tree.add_node(&other_root, LayoutParams::DEFAULT), Err(TreeError::ForeignNode));
    assert_eq!(tree.remove(&foreign), Err(TreeError::ForeignNode));
    assert!(tree.children(&root).unwrap().eq([left.clone(), right.clone()]));
    assert_eq!(tree.parent(&nested).unwrap().as_ref(), Some(&*left));

    tree.move_node(&nested, Destination::Before(&right)).unwrap();
    assert!(tree.children(&root).unwrap().eq([left, nested, right]));
}

#[test]
fn clones_and_reused_slots_cannot_resolve_another_nodes_handle() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    let first = tree.add_node(&root, LayoutParams::DEFAULT).unwrap();
    let mut clone = tree.clone();
    let clone_root = clone.root();
    let clone_first = clone.children(&clone_root).unwrap().next().unwrap();
    assert_eq!(clone.params(&first), Err(TreeError::ForeignNode));
    assert_eq!(tree.params(&clone_first), Err(TreeError::ForeignNode));
    clone.remove(&clone_first).unwrap();
    tree.remove(&first).unwrap();
    let replacement = tree.add_node(&root, LayoutParams::DEFAULT).unwrap();
    assert_ne!(first, replacement);
    assert_eq!(tree.layout(&first), Err(TreeError::StaleNode));
    assert_eq!(tree.remove(&first), Err(TreeError::StaleNode));
    assert_eq!(tree.move_node(&first, Destination::LastChildOf(&root)), Err(TreeError::StaleNode));
    assert_eq!(tree.move_node(&replacement, Destination::Before(&first)), Err(TreeError::StaleNode));
    assert!(tree.children(&root).unwrap().eq([replacement]));
    assert_eq!(tree.update_node_params(&first, LayoutParams::DEFAULT), Err(TreeError::StaleNode));
    assert_eq!(tree.parent(&first), Err(TreeError::StaleNode));
    assert!(matches!(tree.children(&first), Err(TreeError::StaleNode)));
    assert_eq!(tree.mark_content_changed(&first), Err(TreeError::StaleNode));
    assert!(matches!(LayoutTree::<()>::with_capacity(usize::MAX), Err(TreeError::Capacity)));
}

#[test]
fn rectangles_only_become_available_after_placement() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    let node = tree.add_node(&root, LayoutParams::DEFAULT).unwrap();
    let window = Xy::new_symm(Lu::px(100));
    assert_eq!(tree.layout(&root), Err(TreeError::LayoutUnavailable));
    assert_eq!(tree.layout(&node), Err(TreeError::LayoutUnavailable));
    tree.solve_layout(window).unwrap();
    assert_eq!(tree.layout(&node).unwrap(), Xy::new_symm([Lu::ZERO, Lu::px(100)]));

    let mut params = *tree.params(&node).unwrap();
    params.node.disabled = true;
    tree.update_node_params(&node, params).unwrap();
    assert_eq!(tree.layout(&node), Err(TreeError::LayoutUnavailable));
    params.node.disabled = false;
    tree.update_node_params(&node, params).unwrap();
    assert_eq!(tree.layout(&node), Err(TreeError::LayoutUnavailable));
    tree.solve_layout(window).unwrap();
    assert_eq!(tree.layout(&node).unwrap(), Xy::new_symm([Lu::ZERO, Lu::px(100)]));
}

#[test]
fn idle_owned_frames_keep_geometry_until_an_input_changes() {
    use craft_layout::{PixelScale, Pos};

    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    let mut params = LayoutParams {
        rules: BoxRules { size: Xy::new_symm(Size::Pixels(Lu::from_px(3.25))), ..LayoutParams::DEFAULT.rules },
        item: ItemParams { position: Xy::new_symm(Pos::Pixels(Lu::from_px(1.25))), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    };
    let child = tree.add_node(&root, params).unwrap();
    let window = Xy::new_symm(Lu::px(30));
    tree.solve_layout(window).unwrap();
    let bits = |rect: craft_layout::XyRect| Xy::new(rect.x.map(Lu::units), rect.y.map(Lu::units));
    let snapshot = |tree: &LayoutTree<()>| bits(tree.layout(&child).unwrap());
    let compare_full = |tree: &LayoutTree<()>| {
        let mut reference = tree.clone();
        let reference_child = reference.children(&reference.root()).unwrap().next().unwrap();
        reference.invalidate();
        reference.solve_layout(window).unwrap();
        assert_eq!(snapshot(tree), bits(reference.layout(&reference_child).unwrap()));
    };

    for edit in 0..3 {
        let prior = snapshot(&tree);
        assert!(matches!(tree.solve_layout(window), Ok(BatchLayoutStats { computed: 0, .. })));
        assert_eq!(snapshot(&tree), prior);
        compare_full(&tree);

        match edit {
            0 => tree.set_pixel_scale(Some(PixelScale::ONE)),
            1 => {
                params.item.position.x = Pos::Pixels(Lu::from_px(5.25));
                tree.update_node_params(&child, params).unwrap();
            }
            _ => {
                params.rules.size.y = Size::Pixels(Lu::from_px(12.75));
                tree.update_node_params(&child, params).unwrap();
            }
        }
        tree.solve_layout(window).unwrap();
        assert_ne!(snapshot(&tree), prior);
        compare_full(&tree);
    }
}

#[test]
fn a_clone_refreshes_measurements_in_its_new_handle_namespace() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    let node = tree.add_node(&root, LayoutParams {
        rules: BoxRules { size: Xy::new_symm(Size::FitContent), ..LayoutParams::DEFAULT.rules },
        measure: Measure { text: TextContent::Fixed, ..LayoutParams::DEFAULT.measure },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let window = Xy::new_symm(Lu::px(100));
    tree.solve_layout_with_measure(window, |id, _, _| {
        assert_eq!(&id, &*node);
        Xy::new_symm(Lu::px(12))
    }).unwrap();

    let mut cloned = tree.clone();
    let cloned_node = cloned.children(&cloned.root()).unwrap().next().unwrap();
    assert_eq!(cloned.layout(&cloned_node), tree.layout(&node));
    let measure_clone = |id, _: Option<&mut ()>, _| {
        assert_eq!(&id, &*cloned_node);
        Xy::new_symm(Lu::px(24))
    };
    assert!(cloned.solve_layout_with_measure(window, measure_clone).is_ok());
    let rect = cloned.layout(&cloned_node).unwrap();
    assert_eq!(rect.x[1] - rect.x[0], Lu::px(24));
    cloned.invalidate();
    cloned.solve_layout_with_measure(window, measure_clone).unwrap();
    assert_eq!(cloned.layout(&cloned_node), Ok(rect));
}

#[test]
fn moved_descendant_remeasures_after_its_hidden_cache_expires() {
    use craft_layout::{Arrange, Axis, Pos};

    let branch = LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None }, ..LayoutParams::DEFAULT.layout },
        item: ItemParams { position: Xy::new_symm(Pos::Start), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    };
    let window = Xy::new_symm(Lu::px(120));
    for history in 0..3 {
        let mut original = LayoutTree::<()>::new();
        let root = original.root();
        let source = original.add_node(&root, branch).unwrap();
        let target = original.add_node(&root, branch).unwrap();
        let leaf = original.add_node(&source, LayoutParams {
            rules: BoxRules { size: Xy::new(Size::FitContent, Size::Pixels(Lu::px(12))), ..LayoutParams::DEFAULT.rules },
            measure: Measure { text: TextContent::Fixed, ..LayoutParams::DEFAULT.measure },
            item: ItemParams { position: Xy::new_symm(Pos::Start), ..LayoutParams::DEFAULT.item },
            ..LayoutParams::DEFAULT
        }).unwrap();
        let old_measure = |_, _: Option<&mut ()>, _| Xy::new(Lu::px(4), Lu::px(12));
        original.solve_layout_with_measure(window, old_measure).unwrap();
        assert_eq!(original.layout(&leaf).unwrap().x, [Lu::ZERO, Lu::px(4)]);

        if history == 1 { original.invalidate(); }
        original.update_node_params(&source, LayoutParams { node: NodeParams { disabled: true, ..branch.node }, ..branch }).unwrap();
        if history != 1 { original.solve_layout_with_measure(window, old_measure).unwrap(); }
        assert_eq!(original.layout(&leaf), Err(TreeError::LayoutUnavailable));

        let (mut tree, source, target, leaf) = if history == 2 {
            let clone = original.clone();
            let [source, target]: [_; 2] = clone.children(&clone.root()).unwrap()
                .collect::<Vec<_>>().try_into().unwrap();
            let leaf = clone.children(&source).unwrap().next().unwrap();
            (clone, source, target, leaf)
        } else {
            if history == 0 { original.invalidate(); }
            (original, source, target, leaf)
        };
        let measure = |id, _: Option<&mut ()>, _| {
            assert_eq!(&id, &*leaf);
            Xy::new(Lu::px(11), Lu::px(12))
        };
        tree.solve_layout_with_measure(window, measure).unwrap();
        assert_eq!(tree.layout(&leaf), Err(TreeError::LayoutUnavailable));
        tree.update_node_params(&source, branch).unwrap();
        tree.move_node(&leaf, Destination::LastChildOf(&target)).unwrap();
        let result = tree.solve_layout_with_measure(window, measure);
        assert!(matches!(result, Ok(_)));
        let actual = tree.layout(&leaf).unwrap().x.map(Lu::units);
        tree.invalidate();
        tree.solve_layout_with_measure(window, measure).unwrap();
        let reference = tree.layout(&leaf).unwrap().x.map(Lu::units);
        assert_eq!(reference, [0, Lu::px(11).units()]);
        assert_eq!(actual, reference, "history {history}");
    }
}

#[test]
fn a_panicking_context_destructor_cannot_leave_detached_live_nodes() {
    struct Context;
    impl Drop for Context {
        fn drop(&mut self) { panic!("test context destructor"); }
    }

    let mut tree = LayoutTree::new();
    let root = tree.root();
    let parent = tree.add_node_with_context(&root, LayoutParams::DEFAULT, Context).unwrap();
    let descendant = tree.add_node(&parent, LayoutParams::DEFAULT).unwrap();
    let retained = tree.add_node(&root, LayoutParams::DEFAULT).unwrap();
    let unwind = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| tree.remove(&parent)));
    assert!(unwind.is_err());
    assert_eq!(tree.params(&parent), Err(TreeError::StaleNode));
    assert_eq!(tree.params(&descendant), Err(TreeError::StaleNode));
    assert!(tree.children(&root).unwrap().eq([retained.clone()]));

    let leaf = tree.add_node_with_context(&root, LayoutParams::DEFAULT, Context).unwrap();
    let unwind = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| tree.remove(&leaf)));
    assert!(unwind.is_err());
    assert_eq!(tree.params(&leaf), Err(TreeError::StaleNode));
    assert!(tree.children(&root).unwrap().eq([retained.clone()]));
    tree.solve_layout(Xy::new_symm(Lu::px(100))).unwrap();
    assert!(tree.layout(&retained).is_ok());
}

#[test]
fn full_and_incremental_solve_handle_a_deep_tree_on_a_small_stack() {
    std::thread::Builder::new().stack_size(256 * 1024).spawn(|| {
        let mut tree = LayoutTree::<()>::new();
        let mut leaf = tree.root();
        let style = LayoutParams {
            rules: BoxRules { size: Xy::new_symm(Size::Pixels(Lu::px(8))), ..LayoutParams::DEFAULT.rules },
            layout: ChildrenParams { arrangement: ChildrenLayout::Free, ..LayoutParams::DEFAULT.layout },
            ..LayoutParams::DEFAULT
        };
        for _ in 0..8_192 {
            leaf = tree.add_node(&leaf, style).unwrap().into();
        }
        let window = Xy::new_symm(Lu::px(400));
        tree.solve_layout(window).unwrap();
        assert_eq!(tree.layout(&leaf), Ok(Xy::new_symm([Lu::px(196), Lu::px(204)])));

        // Rebuild the deep branch using the incremental structural API.
        tree.move_node(&leaf.as_child().unwrap(), Destination::LastChildOf(&tree.root())).unwrap();
        let leaf_params = LayoutParams { rules: BoxRules { size: Xy::new_symm(Size::Pixels(Lu::px(16))), ..style.rules }, ..style };
        tree.update_node_params(&leaf, leaf_params).unwrap();
        let outcome = tree.solve_layout(window);
        assert!(matches!(outcome, Ok(_)));
        assert_eq!(tree.layout(&leaf), Ok(Xy::new_symm([Lu::px(192), Lu::px(208)])));
    }).unwrap().join().unwrap();
}

#[test]
fn reenabled_width_grid_subtree_reloads_after_late_edits() {
    use craft_layout::{Arrange, Axis, MainAxisCellSize, Pos};
    let branch = LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::ONE, lines: None }, ..LayoutParams::DEFAULT.layout },
        item: ItemParams { position: Xy::new_symm(Pos::Start), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    };
    let leaf = LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), ..LayoutParams::DEFAULT.rules },
        measure: Measure { text: TextContent::Wrapping, ..LayoutParams::DEFAULT.measure },
        item: ItemParams { position: Xy::new_symm(Pos::Start), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    };
    for history in 0..14 {
        let run = |forced: bool| {
            let mut tree = LayoutTree::<Lu>::new();
            let grid = tree.add_node(&tree.root(), LayoutParams {
                rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), ..LayoutParams::DEFAULT.rules },
                layout: ChildrenParams {
                    arrangement: ChildrenLayout::Grid {
                        main_axis: Axis::X, columns: MainAxisCellSize::Width(Lu::px(100)),
                        spacing_x: Lu::px(7), spacing_y: Lu::px(9), backfill: false, lanes: false
                    },
                    ..LayoutParams::DEFAULT.layout
                },
                ..LayoutParams::DEFAULT
            }).unwrap();
            let card = tree.add_node(&grid, branch).unwrap();
            let other = tree.add_node(&grid, branch).unwrap();
            let title = tree.add_node_with_context(&card, leaf, Lu::px(48)).unwrap();
            let body = tree.add_node_with_context(&card, leaf, Lu::px(1000)).unwrap();
            let other_title = tree.add_node_with_context(&other, leaf, Lu::px(1100)).unwrap();
            let mut window = Xy::new(Lu::px(299), Lu::px(200));
            let solve = |tree: &mut LayoutTree<Lu>, win| {
                if forced { tree.invalidate(); }
                tree.solve_layout_with_measure(win, |_, word, width| {
                    let w = width.unwrap_or(Lu::px(400)).max(Lu::ONE);
                    Xy::new(w, ceil_div(word.map_or(Lu::ZERO, |width| *width), w))
                }).unwrap();
            };
            solve(&mut tree, window);
            let mut hidden_style = LayoutParams { node: NodeParams { disabled: true, ..branch.node }, ..branch };
            tree.update_node_params(&card, hidden_style).unwrap();
            if history < 11 { solve(&mut tree, window); }
            assert_eq!(tree.layout(&card), Err(TreeError::LayoutUnavailable));
            if history == 1 { tree.update_node_context(&body, Some(Lu::px(3200))).unwrap(); }
            if history == 2 { window.x = Lu::px(167); }
            if history == 3 { tree.invalidate(); }
            if history == 4 { tree.move_node(&body, Destination::LastChildOf(&other)).unwrap(); }
            let dormant_order = tree.children(&card).unwrap().count();
            assert!(dormant_order >= 1);
            if history == 8 || history == 11 { tree.mark_content_changed(&card).unwrap(); }
            if history == 9 || history == 12 {
                hidden_style.rules.padding.y[0] = Lu::from_px(2.5);
                tree.update_node_params(&card, hidden_style).unwrap();
            }
            if history == 10 || history == 13 { tree.remove(&body).unwrap(); }
            if (8..=10).contains(&history) { solve(&mut tree, window); }
            tree.update_node_params(&card, LayoutParams { node: NodeParams { disabled: false, ..hidden_style.node }, ..hidden_style }).unwrap();
            if history == 5 { tree.remove(&body).unwrap(); }
            if history == 6 { tree.update_node_context(&body, Some(Lu::px(7500))).unwrap(); }
            if history == 7 { tree.move_node(&body, Destination::LastChildOf(&other)).unwrap(); }
            solve(&mut tree, window);
            [grid, card, other, title, body, other_title].map(|id| {
                tree.layout(&id).map(|rect| (rect.x.map(Lu::units), rect.y.map(Lu::units)))
            })
        };
        assert_eq!(run(false), run(true), "history {history}");
    }
}

#[test]
fn flow_replay_publishes_the_same_nan_edges_as_full_layout() {
    use craft_layout::{Arrange, Axis, NodeId, Pos};

    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    let fit = LayoutParams {
        rules: BoxRules { size: Xy::new_symm(Size::FitContent), ..LayoutParams::DEFAULT.rules },
        item: ItemParams { position: Xy::new_symm(Pos::End), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    };
    tree.update_node_params(&root, fit).unwrap();
    let wrap = tree.add_node(&root, LayoutParams {
        layout: ChildrenParams {
            arrangement: ChildrenLayout::Sequence {
                axis: Axis::X,
                arrange: Arrange::SpaceBetween,
                spacing: Lu::NEG_INFINITY,
                lines: Some(craft_layout::Lines::new(Lu::MAX)),
            },
            ..fit.layout
        },
        ..fit
    }).unwrap();
    let stack = tree.add_node(&root, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(16)), Size::FitContent), padding: Xy::new([Lu::ZERO; 2], [Lu::ZERO, Lu::NEG_INFINITY]), ..fit.rules },
        layout: ChildrenParams {
            arrangement: ChildrenLayout::Sequence {
                axis: Axis::Y,
                arrange: Arrange::SpaceBetween,
                spacing: Lu::NEG_INFINITY,
                lines: None,
            },
            ..fit.layout
        },
        ..fit
    }).unwrap();
    let leaf = tree.add_node(&wrap, fit).unwrap();
    tree.add_node(&stack, LayoutParams { item: ItemParams { free_placement: true, ..fit.item }, ..fit }).unwrap();

    let window = Xy::new_symm(Lu::ONE);
    tree.solve_layout(window).unwrap();
    tree.mark_content_changed(&leaf).unwrap();
    let mut full = tree.clone();
    let outcome = tree.solve_layout(window);
    assert!(matches!(outcome, Ok(BatchLayoutStats { computed, .. }) if computed > 0), "{outcome:?}");
    full.solve_layout(window).unwrap();
    let view = |tree: &LayoutTree<()>| {
        let mut pending = vec![tree.root()];
        let mut words = Vec::new();
        while let Some(node) = pending.pop() {
            let rect = tree.layout(&node).unwrap();
            words.push([rect.x.map(Lu::units), rect.y.map(Lu::units)]);
            pending.extend(tree.children(&node).unwrap().map(NodeId::from));
        }
        words
    };
    let incremental = view(&tree);
    assert_eq!(incremental, view(&full));
    // Layout units have no NaN, so no edge publishes one.
    assert!(!incremental.iter().flatten().flatten().any(|&word| word == 0x7fc0_0000));
}

#[test]
fn reenabled_node_publishes_after_a_warm_batch_solve() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    let node = tree.add_node(&root, LayoutParams::DEFAULT).unwrap();
    let other = tree.add_node(&root, LayoutParams::DEFAULT).unwrap();
    let window = Xy::new_symm(Lu::px(100));
    tree.solve_layout(window).unwrap();
    // An edit hands the next solve to the batch scheduler.
    let mut other_params = *tree.params(&other).unwrap();
    other_params.rules.size = Xy::new_symm(Size::Pixels(Lu::px(10)));
    tree.update_node_params(&other, other_params).unwrap();
    tree.solve_layout(window).unwrap();
    assert!(tree.layout(&node).is_ok());
    // Now the batch scheduler is warm: disable and re-enable between solves.
    let mut params = *tree.params(&node).unwrap();
    params.node.disabled = true;
    tree.update_node_params(&node, params).unwrap();
    params.node.disabled = false;
    tree.update_node_params(&node, params).unwrap();
    tree.solve_layout(window).unwrap();
    assert!(tree.layout(&node).is_ok(), "{:?}", tree.layout(&node));
}

#[test]
fn the_moved_log_reports_exactly_the_rectangles_that_changed() {
    use craft_layout::{Arrange, Axis};
    let mut tree = LayoutTree::<()>::new();
    tree.track_moved(true);
    let root = tree.root();
    tree.update_node_params(&root, LayoutParams {
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None }, ..LayoutParams::DEFAULT.layout },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let row = |height: Lu| LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(height)), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT };
    let a = tree.add_node(&root, row(Lu::px(10))).unwrap();
    let b = tree.add_node(&root, row(Lu::px(10))).unwrap();
    let c = tree.add_node(&root, row(Lu::px(10))).unwrap();
    let window = Xy::new_symm(Lu::px(100));
    let sorted = |mut ids: Vec<craft_layout::NodeId>| {
        ids.sort_by_key(|id| format!("{id:?}"));
        ids.dedup();
        ids
    };
    tree.solve_layout(window).unwrap();
    // The first frame publishes every rectangle.
    assert_eq!(sorted(tree.take_moved()), sorted(vec![root, *a, *b, *c]));
    // Growing `b` moves `b` and `c`, not `a` or the root.
    tree.update_node_params(&b, row(Lu::px(20))).unwrap();
    tree.solve_layout(window).unwrap();
    assert_eq!(sorted(tree.take_moved()), sorted(vec![*b, *c]));
    // An idle frame moves nothing.
    tree.solve_layout(window).unwrap();
    assert!(tree.take_moved().is_empty());
}

/// With `free_margins`, a free node's margins move it as CSS margins move an
/// absolutely positioned box; without it they are ignored. Editing them
/// re-places the node the same way a fresh solve does.
#[test]
fn free_margins_offset_a_free_node_and_edits_match_a_fresh_solve() {
    use craft_layout::{Anchor, Margin, Pos};

    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    tree.update_node_params(&root, LayoutParams { rules: BoxRules { size: Xy::new_symm(Size::Pixels(Lu::px(200))), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }).unwrap();
    let margin = |start: Lu, end: Lu| [Margin::px(start).unwrap(), Margin::px(end).unwrap()];
    // `left: 50%; margin-left: -8px` on a 16px thumb: centered on the middle.
    let mut params = LayoutParams {
        rules: BoxRules { size: Xy::new_symm(Size::Pixels(Lu::px(16))), ..LayoutParams::DEFAULT.rules },
        item: ItemParams { position: Xy::new(Pos::Frac(Factor::HALF), Pos::Start), anchor: Xy::new_symm(Anchor::Start), margin: Xy::new(margin(Lu::px(-8), Lu::ZERO), margin(Lu::ZERO, Lu::ZERO)), free_placement: true, ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    };
    let thumb = tree.add_node(&root, params).unwrap();
    let window = Xy::new_symm(Lu::px(400));
    let fresh = |tree: &LayoutTree<()>| {
        let mut reference = tree.clone();
        let child = reference.children(&reference.root()).unwrap().next().unwrap();
        reference.invalidate();
        reference.solve_layout(window).unwrap();
        reference.layout(&child).unwrap()
    };

    tree.solve_layout(window).unwrap();
    assert_eq!(tree.layout(&thumb).unwrap().x, [Lu::px(100), Lu::px(116)], "off by default: margins are ignored");

    params.item.free_margins = true;
    tree.update_node_params(&thumb, params).unwrap();
    tree.solve_layout(window).unwrap();
    assert_eq!(tree.layout(&thumb).unwrap().x, [Lu::px(92), Lu::px(108)], "the start margin pulls it back by half its width");
    assert_eq!(tree.layout(&thumb).unwrap(), fresh(&tree));

    params.item.margin.x = margin(Lu::px(4), Lu::ZERO);
    tree.update_node_params(&thumb, params).unwrap();
    tree.solve_layout(window).unwrap();
    assert_eq!(tree.layout(&thumb).unwrap().x, [Lu::px(104), Lu::px(120)]);
    assert_eq!(tree.layout(&thumb).unwrap(), fresh(&tree));

    // From the far edge, `right: 10px; margin-right: 6px`.
    params.item.position.x = Pos::PixelsFromEnd(Lu::px(10));
    params.item.anchor.x = Anchor::End;
    params.item.margin.x = margin(Lu::ZERO, Lu::px(6));
    tree.update_node_params(&thumb, params).unwrap();
    tree.solve_layout(window).unwrap();
    assert_eq!(tree.layout(&thumb).unwrap().x, [Lu::px(168), Lu::px(184)]);
    assert_eq!(tree.layout(&thumb).unwrap(), fresh(&tree));
}
