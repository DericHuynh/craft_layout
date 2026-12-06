//! The batch scheduler for trees supplied through [`TreeAdapter`].
//!
//! The scheduler addresses nodes by [`NodeKey`]. A custom tree's IDs are given
//! keys of their own: each node's [`NodeLayoutData`] holds a ticket naming its
//! slot in a table that maps back to the ID. Keys are assigned before every
//! capture, which walks the live tree anyway, and slots of nodes that left
//! the tree are reused under a new version.

use crate::NodeParams;
#[allow(unused_imports)]
use crate::Lu;
#[allow(unused_imports)]
use alloc::{boxed::Box, vec::Vec};
use super::NodeKey;
use super::batch::{self, BatchLayoutError, BatchLayoutStats, MemoSource, Records, Splice, Tail};
use crate::declarations::{LayoutParams, Xy, XyRect};
use crate::{ContentMeasureInput, FreePlacementError, LayoutData, LayoutWarning, NodeLayoutData, SameInput, TreeAdapter};
use super::arena::ArenaKey;

/// The scheduler state of a custom tree, kept in its [`LayoutData`].
#[derive(Default)]
pub(crate) struct AdapterSlot<I>(Option<Box<AdapterState<I>>>);

impl<I> AdapterSlot<I> {
    pub(crate) const fn new() -> Self {
        Self(None)
    }
}

// A copied `LayoutData` starts without scheduler state.
impl<I> Clone for AdapterSlot<I> {
    fn clone(&self) -> Self {
        Self(None)
    }
}

impl<I> core::fmt::Debug for AdapterSlot<I> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(if self.0.is_some() { "AdapterSlot(scheduled)" } else { "AdapterSlot(empty)" })
    }
}

struct AdapterState<I> {
    batch: batch::State,
    keys: Keys<I>,
    data: LayoutData<NodeKey>,
    population: usize,
    phase: Phase,
    /// Remembered measurements, as `LayoutTree` keeps them.
    measures: Measures,
    /// An edit announced before the tree changed (`child_removing`,
    /// `child_moving`), completed by the notice after it.
    staged: Option<Staged<I>>,
    /// Keys of removed nodes, retired once the next solve has seen the
    /// removal (as `LayoutTree` frees its slots then).
    retired: Vec<(NodeKey, I)>,
    /// Whether a node is turned, transformed or keeps clear of corners:
    /// the scheduler reads such nodes on their other axis, and corner
    /// clearances are kept (`clearances`).
    any_turned: bool,
    /// Per key, the node's parameters as the scheduler reads them where
    /// they differ from the tree's own: hidden under a disabled ancestor
    /// (`LayoutTree` keeps that flag in each descendant), or with the
    /// clearance the tree computes for a node that keeps clear of corners
    /// (`LayoutTree::refresh_clearances`).
    overlays: Overlays,
}

/// The nodes' overlays: a 4-byte column by key into the few overlays.
#[derive(Default)]
struct Overlays {
    /// Per key, its overlay's index plus one; 0 for none.
    at: Vec<u32>,
    entries: Vec<Overlay>,
    free: Vec<u32>,
}

impl Overlays {
    fn get(&self, key: NodeKey) -> Option<&Overlay> {
        let at = *self.at.get(key.index())?;
        if at == 0 { None } else { self.entries.get(at as usize - 1) }
    }

    fn set(&mut self, key: NodeKey, overlay: Option<Overlay>) {
        let index = key.index();
        let at = self.at.get(index).copied().unwrap_or(0);
        match (at, overlay) {
            (0, None) => {}
            (0, Some(overlay)) => {
                if self.at.len() <= index { self.at.resize(index + 1, 0); }
                let entry = match self.free.pop() {
                    Some(entry) => { self.entries[entry as usize] = overlay; entry }
                    None => { self.entries.push(overlay); (self.entries.len() - 1) as u32 }
                };
                self.at[index] = entry + 1;
            }
            (at, Some(overlay)) => self.entries[at as usize - 1] = overlay,
            (at, None) => {
                self.at[index] = 0;
                self.free.push(at - 1);
            }
        }
    }
}

/// A node's parameters as the scheduler reads them.
struct Overlay {
    params: LayoutParams,
    /// Under a disabled ancestor.
    hidden: bool,
    /// Its corner clearance, if it keeps clear of corners.
    cleared: Option<Xy<[Lu; 2]>>,
}

impl Overlay {
    /// The overlay of a node whose own parameters are `own`, if it needs one.
    fn of(own: &LayoutParams, hidden: bool, cleared: Option<Xy<[Lu; 2]>>) -> Option<Overlay> {
        if !hidden && cleared.is_none() { return None; }
        let mut params = *own;
        params.node.disabled |= hidden;
        if let Some(clearance) = cleared { params.layout.clearance = clearance; }
        Some(Overlay { params, hidden, cleared })
    }
}

/// An edit announced before it was made.
enum Staged<I> {
    Removal { root: NodeKey, parent: NodeKey, plan: Option<Option<Splice>>, tail: Option<Tail>, keys: Vec<(NodeKey, I)> },
    Move { key: NodeKey, parent: NodeKey, previous: Option<NodeKey>, keeps_insert: bool, retains: bool },
}

/// Which solver published the last view.
#[derive(Clone, Copy, PartialEq)]
enum Phase {
    /// No view was published.
    Never,
    /// A full solve published this window and scale, and nothing was registered since.
    Clean { window: Xy<Lu>, scale: Option<crate::units::Factor> },
    /// A full solve published the view and edits were registered since.
    Edited,
    /// The scheduler published the view.
    Batch,
}

impl<I> Default for AdapterState<I> {
    fn default() -> Self {
        Self {
            batch: batch::State::default(),
            keys: Keys { slots: Vec::new(), free: Vec::new(), mark: 0, fresh: Vec::new() },
            data: LayoutData::new(),
            population: 0,
            phase: Phase::Never,
            measures: Measures::default(),
            staged: None,
            retired: Vec::new(),
            any_turned: false,
            overlays: Overlays::default(),
        }
    }
}

/// Measurements remembered across solves, as `LayoutTree` keeps them:
/// wrapped text heights in one fixed-size table by node, custom content
/// sizes by key. Unwrapped text widths are the scheduler's own (its frame
/// keeps a column of them); min-content widths are measured each time.
struct Measures {
    heights: super::text_measure_cache::Cache,
    contents: super::arena::Column<NodeKey, super::content_cache::Entries>,
}

impl Default for Measures {
    fn default() -> Self {
        Self { heights: super::text_measure_cache::Cache::new::<crate::vec_memory::RustVec>(), contents: Default::default() }
    }
}

impl Measures {
    /// Forgets what was measured for `key`, whose node is `owner`
    /// (`Keys::owner`).
    fn forget(&mut self, key: NodeKey, owner: u64) {
        self.heights.invalidate_node(owner);
        self.contents.remove(key);
    }

    /// Forgets everything (a full solve measured without them).
    fn clear(&mut self) {
        self.heights.clear::<crate::vec_memory::RustVec>();
        self.contents.clear();
    }

    /// Forgets the content sizes of slots `Keys::sync` gave to new nodes
    /// (a new node's heights are under a new owner).
    fn fresh(&mut self, fresh: &mut Vec<u32>) {
        for index in fresh.drain(..) {
            self.contents.remove(NodeKey::from_index(index as usize));
        }
    }
}

/// Measures a node's wrapped text height for the height table.
struct Height<'a, A: TreeAdapter> {
    tree: &'a mut A,
    id: A::NodeId,
}

impl<A: TreeAdapter> super::text_measure_cache::MeasureHeight for Height<'_, A> {
    fn measure_height(&mut self, _: u64, width: u64) -> u64 {
        self.tree.measure_text_height(self.id, Some(Lu::from_bits(width))).to_bits()
    }
}

