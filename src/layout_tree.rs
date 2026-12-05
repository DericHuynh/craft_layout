#[allow(unused_imports)]
use crate::Lu;
#[allow(unused_imports)]
use alloc::vec::Vec;
mod svg;
mod removal;
mod links;
mod text_scan;
mod text_measure_cache;
mod id;
mod structural_guard;
mod output;
mod records;
mod arena;
mod node_view;
pub use node_view::NodeView;
mod content_cache;
pub(crate) mod external;
mod batch;
#[cfg(target_arch = "x86_64")]
mod ascii_width;
mod specs;

use crate::*;
use arena::{Arena, ArenaKey, Column, arena_key};
use alloc::sync::Arc;
use alloc::collections::BTreeMap;
use id::TreeIdentity;
pub use id::{ChildId, Destination, NodeId, TreeError};
pub use batch::{BatchLayoutError, BatchLayoutStats};
use structural_guard::{BindContext, ContextModel, HandleLookup, HandleModel, InsertionArena, InsertionModel,
    incarnation, insert_optional_entry, insert_record, next_incarnation,
    rectangle_available, reserve_entries, resolve_record, root_capacity};

arena_key! {
    pub(crate) struct NodeKey;
}

arena_key! {
    /// A node context's key in the context arena.
    pub(crate) struct ContextKey;
}

type SlotMap<K, V> = Arena<K, V>;
type DefaultKey = ContextKey;

const ROOT_INCARNATION: u64 = 0;

pub(crate) type LayoutNode = records::Node<NodeKey, DefaultKey>;

const ZERO_RECT: XyRect = Xy { x: [Lu::ZERO, Lu::ZERO], y: [Lu::ZERO, Lu::ZERO] };

// Two node records fill a 64-byte cache line, also as the arena's slots.
const _: () = assert!(core::mem::size_of::<LayoutNode>() == 32);
const _: () = assert!(core::mem::size_of::<Option<LayoutNode>>() == 32);

/// What the tree's own `Kernel` view reads for every node's sizing words.
static EMPTY_LAYOUT: NodeLayoutData = NodeLayoutData::new();

/// Where the published layout's window and node sizes live. The batch
/// scheduler keeps them in its own frame; a clone keeps a snapshot because it
/// does not carry the scheduler state.
#[derive(Debug, Clone, Default)]
enum Published {
    #[default]
    Nothing,
    Batch,
    /// A clone of a Batch-published tree, which does not carry the Batch state.
    Snapshot(Arc<BatchSnapshot>),
}

#[derive(Debug)]
struct BatchSnapshot {
    window: Xy<Lu>,
    sizes: BTreeMap<NodeKey, Xy<Lu>>,
}

/// A tree of layout nodes. It records the changes to the nodes, and `solve_layout` uses them to do an incremental relayout when it can.
///
/// `T` is the type of the context of each node, for example its text. The measure function of `solve_layout_with_measure` receives it.
///
/// The tree always has a root node. It starts as `Size::Fill` on both axes, so it covers the whole `window_size` given to `solve_layout`. All other nodes are descendants of the root.
///
/// Handles are checked before an edit takes effect. Cloning creates an independent
/// tree, starting with the same declarations and last published layout. Its
/// first solve refreshes measurements in the new handle namespace.
#[derive(Debug)]
pub struct LayoutTree<T = ()> {
    pub(crate) nodes: SlotMap<NodeKey, LayoutNode>,
    /// The nodes' params, interned (`params_table`).
    pub(crate) params_table: crate::params_table::ParamsTable,
    /// Each node's last published rectangle, by node index; read only while
    /// its record says it is published.
    pub(crate) rects: Vec<XyRect>,
    /// Which nodes are disabled by their own params, by node index, one bit
    /// each. A node's interned params say whether it is disabled at all
    /// (its own or a disabled ancestor's); this keeps its own, so showing an
    /// ancestor again leaves it hidden (`restore_own_disabled`).
    own_disabled: Vec<u64>,
    /// Some node has been turned (`LayoutParams::turned`); it stays set.
    any_turned: bool,
    contexts: Option<SlotMap<DefaultKey, T>>,
    text_heights: text_measure_cache::Cache,
    // Custom content measurements by node, kept across solves.
    pub(crate) content_sizes: Column<NodeKey, content_cache::Entries>,
    root: NodeKey,
    owner: TreeIdentity,
    next_incarnation: u64,
    pixel_scale: Option<crate::units::Factor>,
    warnings: Vec<LayoutWarning<NodeId>>,
    // The batch scheduler, allocated by the first solve. It solves every
    // frame, including the first.
    batch: Vec<batch::State>,
    published: Published,
    // The frame data of the tree's own `Kernel` view. The batch scheduler
    // keeps its frame data in its own records.
    pub(crate) layout_data: LayoutData<NodeKey>,
    // Nodes whose published rectangle changed, while tracking is on.
    moved: Option<Vec<NodeKey>>,
    /// Set while `refresh_clearances` writes a node's children's clearance,
    /// which any other edit keeps.
    keeping_clearance: bool,
}

impl<T: Clone> Clone for LayoutTree<T> {
    fn clone(&self) -> Self {
        let owner = TreeIdentity::new(self.root);
        let warnings = self.warnings.iter().cloned().map(|warning| {
            warning.map_node(|id| NodeId::new(&owner, id.key(), id.incarnation()))
        }).collect();
        // The clone starts without scheduler state, so its first solve
        // measures again. Measurement callbacks may use the public ID.
        let nodes = self.nodes.clone();
        Self {
            nodes,
            params_table: self.params_table.clone(),
            rects: self.rects.clone(),
            own_disabled: self.own_disabled.clone(),
            any_turned: self.any_turned,
            contexts: self.contexts.clone(),
            text_heights: text_measure_cache::Cache::new::<crate::vec_memory::RustVec>(),
            content_sizes: Column::default(),
            root: self.root,
            owner,
            next_incarnation: self.next_incarnation,
            pixel_scale: self.pixel_scale,
            warnings,
            batch: Vec::new(),
            published: self.published_snapshot(),
            layout_data: LayoutData::new(),
            moved: self.moved.as_ref().map(|_| Vec::new()),
            keeping_clearance: false,
        }
    }
}

impl<T> Default for LayoutTree<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> LayoutTree<T> {
    /// Makes a tree that contains only the root.
    pub fn new() -> Self {
        Self::from_arena(Arena::default())
    }

    /// Makes a tree that contains only the root, with space for `capacity` nodes.
    /// The context arena allocates when a node first receives a context.
    pub fn with_capacity(capacity: usize) -> Result<Self, TreeError> {
        let capacity = root_capacity(capacity).ok_or(TreeError::Capacity)?;
        let mut nodes = Arena::default();
        reserve_entries(&mut nodes, capacity)?;
        Ok(Self::from_arena(nodes))
    }

    fn from_arena(mut nodes: SlotMap<NodeKey, LayoutNode>) -> Self {
        let mut params_table = crate::params_table::ParamsTable::new();
        let root_params = params_table.intern(&LayoutParams::DEFAULT);
        let root = nodes.insert_reserved(LayoutNode::initialized(root_params, LayoutParams::DEFAULT.node.disabled, ROOT_INCARNATION));
        LayoutTree {
            nodes, params_table, rects: Vec::new(), own_disabled: Vec::new(), any_turned: false, contexts: None, text_heights: text_measure_cache::Cache::new::<crate::vec_memory::RustVec>(),
            content_sizes: Column::default(),
            root, owner: TreeIdentity::new(root),
            next_incarnation: structural_guard::INCARNATION_STEP, pixel_scale: None, warnings: Vec::new(),
            batch: Vec::new(),
            published: Published::Nothing,
            layout_data: LayoutData::new(),
            moved: None,
            keeping_clearance: false,
        }
    }

    /// The window of the published layout.
    pub(crate) fn published_window(&self) -> Xy<Lu> {
        match &self.published {
            Published::Nothing => Xy::new_symm(Lu::ZERO),
            Published::Batch => self.batch.first().and_then(batch::State::published_window)
                .map_or(Xy::new_symm(Lu::ZERO), |window| Xy::new(window.x, window.y)),
            Published::Snapshot(snapshot) => snapshot.window,
        }
    }

    /// The unsnapped size of a node in the published layout.
    pub(crate) fn published_size(&self, key: NodeKey) -> Xy<Lu> {
        match &self.published {
            Published::Nothing => None,
            Published::Batch => self.batch.first().and_then(|batch| batch.published_size(key))
                .map(|size| Xy::new(size.x, size.y)),
            Published::Snapshot(snapshot) => snapshot.sizes.get(&key).copied(),
        }
        .unwrap_or(Xy::new_symm(Lu::ZERO))
    }

    fn published_snapshot(&self) -> Published {
        match &self.published {
            Published::Nothing => Published::Nothing,
            Published::Snapshot(snapshot) => Published::Snapshot(Arc::clone(snapshot)),
            Published::Batch => {
                let sizes = self.nodes.keys().map(|key| (key, self.published_size(key))).collect();
                Published::Snapshot(Arc::new(BatchSnapshot { window: self.published_window(), sizes }))
            }
        }
    }

    /// The scheduler's sizing record for `key` after a solve, for white-box
    /// tests of the solver.
    #[cfg(test)]
    pub(crate) fn solved(&self, key: NodeKey) -> &NodeLayoutData {
        self.batch.first().and_then(|batch| batch.record(key)).expect("a solved node")
    }

    /// The scheduler's frame data after a solve, for white-box tests.
    #[cfg(test)]
    pub(crate) fn solved_data(&self) -> &LayoutData<usize> {
        self.batch.first().and_then(batch::State::frame_data).expect("a solved frame")
    }

    pub(crate) fn node_id(&self, key: NodeKey) -> NodeId {
        // A diagnostic about an absent key can still carry a permanently
        // stale handle. Only the root ever uses incarnation zero.
        let identity = self.nodes.get(key).map_or(ROOT_INCARNATION, |node| node.identity);
        NodeId::new(&self.owner, key, incarnation(identity))
    }

    fn resolve_node(&self, id: &NodeId) -> Result<&LayoutNode, TreeError> {
        resolve_record(self, id.belongs_to(&self.owner), id.key(), id.incarnation())
    }

    fn raw_handle(&self, node: &NodeId) -> links::relocate::Handle<NodeKey> {
        links::relocate::Handle {
            same_owner: node.belongs_to(&self.owner),
            key: node.key(),
            incarnation: node.incarnation(),
        }
    }

    fn resolve_child(&self, child: &ChildId) -> Result<(NodeKey, NodeKey, &LayoutNode), TreeError> {
        links::relocate::resolve_child(self, self.raw_handle(child))
    }

    /// Get the `NodeId` corresponding to the root node.
    pub fn root(&self) -> NodeId {
        NodeId::new(&self.owner, self.root, ROOT_INCARNATION)
    }

