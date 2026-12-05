use craft_layout::*;

#[derive(Clone)]
struct Adapter<const N: usize = 4> {
    root: usize,
    parent: [Option<usize>; N],
    first: [Option<usize>; N],
    next: [Option<usize>; N],
    params: [LayoutParams; N],
    data: [NodeLayoutData; N],
    layout: LayoutData<usize>,
    output: [Option<(XyRect, XyRect)>; N],
    measurements: usize,
    writes: [usize; N],
    write_order: Vec<usize>,
    retained: bool,
}

impl Default for Adapter {
    fn default() -> Self {
        Self {
            root: 0,
            parent: [None, Some(0), Some(1), None],
            first: [Some(1), Some(2), None, None],
            next: [None; 4],
            params: [LayoutParams::DEFAULT; 4],
            data: [NodeLayoutData::new(); 4],
            layout: LayoutData::new(),
            output: [None; 4],
            measurements: 0,
            writes: [0; 4],
            write_order: Vec::new(),
            retained: false,
        }
    }
}

impl<const N: usize> TreeAdapter for Adapter<N> {
    type NodeId = usize;

    fn root(&self) -> usize { self.root }
    fn parent(&self, node: usize) -> Option<usize> { self.parent[node] }
    fn first_child(&self, node: usize) -> Option<usize> { self.first[node] }
    fn next_sibling(&self, node: usize) -> Option<usize> { self.next[node] }
    fn node_layout_params(&self, node: usize) -> &LayoutParams { &self.params[node] }
    fn node_layout_data(&self, node: usize) -> &NodeLayoutData { &self.data[node] }
    fn node_layout_data_mut(&mut self, node: usize) -> &mut NodeLayoutData { &mut self.data[node] }
    fn layout_data(&mut self) -> &mut LayoutData<usize> { &mut self.layout }

    fn measure_content(&mut self, node: usize, input: ContentMeasureInput) -> Xy<Lu> {
        self.measurements += 1;
        assert_eq!(node, 2);
        assert_eq!(input.axis, Axis::Y);
        assert_eq!(input.known_dimensions.x, Some(Lu::from_px(10.25)));
        Xy::new(Lu::ZERO, Lu::from_px(2.4))
    }

    fn write_output_rect(&mut self, node: usize, absolute: XyRect, local: XyRect) {
        self.output[node] = Some((absolute, local));
        self.writes[node] += 1;
        self.write_order.push(node);
    }

    fn retains_output_rects(&self) -> bool { self.retained }
}

#[test]
fn rounded_stack_and_grid_keep_preorder_and_parent_local_bits() {
    const BRANCH_CHILD: usize = 23;
    const N: usize = BRANCH_CHILD + 1;
    let mut tree = Adapter::<N> {
        root: 0,
        parent: std::array::from_fn(|node| match node { 0 => None, BRANCH_CHILD => Some(17), _ => Some(0) }),
        first: std::array::from_fn(|node| match node { 0 => Some(1), 17 => Some(BRANCH_CHILD), _ => None }),
        next: std::array::from_fn(|node| (1..BRANCH_CHILD - 1).contains(&node).then_some(node + 1)),
        params: [LayoutParams::DEFAULT; N],
        data: [NodeLayoutData::new(); N],
        layout: LayoutData::new(),
        output: [None; N],
        measurements: 0,
        writes: [0; N],
        write_order: Vec::new(),
        retained: false,
    };
    tree.params[0].rules.padding = Xy::new([Lu::from_px(0.2), Lu::ZERO], [Lu::from_px(0.125), Lu::ZERO]);
    for (node, params) in tree.params.iter_mut().enumerate().skip(1) {
        params.rules.size = Xy::new(Size::Pixels(Lu::from_px(2.4) + Lu::px(node as i32) * Lu::from_px(0.025)), Size::Pixels(Lu::from_px(3.25)));
        params.item.position = Xy::new_symm(Pos::Start);
    }
    tree.params[4].node.disabled = true;
    tree.params[6].item.grid_span = Xy::new(3, 2);
    tree.params[12].item.free_placement = true;
    tree.params[17].layout.arrangement = ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None };
    tree.params[17].rules.padding.x[0] = Lu::from_px(0.225);
    let window = Xy::new(Lu::px(120), Lu::px(10));
    let scale = 1.25_f64;
    let expected_order: Vec<_> = (0..BRANCH_CHILD).filter(|&node| node != 4)
        .flat_map(|node| [Some(node), (node == 17).then_some(BRANCH_CHILD)].into_iter().flatten())
        .collect();
    // Each edge at its nearest device pixel (ties away from zero), and back
    // to the nearest unit.
    let snap = |edge: Lu| Lu::from_px((edge.to_px() * scale).round() / scale);
    let bits = |rect: XyRect| Xy::new(rect.x.map(Lu::units), rect.y.map(Lu::units));
    for mode in [
        ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: Lu::from_px(0.05), lines: None },
        ChildrenLayout::Grid { columns: MainAxisCellSize::Count(7), main_axis: Axis::X, spacing_x: Lu::from_px(0.05), spacing_y: Lu::from_px(0.15), backfill: false, lanes: false },
    ] {
        tree.params[0].layout.arrangement = mode;
        let (mut raw_tree, mut rounded) = (tree.clone(), tree.clone());
        raw_tree.solve_layout(window);
        rounded.layout.set_pixel_scale(Some(PixelScale::new(Factor::from_f64(scale)).unwrap()));
        rounded.solve_layout(window);
        assert_eq!(raw_tree.write_order, expected_order);
        assert_eq!(rounded.write_order, expected_order);
        assert!(rounded.output[4].is_none());
        let general_grid = matches!(mode, ChildrenLayout::Grid { .. }).then(|| {
            let mut general = tree.clone();
            for params in &mut general.params[1..] {
                // An explicit zero margin, through the general position resolver.
                params.item.margin.x[1] = Margin::px(Lu::ZERO).unwrap();
            }
            general.layout.set_pixel_scale(Some(PixelScale::new(Factor::from_f64(scale)).unwrap()));
            general.solve_layout(window);
            assert_eq!(general.write_order, expected_order);
            general
        });
        for &node in &expected_order {
            let raw = raw_tree.output[node].unwrap().0;
            let absolute = Xy::new(raw.x.map(snap), raw.y.map(snap));
            let origin = tree.parent[node].map_or(Xy::new_symm(Lu::ZERO), |parent| {
                let raw = raw_tree.output[parent].unwrap().0;
                Xy::new(snap(raw.x[0]), snap(raw.y[0]))
            });
            let local = Xy::new(absolute.x.map(|x| x - origin.x), absolute.y.map(|y| y - origin.y));
            let (actual_absolute, actual_local) = rounded.output[node].unwrap();
            assert_eq!(bits(actual_absolute), bits(absolute), "{mode:?} absolute for node {node}");
            assert_eq!(bits(actual_local), bits(local), "{mode:?} local for node {node}");
            if let Some(general) = &general_grid {
                let (general_absolute, general_local) = general.output[node].unwrap();
                assert_eq!(bits(actual_absolute), bits(general_absolute));
                assert_eq!(bits(actual_local), bits(general_local));
            }
        }
    }
}

#[test]
fn measurement_requests_and_results_preserve_length_words() {
    use craft_layout::measurement::{Axis as MeasurementAxis, Request, SizeBits};

    // A length's word is its units' two's-complement bits.
    let word = |length: Lu| length.units() as u64;
    let negative = Lu::from_px(-1.25);
    let infinite = Lu::INFINITY;
    let (negative_word, infinite_word) = (word(negative), word(infinite));
    assert!(matches!(Request::text_height(None), Request::TextHeight { wrap_width: None }));
    assert!(matches!(Request::text_height(Some(negative)),
        Request::TextHeight { wrap_width: Some(w) } if w == negative_word));
    assert!(matches!(Request::text_height(Some(infinite)),
        Request::TextHeight { wrap_width: Some(w) } if w == infinite_word));

    let horizontal = Request::from(ContentMeasureInput {
        axis: Axis::X,
        known_dimensions: Xy::new(None, Some(negative)),
        max_size: Xy::new(Some(infinite), Some(Lu::ZERO)),
    });
    assert!(matches!(horizontal, Request::Content {
        axis: MeasurementAxis::X,
        known_dimensions: [None, Some(k)],
        max_size: [Some(m), Some(0)],
    } if k == negative_word && m == infinite_word));

    let vertical = Request::from(ContentMeasureInput {
        axis: Axis::Y,
        known_dimensions: Xy::new(Some(infinite), None),
        max_size: Xy::new(None, Some(negative)),
    });
    assert!(matches!(vertical, Request::Content {
        axis: MeasurementAxis::Y,
        known_dimensions: [Some(k), None],
        max_size: [None, Some(m)],
    } if k == infinite_word && m == negative_word));

    let size = SizeBits { x: infinite_word, y: negative_word }.to_size();
    assert_eq!(size, Xy::new(infinite, negative));
}

#[test]
fn a_retained_width_grid_supplies_a_nonzero_cell_to_a_rebuilt_subtree() {
    let window = Xy::new(Lu::px(60), Lu::px(80));
    let mut tree = Adapter {
        retained: true,
        parent: [None, Some(0), Some(0), None],
        first: [Some(1), None, None, None],
        next: [None, Some(2), None, None],
        ..Adapter::default()
    };
    tree.params[0] = LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(60)), Size::Pixels(Lu::px(80))), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams {
            arrangement: ChildrenLayout::Grid {
                columns: MainAxisCellSize::Width(Lu::px(30)), main_axis: Axis::X,
                spacing_x: Lu::ZERO, spacing_y: Lu::ZERO, backfill: true, lanes: false
            },
            ..LayoutParams::DEFAULT.layout
        },
        ..LayoutParams::DEFAULT
    };
    tree.params[2] = LayoutParams {
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None }, ..LayoutParams::DEFAULT.layout },
        ..LayoutParams::DEFAULT
    };
    tree.solve_layout(window);
    let writes = tree.writes;
    tree.first[2] = Some(3);
    tree.parent[3] = Some(2);
    tree.register_child_attached(3).unwrap();
    assert!(matches!(tree.solve_layout_incremental(window), Ok(_)));

    // The grid and first cell were skipped. The far cell's container and its
    // new child must receive the same absolute and parent-local coordinates.
    assert_eq!(tree.writes[0], writes[0]);
    assert_eq!(tree.writes[1], writes[1]);
    // The far cell's container keeps its rectangle, so a retaining adapter
    // needs no write for it.
    assert_eq!(tree.writes[2], writes[2]);
    assert_eq!(tree.writes[3], 1);
    assert_eq!(tree.output[2].unwrap().0.x, [Lu::px(30), Lu::px(60)]);
    assert_eq!(tree.output[3].unwrap().0.x, [Lu::px(30), Lu::px(60)]);
    assert_eq!(tree.output[3].unwrap().1.x, [Lu::ZERO, Lu::px(30)]);
    let mut fresh = Adapter {
        parent: tree.parent, first: tree.first, next: tree.next, params: tree.params,
        ..Adapter::default()
    };
    fresh.solve_layout(window);
    let bits = |r: XyRect| (r.x.map(Lu::units), r.y.map(Lu::units));
    assert_eq!(
        tree.output.map(|entry| entry.map(|(absolute, local)| (bits(absolute), bits(local)))),
        fresh.output.map(|entry| entry.map(|(absolute, local)| (bits(absolute), bits(local)))),
    );
}

