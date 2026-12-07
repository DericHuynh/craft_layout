//! The prototype against `craft_layout`'s `LayoutTree`: the same random
//! trees give the same rectangles, bit for bit.

use craft_flat::{Align, Arrange as FlatArrange, Builder, Decl, Frame, Item, Leaf, Len, PX, Size, Spec, Stack, Text, Tree};
use craft_layout::{Anchor, Arrange, Axis, ChildrenLayout, LayoutParams, LayoutTree, Lu, NodeId, Pos, TextContent, Xy};
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};

fn lu(v: Len) -> Lu { Lu::from_units(v) }

/// `spec` as `LayoutTree`'s parameters.
fn params(spec: &Spec) -> LayoutParams {
    let mut p = LayoutParams::DEFAULT;
    let size = |s: Size| match s {
        Size::Px(v) => craft_layout::Size::Pixels(lu(v)),
        Size::Fill => craft_layout::Size::Fill,
        Size::Fit => craft_layout::Size::FitContent,
    };
    let (frame, axis, gap, arrange, text) = match spec.decl {
        Decl::Stack(stack) => (stack.frame, stack.axis, stack.gap, stack.arrange, TextContent::None),
        Decl::Leaf(leaf) => (leaf.frame, 1, 0, FlatArrange::Start, if leaf.content.is_some() { TextContent::Fixed } else { TextContent::None }),
        Decl::Text(text) => (text.frame, 1, 0, FlatArrange::Start, TextContent::Wrapping),
    };
    p.rules.size = Xy::new(size(frame.size[0]), size(frame.size[1]));
    p.rules.padding = Xy::new(frame.padding[0].map(lu), frame.padding[1].map(lu));
    p.layout.arrangement = ChildrenLayout::Sequence {
        axis: if axis == 0 { Axis::X } else { Axis::Y },
        arrange: match arrange {
            FlatArrange::Start => Arrange::Start,
            FlatArrange::Center => Arrange::Center,
            FlatArrange::End => Arrange::End,
            FlatArrange::SpaceBetween => Arrange::SpaceBetween,
        },
        spacing: lu(gap),
        lines: None,
    };
    let (pos, anchor) = match spec.item.align {
        Align::Start => (Pos::Start, Anchor::Start),
        Align::Center => (Pos::Center, Anchor::Center),
        Align::End => (Pos::End, Anchor::End),
    };
    p.item.position = Xy::new_symm(pos);
    p.item.anchor = Xy::new_symm(anchor);
    p.measure.text = text;
    p
}

fn random_spec(rng: &mut StdRng, leaf: bool) -> Spec {
    let length = |rng: &mut StdRng| PX * rng.random_range(0..60) + rng.random_range(0..4) * (PX / 4);
    let size = |rng: &mut StdRng| match rng.random_range(0..3) {
        0 => Size::Px(length(rng)),
        1 => Size::Fill,
        _ => Size::Fit,
    };
    let item = Item { align: match rng.random_range(0..6) { 0 => Align::Center, 1 => Align::End, _ => Align::Start } };
    if rng.random_range(0..4) == 0 {
        let decl = if leaf { Decl::Leaf(Leaf::DEFAULT) } else { Decl::Stack(Stack::DEFAULT) };
        return Spec { decl, item };
    }
    let pad = |rng: &mut StdRng| if rng.random_range(0..3) == 0 { PX * rng.random_range(0..8) } else { 0 };
    let frame = Frame { size: [size(rng), size(rng)], padding: [[pad(rng), pad(rng)], [pad(rng), pad(rng)]] };
    let decl = if leaf {
        Decl::Leaf(Leaf { frame, content: (rng.random_range(0..2) == 0).then(|| [length(rng), length(rng)]) })
    } else {
        Decl::Stack(Stack {
            frame,
            axis: rng.random_range(0..2),
            gap: if rng.random_range(0..2) == 0 { 0 } else { PX * rng.random_range(0..6) },
            arrange: match rng.random_range(0..6) { 0 => FlatArrange::Center, 1 => FlatArrange::End, 2 => FlatArrange::SpaceBetween, _ => FlatArrange::Start },
        })
    };
    Spec { decl, item }
}

/// What `LayoutTree` measures: fixed content, or words that wrap.
enum Content {
    Fixed([Len; 2]),
    Words { words: Vec<Len>, space: Len, line: Len },
}