    /// Makes a node, and adds it as the last child of `parent`.
    pub fn add_node(&mut self, parent: &NodeId, params: LayoutParams) -> Result<ChildId, TreeError> {
        self.add_node_inner(parent, params, None)
    }

    /// Makes a node with a context, and adds it as the last child of `parent`.
    pub fn add_node_with_context(&mut self, parent: &NodeId, params: LayoutParams, context: T) -> Result<ChildId, TreeError> {
        self.add_node_inner(parent, params, Some(context))
    }

    /// Moves a node and its descendants. A rejected move leaves the tree unchanged.
    ///
    /// `Destination::Before` takes the destination parent from that sibling.
    pub fn move_node(&mut self, node: &ChildId, destination: Destination<'_>) -> Result<(), TreeError> {
        use links::relocate::MoveDestination;
        let node = self.raw_handle(node);
        let destination = match destination {
            Destination::LastChildOf(parent) => MoveDestination::LastChildOf(self.raw_handle(parent)),
            Destination::Before(sibling) => MoveDestination::Before(self.raw_handle(sibling)),
        };
        let key = node.key;
        // A subtree inserted since the last solve, moving among its parent's
        // children: the ordered frame reads its links when it applies it.
        let keeps_insert = self.batch.first().is_some_and(|batch| batch.moves_pending_insert(key)) && {
            let parent = self.nodes.get(key).and_then(|record| record.parent);
            let destination_parent = match &destination {
                MoveDestination::LastChildOf(handle) => Some(handle.key),
                MoveDestination::Before(handle) => self.nodes.get(handle.key).and_then(|record| record.parent),
            };
            parent.is_some() && parent == destination_parent
        };
        let retained_reorder = (|| {
            if keeps_insert { return None; }
            let moved = self.nodes.get(key)?;
            let parent = moved.parent?;
            let destination_parent = match &destination {
                MoveDestination::LastChildOf(handle) => handle.key,
                MoveDestination::Before(handle) => self.nodes.get(handle.key)?.parent?,
            };
            let params = self.params_table.get(self.nodes.get(parent)?.params);
            (parent == destination_parent && self.batch.first()?.can_retain_reorder(parent, params))
                .then_some((parent, self.previous_of(key), params.layout.arrangement))
        })();
        let live = self.nodes.len();
        let result = links::relocate::move_handles(self, node, destination, live);
        if result.is_ok() && keeps_insert && let Some(batch) = self.batch.first_mut() {
            batch.keep_moved_insert();
        }
        let new_previous = self.previous_of(key);
        if result.is_ok() && let Some((parent, old_previous, layout)) = retained_reorder
            && let Some(batch) = self.batch.first_mut()
        {
            // The parent and the moved node can change their first/next link.
            // The previous sibling at either end of the move can change next.
            batch.retain_reorder(
                &self.nodes,
                &self.params_table,
                [Some(parent), Some(key), old_previous, new_previous],
                parent,
                layout,
            );
        }
        result
    }

    /// Changes the params of a node. If the parent is disabled, the node stays disabled. A change of `disabled` also applies to the descendants, except that enabling leaves disabled those disabled by their own params (as `display: none` inside a shown element). Equal params cause no relayout.
    pub fn update_node_params(&mut self, node: &NodeId, params: LayoutParams) -> Result<(), TreeError> {
        self.update_parts(node, params, crate::incremental::Parts::ALL)
    }

    /// `update_node_params` for an edit that differs from the node's
    /// parameters only in the parts `among`: only those are compared.
    pub(crate) fn update_parts(&mut self, node: &NodeId, mut params: LayoutParams, among: crate::incremental::Parts) -> Result<(), TreeError> {
        let i = node.key();
        let parent = self.resolve_node(node)?.parent;
        // Its own visibility is the edit's only when the edit names it: a
        // part edit carries the stored flag, which its ancestors may have set.
        if among.has(crate::incremental::Parts::NODE) {
            self.set_own_disabled(i, params.node.disabled);
            if let Some(parent) = parent {
                params.node.disabled |= self.nodes.get(parent).ok_or(TreeError::StaleNode)?.disabled();
            }
        }
        if params.reframed() || params.layout.containment.avoids_corners() || params.layout.contour_spacing {
            self.any_turned = true;
        }
        // A contour-spaced parent's content size reads its children's
        // parameters (`geometry::contour_saving`), and a per-item one's
        // middle items whether a sibling pulls (`sizing_finish::pulled`),
        // not their slots: rebuild.
        let contour_parent = match parent {
            Some(parent) => self.nodes.get(parent).is_some_and(|p| {
                let params = self.params_table.get(p.params);
                params.layout.contour_spacing || params.layout.containment == crate::geometry::Containment::AvoidCornersPerItem
            }),
            None => false,
        };
        let node = self.nodes.get_mut(i).ok_or(TreeError::StaleNode)?;
        let old = *self.params_table.get(node.params);
        // Its children's clearance is the tree's to keep (`refresh_clearances`).
        if !core::mem::take(&mut self.keeping_clearance) {
            params.layout.clearance = old.layout.clearance;
        }
        // The parts the edit changes: all of them compared here, or only
        // the ones a typed setter wrote.
        let parts = crate::incremental::Parts::differing(&old, &params, among);
        if parts.is_empty() {
            return Ok(());
        }
        if let Some(batch) = self.batch.first_mut() {
            if contour_parent { batch.graph_changed(); } else { batch.parameters_changed(i, &old, &params, parts); }
        }
        let disabled_changed = old.node.disabled != params.node.disabled;
        node.params = self.params_table.replace(node.params, &params);
        node.identity = structural_guard::with_disabled(node.identity, params.node.disabled);
        if disabled_changed {
            self.set_subtree_disabled(i, params.node.disabled);
            if !params.node.disabled {
                self.restore_own_disabled(i);
            }
        }
        Ok(())
    }

    /// Removes a child and all its descendants, invalidating their handles.
    ///
    /// User context destructors run after the subtree has been removed.
    pub fn remove(&mut self, node: &ChildId) -> Result<(), TreeError> {
        let (i, parent, record) = self.resolve_child(node)?;
        let retired_leaf = if self.contexts.is_some() && record.first_child.is_none() { record.context } else { None };
        // An ordered frame records the removal (`batch::splice`); otherwise
        // only a frame's appended tail can be removed in place.
        let splice = self.batch.first().and_then(|batch| batch.removal_plan(&self.nodes, i, parent));
        let local_tail = if splice.is_some() { None } else { self.batch.first().and_then(|batch| batch.removable_tail(i)) };
        self.unlink(i, parent)?;
        if let Some(key) = retired_leaf {
            // A detached leaf has no remaining removal steps. Retire its
            // payload directly so it drops after the handle becomes stale.
            let removed = self.nodes.remove(i).ok_or(TreeError::StaleNode)?;
            self.params_table.release(removed.params);
            self.content_sizes.remove(i);
            let retired = self.contexts.as_mut().and_then(|contexts| contexts.remove(key));
            if let Some(tail) = local_tail && let Some(batch) = self.batch.first_mut() {
                batch.record_local_removal(tail);
            }
            if let Some(plan) = splice && let Some(batch) = self.batch.first_mut() {
                batch.record_removal(i, plan);
            }
            drop(retired);
            return Ok(());
        }
        let result = removal::remove_owned_tree(self, i);
        if result.is_ok() && let Some(tail) = local_tail && let Some(batch) = self.batch.first_mut() {
            batch.record_local_removal(tail);
        }
        if result.is_ok() && let Some(plan) = splice && let Some(batch) = self.batch.first_mut() {
            batch.record_removal(i, plan);
        }
        result
    }

    /// Read the node's `LayoutParams`.
    pub fn params(&self, node: &NodeId) -> Result<&LayoutParams, TreeError> {
        Ok(self.params_table.get(self.resolve_node(node)?.params))
    }

    /// Updates the context of a node and invalidates its intrinsic content measurement.
    pub fn update_node_context(&mut self, node: &NodeId, context: Option<T>) -> Result<(), TreeError> {
        let i = node.key();
        let retired = match (self.resolve_node(node)?.context, context) {
            (Some(key), Some(context)) => {
                let old = self.contexts.as_mut().and_then(|contexts| contexts.get_mut(key)).ok_or(TreeError::StaleNode)?;
                Some(core::mem::replace(old, context))
            }
            (Some(key), None) => {
                let retired = self.contexts.as_mut().and_then(|contexts| contexts.remove(key)).ok_or(TreeError::StaleNode)?;
                if let Some(node) = self.nodes.get_mut(i) { node.context = None; }
                Some(retired)
            }
            (None, Some(context)) => {
                let key = self.insert_context(context)?;
                if let Some(node) = self.nodes.get_mut(i) { node.context = Some(key); }
                None
            }
            (None, None) => None,
        };
        self.mark_content_dirty(i);
        drop(retired);
        Ok(())
    }

    fn measurement_inputs(&mut self, key: NodeKey) -> Option<(NodeId, Option<&mut T>)> {
        let node = self.nodes.get(key)?;
        let id = NodeId::new(&self.owner, key, incarnation(node.identity));
        let context = node.context.and_then(|key| self.contexts.as_mut()?.get_mut(key));
        Some((id, context))
    }

    fn record_context(&self, node: &LayoutNode) -> Option<&T> {
        let key = node.context?;
        self.contexts.as_ref()?.get(key)
    }

    /// Invalidates a node's intrinsic measurement after an in-place text or content edit.
    pub fn mark_content_changed(&mut self, node: &NodeId) -> Result<(), TreeError> {
        self.resolve_node(node)?;
        self.mark_content_dirty(node.key());
        Ok(())
    }

    fn mark_content_dirty(&mut self, i: NodeKey) {
        if let Some(node) = self.nodes.get(i) {
            if let Some(batch) = self.batch.first_mut() { batch.content_changed(i); }
            self.text_heights.invalidate_node(incarnation(node.identity));
            self.content_sizes.remove(i);
        }
    }

    /// Whether frames whose sizing follows the tree may skip the batch
    /// scheduler (the default). Disabling it schedules every frame, for
    /// tests and comparisons of the two evaluators. Takes effect at the
    /// next rebuild.
    #[doc(hidden)]
    pub fn set_ordered_frames(&mut self, enabled: bool) -> Result<(), TreeError> {
        if self.batch.is_empty() {
            self.batch.try_reserve_exact(1).map_err(|_| TreeError::Capacity)?;
            self.batch.push(batch::State::default());
        }
        self.batch[0].set_ordered_frames(enabled);
        Ok(())
    }

    /// Evaluates every sizing slot in isolation (`PARALLEL.md`, R2): each
    /// through working copies of the records it changes, merged when it
    /// commits. A check that isolated evaluation equals direct evaluation;
    /// off by default.
    #[doc(hidden)]
    pub fn set_isolated_evaluation(&mut self, enabled: bool) -> Result<(), TreeError> {
        if self.batch.is_empty() {
            self.batch.try_reserve_exact(1).map_err(|_| TreeError::Capacity)?;
            self.batch.push(batch::State::default());
        }
        self.batch[0].set_isolated_evaluation(enabled);
        Ok(())
    }

