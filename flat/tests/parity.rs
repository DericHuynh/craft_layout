//! The prototype against `craft_layout`'s `LayoutTree`: the same random
//! trees give the same rectangles, bit for bit.

use craft_flat::{Builder, Len, PX, Patch, Size, Tree};
use craft_layout::{Anchor, Arrange, Axis, ChildrenLayout, LayoutParams, LayoutTree, Lu, NodeId, Pos, TextContent, Xy};
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};

fn lu(v: Len) -> Lu { Lu::from_units(v) }

/// `patch` as `LayoutTree`'s parameters.
fn params(patch: &Patch) -> LayoutParams {
    let mut p = LayoutParams::DEFAULT;
    let size = |s: Size| match s {
        Size::Px(v) => craft_layout::Size::Pixels(lu(v)),
        Size::Fill => craft_layout::Size::Fill,
        Size::Fit => craft_layout::Size::FitContent,
    };
    p.rules.size = Xy::new(size(patch.size[0]), size(patch.size[1]));
    p.rules.padding = Xy::new(patch.padding[0].map(lu), patch.padding[1].map(lu));
    p.layout.arrangement = ChildrenLayout::Sequence {
        axis: if patch.axis == 0 { Axis::X } else { Axis::Y },
        arrange: Arrange::Start,
        spacing: lu(patch.gap),
        lines: None,
    };
    p.item.position = Xy::new_symm(Pos::Start);
    p.item.anchor = Xy::new_symm(Anchor::Start);
    if patch.content.is_some() {
        p.measure.text = TextContent::Fixed;
    }
    p
}

fn random_patch(rng: &mut StdRng, leaf: bool) -> Patch {
    let length = |rng: &mut StdRng| PX * rng.random_range(0..60) + rng.random_range(0..4) * (PX / 4);
    let size = |rng: &mut StdRng| match rng.random_range(0..3) {
        0 => Size::Px(length(rng)),
        1 => Size::Fill,
        _ => Size::Fit,
    };
    if rng.random_range(0..4) == 0 {
        return Patch::DEFAULT;
    }
    let pad = |rng: &mut StdRng| if rng.random_range(0..3) == 0 { PX * rng.random_range(0..8) } else { 0 };
    Patch {
        axis: rng.random_range(0..2),
        gap: if rng.random_range(0..2) == 0 { 0 } else { PX * rng.random_range(0..6) },
        size: [size(rng), size(rng)],
        padding: [[pad(rng), pad(rng)], [pad(rng), pad(rng)]],
        content: (leaf && rng.random_range(0..2) == 0).then(|| [length(rng), length(rng)]),
    }
}

/// A random tree, built into both.
fn build(rng: &mut StdRng, nodes: usize) -> (Tree, LayoutTree<[Len; 2]>, Vec<NodeId>) {
    let mut root = random_patch(rng, false);
    root.size = [Size::Fill, Size::Fill];
    root.content = None;
    let mut flat = Builder::new(root);
    let mut tree: LayoutTree<[Len; 2]> = LayoutTree::new();
    let r = tree.root();
    tree.update_node_params(&r, params(&root)).unwrap();
    let mut ids = vec![r];
    let mut open = vec![r];
    for _ in 1..nodes {
        // Close a few, then open a child of the innermost open node.
        while open.len() > 1 && rng.random_range(0..3) == 0 {
            open.pop();
            flat.close();
        }
        let leaf = rng.random_range(0..3) == 0;
        let mut patch = random_patch(rng, leaf);
        if !leaf { patch.content = None; }
        flat.open(patch);
        let parent = *open.last().unwrap();
        let id: NodeId = match patch.content {
            Some(content) => tree.add_node_with_context(&parent, params(&patch), content),
            None => tree.add_node(&parent, params(&patch)),
        }.unwrap().into();
        ids.push(id);
        if leaf { flat.close(); } else { open.push(id); }
    }
    (flat.finish(), tree, ids)
}

#[test]
fn the_prototype_lays_out_as_layout_tree() {
    let window = [PX * 640, PX * 480];
    let mut kept = (0, 0);
    for seed in 0..3000u64 {
        let mut rng = StdRng::seed_from_u64(seed);
        let nodes = rng.random_range(2..200);
        let (mut flat, mut tree, ids) = build(&mut rng, nodes);
        flat.solve(window);
        tree.solve_layout_with_measure(Xy::new(lu(window[0]), lu(window[1])), |_, content, _| {
            let c = content.copied().unwrap_or([0, 0]);
            Xy::new(lu(c[0]), lu(c[1]))
        }).unwrap();
        let mut rects = vec![[0; 4]; flat.len()];
        flat.walk(|i, rect| rects[i] = rect);
        if std::env::var("DUMP").is_ok_and(|d| d == seed.to_string()) {
            for (i, id) in ids.iter().enumerate() {
                let r = tree.layout(id).unwrap();
                let depth = { let mut d = 0; let mut at = i; while let Some(p) = flat.parent(at) { d += 1; at = p; } d };
                eprintln!("{:indent$}{i}: {:?} ours {:?} theirs {:?}", "", flat.patch(i), rects[i].map(|v| v as f64 / 65536.0), [r.x[0], r.x[1], r.y[0], r.y[1]].map(|v| v.units() as f64 / 65536.0), indent = depth * 2);
            }
        }
        for (i, id) in ids.iter().enumerate() {
            let r = tree.layout(id).unwrap();
            let theirs = [r.x[0], r.x[1], r.y[0], r.y[1]].map(|v| v.units());
            assert_eq!(rects[i], theirs, "seed {seed}: node {i} ({:?})", flat.patch(i));
            assert_eq!(flat.size_of(i), [rects[i][1] - rects[i][0], rects[i][3] - rects[i][2]], "seed {seed}: node {i}'s size_of");
        }
        kept.0 += flat.kept();
        kept.1 += flat.len();
    }
    println!("sizes kept for {} of {} nodes", kept.0, kept.1);
}
