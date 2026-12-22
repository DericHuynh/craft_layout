//! craft_flat as the scene's layout engine.
//!
//! The layout rule keeps a craft_flat [`Tree`] and hands it the scene's
//! edits; a run solves with it ([`Tree::solve_changes`]) and publishes its
//! rectangles, snapped to the pixel grid.
//!
//! Each element's parameters become a declaration through
//! `craft_flat::layout_params::spec_of`, which takes them only where the
//! round trip gives them back exactly; its content becomes the staircase
//! of its measured sizes. An element whose declarations craft_flat does
//! not carry is held as a plain column, keeping the tree's shape, and
//! listed with the reason ([`Flat::uncarried`]).

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::rc::Rc;
use alloc::vec::Vec;

use craft_flat::layout_params::{spec_of, Content};
use craft_flat::{Decl, Len, Node as FlatNode, Shaped, Spec, Stack, Tree, WalkStep};
use craft_flat::declare::{ChildrenLayout, LayoutParams, Lu, Size, TextContent, Xy, XyRect};

use crate::{El, Lent};

/// Steps past which a content is taken not to be a staircase.
const STEPS: usize = 512;

/// What the engine reads of the scene (the layout rule's inputs).
pub(crate) trait View {
    fn live(&self, el: El) -> bool;
    fn params(&self, el: El) -> Option<Lent<'_>>;
    fn parent(&self, el: El) -> Option<El>;
    fn first_child(&self, el: El) -> Option<El>;
    fn next_sibling(&self, el: El) -> Option<El>;
    fn prev_sibling(&self, el: El) -> Option<El>;
    /// Its depth (the root's 0).
    fn depth(&self, el: El) -> u32;
    /// Its children, in order.
    fn children(&self, el: El) -> impl Iterator<Item = El> + '_ {
        core::iter::successors(self.first_child(el), move |&c| self.next_sibling(c))
    }
    /// Whether it has content to measure.
    fn has_content(&self, el: El) -> bool;
    /// Its content's size wrapped at `wrap`.
    fn measure(&self, el: El, wrap: Option<Lu>) -> Xy<Lu>;
    /// Its content's size wrapped at `wrap`, and the least wider wrap at
    /// which it is other (`Grammar::measure_next`), if known so.
    fn measure_next(&self, _el: El, _wrap: Lu) -> Option<(Xy<Lu>, Option<Lu>)> { None }
    /// Its content measured as a solve asks, and the key that changes
    /// with its sizes (`Grammar::measurer`), if it is measured so.
    fn measurer(&self, _el: El) -> Option<(craft_flat::Measurer, u64)> { None }
    /// Whether its content wraps.
    fn wraps(&self, el: El) -> bool;
    /// What a spec is made from, read at once.
    fn facts(&self, el: El) -> Facts<'_> {
        let params = self.params(el);
        let parent = self.parent(el);
        let text = params.as_ref().is_some_and(|p| p.measure.text != TextContent::None);
        Facts {
            shared: None,
            parent_free: false,
            measurer: if text { self.measurer(el) } else { None },
            params, parent, children: self.children(el).take(2).count(), content: self.has_content(el), wraps: self.wraps(el),
        }
    }
}

/// How a text is measured: by its staircase, or as a solve asks (with
/// the key that changes with its sizes).
pub(crate) enum Shape {
    Steps(Vec<Shaped>),
    Measured(craft_flat::Measurer, u64),
}

/// An element's facts a spec is made from (`View::facts`).
pub(crate) struct Facts<'a> {
    pub params: Option<Lent<'a>>,
    /// Its parameters as one shared record, where the language shares
    /// them (`Grammar::shared_params`).
    pub shared: Option<alloc::sync::Arc<LayoutParams>>,
    /// Whether its parent lays its children out freely: given by
    /// [`Flat::declared`] (a parent is declared before its children).
    pub parent_free: bool,
    /// Where it is a text: its measure (`View::measurer`).
    pub measurer: Option<(craft_flat::Measurer, u64)>,
    pub parent: Option<El>,
    pub children: usize,
    pub content: bool,
    pub wraps: bool,
}

/// What a build or apply did to the tree.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Edits {
    pub added: usize,
    pub updated: usize,
    pub reordered: usize,
}

/// A child taken out of its place since the last solve (`Flat::lost`).
struct Lost {
    parent: u32,
    slot: u32,
    /// Its corner, its run's shift included.
    corner: [Len; 2],
    /// Margin box on each axis, where it took room in the flow.
    room: Option<[Len; 2]>,
    /// The sibling after it (`None`: the last), where its parent's runs
    /// held it.
    next: Option<Option<u32>>,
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
    /// `NO_KEY` where none (a key is a counter's value, never that).
    keys: craft_space::Paged<u64>,
    /// Whether a run has published every rectangle since it was built.
    pub(crate) published: bool,
    /// Nodes the last solve's walks visited.
    pub(crate) visited: usize,
    /// What the last build or apply did to the tree: nodes added,
    /// declarations changed, parents whose children were put in order.
    pub(crate) edits: Edits,
    /// Elements declared with a free layout: their children are free
    /// items, declared again when it stops being free.
    free: alloc::collections::BTreeSet<El>,
    /// Elements declared with a layout transform: one whose size reads its
    /// parent's room is carried as its parent's layout allows, so it is
    /// declared again with its parent.
    transformed: alloc::collections::BTreeSet<El>,
    /// A walk's scratch: the ancestors of the node it is at (the walk is
    /// in preorder), each with its corner now and before, and its
    /// published (snapped) corner; what a child reads of its parent.
    above: Vec<(u32, [[craft_flat::Len; 2]; 3])>,
    /// The slots a solve laid out or resized, and their ancestors: a walk
    /// enters these; below any other node only moved, which a reader of
    /// rectangles relative to their parents need not hear of.
    open: Vec<bool>,
    /// The slots `open` marks, to clear them.
    marked: Vec<u32>,
    /// Children taken out of their places (removed, relinked or moved)
    /// since the last solve: each's parent and old corner (with its run's
    /// shift). The siblings after one moved with no change of their own,
    /// and the shared links no longer say which they are; so in that
    /// parent, a child at or before the farthest such corner (on the
    /// stack's axis) does not stand for the rest (`WalkStep::Rest`), unless
    /// every child lost there left that parent: then each one's room is
    /// taken off the siblings after it at once (`Lost::next`).
    lost: Vec<Lost>,
    /// By slot, how many of its children `open` marks that the walk has
    /// not reached yet.
    open_left: Vec<u32>,
    /// Whether each node's size stood across its own stack's axis in this
    /// walk. (Each node's corner and size as the last walk placed it, from
    /// its parent's corner, are the rectangles' record's: `Rects::placed`.)
    steady: Vec<bool>,
    /// Axes on which a descendant has had a half-device-pixel edge.
    /// A sticky bit can only cause an extra visit. Unsnapped trees keep
    /// this empty, and changing scale rebuilds the tree.
    ties: Vec<u8>,
    /// The children of long stacks in runs (`craft_planes::host::runs`): a
    /// child's corner (`Rects::placed`) and published rectangle add its run's
    /// shift, so a stretch of siblings moves at once.
    /// The runs are the rectangles' (`Rects`): a run's shift is added to
    /// its members' published bases as to their corners.
    rects: Rc<crate::Rects>,
    /// Stretches moved since taken (`take_shifted`): each first child and
    /// how far it and every later sibling moved, published.
    shifted: Vec<(El, [Len; 2])>,
    /// By element, whether `apply` is to place it (scratch).
    pending: Vec<bool>,
    /// `apply`'s runs, counted; and by slot, the run that last declared
    /// its node (a node `add` declared in this run is current: `set`
    /// passes it by).
    run: u32,
    declared_in: Vec<u32>,
    /// By element, the run of `apply` that was told it moved (`Scene::moved`).
    moved_in: Vec<u32>,
    /// `dedup`'s stamps, by element, and its last.
    seen: Vec<u32>,
    stamp: u32,
}