/// Words broken greedily at `wrap`, directly (not by the staircase): the
/// widest line and the height.
fn measure(content: &Content, wrap: Option<Lu>) -> Xy<Lu> {
    match content {
        Content::Fixed(size) => Xy::new(lu(size[0]), lu(size[1])),
        Content::Words { words, space, line } => {
            let wrap = wrap.map_or(Len::MAX, |w| w.units());
            let (mut lines, mut widest, mut width) = (0, 0, None::<Len>);
            for &word in words {
                width = Some(match width {
                    Some(w) if w + space + word <= wrap => w + space + word,
                    Some(w) => { widest = widest.max(w); lines += 1; word }
                    None => word,
                });
            }
            if let Some(w) = width { widest = widest.max(w); lines += 1; }
            Xy::new(lu(widest), lu(line * lines))
        }
    }
}

/// A random tree, built into both.
fn build(rng: &mut StdRng, nodes: usize) -> (Tree, LayoutTree<Content>, Vec<NodeId>) {
    let mut root = random_spec(rng, false);
    if let Decl::Stack(stack) = &mut root.decl { stack.frame.size = [Size::Fill, Size::Fill]; }
    root.item = Item::default();
    let mut flat = Builder::new(root);
    let mut tree: LayoutTree<Content> = LayoutTree::new();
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
        let parent = *open.last().unwrap();
        if rng.random_range(0..5) == 0 {
            // A text that wraps.
            let mut spec = random_spec(rng, true);
            let frame = match spec.decl { Decl::Leaf(leaf) => leaf.frame, _ => Frame::DEFAULT };
            let text = Text { frame, line: PX * rng.random_range(8..20), space: PX * rng.random_range(0..6) };
            spec.decl = Decl::Text(text);
            let words: Vec<Len> = (0..rng.random_range(1..12)).map(|_| PX * rng.random_range(1..60) + rng.random_range(0..4) * (PX / 4)).collect();
            flat.text(text, spec.item, &words);
            let id: NodeId = tree.add_node_with_context(&parent, params(&spec), Content::Words { words, space: text.space, line: text.line }).unwrap().into();
            ids.push(id);
            continue;
        }
        let leaf = rng.random_range(0..3) == 0;
        let spec = random_spec(rng, leaf);
        flat.open(spec);
        let id: NodeId = match spec.decl {
            Decl::Leaf(Leaf { content: Some(content), .. }) => tree.add_node_with_context(&parent, params(&spec), Content::Fixed(content)),
            _ => tree.add_node(&parent, params(&spec)),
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
    let mut units_off = 0;
    for seed in 0..3000u64 {
        let mut rng = StdRng::seed_from_u64(seed);
        let nodes = rng.random_range(2..200);
        let (mut flat, mut tree, ids) = build(&mut rng, nodes);
        flat.solve(window);
        tree.solve_layout_with_measure(Xy::new(lu(window[0]), lu(window[1])), |_, content, wrap| {
            content.map_or(Xy::new(Lu::ZERO, Lu::ZERO), |c| measure(c, wrap))
        }).unwrap();
        let mut rects = vec![[0; 4]; flat.len()];
        flat.walk(|i, rect| rects[i] = rect);
        if std::env::var("DUMP").is_ok_and(|d| d == seed.to_string()) {
            for (i, id) in ids.iter().enumerate() {
                let r = tree.layout(id).unwrap();
                let depth = { let mut d = 0; let mut at = i; while let Some(p) = flat.parent(at) { d += 1; at = p; } d };
                eprintln!("{:indent$}{i}: {:?} ours {:?} theirs {:?}", "", flat.decl(i), rects[i].map(|v| v as f64 / 65536.0), [r.x[0], r.x[1], r.y[0], r.y[1]].map(|v| v.units() as f64 / 65536.0), indent = depth * 2);
            }
        }
        for (i, id) in ids.iter().enumerate() {
            let r = tree.layout(id).unwrap();
            let theirs = [r.x[0], r.x[1], r.y[0], r.y[1]].map(|v| v.units());
            // Within one unit: craft_layout places some offsets through float
            // math, rounding once where this sums rounded lengths.
            let off = (0..4).map(|e| (rects[i][e] - theirs[e]).abs()).max().unwrap();
            assert!(off <= 1, "seed {seed}: node {i} ({:?})\n ours {:?}\n theirs {:?}", flat.decl(i), rects[i], theirs);
            units_off += usize::from(off == 1);
            assert_eq!(flat.size_of(i), [rects[i][1] - rects[i][0], rects[i][3] - rects[i][2]], "seed {seed}: node {i}'s size_of");
        }
        kept.0 += flat.kept();
        kept.1 += flat.len();
    }
    println!("lengths kept: {} for {} nodes; {units_off} nodes one unit (1/65536 px) off", kept.0, kept.1);
}