#[test]
fn grid_replay_keeps_the_clean_spanned_cell_and_publishes_the_edited_subtree() {
    let viewport = Xy::new(Lu::from_px(94.25), Lu::from_px(82.5));
    let scale = PixelScale::new(Factor::from_f64(1.25)).unwrap();
    let bits = |rect: XyRect| (rect.x.map(Lu::units), rect.y.map(Lu::units));
    for retained in [false, true] {
        let mut tree = Adapter {
            retained,
            parent: [None, Some(0), Some(0), None],
            first: [Some(1), None, None, None],
            next: [None, Some(2), None, None],
            ..Adapter::default()
        };
        tree.params[0] = LayoutParams {
            rules: BoxRules { size: Xy::new(Size::Pixels(Lu::from_px(94.25)), Size::Pixels(Lu::from_px(82.5))), ..LayoutParams::DEFAULT.rules },
            layout: ChildrenParams {
                arrangement: ChildrenLayout::Grid {
                    columns: MainAxisCellSize::Width(Lu::px(30)), main_axis: Axis::X,
                    spacing_x: Lu::from_px(1.25), spacing_y: Lu::from_px(2.25), backfill: true, lanes: false
                },
                ..LayoutParams::DEFAULT.layout
            },
            ..LayoutParams::DEFAULT
        };
        tree.params[1] = LayoutParams {
            rules: BoxRules { size: Xy::new(Size::Pixels(Lu::from_px(49.5)), Size::Pixels(Lu::from_px(17.75))), ..LayoutParams::DEFAULT.rules },
            item: ItemParams { grid_span: Xy::new(2, 1), position: Xy::new(Pos::Frac(Factor::from_f64(0.375)), Pos::End), margin: Xy::new([Margin::px(Lu::from_px(1.25)).unwrap(), Margin::ZERO], [Margin::ZERO; 2]), ..LayoutParams::DEFAULT.item },
            ..LayoutParams::DEFAULT
        };
        tree.params[2] = LayoutParams {
            rules: BoxRules { padding: Xy::new([Lu::from_px(1.75), Lu::from_px(1.25)], [Lu::from_px(2.5), Lu::px(2)]), ..LayoutParams::DEFAULT.rules },
            layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Center, spacing: Lu::from_px(1.25), lines: None }, ..LayoutParams::DEFAULT.layout },
            item: ItemParams { grid_span: Xy::new(1, 2), ..LayoutParams::DEFAULT.item },
            ..LayoutParams::DEFAULT
        };
        tree.params[3].rules.size = Xy::new(Size::Pixels(Lu::from_px(11.5)), Size::Pixels(Lu::from_px(12.25)));
        tree.layout.set_pixel_scale(Some(scale));
        tree.solve_layout(viewport);
        let clean_output = tree.output[1].map(|(absolute, local)| (bits(absolute), bits(local)));
        tree.write_order.clear();

        tree.first[2] = Some(3);
        tree.parent[3] = Some(2);
        tree.register_child_attached(3).unwrap();
        assert!(matches!(tree.solve_layout_incremental(viewport), Ok(_)));
        // A retaining adapter receives only the new node: its container
        // keeps its rectangle.
        let expected_order: &[usize] = if retained { &[3] } else { &[0, 1, 2, 3] };
        assert_eq!(tree.write_order, expected_order);
        assert_eq!(tree.output[1].map(|(absolute, local)| (bits(absolute), bits(local))), clean_output);
        assert!(tree.output[2].unwrap().0.x[0] > Lu::ZERO);

        let mut fresh = Adapter {
            parent: tree.parent, first: tree.first, next: tree.next, params: tree.params,
            ..Adapter::default()
        };
        fresh.layout.set_pixel_scale(Some(scale));
        fresh.solve_layout(viewport);
        assert_eq!(
            tree.output.map(|entry| entry.map(|(absolute, local)| (bits(absolute), bits(local)))),
            fresh.output.map(|entry| entry.map(|(absolute, local)| (bits(absolute), bits(local)))),
        );
    }
}

#[test]
fn a_retained_fractional_parent_supplies_its_size_to_a_rebuilt_subtree() {
    let window = Xy::new(Lu::from_px(80.5), Lu::from_px(64.5));
    let mut tree = Adapter { retained: true, ..Adapter::default() };
    tree.params[1] = LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Frac(Factor::HALF), Size::Frac(Factor::from_f64(0.25))), ..LayoutParams::DEFAULT.rules },
        item: ItemParams { position: Xy::new_symm(Pos::Pixels(Lu::from_px(0.375))), anchor: Xy::new_symm(Anchor::Start), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    };
    tree.params[2] = LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None }, ..LayoutParams::DEFAULT.layout },
        ..LayoutParams::DEFAULT
    };
    tree.layout.set_pixel_scale(Some(PixelScale::new(Factor::whole(2)).unwrap()));
    tree.solve_layout(window);
    let writes = tree.writes;

    tree.first[2] = Some(3);
    tree.parent[3] = Some(2);
    tree.params[3].rules.size = Xy::new(Size::Fill, Size::Pixels(Lu::from_px(7.75)));
    tree.register_child_attached(3).unwrap();
    assert!(matches!(tree.solve_layout_incremental(window), Ok(_)));
    assert_eq!(tree.writes, [writes[0], writes[1], writes[2] + 1, 1]);

    let mut fresh = Adapter {
        parent: tree.parent, first: tree.first, params: tree.params,
        ..Adapter::default()
    };
    fresh.layout.set_pixel_scale(Some(PixelScale::new(Factor::whole(2)).unwrap()));
    fresh.solve_layout(window);
    let bits = |r: XyRect| (r.x.map(Lu::units), r.y.map(Lu::units));
    assert_eq!(
        tree.output.map(|entry| entry.map(|(absolute, local)| (bits(absolute), bits(local)))),
        fresh.output.map(|entry| entry.map(|(absolute, local)| (bits(absolute), bits(local)))),
    );
}

#[test]
fn partial_placement_rejects_ineligible_nodes_before_writing() {
    let mut tree = Adapter::default();
    tree.params[0].layout.arrangement = ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::ONE, lines: None };
    tree.solve_layout(Xy::new_symm(Lu::px(100)));
    let rect = Xy::new([Lu::px(4), Lu::px(84)], [Lu::px(7), Lu::px(87)]);
    let output = tree.output;
    let writes = tree.writes;
    tree.write_order.clear();

    assert_eq!(tree.place_free_placed_subtree(0, rect), Err(FreePlacementError::Root));
    assert_eq!(tree.place_free_placed_subtree(1, rect), Err(FreePlacementError::InFlow));
    assert_eq!(tree.place_free_placed_subtree(3, rect), Err(FreePlacementError::Detached));
    tree.params[2].node.disabled = true;
    assert_eq!(tree.place_free_placed_subtree(2, rect), Err(FreePlacementError::Disabled));
    tree.params[2].node.disabled = false;
    tree.params[0].node.disabled = true;
    assert_eq!(tree.place_free_placed_subtree(2, rect), Err(FreePlacementError::Disabled));
    tree.params[0].node.disabled = false;
    tree.parent[2] = Some(3);
    tree.first[3] = Some(2);
    tree.first[1] = None;
    assert_eq!(tree.place_free_placed_subtree(2, rect), Err(FreePlacementError::Detached));
    assert_eq!(tree.output, output);
    assert_eq!(tree.writes, writes);
    assert!(tree.write_order.is_empty());
}

#[test]
fn partial_placement_requires_solved_sizes_throughout_the_visible_subtree() {
    let mut tree = Adapter::default();
    let rect = Xy::new_symm([Lu::px(10), Lu::px(50)]);
    assert_eq!(tree.place_free_placed_subtree(1, rect), Err(FreePlacementError::Unsolved));
    assert!(tree.write_order.is_empty());

    tree.solve_layout(Xy::new_symm(Lu::px(100)));
    tree.write_order.clear();
    let output = tree.output;
    tree.parent[3] = Some(2);
    tree.first[2] = Some(3);
    assert_eq!(tree.place_free_placed_subtree(1, rect), Err(FreePlacementError::Unsolved));
    assert_eq!(tree.output, output);
    assert!(tree.write_order.is_empty());

    tree.params[2].node.disabled = true;
    assert_eq!(tree.place_free_placed_subtree(1, rect), Ok(()));
    assert_eq!(tree.write_order, [1]);
    tree.params[2].node.disabled = false;
    tree.solve_layout(Xy::new_symm(Lu::px(100)));
    tree.write_order.clear();
    assert_eq!(tree.place_free_placed_subtree(1, rect), Ok(()));
    assert_eq!(tree.write_order, [1, 2, 3]);
}

#[test]
fn partial_placement_rejects_a_new_wrap_bound_until_it_is_solved() {
    let mut tree = Adapter::default();
    tree.params[1].layout.arrangement = ChildrenLayout::Sequence {
        axis: Axis::X,
        arrange: Arrange::Start,
        spacing: Lu::ZERO,
        lines: Some(craft_layout::Lines::new(Lu::ZERO)),
    };
    let window = Xy::new_symm(Lu::px(100));
    let rect = Xy::new_symm([Lu::px(10), Lu::px(50)]);
    tree.solve_layout(window);
    tree.write_order.clear();

    let old = tree.params[2];
    tree.params[2].rules.min.y = Some(Size::Pixels(Lu::px(20)));
    tree.register_node_change(2, &old);

    assert_eq!(tree.place_free_placed_subtree(1, rect), Err(FreePlacementError::Unsolved));
    assert!(tree.write_order.is_empty());

    tree.solve_layout(window);
    tree.write_order.clear();
    assert_eq!(tree.place_free_placed_subtree(1, rect), Ok(()));
    assert_eq!(tree.write_order, [1, 2]);
}

#[test]
fn partial_placement_writes_an_explicitly_free_child_and_its_descendants() {
    let mut tree = Adapter::default();
    tree.params[0].layout.arrangement = ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None };
    tree.params[1].item.free_placement = true;
    for params in &mut tree.params[1..=2] {
        params.rules.size = Xy::new_symm(Size::Pixels(Lu::px(5)));
        params.item.position = Xy::new_symm(Pos::Start);
    }
    tree.solve_layout(Xy::new_symm(Lu::px(100)));
    tree.write_order.clear();
    assert_eq!(tree.place_free_placed_subtree(1, Xy::new([Lu::px(4), Lu::px(84)], [Lu::px(7), Lu::px(87)])), Ok(()));
    assert_eq!(tree.write_order, [1, 2]);
    assert_eq!(tree.output[2], Some((Xy::new([Lu::px(4), Lu::px(9)], [Lu::px(7), Lu::px(12)]), Xy::new_symm([Lu::ZERO, Lu::px(5)]))));
}

#[test]
fn rounded_local_coordinates_share_the_absolute_edges() {
    let mut tree = Adapter::default();
    tree.params[1] = LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Pixels(Lu::from_px(10.25)), Size::Pixels(Lu::px(5))), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None }, ..LayoutParams::DEFAULT.layout },
        item: ItemParams { position: Xy::new_symm(Pos::Pixels(Lu::from_px(0.3))), anchor: Xy::new_symm(Anchor::Start), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    };
    tree.params[2] = LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), ..LayoutParams::DEFAULT.rules },
        measure: Measure { custom: ContentMeasure::HeightForWidth, ..LayoutParams::DEFAULT.measure },
        ..LayoutParams::DEFAULT
    };
    tree.layout.set_pixel_scale(Some(PixelScale::new(Factor::whole(2)).unwrap()));
    tree.solve_layout(Xy::new_symm(Lu::px(100)));
    assert_eq!(
        tree.output[2],
        Some((Xy::new([Lu::HALF, Lu::from_px(10.5)], [Lu::HALF, Lu::from_px(2.5)]), Xy::new([Lu::ZERO, Lu::px(10)], [Lu::ZERO, Lu::px(2)]))),
    );

    tree.place_free_placed_subtree(1, Xy::new([Lu::from_px(0.4), Lu::from_px(100.4)], [Lu::from_px(-0.1), Lu::from_px(99.9)])).unwrap();
    assert_eq!(
        tree.output[2],
        Some((Xy::new([Lu::HALF, Lu::px(11)], [Lu::ZERO, Lu::from_px(2.5)]), Xy::new([Lu::ZERO, Lu::from_px(10.5)], [Lu::ZERO, Lu::from_px(2.5)]))),
    );
}

