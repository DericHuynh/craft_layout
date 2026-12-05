use craft_layout::*;


fn px(x: Lu, y: Lu) -> Xy<Size> {
    Xy::new(Size::Pixels(x), Size::Pixels(y))
}

fn rect(x: [Lu; 2], y: [Lu; 2]) -> XyRect {
    Xy::new(x, y)
}

fn edges(start: Lu, end: Lu) -> [Margin; 2] {
    [Margin::px(start).unwrap(), Margin::px(end).unwrap()]
}

#[test]
fn width_grid_with_zero_track_step_uses_one_column() {
    for (width, spacing) in [(Lu::ZERO, Lu::ZERO), (Lu::px(8), Lu::px(-8))] {
        let mut tree = LayoutTree::<()>::new();
        let root = tree.root();
        tree.update_node_params(&root, LayoutParams {
            layout: ChildrenParams {
                arrangement: ChildrenLayout::Grid {
                    columns: MainAxisCellSize::Width(width), main_axis: Axis::X,
                    spacing_x: spacing, spacing_y: Lu::ZERO, backfill: true, lanes: false
                },
                ..LayoutParams::DEFAULT.layout
            },
            ..LayoutParams::DEFAULT
        }).unwrap();
        let first = tree.add_node(&root, LayoutParams {
            item: ItemParams { grid_span: Xy::new(2, 1), ..LayoutParams::DEFAULT.item },
            ..LayoutParams::DEFAULT
        }).unwrap();
        let second = tree.add_node(&root, LayoutParams::DEFAULT).unwrap();
        tree.solve_layout(Xy::new(Lu::px(100), Lu::px(40))).unwrap();
        assert_eq!(tree.layout(&first).unwrap(), rect([Lu::ZERO, Lu::px(100)], [Lu::ZERO, Lu::px(20)]));
        assert_eq!(tree.layout(&second).unwrap(), rect([Lu::ZERO, Lu::px(100)], [Lu::px(20), Lu::px(40)]));
    }
}

