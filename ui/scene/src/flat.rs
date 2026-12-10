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
use alloc::rc::Rc;
use alloc::vec::Vec;

use craft_flat::layout_params::{spec_of, Content};
use craft_flat::{Decl, Len, Node as FlatNode, Shaped, Spec, Stack, Tree};
use craft_layout::{ChildrenLayout, LayoutParams, Lu, Size, TextContent, Xy, XyRect};

use crate::{El, Lent};

/// Steps past which a content is taken not to be a staircase.
const STEPS: usize = 512;

/// What the engine reads of the scene (the layout rule's inputs).
pub(crate) trait View {
    fn live(&self, el: El) -> bool;
    fn params(&self, el: El) -> Option<Lent<'_>>;
    fn parent(&self, el: El) -> Option<El>;
    fn children(&self, el: El) -> &[El];
    /// Whether it has content to measure.
    fn has_content(&self, el: El) -> bool;
    /// Its content's size wrapped at `wrap`.
    fn measure(&self, el: El, wrap: Option<Lu>) -> Xy<Lu>;
    /// Its content's size wrapped at `wrap`, and the least wider wrap at
    /// which it is other (`Grammar::measure_next`), if known so.
    fn measure_next(&self, _el: El, _wrap: Lu) -> Option<(Xy<Lu>, Option<Lu>)> { None }
    /// Its content measured as a solve asks, and the key that changes
    /// with its sizes (`Grammar::measurer`), if it is measured so.
    fn measurer(&self, _el: El) -> Option<(Rc<dyn craft_flat::Measure>, u64)> { None }
    /// Whether its content wraps.
    fn wraps(&self, el: El) -> bool;
    /// Why the style language keeps it from craft_flat, if it does.
    fn refused(&self, el: El, params: &LayoutParams) -> Option<String>;
    /// What a spec is made from, read at once.
    fn facts(&self, el: El) -> Facts<'_> {
        let params = self.params(el);
        let parent = self.parent(el);
        let text = params.as_ref().is_some_and(|p| p.measure.text != TextContent::None);
        Facts {
            refused: self.refused(el, params.as_deref().unwrap_or(&LayoutParams::DEFAULT)),
            parent_free: false,
            measurer: if text { self.measurer(el) } else { None },
            params, parent, children: self.children(el).len(), content: self.has_content(el), wraps: self.wraps(el),
        }
    }
}

/// How a text is measured: by its staircase, or as a solve asks (with
/// the key that changes with its sizes).
pub(crate) enum Shape {
    Steps(Vec<Shaped>),
    Measured(Rc<dyn craft_flat::Measure>, u64),
}

/// An element's facts a spec is made from (`View::facts`).
pub(crate) struct Facts<'a> {
    pub params: Option<Lent<'a>>,
    /// Why the language keeps it from craft_flat, as declared
    /// (`View::refused` of its own parameters).
    pub refused: Option<String>,
    /// Whether its parent lays its children out freely: given by
    /// [`Flat::declared`] (a parent is declared before its children).
    pub parent_free: bool,
    /// Where it is a text: its measure (`View::measurer`).
    pub measurer: Option<(Rc<dyn craft_flat::Measure>, u64)>,
    pub parent: Option<El>,
    pub children: usize,
    pub content: bool,
    pub wraps: bool,
}