#[test]
fn incremental_layout_restores_a_manually_placed_free_subtree() {
    let window = Xy::new_symm(Lu::px(100));
    let mut tree = Adapter::<5> {
        root: 0,
        parent: [None, Some(0), Some(1), Some(0), None],
        first: [Some(1), Some(2), None, None, None],
        next: [None, Some(3), None, None, None],
        params: [LayoutParams::DEFAULT; 5],
        data: [NodeLayoutData::new(); 5],
        layout: LayoutData::new(),
        output: [None; 5],
        measurements: 0,
        writes: [0; 5],
        write_order: Vec::new(),
        retained: true,
    };
    tree.params[1].rules.size = Xy::new_symm(Size::Pixels(Lu::px(20)));
    tree.params[2].rules.size = Xy::new_symm(Size::Pixels(Lu::px(5)));
    tree.params[2].item.position = Xy::new_symm(Pos::Start);
    tree.params[3].rules.size = Xy::new_symm(Size::Pixels(Lu::px(30)));
    tree.params[4].rules.size = Xy::new_symm(Size::Pixels(Lu::px(10)));
    tree.solve_layout(window);
    let alternate_parent = Xy::new([Lu::px(8), Lu::px(108)], [Lu::px(16), Lu::px(116)]);
    tree.place_free_placed_subtree(2, alternate_parent).unwrap();
    let manually_placed = tree.output[2];

    tree.first[3] = Some(4);
    tree.parent[4] = Some(3);
    tree.register_child_attached(4).unwrap();

    let mut fresh = Adapter::<5> {
        data: [NodeLayoutData::new(); 5],
        layout: LayoutData::new(),
        output: [None; 5],
        ..tree.clone()
    };
    fresh.solve_layout(window);
    assert_ne!(manually_placed, fresh.output[2]);
    let outcome = tree.solve_layout_incremental(window);
    assert!(matches!(outcome, Ok(_)), "{outcome:?}");
    let bits = |rect: XyRect| [rect.x.map(Lu::units), rect.y.map(Lu::units)];
    let view = |tree: &Adapter<5>| tree.output.map(|row| row.map(|(absolute, local)| (bits(absolute), bits(local))));
    assert_eq!(view(&tree), view(&fresh));
}

#[test]
fn adjacent_ratio_edits_match_full_layout_for_registered_and_unlocalized_changes() {
    // A zero ratio is an unbounded height (the maximum); one unit below
    // zero is an unbounded negative one (the minimum).
    let below = Factor::from_units(-1);
    let window = Xy::new_symm(Lu::px(100));
    for localized in [true, false] {
        let mut tree = Adapter { retained: true, ..Adapter::default() };
        tree.first[1] = None;
        tree.parent[2] = Some(0);
        tree.next[1] = Some(2);
        for (id, ratio) in [(1, Factor::ZERO), (2, below)] {
            tree.params[id] = LayoutParams {
                rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(10)), Size::AspectRatio(ratio)), min: Xy::new(None, Some(Size::Pixels(Lu::ONE))), max: Xy::new(None, Some(Size::Pixels(Lu::px(20)))), ..LayoutParams::DEFAULT.rules },
                item: ItemParams { position: Xy::new_symm(Pos::Start), ..LayoutParams::DEFAULT.item },
                ..LayoutParams::DEFAULT
            };
        }
        tree.solve_layout(window);
        assert_eq!(tree.output[1].unwrap().0.y, [Lu::ZERO, Lu::px(20)]);
        assert_eq!(tree.output[2].unwrap().0.y, [Lu::ZERO, Lu::ONE]);

        // Adjacent declarations, one unit apart, swap.
        for (id, ratio) in [(1, below), (2, Factor::ZERO)] {
            let old = tree.params[id];
            tree.params[id].rules.size.y = Size::AspectRatio(ratio);
            if localized { tree.register_node_change(id, &old); }
        }
        if !localized { tree.register_structural_change(); }
        tree.solve_layout_incremental(window).unwrap();
        let incremental = tree.output;
        tree.solve_layout(window);
        assert_eq!(incremental, tree.output);
        assert_eq!(incremental[1].unwrap().0.y, [Lu::ZERO, Lu::ONE]);
        assert_eq!(incremental[2].unwrap().0.y, [Lu::ZERO, Lu::px(20)]);
    }
}

#[test]
fn a_zero_width_viewport_change_reaches_the_root() {
    let mut tree = Adapter { retained: true, ..Adapter::default() };
    tree.solve_layout(Xy::new(Lu::ZERO, Lu::px(10)));
    let window = Xy::new(Lu::ZERO, Lu::px(10));
    tree.solve_layout_incremental(window).unwrap();
    let incremental = tree.output[0].unwrap().0.x.map(Lu::units);
    tree.solve_layout(window);
    assert_eq!(incremental, tree.output[0].unwrap().0.x.map(Lu::units));
    // Layout units have one zero: the root publishes +0 either way.
    assert_eq!(incremental[1], 0);
}

#[test]
fn numeric_width_grid_reuses_cells_only_while_columns_agree() {
    const N: usize = 32;
    for main in [Axis::X, Axis::Y] {
        let window = |extent| match main {
            Axis::X => Xy::new(extent, Lu::from_px(110.25)),
            Axis::Y => Xy::new(Lu::from_px(110.25), extent),
        };
        let mut template = Adapter::<N> {
            root: 0,
            parent: std::array::from_fn(|id| (id != 0).then_some(0)),
            first: std::array::from_fn(|id| (id == 0).then_some(1)),
            next: std::array::from_fn(|id| (1..N - 1).contains(&id).then_some(id + 1)),
            params: std::array::from_fn(|id| LayoutParams {
                rules: BoxRules { size: Xy::new(Size::Pixels(Lu::from_px(3.25)), Size::Pixels(Lu::from_px(7.75))), ..LayoutParams::DEFAULT.rules },
                item: ItemParams { grid_span: Xy::new(1 + (id % 3) as u16, 1 + (id % 2) as u16), ..LayoutParams::DEFAULT.item },
                ..LayoutParams::DEFAULT
            }),
            data: [NodeLayoutData::new(); N],
            layout: LayoutData::new(),
            output: [None; N],
            measurements: 0,
            writes: [0; N],
            write_order: Vec::new(),
            retained: true,
        };
        template.params[0] = LayoutParams {
            layout: ChildrenParams {
                arrangement: ChildrenLayout::Grid {
                    columns: MainAxisCellSize::Width(Lu::from_px(22.5)), main_axis: main,
                    spacing_x: Lu::from_px(0.375), spacing_y: Lu::from_px(0.25), backfill: true, lanes: false
                },
                ..LayoutParams::DEFAULT.layout
            },
            ..LayoutParams::DEFAULT
        };
        template.layout.set_pixel_scale(Some(PixelScale::new(Factor::from_f64(1.25)).unwrap()));
        let mut incremental = template.clone();
        incremental.solve_layout(window(Lu::px(200)));
        for width in [Lu::px(204), Lu::px(165), Lu::px(164), Lu::px(216), Lu::px(200)] {
            let mut full = template.clone();
            full.solve_layout(window(width));
            assert!(matches!(incremental.solve_layout_incremental(window(width)),
                Ok(_)));
            let bits = |(a, l): (XyRect, XyRect)| [a.x, a.y, l.x, l.y].map(|edges| edges.map(Lu::units));
            for id in 0..N {
                assert_eq!(incremental.output[id].map(bits), full.output[id].map(bits), "{main:?} {width} node {id}");
            }
        }
    }
}

#[test]
fn checked_solve_recovers_after_an_unregistered_edit() {
    let mut tree = Adapter::default();
    let window = Xy::new_symm(Lu::px(100));
    tree.params[2].rules.size = Xy::new_symm(Size::Pixels(Lu::px(10)));
    tree.solve_layout(window);
    assert!(tree.solve_layout_incremental_checked(window).is_ok());

    tree.params[2].rules.size.x = Size::Pixels(Lu::px(25));
    assert_eq!(tree.solve_layout_incremental_checked(window),
        Err(BatchLayoutError::CheckMismatch));
    let [left, right] = tree.output[2].unwrap().0.x;
    assert_eq!(right - left, Lu::px(25));
    assert!(tree.solve_layout_incremental_checked(window).is_ok());
}

#[test]
fn checked_initial_fallback_publishes_the_engine_reference() {
    #[derive(Default)]
    struct OverridingAdapter {
        inner: Adapter,
        full_calls: usize,
    }

    impl TreeAdapter for OverridingAdapter {
        type NodeId = usize;

        fn root(&self) -> usize { self.inner.root() }
        fn parent(&self, id: usize) -> Option<usize> { self.inner.parent(id) }
        fn first_child(&self, id: usize) -> Option<usize> { self.inner.first_child(id) }
        fn next_sibling(&self, id: usize) -> Option<usize> { self.inner.next_sibling(id) }
        fn node_layout_params(&self, id: usize) -> &LayoutParams { self.inner.node_layout_params(id) }
        fn node_layout_data(&self, id: usize) -> &NodeLayoutData { self.inner.node_layout_data(id) }
        fn node_layout_data_mut(&mut self, id: usize) -> &mut NodeLayoutData { self.inner.node_layout_data_mut(id) }
        fn layout_data(&mut self) -> &mut LayoutData<usize> { self.inner.layout_data() }
        fn write_output_rect(&mut self, id: usize, rect: XyRect, local: XyRect) {
            self.inner.write_output_rect(id, rect, local);
        }
        fn solve_layout(&mut self, window: Xy<Lu>) {
            self.full_calls += 1;
            self.inner.solve_layout(window);
        }
    }

    let window = Xy::new(Lu::from_px(100.25), Lu::from_px(80.75));
    let mut reference = Adapter::default();
    reference.solve_layout(window);
    let mut checked = OverridingAdapter::default();
    assert!(checked.solve_layout_incremental_checked(window).is_ok());
    assert_eq!(checked.full_calls, 0);
    assert_eq!(checked.inner.write_order, reference.write_order);
    assert_eq!(checked.inner.output, reference.output);

    checked.inner.write_order.clear();
    assert!(matches!(
        checked.solve_layout_incremental_checked(window), Ok(BatchLayoutStats { computed: 0, .. })));
    assert_eq!(checked.full_calls, 0);
    assert_eq!(checked.inner.write_order, reference.write_order);
    assert_eq!(checked.inner.output, reference.output);

    // The first ordinary incremental solve captures with the scheduler; it
    // does not fall back to the adapter's full solve.
    let mut ordinary = OverridingAdapter::default();
    assert!(ordinary.solve_layout_incremental(window).unwrap().rebuilt_graph);
    assert_eq!(ordinary.full_calls, 0);
    assert_eq!(ordinary.inner.output, reference.output);
}

#[test]
fn checked_solve_compares_placement_even_when_every_size_agrees() {
    let mut tree = Adapter::default();
    let window = Xy::new_symm(Lu::px(100));
    tree.parent[2] = Some(0);
    tree.first[1] = None;
    tree.next[1] = Some(2);
    tree.params[0].layout.arrangement = ChildrenLayout::Grid {
        columns: MainAxisCellSize::Count(2), main_axis: Axis::X,
        spacing_x: Lu::ZERO, spacing_y: Lu::ZERO, backfill: true, lanes: false
    };
    for node in [1, 2] {
        tree.params[node].rules.size = Xy::new_symm(Size::Pixels(Lu::px(10)));
        tree.params[node].item.position = Xy::new_symm(Pos::Start);
        tree.params[node].item.anchor = Xy::new_symm(Anchor::Start);
    }
    tree.solve_layout(window);
    assert_eq!(tree.output[1].unwrap().0.x, [Lu::ZERO, Lu::px(10)]);
    assert_eq!(tree.output[2].unwrap().0.x, [Lu::px(50), Lu::px(60)]);

    // Swap equal-size nodes while leaving the old grid cell assignments cached.
    tree.first[0] = Some(2);
    tree.next[1] = None;
    tree.next[2] = Some(1);
    tree.writes = [0; 4];
    assert_eq!(
        tree.solve_layout_incremental_checked(window),
        Err(BatchLayoutError::CheckMismatch)
    );
    assert_eq!(tree.output[1].unwrap().0.x, [Lu::px(50), Lu::px(60)]);
    assert_eq!(tree.output[2].unwrap().0.x, [Lu::ZERO, Lu::px(10)]);
    assert_eq!(tree.writes, [1, 1, 1, 0]);
}

