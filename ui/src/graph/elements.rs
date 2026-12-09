//! The element tree: craft_ui's own store of elements, their links, layout
//! parameters, solved rectangles and graph data (`Node`), laid out by
//! craft_layout through [`TreeAdapter`].
//!
//! An element is an [`El`]: a slot and the generation that slot had when the
//! element was made, so a handle to a removed element finds nothing even
//! after its slot is reused. Parameters are interned (`ParamsTable`): elements
//! built alike share one. The tree keeps no solver records: it solves only
//! incrementally, and the scheduler keeps its own, so each element holds just
//! its solver ticket.
//!
//! Edits are reported to the solver as they are made (`register_*`), so a
//! solve reevaluates only what they reach, as with craft_layout's own
//! `LayoutTree`.

use alloc::vec::Vec;
use craft_layout::{
    BatchLayoutError, BatchLayoutStats, LayoutData, LayoutParams, Lu, NodeLayoutData, ParamsId, ParamsTable, PixelScale, TreeAdapter, Xy,
    XyRect,
};

use super::Node;

pub(crate) mod flat;

/// An element of the tree: its slot and the slot's generation when it was
/// made.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct El {
    index: u32,
    generation: u32,
}

impl El {
    /// Its slot: dense, reused once freed (with another generation).
    pub(crate) fn slot_index(self) -> usize { self.index as usize }
}

/// No link.
const NONE: u32 = u32::MAX;

/// A record the tree never writes: what the solver reads for an element's
/// record (it keeps its own).
static NO_RECORD: NodeLayoutData = NodeLayoutData::new();

#[derive(Clone)]
struct Slot {
    generation: u32,
    parent: u32,
    first: u32,
    last: u32,
    next: u32,
    prev: u32,
    /// Its parameters; `None` for a free slot.
    params: Option<ParamsId>,
    /// Hidden: it or an ancestor is disabled (it has no rectangle then).
    hidden: bool,
    /// A rectangle was written since it was made.
    published: bool,
    /// The solver's ticket (`TreeAdapter::layout_ticket`).
    ticket: u64,
}

impl Slot {
    fn link(link: u32) -> Option<u32> {
        (link != NONE).then_some(link)
    }
}

pub(crate) struct Elements {
    slots: Vec<Slot>,
    /// Each element's graph data, by slot.
    nodes: Vec<Option<Node>>,
    /// Each element's last solved absolute rectangle, by slot.
    rects: Vec<XyRect>,
    params: ParamsTable,
    free: Vec<u32>,
    layout: LayoutData<El>,
    /// The elements whose rectangle changed since `take_moved`.
    moved: Vec<El>,
    /// Elements among `moved` whose subtree moved with them by whole device
    /// pixels, and by how many: their descendants' rectangles moved too but
    /// are not in `moved`, since what paint keeps of them is in their
    /// parents' frames (`frame::offset_px`), which moved with them.
    carried: Vec<(El, (i32, i32))>,
    /// While the tree is mirrored into the reactive graph (`graph::scene`):
    /// the elements whose links, parameters or content changed since
    /// `take_touched`, possibly repeated: those whose links changed, and
    /// those whose own style or content alone did.
    touched: Option<(Vec<El>, Vec<El>)>,
    /// craft_flat's tree, where it lays the store out (`flat`).
    flat: Option<alloc::boxed::Box<flat::Flat>>,
    /// Whether the scene lays the store out (`graph::scene::lays_out`):
    /// its rectangles come in through `publish`.
    scene: bool,
    /// Whether the scene laid the last pass out (else the store's own
    /// solve did, the root being held): who to ask about a grid's tracks.
    scene_solved: bool,
}

impl Elements {
    /// A tree of one element, the root, with `params` and `node`.
    pub(crate) fn new(params: LayoutParams, node: Node) -> Self {
        let mut tree = Elements { slots: Vec::new(), nodes: Vec::new(), rects: Vec::new(), params: ParamsTable::new(), free: Vec::new(), layout: LayoutData::new(), moved: Vec::new(), carried: Vec::new(), touched: None, flat: flat::wanted().then(|| alloc::boxed::Box::new(flat::Flat::new())), scene: super::scene::lays_out(), scene_solved: false };
        let id = tree.params.intern(&params);
        tree.slots.push(Slot { generation: 0, parent: NONE, first: NONE, last: NONE, next: NONE, prev: NONE, params: Some(id), hidden: params.node.disabled, published: false, ticket: 0 });
        tree.nodes.push(Some(node));
        tree.rects.push(XyRect::default());
        tree
    }

