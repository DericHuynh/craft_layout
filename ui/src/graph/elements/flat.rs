//! craft_flat as the element store's layout (`STORAGE.md` §6g, task 6).
//!
//! A craft_flat tree is kept in step with the store: each pass applies the
//! elements touched since the last (removed, added, moved, given new
//! parameters or content), solves incrementally, and publishes every
//! rectangle the walk gives, snapped to the pixel grid as craft_layout
//! snaps one edge at a time. Each element's parameters become a craft_flat
//! declaration through `craft_flat::layout_params::spec_of`, which takes
//! them only where the round trip gives them back exactly; its text becomes
//! the staircase of its measured sizes.
//!
//! An element craft_flat cannot carry (a feature it lacks) is kept in the
//! tree as a plain column, and while any is in the store, the pass is
//! craft_layout's own solve instead: craft_layout is told every edit as it
//! is made, so its solve is current whichever ran last, and the two publish
//! the same rectangles wherever both carry the tree (the UI suite, checked
//! by the scene mirror's oracle).
//!
//! On with the `flat-layout` feature, or `CRAFT_LAYOUT=flat` in a std build.

use super::{El, Elements};
use crate::alloc_prelude::*;
use craft_flat::layout_params::{spec_of, Content};
use craft_flat::{Decl, Len, Node as FlatNode, Shaped, Spec, Tree};
use craft_layout::{BatchLayoutStats, ChildrenLayout, LayoutParams, Lu, Size, TextContent, Xy, XyRect};

/// Steps past which a text is taken not to be a staircase.
const STEPS: usize = 512;

/// The craft_flat tree beside the store, and what maps one to the other.
pub(crate) struct Flat {
    tree: Tree,
    /// Each element's node, by the element's slot.
    nodes: Vec<Option<(El, FlatNode)>>,
    /// Each node's element, by the node's slot.
    els: Vec<Option<El>>,
    /// Elements craft_flat cannot carry, with the reason.
    uncarried: hashbrown::HashMap<El, String>,
    /// Edits since the last pass.
    pub(super) touched: Vec<El>,
    /// The device pixels per pixel rectangles snap to (of 65536).
    pub(super) scale: Option<Len>,
    /// Whether the tree has been built from the store.
    built: bool,
    /// Elements declared with a free layout: their children are free
    /// items, declared again when it stops being free.
    free: hashbrown::HashSet<El>,
    /// Passes each way, for the record.
    pub(crate) flat_passes: u64,
    pub(crate) fallback_passes: u64,
}

/// Whether craft_flat lays the store out (`scene::engine`: `StoreFlat`).
pub(crate) fn wanted() -> bool { super::super::scene::engine() == super::super::scene::Engine::StoreFlat }

impl Flat {
    pub(crate) fn new() -> Self {
        let (tree, _) = Tree::new(craft_flat::Stack::DEFAULT);
        Flat { tree, nodes: Vec::new(), els: Vec::new(), uncarried: hashbrown::HashMap::new(), free: hashbrown::HashSet::new(), touched: Vec::new(), scale: None, built: false, flat_passes: 0, fallback_passes: 0 }
    }

    fn node(&self, el: El) -> Option<FlatNode> {
        match self.nodes.get(el.index as usize) {
            Some(Some((e, n))) if *e == el && self.tree.contains(*n) => Some(*n),
            _ => None,
        }
    }

    fn map(&mut self, el: El, node: FlatNode) {
        let (i, s) = (el.index as usize, node.slot());
        if self.nodes.len() <= i { self.nodes.resize(i + 1, None); }
        if self.els.len() <= s { self.els.resize(s + 1, None); }
        self.nodes[i] = Some((el, node));
        self.els[s] = Some(el);
    }
}

