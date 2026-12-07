//! The prototype against `craft_layout`'s `LayoutTree`: the same random
//! trees, and the same random edits to them, give the same rectangles.

use craft_flat::{Align, Arrange as FlatArrange, Decl, Frame, Grid, Item, Leaf, Len, Node, PX, Size, Spec, Stack, Text, Tree};
use craft_layout::{Anchor, Arrange, Axis, ChildrenLayout, Destination, LayoutParams, LayoutTree, Lu, NodeId, Pos, TextContent, Xy};
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use std::collections::HashMap;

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
        Decl::Grid(grid) => (grid.frame, 0, 0, FlatArrange::Start, TextContent::None),
    };
    p.rules.size = Xy::new(size(frame.size[0]), size(frame.size[1]));
    p.rules.padding = Xy::new(frame.padding[0].map(lu), frame.padding[1].map(lu));
    let bound = |b: Option<Len>| b.map(|v| craft_layout::Size::Pixels(lu(v)));
    p.rules.min = Xy::new(bound(frame.min[0]), bound(frame.min[1]));
    p.rules.max = Xy::new(bound(frame.max[0]), bound(frame.max[1]));
    p.layout.arrangement = ChildrenLayout::Sequence {
        axis: if axis == 0 { Axis::X } else { Axis::Y },
        arrange: match arrange {
            FlatArrange::Start => Arrange::Start,
            FlatArrange::Center => Arrange::Center,
            FlatArrange::End => Arrange::End,
            FlatArrange::SpaceBetween => Arrange::SpaceBetween,
        },
        spacing: lu(gap),
        lines: match spec.decl { Decl::Stack(Stack { wrap: Some(line_gap), .. }) => Some(craft_layout::Lines::new(lu(line_gap))), _ => None },
    };
    if let Decl::Grid(grid) = spec.decl {
        p.layout.arrangement = ChildrenLayout::Grid {
            columns: match grid.template {
                Some(template) => craft_layout::MainAxisCellSize::Tracks(craft_layout::GridTracks::new(&template[..grid.columns as usize].iter().map(|t| match t {
                    craft_flat::Track::Px(px) => craft_layout::Track::px(lu(*px)),
                    craft_flat::Track::Fr(w) => craft_layout::Track::fr(craft_layout::Factor::whole(*w as i32)),
                    craft_flat::Track::Content => craft_layout::Track::max_content(),
                }).collect::<Vec<_>>()).unwrap()),
                None => craft_layout::MainAxisCellSize::Count(grid.columns),
            },
            spacing_x: lu(grid.gap[0]),
            spacing_y: lu(grid.gap[1]),
            main_axis: Axis::X,
            backfill: false,
            lanes: false,
        };
    }
    let (pos, anchor) = match spec.item.align {
        Align::Start => (Pos::Start, Anchor::Start),
        Align::Center => (Pos::Center, Anchor::Center),
        Align::End => (Pos::End, Anchor::End),
    };
    p.item.position = Xy::new_symm(pos);
    p.item.anchor = Xy::new_symm(anchor);
    p.measure.text = text;
    p.node.disabled = frame.hidden;
    p
}

fn length(rng: &mut StdRng) -> Len { PX * rng.random_range(0..60) + rng.random_range(0..4) * (PX / 4) }

fn random_frame(rng: &mut StdRng) -> Frame {
    let size = |rng: &mut StdRng| match rng.random_range(0..3) {
        0 => Size::Px(length(rng)),
        1 => Size::Fill,
        _ => Size::Fit,
    };
    let pad = |rng: &mut StdRng| if rng.random_range(0..3) == 0 { PX * rng.random_range(0..8) } else { 0 };
    let bound = |rng: &mut StdRng| (rng.random_range(0..5) == 0).then(|| length(rng));
    Frame { size: [size(rng), size(rng)], padding: [[pad(rng), pad(rng)], [pad(rng), pad(rng)]], min: [bound(rng), bound(rng)], max: [bound(rng), bound(rng)], hidden: rng.random_range(0..12) == 0 }
}

fn random_item(rng: &mut StdRng) -> Item {
    Item { align: match rng.random_range(0..6) { 0 => Align::Center, 1 => Align::End, _ => Align::Start } }
}

