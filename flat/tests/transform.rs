//! Layout transforms on nodes whose size reads their parent's room (WPF's
//! `LayoutTransform`, `GEOMETRY.md` §2.3): the node's local box is its fit
//! in its parent's content box (`Fit::MaxArea`, `Fit::Scale`,
//! `Fit::Reflow`), and its parent places it as an item of its footprint.

use craft_flat::declare::Factor;
use craft_flat::geometry::{Fit, Linear, Outline, Shape, Transform, Turn, aspect_area, footprint, max_area, reflow_width};
use craft_flat::{Decl, Frame, Item, Len, Node, PX, Size, Spec, Stack, Text, Tree, break_lines};

const WINDOW: [Len; 2] = [400 * PX, 300 * PX];

/// A rotation by 30°, fitted by `fit`.
fn turn(fit: Fit) -> Shape {
    Shape { turn: Turn::Linear(Transform { linear: rotation(), fit }), ..Shape::NONE }
}

fn rotation() -> Linear { Linear::rotation(Factor::whole(30)) }

/// A row `size` big at the window's corner holding `child` (declared by
/// `add`) and after it a box that fills what is left: the tree, the
/// parent, the child and the filler.
fn row_of(size: [Len; 2], add: impl FnOnce(&mut Tree, Node) -> Node) -> (Tree, Node, Node, Node) {
    let (mut tree, root) = Tree::new(Stack { frame: Frame { size: [Size::Fill, Size::Fill], ..Frame::DEFAULT }, ..Stack::DEFAULT });
    let parent = tree.add(root, None, row(size)).unwrap();
    let child = add(&mut tree, parent);
    let filler = tree.add(parent, None, Stack { frame: Frame { size: [Size::Fill, Size::Px(10 * PX)], ..Frame::DEFAULT }, ..Stack::DEFAULT }).unwrap();
    (tree, parent, child, filler)
}

/// A row of fixed `size`.
fn row(size: [Len; 2]) -> Stack {
    Stack { frame: Frame { size: size.map(Size::Px), ..Frame::DEFAULT }, axis: 0, ..Stack::DEFAULT }
}

/// Every node's rectangle, by slot.
fn rects(tree: &Tree) -> Vec<(usize, [Len; 4])> {
    let mut out = Vec::new();
    tree.walk(|n, r| out.push((n.slot(), r)));
    out
}

/// `child`'s slot in its parent: the filler after it starts at its end,
/// and its own box is centred in it.
fn slot(tree: &Tree, child: Node, filler: Node) -> [Len; 2] {
    let all = rects(tree);
    let at = |n: Node| all.iter().find(|(s, _)| *s == n.slot()).unwrap().1;
    let (own, after) = (at(child), at(filler));
    [after[0], 2 * own[2] + (own[3] - own[2])]
}

/// Its footprint fits the budget and touches it on one side (within a
/// pixel), and its slot is that footprint.
fn fits_touching(tree: &Tree, child: Node, filler: Node, local: [Len; 2], budget: [Len; 2]) {
    let print = [false, true].map(|vertical| footprint(Outline::Rect, rotation(), local, vertical));
    assert!(print[0] <= budget[0] && print[1] <= budget[1], "{print:?} in {budget:?}");
    assert!(print[0] >= budget[0] - PX || print[1] >= budget[1] - PX, "touching: {print:?} in {budget:?}");
    let slot = slot(tree, child, filler);
    assert_eq!(slot[0], print[0], "the next sibling follows the footprint");
    assert!((slot[1] - print[1]).abs() <= 1, "centred in its slot: {slot:?} vs {print:?}");
}

#[test]
fn a_fill_box_takes_the_largest_area_that_fits() {
    let budget = [200 * PX, 100 * PX];
    let (mut tree, _, child, filler) = row_of(budget, |tree, parent| {
        tree.add(parent, None, Stack { frame: Frame { size: [Size::Fill, Size::Fill], shape: turn(Fit::MaxArea), ..Frame::DEFAULT }, ..Stack::DEFAULT }).unwrap()
    });
    tree.solve(WINDOW);
    let local = tree.size_of(child);
    assert_eq!(local, max_area(rotation(), budget));
    fits_touching(&tree, child, filler, local, budget);
    // A fraction is that part of the fit's box.
    tree.set(child, Stack { frame: Frame { size: [Size::Frac(PX / 2), Size::Fill], shape: turn(Fit::MaxArea), ..Frame::DEFAULT }, ..Stack::DEFAULT });
    tree.solve(WINDOW);
    let fitted = max_area(rotation(), budget);
    assert_eq!(tree.size_of(child), [Frame::of(PX / 2, fitted[0]), fitted[1]]);
}

