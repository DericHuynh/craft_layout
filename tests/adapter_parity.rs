//! A custom tree ([`TreeAdapter`]) against [`LayoutTree`]: the same random
//! trees and edits (insertions, removals, reorders, moves, parameter and
//! text edits) give the same rectangles, bit for bit, and the adapter's
//! incremental solves capture the dependency graph again only when
//! `LayoutTree`'s do: its structural edits are recorded in place as
//! `LayoutTree` records its own.

use craft_layout::*;
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};

#[path = "golden/corpus.rs"]
mod corpus;
use corpus::*;

#[derive(Clone)]
struct Node {
    parent: Option<usize>,
    first: Option<usize>,
    next: Option<usize>,
    prev: Option<usize>,
    params: LayoutParams,
    /// The incremental solver's ticket: the host keeps no records.
    ticket: u64,
    chars: u32,
    rect: Option<(XyRect, XyRect)>,
}

/// A tree kept in a vector, as a host keeps its own elements.
static EMPTY: NodeLayoutData = NodeLayoutData::new();

struct Host {
    nodes: Vec<Option<Node>>,
    layout: LayoutData<usize>,
}

impl Host {
    fn new(root: LayoutParams) -> Self {
        let node = Node { parent: None, first: None, next: None, prev: None, params: root, ticket: 0, chars: 0, rect: None };
        Host { nodes: vec![Some(node)], layout: LayoutData::new() }
    }
    fn node(&self, i: usize) -> &Node { self.nodes[i].as_ref().expect("a live node") }
    fn node_mut(&mut self, i: usize) -> &mut Node { self.nodes[i].as_mut().expect("a live node") }
    fn last_child(&self, parent: usize) -> Option<usize> {
        let mut at = self.node(parent).first?;
        while let Some(next) = self.node(at).next { at = next; }
        Some(at)
    }
    /// Links `i` under `parent`, before `before` or last.
    fn link(&mut self, i: usize, parent: usize, before: Option<usize>) {
        let prev = match before { Some(b) => self.node(b).prev, None => self.last_child(parent) };
        { let n = self.node_mut(i); n.parent = Some(parent); n.prev = prev; n.next = before; }
        match prev { Some(p) => self.node_mut(p).next = Some(i), None => self.node_mut(parent).first = Some(i) }
        if let Some(b) = before { self.node_mut(b).prev = Some(i); }
    }
    fn unlink(&mut self, i: usize) {
        let (parent, prev, next) = { let n = self.node(i); (n.parent.unwrap(), n.prev, n.next) };
        match prev { Some(p) => self.node_mut(p).next = next, None => self.node_mut(parent).first = next }
        if let Some(n) = next { self.node_mut(n).prev = prev; }
        let n = self.node_mut(i);
        n.parent = None; n.prev = None; n.next = None;
    }
    fn subtree(&self, root: usize) -> Vec<usize> {
        let mut out = vec![root];
        let mut i = 0;
        while i < out.len() {
            let mut c = self.node(out[i]).first;
            while let Some(child) = c { out.push(child); c = self.node(child).next; }
            i += 1;
        }
        out
    }
}

impl TreeAdapter for Host {
    type NodeId = usize;
    fn root(&self) -> usize { 0 }
    fn parent(&self, i: usize) -> Option<usize> { self.node(i).parent }
    fn first_child(&self, i: usize) -> Option<usize> { self.node(i).first }
    fn next_sibling(&self, i: usize) -> Option<usize> { self.node(i).next }
    fn previous_sibling(&self, i: usize) -> Option<usize> { let p = self.node(i).prev; debug_assert_eq!(p, { let mut prev = None; let mut c = self.node(self.node(i).parent?).first; while let Some(x) = c { if x == i { break; } prev = Some(x); c = self.node(x).next; } prev }); p }
    fn node_layout_params(&self, i: usize) -> &LayoutParams { &self.node(i).params }
    // Only incremental solves: the scheduler keeps its own records.
    fn node_layout_data(&self, _: usize) -> &NodeLayoutData { &EMPTY }
    fn node_layout_data_mut(&mut self, _: usize) -> &mut NodeLayoutData { unreachable!("an incremental solve keeps its own records") }
    fn layout_ticket(&self, i: usize) -> u64 { self.node(i).ticket }
    fn set_layout_ticket(&mut self, i: usize, ticket: u64) { self.node_mut(i).ticket = ticket; }
    fn layout_data(&mut self) -> &mut LayoutData<usize> { &mut self.layout }
    fn measure_text_width(&mut self, i: usize) -> Lu { let mut c = self.node(i).chars; measure(dummy(), Some(&mut c), None).x }
    fn measure_text_height(&mut self, i: usize, wrap: Option<Lu>) -> Lu { let mut c = self.node(i).chars; measure(dummy(), Some(&mut c), wrap).y }
    fn write_output_rect(&mut self, i: usize, rect: XyRect, local: XyRect) { self.node_mut(i).rect = Some((rect, local)); }
    fn retains_output_rects(&self) -> bool { true }
    fn output_rect(&self, i: usize) -> Option<XyRect> { self.node(i).rect.map(|(r, _)| r) }
}