fn random_stack(rng: &mut StdRng) -> Stack {
    if rng.random_range(0..4) == 0 { return Stack::DEFAULT; }
    Stack {
        frame: random_frame(rng),
        axis: rng.random_range(0..2),
        gap: if rng.random_range(0..2) == 0 { 0 } else { PX * rng.random_range(0..6) },
        arrange: match rng.random_range(0..6) { 0 => FlatArrange::Center, 1 => FlatArrange::End, 2 => FlatArrange::SpaceBetween, _ => FlatArrange::Start },
        wrap: None,
    }
}

fn random_grid(rng: &mut StdRng) -> Grid {
    let track = |rng: &mut StdRng| match rng.random_range(0..3) {
        0 => craft_flat::Track::Px(length(rng)),
        1 => craft_flat::Track::Fr(rng.random_range(1..4)),
        _ => craft_flat::Track::Content,
    };
    let template = (rng.random_range(0..2) == 0).then(|| [track(rng), track(rng), track(rng), track(rng)]);
    let mut frame = random_frame(rng);
    // A template's grid fills or is fixed across: how craft_layout sizes a
    // template that fits its content (flexible and content columns at once)
    // is its own, not pinned here.
    if template.is_some() && frame.size[0] == Size::Fit { frame.size[0] = Size::Fill; }
    Grid { frame, columns: rng.random_range(1..5), gap: [PX * rng.random_range(0..6), PX * rng.random_range(0..6)], template }
}

/// A row that wraps, its lines `wrap` apart.
fn random_wrap(rng: &mut StdRng) -> Stack {
    Stack { axis: rng.random_range(0..2), arrange: FlatArrange::Start, wrap: Some(PX * rng.random_range(0..6)), ..random_stack(rng) }
}


fn random_leaf(rng: &mut StdRng) -> Leaf {
    if rng.random_range(0..4) == 0 { return Leaf::DEFAULT; }
    Leaf { frame: random_frame(rng), content: (rng.random_range(0..2) == 0).then(|| [length(rng), length(rng)]) }
}

fn random_text(rng: &mut StdRng) -> Text {
    Text { frame: random_frame(rng), line: PX * rng.random_range(8..20), space: PX * rng.random_range(0..6) }
}

fn random_words(rng: &mut StdRng) -> Vec<Len> {
    (0..rng.random_range(1..12)).map(|_| PX * rng.random_range(1..60) + rng.random_range(0..4) * (PX / 4)).collect()
}

/// What `LayoutTree` measures: fixed content, or words that wrap.
enum Content {
    Fixed([Len; 2]),
    Words { words: Vec<Len>, space: Len, line: Len },
}

/// Words broken greedily at `wrap`, directly: the widest line and the
/// height.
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

/// The two trees, kept alike.
struct Pair {
    flat: Tree,
    tree: LayoutTree<Content>,
    ids: HashMap<Node, NodeId>,
    nodes: Vec<Node>,
    /// Nodes the solves laid out, and the nodes there were.
    visited: usize,
    total: usize,
    /// Checks that saw a wrap break into more than one line.
    multiline: usize,
    /// Checks skipped where LayoutTree found a cycle.
    cycles: usize,
    /// Checks that saw a grid of more than one row.
    grid_rows: usize,
}

impl Pair {
    fn new(rng: &mut StdRng) -> Self {
        let mut root = random_stack(rng);
        root.frame.size = [Size::Fill, Size::Fill];
        let (flat, r) = Tree::new(root);
        let mut tree: LayoutTree<Content> = LayoutTree::new();
        let t = tree.root();
        tree.update_node_params(&t, params(&root.into())).unwrap();
        Pair { flat, tree, ids: HashMap::from([(r, t)]), nodes: vec![r], visited: 0, total: 0, multiline: 0, cycles: 0, grid_rows: 0 }
    }

    fn is_wrap(&self, node: Node) -> bool {
        matches!(self.flat.decl(node), Decl::Stack(Stack { wrap: Some(_), .. }))
    }

    /// The nodes shown: neither they nor an ancestor hidden.
    fn shown(&self) -> Vec<Node> {
        self.nodes.iter().copied().filter(|&n| std::iter::successors(Some(n), |&p| self.flat.parent(p)).all(|a| !frame_of(&self.flat.decl(a)).hidden)).collect()
    }

    fn stacks(&self) -> Vec<Node> {
        self.nodes.iter().copied().filter(|&n| matches!(self.flat.kind(n), craft_flat::Kind::Stack | craft_flat::Kind::Grid)).collect()
    }

