//! craft_ui's style resolution and layout as stages over an element space
//! (`ui/docs/design/OWNERSHIP.md`, §3 and O3): the elements' links are a
//! [`craft_space::Space`], their own styles, contents and resolved styles
//! columns by slot, their rectangles a column too ([`Rects`]), and each
//! stage reads the slots its sources changed and writes its own column.
//!
//! - **Inputs** are columns written by the scene's owner between runs: an
//!   element's own style ([`Scene::set_style`]) and its content
//!   ([`Scene::set_content`]); each write lists the slot for the stages
//!   once. The links (parent, children in order, depth) are the space's,
//!   which may be shared with the caller; its log says which elements were
//!   relinked.
//! - **Resolve** keeps the inherited style: `value(n) = step(value(parent(n)),
//!   style(n))`, the equation of `ui/src/style/attribute.rs`. It takes the
//!   elements changed since its last run and walks down from them in depth
//!   order, a level at a time, going below an element only when its value
//!   changed; the slots whose value changed are listed for layout and for
//!   the owner ([`Scene::take_resolved_changes`]).
//! - **Layout** keeps craft_flat's tree (craft_layout's, `adapter.rs`, where
//!   an element uses what craft_flat lacks), applies the elements, styles
//!   and child lists changed since its last run, solves incrementally and
//!   writes the rectangles that moved ([`Rects`]), each from its parent's
//!   corner. Reading a rectangle ([`Scene::bounds_of`]) brings both stages
//!   up to date first, on demand.
//!
//! The style language is the caller's ([`Grammar`]): craft_ui instantiates
//! it with its `StyleRefinement`, `ResolvedText` and layout rules; the
//! tests use a small one. Measuring text reads the inherited style, so a
//! font-size change on a container remeasures exactly the text below it
//! whose resolved style changed.
//!
//! Every derived value here is a function of the inputs: a scene edited
//! step by step equals the scene built from scratch from the same inputs
//! (`tests/scene.rs`, `incremental_equals_from_scratch`).

#![no_std]
extern crate alloc;
#[cfg(feature = "parallel")]
extern crate std;

use alloc::collections::BTreeSet;
use alloc::rc::Rc;
use alloc::sync::Arc;
use alloc::vec::Vec;

use craft_layout::{LayoutParams, Lu, PixelScale, TreeAdapter, Xy, XyRect};
pub use craft_space::{Column, Space};

mod adapter;
mod flat;
mod rects;
#[doc(hidden)]
pub mod stages;
pub use rects::{Rects, Shift, shifted};
use adapter::{At, SceneTree};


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

/// `par_map` for craft_ui's pointwise work (shaping texts).
#[doc(hidden)]
pub fn __par_map<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> { par_map(items, f) }

/// How many threads pointwise work splits over (`set_threads`, `0` read
/// as one per core).
#[doc(hidden)]
pub fn __threads() -> usize {
    #[cfg(all(feature = "parallel", not(target_arch = "wasm32")))]
    return match THREADS.load(core::sync::atomic::Ordering::Relaxed) {
        0 => std::thread::available_parallelism().map_or(1, |n| n.get()),
        n => n,
    };
    #[cfg(not(all(feature = "parallel", not(target_arch = "wasm32"))))]
    1
}

/// The pool thread this runs on (`0..__threads()`), if on one.
#[doc(hidden)]
pub fn __worker() -> Option<usize> {
    #[cfg(all(feature = "parallel", not(target_arch = "wasm32")))]
    return craft_planes::Pool::worker();
    #[cfg(not(all(feature = "parallel", not(target_arch = "wasm32"))))]
    None
}

/// `f` of each of `items` over the pool, a run taking at least `least`
/// of them (items already batched: `least` 1).
#[doc(hidden)]
#[allow(unused_variables)]
pub fn __par_map_by<T: Sync, R: Send>(items: &[T], least: usize, f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    #[cfg(all(feature = "parallel", not(target_arch = "wasm32")))]
    {
        let n = match THREADS.load(core::sync::atomic::Ordering::Relaxed) {
            0 => std::thread::available_parallelism().map_or(1, |n| n.get()),
            n => n,
        };
        if n > 1 && items.len() >= 2 { return craft_planes::Pool::of(n).map(items, least, f); }
    }
    items.iter().map(f).collect()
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
    if n < 2 { return None; }
    let least = LEAST.load(core::sync::atomic::Ordering::Relaxed);
    // `CRAFT_FLAT_OWNED=1` (prototype): threads that stay, each run on the
    // same thread every time (`craft_flat::Owned`), made once per count.
    static OWNED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *OWNED.get_or_init(|| std::env::var("CRAFT_FLAT_OWNED").is_ok_and(|v| v == "1")) {
        static SPLITS: std::sync::Mutex<alloc::vec::Vec<(usize, alloc::sync::Arc<craft_flat::Owned>)>> = std::sync::Mutex::new(alloc::vec::Vec::new());
        let mut splits = SPLITS.lock().unwrap_or_else(|e| e.into_inner());
        let owned = match splits.iter().find(|(t, _)| *t == n) {
            Some((_, owned)) => owned.clone(),
            None => {
                let owned = alloc::sync::Arc::new(craft_flat::Owned::new(n));
                splits.push((n, owned.clone()));
                owned
            }
        };
        return Some((owned as alloc::sync::Arc<dyn craft_flat::Split>, least));
    }
    Some((alloc::sync::Arc::new(OnPool(craft_planes::Pool::of(n))) as alloc::sync::Arc<dyn craft_flat::Split>, least))
}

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
    /// (`ui/docs/design/OWNERSHIP.md`, O4), not by comparing parameters.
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
/// Slots listed once each for a stage (a list, and a mark by slot).
#[derive(Default)]
struct Listed {
    list: Vec<u32>,
    marked: Vec<bool>,
}