#[test]
fn attachment_rejects_the_root_and_detached_subtrees() {
    let mut tree = Adapter { retained: true, ..Adapter::default() };
    tree.first[1] = None;
    tree.parent[2] = Some(3);
    tree.first[3] = Some(2);
    let window = Xy::new_symm(Lu::px(100));
    tree.solve_layout(window);
    assert_eq!(tree.register_child_attached(0), Err(AttachmentError::Root));
    assert_eq!(tree.register_child_attached(3), Err(AttachmentError::Detached));
    assert_eq!(tree.register_child_attached(2), Err(AttachmentError::Detached));
    assert!(matches!(tree.solve_layout_incremental_checked(window), Ok(BatchLayoutStats { computed: 0, .. })));
}

#[test]
fn localized_reparent_and_unspecified_structure_notifications() {
    let mut tree = Adapter::default();
    let window = Xy::new(Lu::px(100), Lu::px(60));
    tree.params[1].rules.size = Xy::new_symm(Size::Pixels(Lu::px(40)));
    tree.solve_layout(window);
    assert_eq!(tree.output[2].unwrap().1.x, [Lu::ZERO, Lu::px(40)]);

    tree.parent[2] = Some(0);
    tree.first[1] = None;
    tree.next[1] = Some(2);
    tree.register_children_change(1);
    tree.register_child_attached(2).unwrap();
    let outcome = tree.solve_layout_incremental_checked(window);
    assert!(matches!(outcome, Ok(_)), "{outcome:?}");
    let expected = Xy::new([Lu::ZERO, Lu::px(100)], [Lu::ZERO, Lu::px(60)]);
    assert_eq!(tree.output[2], Some((expected, expected)));

    tree.parent[2] = Some(1);
    tree.first[1] = Some(2);
    tree.next[1] = None;
    tree.register_structural_change();
    let outcome = tree.solve_layout_incremental_checked(window);
    assert!(matches!(outcome, Ok(_)), "{outcome:?}");
    assert_eq!(tree.output[2].unwrap().1.x, [Lu::ZERO, Lu::px(40)]);
}

#[test]
fn unspecified_child_list_edits_handle_reorder_removal_and_reused_ids() {
    let mut tree = Adapter::default();
    let window = Xy::new_symm(Lu::px(100));
    tree.first[1] = None;
    tree.next[1] = Some(2);
    tree.parent[2] = Some(0);
    tree.params[0].layout.arrangement = ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: Lu::px(3), lines: None };
    tree.params[1].rules.size.x = Size::Pixels(Lu::px(15));
    tree.params[2].rules.size.x = Size::Fill;
    tree.solve_layout(window);
    assert_eq!(tree.output[2].unwrap().1.x, [Lu::px(18), Lu::px(100)]);

    let solve_unknown = |tree: &mut Adapter| {
        tree.register_structural_change();
        let outcome = tree.solve_layout_incremental(window);
        assert!(matches!(outcome, Ok(_)), "{outcome:?}");
        let incremental = tree.output;
        tree.solve_layout(window);
        assert_eq!(incremental, tree.output);
    };

    tree.first[0] = Some(2);
    tree.next[2] = Some(1);
    tree.next[1] = None;
    solve_unknown(&mut tree);
    assert_eq!(tree.output[2].unwrap().1.x, [Lu::ZERO, Lu::px(82)]);

    tree.next[2] = None;
    tree.parent[1] = None;
    tree.output[1] = None;
    solve_unknown(&mut tree);
    assert!(tree.output[1].is_none());
    assert_eq!(tree.output[2].unwrap().1.x, [Lu::ZERO, Lu::px(100)]);

    tree.data[1] = NodeLayoutData::new();
    tree.params[1].rules.size.x = Size::Pixels(Lu::px(26));
    tree.next[2] = Some(1);
    tree.parent[1] = Some(0);
    solve_unknown(&mut tree);
    assert_eq!(tree.output[1].unwrap().1.x, [Lu::px(74), Lu::px(100)]);

    // The host replaces this node between frames and reuses its integer ID.
    tree.data[1] = NodeLayoutData::new();
    tree.output[1] = None;
    solve_unknown(&mut tree);
    assert_eq!(tree.output[1].unwrap().1.x, [Lu::px(74), Lu::px(100)]);

    tree.params[1].rules.size.x = Size::Frac(Factor::HALF);
    solve_unknown(&mut tree);
    assert_eq!(tree.output[1].unwrap().1.x, [Lu::from_px(51.5), Lu::px(100)]);
}

#[test]
fn an_existing_subtree_can_become_the_adapter_root() {
    let mut tree = Adapter::default();
    let window = Xy::new(Lu::px(120), Lu::px(80));
    tree.params[1].rules.size.x = Size::Frac(Factor::HALF);
    tree.params[2].rules.size.x = Size::Frac(Factor::HALF);
    for params in &mut tree.params {
        params.item.position = Xy::new_symm(Pos::Start);
    }
    tree.solve_layout(window);
    assert_eq!(tree.output[2].unwrap().1.x, [Lu::ZERO, Lu::px(30)]);

    tree.root = 2;
    tree.parent = [Some(1), Some(2), None, None];
    tree.first = [None, Some(0), Some(1), None];
    tree.register_structural_change();
    let outcome = tree.solve_layout_incremental_checked(window);
    assert!(matches!(outcome, Ok(_)), "{outcome:?}");
    assert_eq!(tree.output[2].unwrap().1.x, [Lu::ZERO, Lu::px(60)]);
    assert_eq!(tree.output[0].unwrap().1.x, [Lu::ZERO, Lu::px(30)]);
}

#[test]
fn retained_rectangles_refresh_on_placement_edits_resize_and_scale() {
    let mut tree = Adapter { retained: true, ..Adapter::default() };
    tree.parent[2] = Some(0);
    tree.first[1] = None;
    tree.next[1] = Some(2);
    tree.params[1].rules.size = Xy::new_symm(Size::Pixels(Lu::px(15)));
    tree.params[2].rules.size = Xy::new_symm(Size::Pixels(Lu::from_px(10.25)));
    let initial = Xy::new_symm(Lu::from_px(100.25));
    tree.solve_layout(initial);
    assert_eq!(tree.writes, [1, 1, 1, 0]);

    let check = |tree: &mut Adapter, window| {
        let mut oracle = tree.clone();
        oracle.solve_layout(window);
        let outcome = tree.solve_layout_incremental(window);
        assert!(matches!(outcome, Ok(_)), "{outcome:?}");
        assert_eq!(tree.output, oracle.output);
    };
    let detach_first = |tree: &mut Adapter| {
        tree.first[0] = Some(2);
        tree.next[1] = None;
        tree.parent[1] = None;
        tree.register_children_change(0);
    };
    let attach_first = |tree: &mut Adapter| {
        tree.first[0] = Some(1);
        tree.next[1] = Some(2);
        tree.parent[1] = Some(0);
        tree.register_child_attached(1).unwrap();
    };
    detach_first(&mut tree);
    check(&mut tree, initial);
    assert_eq!(tree.writes[2], 1);

    let old = tree.params[2];
    tree.params[2].item.position.x = Pos::End;
    tree.register_node_change(2, &old);
    attach_first(&mut tree);
    check(&mut tree, initial);
    assert_eq!(tree.writes[2], 2);

    let larger = Xy::new_symm(Lu::from_px(200.25));
    detach_first(&mut tree);
    check(&mut tree, larger);
    assert_eq!(tree.writes[2], 3);
    assert_eq!(tree.output[2].unwrap().0.x, [Lu::px(190), Lu::from_px(200.25)]);

    tree.layout.set_pixel_scale(Some(PixelScale::new(Factor::whole(2)).unwrap()));
    attach_first(&mut tree);
    check(&mut tree, larger);
    assert_eq!(tree.writes[2], 4);
    assert_eq!(tree.output[2].unwrap().0.x, [Lu::px(190), Lu::from_px(200.5)]);
}

#[test]
fn leaving_a_stack_flow_repositions_retained_siblings() {
    let mut tree = Adapter { retained: true, ..Adapter::default() };
    tree.parent[2] = Some(0);
    tree.first[1] = None;
    tree.next[1] = Some(2);
    tree.params[0].layout.arrangement = ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: Lu::px(3), lines: None };
    tree.params[1].rules.size = Xy::new_symm(Size::Pixels(Lu::px(14)));
    tree.params[2].rules.size = Xy::new_symm(Size::Pixels(Lu::px(21)));
    let window = Xy::new_symm(Lu::px(100));
    tree.solve_layout(window);
    assert_eq!(tree.output[2].unwrap().0.x, [Lu::px(17), Lu::px(38)]);

    tree.params[1].item.free_placement = true;
    tree.register_structural_change();
    let outcome = tree.solve_layout_incremental(window);
    assert!(matches!(outcome, Ok(_)), "{outcome:?}");
    assert_eq!(tree.output[2].unwrap().0.x, [Lu::ZERO, Lu::px(21)]);
}

#[test]
fn reenabled_subtrees_measure_changes_made_while_hidden() {
    for localized in [false, true] {
        let mut tree = Adapter::default();
        let window = Xy::new_symm(Lu::px(100));
        tree.params[2].item.position = Xy::new_symm(Pos::Start);
        tree.params[2].rules.size = Xy::new_symm(Size::FitContent);
        tree.params[2].measure.image = Some(Xy::new(Lu::px(12), Lu::px(5)));
        tree.solve_layout(window);
        assert_eq!(tree.output[2].unwrap().1.x, [Lu::ZERO, Lu::px(12)]);

        tree.params[1].node.disabled = true;
        tree.params[2].node.disabled = true;
        tree.register_structural_change();
        assert!(matches!(tree.solve_layout_incremental(window), Ok(_)));
        tree.params[2].measure.image = Some(Xy::new(Lu::px(32), Lu::px(7)));
        tree.register_structural_change();
        // A change at an unknown location captures the graph again.
        assert!(matches!(tree.solve_layout_incremental(window), Ok(_)));

        let old = tree.params[1];
        tree.params[1].node.disabled = false;
        tree.params[2].node.disabled = false;
        if localized {
            tree.register_node_change(1, &old);
        } else {
            tree.register_structural_change();
        }
        assert!(matches!(tree.solve_layout_incremental_checked(window), Ok(_)));
        assert_eq!(tree.output[2].unwrap().1.x, [Lu::ZERO, Lu::px(32)]);
    }
}

#[test]
fn reattaching_a_detached_subtree_rebuilds_its_block_and_descendant_caches() {
    let mut tree = Adapter::default();
    let window = Xy::new_symm(Lu::px(100));
    tree.first[2] = Some(3);
    tree.parent[3] = Some(2);
    tree.params[1].rules.size = Xy::new_symm(Size::Pixels(Lu::px(80)));
    tree.params[2].rules.size = Xy::new_symm(Size::Pixels(Lu::px(60)));
    tree.params[2].layout.arrangement = ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None };
    tree.params[3].rules.size = Xy::new_symm(Size::FitContent);
    tree.params[3].measure.image = Some(Xy::new(Lu::px(21), Lu::px(8)));
    tree.solve_layout(window);
    let [top, bottom] = tree.output[3].unwrap().1.y;
    assert_eq!(bottom - top, Lu::px(8));

    tree.first[0] = None;
    tree.parent[1] = None;
    tree.register_children_change(0);
    assert!(matches!(tree.solve_layout_incremental(window), Ok(_)));

    tree.params[3].measure.image = Some(Xy::new(Lu::px(21), Lu::px(32)));
    tree.first[0] = Some(1);
    tree.parent[1] = Some(0);
    tree.register_child_attached(1).unwrap();
    assert!(matches!(tree.solve_layout_incremental_checked(window), Ok(_)));
    let [top, bottom] = tree.output[3].unwrap().1.y;
    assert_eq!(bottom - top, Lu::px(32));
}