/// The corpus's measure takes a node it does not read.
fn dummy() -> NodeId { LayoutTree::<u32>::new().root() }

fn bits(rect: XyRect) -> [[i64; 2]; 2] { [rect.x, rect.y].map(|axis| axis.map(Lu::units)) }

/// Both trees, each node's id in each.
struct Pair {
    last: &'static str,
    tree: Tree,
    host: Host,
    ids: Vec<(NodeId, usize)>,
    /// Grids whose geometry was compared.
    queried: usize,
}

impl Pair {
    fn new(root: LayoutParams) -> Self {
        let mut tree = Tree::new();
        let r = tree.root();
        tree.update_node_params(&r, root).unwrap();
        let host = Host::new(*tree.params(&r).unwrap());
        Pair { last: "", tree, host, ids: vec![(r, 0)], queried: 0 }
    }
    fn as_child(&self, k: usize) -> ChildId { self.ids[k].0.as_child().expect("not the root") }

    fn add(&mut self, parent: usize, params: LayoutParams, chars: u32) {
        self.last = "add";
        let (pid, phost) = self.ids[parent];
        let child = self.tree.add_node_with_context(&pid, params, chars).unwrap();
        let i = self.host.nodes.len();
        // The host keeps the parameters as given: `LayoutTree` stores a
        // disabled ancestor's flag in them too.
        let stored = params;
        self.host.nodes.push(Some(Node { parent: None, first: None, next: None, prev: None, params: stored, ticket: 0, chars, rect: None }));
        self.host.link(i, phost, None);
        self.host.register_child_attached(i).unwrap();
        if std::env::var("TRACE").is_ok() { eprintln!("TRACE add host {i} under {phost} disabled {}", stored.node.disabled); }
        self.ids.push((*child, i));
    }

    fn remove(&mut self, k: usize) {
        self.last = "remove";
        let (_, h) = self.ids[k];
        let gone = self.host.subtree(h);
        self.tree.remove(&self.as_child(k)).unwrap();
        let parent = self.host.node(h).parent.unwrap();
        self.host.register_child_removing(h);
        self.host.unlink(h);
        for g in &gone { self.host.nodes[*g] = None; }
        self.host.register_children_change(parent);
        self.ids.retain(|(_, i)| !gone.contains(i));
    }

    /// Moves node `k` before `before` (a sibling in `parent`), or last.
    fn move_to(&mut self, k: usize, parent: usize, before: Option<usize>) {
        if std::env::var("TRACE").is_ok() { eprintln!("TRACE move host {} to {} before {:?}; sub {:?}; target hidden? {}", self.ids[k].1, self.ids[parent].1, before.map(|b| self.ids[b].1), self.host.subtree(self.ids[k].1), { let mut at = Some(self.ids[parent].1); let mut h = false; while let Some(n) = at { h |= self.host.node(n).params.node.disabled; at = self.host.node(n).parent; } h }); }
        self.last = if self.host.node(self.ids[k].1).parent == Some(self.ids[parent].1) { "reorder" } else { "move" };
        let (_, h) = self.ids[k];
        let (_, hp) = self.ids[parent];
        let hb = before.map(|b| self.ids[b].1);
        match before {
            Some(b) => self.tree.move_node(&self.as_child(k), Destination::Before(&self.as_child(b))).unwrap(),
            None => self.tree.move_node(&self.as_child(k), Destination::LastChildOf(&self.ids[parent].0)).unwrap(),
        }
        self.host.register_child_moving(h, hp);
        self.host.unlink(h);
        self.host.link(h, hp, hb);
        self.host.register_child_moved(h);
    }