struct Slot<I> {
    version: u32,
    id: Option<I>,
    mark: u32,
}

pub(crate) struct Keys<I> {
    slots: Vec<Slot<I>>,
    free: Vec<u32>,
    mark: u32,
    /// Slots given to a new node since the last sync's caller reset their
    /// cache.
    fresh: Vec<u32>,
}

impl<I: Copy + Eq> Keys<I> {
    /// The key a ticket names for `id`, if it still names it.
    fn key(&self, ticket: u64, id: I) -> Option<NodeKey> {
        let index = (ticket & 0xffff_ffff) as usize;
        let version = (ticket >> 32) as u32;
        let slot = self.slots.get(index)?;
        (version != 0 && slot.version == version && slot.id == Some(id))
            .then(|| NodeKey::from_index(index))
    }

    fn id(&self, key: NodeKey) -> Option<I> {
        self.slots.get(key.index())?.id
    }

    /// A word naming `key`'s node for as long as it has the key.
    fn owner(&self, key: NodeKey) -> u64 {
        let version = self.slots.get(key.index()).map_or(0, |slot| slot.version);
        (u64::from(version) << 32) | key.index() as u64
    }

    /// Frees `key`'s slot under a new version, if it still names `id`.
    fn retire(&mut self, key: NodeKey, id: I) -> bool {
        let Some(slot) = self.slots.get_mut(key.index()) else { return false };
        if slot.id != Some(id) { return false; }
        slot.id = None;
        slot.version = slot.version.wrapping_add(2) | 1;
        if self.free.try_reserve(1).is_ok() { self.free.push(key.index() as u32); }
        true
    }

    /// Mark `id` live, giving it a key if its ticket does not name it.
    fn keep<A: TreeAdapter<NodeId = I>>(&mut self, tree: &mut A, id: I) -> Result<(), BatchLayoutError> {
        let ticket = tree.layout_ticket(id);
        if self.key(ticket, id).is_some() {
            self.slots[(ticket & 0xffff_ffff) as usize].mark = self.mark;
            return Ok(());
        }
        let index = match self.free.pop() {
            Some(index) => index as usize,
            None => {
                let index = self.slots.len();
                if index > u32::MAX as usize {
                    return Err(BatchLayoutError::Capacity);
                }
                self.slots.try_reserve(1)?;
                // Versions are odd, as the scheduler's slot keys expect.
                self.slots.push(Slot { version: 1, id: None, mark: 0 });
                index
            }
        };
        let slot = &mut self.slots[index];
        slot.id = Some(id);
        slot.mark = self.mark;
        self.fresh.try_reserve(1)?;
        self.fresh.push(index as u32);
        tree.set_layout_ticket(id, (u64::from(slot.version) << 32) | index as u64);
        Ok(())
    }

    /// Key every live node and retire the slots of nodes that left the tree.
    /// Returns the live population.
    fn sync<A: TreeAdapter<NodeId = I>>(&mut self, tree: &mut A) -> Result<usize, BatchLayoutError> {
        self.sync_inner(tree)
    }

    fn sync_inner<A: TreeAdapter<NodeId = I>>(&mut self, tree: &mut A) -> Result<usize, BatchLayoutError> {
        self.mark = self.mark.wrapping_add(1);
        if self.mark == 0 {
            for slot in &mut self.slots {
                slot.mark = 0;
            }
            self.mark = 1;
        }
        let mut population = 0;
        let mut next = Some(tree.root());
        while let Some(id) = next {
            self.keep(tree, id)?;
            population += 1;
            next = following(tree, id);
        }
        for (index, slot) in self.slots.iter_mut().enumerate() {
            if slot.id.is_some() && slot.mark != self.mark {
                slot.id = None;
                slot.version = slot.version.wrapping_add(2) | 1;
                self.free.try_reserve(1)?;
                self.free.push(index as u32);
            }
        }
        Ok(population)
    }
}

/// How the core names a tree's nodes with the scheduler's keys.
pub(crate) trait KeySpace<A: TreeAdapter> {
    /// The tree's own parameters already hide what is under a disabled
    /// ancestor (as `LayoutTree` keeps them), so the core keeps no hidden
    /// overlays for it.
    const HIDES_INHERITED: bool = false;
    fn key(keys: &Keys<A::NodeId>, tree: &A, id: A::NodeId) -> Option<NodeKey>;
    fn id(keys: &Keys<A::NodeId>, tree: &A, key: NodeKey) -> Option<A::NodeId>;
    /// A word naming `key`'s node for as long as it has the key.
    fn owner(keys: &Keys<A::NodeId>, tree: &A, key: NodeKey) -> u64;
    /// Gives every node of the tree a key: the population.
    fn sync(keys: &mut Keys<A::NodeId>, tree: &mut A) -> Result<usize, BatchLayoutError>;
    /// Gives `id` a key if it has none.
    fn keep(keys: &mut Keys<A::NodeId>, tree: &mut A, id: A::NodeId) -> Result<(), BatchLayoutError>;
    /// Frees `key` once the scheduler has seen its node's removal; whether
    /// it named `id`.
    fn retire(keys: &mut Keys<A::NodeId>, key: NodeKey, id: A::NodeId) -> bool;
    /// More than any key's index.
    fn bound(keys: &Keys<A::NodeId>, tree: &A) -> usize;
}

/// Keys for any tree: a table of the tree's IDs, each node holding its
/// ticket to its slot (`TreeAdapter::layout_ticket`).
pub(crate) struct Ticketed;

impl<A: TreeAdapter> KeySpace<A> for Ticketed {
    #[inline]
    fn key(keys: &Keys<A::NodeId>, tree: &A, id: A::NodeId) -> Option<NodeKey> {
        keys.key(tree.layout_ticket(id), id)
    }
    #[inline]
    fn id(keys: &Keys<A::NodeId>, _: &A, key: NodeKey) -> Option<A::NodeId> {
        keys.id(key)
    }
    fn owner(keys: &Keys<A::NodeId>, _: &A, key: NodeKey) -> u64 {
        keys.owner(key)
    }
    fn sync(keys: &mut Keys<A::NodeId>, tree: &mut A) -> Result<usize, BatchLayoutError> {
        keys.sync(tree)
    }
    fn keep(keys: &mut Keys<A::NodeId>, tree: &mut A, id: A::NodeId) -> Result<(), BatchLayoutError> {
        keys.keep(tree, id)
    }
    fn retire(keys: &mut Keys<A::NodeId>, key: NodeKey, id: A::NodeId) -> bool {
        keys.retire(key, id)
    }
    fn bound(keys: &Keys<A::NodeId>, _: &A) -> usize {
        keys.slots.len() + 1
    }
}

/// The node after `id` in preorder.
fn following<A: TreeAdapter>(tree: &A, id: A::NodeId) -> Option<A::NodeId> {
    if let Some(child) = tree.first_child(id) {
        return Some(child);
    }
    let mut at = Some(id);
    while let Some(node) = at {
        if let Some(sibling) = tree.next_sibling(node) {
            return Some(sibling);
        }
        at = tree.parent(node);
    }
    None
}

const ABSENT: LayoutParams = LayoutParams { node: NodeParams { disabled: true, ..LayoutParams::DEFAULT.node }, ..LayoutParams::DEFAULT };

/// The custom tree as the scheduler sees it, addressed by key.
struct Bridge<'a, A: TreeAdapter, K: KeySpace<A>> {
    tree: &'a mut A,
    keys: &'a Keys<A::NodeId>,
    overlays: &'a Overlays,
    data: &'a mut LayoutData<NodeKey>,
    measures: &'a mut Measures,
    scratch: NodeLayoutData,
    // A checked solve records the scheduler's view instead of publishing it.
    capture: Option<&'a mut Vec<(A::NodeId, XyRect, XyRect)>>,
    space: core::marker::PhantomData<K>,
}