#[test]
fn reparenting_a_live_leaf_reuses_its_intrinsic_measurement() {
    for localized in [false, true] {
        let mut tree = Adapter::default();
        let window = Xy::new_symm(Lu::px(100));
        tree.next[1] = Some(3);
        tree.parent[3] = Some(0);
        tree.params[1].rules.size = Xy::new_symm(Size::Pixels(Lu::px(60)));
        tree.params[3].rules.size = Xy::new_symm(Size::Pixels(Lu::px(40)));
        tree.params[2].rules.size = Xy::new(Size::Pixels(Lu::from_px(10.25)), Size::FitContent);
        tree.params[2].measure.custom = ContentMeasure::HeightForWidth;
        tree.solve_layout(window);
        assert_eq!(tree.measurements, 1);

        tree.first[1] = None;
        tree.first[3] = Some(2);
        tree.parent[2] = Some(3);
        if localized {
            tree.register_children_change(1);
            tree.register_child_attached(2).unwrap();
        } else {
            tree.register_structural_change();
        }
        assert!(matches!(tree.solve_layout_incremental(window), Ok(_)));
        assert_eq!(tree.measurements, 1);
        let moved = tree.output[2];
        tree.solve_layout(window);
        assert_eq!(moved, tree.output[2]);
    }
}

#[test]
fn localized_parameter_registration_preserves_an_unlocalized_edit() {
    let mut tree = Adapter::default();
    let window = Xy::new_symm(Lu::px(100));
    tree.solve_layout(window);
    tree.params[2].rules.size.x = Size::Pixels(Lu::px(24));
    tree.register_structural_change();
    let old = tree.params[2];
    tree.params[2].item.position.x = Pos::Start;
    tree.register_node_change(2, &old);
    assert!(matches!(tree.solve_layout_incremental_checked(window), Ok(_)));
    assert_eq!(tree.output[2].unwrap().1.x, [Lu::ZERO, Lu::px(24)]);
}

#[test]
fn first_unlocalized_edit_after_full_solves_reuses_unchanged_pixel_sizes() {
    let mut tree = Adapter::default();
    tree.first[1] = None;
    tree.next[1] = Some(2);
    tree.parent[2] = Some(0);
    tree.params[0].rules.size = Xy::new_symm(Size::Pixels(Lu::px(80)));
    tree.params[0].layout.arrangement = ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: Lu::px(2), lines: None };
    tree.params[1].rules.size = Xy::new_symm(Size::Pixels(Lu::px(11)));
    tree.params[2].rules.size = Xy::new_symm(Size::Pixels(Lu::px(14)));
    let window = Xy::new_symm(Lu::px(80));
    tree.solve_layout(window);
    tree.solve_layout(window);

    tree.first[0] = Some(2);
    tree.next[2] = Some(1);
    tree.next[1] = None;
    tree.params[2].rules.size.x = Size::Pixels(Lu::px(19));
    tree.register_structural_change();
    // Every size is a prepared pixel constant, so no slot needs evaluating.
    assert!(matches!(tree.solve_layout_incremental(window), Ok(BatchLayoutStats { computed: 0..=4, .. })));
    assert_eq!(tree.output[1].unwrap().0.x, [Lu::px(21), Lu::px(32)]);
    assert_eq!(tree.output[2].unwrap().0.x, [Lu::ZERO, Lu::px(19)]);
    let incremental = tree.output;
    tree.solve_layout(window);
    assert_eq!(incremental, tree.output);
}

#[test]
fn reordering_fixed_root_stack_children_only_repositions_them() {
    let mut tree = Adapter::default();
    tree.parent[2] = Some(0);
    tree.first[1] = None;
    tree.next[1] = Some(2);
    tree.params[0].layout.arrangement = ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: Lu::px(2), lines: None };
    tree.params[1].rules.size = Xy::new_symm(Size::Pixels(Lu::px(12)));
    tree.params[2].rules.size = Xy::new(Size::Pixels(Lu::from_px(10.25)), Size::FitContent);
    tree.params[2].measure.custom = ContentMeasure::HeightForWidth;
    let window = Xy::new_symm(Lu::px(100));
    tree.solve_layout(window);
    assert_eq!(tree.output[2].unwrap().1.x, [Lu::px(14), Lu::from_px(24.25)]);
    assert_eq!(tree.measurements, 1);

    tree.first[0] = Some(2);
    tree.next[2] = Some(1);
    tree.next[1] = None;
    tree.register_children_change(0);
    // The first incremental solve after a full solve captures the graph; the
    // remembered measurement is reused.
    assert!(matches!(tree.solve_layout_incremental(window), Ok(_)));
    assert_eq!(tree.output[2].unwrap().1.x, [Lu::ZERO, Lu::from_px(10.25)]);
    assert_eq!(tree.output[1].unwrap().0.x, [Lu::from_px(12.25), Lu::from_px(24.25)]);
    assert_eq!(tree.measurements, 1);

    tree.first[0] = Some(1);
    tree.next[1] = Some(2);
    tree.next[2] = None;
    tree.register_structural_change();
    let outcome = tree.solve_layout_incremental(window);
    assert!(matches!(outcome, Ok(_)), "{outcome:?}");
    assert_eq!(tree.output[2].unwrap().1.x, [Lu::px(14), Lu::from_px(24.25)]);
    assert_eq!(tree.measurements, 1);
}

#[test]
fn retained_view_matches_a_fresh_full_build_across_edits() {
    fn bits((absolute, local): (XyRect, XyRect)) -> [[i64; 2]; 4] {
        [absolute.x, absolute.y, local.x, local.y].map(|edge| edge.map(Lu::units))
    }

    fn visible_view(tree: &Adapter, node: usize, output: &mut Vec<(usize, [[i64; 2]; 4])>) {
        if tree.params[node].node.disabled { return; }
        output.push((node, bits(tree.output[node].expect("missing visible rectangle"))));
        let mut next = tree.first_child(node);
        while let Some(child) = next {
            visible_view(tree, child, output);
            next = tree.next_sibling(child);
        }
    }

    fn check(tree: &mut Adapter, window: Xy<Lu>, scale: Option<PixelScale>, order: &[usize]) {
        // Copy only the host's live declarations and links. The reference gets fresh
        // node data, output storage, and a fresh solver with the same pixel scale.
        let mut fresh = Adapter {
            root: tree.root, parent: tree.parent, first: tree.first, next: tree.next,
            params: tree.params, ..Adapter::default()
        };
        fresh.layout.set_pixel_scale(scale);
        fresh.solve_layout(window);
        tree.layout.set_pixel_scale(scale);
        let outcome = tree.solve_layout_incremental(window);
        assert!(matches!(outcome, Ok(_)), "{outcome:?}");
        let mut incremental = Vec::new();
        visible_view(tree, tree.root(), &mut incremental);
        let expected: Vec<_> = order.iter().map(|&id| (id, bits(fresh.output[id].unwrap()))).collect();
        assert_eq!(incremental, expected);
        for (node, output) in fresh.output.iter().enumerate() {
            assert_eq!(output.is_some(), order.contains(&node));
        }
    }

    let window = Xy::new(Lu::from_px(100.25), Lu::from_px(81.75));
    let mut tree = Adapter { retained: true, ..Adapter::default() };
    tree.parent[3] = Some(0);
    tree.next[1] = Some(3);
    for (panel, left, width) in [(1, Lu::from_px(8.25), Lu::px(40)), (3, Lu::from_px(24.25), Lu::px(24))] {
        tree.params[panel] = LayoutParams {
            rules: BoxRules { size: Xy::new(Size::Pixels(width), Size::Pixels(Lu::from_px(30.5))), ..LayoutParams::DEFAULT.rules },
            item: ItemParams { position: Xy::new(Pos::Pixels(left), Pos::Start), anchor: Xy::new_symm(Anchor::Start), ..LayoutParams::DEFAULT.item },
            ..LayoutParams::DEFAULT
        };
    }
    tree.params[2].rules.size = Xy::new(Size::Pixels(Lu::from_px(7.25)), Size::Pixels(Lu::from_px(5.5)));
    tree.params[2].item.position = Xy::new(Pos::End, Pos::Center);
    tree.solve_layout(window);
    check(&mut tree, window, None, &[0, 1, 2, 3]);

    // Both panels have the same right edge. Reparenting changes only the leaf's
    // local horizontal coordinates, which an absolute-only comparison would miss.
    let before = bits(tree.output[2].unwrap());
    tree.first[1] = None;
    tree.first[3] = Some(2);
    tree.parent[2] = Some(3);
    tree.register_children_change(1);
    tree.register_child_attached(2).unwrap();
    check(&mut tree, window, None, &[0, 1, 3, 2]);
    let after = bits(tree.output[2].unwrap());
    assert_eq!(&before[..2], &after[..2]);
    assert_ne!(before[2], after[2]);

    tree.first[0] = Some(3);
    tree.next[3] = Some(1);
    tree.next[1] = None;
    tree.register_structural_change();
    check(&mut tree, window, None, &[0, 3, 2, 1]);

    let writes_before = tree.writes[1];
    tree.first[3] = None;
    tree.parent[2] = None;
    tree.register_children_change(3);
    check(&mut tree, window, None, &[0, 3, 1]);
    assert_eq!(tree.writes[1], writes_before, "the independent panel should retain its output");

    // Replace the detached node with a new instance using the same host ID.
    tree.data[2] = NodeLayoutData::new();
    tree.output[2] = None;
    tree.params[2].rules.size.x = Size::Frac(Factor::from_f64(0.75));
    tree.first[3] = Some(2);
    tree.parent[2] = Some(3);
    tree.register_structural_change();
    check(&mut tree, window, Some(PixelScale::new(Factor::from_f64(1.5)).unwrap()), &[0, 3, 2, 1]);

    tree.params[3].node.disabled = true;
    tree.params[2].node.disabled = true;
    tree.register_structural_change();
    check(&mut tree, window, Some(PixelScale::new(Factor::from_f64(1.5)).unwrap()), &[0, 1]);
    tree.params[2].rules.size.y = Size::Pixels(Lu::from_px(13.75));
    tree.params[2].node.disabled = false;
    tree.params[3].node.disabled = false;
    tree.register_structural_change();
    check(&mut tree, Xy::new(Lu::from_px(120.625), Lu::from_px(60.25)), Some(PixelScale::new(Factor::whole(2)).unwrap()), &[0, 3, 2, 1]);
}

#[test]
fn a_disabled_root_publishes_no_rectangles_and_can_be_shown_again() {
    let window = Xy::new_symm(Lu::px(100));
    let mut tree = Adapter { retained: true, ..Adapter::default() };
    tree.solve_layout(window);
    for disabled in [true, false] {
        tree.writes.fill(0);
        for params in &mut tree.params { params.node.disabled = disabled; }
        tree.register_structural_change();
        tree.solve_layout_incremental(window).unwrap();

        let mut fresh = Adapter { params: tree.params, ..Adapter::default() };
        fresh.solve_layout(window);
        if disabled {
            assert_eq!(fresh.writes, [0; 4]);
            assert_eq!(tree.writes, [0; 4]);
        } else {
            assert_eq!(fresh.writes, [1, 1, 1, 0]);
            assert_eq!(tree.writes, fresh.writes);
            assert_eq!(tree.output, fresh.output);
        }
    }
}

