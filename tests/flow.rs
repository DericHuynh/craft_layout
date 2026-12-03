use craft_layout::*;

/// `x` rounded to layout units (1/65536 px), as the engine computes it.
fn lu(x: f32) -> f32 {
    ((x as f64 * 65536.0).round_ties_even() / 65536.0) as f32
}


fn px(x: f32, y: f32) -> Xy<Size> {
    Xy::new(Size::Pixels(x), Size::Pixels(y))
}

fn rect(x: [f32; 2], y: [f32; 2]) -> XyRect {
    Xy::new(x, y)
}

fn edges(start: f32, end: f32) -> [Margin; 2] {
    [Margin::px(start).unwrap(), Margin::px(end).unwrap()]
}

#[test]
fn width_grid_with_zero_track_step_uses_one_column() {
    for (width, spacing) in [(0.0, 0.0), (8.0, -8.0)] {
        let mut tree = LayoutTree::<()>::new();
        let root = tree.root();
        tree.update_node_params(&root, LayoutParams {
            children_layout: ChildrenLayout::Grid {
                columns: MainAxisCellSize::Width(width), main_axis: Axis::X,
                spacing_x: spacing, spacing_y: 0.0, backfill: true, lanes: false
            },
            ..LayoutParams::DEFAULT
        }).unwrap();
        let first = tree.add_node(&root, LayoutParams {
            grid_span: Xy::new(2, 1), ..LayoutParams::DEFAULT
        }).unwrap();
        let second = tree.add_node(&root, LayoutParams::DEFAULT).unwrap();
        tree.solve_layout(Xy::new(100.0, 40.0)).unwrap();
        assert_eq!(tree.layout(&first).unwrap(), rect([0.0, 100.0], [0.0, 20.0]));
        assert_eq!(tree.layout(&second).unwrap(), rect([0.0, 100.0], [20.0, 40.0]));
    }
}

#[test]
fn wrap_reflows_on_resize_and_stretches_cross_fill_to_its_line() {
    let mut tree: LayoutTree = LayoutTree::new();
    let root = tree.root();
    tree.update_node_params(&root, LayoutParams {
        size: Xy::new(Size::Fill, Size::FitContent),
        children_layout: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: 5.0, lines: Some(craft_layout::Lines::new(4.0)) },
        padding: Xy::new([3.0, 7.0], [5.0, 6.0]),
        ..LayoutParams::DEFAULT
    }).unwrap();
    let first = tree.add_node(&root, LayoutParams {
        size: px(30.0, 10.0),
        margin: Xy::new(edges(2.0, 3.0), edges(1.0, 2.0)),
        ..LayoutParams::DEFAULT
    }).unwrap();
    let second = tree.add_node(&root, LayoutParams {
        size: Xy::new(Size::Pixels(40.0), Size::Fill),
        margin: Xy::new(edges(0.0, 0.0), edges(2.0, 3.0)),
        ..LayoutParams::DEFAULT
    }).unwrap();
    let free = tree.add_node(&root, LayoutParams {
        size: px(1000.0, 1000.0),
        position: Xy::new_symm(Pos::Start),
        margin: Xy::new_symm(edges(9.0, 9.0)),
        free_placement: true,
        ..LayoutParams::DEFAULT
    }).unwrap();
    let third = tree.add_node(&root, LayoutParams {
        size: px(30.0, 20.0),
        ..LayoutParams::DEFAULT
    }).unwrap();

    tree.solve_layout(Xy::new(100.0, 200.0)).unwrap();
    assert_eq!(tree.layout(&root).unwrap(), rect([0.0, 100.0], [0.0, 48.0]));
    assert_eq!(tree.layout(&first).unwrap(), rect([5.0, 35.0], [6.0, 16.0]));
    assert_eq!(tree.layout(&second).unwrap(), rect([43.0, 83.0], [7.0, 15.0]));
    assert_eq!(tree.layout(&third).unwrap(), rect([3.0, 33.0], [22.0, 42.0]));
    assert_eq!(tree.layout(&free).unwrap(), rect([3.0, 1003.0], [5.0, 1005.0]));
    assert!(tree.warnings().is_empty());

    assert!(matches!(tree.solve_layout(Xy::new(130.0, 200.0)), Ok(_)));
    assert_eq!(tree.layout(&root).unwrap().y, [0.0, 31.0]);
    assert_eq!(tree.layout(&second).unwrap().y, [7.0, 22.0]);
    assert_eq!(tree.layout(&third).unwrap().x, [88.0, 118.0]);
}