    /// The root element.
    pub(crate) fn root(&self) -> El {
        El { index: 0, generation: self.slots[0].generation }
    }

    fn slot(&self, el: El) -> Option<&Slot> {
        self.slots.get(el.index as usize).filter(|slot| slot.generation == el.generation && slot.params.is_some())
    }

    fn el(&self, index: u32) -> Option<El> {
        let slot = self.slots.get(Slot::link(index)? as usize)?;
        Some(El { index, generation: slot.generation })
    }

    /// Whether `el` is in the tree.
    pub(crate) fn contains(&self, el: El) -> bool {
        self.slot(el).is_some()
    }

    pub(crate) fn parent(&self, el: El) -> Option<El> {
        self.el(self.slot(el)?.parent)
    }

    pub(crate) fn first_child(&self, el: El) -> Option<El> {
        self.el(self.slot(el)?.first)
    }

    pub(crate) fn last_child(&self, el: El) -> Option<El> {
        self.el(self.slot(el)?.last)
    }

    pub(crate) fn next_sibling(&self, el: El) -> Option<El> {
        self.el(self.slot(el)?.next)
    }

    pub(crate) fn prev_sibling(&self, el: El) -> Option<El> {
        self.el(self.slot(el)?.prev)
    }

    /// `el`'s children, in order.
    pub(crate) fn children(&self, el: El) -> impl Iterator<Item = El> + '_ {
        core::iter::successors(self.first_child(el), move |&child| self.next_sibling(child))
    }

    /// `el`'s layout parameters, as it was given them.
    pub(crate) fn params(&self, el: El) -> Option<&LayoutParams> {
        Some(self.params.get(self.slot(el)?.params?))
    }

    /// `el`'s graph data.
    pub(crate) fn context(&self, el: El) -> Option<&Node> {
        self.slot(el)?;
        self.nodes.get(el.index as usize)?.as_ref()
    }

    pub(crate) fn context_mut(&mut self, el: El) -> Option<&mut Node> {
        self.slot(el)?;
        self.nodes.get_mut(el.index as usize)?.as_mut()
    }

    /// `el`'s last solved rectangle, in logical pixels; `None` before its
    /// first solve, and while it or an ancestor is disabled.
    pub(crate) fn layout(&self, el: El) -> Option<XyRect> {
        let slot = self.slot(el)?;
        (slot.published && !slot.hidden).then(|| self.rects[el.index as usize])
    }

    /// How many slots it has, live or free: at least its element count.
    pub(crate) fn slot_count(&self) -> usize { self.slots.len() }

    /// A view of `el`.
    pub(crate) fn view(&self, el: El) -> Option<ElView<'_>> {
        self.slot(el)?;
        Some(ElView { tree: self, el })
    }

    /// A new element under `parent`, before `before` (one of its children)
    /// or last; `None` when `parent` is not in the tree.
    pub(crate) fn add(&mut self, parent: El, before: Option<El>, params: LayoutParams, node: Node) -> Option<El> {
        let parent_hidden = self.slot(parent)?.hidden;
        let id = self.params.intern(&params);
        let slot = Slot { generation: 0, parent: NONE, first: NONE, last: NONE, next: NONE, prev: NONE, params: Some(id), hidden: parent_hidden || params.node.disabled, published: false, ticket: 0 };
        let index = match self.free.pop() {
            Some(index) => {
                let generation = self.slots[index as usize].generation.wrapping_add(1);
                self.slots[index as usize] = Slot { generation, ..slot };
                self.nodes[index as usize] = Some(node);
                index
            }
            None => {
                self.slots.push(slot);
                self.nodes.push(Some(node));
                self.rects.push(XyRect::default());
                (self.slots.len() - 1) as u32
            }
        };
        let el = El { index, generation: self.slots[index as usize].generation };
        self.attach(el, parent, before.filter(|&b| self.parent(b) == Some(parent)));
        // Attached under a live parent: it cannot fail.
        let _ = self.register_child_attached(el);
        self.touch(el);
        self.touch(parent);
        Some(el)
    }

    /// Moves `el` under `parent`, before `before` (one of its children) or
    /// last. `false` when either is not in the tree, `el` is the root, or
    /// `parent` is `el` or below it.
    pub(crate) fn move_to(&mut self, el: El, parent: El, before: Option<El>) -> bool {
        if !self.contains(el) || !self.contains(parent) || self.parent(el).is_none() || before == Some(el) {
            return false;
        }
        let mut at = Some(parent);
        while let Some(node) = at {
            if node == el { return false; }
            at = self.parent(node);
        }
        let before = before.filter(|&b| self.parent(b) == Some(parent));
        if self.parent(el) == Some(parent) && self.next_sibling(el) == before {
            return true;
        }
        self.register_child_moving(el, parent);
        if let Some(old) = self.parent(el) { self.touch(old); }
        self.touch(el);
        self.touch(parent);
        self.detach(el);
        self.attach(el, parent, before);
        let hidden = self.slot(parent).is_some_and(|slot| slot.hidden);
        self.set_hidden(el, hidden);
        self.register_child_moved(el);
        true
    }

    /// Removes `el` and its subtree. `false` when it is not in the tree or
    /// is the root.
    pub(crate) fn remove(&mut self, el: El) -> bool {
        let Some(parent) = self.parent(el) else { return false };
        self.touch(el);
        self.touch(parent);
        self.register_child_removing(el);
        self.detach(el);
        self.register_children_change(parent);
        let mut stack = alloc::vec![el.index];
        while let Some(index) = stack.pop() {
            let slot = &mut self.slots[index as usize];
            let mut child = slot.first;
            if let Some(params) = slot.params.take() {
                self.params.release(params);
            }
            self.nodes[index as usize] = None;
            self.free.push(index);
            while child != NONE {
                stack.push(child);
                child = self.slots[child as usize].next;
            }
        }
        true
    }

    /// Gives `el` new layout parameters. `false` when it is not in the tree.
    pub(crate) fn set_params(&mut self, el: El, params: LayoutParams) -> bool {
        let Some(id) = self.slot(el).and_then(|slot| slot.params) else { return false };
        let old = *self.params.get(id);
        if old == params {
            return true;
        }
        self.slots[el.index as usize].params = Some(self.params.replace(id, &params));
        if old.node.disabled != params.node.disabled {
            let above = self.parent(el).and_then(|parent| self.slot(parent)).is_some_and(|slot| slot.hidden);
            self.set_hidden(el, above);
        }
        self.register_node_change(el, &old);
        self.touch_own(el);
        true
    }

    /// Keeps `el`'s layout parameters as the scene resolved them
    /// (`Graph::take_resolved`): `set_params` without telling the scene
    /// again.
    pub(crate) fn keep_params(&mut self, el: El, params: LayoutParams) {
        let Some(id) = self.slot(el).and_then(|slot| slot.params) else { return };
        let old = *self.params.get(id);
        if old == params {
            return;
        }
        self.slots[el.index as usize].params = Some(self.params.replace(id, &params));
        if old.node.disabled != params.node.disabled {
            let above = self.parent(el).and_then(|parent| self.slot(parent)).is_some_and(|slot| slot.hidden);
            self.set_hidden(el, above);
        }
        self.register_node_change(el, &old);
    }

    /// Records that what the scene resolves `el` from changed (its style,
    /// its scroll axes, its anchor: `scene::Resolved`).
    pub(crate) fn own_changed(&mut self, el: El) {
        if self.contains(el) {
            self.touch_own(el);
        }
    }

    /// Records that `el`'s text or other content changed: it is measured
    /// again.
    pub(crate) fn content_changed(&mut self, el: El) {
        if self.contains(el) {
            self.register_content_change(el);
            self.touch_own(el);
        }
    }

    /// Lays the tree out in `window`, reevaluating what the edits since the
    /// last solve reach.
    pub(crate) fn solve(&mut self, window: Xy<Lu>) -> Result<BatchLayoutStats, BatchLayoutError> {
        if let Some(stats) = self.flat_solve(window) { return Ok(stats); }
        self.scene_solved = false;
        self.solve_layout_incremental(window)
    }

    /// Takes rectangles another engine laid out (the scene's pass): the
    /// elements whose rectangle changed. A subtree the scene left out moved
    /// with its root: each such root moves its descendants by as much,
    /// ancestors first, so a descendant reported too ends where reported.
    pub(crate) fn publish(&mut self, mut rects: Vec<(El, XyRect)>) -> BatchLayoutStats {
        let computed = rects.len();
        self.scene_solved = true;
        rects.sort_by_cached_key(|(el, _)| self.depth(*el));
        let mut below = Vec::new();
        for (el, rect) in rects {
            if let Some(old) = self.output_rect(el) {
                let by = (rect.x[0] - old.x[0], rect.y[0] - old.y[0]);
                if by != (Lu::ZERO, Lu::ZERO) {
                    let whole = super::frame::whole_px(by);
                    self.move_below(el, by, whole.is_none(), &mut below);
                    if let Some(px) = whole { self.carried.push((el, px)); }
                }
            }
            TreeAdapter::write_output_rect(self, el, rect, rect);
        }
        BatchLayoutStats { computed, ..BatchLayoutStats::default() }
    }

    /// How many ancestors `el` has.
    fn depth(&self, el: El) -> u32 {
        let mut d = 0;
        let mut at = self.parent(el);
        while let Some(p) = at { d += 1; at = self.parent(p); }
        d
    }

    /// Moves `el`'s descendants' rectangles by `by` (`stack`: scratch),
    /// noting them as moved for paint when `note`.
    fn move_below(&mut self, el: El, by: (Lu, Lu), note: bool, stack: &mut Vec<u32>) {
        // By slot links: every slot reached is a live descendant.
        let Some(first) = self.slot(el).and_then(|slot| Slot::link(slot.first)) else { return };
        stack.clear();
        stack.push(first);
        while let Some(i) = stack.pop() {
            let slot = &self.slots[i as usize];
            if let Some(next) = Slot::link(slot.next) { stack.push(next); }
            if let Some(first) = Slot::link(slot.first) { stack.push(first); }
            if slot.published {
                let generation = slot.generation;
                let at = &mut self.rects[i as usize];
                *at = XyRect::new([at.x[0] + by.0, at.x[1] + by.0], [at.y[0] + by.1, at.y[1] + by.1]);
                if note { self.moved.push(El { index: i, generation }); }
            }
        }
    }

    /// Passes craft_flat laid out, and passes craft_layout did instead
    /// (`flat`); `None` where craft_flat does not lay the store out.
    pub fn flat_passes(&self) -> Option<(u64, u64)> {
        self.flat.as_ref().map(|f| (f.flat_passes, f.fallback_passes))
    }

    /// The device pixels per logical pixel that rectangles snap to; `None`
    /// for no snapping.
    pub(crate) fn set_pixel_scale(&mut self, scale: Option<PixelScale>) {
        if let Some(f) = &mut self.flat { f.scale = scale.map(|s| s.get().units()); }
        self.layout.set_pixel_scale(scale);
    }

    /// The elements whose rectangle changed, or appeared, since the last
    /// call, possibly repeated.
    pub(crate) fn take_moved(&mut self) -> Vec<El> {
        core::mem::take(&mut self.moved)
    }

    /// The elements among `take_moved`'s that carried their subtree
    /// (`carried`), taken.
    pub(crate) fn take_carried(&mut self) -> Vec<(El, (i32, i32))> {
        core::mem::take(&mut self.carried)
    }

    /// Starts (or stops) recording edits for a mirror (`take_touched`).
    pub(crate) fn record_touches(&mut self, on: bool) {
        self.touched = on.then(Default::default);
    }

    /// The elements edited since the last call (`record_touches`).
    pub(crate) fn take_touched(&mut self) -> (Vec<El>, Vec<El>) {
        self.touched.as_mut().map(core::mem::take).unwrap_or_default()
    }

    /// Notes an edit to `el` for the mirror, if one is recording.
    #[inline]
    /// Records that `el`'s own style or content changed, not its links.
    fn touch_own(&mut self, el: El) {
        if let Some(t) = &mut self.touched { t.1.push(el); }
        if let Some(f) = &mut self.flat { f.touched.push(el); }
    }

    fn touch(&mut self, el: El) {
        if let Some(t) = &mut self.touched { t.0.push(el); }
        if let Some(f) = &mut self.flat { f.touched.push(el); }
    }

    /// Links detached `el` under `parent`, before `before` or last.
    fn attach(&mut self, el: El, parent: El, before: Option<El>) {
        let (i, p) = (el.index, parent.index);
        let next = before.map_or(NONE, |before| before.index);
        let prev = if next == NONE { self.slots[p as usize].last } else { self.slots[next as usize].prev };
        let slot = &mut self.slots[i as usize];
        slot.parent = p;
        slot.next = next;
        slot.prev = prev;
        if prev == NONE { self.slots[p as usize].first = i; } else { self.slots[prev as usize].next = i; }
        if next == NONE { self.slots[p as usize].last = i; } else { self.slots[next as usize].prev = i; }
    }

    /// Unlinks `el` from its parent.
    fn detach(&mut self, el: El) {
        let slot = &self.slots[el.index as usize];
        let (p, prev, next) = (slot.parent, slot.prev, slot.next);
        if prev == NONE { self.slots[p as usize].first = next; } else { self.slots[prev as usize].next = next; }
        if next == NONE { self.slots[p as usize].last = prev; } else { self.slots[next as usize].prev = prev; }
        let slot = &mut self.slots[el.index as usize];
        slot.parent = NONE;
        slot.prev = NONE;
        slot.next = NONE;
    }

    /// Marks `el`'s subtree hidden as its own parameters and `above` (an
    /// ancestor is disabled) say.
    fn set_hidden(&mut self, el: El, above: bool) {
        let mut stack = alloc::vec![(el.index, above)];
        while let Some((index, above)) = stack.pop() {
            let slot = &mut self.slots[index as usize];
            let Some(params) = slot.params else { continue };
            let hidden = above || self.params.get(params).node.disabled;
            slot.hidden = hidden;
            let mut child = slot.first;
            while child != NONE {
                stack.push((child, hidden));
                child = self.slots[child as usize].next;
            }
        }
    }

    /// Where grid `el`'s tracks are after the last solve.
    pub(crate) fn grid_geometry(&self, el: El) -> Option<craft_layout::GridGeometry> {
        self.slot(el)?;
        if self.scene_solved { return super::scene::grid_geometry(el); }
        self.layout.grid_geometry(self, el)
    }

    /// The cell grid child `el` was placed in, `[column, row]`.
    pub(crate) fn grid_cell(&self, el: El) -> Option<[u32; 2]> {
        self.slot(el)?;
        if self.scene_solved { return super::scene::grid_cell(el); }
        self.layout.grid_cell(self, el)
    }

    /// What the solved layout says about `el`: overflow and its wrap line.
    /// `facts`' `overflowing` alone.
    pub(crate) fn overflowing(&self, el: El) -> [bool; 2] {
        if self.flat.is_some() || self.scene_solved { return flat::overflowing(self, el).unwrap_or_default(); }
        self.facts(el).map_or([false; 2], |facts| facts.overflowing)
    }

    pub(crate) fn facts(&self, el: El) -> Option<craft_layout::LayoutFacts> {
        self.layout(el)?;
        // craft_flat's passes leave craft_layout's records behind: the
        // facts come from the rectangles alone.
        if self.flat.is_some() || self.scene_solved { return flat::facts(self, el); }
        self.layout.layout_facts(self, el)
    }
}

