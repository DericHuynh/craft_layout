//! craft_flat as the scene's layout engine, where it carries the tree.
//!
//! The layout rule keeps a craft_flat [`Tree`] beside its craft_layout
//! adapter and hands both the same edits. While craft_flat carries every
//! element, a run solves with it ([`Tree::solve_changes`]) and publishes
//! its rectangles, snapped to the pixel grid as craft_layout snaps them;
//! while any element uses what craft_flat lacks, the run is the adapter's
//! (which has every edit, so it is current whichever ran last). The two
//! give the same rectangles wherever both carry a tree (craft_ui's suite).
//!
//! Each element's parameters become a declaration through
//! `craft_flat::layout_params::spec_of`, which takes them only where the
//! round trip gives them back exactly; its content becomes the staircase
//! of its measured sizes. An element craft_flat cannot carry is held as a
//! plain column, keeping the tree's shape.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

use craft_flat::layout_params::{spec_of, Content};
use craft_flat::{Decl, Len, Node as FlatNode, Shaped, Spec, Tree};
use craft_layout::{ChildrenLayout, LayoutParams, Lu, Size, TextContent, Xy, XyRect};

use crate::El;

/// Steps past which a content is taken not to be a staircase.
const STEPS: usize = 512;

/// What the engine reads of the scene (the layout rule's inputs).
pub(crate) trait View {
    fn live(&self, el: El) -> bool;
    fn params(&self, el: El) -> Option<LayoutParams>;
    fn parent(&self, el: El) -> Option<El>;
    fn children(&self, el: El) -> Vec<El>;
    /// Whether it has content to measure.
    fn has_content(&self, el: El) -> bool;
    /// Its content's size wrapped at `wrap`.
    fn measure(&self, el: El, wrap: Option<Lu>) -> Xy<Lu>;
    /// Whether its content wraps.
    fn wraps(&self, el: El) -> bool;
    /// Why the style language keeps it from craft_flat, if it does.
    fn refused(&self, el: El, params: &LayoutParams) -> Option<String>;
}

/// The engine's state in the layout rule.
pub(crate) struct Flat {
    tree: Tree,
    nodes: BTreeMap<El, FlatNode>,
    /// Each node's element, by the node's slot.
    els: Vec<Option<El>>,
    /// Elements craft_flat cannot carry, with the reason.
    pub(crate) uncarried: BTreeMap<El, String>,
    /// Whether the last run's rectangles were craft_flat's.
    pub(crate) published: bool,
    /// Elements declared with a free layout: their children are free
    /// items, declared again when it stops being free.
    free: alloc::collections::BTreeSet<El>,
}

impl Flat {
    /// A tree built from the scene, down from `root`.
    pub(crate) fn build(view: &impl View, root: El) -> Flat {
        let mut uncarried = BTreeMap::new();
        let spec = spec(view, root).map(|(s, _)| s).unwrap_or_else(|reason| { uncarried.insert(root, reason); placeholder() });
        let (tree, node) = Tree::new(spec);
        let mut flat = Flat { tree, nodes: BTreeMap::new(), els: Vec::new(), uncarried, published: false, free: alloc::collections::BTreeSet::new() };
        if view.params(root).is_some_and(|p| matches!(p.layout.arrangement, ChildrenLayout::Free)) { flat.free.insert(root); }
        flat.map(root, node);
        flat.add_below(view, root);
        flat
    }

    fn node(&self, el: El) -> Option<FlatNode> {
        self.nodes.get(&el).copied().filter(|n| self.tree.contains(*n))
    }

    fn map(&mut self, el: El, node: FlatNode) {
        let s = node.slot();
        if self.els.len() <= s { self.els.resize(s + 1, None); }
        self.nodes.insert(el, node);
        self.els[s] = Some(el);
    }

    /// Forgets the elements whose nodes went (with a removal).
    fn forget_gone(&mut self) {
        let tree = &self.tree;
        self.nodes.retain(|_, n| tree.contains(*n));
    }

    fn add_below(&mut self, view: &impl View, el: El) {
        let mut stack = alloc::vec![el];
        while let Some(p) = stack.pop() {
            let Some(pn) = self.node(p) else { continue };
            for c in view.children(p) {
                if self.node(c).is_none() { self.add(view, c, pn, None); }
                stack.push(c);
            }
        }
    }

