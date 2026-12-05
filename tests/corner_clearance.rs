//! A child's own padding counts toward clearing its parent's corners
//! (`LayoutParams::children_clearance`, `GEOMETRY.md` §4): its content, not
//! its box, must miss the curve. Padded rows and pictures sit flush to a
//! corner-avoiding card, and only their backgrounds reach into its corners,
//! which the card's shape clips.

use craft_layout::*;


const WINDOW: Xy<Lu> = Xy::new(Lu::px(640), Lu::px(480));

fn fixed(w: Lu, h: Lu) -> LayoutParams {
    LayoutParams { rules: BoxRules { size: Xy::new(Size::Pixels(w), Size::Pixels(h)), ..LayoutParams::DEFAULT.rules }, item: ItemParams { position: Xy::new_symm(Pos::Start), anchor: Xy::new(Anchor::Start, Anchor::Start), ..LayoutParams::DEFAULT.item }, ..LayoutParams::DEFAULT }
}

fn card(containment: Containment, radius: Lu, width: Lu, height: Size) -> LayoutParams {
    LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Pixels(width), height), ..(fixed(Lu::ZERO, Lu::ZERO)).rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None }, containment, ..(fixed(Lu::ZERO, Lu::ZERO)).layout },
        node: NodeParams { outline: Outline::Rounded([radius; 4]), ..(fixed(Lu::ZERO, Lu::ZERO)).node },
        ..fixed(Lu::ZERO, Lu::ZERO)
    }
}

/// A list row: full width, `height` tall, `padding` at its sides and
/// `vertical` above and below.
fn row(height: Lu, padding: Lu, vertical: Lu) -> LayoutParams {
    LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(height)), padding: Xy::new([padding, padding], [vertical, vertical]), ..(fixed(Lu::ZERO, Lu::ZERO)).rules },
        ..fixed(Lu::ZERO, Lu::ZERO)
    }
}

fn photo(height: Lu) -> LayoutParams {
    LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(height)), ..(fixed(Lu::ZERO, Lu::ZERO)).rules }, measure: Measure { image: Some(Xy::new(Lu::px(400), Lu::px(300))), ..(fixed(Lu::ZERO, Lu::ZERO)).measure }, ..fixed(Lu::ZERO, Lu::ZERO) }
}

fn rect(tree: &LayoutTree<()>, node: &NodeId) -> [Lu; 4] {
    let r = tree.layout(node).unwrap();
    [r.x[0], r.x[1], r.y[0], r.y[1]]
}

/// Whether the point `(x, y)` is inside a `w × h` box rounded by `r`.
fn inside(x: Lu, y: Lu, w: Lu, h: Lu, r: Lu) -> bool {
    let [x, y, w, h, r] = [x, y, w, h, r].map(Lu::to_px);
    let (cx, cy) = (x.clamp(r, w - r), y.clamp(r, h - r));
    (x - cx).hypot(y - cy) <= r + 1e-3
}

fn build(card_params: LayoutParams, children: &[LayoutParams]) -> (LayoutTree<()>, NodeId, Vec<NodeId>) {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    tree.update_node_params(&root, LayoutParams { layout: ChildrenParams { arrangement: ChildrenLayout::Free, ..(fixed(Lu::px(640), Lu::px(480))).layout }, ..fixed(Lu::px(640), Lu::px(480)) }).unwrap();
    let card: NodeId = tree.add_node(&root, card_params).unwrap().into();
    let items = children.iter().map(|c| {
        let item: NodeId = tree.add_node(&card, *c).unwrap().into();
        // A row holds a label; a photo holds nothing.
        if c.measure.image.is_none() { tree.add_node(&item, fixed(Lu::px(60), Lu::px(16))).unwrap(); }
        item
    }).collect();
    tree.solve_layout(WINDOW).unwrap();
    (tree, card, items)
}

