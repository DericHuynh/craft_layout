//! craft_flat's engine hosted in craft_planes (`docs/history/STORAGE.md` §6d, task 5):
//! a tree's rectangles as one keyed family of the reactive graph, refreshed
//! as a whole by the engine.
//!
//! - **Inputs** are collections: [`Layout::nodes`] (each node's parent,
//!   declaration and, for a text, its words' widths) and
//!   [`Layout::children`] (each node's children in order), and the
//!   window. An edit writes one entry; the graph records which keys
//!   changed.
//! - **Rectangles** ([`Layout::bounds`]) are a projection keyed by node.
//!   Its rule keeps a [`craft_flat::Tree`] as its state, applies the edits
//!   since its last run (removals, then child lists from the top down,
//!   then declarations and words), and solves incrementally
//!   ([`Tree::solve_changes`]): the engine lays out only what the edits
//!   reach and reports the nodes whose size changed, with those added,
//!   set or moved. A node's rectangle can change only below the parent of
//!   one of them (its siblings' sizes place it; centering rounds in window
//!   coordinates, so a whole subtree moves with its corner), or below the
//!   parent a node was removed or moved from. The rule walks again only
//!   below the highest of those parents ([`Tree::walk_from`], from the
//!   corner it published for it, which nothing reported can have moved)
//!   and publishes the rectangles that differ.
//! - **Readers** of one node's rectangle ([`Layout::bounds_of`], in any
//!   rule) bring layout up to date first, on demand, and run again only
//!   when that rectangle changes: a member with readers outside layout
//!   wakes them when it changes, and only then.
//!
//! Every rectangle is a function of the inputs: a layout edited step by
//! step equals one built from scratch from the same inputs, and equals
//! craft_flat's own solve of the same tree (`tests/hosted.rs`).

#![no_std]
extern crate alloc;

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::rc::Rc;
use alloc::vec::Vec;
use core::cell::RefCell;

use craft_flat::{Decl, Kind, Len, Node, Spec, Tree};
use craft_planes::{Draft, Dynamic, Input, Keyed, Local, Projection};

pub use craft_flat;
pub use craft_planes;

/// The local context of brand `B` a layout lives in: craft_planes'
/// [`Dynamic`], or [`StaticRoot`] (craft_ui's root).
pub type Cx<B = Dynamic> = craft_planes::Cx<Local, B>;

/// craft_ui's root brand: one fresh context, cast to `'static` once.
pub type StaticRoot = craft_planes::Fresh<'static, 'static, 'static>;

/// A node: a key of the input collections and of the rectangles.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Id(u32);

impl Id {
    /// The node's number (unique in its layout, never reused).
    pub fn index(self) -> u32 { self.0 }
}

/// The root node of every layout.
pub const ROOT: Id = Id(0);

/// A rectangle, `[x0, x1, y0, y1]` in window coordinates, in units of
/// 1/65536 px.
pub type Rect = [Len; 4];

/// A node's inputs.
#[derive(Clone, Debug, PartialEq)]
pub struct Element {
    /// Its parent; `None` for the root.
    pub parent: Option<Id>,
    /// Its declaration and its place in its parent.
    pub spec: Spec,
    /// A text's words, their widths (nothing for other kinds).
    pub words: Vec<Len>,
}

/// A tree's nodes and their rectangles, in one graph. Handles only: the
/// values live in the `Cx`.
pub struct Layout<B: craft_planes::Brand = Dynamic> {
    /// Each node's inputs.
    pub nodes: Keyed<Id, Element, B>,
    /// Each node's children, in order.
    pub children: Keyed<Id, Vec<Id>, B>,
    /// The window's size.
    pub window: Input<[Len; 2], B>,
    /// Each shown node's rectangle, as of the last layout.
    pub bounds: Projection<Id, Rect, B>,
    next: Input<u32, B>,
}

impl<B: craft_planes::Brand> Clone for Layout<B> {
    fn clone(&self) -> Self { *self }
}
impl<B: craft_planes::Brand> Copy for Layout<B> {}

/// What one run of the layout rule did: for tests and a frame's counters.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Run {
    /// The tree was built from scratch (the first run, or after an input
    /// was read whole).
    pub rebuilt: bool,
    /// Nodes the engine laid out ([`Tree::solve_changes`]'s count).
    pub laid_out: usize,
    /// Nodes whose size changed, or that were added, set or moved.
    pub changed: usize,
    /// Nodes whose rectangle was computed again (walked).
    pub walked: usize,
    /// Rectangles published (changed).
    pub published: usize,
    /// Rectangles taken away (removed or hidden nodes).
    pub removed: usize,
}