    /// Makes the next `solve_layout` measure and size every node again. Use it when the measure function changes, for example after a font change.
    pub fn invalidate(&mut self) {
        if let Some(batch) = self.batch.first_mut() { batch.invalidate(); }
        self.text_heights.clear::<crate::vec_memory::RustVec>();
        self.content_sizes.clear();
    }

    /// Enable pixel-grid rounding for output, or disable it with `None`.
    /// The scale is the number of physical pixels per logical pixel.
    pub fn set_pixel_scale(&mut self, pixels_per_logical_pixel: Option<PixelScale>) {
        self.pixel_scale = pixels_per_logical_pixel.map(PixelScale::get);
    }

    /// The parent of a node. Only the root has no parent.
    pub fn parent(&self, node: &NodeId) -> Result<Option<NodeId>, TreeError> {
        let Some(parent) = self.resolve_node(node)?.parent else { return Ok(None); };
        let record = self.nodes.get(parent).ok_or(TreeError::StaleNode)?;
        Ok(Some(NodeId::new(&self.owner, parent, incarnation(record.identity))))
    }

    /// Record the nodes whose published rectangle changes, for incremental
    /// rendering. Off by default; [`Self::take_moved`] drains the record.
    pub fn track_moved(&mut self, track: bool) {
        self.moved = track.then(Vec::new);
    }

    /// The nodes whose published rectangle changed, or became available,
    /// since the last call, in no particular order and possibly repeated.
    /// Empty unless [`Self::track_moved`] is on.
    pub fn take_moved(&mut self) -> Vec<NodeId> {
        let Some(moved) = self.moved.as_mut() else { return Vec::new() };
        let keys = core::mem::take(moved);
        keys.into_iter().filter_map(|key| self.nodes.get(key).map(|node| NodeId::new(&self.owner, key, incarnation(node.identity)))).collect()
    }

    /// The node's context, if it has one.
    pub fn context(&self, node: &NodeId) -> Result<Option<&T>, TreeError> {
        let key = self.resolve_node(node)?.context;
        Ok(key.and_then(|key| self.contexts.as_ref()?.get(key)))
    }

    /// The node's context, to edit in place. After an edit that changes what
    /// the measure callbacks return for the node, call
    /// [`Self::mark_content_changed`].
    pub fn context_mut(&mut self, node: &NodeId) -> Result<Option<&mut T>, TreeError> {
        let key = self.resolve_node(node)?.context;
        Ok(key.and_then(|key| self.contexts.as_mut()?.get_mut(key)))
    }

    /// The node's first child.
    pub fn first_child(&self, node: &NodeId) -> Result<Option<ChildId>, TreeError> {
        let first = self.resolve_node(node)?.first_child;
        Ok(self.child_handle(first))
    }

    /// The node's last child.
    pub fn last_child(&self, node: &NodeId) -> Result<Option<ChildId>, TreeError> {
        self.resolve_node(node)?;
        Ok(self.child_handle(self.last_of(node.key())))
    }

    /// The sibling after the node, under the same parent.
    pub fn next_sibling(&self, node: &NodeId) -> Result<Option<ChildId>, TreeError> {
        let next = self.resolve_node(node)?.next_sibling;
        Ok(self.child_handle(next))
    }

    /// The sibling before the node, under the same parent.
    pub fn prev_sibling(&self, node: &NodeId) -> Result<Option<ChildId>, TreeError> {
        self.resolve_node(node)?;
        Ok(self.child_handle(self.previous_of(node.key())))
    }

    fn child_handle(&self, key: Option<NodeKey>) -> Option<ChildId> {
        let key = key?;
        let record = self.nodes.get(key)?;
        Some(ChildId(NodeId::new(&self.owner, key, incarnation(record.identity))))
    }

