//! The layout rule's tree: the scene's elements as craft_layout sees them,
//! through [`TreeAdapter`].
//!
//! The rule keeps, by element, what the solver walks (links, parameters,
//! its ticket and the last rectangle written) and reports each edit it
//! applies with the `register_*` calls, so `solve_layout_incremental`
//! reevaluates only what the edits reach: the solve craft_ui's element
//! store (`ui/src/graph/elements.rs`) runs today, driven by the graph's
//! change log instead of the store's mutators. Elements are numbered
//! densely and never reused, so a vector indexed by element holds them.

use alloc::vec::Vec;
use craft_layout::{LayoutData, LayoutParams, Lu, NodeLayoutData, PixelScale, TreeAdapter, Xy, XyRect};

use crate::El;

const NONE: u32 = u32::MAX;

/// What the solver reads for an element's record: the tree solves only
/// incrementally, and the scheduler keeps its own records.
static NO_RECORD: NodeLayoutData = NodeLayoutData::new();

#[derive(Clone, Copy)]
struct Slot {
    live: bool,
    parent: u32,
    first: u32,
    last: u32,
    next: u32,
    prev: u32,
    ticket: u64,
    /// A rectangle was written since it was attached.
    published: bool,
}

const EMPTY: Slot = Slot { live: false, parent: NONE, first: NONE, last: NONE, next: NONE, prev: NONE, ticket: 0, published: false };

/// The scene as a craft_layout tree.
pub(crate) struct SceneTree {
    slots: Vec<Slot>,
    params: Vec<LayoutParams>,
    rects: Vec<XyRect>,
    layout: LayoutData<El>,
    /// Elements whose rectangle was written (changed or new) since
    /// `take_moved`.
    moved: Vec<El>,
}

fn link(i: u32) -> Option<El> { (i != NONE).then_some(El(i)) }

/// Where among its siblings an element goes.
#[derive(Clone, Copy)]
pub(crate) enum At {
    /// Child this index (counted without it).
    Index(usize),
    /// Before this sibling (`None`: last).
    Before(Option<El>),
}

impl SceneTree {
    /// A tree of the root alone, with `params`, snapping to `scale`.
    pub(crate) fn new(params: LayoutParams, scale: Option<PixelScale>) -> Self {
        let mut tree = SceneTree { slots: Vec::new(), params: Vec::new(), rects: Vec::new(), layout: LayoutData::new(), moved: Vec::new() };
        tree.layout.set_pixel_scale(scale);
        tree.grow(El(0));
        tree.slots[0].live = true;
        tree.params[0] = params;
        tree
    }

    fn grow(&mut self, el: El) {
        let n = el.0 as usize + 1;
        if self.slots.len() < n {
            self.slots.resize(n, EMPTY);
            self.params.resize(n, LayoutParams::DEFAULT);
            self.rects.resize(n, XyRect::default());
        }
    }

    /// Whether `el` is in the tree.
    pub(crate) fn live(&self, el: El) -> bool { self.slots.get(el.0 as usize).is_some_and(|s| s.live) }

    pub(crate) fn parent_of(&self, el: El) -> Option<El> { self.slots.get(el.0 as usize).filter(|s| s.live).and_then(|s| link(s.parent)) }

    /// `el`'s children, in order.
    pub(crate) fn children_of(&self, el: El) -> Vec<El> {
        let mut out = Vec::new();
        let mut at = self.slots.get(el.0 as usize).map_or(NONE, |s| s.first);
        while at != NONE {
            out.push(El(at));
            at = self.slots[at as usize].next;
        }
        out
    }

    /// The child `el` stands before, if any.
    fn child_at(&self, parent: El, index: usize) -> Option<El> {
        let mut at = self.slots[parent.0 as usize].first;
        for _ in 0..index {
            if at == NONE { return None; }
            at = self.slots[at as usize].next;
        }
        link(at)
    }

    /// Links detached `el` under `parent`, before `before` or last.
    fn attach_links(&mut self, el: El, parent: El, before: Option<El>) {
        let (i, p) = (el.0, parent.0);
        let next = before.map_or(NONE, |b| b.0);
        let prev = if next == NONE { self.slots[p as usize].last } else { self.slots[next as usize].prev };
        let slot = &mut self.slots[i as usize];
        slot.parent = p;
        slot.next = next;
        slot.prev = prev;
        if prev == NONE { self.slots[p as usize].first = i; } else { self.slots[prev as usize].next = i; }
        if next == NONE { self.slots[p as usize].last = i; } else { self.slots[next as usize].prev = i; }
    }

