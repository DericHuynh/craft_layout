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
use super::batch::{self, BatchLayoutError, BatchLayoutStats, MemoSource};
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
    // Remembered output and measurements by key slot.
    nodes: Vec<NodeCache>,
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

#[derive(Clone, Copy, Default)]
struct NodeCache {
    written: Option<[u64; 8]>,
    text_width: Option<u64>,
    text_heights: [Option<(u64, u64)>; 2],
    content: super::content_cache::Entries,
}

impl<I> Default for AdapterState<I> {
    fn default() -> Self {
        Self {
            batch: batch::State::default(),
            keys: Keys { slots: Vec::new(), free: Vec::new(), mark: 0, fresh: Vec::new() },
            data: LayoutData::new(),
            population: 0,
            phase: Phase::Never,
            nodes: Vec::new(),
        }
    }
}

fn rect_bits(rect: XyRect, local: XyRect) -> [u64; 8] {
    let [a, b] = rect.x.map(Lu::to_bits);
    let [c, d] = rect.y.map(Lu::to_bits);
    let [e, f] = local.x.map(Lu::to_bits);
    let [g, h] = local.y.map(Lu::to_bits);
    [a, b, c, d, e, f, g, h]
}

/// The cache entry of a key's current incarnation.
fn node_cache(nodes: &mut Vec<NodeCache>, key: NodeKey) -> Option<&mut NodeCache> {
    let index = key.index();
    if index >= nodes.len() {
        nodes.try_reserve(index + 1 - nodes.len()).ok()?;
        nodes.resize(index + 1, NodeCache::default());
    }
    Some(&mut nodes[index])
}

/// Forget the cache of slots `Keys::sync` gave to new nodes.
fn reset_fresh(nodes: &mut [NodeCache], fresh: &mut Vec<u32>) {
    for index in fresh.drain(..) {
        if let Some(entry) = nodes.get_mut(index as usize) {
            *entry = NodeCache::default();
        }
    }
}

fn forget_measurements(nodes: &mut Vec<NodeCache>, key: NodeKey) {
    if let Some(entry) = node_cache(nodes, key) {
        *entry = NodeCache { written: entry.written, ..NodeCache::default() };
    }
}

struct Slot<I> {
    version: u32,
    id: Option<I>,
    mark: u32,
}

struct Keys<I> {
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

    /// Mark `id` live, giving it a key if its ticket does not name it.
    fn keep<A: TreeAdapter<NodeId = I>>(&mut self, tree: &mut A, id: I) -> Result<(), BatchLayoutError> {
        let ticket = tree.node_layout_data(id).topology_index();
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
        tree.node_layout_data_mut(id).set_topology_index((u64::from(slot.version) << 32) | index as u64);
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
struct Bridge<'a, A: TreeAdapter> {
    tree: &'a mut A,
    keys: &'a Keys<A::NodeId>,
    data: &'a mut LayoutData<NodeKey>,
    nodes: &'a mut Vec<NodeCache>,
    scratch: NodeLayoutData,
    // A checked solve records the scheduler's view instead of publishing it.
    capture: Option<&'a mut Vec<(A::NodeId, XyRect, XyRect)>>,
}

impl<A: TreeAdapter> Bridge<'_, A> {
    #[inline]
    fn key(&self, id: A::NodeId) -> NodeKey {
        self.keys.key(self.tree.node_layout_data(id).topology_index(), id).unwrap_or(NodeKey::from_index(u32::MAX as usize - 1))
    }

    #[inline]
    fn id(&self, key: NodeKey) -> Option<A::NodeId> {
        self.keys.id(key)
    }
}