/// The engine's state in the layout rule.
pub(crate) struct Flat {
    /// Specs lately made (`Specs`).
    specs: Specs,
    tree: Tree,
    /// Elements craft_flat cannot carry, with the reason.
    pub(crate) uncarried: BTreeMap<El, String>,
    /// The measured texts' keys (`View::measurer`): a text is measured
    /// again where its key changed.
    keys: Vec<Option<u64>>,
    /// Whether the last run's rectangles were craft_flat's.
    pub(crate) published: bool,
    /// Elements declared with a free layout: their children are free
    /// items, declared again when it stops being free.
    free: alloc::collections::BTreeSet<El>,
    /// Each node's corner (x, y) as the last walk placed it, by slot, from
    /// its parent's corner (the root's from the window's): a subtree a walk
    /// skips keeps its own. Where a walk of a subtree alone starts.
    corners: Vec<[craft_flat::Len; 2]>,
    /// Whether a walk placed the slot's node since it was mapped.
    placed: Vec<bool>,
    /// A walk's scratch, by slot: each node's corner now and before, and
    /// its published (snapped) corner.
    now: Vec<[craft_flat::Len; 2]>,
    was: Vec<[craft_flat::Len; 2]>,
    shown: Vec<[craft_flat::Len; 2]>,
    /// The slots a solve laid out or resized, and their ancestors: a walk
    /// enters these; below any other node only moved, which a reader of
    /// rectangles relative to their parents need not hear of.
    open: Vec<bool>,
}

impl Flat {
    /// A tree built from the scene, down from `root`.
    pub(crate) fn build(view: &impl View, root: El) -> Flat {
        let mut uncarried = BTreeMap::new();
        let mut specs = Specs::default();
        let spec = spec(view, root, view.facts(root), &mut specs).map(|(s, _)| s).unwrap_or_else(|reason| { uncarried.insert(root, reason); placeholder() });
        let (mut tree, node) = Tree::new(spec);
        // Its nodes are the scene's elements: element `e` in slot `e`.
        tree.numbered();
        let mut flat = Flat { specs, tree, uncarried, keys: Vec::new(), published: false, free: alloc::collections::BTreeSet::new(), corners: Vec::new(), placed: Vec::new(), now: Vec::new(), was: Vec::new(), shown: Vec::new(), open: Vec::new() };
        if view.params(root).is_some_and(|p| matches!(p.layout.arrangement, ChildrenLayout::Free)) { flat.free.insert(root); }
        flat.map(root, node);
        flat.add_below(view, root);
        flat
    }

    fn node(&self, el: El) -> Option<FlatNode> {
        self.tree.node_at(el.0 as usize)
    }

    fn map(&mut self, el: El, node: FlatNode) {
        let s = node.slot();
        debug_assert_eq!(s, el.0 as usize, "element {el:?} in its own slot");
        if let Some(p) = self.placed.get_mut(s) { *p = false; }
    }

    /// Node `n`'s corner in window coordinates, from the corners kept
    /// along its ancestors; `None` where a walk has not placed one.
    fn corner(&self, n: FlatNode) -> Option<[craft_flat::Len; 2]> {
        let mut at = Some(n);
        let mut c = [0, 0];
        while let Some(m) = at {
            let s = m.slot();
            if !self.placed.get(s).copied().unwrap_or(false) { return None; }
            let k = self.corners[s];
            c = [c[0] + k[0], c[1] + k[1]];
            at = self.tree.parent(m);
        }
        Some(c)
    }

    fn key(&self, el: El) -> Option<u64> { self.keys.get(el.0 as usize).copied().flatten() }

    fn set_key(&mut self, el: El, key: Option<u64>) {
        let e = el.0 as usize;
        if self.keys.len() <= e { if key.is_none() { return; } self.keys.resize(e + 1, None); }
        self.keys[e] = key;
    }

    /// Forgets the elements whose nodes went (with a removal).
    fn forget_gone(&mut self) {
        let tree = &self.tree;
        for (e, k) in self.keys.iter_mut().enumerate() {
            if k.is_some() && tree.node_at(e).is_none() { *k = None; }
        }
    }

    fn add_below(&mut self, view: &impl View, el: El) {
        // In preorder, each list in order: elements are numbered so, and
        // the scene finds each one's entries after the last one's.
        let Some(root) = self.node(el) else { return };
        let mut stack: Vec<(El, FlatNode)> = view.children(el).iter().rev().map(|&c| (c, root)).collect();
        while let Some((c, pn)) = stack.pop() {
            if self.node(c).is_none() { self.add(view, c, pn, None); }
            let Some(cn) = self.node(c) else { continue };
            // Moved here from elsewhere this run (so touched): declared,
            // with what is below it, in its own turn.
            if self.tree.parent(cn) != Some(pn) { continue; }
            stack.extend(view.children(c).iter().rev().map(|&k| (k, cn)));
        }
    }

