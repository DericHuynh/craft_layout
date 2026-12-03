//! A child's own padding counts toward clearing its parent's corners
//! (`LayoutParams::children_clearance`, `GEOMETRY.md` §4): its content, not
//! its box, must miss the curve. Padded rows and pictures sit flush to a
//! corner-avoiding card, and only their backgrounds reach into its corners,
//! which the card's shape clips.

use craft_layout::*;

/// `x` rounded to layout units (1/65536 px), as the engine computes it.
fn lu(x: f32) -> f32 {
    ((x as f64 * 65536.0).round_ties_even() / 65536.0) as f32
}


const WINDOW: Xy<f32> = Xy::new(640.0, 480.0);

fn fixed(w: f32, h: f32) -> LayoutParams {
    LayoutParams { size: Xy::new(Size::Pixels(w), Size::Pixels(h)), position: Xy::new_symm(Pos::Start), anchor: Xy::new(Anchor::Start, Anchor::Start), ..LayoutParams::DEFAULT }
}

fn card(containment: Containment, radius: f32, width: f32, height: Size) -> LayoutParams {
    LayoutParams {
        size: Xy::new(Size::Pixels(width), height),
        children_layout: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: 0.0, lines: None },
        containment,
        outline: Outline::Rounded([radius; 4]),
        ..fixed(0.0, 0.0)
    }
}

/// A list row: full width, `height` tall, `padding` at its sides and
/// `vertical` above and below.
fn row(height: f32, padding: f32, vertical: f32) -> LayoutParams {
    LayoutParams {
        size: Xy::new(Size::Fill, Size::Pixels(height)),
        padding: Xy::new([padding, padding], [vertical, vertical]),
        ..fixed(0.0, 0.0)
    }
}

fn photo(height: f32) -> LayoutParams {
    LayoutParams { size: Xy::new(Size::Fill, Size::Pixels(height)), image: Some(Xy::new(400.0, 300.0)), ..fixed(0.0, 0.0) }
}

fn rect(tree: &LayoutTree<()>, node: &NodeId) -> [f32; 4] {
    let r = tree.layout(node).unwrap();
    [r.x[0], r.x[1], r.y[0], r.y[1]]
}

/// Whether the point `(x, y)` is inside a `w × h` box rounded by `r`.
fn inside(x: f32, y: f32, w: f32, h: f32, r: f32) -> bool {
    let (cx, cy) = (x.clamp(r, w - r), y.clamp(r, h - r));
    (x - cx).hypot(y - cy) <= r + 1e-3
}