impl Listed {
    fn push(&mut self, s: u32) {
        let i = s as usize;
        if self.marked.len() <= i { self.marked.resize(i + 1, false); }
        if !self.marked[i] { self.marked[i] = true; self.list.push(s); }
    }
    fn is_empty(&self) -> bool { self.list.is_empty() }
    fn take(&mut self) -> Vec<u32> {
        for &s in &self.list { self.marked[s as usize] = false; }
        core::mem::take(&mut self.list)
    }
}

/// A value by slot (`None`: not one of the scene's elements).
struct Col<T>(craft_space::Paged<Option<T>>);

impl<T> Default for Col<T> {
    fn default() -> Self { Col(craft_space::Paged::new()) }
}

impl<T> Col<T> {
    #[inline]
    fn get(&self, s: u32) -> Option<&T> { self.0.get(s as usize)?.as_ref() }
    fn set(&mut self, s: u32, v: Option<T>) {
        let i = s as usize;
        if self.0.len() <= i { if v.is_none() { return; } self.0.resize_with(i + 1, || None); }
        self.0[i] = v;
    }
    fn get_mut(&mut self, s: u32) -> Option<&mut T> { self.0.get_mut(s as usize)?.as_mut() }
    fn take(&mut self, s: u32) -> Option<T> { self.0.get_mut(s as usize)?.take() }
}

/// A tree of elements, its resolved styles and its layout: columns of a
/// space (see the crate).
pub struct Scene<G: Grammar> {
    g: G,
    space: Arc<Space>,
    /// Each slot's rectangle from its parent's corner (a base and its
    /// run's shift), as the last layout left it.
    rects: Rc<Rects>,
    /// Whether the scene owns its space (else its caller links and frees
    /// slots, and the scene's edits find them linked).
    owns: bool,
    /// Each element's own style: the column that says which slots are
    /// elements.
    styles: Col<G::Style>,
    /// Each element's content, where it has one.
    contents: Col<G::Content>,
    /// Each element's resolved style (the root's alone when nothing is
    /// inherited).
    resolved: Col<G::Inherited>,
    /// What the root inherits (craft_ui: the window's theme and rules).
    root_value: G::Inherited,
    /// The window's size.
    window: Xy<Lu>,
    /// The device pixels per logical pixel rectangles snap to (`None`: no
    /// snapping); a change lays everything out again.
    scale: Option<PixelScale>,
    /// Elements whose own style changed (or came, or went), for resolve.
    restyled: Listed,
    /// The root value changed: resolve runs over the whole tree.
    rerooted: bool,
    /// The space's relink log's count resolve read up to.
    resolve_since: u64,
    /// For layout: elements added, removed or whose content changed; and
    /// those whose own or resolved style changed.
    nodes_changed: Listed,
    /// Elements moved (`move_before`) since the last layout: what craft_flat,
    /// reading the space's links, is told moved among its siblings.
    moved: Listed,
    styles_changed: Listed,
    /// Slots whose resolved style changed, for the owner.
    resolved_out: Listed,
    /// Something layout reads changed since it ran.
    stale: bool,
    /// The next number `add` gives.
    next: u32,
    layout: LayoutState,
    /// How many elements the style stage's last run computed.
    computed: usize,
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
    /// Nodes craft_flat's walks visited placing them (a removal or a
    /// shift of a long list's rows visits a few, wherever it is).
    pub visited: usize,
}

/// The layout stage's state: the trees it keeps.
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
    /// The space's relink log's count this stage read up to.
    since: u64,
}

impl<G: Grammar> Scene<G> {
    /// A scene of one element, the root, styled `style`, inheriting
    /// `root_value`, laid out in `window`; its links in a space of its own.
    pub fn new(grammar: G, style: G::Style, root_value: G::Inherited, window: Xy<Lu>) -> Self {
        let space = Arc::new(Space::new());
        space.make_at(ROOT.0);
        Self::build(grammar, style, root_value, window, space, Rc::new(Rects::new()), true)
    }