impl<A: TreeAdapter, K: KeySpace<A>> Bridge<'_, A, K> {
    #[inline(always)]
    fn key(&self, id: A::NodeId) -> NodeKey {
        K::key(self.keys, self.tree, id).unwrap_or(NodeKey::from_index(u32::MAX as usize - 1))
    }

    #[inline(always)]
    fn id(&self, key: NodeKey) -> Option<A::NodeId> {
        K::id(self.keys, self.tree, key)
    }
}

impl<A: TreeAdapter, K: KeySpace<A>> TreeAdapter for Bridge<'_, A, K> {
    type NodeId = NodeKey;

    #[inline(always)]
    fn root(&self) -> NodeKey {
        self.key(self.tree.root())
    }
    #[inline(always)]
    fn parent(&self, i: NodeKey) -> Option<NodeKey> {
        Some(self.key(self.tree.parent(self.id(i)?)?))
    }
    #[inline(always)]
    fn first_child(&self, i: NodeKey) -> Option<NodeKey> {
        Some(self.key(self.tree.first_child(self.id(i)?)?))
    }
    #[inline(always)]
    fn next_sibling(&self, i: NodeKey) -> Option<NodeKey> {
        Some(self.key(self.tree.next_sibling(self.id(i)?)?))
    }
    #[inline(always)]
    fn previous_sibling(&self, i: NodeKey) -> Option<NodeKey> {
        Some(self.key(self.tree.previous_sibling(self.id(i)?)?))
    }
    #[inline(always)]
    fn stack_units(&self, i: NodeKey, vertical: bool) -> Option<i128> {
        self.tree.stack_units(self.id(i)?, vertical)
    }
    #[inline(always)]
    fn node_layout_params(&self, i: NodeKey) -> &LayoutParams {
        if let Some(overlay) = self.overlays.get(i) && self.id(i).is_some() {
            return &overlay.params;
        }
        match self.id(i) {
            Some(id) => self.tree.node_layout_params(id),
            None => &ABSENT,
        }
    }
    // The scheduler keeps its records in its frame: as `LayoutTree`, the
    // tree's own records are not read.
    #[inline(always)]
    fn node_layout_data(&self, _: NodeKey) -> &NodeLayoutData { &self.scratch }
    #[inline(always)]
    fn node_layout_data_mut(&mut self, _: NodeKey) -> &mut NodeLayoutData { &mut self.scratch }
    #[inline(always)]
    fn layout_data(&mut self) -> &mut LayoutData<NodeKey> {
        self.data
    }
    // Measurements depend only on the node, its input and its content, so a
    // remembered result stands in for a call until the content changes.
    #[inline(always)]
    fn measure_text_width(&mut self, i: NodeKey) -> Lu {
        self.id(i).map_or(Lu::ZERO, |id| self.tree.measure_text_width(id))
    }
    fn measure_text_min_width(&mut self, i: NodeKey) -> Lu {
        self.id(i).map_or(Lu::ZERO, |id| self.tree.measure_text_min_width(id))
    }
    fn measure_text_height(&mut self, i: NodeKey, wrap_width: Option<Lu>) -> Lu {
        let Some(id) = self.id(i) else { return Lu::ZERO };
        let Some(width) = wrap_width else { return self.tree.measure_text_height(id, None) };
        let owner = K::owner(self.keys, self.tree, i);
        let mut height = Height { tree: &mut *self.tree, id };
        Lu::from_bits(self.measures.heights.query::<crate::vec_memory::RustVec, _>(owner, width.to_bits(), &mut height))
    }
    fn measure_content(&mut self, i: NodeKey, input: ContentMeasureInput) -> Xy<Lu> {
        let Some(id) = self.id(i) else { return Xy::new_symm(Lu::ZERO) };
        let key = super::content_cache::key(&input);
        if let Some(size) = self.measures.contents.get(i).and_then(|entries| entries.find(key)) {
            return size;
        }
        let size = self.tree.measure_content(id, input);
        if let Some(entries) = self.measures.contents.entry(i, super::content_cache::Entries::default) { entries.remember(key, size); }
        size
    }
    #[inline(always)]
    fn write_output_rect(&mut self, i: NodeKey, rect: XyRect, local_rect: XyRect) {
        let Some(id) = self.id(i) else { return };
        if let Some(view) = &mut self.capture {
            view.push((id, rect, local_rect));
            return;
        }
        self.tree.write_output_rect(id, rect, local_rect);
    }
    #[inline(always)]
    fn retains_output_rects(&self) -> bool {
        self.tree.retains_output_rects()
    }
    #[inline(always)]
    fn stack_leaf_count_hint(&self, i: NodeKey) -> u32 {
        self.id(i).map_or(0, |id| self.tree.stack_leaf_count_hint(id))
    }
    fn first_stack_population_hint(&self) -> u32 {
        self.tree.first_stack_population_hint()
    }
    fn layout_warning(&mut self, warning: LayoutWarning<NodeKey>) {
        let root = self.tree.root();
        let warning = warning.map_node(|key| self.id(key).unwrap_or(root));
        self.tree.layout_warning(warning);
    }
}

impl<A: TreeAdapter, K: KeySpace<A>> MemoSource for Bridge<'_, A, K> {
    // A tree that keeps its rectangles reads them back
    // (`TreeAdapter::output_rect`), so a viewport's work can be reused.
    fn batch_rectangle(&self, key: NodeKey) -> Option<XyRect> {
        if !self.tree.retains_output_rects() { return None; }
        self.tree.output_rect(self.id(key)?)
    }
    fn restore_batch_rectangle(&mut self, key: NodeKey, rectangle: XyRect) {
        let Some(id) = self.id(key) else { return };
        // Its rectangle in its parent's, as a solve writes it.
        let origin = self.tree.parent(id).and_then(|parent| self.tree.output_rect(parent));
        let local = match origin {
            Some(parent) => XyRect { x: rectangle.x.map(|edge| edge - parent.x[0]), y: rectangle.y.map(|edge| edge - parent.y[0]) },
            None => rectangle,
        };
        self.write_output_rect(key, rectangle, local);
    }
}

/// What a full solve measured or wrote for a node.
/// A full solve on the custom tree that logs what it measures, for the
/// scheduler to reuse, and optionally records its view. The solve may
/// replace node records, so measurements are logged by ID and kept by key
/// afterwards.
struct Recorder<'a, A: TreeAdapter> {
    tree: &'a mut A,
    measured: Vec<(A::NodeId, Measured)>,
    view: Option<&'a mut Vec<(A::NodeId, XyRect, XyRect)>>,
}

/// A measurement a full solve made.
enum Measured {
    Height(u64, u64),
    Content(crate::measurement::Request, Xy<Lu>),
}

