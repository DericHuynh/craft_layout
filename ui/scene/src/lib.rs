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
//!   content) and [`Scene::styles`] (its own style); an edit writes one
//!   entry, and the engine records which keys changed. The tree's links
//!   (parent, children in order, depth) are a [`craft_space::Space`]
//!   (`ui/OWNERSHIP.md`, O2), which may be shared with the scene's caller;
//!   its log says which elements were relinked, and [`Scene::links`]
//!   stamps each edit for the rules that read them.
//! - **Inherited style** ([`Scene::resolved`]) is a projection keyed by
//!   element: `value(n) = step(value(parent(n)), style(n))`, the equation of
//!   `ui/src/style/attribute.rs`. Its rule takes the elements changed since
//!   its last run (`Draft::changed`) and walks down from them in depth
//!   order, going below an element only when its value changed: the cutoff
//!   of `attribute::edited`, with the engine's change log in place of the
//!   hand-kept cache and `forget_below`. A reader of one element's style
//!   runs again only when that element's resolved value changes.
//! - **Layout** ([`Scene::bounds`]) is a projection too: its rule keeps the
//!   scene as a craft_layout `TreeAdapter` (`adapter.rs`) as its state (as
//!   a projection owns its `Draft`), applies the elements, styles and child
//!   lists changed since its last run with the adapter's `register_*` calls,
//!   solves incrementally (`solve_layout_incremental`, craft_ui's own path),
//!   and publishes the rectangles that moved. Reading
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
#[cfg(feature = "parallel")]
extern crate std;

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::rc::Rc;
use alloc::vec::Vec;
use core::cell::RefCell;
use core::marker::PhantomData;

use craft_layout::{LayoutParams, Lu, PixelScale, TreeAdapter, Xy, XyRect};
pub use craft_space::{Column, Space};

mod adapter;
mod flat;
mod rects;
pub use rects::{Rects, Shift, shifted};
use adapter::{At, SceneTree};
use craft_planes::{Brand, Draft, Dynamic, Input, Keyed, Local, Projection};

/// Threads for pointwise work (`par_map`): 0, one per core.
#[cfg(feature = "parallel")]
static THREADS: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);

/// How many threads scenes split pointwise work over (resolving a level of
/// elements): `0`, one per core; `1`, this thread alone. Values are the
/// same on any number.
pub fn set_threads(threads: usize) {
    #[cfg(feature = "parallel")]
    THREADS.store(threads, core::sync::atomic::Ordering::Relaxed);
    #[cfg(not(feature = "parallel"))]
    let _ = threads;
}

/// Items a thread takes at least: fewer, and splitting costs more than it
/// saves.
#[cfg(feature = "parallel")]
static LEAST: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(64);

/// Splits work of `least` items or more a thread: for tests, which split
/// small scenes.
#[doc(hidden)]
pub fn __set_least(least: usize) {
    #[cfg(feature = "parallel")]
    LEAST.store(least.max(1), core::sync::atomic::Ordering::Relaxed);
    #[cfg(not(feature = "parallel"))]
    let _ = least;
}

/// `f` of each of `items`, in order, over craft_planes' pool (`set_threads`).
#[allow(unused_variables)]
pub(crate) fn par_map<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    #[cfg(all(feature = "parallel", not(target_arch = "wasm32")))]
    let least = LEAST.load(core::sync::atomic::Ordering::Relaxed);
    #[cfg(all(feature = "parallel", not(target_arch = "wasm32")))]
    if items.len() >= 2 * least {
        let n = match THREADS.load(core::sync::atomic::Ordering::Relaxed) {
            0 => std::thread::available_parallelism().map_or(1, |n| n.get()),
            n => n,
        };
        if n > 1 { return craft_planes::Pool::of(n).map(items, least, f); }
    }
    items.iter().map(f).collect()
}