    /// Get an iterator over the node's children.
    pub fn children<'a>(&'a self, node: &NodeId) -> Result<impl Iterator<Item = ChildId> + use<'a, T>, TreeError> {
        let first = self.resolve_node(node)?.first_child;
        Ok(self.child_records(first).map(move |(key, record)| {
            ChildId(NodeId::new(&self.owner, key, incarnation(record.identity)))
        }))
    }

    fn child_records(&self, first: Option<NodeKey>) -> impl Iterator<Item = (NodeKey, &LayoutNode)> + '_ {
        let lookup = |key| self.nodes.get(key).map(|node| (key, node));
        core::iter::successors(first.and_then(lookup), move |(_, node)| node.next_sibling.and_then(lookup))
            .take(self.nodes.len())
    }

    /// The last published rectangle in logical pixels.
    ///
    /// A new node or a disabled node has no available rectangle.
    pub fn layout(&self, node: &NodeId) -> Result<XyRect, TreeError> {
        output::lookup(self, node.belongs_to(&self.owner), node.key(), node.incarnation())
    }

    /// The child of a long stack (a column or row of at least 32 children,
    /// sized by its content) that an offset along it falls in, measured from
    /// the start of its first child, with a gap counted with the child before
    /// it: an O(log n) seek in the stack's summed extents (`FRAMEWORK.md`
    /// §6.1, §12.3), for a scroll offset's row or a point's child. As of the
    /// last solve; `None` when the stack keeps no sums, has a fractional
    /// child, or ends before the offset.
    pub fn stack_child_at(&self, stack: &NodeId, offset: Lu) -> Result<Option<NodeId>, TreeError> {
        let key = self.resolve_node(stack).map(|_| stack.key())?;
        Ok(self.batch.first().and_then(|state| state.stack_child_at(key, offset)).map(|child| self.node_id(child)))
    }

    /// The shape of the last solve's dependency graph, where the scheduler
    /// ran it: its sizing slots, edges and critical path. A diagnostic for
    /// how much a dependency-ordered schedule could run in parallel.
    #[doc(hidden)]
    pub fn dependency_profile(&self) -> Option<batch::DependencyProfile> {
        self.batch.first().and_then(|state| state.dependency_profile())
    }

    /// Whether `node` is a relayout boundary (`FRAMEWORK.md` §12.2): neither
    /// its parent nor its siblings read its layout, so an edit inside its
    /// subtree that leaves it a boundary (it may change what the node
    /// reads) changes no layout outside it. Derived from the reads the
    /// layout grammar declares, as of the last solve: `None` before the
    /// node has been laid out. It may miss a boundary, never invent one.
    pub fn relayout_boundary(&mut self, node: &NodeId) -> Result<Option<bool>, TreeError> {
        let key = self.resolve_node(node).map(|_| node.key())?;
        let mut batch = core::mem::take(&mut self.batch);
        let mut text = |_: NodeId, _: Option<&mut T>, _: Option<Lu>| Xy::new(Lu::ZERO, Lu::ZERO);
        let mut content = |_: NodeId, _: Option<&mut T>, _: ContentMeasureInput| Xy::new(Lu::ZERO, Lu::ZERO);
        let mut adapter = Adapter::new(self, &mut text, &mut content);
        let answer = batch.first_mut().and_then(|state| state.relayout_boundary(&mut adapter, key));
        self.batch = batch;
        answer.transpose().map_err(|_| TreeError::Capacity)
    }

    /// The scheduler's record for `key` after the last solve.
    pub(crate) fn solved_record(&self, key: NodeKey) -> Option<&NodeLayoutData> {
        self.batch.first()?.record(key)
    }

    /// A grid's track sizes across `vertical` as the last solve sized them from its items.
    pub(crate) fn solved_tracks(&self, key: NodeKey, vertical: bool) -> Option<&crate::grid_sizing::SizedTracks> {
        self.batch.first()?.resolved_tracks(key, vertical)
    }

    /// The warnings from the last `solve_layout`, including a `Cycle` warning for each size that was
    /// collapsed to break a dependency cycle. A rejected solve keeps the previous warnings.
    pub fn warnings(&self) -> &[LayoutWarning<NodeId>] {
        &self.warnings
    }

    /// Solves the layout. `window_size` is the size of the window, in logical pixels. The text of all nodes measures as zero.
    pub fn solve_layout(&mut self, window_size: Xy<Lu>) -> Result<BatchLayoutStats, BatchLayoutError> {
        self.solve(window_size, zero_text::<T>, zero_content::<T>, None)
    }

    /// Solves the layout. `window_size` is the size of the window, in logical pixels. `measure` gives the size of the text of a node, with its width optionally fixed to a wrap width.
    /// An unchanged node and width must produce the same measurement bits until
    /// its content or measurer is invalidated. The solver can reuse a measurement
    /// without calling `measure` again.
    pub fn solve_layout_with_measure(
        &mut self, window_size: Xy<Lu>,
        measure: impl FnMut(NodeId, Option<&mut T>, Option<Lu>) -> Xy<Lu>,
    ) -> Result<BatchLayoutStats, BatchLayoutError> {
        self.solve(window_size, measure, zero_content::<T>, None)
    }

    /// As [`Self::solve_layout_with_measure`], with `min_width` giving the
    /// width of a node's longest unbreakable run of text, which
    /// [`Size::MinContent`](crate::Size::MinContent) reads. Without it the
    /// solver measures the text wrapped at width zero, which is the same
    /// for a measurer that never breaks inside a word. The same rules for
    /// unchanged inputs apply.
    pub fn solve_layout_with_text_measures(
        &mut self, window_size: Xy<Lu>,
        measure: impl FnMut(NodeId, Option<&mut T>, Option<Lu>) -> Xy<Lu>,
        mut min_width: impl FnMut(NodeId, Option<&mut T>) -> Lu,
    ) -> Result<BatchLayoutStats, BatchLayoutError> {
        self.solve(window_size, measure, zero_content::<T>, Some(&mut min_width))
    }

    /// Solves the layout using a custom intrinsic content callback and zero text measurements.
    /// Apply the measurement requirements in [`Self::solve_layout_with_measurers`].
    pub fn solve_layout_with_content_measure(
        &mut self,
        window_size: Xy<Lu>,
        measure: impl FnMut(NodeId, Option<&mut T>, ContentMeasureInput) -> Xy<Lu>,
    ) -> Result<BatchLayoutStats, BatchLayoutError> {
        self.solve(window_size, zero_text::<T>, measure, None)
    }

    /// Solves the layout using callbacks for both text and custom intrinsic content.
    /// For unchanged content, each callback must return the same result bits for
    /// the same node and inputs. Call [`Self::mark_content_changed`] after in-place
    /// content edits and [`Self::invalidate`] when a measurer changes.
    ///
    /// When sizes depend on each other in a cycle, the size that closes each cycle
    /// collapses to zero and the rest of the layout is solved around it. The
    /// warnings name each collapsed size. Fixing the cycle restores the normal
    /// layout on the next solve.
    pub fn solve_layout_with_measurers(
        &mut self,
        window_size: Xy<Lu>,
        text: impl FnMut(NodeId, Option<&mut T>, Option<Lu>) -> Xy<Lu>,
        content: impl FnMut(NodeId, Option<&mut T>, ContentMeasureInput) -> Xy<Lu>,
    ) -> Result<BatchLayoutStats, BatchLayoutError> {
        self.solve(window_size, text, content, None)
    }

    fn solve(
        &mut self,
        window: Xy<Lu>,
        text: impl FnMut(NodeId, Option<&mut T>, Option<Lu>) -> Xy<Lu>,
        content: impl FnMut(NodeId, Option<&mut T>, ContentMeasureInput) -> Xy<Lu>,
        mut min_width: Option<&mut dyn FnMut(NodeId, Option<&mut T>) -> Lu>,
    ) -> Result<BatchLayoutStats, BatchLayoutError> {
        let mut text = text;
        let mut content = content;
        let scale = self.pixel_scale;
        // The batch scheduler solves every frame. The first solve, and the
        // first after a structural rebuild, captures its dependency graph.
        if self.batch.is_empty() {
            self.batch.try_reserve_exact(1)?;
            self.batch.push(batch::State::default());
        }
        if self.any_turned {
            self.refresh_clearances();
        }
        if let Some(state) = self.batch.first_mut() {
            state.any_turned |= self.any_turned;
        }
        let mut batch = core::mem::take(&mut self.batch);
        let previous_warnings = core::mem::take(&mut self.warnings);
        let population = self.nodes.len();
        let mut adapter = Adapter::new(self, &mut text, &mut content);
        adapter.min_width = match &mut min_width {
            Some(measure) => Some(&mut **measure),
            None => None,
        };
        let window = Xy::new(window.x, window.y);
        let result = batch[0].solve(&mut adapter, population, window, scale);
        self.batch = batch;
        if result.is_ok() {
            self.published = Published::Batch;
            // The scheduler has seen every removal: freed slots may now
            // name new nodes.
            self.nodes.release();
            if let Some(contexts) = &mut self.contexts {
                contexts.release();
            }
        } else {
            self.warnings = previous_warnings;
        }
        result
    }

    /// Keeps every corner-avoiding node's `children_clearance` its
    /// in-flow children's: on each side the least padding they have there,
    /// infinite for a picture (an image with no children) or an empty band
    /// across it (`band`), zero for a turned
    /// or transformed child, whose padding is in its own frame. Zero for a
    /// node with no in-flow children or with content of its own, which has no
    /// padding. A change is an edit of the node's layout, seeded as its
    /// padding's is (`NodeChange::between`).
    fn refresh_clearances(&mut self) {
        let mut changed = Vec::new();
        for (key, node) in self.nodes.iter() {
            let params = self.params_table.get(node.params);
            if !params.layout.containment.avoids_corners() { continue; }
            let clearance = self.clearance_of(key, params);
            if !clearance.same_input(&params.layout.clearance) {
                changed.push((key, clearance));
            }
        }
        for (key, clearance) in changed {
            let Some(node) = self.nodes.get(key) else { continue };
            let mut params = *self.params_table.get(node.params);
            params.layout.clearance = clearance;
            let id = self.node_id(key);
            self.keeping_clearance = true;
            let _ = self.update_parts(&id, params, crate::incremental::Parts::LAYOUT);
            self.keeping_clearance = false;
        }
    }

    /// A child with nothing in it that spans its parent on an axis (a
    /// photo's backdrop, a divider): no content to keep clear, so it runs
    /// to the edges like a picture.
    fn band(p: &LayoutParams) -> bool {
        let spans = |size: crate::Size| matches!(size, crate::Size::Fill | crate::Size::Frac(_));
        matches!(p.measure.text, crate::TextContent::None) && matches!(p.measure.custom, crate::ContentMeasure::None)
            && (spans(p.rules.size.x) || spans(p.rules.size.y))
    }

    fn clearance_of(&self, key: NodeKey, params: &LayoutParams) -> Xy<[Lu; 2]> {
        let none = Xy { x: [Lu::ZERO; 2], y: [Lu::ZERO; 2] };
        if !matches!(params.measure.text, crate::TextContent::None) || !matches!(params.measure.custom, crate::ContentMeasure::None) || params.measure.image.is_some() {
            return none;
        }
        let mut least = Xy { x: [Lu::INFINITY; 2], y: [Lu::INFINITY; 2] };
        let mut any = false;
        let mut child = self.nodes.get(key).and_then(|n| n.first_child);
        while let Some(c) = child {
            let Some(record) = self.nodes.get(c) else { break };
            let p = self.params_table.get(record.params);
            if !p.node.disabled && !p.item.free_placement {
                any = true;
                let own = if p.reframed() {
                    none
                } else if record.first_child.is_none() && (p.measure.image.is_some() || Self::band(p)) {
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
            child = record.next_sibling;
        }
        if any { least } else { none }
    }

    fn insert_context(&mut self, value: T) -> Result<DefaultKey, TreeError> {
        insert_optional_entry(&mut self.contexts, value)
    }

    fn add_node_inner(&mut self, parent: &NodeId, params: LayoutParams, context: Option<T>) -> Result<ChildId, TreeError> {
        self.resolve_node(parent)?;
        let last = self.last_of(parent.key());
        let parent = parent.key();
        let id = self.next_incarnation;
        let next = next_incarnation(self.nodes.len(), id).ok_or(TreeError::Capacity)?;
        let interned = self.params_table.intern(&params);
        let record = LayoutNode::initialized(interned, params.node.disabled, id);
        let (i, _) = match insert_record(&mut self.nodes, &mut self.contexts, record, context) {
            Ok(inserted) => inserted,
            Err(error) => {
                self.params_table.release(interned);
                return Err(error);
            }
        };
        self.set_own_disabled(i, params.node.disabled);
        self.next_incarnation = next;
        // A turned node turns off fast paths: it is read on its other axis.
        if params.reframed() || params.layout.containment.avoids_corners() || params.layout.contour_spacing {
            self.any_turned = true;
            if let Some(batch) = self.batch.first_mut() {
                batch.graph_changed();
            }
        }
        let batch_was_clean = self.batch.first().is_some_and(batch::State::can_record_tail);
        self.link(i, parent, last, None);
        if let Some(batch) = self.batch.first_mut()
            && !batch.record_insert(batch_was_clean, &self.nodes, i, parent)
        {
            batch.record_local_append(batch_was_clean, &self.nodes, i, parent, last);
        }
        Ok(ChildId(NodeId::new(&self.owner, i, id)))
    }

    fn link(&mut self, i: NodeKey, parent: NodeKey, prev: Option<NodeKey>, next: Option<NodeKey>) {
        use links::relocate::MoveEffects;
        self.before_attach(parent);
        links::attach(self, i, parent, prev, next);
        self.after_attach(i, parent);
    }

    /// Takes a node out of the children of its parent.
    fn unlink(&mut self, i: NodeKey, parent: NodeKey) -> Result<(), TreeError> {
        use links::relocate::MoveEffects;
        if !links::detach(self, i, parent) { return Err(TreeError::StaleNode); }
        self.after_detach(i, parent)
    }

    fn set_subtree_disabled(&mut self, root: NodeKey, disabled: bool) {
        links::set_subtree_visibility(self, root, disabled);
    }

    fn own_disabled(&self, key: NodeKey) -> bool {
        let index = key.index();
        self.own_disabled.get(index / 64).is_some_and(|word| word >> (index % 64) & 1 != 0)
    }

    fn set_own_disabled(&mut self, key: NodeKey, disabled: bool) {
        let (word, bit) = (key.index() / 64, key.index() % 64);
        if word >= self.own_disabled.len() {
            if !disabled {
                return;
            }
            self.own_disabled.resize(word + 1, 0);
        }
        if disabled { self.own_disabled[word] |= 1 << bit } else { self.own_disabled[word] &= !(1 << bit) }
    }

    /// After `root`'s subtree was enabled: disables again each descendant
    /// that its own params disable, with its subtree.
    fn restore_own_disabled(&mut self, root: NodeKey) {
        if self.own_disabled.iter().all(|&word| word == 0) {
            return;
        }
        let mut next = self.next_in_subtree(root, root, true);
        while let Some(node) = next {
            let own = self.own_disabled(node);
            if own {
                self.set_subtree_disabled(node, true);
            }
            next = self.next_in_subtree(root, node, !own);
        }
    }

    // Visit siblings last-to-first, the same order used to paint the SVG.
    fn next_in_subtree(&self, root: NodeKey, i: NodeKey, descend: bool) -> Option<NodeKey> {
        let child = if descend { self.last_of(i) } else { None };
        crate::tree_walk::next(self, root, i, child)
    }
}

impl<T> links::VisibilityModel for LayoutTree<T> {}

impl<T> links::VisibilityWalk for LayoutTree<T> {
    fn node_count(&self) -> usize { self.nodes.len() }

    fn change_visibility(&mut self, root: NodeKey, id: NodeKey, disabled: bool) -> Option<NodeKey> {
        let node = self.nodes.get_mut(id)?;
        links::apply_visibility(&mut node.identity, disabled);
        let mut params = *self.params_table.get(node.params);
        if params.node.disabled != node.disabled() {
            params.node.disabled = node.disabled();
            node.params = self.params_table.replace(node.params, &params);
        }
        self.next_in_subtree(root, id, true)
    }
}

trait OwnedArenaKey: ArenaKey {}

impl OwnedArenaKey for NodeKey {}
impl OwnedArenaKey for DefaultKey {}

impl<K: OwnedArenaKey, V> InsertionModel for SlotMap<K, V> {
    type Key = K;
    type Value = V;
}

impl<K: OwnedArenaKey, V> InsertionArena for SlotMap<K, V> {
    #[inline]
    fn empty_slots() -> Self { Self::default() }

    #[inline]
    fn count(&self) -> usize { self.len() }

    #[inline]
    fn try_reserve_slots(&mut self, additional: usize) -> Result<(), TreeError> {
        self.try_reserve(additional).map_err(|_| TreeError::Capacity)
    }

    #[inline]
    fn insert_reserved(&mut self, value: V) -> K { self.insert(value) }
}

impl ContextModel<DefaultKey> for LayoutNode {}

impl BindContext<DefaultKey> for LayoutNode {
    #[inline]
    fn bind_context(mut self, key: DefaultKey) -> Self {
        self.context = Some(key);
        self
    }
}

impl<T> HandleModel for LayoutTree<T> {
    type Key = NodeKey;
    type Record = LayoutNode;
}

impl<T> HandleLookup for LayoutTree<T> {
    #[inline]
    fn read_record(&self, key: NodeKey) -> Option<&LayoutNode> {
        self.nodes.get(key)
    }

    #[inline]
    fn identity_word(node: &LayoutNode) -> u64 { node.identity }
}

impl<T> output::Model for LayoutTree<T> {}

impl<T> output::Access for LayoutTree<T> {
    #[inline]
    fn rectangle(&self, key: NodeKey, record: &LayoutNode) -> (XyRect, bool) {
        (self.rects.get(key.index()).copied().unwrap_or(ZERO_RECT), record.disabled())
    }
}

impl<T> links::LinkModel for LayoutTree<T> {
    type Id = NodeKey;
}

impl<T> links::relocate::MoveEffects for LayoutTree<T> {
    #[inline]
    fn begin_move(&mut self) {}

    #[inline]
    fn same_link(&self, left: Option<NodeKey>, right: Option<NodeKey>) -> bool { left == right }

    #[inline]
    fn after_detach(&mut self, _: NodeKey, parent: NodeKey) -> Result<(), TreeError> {
        self.nodes.get(parent).map(|_| ()).ok_or(TreeError::StaleNode)
    }

    #[inline]
    fn before_attach(&mut self, _: NodeKey) {}

    #[inline]
    fn after_attach(&mut self, i: NodeKey, parent: NodeKey) {
        // Under a disabled parent the node is disabled; else it is as its
        // own params say (a node moved out from under a hidden ancestor
        // shows again).
        let disabled = self.own_disabled(i) || self.nodes.get(parent).is_some_and(|node| node.disabled());
        if self.nodes.get(i).is_some_and(|node| node.disabled() != disabled) {
            self.set_subtree_disabled(i, disabled);
            if !disabled {
                self.restore_own_disabled(i);
            }
        }
    }

    #[inline]
    fn finish_move(&mut self, _: NodeKey, _: NodeKey) {}
}

impl<T> LayoutTree<T> {
    /// `key`'s previous sibling: its raw `prev_sibling`, except for a first
    /// child, whose raw link names its parent's last child.
    #[inline]
    pub(crate) fn previous_of(&self, key: NodeKey) -> Option<NodeKey> {
        let node = self.nodes.get(key)?;
        let parent = node.parent?;
        if self.nodes.get(parent)?.first_child == Some(key) { None } else { node.prev_sibling }
    }

    /// `key`'s last child, kept in its first child's raw `prev_sibling`.
    #[inline]
    pub(crate) fn last_of(&self, key: NodeKey) -> Option<NodeKey> {
        let first = self.nodes.get(key)?.first_child?;
        self.nodes.get(first)?.prev_sibling
    }

    #[inline]
    fn set_raw_previous(&mut self, key: NodeKey, previous: Option<NodeKey>) {
        if let Some(node) = self.nodes.get_mut(key) {
            node.prev_sibling = previous;
        }
    }

    #[inline]
    fn set_next(&mut self, key: NodeKey, next: Option<NodeKey>) {
        if let Some(node) = self.nodes.get_mut(key) {
            node.next_sibling = next;
        }
    }

    #[inline]
    fn set_first(&mut self, key: NodeKey, first: Option<NodeKey>) {
        if let Some(node) = self.nodes.get_mut(key) {
            node.first_child = first;
        }
    }
}

impl<T> links::LinkStore for LayoutTree<T> {
    #[inline]
    fn read_links(&self, key: NodeKey) -> Option<links::Links<NodeKey>> {
        let mut links = self.nodes.get(key).map(links::project)?;
        links.previous = self.previous_of(key);
        links.last = self.last_of(key);
        Some(links)
    }

    fn attach_node(&mut self, node: NodeKey, parent: NodeKey, previous: Option<NodeKey>, next: Option<NodeKey>) {
        let last = self.last_of(parent);
        if let Some(record) = self.nodes.get_mut(node) {
            record.parent = Some(parent);
            record.next_sibling = next;
        }
        match previous {
            Some(previous) => {
                self.set_next(previous, Some(node));
                self.set_raw_previous(node, Some(previous));
            }
            None => {
                // The new first child carries the parent's last child.
                self.set_first(parent, Some(node));
                let last = if next.is_none() { Some(node) } else { last };
                self.set_raw_previous(node, last);
            }
        }
        match next {
            Some(next) => self.set_raw_previous(next, Some(node)),
            None => {
                // The new last child, recorded in the first child.
                if let Some(first) = self.nodes.get(parent).and_then(|record| record.first_child) {
                    self.set_raw_previous(first, Some(node));
                }
            }
        }
        if let Some(batch) = self.batch.first_mut() { batch.graph_changed(); }
    }

    fn detach_node(&mut self, node: NodeKey, parent: NodeKey) -> bool {
        if !self.nodes.contains_key(node) {
            return false;
        }
        let previous = self.previous_of(node);
        let next = self.nodes.get(node).and_then(|record| record.next_sibling);
        let last = self.last_of(parent);
        match previous {
            Some(previous) => self.set_next(previous, next),
            None => {
                self.set_first(parent, next);
                if let Some(next) = next {
                    self.set_raw_previous(next, last);
                }
            }
        }
        match next {
            Some(next) => {
                if previous.is_some() {
                    self.set_raw_previous(next, previous);
                }
            }
            None => {
                if let Some(first) = self.nodes.get(parent).and_then(|record| record.first_child) {
                    self.set_raw_previous(first, previous);
                }
            }
        }
        if let Some(record) = self.nodes.get_mut(node) {
            record.parent = None;
            record.next_sibling = None;
            record.prev_sibling = None;
        }
        if let Some(batch) = self.batch.first_mut() { batch.graph_changed(); }
        true
    }

    #[inline]
    fn edit_links(&mut self, key: NodeKey, edit: links::Edit<NodeKey>) {
        if let Some(node) = self.nodes.get_mut(key) {
            links::apply(node, edit);
            if let Some(batch) = self.batch.first_mut() { batch.graph_changed(); }
        }
    }
}

impl LayoutNode {
    fn has_published_rect(&self) -> bool {
        rectangle_available(self.identity, self.disabled())
    }
}

fn zero_text<T>(_: NodeId, _: Option<&mut T>, _: Option<Lu>) -> Xy<Lu> {
    Xy::new_symm(Lu::ZERO)
}

fn zero_content<T>(_: NodeId, _: Option<&mut T>, _: ContentMeasureInput) -> Xy<Lu> {
    Xy::new_symm(Lu::ZERO)
}

/// Gives a `LayoutTree` and a measure function to the solver.
struct Adapter<'a, T, M, C> {
    tree: &'a mut LayoutTree<T>,
    text: M,
    content: C,
    /// The host's longest-run text width, when it gave one.
    min_width: Option<&'a mut dyn FnMut(NodeId, Option<&mut T>) -> Lu>,
    // The solver's borrowed-data interface is total. A missing internal key
    // has no links or callbacks and its writes stay in this adapter.
    missing_layout: NodeLayoutData,
}