    /// A scene over `space`, shared with its caller, which links, moves,
    /// detaches and frees its slots (slot `ROOT` the root's): the scene's
    /// edits ([`Self::insert_as`], [`Self::move_before`],
    /// [`Self::remove_all`]) find them as the caller left them, and take or
    /// drop the elements' columns. Its rectangles are written to `rects`,
    /// shared with the caller too (any runs it holds let go first).
    pub fn shared(grammar: G, style: G::Style, root_value: G::Inherited, window: Xy<Lu>, space: Arc<Space>, rects: Rc<Rects>) -> Self {
        assert!(space.alive(ROOT.0), "the space has the root");
        rects.fold_all();
        Self::build(grammar, style, root_value, window, space, rects, false)
    }

    fn build(grammar: G, style: G::Style, root_value: G::Inherited, window: Xy<Lu>, space: Arc<Space>, rects: Rc<Rects>, owns: bool) -> Self {
        let mut scene = Scene {
            g: grammar, space, rects, owns, styles: Col::default(), contents: Col::default(), resolved: Col::default(), root_value, window, scale: None,
            restyled: Listed::default(), rerooted: true, resolve_since: 0, nodes_changed: Listed::default(), moved: Listed::default(), styles_changed: Listed::default(), resolved_out: Listed::default(),
            stale: true, next: 1,
            layout: LayoutState { tree: SceneTree::new(LayoutParams::DEFAULT, None), fresh: true, last: LayoutRun::default(), runs: 0, scale: None, flat: None, stale: false, since: 0 },
            computed: 0,
        };
        scene.styles.set(ROOT.0, Some(style));
        scene.restyled.push(ROOT.0);
        scene.nodes_changed.push(ROOT.0);
        scene
    }

    /// The root element.
    pub fn root(&self) -> El { ROOT }

    /// The space of its links.
    pub fn space(&self) -> &Arc<Space> { &self.space }

    /// The rectangles (each from its parent's corner), as the last layout
    /// left them: [`Self::lay_out`] first to bring them up to date.
    pub fn rects(&self) -> &Rc<Rects> { &self.rects }

    /// The grammar.
    pub fn grammar(&self) -> &G { &self.g }

    /// Whether `el` is one of its elements.
    pub fn has(&self, el: El) -> bool { self.styles.get(el.0).is_some() }