impl<A: TreeAdapter> TreeAdapter for Bridge<'_, A> {
    type NodeId = NodeKey;

    fn root(&self) -> NodeKey {
        self.key(self.tree.root())
    }
    fn parent(&self, i: NodeKey) -> Option<NodeKey> {
        Some(self.key(self.tree.parent(self.id(i)?)?))
    }
    fn first_child(&self, i: NodeKey) -> Option<NodeKey> {
        Some(self.key(self.tree.first_child(self.id(i)?)?))
    }
    fn next_sibling(&self, i: NodeKey) -> Option<NodeKey> {
        Some(self.key(self.tree.next_sibling(self.id(i)?)?))
    }
    fn node_layout_params(&self, i: NodeKey) -> &LayoutParams {
        match self.id(i) {
            Some(id) => self.tree.node_layout_params(id),
            None => &ABSENT,
        }
    }
    fn node_layout_data(&self, i: NodeKey) -> &NodeLayoutData {
        match self.id(i) {
            Some(id) => self.tree.node_layout_data(id),
            None => &self.scratch,
        }
    }
    fn node_layout_data_mut(&mut self, i: NodeKey) -> &mut NodeLayoutData {
        match self.id(i) {
            Some(id) => self.tree.node_layout_data_mut(id),
            None => &mut self.scratch,
        }
    }
    fn layout_data(&mut self) -> &mut LayoutData<NodeKey> {
        self.data
    }
    // Measurements depend only on the node, its input and its content, so a
    // remembered result stands in for a call until the content changes.
    fn measure_text_width(&mut self, i: NodeKey) -> Lu {
        let Some(id) = self.id(i) else { return Lu::ZERO };
        if let Some(bits) = node_cache(self.nodes, i).and_then(|entry| entry.text_width) {
            return Lu::from_bits(bits);
        }
        let width = self.tree.measure_text_width(id);
        if let Some(entry) = node_cache(self.nodes, i) { entry.text_width = Some(width.to_bits()); }
        width
    }
    fn measure_text_min_width(&mut self, i: NodeKey) -> Lu {
        let Some(id) = self.id(i) else { return Lu::ZERO };
        self.tree.measure_text_min_width(id)
    }
    fn measure_text_height(&mut self, i: NodeKey, wrap_width: Option<Lu>) -> Lu {
        let Some(id) = self.id(i) else { return Lu::ZERO };
        let Some(width) = wrap_width else { return self.tree.measure_text_height(id, None) };
        let width_bits = width.to_bits();
        if let Some(entry) = node_cache(self.nodes, i)
            && let Some(&(_, bits)) = entry.text_heights.iter().flatten().find(|(w, _)| *w == width_bits)
        {
            return Lu::from_bits(bits);
        }
        let height = self.tree.measure_text_height(id, wrap_width);
        if let Some(entry) = node_cache(self.nodes, i) {
            entry.text_heights = [Some((width_bits, height.to_bits())), entry.text_heights[0]];
        }
        height
    }
    fn measure_content(&mut self, i: NodeKey, input: ContentMeasureInput) -> Xy<Lu> {
        let Some(id) = self.id(i) else { return Xy::new_symm(Lu::ZERO) };
        let key = super::content_cache::key(&input);
        if let Some(size) = node_cache(self.nodes, i).and_then(|entry| entry.content.find(key)) {
            return size;
        }
        let size = self.tree.measure_content(id, input);
        if let Some(entry) = node_cache(self.nodes, i) { entry.content.remember(key, size); }
        size
    }
    fn write_output_rect(&mut self, i: NodeKey, rect: XyRect, local_rect: XyRect) {
        let Some(id) = self.id(i) else { return };
        if let Some(view) = &mut self.capture {
            view.push((id, rect, local_rect));
            return;
        }
        // An adapter that retains its rectangles needs no write of the same bits.
        let bits = rect_bits(rect, local_rect);
        let retains = self.tree.retains_output_rects();
        if let Some(entry) = node_cache(self.nodes, i) {
            if retains && entry.written == Some(bits) { return; }
            entry.written = Some(bits);
        }
        self.tree.write_output_rect(id, rect, local_rect);
    }
    fn retains_output_rects(&self) -> bool {
        self.tree.retains_output_rects()
    }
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

impl<A: TreeAdapter> MemoSource for Bridge<'_, A> {
    // A custom tree's output cannot be read back, so viewports are not memoized.
    fn batch_rectangle(&self, _key: NodeKey) -> Option<XyRect> {
        None
    }
    fn restore_batch_rectangle(&mut self, _key: NodeKey, _rectangle: XyRect) {}
}