/// The layout rule's state: the tree it owns, and each node's slot.
struct State {
    tree: Option<Tree>,
    node: BTreeMap<Id, Node>,
    /// Each slot's node, as `node` binds them.
    id: Vec<Option<Id>>,
    window: [Len; 2],
    last: Run,
    runs: usize,
}

impl State {
    fn bind(&mut self, id: Id, node: Node) {
        self.node.insert(id, node);
        if self.id.len() <= node.slot() { self.id.resize(node.slot() + 1, None); }
        self.id[node.slot()] = Some(id);
    }

    fn unbind(&mut self, id: Id) {
        if let Some(node) = self.node.remove(&id) { self.id[node.slot()] = None; }
    }

    fn id_of(&self, node: Node) -> Option<Id> { self.id.get(node.slot()).copied().flatten() }
}

/// A look at the layout rule's state, for tests and diagnostics.
#[derive(Clone)]
pub struct Stats(Rc<RefCell<State>>);

impl Stats {
    /// How many times the layout rule has run.
    pub fn runs(&self) -> usize { self.0.borrow().runs }
    /// What its last run did.
    pub fn last_run(&self) -> Run { self.0.borrow().last }
    /// What is wrong with the rule's bindings: bound nodes not in the tree,
    /// and tree nodes bound to no node (for tests).
    #[doc(hidden)]
    pub fn __check(&self) -> Vec<alloc::string::String> {
        use alloc::format;
        let st = self.0.borrow();
        let mut out = Vec::new();
        let Some(tree) = &st.tree else { return out };
        for (id, n) in &st.node {
            if !tree.contains(*n) { out.push(format!("{id:?} bound to {n:?}, not in the tree")); }
            else if st.id_of(*n) != Some(*id) { out.push(format!("{id:?} bound to {n:?}, whose slot names {:?}", st.id_of(*n))); }
        }
        let mut stack = alloc::vec![tree.root()];
        while let Some(n) = stack.pop() {
            match st.id_of(n) {
                None => out.push(format!("{n:?} in the tree, bound to nothing")),
                Some(id) if st.node.get(&id) != Some(&n) => out.push(format!("{n:?} in the tree names {id:?}, bound to {:?}", st.node.get(&id))),
                _ => {}
            }
            stack.extend(tree.children(n));
        }
        out
    }

    /// Each node's children in the rule's tree, and its declaration and
    /// words there (for tests).
    #[doc(hidden)]
    pub fn __structure(&self) -> BTreeMap<Id, (Vec<Id>, Spec, Vec<Len>)> {
        let st = self.0.borrow();
        let mut out = BTreeMap::new();
        let Some(tree) = &st.tree else { return out };
        let mut stack = alloc::vec![tree.root()];
        while let Some(n) = stack.pop() {
            let kids: Vec<Node> = tree.children(n).collect();
            let words = if tree.kind(n) == Kind::Text { tree.words(n) } else { Vec::new() };
            out.insert(st.id_of(n).unwrap(), (kids.iter().filter_map(|&k| st.id_of(k)).collect(), Spec { decl: tree.decl(n), item: tree.item(n) }, words));
            stack.extend(kids);
        }
        out
    }

    /// The rule's tree solved from scratch, its rectangles by node (for
    /// tests: its kept lengths are replaced, so the projection no longer
    /// follows it).
    #[doc(hidden)]
    pub fn __solved_from_scratch(&self) -> BTreeMap<Id, Rect> {
        let mut st = self.0.borrow_mut();
        let window = st.window;
        if let Some(tree) = &mut st.tree { tree.solve_from_scratch(window); }
        drop(st);
        self.walked()
    }

    /// The rectangles craft_flat's own walk gives the rule's tree, by
    /// node: what the projection must hold after a run.
    pub fn walked(&self) -> BTreeMap<Id, Rect> {
        let st = self.0.borrow();
        let mut out = BTreeMap::new();
        if let Some(tree) = &st.tree { tree.walk(|n, r| { if let Some(id) = st.id_of(n) { out.insert(id, r); } }); }
        out
    }
}