    /// Its elements, by number.
    pub fn elements(&self) -> impl Iterator<Item = El> + '_ {
        self.styles.0.iter().enumerate().filter(|(_, s)| s.is_some()).map(|(i, _)| El(i as u32))
    }

    /// How many elements it has.
    pub fn len(&self) -> usize { self.styles.0.iter().filter(|s| s.is_some()).count() }

    /// Whether it has no element (it always has its root).
    pub fn is_empty(&self) -> bool { self.len() == 0 }

    /// `el`'s own style.
    pub fn style(&self, el: El) -> Option<&G::Style> { self.styles.get(el.0) }

    /// `el`'s content.
    pub fn content(&self, el: El) -> Option<&G::Content> { self.contents.get(el.0) }

    /// What the root inherits.
    pub fn root_value(&self) -> &G::Inherited { &self.root_value }

    /// The window's size.
    pub fn window(&self) -> Xy<Lu> { self.window }

    /// Sets what the root inherits.
    pub fn set_root_value(&mut self, value: G::Inherited) {
        if self.root_value == value { return; }
        self.root_value = value;
        self.rerooted = true;
        self.stale = true;
    }

    /// Sets the window's size.
    pub fn set_window(&mut self, window: Xy<Lu>) {
        if self.window == window { return; }
        self.window = window;
        self.stale = true;
    }

    /// The device pixels per logical pixel rectangles snap to.
    pub fn scale(&self) -> Option<PixelScale> { self.scale }

    /// Sets the device pixels per logical pixel rectangles snap to.
    pub fn set_scale(&mut self, scale: Option<PixelScale>) {
        if self.scale == scale { return; }
        self.scale = scale;
        self.stale = true;
    }

    /// `el`'s parent (`None`: the root, or detached).
    pub fn parent(&self, el: El) -> Option<El> { self.space.parent(el.0).map(El) }

    /// `el`'s children, in order.
    pub fn children(&self, el: El) -> Vec<El> { self.space.children(el.0).map(El).collect() }

    /// Adds an element as the last child of `parent`.
    pub fn add(&mut self, parent: El, style: G::Style, content: Option<G::Content>) -> El {
        self.insert(parent, usize::MAX, style, content)
    }

    /// Adds an element as child `index` of `parent`.
    pub fn insert(&mut self, parent: El, index: usize, style: G::Style, content: Option<G::Content>) -> El {
        let el = El(self.next);
        let before = self.space.children(parent.0).nth(index).map(El);
        self.insert_as(el, parent, before, style, content);
        el
    }

    /// Adds element `el`, numbered by the caller (its store's slot), under
    /// `parent` before `before` (`None`: last). Its number is not in the
    /// scene, and has not been since the scene last laid out
    /// (`El::index`). In a shared space, the caller has linked it so.
    pub fn insert_as(&mut self, el: El, parent: El, before: Option<El>, style: G::Style, content: Option<G::Content>) {
        assert!(self.has(parent), "the parent is in the scene");
        debug_assert!(!self.has(el), "{el:?} is not in the scene");
        if self.next <= el.0 { self.next = el.0 + 1; }
        if self.owns {
            if !self.space.alive(el.0) { self.space.make_at(el.0); }
            self.space.move_to(el.0, parent.0, before.map(|b| b.0));
        } else {
            debug_assert_eq!(self.space.parent(el.0), Some(parent.0), "the caller linked {el:?}");
        }
        self.styles.set(el.0, Some(style));
        self.contents.set(el.0, content);
        self.restyled.push(el.0);
        self.nodes_changed.push(el.0);
        self.stale = true;
    }

    /// Sets `el`'s own style.
    pub fn set_style(&mut self, el: El, style: G::Style) {
        match self.styles.get_mut(el.0) {
            Some(s) if *s != style => *s = style,
            _ => return,
        }
        self.restyled.push(el.0);
        self.styles_changed.push(el.0);
        self.stale = true;
    }

    /// Sets `el`'s content.
    pub fn set_content(&mut self, el: El, content: Option<G::Content>) {
        if !self.has(el) || self.contents.get(el.0) == content.as_ref() { return; }
        self.contents.set(el.0, content);
        self.nodes_changed.push(el.0);
        self.stale = true;
    }

    /// Moves `el` to be child `index` of `parent` (not into its own
    /// subtree), counted without it.
    pub fn move_to(&mut self, el: El, parent: El, index: usize) {
        let before = self.space.children(parent.0).filter(|&c| c != el.0).nth(index).map(El);
        self.move_before(el, parent, before);
    }

    /// Moves `el` under `parent` before `before` (`None`: last); not into
    /// its own subtree. In a shared space, the caller has moved it so.
    pub fn move_before(&mut self, el: El, parent: El, before: Option<El>) {
        assert!(el != ROOT, "the root stays");
        if self.owns {
            assert!(!self.is_below(parent, el), "an element moves outside its own subtree");
            self.space.move_to(el.0, parent.0, before.map(|b| b.0));
        }
        self.moved.push(el.0);
        self.stale = true;
    }

    /// Removes `el` and its subtree.
    pub fn remove(&mut self, el: El) { self.remove_all(&[el]); }

    /// Removes each of `els` and its subtree. An element already gone
    /// (below one removed before it) is skipped. In a shared space, the
    /// caller has detached each of `els` (its subtree still below it) and
    /// frees their slots.
    pub fn remove_all(&mut self, els: &[El]) {
        if els.is_empty() { return; }
        let space = self.space.clone();
        let mut below: Vec<u32> = Vec::new();
        let listed: BTreeSet<u32> = els.iter().map(|e| e.0).collect();
        for &el in els {
            assert!(el != ROOT, "the root stays");
            if !self.has(el) { continue; }
            // Below another of `els`: goes with it.
            if core::iter::successors(space.parent(el.0), |&p| space.parent(p)).any(|p| listed.contains(&p)) { continue; }
            if self.owns { space.detach(el.0); }
            let from = below.len();
            below.push(el.0);
            let mut k = from;
            while k < below.len() { let s = below[k]; below.extend(space.children(s)); k += 1; }
        }
        for &s in &below {
            self.styles.take(s);
            self.contents.take(s);
            self.restyled.push(s);
            self.nodes_changed.push(s);
        }
        self.stale = true;
        if self.owns {
            // Children before parents: each detached and childless.
            for &s in below.iter().rev() { space.detach(s); space.free(s); }
        }
    }

    /// Whether `n` is `e` or lies below it.
    pub fn is_below(&self, mut n: El, e: El) -> bool {
        loop {
            if n == e { return true; }
            match self.space.parent(n.0) { Some(p) => n = El(p), None => return false }
        }
    }

    /// `el`'s resolved style, brought up to date first.
    pub fn style_of(&mut self, el: El) -> Option<&G::Inherited> {
        self.resolve();
        self.resolved_of(el)
    }

    /// `el`'s resolved style as the last resolve left it: its own, or the
    /// root's when nothing is inherited.
    pub fn resolved_of(&self, el: El) -> Option<&G::Inherited> {
        if !self.has(el) { return None; }
        self.resolved.get(if G::INHERITS { el.0 } else { ROOT.0 })
    }

    /// The elements whose resolved style changed since the last call (it
    /// brings resolve up to date first), each once.
    pub fn take_resolved_changes(&mut self) -> Vec<El> {
        self.resolve();
        self.resolved_out.take().into_iter().map(El).collect()
    }

    /// `el`'s rectangle in window coordinates; brings layout up to date
    /// first.
    pub fn bounds_of(&mut self, el: El) -> Option<XyRect> {
        self.lay_out();
        let mut rect = self.rects.get(el.0)?;
        if !self.has(el) { return None; }
        let mut at = self.space.parent(el.0);
        while let Some(p) = at {
            let corner = self.rects.get(p)?;
            rect = Xy::new([rect.x[0] + corner.x[0], rect.x[1] + corner.x[0]], [rect.y[0] + corner.y[0], rect.y[1] + corner.y[0]]);
            at = self.space.parent(p);
        }
        Some(rect)
    }

    /// `el`'s rectangle from its parent's corner (the root's in window
    /// coordinates): a subtree that moves keeps its own. Brings layout up
    /// to date first.
    pub fn local_bounds_of(&mut self, el: El) -> Option<XyRect> {
        self.lay_out();
        if !self.has(el) { return None; }
        self.rects.get(el.0)
    }

    /// The elements in tree order (preorder), from the links.
    pub fn preorder(&self) -> Vec<El> {
        let mut out = Vec::new();
        let mut stack = alloc::vec![ROOT.0];
        while let Some(el) = stack.pop() {
            out.push(El(el));
            stack.extend(self.space.children_rev(el));
        }
        out
    }

    /// How many times the layout stage has run.
    pub fn layout_runs(&self) -> usize { self.layout.runs }
    /// What its last run did.
    pub fn last_run(&self) -> LayoutRun { self.layout.last }
    #[doc(hidden)]
    pub fn flat_describe(&self, el: El) -> Option<alloc::string::String> { self.layout.flat.as_ref()?.describe(el) }
    /// Whether craft_flat laid the last run out (else craft_layout did).
    pub fn flat_laid_out(&self) -> bool { self.layout.flat.as_ref().is_some_and(|f| f.published) }
    /// Why craft_flat cannot carry the elements it cannot, as of the last
    /// run (empty while it carries the scene or is not asked for).
    pub fn flat_uncarried(&self) -> Vec<(El, alloc::string::String)> { self.layout.flat.as_ref().map(|f| f.uncarried.iter().map(|(e, r)| (*e, r.clone())).collect()).unwrap_or_default() }
    /// How many elements the style stage's last run computed.
    pub fn styles_computed(&self) -> usize { self.computed }
    /// What the last layout says about `el`: overflow and its wrap line.
    pub fn layout_facts(&self, el: El) -> Option<craft_layout::LayoutFacts> { if self.layout.stale { None } else { self.layout.tree.facts(el) } }
    /// The grid `el` lays its children out in, as of the last layout
    /// (craft_flat's, where it laid it out), in window coordinates.
    pub fn grid_geometry(&self, el: El) -> Option<craft_layout::GridGeometry> {
        if self.layout.stale { self.layout.flat.as_ref()?.grid_geometry(el) } else { self.layout.tree.grid_geometry(el) }
    }
    /// The cell grid child `el` was placed in, `[main, cross]` (its grid's
    /// main axis first).
    pub fn grid_cell(&self, el: El) -> Option<[u32; 2]> {
        if self.layout.stale { self.layout.flat.as_ref()?.grid_cell(el) } else { self.layout.tree.grid_cell(el) }
    }
    /// The stretches of siblings the layout moved at once since the last
    /// call: each first child and how far it and every later sibling
    /// moved (by their runs' shifts, [`Rects`]).
    pub fn take_shifted(&mut self) -> Vec<(El, Xy<Lu>)> {
        self.layout.flat.as_mut().map(|f| f.take_shifted().into_iter().map(|(el, d)| (el, Xy::new(Lu::from_units(d[0]), Lu::from_units(d[1])))).collect()).unwrap_or_default()
    }
    /// The layout tree as SVG, as of the last run.
    pub fn svg(&mut self) -> alloc::string::String { self.layout.tree.svg() }

    /// Brings the resolved styles up to date.
    pub fn resolve(&mut self) {
        let relinked = self.space.relinked().now() != self.resolve_since;
        if !self.rerooted && self.restyled.is_empty() && !relinked { return; }
        self.computed = resolve(self);
    }

    /// Brings layout up to date (and the resolved styles first).
    pub fn lay_out(&mut self) {
        { let _s = crate::stages::span("scene.resolve"); self.resolve(); }
        let relinked = self.space.relinked().now() != self.layout.since;
        if !self.stale && !relinked && self.nodes_changed.is_empty() && self.styles_changed.is_empty() { return; }
        self.stale = false;
        layout(self);
    }
}

