//! The prototype against `craft_layout`'s `LayoutTree`: the same random
//! trees, and the same random edits to them, give the same rectangles.

use craft_flat::{Align, Bound, Rule, Arrange as FlatArrange, Decl, Frame, Grid, Item, Leaf, Len, Node, PX, Size, Spec, Stack, Text, Tree};
use craft_layout::{Destination, LayoutTree, NodeId, Xy};
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use std::collections::HashMap;

mod common;
use common::*;

/// `words` of `text` as a shaped text's steps: what a caller's greedy
/// breaker measures, so it lays out as the text of words does.
fn shaped(words: &[Len], text: Text) -> Vec<craft_flat::Shaped> {
    craft_flat::shape(|wrap| {
        let (lines, widest, next) = craft_flat::break_lines(words, text.space, wrap);
        (widest, text.line * lines as Len, next)
    })
}

fn length(rng: &mut StdRng) -> Len { PX * rng.random_range(0..60) + rng.random_range(0..4) * (PX / 4) }

fn random_frame(rng: &mut StdRng) -> Frame {
    let size = |rng: &mut StdRng| match rng.random_range(0..7) {
        0 | 1 => Size::Px(length(rng)),
        2 | 3 => Size::Fill,
        4 => Size::Frac(rng.random_range(0..65536)),
        _ => Size::Fit,
    };
    let pad = |rng: &mut StdRng| if rng.random_range(0..3) == 0 { PX * rng.random_range(0..8) } else { 0 };
    let bound = |rng: &mut StdRng| match rng.random_range(0..4) { 0 => Some(Bound::Px(length(rng))), 1 => Some(Bound::Fill), _ => None };
    // Min-content along x, as craft_ui uses it.
    let bound_x = |rng: &mut StdRng| match rng.random_range(0..5) { 0 => Some(Bound::Px(length(rng))), 1 => Some(Bound::Fill), 2 => Some(Bound::MinContent), _ => None };
    let min_x = |rng: &mut StdRng| if rng.random_range(0..6) == 0 { Some(Bound::Automatic) } else { bound_x(rng) };
    let rule = |rng: &mut StdRng| Rule { content_unit: rng.random_range(0..4) == 0, stretch: rng.random_range(0..4) == 0 };
    let mut frame = Frame { size: [size(rng), size(rng)], padding: [[pad(rng), pad(rng)], [pad(rng), pad(rng)]], min: [min_x(rng), if rng.random_range(0..6) == 0 { Some(Bound::Automatic) } else { bound(rng) }], max: [bound_x(rng), bound(rng)], hidden: rng.random_range(0..12) == 0, rule: [rule(rng), rule(rng)], flipped: [rng.random_range(0..6) == 0, rng.random_range(0..6) == 0], shape: craft_flat::geometry::Shape::NONE };
    // Now and then a bound that is a fraction of what the parent gives
    // (drawn apart, so the trees stay the stream's).
    FRACS.with(|coin| {
        let mut coin = coin.borrow_mut();
        let mut frac = |coin: &mut StdRng| Bound::Frac(if coin.random_range(0..2) == 0 { 65536 } else { coin.random_range(8192..65536) });
        for axis in 0..2 {
            if coin.random_range(0..6) == 0 { frame.max[axis] = Some(frac(&mut coin)); }
            if coin.random_range(0..10) == 0 { frame.min[axis] = Some(frac(&mut coin)); }
        }
    });
    frame
}

thread_local! {
    /// Draws for fractional bounds, apart from each test's stream.
    static FRACS: std::cell::RefCell<StdRng> = std::cell::RefCell::new(StdRng::seed_from_u64(std::env::var("FRACS").ok().and_then(|v| v.parse().ok()).unwrap_or(0xF2AC)));
}

fn random_item(rng: &mut StdRng) -> Item {
    let mut align = || match rng.random_range(0..6) { 0 => Align::Center, 1 => Align::End, _ => Align::Start };
    let align = [align(), align()];
    // Weights: mostly one share, sometimes none, a fraction or several.
    let fill_weight = match rng.random_range(0..8) { 0 => 0, 1 => PX / 2 + rng.random_range(0..PX), 2 => PX * rng.random_range(2..4), _ => PX };
    // Margins: mostly none, else a few pixels, now and then negative.
    let mut margin = || match rng.random_range(0..10) { 0..=6 => 0, 7 | 8 => PX * rng.random_range(1..8) / 2, _ => -PX * rng.random_range(1..6) / 2 };
    let margin = [[margin(), margin()], [margin(), margin()]];
    // Now and then placed freely, its margins moving it half the time.
    let free = rng.random_range(0..8) == 0;
    let free_margins = free && rng.random_range(0..2) == 0;
    // In a grid, now and then spanning or placed (drawn apart, so the
    // trees stay the stream's).
    let (span, start) = GRIDS.with(|coin| {
        let mut coin = coin.borrow_mut();
        let span = |coin: &mut StdRng| if coin.random_range(0..4) == 0 { coin.random_range(0..4) } else { 1 };
        let span = [span(&mut coin), span(&mut coin)];
        let start = |coin: &mut StdRng| if coin.random_range(0..6) == 0 { coin.random_range(1..6) } else { 0 };
        (span, [start(&mut coin), start(&mut coin)])
    });
    Item { align, fill_weight, margin, free, free_margins, place: [None; 2], span, start }
}

/// `spec` with no ratio minimum where its item spans grid tracks
/// (`spec_of` refuses one).
fn plain_span(mut spec: Spec) -> Spec {
    if spec.item.span.iter().all(|&n| n <= 1) { return spec; }
    let frame = match &mut spec.decl { Decl::Stack(s) => &mut s.frame, Decl::Leaf(l) => &mut l.frame, Decl::Text(t) => &mut t.frame, Decl::Grid(g) => &mut g.frame };
    frame.min = frame.min.map(|b| b.filter(|b| !matches!(b, Bound::Aspect(_))));
    spec
}

/// A free child's position along an axis, or none (its alignment).
fn random_place(rng: &mut StdRng) -> Option<craft_flat::Place> {
    use craft_flat::{At, Place};
    match rng.random_range(0..4) {
        0 => Some(Place { at: At::Px(length(rng) / 2), anchor: [0, 32768, 65536, 16384][rng.random_range(0..4)] }),
        1 => Some(Place { at: At::FromEnd(length(rng) / 2), anchor: [0, 32768, 65536][rng.random_range(0..3)] }),
        2 => Some(Place { at: At::Frac(rng.random_range(0..65537)), anchor: [0, 32768, 65536][rng.random_range(0..3)] }),
        _ => None,
    }
}

fn random_arrange(rng: &mut StdRng) -> FlatArrange {
    match rng.random_range(0..9) { 0 => FlatArrange::Center, 1 => FlatArrange::End, 2 => FlatArrange::SpaceBetween, 3 => FlatArrange::SpaceAround, 4 => FlatArrange::SpaceEvenly, _ => FlatArrange::Start }
}

fn random_stack(rng: &mut StdRng) -> Stack {
    if rng.random_range(0..4) == 0 { return Stack::DEFAULT; }
    Stack {
        frame: with_shape(random_frame(rng), false),
        axis: rng.random_range(0..2),
        gap: if rng.random_range(0..2) == 0 { 0 } else { PX * rng.random_range(0..6) },
        arrange: random_arrange(rng),
        wrap: None,
        line_align: FlatArrange::Start,
        line_stretch: false,
        balance: false,
        last_line: None,
    }
}

