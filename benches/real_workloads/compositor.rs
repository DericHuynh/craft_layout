use craft_layout::{BoxRules, ChildrenParams, ItemParams, Measure, NodeParams};
use craft_layout::Factor;
use craft_layout::{
    Anchor, Arrange, Axis, ChildId, ChildrenLayout, Destination, LayoutParams, LayoutTree, NodeId,
    PixelScale, Pos, Size, TextContent, WindowOverflow, Xy,
};

use super::Case;
use craft_layout::Lu;

pub(super) fn cases() -> Vec<Case> {
    vec![tiled_workspace(), floating_workspace()]
}

fn stack(axis: Axis, spacing: Lu, padding: Lu) -> LayoutParams {
    LayoutParams {
        rules: BoxRules { padding: Xy::new_symm([padding, padding]), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams {
            arrangement: ChildrenLayout::Sequence {
                axis,
                spacing,
                arrange: Arrange::Start,
                lines: None,
            },
            ..LayoutParams::DEFAULT.layout
        },
        item: ItemParams { position: Xy::new_symm(Pos::Start), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    }
}

fn add(tree: &mut LayoutTree<String>, parent: &NodeId, params: LayoutParams) -> ChildId {
    tree.add_node(parent, params)
        .expect("valid compositor fixture")
}

fn label(tree: &mut LayoutTree<String>, parent: &NodeId, text: impl Into<String>) {
    let params = LayoutParams {
        rules: BoxRules { size: Xy::new_symm(Size::FitContent), ..LayoutParams::DEFAULT.rules },
        measure: Measure { text: TextContent::Fixed, ..LayoutParams::DEFAULT.measure },
        ..LayoutParams::DEFAULT
    };
    tree.add_node_with_context(parent, params, text.into())
        .expect("valid compositor label");
}

fn panel(tree: &mut LayoutTree<String>, parent: &NodeId) {
    let bar = add(
        tree,
        parent,
        LayoutParams {
            rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(34))), ..(stack(Axis::X, Lu::px(9), Lu::px(7))).rules },
            ..stack(Axis::X, Lu::px(9), Lu::px(7))
        },
    );
    for workspace in 1..=6 {
        label(tree, &bar, format!("[{workspace}]"));
    }
    add(tree, &bar, LayoutParams::DEFAULT);
    for status in ["Ethernet", "Battery 84%", "14:25"] {
        label(tree, &bar, status);
    }
}

fn decorate(tree: &mut LayoutTree<String>, window: &NodeId, title: String) {
    let bar = add(
        tree,
        window,
        LayoutParams {
            rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(24))), ..(stack(Axis::X, Lu::px(5), Lu::px(4))).rules },
            ..stack(Axis::X, Lu::px(5), Lu::px(4))
        },
    );
    label(tree, &bar, title);
    add(tree, &bar, LayoutParams::DEFAULT);
    for _ in 0..3 {
        add(
            tree,
            &bar,
            LayoutParams {
                rules: BoxRules { size: Xy::new_symm(Size::Pixels(Lu::px(9))), ..LayoutParams::DEFAULT.rules },
                ..LayoutParams::DEFAULT
            },
        );
    }
    // The client content is a single surface from the compositor's perspective.
    add(tree, window, LayoutParams::DEFAULT);
}

fn set_position(params: &mut LayoutParams, x: Lu, y: Lu) {
    params.item.position = Xy::new(Pos::Pixels(x), Pos::Pixels(y));
}

fn tiled_workspace() -> Case {
    const WEIGHTS: [Factor; 6] = [Factor::from_f64(1.20), Factor::from_f64(1.45), Factor::from_f64(1.25), Factor::from_f64(0.95), Factor::from_f64(1.15), Factor::ONE];
    let mut tree = LayoutTree::new();
    tree.set_pixel_scale(Some(
        PixelScale::try_from(Factor::from_f64(1.25)).expect("valid fractional scale"),
    ));
    let root = tree.root();
    tree.update_node_params(&root, stack(Axis::Y, Lu::ZERO, Lu::ZERO))
        .expect("live compositor root");
    panel(&mut tree, &root);

    let workspace = add(&mut tree, &root, stack(Axis::X, Lu::from_px(7.5), Lu::from_px(6.5)));
    let columns: [ChildId; 4] =
        std::array::from_fn(|_| add(&mut tree, &workspace, stack(Axis::Y, Lu::from_px(5.5), Lu::ZERO)));
    let apps = [
        "Terminal", "Editor", "Browser", "Files", "Preview", "Monitor",
    ];
    let windows: [[ChildId; 6]; 4] = std::array::from_fn(|column| {
        std::array::from_fn(|row| {
            let window = add(&mut tree, &columns[column], stack(Axis::Y, Lu::ZERO, Lu::ZERO));
            decorate(&mut tree, &window, format!("{} {}", apps[row], column + 1));
            window
        })
    });

    let dock = add(
        &mut tree,
        &root,
        LayoutParams {
            rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(34))), ..LayoutParams::DEFAULT.rules },
            layout: ChildrenParams {
                arrangement: ChildrenLayout::Sequence {
                    axis: Axis::X,
                    spacing: Lu::px(7),
                    arrange: Arrange::Center,
                    lines: None,
                },
                ..LayoutParams::DEFAULT.layout
            },
            ..LayoutParams::DEFAULT
        },
    );
    for _ in 0..8 {
        add(
            &mut tree,
            &dock,
            LayoutParams {
                rules: BoxRules { size: Xy::new_symm(Size::Pixels(Lu::px(24))), ..LayoutParams::DEFAULT.rules },
                ..LayoutParams::DEFAULT
            },
        );
    }

    let viewport = Xy::new(Lu::from_px(1600.5), Lu::from_px(900.25));
    let split = windows[0][0].clone();
    Case {
        name: "compositor/tiled_split_resize",
        period: WEIGHTS.len(),
        tree,
        viewport,
        edit: Box::new(move |tree, frame| {
            let phase = frame % WEIGHTS.len();
            let mut params = *tree.params(&split).expect("live tiling split");
            params.item.fill_weight = WEIGHTS[phase];
            tree.update_node_params(&split, params)
                .expect("resize tiling split");
            if phase < 3 {
                Xy::new(Lu::from_px(1440.25), Lu::from_px(900.25))
            } else {
                viewport
            }
        }),
    }
}