#[test]
fn wrap_reflows_on_resize_and_stretches_cross_fill_to_its_line() {
    let mut tree: LayoutTree = LayoutTree::new();
    let root = tree.root();
    tree.update_node_params(&root, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), padding: Xy::new([Lu::px(3), Lu::px(7)], [Lu::px(5), Lu::px(6)]), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: Lu::px(5), lines: Some(craft_layout::Lines::new(Lu::px(4))) }, ..LayoutParams::DEFAULT.layout },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let first = tree.add_node(&root, LayoutParams {
        rules: BoxRules { size: px(Lu::px(30), Lu::px(10)), ..LayoutParams::DEFAULT.rules },
        item: ItemParams { margin: Xy::new(edges(Lu::px(2), Lu::px(3)), edges(Lu::ONE, Lu::px(2))), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let second = tree.add_node(&root, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(40)), Size::Fill), ..LayoutParams::DEFAULT.rules },
        item: ItemParams { margin: Xy::new(edges(Lu::ZERO, Lu::ZERO), edges(Lu::px(2), Lu::px(3))), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let free = tree.add_node(&root, LayoutParams {
        rules: BoxRules { size: px(Lu::px(1000), Lu::px(1000)), ..LayoutParams::DEFAULT.rules },
        item: ItemParams { position: Xy::new_symm(Pos::Start), margin: Xy::new_symm(edges(Lu::px(9), Lu::px(9))), free_placement: true, ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let third = tree.add_node(&root, LayoutParams {
        rules: BoxRules { size: px(Lu::px(30), Lu::px(20)), ..LayoutParams::DEFAULT.rules },
        ..LayoutParams::DEFAULT
    }).unwrap();

    tree.solve_layout(Xy::new(Lu::px(100), Lu::px(200))).unwrap();
    assert_eq!(tree.layout(&root).unwrap(), rect([Lu::ZERO, Lu::px(100)], [Lu::ZERO, Lu::px(48)]));
    assert_eq!(tree.layout(&first).unwrap(), rect([Lu::px(5), Lu::px(35)], [Lu::px(6), Lu::px(16)]));
    assert_eq!(tree.layout(&second).unwrap(), rect([Lu::px(43), Lu::px(83)], [Lu::px(7), Lu::px(15)]));
    assert_eq!(tree.layout(&third).unwrap(), rect([Lu::px(3), Lu::px(33)], [Lu::px(22), Lu::px(42)]));
    assert_eq!(tree.layout(&free).unwrap(), rect([Lu::px(3), Lu::px(1003)], [Lu::px(5), Lu::px(1005)]));
    assert!(tree.warnings().is_empty());

    assert!(matches!(tree.solve_layout(Xy::new(Lu::px(130), Lu::px(200))), Ok(_)));
    assert_eq!(tree.layout(&root).unwrap().y, [Lu::ZERO, Lu::px(31)]);
    assert_eq!(tree.layout(&second).unwrap().y, [Lu::px(7), Lu::px(22)]);
    assert_eq!(tree.layout(&third).unwrap().x, [Lu::px(88), Lu::px(118)]);
}

#[test]
fn vertical_wrap_places_an_oversized_item_on_the_first_flipped_line() {
    let mut tree: LayoutTree = LayoutTree::new();
    let root = tree.root();
    tree.update_node_params(&root, LayoutParams {
        rules: BoxRules { size: px(Lu::px(50), Lu::px(25)), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { origin_flipped: Xy::new_symm(true), arrangement: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::ONE, lines: Some(craft_layout::Lines::new(Lu::px(3))) }, ..LayoutParams::DEFAULT.layout },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let first = tree.add_node(&root, LayoutParams { rules: BoxRules { size: px(Lu::px(10), Lu::px(30)), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }).unwrap();
    let second = tree.add_node(&root, LayoutParams { rules: BoxRules { size: px(Lu::px(20), Lu::px(10)), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }).unwrap();
    tree.solve_layout(Xy::new_symm(Lu::px(100))).unwrap();
    assert_eq!(tree.layout(&first).unwrap(), rect([Lu::px(40), Lu::px(50)], [Lu::px(-5), Lu::px(25)]));
    assert_eq!(tree.layout(&second).unwrap(), rect([Lu::px(17), Lu::px(37)], [Lu::px(15), Lu::px(25)]));
}

#[test]
fn weighted_fill_is_distributed_within_each_wrap_line() {
    let mut tree: LayoutTree = LayoutTree::new();
    let root = tree.root();
    tree.update_node_params(&root, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: Lu::px(2), lines: Some(craft_layout::Lines::new(Lu::px(3))) }, ..LayoutParams::DEFAULT.layout },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let proportional = |min, weight| LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(10))), min: Xy::new(Some(Size::Pixels(min)), None), ..LayoutParams::DEFAULT.rules },
        item: ItemParams { fill_weight: weight, ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    };
    let first = tree.add_node(&root, proportional(Lu::px(50), Factor::ONE)).unwrap();
    let second = tree.add_node(&root, proportional(Lu::ZERO, Factor::whole(3))).unwrap();
    let third = tree.add_node(&root, proportional(Lu::px(60), Factor::ONE)).unwrap();
    tree.solve_layout(Xy::new_symm(Lu::px(100))).unwrap();
    assert_eq!(tree.layout(&first).unwrap(), rect([Lu::ZERO, Lu::px(50)], [Lu::ZERO, Lu::px(10)]));
    assert_eq!(tree.layout(&second).unwrap(), rect([Lu::px(52), Lu::px(100)], [Lu::ZERO, Lu::px(10)]));
    assert_eq!(tree.layout(&third).unwrap(), rect([Lu::ZERO, Lu::px(100)], [Lu::px(13), Lu::px(23)]));
    assert!(tree.warnings().is_empty());
}

#[test]
fn inserting_into_a_fill_stack_rebuilds_the_enclosing_wraps_main_axis_share() {
    let mut tree: LayoutTree = LayoutTree::new();
    let window = Xy::new_symm(Lu::px(200));
    let start = Xy::new_symm(Pos::Start);
    let wrap = tree.add_node(&tree.root(), LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(180)), Size::FitContent), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: Lu::ZERO, lines: Some(craft_layout::Lines::new(Lu::ZERO)) }, ..LayoutParams::DEFAULT.layout },
        item: ItemParams { position: start, ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let fill = LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(10))), ..LayoutParams::DEFAULT.rules },
        item: ItemParams { position: start, ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    };
    let stack = tree.add_node(&wrap, LayoutParams {
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None }, ..fill.layout },
        ..fill
    }).unwrap();
    let first = tree.add_node(&stack, fill).unwrap();
    tree.add_node(&stack, fill).unwrap();
    tree.solve_layout(window).unwrap();
    assert_eq!(tree.layout(&first).unwrap(), rect([Lu::ZERO, Lu::px(90)], [Lu::ZERO, Lu::px(10)]));

    let last = tree.add_node(&stack, fill).unwrap();
    assert!(matches!(tree.solve_layout(window), Ok(_)));
    assert_eq!(tree.layout(&stack).unwrap(), rect([Lu::ZERO, Lu::px(180)], [Lu::ZERO, Lu::px(10)]));
    assert_eq!(tree.layout(&first).unwrap(), rect([Lu::ZERO, Lu::px(60)], [Lu::ZERO, Lu::px(10)]));
    assert_eq!(tree.layout(&last).unwrap(), rect([Lu::px(120), Lu::px(180)], [Lu::ZERO, Lu::px(10)]));
}