    /// A random child of `parent` to insert before, or `None` for last.
    fn before(&self, rng: &mut StdRng, parent: Node) -> Option<Node> {
        let children: Vec<Node> = self.flat.children(parent).collect();
        if children.is_empty() || rng.random_range(0..3) == 0 { None } else { Some(children[rng.random_range(0..children.len())]) }
    }

    fn add(&mut self, rng: &mut StdRng) {
        let stacks = self.stacks();
        let parent = stacks[rng.random_range(0..stacks.len())];
        let before = self.before(rng, parent);
        let item = random_item(rng);
        let wrapped = self.is_wrap(parent);
        // No text in a column wrap: LayoutTree measures one there at its
        // unwrapped width whatever width it is given (a known defect,
        // "column wrap text").
        let column_wrap = wrapped && matches!(self.flat.decl(parent), Decl::Stack(Stack { axis: 1, .. }));
        let (node, spec, content) = match rng.random_range(if column_wrap { 1 } else { 0 }..5) {
            0 => {
                let text = random_text(rng);
                let words = random_words(rng);
                let node = self.flat.add_text(parent, before, text, item, &words).unwrap();
                (node, Spec { decl: Decl::Text(text), item }, Some(Content::Words { words, space: text.space, line: text.line }))
            }
            1 | 2 => {
                let leaf = random_leaf(rng);
                let spec = Spec { decl: Decl::Leaf(leaf), item };
                (self.flat.add(parent, before, spec).unwrap(), spec, leaf.content.map(Content::Fixed))
            }
            _ => {
                let decl = match rng.random_range(0..6) {
                    0 => Decl::Stack(random_wrap(rng)),
                    1 => Decl::Grid(random_grid(rng)),
                    _ => Decl::Stack(random_stack(rng)),
                };
                let spec = Spec { decl, item };
                (self.flat.add(parent, before, spec).unwrap(), spec, None)
            }
        };
        let p = self.ids[&parent];
        let id: NodeId = match content {
            Some(content) => self.tree.add_node_with_context(&p, params(&spec), content),
            None => self.tree.add_node(&p, params(&spec)),
        }.unwrap().into();
        if let Some(before) = before {
            self.tree.move_node(&id.as_child().unwrap(), Destination::Before(&self.ids[&before].as_child().unwrap())).unwrap();
        }
        self.ids.insert(node, id);
        self.nodes.push(node);
    }

    fn remove(&mut self, rng: &mut StdRng) {
        if self.nodes.len() < 2 { return; }
        let node = self.nodes[rng.random_range(1..self.nodes.len())];
        let id = self.ids[&node];
        assert!(self.flat.remove(node));
        self.tree.remove(&id.as_child().unwrap()).unwrap();
        self.nodes.retain(|&n| self.flat.contains(n));
        self.ids.retain(|n, _| self.flat.contains(*n));
    }

    fn move_one(&mut self, rng: &mut StdRng) {
        if self.nodes.len() < 2 { return; }
        let node = self.nodes[rng.random_range(1..self.nodes.len())];
        let stacks = self.stacks();
        let parent = stacks[rng.random_range(0..stacks.len())];
        let before = self.before(rng, parent);
        let has_text = std::iter::successors(Some(vec![node]), |level: &Vec<Node>| { let next: Vec<Node> = level.iter().flat_map(|&n| self.flat.children(n)).collect(); (!next.is_empty()).then_some(next) }).flatten().any(|n| self.flat.kind(n) == craft_flat::Kind::Text);
        if has_text && matches!(self.flat.decl(parent), Decl::Stack(Stack { axis: 1, wrap: Some(_), .. })) { return; }
        if !self.flat.move_to(node, parent, before) { return; }
        let child = self.ids[&node].as_child().unwrap();
        match before {
            Some(b) => self.tree.move_node(&child, Destination::Before(&self.ids[&b].as_child().unwrap())).unwrap(),
            None => self.tree.move_node(&child, Destination::LastChildOf(&self.ids[&parent])).unwrap(),
        }
    }