/// The pool layout splits its wide levels over (`set_threads`), and the
/// fewest slots a run takes: `None` on this thread alone.
#[cfg(all(feature = "parallel", not(target_arch = "wasm32")))]
pub(crate) fn flat_split() -> Option<(alloc::sync::Arc<dyn craft_flat::Split>, usize)> {
    struct OnPool(&'static craft_planes::Pool);
    impl craft_flat::Split for OnPool {
        fn threads(&self) -> usize { self.0.threads() }
        fn run(&self, runs: usize, f: &(dyn Fn(usize) + Sync)) { self.0.run(runs, f) }
    }
    let n = match THREADS.load(core::sync::atomic::Ordering::Relaxed) {
        0 => std::thread::available_parallelism().map_or(1, |n| n.get()),
        n => n,
    };
    (n > 1).then(|| (alloc::sync::Arc::new(OnPool(craft_planes::Pool::of(n))) as alloc::sync::Arc<dyn craft_flat::Split>, LEAST.load(core::sync::atomic::Ordering::Relaxed)))
}

/// The local context of brand `B` a scene lives in: craft_planes'
/// [`Dynamic`] (its tests) or [`StaticRoot`] (craft_ui's root).
pub type Cx<B = Dynamic> = craft_planes::Cx<Local, B>;

/// craft_ui's root brand: one fresh context, cast to `'static` once.
pub type StaticRoot = craft_planes::Fresh<'static, 'static, 'static>;

/// An element: a key of every element collection and projection.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct El(pub(crate) u32);

impl El {
    /// The element's number: unique among the scene's elements. One the
    /// scene numbers (`add`, `insert`) is never reused; a caller numbering
    /// its own (`insert_as`, by its slots) reuses a number only once the
    /// scene has laid out the removal of the element that had it.
    pub fn index(self) -> u32 { self.0 }
    /// Element number `index`, for `insert_as`.
    pub const fn from_index(index: u32) -> El { El(index) }
    fn number(el: &El) -> u32 { el.0 }
}

/// A style language: what an element states, what it inherits, and how
/// both become layout parameters and text measurements.
pub trait Grammar: Sync + 'static {
    /// An element's own style (craft_ui: its `StyleRefinement`).
    type Style: PartialEq + Clone + Send + Sync + 'static;
    /// What an element measures (craft_ui: its text).
    type Content: PartialEq + Clone + 'static;
    /// What passes from parent to child (craft_ui: `ResolvedText` and the
    /// layout rules, `RulesNode`).
    type Inherited: PartialEq + Clone + Send + Sync + 'static;
    /// Whether anything passes from parent to child. When not, the root's
    /// value is every element's, and the scene keeps that one value instead
    /// of one per element.
    const INHERITS: bool = true;

    /// The element's resolved value from what its parent passes down and
    /// its own style.
    fn step(&self, passed: &Self::Inherited, style: &Self::Style) -> Self::Inherited;
    /// Its layout parameters, from its own style, its content (if any) and
    /// its resolved value: borrowed from the style where it holds them
    /// (they are large, and read for every element a pass builds).
    fn params<'a>(&self, style: &'a Self::Style, content: Option<&Self::Content>, resolved: &'a Self::Inherited) -> Lent<'a>;
    /// The size of its content, wrapped at `wrap` if given, in its resolved
    /// style.
    fn measure(&self, content: &Self::Content, resolved: &Self::Inherited, wrap: Option<Lu>) -> Xy<Lu>;
    /// The width of its content's longest unbreakable run (what
    /// `Size::MinContent` reads); by default, its width wrapped at zero.
    fn min_width(&self, content: &Self::Content, resolved: &Self::Inherited) -> Lu { self.measure(content, resolved, Some(Lu::ZERO)).x }
    /// [`measure`](Self::measure) at `wrap`, and the least wider wrap at
    /// which the size is other (`None`: none), from one measurement: a
    /// text's sizes over every width then take one measurement a step
    /// instead of a search. `None` (the default): not known this way.
    fn measure_next(&self, _content: &Self::Content, _resolved: &Self::Inherited, _wrap: Lu) -> Option<(Xy<Lu>, Option<Lu>)> { None }

    /// Its content measured as a layout asks, at the widths it reads
    /// alone (no staircase made), with a key that changes when its sizes
    /// may: where the language can measure apart from the scene. `None`
    /// (the default): measured by its staircase.
    fn measurer(&self, _content: &Self::Content, _resolved: &Self::Inherited) -> Option<(craft_flat::Measurer, u64)> { None }

    /// Whether the scene lays out with craft_flat wherever it carries the
    /// tree (craft_layout where an element uses what craft_flat lacks).
    fn flat(&self) -> bool { false }

    /// The layout parameters `params` lends for `resolved`, where they are
    /// one shared record (craft_ui's are interned): craft_flat's glue then
    /// finds an element's declaration by that record's identity
    /// (`ui/OWNERSHIP.md`, O4), not by comparing parameters.
    fn shared_params(&self, resolved: &Self::Inherited) -> Option<alloc::sync::Arc<LayoutParams>> {
        let _ = resolved;
        None
    }
    /// Whether a long stack's later children that move together are left
    /// out of [`Scene::bounds`] and reported as one stretch instead
    /// ([`SceneStats::take_shifted`]): for a reader that follows them.
    fn shifts(&self) -> bool { false }
    /// Why the language keeps an element from craft_flat beyond its
    /// parameters (`params`), if it does.
    fn refused(&self, style: &Self::Style, content: Option<&Self::Content>, resolved: &Self::Inherited, params: &LayoutParams) -> Option<alloc::string::String> {
        let _ = (style, content, resolved, params);
        None
    }
    /// Whether its content wraps (one that does not is one size, whatever
    /// its room).
    fn wraps(&self, content: &Self::Content, resolved: &Self::Inherited) -> bool {
        let _ = (content, resolved);
        true
    }
}

/// An element's inputs (its links are the scene's space).
pub struct Node<G: Grammar> {
    /// What it measures, if anything.
    pub content: Option<G::Content>,
}

impl<G: Grammar> Clone for Node<G> {
    fn clone(&self) -> Self { Node { content: self.content.clone() } }
}

/// Layout parameters lent by a style, or made for it: boxed, as they are
/// large and passed along (a `Cow` of them is as large borrowing as
/// owning).
pub enum Lent<'a> {
    Borrowed(&'a LayoutParams),
    Owned(alloc::boxed::Box<LayoutParams>),
}

impl Lent<'_> {
    /// The parameters, owned.
    pub fn into_owned(self) -> LayoutParams {
        match self { Lent::Borrowed(p) => *p, Lent::Owned(p) => *p }
    }

    /// The parameters to change: owned first, if lent.
    pub fn to_mut(&mut self) -> &mut LayoutParams {
        if let Lent::Borrowed(p) = *self { *self = Lent::Owned(alloc::boxed::Box::new(*p)); }
        match self { Lent::Owned(p) => p, Lent::Borrowed(_) => unreachable!("owned above") }
    }
}

impl core::ops::Deref for Lent<'_> {
    type Target = LayoutParams;
    fn deref(&self) -> &LayoutParams { match self { Lent::Borrowed(p) => p, Lent::Owned(p) => p } }
}

impl From<LayoutParams> for Lent<'_> {
    fn from(p: LayoutParams) -> Self { Lent::Owned(alloc::boxed::Box::new(p)) }
}

/// A tree of elements, its resolved styles and its layout, in one graph.
/// Handles, and the space of its links: the values live in the `Cx`.
pub struct Scene<G: Grammar, B: Brand = Dynamic> {
    /// Each element's content.
    pub nodes: Keyed<El, Node<G>, B>,
    /// Each element's own style (apart from its node: a style edit is no
    /// structural change).
    pub styles: Keyed<El, G::Style, B>,
    /// The tree's links: each element's parent, children in order and
    /// depth, by its number (`Scene::space`).
    space: Input<Shared, B>,
    /// Stamped at each edit of the links: the rules read it, and the
    /// space's log for what changed.
    pub links: Input<u64, B>,
    /// What the root inherits (craft_ui: the window's theme and rules).
    pub root_value: Input<G::Inherited, B>,
    /// The window's size.
    pub window: Input<Xy<Lu>, B>,
    /// The device pixels per logical pixel rectangles snap to (`None`:
    /// no snapping); a change lays everything out again.
    pub scale: Input<Option<PixelScale>, B>,
    /// Each element's resolved (inherited) style.
    pub resolved: Projection<El, G::Inherited, B>,
    /// The layout rule: per element laid out, a version that moves on when
    /// its rectangle changed, what a reader of the rectangle tracks. The
    /// rectangles themselves are a column of the space's slots
    /// (`Shared::rects`), kept once: [`Self::bounds_of`] and
    /// [`Self::local_bounds_of`] read the version, then the column. Over a
    /// shared space ([`Self::shared`]) only the root's is kept, moved on
    /// when any rectangle changed: its caller reads the column and its log,
    /// and keeps its readers' edges itself.
    pub bounds: Projection<El, u32, B>,
    next: Input<u32, B>,
    _g: PhantomData<fn() -> G>,
}

impl<G: Grammar, B: Brand> Clone for Scene<G, B> {
    fn clone(&self) -> Self { *self }
}
impl<G: Grammar, B: Brand> Copy for Scene<G, B> {}