use crate::rects::Shift as Two;

/// What `Flat::keys` holds where no text is measured.
const NO_KEY: u64 = u64::MAX;

/// Stacks with this many children from on keep them in runs.
const RUNS_FROM: usize = 32;

/// An offset in logical layout units that preserves the physical pixel
/// grid. Length and scale are both fixed point, so the product, rather
/// than the length divided by scale, must be a whole physical pixel.
/// Even without snapping, an odd layout-unit offset can change the
/// parity of a child's half-to-even centered position.
#[inline]
fn grid_preserving(offset: Len, scale: Option<Len>, ties: u8, axis: usize) -> bool {
    const PIXEL: i128 = craft_flat::PX as i128 * craft_flat::declare::Factor::PER_ONE as i128;
    // snap_edge rounds ties away from zero. Crossing the origin at
    // a tie can move an edge an extra pixel, even on an integral shift.
    offset == 0 || (ties & (1 << axis) == 0 && offset & 1 == 0
        && scale.is_none_or(|s| (offset as i128 * s as i128) % PIXEL == 0))
}

/// The low 32 bits of a Q16 length times a Q16 scale are its fractional
/// device pixel, including for negative lengths.
#[inline]
fn tied_axes(edges: [Len; 4], scale: Len) -> u8 {
    let half = |e: Len| (e as u32).wrapping_mul(scale as u32) == 1 << 31;
    u8::from(half(edges[0]) || half(edges[1])) | (u8::from(half(edges[2]) || half(edges[3])) << 1)
}

impl Flat {
    /// A tree built from the scene, down from `root`.
    pub(crate) fn build(view: &impl View, root: El, rects: Rc<crate::Rects>, space: alloc::sync::Arc<craft_space::Space>) -> Flat {
        let mut uncarried = BTreeMap::new();
        let mut specs = Specs::default();
        let spec = spec(view, root, view.facts(root), &mut specs).map(|(s, _)| s).unwrap_or_else(|reason| { uncarried.insert(root, reason); placeholder() });
        let (mut tree, node) = Tree::new(spec);
        // Its nodes are the scene's elements: element `e` in slot `e`.
        tree.numbered();
        // Its links are the space's (`ui/docs/design/OWNERSHIP.md` §3.3): no list of
        // its own to keep in the scene's order.
        debug_assert_eq!(root, crate::ROOT, "the root in slot 0");
        tree.share_links(space);
        rects.unplace_all();
        let mut flat = Flat { specs, tree, uncarried, keys: craft_space::Paged::new(), published: false, visited: 0, edits: Edits::default(), free: alloc::collections::BTreeSet::new(), transformed: alloc::collections::BTreeSet::new(), above: Vec::new(), open: Vec::new(), marked: Vec::new(), lost: Vec::new(), open_left: Vec::new(), steady: Vec::new(), ties: Vec::new(), rects, shifted: Vec::new(), pending: Vec::new(), run: 1, declared_in: Vec::new(), moved_in: Vec::new(), seen: Vec::new(), stamp: 0 };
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
        self.rects.unplace(s as u32);
    }

    /// Node `n`'s corner in window coordinates, from the corners kept
    /// along its ancestors; `None` where a walk has not placed one.
    fn corner(&self, n: FlatNode) -> Option<[craft_flat::Len; 2]> {
        let mut at = Some(n);
        let mut c = [0, 0];
        while let Some(m) = at {
            let s = m.slot();
            let k = self.rects.placed(s as u32)?.corner;
            let by = self.rects.shift_of(s as u32).0;
            c = [c[0] + k[0] + by[0], c[1] + k[1] + by[1]];
            at = self.tree.parent(m);
        }
        Some(c)
    }

    fn key(&self, el: El) -> Option<u64> { self.keys.get(el.0 as usize).copied().filter(|&k| k != NO_KEY) }

    fn set_key(&mut self, el: El, key: Option<u64>) {
        let e = el.0 as usize;
        if self.keys.len() <= e { if key.is_none() { return; } self.keys.resize(e + 1, NO_KEY); }
        debug_assert!(key != Some(NO_KEY), "a key is never NO_KEY");
        self.keys[e] = key.unwrap_or(NO_KEY);
    }

    /// Forgets the elements whose nodes went (with a removal).
    fn forget_gone(&mut self) {
        let tree = &self.tree;
        for (e, k) in self.keys.iter_mut().enumerate() {
            if *k != NO_KEY && tree.node_at(e).is_none() { *k = NO_KEY; }
        }
    }