impl<'a, T, M, C> Adapter<'a, T, M, C> {
    fn new(tree: &'a mut LayoutTree<T>, text: M, content: C) -> Self {
        Self { tree, text, content, min_width: None, missing_layout: NodeLayoutData::new() }
    }
}

const MISSING_NODE_PARAMS: LayoutParams = LayoutParams { node: NodeParams { disabled: true, ..LayoutParams::DEFAULT.node }, ..LayoutParams::DEFAULT };

impl<T, M, C> Kernel for Adapter<'_, T, M, C>
where
    M: FnMut(NodeId, Option<&mut T>, Option<Lu>) -> Xy<Lu>,
    C: FnMut(NodeId, Option<&mut T>, ContentMeasureInput) -> Xy<Lu>,
{
    type NodeId = NodeKey;

    fn retains_output_rects(&self) -> bool { true }

    #[inline]
    fn stack_leaf_count_hint(&self, id: NodeKey) -> u32 {
        let _ = id;
        0
    }

    #[inline(always)]
    fn root(&self) -> NodeKey {
        self.tree.root
    }

    #[inline(always)]
    fn parent(&self, i: NodeKey) -> Option<NodeKey> {
        records::lookup(self.tree, i)?.parent
    }

    #[inline(always)]
    fn first_child(&self, i: NodeKey) -> Option<NodeKey> {
        records::lookup(self.tree, i)?.first
    }

    #[inline(always)]
    fn next_sibling(&self, i: NodeKey) -> Option<NodeKey> {
        records::lookup(self.tree, i)?.next
    }

    #[inline(always)]
    fn node_layout_params(&self, i: NodeKey) -> &LayoutParams {
        match records::lookup(self.tree, i) {
            Some(node) => self.tree.params_table.get(node.params),
            None => &MISSING_NODE_PARAMS,
        }
    }

    // The tree keeps no sizing words: the batch scheduler keeps them in its
    // own records and reads its source only through links, params and
    // callbacks. Every node reads as an empty record.
    #[inline(always)]
    fn node_layout_data(&self, i: NodeKey) -> &NodeLayoutData {
        let _ = i;
        &EMPTY_LAYOUT
    }

    #[inline(always)]
    fn node_layout_data_mut(&mut self, i: NodeKey) -> &mut NodeLayoutData {
        let _ = i;
        &mut self.missing_layout
    }

    #[inline(always)]
    fn layout_data(&mut self) -> &mut LayoutData<NodeKey> {
        &mut self.tree.layout_data
    }

    fn measure_text_width(&mut self, i: NodeKey) -> Lu {
        let Some((id, context)) = self.tree.measurement_inputs(i) else { return Lu::ZERO; };
        (self.text)(id, context, None).x
    }

    // The host's longest run, or, wrapped wherever it can, the widest line.
    fn measure_text_min_width(&mut self, i: NodeKey) -> Lu {
        let Some((id, context)) = self.tree.measurement_inputs(i) else { return Lu::ZERO; };
        match &mut self.min_width {
            Some(min_width) => min_width(id, context),
            None => (self.text)(id, context, Some(Lu::ZERO)).x,
        }
    }

    fn measure_text_height(&mut self, i: NodeKey, wrap_width: Option<Lu>) -> Lu {
        if let Some(width) = wrap_width {
            let Some(node) = self.tree.nodes.get(i) else { return Lu::ZERO; };
            let identity = incarnation(node.identity);
            let owner = &self.tree.owner;
            let contexts = &mut self.tree.contexts;
            let text = &mut self.text;
            let mut measure = |identity: u64, width| {
                let id = NodeId::new(owner, i, identity);
                let context = node.context.and_then(|key| contexts.as_mut()?.get_mut(key));
                text(id, context, Some(Lu::from_bits(width))).y.to_bits()
            };
            let bits = self.tree.text_heights.query::<crate::vec_memory::RustVec, _>(identity, width.to_bits(), &mut measure);
            return Lu::from_bits(bits);
        }
        let Some((id, context)) = self.tree.measurement_inputs(i) else { return Lu::ZERO; };
        (self.text)(id, context, wrap_width).y
    }

    fn measure_content(&mut self, i: NodeKey, input: ContentMeasureInput) -> Xy<Lu> {
        // The callback gives the same bits for the same node, input and
        // content, so a remembered result stands in for a call.
        let key = content_cache::key(&input);
        if let Some(size) = self.tree.content_sizes.get(i).and_then(|entries| entries.find(key)) {
            return size;
        }
        let Some((id, context)) = self.tree.measurement_inputs(i) else { return Xy::new_symm(Lu::ZERO); };
        let size = (self.content)(id, context, input);
        if let Some(entry) = self.tree.content_sizes.entry(i, Default::default) {
            entry.remember(key, size);
        }
        size
    }

    #[inline(always)]
    fn write_output_rect(&mut self, i: NodeKey, rect: XyRect, _local_rect: XyRect) {
        let index = i.index();
        if index >= self.tree.rects.len() {
            if self.tree.rects.try_reserve(index + 1 - self.tree.rects.len()).is_err() {
                return;
            }
            self.tree.rects.resize(index + 1, ZERO_RECT);
        }
        if let Some(node) = self.tree.nodes.get_mut(i) {
            let bits = |rect: &XyRect| [rect.x[0], rect.x[1], rect.y[0], rect.y[1]].map(Lu::to_bits);
            let slot = &mut self.tree.rects[index];
            let changed = node.identity & structural_guard::RECT_PUBLISHED == 0 || bits(slot) != bits(&rect);
            output::publish(slot, &mut node.identity, rect);
            if changed && let Some(moved) = self.tree.moved.as_mut() {
                moved.push(i);
            }
        }
    }

    fn layout_warning(&mut self, warning: LayoutWarning<NodeKey>) {
        // Retain the diagnostic if it fits even when amortized growth doesn't.
        if self.tree.warnings.try_reserve(1).is_ok()
            || self.tree.warnings.try_reserve_exact(1).is_ok()
        {
            let warning = warning.map_node(|id| self.tree.node_id(id));
            self.tree.warnings.push(warning);
        }
    }
}