fn random_grid(rng: &mut StdRng) -> Grid {
    let track = |rng: &mut StdRng| match rng.random_range(0..3) {
        0 => craft_flat::Track::Px(length(rng)),
        1 => craft_flat::Track::Fr(rng.random_range(1..4)),
        _ => craft_flat::Track::Content,
    };
    let tracks = (rng.random_range(0..2) == 0).then(|| [track(rng), track(rng), track(rng), track(rng)]);
    let mut frame = random_frame(rng);
    // A template's grid fills or is fixed across: how craft_layout sizes a
    // template that fits its content (flexible and content columns at once)
    // is its own, not pinned here.
    if tracks.is_some() && frame.size[0] == Size::Fit { frame.size[0] = Size::Fill; }
    let columns = rng.random_range(1..5);
    let gap = [PX * rng.random_range(0..6), PX * rng.random_range(0..6)];
    // Templates of more than four columns, rows of their own or of the
    // parent's, drawn apart.
    let (more, rows, subgrid_rows) = GRIDS.with(|coin| {
        let mut coin = coin.borrow_mut();
        let more: Vec<craft_flat::Track> = if coin.random_range(0..4) == 0 { (0..coin.random_range(1..5)).map(|_| track(&mut coin)).collect() } else { Vec::new() };
        let row = |coin: &mut StdRng| if coin.random_range(0..2) == 0 { craft_flat::Track::Px(length(coin)) } else { craft_flat::Track::Fr(coin.random_range(1..4)) };
        let rows: Option<Vec<craft_flat::Track>> = (coin.random_range(0..3) == 0).then(|| (0..coin.random_range(1..6)).map(|_| row(&mut coin)).collect());
        (more, rows, coin.random_range(0..4) == 0)
    });
    let template = tracks.map(|tracks| {
        let mut list = tracks[..columns as usize].to_vec();
        if columns == 4 { list.extend(more); }
        craft_flat::Tracks::new(&list).unwrap()
    });
    let rows = rows.map(|rows| craft_flat::Tracks::new(&rows).unwrap());
    let grid = Grid { frame, columns, gap, template, rows, subgrid_rows, ..Grid::DEFAULT };
    if std::env::var("NO_LANES").is_ok() { return grid; }
    // Now and then, lanes over a template without content tracks (drawn
    // apart, so the trees stay the stream's).
    if let Some(template) = template {
        let laned = TEMPLATE_LANES.with(|coin| coin.borrow_mut().random_range(0..3) == 0);
        return Grid { lanes: laned && !template.as_slice().contains(&craft_flat::Track::Content), ..grid };
    }
    // Now and then, columns as many as fit and items in lanes (drawn apart,
    // so the trees stay the stream's).
    LANES.with(|coin| {
        let mut coin = coin.borrow_mut();
        let fill = (coin.random_range(0..3) == 0).then(|| PX * coin.random_range(4..120) + coin.random_range(0..4) * (PX / 4));
        let fit = fill.is_some() && coin.random_range(0..2) == 0;
        let lanes = coin.random_range(0..3) == 0;
        Grid { fill, fit, lanes, columns: if fill.is_some() { 1 } else { grid.columns }, ..grid }
    })
}

thread_local! {
    /// Draws for grid placement, spans and row templates, apart from each
    /// test's stream.
    static GRIDS: std::cell::RefCell<StdRng> = std::cell::RefCell::new(StdRng::seed_from_u64(std::env::var("GRIDS").ok().and_then(|v| v.parse().ok()).unwrap_or(0x6B1D)));
    /// Draws for lanes over a template, apart from each test's stream.
    static TEMPLATE_LANES: std::cell::RefCell<StdRng> = std::cell::RefCell::new(StdRng::seed_from_u64(std::env::var("TEMPLATE_LANES").ok().and_then(|v| v.parse().ok()).unwrap_or(0x7A1E)));
    /// Draws for filled columns and lanes, apart from each test's stream.
    static LANES: std::cell::RefCell<StdRng> = std::cell::RefCell::new(StdRng::seed_from_u64(std::env::var("LANES").ok().and_then(|v| v.parse().ok()).unwrap_or(0x1A4E)));
}

/// A row that wraps, its lines `wrap` apart.
fn random_wrap(rng: &mut StdRng) -> Stack {
    let line_align = if rng.random_range(0..2) == 0 { FlatArrange::Start } else { random_arrange(rng) };
    let wrap = Stack { axis: rng.random_range(0..2), wrap: Some(PX * rng.random_range(0..6)), line_align, line_stretch: rng.random_range(0..4) == 0, ..random_stack(rng) };
    with_lines(wrap)
}

/// `wrap` with balanced lines or its last line arranged apart, where the
/// test draws shapes ([`SHAPES`]); else as it is.
fn with_lines(wrap: Stack) -> Stack {
    SHAPES.with(|coin| match coin.borrow_mut().as_mut() {
        Some(coin) => Stack {
            balance: coin.random_range(0..3) == 0,
            last_line: [None, None, Some(FlatArrange::Start), Some(FlatArrange::Center), Some(FlatArrange::End)][coin.random_range(0..5)],
            ..wrap
        },
        None => wrap,
    })
}


fn random_leaf(rng: &mut StdRng) -> Leaf {
    if rng.random_range(0..4) == 0 { return Leaf::DEFAULT; }
    Leaf { frame: with_shape(random_frame(rng), false), content: (rng.random_range(0..2) == 0).then(|| [length(rng), length(rng)]) }
}

fn random_text(rng: &mut StdRng) -> Text {
    Text { frame: with_shape(random_frame(rng), true), line: PX * rng.random_range(8..20), space: PX * rng.random_range(0..6) }
}

fn random_words(rng: &mut StdRng) -> Vec<Len> {
    (0..rng.random_range(1..12)).map(|_| PX * rng.random_range(1..60) + rng.random_range(0..4) * (PX / 4)).collect()
}

/// An edit `set` makes: a new spec, or a text's new words.
#[derive(Clone, Debug)]
enum Edit { Spec(Spec), Words(Vec<Len>), Remove }

/// The two trees, kept alike.
struct Pair {
    flat: Tree,
    /// Every shown node's size after the last check: what `solve_changes`
    /// reports against.
    last: HashMap<Node, [Len; 2]>,
    changed: Vec<u32>,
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
    /// Checks where LayoutTree's incremental solve differs from its own
    /// solve from scratch, which ours matches: its defect, not compared.
    stale: usize,
    /// Checks that saw a grid of more than one row.
    grid_rows: usize,
    /// Checks that saw a grid with items spanning or placed; with a row
    /// template; a grid of its parent's rows; a template with a track sized
    /// by its items and an item spanning; a template of more than four
    /// columns.
    grid_features: [usize; 6],
    /// The window of the last solve, and the last edit when it was a
    /// `set`: the tree before it, the node set (by index) and its spec.
    window: [Len; 2],
    last_set: Option<(Vec<(Option<usize>, Spec, Vec<Len>)>, usize, Edit)>,
    /// Texts given to craft_flat as steps ([`shaped`]), and their words.
    shaped: HashMap<Node, Vec<Len>>,
    /// Which texts are shaped, drawn apart from the trees' own draws.
    coin: StdRng,
}

impl Pair {
    fn new(rng: &mut StdRng) -> Self {
        reseed_shapes(rng);
        let mut root = random_stack(rng);
        root.frame.size = [Size::Fill, Size::Fill];
        root.frame = as_root(root.frame);
        let (flat, r) = Tree::new(root);
        let mut tree: LayoutTree<Content> = LayoutTree::new();
        let t = tree.root();
        tree.update_node_params(&t, params(&root.into())).unwrap();
        Pair { flat, last: HashMap::new(), changed: Vec::new(), tree, ids: HashMap::from([(r, t)]), nodes: vec![r], visited: 0, total: 0, multiline: 0, cycles: 0, stale: 0, grid_rows: 0, grid_features: [0; 6], window: [0; 2], last_set: None, shaped: HashMap::new(), coin: StdRng::seed_from_u64(0x5A4E) }
    }