#[test]
fn a_scale_fit_keeps_its_ratio() {
    let budget = [200 * PX, 100 * PX];
    let (mut tree, _, child, filler) = row_of(budget, |tree, parent| {
        tree.add(parent, None, Stack { frame: Frame { size: [Size::Fill, Size::Aspect(2 * PX)], shape: turn(Fit::Scale), ..Frame::DEFAULT }, ..Stack::DEFAULT }).unwrap()
    });
    tree.solve(WINDOW);
    let local = tree.size_of(child);
    assert_eq!(local, aspect_area(rotation(), 2 * PX, budget));
    fits_touching(&tree, child, filler, local, budget);
}

#[test]
fn a_reflowed_text_wraps_to_fit() {
    let budget = [300 * PX, 240 * PX];
    let words: Vec<Len> = [30, 12, 45, 8, 8, 60, 21, 33, 5, 17, 40, 22, 9, 51].iter().map(|w| w * PX).collect();
    let (space, line) = (4 * PX, 20 * PX);
    let text = Text { frame: Frame { size: [Size::Fill, Size::Fit], shape: turn(Fit::Reflow), ..Frame::DEFAULT }, line, space };
    let (mut tree, _, child, filler) = row_of(budget, |tree, parent| tree.add_text(parent, None, text, Item::default(), &words).unwrap());
    tree.solve(WINDOW);
    let local = tree.size_of(child);
    let height = |w: Len| break_lines(&words, space, w).0 as Len * line;
    let widest = break_lines(&words, space, Len::MAX).1;
    let longest = *words.iter().max().unwrap();
    let width = reflow_width(rotation(), budget, longest, widest, height);
    assert_eq!(local, [width, height(width)]);
    assert!(local[1] > line, "on several lines: {local:?}");
    let print = [false, true].map(|vertical| footprint(Outline::Rect, rotation(), local, vertical));
    assert!(print[0] <= budget[0] && print[1] <= budget[1], "{print:?} in {budget:?}");
    assert_eq!(slot(&tree, child, filler)[0], print[0]);
}

/// Resizing the parent, on either axis, lays the child out again as a
/// solve from scratch does.
#[test]
fn a_parent_resized_solves_as_from_scratch() {
    let (mut tree, parent, child, _) = row_of([200 * PX, 100 * PX], |tree, parent| {
        let inner = tree.add(parent, None, Stack { frame: Frame { size: [Size::Fill, Size::Fill], shape: turn(Fit::MaxArea), ..Frame::DEFAULT }, ..Stack::DEFAULT }).unwrap();
        // Its own child fills its local box.
        tree.add(inner, None, Stack { frame: Frame { size: [Size::Fill, Size::Fill], ..Frame::DEFAULT }, ..Stack::DEFAULT }).unwrap();
        inner
    });
    craft_flat::engine::NOT_CONVERGED.store(false, std::sync::atomic::Ordering::Relaxed);
    tree.solve(WINDOW);
    for size in [[260, 100], [260, 180], [120, 180], [200, 100]] {
        let size = size.map(|v| v * PX);
        tree.set(parent, row(size));
        let mut changed = Vec::new();
        tree.solve_changes(WINDOW, &mut changed);
        let incremental = rects(&tree);
        assert!(changed.contains(&(child.slot() as u32)), "{size:?}: the child reported changed");
        tree.solve_from_scratch(WINDOW);
        assert_eq!(incremental, rects(&tree), "{size:?}");
        assert_eq!(tree.size_of(child), max_area(rotation(), size));
    }
    assert!(!craft_flat::engine::NOT_CONVERGED.load(std::sync::atomic::Ordering::Relaxed), "the passes settle");
}

/// A child whose size reads a parent that fits its content would read
/// itself: refused, where a parent of a fixed size is not.
#[test]
fn a_transformed_fill_in_a_parent_that_fits_it_is_refused() {
    use craft_flat::layout_params::{params, parent_refusal, spec_of, Content};
    let child = Spec { decl: Decl::Stack(Stack { frame: Frame { size: [Size::Fill, Size::Fill], shape: turn(Fit::MaxArea), ..Frame::DEFAULT }, ..Stack::DEFAULT }), item: Item::default() };
    let carried = spec_of(&params(&child), Content::None, 0).expect("a transformed fill is carried");
    let fixed = params(&Spec::from(row([200 * PX, 100 * PX])));
    assert_eq!(parent_refusal(&carried, &fixed), None);
    let fits = params(&Spec::from(Stack { frame: Frame { size: [Size::Px(200 * PX), Size::Fit], ..Frame::DEFAULT }, ..Stack::DEFAULT }));
    assert!(parent_refusal(&carried, &fits).is_some());
    // A fixed size reads no parent.
    let own = Spec { decl: Decl::Stack(Stack { frame: Frame { size: [Size::Px(50 * PX), Size::Px(20 * PX)], shape: turn(Fit::MaxArea), ..Frame::DEFAULT }, ..Stack::DEFAULT }), item: Item::default() };
    assert_eq!(parent_refusal(&own, &fits), None);
}