impl<A: TreeAdapter> TreeAdapter for Recorder<'_, A> {
    type NodeId = A::NodeId;

    fn root(&self) -> A::NodeId { self.tree.root() }
    fn parent(&self, i: A::NodeId) -> Option<A::NodeId> { self.tree.parent(i) }
    fn first_child(&self, i: A::NodeId) -> Option<A::NodeId> { self.tree.first_child(i) }
    fn next_sibling(&self, i: A::NodeId) -> Option<A::NodeId> { self.tree.next_sibling(i) }
    fn node_layout_params(&self, i: A::NodeId) -> &LayoutParams { self.tree.node_layout_params(i) }
    fn node_layout_data(&self, i: A::NodeId) -> &NodeLayoutData { self.tree.node_layout_data(i) }
    fn node_layout_data_mut(&mut self, i: A::NodeId) -> &mut NodeLayoutData { self.tree.node_layout_data_mut(i) }
    fn layout_data(&mut self) -> &mut LayoutData<A::NodeId> { self.tree.layout_data() }
    fn measure_text_width(&mut self, i: A::NodeId) -> Lu { self.tree.measure_text_width(i) }
    fn measure_text_min_width(&mut self, i: A::NodeId) -> Lu { self.tree.measure_text_min_width(i) }
    fn measure_text_height(&mut self, i: A::NodeId, wrap_width: Option<Lu>) -> Lu {
        let height = self.tree.measure_text_height(i, wrap_width);
        if let Some(width) = wrap_width && self.measured.try_reserve(1).is_ok() {
            self.measured.push((i, Measured::Height(width.to_bits(), height.to_bits())));
        }
        height
    }
    fn measure_content(&mut self, i: A::NodeId, input: ContentMeasureInput) -> Xy<Lu> {
        let size = self.tree.measure_content(i, input);
        if self.measured.try_reserve(1).is_ok() {
            self.measured.push((i, Measured::Content(super::content_cache::key(&input), size)));
        }
        size
    }
    fn write_output_rect(&mut self, i: A::NodeId, rect: XyRect, local_rect: XyRect) {
        if let Some(view) = &mut self.view { view.push((i, rect, local_rect)); }
        self.tree.write_output_rect(i, rect, local_rect);
    }
    fn retains_output_rects(&self) -> bool { self.tree.retains_output_rects() }
    fn stack_leaf_count_hint(&self, i: A::NodeId) -> u32 { self.tree.stack_leaf_count_hint(i) }
    fn first_stack_population_hint(&self) -> u32 { self.tree.first_stack_population_hint() }
    fn layout_warning(&mut self, warning: LayoutWarning<A::NodeId>) { self.tree.layout_warning(warning) }
}

fn take_state<A: TreeAdapter>(tree: &mut A) -> Box<AdapterState<A::NodeId>> {
    core::mem::take(&mut tree.layout_data().adapter.0).unwrap_or_default()
}

fn put_state<A: TreeAdapter>(tree: &mut A, state: Box<AdapterState<A::NodeId>>) {
    tree.layout_data().adapter.0 = Some(state);
}

/// Run the full solver on the custom tree. The scheduler's frame is left as
/// it is.
fn full_solve<A: TreeAdapter, K: KeySpace<A>>(
    tree: &mut A,
    state: &mut AdapterState<A::NodeId>,
    window: Xy<Lu>,
    view: Option<&mut Vec<(A::NodeId, XyRect, XyRect)>>,
) {
    let synced = K::sync(&mut state.keys, tree).is_ok();
    state.measures.fresh(&mut state.keys.fresh);
    // The solve may replace node records, tickets included. Keep them by
    // preorder position, which the solve does not change.
    let mut tickets = Vec::new();
    let mut next = Some(tree.root());
    while let Some(id) = next {
        if tickets.try_reserve(1).is_err() { break; }
        tickets.push(tree.layout_ticket(id));
        next = following(tree, id);
    }
    let mut recorder = Recorder { tree: &mut *tree, measured: Vec::new(), view };
    crate::full_layout::run_owned::<_, crate::vec_memory::RustVec>(&mut recorder, Xy::new(window.x, window.y));
    let measured = recorder.measured;
    let mut next = Some(tree.root());
    for &ticket in &tickets {
        let Some(id) = next else { break };
        tree.set_layout_ticket(id, ticket);
        next = following(tree, id);
    }
    // Measurements need no registration before a full solve, so only the
    // fresh ones are kept.
    state.measures.clear();
    if synced {
        for (id, measured) in measured {
            let Some(key) = key_of::<A, K>(tree, state, id) else { continue };
            match measured {
                Measured::Height(width, bits) => state.measures.heights.remember::<crate::vec_memory::RustVec>(K::owner(&state.keys, tree, key), width, bits),
                Measured::Content(request, size) => {
                    if let Some(entries) = state.measures.contents.entry(key, super::content_cache::Entries::default)
                        && entries.find(request).is_none()
                    {
                        entries.remember(request, size);
                    }
                }
            }
        }
    }
    let scale = tree.layout_data().pixel_scale;
    state.phase = Phase::Clean { window, scale };
}

/// A full solve, which needs no registered edits.
pub(crate) fn solve_full<A: TreeAdapter, K: KeySpace<A>>(tree: &mut A, window: Xy<Lu>) {
    let mut state = take_state(tree);
    full_solve::<A, K>(tree, &mut state, window, None);
    // Edits before a full solve need no registration, so the next
    // incremental solve captures the graph again.
    state.batch = batch::State::default();
    put_state(tree, state);
}

/// Solve with the batch scheduler after registered edits. With `view`, the
/// scheduler's complete view is recorded instead of published.
fn solve_batch<A: TreeAdapter, K: KeySpace<A>>(
    tree: &mut A,
    state: &mut AdapterState<A::NodeId>,
    window: Xy<Lu>,
    view: Option<&mut Vec<(A::NodeId, XyRect, XyRect)>>,
) -> Result<BatchLayoutStats, BatchLayoutError> {
    if state.batch.needs_capture() {
        // A capture retires the keys of every node that left the tree.
        state.retired.clear();
        state.population = K::sync(&mut state.keys, tree)?;
        state.measures.fresh(&mut state.keys.fresh);
        // What is hidden under a disabled ancestor, as the scheduler reads it.
        let root = tree.root();
        mark_hidden::<A, K>(tree, state, root, false);
        // A tree solved without notices for each node (its first solve)
        // still tells the scheduler whether any node is turned.
        if !state.any_turned {
            let mut next = Some(tree.root());
            while let Some(id) = next {
                if turned(tree.node_layout_params(id)) { state.any_turned = true; break; }
                next = following(tree, id);
            }
        }
    }
    let scale = tree.layout_data().pixel_scale;
    if state.any_turned {
        refresh_clearances::<A, K>(tree, state);
    }
    state.batch.any_turned |= state.any_turned;
    let mut bridge = Bridge::<A, K> {
        tree,
        keys: &state.keys,
        overlays: &state.overlays,
        data: &mut state.data,
        measures: &mut state.measures,
        scratch: NodeLayoutData::new(),
        capture: view,
        space: core::marker::PhantomData,
    };
    let result = state.batch.solve(&mut bridge, state.population, Xy::new(window.x, window.y), scale);
    if result.is_ok() {
        state.phase = Phase::Batch;
        // The scheduler has seen every removal: their keys may be reused.
        for (key, id) in core::mem::take(&mut state.retired) {
            if !K::retire(&mut state.keys, key, id) { continue; }
            state.measures.contents.remove(key);
            state.overlays.set(key, None);
        }
    }
    result
}

/// Whether `params` makes its node read on its other axis, or keep clear
/// of corners (`LayoutTree::any_turned`).
fn turned(params: &LayoutParams) -> bool {
    params.reframed() || params.layout.containment.avoids_corners() || params.layout.contour_spacing
}

/// A node with no content of its own, filling or sharing its parent along
/// an axis: it runs to the edges (`LayoutTree::band`).
fn band(p: &LayoutParams) -> bool {
    let spans = |size: crate::Size| matches!(size, crate::Size::Fill | crate::Size::Frac(_));
    matches!(p.measure.text, crate::TextContent::None) && matches!(p.measure.custom, crate::ContentMeasure::None)
        && (spans(p.rules.size.x) || spans(p.rules.size.y))
}