#[test]
fn vertical_wrap_places_an_oversized_item_on_the_first_flipped_line() {
    let mut tree: LayoutTree = LayoutTree::new();
    let root = tree.root();
    tree.update_node_params(&root, LayoutParams {
        size: px(50.0, 25.0),
        children_origin_flipped: Xy::new_symm(true),
        children_layout: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: 1.0, lines: Some(craft_layout::Lines::new(3.0)) },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let first = tree.add_node(&root, LayoutParams { size: px(10.0, 30.0), ..LayoutParams::DEFAULT }).unwrap();
    let second = tree.add_node(&root, LayoutParams { size: px(20.0, 10.0), ..LayoutParams::DEFAULT }).unwrap();
    tree.solve_layout(Xy::new_symm(100.0)).unwrap();
    assert_eq!(tree.layout(&first).unwrap(), rect([40.0, 50.0], [-5.0, 25.0]));
    assert_eq!(tree.layout(&second).unwrap(), rect([17.0, 37.0], [15.0, 25.0]));
}

#[test]
fn weighted_fill_is_distributed_within_each_wrap_line() {
    let mut tree: LayoutTree = LayoutTree::new();
    let root = tree.root();
    tree.update_node_params(&root, LayoutParams {
        size: Xy::new(Size::Fill, Size::FitContent),
        children_layout: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: 2.0, lines: Some(craft_layout::Lines::new(3.0)) },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let proportional = |min, weight| LayoutParams {
        size: Xy::new(Size::Fill, Size::Pixels(10.0)),
        min_size: Xy::new(Some(Size::Pixels(min)), None),
        fill_weight: weight,
        ..LayoutParams::DEFAULT
    };
    let first = tree.add_node(&root, proportional(50.0, 1.0)).unwrap();
    let second = tree.add_node(&root, proportional(0.0, 3.0)).unwrap();
    let third = tree.add_node(&root, proportional(60.0, 1.0)).unwrap();
    tree.solve_layout(Xy::new_symm(100.0)).unwrap();
    assert_eq!(tree.layout(&first).unwrap(), rect([0.0, 50.0], [0.0, 10.0]));
    assert_eq!(tree.layout(&second).unwrap(), rect([52.0, 100.0], [0.0, 10.0]));
    assert_eq!(tree.layout(&third).unwrap(), rect([0.0, 100.0], [13.0, 23.0]));
    assert!(tree.warnings().is_empty());
}

#[test]
fn inserting_into_a_fill_stack_rebuilds_the_enclosing_wraps_main_axis_share() {
    let mut tree: LayoutTree = LayoutTree::new();
    let window = Xy::new_symm(200.0);
    let start = Xy::new_symm(Pos::Start);
    let wrap = tree.add_node(&tree.root(), LayoutParams {
        size: Xy::new(Size::Pixels(180.0), Size::FitContent),
        children_layout: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: 0.0, lines: Some(craft_layout::Lines::new(0.0)) },
        position: start, ..LayoutParams::DEFAULT
    }).unwrap();
    let fill = LayoutParams {
        size: Xy::new(Size::Fill, Size::Pixels(10.0)), position: start, ..LayoutParams::DEFAULT
    };
    let stack = tree.add_node(&wrap, LayoutParams {
        children_layout: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: 0.0, lines: None }, ..fill
    }).unwrap();
    let first = tree.add_node(&stack, fill).unwrap();
    tree.add_node(&stack, fill).unwrap();
    tree.solve_layout(window).unwrap();
    assert_eq!(tree.layout(&first).unwrap(), rect([0.0, 90.0], [0.0, 10.0]));

    let last = tree.add_node(&stack, fill).unwrap();
    assert!(matches!(tree.solve_layout(window), Ok(_)));
    assert_eq!(tree.layout(&stack).unwrap(), rect([0.0, 180.0], [0.0, 10.0]));
    assert_eq!(tree.layout(&first).unwrap(), rect([0.0, 60.0], [0.0, 10.0]));
    assert_eq!(tree.layout(&last).unwrap(), rect([120.0, 180.0], [0.0, 10.0]));
}

