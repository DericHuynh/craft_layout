//! craft_ui's element store on craft_planes: style resolution and layout
//! as keys of the one reactive graph (FAMILIES.md §3.10, U2).
//!
//! Today craft_ui keeps two incremental engines: the reactive root (cells,
//! rules) and the element graph (`ui::graph::Graph`: a layout tree with its
//! own dirty flags, inherited-attribute caches as hash maps, stale lists and
//! epochs), joined by a frame pipeline that loops up to 64 passes and copies
//! layout's outputs back into cells (`sync_bounds`). Here they are one
//! graph, owned by one `Cx`:
//!
//! - **Element inputs** are collections: [`Scene::nodes`] (each element's
//!   parent, own style and content) and [`Scene::children`] (each element's
//!   children in order). An edit writes one entry; the engine records which
//!   keys changed.
//! - **Inherited style** ([`Scene::resolved`]) is a projection keyed by
//!   element: `value(n) = step(value(parent(n)), style(n))`, the equation of
//!   `ui/src/style/attribute.rs`. Its rule takes the elements changed since
//!   its last run (`Draft::changed`) and walks down from them in depth
//!   order, going below an element only when its value changed: the cutoff
//!   of `attribute::edited`, with the engine's change log in place of the
//!   hand-kept cache and `forget_below`. A reader of one element's style
//!   runs again only when that element's resolved value changes.
//! - **Layout** ([`Scene::bounds`]) is a projection too: its rule owns the
//!   [`LayoutTree`] as its state (as a projection owns its `Draft`), applies
//!   the elements, styles and child lists changed since its last run, solves
//!   incrementally, and publishes the rectangles that moved. Reading
//!   `bounds_of(el)` in any rule brings layout up to date first, on demand;
//!   that rule runs again only when that element's rectangle changes. No
//!   `solve` phase, no `sync_bounds`, no write-back cell.
//!
//! The style language is the caller's ([`Grammar`]): craft_ui instantiates
//! it with its `StyleRefinement`, `ResolvedText` and layout rules; the
//! tests use a small one. Measuring text reads the inherited style, so a
//! font-size change on a container remeasures exactly the text below it
//! whose resolved style changed.
//!
//! Every derived value here is a function of the inputs: a scene edited
//! step by step equals the scene built from scratch from the same inputs
//! (`tests/scene.rs`, `incremental_equals_from_scratch`), rule 1 of the
//! engine stated for style and layout together.

#![no_std]
extern crate alloc;

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::rc::Rc;
use alloc::vec::Vec;
use core::cell::RefCell;
use core::marker::PhantomData;

use craft_layout::{Destination, LayoutParams, LayoutTree, Lu, NodeId, PixelScale, Xy, XyRect};
use craft_planes::{Brand, Draft, Dynamic, Input, Keyed, Local, Projection};

/// The local context of brand `B` a scene lives in: craft_planes'
/// [`Dynamic`] (its tests) or [`StaticRoot`] (craft_ui's root).
pub type Cx<B = Dynamic> = craft_planes::Cx<Local, B>;

/// craft_ui's root brand: one fresh context, cast to `'static` once.
pub type StaticRoot = craft_planes::Fresh<'static, 'static, 'static>;

/// An element: a key of every element collection and projection.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct El(u32);

impl El {
    /// The element's number (unique in its scene, never reused).
    pub fn index(self) -> u32 { self.0 }
}

/// A style language: what an element states, what it inherits, and how
/// both become layout parameters and text measurements.
pub trait Grammar: 'static {
    /// An element's own style (craft_ui: its `StyleRefinement`).
    type Style: PartialEq + Clone + 'static;
    /// What an element measures (craft_ui: its text).
    type Content: PartialEq + Clone + 'static;
    /// What passes from parent to child (craft_ui: `ResolvedText` and the
    /// layout rules, `RulesNode`).
    type Inherited: PartialEq + Clone + 'static;

    /// The element's resolved value from what its parent passes down and
    /// its own style.
    fn step(&self, passed: &Self::Inherited, style: &Self::Style) -> Self::Inherited;
    /// Its layout parameters, from its own style, its content (if any) and
    /// its resolved value.
    fn params(&self, style: &Self::Style, content: Option<&Self::Content>, resolved: &Self::Inherited) -> LayoutParams;
    /// The size of its content, wrapped at `wrap` if given, in its resolved
    /// style.
    fn measure(&self, content: &Self::Content, resolved: &Self::Inherited, wrap: Option<Lu>) -> Xy<Lu>;
    /// The width of its content's longest unbreakable run (what
    /// `Size::MinContent` reads); by default, its width wrapped at zero.
    fn min_width(&self, content: &Self::Content, resolved: &Self::Inherited) -> Lu { self.measure(content, resolved, Some(Lu::ZERO)).x }
}