/// The corner clearance of a node that keeps clear of corners: the least
/// padding of its in-flow children on each side (`LayoutTree::clearance_of`).
fn clearance_of<A: TreeAdapter>(tree: &A, id: A::NodeId, params: &LayoutParams) -> Xy<[Lu; 2]> {
    let none = Xy { x: [Lu::ZERO; 2], y: [Lu::ZERO; 2] };
    if !matches!(params.measure.text, crate::TextContent::None) || !matches!(params.measure.custom, crate::ContentMeasure::None) || params.measure.image.is_some() {
        return none;
    }
    let mut least = Xy { x: [Lu::INFINITY; 2], y: [Lu::INFINITY; 2] };
    let mut any = false;
    let mut child = tree.first_child(id);
    while let Some(c) = child {
        let p = tree.node_layout_params(c);
        if !p.node.disabled && !p.item.free_placement {
            any = true;
            let own = if p.reframed() {
                none
            } else if tree.first_child(c).is_none() && (p.measure.image.is_some() || band(p)) {
                Xy { x: [Lu::INFINITY; 2], y: [Lu::INFINITY; 2] }
            } else {
                let pad = |v: Lu| if v > Lu::ZERO { v } else { Lu::ZERO };
                Xy { x: p.rules.padding.x.map(pad), y: p.rules.padding.y.map(pad) }
            };
            for s in 0..2 {
                least.x[s] = least.x[s].min(own.x[s]);
                least.y[s] = least.y[s].min(own.y[s]);
            }
        }
        child = tree.next_sibling(c);
    }
    if any { least } else { none }
}

/// The parameters the scheduler reads for `id`.
fn effective<A: TreeAdapter, K: KeySpace<A>>(tree: &A, state: &AdapterState<A::NodeId>, id: A::NodeId) -> LayoutParams {
    match key_of::<A, K>(tree, state, id).and_then(|key| state.overlays.get(key)) {
        Some(overlay) => overlay.params,
        _ => *tree.node_layout_params(id),
    }
}

/// Marks `root`'s subtree hidden or not under its ancestors, `inherited`
/// being whether an ancestor of `root` is disabled.
fn mark_hidden<A: TreeAdapter, K: KeySpace<A>>(tree: &A, state: &mut AdapterState<A::NodeId>, root: A::NodeId, inherited: bool) {
    if K::HIDES_INHERITED { return; }
    let mut stack = alloc::vec![(root, inherited)];
    while let Some((id, hidden)) = stack.pop() {
        let own = *tree.node_layout_params(id);
        if let Some(key) = key_of::<A, K>(tree, state, id) {
            let cleared = state.overlays.get(key).and_then(|overlay| overlay.cleared);
            state.overlays.set(key, Overlay::of(&own, hidden, cleared));
        }
        let below = hidden || own.node.disabled;
        let mut child = tree.first_child(id);
        while let Some(c) = child {
            stack.push((c, below));
            child = tree.next_sibling(c);
        }
    }
}

/// Whether an ancestor of `id` is disabled.
fn under_disabled<A: TreeAdapter>(tree: &A, id: A::NodeId) -> bool {
    let mut at = tree.parent(id);
    while let Some(p) = at {
        if tree.node_layout_params(p).node.disabled { return true; }
        at = tree.parent(p);
    }
    false
}

/// Keeps each corner-avoiding node's clearance as its children's padding
/// says, reporting a changed one as a layout edit (as `LayoutTree` does
/// before each solve).
fn refresh_clearances<A: TreeAdapter, K: KeySpace<A>>(tree: &mut A, state: &mut AdapterState<A::NodeId>) {
    let mut next = Some(tree.root());
    while let Some(id) = next {
        next = following(tree, id);
        let own = *tree.node_layout_params(id);
        let Some(key) = key_of::<A, K>(tree, state, id) else { continue };
        let old = effective::<A, K>(tree, state, id);
        let kept = state.overlays.get(key);
        let hidden = kept.is_some_and(|overlay| overlay.hidden);
        if !own.layout.containment.avoids_corners() {
            if kept.is_some_and(|overlay| overlay.cleared.is_some()) { state.overlays.set(key, Overlay::of(&own, hidden, None)); }
            continue;
        }
        let clearance = clearance_of(tree, id, &own);
        state.overlays.set(key, Overlay::of(&own, hidden, Some(clearance)));
        if !clearance.same_input(&old.layout.clearance) {
            let new = effective::<A, K>(tree, state, id);
            let parts = crate::incremental::Parts::differing(&old, &new, crate::incremental::Parts::ALL);
            if !parts.is_empty() { state.batch.parameters_changed(key, &old, &new, parts); }
        }
    }
}

/// A custom tree's links by key, for recording structural edits.
struct KeyLinks<'a, A: TreeAdapter, K: KeySpace<A>> {
    tree: &'a A,
    keys: &'a Keys<A::NodeId>,
    space: core::marker::PhantomData<K>,
}

impl<A: TreeAdapter, K: KeySpace<A>> KeyLinks<'_, A, K> {
    fn key(&self, id: A::NodeId) -> Option<NodeKey> {
        K::key(self.keys, self.tree, id)
    }
    fn id(&self, key: NodeKey) -> Option<A::NodeId> {
        K::id(self.keys, self.tree, key)
    }
}

impl<A: TreeAdapter, K: KeySpace<A>> Records for KeyLinks<'_, A, K> {
    fn bound(&self) -> usize { K::bound(self.keys, self.tree) }
    fn parent(&self, key: NodeKey) -> Option<NodeKey> { self.key(self.tree.parent(self.id(key)?)?) }
    fn first_child(&self, key: NodeKey) -> Option<NodeKey> { self.key(self.tree.first_child(self.id(key)?)?) }
    fn next_sibling(&self, key: NodeKey) -> Option<NodeKey> { self.key(self.tree.next_sibling(self.id(key)?)?) }
    fn live(&self, key: NodeKey) -> bool { self.id(key).is_some() }
}

/// `root`'s subtree, in preorder.
fn subtree<A: TreeAdapter>(tree: &A, root: A::NodeId) -> Vec<A::NodeId> {
    let mut nodes = Vec::new();
    let mut next = Some(root);
    while let Some(id) = next {
        nodes.push(id);
        next = tree.first_child(id).or_else(|| {
            let mut at = id;
            loop {
                if at == root { return None; }
                if let Some(sibling) = tree.next_sibling(at) { return Some(sibling); }
                at = tree.parent(at)?;
            }
        });
    }
    nodes
}

/// Whether the last full solve's view still stands for `window`.
fn clean<A: TreeAdapter, K: KeySpace<A>>(tree: &mut A, state: &AdapterState<A::NodeId>, window: Xy<Lu>) -> bool {
    let scale = tree.layout_data().pixel_scale;
    matches!(state.phase, Phase::Clean { window: w, scale: s } if w.same_input(&window) && s.same_input(&scale))
}

pub(crate) fn solve_incremental<A: TreeAdapter, K: KeySpace<A>>(
    tree: &mut A,
    window: Xy<Lu>,
) -> Result<BatchLayoutStats, BatchLayoutError> {
    // The scheduler solves the first frame too, capturing its graph.
    let mut state = take_state(tree);
    let result = if clean::<A, K>(tree, &state, window) {
        Ok(BatchLayoutStats::default())
    } else {
        solve_batch::<A, K>(tree, &mut state, window, None)
    };
    put_state(tree, state);
    result
}