/// `el`'s parameters as craft_flat carries them, with its text's steps; or
/// why it cannot.
pub(crate) fn spec(store: &Elements, el: El) -> Result<(Spec, Option<Vec<Shaped>>), String> {
    let mut params = store.params(el).copied().unwrap_or(LayoutParams::DEFAULT);
    let children = store.children(el).count();
    let parent = store.parent(el).and_then(|p| store.params(p).copied());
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
    if let Some(parent) = parent && matches!(parent.layout.arrangement, ChildrenLayout::Free) && !params.item.free_placement {
        let lone_root_child = store.parent(el).is_some_and(|p| store.parent(p).is_none()) && store.parent(el).is_some_and(|p| store.children(p).count() == 1);
        if !lone_root_child {
            if params.item.margin != LayoutParams::DEFAULT.item.margin { return Err("margins in a free layout".into()); }
            params.item.free_placement = true;
        }
    }
    let data = store.context(el);
    let text = params.measure.text != TextContent::None;
    if let Some(data) = data {
        if data.style.gap_rules.iter().any(Option::is_some) && matches!(params.layout.arrangement, ChildrenLayout::Grid { .. }) {
            return Err("gap rules in a grid (painted from craft_layout's tracks)".into());
        }
        if text && data.text_style().fit { return Err("text that fits its room".into()); }
    }
    if text && children > 0 { return Err("text with children".into()); }
    let spec = spec_of(&params, if text { Content::Measured } else { Content::None }, children).map_err(|m| m.join(" + "))?;
    if !text { return Ok((spec, None)); }
    let Some(data) = data else { return Err("text without content".into()) };
    // A line that does not wrap is one step, whatever its room.
    let no_wrap = data.text_style().no_wrap;
    let steps = craft_flat::shape_sized(STEPS, |wrap: Option<Len>| {
        let size = data.text_size(if no_wrap { None } else { wrap.map(Lu::from_units) });
        [size.x.units(), size.y.units()]
    }).ok_or_else(|| String::from("text that is no staircase"))?;
    Ok((spec, Some(steps)))
}

/// A column: what holds an element craft_flat cannot carry, keeping the
/// tree's shape.
fn placeholder() -> Spec { craft_flat::Stack::DEFAULT.into() }

impl Elements {
    /// craft_flat's pass, if craft_flat lays the store out and carries it:
    /// its stats; else `None` (craft_layout's solve runs).
    pub(super) fn flat_solve(&mut self, window: Xy<Lu>) -> Option<BatchLayoutStats> {
        let mut flat = self.flat.take()?;
        let out = self.flat_pass(&mut flat, window);
        if out.is_some() { flat.flat_passes += 1 } else { flat.fallback_passes += 1 }
        log(&flat, out.is_none());
        self.flat = Some(flat);
        out
    }

    fn flat_pass(&mut self, flat: &mut Flat, window: Xy<Lu>) -> Option<BatchLayoutStats> {
        if !flat.built {
            let root = self.root();
            flat.touched.clear();
            let (spec, _) = spec(self, root).unwrap_or_else(|reason| { flat.uncarried.insert(root, reason); (placeholder(), None) });
            let (tree, node) = Tree::new(spec);
            flat.tree = tree;
            flat.nodes.clear();
            flat.free.clear();
            self.note_free(flat, root);
            flat.els.clear();
            flat.map(root, node);
            self.flat_add_below(flat, root);
            flat.built = true;
        } else {
            self.flat_apply(flat);
        }
        if !flat.uncarried.is_empty() { return None; }
        let window = [window.x.units(), window.y.units()];
        let mut changed = Vec::new();
        let computed = flat.tree.solve_changes(window, &mut changed);
        let scale = flat.scale;
        let mut writes: Vec<(El, XyRect)> = Vec::new();
        flat.tree.walk(|node, r| {
            let Some(Some(el)) = flat.els.get(node.slot()) else { return };
            let r = match scale { Some(s) => r.map(|e| craft_flat::snap_edge(e, s)), None => r };
            writes.push((*el, Xy::new([Lu::from_units(r[0]), Lu::from_units(r[1])], [Lu::from_units(r[2]), Lu::from_units(r[3])])));
        });
        for (el, rect) in writes {
            craft_layout::TreeAdapter::write_output_rect(self, el, rect, rect);
        }
        Some(BatchLayoutStats { computed, ..BatchLayoutStats::default() })
    }