    fn set_params(&mut self, k: usize, params: LayoutParams) {
        self.last = "params";
        let (t, h) = self.ids[k];
        self.tree.update_node_params(&t, params).unwrap();
        let stored = params;
        let old = self.host.node(h).params;
        if std::env::var("TRACE").is_ok() { eprintln!("TRACE params host {h} disabled {} -> {}", old.node.disabled, stored.node.disabled); }
        self.host.node_mut(h).params = stored;
        self.host.register_node_change(h, &old);
    }

    fn set_chars(&mut self, k: usize, chars: u32) {
        self.last = "text";
        let (t, h) = self.ids[k];
        *self.tree.context_mut(&t).unwrap().unwrap() = chars;
        self.tree.mark_content_changed(&t).unwrap();
        self.host.node_mut(h).chars = chars;
        self.host.register_content_change(h);
    }

    /// Solves both; whether they agree, and each's stats.
    fn solve(&mut self, window: Xy<Lu>, context: &str) -> (BatchLayoutStats, BatchLayoutStats) {
        let a = self.tree.solve_layout_with_measure(window, measure).unwrap();
        let b = match self.host.solve_layout_incremental(window) {
            Ok(b) => b,
            Err(e) => {
                self.host.register_structural_change();
                let again = self.host.solve_layout_incremental(window);
                let mut fresh = Host { nodes: self.host.nodes.iter().map(|n| n.clone().map(|mut n| { n.ticket = 0; n })).collect(), layout: LayoutData::new() };
                let clean = fresh.solve_layout_incremental(window);
                panic!("{context}: adapter {e:?}; after a structural change: {:?}; a fresh copy: {:?}", again.map(|s| s.rebuilt_graph), clean.map(|s| s.rebuilt_graph));
            }
        };
        for &(t, h) in &self.ids {
            // `LayoutTree` keeps a disabled ancestor's flag in its
            // descendants' parameters; the host keeps parameters as given.
            // A node either hides is not laid out.
            let params = *self.tree.params(&t).unwrap();
            if params.node.disabled { continue; }
            let theirs = self.host.node(h).rect.map(|(r, _)| bits(r));
            assert_eq!(Some(bits(self.tree.layout(&t).unwrap())), theirs, "{context}: node {h}");
            let view = self.tree.view(&t).unwrap();
            assert_eq!(view.grid_cell(), self.host.layout.grid_cell(&self.host, h), "{context}: node {h}'s grid cell");
            assert_eq!(view.grid_geometry(), self.host.layout.grid_geometry(&self.host, h), "{context}: node {h}'s grid geometry");
            assert_eq!(view.facts().ok(), self.host.layout.layout_facts(&self.host, h), "{context}: node {h}'s facts");
            self.queried += view.grid_geometry().is_some() as usize;
        }
        (a, b)
    }

    /// Whether `ancestor` is `node` or above it.
    fn above(&self, ancestor: usize, node: usize) -> bool {
        let (_, a) = self.ids[ancestor];
        let mut at = Some(self.ids[node].1);
        while let Some(n) = at { if n == a { return true; } at = self.host.node(n).parent; }
        false
    }
}