/// An element's inputs.
pub struct Node<G: Grammar> {
    /// Its parent; `None` for the root.
    pub parent: Option<El>,
    /// Its own style.
    pub style: G::Style,
    /// What it measures, if anything.
    pub content: Option<G::Content>,
}

impl<G: Grammar> Clone for Node<G> {
    fn clone(&self) -> Self { Node { parent: self.parent, style: self.style.clone(), content: self.content.clone() } }
}

/// A tree of elements, its resolved styles and its layout, in one graph.
/// Handles only: the values live in the `Cx`.
pub struct Scene<G: Grammar, B: Brand = Dynamic> {
    /// Each element's inputs.
    pub nodes: Keyed<El, Node<G>, B>,
    /// Each element's children, in order.
    pub children: Keyed<El, Vec<El>, B>,
    /// What the root inherits (craft_ui: the window's theme and rules).
    pub root_value: Input<G::Inherited, B>,
    /// The window's size.
    pub window: Input<Xy<Lu>, B>,
    /// The device pixels per logical pixel rectangles snap to (`None`:
    /// no snapping); a change lays everything out again.
    pub scale: Input<Option<PixelScale>, B>,
    /// Each element's resolved (inherited) style.
    pub resolved: Projection<El, G::Inherited, B>,
    /// Each element's rectangle (absolute, logical pixels), as of the
    /// last layout; an element not yet laid out has none.
    pub bounds: Projection<El, XyRect, B>,
    next: Input<u32, B>,
    _g: PhantomData<fn() -> G>,
}

impl<G: Grammar, B: Brand> Clone for Scene<G, B> {
    fn clone(&self) -> Self { *self }
}
impl<G: Grammar, B: Brand> Copy for Scene<G, B> {}

/// The root element of every scene.
pub const ROOT: El = El(0);

/// How many children an element has had placed by the last layout run, and
/// what that run did: for tests and the frame's counters.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct LayoutRun {
    /// Elements whose layout node was added (or added again).
    pub added: usize,
    /// Elements whose parameters were given to the tree again.
    pub updated: usize,
    /// Parents whose children were put back in order.
    pub reordered: usize,
    /// Rectangles published.
    pub published: usize,
}

/// The layout rule's state: the tree it owns, and each element's node.
struct LayoutState {
    tree: LayoutTree<El>,
    ids: BTreeMap<El, NodeId>,
    last: LayoutRun,
    runs: usize,
    scale: Option<PixelScale>,
}

/// A look at the layout rule's state, for tests and diagnostics.
pub struct SceneStats(Rc<RefCell<LayoutState>>, Rc<core::cell::Cell<usize>>);

impl SceneStats {
    /// How many times the layout rule has run.
    pub fn layout_runs(&self) -> usize { self.0.borrow().runs }
    /// What its last run did.
    pub fn last_run(&self) -> LayoutRun { self.0.borrow().last }
    /// How many elements the style rule's last run computed.
    pub fn styles_computed(&self) -> usize { self.1.get() }
    /// The layout tree as SVG, as of the last run.
    pub fn svg(&self) -> alloc::string::String { self.0.borrow().tree.to_svg() }
}

fn new_tree(scale: Option<PixelScale>) -> LayoutTree<El> {
    let mut tree = LayoutTree::new();
    tree.track_moved(true);
    tree.set_pixel_scale(scale);
    tree
}


