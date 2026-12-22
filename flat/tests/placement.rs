//! Moving an overlay does not change its intrinsic content or its room.
use craft_flat::{Align, At, Decl, Frame, Item, Len, Measure, PX, Place, Size, Spec, Stack, Text, Tree};
use std::sync::{Arc, atomic::{AtomicUsize, Ordering}};

#[derive(Default)]
struct Label(AtomicUsize);

impl Measure for Label {
    fn measure(&self, wrap: Option<Len>) -> (Len, Len) {
        self.0.fetch_add(1, Ordering::Relaxed);
        if wrap.is_some_and(|w| w < 80 * PX) { (40 * PX, 32 * PX) } else { (80 * PX, 16 * PX) }
    }
}

fn overlay(x: i64, width: i64) -> Spec {
    Spec {
        decl: Decl::Stack(Stack {
            frame: Frame { size: [Size::Px(width * PX), Size::Fit], ..Frame::DEFAULT },
            ..Stack::DEFAULT
        }),
        item: Item {
            free: true,
            place: [Some(Place { at: At::Px(x * PX), anchor: 0 }), None],
            align: [Align::Start, Align::Center],
            ..Item::default()
        },
    }
}

fn snapshot(tree: &Tree) -> Vec<(usize, [Len; 4])> {
    let mut rects = Vec::new();
    tree.walk(|node, r| rects.push((node.slot(), r)));
    rects
}

#[test]
fn placement_edits_report_the_item_without_solving_lengths() {
    let window = [480 * PX, 360 * PX];
    let (mut tree, root) = Tree::new(Stack::DEFAULT);
    let panel = tree.add(root, None, overlay(16, 160)).unwrap();
    let label = Arc::new(Label::default());
    for _ in 0..48 {
        tree.add_measured(panel, None, Text::DEFAULT, Item::default(), label.clone()).unwrap();
    }
    tree.solve(window);
    let calls = label.0.load(Ordering::Relaxed);
    assert!(calls > 0);
    let before = snapshot(&tree);
    let mut changed = Vec::new();
    for x in [17, 19, 24] { assert!(tree.set(panel, overlay(x, 160))); }
    assert_eq!(tree.solve_changes(window, &mut changed), 0);
    assert_eq!(changed, [panel.slot() as u32]);
    assert!(tree.reached().is_empty());
    let after = snapshot(&tree);
    assert_eq!(after[2].1[0] - before[2].1[0], 8 * PX);
    assert_eq!(label.0.load(Ordering::Relaxed), calls);
    assert_eq!(tree.solve_changes(window, &mut changed), 0);
    assert!(changed.is_empty());
    tree.solve_from_scratch(window);
    assert_eq!(after, snapshot(&tree));
}

#[test]
fn mixed_moves_resizes_and_removals_report_only_live_items_once() {
    let window = [480 * PX, 360 * PX];
    let (mut tree, root) = Tree::new(Stack::DEFAULT);
    let a = tree.add(root, None, overlay(24, 160)).unwrap();
    let b = tree.add(root, None, overlay(0, 160)).unwrap();
    let c = tree.add(root, None, overlay(0, 160)).unwrap();
    let text = tree.add_measured(b, None, Text::DEFAULT, Item::default(), Arc::new(Label::default())).unwrap();
    tree.solve(window);
    let height = tree.size_of(text)[1];
    assert!(tree.set(c, overlay(8, 160)));
    assert!(tree.remove(c));
    assert!(tree.set(b, overlay(32, 160)));
    assert!(tree.set(b, overlay(32, 60)));
    assert!(tree.set(a, overlay(44, 160)));
    let mut changed = Vec::new();
    tree.solve_changes(window, &mut changed);
    assert!(changed.windows(2).all(|pair| pair[0] < pair[1]));
    assert!(changed.contains(&(a.slot() as u32)) && changed.contains(&(b.slot() as u32)));
    assert!(!changed.contains(&(c.slot() as u32)));
    assert!(tree.size_of(text)[1] > height);
    let after = snapshot(&tree);
    tree.solve_from_scratch(window);
    assert_eq!(after, snapshot(&tree));
}