impl<T, M, C> batch::MemoSource for Adapter<'_, T, M, C>
where
    M: FnMut(NodeId, Option<&mut T>, Option<Lu>) -> Xy<Lu>,
    C: FnMut(NodeId, Option<&mut T>, ContentMeasureInput) -> Xy<Lu>,
{
    fn batch_rectangle(&self, key: NodeKey) -> Option<XyRect> {
        self.tree.nodes.get(key)?;
        self.tree.rects.get(key.index()).copied()
    }

    fn restore_batch_rectangle(&mut self, key: NodeKey, rectangle: XyRect) {
        // A restored view publishes like a solved one.
        self.write_output_rect(key, rectangle, rectangle);
    }
}

const FONT_SIZE: Lu = Lu::px(12);
/// 0.6 of the font size: 7.2 px.
const CHAR_WIDTH: Lu = Lu::from_units(471_859);
/// 1.2 of the font size: 14.4 px.
const LINE_HEIGHT: Lu = Lu::from_units(943_718);
use text_scan::windows::{LineWidths, line_widths, scan_scalar_words};

/// A measure function for `solve_layout_with_measure` that matches the text of `LayoutTree::to_svg`.
pub fn measure_monospace_text<T: AsRef<str>>(_: NodeId, text: Option<&mut T>, wrap_width: Option<Lu>) -> Xy<Lu> {
    let text = text.as_deref().map_or("", T::as_ref);
    let bytes = text.as_bytes();
    if wrap_width.is_none() {
        if let Some(chars) = normalized_ascii_width(bytes) {
            return Xy::new(Lu::count_wide(chars as u128) * CHAR_WIDTH, if chars == 0 { Lu::ZERO } else { LINE_HEIGHT });
        }
    } else if text.is_ascii() {
        #[cfg(target_arch = "x86_64")]
        // A wide line typically has room for a vector's completed words.
        if let Some(first) = bytes.first_chunk::<16>()
            && max_line_chars(wrap_width) >= 55
            && text_scan::text_avx2_supported(text_scan::windows::TextAvx2::AsciiWrap)
            && let Some(last) = bytes.last_chunk::<16>()
        {
            // SAFETY: The CPU and OS support both required features.
            return unsafe { text_scan::measure_wrapped_avx2(bytes, first, last, LineWidths::new(wrap_width)) };
        }
        #[cfg(target_arch = "x86_64")]
        if let Some(last) = bytes.last_chunk::<16>() {
            return measure_ascii_wrapped(bytes, last, wrap_width);
        }
        return scan_scalar_words::<true>(bytes, LineWidths::new(wrap_width)).size();
    }
    measure_unicode(text, LineWidths::new(wrap_width))
}

#[inline(never)]
fn measure_unicode(text: &str, lines: LineWidths) -> Xy<Lu> {
    #[cfg(target_arch = "x86_64")]
    if text.len() >= 24
        && text_scan::text_avx2_supported(text_scan::windows::TextAvx2::UnicodeWrap)
    {
        // SAFETY: The detector checks the CPU and OS for every required feature.
        return unsafe { text_scan::measure_mixed_avx2(text, lines) };
    }

    scan_scalar_words::<false>(text.as_bytes(), lines).size()
}

#[cfg(target_arch = "x86_64")]
// Keep the long-input loop separate from the short-label measurement path.
#[inline(never)]
fn measure_ascii_wrapped(bytes: &[u8], last: &[u8; 16], wrap_width: Option<Lu>) -> Xy<Lu> {
    let mut lines = LineWidths::new(wrap_width);
    text_scan::for_each_ascii_word_width(bytes, last, &mut lines);
    lines.size()
}

#[cfg(target_arch = "x86_64")]
use ascii_width::width as normalized_ascii_width;

#[cfg(not(target_arch = "x86_64"))]
fn normalized_ascii_width(bytes: &[u8]) -> Option<usize> {
    use text_scan::windows::{ascii_space, count_ascii_pairs};

    if !bytes.is_ascii() { return None; }
    let Some((&first, rest)) = bytes.split_first() else { return Some(0) };
    let mut chars = usize::from(!ascii_space(first));
    let mut words = chars;
    // Limit each reduction to 64 byte pairs so the vectorized counters fit in byte lanes.
    let (preceding, preceding_tail) = bytes.get(..rest.len())?.as_chunks::<64>();
    let (following, following_tail) = rest.as_chunks::<64>();
    for (left, right) in preceding.iter().zip(following) {
        let (letters, starts) = count_ascii_pairs(left, right);
        chars = chars.saturating_add(usize::from(letters));
        words = words.saturating_add(usize::from(starts));
    }
    let (letters, starts) = count_ascii_pairs(preceding_tail, following_tail);
    chars = chars.saturating_add(usize::from(letters));
    words = words.saturating_add(usize::from(starts));
    Some(chars.saturating_add(words.saturating_sub(1)))
}

#[cfg(test)]
fn measure_word_widths(widths: impl Iterator<Item = usize>, wrap_width: Option<Lu>) -> Xy<Lu> {
    let mut lines = LineWidths::new(wrap_width);
    for word in widths {
        lines.add_word(word);
    }
    lines.size()
}

impl LineWidths {
    fn new(wrap_width: Option<Lu>) -> Self {
        line_widths(max_line_chars(wrap_width))
    }

    fn size(self) -> Xy<Lu> {
        Xy::new(Lu::count_wide(self.longest as u128) * CHAR_WIDTH, Lu::count_wide(self.count as u128) * LINE_HEIGHT)
    }
}

fn max_line_chars(wrap_width: Option<Lu>) -> usize {
    wrap_width.map_or(usize::MAX, |width| ((width / CHAR_WIDTH)).whole() as usize)
}

#[cfg(test)]
mod tests {
    #[allow(unused_imports)]
    use alloc::{borrow::ToOwned, boxed::Box, string::{String, ToString}, vec::Vec};
    use super::*;

    #[test]
    fn the_scheduler_solves_the_first_frame_and_keeps_its_graph() {
        let scale = PixelScale::new(Factor::from_f64(1.25));
        let window = Xy::new(Lu::from_px(100.25), Lu::from_px(50.75));
        let words = |rect: XyRect| [rect.x, rect.y].map(|edges| edges.map(Lu::to_bits));

        for resize_first in [false, true] {
            let mut tree = LayoutTree::<()>::new();
            let root = tree.root();
            let mut style = LayoutParams {
                rules: BoxRules { size: Xy::new_symm(Size::Pixels(Lu::from_px(10.375))), ..LayoutParams::DEFAULT.rules },
                ..LayoutParams::DEFAULT
            };
            let child = tree.add_node(&root, style).unwrap();
            tree.set_pixel_scale(scale);
            // The first frame captures the scheduler's graph.
            assert!(tree.solve_layout(window).unwrap().rebuilt_graph);
            assert_eq!(tree.batch.len(), 1);
            let initial = words(tree.layout(&child).unwrap());

            // An idle frame and a scale round trip keep the graph and the view.
            assert!(!tree.solve_layout(window).unwrap().rebuilt_graph);
            tree.set_pixel_scale(PixelScale::new(Factor::whole(2)));
            tree.set_pixel_scale(scale);
            assert!(!tree.solve_layout(window).unwrap().rebuilt_graph);
            assert_eq!(words(tree.layout(&child).unwrap()), initial);

            let changed_window = if resize_first {
                let resized = Xy::new(Lu::from_px(120.25), Lu::from_px(70.75));
                assert!(!tree.solve_layout(resized).unwrap().rebuilt_graph);
                resized
            } else {
                window
            };
            // A placement edit keeps the graph too.
            style.item.position.x = Pos::End;
            tree.update_node_params(&child, style).unwrap();
            assert!(!tree.solve_layout(changed_window).unwrap().rebuilt_graph);
            assert_ne!(words(tree.layout(&child).unwrap()), initial);

            let mut fresh = tree.clone();
            fresh.solve_layout(changed_window).unwrap();
            for key in [root.key(), child.key()] {
                assert_eq!(tree.layout(&tree.node_id(key)).map(words), fresh.layout(&fresh.node_id(key)).map(words));
            }
        }
    }