/// What a full solve measured or wrote for a node.
enum Event {
    TextWidth(u64),
    TextHeight(u64, u64),
    Content(crate::measurement::Request, Xy<Lu>),
    Written([u64; 8]),
}

/// A full solve on the custom tree that logs what it measures and writes,
/// and optionally records its view. The solve may replace node records, so
/// events are logged by ID and applied by key afterwards.
struct Recorder<'a, A: TreeAdapter> {
    tree: &'a mut A,
    events: Vec<(A::NodeId, Event)>,
    view: Option<&'a mut Vec<(A::NodeId, XyRect, XyRect)>>,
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
    fn measure_text_width(&mut self, i: A::NodeId) -> Lu {
        let width = self.tree.measure_text_width(i);
        self.events.push((i, Event::TextWidth(width.to_bits())));
        width
    }
    fn measure_text_min_width(&mut self, i: A::NodeId) -> Lu { self.tree.measure_text_min_width(i) }
    fn measure_text_height(&mut self, i: A::NodeId, wrap_width: Option<Lu>) -> Lu {
        let height = self.tree.measure_text_height(i, wrap_width);
        if let Some(width) = wrap_width {
            self.events.push((i, Event::TextHeight(width.to_bits(), height.to_bits())));
        }
        height
    }
    fn measure_content(&mut self, i: A::NodeId, input: ContentMeasureInput) -> Xy<Lu> {
        let size = self.tree.measure_content(i, input);
        self.events.push((i, Event::Content(super::content_cache::key(&input), size)));
        size
    }
    fn write_output_rect(&mut self, i: A::NodeId, rect: XyRect, local_rect: XyRect) {
        if let Some(view) = &mut self.view { view.push((i, rect, local_rect)); }
        self.events.push((i, Event::Written(rect_bits(rect, local_rect))));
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

/// Run the full solver on the custom tree and remember what it measured and
/// wrote. The scheduler's frame is left as it is.
fn full_solve<A: TreeAdapter>(
    tree: &mut A,
    state: &mut AdapterState<A::NodeId>,
    window: Xy<Lu>,
    view: Option<&mut Vec<(A::NodeId, XyRect, XyRect)>>,
) {
    let synced = state.keys.sync(tree).is_ok();
    reset_fresh(&mut state.nodes, &mut state.keys.fresh);
    // The solve may replace node records, tickets included. Keep them by
    // preorder position, which the solve does not change.
    let mut tickets = Vec::new();
    let mut next = Some(tree.root());
    while let Some(id) = next {
        if tickets.try_reserve(1).is_err() { break; }
        tickets.push(tree.node_layout_data(id).topology_index());
        next = following(tree, id);
    }
    let mut recorder = Recorder { tree: &mut *tree, events: Vec::new(), view };
    crate::full_layout::run_owned::<_, crate::vec_memory::RustVec>(&mut recorder, Xy::new(window.x, window.y));
    let events = recorder.events;
    let mut next = Some(tree.root());
    for &ticket in &tickets {
        let Some(id) = next else { break };
        tree.node_layout_data_mut(id).set_topology_index(ticket);
        next = following(tree, id);
    }
    // Measurements need no registration before a full solve, so only the
    // fresh ones are kept.
    for entry in &mut state.nodes {
        *entry = NodeCache { written: entry.written, ..NodeCache::default() };
    }
    if synced {
        for (id, event) in events {
            let Some(key) = key_of(tree, state, id) else { continue };
            let Some(entry) = node_cache(&mut state.nodes, key) else { continue };
            match event {
                Event::TextWidth(bits) => entry.text_width = Some(bits),
                Event::TextHeight(width, bits) => {
                    if entry.text_heights.iter().flatten().all(|(w, _)| *w != width) {
                        entry.text_heights = [Some((width, bits)), entry.text_heights[0]];
                    }
                }
                Event::Content(key, size) => {
                    if entry.content.find(key).is_none() { entry.content.remember(key, size); }
                }
                Event::Written(bits) => entry.written = Some(bits),
            }
        }
    }
    let scale = tree.layout_data().pixel_scale;
    state.phase = Phase::Clean { window, scale };
}

/// A full solve, which needs no registered edits.
pub(crate) fn solve_full<A: TreeAdapter>(tree: &mut A, window: Xy<Lu>) {
    let mut state = take_state(tree);
    full_solve(tree, &mut state, window, None);
    // Edits before a full solve need no registration, so the next
    // incremental solve captures the graph again.
    state.batch = batch::State::default();
    put_state(tree, state);
}

/// Solve with the batch scheduler after registered edits. With `view`, the
/// scheduler's complete view is recorded instead of published.
fn solve_batch<A: TreeAdapter>(
    tree: &mut A,
    state: &mut AdapterState<A::NodeId>,
    window: Xy<Lu>,
    view: Option<&mut Vec<(A::NodeId, XyRect, XyRect)>>,
) -> Result<BatchLayoutStats, BatchLayoutError> {
    if state.batch.needs_capture() {
        state.population = state.keys.sync(tree)?;
        reset_fresh(&mut state.nodes, &mut state.keys.fresh);
    }
    let scale = tree.layout_data().pixel_scale;
    let mut bridge = Bridge {
        tree,
        keys: &state.keys,
        data: &mut state.data,
        nodes: &mut state.nodes,
        scratch: NodeLayoutData::new(),
        capture: view,
    };
    let result = state.batch.solve(&mut bridge, state.population, Xy::new(window.x, window.y), scale);
    if result.is_ok() {
        state.phase = Phase::Batch;
    }
    result
}

/// Whether the last full solve's view still stands for `window`.
fn clean<A: TreeAdapter>(tree: &mut A, state: &AdapterState<A::NodeId>, window: Xy<Lu>) -> bool {
    let scale = tree.layout_data().pixel_scale;
    matches!(state.phase, Phase::Clean { window: w, scale: s } if w.same_input(&window) && s.same_input(&scale))
}

pub(crate) fn solve_incremental<A: TreeAdapter>(
    tree: &mut A,
    window: Xy<Lu>,
) -> Result<BatchLayoutStats, BatchLayoutError> {
    // The scheduler solves the first frame too, capturing its graph.
    let mut state = take_state(tree);
    let result = if clean(tree, &state, window) {
        Ok(BatchLayoutStats::default())
    } else {
        solve_batch(tree, &mut state, window, None)
    };
    put_state(tree, state);
    result
}

/// Solve incrementally, then publish a full solve and compare the two views
/// in output order and exact bits.
pub(crate) fn solve_checked<A: TreeAdapter>(
    tree: &mut A,
    window: Xy<Lu>,
) -> Result<BatchLayoutStats, BatchLayoutError> {
    let mut state = take_state(tree);
    if clean(tree, &state, window) {
        // Nothing was registered, so the incremental view is the published
        // one. Compare it with a fresh full solve.
        let previous = state.nodes.clone();
        let mut full = Vec::new();
        full_solve(tree, &mut state, window, Some(&mut full));
        let agree = full.iter().all(|&(id, rect, local)| {
            key_of(tree, &state, id).is_some_and(|key| {
                previous.get(key.index()).is_some_and(|entry| entry.written == Some(rect_bits(rect, local)))
            })
        });
        put_state(tree, state);
        return if agree { Ok(BatchLayoutStats::default()) } else { Err(BatchLayoutError::CheckMismatch) };
    }
    let mut scheduled = Vec::new();
    // Place every node, so the recorded view is complete.
    state.batch.output_changed();
    let result = solve_batch(tree, &mut state, window, Some(&mut scheduled));
    let mut full = Vec::new();
    // The full solve publishes the reference; keep the scheduler's frame.
    let batch = core::mem::take(&mut state.batch);
    full_solve(tree, &mut state, window, Some(&mut full));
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

fn key_of<A: TreeAdapter>(tree: &A, state: &AdapterState<A::NodeId>, id: A::NodeId) -> Option<NodeKey> {
    state.keys.key(tree.node_layout_data(id).topology_index(), id)
}

fn edited<I>(state: &mut AdapterState<I>) {
    if matches!(state.phase, Phase::Clean { .. }) {
        state.phase = Phase::Edited;
    }
}

/// Forget the output bits of `root`'s subtree, so a retaining adapter
/// receives every rectangle there again.
fn forget_output<A: TreeAdapter>(tree: &A, state: &mut AdapterState<A::NodeId>, root: A::NodeId) {
    let mut next = Some(root);
    while let Some(id) = next {
        if let Some(key) = key_of(tree, state, id) && let Some(entry) = node_cache(&mut state.nodes, key) {
            entry.written = None;
        }
        next = following(tree, id).filter(|&node| {
            let mut at = Some(node);
            while let Some(ancestor) = at {
                if ancestor == root { return true; }
                at = tree.parent(ancestor);
            }
            false
        });
    }
}

pub(crate) fn node_changed<A: TreeAdapter>(tree: &mut A, id: A::NodeId, old: &LayoutParams) {
    let mut state = take_state(tree);
    edited(&mut state);
    let new = *tree.node_layout_params(id);
    if old.node.disabled != new.node.disabled {
        forget_output(tree, &mut state, id);
    }
    // A contour-spaced parent's content size reads its children's
    // parameters (`geometry::contour_saving`), not their slots: rebuild.
    // And a per-item one's middle items whether a sibling pulls.
    let contour_parent = tree.parent(id).is_some_and(|parent| {
        let params = tree.node_layout_params(parent);
        params.layout.contour_spacing || params.layout.containment == crate::geometry::Containment::AvoidCornersPerItem
    });
    match key_of(tree, &state, id) {
        Some(key) if !contour_parent => {
            let parts = crate::incremental::Parts::differing(old, &new, crate::incremental::Parts::ALL);
            if !parts.is_empty() { state.batch.parameters_changed(key, old, &new, parts); }
        }
        _ => state.batch.graph_changed(),
    }
    put_state(tree, state);
}

pub(crate) fn content_changed<A: TreeAdapter>(tree: &mut A, id: A::NodeId) {
    let mut state = take_state(tree);
    edited(&mut state);
    match key_of(tree, &state, id) {
        Some(key) => {
            forget_measurements(&mut state.nodes, key);
            state.batch.content_changed(key);
        }
        None => state.batch.graph_changed(),
    }
    put_state(tree, state);
}

pub(crate) fn structure_changed<A: TreeAdapter>(tree: &mut A) {
    let mut state = take_state(tree);
    edited(&mut state);
    state.batch.graph_changed();
    put_state(tree, state);
}

/// Edits at unknown locations, visibility included: every rectangle is
/// published again.
pub(crate) fn unknown_changed<A: TreeAdapter>(tree: &mut A) {
    let mut state = take_state(tree);
    edited(&mut state);
    for entry in &mut state.nodes {
        entry.written = None;
    }
    state.batch.graph_changed();
    put_state(tree, state);
}

pub(crate) fn place_free<A: TreeAdapter>(
    tree: &mut A,
    node: A::NodeId,
    parent_rect: XyRect,
) -> Result<(), FreePlacementError> {
    let mut state = take_state(tree);
    let result = match key_of(tree, &state, node).filter(|_| state.phase == Phase::Batch) {
        // The scheduler's records hold the sizes of the last incremental solve.
        Some(key) => {
            let mut bridge = Bridge {
                tree: &mut *tree,
                keys: &state.keys,
                data: &mut state.data,
                nodes: &mut state.nodes,
                scratch: NodeLayoutData::new(),
                capture: None,
            };
            state.batch.place_free(&mut bridge, key, parent_rect)
        }
        None => {
            // Log the writes, so the remembered output follows them.
            let mut recorder = Recorder { tree: &mut *tree, events: Vec::new(), view: None };
            let result = crate::place::Place::place_free_node(&mut recorder, node, parent_rect);
            for (id, event) in recorder.events {
                if let Event::Written(bits) = event
                    && let Some(key) = key_of(tree, &state, id)
                    && let Some(entry) = node_cache(&mut state.nodes, key)
                {
                    entry.written = Some(bits);
                }
            }
            result
        }
    };
    put_state(tree, state);
    result
}