    fn add_below(&mut self, view: &impl View, el: El) {
        // In preorder, each list in order: elements are numbered so, and
        // the scene finds each one's entries after the last one's.
        let Some(root) = self.node(el) else { return };
        let mut stack: Vec<(El, FlatNode)> = Vec::new();
        let at = stack.len();
        stack.extend(view.children(el).map(|c| (c, root)));
        stack[at..].reverse();
        while let Some((c, pn)) = stack.pop() {
            if self.node(c).is_none() { self.add(view, c, pn, None); }
            let Some(cn) = self.node(c) else { continue };
            // Moved here from elsewhere this run (so touched): declared,
            // with what is below it, in its own turn.
            if self.tree.parent(cn) != Some(pn) { continue; }
            let at = stack.len();
            stack.extend(view.children(c).map(|k| (k, cn)));
            stack[at..].reverse();
        }
    }

    fn add(&mut self, view: &impl View, el: El, parent: FlatNode, before: Option<FlatNode>) {
        let (spec, shape) = self.declared(view, el);
        let e = el.0 as usize;
        if self.declared_in.len() <= e { self.declared_in.resize(e + 1, 0); }
        self.declared_in[e] = self.run;
        self.tree.number_next(el.0);
        let node = match (spec.decl, shape) {
            (Decl::Text(text), Some(Shape::Steps(steps))) => self.tree.add_shaped(parent, before, text, spec.item, &steps),
            (Decl::Text(text), Some(Shape::Measured(measure, key))) => {
                self.set_key(el, Some(key));
                self.tree.add_measured(parent, before, text, spec.item, measure)
            }
            _ => self.tree.add(parent, before, spec),
        };
        if let Some(node) = node { self.into_runs(node); self.edits.added += 1; }
        match node {
            Some(node) => self.map(el, node),
            None => { self.uncarried.insert(el, "a child of a text".into()); }
        }
    }

    /// `node`, just linked: into its parent's runs, if it keeps them.
    fn into_runs(&mut self, node: FlatNode) {
        let Some(p) = self.tree.parent(node) else { return };
        let ps = p.slot() as u32;
        if !self.rects.runs().has(ps) { return; }
        // By its next sibling: found at once (its previous one is found
        // by walking from the first).
        let next = self.tree.next_sibling(node).map(|n| n.slot() as u32);
        let s = node.slot() as u32;
        let into = self.rects.runs_mut().insert_before(ps, s, next);
        if into {
            // Its rectangle stands: its base less the shift it joined.
            let by = self.rects.shift_of(s);
            self.rects.rebase(s, Two::default() - by);
        } else {
            self.fold_runs(ps);
        }
    }

    /// `slot` leaves its parent's runs (unlinked, moved, or reslotted),
    /// and its own children's runs go.
    fn out_of_runs(&mut self, slot: u32) {
        let rects = &*self.rects;
        rects.runs_mut().remove(slot, |c, by| rects.rebase(c, by));
        self.fold_runs(slot);
    }

    /// `n` and its subtree leave every run (about to go, to be built
    /// again).
    fn out_of_runs_below(&mut self, n: FlatNode) {
        if self.rects.runs().is_empty() { return; }
        let mut stack = alloc::vec![n];
        while let Some(m) = stack.pop() {
            self.out_of_runs(m.slot() as u32);
            stack.extend(self.tree.children(m));
        }
    }

    /// `parent`'s runs go, their shifts into its children's corners.
    fn fold_runs(&mut self, parent: u32) {
        let rects = &*self.rects;
        rects.runs_mut().fold(parent, |c, by| rects.rebase(c, by));
    }

    /// The stretches moved since the last call: each first child and how
    /// far it and its later siblings moved (published units). Their
    /// rectangles in `bounds` are less those moves (`shift_of`).
    pub(crate) fn take_shifted(&mut self) -> Vec<(El, [Len; 2])> {
        core::mem::take(&mut self.shifted)
    }

    fn declared(&mut self, view: &impl View, el: El) -> (Spec, Option<Shape>) {
        let mut facts = view.facts(el);
        // Its parent, declared before it, as declared.
        facts.parent_free = facts.parent.is_some_and(|p| self.free.contains(&p));
        debug_assert_eq!(facts.parent_free, facts.parent.and_then(|p| view.params(p)).is_some_and(|pp| matches!(pp.layout.arrangement, ChildrenLayout::Free)), "{el:?}'s parent declared as it lays out");
        if facts.params.as_ref().is_some_and(|p| matches!(p.layout.arrangement, ChildrenLayout::Free)) { self.free.insert(el); } else { self.free.remove(&el); }
        if facts.params.as_ref().is_some_and(|p| p.node.transform.is_some()) { self.transformed.insert(el); } else { self.transformed.remove(&el); }
        match spec(view, el, facts, &mut self.specs) {
            Ok(s) => { self.uncarried.remove(&el); s }
            Err(reason) => { self.uncarried.insert(el, reason); (placeholder(), None) }
        }
    }