#[test]
fn changing_room_reaches_relative_bounds_but_stops_at_fixed_icons() {
    use craft_flat::{Bound, Leaf};

    let window = [480 * PX, 360 * PX];
    let (mut tree, root) = Tree::new(Stack::DEFAULT);
    let panel = tree.add(root, None, overlay(0, 160)).unwrap();
    let row = tree.add(panel, None, Stack::DEFAULT).unwrap();
    let fixed = Frame { size: [Size::Px(16 * PX); 2], ..Frame::DEFAULT };
    let mut icons = Vec::new();
    for _ in 0..64 {
        let icon = tree.add(row, None, Stack { frame: fixed, ..Stack::DEFAULT }).unwrap();
        icons.push(icon);
        tree.add(icon, None, Leaf { frame: Frame::DEFAULT, content: None }).unwrap();
    }
    let fraction = tree.add(row, None, Leaf {
        frame: Frame { size: [Size::Frac(PX / 2), Size::Px(PX)], ..Frame::DEFAULT }, content: None,
    }).unwrap();
    let bounded = tree.add(row, None, Leaf {
        frame: Frame { min: [Some(Bound::Frac(PX / 2)), None], ..fixed }, content: None,
    }).unwrap();
    tree.solve(window);
    for width in [80, 144, 48, 160] {
        assert!(tree.set(panel, overlay(0, width)));
        let mut changed = Vec::new();
        tree.solve_changes(window, &mut changed);
        for item in [fraction, bounded] {
            assert_eq!(tree.size_of(item)[0], width * PX / 2);
            assert!(changed.contains(&(item.slot() as u32)));
        }
        assert!(icons.iter().all(|item| !changed.contains(&(item.slot() as u32))));
        let after = snapshot(&tree);
        tree.solve_from_scratch(window);
        assert_eq!(after, snapshot(&tree));
    }
}

#[test]
fn placement_only_solve_does_not_report_the_previous_resize_passes() {
    let window = [480 * PX, 360 * PX];
    let (mut tree, root) = Tree::new(Stack::DEFAULT);
    let panel = tree.add(root, None, overlay(16, 160)).unwrap();
    tree.solve(window);
    assert!(tree.set(panel, overlay(16, 96)));
    tree.solve(window);
    assert!(!tree.last_passes().is_empty());
    assert!(tree.set(panel, overlay(20, 96)));
    assert_eq!(tree.solve(window), 0);
    assert!(tree.last_passes().is_empty());
}

#[test]
fn moving_a_panel_preserves_coupled_text_and_aspect_constraints() {
    use craft_flat::{Bound, Leaf};

    let window = [480 * PX, 360 * PX];
    let build = |x, width, word| {
        let (mut tree, root) = Tree::new(Stack::DEFAULT);
        let panel = tree.add(root, None, overlay(x, width)).unwrap();
        let group = tree.add(panel, None, Stack::DEFAULT).unwrap();
        let frame = Frame { min: [Some(Bound::MinContent), None], ..Frame::DEFAULT };
        let text = tree.add_text(group, None, Text { frame, ..Text::DEFAULT }, Item::default(), &[word * PX; 5]).unwrap();
        let picture = Frame { size: [Size::Frac(PX / 2), Size::Aspect(2 * PX)], ..Frame::DEFAULT };
        tree.add(group, None, Leaf { frame: picture, content: None }).unwrap();
        tree.solve(window);
        (tree, panel, text)
    };
    let (mut tree, panel, text) = build(4, 160, 30);
    let mut changed = Vec::new();
    let mut previous_word = 30;
    for (x, width, word) in [(8, 160, 30), (16, 60, 42), (13, 60, 42), (12, 60, 76), (40, 144, 18)] {
        let before = snapshot(&tree);
        assert!(tree.set(panel, overlay(x, width)));
        if previous_word != word { assert!(tree.set_words(text, &[word * PX; 5])); }
        previous_word = word;
        tree.solve_changes(window, &mut changed);
        let after = snapshot(&tree);
        assert_eq!(after, snapshot(&build(x, width, word).0));
        for ((slot, old), (_, new)) in before.iter().zip(after) {
            if old[1] - old[0] != new[1] - new[0] || old[3] - old[2] != new[3] - new[2] {
                assert!(changed.contains(&(*slot as u32)), "unreported size change in slot {slot}");
            }
        }
    }
}