/// A scene's space, as its context holds it: the same space is the same
/// value.
#[derive(Clone)]
pub struct Shared {
    space: Rc<Space>,
    /// Each slot's rectangle from its parent's corner, as the last layout
    /// left it (`None`: not laid out): a base in a column, with the log of
    /// those that changed, and its run's shift.
    rects: Rc<Rects>,
    /// Whether the scene owns its space (else its caller links and frees
    /// slots, and the scene's edits find them linked).
    owns: bool,
}

impl PartialEq for Shared {
    fn eq(&self, other: &Self) -> bool { Rc::ptr_eq(&self.space, &other.space) && Rc::ptr_eq(&self.rects, &other.rects) && self.owns == other.owns }
}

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
    tree: SceneTree,
    /// The tree is to be built from scratch on the next run.
    fresh: bool,
    last: LayoutRun,
    runs: usize,
    scale: Option<PixelScale>,
    /// craft_flat's tree, when the grammar lays out with it.
    flat: Option<flat::Flat>,
    /// Whether `tree` was left behind while craft_flat carried the scene:
    /// it is built from scratch when next needed.
    stale: bool,
    /// The space's relink log's count this rule read up to.
    since: u64,
}

/// A look at the layout rule's state, for tests and diagnostics.
#[derive(Clone)]
pub struct SceneStats(Rc<RefCell<LayoutState>>, Rc<core::cell::Cell<usize>>);

impl SceneStats {
    /// How many times the layout rule has run.
    pub fn layout_runs(&self) -> usize { self.0.borrow().runs }
    /// What its last run did.
    pub fn last_run(&self) -> LayoutRun { self.0.borrow().last }
    #[doc(hidden)]
    pub fn flat_describe(&self, el: El) -> Option<alloc::string::String> { self.0.borrow().flat.as_ref()?.describe(el) }
    /// Whether craft_flat laid the last run out (else craft_layout did).
    pub fn flat_laid_out(&self) -> bool { self.0.borrow().flat.as_ref().is_some_and(|f| f.published) }
    /// Why craft_flat cannot carry the elements it cannot, as of the last
    /// run (empty while it carries the scene or is not asked for).
    pub fn flat_uncarried(&self) -> Vec<(El, alloc::string::String)> { self.0.borrow().flat.as_ref().map(|f| f.uncarried.iter().map(|(e, r)| (*e, r.clone())).collect()).unwrap_or_default() }
    /// How many elements the style rule's last run computed.
    pub fn styles_computed(&self) -> usize { self.1.get() }
    /// What the last layout says about `el`: overflow and its wrap line.
    pub fn layout_facts(&self, el: El) -> Option<craft_layout::LayoutFacts> { let st = self.0.borrow(); if st.stale { None } else { st.tree.facts(el) } }
    /// The grid `el` lays its children out in, as of the last layout.
    pub fn grid_geometry(&self, el: El) -> Option<craft_layout::GridGeometry> { let st = self.0.borrow(); if st.stale { None } else { st.tree.grid_geometry(el) } }
    /// The cell grid child `el` was placed in, `[column, row]`.
    pub fn grid_cell(&self, el: El) -> Option<[u32; 2]> { let st = self.0.borrow(); if st.stale { None } else { st.tree.grid_cell(el) } }
    /// The stretches of siblings the layout moved at once since the last
    /// call: each first child and how far it and every later sibling
    /// moved. [`Scene::bounds`] holds their rectangles less such moves:
    /// add [`Self::shift_of`].
    pub fn take_shifted(&self) -> Vec<(El, Xy<Lu>)> {
        self.0.borrow_mut().flat.as_mut().map(|f| f.take_shifted().into_iter().map(|(el, d)| (el, Xy::new(Lu::from_units(d[0]), Lu::from_units(d[1])))).collect()).unwrap_or_default()
    }
    /// What `el`'s rectangle in [`Scene::bounds`] lacks (its stretch's
    /// moves).
    pub fn shift_of(&self, el: El) -> Xy<Lu> {
        let st = self.0.borrow();
        let d = st.flat.as_ref().map_or([0, 0], |f| f.shift_of(el));
        Xy::new(Lu::from_units(d[0]), Lu::from_units(d[1]))
    }
    /// The layout tree as SVG, as of the last run.
    pub fn svg(&self) -> alloc::string::String { self.0.borrow_mut().tree.svg() }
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
            /// `root_value`, laid out in `window`; its links in a space of
            /// its own.
            pub fn new(cx: &mut Cx, grammar: G, style: G::Style, root_value: G::Inherited, window: Xy<Lu>) -> (Self, SceneStats) {
                let space = Rc::new(Space::new());
                space.make_at(ROOT.0);
                Self::build(cx, grammar, style, root_value, window, space, Rc::new(Rects::new()), true)
            }

            /// A scene over `space`, shared with its caller, which links,
            /// moves, detaches and frees its slots (slot `ROOT` the root's):
            /// the scene's edits ([`Self::insert_as`], [`Self::move_before`],
            /// [`Self::remove_all`]) find them as the caller left them, and
            /// take or drop the elements' inputs.
            /// Its rectangles are written to `rects`, shared with the caller
            /// too (any runs it holds let go first).
            pub fn shared(cx: &mut Cx, grammar: G, style: G::Style, root_value: G::Inherited, window: Xy<Lu>, space: Rc<Space>, rects: Rc<Rects>) -> (Self, SceneStats) {
                assert!(space.alive(ROOT.0), "the space has the root");
                rects.fold_all();
                Self::build(cx, grammar, style, root_value, window, space, rects, false)
            }

            #[allow(clippy::too_many_arguments)]
            fn build(cx: &mut Cx, grammar: G, style: G::Style, root_value: G::Inherited, window: Xy<Lu>, space: Rc<Space>, rects: Rc<Rects>, owns: bool) -> (Self, SceneStats) {
                let grammar = Rc::new(grammar);
                // Keyed by element number: a dense index, no search.
                let nodes = cx.keyed_dense::<El, Node<G>>(El::number);
                let styles = cx.keyed_dense::<El, G::Style>(El::number);
                cx.insert(nodes, ROOT, Node { content: None });
                cx.insert(styles, ROOT, style);
                let root_input = cx.input(root_value);
                let window = cx.input(window);
                let scale = cx.input(None::<PixelScale>);
                let next = cx.input(1u32);
                let links = cx.input(0u64);

                let state = Rc::new(RefCell::new(LayoutState { tree: SceneTree::new(LayoutParams::DEFAULT, None), fresh: true, last: LayoutRun::default(), runs: 0, scale: None, flat: None, stale: false, since: 0 }));
                let visited = Rc::new(core::cell::Cell::new(0));
                let resolved = {
                    let g = grammar.clone();
                    let last_root = RefCell::new(None::<G::Inherited>);
                    let since = core::cell::Cell::new(0u64);
                    let visited = visited.clone();
                    let space = space.clone();
                    cx.project_dense(El::number, move |cx: &Cx, out: &mut Draft<'_, El, G::Inherited, Local, B>| {
                        visited.set(resolve(cx, out, &*g, nodes, styles, &space, links, root_input, &last_root, &since));
                    })
                };