/// The grouped list of the field trial: a 14 px rounded card, rows 44 px
/// tall with 16 px side padding. The padding already clears the corners, so
/// every row runs edge to edge, the first from the top, the last to the
/// bottom, and the card hugs them with no gutter.
#[test]
fn padded_rows_sit_flush_in_a_rounded_card() {
    for containment in [Containment::AvoidCorners, Containment::AvoidCornersPerItem] {
        let (tree, card, rows) = build(card(containment, Lu::px(14), Lu::px(300), Size::FitContent), &[row(Lu::px(44), Lu::px(16), Lu::ZERO); 4]);
        for (i, r) in rows.iter().enumerate() {
            assert_eq!(rect(&tree, r), [Lu::ZERO, Lu::px(300), Lu::px(44) * Lu::px(i as i32), Lu::px(44) * Lu::px((i + 1) as i32)], "{containment:?}, row {i}");
        }
        assert_eq!(rect(&tree, &card)[2..], [Lu::ZERO, Lu::px(176)], "{containment:?}: the card hugs its rows");
        assert_eq!(tree.params(&card).unwrap().layout.clearance, Xy::new([Lu::px(16), Lu::px(16)], [Lu::ZERO, Lu::ZERO]));
    }
}

/// Pictures have no content to keep clear: four full-width photos in a 24 px
/// rounded card are all the card's width, flush, and the card's shape clips
/// their corners.
#[test]
fn photos_are_full_bleed_and_equal() {
    for containment in [Containment::AvoidCorners, Containment::AvoidCornersPerItem] {
        let (tree, _, photos) = build(card(containment, Lu::px(24), Lu::px(120), Size::FitContent), &[photo(Lu::px(80)); 4]);
        for (i, p) in photos.iter().enumerate() {
            assert_eq!(rect(&tree, p), [Lu::ZERO, Lu::px(120), Lu::px(80) * Lu::px(i as i32), Lu::px(80) * Lu::px((i + 1) as i32)], "{containment:?}, photo {i}");
        }
    }
}

/// Padding too small for the corner: each row's box moves in only as far as
/// its content needs, so its content box (the box less its padding) is
/// still inside the rounded card, at every corner.
#[test]
fn thin_padding_keeps_the_content_inside_the_curve() {
    for containment in [Containment::AvoidCorners, Containment::AvoidCornersPerItem] {
        let (tree, card, rows) = build(card(containment, Lu::px(24), Lu::px(300), Size::FitContent), &[row(Lu::px(40), Lu::px(3), Lu::ONE); 4]);
        let [_, w, _, h] = rect(&tree, &card);
        let bare = build(self::card(containment, Lu::px(24), Lu::px(300), Size::FitContent), &[row(Lu::px(40), Lu::ZERO, Lu::ZERO); 4]);
        for (i, r) in rows.iter().enumerate() {
            let [x0, x1, y0, y1] = rect(&tree, r);
            let content = [x0 + Lu::px(3), x1 - Lu::px(3), y0 + Lu::ONE, y1 - Lu::ONE];
            for (x, y) in [(content[0], content[2]), (content[1], content[2]), (content[0], content[3]), (content[1], content[3])] {
                assert!(inside(x, y, w, h, Lu::px(24)), "{containment:?}, row {i}: ({x}, {y}) is outside the corner");
            }
            // It never sits further in than a bare row does.
            let [bx0, bx1, ..] = rect(&bare.0, &bare.2[i]);
            assert!(x0 <= bx0 && x1 >= bx1, "{containment:?}, row {i}: [{x0}, {x1}] vs bare [{bx0}, {bx1}]");
        }
    }
}

/// A child with no padding of its own (a bare label) keeps the box rule:
/// the least clearance of the children counts.
#[test]
fn a_bare_child_keeps_every_box_off_the_curve() {
    let (tree, card, items) = build(card(Containment::AvoidCorners, Lu::px(20), Lu::px(200), Size::Pixels(Lu::px(120))), &[row(Lu::px(30), Lu::px(16), Lu::ZERO), row(Lu::px(30), Lu::ZERO, Lu::ZERO)]);
    let full = insets(Outline::Rounded([Lu::px(20); 4]), [[Lu::ZERO; 2]; 2], Lu::px(200), Lu::px(120), false);
    assert_eq!(tree.params(&card).unwrap().layout.clearance, Xy::new([Lu::ZERO; 2], [Lu::ZERO; 2]));
    for item in &items {
        assert_eq!(rect(&tree, item)[0], full[0]);
    }
}

