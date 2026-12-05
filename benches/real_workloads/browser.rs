use craft_layout::{BoxRules, ChildrenParams, ItemParams, Measure, NodeParams};
use craft_layout::{
    Arrange, Axis, ChildId, ChildrenLayout, LayoutParams, LayoutTree, MainAxisCellSize, Margin,
    NodeId, Pos, Size, TextContent, Xy,
};

use super::Case;
use craft_layout::Lu;

pub(super) fn cases() -> Vec<Case> {
    vec![article(), catalog()]
}

fn wrapping_text(width: Size) -> LayoutParams {
    LayoutParams {
        rules: BoxRules { size: Xy::new(width, Size::FitContent), ..LayoutParams::DEFAULT.rules },
        measure: Measure { text: TextContent::Wrapping, ..LayoutParams::DEFAULT.measure },
        item: ItemParams { position: Xy::new_symm(Pos::Start), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    }
}

fn stack(axis: Axis, spacing: Lu, size: Xy<Size>) -> LayoutParams {
    LayoutParams {
        rules: BoxRules { size, ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams {
            arrangement: ChildrenLayout::Sequence {
                axis,
                arrange: Arrange::Start,
                spacing,
                lines: None,
            },
            ..LayoutParams::DEFAULT.layout
        },
        item: ItemParams { position: Xy::new_symm(Pos::Start), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    }
}

fn add_text(
    tree: &mut LayoutTree<String>,
    parent: &NodeId,
    params: LayoutParams,
    text: String,
) -> ChildId {
    tree.add_node_with_context(parent, params, text).unwrap()
}

fn margin(value: Lu) -> Margin {
    Margin::px(value).unwrap()
}

fn article() -> Case {
    const SECTIONS: &[&str] = &[
        "The route before reconstruction",
        "A five-minute transfer",
        "A missing link at the river",
        "What the ridership counts showed",
        "The station in winter",
        "The café beside the works",
        "Access by bicycle",
        "Changing the signal sequence",
        "Testing the passenger information",
        "The first weekend closure",
        "Loading bays and deliveries",
        "What changed for commuters",
        "The quieter crossing",
        "The cost of the temporary stops",
        "Measuring the new timetable",
        "Following the late train",
        "Lessons from the pilot",
        "What opens next spring",
    ];
    const PARAGRAPHS: &[&str] = &[
        "The project team spent a week watching riders cross the street between platforms. A transfer looked straightforward on the map, but a delayed bus meant that passengers could miss the next train by the time they reached the signal.",
        "The published timetable included recovery time at the terminal. On busy afternoons that time disappeared before the vehicle reached the river, leaving little room for a wheelchair boarding or a queue at the temporary crossing.",
        "Engineers kept the existing brick shelter and moved the ticket machine closer to the entrance. That left a wider path through the station without taking away the bench that riders used while waiting for the evening service.",
        "During the final weekend of work, volunteers placed signs at street corners and met the first arriving buses. The revised route was marked on a different colour so riders could tell a detour from a permanent change.",
        "Near the station, the café moved its outdoor tables while contractors cleared the loading bay. A sign reading “entrée côté rue” helped visitors find the door during the work, and the early deliveries continued through the side entrance.",
        "The trial added two minutes to the scheduled journey, but the drivers reported fewer queues at the junction. The city will publish a fresh count after the school term begins, when it can compare the same weeks in both years.",
        "People who relied on the earlier stop asked for a shelter and better lighting. The temporary platform could accommodate those changes without moving the boarding point again, preserving the directions already printed on the local map.",
        "The team separated the footpath and cycle lane with a low divider rather than a raised curb. At the market crossing the divider stops early, leaving room for riders to slow down before turning into the bicycle parking area.",
        "One resident brought notes from trips taken at three different times of day. Her records showed that the delay came from the signal at the end of the bridge, where people arriving on foot had to wait through a full cycle.",
    ];
    const ORIGINAL: &str = "The first station count covered three workdays. A second count will follow once the market reopens.";
    const UPDATED: &str = "The first station count covered three workdays. Since then, the team added a weekend count and compared the boarding totals with the last full month before construction. The Saturday figures showed that most visitors arrived between ten and noon, while weekday arrivals were spread across both directions of travel. The city will repeat the count when the market reopens and publish a separate table for riders using the accessible entrance. That will help distinguish a change in the service from the shorter route to the platform.";
    const FRAMES: [(Lu, bool); 6] = [
        (Lu::px(1080), true),
        (Lu::px(1080), false),
        (Lu::px(412), false),
        (Lu::px(412), true),
        (Lu::px(768), true),
        (Lu::px(1080), false),
    ];

    let mut tree = LayoutTree::with_capacity(1 + 6 + SECTIONS.len() * 5).unwrap();
    let root = tree.root();
    tree.update_node_params(
        &root,
        LayoutParams {
            layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None }, ..LayoutParams::DEFAULT.layout },
            ..LayoutParams::DEFAULT
        },
    )
    .unwrap();
    // CSS block flow, lowered by `craft_css` once the page is built.
    let mut flow = craft_css::BlockFlow::new();
    flow.container(&root);
    add_text(
        &mut tree,
        &root,
        LayoutParams {
            rules: BoxRules { padding: Xy::new([Lu::px(20); 2], [Lu::px(14); 2]), ..(wrapping_text(Size::Fill)).rules },
            ..wrapping_text(Size::Fill)
        },
        "City transport journal  /  Local reporting".into(),
    );
    let article = tree
        .add_node(
            &root,
            LayoutParams {
                rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), max: Xy::new(Some(Size::Pixels(Lu::px(760))), None), padding: Xy::new([Lu::px(24); 2], [Lu::px(16); 2]), ..LayoutParams::DEFAULT.rules },
                layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None }, ..LayoutParams::DEFAULT.layout },
                item: ItemParams { margin: Xy::new([Margin::ZERO; 2], [margin(Lu::px(18)), margin(Lu::px(32))]), ..LayoutParams::DEFAULT.item },
                ..LayoutParams::DEFAULT
            },
        )
        .unwrap();
    flow.container(&article);
    flow.auto_margins(&article, [true, true]);
    add_text(
        &mut tree,
        &article,
        LayoutParams {
            rules: BoxRules { padding: Xy::new([Lu::ZERO; 2], [Lu::px(8); 2]), ..(wrapping_text(Size::Fill)).rules },
            ..wrapping_text(Size::Fill)
        },
        "How a new crossing changed the journey across town".into(),
    );
    add_text(
        &mut tree,
        &article,
        wrapping_text(Size::Fill),
        "A field report on the station rebuild and the small changes that made daily trips easier."
            .into(),
    );
    tree.add_node(
        &article,
        LayoutParams {
            rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(220))), ..LayoutParams::DEFAULT.rules },
            item: ItemParams { margin: Xy::new([Margin::ZERO; 2], [margin(Lu::px(16)); 2]), ..LayoutParams::DEFAULT.item },
            ..LayoutParams::DEFAULT
        },
    )
    .unwrap();

    let mut editable = None;
    for (index, heading) in SECTIONS.iter().enumerate() {
        let section = tree
            .add_node(
                &article,
                LayoutParams {
                    rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), ..LayoutParams::DEFAULT.rules },
                    layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None }, ..LayoutParams::DEFAULT.layout },
                    item: ItemParams { margin: Xy::new([Margin::ZERO; 2], [margin(Lu::px(15)), margin(Lu::px(10))]), ..LayoutParams::DEFAULT.item },
                    ..LayoutParams::DEFAULT
                },
            )
            .unwrap();
        flow.container(&section);
        add_text(
            &mut tree,
            &section,
            LayoutParams {
                rules: BoxRules { padding: Xy::new([Lu::ZERO; 2], [Lu::px(5); 2]), ..(wrapping_text(Size::Fill)).rules },
                ..wrapping_text(Size::Fill)
            },
            (*heading).into(),
        );
        for paragraph in 0..3 {
            let is_editable = index == 8 && paragraph == 1;
            let text = if is_editable {
                ORIGINAL
            } else {
                PARAGRAPHS[(index * 3 + paragraph) % PARAGRAPHS.len()]
            };
            let node = add_text(
                &mut tree,
                &section,
                LayoutParams {
                    item: ItemParams { margin: Xy::new([Margin::ZERO; 2], [margin(Lu::px(8)), margin(Lu::px(10))]), ..(wrapping_text(Size::Fill)).item },
                    ..wrapping_text(Size::Fill)
                },
                text.into(),
            );
            if is_editable {
                editable = Some(node);
            }
        }
    }
    add_text(
        &mut tree,
        &article,
        LayoutParams {
            item: ItemParams { margin: Xy::new([Margin::ZERO; 2], [margin(Lu::px(18)), Margin::ZERO]), ..(wrapping_text(Size::Fill)).item },
            ..wrapping_text(Size::Fill)
        },
        "The next passenger count will appear in the June edition.".into(),
    );
    let editable = editable.unwrap();
    flow.lower(&mut tree).unwrap();
    let mut revised = false;

    Case {
        name: "browser/article_reflow",
        period: FRAMES.len(),
        tree,
        viewport: Xy::new(Lu::px(1080), Lu::px(900)),
        edit: Box::new(move |tree, frame| {
            let (width, next_revision) = FRAMES[frame % FRAMES.len()];
            if revised != next_revision {
                let text = if next_revision { UPDATED } else { ORIGINAL };
                tree.update_node_context(&editable, Some(text.into()))
                    .unwrap();
                revised = next_revision;
            }
            Xy::new(width, Lu::px(900))
        }),
    }
}