                let bounds = {
                    let g = grammar.clone();
                    let state = state.clone();
                    let space = space.clone();
                    let rects = rects.clone();
                    cx.project_dense(El::number, move |cx: &Cx, out: &mut Draft<'_, El, u32, Local, B>| {
                        let before = rects.column().changed().now();
                        layout(cx, out, &*g, nodes, styles, &space, &rects, links, resolved, window, scale, &mut state.borrow_mut());
                        // Each rectangle that changed: its version moves on
                        // (gone with it where it is gone).
                        if !owns {
                            if rects.column().changed().now() != before { let n = out.get(&ROOT).copied().unwrap_or(0).wrapping_add(1); out.insert(ROOT, n); }
                            return;
                        }
                        let (changed, _) = rects.column().changed().changed_since(before);
                        for s in changed {
                            let el = El(s);
                            if rects.base(s).is_some() {
                                let n = out.get(&el).copied().unwrap_or(0).wrapping_add(1);
                                out.insert(el, n);
                            } else {
                                out.remove(&el);
                            }
                        }
                    })
                };
                let space = cx.input(Shared { space, rects, owns });
                (Scene { nodes, styles, space, links, root_value: root_input, window, scale, resolved, bounds, next, _g: PhantomData }, SceneStats(state, visited))
            }

            /// The root element.
            pub fn root(&self) -> El { ROOT }

            /// The space of its links.
            pub fn space<'a>(&self, cx: &'a Cx) -> &'a Rc<Space> { &cx[self.space].space }

            /// The rectangles (each from its parent's corner), as the last
            /// layout left them: [`Self::lay_out`] first to bring them up to
            /// date. Their column's log says which changed.
            pub fn rects<'a>(&self, cx: &'a Cx) -> &'a Rc<Rects> { &cx[self.space].rects }

            /// Brings layout up to date (tracking the root's rectangle).
            pub fn lay_out(&self, cx: &Cx) { let _ = cx.get(self.bounds, &ROOT); }

            fn owns(&self, cx: &Cx) -> bool { cx[self.space].owns }

            /// `el`'s parent (`None`: the root, or detached).
            pub fn parent(&self, cx: &Cx, el: El) -> Option<El> { self.space(cx).parent(el.0).map(El) }

            /// `el`'s children, in order.
            pub fn children(&self, cx: &Cx, el: El) -> Vec<El> { self.space(cx).children(el.0).map(El).collect() }

            /// Adds an element as the last child of `parent`.
            pub fn add(&self, cx: &mut Cx, parent: El, style: G::Style, content: Option<G::Content>) -> El {
                self.insert(cx, parent, usize::MAX, style, content)
            }

            /// Adds an element as the last child of `parent` (`children`:
            /// how many it will have; kept for callers that know).
            pub fn add_expecting(&self, cx: &mut Cx, parent: El, style: G::Style, content: Option<G::Content>, children: usize) -> El {
                let _ = children;
                self.insert(cx, parent, usize::MAX, style, content)
            }

            /// Adds an element as child `index` of `parent`.
            pub fn insert(&self, cx: &mut Cx, parent: El, index: usize, style: G::Style, content: Option<G::Content>) -> El {
                let el = El(cx[self.next]);
                let before = self.space(cx).children(parent.0).nth(index).map(El);
                self.insert_as(cx, el, parent, before, style, content);
                el
            }

            /// Adds element `el`, numbered by the caller (its store's slot),
            /// under `parent` before `before` (`None`: last). Its number is
            /// not in the scene, and has not been since the scene last laid
            /// out (`El::index`). In a shared space, the caller has linked
            /// it so.
            pub fn insert_as(&self, cx: &mut Cx, el: El, parent: El, before: Option<El>, style: G::Style, content: Option<G::Content>) {
                assert!(cx.get(self.nodes, &parent).is_some(), "the parent is in the scene");
                debug_assert!(cx.get(self.nodes, &el).is_none(), "{el:?} is not in the scene");
                if cx[self.next] <= el.0 { cx[self.next] = el.0 + 1; }
                let space = self.space(cx).clone();
                if self.owns(cx) {
                    if !space.alive(el.0) { space.make_at(el.0); }
                    space.move_to(el.0, parent.0, before.map(|b| b.0));
                } else {
                    debug_assert_eq!(space.parent(el.0), Some(parent.0), "the caller linked {el:?}");
                }
                cx.transaction(|cx| {
                    cx.insert(self.nodes, el, Node { content });
                    cx.insert(self.styles, el, style);
                    cx[self.links] += 1;
                });
            }

            /// Sets `el`'s own style.
            pub fn set_style(&self, cx: &mut Cx, el: El, style: G::Style) {
                if cx.get(self.nodes, &el).is_none() || cx.get(self.styles, &el) == Some(&style) { return; }
                cx.insert(self.styles, el, style);
            }

            /// Sets `el`'s content.
            pub fn set_content(&self, cx: &mut Cx, el: El, content: Option<G::Content>) {
                if let Some(node) = cx.get(self.nodes, &el) && node.content == content { return; }
                if let Some(node) = cx.get_mut(self.nodes, &el) { node.content = content; }
            }

            /// Moves `el` to be child `index` of `parent` (not into its own
            /// subtree), counted without it.
            pub fn move_to(&self, cx: &mut Cx, el: El, parent: El, index: usize) {
                let before = self.space(cx).children(parent.0).filter(|&c| c != el.0).nth(index).map(El);
                self.move_before(cx, el, parent, before);
            }

            /// Moves `el` under `parent` before `before` (`None`: last); not
            /// into its own subtree. In a shared space, the caller has
            /// moved it so.
            pub fn move_before(&self, cx: &mut Cx, el: El, parent: El, before: Option<El>) {
                assert!(el != ROOT, "the root stays");
                if self.owns(cx) {
                    assert!(!self.is_below(cx, parent, el), "an element moves outside its own subtree");
                    self.space(cx).move_to(el.0, parent.0, before.map(|b| b.0));
                }
                cx[self.links] += 1;
            }

            /// Removes `el` and its subtree.
            pub fn remove(&self, cx: &mut Cx, el: El) { self.remove_all(cx, &[el]); }

            /// Removes each of `els` and its subtree. An element already
            /// gone (below one removed before it) is skipped. In a shared
            /// space, the caller has detached each of `els` (its subtree
            /// still below it) and frees their slots.
            pub fn remove_all(&self, cx: &mut Cx, els: &[El]) {
                if els.is_empty() { return; }
                let (space, owns) = (self.space(cx).clone(), self.owns(cx));
                let mut below: Vec<u32> = Vec::new();
                let listed: BTreeSet<u32> = els.iter().map(|e| e.0).collect();
                for &el in els {
                    assert!(el != ROOT, "the root stays");
                    if cx.get(self.nodes, &el).is_none() { continue; }
                    // Below another of `els`: goes with it.
                    if core::iter::successors(space.parent(el.0), |&p| space.parent(p)).any(|p| listed.contains(&p)) { continue; }
                    if owns { space.detach(el.0); }
                    let from = below.len();
                    below.push(el.0);
                    let mut k = from;
                    while k < below.len() { let s = below[k]; below.extend(space.children(s)); k += 1; }
                }
                cx.transaction(|cx| {
                    for &s in &below {
                        cx.remove(self.nodes, &El(s));
                        cx.remove(self.styles, &El(s));
                    }
                    cx[self.links] += 1;
                });
                if owns {
                    // Children before parents: each detached and childless.
                    for &s in below.iter().rev() { space.detach(s); space.free(s); }
                }
            }

            /// Whether `n` is `e` or lies below it.
            pub fn is_below(&self, cx: &Cx, mut n: El, e: El) -> bool {
                loop {
                    if n == e { return true; }
                    match self.space(cx).parent(n.0) { Some(p) => n = El(p), None => return false }
                }
            }

            /// `el`'s resolved style (tracking that element alone).
            pub fn style_of<'a>(&self, cx: &'a Cx, el: El) -> Option<&'a G::Inherited> {
                if !G::INHERITS && cx.get(self.nodes, &el).is_none() { return None; }
                inherited::<G>(cx, self.resolved, el)
            }

            /// `el`'s rectangle in window coordinates (tracking it and its
            /// ancestors); brings layout up to date first.
            pub fn bounds_of(&self, cx: &Cx, el: El) -> Option<XyRect> {
                let mut rect = self.local_bounds_of(cx, el)?;
                let mut at = self.parent(cx, el);
                while let Some(p) = at {
                    let corner = self.local_bounds_of(cx, p)?;
                    rect = Xy::new([rect.x[0] + corner.x[0], rect.x[1] + corner.x[0]], [rect.y[0] + corner.y[0], rect.y[1] + corner.y[0]]);
                    at = self.parent(cx, p);
                }
                Some(rect)
            }

            /// [`Self::bounds_of`] for many elements: `corners` keeps each
            /// ancestor's corner in window coordinates as it is read, so
            /// siblings read their parent's once.
            pub fn bounds_with(&self, cx: &Cx, el: El, corners: &mut BTreeMap<El, Option<(Lu, Lu)>>) -> Option<XyRect> {
                let rect = self.local_bounds_of(cx, el)?;
                let (x, y) = match self.parent(cx, el) {
                    Some(p) => self.corner_with(cx, p, corners)?,
                    None => (Lu::ZERO, Lu::ZERO),
                };
                Some(Xy::new([rect.x[0] + x, rect.x[1] + x], [rect.y[0] + y, rect.y[1] + y]))
            }

            fn corner_with(&self, cx: &Cx, el: El, corners: &mut BTreeMap<El, Option<(Lu, Lu)>>) -> Option<(Lu, Lu)> {
                if let Some(&corner) = corners.get(&el) { return corner; }
                let corner = self.bounds_with(cx, el, corners).map(|r| (r.x[0], r.y[0]));
                corners.insert(el, corner);
                corner
            }

            /// `el`'s rectangle from its parent's corner (the root's in
            /// window coordinates), as `bounds` keeps it: a subtree that
            /// moves keeps its own (tracking that element alone).
            pub fn local_bounds_of(&self, cx: &Cx, el: El) -> Option<XyRect> {
                if self.owns(cx) { cx.get(self.bounds, &el)?; } else { self.lay_out(cx); }
                self.rects(cx).get(el.0)
            }

            /// The elements in tree order (preorder), from the inputs.
            pub fn preorder(&self, cx: &Cx) -> Vec<El> {
                let space = self.space(cx);
                let mut out = Vec::new();
                let mut stack = alloc::vec![ROOT.0];
                while let Some(el) = stack.pop() {
                    out.push(El(el));
                    stack.extend(space.children_rev(el));
                }
                out
            }
        }

        /// `el`'s resolved value: its own, or the root's when nothing is
        /// inherited.
        fn inherited<'a, G: Grammar>(cx: &'a Cx, resolved: Projection<El, G::Inherited, B>, el: El) -> Option<&'a G::Inherited> {
            cx.get(resolved, if G::INHERITS { &el } else { &ROOT })
        }

        /// The inherited style's rule: `value(n) = step(value(parent), style(n))`,
        /// redone from the elements changed since its last run, down to where
        /// values stop changing.
        fn resolve<G: Grammar>(
            cx: &Cx, out: &mut Draft<'_, El, G::Inherited, Local, B>, g: &G, nodes: Keyed<El, Node<G>, B>, styles: Keyed<El, G::Style, B>, space: &Space, links: Input<u64, B>, root_value: Input<G::Inherited, B>,
            last_root: &RefCell<Option<G::Inherited>>, since: &core::cell::Cell<u64>,
        ) -> usize {
            let root_now = cx[root_value].clone();
            if !G::INHERITS {
                // One value, the root's, read for every element.
                let Some(style) = cx.get(styles, &ROOT) else { return 0 };
                let value = g.step(&root_now, style);
                if out.get(&ROOT) != Some(&value) { out.insert(ROOT, value); }
                return 1;
            }
            // Elements relinked since the last run (each with the parent it
            // left or joined), from the space's log; the stamp tracked.
            let _ = cx[links];
            let (relinked, now) = space.relinked().changed_since_as(0, since.replace(0));
            since.set(now);
            let changed = match (out.changed(cx, nodes), out.changed(cx, styles)) {
                (Some(mut a), Some(b)) => { a.extend(b); a.extend(relinked.into_iter().map(El)); Some(a) }
                _ => None,
            };
            let mut last = last_root.borrow_mut();
            let full = changed.is_none() || last.as_ref() != Some(&root_now);
            *last = Some(root_now.clone());
            cx.untrack(|cx| {
                let mut queue = BTreeSet::new();
                if full {
                    queue.insert((0u32, ROOT));
                } else {
                    for el in changed.unwrap() {
                        if cx.get(nodes, &el).is_some() { queue.insert((space.depth(el.0), el)); } else { out.remove(&el); }
                    }
                }
                let mut seen = full.then(BTreeSet::new);
                let mut visited = 0;
                // A level at a time (parents settled before their children):
                // its values computed together, on the pool when many.
                let mut level: Vec<El> = Vec::new();
                while let Some(&(d, _)) = queue.first() {
                    level.clear();
                    while let Some(&(e, el)) = queue.first() && e == d { queue.pop_first(); level.push(el); }
                    let mut gone = Vec::new();
                    let mut work: Vec<(El, &G::Style, &G::Inherited, Option<&G::Inherited>)> = Vec::with_capacity(level.len());
                    for &el in &level {
                        let (Some(node), Some(style)) = (cx.get(nodes, &el), cx.get(styles, &el)) else { gone.push(el); continue };
                        let _ = node;
                        let passed = match space.parent(el.0) {
                            None => &root_now,
                            Some(p) => match out.get(&El(p)) { Some(v) => v, None => continue },
                        };
                        work.push((el, style, passed, out.get(&el)));
                    }
                    visited += work.len();
                    // The new value of each, `None` where it is the same.
                    let values: Vec<Option<G::Inherited>> = crate::par_map(&work, |&(_, style, passed, old)| {
                        let value = g.step(passed, style);
                        (old != Some(&value)).then_some(value)
                    });
                    let els: Vec<El> = work.iter().map(|w| w.0).collect();
                    drop(work);
                    for el in gone { out.remove(&el); }
                    for (el, value) in els.into_iter().zip(values) {
                        let changed = value.is_some();
                        if let Some(value) = value { out.insert(el, value); }
                        if let Some(seen) = &mut seen { seen.insert(el); }
                        if changed || full {
                            for c in space.children(el.0) { queue.insert((d + 1, El(c))); }
                        }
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

        /// The scene as the craft_flat engine reads it.
        struct SceneView<'a, G: Grammar> {
            cx: &'a Cx, g: &'a G, nodes: Keyed<El, Node<G>, B>, styles: Keyed<El, G::Style, B>, space: &'a Space, resolved: Projection<El, G::Inherited, B>,
        }

        impl<G: Grammar> flat::View for SceneView<'_, G> {
            fn live(&self, el: El) -> bool { self.cx.get(self.nodes, &el).is_some() }
            fn params(&self, el: El) -> Option<Lent<'_>> {
                let node = self.cx.get(self.nodes, &el)?;
                Some(self.g.params(self.cx.get(self.styles, &el)?, node.content.as_ref(), inherited::<G>(self.cx, self.resolved, el)?))
            }
            fn parent(&self, el: El) -> Option<El> { self.space.parent(el.0).map(El) }
            fn first_child(&self, el: El) -> Option<El> { self.space.first_child(el.0).map(El) }
            fn next_sibling(&self, el: El) -> Option<El> { self.space.next_sibling(el.0).map(El) }
            fn prev_sibling(&self, el: El) -> Option<El> { self.space.prev_sibling(el.0).map(El) }
            fn depth(&self, el: El) -> u32 { self.space.depth(el.0) }
            fn has_content(&self, el: El) -> bool { self.cx.get(self.nodes, &el).is_some_and(|n| n.content.is_some()) }
            fn measure(&self, el: El, wrap: Option<Lu>) -> Xy<Lu> {
                self.cx.get(self.nodes, &el).and_then(|node| Some(self.g.measure(node.content.as_ref()?, inherited::<G>(self.cx, self.resolved, el)?, wrap))).unwrap_or(Xy::new(Lu::ZERO, Lu::ZERO))
            }
            fn measurer(&self, el: El) -> Option<(craft_flat::Measurer, u64)> {
                let node = self.cx.get(self.nodes, &el)?;
                self.g.measurer(node.content.as_ref()?, inherited::<G>(self.cx, self.resolved, el)?)
            }
            fn measure_next(&self, el: El, wrap: Lu) -> Option<(Xy<Lu>, Option<Lu>)> {
                let node = self.cx.get(self.nodes, &el)?;
                self.g.measure_next(node.content.as_ref()?, inherited::<G>(self.cx, self.resolved, el)?, wrap)
            }
            fn wraps(&self, el: El) -> bool {
                self.cx.get(self.nodes, &el).and_then(|node| Some(self.g.wraps(node.content.as_ref()?, inherited::<G>(self.cx, self.resolved, el)?))).unwrap_or(true)
            }
            fn facts(&self, el: El) -> flat::Facts<'_> {
                let children = flat::View::children(self, el).take(2).count();
                let parent = flat::View::parent(self, el);
                let (Some(node), Some(style), Some(resolved)) = (self.cx.get(self.nodes, &el), self.cx.get(self.styles, &el), inherited::<G>(self.cx, self.resolved, el)) else {
                    return flat::Facts { shared: None, params: None, refused: None, parent_free: false, measurer: None, parent, children, content: false, wraps: true };
                };
                let content = node.content.as_ref();
                let params = self.g.params(style, content, resolved);
                let text = params.measure.text != craft_layout::TextContent::None;
                flat::Facts {
                    shared: self.g.shared_params(resolved),
                    refused: self.g.refused(style, content, resolved, &params),
                    parent_free: false,
                    measurer: if text { content.and_then(|c| self.g.measurer(c, resolved)) } else { None },
                    params: Some(params),
                    parent,
                    children,
                    content: content.is_some(),
                    wraps: content.is_none_or(|c| self.g.wraps(c, resolved)),
                }
            }
            fn refused(&self, el: El, params: &LayoutParams) -> Option<alloc::string::String> {
                let node = self.cx.get(self.nodes, &el)?;
                self.g.refused(self.cx.get(self.styles, &el)?, node.content.as_ref(), inherited::<G>(self.cx, self.resolved, el)?, params)
            }
        }

        /// The layout rule: the edits since its last run applied to the tree
        /// it keeps (reported to the solver as they are applied), an
        /// incremental solve, and the rectangles that moved published.
        #[allow(clippy::too_many_arguments)]
        fn layout<G: Grammar>(
            cx: &Cx, out: &mut Draft<'_, El, u32, Local, B>, g: &G, nodes: Keyed<El, Node<G>, B>, styles: Keyed<El, G::Style, B>, space: &Space, rects: &Rc<Rects>, links: Input<u64, B>, resolved: Projection<El, G::Inherited, B>,
            window: Input<Xy<Lu>, B>, scale: Input<Option<PixelScale>, B>, st: &mut LayoutState,
        ) {
            let window = cx[window];
            let scale = cx[scale];
            let rescaled = st.scale != scale;
            st.scale = scale;
            let changed_nodes = out.changed(cx, nodes);
            // Styles as layout reads them: an element's own and its
            // resolved value (craft_flat's tree cuts off an edit that
            // changes nothing it declares).
            let changed_styles = match (out.changed(cx, resolved), out.changed(cx, styles)) {
                (Some(mut a), Some(b)) => { a.extend(b); Some(a) }
                _ => None,
            };
            // Elements relinked (and the parents they left or joined), from
            // the space's log; the stamp tracked. (`None`: from scratch, as
            // on the first run.)
            let _ = cx[links];
            let (relinked, now) = space.relinked().changed_since_as(1, st.since);
            let changed_lists = (st.since != 0).then(|| relinked.into_iter().map(El).collect::<Vec<El>>());
            st.since = now;
            // What craft_flat's tree takes in: every element changed.
            let touched: Option<Vec<El>> = match (&changed_nodes, &changed_styles, &changed_lists) {
                (Some(a), Some(b), Some(c)) => Some(a.iter().chain(b).chain(c).copied().collect()),
                _ => None,
            };
            st.runs += 1;
            let mut run = LayoutRun::default();
            cx.untrack(|cx| {
                let params_of = |el: El| -> Option<LayoutParams> {
                    let node = cx.get(nodes, &el)?;
                    Some(g.params(cx.get(styles, &el)?, node.content.as_ref(), inherited::<G>(cx, resolved, el)?).into_owned())
                };
                // Without inheritance a changed value is the root's, so
                // every element's.
                let shared = !G::INHERITS && changed_styles.as_ref().is_some_and(|c| !c.is_empty());
                let first = shared || rescaled || st.fresh || changed_nodes.is_none() || changed_styles.is_none() || changed_lists.is_none();
                if first {
                    // From scratch: every rectangle published again (in
                    // place); those of elements gone, cleared.
                    for s in 0..space.len() as u32 {
                        if rects.base(s).is_some() && (!space.alive(s) || cx.get(nodes, &El(s)).is_none()) { rects.put(s, None, Shift::default()); }
                    }
                } else if let Some(changed_nodes) = &changed_nodes {
                    // A removed element's rectangle goes with it (each of a
                    // removed subtree's elements is a changed node).
                    for el in changed_nodes { if cx.get(nodes, el).is_none() { rects.put(el.0, None, Shift::default()); } }
                }
                // craft_flat, where the grammar asks for it and it carries
                // the tree: its rectangles, every one (a run of the adapter
                // before it may have left others). craft_layout's tree is
                // then left behind, built again when next needed.
                if g.flat() {
                    let view = SceneView { cx, g, nodes, styles, space, resolved };
                    let built = match (&mut st.flat, touched) {
                        (Some(f), Some(touched)) if !first => f.apply(&view, touched, changed_lists.as_deref().unwrap_or(&[])),
                        _ => false,
                    };
                    if !built { rects.fold_all(); st.flat = Some(flat::Flat::build(&view, ROOT, rects.clone())); }
                    let f = st.flat.as_mut().expect("built");
                    if f.uncarried.is_empty() {
                        // Every rectangle when the adapter's run published last.
                        let all = !f.published;
                        run.published += f.solve(window, scale.map(|s| s.get().units()), all, g.shifts());
                        f.published = true;
                        st.fresh = false;
                        st.stale = true;
                        st.last = run;
                        return;
                    }
                } else {
                    st.flat = None;
                }
                // Elements whose shown state may have changed (a `disabled`
                // edit): their subtrees' entries are looked at again.
                let mut rehide: Vec<El> = Vec::new();
                // Parents whose children changed: each child is published
                // again from its (new) parent's corner.
                let mut relinked: Vec<El> = Vec::new();
                if first || st.stale {
                    // From scratch: a fresh tree, built down from the root.
                    st.tree = SceneTree::new(params_of(ROOT).unwrap_or(LayoutParams::DEFAULT), scale);
                    st.fresh = false;
                    // Behind craft_flat's runs, every rectangle is
                    // published again below (`after_flat`), else here.
                    if st.stale && st.flat.as_ref().is_none_or(|f| !f.published) { rehide.push(ROOT); }
                    st.stale = false;
                    for (i, c) in space.children(ROOT.0).enumerate() { build(cx, g, nodes, styles, space, resolved, st, El(c), ROOT, At::Index(i), &mut run); }
                } else {
                    let (changed_nodes, changed_styles, changed_lists) = (changed_nodes.unwrap(), changed_styles.unwrap(), changed_lists.unwrap());
                    // Removals first: a removed element's subtree goes with it.
                    for el in &changed_nodes {
                        if cx.get(nodes, el).is_some() || !st.tree.live(*el) { continue; }
                        for gone in st.tree.remove(*el) { rects.put(gone.0, None, Shift::default()); }
                    }
                    // Child lists, from the top down: new elements attach
                    // (with their subtrees), moved ones go to their place.
                    let mut lists: Vec<(u32, El)> = changed_lists.iter().filter(|p| cx.get(nodes, p).is_some()).map(|p| (space.depth(p.0), *p)).collect();
                    lists.sort_unstable();
                    lists.dedup();
                    for (_, p) in lists {
                        if !st.tree.live(p) { continue; }
                        relinked.push(p);
                        // The fewest edits: the children standing in order
                        // stay; the rest (new, from elsewhere or out of
                        // place) go before their successor, the last first.
                        // (A build may take live elements from this list
                        // into its subtree: places name a sibling, not an
                        // index.)
                        let want: Vec<El> = space.children(p.0).map(El).collect();
                        let have = st.tree.children_of(p);
                        if have == want { continue; }
                        let mut reordered = false;
                        for (c, before) in crate::reorder(&have, &want) {
                            if st.tree.live(c) { st.tree.place(c, p, At::Before(before)); reordered = true; } else { build(cx, g, nodes, styles, space, resolved, st, c, p, At::Before(before), &mut run); }
                        }
                        if reordered { run.reordered += 1; }
                    }
                    // Parameters and content of what is left.
                    let mut touched = BTreeSet::new();
                    for el in changed_nodes.iter().chain(&changed_styles) {
                        if st.tree.live(*el) { touched.insert(*el); }
                    }
                    for el in touched {
                        let Some(params) = params_of(el) else { continue };
                        let before = st.tree.node_layout_params(el).node.disabled;
                        st.tree.set_params(el, params);
                        if before != params.node.disabled { rehide.push(el); }
                        if cx.get(nodes, &el).is_some_and(|n| n.content.is_some()) { st.tree.content_changed(el); }
                        run.updated += 1;
                    }
                }
                let after_flat = st.flat.as_mut().is_some_and(|f| core::mem::replace(&mut f.published, false));
                st.tree.solve(window, &mut |el, wrap| {
                    let measured = cx.get(nodes, &el).and_then(|node| Some(g.measure(node.content.as_ref()?, inherited::<G>(cx, resolved, el)?, wrap)));
                    measured.unwrap_or(Xy::new(Lu::ZERO, Lu::ZERO))
                }, &mut |el| {
                    cx.get(nodes, &el).and_then(|node| Some(g.min_width(node.content.as_ref()?, inherited::<G>(cx, resolved, el)?))).unwrap_or(Lu::ZERO)
                });
                // From its parent's corner, as `bounds` keeps rectangles.
                let publish = |tree: &SceneTree, el: El, _out: &mut (), run: &mut LayoutRun| match tree.rect(el) {
                    Some(rect) => {
                        let corner = space.parent(el.0).and_then(|p| tree.rect(El(p))).map_or([Lu::ZERO, Lu::ZERO], |r| [r.x[0], r.y[0]]);
                        let local = Xy::new([rect.x[0] - corner[0], rect.x[1] - corner[0]], [rect.y[0] - corner[1], rect.y[1] - corner[1]]);
                        // (Less its run's shift, where craft_flat left runs.)
                        let shift = rects.shift_of(el.0);
                        if rects.put(el.0, Some(shifted(local, Shift::default() - shift)), shift) { run.published += 1; }
                    }
                    None => { rects.put(el.0, None, Shift::default()); }
                };
                // A moved element's children are placed from its corner.
                for el in st.tree.take_moved() {
                    publish(&st.tree, el, &mut (), &mut run);
                    for c in st.tree.children_of(el) { publish(&st.tree, c, &mut (), &mut run); }
                }
                for p in relinked {
                    for c in st.tree.children_of(p) { publish(&st.tree, c, &mut (), &mut run); }
                }
                // After craft_flat's runs: every rectangle, the adapter's.
                if after_flat { rehide.push(ROOT); }
                for top in rehide {
                    let mut stack = alloc::vec![top];
                    while let Some(el) = stack.pop() {
                        publish(&st.tree, el, &mut (), &mut run);
                        stack.extend(st.tree.children_of(el));
                    }
                }
            });
            st.last = run;
        }

        /// Adds `el` and its subtree as child `index` of `parent`, in the
        /// listed order.
        #[allow(clippy::too_many_arguments)]
        fn build<G: Grammar>(
            cx: &Cx, g: &G, nodes: Keyed<El, Node<G>, B>, styles: Keyed<El, G::Style, B>, space: &Space, resolved: Projection<El, G::Inherited, B>, st: &mut LayoutState, el: El, parent: El, at: At,
            run: &mut LayoutRun,
        ) {
            let mut stack = alloc::vec![(el, parent, at)];
            while let Some((el, parent, at)) = stack.pop() {
                let (Some(node), Some(style), Some(value)) = (cx.get(nodes, &el), cx.get(styles, &el), inherited::<G>(cx, resolved, el)) else { continue };
                let params = g.params(style, node.content.as_ref(), value).into_owned();
                if st.tree.live(el) {
                    st.tree.set_params(el, params);
                    st.tree.place(el, parent, at);
                } else {
                    st.tree.attach(el, parent, at, params);
                }
                run.added += 1;
                let kids: Vec<u32> = space.children(el.0).collect();
                for (i, &c) in kids.iter().enumerate().rev() { stack.push((El(c), el, At::Index(i))); }
            }
        }

    }
    };
}