/// Edits keep the clearance: a row's padding changed warm, a row added and
/// one removed, all lay out as a fresh tree does.
#[test]
fn warm_edits_lay_out_as_fresh() {
    for containment in [Containment::AvoidCorners, Containment::AvoidCornersPerItem] {
        let c = card(containment, Lu::px(14), Lu::px(300), Size::FitContent);
        let (mut warm, card_id, rows) = build(c, &[row(Lu::px(44), Lu::px(16), Lu::ZERO); 3]);
        warm.update_node_params(&rows[1], row(Lu::px(44), Lu::px(2), Lu::ZERO)).unwrap();
        warm.solve_layout(WINDOW).unwrap();
        let fresh = build(c, &[row(Lu::px(44), Lu::px(16), Lu::ZERO), row(Lu::px(44), Lu::px(2), Lu::ZERO), row(Lu::px(44), Lu::px(16), Lu::ZERO)]);
        for (w, f) in rows.iter().zip(&fresh.2) {
            assert_eq!(rect(&warm, w), rect(&fresh.0, f), "{containment:?}: padding edit");
        }
        assert_eq!(rect(&warm, &card_id), rect(&fresh.0, &fresh.1));
        // Back to all padded, then a bare row appended and removed.
        warm.update_node_params(&rows[1], row(Lu::px(44), Lu::px(16), Lu::ZERO)).unwrap();
        let extra = warm.add_node(&card_id, row(Lu::px(44), Lu::ZERO, Lu::ZERO)).unwrap();
        warm.add_node(&extra, fixed(Lu::px(60), Lu::px(16))).unwrap();
        warm.solve_layout(WINDOW).unwrap();
        let fresh = build(c, &[row(Lu::px(44), Lu::px(16), Lu::ZERO), row(Lu::px(44), Lu::px(16), Lu::ZERO), row(Lu::px(44), Lu::px(16), Lu::ZERO), row(Lu::px(44), Lu::ZERO, Lu::ZERO)]);
        for (w, f) in rows.iter().chain([&extra.clone().into()]).zip(&fresh.2) {
            assert_eq!(rect(&warm, w), rect(&fresh.0, f), "{containment:?}: append");
        }
        warm.remove(&extra).unwrap();
        warm.solve_layout(WINDOW).unwrap();
        let fresh = build(c, &[row(Lu::px(44), Lu::px(16), Lu::ZERO); 3]);
        for (w, f) in rows.iter().zip(&fresh.2) {
            assert_eq!(rect(&warm, w), rect(&fresh.0, f), "{containment:?}: remove");
        }
    }
}

/// An empty band across the card (a photo's backdrop, a divider) has no
/// content to keep clear either, while a small empty box (a dot) does.
#[test]
fn empty_bands_bleed_and_dots_stay_clear() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    tree.update_node_params(&root, LayoutParams { layout: ChildrenParams { arrangement: ChildrenLayout::Free, ..(fixed(Lu::px(640), Lu::px(480))).layout }, ..fixed(Lu::px(640), Lu::px(480)) }).unwrap();
    let card_id = tree.add_node(&root, card(Containment::AvoidCorners, Lu::px(24), Lu::px(120), Size::FitContent)).unwrap();
    let bands: Vec<NodeId> = (0..3).map(|_| tree.add_node(&card_id, LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(60))), ..(fixed(Lu::ZERO, Lu::ZERO)).rules }, ..fixed(Lu::ZERO, Lu::ZERO) }).unwrap().into()).collect();
    tree.solve_layout(WINDOW).unwrap();
    for (i, b) in bands.iter().enumerate() {
        assert_eq!(rect(&tree, b), [Lu::ZERO, Lu::px(120), Lu::px(60) * Lu::px(i as i32), Lu::px(60) * Lu::px((i + 1) as i32)], "band {i}");
    }
    let dot = tree.add_node(&card_id, fixed(Lu::px(8), Lu::px(8))).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    let full = insets(Outline::Rounded([Lu::px(24); 4]), [[Lu::ZERO; 2]; 2], Lu::px(120), Lu::INFINITY, false);
    assert_eq!(rect(&tree, &dot)[0], full[0], "a dot keeps off the curve, and so then does every child");
}