    fn add(&mut self, view: &impl View, el: El, parent: FlatNode, before: Option<FlatNode>) {
        let (spec, steps) = self.declared(view, el);
        let node = match (spec.decl, steps) {
            (Decl::Text(text), Some(steps)) => self.tree.add_shaped(parent, before, text, spec.item, &steps),
            _ => self.tree.add(parent, before, spec),
        };
        match node {
            Some(node) => self.map(el, node),
            None => { self.uncarried.insert(el, "a child of a text".into()); }
        }
    }

    fn declared(&mut self, view: &impl View, el: El) -> (Spec, Option<Vec<Shaped>>) {
        if view.params(el).is_some_and(|p| matches!(p.layout.arrangement, ChildrenLayout::Free)) { self.free.insert(el); } else { self.free.remove(&el); }
        match spec(view, el) {
            Ok(s) => { self.uncarried.remove(&el); s }
            Err(reason) => { self.uncarried.insert(el, reason); (placeholder(), None) }
        }
    }

    /// Applies a run's edits: `touched`, the elements whose inputs,
    /// resolved style or child list changed. `false`: the root changed
    /// kind, and the tree is to be built again.
    pub(crate) fn apply(&mut self, view: &impl View, mut touched: Vec<El>) -> bool {
        touched.sort_unstable();
        touched.dedup();
        let mut removed = false;
        for &el in &touched {
            if view.live(el) { continue; }
            self.uncarried.remove(&el);
            if let Some(n) = self.node(el) { self.tree.remove(n); removed = true; }
        }
        if removed {
            self.forget_gone();
            self.uncarried.retain(|el, _| view.live(*el));
            self.free.retain(|el| view.live(*el));
        }
        // Each live touched element, its parent (whose children changed)
        // and, under a free layout, its children: declared again.
        let mut again: Vec<El> = Vec::new();
        for &el in &touched {
            if !view.live(el) { continue; }
            again.push(el);
            if let Some(p) = view.parent(el) { again.push(p); }
            // Free now, or until now (its children free items still).
            if self.free.contains(&el) || view.params(el).is_some_and(|p| matches!(p.layout.arrangement, ChildrenLayout::Free)) { again.extend(view.children(el)); }
        }
        again.sort_unstable();
        again.dedup();
        let depth = |el: El| { let (mut d, mut at) = (0u32, el); while let Some(p) = view.parent(at) { at = p; d += 1; } d };
        let mut again: Vec<(u32, El)> = again.into_iter().map(|el| (depth(el), el)).collect();
        again.sort_unstable();
        let mut parents: Vec<El> = Vec::new();
        for &(_, el) in &again {
            let Some(parent) = view.parent(el) else {
                if let Some(n) = self.node(el) && !self.set(view, el, n) { return false; }
                continue;
            };
            let Some(pn) = self.node(parent) else { continue };
            parents.push(parent);
            match self.node(el) {
                Some(n) if self.tree.parent(n) == Some(pn) => { self.set(view, el, n); }
                Some(n) => {
                    if !self.tree.move_to(n, pn, None) {
                        self.tree.remove(n);
                        self.forget_gone();
                        self.add(view, el, pn, None);
                        self.add_below(view, el);
                    } else {
                        self.set(view, el, n);
                    }
                }
                None => {
                    self.add(view, el, pn, None);
                    self.add_below(view, el);
                }
            }
        }
        // Children in the scene's order.
        parents.sort_unstable();
        parents.dedup();
        for p in parents {
            let Some(pn) = self.node(p) else { continue };
            let want: Vec<FlatNode> = view.children(p).into_iter().filter_map(|c| self.node(c)).collect();
            let have: Vec<FlatNode> = self.tree.children(pn).collect();
            if want != have {
                for n in want { self.tree.move_to(n, pn, None); }
            }
        }
        true
    }

    /// Declares `el`'s node `n` again: in place where its kind stands, else
    /// built again with its subtree. `false`: the root changed kind.
    fn set(&mut self, view: &impl View, el: El, n: FlatNode) -> bool {
        let (spec, steps) = self.declared(view, el);
        let same_kind = matches!((self.tree.decl(n), spec.decl), (Decl::Stack(_), Decl::Stack(_)) | (Decl::Grid(_), Decl::Grid(_)) | (Decl::Leaf(_), Decl::Leaf(_)) | (Decl::Text(_), Decl::Text(_)));
        if same_kind {
            if self.tree.decl(n) != spec.decl || self.tree.item(n) != spec.item { self.tree.set(n, spec); }
            if let Some(steps) = steps && self.tree.shape_of(n).as_deref() != Some(&steps[..]) { self.tree.set_shape(n, &steps); }
            return true;
        }
        let Some(pn) = self.tree.parent(n) else { return false };
        let before = self.tree.next_sibling(n);
        self.tree.remove(n);
        self.forget_gone();
        self.add(view, el, pn, before);
        self.add_below(view, el);
        true
    }