/// The bytes of one element's record in the tree (links, params id,
/// ticket), for the census.
pub(crate) const SLOT_BYTES: usize = core::mem::size_of::<Slot>();

impl TreeAdapter for Elements {
    type NodeId = El;

    fn root(&self) -> El {
        Elements::root(self)
    }
    fn parent(&self, i: El) -> Option<El> {
        Elements::parent(self, i)
    }
    fn first_child(&self, i: El) -> Option<El> {
        Elements::first_child(self, i)
    }
    fn next_sibling(&self, i: El) -> Option<El> {
        Elements::next_sibling(self, i)
    }
    fn previous_sibling(&self, i: El) -> Option<El> {
        Elements::prev_sibling(self, i)
    }
    fn node_layout_params(&self, i: El) -> &LayoutParams {
        Elements::params(self, i).unwrap_or(&LayoutParams::DEFAULT)
    }
    // Solved only incrementally: the scheduler keeps its own records.
    fn node_layout_data(&self, _: El) -> &NodeLayoutData {
        &NO_RECORD
    }
    fn node_layout_data_mut(&mut self, _: El) -> &mut NodeLayoutData {
        unreachable!("the element tree is solved only incrementally")
    }
    fn layout_ticket(&self, i: El) -> u64 {
        self.slot(i).map_or(0, |slot| slot.ticket)
    }
    fn set_layout_ticket(&mut self, i: El, ticket: u64) {
        if self.slot(i).is_some() {
            self.slots[i.index as usize].ticket = ticket;
        }
    }
    fn layout_data(&mut self) -> &mut LayoutData<El> {
        &mut self.layout
    }
    fn measure_text_width(&mut self, i: El) -> Lu {
        self.context(i).map_or(Lu::ZERO, |node| node.text_size(None).x)
    }
    fn measure_text_min_width(&mut self, i: El) -> Lu {
        self.context(i).map_or(Lu::ZERO, Node::text_min_width)
    }
    fn measure_text_height(&mut self, i: El, wrap_width: Option<Lu>) -> Lu {
        self.context(i).map_or(Lu::ZERO, |node| node.text_size(wrap_width).y)
    }
    fn write_output_rect(&mut self, i: El, rect: XyRect, _local: XyRect) {
        if self.slot(i).is_none() {
            return;
        }
        let slot = &mut self.slots[i.index as usize];
        let at = &mut self.rects[i.index as usize];
        if !slot.published || !same_bits(at, &rect) {
            slot.published = true;
            *at = rect;
            self.moved.push(i);
        }
    }
    fn retains_output_rects(&self) -> bool {
        true
    }
    fn output_rect(&self, i: El) -> Option<XyRect> {
        let slot = self.slot(i)?;
        slot.published.then(|| self.rects[i.index as usize])
    }
}