/// Solve incrementally, then publish a full solve and compare the two views
/// in output order and exact bits.
pub(crate) fn solve_checked<A: TreeAdapter, K: KeySpace<A>>(
    tree: &mut A,
    window: Xy<Lu>,
) -> Result<BatchLayoutStats, BatchLayoutError> {
    let mut state = take_state(tree);
    if clean::<A, K>(tree, &state, window) {
        // Nothing was registered, so the incremental view is the published
        // one. Compare it, where the tree keeps it (`output_rect`), with a
        // fresh full solve.
        let mut previous = Vec::new();
        let mut next = Some(tree.root());
        while let Some(id) = next {
            previous.push(tree.output_rect(id));
            next = following(tree, id);
        }
        if previous.iter().all(Option::is_none) { previous.clear(); }
        let mut full = Vec::new();
        full_solve::<A, K>(tree, &mut state, window, Some(&mut full));
        let bits = |r: &XyRect| [r.x[0], r.x[1], r.y[0], r.y[1]].map(Lu::to_bits);
        let mut written: Vec<(A::NodeId, XyRect)> = full.iter().map(|&(id, rect, _)| (id, rect)).collect();
        let mut agree = true;
        if !previous.is_empty() {
            let mut next = Some(tree.root());
            let mut at = 0;
            while let Some(id) = next {
                if let Some(index) = written.iter().position(|(w, _)| *w == id) {
                    let (_, rect) = written.swap_remove(index);
                    agree &= previous.get(at).copied().flatten().is_some_and(|old| bits(&old) == bits(&rect));
                }
                at += 1;
                next = following(tree, id);
            }
        }
        put_state(tree, state);
        return if agree { Ok(BatchLayoutStats::default()) } else { Err(BatchLayoutError::CheckMismatch) };
    }
    let mut scheduled = Vec::new();
    // Place every node, so the recorded view is complete.
    state.batch.output_changed();
    let result = solve_batch::<A, K>(tree, &mut state, window, Some(&mut scheduled));
    let mut full = Vec::new();
    // The full solve publishes the reference; keep the scheduler's frame.
    let batch = core::mem::take(&mut state.batch);
    full_solve::<A, K>(tree, &mut state, window, Some(&mut full));
    let stats = match result {
        Ok(stats) => stats,
        Err(error) => {
            put_state(tree, state);
            return Err(error);
        }
    };
    let same = |a: &XyRect, b: &XyRect| {
        a.x.map(Lu::to_bits) == b.x.map(Lu::to_bits) && a.y.map(Lu::to_bits) == b.y.map(Lu::to_bits)
    };
    let agree = scheduled.len() == full.len()
        && scheduled.iter().zip(&full).all(|(a, b)| a.0 == b.0 && same(&a.1, &b.1) && same(&a.2, &b.2));
    if agree {
        // The scheduler's frame matches the published view.
        state.batch = batch;
        state.batch.output_changed();
        state.phase = Phase::Batch;
    }
    put_state(tree, state);
    if agree { Ok(stats) } else { Err(BatchLayoutError::CheckMismatch) }
}

fn key_of<A: TreeAdapter, K: KeySpace<A>>(tree: &A, state: &AdapterState<A::NodeId>, id: A::NodeId) -> Option<NodeKey> {
    K::key(&state.keys, tree, id)
}

fn edited<I>(state: &mut AdapterState<I>) {
    if matches!(state.phase, Phase::Clean { .. }) {
        state.phase = Phase::Edited;
    }
}

pub(crate) fn node_changed<A: TreeAdapter, K: KeySpace<A>>(tree: &mut A, id: A::NodeId, old: &LayoutParams) {
    params_changed::<A, K>(tree, id, old, None);
}

/// [`node_changed`], with the parts that differ when the caller compared
/// them already.
pub(crate) fn params_changed<A: TreeAdapter, K: KeySpace<A>>(tree: &mut A, id: A::NodeId, old: &LayoutParams, known: Option<crate::incremental::Parts>) {
    let mut state = take_state(tree);
    edited(&mut state);
    // A contour-spaced parent's content size reads its children's
    // parameters (`geometry::contour_saving`), not their slots: rebuild.
    // And a per-item one's middle items whether a sibling pulls.
    let contour_parent = tree.parent(id).is_some_and(|parent| {
        let params = tree.node_layout_params(parent);
        params.layout.contour_spacing || params.layout.containment == crate::geometry::Containment::AvoidCornersPerItem
    });
    let key = key_of::<A, K>(tree, &state, id);
    if turned(tree.node_layout_params(id)) { state.any_turned = true; }
    // Most edits: no overlay before or after, so the scheduler reads the
    // tree's own parameters on both sides.
    let overlaid = key.is_some_and(|key| state.overlays.get(key).is_some());
    let hides = !K::HIDES_INHERITED && old.node.disabled != tree.node_layout_params(id).node.disabled;
    if !overlaid && !hides {
        match key {
            Some(key) if !contour_parent => {
                let new = tree.node_layout_params(id);
                let parts = known.unwrap_or_else(|| crate::incremental::Parts::differing(old, new, crate::incremental::Parts::ALL));
                if !parts.is_empty() { state.batch.parameters_changed(key, old, new, parts); }
            }
            _ => state.batch.graph_changed(),
        }
        put_state(tree, state);
        return;
    }
    let new = *tree.node_layout_params(id);
    // The scheduler reads its parameters as the tree's, hidden under a
    // disabled ancestor and with its kept clearance; a change of its own
    // visibility hides or shows its subtree (as `LayoutTree` keeps it).
    let hidden = key_of::<A, K>(tree, &state, id).and_then(|key| state.overlays.get(key)).is_some_and(|o| o.hidden);
    let mut old = *old;
    old.node.disabled |= hidden;
    if let Some(key) = key_of::<A, K>(tree, &state, id) && let Some(kept) = state.overlays.get(key) {
        old.layout.clearance = kept.params.layout.clearance;
    }
    if !K::HIDES_INHERITED && (old.node.disabled != new.node.disabled || hidden) {
        mark_hidden::<A, K>(tree, &mut state, id, hidden);
    } else if let Some(key) = key_of::<A, K>(tree, &state, id) {
        let cleared = state.overlays.get(key).and_then(|overlay| overlay.cleared);
        state.overlays.set(key, Overlay::of(&new, false, cleared));
    }
    let new = effective::<A, K>(tree, &state, id);
    let old = &old;
    match key {
        Some(key) if !contour_parent => {
            let parts = crate::incremental::Parts::differing(old, &new, crate::incremental::Parts::ALL);
            if !parts.is_empty() { state.batch.parameters_changed(key, old, &new, parts); }
        }
        _ => state.batch.graph_changed(),
    }
    put_state(tree, state);
}

pub(crate) fn content_changed<A: TreeAdapter, K: KeySpace<A>>(tree: &mut A, id: A::NodeId) {
    let mut state = take_state(tree);
    edited(&mut state);
    match key_of::<A, K>(tree, &state, id) {
        Some(key) => {
            state.measures.forget(key, K::owner(&state.keys, tree, key));
            state.batch.content_changed(key);
        }
        None => state.batch.graph_changed(),
    }
    put_state(tree, state);
}

pub(crate) fn structure_changed<A: TreeAdapter, K: KeySpace<A>>(tree: &mut A) {
    let mut state = take_state(tree);
    edited(&mut state);
    // A removal announced before: completed here.
    match state.staged.take() {
        Some(Staged::Removal { root, parent, plan, tail, keys }) => {
            state.batch.graph_changed();
            if let Some(tail) = tail { state.batch.record_local_removal(tail); }
            if let Some(plan) = plan { state.batch.record_removal(root, plan); }
            let _ = parent;
            state.population = state.population.saturating_sub(keys.len());
            if state.retired.try_reserve(keys.len()).is_ok() { state.retired.extend(keys); } else { state.batch.graph_changed(); }
        }
        _ => state.batch.graph_changed(),
    }
    put_state(tree, state);
}