#[test]
fn full_stack_rechecks_a_prior_fill_leaf_count() {
    for (main, cross) in [(Axis::X, Axis::Y), (Axis::Y, Axis::X)] {
        check_fill_leaf_count(main, cross);
    }
}

fn check_fill_leaf_count(main: Axis, cross: Axis) {
    const N: usize = 9;
    let mut tree = Adapter::<N> {
        parent: std::array::from_fn(|id| match id { 0 | 8 => None, 1 => Some(0), _ => Some(1) }),
        first: std::array::from_fn(|id| match id { 0 => Some(1), 1 => Some(2), _ => None }),
        next: std::array::from_fn(|id| (2..7).contains(&id).then_some(id + 1)),
        root: 0,
        params: [LayoutParams::DEFAULT; N],
        data: [NodeLayoutData::new(); N],
        layout: LayoutData::new(),
        output: [None; N],
        measurements: 0,
        writes: [0; N],
        write_order: Vec::new(),
        retained: false,
    };
    let window = Xy::new(Lu::px(100), Lu::px(100));
    for (index, params) in tree.params.iter_mut().enumerate() {
        params.item.position = Xy::new_symm(Pos::Start);
        params.rules.size[main] = if index == 0 { Size::Pixels(Lu::px(100)) } else { Size::Fill };
        params.rules.size[cross] = if index < 2 { Size::FitContent } else { Size::Pixels(Lu::from_px(2.25) + Lu::px(index as i32)) };
        if index < 2 {
            params.layout.arrangement = ChildrenLayout::Sequence {
                axis: if index == 0 { cross } else { main },
                arrange: Arrange::Start,
                spacing: Lu::from_px(0.35),
                lines: None,
            };
        }
    }
    tree.params[2].item.margin[cross] = [Margin::px(Lu::from_px(-0.75)).unwrap(), Margin::px(Lu::from_px(1.25)).unwrap()];
    let rect_bits = |(rect, local): (XyRect, XyRect)| {
        [rect.x, rect.y, local.x, local.y].map(|edges| edges.map(Lu::units))
    };
    let check = |tree: &mut Adapter<N>| {
        let mut cold = tree.clone();
        cold.layout = LayoutData::new();
        cold.data = [NodeLayoutData::new(); N];
        cold.output = [None; N];
        cold.write_order.clear();
        tree.output = [None; N];
        tree.write_order.clear();
        cold.solve_layout(window);
        tree.solve_layout(window);
        assert_eq!(tree.write_order, cold.write_order);
        assert_eq!(tree.output.map(|rect| rect.map(rect_bits)), cold.output.map(|rect| rect.map(rect_bits)));
    };

    check(&mut tree);
    check(&mut tree);

    // A matching hint still uses the current parent extent.
    let old_right = tree.output[7].unwrap().0[main][1];
    tree.params[0].rules.size[main] = Size::Pixels(Lu::from_px(123.5));
    check(&mut tree);
    assert_ne!(tree.output[7].unwrap().0[main][1].units(), old_right.units());

    // A longer sibling list may reject after provisionally preparing a prefix.
    tree.parent[8] = Some(1);
    tree.next[7] = Some(8);
    check(&mut tree);
    check(&mut tree);

    // A shorter list rejects when its actual count does not match the hint.
    tree.next[6] = None;
    tree.next[7] = None;
    tree.parent[7] = None;
    tree.parent[8] = None;
    check(&mut tree);

    // Width bounds and non-unit weights reject the shape even at the old count.
    tree.params[5].rules.max[main] = Some(Size::Pixels(Lu::from_px(12.75)));
    check(&mut tree);
    tree.params[5].rules.max[main] = None;
    tree.params[6].item.fill_weight = Factor::from_f64(2.25);
    check(&mut tree);
}

#[test]
fn cross_fill_line_matches_late_fallback() {
    const N: usize = 8;
    let margin = |value| Margin::px(value).unwrap();
    for (cross, main) in [(Axis::X, Axis::Y), (Axis::Y, Axis::X)] {
        let mut tree = Adapter::<N> {
            root: 0,
            parent: std::array::from_fn(|id| (1..7).contains(&id).then_some(0)),
            first: std::array::from_fn(|id| (id == 0).then_some(1)),
            next: std::array::from_fn(|id| (1..6).contains(&id).then_some(id + 1)),
            params: [LayoutParams::DEFAULT; N],
            data: [NodeLayoutData::new(); N],
            layout: LayoutData::new(),
            output: [None; N],
            measurements: 0,
            writes: [0; N],
            write_order: Vec::new(),
            retained: false,
        };
        tree.params[0].rules.size[cross] = Size::Pixels(Lu::from_px(37.625));
        tree.params[0].rules.size[main] = Size::FitContent;
        tree.params[0].rules.padding[cross] = [Lu::from_px(5.75), Lu::HALF];
        tree.params[0].rules.padding[main] = [Lu::from_px(1.25), Lu::from_px(2.75)];
        tree.params[0].layout.arrangement = ChildrenLayout::Sequence {
            axis: main,
            arrange: Arrange::Start,
            spacing: Lu::from_px(0.1875),
            lines: None,
        };
        let cross_margins = [
            [Margin::ZERO, Margin::ZERO],
            [margin(Lu::from_px(0.75)), margin(Lu::from_px(-0.25))],
            [margin(Lu::from_px(28.5)), margin(Lu::px(17))],
            [Margin::ZERO, margin(Lu::px(-3))],
            [margin(Lu::from_px(-6.5)), margin(Lu::from_px(0.25))],
            [margin(Lu::from_px(-2.5)), margin(Lu::from_px(2.5))],
        ];
        for (offset, pixels) in [Lu::ZERO, Lu::from_px(2.75), Lu::from_px(8.125), Lu::HALF, Lu::from_px(13.375), Lu::from_px(3.625)].into_iter().enumerate() {
            let params = &mut tree.params[offset + 1];
            params.rules.size[main] = Size::Pixels(pixels);
            params.item.margin[cross] = cross_margins[offset];
            params.item.margin[main] = [margin(Lu::px(offset as i32) * Lu::from_px(0.1)), margin(Lu::from_px(-0.25))];
            params.item.position = Xy::new_symm(Pos::Start);
        }
        let mut fallback = tree.clone();
        fallback.next[6] = Some(7);
        fallback.parent[7] = Some(0);
        fallback.params[7].node.disabled = true;
        let bits = |(rect, local): (XyRect, XyRect)| {
            [rect.x, rect.y, local.x, local.y].map(|edges| edges.map(Lu::units))
        };
        let window = Xy::new_symm(Lu::px(100));
        for iteration in 0..4 {
            if iteration == 2 {
                tree.params[4].item.position[cross] = Pos::Center;
                fallback.params[4].item.position[cross] = Pos::Center;
            }
            if iteration == 3 {
                tree.params[4].item.position[cross] = Pos::Start;
                fallback.params[4].item.position[cross] = Pos::Start;
                let scale = Some(PixelScale::new(Factor::from_f64(1.25)).unwrap());
                tree.layout.set_pixel_scale(scale);
                fallback.layout.set_pixel_scale(scale);
            }
            tree.write_order.clear();
            fallback.write_order.clear();
            tree.solve_layout(window);
            fallback.solve_layout(window);
            assert_eq!(tree.write_order, fallback.write_order);
            assert_eq!(tree.output.map(|rect| rect.map(bits)), fallback.output.map(|rect| rect.map(bits)));
        }
    }
}

#[test]
fn prepared_stack_rows_are_separate_from_enclosing_grid_and_wrap_metrics() {
    const N: usize = 11;
    let modes = [
        ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: Lu::px(4), lines: Some(craft_layout::Lines::new(Lu::HALF)) },
        ChildrenLayout::Grid {
            columns: MainAxisCellSize::Count(2), main_axis: Axis::X, spacing_x: Lu::from_px(1.25), spacing_y: Lu::HALF, backfill: false, lanes: false
        },
    ];
    for parent_mode in modes {
        let mut tree = Adapter::<N> {
            root: 0,
            parent: [None, Some(0), Some(0), Some(1), Some(1), Some(1), Some(2), Some(2), Some(2), None, None],
            first: [Some(1), Some(3), Some(6), None, None, None, None, None, None, None, None],
            next: [None, Some(2), None, Some(4), Some(5), None, Some(7), Some(8), None, None, None],
            params: [LayoutParams::DEFAULT; N],
            data: [NodeLayoutData::new(); N],
            layout: LayoutData::new(),
            output: [None; N],
            measurements: 0,
            writes: [0; N],
            write_order: Vec::new(),
            retained: false,
        };
        tree.params[0].layout.arrangement = parent_mode;
        for id in 1..=2 {
            tree.params[id].rules.size = Xy::new(Size::Pixels(Lu::px(32) + Lu::px(id as i32) * Lu::from_px(3.5)), Size::FitContent);
            tree.params[id].rules.padding = Xy::new([Lu::from_px(0.25), Lu::from_px(0.75)], [Lu::from_px(0.125), Lu::from_px(1.375)]);
            tree.params[id].item.position = Xy::new_symm(Pos::Start);
            tree.params[id].layout.arrangement = ChildrenLayout::Sequence {
                axis: Axis::Y,
                arrange: Arrange::Start,
                spacing: Lu::from_px(0.15),
                lines: None,
            };
        }
        for id in 3..=8 {
            tree.params[id].rules.size.y = Size::Pixels(Lu::from_px(2.5) + Lu::px(id as i32));
            tree.params[id].item.margin.y[1] = Margin::px(Lu::from_px(0.125) * Lu::px(id as i32)).unwrap();
            tree.params[id].item.position = Xy::new_symm(Pos::Start);
        }
        let mut fallback = tree.clone();
        fallback.parent[9] = Some(1);
        fallback.parent[10] = Some(2);
        fallback.next[5] = Some(9);
        fallback.next[8] = Some(10);
        fallback.params[9].node.disabled = true;
        fallback.params[10].node.disabled = true;
        let bits = |(absolute, local): (XyRect, XyRect)| {
            [absolute.x, absolute.y, local.x, local.y].map(|edges| edges.map(Lu::units))
        };
        for width in [Lu::px(105), Lu::px(105), Lu::px(73)] {
            let window = Xy::new(width, Lu::px(100));
            tree.write_order.clear();
            fallback.write_order.clear();
            tree.solve_layout(window);
            fallback.solve_layout(window);
            assert_eq!(tree.write_order, fallback.write_order);
            assert_eq!(tree.output.map(|rect| rect.map(bits)), fallback.output.map(|rect| rect.map(bits)));
        }
    }
}