    /// Notes whether `el` is declared with a free layout.
    fn note_free(&self, flat: &mut Flat, el: El) {
        if self.params(el).is_some_and(|p| matches!(p.layout.arrangement, ChildrenLayout::Free)) { flat.free.insert(el); } else { flat.free.remove(&el); }
    }

    /// Adds `el`'s children (and theirs) that the tree does not hold yet.
    fn flat_add_below(&self, flat: &mut Flat, el: El) {
        let mut stack = vec![el];
        while let Some(p) = stack.pop() {
            let Some(pn) = flat.node(p) else { continue };
            for c in self.children(p) {
                if flat.node(c).is_none() { self.flat_add(flat, c, pn, None); }
                stack.push(c);
            }
        }
    }

    /// Adds `el` under `parent`'s node, before `before` or last.
    fn flat_add(&self, flat: &mut Flat, el: El, parent: FlatNode, before: Option<FlatNode>) {
        self.note_free(flat, el);
        let (spec, steps) = match spec(self, el) {
            Ok(s) => { flat.uncarried.remove(&el); s }
            Err(reason) => { flat.uncarried.insert(el, reason); (placeholder(), None) }
        };
        let node = match (spec.decl, steps) {
            (Decl::Text(text), Some(steps)) => flat.tree.add_shaped(parent, before, text, spec.item, &steps),
            _ => flat.tree.add(parent, before, spec),
        };
        match node {
            Some(node) => flat.map(el, node),
            // Under a node that holds no children: not carried.
            None => { flat.uncarried.insert(el, "a child of a text".into()); }
        }
    }

    /// Applies the edits since the last pass.
    fn flat_apply(&self, flat: &mut Flat) {
        let mut touched = core::mem::take(&mut flat.touched);
        if touched.is_empty() { return; }
        touched.sort_unstable();
        touched.dedup();
        // Removed elements: their nodes go, with their subtrees.
        let mut removed = false;
        for &el in &touched {
            if self.contains(el) { continue; }
            flat.uncarried.remove(&el);
            if let Some(n) = flat.node(el) { flat.tree.remove(n); removed = true; }
        }
        if removed {
            // What a removal took with it.
            for entry in flat.nodes.iter_mut() {
                if let Some((_, n)) = entry && !flat.tree.contains(*n) { *entry = None; }
            }
            flat.uncarried.retain(|el, _| self.contains(*el));
            flat.free.retain(|el| self.contains(*el));
        }
        // Each live touched element, its parent (whose children changed)
        // and, under a free layout, its children: declared again.
        let mut again: Vec<El> = Vec::new();
        for &el in &touched {
            if !self.contains(el) { continue; }
            again.push(el);
            if let Some(p) = self.parent(el) { again.push(p); }
            // Free now, or until now (its children free items still).
            if flat.free.contains(&el) || self.params(el).is_some_and(|p| matches!(p.layout.arrangement, ChildrenLayout::Free)) { again.extend(self.children(el)); }
        }
        again.sort_unstable();
        again.dedup();
        let depth = |el: El| { let (mut d, mut at) = (0u32, el); while let Some(p) = self.parent(at) { at = p; d += 1; } d };
        let mut again: Vec<(u32, El)> = again.into_iter().map(|el| (depth(el), el)).collect();
        again.sort_unstable();
        let mut parents: Vec<El> = Vec::new();
        for &(_, el) in &again {
            let Some(parent) = self.parent(el) else {
                // The root: declared again in place.
                if let Some(n) = flat.node(el) { self.flat_set(flat, el, n); }
                continue;
            };
            let Some(pn) = flat.node(parent) else { continue };
            parents.push(parent);
            match flat.node(el) {
                Some(n) if flat.tree.parent(n) == Some(pn) => self.flat_set(flat, el, n),
                Some(n) => {
                    if !flat.tree.move_to(n, pn, None) {
                        flat.tree.remove(n);
                        self.flat_add(flat, el, pn, None);
                        self.flat_add_below(flat, el);
                    } else {
                        self.flat_set(flat, el, n);
                    }
                }
                None => {
                    self.flat_add(flat, el, pn, None);
                    self.flat_add_below(flat, el);
                }
            }
        }
        // Children in the store's order.
        parents.sort_unstable();
        parents.dedup();
        for p in parents {
            let Some(pn) = flat.node(p) else { continue };
            let want: Vec<FlatNode> = self.children(p).filter_map(|c| flat.node(c)).collect();
            let have: Vec<FlatNode> = flat.tree.children(pn).collect();
            if want != have {
                for n in want { flat.tree.move_to(n, pn, None); }
            }
        }
    }