    #[test]
    fn absent_adapter_key_has_no_links_callbacks_or_live_layout_writes() {
        let mut tree = LayoutTree::<()>::new();
        let root = tree.root();
        let child = tree.add_node(&root, LayoutParams::DEFAULT).unwrap();
        tree.remove(&child).unwrap();
        let key = child.key();
        let rect = Xy::new_symm([Lu::ZERO, Lu::px(10)]);
        let mut adapter = Adapter::new(&mut tree,
            |_: NodeId, _: Option<&mut ()>, _: Option<Lu>| panic!("text measured for an absent node"),
            |_: NodeId, _: Option<&mut ()>, _: ContentMeasureInput| panic!("content measured for an absent node"),
        );
        assert_eq!(adapter.parent(key), None);
        assert_eq!(adapter.first_child(key), None);
        assert_eq!(adapter.next_sibling(key), None);
        assert!(adapter.node_layout_params(key).node.disabled);
        let root_layout = adapter.node_layout_data(root.key()).size();
        adapter.node_layout_data_mut(key).values[slot_index(Axis::X, Kind::Final)] = crate::units::Lu::px(10);
        assert_eq!(adapter.node_layout_data(root.key()).size(), root_layout);
        assert_eq!(adapter.measure_text_width(key), Lu::ZERO);
        assert_eq!(adapter.measure_text_height(key, Some(Lu::px(10))), Lu::ZERO);
        let input = ContentMeasureInput {
            axis: Axis::X, known_dimensions: Xy::new_symm(None), max_size: Xy::new_symm(None),
        };
        assert_eq!(adapter.measure_content(key, input), Xy::new_symm(Lu::ZERO));
        adapter.write_output_rect(key, rect, rect);
        assert_eq!(adapter.tree.layout(&root), Err(TreeError::LayoutUnavailable));
    }

    #[test]
    fn last_incarnation_remains_live_across_publication_and_capacity_failure() {
        let mut tree = LayoutTree::<()>::with_capacity(0).unwrap();
        let root = tree.root();
        // The last incarnation whose successor still fits in the word.
        tree.next_incarnation = u64::MAX - (2 * structural_guard::INCARNATION_STEP - 1);
        let child = tree.add_node(&root, LayoutParams::DEFAULT).unwrap();
        assert_eq!(tree.add_node(&root, LayoutParams::DEFAULT), Err(TreeError::Capacity));
        assert!(tree.children(&root).unwrap().eq([child.clone()]));
        assert_eq!(tree.layout(&child), Err(TreeError::LayoutUnavailable));

        tree.solve_layout(Xy::new_symm(Lu::px(40))).unwrap();
        assert_eq!(tree.layout(&child), Ok(Xy::new_symm([Lu::ZERO, Lu::px(40)])));
        tree.update_node_params(&child, LayoutParams { node: NodeParams { disabled: true, ..LayoutParams::DEFAULT.node }, ..LayoutParams::DEFAULT }).unwrap();
        assert_eq!(tree.layout(&child), Err(TreeError::LayoutUnavailable));
        assert!(tree.children(&root).unwrap().eq([child.clone()]));
        tree.remove(&child).unwrap();
        assert_eq!(tree.layout(&child), Err(TreeError::StaleNode));
    }

    #[test]
    fn prepared_pixels_follow_stack_style_and_visibility_edits() {
        let mut tree = LayoutTree::<()>::new();
        let root = tree.root();
        let mut frame = *tree.params(&root).unwrap();
        frame.layout.arrangement = ChildrenLayout::Sequence {
            axis: Axis::X,
            arrange: Arrange::Start,
            spacing: Lu::ONE,
            lines: None,
        };
        tree.update_node_params(&root, frame).unwrap();
        let mut params = LayoutParams {
            rules: BoxRules { size: Xy::new_symm(Size::Pixels(Lu::px(10))), ..LayoutParams::DEFAULT.rules },
            item: ItemParams { position: Xy::new_symm(Pos::Start), ..LayoutParams::DEFAULT.item },
            ..LayoutParams::DEFAULT
        };
        let first = tree.add_node(&root, params).unwrap();
        let second = tree.add_node(&root, params).unwrap();
        let window = Xy::new_symm(Lu::px(100));
        tree.solve_layout(window).unwrap();
        tree.invalidate();
        tree.solve_layout(window).unwrap();
        assert_eq!(tree.layout(&second).unwrap().x, [Lu::px(11), Lu::px(21)]);

        params.item.position.y = Pos::End;
        tree.update_node_params(&first, params).unwrap();
        tree.invalidate();
        tree.solve_layout(window).unwrap();
        assert_eq!(tree.layout(&first).unwrap().y, [Lu::px(90), Lu::px(100)]);

        params.item.free_placement = true;
        tree.update_node_params(&first, params).unwrap();
        frame.node.disabled = true;
        tree.update_node_params(&root, frame).unwrap();
        frame.node.disabled = false;
        tree.update_node_params(&root, frame).unwrap();
        for _ in 0..2 {
            tree.invalidate();
            tree.solve_layout(window).unwrap();
            assert_eq!(tree.layout(&first).unwrap().y, [Lu::px(90), Lu::px(100)]);
            assert_eq!(tree.layout(&second).unwrap().x, [Lu::ZERO, Lu::px(10)]);
        }
    }