#[test]
fn fixed_fraction_ratio_run_preserves_nested_output_and_fallback() {
    const SENTINEL: usize = 9;
    const N: usize = SENTINEL + 1;
    let bits = |rect: XyRect| Xy::new(rect.x.map(Lu::units), rect.y.map(Lu::units));
    let window = Xy::new(Lu::from_px(210.25), Lu::from_px(175.125));
    for outer in [
        ChildrenLayout::Grid {
            columns: MainAxisCellSize::Count(2), main_axis: Axis::X,
            spacing_x: Lu::from_px(0.375), spacing_y: Lu::from_px(0.625), backfill: false, lanes: false
        },
        ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: Lu::from_px(0.125), lines: Some(craft_layout::Lines::new(Lu::HALF)) },
    ] {
        for axis in [Axis::X, Axis::Y] {
            let mut fast = Adapter::<N> {
                root: 0,
                parent: std::array::from_fn(|id| match id {
                    0 | SENTINEL => None, 1 | 2 => Some(0), _ => Some(1),
                }),
                first: std::array::from_fn(|id| match id { 0 => Some(1), 1 => Some(3), _ => None }),
                next: std::array::from_fn(|id| (id == 1 || (3..SENTINEL - 1).contains(&id)).then_some(id + 1)),
                params: [LayoutParams::DEFAULT; N],
                data: [NodeLayoutData::new(); N],
                layout: LayoutData::new(),
                output: [None; N],
                measurements: 0,
                writes: [0; N],
                write_order: Vec::new(),
                retained: false,
            };
            fast.params[0].layout.arrangement = outer;
            fast.params[0].rules.padding = Xy::new([Lu::from_px(1.375), Lu::from_px(2.625)], [Lu::from_px(4.75), Lu::from_px(2.125)]);
            fast.params[1] = LayoutParams {
                rules: BoxRules { size: Xy::new(Size::Pixels(Lu::from_px(113.25)), Size::Pixels(Lu::from_px(89.125))), padding: Xy::new([Lu::from_px(0.375), Lu::HALF], [Lu::from_px(0.625), Lu::from_px(-0.125)]), ..LayoutParams::DEFAULT.rules },
                layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis, arrange: Arrange::Start, spacing: Lu::from_px(0.375), lines: None }, ..LayoutParams::DEFAULT.layout },
                item: ItemParams { position: Xy::new_symm(Pos::Start), ..LayoutParams::DEFAULT.item },
                ..LayoutParams::DEFAULT
            };
            fast.params[2] = LayoutParams {
                rules: BoxRules { size: Xy::new(Size::Pixels(Lu::from_px(23.125)), Size::Pixels(Lu::from_px(31.25))), ..LayoutParams::DEFAULT.rules },
                item: ItemParams { position: Xy::new_symm(Pos::Start), ..LayoutParams::DEFAULT.item },
                ..LayoutParams::DEFAULT
            };
            for (offset, (fraction, ratio)) in [
                (Factor::HALF, Factor::from_f64(1.25)), (Factor::ZERO, Factor::from_f64(-1.5)), (Factor::from_f64(0.625), Factor::from_f64(3.25)),
                (Factor::from_f64(-0.25), Factor::from_f64(2.75)), (Factor::ZERO, Factor::from_f64(1.5)), (Factor::from_f64(0.125), Factor::from_f64(-1.25)),
            ].into_iter().enumerate() {
                let size = if axis == Axis::X {
                    Xy::new(Size::AspectRatio(ratio), Size::Frac(fraction))
                } else {
                    Xy::new(Size::Frac(fraction), Size::AspectRatio(ratio))
                };
                fast.params[offset + 3] = LayoutParams {
                    rules: BoxRules { size, ..LayoutParams::DEFAULT.rules },
                    item: ItemParams {
                        position: Xy::new_symm(Pos::Start),
                        margin: if offset % 2 == 0 {
                            Xy::new([Margin::px(Lu::from_px(0.375)).unwrap(), Margin::ZERO], [Margin::ZERO, Margin::px(-Lu::HALF).unwrap()])
                        } else { Xy::new_symm([Margin::ZERO; 2]) },
                        ..LayoutParams::DEFAULT.item
                    },
                    ..LayoutParams::DEFAULT
                };
            }
            let mut general = fast.clone();
            // Reject the packed run after its otherwise compatible live prefix.
            general.params[SENTINEL].node.disabled = true;
            general.parent[SENTINEL] = Some(1);
            general.next[SENTINEL - 1] = Some(SENTINEL);
            for frame in 0..4 {
                for tree in [&mut fast, &mut general] {
                    if frame == 2 {
                        tree.params[6].item.position[if axis == Axis::X { Axis::Y } else { Axis::X }] = Pos::Center;
                    }
                    if frame == 3 {
                        tree.params[4].rules.min[axis] = Some(Size::Pixels(Lu::ONE));
                    }
                    tree.write_order.clear();
                    tree.solve_layout(window);
                    assert_eq!(tree.write_order, [0, 1, 3, 4, 5, 6, 7, 8, 2]);
                }
                for id in 0..SENTINEL {
                    let (a, b) = fast.output[id].unwrap();
                    let (c, d) = general.output[id].unwrap();
                    assert_eq!(bits(a), bits(c), "absolute {outer:?} {axis:?} frame {frame} node {id}");
                    assert_eq!(bits(b), bits(d), "local {outer:?} {axis:?} frame {frame} node {id}");
                }
            }
        }
    }
}

#[test]
fn warm_wrap_rows_keep_preorder_and_exact_edges_after_fallback() {
    const LEAVES: usize = 20;
    const HORIZONTAL: usize = 1;
    const GRID: usize = HORIZONTAL + LEAVES + 1;
    const STACK: usize = GRID + 1;
    const VERTICAL: usize = STACK + LEAVES + 1;
    const N: usize = VERTICAL + LEAVES + 1;
    let mut tree = Adapter::<N> {
        root: 0,
        parent: std::array::from_fn(|id| match id {
            0 => None,
            HORIZONTAL | GRID => Some(0),
            STACK | VERTICAL => Some(GRID),
            id if id < GRID => Some(HORIZONTAL),
            id if id < VERTICAL => Some(STACK),
            _ => Some(VERTICAL),
        }),
        first: std::array::from_fn(|id| match id {
            0 => Some(HORIZONTAL),
            HORIZONTAL | GRID | STACK | VERTICAL => Some(id + 1),
            _ => None,
        }),
        next: std::array::from_fn(|id| match id {
            HORIZONTAL => Some(GRID),
            STACK => Some(VERTICAL),
            0 | GRID | VERTICAL => None,
            id if id + 1 == GRID || id + 1 == VERTICAL || id + 1 == N => None,
            _ => Some(id + 1),
        }),
        params: [LayoutParams::DEFAULT; N],
        data: [NodeLayoutData::new(); N],
        layout: LayoutData::new(),
        output: [None; N],
        measurements: 0,
        writes: [0; N],
        write_order: Vec::new(),
        retained: false,
    };
    tree.params[0].layout.arrangement = ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::from_px(1.25), lines: None };
    tree.params[GRID].layout.arrangement = ChildrenLayout::Grid {
        columns: MainAxisCellSize::Count(2), main_axis: Axis::X, spacing_x: Lu::from_px(0.125), spacing_y: Lu::HALF, backfill: false, lanes: false
    };
    tree.params[GRID].rules.size = Xy::new(Size::Pixels(Lu::px(40)), Size::FitContent);
    tree.params[STACK].layout.arrangement = ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::from_px(0.25), lines: None };
    tree.params[STACK].rules.size = Xy::new(Size::Pixels(Lu::px(10)), Size::FitContent);
    for child in &mut tree.params[STACK + 1..VERTICAL] {
        child.rules.size = Xy::new(Size::Fill, Size::Pixels(Lu::from_px(1.625)));
        child.item.position = Xy::new_symm(Pos::Start);
    }
    for (wrap, axis) in [(HORIZONTAL, Axis::X), (VERTICAL, Axis::Y)] {
        tree.params[wrap].layout.arrangement = ChildrenLayout::Sequence { axis, arrange: Arrange::Start, spacing: Lu::from_px(0.125), lines: Some(craft_layout::Lines::new(Lu::from_px(0.625))) };
        tree.params[wrap].rules.size = Xy::new_symm(Size::FitContent);
        tree.params[wrap].rules.size[axis] = Size::Pixels(Lu::px(12));
        for (offset, child) in tree.params[wrap + 1..wrap + LEAVES + 1].iter_mut().enumerate() {
            child.rules.size[axis] = Size::Pixels(Lu::from_px(1.25) + Lu::px((offset % 4) as i32));
            child.rules.size[if axis == Axis::X { Axis::Y } else { Axis::X }] = if offset % 3 == 1 {
                Size::Fill
            } else {
                Size::Pixels(Lu::px(2) + Lu::px((offset % 5) as i32) / Lu::px(8))
            };
            child.item.position = Xy::new_symm(Pos::Start);
        }
    }
    let bits = |rect: XyRect| Xy::new(rect.x.map(Lu::units), rect.y.map(Lu::units));
    for frame in 0..6 {
        let disabled = HORIZONTAL + LEAVES - 1;
        tree.params[disabled].node.disabled = frame == 2;
        let window = Xy::new(Lu::px(100) - Lu::from_px(0.25) * Lu::px(frame as i32), Lu::from_px(175.25));
        let scale = (frame == 4).then(|| PixelScale::new(Factor::from_f64(1.25)).unwrap());
        tree.params[VERTICAL + 1].rules.size.y = if frame == 3 { Size::Pixels(Lu::ZERO) } else { Size::Pixels(Lu::px(2)) };
        let mut fresh = tree.clone();
        fresh.layout = LayoutData::new();
        fresh.data = [NodeLayoutData::new(); N];
        for current in [&mut tree, &mut fresh] {
            current.output = [None; N];
            current.write_order.clear();
            current.layout.set_pixel_scale(scale);
            current.solve_layout(window);
        }
        let expected: Vec<_> = (0..N).filter(|&id| frame != 2 || id != disabled).collect();
        assert_eq!(fresh.write_order, expected);
        assert_eq!(tree.write_order, expected, "frame {frame}");
        assert_eq!(
            tree.output.map(|rect| rect.map(|(absolute, local)| (bits(absolute), bits(local)))),
            fresh.output.map(|rect| rect.map(|(absolute, local)| (bits(absolute), bits(local)))),
            "frame {frame}",
        );
    }
}