/// The kind a declaration builds.
fn kind_of(decl: &Decl) -> Kind {
    match decl { Decl::Stack(_) => Kind::Stack, Decl::Leaf(_) => Kind::Leaf, Decl::Text(_) => Kind::Text, Decl::Grid(_) => Kind::Grid }
}

/// The layout's operations for one brand (craft_planes' bounds on what a
/// rule may hold name the brand).
macro_rules! layout_for {
    ($m:ident, $brand:ty) => {
    mod $m {
        #[allow(unused_imports)]
        use super::*;
        type B = $brand;
        type Cx = craft_planes::Cx<Local, B>;

        impl Layout<B> {
            /// A layout of one node, the root, declared `root`, in `window`.
            pub fn new(cx: &mut Cx, root: impl Into<Spec>, window: [Len; 2]) -> (Self, Stats) {
                let nodes = cx.keyed::<Id, Element>();
                let children = cx.keyed::<Id, Vec<Id>>();
                cx.insert(nodes, ROOT, Element { parent: None, spec: root.into(), words: Vec::new() });
                cx.insert(children, ROOT, Vec::new());
                let window = cx.input(window);
                let next = cx.input(1u32);
                let state = Rc::new(RefCell::new(State { tree: None, node: BTreeMap::new(), id: Vec::new(), window: [0; 2], last: Run::default(), runs: 0 }));
                let bounds = {
                    let state = state.clone();
                    cx.project(move |cx: &Cx, out: &mut Draft<'_, Id, Rect, Local, B>| layout(cx, out, nodes, children, window, &mut state.borrow_mut()))
                };
                (Layout { nodes, children, window, bounds, next }, Stats(state))
            }

            /// The root node.
            pub fn root(&self) -> Id { ROOT }

            /// Adds a node as the last child of `parent`.
            pub fn add(&self, cx: &mut Cx, parent: Id, spec: impl Into<Spec>, words: &[Len]) -> Id {
                let at = cx.get(self.children, &parent).map_or(0, Vec::len);
                self.insert(cx, parent, at, spec, words)
            }

            /// Adds a node as child `index` of `parent`.
            pub fn insert(&self, cx: &mut Cx, parent: Id, index: usize, spec: impl Into<Spec>, words: &[Len]) -> Id {
                assert!(cx.get(self.nodes, &parent).is_some(), "the parent is in the layout");
                let id = Id(cx[self.next]);
                cx[self.next] += 1;
                let spec = spec.into();
                cx.transaction(|cx| {
                    cx.insert(self.nodes, id, Element { parent: Some(parent), spec, words: words.to_vec() });
                    cx.insert(self.children, id, Vec::new());
                    let list = cx.get_mut(self.children, &parent).unwrap();
                    list.insert(index.min(list.len()), id);
                });
                id
            }

            /// Gives `id` a new declaration (of any kind).
            pub fn set_spec(&self, cx: &mut Cx, id: Id, spec: impl Into<Spec>) {
                let spec = spec.into();
                if cx.get(self.nodes, &id).is_none_or(|e| e.spec == spec) { return; }
                cx.get_mut(self.nodes, &id).unwrap().spec = spec;
            }

            /// Gives text `id` new words.
            pub fn set_words(&self, cx: &mut Cx, id: Id, words: &[Len]) {
                if cx.get(self.nodes, &id).is_none_or(|e| e.words == words) { return; }
                cx.get_mut(self.nodes, &id).unwrap().words = words.to_vec();
            }

            /// Moves `id` to be child `index` of `parent` (not into its own
            /// subtree).
            pub fn move_to(&self, cx: &mut Cx, id: Id, parent: Id, index: usize) {
                assert!(id != ROOT, "the root stays");
                assert!(!self.is_below(cx, parent, id), "a node moves outside its own subtree");
                cx.transaction(|cx| {
                    let old = cx.get(self.nodes, &id).and_then(|n| n.parent).expect("in the layout");
                    cx.get_mut(self.children, &old).unwrap().retain(|&c| c != id);
                    let list = cx.get_mut(self.children, &parent).unwrap();
                    list.insert(index.min(list.len()), id);
                    if old != parent { cx.get_mut(self.nodes, &id).unwrap().parent = Some(parent); }
                });
            }

            /// Removes `id` and its subtree.
            pub fn remove(&self, cx: &mut Cx, id: Id) {
                assert!(id != ROOT, "the root stays");
                cx.transaction(|cx| {
                    if let Some(parent) = cx.get(self.nodes, &id).and_then(|n| n.parent) {
                        cx.get_mut(self.children, &parent).unwrap().retain(|&c| c != id);
                    }
                    let mut stack = alloc::vec![id];
                    while let Some(at) = stack.pop() {
                        if let Some(kids) = cx.remove(self.children, &at) { stack.extend(kids); }
                        cx.remove(self.nodes, &at);
                    }
                });
            }

            /// Whether `n` is `e` or lies below it.
            pub fn is_below(&self, cx: &Cx, mut n: Id, e: Id) -> bool {
                loop {
                    if n == e { return true; }
                    match cx.get(self.nodes, &n).and_then(|node| node.parent) { Some(p) => n = p, None => return false }
                }
            }

            /// `id`'s rectangle (tracking that node alone); brings layout up
            /// to date first. `None` for a hidden node or one not laid out.
            pub fn bounds_of(&self, cx: &Cx, id: Id) -> Option<Rect> { cx.get(self.bounds, &id).copied() }

            /// The nodes in tree order (preorder), from the inputs.
            pub fn preorder(&self, cx: &Cx) -> Vec<Id> {
                let mut out = Vec::new();
                let mut stack = alloc::vec![ROOT];
                while let Some(id) = stack.pop() {
                    out.push(id);
                    if let Some(kids) = cx.get(self.children, &id) { stack.extend(kids.iter().rev()); }
                }
                out
            }
        }

        /// `id`'s depth, from the inputs.
        fn depth(cx: &Cx, nodes: Keyed<Id, Element, B>, mut id: Id) -> Option<u32> {
            let mut d = 0;
            loop {
                match cx.get(nodes, &id)?.parent {
                    None => return Some(d),
                    Some(p) => { id = p; d += 1; }
                }
            }
        }

        /// Adds `id` and its subtree from the inputs under `parent`, before
        /// `before` (or last): its node.
        fn build(cx: &Cx, nodes: Keyed<Id, Element, B>, children: Keyed<Id, Vec<Id>, B>, st: &mut State, out: &mut Draft<'_, Id, Rect, Local, B>, run: &mut Run, id: Id, parent: Node, before: Option<Node>, tops: &mut Vec<Node>) -> Option<Node> {
            let mut top = None;
            let mut stack = alloc::vec![(id, parent, before)];
            while let Some((id, parent, before)) = stack.pop() {
                let Some(e) = cx.get(nodes, &id) else { continue };
                let tree = st.tree.as_mut().unwrap();
                // Already in the tree (moved under a node new in this run):
                // moved here with its subtree.
                if let Some(&n) = st.node.get(&id) {
                    let from = tree.parent(n);
                    if let Some(from) = from { tops.push(from); }
                    if tree.move_to(n, parent, before) { top.get_or_insert(n); } else { unbuild(st, out, n, run); }
                    continue;
                }
                let made = match e.spec.decl {
                    Decl::Text(text) => tree.add_text(parent, before, text, e.spec.item, &e.words),
                    _ => tree.add(parent, before, e.spec),
                };
                // Under a node that holds no children: not laid out.
                let Some(node) = made else { continue };
                st.bind(id, node);
                top.get_or_insert(node);
                if let Some(kids) = cx.get(children, &id) { for &c in kids.iter().rev() { stack.push((c, node, None)); } }
            }
            top
        }

        /// Takes `node`'s subtree out of the tree, its rectangles from `out`.
        fn unbuild(st: &mut State, out: &mut Draft<'_, Id, Rect, Local, B>, node: Node, run: &mut Run) {
            let tree = st.tree.as_ref().unwrap();
            let mut gone = Vec::new();
            let mut stack = alloc::vec![node];
            while let Some(n) = stack.pop() {
                if let Some(id) = st.id_of(n) { gone.push(id); }
                stack.extend(tree.children(n));
            }
            st.tree.as_mut().unwrap().remove(node);
            for id in gone {
                st.unbind(id);
                if out.get(&id).is_some() { out.remove(&id); run.removed += 1; }
            }
        }

        /// The layout rule: the edits since its last run applied to the
        /// tree it keeps, an incremental solve, and the rectangles below
        /// what the edits reached walked again and published where they
        /// moved.
        fn layout(cx: &Cx, out: &mut Draft<'_, Id, Rect, Local, B>, nodes: Keyed<Id, Element, B>, children: Keyed<Id, Vec<Id>, B>, window: Input<[Len; 2], B>, st: &mut State) {
            let window = cx[window];
            let changed_nodes = out.changed(cx, nodes);
            let changed_lists = out.changed(cx, children);
            st.runs += 1;
            let mut run = Run::default();
            cx.untrack(|cx| {
                // Parents whose children may have moved though none was
                // reported (one was removed or moved away from them).
                let mut tops: Vec<Node> = Vec::new();
                let first = st.tree.is_none() || changed_nodes.is_none() || changed_lists.is_none();
                if first {
                    let root = cx.get(nodes, &ROOT).expect("the root is in the layout");
                    let (tree, node) = Tree::new(root.spec);
                    st.tree = Some(tree);
                    st.node.clear();
                    st.id.clear();
                    st.bind(ROOT, node);
                    out.clear();
                    for &c in cx.get(children, &ROOT).into_iter().flatten() { build(cx, nodes, children, st, out, &mut run, c, node, None, &mut Vec::new()); }
                    run.rebuilt = true;
                } else {
                    let (changed_nodes, changed_lists) = (changed_nodes.unwrap(), changed_lists.unwrap());
                    // Removals first: a removed node's subtree goes with it.
                    for id in &changed_nodes {
                        if cx.get(nodes, id).is_some() { continue; }
                        let Some(&node) = st.node.get(id) else { continue };
                        if let Some(parent) = st.tree.as_ref().unwrap().parent(node) { tops.push(parent); }
                        unbuild(st, out, node, &mut run);
                    }
                    // Child lists, from the top down: new nodes attach (with
                    // their subtrees), moved ones go to their place. From the
                    // last child back, each before the one placed after it:
                    // a child already there is left alone (not laid out
                    // again for being in place).
                    let mut lists: Vec<(u32, Id)> = changed_lists.iter().filter(|p| cx.get(children, p).is_some()).filter_map(|p| Some((depth(cx, nodes, *p)?, *p))).collect();
                    lists.sort_unstable();
                    for (_, p) in lists {
                        let Some(&pn) = st.node.get(&p) else { continue };
                        let mut before: Option<Node> = None;
                        for &c in cx.get(children, &p).into_iter().flatten().rev() {
                            let placed = match st.node.get(&c).copied() {
                                Some(n) => {
                                    let tree = st.tree.as_mut().unwrap();
                                    let from = tree.parent(n);
                                    if from != Some(pn) || tree.next_sibling(n) != before {
                                        if let Some(from) = from.filter(|&f| f != pn) { tops.push(from); }
                                        // Under a node that holds no children: out of
                                        // the tree, as one built from the inputs.
                                        if !tree.move_to(n, pn, before) {
                                            if let Some(from) = from { tops.push(from); }
                                            unbuild(st, out, n, &mut run);
                                            continue;
                                        }
                                    }
                                    Some(n)
                                }
                                None => build(cx, nodes, children, st, out, &mut run, c, pn, before, &mut tops),
                            };
                            if placed.is_some() { before = placed; }
                        }
                    }
                    // A child left under a parent whose list no longer holds
                    // it went under a node not in the tree (one under a
                    // node that holds no children): out of the tree too.
                    for p in &changed_lists {
                        let Some(&pn) = st.node.get(p) else { continue };
                        let tree = st.tree.as_ref().unwrap();
                        let stale: Vec<Node> = tree.children(pn).filter(|&c| st.id_of(c).is_none_or(|id| cx.get(nodes, &id).is_none_or(|e| e.parent != Some(*p)))).collect();
                        for c in stale { tops.push(pn); unbuild(st, out, c, &mut run); }
                    }
                    // Declarations and words of what is left.
                    for id in &changed_nodes {
                        let (Some(e), Some(&node)) = (cx.get(nodes, id), st.node.get(id)) else { continue };
                        let tree = st.tree.as_mut().unwrap();
                        if tree.kind(node) != kind_of(&e.spec.decl) {
                            // Another kind: built again in its place.
                            // The root: the tree is dropped, built again below.
                            if *id == ROOT { st.tree = None; return; }
                            let parent = tree.parent(node).unwrap();
                            let before = tree.next_sibling(node);
                            unbuild(st, out, node, &mut run);
                            build(cx, nodes, children, st, out, &mut run, *id, parent, before, &mut tops);
                            tops.push(parent);
                            continue;
                        }
                        if tree.decl(node) != e.spec.decl || tree.item(node) != e.spec.item { tree.set(node, e.spec); }
                        if matches!(e.spec.decl, Decl::Text(_)) && tree.words(node) != e.words { tree.set_words(node, &e.words); }
                    }
                }
                finish(out, st, window, first, tops, &mut run);
            });
            // The root changed kind: from scratch (the tree is gone).
            if st.tree.is_none() { full(cx, out, nodes, children, window, st, &mut run); }
            st.last = run;
        }

        /// The whole tree built and laid out again.
        fn full(cx: &Cx, out: &mut Draft<'_, Id, Rect, Local, B>, nodes: Keyed<Id, Element, B>, children: Keyed<Id, Vec<Id>, B>, window: [Len; 2], st: &mut State, run: &mut Run) {
            cx.untrack(|cx| {
                let root = cx.get(nodes, &ROOT).expect("the root is in the layout");
                let (tree, node) = Tree::new(root.spec);
                st.tree = Some(tree);
                st.node.clear();
                st.id.clear();
                st.bind(ROOT, node);
                out.clear();
                for &c in cx.get(children, &ROOT).into_iter().flatten() { build(cx, nodes, children, st, out, run, c, node, None, &mut Vec::new()); }
                *run = Run { rebuilt: true, ..Run::default() };
                finish(out, st, window, true, Vec::new(), run);
            });
        }
    }
    };
}

layout_for!(dynamic, Dynamic);
layout_for!(static_root, StaticRoot);

/// Solves, then walks again below the highest parents of what changed
/// and publishes the rectangles that differ.
fn finish<B: craft_planes::Brand>(out: &mut Draft<'_, Id, Rect, Local, B>, st: &mut State, window: [Len; 2], first: bool, mut tops: Vec<Node>, run: &mut Run)
where Id: craft_planes::Outlives<B>, Rect: craft_planes::Outlives<B> {
    let mut changed = Vec::new();
    run.laid_out = st.tree.as_mut().unwrap().solve_changes(window, &mut changed);
    run.changed = changed.len();
    let resized = st.window != window;
    st.window = window;
    let tree = st.tree.as_ref().unwrap();
    let root = tree.root();
    if first || resized {
        tops = alloc::vec![root];
    } else {
        // A changed node moves its siblings, and a node laid out may ask
        // its parent for another place (a wrap's lines, a grid's columns
        // read more than sizes): its parent is walked again (the root, for
        // the root).
        for &s in changed.iter().chain(tree.reached()) {
            let Some(n) = tree.node_at(s as usize) else { continue };
            tops.push(tree.parent(n).unwrap_or(n));
        }
    }
    // The highest alone: one below another is walked with it.
    let set: BTreeSet<u32> = tops.iter().filter(|n| tree.contains(**n)).map(|n| n.slot() as u32).collect();
    let mut highest = Vec::new();
    for &s in &set {
        let n = tree.node_at(s as usize).unwrap();
        let mut up = tree.parent(n);
        let mut covered = false;
        while let Some(p) = up {
            if set.contains(&(p.slot() as u32)) { covered = true; break; }
            up = tree.parent(p);
        }
        if !covered { highest.push(n); }
    }
    let mut seen = BTreeSet::new();
    for top in highest {
        // Its corner as published: nothing reported moved it.
        let corner = st.id_of(top).and_then(|t| out.get(&t).copied());
        let id = |n: Node| st.id_of(n);
        let mut visit = |n: Node, r: Rect| {
            run.walked += 1;
            seen.insert(n.slot());
            if let Some(id) = id(n) && out.get(&id) != Some(&r) { out.insert(id, r); run.published += 1; }
        };
        if top == root {
            tree.walk(&mut visit);
        } else if let Some(r) = corner {
            tree.walk_from(top, [r[0], r[2]], &mut visit);
        }
        // What the walk did not reach is hidden now: its rectangle goes.
        let mut stack = alloc::vec![top];
        while let Some(n) = stack.pop() {
            if !seen.contains(&n.slot()) && let Some(id) = st.id_of(n) && out.get(&id).is_some() { out.remove(&id); run.removed += 1; }
            stack.extend(tree.children(n));
        }
    }
}