scene_for!(dynamic, Dynamic);
scene_for!(static_root, StaticRoot);

/// The moves that make the list `have` read `want` (the same elements,
/// `have` perhaps with others the moves leave be): each moved element and
/// the one it goes before (`None`: last), applied in turn. The longest run
/// of `want` already in order in `have` stays; the rest go before their
/// successor, the last first, so one element out of place is one move.
pub fn reorder<T: Copy + Ord>(have: &[T], want: &[T]) -> Vec<(T, Option<T>)> {
    let at: alloc::collections::BTreeMap<T, usize> = have.iter().enumerate().map(|(i, &c)| (c, i)).collect();
    let pos: Vec<Option<usize>> = want.iter().map(|c| at.get(c).copied()).collect();
    // The longest increasing run of positions (patience sorting): `tails[k]`
    // the index in `want` ending the best run of length k + 1.
    let mut tails: Vec<usize> = Vec::new();
    let mut back: Vec<Option<usize>> = alloc::vec![None; want.len()];
    for (i, p) in pos.iter().enumerate() {
        let Some(p) = *p else { continue };
        let k = tails.partition_point(|&t| pos[t].unwrap() < p);
        back[i] = k.checked_sub(1).map(|k| tails[k]);
        if k == tails.len() { tails.push(i) } else { tails[k] = i }
    }
    let mut keep = alloc::vec![false; want.len()];
    let mut at = tails.last().copied();
    while let Some(i) = at { keep[i] = true; at = back[i]; }
    let mut moves = Vec::new();
    for i in (0..want.len()).rev() {
        if !keep[i] { moves.push((want[i], want.get(i + 1).copied())); }
    }
    moves
}