#[test]
fn stack_fill_items_follow_incremental_weight_margin_and_pixel_changes() {
    let mut tree: LayoutTree = LayoutTree::new();
    let root = tree.root();
    let mut stack = LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(110)), Size::FitContent), padding: Xy::new([Lu::px(2), Lu::px(2)], [Lu::ZERO; 2]), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: Lu::px(6), lines: None }, ..LayoutParams::DEFAULT.layout },
        item: ItemParams { position: Xy::new_symm(Pos::Start), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    };
    let row = tree.add_node(&root, stack).unwrap();
    let mut item = LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(6))), ..LayoutParams::DEFAULT.rules },
        item: ItemParams { margin: Xy::new(edges(Lu::ONE, Lu::px(3)), edges(Lu::ZERO, Lu::ZERO)), position: Xy::new_symm(Pos::Start), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    };
    let first = tree.add_node(&row, item).unwrap();
    tree.add_node(&row, LayoutParams { node: NodeParams { disabled: true, ..LayoutParams::DEFAULT.node }, ..LayoutParams::DEFAULT }).unwrap();
    let second = tree.add_node(&row, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(9))), ..LayoutParams::DEFAULT.rules },
        item: ItemParams { fill_weight: Factor::whole(2), position: Xy::new_symm(Pos::Start), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    }).unwrap();
    // The fixed descendants also leave room in the incremental solver's work budget.
    for _ in 0..64 {
        tree.add_node(&first, LayoutParams { rules: BoxRules { size: px(Lu::px(2), Lu::px(3)), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }).unwrap();
    }
    let window = Xy::new_symm(Lu::px(250));
    tree.solve_layout(window).unwrap();
    assert_eq!(tree.layout(&first).unwrap(), rect([Lu::px(3), Lu::px(35)], [Lu::ZERO, Lu::px(6)]));
    assert_eq!(tree.layout(&second).unwrap(), rect([Lu::px(44), Lu::px(108)], [Lu::ZERO, Lu::px(9)]));

    stack.rules.size.x = Size::Pixels(Lu::px(126));
    tree.update_node_params(&row, stack).unwrap();
    item.rules.size.y = Size::Pixels(Lu::px(15));
    item.item.margin.x = edges(Lu::px(3), Lu::px(5));
    item.item.fill_weight = Factor::whole(2);
    tree.update_node_params(&first, item).unwrap();
    assert!(matches!(tree.solve_layout(window), Ok(_)));
    assert_eq!(tree.layout(&row).unwrap(), rect([Lu::ZERO, Lu::px(126)], [Lu::ZERO, Lu::px(15)]));
    assert_eq!(tree.layout(&first).unwrap(), rect([Lu::px(5), Lu::px(59)], [Lu::ZERO, Lu::px(15)]));
    assert_eq!(tree.layout(&second).unwrap(), rect([Lu::px(70), Lu::px(124)], [Lu::ZERO, Lu::px(9)]));
    assert!(tree.warnings().is_empty());
}