#[test]
fn checked_flow_replay_matches_the_full_adapter_view() {
    #[derive(Clone)]
    struct Measured {
        tree: Adapter,
        height: [Lu; 4],
        calls: [i64; 4],
    }
    impl TreeAdapter for Measured {
        type NodeId = usize;
        fn root(&self) -> usize { self.tree.root() }
        fn parent(&self, node: usize) -> Option<usize> { self.tree.parent(node) }
        fn first_child(&self, node: usize) -> Option<usize> { self.tree.first_child(node) }
        fn next_sibling(&self, node: usize) -> Option<usize> { self.tree.next_sibling(node) }
        fn node_layout_params(&self, node: usize) -> &LayoutParams { self.tree.node_layout_params(node) }
        fn node_layout_data(&self, node: usize) -> &NodeLayoutData { self.tree.node_layout_data(node) }
        fn node_layout_data_mut(&mut self, node: usize) -> &mut NodeLayoutData { self.tree.node_layout_data_mut(node) }
        fn layout_data(&mut self) -> &mut LayoutData<usize> { self.tree.layout_data() }
        fn measure_text_height(&mut self, node: usize, width: Option<Lu>) -> Lu {
            self.calls[node] += 1;
            self.height[node] + width.unwrap_or(Lu::ZERO) * Lu::from_px(0.125)
        }
        fn write_output_rect(&mut self, node: usize, absolute: XyRect, local: XyRect) {
            self.tree.write_output_rect(node, absolute, local);
        }
        fn retains_output_rects(&self) -> bool { true }
    }

    let bits = |r: XyRect| [r.x.map(Lu::units), r.y.map(Lu::units)];
    let compare_full = |tree: &Measured, window| {
        let mut full = tree.clone();
        full.tree.layout = LayoutData::new();
        full.tree.data = [NodeLayoutData::new(); 4];
        full.tree.output = [None; 4];
        full.tree.write_order.clear();
        full.solve_layout(window);
        // The retaining adapter receives only changed rectangles, in the full
        // solve's document order.
        assert!(is_subsequence(&tree.tree.write_order, &full.tree.write_order),
            "{:?} not in {:?}", tree.tree.write_order, full.tree.write_order);
        let rectangles = |tree: &Measured| tree.tree.output.map(|r| r.map(|(a, b)| (bits(a), bits(b))));
        assert_eq!(rectangles(tree), rectangles(&full));
    };
    for mode in [
        ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: Lu::from_px(0.75), lines: Some(craft_layout::Lines::new(Lu::ONE)) },
    ] {
        let window = Xy::new(Lu::px(41), Lu::ZERO);
        let mut tree = Measured {
            tree: Adapter {
                parent: [None, Some(0), Some(0), None],
                first: [Some(1), None, None, None],
                next: [None, Some(2), None, None],
                ..Adapter::default()
            },
            height: [Lu::ZERO, Lu::from_px(7.25), Lu::from_px(12.5), Lu::px(4)],
            calls: [0; 4],
        };
        tree.tree.params[0] = LayoutParams {
            rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), ..LayoutParams::DEFAULT.rules },
            layout: ChildrenParams { arrangement: mode, ..LayoutParams::DEFAULT.layout },
            ..LayoutParams::DEFAULT
        };
        for leaf in &mut tree.tree.params[1..] {
            leaf.rules.size = Xy::new(Size::Pixels(Lu::from_px(10.25)), Size::FitContent);
            leaf.measure.text = TextContent::Wrapping;
        }
        tree.solve_layout(window);

        tree.calls = [0; 4];
        tree.tree.write_order.clear();
        tree.height[1] = Lu::from_px(11.5);
        tree.register_content_change(1);
        assert!(matches!(tree.solve_layout_incremental(window), Ok(_)), "{mode:?}");
        assert_eq!(tree.calls, [0, 1, 0, 0], "{mode:?}");
        compare_full(&tree, window);

        tree.tree.write_order.clear();
        tree.height[1] = Lu::px(3);
        tree.register_content_change(1);
        tree.register_content_change(1);
        assert!(matches!(tree.solve_layout_incremental_checked(window), Ok(_)), "{mode:?}");
        compare_full(&tree, window);

        let negative_zero = Xy::new(Lu::px(41), Lu::ZERO);
        tree.tree.write_order.clear();
        tree.height[1] = Lu::from_px(8.25);
        tree.register_content_change(1);
        assert!(matches!(tree.solve_layout_incremental_checked(negative_zero), Ok(_)), "{mode:?}");
        compare_full(&tree, negative_zero);

        tree.tree.write_order.clear();
        tree.tree.parent[3] = Some(0);
        tree.tree.next[2] = Some(3);
        tree.register_child_attached(3).unwrap();
        assert!(matches!(tree.solve_layout_incremental_checked(negative_zero), Ok(_)), "{mode:?}");
        compare_full(&tree, negative_zero);
    }

    // A Stack root can contain flowing rows. A resize must remeasure the leaf
    // with a new width, while a fixed-width neighbor can keep its measurement.
    let mut tree = Measured {
        tree: Adapter {
            parent: [None, Some(0), Some(1), Some(1)],
            first: [Some(1), Some(2), None, None],
            next: [None, None, Some(3), None],
            ..Adapter::default()
        },
        height: [Lu::ZERO, Lu::ZERO, Lu::from_px(7.25), Lu::from_px(12.5)],
        calls: [0; 4],
    };
    tree.tree.params[0].layout.arrangement = ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None };
    tree.tree.params[1] = LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: Lu::from_px(0.75), lines: Some(craft_layout::Lines::new(Lu::ONE)) }, ..LayoutParams::DEFAULT.layout },
        ..LayoutParams::DEFAULT
    };
    tree.tree.params[2].rules.size = Xy::new(Size::Frac(Factor::HALF), Size::FitContent);
    tree.tree.params[3].rules.size = Xy::new(Size::Pixels(Lu::from_px(14.5)), Size::FitContent);
    tree.tree.params[2].measure.text = TextContent::Wrapping;
    tree.tree.params[3].measure.text = TextContent::Wrapping;
    tree.solve_layout(Xy::new(Lu::px(41), Lu::px(120)));
    // The leaf is measured at each new width. Returning to a width it was
    // measured at reuses that measurement.
    for (width, calls) in [(Lu::from_px(23.5), 1), (Lu::px(75), 1), (Lu::from_px(23.5), 0)] {
        let window = Xy::new(width, Lu::px(120));
        tree.calls = [0; 4];
        tree.tree.write_order.clear();
        assert!(matches!(tree.solve_layout_incremental(window), Ok(_)));
        assert_eq!(tree.calls, [0, 0, calls, 0]);
        compare_full(&tree, window);
    }
}

#[test]
fn flow_replay_publishes_exact_rounded_rectangles_in_document_order() {
    let scale = PixelScale::new(Factor::from_f64(1.25)).unwrap();
    let bits = |r: XyRect| [r.x.map(Lu::units), r.y.map(Lu::units)];
    let modes = [
        ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::SpaceAround, spacing: Lu::from_px(0.75), lines: Some(craft_layout::Lines::new(Lu::from_px(2.125))) },
    ];
    for mode in modes {
        for retained in [false, true] {
            let mut tree = Adapter::<7> {
                root: 0, retained,
                parent: [None, Some(0), Some(0), Some(1), Some(1), Some(1), Some(1)],
                first: [Some(1), Some(3), None, None, None, None, None],
                next: [None, Some(2), None, Some(4), Some(5), Some(6), None],
                params: [LayoutParams::DEFAULT; 7], data: [NodeLayoutData::new(); 7],
                layout: LayoutData::new(), output: [None; 7], measurements: 0,
                writes: [0; 7], write_order: Vec::new(),
            };
            tree.params[1] = LayoutParams {
                rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), padding: Xy::new([Lu::from_px(0.125); 2], [Lu::ZERO; 2]), ..LayoutParams::DEFAULT.rules },
                layout: ChildrenParams { arrangement: mode, origin_flipped: Xy::new(true, false), ..LayoutParams::DEFAULT.layout },
                item: ItemParams { position: Xy::new(Pos::Pixels(Lu::from_px(3.25)), Pos::Pixels(Lu::from_px(5.75))), anchor: Xy::new_symm(Anchor::Start), ..LayoutParams::DEFAULT.item },
                ..LayoutParams::DEFAULT
            };
            tree.params[2].rules.size = Xy::new_symm(Size::Pixels(Lu::from_px(9.25)));
            for (id, width, height) in [(3, Lu::from_px(13.25), Lu::ZERO), (4, Lu::from_px(11.5), Lu::from_px(7.25)), (5, Lu::from_px(15.25), Lu::from_px(12.5))] {
                tree.params[id].rules.size = Xy::new(Size::Pixels(width), Size::Pixels(height));
                tree.params[id].item.margin.y = [Margin::px(Lu::px(id as i32) * Lu::HALF).unwrap(), Margin::px(Lu::from_px(-0.75)).unwrap()];
            }
            tree.params[6].rules.size = Xy::new_symm(Size::Pixels(Lu::from_px(2.75)));
            tree.params[6].item.free_placement = true;
            tree.layout.set_pixel_scale(Some(scale));
            let mut window = Xy::new(Lu::from_px(42.25), Lu::px(90));
            tree.solve_layout(window);

            for frame in 0..3 {
                let previous = tree.output;
                tree.write_order.clear();
                match frame {
                    0 => {
                        let old = tree.params[4];
                        tree.params[4].rules.size.x = Size::Pixels(Lu::from_px(16.5));
                        tree.register_node_change(4, &old);
                    }
                    1 => window.x = Lu::from_px(28.75),
                    _ => {
                        tree.first[1] = Some(4);
                        tree.next[4] = Some(3);
                        tree.next[3] = Some(5);
                        tree.register_children_change(1);
                    }
                }
                let outcome = tree.solve_layout_incremental(window);
                assert!(matches!(outcome, Ok(_)), "{mode:?} {frame}: {outcome:?}");
                assert_ne!(tree.output, previous);

                let mut fresh = tree.clone();
                fresh.layout = LayoutData::new();
                fresh.layout.set_pixel_scale(Some(scale));
                fresh.data = [NodeLayoutData::new(); 7];
                fresh.output = [None; 7];
                fresh.write_order.clear();
                fresh.solve_layout(window);
                // Writes follow document order. A retaining adapter receives
                // only the rectangles that changed.
                if retained {
                    assert!(is_subsequence(&tree.write_order, &fresh.write_order), "{mode:?} {frame}: {:?} not in {:?}", tree.write_order, fresh.write_order);
                } else {
                    assert_eq!(tree.write_order, fresh.write_order, "{mode:?} {retained} {frame}");
                }
                let rectangles = |tree: &Adapter<7>| tree.output.map(|r| r.map(|(absolute, local)| (bits(absolute), bits(local))));
                assert_eq!(rectangles(&tree), rectangles(&fresh), "{mode:?} {retained} {frame}");
            }
        }
    }
}

#[test]
fn width_grid_updates_a_fixed_cross_stack_around_ready_intrinsic_leaves() {
    const N: usize = 6;
    let mut params = [LayoutParams::DEFAULT; N];
    params[0].layout.arrangement = ChildrenLayout::Sequence {
        axis: Axis::Y,
        arrange: Arrange::Start,
        spacing: Lu::from_px(2.25),
        lines: None,
    };
    params[0].rules.padding.x = [Lu::from_px(3.5), Lu::from_px(1.25)];
    params[1].layout.arrangement = ChildrenLayout::Grid {
        main_axis: Axis::X, columns: MainAxisCellSize::Width(Lu::px(20)),
        spacing_x: Lu::from_px(3.25), spacing_y: Lu::px(4), backfill: false, lanes: false
    };
    params[1].rules.size.y = Size::FitContent;
    params[1].rules.padding.x = [Lu::HALF, Lu::from_px(1.75)];
    params[2].rules.size.y = Size::Pixels(Lu::px(10));
    params[2].layout.arrangement = ChildrenLayout::Sequence {
        axis: Axis::X,
        arrange: Arrange::SpaceBetween,
        spacing: Lu::from_px(1.375),
        lines: None,
    };
    params[3].rules.size = Xy::new(Size::FitContent, Size::Pixels(Lu::from_px(3.5)));
    params[3].measure.image = Some(Xy::new(Lu::from_px(6.25), Lu::ZERO));
    params[4].rules.size.y = Size::Pixels(Lu::px(8));
    params[4].layout.arrangement = ChildrenLayout::Sequence {
        axis: Axis::X,
        arrange: Arrange::Start,
        spacing: Lu::px(2),
        lines: Some(craft_layout::Lines::new(Lu::ONE)),
    };
    params[5].rules.size = Xy::new(Size::FitContent, Size::Pixels(Lu::from_px(4.25)));
    params[5].measure.image = Some(Xy::new(Lu::from_px(4.125), Lu::ZERO));
    let mut tree = Adapter::<N> {
        root: 0,
        parent: [None, Some(0), Some(1), Some(2), Some(0), Some(2)],
        first: [Some(1), Some(2), Some(3), None, None, None],
        next: [None, Some(4), None, Some(5), None, None],
        params,
        data: [NodeLayoutData::new(); N],
        layout: LayoutData::new(),
        output: [None; N],
        measurements: 0,
        writes: [0; N],
        write_order: Vec::new(),
        retained: true,
    };
    tree.solve_layout(Xy::new(Lu::from_px(94.5), Lu::px(100)));
    for (width, changed_image) in [
        (Lu::from_px(88.25), false), (Lu::px(56), false), (Lu::from_px(94.5), true), (Lu::from_px(88.25), false),
    ] {
        if changed_image {
            let old = tree.params[5];
            tree.params[5].measure.image = Some(Xy::new(Lu::from_px(2.75), Lu::ZERO));
            tree.register_node_change(5, &old);
        }
        let before = tree.output[2].unwrap().0;
        let outcome = tree.solve_layout_incremental_checked(Xy::new(width, Lu::px(100)));
        assert!(matches!(outcome, Ok(BatchLayoutStats { computed: 1.., .. })), "{outcome:?}");
        assert_ne!(tree.output[2].unwrap().0, before);
    }
}

/// `part` appears in `whole` in the same order.
fn is_subsequence(part: &[usize], whole: &[usize]) -> bool {
    let mut rest = whole.iter();
    part.iter().all(|node| rest.any(|other| other == node))
}