#[cfg(test)]
mod tests {
    use super::reorder;
    use alloc::vec::Vec;

    /// The moves applied as `Scene::move_to` does: out, then in at the
    /// index of the element it goes before (counted without it).
    fn applied(have: &[u32], moves: &[(u32, Option<u32>)]) -> Vec<u32> {
        let mut list = have.to_vec();
        for &(c, before) in moves {
            list.retain(|&x| x != c);
            let at = before.and_then(|b| list.iter().position(|&x| x == b)).unwrap_or(list.len());
            list.insert(at, c);
        }
        list
    }

    #[test]
    fn reorder_reaches_the_order_with_few_moves() {
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = |n: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed % n as u64) as usize };
        for case in 0..2000 {
            let n = 1 + case % 12;
            let mut want: Vec<u32> = (0..n as u32).collect();
            for i in (1..n).rev() { want.swap(i, next(i + 1)); }
            let mut have = want.clone();
            match case % 3 {
                // One element out of place: one move.
                0 => { let from = next(n); let c = have.remove(from); have.insert(next(n), c); }
                1 => for i in (1..n).rev() { have.swap(i, next(i + 1)) },
                // Others in the list the moves leave be.
                _ => { for i in (1..n).rev() { have.swap(i, next(i + 1)) } have.insert(next(n + 1), 100); have.insert(next(n + 2), 101); }
            }
            let moves = reorder(&have, &want);
            let got: Vec<u32> = applied(&have, &moves).into_iter().filter(|&x| x < 100).collect();
            assert_eq!(got, want, "have {have:?} moves {moves:?}");
            if case % 3 == 0 { assert!(moves.len() <= 1, "one out of place took {moves:?}"); }
        }
    }
}