/// The scene's operations for one brand (craft_planes' bounds on what a
/// rule may hold name the brand: `Outlives<B>` holds for `'static` values
/// under each concrete brand, not under a generic one).
macro_rules! scene_for {
    ($m:ident, $brand:ty) => {
    mod $m {
        #[allow(unused_imports)]
        use super::*;
        type B = $brand;
        type Cx = craft_planes::Cx<Local, B>;
        impl<G: Grammar> Scene<G, B> {
            /// A scene of one element, the root, styled `style`, inheriting
            /// `root_value`, laid out in `window`.
            pub fn new(cx: &mut Cx, grammar: G, style: G::Style, root_value: G::Inherited, window: Xy<Lu>) -> (Self, SceneStats) {
                let grammar = Rc::new(grammar);
                let nodes = cx.keyed::<El, Node<G>>();
                let children = cx.keyed::<El, Vec<El>>();
                cx.insert(nodes, ROOT, Node { parent: None, style, content: None });
                cx.insert(children, ROOT, Vec::new());
                let root_input = cx.input(root_value);
                let window = cx.input(window);
                let scale = cx.input(None::<PixelScale>);
                let next = cx.input(1u32);

                let state = Rc::new(RefCell::new(LayoutState { tree: new_tree(None), ids: BTreeMap::new(), last: LayoutRun::default(), runs: 0, scale: None }));
                let visited = Rc::new(core::cell::Cell::new(0));
                let resolved = {
                    let g = grammar.clone();
                    let last_root = RefCell::new(None::<G::Inherited>);
                    let visited = visited.clone();
                    cx.project(move |cx: &Cx, out: &mut Draft<'_, El, G::Inherited, Local, B>| {
                        visited.set(resolve(cx, out, &*g, nodes, children, root_input, &last_root));
                    })
                };

                let bounds = {
                    let g = grammar.clone();
                    let state = state.clone();
                    cx.project(move |cx: &Cx, out: &mut Draft<'_, El, XyRect, Local, B>| {
                        layout(cx, out, &*g, nodes, children, resolved, window, scale, &mut state.borrow_mut())
                    })
                };
                (Scene { nodes, children, root_value: root_input, window, scale, resolved, bounds, next, _g: PhantomData }, SceneStats(state, visited))
            }

            /// The root element.
            pub fn root(&self) -> El { ROOT }

            /// Adds an element as the last child of `parent`.
            pub fn add(&self, cx: &mut Cx, parent: El, style: G::Style, content: Option<G::Content>) -> El {
                let at = cx.get(self.children, &parent).map_or(0, Vec::len);
                self.insert(cx, parent, at, style, content)
            }

            /// Adds an element as child `index` of `parent`.
            pub fn insert(&self, cx: &mut Cx, parent: El, index: usize, style: G::Style, content: Option<G::Content>) -> El {
                assert!(cx.get(self.nodes, &parent).is_some(), "the parent is in the scene");
                let el = El(cx[self.next]);
                cx[self.next] += 1;
                cx.transaction(|cx| {
                    cx.insert(self.nodes, el, Node { parent: Some(parent), style, content });
                    cx.insert(self.children, el, Vec::new());
                    let list = cx.get_mut(self.children, &parent).unwrap();
                    list.insert(index.min(list.len()), el);
                });
                el
            }

            /// Sets `el`'s own style.
            pub fn set_style(&self, cx: &mut Cx, el: El, style: G::Style) {
                if let Some(node) = cx.get(self.nodes, &el) && node.style == style { return; }
                if let Some(node) = cx.get_mut(self.nodes, &el) { node.style = style; }
            }

            /// Sets `el`'s content.
            pub fn set_content(&self, cx: &mut Cx, el: El, content: Option<G::Content>) {
                if let Some(node) = cx.get(self.nodes, &el) && node.content == content { return; }
                if let Some(node) = cx.get_mut(self.nodes, &el) { node.content = content; }
            }

            /// Moves `el` to be child `index` of `parent` (not into its own
            /// subtree).
            pub fn move_to(&self, cx: &mut Cx, el: El, parent: El, index: usize) {
                assert!(el != ROOT, "the root stays");
                assert!(!self.is_below(cx, parent, el), "an element moves outside its own subtree");
                cx.transaction(|cx| {
                    let old = cx.get(self.nodes, &el).and_then(|n| n.parent).expect("in the scene");
                    let list = cx.get_mut(self.children, &old).unwrap();
                    list.retain(|&c| c != el);
                    let list = cx.get_mut(self.children, &parent).unwrap();
                    list.insert(index.min(list.len()), el);
                    if old != parent { cx.get_mut(self.nodes, &el).unwrap().parent = Some(parent); }
                });
            }

            /// Removes `el` and its subtree.
            pub fn remove(&self, cx: &mut Cx, el: El) {
                assert!(el != ROOT, "the root stays");
                cx.transaction(|cx| {
                    if let Some(parent) = cx.get(self.nodes, &el).and_then(|n| n.parent) {
                        cx.get_mut(self.children, &parent).unwrap().retain(|&c| c != el);
                    }
                    let mut stack = alloc::vec![el];
                    while let Some(at) = stack.pop() {
                        if let Some(kids) = cx.remove(self.children, &at) { stack.extend(kids); }
                        cx.remove(self.nodes, &at);
                    }
                });
            }

            /// Whether `n` is `e` or lies below it.
            pub fn is_below(&self, cx: &Cx, mut n: El, e: El) -> bool {
                loop {
                    if n == e { return true; }
                    match cx.get(self.nodes, &n).and_then(|node| node.parent) { Some(p) => n = p, None => return false }
                }
            }

            /// `el`'s resolved style (tracking that element alone).
            pub fn style_of<'a>(&self, cx: &'a Cx, el: El) -> Option<&'a G::Inherited> { cx.get(self.resolved, &el) }

            /// `el`'s rectangle (tracking that element alone); brings layout up to
            /// date first.
            pub fn bounds_of(&self, cx: &Cx, el: El) -> Option<XyRect> { cx.get(self.bounds, &el).copied() }

            /// The elements in tree order (preorder), from the inputs.
            pub fn preorder(&self, cx: &Cx) -> Vec<El> {
                let mut out = Vec::new();
                let mut stack = alloc::vec![ROOT];
                while let Some(el) = stack.pop() {
                    out.push(el);
                    if let Some(kids) = cx.get(self.children, &el) { stack.extend(kids.iter().rev()); }
                }
                out
            }
        }

        /// `el`'s depth, from the inputs (untracked: the caller tracks the
        /// collection whole).
        fn depth<G: Grammar>(cx: &Cx, nodes: Keyed<El, Node<G>, B>, mut el: El) -> Option<u32> {
            let mut d = 0;
            loop {
                match cx.get(nodes, &el)?.parent {
                    None => return Some(d),
                    Some(p) => { el = p; d += 1; }
                }
            }
        }

        /// The inherited style's rule: `value(n) = step(value(parent), style(n))`,
        /// redone from the elements changed since its last run, down to where
        /// values stop changing.
        fn resolve<G: Grammar>(
            cx: &Cx, out: &mut Draft<'_, El, G::Inherited, Local, B>, g: &G, nodes: Keyed<El, Node<G>, B>, children: Keyed<El, Vec<El>, B>, root_value: Input<G::Inherited, B>,
            last_root: &RefCell<Option<G::Inherited>>,
        ) -> usize {
            let root_now = cx[root_value].clone();
            let changed = out.changed(cx, nodes);
            // The child lists are read whole: a child added or moved is also a
            // changed node, so their changes need no delta here.
            cx.depend_on(children);
            let mut last = last_root.borrow_mut();
            let full = changed.is_none() || last.as_ref() != Some(&root_now);
            *last = Some(root_now.clone());
            cx.untrack(|cx| {
                let mut queue = BTreeSet::new();
                if full {
                    queue.insert((0u32, ROOT));
                } else {
                    for el in changed.unwrap() {
                        match depth(cx, nodes, el) {
                            Some(d) => { queue.insert((d, el)); }
                            None => out.remove(&el),
                        }
                    }
                }
                let mut seen = full.then(BTreeSet::new);
                let mut visited = 0;
                while let Some((d, el)) = queue.pop_first() {
                    let Some(node) = cx.get(nodes, &el) else { out.remove(&el); continue };
                    visited += 1;
                    let passed = match node.parent {
                        None => root_now.clone(),
                        Some(p) => match out.get(&p) { Some(v) => v.clone(), None => continue },
                    };
                    let value = g.step(&passed, &node.style);
                    let same = out.get(&el) == Some(&value);
                    if !same { out.insert(el, value); }
                    if let Some(seen) = &mut seen { seen.insert(el); }
                    if !same || full {
                        for &c in cx.get(children, &el).into_iter().flatten() { queue.insert((d + 1, c)); }
                    }
                }
                // A whole pass: what it did not reach is gone.
                if let Some(seen) = seen {
                    let gone: Vec<El> = out.iter().map(|(k, _)| *k).filter(|k| !seen.contains(k)).collect();
                    for el in gone { out.remove(&el); }
                }
                visited
            })
        }

        /// Whether `id` names a node still in `tree`.
        fn live(tree: &LayoutTree<El>, id: &NodeId) -> bool { tree.parent(id).is_ok() }

        /// The layout rule: the edits since its last run applied to the tree it
        /// owns, an incremental solve, and the rectangles that moved published.
        #[allow(clippy::too_many_arguments)]
        fn layout<G: Grammar>(
            cx: &Cx, out: &mut Draft<'_, El, XyRect, Local, B>, g: &G, nodes: Keyed<El, Node<G>, B>, children: Keyed<El, Vec<El>, B>, resolved: Projection<El, G::Inherited, B>,
            window: Input<Xy<Lu>, B>, scale: Input<Option<PixelScale>, B>, st: &mut LayoutState,
        ) {
            let window = cx[window];
            let scale = cx[scale];
            let rescaled = st.scale != scale;
            st.scale = scale;
            let changed_nodes = out.changed(cx, nodes);
            let changed_styles = out.changed(cx, resolved);
            let changed_lists = out.changed(cx, children);
            st.runs += 1;
            let mut run = LayoutRun::default();
            cx.untrack(|cx| {
                let params_of = |el: El| -> Option<LayoutParams> {
                    let node = cx.get(nodes, &el)?;
                    Some(g.params(&node.style, node.content.as_ref(), cx.get(resolved, &el)?))
                };
                let first = rescaled || changed_nodes.is_none() || changed_styles.is_none() || changed_lists.is_none() || st.ids.is_empty();
                if first {
                    // From scratch: a fresh tree, built down from the root.
                    st.tree = new_tree(scale);
                    st.ids.clear();
                    let root = st.tree.root();
                    st.ids.insert(ROOT, root);
                    if let Some(p) = params_of(ROOT) { let _ = st.tree.update_node_params(&root, p); }
                    for &c in cx.get(children, &ROOT).into_iter().flatten() { build(cx, g, nodes, children, resolved, st, c, root, &mut run); }
                } else {
                    let (changed_nodes, changed_styles, changed_lists) = (changed_nodes.unwrap(), changed_styles.unwrap(), changed_lists.unwrap());
                    // Removals first: a removed element's subtree goes with it.
                    for el in &changed_nodes {
                        if cx.get(nodes, el).is_some() { continue; }
                        if let Some(id) = st.ids.remove(el) && let Some(child) = id.as_child() { let _ = st.tree.remove(&child); }
                        out.remove(el);
                    }
                    // Then every present element whose inputs or style changed, from
                    // the top down (a new parent before its new children).
                    let mut touched = BTreeSet::new();
                    for el in changed_nodes.iter().chain(&changed_styles) {
                        if let Some(d) = depth(cx, nodes, *el) { touched.insert((d, *el)); }
                    }
                    let mut reorder: BTreeSet<El> = changed_lists.iter().copied().filter(|p| cx.get(children, p).is_some()).collect();
                    for (_, el) in touched {
                        let Some(node) = cx.get(nodes, &el) else { continue };
                        let Some(params) = params_of(el) else { continue };
                        if el == ROOT {
                            let root = st.tree.root();
                            let _ = st.tree.update_node_params(&root, params);
                            run.updated += 1;
                            continue;
                        }
                        let Some(parent) = node.parent else { continue };
                        let Some(&parent_id) = st.ids.get(&parent).filter(|id| live(&st.tree, id)) else { continue };
                        match st.ids.get(&el).copied().filter(|id| live(&st.tree, id)) {
                            // New, or lost with a removed ancestor it was moved out of.
                            None => build(cx, g, nodes, children, resolved, st, el, parent_id, &mut run),
                            Some(id) => {
                                let _ = st.tree.update_node_params(&id, params);
                                if node.content.is_some() { let _ = st.tree.mark_content_changed(&id); }
                                if st.tree.parent(&id).ok().flatten() != Some(parent_id) {
                                    let _ = st.tree.move_node(&id.as_child().unwrap(), Destination::LastChildOf(&parent_id));
                                }
                                run.updated += 1;
                            }
                        }
                        reorder.insert(parent);
                    }
                    // Children in their listed order.
                    for p in reorder {
                        let Some(&pid) = st.ids.get(&p).filter(|id| live(&st.tree, id)) else { continue };
                        let want: Vec<NodeId> = cx.get(children, &p).into_iter().flatten().filter_map(|c| st.ids.get(c).copied()).collect();
                        let have: Vec<NodeId> = st.tree.children(&pid).map(|it| it.map(|c| *c).collect()).unwrap_or_default();
                        if want != have {
                            for id in &want { let _ = st.tree.move_node(&id.as_child().unwrap(), Destination::LastChildOf(&pid)); }
                            run.reordered += 1;
                        }
                    }
                }
                let _ = st.tree.solve_layout_with_text_measures(window, |_, el, wrap| {
                    let measured = el.and_then(|el| {
                        let node = cx.get(nodes, el)?;
                        Some(g.measure(node.content.as_ref()?, cx.get(resolved, el)?, wrap))
                    });
                    measured.unwrap_or(Xy::new(Lu::ZERO, Lu::ZERO))
                }, |_, el| {
                    el.and_then(|el| {
                        let node = cx.get(nodes, el)?;
                        Some(g.min_width(node.content.as_ref()?, cx.get(resolved, el)?))
                    }).unwrap_or(Lu::ZERO)
                });
                let root = st.tree.root();
                for id in st.tree.take_moved() {
                    let el = if id == root { ROOT } else { match st.tree.context(&id) { Ok(Some(el)) => *el, _ => continue } };
                    if let Ok(rect) = st.tree.layout(&id) { out.insert(el, rect); run.published += 1; }
                }
            });
            st.last = run;
        }

        /// Adds `el` and its subtree under `parent_id`, in the listed order.
        #[allow(clippy::too_many_arguments)]
        fn build<G: Grammar>(
            cx: &Cx, g: &G, nodes: Keyed<El, Node<G>, B>, children: Keyed<El, Vec<El>, B>, resolved: Projection<El, G::Inherited, B>, st: &mut LayoutState, el: El, parent_id: NodeId,
            run: &mut LayoutRun,
        ) {
            let mut stack = alloc::vec![(el, parent_id)];
            while let Some((el, parent_id)) = stack.pop() {
                let (Some(node), Some(value)) = (cx.get(nodes, &el), cx.get(resolved, &el)) else { continue };
                let params = g.params(&node.style, node.content.as_ref(), value);
                // An earlier node of it may stand (moved out of a removed subtree
                // and back); a live one is reused.
                let id = match st.ids.get(&el).copied().filter(|id| live(&st.tree, id)) {
                    Some(id) => {
                        let _ = st.tree.update_node_params(&id, params);
                        let _ = st.tree.move_node(&id.as_child().unwrap(), Destination::LastChildOf(&parent_id));
                        id
                    }
                    None => match st.tree.add_node_with_context(&parent_id, params, el) {
                        Ok(child) => *child,
                        Err(_) => continue,
                    },
                };
                st.ids.insert(el, id);
                run.added += 1;
                for &c in cx.get(children, &el).into_iter().flatten().rev() { stack.push((c, id)); }
            }
        }

    }
    };
}

scene_for!(dynamic, Dynamic);
scene_for!(static_root, StaticRoot);