#[test]
fn margins_consume_stack_fill_and_grid_cell_space() {
    let mut tree: LayoutTree = LayoutTree::new();
    let root = tree.root();
    let stack = tree.add_node(&root, LayoutParams {
        rules: BoxRules { size: px(Lu::px(100), Lu::px(40)), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: Lu::px(4), lines: None }, ..LayoutParams::DEFAULT.layout },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let first = tree.add_node(&stack, LayoutParams { item: ItemParams { margin: Xy::new(edges(Lu::px(2), Lu::px(6)), edges(Lu::px(3), Lu::px(5))), ..LayoutParams::DEFAULT.item }, ..LayoutParams::DEFAULT }).unwrap();
    let second = tree.add_node(&stack, LayoutParams::DEFAULT).unwrap();
    let grid = tree.add_node(&root, LayoutParams {
        rules: BoxRules { size: px(Lu::px(100), Lu::px(40)), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams {
            arrangement: ChildrenLayout::Grid {
                columns: MainAxisCellSize::Count(2), spacing_x: Lu::px(4), spacing_y: Lu::ZERO, main_axis: Axis::X, backfill: false, lanes: false
            },
            ..LayoutParams::DEFAULT.layout
        },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let cell = tree.add_node(&grid, LayoutParams { item: ItemParams { margin: Xy::new(edges(Lu::px(3), Lu::px(5)), edges(Lu::ONE, Lu::px(2))), ..LayoutParams::DEFAULT.item }, ..LayoutParams::DEFAULT }).unwrap();
    tree.solve_layout(Xy::new(Lu::px(100), Lu::px(40))).unwrap();
    assert_eq!(tree.layout(&first).unwrap(), rect([Lu::px(2), Lu::px(46)], [Lu::px(3), Lu::px(35)]));
    assert_eq!(tree.layout(&second).unwrap(), rect([Lu::px(56), Lu::px(100)], [Lu::ZERO, Lu::px(40)]));
    assert_eq!(tree.layout(&cell).unwrap(), rect([Lu::px(3), Lu::px(43)], [Lu::ONE, Lu::px(38)]));
    assert!(tree.warnings().is_empty());
}

#[test]
fn custom_content_receives_inner_dimensions_and_remeasures_incrementally() {
    let mut tree = LayoutTree::<Lu>::with_capacity(40).unwrap();
    let root = tree.root();
    for _ in 0..32 {
        tree.add_node(&root, LayoutParams::DEFAULT).unwrap();
    }
    let child = tree.add_node_with_context(&root, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(32)), Size::FitContent), padding: Xy::new([Lu::ONE; 2], [Lu::px(2); 2]), max: Xy::new(None, Some(Size::Pixels(Lu::px(55)))), ..LayoutParams::DEFAULT.rules },
        measure: Measure { custom: ContentMeasure::HeightForWidth, ..LayoutParams::DEFAULT.measure },
        ..LayoutParams::DEFAULT
    }, Lu::px(2)).unwrap();
    let measure = |_, factor: Option<&mut Lu>, input: ContentMeasureInput| {
        assert_eq!(input.axis, Axis::Y);
        assert_eq!(input.known_dimensions.y, None);
        assert_eq!(input.max_size.y, Some(Lu::px(51)));
        Xy::new(Lu::ZERO, input.known_dimensions.x.unwrap() / *factor.unwrap())
    };

    tree.solve_layout_with_content_measure(Xy::new_symm(Lu::px(100)), measure).unwrap();
    assert_eq!(tree.layout(&child).unwrap().y, [Lu::from_px(40.5), Lu::from_px(59.5)]);
    let mut params = *tree.params(&child).unwrap();
    params.rules.size.x = Size::Pixels(Lu::px(42));
    tree.update_node_params(&child, params).unwrap();
    tree.update_node_context(&child, Some(Lu::px(4))).unwrap();
    let outcome = tree.solve_layout_with_content_measure(Xy::new_symm(Lu::px(100)), measure);
    assert!(matches!(outcome, Ok(BatchLayoutStats { computed: 1.., .. })));
    assert_eq!(tree.layout(&child).unwrap().y, [Lu::px(43), Lu::px(57)]);
}

#[test]
fn custom_content_can_use_a_resolved_height_without_replacing_text_measurement() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    let child = tree.add_node(&root, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::FitContent, Size::Frac(Factor::HALF)), padding: Xy::new([Lu::px(2), Lu::px(3)], [Lu::px(4), Lu::px(6)]), ..LayoutParams::DEFAULT.rules },
        measure: Measure { custom: ContentMeasure::WidthForHeight, text: TextContent::Fixed, ..LayoutParams::DEFAULT.measure },
        ..LayoutParams::DEFAULT
    }).unwrap();
    tree.solve_layout_with_measurers(
        Xy::new_symm(Lu::px(100)),
        |_, _, _| Xy::new(Lu::px(30), Lu::ZERO),
        |_, _, input| {
            assert_eq!(input.axis, Axis::X);
            assert_eq!(input.known_dimensions, Xy::new(None, Some(Lu::px(40))));
            Xy::new(Lu::px(20), Lu::ZERO)
        },
    ).unwrap();
    assert_eq!(tree.layout(&child).unwrap(), rect([Lu::from_px(32.5), Lu::from_px(67.5)], [Lu::px(25), Lu::px(75)]));
}