    fn set(&mut self, rng: &mut StdRng) {
        let node = self.nodes[rng.random_range(0..self.nodes.len())];
        let id = self.ids[&node];
        let item = if node == self.flat.root() { Item::default() } else { random_item(rng) };
        let spec = match self.flat.decl(node) {
            Decl::Stack(old) => {
                // A wrap stays one.
                let mut stack = if old.wrap.is_some() { Stack { axis: old.axis, ..random_wrap(rng) } } else { random_stack(rng) };
                if node == self.flat.root() { stack.frame.size = [Size::Fill, Size::Fill]; }
                Spec { decl: Decl::Stack(stack), item }
            }
            Decl::Leaf(old) => {
                let mut leaf = random_leaf(rng);
                // Content is the node's own, as a text's words: kept.
                leaf.content = old.content;
                Spec { decl: Decl::Leaf(leaf), item }
            }
            Decl::Grid(_) => Spec { decl: Decl::Grid(random_grid(rng)), item },
            Decl::Text(text) => {
                if rng.random_range(0..2) == 0 {
                    let words = random_words(rng);
                    assert!(self.flat.set_words(node, &words));
                    self.tree.update_node_context(&id, Some(Content::Words { words, space: text.space, line: text.line })).unwrap();
                    return;
                }
                Spec { decl: Decl::Text(random_text(rng)), item }
            }
        };
        assert!(self.flat.set(node, spec));
        if let Decl::Text(text) = spec.decl {
            let words = self.flat.words(node);
            self.tree.update_node_context(&id, Some(Content::Words { words, space: text.space, line: text.line })).unwrap();
        }
        self.tree.update_node_params(&id, params(&spec)).unwrap();
    }

    /// Solves both and compares every node: within one unit (craft_layout
    /// places some offsets through float math). How many nodes were one off.
    fn check(&mut self, window: [Len; 2], context: &str) -> usize {
        craft_flat::engine::NOT_CONVERGED.store(false, std::sync::atomic::Ordering::Relaxed);
        self.visited += self.flat.solve(window);
        let converged = !craft_flat::engine::NOT_CONVERGED.load(std::sync::atomic::Ordering::Relaxed);
        if !converged {
            for (axis, changed) in &self.flat.last_passes {
                eprintln!("pass {axis}: {:?}", changed.iter().map(|&(s, v)| (s, v as f64 / 65536.0)).collect::<Vec<_>>());
            }
            panic!("{context}: the solve did not converge");
        }
        self.total += self.nodes.len();
        // The incremental solve as a solve from scratch gives it.
        let live = self.shown();
        let incremental: Vec<[Len; 2]> = live.iter().map(|&n| self.flat.size_of(n)).collect();
        let index: HashMap<Node, usize> = live.iter().enumerate().map(|(k, &n)| (n, k)).collect();
        self.flat.solve_from_scratch(window);
        for (k, &node) in live.iter().enumerate() {
            let fresh = self.flat.size_of(node);
            if fresh != incremental[k] {
                let path: Vec<String> = std::iter::successors(Some(node), |&n| self.flat.parent(n)).map(|n| format!("{:?}", self.flat.decl(n))).collect();
                for c in self.flat.children(node).filter(|c| index.contains_key(c)) {
                    eprintln!("  child {:?} {:?}: incremental {:?} from scratch {:?}", c, self.flat.decl(c), incremental[index[&c]], self.flat.size_of(c));
                }
                panic!("{context}{}: incremental {:?} from scratch {fresh:?}\n path (node first):\n  {}", if converged { "" } else { " (the incremental solve did not converge)" }, incremental[k], path.join("\n  "));
            }
        }
        self.tree.solve_layout_with_measure(Xy::new(lu(window[0]), lu(window[1])), |_, content, wrap| {
            content.map_or(Xy::new(Lu::ZERO, Lu::ZERO), |c| measure(c, wrap))
        }).unwrap();
        let mut rects = HashMap::new();
        self.flat.walk(|node, rect| { rects.insert(node, rect); });
        let shown = self.shown();
        assert_eq!(rects.len(), shown.len(), "{context}: the walk visits every shown node");
        // Grids whose items take more than one row.
        let _ = &shown;
        for &node in &self.nodes {
            if let Decl::Grid(grid) = self.flat.decl(node) {
                if self.flat.children(node).count() > grid.columns as usize { self.grid_rows += 1; }
            }
        }
        // Wraps whose children take more than one line.
        for &node in &self.nodes {
            if self.is_wrap(node) {
                let tops: std::collections::BTreeSet<Len> = self.flat.children(node).filter_map(|c| rects.get(&c)).map(|r| r[2]).collect();
                if tops.len() > 1 { self.multiline += 1; }
            }
        }
        // Where LayoutTree finds a dependency cycle it collapses a size to
        // zero to break it: its layout is then a fallback, not an oracle
        // (it declares a column wrap's width and height as reading each
        // other, where this solves one from the other).
        if self.tree.warnings().iter().any(|w| matches!(w, craft_layout::LayoutWarning::Cycle { .. })) {
            self.cycles += 1;
            return 0;
        }
        let mut off_by_one = 0;
        for &node in &shown {
            let r = self.tree.layout(&self.ids[&node]).unwrap();
            let theirs = [r.x[0], r.x[1], r.y[0], r.y[1]].map(|v| v.units());
            let ours = rects[&node];
            let off = (0..4).map(|e| (ours[e] - theirs[e]).abs()).max().unwrap();
            if off > 1 {
                let px = |r: [Len; 4]| r.map(|v| v as f64 / 65536.0);
                let theirs_of = |n: Node| { let r = self.tree.layout(&self.ids[&n]).unwrap(); [r.x[0], r.x[1], r.y[0], r.y[1]].map(|v| v.units()) };
                let mut below = Vec::new();
                let mut stack = vec![(node, 1)];
                while let Some((n, depth)) = stack.pop() {
                    for c in self.flat.children(n) {
                        below.push(format!("{:indent$}{:?} {:?}\n{:indent$}  ours {:?} theirs {:?}", "", self.flat.decl(c), self.flat.item(c), "", px(rects[&c]), px(theirs_of(c)), indent = depth * 2));
                        stack.push((c, depth + 1));
                    }
                }
                eprintln!("subtree of the node:\n{}", below.join("\n"));
                eprintln!("LayoutTree's warnings: {:?}", self.tree.warnings());
                let parent = self.flat.parent(node).unwrap_or(node);
                let node = parent;
                let children: Vec<String> = self.flat.children(node).map(|c| format!("  {:?} {:?}\n    ours {:?} theirs {:?}", self.flat.decl(c), self.flat.item(c), px(rects[&c]), px(theirs_of(c)))).collect();
                panic!("{context}: ours {:?} theirs {:?}\n parent {:?}\n  ours {:?} theirs {:?}\n its children:\n{}", px(ours), px(theirs), self.flat.decl(node), px(rects[&node]), px(theirs_of(node)), children.join("\n"));
            }
            off_by_one += usize::from(off == 1);
            assert_eq!(self.flat.size_of(node), [ours[1] - ours[0], ours[3] - ours[2]], "{context}: size_of");
        }
        off_by_one
    }
}