#[test]
fn a_custom_tree_lays_out_as_layout_tree_through_edits() {
    let window = Xy::new(Lu::px(640), Lu::px(480));
    let seeds = std::env::var("PARITY_SEEDS").ok().and_then(|n| n.parse().ok()).unwrap_or(40u64);
    let mut grids = 0;
    for seed in 0..seeds {
        let mut rng = StdRng::seed_from_u64(0xada9_7e40 ^ seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let mut root = LayoutParams::DEFAULT;
        root.layout.arrangement = random_children_layout(&mut rng);
        let mut pair = Pair::new(root);
        for _ in 0..12 {
            let parent = rng.random_range(0..pair.ids.len());
            pair.add(parent, random_params(&mut rng), rng.random_range(0..40));
        }
        pair.solve(window, &format!("seed {seed}: first"));
        let mut recaptures = (0, 0);
        for step in 0..60 {
            let n = pair.ids.len();
            match rng.random_range(0..6) {
                0 | 1 => { let p = rng.random_range(0..n); pair.add(p, random_params(&mut rng), rng.random_range(0..40)); }
                2 if n > 2 => { let k = rng.random_range(1..n); pair.remove(k); }
                3 if n > 2 => {
                    let k = rng.random_range(1..n);
                    let parent_host = pair.host.node(pair.ids[k].1).parent.unwrap();
                    let parent = pair.ids.iter().position(|&(_, h)| h == parent_host).unwrap();
                    // Within its parent, or to another node not under it.
                    let to = if rng.random_bool(0.6) { parent } else { rng.random_range(0..n) };
                    if pair.above(k, to) { continue; }
                    let siblings: Vec<usize> = (0..pair.ids.len()).filter(|&s| s != k && pair.host.node(pair.ids[s].1).parent == Some(pair.ids[to].1)).collect();
                    let before = if siblings.is_empty() || rng.random_bool(0.3) { None } else { Some(siblings[rng.random_range(0..siblings.len())]) };
                    pair.move_to(k, to, before);
                }
                4 => { let k = rng.random_range(0..n); let mut p = random_params(&mut rng); if k == 0 { p = LayoutParams { layout: p.layout, ..root }; } pair.set_params(k, p); }
                _ => { let k = rng.random_range(1..n.max(2)); if k < n { pair.set_chars(k, rng.random_range(0..40)); } }
            }
            let (a, b) = pair.solve(window, &format!("seed {seed} step {step} after {}", pair.last));
            recaptures.0 += a.rebuilt_graph as usize;
            recaptures.1 += b.rebuilt_graph as usize;
        }
        assert!(recaptures.1 <= recaptures.0 + 2, "seed {seed}: the adapter captured its graph {} times, LayoutTree {}", recaptures.1, recaptures.0);
        grids += pair.queried;
    }
    assert!(grids > 0, "no grid's geometry was compared");
}

/// A long list, as a UI's rows: inserting, removing and reordering rows
/// keeps the adapter's frame whenever it keeps `LayoutTree`'s.
#[test]
fn a_long_lists_row_edits_are_recorded_in_place() {
    let window = Xy::new(Lu::px(800), Lu::px(600));
    let mut rng = StdRng::seed_from_u64(0x1157);
    let mut root = LayoutParams::DEFAULT;
    root.layout.arrangement = ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::px(2), lines: None };
    let mut pair = Pair::new(root);
    let row = |rng: &mut StdRng| {
        let mut p = LayoutParams::DEFAULT;
        p.rules.size = Xy::new(Size::Fill, Size::Pixels(Lu::px(rng.random_range(10..40))));
        p
    };
    for _ in 0..400 { let r = row(&mut rng); pair.add(0, r, 0); }
    pair.solve(window, "first");
    let (mut kept_tree, mut kept_adapter) = (0, 0);
    for step in 0..300 {
        let rows: Vec<usize> = (1..pair.ids.len()).filter(|&k| pair.host.node(pair.ids[k].1).parent == Some(0)).collect();
        match rng.random_range(0..3) {
            0 => { let r = row(&mut rng); pair.add(0, r, 0); }
            1 if rows.len() > 2 => { let k = rows[rng.random_range(0..rows.len())]; pair.remove(k); }
            _ => {
                let k = rows[rng.random_range(0..rows.len())];
                let before = rows[rng.random_range(0..rows.len())];
                if before != k { pair.move_to(k, 0, Some(before)); }
            }
        }
        let (a, b) = pair.solve(window, &format!("list step {step} after {}", pair.last));
        kept_tree += !a.rebuilt_graph as usize;
        kept_adapter += !b.rebuilt_graph as usize;
        assert!(a.rebuilt_graph || !b.rebuilt_graph, "step {step} ({}): the adapter captured its graph where LayoutTree kept its frame", pair.last);
    }
    assert!(kept_adapter >= kept_tree && kept_tree > 200, "frames kept: tree {kept_tree}, adapter {kept_adapter}");
}