#[test]
fn pixel_rounding_tiles_nested_fractional_rectangles_and_can_be_disabled() {
    let mut tree: LayoutTree = LayoutTree::new();
    let root = tree.root();
    let row = tree.add_node(&root, LayoutParams {
        rules: BoxRules { size: px(Lu::px(10), Lu::px(3)), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None }, ..LayoutParams::DEFAULT.layout },
        item: ItemParams { position: Xy::new_symm(Pos::Pixels(Lu::from_px(0.3))), anchor: Xy::new_symm(Anchor::Start), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let children = std::array::from_fn::<_, 3, _>(|_| tree.add_node(&row, LayoutParams::DEFAULT).unwrap());
    tree.set_pixel_scale(Some(PixelScale::new(Factor::whole(2)).unwrap()));
    tree.solve_layout(Xy::new_symm(Lu::px(100))).unwrap();
    let [first, second, third] = children.map(|child| tree.layout(&child).unwrap());
    assert_eq!(tree.layout(&row).unwrap().x, [Lu::HALF, Lu::from_px(10.5)]);
    assert_eq!(first.x, [Lu::HALF, Lu::from_px(3.5)]);
    assert_eq!(second.x, [Lu::from_px(3.5), Lu::px(7)]);
    assert_eq!(third.x, [Lu::px(7), Lu::from_px(10.5)]);
    tree.set_pixel_scale(None);
    assert!(matches!(tree.solve_layout(Xy::new_symm(Lu::px(100))), Ok(BatchLayoutStats { computed: 0, .. })));
    assert_eq!(tree.layout(&row).unwrap().x, [Lu::from_px(0.3), Lu::from_px(10.3)]);
}

#[test]
fn wrap_reuses_measured_lines_for_arrangement_edits() {
    let mut tree: LayoutTree = LayoutTree::new();
    let root = tree.root();
    let flow = |arrange, spacing, line_spacing| LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::X, arrange, spacing, lines: Some(craft_layout::Lines::new(line_spacing)) }, ..LayoutParams::DEFAULT.layout },
        ..LayoutParams::DEFAULT
    };
    let window = Xy::new_symm(Lu::px(100));
    tree.update_node_params(&root, flow(Arrange::Start, Lu::ZERO, Lu::ZERO)).unwrap();
    let [first, _, last] = std::array::from_fn(|_| {
        tree.add_node(&root, LayoutParams { rules: BoxRules { size: px(Lu::px(45), Lu::px(10)), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }).unwrap()
    });
    tree.solve_layout(window).unwrap();
    // The first frame after the full solve captures the graph. Later
    // arrangement edits reuse the measured lines.
    tree.invalidate();
    tree.solve_layout(window).unwrap();
    tree.update_node_params(&root, flow(Arrange::End, Lu::ZERO, Lu::ZERO)).unwrap();
    assert!(matches!(tree.solve_layout(window), Ok(BatchLayoutStats { computed: 0, .. })));
    assert_eq!(tree.layout(&first).unwrap(), rect([Lu::px(10), Lu::px(55)], [Lu::ZERO, Lu::px(10)]));
    assert_eq!(tree.layout(&last).unwrap(), rect([Lu::px(55), Lu::px(100)], [Lu::px(10), Lu::px(20)]));

    tree.update_node_params(&root, flow(Arrange::End, Lu::px(15), Lu::ZERO)).unwrap();
    assert!(matches!(tree.solve_layout(window), Ok(_)));
    assert_eq!(tree.layout(&last).unwrap().y, [Lu::px(20), Lu::px(30)]);
    tree.update_node_params(&root, flow(Arrange::End, Lu::px(15), Lu::px(3))).unwrap();
    assert!(matches!(tree.solve_layout(window), Ok(_)));
    assert_eq!(tree.layout(&last).unwrap().y, [Lu::px(26), Lu::px(36)]);
}

#[test]
fn explicit_invalidation_remeasures_every_leaf_after_content_flow_replay() {
    let mut tree = LayoutTree::<Lu>::new();
    let root = tree.root();
    tree.update_node_params(&root, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None }, ..LayoutParams::DEFAULT.layout },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let text = LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), ..LayoutParams::DEFAULT.rules },
        measure: Measure { text: TextContent::Wrapping, ..LayoutParams::DEFAULT.measure },
        ..LayoutParams::DEFAULT
    };
    let edited = tree.add_node_with_context(&root, text, Lu::from_px(4.5)).unwrap();
    let retained = tree.add_node_with_context(&root, text, Lu::from_px(2.75)).unwrap();
    let window = Xy::new_symm(Lu::px(40));
    let mut calls = 0;
    let mut measure = |_: NodeId, content: Option<&mut Lu>, _: Option<Lu>| {
        calls += 1;
        Xy::new(Lu::ZERO, content.copied().unwrap_or(Lu::ZERO))
    };
    tree.solve_layout_with_measure(window, &mut measure).unwrap();
    tree.update_node_context(&edited, Some(Lu::px(7))).unwrap();
    assert!(matches!(tree.solve_layout_with_measure(window, &mut measure), Ok(_)));
    tree.update_node_context(&edited, Some(Lu::px(8))).unwrap();
    tree.invalidate();
    assert!(tree.solve_layout_with_measure(window, &mut measure).is_ok());
    assert_eq!(calls, 5);
    assert_eq!(tree.layout(&retained).unwrap().y, [Lu::px(8), Lu::from_px(10.75)]);
}