#[test]
fn stack_fill_items_follow_incremental_weight_margin_and_pixel_changes() {
    let mut tree: LayoutTree = LayoutTree::new();
    let root = tree.root();
    let mut stack = LayoutParams {
        size: Xy::new(Size::Pixels(110.0), Size::FitContent),
        children_layout: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: 6.0, lines: None },
        padding: Xy::new([2.0, 2.0], [0.0; 2]),
        position: Xy::new_symm(Pos::Start),
        ..LayoutParams::DEFAULT
    };
    let row = tree.add_node(&root, stack).unwrap();
    let mut item = LayoutParams {
        size: Xy::new(Size::Fill, Size::Pixels(6.0)),
        margin: Xy::new(edges(1.0, 3.0), edges(0.0, 0.0)),
        position: Xy::new_symm(Pos::Start),
        ..LayoutParams::DEFAULT
    };
    let first = tree.add_node(&row, item).unwrap();
    tree.add_node(&row, LayoutParams { disabled: true, ..LayoutParams::DEFAULT }).unwrap();
    let second = tree.add_node(&row, LayoutParams {
        size: Xy::new(Size::Fill, Size::Pixels(9.0)), fill_weight: 2.0,
        position: Xy::new_symm(Pos::Start), ..LayoutParams::DEFAULT
    }).unwrap();
    // The fixed descendants also leave room in the incremental solver's work budget.
    for _ in 0..64 {
        tree.add_node(&first, LayoutParams { size: px(2.0, 3.0), ..LayoutParams::DEFAULT }).unwrap();
    }
    let window = Xy::new_symm(250.0);
    tree.solve_layout(window).unwrap();
    assert_eq!(tree.layout(&first).unwrap(), rect([3.0, 35.0], [0.0, 6.0]));
    assert_eq!(tree.layout(&second).unwrap(), rect([44.0, 108.0], [0.0, 9.0]));

    stack.size.x = Size::Pixels(126.0);
    tree.update_node_params(&row, stack).unwrap();
    item.size.y = Size::Pixels(15.0);
    item.margin.x = edges(3.0, 5.0);
    item.fill_weight = 2.0;
    tree.update_node_params(&first, item).unwrap();
    assert!(matches!(tree.solve_layout(window), Ok(_)));
    assert_eq!(tree.layout(&row).unwrap(), rect([0.0, 126.0], [0.0, 15.0]));
    assert_eq!(tree.layout(&first).unwrap(), rect([5.0, 59.0], [0.0, 15.0]));
    assert_eq!(tree.layout(&second).unwrap(), rect([70.0, 124.0], [0.0, 9.0]));
    assert!(tree.warnings().is_empty());
}