    #[test]
    fn numeric_placement_tracks_weight_and_clamped_style_edits() {
        let mut tree: LayoutTree = LayoutTree::new();
        let root = tree.root();
        tree.set_pixel_scale(Some(PixelScale::new(Factor::from_f64(1.25)).unwrap()));
        let mut group_style = LayoutParams {
            rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(125)), Size::Pixels(Lu::from_px(34.5))), max: Xy::new(Some(Size::Pixels(Lu::from_px(101.25))), None), ..LayoutParams::DEFAULT.rules },
            layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: Lu::from_px(2.25), lines: None }, ..LayoutParams::DEFAULT.layout },
            item: ItemParams { position: Xy::new_symm(Pos::Start), ..LayoutParams::DEFAULT.item },
            ..LayoutParams::DEFAULT
        };
        let group = tree.add_node(&root, group_style).unwrap();
        let left = tree.add_node(&group, LayoutParams::DEFAULT).unwrap();
        let right = tree.add_node(&group, LayoutParams::DEFAULT).unwrap();
        let peer = tree.add_node(&root, LayoutParams {
            rules: BoxRules { size: Xy::new_symm(Size::Pixels(Lu::px(9))), ..LayoutParams::DEFAULT.rules },
            ..LayoutParams::DEFAULT
        }).unwrap();
        for _ in 0..6 {
            tree.add_node(&root, LayoutParams::DEFAULT).unwrap();
        }
        let window = Xy::new(Lu::px(200), Lu::px(110));
        tree.solve_layout(window).unwrap();
        let mut left_style = *tree.params(&left).unwrap();
        let words = |r: XyRect| [r.x, r.y].map(|edges| edges.map(Lu::to_bits));
        for weight in [crate::Factor::from_f64(2.5), crate::Factor::ONE, crate::Factor::whole(3)] {
            let previous_right = tree.layout(&right).unwrap();
            left_style.item.fill_weight = weight;
            tree.update_node_params(&left, left_style).unwrap();
            group_style.item.position.x = Pos::Pixels(weight * Lu::from_px(8.25));
            group_style.rules.size.x = Size::Pixels(Lu::px(135) + Lu::ONE.scale(weight));
            tree.update_node_params(&group, group_style).unwrap();
            let mut full = tree.clone();
            full.solve_layout(window).unwrap();
            assert!(matches!(tree.solve_layout(window), Ok(_)));
            assert_ne!(tree.layout(&right).unwrap(), previous_right);
            for node in [&group, &left, &right, &peer] {
                assert_eq!(words(tree.layout(node).unwrap()), words(full.layout(&full.node_id(node.key())).unwrap()));
            }
        }
    }

    #[test]
    fn placement_only_edits_retain_exact_geometry() {
        let modes = [
            ChildrenLayout::Free,
            ChildrenLayout::Sequence { axis: Axis::Y, spacing: Lu::from_px(1.375), arrange: Arrange::Center, lines: None },
            ChildrenLayout::Sequence { axis: Axis::X, spacing: Lu::from_px(1.75), arrange: Arrange::End, lines: Some(crate::declarations::Lines::new(Lu::from_px(2.625))) },
            ChildrenLayout::Grid {
                columns: MainAxisCellSize::Count(2), spacing_x: Lu::from_px(3.125), spacing_y: Lu::from_px(2.375),
                main_axis: Axis::X, backfill: false, lanes: false
            },
        ];
        for mode in modes {
            let mut tree = LayoutTree::<()>::new();
            tree.set_pixel_scale(Some(PixelScale::try_from(Factor::from_f64(1.25)).unwrap()));
            let root = tree.root();
            tree.update_node_params(&root, LayoutParams {
                rules: BoxRules { padding: Xy::new_symm([Lu::from_px(1.375), Lu::from_px(2.625)]), ..LayoutParams::DEFAULT.rules },
                layout: ChildrenParams { arrangement: mode, ..LayoutParams::DEFAULT.layout },
                ..LayoutParams::DEFAULT
            }).unwrap();
            let leaf = LayoutParams {
                rules: BoxRules { size: Xy::new(Size::Pixels(Lu::from_px(26.375)), Size::Pixels(Lu::from_px(17.125))), ..LayoutParams::DEFAULT.rules },
                item: ItemParams { position: Xy::new_symm(Pos::Start), ..LayoutParams::DEFAULT.item },
                ..LayoutParams::DEFAULT
            };
            let clean = tree.add_node(&root, leaf).unwrap();
            let branch = tree.add_node(&root, LayoutParams {
                layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: Lu::from_px(1.75), lines: None }, ..leaf.layout },
                ..leaf
            }).unwrap();
            let nested = tree.add_node(&branch, LayoutParams {
                rules: BoxRules { size: Xy::new_symm(Size::Pixels(Lu::from_px(6.125))), ..leaf.rules },
                ..leaf
            }).unwrap();
            tree.add_node(&branch, LayoutParams { rules: BoxRules { size: Xy::new_symm(Size::Pixels(Lu::from_px(4.375))), ..leaf.rules }, ..leaf }).unwrap();
            let free = tree.add_node(&root, LayoutParams { item: ItemParams { free_placement: true, ..leaf.item }, ..leaf }).unwrap();
            let viewport = Xy::new(Lu::from_px(74.25), Lu::from_px(83.75));
            tree.solve_layout(viewport).unwrap();
            let clean_rect = tree.layout(&clean).unwrap();
            let nested_rect = tree.layout(&nested).unwrap();

            let mut branch_params = *tree.params(&branch).unwrap();
            branch_params.item.position.x = Pos::End;
            branch_params.layout.origin_flipped.x = true;
            tree.update_node_params(&branch, branch_params).unwrap();
            let mut free_params = *tree.params(&free).unwrap();
            free_params.item.position = Xy::new(Pos::Pixels(Lu::from_px(99.25)), Pos::Pixels(Lu::from_px(19.125)));
            free_params.item.anchor = Xy::new_symm(Anchor::Center);
            free_params.item.window_overflow.x = WindowOverflow::Clamp;
            tree.update_node_params(&free, free_params).unwrap();

            let mut full = tree.clone();
            // The edit is solved incrementally; the clone captures afresh.
            assert!(tree.solve_layout(viewport).is_ok());
            full.solve_layout(viewport).unwrap();
            assert_eq!(tree.layout(&clean).unwrap(), clean_rect);
            assert_ne!(tree.layout(&nested).unwrap(), nested_rect);
            assert!(tree.warnings().is_empty());
            for key in tree.nodes.keys() {
                let actual = tree.layout(&tree.node_id(key)).unwrap();
                let expected = full.layout(&full.node_id(key)).unwrap();
                assert_eq!(actual.x.map(Lu::to_bits), expected.x.map(Lu::to_bits), "{mode:?}");
                assert_eq!(actual.y.map(Lu::to_bits), expected.y.map(Lu::to_bits), "{mode:?}");
            }
        }
    }

    #[test]
    fn contexts_follow_nodes_through_cloning_moving_and_reuse() {
        let mut tree = LayoutTree::<String>::new();
        let root = tree.root();
        let parent = tree.add_node(&root, LayoutParams::DEFAULT).unwrap();
        let params = LayoutParams {
            rules: BoxRules { size: Xy::new_symm(Size::FitContent), ..LayoutParams::DEFAULT.rules },
            measure: Measure { text: TextContent::Fixed, ..LayoutParams::DEFAULT.measure },
            ..LayoutParams::DEFAULT
        };
        let node = tree.add_node(&root, params).unwrap();
        let window = Xy::new_symm(Lu::px(200));

        tree.update_node_context(&node, Some("雪".into())).unwrap();
        tree.solve_layout_with_measure(window, measure_monospace_text).unwrap();
        assert!(tree.to_svg_with_text().contains(">雪</text>"));

        let mut cloned = tree.clone();
        let cloned_node = cloned.node_id(node.key()).as_child().unwrap();
        let cloned_parent = cloned.node_id(parent.key());
        cloned.update_node_context(&cloned_node, Some("café".into())).unwrap();
        cloned.move_node(&cloned_node, Destination::LastChildOf(&cloned_parent)).unwrap();
        cloned.solve_layout_with_measure(window, measure_monospace_text).unwrap();
        assert!(cloned.to_svg_with_text().contains(">café</text>"));
        assert!(tree.to_svg_with_text().contains(">雪</text>"));

        cloned.update_node_context(&cloned_node, None).unwrap();
        cloned.solve_layout_with_measure(window, measure_monospace_text).unwrap();
        assert!(!cloned.to_svg_with_text().contains(">café</text>"));
        cloned.remove(&cloned_node).unwrap();
        let reused = cloned.add_node_with_context(&cloned_parent, params, "été".into()).unwrap();
        assert_ne!(cloned_node, reused);
        cloned.solve_layout_with_measure(window, measure_monospace_text).unwrap();
        assert!(cloned.to_svg_with_text().contains(">été</text>"));
    }

    #[test]
    fn monospace_measurement_counts_normalized_unicode_lines() {
        let root = LayoutTree::<()>::new().root();
        let mut text = " \tÅβ\u{2003}猫  four\n";
        for (width, chars, lines) in [(None, 9, 1), (Some(CHAR_WIDTH * Lu::px(4)), 4, 2), (Some(Lu::ZERO), 4, 3)] {
            assert_eq!(
                measure_monospace_text(root.clone(), Some(&mut text), width),
                Xy::new(Lu::px(chars as i32) * CHAR_WIDTH, Lu::px(lines as i32) * LINE_HEIGHT),
            );
        }
        assert_eq!(measure_monospace_text::<&str>(root, None, None), Xy::new_symm(Lu::ZERO));
    }

    #[test]
    fn unwrapped_measurement_uses_character_counts_after_a_non_ascii_byte() {
        let root = LayoutTree::<()>::new().root();
        for prefix in [0, 8, 15, 16, 31, 32, 127, 128, 259, 4101, 8201] {
            let mut text = "x".repeat(prefix);
            text.push_str("  \u{2003}é猫 ");
            let chars = if prefix == 0 { 2 } else { prefix + 3 };
            assert_eq!(
                measure_monospace_text(root.clone(), Some(&mut text), None),
                Xy::new(Lu::px(chars as i32) * CHAR_WIDTH, LINE_HEIGHT),
            );
        }
    }

    #[test]
    fn short_ascii_wrapping_keeps_word_boundaries() {
        let root = LayoutTree::<()>::new().root();
        for mut text in ["", " \t\x0b\n", "  aa\t\x0b bb  c\r\n", " abcdef "] {
            for width in [Some(Lu::ZERO), Some(CHAR_WIDTH * Lu::px(4)), Some(CHAR_WIDTH * Lu::px(6))] {
                let expected = measure_word_widths(text.split_whitespace().map(str::len), width);
                assert_eq!(measure_monospace_text(root.clone(), Some(&mut text), width), expected);
            }
        }
    }

    #[test]
    fn wrapped_measurement_matches_scalar_at_vector_boundaries() {
        let root = LayoutTree::<()>::new().root();
        let widths = [Lu::ZERO, Lu::px(16), Lu::px(54), Lu::px(55), Lu::px(75), Lu::px(130)].map(|chars| Some((chars + Lu::from_px(0.25)) * CHAR_WIDTH));
        for source in [
            " x y z a b c d e f g h i j k l m n o p q r s t u v w x y z".repeat(6),
            " aaaa\t bbbb \x0bcccc ddddd e\n ffffff \x0c ggggggg ".repeat(8),
            format!("{}  word    word  {}", "x".repeat(100), "y".repeat(160)),
            " ".repeat(260),
        ] {
            for len in 14..=source.len() {
                let mut input = &source[..len];
                for width in widths {
                    let expected = measure_word_widths(input.split_whitespace().map(str::len), width);
                    assert_eq!(measure_monospace_text(root.clone(), Some(&mut input), width), expected, "length {len}, width {width:?}");
                }
            }
        }
        for prefix in [15, 16, 17, 30, 31, 32, 33, 63, 64, 65] {
            for suffix in [0, 1, 31, 64] {
                let mut input = format!("{}é\u{2003}猫{}", "x".repeat(prefix), "y".repeat(suffix));
                for width in widths {
                    let expected = measure_word_widths(input.split_whitespace().map(|word| word.chars().count()), width);
                    assert_eq!(measure_monospace_text(root.clone(), Some(&mut input), width), expected);
                }
            }
        }
    }

    #[test]
    fn subtree_operations_preserve_siblings_and_context_drop_order() {
        struct Context<'a>(u8, &'a core::cell::RefCell<Vec<u8>>);
        impl Drop for Context<'_> {
            fn drop(&mut self) {
                self.1.borrow_mut().push(self.0);
            }
        }
        let dropped = core::cell::RefCell::new(Vec::new());
        let mut tree = LayoutTree::new();
        let root = tree.root();
        let mut add = |parent: &NodeId, label| {
            tree.add_node_with_context(parent, LayoutParams::DEFAULT, Context(label, &dropped)).unwrap()
        };
        let left = add(&root, 0);
        let subtree = add(&root, 1);
        let right = add(&root, 2);
        let first = add(&subtree, 3);
        let last = add(&subtree, 4);
        let nested = add(&last, 5);
        tree.update_node_params(&subtree, LayoutParams { node: NodeParams { disabled: true, ..LayoutParams::DEFAULT.node }, ..LayoutParams::DEFAULT }).unwrap();
        assert!([&subtree, &first, &last, &nested].into_iter().all(|id| tree.params(id).unwrap().node.disabled));
        assert!([&root, &left, &right].into_iter().all(|id| !tree.params(id).unwrap().node.disabled));
        tree.remove(&subtree).unwrap();
        assert_eq!(dropped.borrow().as_slice(), &[1, 4, 5, 3]);
        assert!(tree.children(&root).unwrap().eq([left, right]));
    }

}

#[cfg(test)]
mod text_measure_binding_tests {
    use super::*;
    use std::{cell::Cell, rc::Rc};

    fn query(
        tree: &mut LayoutTree<Rc<Cell<u64>>>,
        key: NodeKey,
        width: Lu,
        add_bits: u64,
    ) -> (u64, usize) {
        let mut calls = 0;
        let mut adapter = Adapter::new(
            tree,
            |_: NodeId, value: Option<&mut Rc<Cell<u64>>>, width: Option<Lu>| {
                calls += 1;
                // A second width answers apart, so the memo must key by it.
                let bits = if width == Some(Lu::ONE) {
                    0x8000_0000
                } else {
                    value.map_or(0, |value| value.get()).wrapping_add(add_bits)
                };
                Xy::new(Lu::ZERO, Lu::from_bits(bits))
            },
            |_: NodeId, _: Option<&mut Rc<Cell<u64>>>, _: ContentMeasureInput| Xy::new_symm(Lu::ZERO),
        );
        let bits = adapter.measure_text_height(key, Some(width)).to_bits();
        (bits, calls)
    }

    #[test]
    fn wrapped_height_memo_binds_exact_inputs_and_owned_invalidations() {
        const NAN: u64 = 0x7fa0_0032;
        let mut tree = LayoutTree::new();
        let root = tree.root();
        let parent = tree.add_node(&root, LayoutParams::DEFAULT).unwrap();
        let node = tree.add_node_with_context(&root, LayoutParams::DEFAULT, Rc::new(Cell::new(NAN))).unwrap();
        tree.layout_data.has_flow = true;
        assert_eq!(query(&mut tree, node.key(), Lu::ZERO, 0), (NAN, 1));
        assert_eq!(query(&mut tree, node.key(), Lu::ONE, 0), (0x8000_0000, 1));
        assert_eq!(query(&mut tree, node.key(), Lu::ZERO, 0), (NAN, 0));
        assert_eq!(query(&mut tree, node.key(), Lu::ONE, 0), (0x8000_0000, 0));

        tree.move_node(&node, Destination::LastChildOf(&parent)).unwrap();
        assert_eq!(query(&mut tree, node.key(), Lu::ZERO, 0), (NAN, 0));

        let replacement = Rc::new(Cell::new(17));
        tree.update_node_context(&node, Some(replacement.clone())).unwrap();
        assert_eq!(query(&mut tree, node.key(), Lu::ZERO, 0), (17, 1));
        replacement.set(27);
        tree.mark_content_changed(&node).unwrap();
        assert_eq!(query(&mut tree, node.key(), Lu::ZERO, 0), (27, 1));
        assert_eq!(query(&mut tree, node.key(), Lu::ZERO, 0), (27, 0));

        let mut independent = tree.clone();
        assert_eq!(query(&mut independent, node.key(), Lu::ZERO, 10), (37, 1));
        tree.invalidate();
        assert_eq!(query(&mut tree, node.key(), Lu::ZERO, 5), (32, 1));

        tree.remove(&node).unwrap();
        assert_eq!(query(&mut tree, node.key(), Lu::ZERO, 5), (0, 0));
        let new_node = tree.add_node_with_context(&root, LayoutParams::DEFAULT, Rc::new(Cell::new(47))).unwrap();
        assert_eq!(query(&mut tree, new_node.key(), Lu::ZERO, 5), (52, 1));
    }
}