fn build(card_params: LayoutParams, children: &[LayoutParams]) -> (LayoutTree<()>, NodeId, Vec<NodeId>) {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    tree.update_node_params(&root, LayoutParams { children_layout: ChildrenLayout::Free, ..fixed(640.0, 480.0) }).unwrap();
    let card: NodeId = tree.add_node(&root, card_params).unwrap().into();
    let items = children.iter().map(|c| {
        let item: NodeId = tree.add_node(&card, *c).unwrap().into();
        // A row holds a label; a photo holds nothing.
        if c.image.is_none() { tree.add_node(&item, fixed(60.0, 16.0)).unwrap(); }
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
        let (tree, card, rows) = build(card(containment, 14.0, 300.0, Size::FitContent), &[row(44.0, 16.0, 0.0); 4]);
        for (i, r) in rows.iter().enumerate() {
            assert_eq!(rect(&tree, r), [0.0, 300.0, 44.0 * i as f32, 44.0 * (i + 1) as f32], "{containment:?}, row {i}");
        }
        assert_eq!(rect(&tree, &card)[2..], [0.0, 176.0], "{containment:?}: the card hugs its rows");
        assert_eq!(tree.params(&card).unwrap().children_clearance, Xy::new([16.0, 16.0], [0.0, 0.0]));
    }
}

/// Pictures have no content to keep clear: four full-width photos in a 24 px
/// rounded card are all the card's width, flush, and the card's shape clips
/// their corners.
#[test]
fn photos_are_full_bleed_and_equal() {
    for containment in [Containment::AvoidCorners, Containment::AvoidCornersPerItem] {
        let (tree, _, photos) = build(card(containment, 24.0, 120.0, Size::FitContent), &[photo(80.0); 4]);
        for (i, p) in photos.iter().enumerate() {
            assert_eq!(rect(&tree, p), [0.0, 120.0, 80.0 * i as f32, 80.0 * (i + 1) as f32], "{containment:?}, photo {i}");
        }
    }
}

/// Padding too small for the corner: each row's box moves in only as far as
/// its content needs, so its content box (the box less its padding) is
/// still inside the rounded card, at every corner.
#[test]
fn thin_padding_keeps_the_content_inside_the_curve() {
    for containment in [Containment::AvoidCorners, Containment::AvoidCornersPerItem] {
        let (tree, card, rows) = build(card(containment, 24.0, 300.0, Size::FitContent), &[row(40.0, 3.0, 1.0); 4]);
        let [_, w, _, h] = rect(&tree, &card);
        let bare = build(self::card(containment, 24.0, 300.0, Size::FitContent), &[row(40.0, 0.0, 0.0); 4]);
        for (i, r) in rows.iter().enumerate() {
            let [x0, x1, y0, y1] = rect(&tree, r);
            let content = [x0 + 3.0, x1 - 3.0, y0 + 1.0, y1 - 1.0];
            for (x, y) in [(content[0], content[2]), (content[1], content[2]), (content[0], content[3]), (content[1], content[3])] {
                assert!(inside(x, y, w, h, 24.0), "{containment:?}, row {i}: ({x}, {y}) is outside the corner");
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
    let (tree, card, items) = build(card(Containment::AvoidCorners, 20.0, 200.0, Size::Pixels(120.0)), &[row(30.0, 16.0, 0.0), row(30.0, 0.0, 0.0)]);
    let full = insets(Outline::Rounded([20.0; 4]), [[0.0; 2]; 2], 200.0, 120.0, false);
    assert_eq!(tree.params(&card).unwrap().children_clearance, Xy::new([0.0; 2], [0.0; 2]));
    for item in &items {
        assert_eq!(rect(&tree, item)[0], full[0]);
    }
}

/// Edits keep the clearance: a row's padding changed warm, a row added and
/// one removed, all lay out as a fresh tree does.
#[test]
fn warm_edits_lay_out_as_fresh() {
    for containment in [Containment::AvoidCorners, Containment::AvoidCornersPerItem] {
        let c = card(containment, 14.0, 300.0, Size::FitContent);
        let (mut warm, card_id, rows) = build(c, &[row(44.0, 16.0, 0.0); 3]);
        warm.update_node_params(&rows[1], row(44.0, 2.0, 0.0)).unwrap();
        warm.solve_layout(WINDOW).unwrap();
        let fresh = build(c, &[row(44.0, 16.0, 0.0), row(44.0, 2.0, 0.0), row(44.0, 16.0, 0.0)]);
        for (w, f) in rows.iter().zip(&fresh.2) {
            assert_eq!(rect(&warm, w), rect(&fresh.0, f), "{containment:?}: padding edit");
        }
        assert_eq!(rect(&warm, &card_id), rect(&fresh.0, &fresh.1));
        // Back to all padded, then a bare row appended and removed.
        warm.update_node_params(&rows[1], row(44.0, 16.0, 0.0)).unwrap();
        let extra = warm.add_node(&card_id, row(44.0, 0.0, 0.0)).unwrap();
        warm.add_node(&extra, fixed(60.0, 16.0)).unwrap();
        warm.solve_layout(WINDOW).unwrap();
        let fresh = build(c, &[row(44.0, 16.0, 0.0), row(44.0, 16.0, 0.0), row(44.0, 16.0, 0.0), row(44.0, 0.0, 0.0)]);
        for (w, f) in rows.iter().chain([&extra.clone().into()]).zip(&fresh.2) {
            assert_eq!(rect(&warm, w), rect(&fresh.0, f), "{containment:?}: append");
        }
        warm.remove(&extra).unwrap();
        warm.solve_layout(WINDOW).unwrap();
        let fresh = build(c, &[row(44.0, 16.0, 0.0); 3]);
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
    tree.update_node_params(&root, LayoutParams { children_layout: ChildrenLayout::Free, ..fixed(640.0, 480.0) }).unwrap();
    let card_id = tree.add_node(&root, card(Containment::AvoidCorners, 24.0, 120.0, Size::FitContent)).unwrap();
    let bands: Vec<NodeId> = (0..3).map(|_| tree.add_node(&card_id, LayoutParams { size: Xy::new(Size::Fill, Size::Pixels(60.0)), ..fixed(0.0, 0.0) }).unwrap().into()).collect();
    tree.solve_layout(WINDOW).unwrap();
    for (i, b) in bands.iter().enumerate() {
        assert_eq!(rect(&tree, b), [0.0, 120.0, 60.0 * i as f32, 60.0 * (i + 1) as f32], "band {i}");
    }
    let dot = tree.add_node(&card_id, fixed(8.0, 8.0)).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    let full = insets(Outline::Rounded([24.0; 4]), [[0.0; 2]; 2], 120.0, f32::NAN, false);
    assert_eq!(rect(&tree, &dot)[0], lu(full[0]), "a dot keeps off the curve, and so then does every child");
}