    fn detach_links(&mut self, el: El) {
        let Slot { parent: p, prev, next, .. } = self.slots[el.0 as usize];
        if prev == NONE { self.slots[p as usize].first = next; } else { self.slots[prev as usize].next = next; }
        if next == NONE { self.slots[p as usize].last = prev; } else { self.slots[next as usize].prev = prev; }
        let slot = &mut self.slots[el.0 as usize];
        slot.parent = NONE;
        slot.prev = NONE;
        slot.next = NONE;
    }

    /// Adds `el` (new, or gone before) as child `index` of `parent`, with
    /// `params`; its children come by later calls.
    pub(crate) fn attach(&mut self, el: El, parent: El, at: At, params: LayoutParams) {
        debug_assert!(self.live(parent) && !self.live(el));
        self.grow(el);
        self.slots[el.0 as usize] = Slot { live: true, ..EMPTY };
        self.params[el.0 as usize] = params;
        let before = match at { At::Index(index) => self.child_at(parent, index), At::Before(before) => before };
        self.attach_links(el, parent, before);
        let _ = self.register_child_attached(el);
    }

    /// Moves live `el` to `at` under `parent`, unless it stands there
    /// already.
    pub(crate) fn place(&mut self, el: El, parent: El, at: At) {
        if self.parent_of(el) == Some(parent) {
            let there = match at {
                At::Index(index) => self.children_of(parent).iter().position(|&c| c == el) == Some(index),
                At::Before(before) => link(self.slots[el.0 as usize].next) == before,
            };
            if there { return; }
        }
        self.register_child_moving(el, parent);
        self.detach_links(el);
        let before = match at { At::Index(index) => self.child_at(parent, index), At::Before(before) => before };
        self.attach_links(el, parent, before);
        self.register_child_moved(el);
    }

    /// Removes `el` and its subtree; the elements removed.
    pub(crate) fn remove(&mut self, el: El) -> Vec<El> {
        let Some(parent) = self.parent_of(el) else { return Vec::new() };
        self.register_child_removing(el);
        self.detach_links(el);
        self.register_children_change(parent);
        let mut gone = Vec::new();
        let mut stack = alloc::vec![el.0];
        while let Some(i) = stack.pop() {
            let mut child = self.slots[i as usize].first;
            while child != NONE {
                stack.push(child);
                child = self.slots[child as usize].next;
            }
            self.slots[i as usize] = EMPTY;
            gone.push(El(i));
        }
        gone
    }

    /// Gives live `el` new parameters, if they differ.
    pub(crate) fn set_params(&mut self, el: El, params: LayoutParams) {
        let old = self.params[el.0 as usize];
        if old == params { return; }
        self.params[el.0 as usize] = params;
        self.register_node_change(el, &old);
    }

    /// `el`'s content changed: measured again.
    pub(crate) fn content_changed(&mut self, el: El) { self.register_content_change(el); }

    /// Whether `el` or an ancestor is disabled (it has no rectangle then).
    pub(crate) fn hidden(&self, el: El) -> bool {
        let mut at = Some(el);
        while let Some(n) = at {
            if self.params[n.0 as usize].node.disabled { return true; }
            at = self.parent_of(n);
        }
        false
    }

    /// `el`'s last rectangle, if it has one and is shown.
    pub(crate) fn rect(&self, el: El) -> Option<XyRect> {
        let slot = self.slots.get(el.0 as usize)?;
        (slot.live && slot.published && !self.hidden(el)).then(|| self.rects[el.0 as usize])
    }

    /// The elements written since the last call.
    pub(crate) fn take_moved(&mut self) -> Vec<El> { core::mem::take(&mut self.moved) }

    /// Solves incrementally in `window`, text measured by `text` (its size,
    /// wrapped at the width if given) and `min` (its narrowest width).
    pub(crate) fn solve(&mut self, window: Xy<Lu>, text: &mut dyn FnMut(El, Option<Lu>) -> Xy<Lu>, min: &mut dyn FnMut(El) -> Lu) {
        let mut solving = Solving { tree: self, text, min };
        let _ = solving.solve_layout_incremental(window);
    }