/// `child`'s subtree was just linked in: keyed, and recorded as an insertion
/// when the scheduler's frame can take it (as `LayoutTree::add_node` does),
/// else the next solve captures the graph again.
pub(crate) fn child_attached<A: TreeAdapter, K: KeySpace<A>>(tree: &mut A, child: A::NodeId) {
    let mut state = take_state(tree);
    edited(&mut state);
    // Recorded in place only into a frame the scheduler keeps: otherwise
    // the next solve captures the graph, keys and all, and notices a turned
    // node then.
    if state.batch.needs_capture() || state.phase != Phase::Batch {
        state.batch.graph_changed();
        put_state(tree, state);
        return;
    }
    let mut keyed = true;
    let mut count = 0;
    let mut next = Some(child);
    while let Some(id) = next {
        if K::keep(&mut state.keys, tree, id).is_err() { keyed = false; break; }
        if turned(tree.node_layout_params(id)) { state.any_turned = true; keyed = false; break; }
        count += 1;
        next = following_within(tree, child, id);
    }
    state.measures.fresh(&mut state.keys.fresh);
    if !keyed {
        state.batch.graph_changed();
        put_state(tree, state);
        return;
    }
    state.population += count;
    let hidden = !K::HIDES_INHERITED && under_disabled(tree, child);
    mark_hidden::<A, K>(tree, &mut state, child, hidden);
    let mut next = Some(child);
    while let Some(id) = next {
        let was_clean = state.batch.can_record_tail();
        state.batch.graph_changed();
        let links = KeyLinks::<A, K> { tree: &*tree, keys: &state.keys, space: core::marker::PhantomData };
        if let (Some(key), Some(parent)) = (links.key(id), tree.parent(id).and_then(|p| links.key(p))) {
            let previous = tree.previous_sibling(id).and_then(|p| links.key(p));
            if !state.batch.record_insert(was_clean, &links, key, parent) {
                state.batch.record_local_append(was_clean, &links, key, parent, previous);
            }
        }
        next = following_within(tree, child, id);
    }
    put_state(tree, state);
}

/// The node after `id` in `root`'s subtree, in preorder.
fn following_within<A: TreeAdapter>(tree: &A, root: A::NodeId, id: A::NodeId) -> Option<A::NodeId> {
    if let Some(child) = tree.first_child(id) { return Some(child); }
    let mut at = id;
    loop {
        if at == root { return None; }
        if let Some(sibling) = tree.next_sibling(at) { return Some(sibling); }
        at = tree.parent(at)?;
    }
}

/// `child` is about to be unlinked and removed with its subtree: the
/// removal is planned while its links still stand
/// ([`TreeAdapter::register_child_removing`]).
pub(crate) fn child_removing<A: TreeAdapter, K: KeySpace<A>>(tree: &mut A, child: A::NodeId) {
    let mut state = take_state(tree);
    let links = KeyLinks::<A, K> { tree: &*tree, keys: &state.keys, space: core::marker::PhantomData };
    state.staged = match (links.key(child), tree.parent(child).and_then(|p| links.key(p))) {
        (Some(root), Some(parent)) if state.phase == Phase::Batch => {
            let keys: Vec<(NodeKey, A::NodeId)> = subtree(tree, child).into_iter().filter_map(|id| links.key(id).map(|key| (key, id))).collect();
            let plan = state.batch.removal_plan(&links, root, parent);
            let tail = if plan.is_some() { None } else { state.batch.removable_tail(root) };
            Some(Staged::Removal { root, parent, plan, tail, keys })
        }
        _ => None,
    };
    put_state(tree, state);
}

/// `child` is about to move to be a child of `parent`: the move is planned
/// while its links still stand ([`TreeAdapter::register_child_moving`]).
pub(crate) fn child_moving<A: TreeAdapter, K: KeySpace<A>>(tree: &mut A, child: A::NodeId, parent: A::NodeId) {
    let mut state = take_state(tree);
    let links = KeyLinks::<A, K> { tree: &*tree, keys: &state.keys, space: core::marker::PhantomData };
    state.staged = match (links.key(child), tree.parent(child).and_then(|p| links.key(p)), links.key(parent)) {
        (Some(key), Some(from), Some(to)) if state.phase == Phase::Batch => {
            let keeps_insert = state.batch.moves_pending_insert(key) && from == to;
            let retains = !keeps_insert && from == to && state.batch.can_retain_reorder(from, tree.node_layout_params(parent));
            let previous = tree.previous_sibling(child).and_then(|p| links.key(p));
            Some(Staged::Move { key, parent: from, previous, keeps_insert, retains })
        }
        _ => None,
    };
    put_state(tree, state);
}

/// `child` moved as announced ([`TreeAdapter::register_child_moved`]): a
/// reorder within its parent is kept in the frame when it can be, any
/// other move captures the graph again.
pub(crate) fn child_moved<A: TreeAdapter, K: KeySpace<A>>(tree: &mut A, child: A::NodeId) {
    let mut state = take_state(tree);
    let staged = state.staged.take();
    // Moved to where it was: nothing changed (as `LayoutTree::move_node`).
    if let Some(Staged::Move { key, parent, previous, .. }) = &staged {
        let links = KeyLinks::<A, K> { tree: &*tree, keys: &state.keys, space: core::marker::PhantomData };
        let here = (links.key(child), tree.parent(child).and_then(|p| links.key(p)), tree.previous_sibling(child).and_then(|p| links.key(p)));
        if here == (Some(*key), Some(*parent), *previous) {
            put_state(tree, state);
            return;
        }
    }
    edited(&mut state);
    state.batch.graph_changed();
    if let Some(Staged::Move { key, parent, previous, keeps_insert, retains }) = staged {
        let links = KeyLinks::<A, K> { tree: &*tree, keys: &state.keys, space: core::marker::PhantomData };
        if links.key(child) == Some(key) {
            if keeps_insert {
                state.batch.keep_moved_insert();
            } else if retains && let Some(parent_id) = K::id(&state.keys, tree, parent) {
                let new_previous = tree.previous_sibling(child).and_then(|p| links.key(p));
                let parent_params = *tree.node_layout_params(parent_id);
                state.batch.retain_reorder(&links, &parent_params, [Some(parent), Some(key), previous, new_previous], parent, parent_params.layout.arrangement);
            }
        }
    }
    put_state(tree, state);
}

/// Edits at unknown locations, visibility included: every rectangle is
/// published again.
pub(crate) fn unknown_changed<A: TreeAdapter, K: KeySpace<A>>(tree: &mut A) {
    let mut state = take_state(tree);
    edited(&mut state);
    state.batch.graph_changed();
    put_state(tree, state);
}

pub(crate) fn place_free<A: TreeAdapter, K: KeySpace<A>>(
    tree: &mut A,
    node: A::NodeId,
    parent_rect: XyRect,
) -> Result<(), FreePlacementError> {
    let mut state = take_state(tree);
    let result = match key_of::<A, K>(tree, &state, node).filter(|_| state.phase == Phase::Batch) {
        // The scheduler's records hold the sizes of the last incremental solve.
        Some(key) => {
            let mut bridge = Bridge::<A, K> {
                tree: &mut *tree,
                keys: &state.keys,
                overlays: &state.overlays,
                data: &mut state.data,
                measures: &mut state.measures,
                scratch: NodeLayoutData::new(),
                capture: None,
                space: core::marker::PhantomData,
            };
            state.batch.place_free(&mut bridge, key, parent_rect)
        }
        None => {
            crate::place::Place::place_free_node(&mut *tree, node, parent_rect)
        }
    };
    put_state(tree, state);
    result
}

/// A custom tree as the solved-layout queries read it: the scheduler's
/// records after a scheduled solve, else the tree's own records and tracks
/// from a full solve.
struct SolvedView<'a, A: TreeAdapter> {
    tree: &'a A,
    data: &'a LayoutData<A::NodeId>,
}