/// The inherited style's stage: `value(n) = step(value(parent), style(n))`,
/// redone from the elements changed since its last run, down to where
/// values stop changing. How many it computed.
fn resolve<G: Grammar>(scene: &mut Scene<G>) -> usize {
    let root_now = scene.root_value.clone();
    let full = core::mem::replace(&mut scene.rerooted, false);
    let restyled = scene.restyled.take();
    // Elements relinked since the last run (each with the parent it left
    // or joined), from the space's log.
    let (relinked, now) = scene.space.relinked().changed_since_as(0, scene.resolve_since);
    scene.resolve_since = now;
    let space = scene.space.clone();
    if !G::INHERITS {
        // One value, the root's, read for every element.
        let Some(style) = scene.styles.get(ROOT.0) else { return 0 };
        let value = scene.g.step(&root_now, style);
        if scene.resolved.get(ROOT.0) != Some(&value) {
            scene.resolved.set(ROOT.0, Some(value));
            scene.styles_changed.push(ROOT.0);
            scene.resolved_out.push(ROOT.0);
        }
        for s in restyled.into_iter().chain(relinked) { if s != ROOT.0 { scene.styles_changed.push(s); } }
        return 1;
    }
    let mut queue = BTreeSet::new();
    if full {
        queue.insert((0u32, ROOT));
    } else {
        for s in restyled.into_iter().chain(relinked) {
            if scene.has(El(s)) { queue.insert((space.depth(s), El(s))); } else if scene.resolved.take(s).is_some() { scene.resolved_out.push(s); }
        }
    }
    let mut seen = full.then(|| alloc::vec![false; scene.styles.0.len()]);
    let mut visited = 0;
    // A level at a time (parents settled before their children): its
    // values computed together, on the pool when many.
    let mut level: Vec<El> = Vec::new();
    while let Some(&(d, _)) = queue.first() {
        level.clear();
        while let Some(&(e, el)) = queue.first() && e == d { queue.pop_first(); level.push(el); }
        let mut gone = Vec::new();
        let values: Vec<(El, Option<G::Inherited>)> = {
            let mut work: Vec<(El, &G::Style, &G::Inherited, Option<&G::Inherited>)> = Vec::with_capacity(level.len());
            for &el in &level {
                let Some(style) = scene.styles.get(el.0) else { gone.push(el); continue };
                let passed = match space.parent(el.0) {
                    None => &root_now,
                    Some(p) => match scene.resolved.get(p) { Some(v) => v, None => continue },
                };
                work.push((el, style, passed, scene.resolved.get(el.0)));
            }
            visited += work.len();
            // The new value of each, `None` where it is the same.
            let g = &scene.g;
            let values = crate::par_map(&work, |&(_, style, passed, old)| {
                let value = g.step(passed, style);
                (old != Some(&value)).then_some(value)
            });
            work.iter().map(|w| w.0).zip(values).collect()
        };
        for el in gone { if scene.resolved.take(el.0).is_some() { scene.resolved_out.push(el.0); } }
        for (el, value) in values {
            let changed = value.is_some();
            if let Some(value) = value {
                scene.resolved.set(el.0, Some(value));
                scene.styles_changed.push(el.0);
                scene.resolved_out.push(el.0);
            }
            if let Some(seen) = &mut seen { seen[el.0 as usize] = true; }
            if changed || full {
                for c in space.children(el.0) { queue.insert((d + 1, El(c))); }
            }
        }
    }
    // A whole pass: what it did not reach is gone.
    if let Some(seen) = seen {
        for s in 0..scene.resolved.0.len() {
            if scene.resolved.0[s].is_some() && !seen.get(s).copied().unwrap_or(false) {
                scene.resolved.0[s] = None;
                scene.resolved_out.push(s as u32);
            }
        }
    }
    visited
}