    /// Declares `el`'s node `n` again from the store: in place where its
    /// kind stands, else built again with its subtree.
    fn flat_set(&self, flat: &mut Flat, el: El, n: FlatNode) {
        self.note_free(flat, el);
        let (spec, steps) = match spec(self, el) {
            Ok(s) => { flat.uncarried.remove(&el); s }
            Err(reason) => { flat.uncarried.insert(el, reason); (placeholder(), None) }
        };
        let same_kind = matches!((flat.tree.decl(n), spec.decl), (Decl::Stack(_), Decl::Stack(_)) | (Decl::Grid(_), Decl::Grid(_)) | (Decl::Leaf(_), Decl::Leaf(_)) | (Decl::Text(_), Decl::Text(_)));
        if same_kind {
            if flat.tree.decl(n) != spec.decl || flat.tree.item(n) != spec.item { flat.tree.set(n, spec); }
            if let Some(steps) = steps && flat.tree.shape_of(n).as_deref() != Some(&steps[..]) { flat.tree.set_shape(n, &steps); }
            return;
        }
        // Another kind: the node and its subtree again, where it was.
        let parent = flat.tree.parent(n);
        let before = flat.tree.next_sibling(n);
        match parent {
            Some(pn) => {
                flat.tree.remove(n);
                for entry in flat.nodes.iter_mut() {
                    if let Some((_, m)) = entry && !flat.tree.contains(*m) { *entry = None; }
                }
                self.flat_add(flat, el, pn, before);
                self.flat_add_below(flat, el);
            }
            // The root of another kind: the whole tree again.
            None => flat.built = false,
        }
    }
}

#[cfg(feature = "std")]
static TALLY: std::sync::Mutex<(u64, u64, alloc::collections::BTreeMap<String, u64>)> = std::sync::Mutex::new((0, 0, alloc::collections::BTreeMap::new()));

/// `CRAFT_FLAT_LOG=<dir>`: each process's passes each way, and for each
/// reason, the fallback passes it was among.
fn log(flat: &Flat, fell_back: bool) {
    #[cfg(feature = "std")]
    {
        static DIR: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
        let Some(dir) = DIR.get_or_init(|| std::env::var("CRAFT_FLAT_LOG").ok()) else { return };
        let Ok(mut t) = TALLY.lock() else { return };
        if fell_back { t.1 += 1 } else { t.0 += 1 }
        if fell_back { let mut seen: Vec<&String> = flat.uncarried.values().collect(); seen.sort(); seen.dedup(); for reason in seen { *t.2.entry(reason.clone()).or_default() += 1; } }
        let mut text = format!("flat {}\nfallback {}\n", t.0, t.1);
        for (k, v) in t.2.iter() { text += &format!("reason\t{v}\t{k}\n"); }
        let name = std::env::args().next().unwrap_or_default();
        let name = name.rsplit('/').next().unwrap_or("x").split('-').next().unwrap_or("x").to_string();
        let _ = std::fs::write(format!("{dir}/{name}-{}.txt", std::process::id()), text);
    }
    #[cfg(not(feature = "std"))]
    let _ = (flat, fell_back);
}