    /// Applies a run's edits: `touched`, the elements whose inputs,
    /// resolved style or links changed, of which `relinked` were relinked
    /// (added, moved, or a parent whose children changed). `false`: the
    /// root changed kind, and the tree is to be built again.
    pub(crate) fn apply(&mut self, view: &impl View, mut touched: Vec<El>, relinked: &[El], moved: &[El]) -> bool {
        // Elements craft_flat does not carry stand in as plain stacks, a
        // stand-in an edit around them can leave stale: a tree holding any
        // is built again, so that it is the inputs' (each one warned of).
        if !self.uncarried.is_empty() { return false; }
        self.edits = Edits::default();
        if touched.is_empty() && relinked.is_empty() && moved.is_empty() { return true; }
        self.run = self.run.wrapping_add(1).max(1);
        for el in moved {
            let i = el.0 as usize;
            if self.moved_in.len() <= i { self.moved_in.resize(i + 1, 0); }
            self.moved_in[i] = self.run;
        }
        self.dedup(&mut touched);
        // Where each element about to leave its place was, before any does.
        for &el in touched.iter().chain(relinked).chain(moved) {
            if let Some(n) = self.node(el) { self.note_lost(n); }
        }
        let mut removed = false;
        for &el in &touched {
            if !view.live(el) && !self.rects.runs().is_empty() { self.out_of_runs(el.0); }
        }
        for &el in &touched {
            if view.live(el) { continue; }
            self.uncarried.remove(&el);
            if let Some(n) = self.node(el) { self.tree.remove(n); removed = true; }
        }
        if removed {
            self.forget_gone();
            self.uncarried.retain(|el, _| view.live(*el));
            self.free.retain(|el| view.live(*el));
            self.transformed.retain(|el| view.live(*el));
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
        // A transformed child of a touched parent: whether its parent's
        // layout lets it read its room is read again.
        if !self.transformed.is_empty() {
            let touched: alloc::collections::BTreeSet<El> = touched.iter().copied().collect();
            again.extend(self.transformed.iter().copied().filter(|&el| view.live(el) && view.parent(el).is_some_and(|p| touched.contains(&p))));
        }
        self.dedup(&mut again);
        // To place: each relinked element (added, or moved: its parent's
        // list or another), and each whose node is missing or under
        // another parent. The others keep their order in their lists:
        // placing each run of placed siblings, from its last to its first,
        // before the next sibling that stays puts every list in order
        // (`ui/docs/design/OWNERSHIP.md`, O2: no list is read whole, no index sought).
        let mut pending = core::mem::take(&mut self.pending);
        let mut marked: Vec<El> = Vec::new();
        let mut mark = |pending: &mut Vec<bool>, el: El| {
            let i = el.0 as usize;
            if pending.len() <= i { pending.resize(i + 1, false); }
            if !pending[i] { pending[i] = true; marked.push(el); }
        };
        for &el in relinked {
            if view.live(el) && view.parent(el).is_some() { mark(&mut pending, el); }
        }
        for &el in &again {
            let Some(parent) = view.parent(el) else { continue };
            let pn = self.node(parent);
            if self.node(el).is_none_or(|n| pn.is_some() && self.tree.parent(n) != pn) { mark(&mut pending, el); }
        }
        // Relinked elements not touched otherwise are declared too (their
        // parent's layout may make them free items).
        let is = |pending: &Vec<bool>, el: El| pending.get(el.0 as usize).copied().unwrap_or(false);
        again.extend(marked.iter().copied());
        self.dedup(&mut again);
        // Parents first: by depth, counted (no sort).
        let depths: Vec<u32> = again.iter().map(|&el| view.depth(el)).collect();
        let mut at = alloc::vec![0usize; depths.iter().max().map_or(0, |&d| d as usize + 2)];
        for &d in &depths { at[d as usize + 1] += 1; }
        for d in 1..at.len() { at[d] += at[d - 1]; }
        let mut by_depth: Vec<(u32, El)> = alloc::vec![(0, crate::ROOT); again.len()];
        for (&el, &d) in again.iter().zip(&depths) { by_depth[at[d as usize]] = (d, el); at[d as usize] += 1; }
        let again = by_depth;
        // Lists to be read whole: where a run's next sibling has no node
        // under the parent's.
        let mut parents: Vec<El> = Vec::new();
        let mut run: Vec<El> = Vec::new();
        for &(_, el) in &again {
            let Some(parent) = view.parent(el) else {
                if let Some(n) = self.node(el) && !self.set(view, el, n) { self.clear_pending(pending, &marked); return false; }
                continue;
            };
            if !is(&pending, el) {
                if let Some(n) = self.node(el) { self.set(view, el, n); }
                continue;
            }
            let Some(pn) = self.node(parent) else { continue };
            // Its run of placed siblings, whole: from the first, to the
            // sibling after the last.
            let mut first = el;
            while let Some(p) = view.prev_sibling(first) && is(&pending, p) { first = p; }
            run.clear();
            let mut at = Some(first);
            while let Some(c) = at && is(&pending, c) { run.push(c); at = view.next_sibling(c); }
            // The next sibling that stays and has a node (one with none is
            // not in craft_flat's list).
            let mut next = at;
            while let Some(c) = next && self.node(c).is_none() { next = view.next_sibling(c); }
            let mut before = next.and_then(|c| self.node(c));
            if before.is_some_and(|b| self.tree.parent(b) != Some(pn)) { parents.push(parent); before = None; }
            for &c in run.iter().rev() {
                pending[c.0 as usize] = false;
                self.place(view, c, pn, before);
                before = self.node(c).or(before);
            }
        }
        self.clear_pending(pending, &marked);
        // Children in the scene's order, where an element's place was not
        // found by its next sibling (else checked, in debug builds).
        #[cfg(debug_assertions)]
        for &(_, el) in &again {
            if !view.live(el) || parents.contains(&el) { continue; }
            let Some(pn) = self.node(el) else { continue };
            let want: Vec<FlatNode> = view.children(el).filter_map(|c| self.node(c)).collect();
            let have: Vec<FlatNode> = self.tree.children(pn).collect();
            debug_assert!(want == have, "{el:?}'s children are in the scene's order");
        }
        parents.sort_unstable();
        parents.dedup();
        for p in parents {
            let Some(pn) = self.node(p) else { continue };
            let want: Vec<FlatNode> = view.children(p).filter_map(|c| self.node(c)).collect();
            let have: Vec<FlatNode> = self.tree.children(pn).collect();
            if want != have {
                // The fewest moves: what stands in order stays.
                self.edits.reordered += 1;
                self.fold_runs(pn.slot() as u32);
                for (n, before) in crate::reorder(&have, &want) {
                    self.note_lost(n);
                    self.tree.move_to(n, pn, before);
                }
            }
        }
        self.uncarried.is_empty()
    }

    /// `n` leaves its place: its parent and its corner there, if placed;
    /// the room it took in the flow, and the sibling after it while its
    /// parent's runs still hold it.
    fn note_lost(&mut self, n: FlatNode) {
        let Some(p) = self.tree.parent(n) else { return };
        let s = n.slot();
        let Some(placed) = self.rects.placed(s as u32) else { return };
        let runs = self.rects.runs();
        let by = runs.shift_of(s as u32).0;
        let c = placed.corner;
        let room = if self.tree.in_flow(n) {
            let (m, size) = (self.tree.item(n).margin, placed.size);
            Some([m[0][0] + size[0] + m[0][1], m[1][0] + size[1] + m[1][1]])
        } else { None };
        let next = (runs.parent_of(s as u32) == Some(p.slot() as u32)).then(|| runs.next_of(s as u32));
        self.lost.push(Lost { parent: p.slot() as u32, slot: s as u32, corner: [c[0] + by[0], c[1] + by[1]], room, next });
    }

    /// `els` without repeats, in their first order (by `apply`'s run's
    /// stamps, not a sort).
    fn dedup(&mut self, els: &mut Vec<El>) {
        self.stamp = self.stamp.wrapping_add(1).max(1);
        let (seen, stamp) = (&mut self.seen, self.stamp);
        els.retain(|el| {
            let i = el.0 as usize;
            if seen.len() <= i { seen.resize(i + 1, 0); }
            core::mem::replace(&mut seen[i], stamp) != stamp
        });
    }

    /// The pending marks cleared, the scratch kept.
    fn clear_pending(&mut self, mut pending: Vec<bool>, marked: &[El]) {
        for el in marked { pending[el.0 as usize] = false; }
        self.pending = pending;
    }

    /// Puts `el` under `pn` before `before` (`None`: last): declared again
    /// where it has a node, added with its subtree where not.
    fn place(&mut self, view: &impl View, el: El, pn: FlatNode, before: Option<FlatNode>) {
        match self.node(el) {
            Some(n) if self.tree.parent(n) == Some(pn) => {
                self.set(view, el, n);
                // (Its node read again: one of a new kind is built anew.)
                if let Some(n) = self.node(el) {
                    if self.tree.shares_links() {
                        // In the space's order already: told it moved, if
                        // it did (not added in this run, nor listed only
                        // as a parent whose children changed).
                        if self.moved_in.get(el.0 as usize) == Some(&self.run) && self.declared_in.get(el.0 as usize) != Some(&self.run) {
                            if !self.rects.runs().is_empty() { self.fold_runs(pn.slot() as u32); }
                            self.tree.relinked(n);
                        }
                    } else if self.tree.next_sibling(n) != before && Some(n) != before {
                        if !self.rects.runs().is_empty() { self.fold_runs(pn.slot() as u32); }
                        self.tree.move_to(n, pn, before);
                    }
                }
            }
            Some(n) => {
                if !self.rects.runs().is_empty() { self.out_of_runs(n.slot() as u32); self.fold_runs(pn.slot() as u32); }
                if !self.tree.move_to(n, pn, before) {
                    self.out_of_runs_below(n);
                    self.tree.remove(n);
                    self.forget_gone();
                    self.add(view, el, pn, before);
                    self.add_below(view, el);
                } else {
                    self.set(view, el, n);
                }
            }
            None => {
                self.add(view, el, pn, before);
                self.add_below(view, el);
            }
        }
    }

    /// Declares `el`'s node `n` again: in place where its kind stands, else
    /// built again with its subtree. `false`: the root changed kind.
    fn set(&mut self, view: &impl View, el: El, n: FlatNode) -> bool {
        // Declared by `add` in this run: as its inputs stand.
        if self.declared_in.get(el.0 as usize) == Some(&self.run) { return true; }
        let (spec, shape) = self.declared(view, el);
        let same_kind = matches!((self.tree.decl(n), spec.decl), (Decl::Stack(_), Decl::Stack(_)) | (Decl::Grid(_), Decl::Grid(_)) | (Decl::Leaf(_), Decl::Leaf(_)) | (Decl::Text(_), Decl::Text(_)));
        if same_kind {
            let mut changed = false;
            if self.tree.decl(n) != spec.decl || self.tree.item(n) != spec.item { self.tree.set(n, spec); changed = true; }
            match shape {
                Some(Shape::Steps(steps)) => if self.tree.is_measured(n) || self.tree.shape_of(n).as_deref() != Some(&steps[..]) {
                    self.set_key(el, None);
                    self.tree.set_shape(n, &steps);
                    changed = true;
                },
                Some(Shape::Measured(measure, key)) => if !self.tree.is_measured(n) || self.key(el) != Some(key) {
                    self.set_key(el, Some(key));
                    self.tree.set_measure(n, measure);
                    changed = true;
                },
                None => {}
            }
            if changed { self.edits.updated += 1; }
            return true;
        }
        let Some(pn) = self.tree.parent(n) else { return false };
        let before = self.tree.next_sibling(n);
        self.out_of_runs_below(n);
        self.tree.remove(n);
        self.forget_gone();
        self.add(view, el, pn, before);
        self.add_below(view, el);
        true
    }

    /// Grid `el`'s tracks as the last solve laid them out, in window
    /// coordinates (craft_flat's grids fill
    /// along x). `None` for an element that is not a shown grid.
    pub(crate) fn grid_geometry(&self, el: El) -> Option<craft_flat::declare::GridGeometry> {
        let [columns, rows] = self.tree.grid_tracks(self.node(el)?)?;
        let corner = self.window_corner(el)?;
        let at = |tracks: Vec<[Len; 2]>, axis: usize| tracks.into_iter().map(|t| t.map(|l| Lu::from_units(l + corner[axis]))).collect();
        Some(craft_flat::declare::GridGeometry { columns: at(columns, 0), rows: at(rows, 1), main_axis: craft_flat::declare::Axis::X })
    }

    /// The cell grid item `el` was placed in, `[column, row]` (its grid's
    /// main axis first: x).
    pub(crate) fn grid_cell(&self, el: El) -> Option<[u32; 2]> {
        self.window_corner(el)?;
        self.tree.grid_cell(self.node(el)?)
    }

    /// `el`'s corner in window coordinates as the last walk placed it
    /// (unsnapped): each ancestor's corner from its parent's, with its
    /// run's shift. `None` where a walk has not placed it (hidden).
    fn window_corner(&self, el: El) -> Option<[Len; 2]> {
        let rects = &self.rects;
        let mut node = self.node(el);
        let mut corner = [0, 0];
        while let Some(n) = node {
            let s = n.slot() as u32;
            let (placed, by) = (rects.placed(s)?, rects.shift_of(s).0);
            corner = [corner[0] + placed.corner[0] + by[0], corner[1] + placed.corner[1] + by[1]];
            node = self.tree.parent(n);
        }
        Some(corner)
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
    /// Publishes them to the rectangles (`Rects::put`): how many changed.
    pub(crate) fn solve(&mut self, window: Xy<Lu>, scale: Option<Len>, all: bool, stable_links: bool, shifts: bool) -> usize {
        let mut published = 0;
        let mut visited = 0;
        let rects = self.rects.clone();
        let mut changed = Vec::new();
        #[cfg(all(feature = "parallel", not(target_arch = "wasm32")))]
        {
            let (split, least) = crate::flat_split().map_or((None, 1), |(s, least)| (Some(s), least));
            self.tree.set_split(split, least);
        }
        {
            let _s = crate::stages::span("flat.solve_changes");
            let _laid = self.tree.solve_changes([window.x.units(), window.y.units()], &mut changed);
            #[cfg(feature = "parallel")]
            { crate::stages::add("flat.laid_out", _laid as f64); crate::stages::add("flat.changed", changed.len() as f64); }
        }
        let _s = crate::stages::span("flat.publish");
        let reached = self.tree.reached();
        // `None`: the whole tree. Else the parents of what moved in size or
        // was laid out (the root itself if it did), the topmost of them,
        // each with its corner, which stands: placed by a parent no change
        // reached.
        // (Nothing laid out and nothing changed: nothing moved. A solve of
        // the whole tree reports every slot changed.)
        if !all && reached.is_empty() && changed.is_empty() { self.visited = 0; return 0; }
        // Once the walk starts at the root, no other start can survive
        // pruning. Avoid sorting a candidate for every reached descendant
        // during continuous resizing. Only `changed` is sorted.
        let at_root = all || changed.first() == Some(&0) || reached.contains(&0);
        let starts: Option<Vec<(FlatNode, [Len; 2])>> = (!at_root).then(|| {
            let mut tops: Vec<usize> = Vec::with_capacity(changed.len() + reached.len());
            // A slot whose size changed moves its siblings: its parent's
            // subtree. One laid out at the same size places its own
            // children again, and its siblings only where its parent
            // places by more than sizes (a wrap breaks lines at what each
            // asks for, a grid sizes columns by their contents).
            let by_more = |p: FlatNode| matches!(self.tree.decl(p), Decl::Grid(_) | Decl::Stack(Stack { wrap: Some(_), .. }));
            for &slot in &changed {
                let Some(n) = self.tree.node_at(slot as usize) else { continue };
                let top = self.tree.parent(n).unwrap_or(n);
                if top.slot() == 0 { return None; }
                tops.push(top.slot());
            }
            for &slot in reached {
                if changed.binary_search(&slot).is_ok() { continue; }
                let Some(n) = self.tree.node_at(slot as usize) else { continue };
                let top = match self.tree.parent(n) { Some(p) if by_more(p) => p, _ => n };
                if top.slot() == 0 { return None; }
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
        let slots = self.tree.slots();
        if scale.is_some() && self.ties.len() < slots { self.ties.resize(slots, 0); }
        // The nodes a walk enters: what was laid out or resized, and the
        // ancestors of those.
        let whole = starts.is_none();
        let shifts = shifts && !whole;
        // Per parent, the farthest corner a child left (`lost`): only past
        // every place a child left do the siblings after a child move as it
        // does.
        let lost = core::mem::take(&mut self.lost);
        let mut lost_at: BTreeMap<usize, [Len; 2]> = BTreeMap::new();
        for l in &lost {
            let m = lost_at.entry(l.parent as usize).or_insert(l.corner);
            *m = [m[0].max(l.corner[0]), m[1].max(l.corner[1])];
        }
        // Per parent whose every lost child left it (removed, or moved to
        // another parent): each one's old corner, room in the flow and the
        // first sibling after it that stays. The siblings from that one on
        // close up by its room, found through the runs, not walked to.
        let left = |flat: &Flat, l: &Lost| {
            let runs = flat.rects.runs();
            runs.parent_of(l.slot) != Some(l.parent)
                && flat.tree.node_at(l.slot as usize).and_then(|n| flat.tree.parent(n)).is_none_or(|q| q.slot() as u32 != l.parent)
        };
        let by_slot: BTreeMap<(u32, u32), &Lost> = lost.iter().map(|l| ((l.parent, l.slot), l)).collect();
        let mut closing: BTreeMap<usize, Option<Vec<([Len; 2], [Len; 2], u32)>>> = BTreeMap::new();
        // Each once (an element both touched and relinked is noted twice).
        for &l in by_slot.values() {
            let entry = closing.entry(l.parent as usize).or_insert_with(|| Some(Vec::new()));
            let Some(list) = entry else { continue };
            let Some(next) = l.next.filter(|_| left(self, l)) else { *entry = None; continue };
            let Some(room) = l.room else { continue };
            // The first sibling after it that stays (one lost too stands
            // for the one after it).
            let mut next = next;
            let mut steps = 0;
            let stays = loop {
                let Some(f) = next else { break Some(None) };
                match by_slot.get(&(l.parent, f)) {
                    Some(m) if steps <= lost.len() => { next = match m.next { Some(n) => n, None => break None }; steps += 1; }
                    Some(_) => break None,
                    None => break Some(Some(f)),
                }
            };
            match stays {
                None => *entry = None,
                Some(None) => {}
                Some(Some(f)) if self.rects.runs().parent_of(f) == Some(l.parent) => list.push((l.corner, room, f)),
                Some(Some(_)) => *entry = None,
            }
        }
        // Cleared where the last solve marked (not every slot).
        for &m in &self.marked {
            let m = m as usize;
            if let Some(o) = self.open.get_mut(m) { *o = false; }
            if let Some(l) = self.open_left.get_mut(m) { *l = 0; }
        }
        self.marked.clear();
        let prune = !whole || stable_links;
        if prune {
            if self.open.len() < slots { self.open.resize(slots, false); }
            if shifts {
                if self.open_left.len() < slots { self.open_left.resize(slots, 0); }
                if self.steady.len() < slots { self.steady.resize(slots, false); }
            }
            for &slot in changed.iter().chain(reached) {
                let mut at = self.tree.node_at(slot as usize);
                while let Some(n) = at {
                    let s = n.slot();
                    if self.open[s] { break; }
                    self.open[s] = true;
                    self.marked.push(s as u32);
                    at = self.tree.parent(n);
                    // Its parent waits on one more open child.
                    if shifts && let Some(p) = at { self.open_left[p.slot()] += 1; }
                }
            }
        }
        let snap = |e: craft_flat::Len| match scale { Some(s) => craft_flat::snap_edge(e, s), None => e };
        // Seeds a start's parent: its corner, which stands (no change
        // reached it), now as before.
        let seed = |flat: &mut Flat, n: FlatNode| {
            flat.above.clear();
            if let Some(p) = flat.tree.parent(n) {
                let c = flat.corner(p).unwrap_or([0, 0]);
                flat.above.push((p.slot() as u32, [c, c, [snap(c[0]), snap(c[1])]]));
            }
        };
        let starts = match starts {
            Some(starts) => starts,
            None => self.tree.node_at(0).map(|root| alloc::vec![(root, [0, 0])]).unwrap_or_default(),
        };
        for (n, origin) in starts {
            seed(self, n);
            let tree = &self.tree;
            let (above, open) = (&mut self.above, &self.open);
            let mut runs_held = rects.runs_mut();
            let runs = &mut *runs_held;
            let (open_left, steady, shifted) = (&mut self.open_left, &mut self.steady, &mut self.shifted);
            let published = &mut published;
            // Writes slot `c`'s base (its run's shift `by`), its run's stamp
            // moved where it changed.
            let mut each = |runs: &mut craft_planes::host::runs::SlotRuns<Two>, c: u32, base: XyRect, by: Two| if rects.put(c, Some(base), by) { runs.touch(c); *published += 1; };
            let visited = &mut visited;
            let mut visit = |node: FlatNode, r: [Len; 4]| -> WalkStep {
                *visited += 1;
                let s = node.slot();
                let parent_node = tree.parent(node);
                let parent = parent_node.map(|p| p.slot());
                if let Some(scale) = scale {
                    // Include retained descendants when a subtree changes
                    // parent. Each ancestor acquires each bit at most once.
                    let axes = tied_axes(r, scale) | self.ties[s];
                    if axes != 0 {
                        let mut at = parent_node;
                        while let Some(p) = at {
                            let seen = &mut self.ties[p.slot()];
                            if *seen & axes == axes { break; }
                            *seen |= axes;
                            at = tree.parent(p);
                        }
                    }
                }
                // Its parent is the nearest ancestor walked (preorder).
                if let Some(p) = parent { while above.last().is_some_and(|&(a, _)| a as usize != p) { above.pop(); } } else { above.clear(); }
                let (pn, pw, ps) = match above.last() { Some(&(_, [n, w, s])) if parent.is_some() => (n, w, s), _ => ([0, 0], [0, 0], [0, 0]) };
                let here = [r[0], r[2]];
                let was = rects.placed(s as u32);
                let known = was.is_some();
                let by = runs.shift_of(s as u32).0;
                let k = was.map_or([0, 0], |p| p.corner);
                let corner = [k[0] + by[0], k[1] + by[1]];
                let before = if known { [pw[0] + corner[0], pw[1] + corner[1]] } else { here };
                let local = [here[0] - pn[0], here[1] - pn[1]];
                let size = [r[1] - r[0], r[3] - r[2]];
                let is_open = prune && open[s];
                // A resize can start at the root even when most branches
                // have no dependency on the changed dimensions. Keep the
                // existing run handling on walks starting below the root.
                if whole && prune && !is_open && here == before && local == corner && was.is_some_and(|w| w.size == size) {
                    return WalkStep::Skip;
                }
                if shifts && let (Some(p), Some(pnode)) = (parent, parent_node) {
                    if is_open {
                        open_left[p] = open_left[p].saturating_sub(1);
                    } else if known && open_left[p] == 0 && steady[p] {
                        // Its size stands and no sibling after it changed:
                        // in a stack whose children move together, it and
                        // every later sibling moved as it did, from their
                        // parent's corner (`WalkStep::Rest`). Kept in runs,
                        // they move at once.
                        let d = [local[0] - corner[0], local[1] - corner[1]];
                        let parent_moved = [pn[0] - pw[0], pn[1] - pw[1]];
                        let ties = self.ties.get(p).copied().unwrap_or(0);
                        let whole_px = (0..2).all(|a| grid_preserving(d[a], scale, ties, a)
                            && grid_preserving(parent_moved[a], scale, ties, a));
                        // Past every place a child left: the siblings
                        // after it moved as it did.
                        let past_lost = |axis: usize| lost_at.get(&p).is_none_or(|m| corner[axis] > m[axis]);
                        // Or before some, every one gone from the parent:
                        // the siblings after each close up by its room.
                        // Each by whole device pixels, as runs move.
                        let closes = |axis: usize, gap: Len| -> Option<Vec<(u32, Len)>> {
                            let c = closing.get(&p)?.as_ref()?;
                            c.iter().filter(|(at, _, _)| at[axis] >= corner[axis]).map(|&(_, room, f)| {
                                let by = room[axis] + gap;
                                grid_preserving(by, scale, ties, axis).then_some((f, by))
                            }).collect()
                        };
                        if whole_px && let Decl::Stack(stack) = tree.decl(pnode) && d[1 - stack.axis] == 0 && tree.shown_count(pnode) >= RUNS_FROM && tree.shifts_together(pnode)
                            && let Some(close) = if past_lost(stack.axis) { Some(Vec::new()) } else { closes(stack.axis, stack.gap) } {
                            let axis = stack.axis;
                            if d == [0, 0] && close.is_empty() { return WalkStep::Rest; }
                            if !runs.has(p as u32) {
                                let kids: Vec<u32> = tree.children(pnode).map(|c| c.slot() as u32).collect();
                                runs.build(p as u32, &kids, |_, _| {});
                            }
                            // A member of `s`'s own run moved alone: its base
                            // with it, so what it was is as the shift left it
                            // (as for the members of the runs after).
                            // `first` and every sibling after it move by `by`;
                            // false if `first` is in no runs.
                            let mut shift = |runs: &mut craft_planes::host::runs::SlotRuns<Two>, first: u32, by: [Len; 2]| -> bool {
                                if by == [0, 0] { return true; }
                                let mut partial: Vec<u32> = Vec::new();
                                if !runs.shift_from(first, Two(by), |c, by| { rects.rebase(c, by); partial.push(c); }) { return false; }
                                shifted.push((El(first), by));
                                // Those moved alone are published again,
                                // less their (unchanged) run's shift.
                                for c in partial {
                                    let Some(crate::rects::Placed { corner: k, size: sz }) = rects.placed(c) else { continue };
                                    let snapped = [snap(pn[0] + k[0] + runs.shift_of(c).0[0]) - ps[0], snap(pn[1] + k[1] + runs.shift_of(c).0[1]) - ps[1]];
                                    let own = [snapped[0] - runs.shift_of(c).0[0], snapped[1] - runs.shift_of(c).0[1]];
                                    let far = [snap(pn[0] + k[0] + runs.shift_of(c).0[0] + sz[0]) - ps[0] - runs.shift_of(c).0[0], snap(pn[1] + k[1] + runs.shift_of(c).0[1] + sz[1]) - ps[1] - runs.shift_of(c).0[1]];
                                    let by = runs.shift_of(c);
                                    each(runs, c, Xy::new([Lu::from_units(own[0]), Lu::from_units(far[0])], [Lu::from_units(own[1]), Lu::from_units(far[1])]), by);
                                }
                                true
                            };
                            if shift(runs, s as u32, d) {
                                // Each gone child's room, off the siblings
                                // from the first that stays after it.
                                for (first, room) in close {
                                    let mut by = [0, 0];
                                    by[axis] = -room;
                                    let _done = shift(runs, first, by);
                                    debug_assert!(_done, "{first} stays in its parent's runs");
                                }
                                return WalkStep::Rest;
                            }
                        }
                    }
                }
                rects.place(s as u32, crate::rects::Placed { corner: [local[0] - by[0], local[1] - by[1]], size });
                // Whether its size across its own stack stands (its
                // children's cross places do then).
                if shifts {
                    steady[s] = was.is_some_and(|w| w.size == size || match tree.decl(node) {
                        Decl::Stack(stack) => w.size[1 - stack.axis] == size[1 - stack.axis],
                        _ => false,
                    });
                }
                let r = r.map(snap);
                above.push((s as u32, [here, before, [r[0], r[2]]]));
                {
                    // Published from its parent's published corner (the
                    // node in slot `s` is element `s`), less its run's
                    // shift.
                    let local = [r[0] - ps[0] - by[0], r[1] - ps[0] - by[0], r[2] - ps[1] - by[1], r[3] - ps[1] - by[1]];
                    each(runs, s as u32, Xy::new([Lu::from_units(local[0]), Lu::from_units(local[1])], [Lu::from_units(local[2]), Lu::from_units(local[3])]), Two(by));
                }
                // Below a node only moved, by whole device pixels, nothing
                // moved from it: its children keep their rectangles.
                if !prune || is_open || !was.is_some_and(|w| w.size == size) { return WalkStep::Enter; }
                let moved = [here[0] - before[0], here[1] - before[1]];
                let ties = self.ties.get(s).copied().unwrap_or(0);
                if (0..2).all(|a| grid_preserving(moved[a], scale, ties, a)) { WalkStep::Skip } else { WalkStep::Enter }
            };
            if whole { tree.walk_steps(&mut visit) } else { tree.walk_from_steps(n, origin, &mut visit) }
        }
        self.visited = visited;
        published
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
    /// The declarations of shared parameter records, found by the record's
    /// identity (`of_shared`): the records held, so an identity names one
    /// record while it is kept.
    shared: Vec<(alloc::sync::Arc<LayoutParams>, Content, bool, Spec)>,
    shared_next: usize,
}

impl Specs {
    /// More than the kinds of element a list's rows hold: once each is
    /// kept, each is found (kept specs go only to make room).
    const KEPT: usize = 32;

    /// `spec_of(params, content, children)`, which reads of the children
    /// only whether there are none.
    /// `of`, for a shared parameter record: found by its identity.
    fn of_shared(&mut self, params: &alloc::sync::Arc<LayoutParams>, content: Content, children: usize) -> Result<Spec, String> {
        let bare = children == 0;
        if let Some(&(.., spec)) = self.shared.iter().find(|(p, c, b, _)| *c == content && *b == bare && alloc::sync::Arc::ptr_eq(p, params)) {
            debug_assert_eq!(Ok(spec), spec_of(params, content, children), "a kept spec is the one made");
            return Ok(spec);
        }
        let spec = self.of(params, content, children)?;
        let entry = (params.clone(), content, bare, spec);
        if self.shared.len() < Self::KEPT_SHARED { self.shared.push(entry) } else { self.shared[self.shared_next] = entry; self.shared_next = (self.shared_next + 1) % Self::KEPT_SHARED; }
        Ok(spec)
    }

    /// Shared records kept: as many as a scene's distinct ones, about.
    const KEPT_SHARED: usize = 64;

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
        let lone_root_child = parent.is_some_and(|p| view.parent(p).is_none() && view.children(p).take(2).count() == 1);
        if !lone_root_child {
            if params.item.margin != LayoutParams::DEFAULT.item.margin { return Err("margins in a free layout".into()); }
            params.to_mut().item.free_placement = true;
            changed = true;
        }
    }
    let text = params.measure.text != TextContent::None;
    if text && children > 0 { return Err("text with children".into()); }
    let content = if text { Content::Measured } else { Content::None };
    // By the shared record's identity, where the parameters are it as lent.
    let spec = match &facts.shared {
        Some(shared) if !changed => {
            debug_assert!(**shared == *params, "{el:?}'s shared parameters are the ones lent");
            specs.of_shared(shared, content, children)?
        }
        _ => specs.of(&params, content, children)?,
    };
    // Transformed with a size that reads its parent's room: only where
    // that room does not read it.
    if let Some(parent) = parent && craft_flat::layout_params::reads_room(&spec) {
        let parent_params = view.params(parent);
        let parent_params: &LayoutParams = parent_params.as_deref().unwrap_or(&LayoutParams::DEFAULT);
        if let Some(reason) = craft_flat::layout_params::parent_refusal(&spec, parent_params) { return Err(reason.into()); }
    }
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