    /// Text `node`'s words, shaped or not.
    fn words(&self, node: Node) -> Vec<Len> {
        self.shaped.get(&node).cloned().unwrap_or_else(|| self.flat.words(node))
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
        let mut item = random_item(rng);
        // Free ones placed at a point now and then (drawn apart, so the
        // trees stay the stream's).
        if item.free { item.place = [random_place(&mut self.coin), random_place(&mut self.coin)]; }
        let wrapped = self.is_wrap(parent);
        // No text in a column wrap: LayoutTree measures one there at its
        // unwrapped width whatever width it is given (a known defect,
        // "column wrap text").
        let column_wrap = wrapped && matches!(self.flat.decl(parent), Decl::Stack(Stack { axis: 1, .. }));
        let (node, spec, content) = match rng.random_range(if column_wrap { 1 } else { 0 }..5) {
            0 => {
                let text = plain_span(Spec { decl: Decl::Text(random_text(rng)), item });
                let Decl::Text(text) = text.decl else { unreachable!() };
                let words = random_words(rng);
                // Half of them measured by the caller, as steps.
                let node = if self.coin.random_range(0..2) == 0 {
                    let node = self.flat.add_shaped(parent, before, text, item, &shaped(&words, text)).unwrap();
                    self.shaped.insert(node, words.clone());
                    node
                } else { self.flat.add_text(parent, before, text, item, &words).unwrap() };
                (node, Spec { decl: Decl::Text(text), item }, Some(Content::Words { words, space: text.space, line: text.line }))
            }
            1 | 2 => {
                let spec = plain_span(Spec { decl: Decl::Leaf(random_leaf(rng)), item });
                let Decl::Leaf(leaf) = spec.decl else { unreachable!() };
                (self.flat.add(parent, before, spec).unwrap(), spec, leaf.content.map(Content::Fixed))
            }
            _ => {
                let mut decl = match rng.random_range(0..6) {
                    0 => Decl::Stack(random_wrap(rng)),
                    1 => Decl::Grid(with_grid_shape(random_grid(rng))),
                    _ => Decl::Stack(random_stack(rng)),
                };
                // In a grid with rows, now and then a grid of those rows
                // (drawn apart).
                if matches!(self.flat.decl(parent), Decl::Grid(Grid { rows: Some(_), .. })) && GRIDS.with(|coin| coin.borrow_mut().random_range(0..3) == 0) {
                    decl = Decl::Grid(Grid { subgrid_rows: true, lanes: false, ..random_grid(&mut self.coin) });
                }
                let spec = plain_span(Spec { decl, item });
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
        let (before, order) = self.snapshot_nodes();
        let at = order.iter().position(|&n| n == node).unwrap();
        self.last_set = Some((before, at, Edit::Remove));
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
        let mut item = if node == self.flat.root() { Item::default() } else { random_item(rng) };
        if item.free { item.place = [random_place(&mut self.coin), random_place(&mut self.coin)]; }
        let spec = match self.flat.decl(node) {
            Decl::Stack(old) => {
                // A wrap stays one.
                let mut stack = if old.wrap.is_some() { Stack { axis: old.axis, ..random_wrap(rng) } } else { random_stack(rng) };
                if node == self.flat.root() { stack.frame.size = [Size::Fill, Size::Fill]; stack.frame = as_root(stack.frame); }
                Spec { decl: Decl::Stack(stack), item }
            }
            Decl::Leaf(old) => {
                let mut leaf = random_leaf(rng);
                // Content is the node's own, as a text's words: kept.
                leaf.content = old.content;
                Spec { decl: Decl::Leaf(leaf), item }
            }
            Decl::Grid(_) => Spec { decl: Decl::Grid(with_grid_shape(random_grid(rng))), item },
            Decl::Text(text) => {
                if rng.random_range(0..2) == 0 {
                    let words = random_words(rng);
                    let (before, order) = self.snapshot_nodes();
                    let at = order.iter().position(|&n| n == node).unwrap();
                    self.last_set = Some((before, at, Edit::Words(words.clone())));
                    if self.shaped.contains_key(&node) {
                        assert!(self.flat.set_shape(node, &shaped(&words, text)));
                        self.shaped.insert(node, words.clone());
                    } else { assert!(self.flat.set_words(node, &words)); }
                    self.tree.update_node_context(&id, Some(Content::Words { words, space: text.space, line: text.line })).unwrap();
                    return;
                }
                Spec { decl: Decl::Text(random_text(rng)), item }
            }
        };
        let spec = plain_span(spec);
        let (before, order) = self.snapshot_nodes();
        let at = order.iter().position(|&n| n == node).unwrap();
        self.last_set = Some((before, at, Edit::Spec(spec)));
        assert!(self.flat.set(node, spec));
        if let Decl::Text(text) = spec.decl {
            let words = self.words(node);
            // Shaped again in its new lines.
            if self.shaped.contains_key(&node) { assert!(self.flat.set_shape(node, &shaped(&words, text))); }
            self.tree.update_node_context(&id, Some(Content::Words { words, space: text.space, line: text.line })).unwrap();
        }
        self.tree.update_node_params(&id, params(&spec)).unwrap();
    }

    /// A new `LayoutTree` of the same tree, solved from scratch: each node's
    /// rectangle.
    fn fresh(&self, window: [Len; 2]) -> HashMap<Node, [Len; 4]> {
        let mut tree: LayoutTree<Content> = LayoutTree::new();
        let root = self.flat.root();
        let r = tree.root();
        tree.update_node_params(&r, params(&Spec { decl: self.flat.decl(root), item: self.flat.item(root) })).unwrap();
        let mut ids = HashMap::from([(root, r)]);
        let mut stack = vec![root];
        while let Some(n) = stack.pop() {
            for c in self.flat.children(n) {
                let spec = Spec { decl: self.flat.decl(c), item: self.flat.item(c) };
                let content = match spec.decl {
                    Decl::Text(text) => Some(Content::Words { words: self.words(c), space: text.space, line: text.line }),
                    Decl::Leaf(Leaf { content: Some(size), .. }) => Some(Content::Fixed(size)),
                    _ => None,
                };
                let id: NodeId = match content {
                    Some(content) => tree.add_node_with_context(&ids[&n], params(&spec), content),
                    None => tree.add_node(&ids[&n], params(&spec)),
                }.unwrap().into();
                ids.insert(c, id);
                stack.push(c);
            }
        }
        craft_flat_oracle::solve(&mut tree, Xy::new(lu(window[0]), lu(window[1]))).unwrap();
        ids.iter().filter_map(|(&n, id)| tree.layout(id).ok().map(|r| (n, [r.x[0], r.x[1], r.y[0], r.y[1]].map(|v| v.units())))).collect()
    }

    /// The tree as nodes in preorder: each one's parent (an index), spec
    /// and words.
    fn snapshot(&self) -> Vec<(Option<usize>, Spec, Vec<Len>)> {
        self.snapshot_nodes().0
    }

    /// [`Pair::snapshot`], with the node at each index.
    fn snapshot_nodes(&self) -> (Vec<(Option<usize>, Spec, Vec<Len>)>, Vec<Node>) {
        let mut order = Vec::new();
        let mut out = Vec::new();
        let mut stack = vec![(self.flat.root(), None)];
        while let Some((n, parent)) = stack.pop() {
            let at = out.len();
            out.push((parent, Spec { decl: self.flat.decl(n), item: self.flat.item(n) }, self.words(n)));
            order.push(n);
            let children: Vec<Node> = self.flat.children(n).collect();
            for &c in children.iter().rev() { stack.push((c, Some(at))); }
        }
        (out, order)
    }

    /// Solves both and compares every node: exactly, to the unit.
    fn check(&mut self, window: [Len; 2], context: &str) {
        craft_flat::engine::NOT_CONVERGED.store(false, std::sync::atomic::Ordering::Relaxed);
        let previous = std::mem::replace(&mut self.window, window);
        let last_set = self.last_set.take();
        let mut changed = std::mem::take(&mut self.changed);
        self.visited += self.flat.solve_changes(window, &mut changed);
        let converged = !craft_flat::engine::NOT_CONVERGED.load(std::sync::atomic::Ordering::Relaxed);
        if !converged {
            // A cycle (as a length from a ratio over a text that wraps can
            // make): LayoutTree breaks it its own way, and neither is
            // compared.
            if differ(&self.snapshot(), window).1 {
                self.cycles += 1;
                self.flat.solve_from_scratch(window);
                let live = self.shown();
                self.last = live.iter().map(|&n| (n, self.flat.size_of(n))).collect();
                self.changed = changed;
                craft_flat_oracle::solve(&mut self.tree, Xy::new(lu(window[0]), lu(window[1]))).unwrap();
                let _ = (previous, last_set);
                return;
            }
            for (axis, changed) in &self.flat.last_passes() {
                eprintln!("pass {axis}: {:?}", changed.iter().map(|&(s, v)| (s, v as f64 / 65536.0)).collect::<Vec<_>>());
            }
            if std::env::var("DUMP").is_ok() {
                let (nodes, order) = self.snapshot_nodes();
                for (k, ((parent, spec, _), n)) in nodes.iter().zip(&order).enumerate() { eprintln!("#{k} slot {} parent {parent:?}: {spec:?}", n.slot()); }
            }
            panic!("{context}: the solve did not converge");
        }
        self.total += self.nodes.len();
        // The incremental solve as a solve from scratch gives it.
        let live = self.shown();
        let incremental: Vec<[Len; 2]> = live.iter().map(|&n| self.flat.size_of(n)).collect();
        // Every size that changed is reported.
        for (k, &n) in live.iter().enumerate() {
            if self.last.get(&n) != Some(&incremental[k]) {
                assert!(changed.binary_search(&(n.slot() as u32)).is_ok(), "{context}: {:?} changed from {:?} to {:?}, not reported", self.flat.decl(n), self.last.get(&n), incremental[k]);
            }
        }
        self.last = live.iter().copied().zip(incremental.iter().copied()).collect();
        self.changed = changed;
        let index: HashMap<Node, usize> = live.iter().enumerate().map(|(k, &n)| (n, k)).collect();
        self.flat.solve_from_scratch(window);
        for (k, &node) in live.iter().enumerate() {
            let fresh = self.flat.size_of(node);
            if fresh != incremental[k] {
                let path: Vec<String> = std::iter::successors(Some(node), |&n| self.flat.parent(n)).map(|n| format!("{:?}", self.flat.decl(n))).collect();
                for c in self.flat.children(node).filter(|c| index.contains_key(c)) {
                    eprintln!("  child {:?} {:?}: incremental {:?} from scratch {:?}", c, self.flat.decl(c), incremental[index[&c]], self.flat.size_of(c));
                }
                if std::env::var("DUMP").is_ok() {
                    let (nodes, order) = self.snapshot_nodes();
                    for (k, (parent, spec, words)) in nodes.iter().enumerate() {
                        let n = order[k];
                        let inc = index.get(&n).map(|&i| incremental[i]);
                        eprintln!("{k} parent {parent:?} {:?} {:?} words {words:?}\n    incremental {inc:?} scratch {:?}", spec.decl, spec.item, self.flat.size_of(n));
                    }
                }
                if let Some((before, at, spec)) = &last_set {
                    if std::env::var("SURVEY").is_err() { eprintln!("{}", minimize_set(before.clone(), *at, spec.clone(), previous, window)); }
                }
                panic!("{context}{}: incremental {:?} from scratch {fresh:?}\n path (node first):\n  {}", if converged { "" } else { " (the incremental solve did not converge)" }, incremental[k], path.join("\n  "));
            }
        }
        craft_flat_oracle::solve(&mut self.tree, Xy::new(lu(window[0]), lu(window[1]))).unwrap();
        let mut rects = HashMap::new();
        self.flat.walk(|node, rect| { rects.insert(node, rect); });
        let shown = self.shown();
        assert_eq!(rects.len(), shown.len(), "{context}: the walk visits every shown node");
        // Grids whose items take more than one row, and what of a grid's
        // the trees have.
        for &node in &self.nodes {
            if let Decl::Grid(grid) = self.flat.decl(node) {
                if self.flat.children(node).count() > grid.columns as usize { self.grid_rows += 1; }
                let items: Vec<Item> = self.flat.children(node).map(|c| self.flat.item(c)).collect();
                let spanning = items.iter().any(|i| i.span[0] > 1 || i.span[1] > 1);
                let features = [
                    items.iter().any(|i| i.span[0] > 1 || i.span[1] > 1 || i.start != [0, 0]),
                    grid.rows.is_some() && !grid.lanes && !items.is_empty(),
                    grid.subgrid_rows && !items.is_empty() && self.flat.parent(node).is_some_and(|p| matches!(self.flat.decl(p), Decl::Grid(Grid { rows: Some(_), .. }))),
                    spanning && grid.template.is_some_and(|t| t.as_slice().contains(&craft_flat::Track::Content)),
                    grid.template.is_some_and(|t| t.len() > 4) && !items.is_empty(),
                    grid.lanes && grid.template.is_some() && items.len() > 1,
                ];
                for (k, &on) in features.iter().enumerate() { if on { self.grid_features[k] += 1; } }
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
            return;
        }
        let mut fresh: Option<HashMap<Node, [Len; 4]>> = None;
        for &node in &shown {
            let r = self.tree.layout(&self.ids[&node]).unwrap();
            let theirs = [r.x[0], r.x[1], r.y[0], r.y[1]].map(|v| v.units());
            let ours = rects[&node];
            let off = (0..4).map(|e| (ours[e] - theirs[e]).abs()).max().unwrap();
            if off > 0 {
                // LayoutTree's incremental solve stale: from scratch it
                // lays out as ours does everywhere.
                let fresh = fresh.get_or_insert_with(|| self.fresh(window));
                if shown.iter().all(|n| fresh.get(n) == rects.get(n)) {
                    if self.stale == 0 { eprintln!("{context}: LayoutTree's incremental solve differs from its own from scratch (ours agrees with that) at {:?}", self.flat.decl(node)); }
                    self.stale += 1;
                    return;
                }
                let px = |r: [Len; 4]| r.map(|v| v as f64 / 65536.0);
                let theirs_of = |n: Node| { let r = self.tree.layout(&self.ids[&n]).unwrap(); [r.x[0], r.x[1], r.y[0], r.y[1]].map(|v| v.units()) };
                let mut below = Vec::new();
                let mut stack = vec![(self.flat.parent(node).unwrap_or(node), 1)];
                while let Some((n, depth)) = stack.pop() {
                    for c in self.flat.children(n) {
                        below.push(format!("{:indent$}{:?} {:?}\n{:indent$}  ours {:?} theirs {:?}", "", self.flat.decl(c), self.flat.item(c), "", rects.get(&c).map(|&r| px(r)), self.tree.layout(&self.ids[&c]).ok().map(|_| px(theirs_of(c))), indent = depth * 2));
                        stack.push((c, depth + 1));
                    }
                }
                eprintln!("subtree of the node:\n{}", below.join("\n"));
                eprintln!("LayoutTree's warnings: {:?}", self.tree.warnings());
                let fresh = self.fresh(window);
                eprintln!("LayoutTree from scratch: {:?}", px(fresh[&node]));
                if std::env::var("SURVEY").is_err() { eprintln!("{}", minimize(self.snapshot(), window)); }
                if let Some(parent) = self.flat.parent(node) {
                    eprintln!("children: ours {} theirs {}", self.flat.children(parent).count(), self.tree.children(&self.ids[&parent]).unwrap().count());
                    for c in self.flat.children(parent) { eprintln!("   {:?} hidden {}", self.flat.kind(c), frame_of(&self.flat.decl(c)).hidden); }
                }
                let parent = self.flat.parent(node).unwrap_or(node);
                let node = parent;
                let children: Vec<String> = self.flat.children(node).map(|c| format!("  {:?} {:?}\n    ours {:?} theirs {:?}", self.flat.decl(c), self.flat.item(c), rects.get(&c).map(|&r| px(r)), self.tree.layout(&self.ids[&c]).ok().map(|_| px(theirs_of(c))))).collect();
                panic!("{context}: ours {:?} theirs {:?}\n parent {:?}\n  ours {:?} theirs {:?}\n its children:\n{}", px(ours), px(theirs), self.flat.decl(node), rects.get(&node).map(|&r| px(r)), self.tree.layout(&self.ids[&node]).ok().map(|_| px(theirs_of(node))), children.join("\n"));
            }
            assert_eq!(self.flat.size_of(node), [ours[1] - ours[0], ours[3] - ours[2]], "{context}: size_of");
        }
        // Each shown grid's tracks and its items' cells as LayoutTree's.
        for &node in &shown {
            let Some(&rect) = rects.get(&node) else { continue };
            let view = self.tree.view(&self.ids[&node]).unwrap();
            if let Some(tracks) = self.flat.grid_tracks(node) {
                let geometry = view.grid_geometry().expect("LayoutTree's grid has tracks");
                let ours: [Vec<[Len; 2]>; 2] = [0, 1].map(|axis| tracks[axis].iter().map(|e| e.map(|v| v + rect[2 * axis])).collect());
                let theirs: [Vec<[Len; 2]>; 2] = [&geometry.columns, &geometry.rows].map(|t| t.iter().map(|e| e.map(|v| v.units())).collect());
                assert_eq!(ours, theirs, "{context}: grid tracks of {:?}", self.flat.decl(node));
            }
            if self.flat.parent(node).is_some_and(|p| self.flat.kind(p) == craft_flat::Kind::Grid) && self.flat.in_flow(node) {
                assert_eq!(self.flat.grid_cell(node), view.grid_cell(), "{context}: grid cell of {:?} {:?}", self.flat.decl(node), self.flat.item(node));
            }
        }
    }
}

/// `SALT=<n>`: other trees than the default stream's, by seed xor `n`.
fn salt() -> u64 { std::env::var("SALT").ok().and_then(|v| v.parse().ok()).unwrap_or(0) }

/// `SURVEY=1`: every failing seed of the edit runs counted, none
/// minimized. Does nothing otherwise.
#[test]
fn survey_failing_seeds() {
    let window = [PX * 640, PX * 480];
    // Every container's summary kept, so edits exercise them.
    craft_flat::WIDE.store(0, std::sync::atomic::Ordering::Relaxed);
    if std::env::var("SURVEY").is_ok() {
        let failed: Vec<u64> = (0..1000u64).filter(|&seed| std::panic::catch_unwind(|| {
            let mut rng = StdRng::seed_from_u64(seed ^ salt());
            let mut pair = Pair::new(&mut rng);
            for _ in 0..rng.random_range(1..60) { pair.add(&mut rng); }
            pair.check(window, "built");
            let steps = if std::env::var("BUILT").is_ok() { 0 } else { 30 };
            for step in 0..steps {
                match rng.random_range(0..6) {
                    0 | 1 => pair.add(&mut rng),
                    2 => pair.remove(&mut rng),
                    3 => pair.move_one(&mut rng),
                    _ => pair.set(&mut rng),
                }
                let window = if step % 5 == 4 { [PX * 600, PX * 450] } else { window };
                pair.check(window, "step");
            }
        }).is_err()).collect();
        panic!("{} seeds failed: {failed:?}", failed.len());
    }
}

// The seeds in four parts, each its own test, run side by side.

#[test]
fn the_prototype_lays_out_as_layout_tree_through_edits_0() { prototype_through_edits(0..250); }
#[test]
fn the_prototype_lays_out_as_layout_tree_through_edits_1() { prototype_through_edits(250..500); }
#[test]
fn the_prototype_lays_out_as_layout_tree_through_edits_2() { prototype_through_edits(500..750); }
#[test]
fn the_prototype_lays_out_as_layout_tree_through_edits_3() { prototype_through_edits(750..1000); }

/// Seeds `seeds` (from `FROM=<n>` on): each a random tree built, then 30
/// random edits, every solve checked against a solve from scratch and
/// against LayoutTree.
fn prototype_through_edits(seeds: std::ops::Range<u64>) {
    let window = [PX * 640, PX * 480];
    // Every container's summary kept, so edits exercise them.
    craft_flat::WIDE.store(0, std::sync::atomic::Ordering::Relaxed);
    let mut checked = 0;
    let (mut visited, mut total, mut multiline, mut cycles, mut grid_rows, mut stale) = (0, 0, 0, 0, 0, 0);
    let mut grid_features = [0; 6];
    let from: u64 = std::env::var("FROM").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    let count = (seeds.end - seeds.start) as usize;
    for seed in seeds.start.max(from)..seeds.end {
        let mut rng = StdRng::seed_from_u64(seed ^ salt());
        let mut pair = Pair::new(&mut rng);
        for _ in 0..rng.random_range(1..60) { pair.add(&mut rng); }
        pair.check(window, &format!("seed {seed}, built"));
        for step in 0..30 {
            let op = match rng.random_range(0..6) {
                0 | 1 => { pair.add(&mut rng); "add" }
                2 => { pair.remove(&mut rng); "remove" }
                3 => { pair.move_one(&mut rng); "move" }
                _ => { pair.set(&mut rng); "set" }
            };
            // Every fifth step in a smaller window, with the edit: the
            // solve after it, and the one back, lay out a window change.
            let window = if step % 5 == 4 { [PX * 600, PX * 450] } else { window };
            pair.check(window, &format!("seed {seed}, step {step} after {op} in {}x{}", window[0] / PX, window[1] / PX));
            checked += pair.nodes.len();
        }
        visited += pair.visited;
        total += pair.total;
        multiline += pair.multiline;
        cycles += pair.cycles;
        stale += pair.stale;
        grid_rows += pair.grid_rows;
        for k in 0..6 { grid_features[k] += pair.grid_features[k]; }
    }
    println!("solves laid out {visited} of {total} nodes ({:.0}%); {multiline} wraps seen breaking into lines", 100.0 * visited as f64 / total as f64);
    println!("{cycles} checks not compared: LayoutTree found a cycle; {stale}: its incremental solve was stale; {grid_rows} grids seen with several rows");
    // About eighteen of each a seed: at least one.
    println!("grids seen with items spanning or placed {}, a row template {}, their parent's rows {}, a content track and a span {}, over four columns {}, lanes over a template {}", grid_features[0], grid_features[1], grid_features[2], grid_features[3], grid_features[4], grid_features[5]);
    if from <= seeds.start {
        assert!(grid_rows > count, "grids have several rows");
        assert!(grid_features.iter().all(|&n| n > count / 10), "grids of each feature are seen");
        assert!(multiline > count, "wraps break into lines");
    }
    println!("{checked} node checks, all exact");
}

/// Both engines from scratch on `nodes` (as [`Pair::snapshot`] gives them):
/// the nodes (by index) whose rectangles differ by more than a unit, and
/// whether LayoutTree saw a cycle.
fn differ(nodes: &[(Option<usize>, Spec, Vec<Len>)], window: [Len; 2]) -> (Vec<usize>, bool) {
    let (off, cycle, _) = differ_rects(nodes, window);
    (off, cycle)
}

/// [`differ`], with both engines' rectangles by index (ours, theirs).
fn differ_rects(nodes: &[(Option<usize>, Spec, Vec<Len>)], window: [Len; 2]) -> (Vec<usize>, bool, Vec<(Option<[Len; 4]>, Option<[Len; 4]>)>) {
    let (mut flat, root) = Tree::new(nodes[0].1);
    let mut tree: LayoutTree<Content> = LayoutTree::new();
    let r = tree.root();
    tree.update_node_params(&r, params(&nodes[0].1)).unwrap();
    let mut handles = vec![(root, r)];
    for (parent, spec, words) in &nodes[1..] {
        let (p, q) = handles[parent.unwrap()];
        let (node, content) = match spec.decl {
            Decl::Text(text) => (flat.add_text(p, None, text, spec.item, words).unwrap(), Some(Content::Words { words: words.clone(), space: text.space, line: text.line })),
            Decl::Leaf(Leaf { content: Some(size), .. }) => (flat.add(p, None, *spec).unwrap(), Some(Content::Fixed(size))),
            _ => (flat.add(p, None, *spec).unwrap(), None),
        };
        let id: NodeId = match content { Some(c) => tree.add_node_with_context(&q, params(spec), c), None => tree.add_node(&q, params(spec)) }.unwrap().into();
        handles.push((node, id));
    }
    flat.solve(window);
    craft_flat_oracle::solve(&mut tree, Xy::new(lu(window[0]), lu(window[1]))).unwrap();
    let cycle = tree.warnings().iter().any(|w| format!("{w:?}").contains("Cycle"));
    let mut ours = HashMap::new();
    flat.walk(|n, rect| { ours.insert(n, rect); });
    let rects: Vec<(Option<[Len; 4]>, Option<[Len; 4]>)> = handles.iter().map(|(n, id)| {
        (ours.get(n).copied(), tree.layout(id).ok().map(|b| [b.x[0], b.x[1], b.y[0], b.y[1]].map(|v| v.units())))
    }).collect();
    let off = rects.iter().enumerate().filter(|(_, (a, b))| match (a, b) {
        (Some(a), Some(b)) => (0..4).any(|e| (a[e] - b[e]).abs() > 0),
        _ => false,
    }).map(|(k, _)| k).collect();
    (off, cycle, rects)
}

/// `nodes` with subtrees removed while the engines still differ: the
/// smallest failing tree found, printed with both engines' rectangles.
fn minimize(mut nodes: Vec<(Option<usize>, Spec, Vec<Len>)>, window: [Len; 2]) -> String {
    let fails = |nodes: &[(Option<usize>, Spec, Vec<Len>)]| { let (off, cycle) = differ(nodes, window); !off.is_empty() && !cycle };
    if !fails(&nodes) { return "minimize: from scratch the engines agree".into(); }
    let mut k = nodes.len() - 1;
    while k >= 1 {
        if k < nodes.len() {
            // Without node k and its subtree (later nodes whose ancestry
            // reaches k), indices remapped.
            let mut gone = vec![false; nodes.len()];
            for i in k..nodes.len() { gone[i] = i == k || nodes[i].0.is_some_and(|p| gone[p]); }
            let mut map = vec![usize::MAX; nodes.len()];
            let mut kept = Vec::new();
            for (i, n) in nodes.iter().enumerate() {
                if gone[i] { continue; }
                map[i] = kept.len();
                kept.push((n.0.map(|p| map[p]), n.1, n.2.clone()));
            }
            if fails(&kept) { nodes = kept; }
        }
        k -= 1;
    }
    // Then each field of each node back to its default while they differ.
    loop {
        let mut simpler = false;
        for k in 0..nodes.len() {
            for m in 0..MUTATIONS {
                let mut trial = nodes.clone();
                if mutate(&mut trial[k].1, m) && fails(&trial) { nodes = trial; simpler = true; }
            }
        }
        if !simpler { break; }
    }
    let (off, _, rects) = differ_rects(&nodes, window);
    let px = |r: Option<[Len; 4]>| r.map(|r| r.map(|v| v as f64 / 65536.0));
    let mut out = format!("minimized to {} nodes (differing: {off:?}):\n", nodes.len());
    for (i, (parent, spec, words)) in nodes.iter().enumerate() {
        let depth = std::iter::successors(*parent, |&p| nodes[p].0).count();
        out += &format!("{:indent$}#{i} {:?} {:?}{}\n", "", spec.decl, spec.item, if words.is_empty() { String::new() } else { format!(" words {:?}", words) }, indent = depth * 2);
        out += &format!("{:indent$}   ours {:?} theirs {:?}\n", "", px(rects[i].0), px(rects[i].1), indent = depth * 2);
    }
    out
}

/// `nodes` built and solved in `before`, node `at` set to `spec` and solved
/// again in `after`: the nodes (by index) whose sizes the incremental solve
/// gives other than a solve from scratch, and both sizes.
fn set_differs(nodes: &[(Option<usize>, Spec, Vec<Len>)], at: usize, spec: &Edit, before: [Len; 2], after: [Len; 2]) -> Vec<(usize, [Len; 2], [Len; 2])> {
    let (mut flat, root) = Tree::new(nodes[0].1);
    let mut handles = vec![root];
    for (parent, spec, words) in &nodes[1..] {
        let p = handles[parent.unwrap()];
        handles.push(match spec.decl {
            Decl::Text(text) => flat.add_text(p, None, text, spec.item, words).unwrap(),
            _ => flat.add(p, None, *spec).unwrap(),
        });
    }
    flat.solve(before);
    match spec {
        Edit::Spec(spec) => { flat.set(handles[at], *spec); }
        Edit::Words(words) => { flat.set_words(handles[at], words); }
        Edit::Remove => { flat.remove(handles[at]); }
    }
    flat.solve(after);
    let live: Vec<bool> = handles.iter().map(|&n| flat.contains(n)).collect();
    let incremental: Vec<[Len; 2]> = handles.iter().map(|&n| if flat.contains(n) { flat.size_of(n) } else { [0; 2] }).collect();
    flat.solve_from_scratch(after);
    handles.iter().enumerate().filter(|&(k, _)| live[k]).filter_map(|(k, &n)| (flat.size_of(n) != incremental[k]).then(|| (k, incremental[k], flat.size_of(n)))).collect()
}

/// The tree before a `set` the incremental solve gets wrong, with subtrees
/// not holding the node set removed while it still does: printed.
fn minimize_set(mut nodes: Vec<(Option<usize>, Spec, Vec<Len>)>, mut at: usize, spec: Edit, before: [Len; 2], after: [Len; 2]) -> String {
    if set_differs(&nodes, at, &spec, before, after).is_empty() { return "minimize_set: rebuilt, the incremental solve agrees".into(); }
    let mut k = nodes.len() - 1;
    while k >= 1 {
        let holds = std::iter::successors(Some(at), |&i| nodes[i].0).any(|i| i == k);
        if k < nodes.len() && !holds {
            let mut gone = vec![false; nodes.len()];
            for i in k..nodes.len() { gone[i] = i == k || nodes[i].0.is_some_and(|p| gone[p]); }
            let mut map = vec![usize::MAX; nodes.len()];
            let mut kept = Vec::new();
            for (i, n) in nodes.iter().enumerate() {
                if gone[i] { continue; }
                map[i] = kept.len();
                kept.push((n.0.map(|p| map[p]), n.1, n.2.clone()));
            }
            if !set_differs(&kept, map[at], &spec, before, after).is_empty() { nodes = kept; at = map[at]; }
        }
        k -= 1;
    }
    // Then each field of each node, back to its default while the
    // difference stays.
    let mut spec = spec;
    loop {
        let mut simpler = false;
        for k in 0..=nodes.len() {
            for m in 0..MUTATIONS {
                let (mut trial, mut trial_spec) = (nodes.clone(), spec.clone());
                let changed = if k == nodes.len() { match &mut trial_spec { Edit::Spec(s) => mutate(s, m), _ => false } } else { mutate(&mut trial[k].1, m) };
                if changed && !set_differs(&trial, at, &trial_spec, before, after).is_empty() { nodes = trial; spec = trial_spec; simpler = true; }
            }
        }
        if !simpler { break; }
    }
    let off = set_differs(&nodes, at, &spec, before, after);
    let mut out = format!("set minimized to {} nodes, node #{at} set to {:?}; windows {:?} then {:?}\n", nodes.len(), spec, before.map(|v| v / PX), after.map(|v| v / PX));
    for (i, (parent, spec, words)) in nodes.iter().enumerate() {
        let depth = std::iter::successors(*parent, |&p| nodes[p].0).count();
        out += &format!("{:indent$}#{i} {:?} {:?}{}\n", "", spec.decl, spec.item, if words.is_empty() { String::new() } else { format!(" words {:?}", words) }, indent = depth * 2);
    }
    for (k, inc, fresh) in off { out += &format!("  #{k}: incremental {inc:?} from scratch {fresh:?}\n"); }
    out
}

const MUTATIONS: usize = 22;

/// `spec` with field `m` back to its default: whether that changed it.
fn mutate(spec: &mut Spec, m: usize) -> bool {
    let before = *spec;
    let frame = match &mut spec.decl {
        Decl::Stack(stack) => {
            match m {
                18 => stack.gap = 0,
                19 => stack.arrange = FlatArrange::Start,
                20 => if stack.wrap.is_some() { stack.wrap = Some(0) },
                21 => { stack.line_align = FlatArrange::Start; stack.line_stretch = false; stack.balance = false; stack.last_line = None }
                _ => {}
            }
            &mut stack.frame
        }
        Decl::Leaf(leaf) => &mut leaf.frame,
        Decl::Text(text) => &mut text.frame,
        Decl::Grid(grid) => {
            if m == 18 { grid.gap = [0; 2]; }
            &mut grid.frame
        }
    };
    match m {
        0 | 1 => frame.size[m] = Size::Fit,
        2 | 3 => frame.padding[m - 2] = [0; 2],
        4 | 5 => frame.min[m - 4] = None,
        6 | 7 => frame.max[m - 6] = None,
        8 | 9 => frame.rule[m - 8] = Rule::default(),
        10 | 11 => frame.flipped[m - 10] = false,
        12 | 13 => spec.item.margin[m - 12] = [0; 2],
        14 | 15 => spec.item.align[m - 14] = Align::Start,
        16 => spec.item.fill_weight = PX,
        17 => if let Decl::Leaf(leaf) = &mut spec.decl { leaf.content = None },
        _ => {}
    }
    *spec != before
}

fn frame_of(decl: &Decl) -> Frame {
    match decl {
        Decl::Stack(stack) => stack.frame,
        Decl::Leaf(leaf) => leaf.frame,
        Decl::Text(text) => text.frame,
        Decl::Grid(grid) => grid.frame,
    }
}

#[test]
fn snapped_to_a_pixel_grid_the_rectangles_are_ours_snapped_edge_by_edge() {
    let window = [PX * 640, PX * 480];
    craft_flat::WIDE.store(0, std::sync::atomic::Ordering::Relaxed);
    let (mut checked, mut cycles) = (0, 0);
    for seed in 0..400u64 {
        let mut rng = StdRng::seed_from_u64(seed ^ salt());
        let mut pair = Pair::new(&mut rng);
        for _ in 0..rng.random_range(1..60) { pair.add(&mut rng); }
        let scale = [1.25, 1.5, 2.0, 2.25, 3.0, 1.75, 2.625][seed as usize % 7];
        let factor = craft_layout::Factor::from_f64(scale);
        pair.tree.set_pixel_scale(craft_layout::PixelScale::new(factor));
        pair.flat.solve(window);
        craft_flat_oracle::solve(&mut pair.tree, Xy::new(lu(window[0]), lu(window[1]))).unwrap();
        if pair.tree.warnings().iter().any(|w| matches!(w, craft_layout::LayoutWarning::Cycle { .. })) { cycles += 1; continue; }
        let mut rects = HashMap::new();
        pair.flat.walk(|node, rect| { rects.insert(node, rect.map(|e| craft_flat::snap_edge(e, factor.units()))); });
        for node in pair.shown() {
            let r = pair.tree.layout(&pair.ids[&node]).unwrap();
            let theirs = [r.x[0], r.x[1], r.y[0], r.y[1]].map(|v| v.units());
            assert_eq!(rects[&node], theirs, "seed {seed} at scale {scale}: {:?}", pair.flat.decl(node));
            checked += 1;
        }
    }
    println!("{checked} snapped rectangles, all exact; {cycles} trees not compared (cycles)");
}

// Shapes: outlines, corner containment, contour spacing, turns, layout
// transforms and minimums from a ratio (`craft_flat::geometry`).

thread_local! {
    /// Draws for shapes, where a test asks for them (`with_shape`), apart
    /// from each test's stream: the trees are the stream's, shaped.
    static SHAPES: std::cell::RefCell<Option<StdRng>> = const { std::cell::RefCell::new(None) };
}

/// Shapes drawn afresh for each tree, from its stream's state (its stream
/// not advanced): a seed's trees the same from any `FROM`.
fn reseed_shapes(rng: &StdRng) {
    SHAPES.with(|coin| if let Some(coin) = coin.borrow_mut().as_mut() { *coin = StdRng::seed_from_u64(rng.clone().random::<u64>() ^ 0x5A9E) });
}

/// `frame` of a stack, a leaf or a text with a random shape, where the
/// test draws shapes ([`SHAPES`]); else as it is.
fn with_shape(frame: Frame, text: bool) -> Frame {
    SHAPES.with(|coin| match coin.borrow_mut().as_mut() { Some(coin) => random_shape(coin, frame, text), None => frame })
}

/// A root's `frame` (its size the window's): neither turned nor with a
/// minimum from a ratio, which take a size its declarations fix or fit.
fn as_root(mut frame: Frame) -> Frame {
    frame.shape.turn = craft_flat::geometry::Turn::None;
    frame.min = frame.min.map(|b| b.filter(|b| !matches!(b, Bound::Aspect(_))));
    frame
}

/// `grid` shaped as [`with_shape`] shapes a stack: never turned (refused)
/// nor with a minimum from a ratio (its size may have changed to fill);
/// kept off its corners only with equal tracks, as craft_flat carries.
fn with_grid_shape(grid: Grid) -> Grid {
    let mut frame = with_shape(grid.frame, false);
    frame.shape.turn = craft_flat::geometry::Turn::None;
    frame.min = frame.min.map(|b| b.filter(|b| !matches!(b, Bound::Aspect(_))));
    if (grid.template.is_some() || grid.fill.is_some() || grid.lanes) && frame.shape.avoids_corners() { frame.shape.containment = craft_flat::geometry::Containment::Box; }
    if grid.subgrid_rows && frame.shape.containment == craft_flat::geometry::Containment::AvoidCornersPerItem { frame.shape.containment = craft_flat::geometry::Containment::Box; }
    Grid { frame, ..grid }
}

/// `frame` with a random outline, containment and contour spacing; turned
/// or transformed where its declarations fix its size; and now and then a
/// minimum from a ratio along an axis it fits its content.
fn random_shape(coin: &mut StdRng, mut frame: Frame, text: bool) -> Frame {
    use craft_flat::geometry::{Containment, Fit, Linear, Outline, Transform, Turn, exact_extent};
    let radius = |coin: &mut StdRng| PX * coin.random_range(0..24) + coin.random_range(0..4) * (PX / 4);
    let radii = |coin: &mut StdRng| if coin.random_range(0..2) == 0 { [radius(coin); 4] } else { [radius(coin), radius(coin), radius(coin), radius(coin)] };
    let shape = &mut frame.shape;
    shape.outline = match coin.random_range(0..9) {
        0..=2 => Outline::Rounded(radii(coin)),
        3 | 4 => Outline::Capsule,
        5 => Outline::Superellipse(radii(coin), [0, PX / 2, PX, 2 * PX, 4 * PX][coin.random_range(0..5)]),
        6 => Outline::Ellipse,
        _ => Outline::Rect,
    };
    shape.containment = match coin.random_range(0..10) { 0..=3 => Containment::AvoidCorners, 4 | 5 => Containment::AvoidCornersPerItem, 6 => [Containment::FollowShape, Containment::FollowShapeCenter][coin.random_range(0..2)], _ => Containment::Box };
    shape.contour = coin.random_range(0..3) == 0;
    if (0..2).all(|axis| exact_extent(&frame, axis).is_some()) {
        let factor = |coin: &mut StdRng| coin.random_range(-2 * PX..2 * PX);
        frame.shape.turn = match coin.random_range(0..8) {
            0 => Turn::Quarter,
            1 => {
                // A rotation, a scale or any map.
                let angle = coin.random_range(0..360) as f64 * core::f64::consts::PI / 180.0;
                let (sin, cos) = ((angle.sin() * 65536.0).round() as Len, (angle.cos() * 65536.0).round() as Len);
                let linear = match coin.random_range(0..3) {
                    0 => Linear { a: cos, b: sin, c: -sin, d: cos },
                    1 => Linear { a: coin.random_range(PX / 4..3 * PX), b: 0, c: 0, d: coin.random_range(PX / 4..3 * PX) },
                    _ => Linear { a: factor(coin), b: factor(coin), c: factor(coin), d: factor(coin) },
                };
                Turn::Linear(Transform { linear, fit: [Fit::MaxArea, Fit::Scale, Fit::Reflow][coin.random_range(0..3)] })
            }
            _ => Turn::None,
        };
    }
    for axis in 0..2 {
        let ratio = |f: &Frame| matches!(f.size[1 - axis], Size::Aspect(_)) || matches!(f.min[1 - axis], Some(Bound::Aspect(_)));
        // (On a text, along y alone: its width from its height is a cycle.)
        if frame.size[axis] == Size::Fit && !(text && axis == 0) && !matches!(frame.max[axis], Some(Bound::MinContent | Bound::Automatic)) && !frame.rule[axis].stretch && !ratio(&frame) && coin.random_range(0..5) == 0 {
            frame.min[axis] = Some(Bound::Aspect(coin.random_range(PX / 2..2 * PX)));
        }
    }
    frame
}

#[test]
fn shapes_lay_out_as_layout_tree_through_edits_0() { shapes_through_edits(0..150); }
#[test]
fn shapes_lay_out_as_layout_tree_through_edits_1() { shapes_through_edits(150..300); }
#[test]
fn shapes_lay_out_as_layout_tree_through_edits_2() { shapes_through_edits(300..450); }
#[test]
fn shapes_lay_out_as_layout_tree_through_edits_3() { shapes_through_edits(450..600); }

/// [`prototype_through_edits`] over trees whose stacks, leaves and texts
/// are shaped ([`random_shape`]).
fn shapes_through_edits(seeds: std::ops::Range<u64>) {
    SHAPES.with(|coin| *coin.borrow_mut() = Some(StdRng::seed_from_u64(0)));
    prototype_through_edits(seeds);
}

/// Both engines from scratch on `nodes`, in `window`: every rectangle the
/// same, to the unit.
fn agree(nodes: &[(Option<usize>, Spec, Vec<Len>)], window: [Len; 2]) -> Vec<(Option<[Len; 4]>, Option<[Len; 4]>)> {
    let (off, cycle, rects) = differ_rects(nodes, window);
    assert!(!cycle, "LayoutTree found a cycle");
    assert!(off.is_empty(), "differing {off:?}: {rects:?}");
    rects
}

fn sized(size: [Size; 2]) -> Frame { Frame { size, ..Frame::DEFAULT } }

/// A pill of a label, kept off its ends and at least as wide as it is
/// high, among others in a row, as craft_ui's chips: laid out as
/// LayoutTree lays it out.
#[test]
fn a_pill_keeps_its_label_off_its_ends() {
    use craft_flat::geometry::{Containment, Outline};
    let row = Stack { frame: sized([Size::Fill, Size::Fit]), axis: 0, gap: 6 * PX, ..Stack::DEFAULT };
    let mut pill = sized([Size::Fit, Size::Fit]);
    pill.padding = [[2 * PX; 2], [3 * PX; 2]];
    pill.shape.outline = Outline::Capsule;
    pill.shape.containment = Containment::AvoidCorners;
    pill.min[0] = Some(Bound::Aspect(PX));
    let label = Leaf { frame: sized([Size::Fit, Size::Fit]), content: Some([40 * PX, 14 * PX]) };
    let dot = Leaf { frame: sized([Size::Fit, Size::Fit]), content: Some([2 * PX, 14 * PX]) };
    let pill = |child| vec![(Some(0), Spec::from(Stack { frame: pill, axis: 0, ..Stack::DEFAULT }), vec![]), (Some(1), Spec::from(child), vec![])];
    for child in [label, dot] {
        let mut nodes = vec![(None, Spec::from(row), vec![])];
        nodes.extend(pill(child));
        let rects = agree(&nodes, [320 * PX, 200 * PX]);
        let [pill, label] = [rects[1].0.unwrap(), rects[2].0.unwrap()];
        assert!(pill[1] - pill[0] >= pill[3] - pill[2], "at least as wide as high: {pill:?}");
        assert!(label[0] - pill[0] > 2 * PX || label[2] - pill[2] > 3 * PX, "its label off its round ends: {pill:?} {label:?}");
    }
}

/// A box with rounded corners keeps its children off them item by item:
/// its first and last children inset the most.
#[test]
fn corners_are_kept_clear_item_by_item() {
    use craft_flat::geometry::{Containment, Outline};
    let mut column = Stack { frame: sized([Size::Px(200 * PX), Size::Px(96 * PX)]), axis: 1, gap: 4 * PX, ..Stack::DEFAULT };
    column.frame.padding = [[2 * PX; 2], [2 * PX; 2]];
    column.frame.shape.outline = Outline::Rounded([24 * PX; 4]);
    column.frame.shape.containment = Containment::AvoidCornersPerItem;
    // Labels, not bands: a band (a child that fills) reaches the edges.
    let row = Leaf { frame: sized([Size::Fit, Size::Fit]), content: Some([120 * PX, 20 * PX]) };
    let mut nodes = vec![(None, Spec::from(Stack { frame: sized([Size::Fill, Size::Fill]), ..Stack::DEFAULT }), vec![]), (Some(0), Spec::from(column), vec![])];
    for _ in 0..4 { nodes.push((Some(1), Spec::from(row), vec![])); }
    let rects = agree(&nodes, [400 * PX, 300 * PX]);
    let start = |k: usize| rects[k].0.unwrap()[0];
    assert!(start(2) > start(3) && start(5) > start(4), "the ends inset more than the middle: {rects:?}");
}

/// Circles in a row spaced by their shapes sit closer than their boxes,
/// and the row is the shorter for it.
#[test]
fn contour_spacing_nestles_circles() {
    use craft_flat::geometry::Outline;
    let mut row = Stack { frame: sized([Size::Fit, Size::Fit]), axis: 0, gap: 2 * PX, ..Stack::DEFAULT };
    row.frame.shape.contour = true;
    let mut nodes = vec![(None, Spec::from(Stack { frame: sized([Size::Fill, Size::Fill]), ..Stack::DEFAULT }), vec![]), (Some(0), Spec::from(row), vec![])];
    for k in 0..4 {
        let side = if k % 2 == 0 { 60 * PX } else { 12 * PX };
        let mut circle = sized([Size::Px(side), Size::Px(side)]);
        circle.shape.outline = if k < 3 { Outline::Capsule } else { Outline::Rounded([6 * PX; 4]) };
        nodes.push((Some(1), Spec::from(Leaf { frame: circle, content: None }), vec![]));
    }
    let rects = agree(&nodes, [400 * PX, 300 * PX]);
    let row = rects[1].0.unwrap();
    assert!(row[1] - row[0] < (60 + 12 + 60 + 12 + 6) * PX, "shorter than its boxes: {row:?}");
    let small = rects[3].0.unwrap();
    assert!(small[0] < 62 * PX, "the small circle tucked under the large one's curve: {small:?}");
}

/// A turned bar takes its turned slot in a row, and a rotated one its
/// footprint; each is laid out as its own box centred there.
#[test]
fn turned_and_transformed_children_take_their_slots() {
    use craft_flat::geometry::{Fit, Linear, Outline, Transform, Turn};
    let row = Stack { frame: sized([Size::Fill, Size::Fit]), axis: 0, gap: 3 * PX, arrange: FlatArrange::Center, ..Stack::DEFAULT };
    let bar = |turn: Turn, outline: Outline| {
        let mut frame = sized([Size::Px(100 * PX), Size::Px(30 * PX)]);
        frame.shape.turn = turn;
        frame.shape.outline = outline;
        Spec::from(Stack { frame, ..Stack::DEFAULT })
    };
    let (sin, cos) = ((0.5f64.sin() * 65536.0).round() as Len, (0.5f64.cos() * 65536.0).round() as Len);
    let rotated = Turn::Linear(Transform { linear: Linear { a: cos, b: sin, c: -sin, d: cos }, fit: Fit::MaxArea });
    let label = Leaf { frame: sized([Size::Fill, Size::Fill]), content: None };
    let nodes = vec![
        (None, Spec::from(row), vec![]),
        (Some(0), bar(Turn::Quarter, Outline::Rect), vec![]),
        (Some(1), Spec::from(label), vec![]),
        (Some(0), bar(rotated, Outline::Capsule), vec![]),
        (Some(3), Spec::from(label), vec![]),
        (Some(0), bar(Turn::None, Outline::Rect), vec![]),
    ];
    let rects = agree(&nodes, [400 * PX, 300 * PX]);
    let turned = rects[1].0.unwrap();
    assert_eq!([turned[1] - turned[0], turned[3] - turned[2]], [100 * PX, 30 * PX], "its own box");
    assert_eq!(rects[2].0, rects[1].0, "its child fills its own box");
    let row = rects[0].0.unwrap();
    assert!(row[3] - row[2] >= 100 * PX, "the row holds the turned bar's slot: {row:?}");
}

/// Shapes carried from craft_layout's parameters and back exactly.
#[test]
fn shapes_round_trip_through_layout_params() {
    let mut coin = StdRng::seed_from_u64(7);
    let mut rng = StdRng::seed_from_u64(11);
    for _ in 0..2000 {
        let frame = random_shape(&mut coin, random_frame(&mut rng), false);
        let size = [length(&mut rng), length(&mut rng)];
        use craft_flat::layout_params::Content as Of;
        for (spec, content, children) in [(Spec::from(Stack { frame, ..Stack::DEFAULT }), Of::None, 1), (Spec::from(Leaf { frame, content: Some(size) }), Of::Fixed(size), 0)] {
            let p = params(&spec);
            assert_eq!(craft_flat::layout_params::spec_of(&p, content, children), Ok(spec), "{:?}", frame.shape);
        }
    }
}

/// A rounded grid of tiles keeps them off its corners: as a whole, its
/// tracks in its insets; cell by cell, the top middle tile reaches up past
/// its cell toward the rounded edge, the centre tile keeps its cell.
#[test]
fn a_rounded_tile_grid_widens_its_edge_tiles() {
    use craft_flat::geometry::{Containment, Outline};
    let rects = |containment| {
        let mut grid = Grid { frame: sized([Size::Px(240 * PX), Size::Px(180 * PX)]), columns: 3, gap: [6 * PX; 2], ..Grid::DEFAULT };
        grid.frame.padding = [[2 * PX; 2], [2 * PX; 2]];
        grid.frame.shape.outline = Outline::Rounded([36 * PX; 4]);
        grid.frame.shape.containment = containment;
        let mut nodes = vec![(None, Spec::from(Stack { frame: sized([Size::Fill, Size::Fill]), ..Stack::DEFAULT }), vec![]), (Some(0), Spec::from(grid), vec![])];
        for _ in 0..9 { nodes.push((Some(1), Spec::from(Stack { frame: sized([Size::Fill, Size::Fill]), ..Stack::DEFAULT }), vec![])); }
        agree(&nodes, [400 * PX, 300 * PX])
    };
    let (whole, cells) = (rects(Containment::AvoidCorners), rects(Containment::AvoidCornersPerItem));
    let (top, wtop) = (cells[3].0.unwrap(), whole[3].0.unwrap());
    assert!(top[2] < wtop[2] - PX && top[3] - top[2] > wtop[3] - wtop[2] + PX, "reaches up: {top:?} vs {wtop:?}");
    assert_eq!(cells[6].0, whole[6].0, "the centre keeps its cell");
}

/// A balanced wrap breaks its lines evenly: five equal chips that fill
/// four to a line break three and two, at the narrowest length that keeps
/// two lines; a last line arranged apart is centred.
#[test]
fn balanced_lines_break_evenly_and_the_last_line_is_centred() {
    let mut wrap = Stack { frame: sized([Size::Px(200 * PX), Size::Fit]), axis: 0, gap: 4 * PX, wrap: Some(4 * PX), ..Stack::DEFAULT };
    wrap.balance = true;
    wrap.last_line = Some(FlatArrange::Center);
    let chip = Leaf { frame: sized([Size::Fit, Size::Fit]), content: Some([44 * PX, 20 * PX]) };
    let mut nodes = vec![(None, Spec::from(Stack { frame: sized([Size::Fill, Size::Fill]), ..Stack::DEFAULT }), vec![]), (Some(0), Spec::from(wrap), vec![])];
    for _ in 0..5 { nodes.push((Some(1), Spec::from(chip), vec![])); }
    let rects = agree(&nodes, [400 * PX, 300 * PX]);
    let at = |k: usize| rects[k].0.unwrap();
    assert!(at(4)[2] == at(2)[2] && at(5)[2] > at(2)[2], "three on the first line: {rects:?}");
    // The last two centred in 200: (200 - 92) / 2.
    assert_eq!(at(5)[0], at(1)[0] + 54 * PX, "the last line centred: {rects:?}");
}

/// Text that follows its outline is laid out as in its padding box, and
/// round-trips through craft_layout's parameters.
#[test]
fn followed_shapes_lay_out_as_boxes() {
    use craft_flat::geometry::{Containment, Outline};
    for containment in [Containment::FollowShape, Containment::FollowShapeCenter] {
        let mut circle = sized([Size::Px(120 * PX), Size::Px(120 * PX)]);
        circle.padding = [[6 * PX; 2], [6 * PX; 2]];
        circle.shape.outline = Outline::Ellipse;
        circle.shape.containment = containment;
        let leaf = Leaf { frame: circle, content: Some([60 * PX, 20 * PX]) };
        assert_eq!(craft_flat::layout_params::spec_of(&params(&Spec::from(leaf)), craft_flat::layout_params::Content::Fixed([60 * PX, 20 * PX]), 0), Ok(Spec::from(leaf)));
        let nodes = vec![(None, Spec::from(Stack { frame: sized([Size::Fill, Size::Fill]), ..Stack::DEFAULT }), vec![]), (Some(0), Spec::from(Stack { frame: circle, ..Stack::DEFAULT }), vec![]),
            (Some(1), Spec::from(Stack { frame: sized([Size::Fill, Size::Px(20 * PX)]), ..Stack::DEFAULT }), vec![])];
        let rects = agree(&nodes, [400 * PX, 300 * PX]);
        assert_eq!(rects[2].0.unwrap()[..2], [6 * PX, 114 * PX], "its padding box: {rects:?}");
    }
}