fn floating_workspace() -> Case {
    const DRAG: [(Lu, Lu); 8] = [
        (Lu::from_px(464.25), Lu::from_px(229.5)),
        (Lu::from_px(575.5), Lu::from_px(280.25)),
        (Lu::from_px(737.25), Lu::from_px(352.75)),
        (Lu::from_px(1035.5), Lu::from_px(529.25)),
        (Lu::from_px(1052.75), Lu::from_px(605.5)),
        (Lu::from_px(897.25), Lu::from_px(474.25)),
        (Lu::from_px(644.75), Lu::from_px(321.5)),
        (Lu::from_px(436.25), Lu::from_px(201.5)),
    ];
    let mut tree = LayoutTree::new();
    tree.set_pixel_scale(Some(
        PixelScale::try_from(Factor::from_f64(1.5)).expect("valid fractional scale"),
    ));
    let root = tree.root();
    let surface_layer = add(&mut tree, &root, LayoutParams::DEFAULT);
    let windows: [ChildId; 18] = std::array::from_fn(|index| {
        let mut params = LayoutParams {
            rules: BoxRules {
                size: Xy::new(
                    Size::Pixels(Lu::px(420) + Lu::px((index % 3) as i32) * Lu::from_px(36.25)),
                    Size::Pixels(Lu::px(280) + Lu::px((index % 4) as i32) * Lu::from_px(18.5)),
                ),
                ..(stack(Axis::Y, Lu::ZERO, Lu::ZERO)).rules
            },
            item: ItemParams { anchor: Xy::new_symm(Anchor::Start), window_overflow: Xy::new_symm(WindowOverflow::Clamp), ..(stack(Axis::Y, Lu::ZERO, Lu::ZERO)).item },
            ..stack(Axis::Y, Lu::ZERO, Lu::ZERO)
        };
        set_position(
            &mut params,
            Lu::from_px(90.25) + Lu::px((index * 173 % 850) as i32),
            Lu::from_px(55.5) + Lu::px((index * 73 % 475) as i32),
        );
        let window = add(&mut tree, &surface_layer, params);
        decorate(&mut tree, &window, format!("Client {}", index + 1));
        window
    });

    let overlay = add(&mut tree, &root, LayoutParams::DEFAULT);
    panel(&mut tree, &overlay);
    let popup = add(
        &mut tree,
        &overlay,
        LayoutParams {
            rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(210)), Size::Pixels(Lu::px(105))), ..(stack(Axis::Y, Lu::px(5), Lu::px(8))).rules },
            item: ItemParams { anchor: Xy::new_symm(Anchor::Start), window_overflow: Xy::new_symm(WindowOverflow::Flip), ..(stack(Axis::Y, Lu::px(5), Lu::px(8))).item },
            node: NodeParams { disabled: true, ..(stack(Axis::Y, Lu::px(5), Lu::px(8))).node },
            ..stack(Axis::Y, Lu::px(5), Lu::px(8))
        },
    );
    for item in ["Move to workspace", "Always on top", "Close window"] {
        label(&mut tree, &popup, item);
    }

    let viewport = Xy::new(Lu::px(1440), Lu::px(900));
    let dragged = windows[2].clone();
    let following = windows[3].clone();
    Case {
        name: "compositor/floating_drag_and_raise",
        period: DRAG.len(),
        tree,
        viewport,
        edit: Box::new(move |tree, frame| {
            let phase = frame % DRAG.len();
            let (x, y) = DRAG[phase];
            let mut params = *tree.params(&dragged).expect("live dragged surface");
            set_position(&mut params, x, y);
            tree.update_node_params(&dragged, params)
                .expect("move floating surface");

            if phase == 0 {
                tree.move_node(&dragged, Destination::LastChildOf(&surface_layer))
                    .expect("raise surface");
            } else if phase == 4 {
                tree.move_node(&dragged, Destination::Before(&following))
                    .expect("restore surface order");
            }

            let show_popup = (1..6).contains(&phase);
            let mut params = *tree.params(&popup).expect("live compositor menu");
            if show_popup || !params.node.disabled {
                params.node.disabled = !show_popup;
                if show_popup {
                    set_position(&mut params, x + Lu::from_px(205.25), y + Lu::from_px(194.5));
                }
                tree.update_node_params(&popup, params)
                    .expect("update compositor menu");
            }
            viewport
        }),
    }
}