/// `el`'s layout facts, from the store's rectangles alone (as craft_layout
/// derives them, without its records).
/// Whether `el`'s children in flow reach past its padding, across and
/// down (`facts`' `overflowing`), without the rest of its facts.
pub(crate) fn overflowing(store: &Elements, el: El) -> Option<[bool; 2]> {
    let rect = store.layout(el)?;
    let padding = store.params(el).map_or(LayoutParams::DEFAULT.rules.padding, |p| p.rules.padding);
    let inner = [[rect.x[0] + padding.x[0], rect.x[1] - padding.x[1]], [rect.y[0] + padding.y[0], rect.y[1] - padding.y[1]]];
    let mut out = [false; 2];
    for kid in store.children(el) {
        let Some(p) = store.params(kid) else { continue };
        if p.node.disabled || p.item.free_placement { continue; }
        let Some(k) = store.layout(kid) else { continue };
        for (axis, r) in [k.x, k.y].into_iter().enumerate() {
            out[axis] |= r[0] < inner[axis][0] || inner[axis][1] < r[1];
        }
        if out == [true; 2] { break; }
    }
    Some(out)
}

pub(crate) fn facts(store: &Elements, el: El) -> Option<craft_layout::LayoutFacts> {
    use craft_layout::{Axis, LayoutFacts};
    let in_flow = |kid: El| store.params(kid).is_some_and(|p| !p.node.disabled && !p.item.free_placement);
    let rect_of = |kid: El| if store.params(kid).is_some_and(|p| p.node.disabled) { None } else { store.layout(kid) };
    let rect = store.layout(el)?;
    let params = store.params(el).copied().unwrap_or(LayoutParams::DEFAULT);
    let mut facts = LayoutFacts::default();
    let kids: Vec<XyRect> = store.children(el).filter(|&k| in_flow(k)).filter_map(rect_of).collect();
    for axis in 0..2 {
        let (range, pad) = if axis == 0 { (rect.x, params.rules.padding.x) } else { (rect.y, params.rules.padding.y) };
        let inner = [range[0] + pad[0], range[1] - pad[1]];
        facts.overflowing[axis] = kids.iter().any(|k| { let r = if axis == 0 { k.x } else { k.y }; r[0] < inner[0] || inner[1] < r[1] });
    }
    if let Some(parent) = store.parent(el)
        && let Some(pp) = store.params(parent)
        && let ChildrenLayout::Sequence { axis, lines: Some(_), .. } = pp.layout.arrangement
        && in_flow(el)
    {
        let x = matches!(axis, Axis::X);
        let flipped = if x { pp.layout.origin_flipped.x } else { pp.layout.origin_flipped.y };
        let items: Vec<(El, [Lu; 2])> = store.children(parent).filter(|&k| in_flow(k))
            .filter_map(|k| rect_of(k).map(|r| (k, if x { r.x } else { r.y })))
            .map(|(k, [a, b])| (k, if flipped { [-b, -a] } else { [a, b] }))
            .collect();
        let mut line = 0u32;
        let lines: Vec<u32> = items.iter().enumerate().map(|(i, (_, r))| {
            if i > 0 && r[0] < items[i - 1].1[1] { line += 1; }
            line
        }).collect();
        if let Some(at) = items.iter().position(|(k, _)| *k == el) {
            facts.line = Some(lines[at]);
            facts.first_in_line = at == 0 || lines[at - 1] != lines[at];
            facts.last_in_line = at + 1 == lines.len() || lines[at + 1] != lines[at];
        }
    }
    Some(facts)
}