/// `el`'s resolved value: its own, or the root's when nothing is inherited.
fn inherited<G: Grammar>(resolved: &Col<G::Inherited>, el: El) -> Option<&G::Inherited> {
    resolved.get(if G::INHERITS { el.0 } else { ROOT.0 })
}

/// The scene as the craft_flat engine reads it.
struct SceneView<'a, G: Grammar> {
    g: &'a G, styles: &'a Col<G::Style>, contents: &'a Col<G::Content>, space: &'a Space, resolved: &'a Col<G::Inherited>,
}

impl<G: Grammar> flat::View for SceneView<'_, G> {
    fn live(&self, el: El) -> bool { self.styles.get(el.0).is_some() }
    fn params(&self, el: El) -> Option<Lent<'_>> {
        Some(self.g.params(self.styles.get(el.0)?, self.contents.get(el.0), inherited::<G>(self.resolved, el)?))
    }
    fn parent(&self, el: El) -> Option<El> { self.space.parent(el.0).map(El) }
    fn first_child(&self, el: El) -> Option<El> { self.space.first_child(el.0).map(El) }
    fn next_sibling(&self, el: El) -> Option<El> { self.space.next_sibling(el.0).map(El) }
    fn prev_sibling(&self, el: El) -> Option<El> { self.space.prev_sibling(el.0).map(El) }
    fn depth(&self, el: El) -> u32 { self.space.depth(el.0) }
    fn has_content(&self, el: El) -> bool { self.live(el) && self.contents.get(el.0).is_some() }
    fn measure(&self, el: El, wrap: Option<Lu>) -> Xy<Lu> {
        (|| Some(self.g.measure(self.contents.get(el.0)?, inherited::<G>(self.resolved, el)?, wrap)))().unwrap_or(Xy::new(Lu::ZERO, Lu::ZERO))
    }
    fn measurer(&self, el: El) -> Option<(craft_flat::Measurer, u64)> {
        self.g.measurer(self.contents.get(el.0)?, inherited::<G>(self.resolved, el)?)
    }
    fn measure_next(&self, el: El, wrap: Lu) -> Option<(Xy<Lu>, Option<Lu>)> {
        self.g.measure_next(self.contents.get(el.0)?, inherited::<G>(self.resolved, el)?, wrap)
    }
    fn wraps(&self, el: El) -> bool {
        (|| Some(self.g.wraps(self.contents.get(el.0)?, inherited::<G>(self.resolved, el)?)))().unwrap_or(true)
    }
    fn facts(&self, el: El) -> flat::Facts<'_> {
        let children = flat::View::children(self, el).take(2).count();
        let parent = flat::View::parent(self, el);
        let (Some(style), Some(resolved)) = (self.styles.get(el.0), inherited::<G>(self.resolved, el)) else {
            return flat::Facts { shared: None, params: None, refused: None, parent_free: false, measurer: None, parent, children, content: false, wraps: true };
        };
        let content = self.contents.get(el.0);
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
        self.g.refused(self.styles.get(el.0)?, self.contents.get(el.0), inherited::<G>(self.resolved, el)?, params)
    }
}