#[test]
fn ordinary_block_root_replay_matches_a_fresh_reflow() {
    let mut tree = LayoutTree::<Lu>::new();
    let root = tree.root();
    tree.update_node_params(&root, LayoutParams {
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None }, ..LayoutParams::DEFAULT.layout },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let section = LayoutParams {
        rules: BoxRules { size: Xy::new_symm(Size::FitContent), max: Xy::new(Some(Size::Pixels(Lu::from_px(55.25))), None), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None }, ..LayoutParams::DEFAULT.layout },
        item: ItemParams { margin: Xy::new([Margin::ZERO; 2], edges(Lu::px(5), Lu::from_px(-2.75))), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    };
    let page = tree.add_node(&root, section).unwrap();
    let nested = tree.add_node(&page, section).unwrap();
    let text = LayoutParams {
        rules: BoxRules { size: Xy::new(Size::FitContent, Size::FitContent), padding: Xy::new([Lu::from_px(1.25), Lu::HALF], [Lu::from_px(0.75), Lu::ZERO]), ..LayoutParams::DEFAULT.rules },
        measure: Measure { text: TextContent::Wrapping, ..LayoutParams::DEFAULT.measure },
        item: ItemParams { margin: Xy::new([Margin::ZERO; 2], edges(Lu::px(-2), Lu::from_px(4.75))), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    };
    let edit = tree.add_node_with_context(&nested, text, Lu::px(11)).unwrap();
    tree.add_node(&nested, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Pixels(Lu::ZERO), Size::Pixels(Lu::ZERO)), ..LayoutParams::DEFAULT.rules },
        item: ItemParams { margin: Xy::new([Margin::ZERO; 2], edges(Lu::from_px(2.25), Lu::from_px(-0.75))), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    }).unwrap();
    tree.add_node(&page, section).unwrap();
    tree.add_node_with_context(&page, text, Lu::from_px(13.25)).unwrap();
    let mut section_with_padding = section;
    section_with_padding.rules.padding.x = [Lu::from_px(1.25), Lu::px(2)];
    let scale = PixelScale::new(Factor::from_f64(1.25)).unwrap();
    tree.set_pixel_scale(Some(scale));
    let measure = |_: NodeId, value: Option<&mut Lu>, width: Option<Lu>| {
        Xy::new(Lu::ZERO, value.copied().unwrap_or(Lu::ZERO) + width.unwrap_or(Lu::ZERO) * Lu::from_px(0.125))
    };
    let view = |tree: &LayoutTree<Lu>| {
        let mut output = Vec::new();
        let mut next = vec![tree.root()];
        while let Some(node) = next.pop() {
            let rectangle = tree.layout(&node).unwrap();
            output.push([rectangle.x.map(Lu::units), rectangle.y.map(Lu::units)]);
            let mut children: Vec<_> = tree.children(&node).unwrap().map(NodeId::from).collect();
            children.reverse();
            next.extend(children);
        }
        output
    };
    tree.solve_layout_with_measure(Xy::new(Lu::px(72), Lu::px(96)), measure).unwrap();
    for (i, width) in [Lu::from_px(75.75), Lu::from_px(41.125), Lu::from_px(41.125), Lu::from_px(81.25), Lu::from_px(23.75)].into_iter().enumerate() {
        tree.update_node_context(&edit, Some(Lu::from_px(5.75) + Lu::px(i as i32))).unwrap();
        if i == 2 { tree.update_node_params(&page, section_with_padding).unwrap(); }
        let window = Xy::new(width, Lu::px(96) + Lu::px(i as i32));
        let mut fresh = tree.clone();
        fresh.invalidate();
        fresh.solve_layout_with_measure(window, measure).unwrap();
        assert!(matches!(tree.solve_layout_with_measure(window, measure), Ok(_)));
        assert_eq!(view(&tree), view(&fresh));
        assert!(tree.warnings().is_empty());
        assert!(fresh.warnings().is_empty());
    }
}

/// Layout facts (`LayoutFacts`): a wrap's items know their line and whether
/// they start or end it; a container knows its content overflows.
#[test]
fn facts_report_wrap_lines_and_overflow() {
    use craft_layout::{Arrange, Axis, ChildrenLayout, LayoutParams, LayoutTree, Size, Xy};
    for flipped in [false, true] {
        let mut tree: LayoutTree = LayoutTree::new();
        let root = tree.root();
        tree.update_node_params(&root, LayoutParams {
            rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(100)), Size::Pixels(Lu::px(30))), ..LayoutParams::DEFAULT.rules },
            layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: Lu::ZERO, lines: Some(craft_layout::Lines::new(Lu::ZERO)) }, origin_flipped: Xy::new(flipped, false), ..LayoutParams::DEFAULT.layout },
            ..LayoutParams::DEFAULT
        }).unwrap();
        // Four 40-wide items: two per 100-wide line, on three lines' worth
        // of height in a 30-high box, so the content overflows downward.
        let items: Vec<_> = (0..5).map(|_| tree.add_node(&root, LayoutParams { rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(40)), Size::Pixels(Lu::px(20))), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }).unwrap()).collect();
        tree.solve_layout(Xy::new(Lu::px(200), Lu::px(200))).unwrap();
        let facts: Vec<_> = items.iter().map(|item| tree.view(item).unwrap().facts().unwrap()).collect();
        assert_eq!(facts.iter().map(|f| f.line).collect::<Vec<_>>(), [Some(0), Some(0), Some(1), Some(1), Some(2)], "flipped {flipped}");
        assert_eq!(facts.iter().map(|f| (f.first_in_line, f.last_in_line)).collect::<Vec<_>>(), [(true, false), (false, true), (true, false), (false, true), (true, true)]);
        let root_facts = tree.view(&root).unwrap().facts().unwrap();
        assert_eq!(root_facts.overflowing, [false, true], "60 high of content in a 30-high box");
        assert_eq!(root_facts.line, None, "the root is no wrap item");
    }
}