    /// What the last solve says about `el`: overflow and its wrap line.
    pub(crate) fn facts(&self, el: El) -> Option<craft_layout::LayoutFacts> {
        self.rect(el)?;
        self.layout.layout_facts(self, el)
    }

    /// The grid `el` lays its children out in, as solved.
    pub(crate) fn grid_geometry(&self, el: El) -> Option<craft_layout::GridGeometry> {
        if !self.live(el) { return None; }
        self.layout.grid_geometry(self, el)
    }

    /// The cell grid child `el` was placed in, `[column, row]`.
    pub(crate) fn grid_cell(&self, el: El) -> Option<[u32; 2]> {
        if !self.live(el) { return None; }
        self.layout.grid_cell(self, el)
    }

    /// The tree as SVG (craft_layout's dump), for diagnostics.
    pub(crate) fn svg(&mut self) -> alloc::string::String { alloc::format!("<!-- {} elements -->", self.slots.iter().filter(|s| s.live).count()) }
}

macro_rules! links {
    () => {
        type NodeId = El;
        fn root(&self) -> El { El(0) }
        fn parent(&self, i: El) -> Option<El> { self.t().parent_of(i) }
        fn first_child(&self, i: El) -> Option<El> { link(self.t().slots[i.0 as usize].first) }
        fn next_sibling(&self, i: El) -> Option<El> { link(self.t().slots[i.0 as usize].next) }
        fn previous_sibling(&self, i: El) -> Option<El> { link(self.t().slots[i.0 as usize].prev) }
        fn node_layout_params(&self, i: El) -> &LayoutParams { &self.t().params[i.0 as usize] }
        fn node_layout_data(&self, _: El) -> &NodeLayoutData { &NO_RECORD }
        fn node_layout_data_mut(&mut self, _: El) -> &mut NodeLayoutData { unreachable!("the scene's tree is solved only incrementally") }
        fn layout_ticket(&self, i: El) -> u64 { self.t().slots.get(i.0 as usize).map_or(0, |s| s.ticket) }
        fn set_layout_ticket(&mut self, i: El, ticket: u64) { if let Some(s) = self.m().slots.get_mut(i.0 as usize) { s.ticket = ticket; } }
        fn layout_data(&mut self) -> &mut LayoutData<El> { &mut self.m().layout }
        fn write_output_rect(&mut self, i: El, rect: XyRect, _local: XyRect) {
            let t = self.m();
            let Some(slot) = t.slots.get_mut(i.0 as usize).filter(|s| s.live) else { return };
            let at = &mut t.rects[i.0 as usize];
            if !slot.published || at.x != rect.x || at.y != rect.y {
                slot.published = true;
                *at = rect;
                t.moved.push(i);
            }
        }
        fn retains_output_rects(&self) -> bool { true }
        fn output_rect(&self, i: El) -> Option<XyRect> {
            let t = self.t();
            let slot = t.slots.get(i.0 as usize)?;
            (slot.live && slot.published).then(|| t.rects[i.0 as usize])
        }
    };
}

/// The tree itself: what edits are registered on (no measuring).
impl TreeAdapter for SceneTree {
    links!();
}

impl SceneTree {
    fn t(&self) -> &SceneTree { self }
    fn m(&mut self) -> &mut SceneTree { self }
}

/// The tree while a solve measures text through the rule's grammar.
struct Solving<'a> {
    tree: &'a mut SceneTree,
    text: &'a mut dyn FnMut(El, Option<Lu>) -> Xy<Lu>,
    min: &'a mut dyn FnMut(El) -> Lu,
}

impl Solving<'_> {
    fn t(&self) -> &SceneTree { self.tree }
    fn m(&mut self) -> &mut SceneTree { self.tree }
}

impl TreeAdapter for Solving<'_> {
    links!();
    fn measure_text_width(&mut self, i: El) -> Lu { (self.text)(i, None).x }
    fn measure_text_min_width(&mut self, i: El) -> Lu { (self.min)(i) }
    fn measure_text_height(&mut self, i: El, wrap: Option<Lu>) -> Lu { (self.text)(i, wrap).y }
}