/// A view of an element of a borrowed tree.
#[derive(Clone, Copy)]
pub(crate) struct ElView<'a> {
    tree: &'a Elements,
    el: El,
}

impl PartialEq for ElView<'_> {
    fn eq(&self, other: &Self) -> bool {
        core::ptr::eq(self.tree, other.tree) && self.el == other.el
    }
}

impl<'a> ElView<'a> {
    pub(crate) fn id(&self) -> El {
        self.el
    }
    pub(crate) fn params(&self) -> &'a LayoutParams {
        self.tree.params(self.el).unwrap_or(&LayoutParams::DEFAULT)
    }
    pub(crate) fn context(&self) -> Option<&'a Node> {
        self.tree.context(self.el)
    }
    pub(crate) fn layout(&self) -> Option<XyRect> {
        self.tree.layout(self.el)
    }
    fn view(&self, el: Option<El>) -> Option<ElView<'a>> {
        Some(ElView { tree: self.tree, el: el? })
    }
    pub(crate) fn parent(&self) -> Option<ElView<'a>> {
        self.view(self.tree.parent(self.el))
    }
    pub(crate) fn first_child(&self) -> Option<ElView<'a>> {
        self.view(self.tree.first_child(self.el))
    }
    pub(crate) fn last_child(&self) -> Option<ElView<'a>> {
        self.view(self.tree.last_child(self.el))
    }
    pub(crate) fn next_sibling(&self) -> Option<ElView<'a>> {
        self.view(self.tree.next_sibling(self.el))
    }
    pub(crate) fn prev_sibling(&self) -> Option<ElView<'a>> {
        self.view(self.tree.prev_sibling(self.el))
    }
    pub(crate) fn children(&self) -> impl Iterator<Item = ElView<'a>> + use<'a> {
        let tree = self.tree;
        tree.children(self.el).map(move |el| ElView { tree, el })
    }
    pub(crate) fn grid_geometry(&self) -> Option<craft_layout::GridGeometry> {
        self.tree.grid_geometry(self.el)
    }
    pub(crate) fn grid_cell(&self) -> Option<[u32; 2]> {
        self.tree.grid_cell(self.el)
    }
    pub(crate) fn facts(&self) -> Option<craft_layout::LayoutFacts> {
        self.tree.facts(self.el)
    }
}

/// Whether two rectangles are the same to the bit.
fn same_bits(a: &XyRect, b: &XyRect) -> bool {
    a.x == b.x && a.y == b.y
}