impl<A: TreeAdapter> SolvedView<'_, A> {
    /// The scheduler's state, when it published the view.
    fn scheduled(&self) -> Option<&AdapterState<A::NodeId>> {
        self.data.adapter.0.as_deref().filter(|state| matches!(state.phase, Phase::Batch))
    }
    fn key(state: &AdapterState<A::NodeId>, tree: &A, id: A::NodeId) -> Option<NodeKey> {
        state.keys.key(tree.layout_ticket(id), id)
    }
}

impl<A: TreeAdapter> super::node_view::solved::Solved for SolvedView<'_, A> {
    type Id = A::NodeId;
    fn params(&self, id: A::NodeId) -> Option<&LayoutParams> { Some(self.tree.node_layout_params(id)) }
    fn rect(&self, id: A::NodeId) -> Option<XyRect> {
        if self.tree.node_layout_params(id).node.disabled { return None; }
        self.tree.output_rect(id)
    }
    fn parent(&self, id: A::NodeId) -> Option<A::NodeId> { self.tree.parent(id) }
    fn first_child(&self, id: A::NodeId) -> Option<A::NodeId> { self.tree.first_child(id) }
    fn next_sibling(&self, id: A::NodeId) -> Option<A::NodeId> { self.tree.next_sibling(id) }
    fn record(&self, id: A::NodeId) -> Option<&NodeLayoutData> {
        match self.scheduled() {
            Some(state) => state.batch.record(Self::key(state, self.tree, id)?),
            None => Some(self.tree.node_layout_data(id)),
        }
    }
    fn tracks(&self, id: A::NodeId, vertical: bool) -> Option<&crate::grid_sizing::SizedTracks> {
        match self.scheduled() {
            Some(state) => state.batch.resolved_tracks(Self::key(state, self.tree, id)?, vertical),
            None => self.data.content_tracks.iter().find(|(row, axis, _)| *row == id && *axis == vertical).map(|entry| &entry.2),
        }
    }
    fn bound(&self) -> usize {
        self.data.adapter.0.as_deref().map_or(usize::MAX, |state| state.keys.slots.len().max(state.population) + 2)
    }
}

impl<I: Copy + Eq + core::fmt::Debug> LayoutData<I> {
    /// Where grid `id`'s tracks are after the last solve of `tree`, whose
    /// layout data this is, as [`NodeView::grid_geometry`](crate::NodeView::grid_geometry)
    /// reports it. Needs [`TreeAdapter::output_rect`].
    pub fn grid_geometry<A: TreeAdapter<NodeId = I>>(&self, tree: &A, id: I) -> Option<crate::GridGeometry> {
        super::node_view::solved::grid_geometry(&SolvedView { tree, data: self }, id)
    }

    /// The cell grid child `id` was placed in, as
    /// [`NodeView::grid_cell`](crate::NodeView::grid_cell) reports it.
    pub fn grid_cell<A: TreeAdapter<NodeId = I>>(&self, tree: &A, id: I) -> Option<[u32; 2]> {
        super::node_view::solved::grid_cell(&SolvedView { tree, data: self }, id)
    }

    /// What the solved layout says about `id`, as
    /// [`NodeView::facts`](crate::NodeView::facts) reports it; `None`
    /// without a published rectangle. Needs [`TreeAdapter::output_rect`].
    pub fn layout_facts<A: TreeAdapter<NodeId = I>>(&self, tree: &A, id: I) -> Option<crate::LayoutFacts> {
        super::node_view::solved::facts(&SolvedView { tree, data: self }, id)
    }
}

/// The scheduler of the tree whose layout data `data` is, once a solve or a
/// setting made one.
pub(in crate::layout_tree) fn scheduler<I>(data: &LayoutData<I>) -> Option<&batch::State> {
    data.adapter.0.as_deref().map(|state| &state.batch)
}

/// The scheduler of `data`'s tree, made if it has none.
pub(in crate::layout_tree) fn scheduler_mut<I>(data: &mut LayoutData<I>) -> &mut batch::State {
    &mut data.adapter.0.get_or_insert_with(Box::default).batch
}

/// Makes the next solve measure and size every node again.
pub(crate) fn invalidate<I>(data: &mut LayoutData<I>) {
    if let Some(state) = data.adapter.0.as_deref_mut() {
        state.batch.invalidate();
        state.measures.clear();
    }
}

/// Drops an announced edit that was not made.
pub(crate) fn unstage<I>(data: &mut LayoutData<I>) {
    if let Some(state) = data.adapter.0.as_deref_mut() {
        state.staged = None;
    }
}

/// Whether `key`'s node is a relayout boundary as of the last solve
/// (`batch::State::relayout_boundary`).
pub(crate) fn relayout_boundary<A: TreeAdapter, K: KeySpace<A>>(tree: &mut A, key: NodeKey) -> Option<Result<bool, BatchLayoutError>> {
    let mut state = take_state(tree);
    let mut bridge = Bridge::<A, K> {
        tree: &mut *tree,
        keys: &state.keys,
        overlays: &state.overlays,
        data: &mut state.data,
        measures: &mut state.measures,
        scratch: NodeLayoutData::new(),
        capture: None,
        space: core::marker::PhantomData,
    };
    let answer = state.batch.relayout_boundary(&mut bridge, key);
    put_state(tree, state);
    answer
}

/// Forgets the content sizes remembered for `key`, whose node left the tree
/// (a tree that reuses keys at once, as `LayoutTree`'s arena may).
pub(crate) fn forget_contents<I>(data: &mut LayoutData<I>, key: NodeKey) {
    if let Some(state) = data.adapter.0.as_deref_mut() {
        state.measures.contents.remove(key);
    }
}

/// `id`'s wrapped text height as a solve measures it, through the core's
/// remembered heights: for tests of what the core remembers.
#[cfg(test)]
pub(crate) fn measured_height<A: TreeAdapter, K: KeySpace<A>>(tree: &mut A, id: A::NodeId, width: Lu) -> Lu {
    let mut state = take_state(tree);
    let key = K::key(&state.keys, tree, id);
    let mut bridge = Bridge::<A, K> {
        tree: &mut *tree,
        keys: &state.keys,
        overlays: &state.overlays,
        data: &mut state.data,
        measures: &mut state.measures,
        scratch: NodeLayoutData::new(),
        capture: None,
        space: core::marker::PhantomData,
    };
    let height = key.map_or(Lu::ZERO, |key| bridge.measure_text_height(key, Some(width)));
    put_state(tree, state);
    height
}

/// The clearance the core keeps for `key`'s node, a node that avoids its
/// corners (`refresh_clearances`); `None` for any other.
pub(in crate::layout_tree) fn kept_clearance<I>(data: &LayoutData<I>, key: NodeKey) -> Option<Xy<[Lu; 2]>> {
    data.adapter.0.as_deref()?.overlays.get(key)?.cleared
}

impl<I: Copy + Eq + core::fmt::Debug> LayoutData<I> {
    /// The children's clearance the solver keeps for `id`, a node that
    /// avoids its corners, as of the last solve of `tree`, whose layout data
    /// this is ([`LayoutParams`]' `layout.clearance`); zero for any other.
    pub fn clearance<A: TreeAdapter<NodeId = I>>(&self, tree: &A, id: I) -> Xy<[Lu; 2]> {
        let none = Xy { x: [Lu::ZERO; 2], y: [Lu::ZERO; 2] };
        let Some(state) = self.adapter.0.as_deref() else { return none };
        Ticketed::key(&state.keys, tree, id).and_then(|key| kept_clearance(self, key)).unwrap_or(none)
    }
}