    fn add(&mut self, view: &impl View, el: El, parent: FlatNode, before: Option<FlatNode>) {
        let (spec, shape) = self.declared(view, el);
        self.tree.number_next(el.0);
        let node = match (spec.decl, shape) {
            (Decl::Text(text), Some(Shape::Steps(steps))) => self.tree.add_shaped(parent, before, text, spec.item, &steps),
            (Decl::Text(text), Some(Shape::Measured(measure, key))) => {
                self.set_key(el, Some(key));
                self.tree.add_measured(parent, before, text, spec.item, measure)
            }
            _ => self.tree.add(parent, before, spec),
        };
        match node {
            Some(node) => self.map(el, node),
            None => { self.uncarried.insert(el, "a child of a text".into()); }
        }
    }

    fn declared(&mut self, view: &impl View, el: El) -> (Spec, Option<Shape>) {
        let mut facts = view.facts(el);
        // Its parent, declared before it, as declared.
        facts.parent_free = facts.parent.is_some_and(|p| self.free.contains(&p));
        debug_assert_eq!(facts.parent_free, facts.parent.and_then(|p| view.params(p)).is_some_and(|pp| matches!(pp.layout.arrangement, ChildrenLayout::Free)), "{el:?}'s parent declared as it lays out");
        if facts.params.as_ref().is_some_and(|p| matches!(p.layout.arrangement, ChildrenLayout::Free)) { self.free.insert(el); } else { self.free.remove(&el); }
        match spec(view, el, facts, &mut self.specs) {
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
        let mut depths = crate::Depths::default();
        let mut again: Vec<(u32, El)> = again.into_iter().map(|el| (depths.of(el, |e| Some(view.parent(e))).unwrap_or(0), el)).collect();
        again.sort_unstable();
        // Child lists to put in the scene's order: those of the touched
        // elements (a touched element's list may have changed) and of the
        // parents a node was added or moved under.
        let mut parents: Vec<El> = touched.iter().copied().filter(|&el| view.live(el)).collect();
        // Each new element's place among its siblings, by parent, found
        // once per parent: a new node goes in before its next sibling where
        // that one stands already (a row inserted above others), so its
        // parent's list needs no move (a move relinks the parent, which the
        // solve then lays out from all its children).
        let mut places: BTreeMap<El, BTreeMap<El, usize>> = BTreeMap::new();
        for &(_, el) in &again {
            let Some(parent) = view.parent(el) else {
                if let Some(n) = self.node(el) && !self.set(view, el, n) { return false; }
                continue;
            };
            let Some(pn) = self.node(parent) else { continue };
            match self.node(el) {
                Some(n) if self.tree.parent(n) == Some(pn) => { self.set(view, el, n); }
                Some(n) => {
                    parents.push(parent);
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
                    parents.push(parent);
                    let siblings = view.children(parent);
                    let place = places.entry(parent).or_insert_with(|| siblings.iter().enumerate().map(|(i, &c)| (c, i)).collect());
                    let before = place.get(&el).and_then(|&i| siblings.get(i + 1)).and_then(|&next| self.node(next));
                    self.add(view, el, pn, before);
                    self.add_below(view, el);
                }
            }
        }
        // Children in the scene's order.
        parents.sort_unstable();
        parents.dedup();
        for p in parents {
            let Some(pn) = self.node(p) else { continue };
            let want: Vec<FlatNode> = view.children(p).iter().filter_map(|&c| self.node(c)).collect();
            let have: Vec<FlatNode> = self.tree.children(pn).collect();
            if want != have {
                // The fewest moves: what stands in order stays.
                for (n, before) in crate::reorder(&have, &want) { self.tree.move_to(n, pn, before); }
            }
        }
        true
    }

    /// Declares `el`'s node `n` again: in place where its kind stands, else
    /// built again with its subtree. `false`: the root changed kind.
    fn set(&mut self, view: &impl View, el: El, n: FlatNode) -> bool {
        let (spec, shape) = self.declared(view, el);
        let same_kind = matches!((self.tree.decl(n), spec.decl), (Decl::Stack(_), Decl::Stack(_)) | (Decl::Grid(_), Decl::Grid(_)) | (Decl::Leaf(_), Decl::Leaf(_)) | (Decl::Text(_), Decl::Text(_)));
        if same_kind {
            if self.tree.decl(n) != spec.decl || self.tree.item(n) != spec.item { self.tree.set(n, spec); }
            match shape {
                Some(Shape::Steps(steps)) => if self.tree.is_measured(n) || self.tree.shape_of(n).as_deref() != Some(&steps[..]) {
                    self.set_key(el, None);
                    self.tree.set_shape(n, &steps);
                },
                Some(Shape::Measured(measure, key)) => if !self.tree.is_measured(n) || self.key(el) != Some(key) {
                    self.set_key(el, Some(key));
                    self.tree.set_measure(n, measure);
                },
                None => {}
            }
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

    /// Solves in `window` and gives the rectangles that may have moved,
    /// snapped to `scale` (device pixels per pixel, of 65536) if given:
    /// every element's when `all` (or the solve was of the whole tree),
    /// else those below the parents of what the solve laid out or changed
    /// (`Tree::reached`: elsewhere every place stands).
    pub(crate) fn solve(&mut self, window: Xy<Lu>, scale: Option<Len>, all: bool, mut each: impl FnMut(El, XyRect)) {
        let mut changed = Vec::new();
        self.tree.solve_changes([window.x.units(), window.y.units()], &mut changed);
        let reached = self.tree.reached();
        // `None`: the whole tree. Else the parents of what moved in size or
        // was laid out (the root itself if it did), the topmost of them,
        // each with its corner, which stands: placed by a parent no change
        // reached.
        // (Nothing laid out and nothing changed: nothing moved. A solve of
        // the whole tree reports every slot changed.)
        if !all && reached.is_empty() && changed.is_empty() { return; }
        let starts: Option<Vec<(FlatNode, [Len; 2])>> = (!all).then(|| {
            let mut tops: Vec<usize> = Vec::with_capacity(changed.len() + reached.len());
            // A slot whose size changed moves its siblings: its parent's
            // subtree. One laid out at the same size places its own
            // children again, and its siblings only where its parent
            // places by more than sizes (a wrap breaks lines at what each
            // asks for, a grid sizes columns by their contents).
            let by_more = |p: FlatNode| matches!(self.tree.decl(p), Decl::Grid(_) | Decl::Stack(Stack { wrap: Some(_), .. }));
            for &slot in &changed {
                let Some(n) = self.tree.node_at(slot as usize) else { continue };
                tops.push(self.tree.parent(n).unwrap_or(n).slot());
            }
            for &slot in reached {
                if changed.binary_search(&slot).is_ok() { continue; }
                let Some(n) = self.tree.node_at(slot as usize) else { continue };
                let top = match self.tree.parent(n) { Some(p) if by_more(p) => p, _ => n };
                tops.push(top.slot());
            }
            tops.sort_unstable();
            tops.dedup();
            let below_another = |s: usize| {
                let mut at = self.tree.node_at(s).and_then(|n| self.tree.parent(n));
                while let Some(p) = at {
                    if tops.binary_search(&p.slot()).is_ok() { return true; }
                    at = self.tree.parent(p);
                }
                false
            };
            let mut starts = Vec::new();
            for &s in &tops {
                if below_another(s) { continue; }
                let n = self.tree.node_at(s)?;
                // The root, or a corner never walked: the whole tree.
                self.tree.parent(n)?;
                starts.push((n, self.corner(n)?));
            }
            Some(starts)
        }).flatten();
        let slots = self.tree.slots().max(self.corners.len());
        for v in [&mut self.now, &mut self.was, &mut self.shown] { if v.len() < slots { v.resize(slots, [0, 0]); } }
        if self.corners.len() < slots { self.corners.resize(slots, [0, 0]); }
        if self.placed.len() < slots { self.placed.resize(slots, false); }
        // The nodes a walk enters: what was laid out or resized, and the
        // ancestors of those.
        let whole = starts.is_none();
        if !whole {
            self.open.clear();
            self.open.resize(slots, false);
            for &slot in changed.iter().chain(reached) {
                let mut at = self.tree.node_at(slot as usize);
                while let Some(n) = at {
                    let s = n.slot();
                    if s >= self.open.len() { self.open.resize(s + 1, false); }
                    if self.open[s] { break; }
                    self.open[s] = true;
                    at = self.tree.parent(n);
                }
            }
        }
        let snap = |e: craft_flat::Len| match scale { Some(s) => craft_flat::snap_edge(e, s), None => e };
        // Seeds a start's parent: its corner, which stands (no change
        // reached it), now as before.
        let seed = |flat: &mut Flat, n: FlatNode| {
            if let Some(p) = flat.tree.parent(n) {
                let c = flat.corner(p).unwrap_or([0, 0]);
                let ps = p.slot();
                flat.now[ps] = c;
                flat.was[ps] = c;
                flat.shown[ps] = [snap(c[0]), snap(c[1])];
            }
        };
        let starts = match starts {
            Some(starts) => starts,
            None => self.tree.node_at(0).map(|root| alloc::vec![(root, [0, 0])]).unwrap_or_default(),
        };
        for (n, origin) in starts {
            seed(self, n);
            let tree = &self.tree;
            let (corners, placed, now, was, shown, open) = (&mut self.corners, &mut self.placed, &mut self.now, &mut self.was, &mut self.shown, &self.open);
            let visit = |node: FlatNode, r: [Len; 4]| -> bool {
                let s = node.slot();
                let parent = tree.parent(node).map(|p| p.slot());
                let (pn, pw, ps) = match parent { Some(p) => (now[p], was[p], shown[p]), None => ([0, 0], [0, 0], [0, 0]) };
                let here = [r[0], r[2]];
                let known = placed[s];
                let before = if known { [pw[0] + corners[s][0], pw[1] + corners[s][1]] } else { here };
                now[s] = here;
                was[s] = before;
                corners[s] = [here[0] - pn[0], here[1] - pn[1]];
                placed[s] = true;
                let r = r.map(snap);
                shown[s] = [r[0], r[2]];
                {
                    // Published from its parent's published corner (the
                    // node in slot `s` is element `s`).
                    let local = [r[0] - ps[0], r[1] - ps[0], r[2] - ps[1], r[3] - ps[1]];
                    each(El(s as u32), Xy::new([Lu::from_units(local[0]), Lu::from_units(local[1])], [Lu::from_units(local[2]), Lu::from_units(local[3])]));
                }
                // Below a node only moved, by whole device pixels, nothing
                // moved from it: its children keep their rectangles.
                let moved = [here[0] - before[0], here[1] - before[1]];
                let whole_px = scale.is_none_or(|px| px > 0 && moved[0] % px == 0 && moved[1] % px == 0);
                whole || !known || !whole_px || open.get(s).copied().unwrap_or(true)
            };
            if whole { tree.walk_pruned(visit) } else { tree.walk_from_pruned(n, origin, visit) }
        }
    }
}

/// `el`'s parameters as craft_flat carries them, with its content's
/// steps; or why it cannot.
/// Specs lately made, by what they were made from: elements built alike
/// (a list's rows) ask for the same ones, and a spec is made by checking
/// the parameters it carries field by field.
#[derive(Default)]
struct Specs {
    recent: Vec<(LayoutParams, Content, bool, Spec)>,
    next: usize,
}

impl Specs {
    /// More than the kinds of element a list's rows hold: once each is
    /// kept, each is found (kept specs go only to make room).
    const KEPT: usize = 32;

    /// `spec_of(params, content, children)`, which reads of the children
    /// only whether there are none.
    fn of(&mut self, params: &LayoutParams, content: Content, children: usize) -> Result<Spec, String> {
        let bare = children == 0;
        if let Some(&(.., spec)) = self.recent.iter().find(|(p, c, b, _)| *c == content && *b == bare && p == params) {
            debug_assert_eq!(Ok(spec), spec_of(params, content, children), "a kept spec is the one made");
            return Ok(spec);
        }
        let spec = spec_of(params, content, children).map_err(|m| m.join(" + "))?;
        let entry = (*params, content, bare, spec);
        if self.recent.len() < Self::KEPT { self.recent.push(entry) } else { self.recent[self.next] = entry; self.next = (self.next + 1) % Self::KEPT; }
        Ok(spec)
    }
}

fn spec(view: &impl View, el: El, facts: Facts<'_>, specs: &mut Specs) -> Result<(Spec, Option<Shape>), String> {
    // Copied only where changed below.
    let mut params: Lent<'_> = facts.params.unwrap_or(Lent::Borrowed(&LayoutParams::DEFAULT));
    let mut changed = false;
    let children = facts.children;
    let parent = facts.parent;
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
        params.to_mut().layout.arrangement = craft_flat::layout_params::params(&craft_flat::Stack::DEFAULT.into()).layout.arrangement;
        changed = true;
    }
    if facts.parent_free && !params.item.free_placement {
        let lone_root_child = parent.is_some_and(|p| view.parent(p).is_none() && view.children(p).len() == 1);
        if !lone_root_child {
            if params.item.margin != LayoutParams::DEFAULT.item.margin { return Err("margins in a free layout".into()); }
            params.to_mut().item.free_placement = true;
            changed = true;
        }
    }
    // Refused as declared, or as laid out where that differs.
    let refused = if changed { view.refused(el, &params) } else { facts.refused };
    if let Some(reason) = refused { return Err(reason); }
    let text = params.measure.text != TextContent::None;
    if text && children > 0 { return Err("text with children".into()); }
    let spec = specs.of(&params, if text { Content::Measured } else { Content::None }, children)?;
    if !text { return Ok((spec, None)); }
    if !facts.content { return Err("text without content".into()) }
    // Measured as the solve asks, where the language can.
    if let Some((measure, key)) = facts.measurer { return Ok((spec, Some(Shape::Measured(measure, key)))); }
    // A line that does not wrap is one step, whatever its room.
    let wraps = facts.wraps;
    let searched = || craft_flat::shape_sized(STEPS, |wrap: Option<Len>| {
        let size = view.measure(el, if wraps { wrap.map(Lu::from_units) } else { None });
        [size.x.units(), size.y.units()]
    });
    if !wraps {
        let size = view.measure(el, None);
        let steps = craft_flat::shape(|_| (size.x.units(), size.y.units(), Len::MAX));
        debug_assert_eq!(Some(&steps), searched().as_ref(), "the one step of {el:?} differs from the searched staircase");
        return Ok((spec, Some(Shape::Steps(steps))));
    }
    // Where the measure says where the size next changes, a step is one
    // measurement (else a search for its width).
    let stepped = if view.measure_next(el, Lu::ZERO).is_some() {
        let mut known = true;
        let steps = craft_flat::shape(|wrap: Len| match view.measure_next(el, Lu::from_units(wrap)) {
            Some((size, next)) => (size.x.units(), size.y.units(), next.map_or(Len::MAX, |n| n.units())),
            None => { known = false; (0, 0, Len::MAX) }
        });
        (known && steps.len() <= STEPS).then_some(steps)
    } else { None };
    let steps = match stepped {
        Some(steps) => {
            debug_assert_eq!(Some(&steps), searched().as_ref(), "the stepped staircase of {el:?} differs from the searched one");
            steps
        }
        None => searched().ok_or_else(|| String::from("text that is no staircase"))?,
    };
    Ok((spec, Some(Shape::Steps(steps))))
}

/// A column: what holds an element craft_flat cannot carry.
fn placeholder() -> Spec { craft_flat::Stack::DEFAULT.into() }