    /// `el`'s declaration and item, for diagnostics.
    pub(crate) fn describe(&self, el: El) -> Option<alloc::string::String> {
        let n = self.node(el)?;
        Some(alloc::format!("{:?} {:?}", self.tree.decl(n), self.tree.item(n)))
    }

    /// Solves in `window` and gives every element's rectangle, snapped to
    /// `scale` (device pixels per pixel, of 65536) if given.
    pub(crate) fn solve(&mut self, window: Xy<Lu>, scale: Option<Len>, mut each: impl FnMut(El, XyRect)) {
        let mut changed = Vec::new();
        self.tree.solve_changes([window.x.units(), window.y.units()], &mut changed);
        let els = &self.els;
        self.tree.walk(|node, r| {
            let Some(Some(el)) = els.get(node.slot()) else { return };
            let r = match scale { Some(s) => r.map(|e| craft_flat::snap_edge(e, s)), None => r };
            each(*el, Xy::new([Lu::from_units(r[0]), Lu::from_units(r[1])], [Lu::from_units(r[2]), Lu::from_units(r[3])]));
        });
    }
}

/// `el`'s parameters as craft_flat carries them, with its content's
/// steps; or why it cannot.
fn spec(view: &impl View, el: El) -> Result<(Spec, Option<Vec<Shaped>>), String> {
    let mut params = view.params(el).unwrap_or(LayoutParams::DEFAULT);
    let children = view.children(el).len();
    let parent = view.parent(el);
    let parent_params = parent.and_then(|p| view.params(p));
    // A free layout (an overlay) places its children each at its own
    // position, filling it: as free children of a column, where its size
    // does not follow them and their margins are none.
    if matches!(params.layout.arrangement, ChildrenLayout::Free) && children > 0 {
        let fits = |s: Size| matches!(s, Size::FitContent | Size::MinContent | Size::Automatic);
        let bound_fits = |b: Option<Size>| b.is_some_and(fits);
        let r = &params.rules;
        let lone_root = parent.is_none() && children == 1;
        if !lone_root && (fits(r.size.x) || fits(r.size.y) || bound_fits(r.min.x) || bound_fits(r.min.y) || bound_fits(r.max.x) || bound_fits(r.max.y)) {
            return Err("a free layout that fits its children".into());
        }
        params.layout.arrangement = craft_flat::layout_params::params(&craft_flat::Stack::DEFAULT.into()).layout.arrangement;
    }
    if let Some(pp) = parent_params && matches!(pp.layout.arrangement, ChildrenLayout::Free) && !params.item.free_placement {
        let lone_root_child = parent.is_some_and(|p| view.parent(p).is_none() && view.children(p).len() == 1);
        if !lone_root_child {
            if params.item.margin != LayoutParams::DEFAULT.item.margin { return Err("margins in a free layout".into()); }
            params.item.free_placement = true;
        }
    }
    if let Some(reason) = view.refused(el, &params) { return Err(reason); }
    let text = params.measure.text != TextContent::None;
    if text && children > 0 { return Err("text with children".into()); }
    let spec = spec_of(&params, if text { Content::Measured } else { Content::None }, children).map_err(|m| m.join(" + "))?;
    if !text { return Ok((spec, None)); }
    if !view.has_content(el) { return Err("text without content".into()) }
    // A line that does not wrap is one step, whatever its room.
    let wraps = view.wraps(el);
    let steps = craft_flat::shape_sized(STEPS, |wrap: Option<Len>| {
        let size = view.measure(el, if wraps { wrap.map(Lu::from_units) } else { None });
        [size.x.units(), size.y.units()]
    }).ok_or_else(|| String::from("text that is no staircase"))?;
    Ok((spec, Some(steps)))
}

/// A column: what holds an element craft_flat cannot carry.
fn placeholder() -> Spec { craft_flat::Stack::DEFAULT.into() }