#[test]
fn margins_consume_stack_fill_and_grid_cell_space() {
    let mut tree: LayoutTree = LayoutTree::new();
    let root = tree.root();
    let stack = tree.add_node(&root, LayoutParams {
        size: px(100.0, 40.0),
        children_layout: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: 4.0, lines: None },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let first = tree.add_node(&stack, LayoutParams { margin: Xy::new(edges(2.0, 6.0), edges(3.0, 5.0)), ..LayoutParams::DEFAULT }).unwrap();
    let second = tree.add_node(&stack, LayoutParams::DEFAULT).unwrap();
    let grid = tree.add_node(&root, LayoutParams {
        size: px(100.0, 40.0),
        children_layout: ChildrenLayout::Grid {
            columns: MainAxisCellSize::Count(2), spacing_x: 4.0, spacing_y: 0.0, main_axis: Axis::X, backfill: false, lanes: false
        },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let cell = tree.add_node(&grid, LayoutParams { margin: Xy::new(edges(3.0, 5.0), edges(1.0, 2.0)), ..LayoutParams::DEFAULT }).unwrap();
    tree.solve_layout(Xy::new(100.0, 40.0)).unwrap();
    assert_eq!(tree.layout(&first).unwrap(), rect([2.0, 46.0], [3.0, 35.0]));
    assert_eq!(tree.layout(&second).unwrap(), rect([56.0, 100.0], [0.0, 40.0]));
    assert_eq!(tree.layout(&cell).unwrap(), rect([3.0, 43.0], [1.0, 38.0]));
    assert!(tree.warnings().is_empty());
}

#[test]
fn custom_content_receives_inner_dimensions_and_remeasures_incrementally() {
    let mut tree = LayoutTree::<f32>::with_capacity(40).unwrap();
    let root = tree.root();
    for _ in 0..32 {
        tree.add_node(&root, LayoutParams::DEFAULT).unwrap();
    }
    let child = tree.add_node_with_context(&root, LayoutParams {
        size: Xy::new(Size::Pixels(32.0), Size::FitContent),
        padding: Xy::new([1.0; 2], [2.0; 2]),
        max_size: Xy::new(None, Some(Size::Pixels(55.0))),
        content_measure: ContentMeasure::HeightForWidth,
        ..LayoutParams::DEFAULT
    }, 2.0).unwrap();
    let measure = |_, factor: Option<&mut f32>, input: ContentMeasureInput| {
        assert_eq!(input.axis, Axis::Y);
        assert_eq!(input.known_dimensions.y, None);
        assert_eq!(input.max_size.y, Some(51.0));
        Xy::new(0.0, input.known_dimensions.x.unwrap() / *factor.unwrap())
    };

    tree.solve_layout_with_content_measure(Xy::new_symm(100.0), measure).unwrap();
    assert_eq!(tree.layout(&child).unwrap().y, [40.5, 59.5]);
    let mut params = *tree.params(&child).unwrap();
    params.size.x = Size::Pixels(42.0);
    tree.update_node_params(&child, params).unwrap();
    tree.update_node_context(&child, Some(4.0)).unwrap();
    let outcome = tree.solve_layout_with_content_measure(Xy::new_symm(100.0), measure);
    assert!(matches!(outcome, Ok(BatchLayoutStats { computed: 1.., .. })));
    assert_eq!(tree.layout(&child).unwrap().y, [43.0, 57.0]);
}

#[test]
fn custom_content_can_use_a_resolved_height_without_replacing_text_measurement() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    let child = tree.add_node(&root, LayoutParams {
        size: Xy::new(Size::FitContent, Size::Frac(0.5)),
        padding: Xy::new([2.0, 3.0], [4.0, 6.0]),
        content_measure: ContentMeasure::WidthForHeight,
        text: TextContent::Fixed,
        ..LayoutParams::DEFAULT
    }).unwrap();
    tree.solve_layout_with_measurers(
        Xy::new_symm(100.0),
        |_, _, _| Xy::new(30.0, 0.0),
        |_, _, input| {
            assert_eq!(input.axis, Axis::X);
            assert_eq!(input.known_dimensions, Xy::new(None, Some(40.0)));
            Xy::new(20.0, 0.0)
        },
    ).unwrap();
    assert_eq!(tree.layout(&child).unwrap(), rect([32.5, 67.5], [25.0, 75.0]));
}

#[test]
fn pixel_rounding_tiles_nested_fractional_rectangles_and_can_be_disabled() {
    let mut tree: LayoutTree = LayoutTree::new();
    let root = tree.root();
    let row = tree.add_node(&root, LayoutParams {
        size: px(10.0, 3.0),
        children_layout: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: 0.0, lines: None },
        position: Xy::new_symm(Pos::Pixels(0.3)),
        anchor: Xy::new_symm(Anchor::Start),
        ..LayoutParams::DEFAULT
    }).unwrap();
    let children = std::array::from_fn::<_, 3, _>(|_| tree.add_node(&row, LayoutParams::DEFAULT).unwrap());
    tree.set_pixel_scale(Some(PixelScale::new(2.0).unwrap()));
    tree.solve_layout(Xy::new_symm(100.0)).unwrap();
    let [first, second, third] = children.map(|child| tree.layout(&child).unwrap());
    assert_eq!(tree.layout(&row).unwrap().x, [0.5, 10.5]);
    assert_eq!(first.x, [0.5, 3.5]);
    assert_eq!(second.x, [3.5, 7.0]);
    assert_eq!(third.x, [7.0, 10.5]);
    tree.set_pixel_scale(None);
    assert!(matches!(tree.solve_layout(Xy::new_symm(100.0)), Ok(BatchLayoutStats { computed: 0, .. })));
    assert_eq!(tree.layout(&row).unwrap().x, [lu(0.3), lu(10.3)]);
}

#[test]
fn wrap_reuses_measured_lines_for_arrangement_edits() {
    let mut tree: LayoutTree = LayoutTree::new();
    let root = tree.root();
    let flow = |arrange, spacing, line_spacing| LayoutParams {
        size: Xy::new(Size::Fill, Size::FitContent),
        children_layout: ChildrenLayout::Sequence { axis: Axis::X, arrange, spacing, lines: Some(craft_layout::Lines::new(line_spacing)) },
        ..LayoutParams::DEFAULT
    };
    let window = Xy::new_symm(100.0);
    tree.update_node_params(&root, flow(Arrange::Start, 0.0, 0.0)).unwrap();
    let [first, _, last] = std::array::from_fn(|_| {
        tree.add_node(&root, LayoutParams { size: px(45.0, 10.0), ..LayoutParams::DEFAULT }).unwrap()
    });
    tree.solve_layout(window).unwrap();
    // The first frame after the full solve captures the graph. Later
    // arrangement edits reuse the measured lines.
    tree.invalidate();
    tree.solve_layout(window).unwrap();
    tree.update_node_params(&root, flow(Arrange::End, 0.0, 0.0)).unwrap();
    assert!(matches!(tree.solve_layout(window), Ok(BatchLayoutStats { computed: 0, .. })));
    assert_eq!(tree.layout(&first).unwrap(), rect([10.0, 55.0], [0.0, 10.0]));
    assert_eq!(tree.layout(&last).unwrap(), rect([55.0, 100.0], [10.0, 20.0]));

    tree.update_node_params(&root, flow(Arrange::End, 15.0, 0.0)).unwrap();
    assert!(matches!(tree.solve_layout(window), Ok(_)));
    assert_eq!(tree.layout(&last).unwrap().y, [20.0, 30.0]);
    tree.update_node_params(&root, flow(Arrange::End, 15.0, 3.0)).unwrap();
    assert!(matches!(tree.solve_layout(window), Ok(_)));
    assert_eq!(tree.layout(&last).unwrap().y, [26.0, 36.0]);
}

#[test]
fn explicit_invalidation_remeasures_every_leaf_after_content_flow_replay() {
    let mut tree = LayoutTree::<f32>::new();
    let root = tree.root();
    tree.update_node_params(&root, LayoutParams {
        size: Xy::new(Size::Fill, Size::FitContent),
        children_layout: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: 0.0, lines: None },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let text = LayoutParams {
        size: Xy::new(Size::Fill, Size::FitContent),
        text: TextContent::Wrapping,
        ..LayoutParams::DEFAULT
    };
    let edited = tree.add_node_with_context(&root, text, 4.5).unwrap();
    let retained = tree.add_node_with_context(&root, text, 2.75).unwrap();
    let window = Xy::new_symm(40.0);
    let mut calls = 0;
    let mut measure = |_: NodeId, content: Option<&mut f32>, _: Option<f32>| {
        calls += 1;
        Xy::new(0.0, content.copied().unwrap_or(0.0))
    };
    tree.solve_layout_with_measure(window, &mut measure).unwrap();
    tree.update_node_context(&edited, Some(7.0)).unwrap();
    assert!(matches!(tree.solve_layout_with_measure(window, &mut measure), Ok(_)));
    tree.update_node_context(&edited, Some(8.0)).unwrap();
    tree.invalidate();
    assert!(tree.solve_layout_with_measure(window, &mut measure).is_ok());
    assert_eq!(calls, 5);
    assert_eq!(tree.layout(&retained).unwrap().y, [8.0, 10.75]);
}

#[test]
fn ordinary_block_root_replay_matches_a_fresh_reflow() {
    let mut tree = LayoutTree::<f32>::new();
    let root = tree.root();
    tree.update_node_params(&root, LayoutParams {
        children_layout: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: 0.0, lines: None },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let section = LayoutParams {
        size: Xy::new_symm(Size::FitContent),
        max_size: Xy::new(Some(Size::Pixels(55.25)), None),
        margin: Xy::new([Margin::ZERO; 2], edges(5.0, -2.75)),
        children_layout: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: 0.0, lines: None },
        ..LayoutParams::DEFAULT
    };
    let page = tree.add_node(&root, section).unwrap();
    let nested = tree.add_node(&page, section).unwrap();
    let text = LayoutParams {
        size: Xy::new(Size::FitContent, Size::FitContent),
        text: TextContent::Wrapping,
        padding: Xy::new([1.25, 0.5], [0.75, 0.0]),
        margin: Xy::new([Margin::ZERO; 2], edges(-2.0, 4.75)),
        ..LayoutParams::DEFAULT
    };
    let edit = tree.add_node_with_context(&nested, text, 11.0).unwrap();
    tree.add_node(&nested, LayoutParams {
        size: Xy::new(Size::Pixels(-0.0), Size::Pixels(-0.0)),
        margin: Xy::new([Margin::ZERO; 2], edges(2.25, -0.75)),
        ..LayoutParams::DEFAULT
    }).unwrap();
    tree.add_node(&page, section).unwrap();
    tree.add_node_with_context(&page, text, 13.25).unwrap();
    let mut section_with_padding = section;
    section_with_padding.padding.x = [1.25, 2.0];
    let scale = PixelScale::new(1.25).unwrap();
    tree.set_pixel_scale(Some(scale));
    let measure = |_: NodeId, value: Option<&mut f32>, width: Option<f32>| {
        Xy::new(0.0, value.copied().unwrap_or(0.0) + width.unwrap_or(0.0) * 0.125)
    };
    let view = |tree: &LayoutTree<f32>| {
        let mut output = Vec::new();
        let mut next = vec![tree.root()];
        while let Some(node) = next.pop() {
            let rectangle = tree.layout(&node).unwrap();
            output.push([rectangle.x.map(f32::to_bits), rectangle.y.map(f32::to_bits)]);
            let mut children: Vec<_> = tree.children(&node).unwrap().map(NodeId::from).collect();
            children.reverse();
            next.extend(children);
        }
        output
    };
    tree.solve_layout_with_measure(Xy::new(72.0, 96.0), measure).unwrap();
    for (i, width) in [75.75, 41.125, 41.125, 81.25, 23.75].into_iter().enumerate() {
        tree.update_node_context(&edit, Some(5.75 + i as f32)).unwrap();
        if i == 2 { tree.update_node_params(&page, section_with_padding).unwrap(); }
        let window = Xy::new(width, 96.0 + i as f32);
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
            size: Xy::new(Size::Pixels(100.0), Size::Pixels(30.0)),
            children_layout: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: 0.0, lines: Some(craft_layout::Lines::new(0.0)) },
            children_origin_flipped: Xy::new(flipped, false),
            ..LayoutParams::DEFAULT
        }).unwrap();
        // Four 40-wide items: two per 100-wide line, on three lines' worth
        // of height in a 30-high box, so the content overflows downward.
        let items: Vec<_> = (0..5).map(|_| tree.add_node(&root, LayoutParams { size: Xy::new(Size::Pixels(40.0), Size::Pixels(20.0)), ..LayoutParams::DEFAULT }).unwrap()).collect();
        tree.solve_layout(Xy::new(200.0, 200.0)).unwrap();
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
fn wrap_items(width: f32, arrange: Arrange, lines: Lines, items: &[(f32, f32)]) -> Vec<XyRect> {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    tree.update_node_params(&root, LayoutParams {
        size: Xy::new(Size::Pixels(width), Size::FitContent),
        position: Xy::new_symm(Pos::Start),
        anchor: Xy::new_symm(Anchor::Start),
        children_layout: ChildrenLayout::Sequence { axis: Axis::X, arrange, spacing: 0.0, lines: Some(lines) },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let nodes: Vec<_> = items.iter().map(|&(w, h)| tree.add_node(&root, LayoutParams { size: px(w, h), ..LayoutParams::DEFAULT }).unwrap()).collect();
    tree.solve_layout(Xy::new(400.0, 400.0)).unwrap();
    let rects: Vec<XyRect> = nodes.iter().map(|n| tree.layout(n).unwrap()).collect();
    for ordered in [false, true] {
        let mut fresh = tree.clone();
        fresh.set_ordered_frames(ordered).unwrap();
        fresh.invalidate();
        fresh.solve_layout(Xy::new(400.0, 400.0)).unwrap();
        let root = fresh.root();
        let again: Vec<XyRect> = fresh.children(&root).unwrap().map(NodeId::from).map(|n| fresh.layout(&n).unwrap()).collect();
        assert_eq!(again, rects, "a fresh solve agrees (ordered frames {ordered})");
    }
    rects
}

fn rows(rects: &[XyRect]) -> Vec<usize> {
    let mut tops: Vec<f32> = rects.iter().map(|r| r.y[0]).collect();
    tops.dedup();
    tops.iter().map(|top| rects.iter().filter(|r| r.y[0] == *top).count()).collect()
}

#[test]
fn balanced_wrap_lines_are_of_similar_length() {
    let balanced = Lines { balance: true, ..Lines::new(0.0) };
    let four = [(30.0, 10.0); 4];
    assert_eq!(rows(&wrap_items(100.0, Arrange::Start, Lines::new(0.0), &four)), [3, 1], "greedy: three, then one");
    assert_eq!(rows(&wrap_items(100.0, Arrange::Start, balanced, &four)), [2, 2], "balanced: two and two");
    // Unequal items: greedy fills the first line; balanced evens them out
    // with as many lines.
    let mixed = [(50.0, 10.0), (20.0, 10.0), (20.0, 10.0), (30.0, 10.0), (20.0, 10.0)];
    assert_eq!(rows(&wrap_items(100.0, Arrange::Start, Lines::new(0.0), &mixed)), [3, 2], "greedy: lines of 90 and 50");
    let even = wrap_items(100.0, Arrange::Start, balanced, &mixed);
    assert_eq!(rows(&even), [2, 3], "balanced: lines of 70 and 70");
    assert_eq!((even[1].x[1], even[4].x[1]), (70.0, 70.0));
    // One line, or one item per line, stays as it is.
    assert_eq!(rows(&wrap_items(200.0, Arrange::Start, balanced, &four)), [4]);
    assert_eq!(rows(&wrap_items(40.0, Arrange::Start, balanced, &four)), [1, 1, 1, 1]);
    // Balancing makes as many lines, none wider than greedy's widest (which
    // can pass the wrap only by an item wider than it).
    let right = |rects: &[XyRect]| rects.iter().fold(0.0f32, |m, r| m.max(r.x[1]));
    for width in [45.0, 61.0, 90.0, 119.0, 150.0] {
        let greedy = wrap_items(width, Arrange::Start, Lines::new(0.0), &mixed);
        let even = wrap_items(width, Arrange::Start, balanced, &mixed);
        assert_eq!(rows(&even).len(), rows(&greedy).len(), "{width}: as many lines");
        assert!(right(&even) <= right(&greedy) + 0.001, "{width}: no wider than greedy");
    }
}

#[test]
fn a_wraps_last_line_takes_its_own_arrangement() {
    let five = [(30.0, 10.0); 5];
    let x0 = |rects: &[XyRect], i: usize| rects[i].x[0];
    // Centered lines: three, then two centered too.
    let same = wrap_items(100.0, Arrange::Center, Lines::new(0.0), &five);
    assert_eq!((x0(&same, 0), x0(&same, 3)), (5.0, 20.0));
    for (last_line, expected) in [(LastLine::Start, 0.0), (LastLine::Center, 20.0), (LastLine::End, 40.0)] {
        let rects = wrap_items(100.0, Arrange::Center, Lines { last_line, ..Lines::new(0.0) }, &five);
        assert_eq!(x0(&rects, 0), 5.0, "{last_line:?}: the first line keeps the wrap's arrangement");
        assert_eq!(x0(&rects, 3), expected, "{last_line:?}: the last line");
    }
    // A single line is not a last line among others.
    let one = wrap_items(100.0, Arrange::Center, Lines { last_line: LastLine::Start, ..Lines::new(0.0) }, &five[..2]);
    assert_eq!(x0(&one, 0), 20.0);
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
            ids.push(tree.add_node(&root, LayoutParams { size: px(30.0, 10.0), ..LayoutParams::DEFAULT }).unwrap().into());
        }
        (tree, ids)
    }
    fn wrap_params(lines: Lines, arrange: Arrange) -> LayoutParams {
        LayoutParams {
            size: Xy::new(Size::Pixels(100.0), Size::FitContent),
            children_layout: ChildrenLayout::Sequence { axis: Axis::X, arrange, spacing: 0.0, lines: Some(lines) },
            ..LayoutParams::DEFAULT
        }
    }
    fn bits(tree: &LayoutTree, ids: &[NodeId]) -> Vec<[[u32; 2]; 2]> {
        ids.iter().map(|id| { let r = tree.layout(id).unwrap(); [r.x.map(f32::to_bits), r.y.map(f32::to_bits)] }).collect()
    }
    let window = Xy::new(200.0, 200.0);
    let balanced = Lines { balance: true, ..Lines::new(0.0) };
    for (from, to, arrange) in [
        (Lines::new(0.0), balanced, Arrange::Start),
        (balanced, Lines::new(0.0), Arrange::Start),
        (Lines::new(0.0), Lines { last_line: LastLine::Center, ..Lines::new(0.0) }, Arrange::End),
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
    let (mut tree, ids) = build(Lines::new(0.0), Arrange::Start);
    tree.solve_layout(window).unwrap();
    assert_eq!(tree.layout(&ids[3]).unwrap().y, [0.0, 10.0]);
    tree.update_node_params(&ids[0], wrap_params(balanced, Arrange::Start)).unwrap();
    tree.solve_layout(window).unwrap();
    assert_eq!(tree.layout(&ids[3]).unwrap().y, [10.0, 20.0]);
}