#[test]
fn the_prototype_lays_out_as_layout_tree_through_edits() {
    let window = [PX * 640, PX * 480];
    let (mut checked, mut off) = (0, 0);
    let (mut visited, mut total, mut multiline, mut cycles, mut grid_rows) = (0, 0, 0, 0, 0);
    for seed in 0..1000u64 {
        let mut rng = StdRng::seed_from_u64(seed);
        let mut pair = Pair::new(&mut rng);
        for _ in 0..rng.random_range(1..60) { pair.add(&mut rng); }
        off += pair.check(window, &format!("seed {seed}, built"));
        for step in 0..30 {
            let op = match rng.random_range(0..6) {
                0 | 1 => { pair.add(&mut rng); "add" }
                2 => { pair.remove(&mut rng); "remove" }
                3 => { pair.move_one(&mut rng); "move" }
                _ => { pair.set(&mut rng); "set" }
            };
            off += pair.check(window, &format!("seed {seed}, step {step} after {op}"));
            checked += pair.nodes.len();
        }
        visited += pair.visited;
        total += pair.total;
        multiline += pair.multiline;
        cycles += pair.cycles;
        grid_rows += pair.grid_rows;
    }
    println!("solves laid out {visited} of {total} nodes ({:.0}%); {multiline} wraps seen breaking into lines", 100.0 * visited as f64 / total as f64);
    println!("{cycles} checks not compared: LayoutTree found a cycle; {grid_rows} grids seen with several rows");
    assert!(grid_rows > 1000, "grids have several rows");
    assert!(multiline > 1000, "wraps break into lines");
    println!("{checked} node checks; {off} one unit (1/65536 px) off");
}

fn frame_of(decl: &Decl) -> Frame {
    match decl {
        Decl::Stack(stack) => stack.frame,
        Decl::Leaf(leaf) => leaf.frame,
        Decl::Text(text) => text.frame,
        Decl::Grid(grid) => grid.frame,
    }
}
