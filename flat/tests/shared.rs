//! A tree reading its links from its user's space (`Tree::share_links`)
//! lays out as one keeping its own: the same random edits made to both
//! (the space edited first, as its user does), and the rectangles of every
//! node compared after each solve.

use std::collections::BTreeMap;
use std::sync::Arc;

use craft_flat::{Frame, Leaf, Len, Node, PX, Size, Spec, Stack, Tree};
use craft_space::Space;
use rand::{Rng, SeedableRng, rngs::StdRng};

fn root_spec() -> Stack { Stack { frame: Frame { size: [Size::Fill, Size::Fill], ..Frame::DEFAULT }, ..Stack::DEFAULT } }

fn spec(rng: &mut StdRng) -> (Spec, bool) {
    if rng.random_bool(0.4) {
        let wrap = rng.random_bool(0.2).then(|| PX * rng.random_range(0..6));
        (Stack { axis: rng.random_range(0..2), gap: PX * rng.random_range(0..9), wrap, ..Stack::DEFAULT }.into(), true)
    } else {
        let size = [Size::Px(PX * rng.random_range(1..80)), Size::Px(PX * rng.random_range(1..40))];
        (Leaf { frame: Frame { size, ..Frame::DEFAULT }, content: None }.into(), false)
    }
}

/// Every node's rectangle, by slot.
fn rects(tree: &Tree) -> BTreeMap<usize, [Len; 4]> {
    let mut out = BTreeMap::new();
    tree.walk_from(tree.root(), [0, 0], |n, r| { out.insert(n.slot(), r); });
    out
}

/// The node's subtree in the space, children before their parent.
fn below(space: &Space, s: u32, out: &mut Vec<u32>) {
    let mut c = space.link(s).first;
    while c != craft_space::NONE {
        below(space, c, out);
        c = space.link(c).next;
    }
    out.push(s);
}

#[test]
fn shared_links_lay_out_as_own_links() {
    let window = [600 * PX, 800 * PX];
    for seed in 0..12u64 {
        let mut rng = StdRng::seed_from_u64(seed);
        let space = Arc::new(Space::new());
        let r = space.make();
        assert_eq!(r, 0);
        let (mut own, root) = Tree::new(root_spec());
        let (mut shared, _) = Tree::new(root_spec());
        own.numbered();
        shared.numbered();
        shared.share_links(space.clone());
        // Live nodes (by slot) and which are stacks; slots the space has
        // and the trees do not (a text the user lays out itself).
        let mut nodes: Vec<Node> = vec![root];
        let mut stacks: Vec<Node> = vec![root];
        for step in 0..400 {
            let op = rng.random_range(0..10);
            if op < 6 || nodes.len() < 4 {
                // Add, under a stack, before one of its children or last.
                let parent = stacks[rng.random_range(0..stacks.len())];
                let kids: Vec<Node> = own.children(parent).collect();
                let before = (!kids.is_empty() && rng.random_bool(0.5)).then(|| kids[rng.random_range(0..kids.len())]);
                let s = space.make();
                space.attach(s, parent.slot() as u32, before.map(|b| b.slot() as u32));
                if rng.random_bool(0.1) { continue; } // uncarried
                let (sp, is_stack) = spec(&mut rng);
                own.number_next(s);
                shared.number_next(s);
                let a = own.add(parent, before, sp.clone()).unwrap();
                let b = shared.add(parent, before, sp).unwrap();
                assert_eq!(a, b);
                nodes.push(a);
                if is_stack { stacks.push(a); }
            } else if op < 8 {
                // Move, under another stack (not below itself), or among
                // its siblings.
                let n = nodes[rng.random_range(1..nodes.len())];
                let parent = stacks[rng.random_range(0..stacks.len())];
                let mut at = Some(parent);
                let mut cycle = false;
                while let Some(p) = at { if p == n { cycle = true; break; } at = own.parent(p); }
                if cycle { continue; }
                let kids: Vec<Node> = own.children(parent).filter(|&k| k != n).collect();
                let before = (!kids.is_empty() && rng.random_bool(0.5)).then(|| kids[rng.random_range(0..kids.len())]);
                let same = own.parent(n) == Some(parent);
                space.detach(n.slot() as u32);
                space.attach(n.slot() as u32, parent.slot() as u32, before.map(|b| b.slot() as u32));
                assert!(own.move_to(n, parent, before));
                if same { shared.relinked(n); } else { assert!(shared.move_to(n, parent, before)); }
            } else {
                // Remove a subtree: the trees told while the space still
                // links it, then its slots freed.
                let n = nodes[rng.random_range(1..nodes.len())];
                space.detach(n.slot() as u32);
                assert!(own.remove(n));
                assert!(shared.remove(n));
                let mut gone = Vec::new();
                below(&space, n.slot() as u32, &mut gone);
                for &s in &gone { space.detach(s); space.free(s); }
                nodes.retain(|&m| own.contains(m));
                stacks.retain(|&m| own.contains(m));
            }
            if step % 7 == 0 {
                assert_eq!(own.solve(window), shared.solve(window), "seed {seed} step {step}: as many laid out");
                assert_eq!(rects(&own), rects(&shared), "seed {seed} step {step}");
                for &m in &nodes {
                    assert_eq!(own.children(m).collect::<Vec<_>>(), shared.children(m).collect::<Vec<_>>(), "seed {seed} step {step}");
                    assert_eq!(own.prev_sibling(m), shared.prev_sibling(m));
                }
            }
        }
        own.solve(window);
        shared.solve(window);
        assert_eq!(rects(&own), rects(&shared), "seed {seed} at the end");
    }
}

/// A row inserted on top of a long list: laid out alone with shared links
/// as with its own (the rows after it shift).
#[test]
fn an_insert_on_top_lays_out_as_few() {
    let window = [400 * PX, 600 * PX];
    let space = Arc::new(Space::new());
    space.make();
    let (mut own, root) = Tree::new(root_spec());
    let (mut shared, _) = Tree::new(root_spec());
    own.numbered();
    shared.numbered();
    shared.share_links(space.clone());
    let add = |own: &mut Tree, shared: &mut Tree, parent: Node, before: Option<Node>, sp: Spec| {
        let s = space.make();
        space.attach(s, parent.slot() as u32, before.map(|b| b.slot() as u32));
        own.number_next(s);
        shared.number_next(s);
        let n = own.add(parent, before, sp).unwrap();
        assert_eq!(shared.add(parent, before, sp).unwrap(), n);
        n
    };
    let column = add(&mut own, &mut shared, root, None, Stack::DEFAULT.into());
    let row = |own: &mut Tree, shared: &mut Tree, before: Option<Node>| {
        let r = add(own, shared, column, before, Stack { axis: 0, gap: 8 * PX, ..Stack::DEFAULT }.into());
        add(own, shared, r, None, Leaf { frame: Frame { size: [Size::Px(200 * PX), Size::Px(20 * PX)], ..Frame::DEFAULT }, content: None }.into());
        add(own, shared, r, None, Leaf { frame: Frame { size: [Size::Px(24 * PX), Size::Px(24 * PX)], ..Frame::DEFAULT }, content: None }.into());
        r
    };
    let mut first = None;
    for _ in 0..1000 { let r = row(&mut own, &mut shared, None); first.get_or_insert(r); }
    assert_eq!(own.solve(window), shared.solve(window));
    row(&mut own, &mut shared, first);
    let (a, b) = (own.solve(window), shared.solve(window));
    println!("insert on top: own {a}, shared {b}");
    assert_eq!(a, b);
    assert_eq!(rects(&own), rects(&shared));
}