fn catalog() -> Case {
    const PRODUCT_COUNT: usize = 72;
    const FILTERS: &[&str] = &[
        "New arrivals",
        "Desk lamps",
        "Wall shelves",
        "Textiles",
        "Storage boxes",
        "For small rooms",
        "Natural materials",
        "In stock",
        "Under $50",
        "Made locally",
        "Low energy",
        "Shop all",
    ];
    const PRODUCTS: [(&str, &str); 12] = [
        (
            "Oak desk lamp",
            "A shaded task lamp with an adjustable arm and warm light for late evenings.",
        ),
        (
            "Linen cushion",
            "A woven linen cover with a hidden zipper. Available in three muted colours.",
        ),
        (
            "Birch wall shelf",
            "A shallow shelf for books, plants and small objects. Mounting hardware included.",
        ),
        (
            "Braided floor basket",
            "A soft-sided basket with two handles for blankets or laundry.",
        ),
        (
            "Ceramic reading light",
            "A low-profile lamp with a broad base and a directional shade.",
        ),
        (
            "Cedar storage tray",
            "A slim tray with a removable divider for keys and other small items.",
        ),
        (
            "Cotton throw",
            "A lightweight checked throw with a finished edge on all four sides.",
        ),
        (
            "Steel file rack",
            "A powder-coated rack with three slots for notebooks and other desk papers.",
        ),
        (
            "Felt desk mat",
            "A quiet surface for a keyboard and a mouse, with a non-slip backing.",
        ),
        (
            "Glass table light",
            "A softly frosted globe on a weighted base with an inline dimmer.",
        ),
        (
            "Canvas magazine bin",
            "A foldable bin with a hard bottom panel and stitched handles.",
        ),
        (
            "Porcelain catchall",
            "A shallow glazed dish for jewellery, coins or a set of spare keys.",
        ),
    ];
    const FRAMES: [(Lu, bool); 6] = [
        (Lu::px(1280), true),
        (Lu::px(1280), false),
        (Lu::px(768), false),
        (Lu::px(768), true),
        (Lu::px(412), true),
        (Lu::px(1280), false),
    ];

    let mut tree = LayoutTree::with_capacity(5 + FILTERS.len() + PRODUCT_COUNT * 7).unwrap();
    let root = tree.root();
    tree.update_node_params(
        &root,
        LayoutParams {
            rules: BoxRules { padding: Xy::new([Lu::px(24); 2], [Lu::px(16); 2]), ..(stack(Axis::Y, Lu::px(16), Xy::new_symm(Size::Fill))).rules },
            ..stack(Axis::Y, Lu::px(16), Xy::new_symm(Size::Fill))
        },
    )
    .unwrap();
    add_text(
        &mut tree,
        &root,
        LayoutParams {
            rules: BoxRules { padding: Xy::new([Lu::ZERO; 2], [Lu::px(10); 2]), ..(wrapping_text(Size::Fill)).rules },
            ..wrapping_text(Size::Fill)
        },
        "Birch & Clay  /  Home and desk collection".into(),
    );
    let filters = tree
        .add_node(
            &root,
            LayoutParams {
                rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), ..LayoutParams::DEFAULT.rules },
                layout: ChildrenParams {
                    arrangement: ChildrenLayout::Sequence {
                        axis: Axis::X,
                        arrange: Arrange::Start,
                        spacing: Lu::px(8),
                        lines: Some(craft_layout::Lines::new(Lu::px(8))),
                    },
                    ..LayoutParams::DEFAULT.layout
                },
                ..LayoutParams::DEFAULT
            },
        )
        .unwrap();
    let badge = LayoutParams {
        rules: BoxRules { size: Xy::new(Size::FitContent, Size::Pixels(Lu::px(30))), padding: Xy::new([Lu::px(9); 2], [Lu::ZERO; 2]), ..LayoutParams::DEFAULT.rules },
        measure: Measure { text: TextContent::Fixed, ..LayoutParams::DEFAULT.measure },
        item: ItemParams { position: Xy::new_symm(Pos::Start), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    };
    for title in FILTERS {
        add_text(&mut tree, &filters, badge, (*title).into());
    }
    let result_count = add_text(
        &mut tree,
        &root,
        wrapping_text(Size::Fill),
        "72 products".into(),
    );
    let grid = tree
        .add_node(
            &root,
            LayoutParams {
                rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), ..LayoutParams::DEFAULT.rules },
                layout: ChildrenParams {
                    arrangement: ChildrenLayout::Grid {
                        main_axis: Axis::X,
                        columns: MainAxisCellSize::Width(Lu::px(214)),
                        spacing_x: Lu::px(14),
                        spacing_y: Lu::px(14),
                        backfill: false, lanes: false
                    },
                    ..LayoutParams::DEFAULT.layout
                },
                item: ItemParams { position: Xy::new_symm(Pos::Start), ..LayoutParams::DEFAULT.item },
                ..LayoutParams::DEFAULT
            },
        )
        .unwrap();
    let card_style = LayoutParams {
        rules: BoxRules { padding: Xy::new([Lu::px(12); 2], [Lu::px(12); 2]), ..(stack(Axis::Y, Lu::px(8), Xy::new(Size::Fill, Size::FitContent))).rules },
        ..stack(Axis::Y, Lu::px(8), Xy::new(Size::Fill, Size::FitContent))
    };
    let mut unavailable = Vec::with_capacity(PRODUCT_COUNT / 3);
    for index in 0..PRODUCT_COUNT {
        let (title, description) = PRODUCTS[index % PRODUCTS.len()];
        let card = tree.add_node(&grid, card_style).unwrap();
        tree.add_node(
            &card,
            LayoutParams {
                rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(126) + Lu::px((index % 3) as i32) * Lu::px(12))), ..LayoutParams::DEFAULT.rules },
                ..LayoutParams::DEFAULT
            },
        )
        .unwrap();
        add_text(&mut tree, &card, wrapping_text(Size::Fill), title.into());
        add_text(
            &mut tree,
            &card,
            wrapping_text(Size::Fill),
            description.into(),
        );
        let price_row = tree
            .add_node(
                &card,
                LayoutParams {
                    rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(22))), ..LayoutParams::DEFAULT.rules },
                    layout: ChildrenParams {
                        arrangement: ChildrenLayout::Sequence {
                            axis: Axis::X,
                            arrange: Arrange::SpaceBetween,
                            spacing: Lu::px(8),
                            lines: None,
                        },
                        ..LayoutParams::DEFAULT.layout
                    },
                    item: ItemParams { position: Xy::new_symm(Pos::Start), ..LayoutParams::DEFAULT.item },
                    ..LayoutParams::DEFAULT
                },
            )
            .unwrap();
        let price_style = LayoutParams {
            rules: BoxRules { size: Xy::new(Size::FitContent, Size::Pixels(Lu::px(22))), ..LayoutParams::DEFAULT.rules },
            measure: Measure { text: TextContent::Fixed, ..LayoutParams::DEFAULT.measure },
            ..LayoutParams::DEFAULT
        };
        add_text(
            &mut tree,
            &price_row,
            price_style,
            format!("${}.00", 18 + index % 27 * 3),
        );
        let in_stock = index % 3 != 1;
        add_text(
            &mut tree,
            &price_row,
            price_style,
            if in_stock { "In stock" } else { "Backorder" }.into(),
        );
        if !in_stock {
            unavailable.push(card);
        }
    }
    let mut filtered = false;

    Case {
        name: "browser/product_catalog",
        period: FRAMES.len(),
        tree,
        viewport: Xy::new(Lu::px(1280), Lu::px(840)),
        edit: Box::new(move |tree, frame| {
            let (width, in_stock_only) = FRAMES[frame % FRAMES.len()];
            if filtered != in_stock_only {
                for card in &unavailable {
                    tree.update_node_params(
                        card,
                        LayoutParams {
                            node: NodeParams { disabled: in_stock_only, ..card_style.node },
                            ..card_style
                        },
                    )
                    .unwrap();
                }
                let label = if in_stock_only {
                    "48 products in stock"
                } else {
                    "72 products"
                };
                tree.update_node_context(&result_count, Some(label.into()))
                    .unwrap();
                filtered = in_stock_only;
            }
            Xy::new(width, Lu::px(840))
        }),
    }
}