/// The layout stage: the edits since its last run applied to the trees it
/// keeps (reported to the solver as they are applied), an incremental
/// solve, and the rectangles that moved written.
fn layout<G: Grammar>(scene: &mut Scene<G>) {
    let Scene { g, space, rects, styles, contents, resolved, window, scale, nodes_changed, moved, styles_changed, layout: st, .. } = scene;
    let space_arc = space.clone();
    let (g, space, rects, styles, contents, resolved, window, scale) = (&*g, &**space, &*rects, &*styles, &*contents, &*resolved, *window, *scale);
    let rescaled = st.scale != scale;
    st.scale = scale;
    let changed_nodes: Vec<El> = nodes_changed.take().into_iter().map(El).collect();
    let moved: Vec<El> = moved.take().into_iter().map(El).collect();
    // Styles as layout reads them: an element's own and its resolved
    // value (craft_flat's tree cuts off an edit that changes nothing it
    // declares).
    let changed_styles: Vec<El> = styles_changed.take().into_iter().map(El).collect();
    // Elements relinked (and the parents they left or joined), from the
    // space's log.
    let (relinked, now) = space.relinked().changed_since_as(1, st.since);
    let changed_lists: Vec<El> = relinked.into_iter().map(El).collect();
    let fresh_log = st.since == 0;
    st.since = now;
    st.runs += 1;
    let live = |el: &El| styles.get(el.0).is_some();
    let mut run = LayoutRun::default();
    let params_of = |el: El| -> Option<LayoutParams> {
        Some(g.params(styles.get(el.0)?, contents.get(el.0), inherited::<G>(resolved, el)?).into_owned())
    };
    // Without inheritance a changed value is the root's, so every
    // element's.
    let shared = !G::INHERITS && !changed_styles.is_empty();
    let first = shared || rescaled || st.fresh || fresh_log;
    if first {
        // From scratch: every rectangle published again (in place); those
        // of elements gone, cleared.
        for s in 0..space.len() as u32 {
            if rects.base(s).is_some() && (!space.alive(s) || styles.get(s).is_none()) { rects.put(s, None, Shift::default()); }
        }
    } else {
        // A removed element's rectangle goes with it (each of a removed
        // subtree's elements is a changed node).
        for el in &changed_nodes { if !live(el) { rects.put(el.0, None, Shift::default()); } }
    }
    // craft_flat, where the grammar asks for it and it carries the tree:
    // its rectangles, every one (a run of the adapter before it may have
    // left others). craft_layout's tree is then left behind, built again
    // when next needed.
    if g.flat() {
        let view = SceneView { g, styles, contents, space, resolved };
        let built = match &mut st.flat {
            Some(f) if !first => {
                let touched: Vec<El> = changed_nodes.iter().chain(&changed_styles).chain(&changed_lists).copied().collect();
                let _s = crate::stages::span("flat.apply");
                f.apply(&view, touched, &changed_lists, &moved)
            }
            _ => false,
        };
        if !built { let _s = crate::stages::span("flat.build"); rects.fold_all(); st.flat = Some(flat::Flat::build(&view, ROOT, rects.clone(), space_arc.clone())); }
        let f = st.flat.as_mut().expect("built");
        if f.uncarried.is_empty() {
            // Every rectangle when the adapter's run published last.
            let all = !f.published;
            run.published += f.solve(window, scale.map(|s| s.get().units()), all, g.shifts());
            run.visited += f.visited;
            #[cfg(feature = "parallel")]
            { stages::add("flat.visited", f.visited as f64); stages::add("flat.published", run.published as f64); }
            f.published = true;
            st.fresh = false;
            st.stale = true;
            st.last = run;
            return;
        }
    } else {
        st.flat = None;
    }
    // Elements whose shown state may have changed (a `disabled` edit):
    // their subtrees' entries are looked at again.
    let mut rehide: Vec<El> = Vec::new();
    // Parents whose children changed: each child is published again from
    // its (new) parent's corner.
    let mut relinked: Vec<El> = Vec::new();
    if first || st.stale {
        // From scratch: a fresh tree, built down from the root.
        st.tree = SceneTree::new(params_of(ROOT).unwrap_or(LayoutParams::DEFAULT), scale);
        st.fresh = false;
        // Behind craft_flat's runs, every rectangle is published again
        // below (`after_flat`), else here.
        if st.stale && st.flat.as_ref().is_none_or(|f| !f.published) { rehide.push(ROOT); }
        st.stale = false;
        for (i, c) in space.children(ROOT.0).enumerate() { build(g, styles, contents, space, resolved, st, El(c), ROOT, At::Index(i), &mut run); }
    } else {
        // Removals first: a removed element's subtree goes with it.
        for el in &changed_nodes {
            if live(el) || !st.tree.live(*el) { continue; }
            for gone in st.tree.remove(*el) { rects.put(gone.0, None, Shift::default()); }
        }
        // Child lists, from the top down: new elements attach (with their
        // subtrees), moved ones go to their place.
        let mut lists: Vec<(u32, El)> = changed_lists.iter().filter(|p| live(p)).map(|p| (space.depth(p.0), *p)).collect();
        lists.sort_unstable();
        lists.dedup();
        for (_, p) in lists {
            if !st.tree.live(p) { continue; }
            relinked.push(p);
            // The fewest edits: the children standing in order stay; the
            // rest (new, from elsewhere or out of place) go before their
            // successor, the last first. (A build may take live elements
            // from this list into its subtree: places name a sibling, not
            // an index.)
            let want: Vec<El> = space.children(p.0).map(El).collect();
            let have = st.tree.children_of(p);
            if have == want { continue; }
            let mut reordered = false;
            for (c, before) in crate::reorder(&have, &want) {
                if st.tree.live(c) { st.tree.place(c, p, At::Before(before)); reordered = true; } else { build(g, styles, contents, space, resolved, st, c, p, At::Before(before), &mut run); }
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
            if contents.get(el.0).is_some() { st.tree.content_changed(el); }
            run.updated += 1;
        }
    }
    let after_flat = st.flat.as_mut().is_some_and(|f| core::mem::replace(&mut f.published, false));
    st.tree.solve(window, &mut |el, wrap| {
        (|| Some(g.measure(contents.get(el.0)?, inherited::<G>(resolved, el)?, wrap)))().unwrap_or(Xy::new(Lu::ZERO, Lu::ZERO))
    }, &mut |el| {
        (|| Some(g.min_width(contents.get(el.0)?, inherited::<G>(resolved, el)?)))().unwrap_or(Lu::ZERO)
    });
    // From its parent's corner, as the rectangles are kept.
    let publish = |tree: &SceneTree, el: El, run: &mut LayoutRun| match tree.rect(el) {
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
        publish(&st.tree, el, &mut run);
        for c in st.tree.children_of(el) { publish(&st.tree, c, &mut run); }
    }
    for p in relinked {
        for c in st.tree.children_of(p) { publish(&st.tree, c, &mut run); }
    }
    // After craft_flat's runs: every rectangle, the adapter's.
    if after_flat { rehide.push(ROOT); }
    for top in rehide {
        let mut stack = alloc::vec![top];
        while let Some(el) = stack.pop() {
            publish(&st.tree, el, &mut run);
            stack.extend(st.tree.children_of(el));
        }
    }
    st.last = run;
}

/// Adds `el` and its subtree as child `index` of `parent`, in the listed
/// order.
#[allow(clippy::too_many_arguments)]
fn build<G: Grammar>(
    g: &G, styles: &Col<G::Style>, contents: &Col<G::Content>, space: &Space, resolved: &Col<G::Inherited>, st: &mut LayoutState, el: El, parent: El, at: At,
    run: &mut LayoutRun,
) {
    let mut stack = alloc::vec![(el, parent, at)];
    while let Some((el, parent, at)) = stack.pop() {
        let (Some(style), Some(value)) = (styles.get(el.0), inherited::<G>(resolved, el)) else { continue };
        let params = g.params(style, contents.get(el.0), value).into_owned();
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