/// A wrap of `items` (width, height) in a `width`-wide row, with its
/// `lines`: the items' rectangles, after a solve and after a fresh solve of
/// a copy (with and without ordered frames), which must agree.
fn wrap_items(width: Lu, arrange: Arrange, lines: Lines, items: &[(Lu, Lu)]) -> Vec<XyRect> {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    tree.update_node_params(&root, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Pixels(width), Size::FitContent), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::X, arrange, spacing: Lu::ZERO, lines: Some(lines) }, ..LayoutParams::DEFAULT.layout },
        item: ItemParams { position: Xy::new_symm(Pos::Start), anchor: Xy::new_symm(Anchor::Start), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let nodes: Vec<_> = items.iter().map(|&(w, h)| tree.add_node(&root, LayoutParams { rules: BoxRules { size: px(w, h), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }).unwrap()).collect();
    tree.solve_layout(Xy::new(Lu::px(400), Lu::px(400))).unwrap();
    let rects: Vec<XyRect> = nodes.iter().map(|n| tree.layout(n).unwrap()).collect();
    for ordered in [false, true] {
        let mut fresh = tree.clone();
        fresh.set_ordered_frames(ordered).unwrap();
        fresh.invalidate();
        fresh.solve_layout(Xy::new(Lu::px(400), Lu::px(400))).unwrap();
        let root = fresh.root();
        let again: Vec<XyRect> = fresh.children(&root).unwrap().map(NodeId::from).map(|n| fresh.layout(&n).unwrap()).collect();
        assert_eq!(again, rects, "a fresh solve agrees (ordered frames {ordered})");
    }
    rects
}

fn rows(rects: &[XyRect]) -> Vec<usize> {
    let mut tops: Vec<Lu> = rects.iter().map(|r| r.y[0]).collect();
    tops.dedup();
    tops.iter().map(|top| rects.iter().filter(|r| r.y[0] == *top).count()).collect()
}

#[test]
fn balanced_wrap_lines_are_of_similar_length() {
    let balanced = Lines { balance: true, ..Lines::new(Lu::ZERO) };
    let four = [(Lu::px(30), Lu::px(10)); 4];
    assert_eq!(rows(&wrap_items(Lu::px(100), Arrange::Start, Lines::new(Lu::ZERO), &four)), [3, 1], "greedy: three, then one");
    assert_eq!(rows(&wrap_items(Lu::px(100), Arrange::Start, balanced, &four)), [2, 2], "balanced: two and two");
    // Unequal items: greedy fills the first line; balanced evens them out
    // with as many lines.
    let mixed = [(Lu::px(50), Lu::px(10)), (Lu::px(20), Lu::px(10)), (Lu::px(20), Lu::px(10)), (Lu::px(30), Lu::px(10)), (Lu::px(20), Lu::px(10))];
    assert_eq!(rows(&wrap_items(Lu::px(100), Arrange::Start, Lines::new(Lu::ZERO), &mixed)), [3, 2], "greedy: lines of 90 and 50");
    let even = wrap_items(Lu::px(100), Arrange::Start, balanced, &mixed);
    assert_eq!(rows(&even), [2, 3], "balanced: lines of 70 and 70");
    assert_eq!((even[1].x[1], even[4].x[1]), (Lu::px(70), Lu::px(70)));
    // One line, or one item per line, stays as it is.
    assert_eq!(rows(&wrap_items(Lu::px(200), Arrange::Start, balanced, &four)), [4]);
    assert_eq!(rows(&wrap_items(Lu::px(40), Arrange::Start, balanced, &four)), [1, 1, 1, 1]);
    // Balancing makes as many lines, none wider than greedy's widest (which
    // can pass the wrap only by an item wider than it).
    let right = |rects: &[XyRect]| rects.iter().fold(Lu::ZERO, |m, r| m.max(r.x[1]));
    for width in [Lu::px(45), Lu::px(61), Lu::px(90), Lu::px(119), Lu::px(150)] {
        let greedy = wrap_items(width, Arrange::Start, Lines::new(Lu::ZERO), &mixed);
        let even = wrap_items(width, Arrange::Start, balanced, &mixed);
        assert_eq!(rows(&even).len(), rows(&greedy).len(), "{width}: as many lines");
        assert!(right(&even) <= right(&greedy) + Lu::from_px(0.001), "{width}: no wider than greedy");
    }
}

#[test]
fn a_wraps_last_line_takes_its_own_arrangement() {
    let five = [(Lu::px(30), Lu::px(10)); 5];
    let x0 = |rects: &[XyRect], i: usize| rects[i].x[0];
    // Centered lines: three, then two centered too.
    let same = wrap_items(Lu::px(100), Arrange::Center, Lines::new(Lu::ZERO), &five);
    assert_eq!((x0(&same, 0), x0(&same, 3)), (Lu::px(5), Lu::px(20)));
    for (last_line, expected) in [(LastLine::Start, Lu::ZERO), (LastLine::Center, Lu::px(20)), (LastLine::End, Lu::px(40))] {
        let rects = wrap_items(Lu::px(100), Arrange::Center, Lines { last_line, ..Lines::new(Lu::ZERO) }, &five);
        assert_eq!(x0(&rects, 0), Lu::px(5), "{last_line:?}: the first line keeps the wrap's arrangement");
        assert_eq!(x0(&rects, 3), expected, "{last_line:?}: the last line");
    }
    // A single line is not a last line among others.
    let one = wrap_items(Lu::px(100), Arrange::Center, Lines { last_line: LastLine::Start, ..Lines::new(Lu::ZERO) }, &five[..2]);
    assert_eq!(x0(&one, 0), Lu::px(20));
}

/// A wrap's line policy edited on a solved tree: balancing moves the line
/// breaks, so sizing runs again; the last line's arrangement only places.
#[test]
fn a_line_policy_edit_reflows_a_solved_wrap() {
    fn build(lines: Lines, arrange: Arrange) -> (LayoutTree, Vec<NodeId>) {
        let mut tree: LayoutTree = LayoutTree::new();
        let root = tree.root();
        tree.update_node_params(&root, wrap_params(lines, arrange)).unwrap();
        let mut ids = vec![root.clone()];
        for _ in 0..4 {
            ids.push(tree.add_node(&root, LayoutParams { rules: BoxRules { size: px(Lu::px(30), Lu::px(10)), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }).unwrap().into());
        }
        (tree, ids)
    }
    fn wrap_params(lines: Lines, arrange: Arrange) -> LayoutParams {
        LayoutParams {
            rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(100)), Size::FitContent), ..LayoutParams::DEFAULT.rules },
            layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::X, arrange, spacing: Lu::ZERO, lines: Some(lines) }, ..LayoutParams::DEFAULT.layout },
            ..LayoutParams::DEFAULT
        }
    }
    fn bits(tree: &LayoutTree, ids: &[NodeId]) -> Vec<[[i64; 2]; 2]> {
        ids.iter().map(|id| { let r = tree.layout(id).unwrap(); [r.x.map(Lu::units), r.y.map(Lu::units)] }).collect()
    }
    let window = Xy::new(Lu::px(200), Lu::px(200));
    let balanced = Lines { balance: true, ..Lines::new(Lu::ZERO) };
    for (from, to, arrange) in [
        (Lines::new(Lu::ZERO), balanced, Arrange::Start),
        (balanced, Lines::new(Lu::ZERO), Arrange::Start),
        (Lines::new(Lu::ZERO), Lines { last_line: LastLine::Center, ..Lines::new(Lu::ZERO) }, Arrange::End),
    ] {
        let (mut edited, ids) = build(from, arrange);
        edited.solve_layout(window).unwrap();
        edited.update_node_params(&ids[0], wrap_params(to, arrange)).unwrap();
        edited.solve_layout(window).unwrap();
        let (mut fresh, fresh_ids) = build(to, arrange);
        fresh.solve_layout(window).unwrap();
        assert_eq!(bits(&edited, &ids), bits(&fresh, &fresh_ids), "edited to {to:?}");
    }
    // Four items of 30 in 100: three and one greedily, two and two balanced.
    let (mut tree, ids) = build(Lines::new(Lu::ZERO), Arrange::Start);
    tree.solve_layout(window).unwrap();
    assert_eq!(tree.layout(&ids[3]).unwrap().y, [Lu::ZERO, Lu::px(10)]);
    tree.update_node_params(&ids[0], wrap_params(balanced, Arrange::Start)).unwrap();
    tree.solve_layout(window).unwrap();
    assert_eq!(tree.layout(&ids[3]).unwrap().y, [Lu::px(10), Lu::px(20)]);
}
