#![doc = include_str!("../README.md")]

#![warn(missing_docs)]
#![no_std]

#[allow(unused_imports)]
use alloc::vec::Vec;
#[macro_use]
extern crate alloc;
#[cfg(any(feature = "std", test))]
extern crate std;

/// Whether the CPU has a target feature: detected at run time with `std`,
/// and decided by the compile-time target features without it.
#[cfg(target_arch = "x86_64")]
macro_rules! cpu_has {
    ($feature:tt) => {{
        #[cfg(any(feature = "std", test))]
        let found = std::is_x86_feature_detected!($feature);
        #[cfg(not(any(feature = "std", test)))]
        let found = cfg!(target_feature = $feature);
        found
    }};
}

/// Float rounding that `core` lacks: std's methods, or `libm`'s bit-identical
/// implementations without std.
#[allow(dead_code)]
pub(crate) mod float {
    #[inline(always)]
    pub(crate) fn round_f64(value: f64) -> f64 {
        #[cfg(any(feature = "std", test))]
        return value.round();
        #[cfg(not(any(feature = "std", test)))]
        return libm::round(value);
    }
}

#[macro_use]
mod child_walk;
#[macro_use]
mod solve;
mod declarations;
mod specializations;
mod geometry;
/// Greedy line breaking with a width per line (`GEOMETRY.md` §6).
pub mod shaped_lines;
pub use geometry::{Containment, Fit, LayoutTransform, Linear, Outline, aspect_area, band_span, contain, contour_start, contour_start_after, declared_bound, footprint, insets, item_insets, item_region, max_area, reflow_width, region, sin_cos_degrees};
#[allow(dead_code)] // The standalone experiment also uses the slice-based kernel API.
mod batch_order;
mod dirty_sweep;
mod dependency_rows;
mod cycle_cut;
#[allow(dead_code)] // Verified in proofs/robust_order.rs; the scheduler now cuts back edges instead.
mod robust_order;
mod fill_budget;
mod flow;
mod node_data;
mod node_flags;
pub mod measurement;
mod place;
mod full_layout;
mod placement_adapter;
mod placement_geometry;
mod layout_facts;
mod grid_template;
mod grid_content;
mod grid_sizing;
mod grid_place;
mod lanes;
mod wrap_balance;
mod attribute_grammar;
#[allow(dead_code)] // used from F3 on (`docs/history/FRAMEWORK.md` §18)
mod sum_tree;
#[allow(dead_code)]
pub(crate) mod units;
pub use units::{Factor, Lu};
#[allow(dead_code)]
pub(crate) mod length;
mod arrangement;
mod model;
pub use model::{Arrangement, Grid, GridItem, Handle, Item, Layout, LayoutKind, NodeSpec, Overlay, OverlayItem, Place, Sequence, SequenceItem};
pub use layout_facts::{GridGeometry, LayoutFacts};
mod packed_stack_leaf;
mod placement_work;
mod prepare_frame;
mod prepare_leaf;
mod prepare_nodes;
mod sizing_pass;
mod tree_walk;
mod vec_memory;
mod work_stack;
mod incremental;
mod params_table;
pub use params_table::{ParamsId, ParamsTable};
mod layout_tree;


use core::fmt::Debug;

pub use declarations::{Axis, BoxRules, ChildrenLayout, ChildrenParams, ItemParams, Measure, NodeParams, ContentMeasure, GridTemplate, GridTracks, LayoutParams, MainAxisCellSize, Margin, MAX_GRID_TRACKS, FillUnit, Size, SizeBase, SizeRule, TextContent, Track, TrackMax, TrackMin, LastLine, Lines, Xy, XyRect};
pub(crate) use declarations::{X, Y};
pub use placement_geometry::{Anchor, Arrange, Pos, WindowOverflow};
pub use solve::NodeLayoutData;
pub(crate) use solve::*;
pub(crate) use flow::*;
pub(crate) use incremental::*;
pub(crate) use placement_work::PlacementWork;
pub use place::FreePlacementError;
pub use layout_tree::{ChildId, Destination, LayoutTree, NodeId, NodeView, TreeError, measure_monospace_text};
pub use layout_tree::{BatchLayoutError, BatchLayoutStats};
pub use tree_walk::AttachmentError;

/// The adapter trait that allows the layout algorithm to read your UI tree and compute the layout for it.
///
/// See the crate documentation for an example of implementing this trait.
#[doc = "The built-in [`LayoutTree`] tracks edits automatically."]
/// Supply a finite tree with consistent parent and sibling links, and keep its
/// layout inputs stable throughout a solve. Measurement callbacks may maintain
/// caches, but their result bits must depend only on the node, the supplied
/// constraints, and its current content. Incremental solves may skip callbacks
/// and reuse their previous results. Report changes before the next
/// incremental solve, and keep output and warning callbacks from changing the
/// inputs or the solver's records during a solve. Initialize new node records
/// with [`NodeLayoutData::new`] and keep a distinct record for each live ID.
/// The read and mutable accessors for an ID address that node's record.
/// Preserve those records and the [`LayoutData`] between incremental calls.
/// Adapters can forward measurement callbacks to a [`measurement::Measurer`]
/// whose implementation is checked by Verus.
pub trait TreeAdapter {
    /// An id type that can be used to refer to nodes in your UI tree.
    type NodeId: Copy + Eq + Debug;
    /// The `NodeId` that refers to the root node.
    /// 
    /// The root node works as if it was a child of a node with the full `window_size` given to `solve_layout()`. Usually it should be `Size::Fill` on both axes so that it can take all of it.
    fn root(&self) -> Self::NodeId;
    /// Get the `NodeId` for a node's parent, or `None` for the root.
    fn parent(&self, i: Self::NodeId) -> Option<Self::NodeId>;
    /// Get the `NodeId` for a node's first child, or `None` if it has no children.
    fn first_child(&self, i: Self::NodeId) -> Option<Self::NodeId>;
    /// Get the `NodeId` for a node's next sibling, or `None` if it's the last child of its parent.
    fn next_sibling(&self, i: Self::NodeId) -> Option<Self::NodeId>;
    /// Get the `NodeId` for a node's previous sibling, or `None` if it's the first child of its parent.
    ///
    /// The default walks the parent's children up to `i`. A tree whose links run backward too can answer directly: the solver asks for each item of a grid whose lanes are a template (its lane follows the item before it).
    fn previous_sibling(&self, i: Self::NodeId) -> Option<Self::NodeId> {
        let mut previous = None;
        let mut next = self.first_child(self.parent(i)?);
        while let Some(child) = next {
            if child == i {
                return previous;
            }
            previous = Some(child);
            next = self.next_sibling(child);
        }
        None
    }
    /// A stack's fixed content extent along `vertical`, in layout units, when
    /// the tree keeps it summed (craft's own `LayoutTree` does, for long
    /// stacks in ordered frames); `None` to have it scanned.
    #[doc(hidden)]
    fn stack_units(&self, _i: Self::NodeId, _vertical: bool) -> Option<i128> {
        None
    }
    /// Read a the [`LayoutParams`] of the node corresponding to `i`.
    fn node_layout_params(&self, i: Self::NodeId) -> &LayoutParams;
    /// Access the [`NodeLayoutData`] of the node corresponding to `i`.
    fn node_layout_data(&self, i: Self::NodeId) -> &NodeLayoutData;
    /// Get a mutable reference to the [`NodeLayoutData`] of the node corresponding to `i`.
    fn node_layout_data_mut(&mut self, i: Self::NodeId) -> &mut NodeLayoutData;
    /// The layout data for the whole tree.
    fn layout_data(&mut self) -> &mut LayoutData<Self::NodeId>;
    /// The incremental solver's ticket for `i`: a word it sets on the nodes
    /// it has seen, to find them again. Kept in `i`'s record by default; a
    /// tree that only solves incrementally keeps no records when it keeps
    /// its tickets (the scheduler holds its records itself), and needs
    /// [`node_layout_data_mut`](Self::node_layout_data_mut) only for a full
    /// solve. A new node's ticket is 0.
    fn layout_ticket(&self, i: Self::NodeId) -> u64 { self.node_layout_data(i).topology_index() }
    /// Sets [`layout_ticket`](Self::layout_ticket).
    fn set_layout_ticket(&mut self, i: Self::NodeId, ticket: u64) { self.node_layout_data_mut(i).set_topology_index(ticket) }
    /// The width of the text in a node, without any wrapping, in logical pixels.
    fn measure_text_width(&mut self, _i: Self::NodeId) -> Lu { Lu::ZERO }

    /// The width of the longest unbreakable run of the text in a node (its
    /// width when wrapped wherever it can), in logical pixels. Read for
    /// [`Size::MinContent`]. The default, the unwrapped width, keeps text
    /// from shrinking at all.
    fn measure_text_min_width(&mut self, i: Self::NodeId) -> Lu { self.measure_text_width(i) }
    
    /// The height of the text in a node, with its width optionally fixed to `wrap_width`, in logical pixels.
    fn measure_text_height(&mut self, _i: Self::NodeId, _wrap_width: Option<Lu>) -> Lu { Lu::ZERO }

    /// Measures arbitrary intrinsic content. Return its content-box size in logical pixels.
    ///
    /// The solver uses the component requested by `input.axis`. It adds padding and applies
    /// size bounds itself. Enable the callback with `LayoutParams::content_measure`.
    fn measure_content(&mut self, _i: Self::NodeId, _input: ContentMeasureInput) -> Xy<Lu> { Xy::new_symm(Lu::ZERO) }
    /// Called when the layout solver computes the end result for a node's rectangle.
    /// The output is provided in both absolute coordinates and relative to the parent, in logical pixels.
    /// Edges are `Lu`: unbounded edges are `Lu::INFINITY` or `Lu::NEG_INFINITY`.
    fn write_output_rect(&mut self, i: Self::NodeId, rect: XyRect, local_rect: XyRect);

    /// Whether the adapter keeps the last written rectangles of each live
    /// node until it receives a replacement write. Return true to let a solve
    /// skip subtrees whose layout it did not change. A node may still be
    /// written the same rectangles again (as after a graph capture): a tree
    /// that does work per change compares them, as [`LayoutTree`] does.
    fn retains_output_rects(&self) -> bool { false }

    /// The absolute rectangle last written for `i`
    /// ([`write_output_rect`](Self::write_output_rect)), for an adapter that
    /// retains them: an incremental solve then reuses the work of a viewport
    /// whose inputs did not change, as [`LayoutTree`] does. `None` (the
    /// default) solves it again.
    fn output_rect(&self, _i: Self::NodeId) -> Option<XyRect> { None }

    /// Capacity hint for the checked Stack leaf preparation paths.
    #[doc(hidden)]
    fn stack_leaf_count_hint(&self, node: Self::NodeId) -> u32 {
        self.node_layout_data(node).n_placed_children
    }

    /// Estimated population available for reserving prepared leaf rows.
    #[doc(hidden)]
    fn first_stack_population_hint(&self) -> u32 { 0 }

    /// Called when the layout solver finds a problem in a node's layout.
    /// 
    /// Depending on the use case, this can be reported to the user.
    fn layout_warning(&mut self, _warning: LayoutWarning<Self::NodeId>) {}

    /// Solves the layout on all nodes. `window_size` is the size of the window, in logical pixels.
    /// A full solve needs no registered edits. The next incremental solve
    /// captures the dependency graph again.
    fn solve_layout(&mut self, window_size: Xy<Lu>) where Self: Sized {
        layout_tree::external::solve_full::<Self, layout_tree::external::Ticketed>(self, window_size);
    }

    /// Reuses the previous solve after registered changes. Report edits with
    /// [`Self::register_node_change`], [`Self::register_content_change`],
    /// [`Self::register_children_change`], [`Self::register_child_attached`] or
    /// [`Self::register_structural_change`]. The first incremental solve, and
    /// the first after a structural change or a full solve, captures the
    /// dependency graph; later solves reevaluate only the slots the edits reach.
    fn solve_layout_incremental(&mut self, window_size: Xy<Lu>) -> Result<BatchLayoutStats, BatchLayoutError>
    where Self: Sized {
        layout_tree::external::solve_incremental::<Self, layout_tree::external::Ticketed>(self, window_size)
    }

    /// Solves incrementally, then publishes a full solve and compares the two
    /// complete views in output order and exact bits. Returns
    /// [`BatchLayoutError::CheckMismatch`] when they differ; the full solve's
    /// view stays published either way.
    fn solve_layout_incremental_checked(&mut self, window_size: Xy<Lu>) -> Result<BatchLayoutStats, BatchLayoutError>
    where Self: Sized {
        layout_tree::external::solve_checked::<Self, layout_tree::external::Ticketed>(self, window_size)
    }

    /// Records that the params of a node changed for incremental relayouts.
    /// Call it after the tree has the new params.
    fn register_node_change(&mut self, i: Self::NodeId, old: &LayoutParams) where Self: Sized {
        layout_tree::external::node_changed::<Self, layout_tree::external::Ticketed>(self, i, old);
    }

    /// Records that the text or other intrinsic content of a node changed for incremental relayouts.
    fn register_content_change(&mut self, i: Self::NodeId) where Self: Sized {
        layout_tree::external::content_changed::<Self, layout_tree::external::Ticketed>(self, i);
    }

    /// Records a removal or a reorder within `parent` after updating the tree links.
    /// For a move, call this with the old parent and [`Self::register_child_attached`]
    /// with the moved child. A removal announced with
    /// [`Self::register_child_removing`] is recorded in place, as
    /// [`LayoutTree`] records its own: the next solve does not capture the
    /// dependency graph again.
    fn register_children_change(&mut self, _parent: Self::NodeId) where Self: Sized {
        layout_tree::external::structure_changed::<Self, layout_tree::external::Ticketed>(self);
    }

    /// Announces that `child` and its subtree are about to be removed: call
    /// it while the child is still linked, then
    /// [`Self::register_children_change`] with its parent once it is gone.
    fn register_child_removing(&mut self, child: Self::NodeId) where Self: Sized {
        layout_tree::external::child_removing::<Self, layout_tree::external::Ticketed>(self, child);
    }

    /// Announces that `child` is about to become a child of `parent`: call it
    /// while the child is still where it was, then
    /// [`Self::register_child_moved`] once it has moved. A reorder among the
    /// same parent's children is then kept in place, as [`LayoutTree`] keeps
    /// its own.
    fn register_child_moving(&mut self, child: Self::NodeId, parent: Self::NodeId) where Self: Sized {
        layout_tree::external::child_moving::<Self, layout_tree::external::Ticketed>(self, child, parent);
    }

    /// Records the move [`Self::register_child_moving`] announced, after the
    /// tree links are updated.
    fn register_child_moved(&mut self, child: Self::NodeId) where Self: Sized {
        layout_tree::external::child_moved::<Self, layout_tree::external::Ticketed>(self, child);
    }

    /// Records an insertion after updating the tree links: `child` and its
    /// subtree, attached at once or node by node.
    ///
    /// # Errors
    ///
    /// Returns [`AttachmentError`] before recording a change if the child is the
    /// root or its parent chain ends outside the active tree. Supply a live ID
    /// accepted by the adapter's accessors.
    fn register_child_attached(&mut self, child: Self::NodeId) -> Result<(), AttachmentError> where Self: Sized {
        tree_walk::registered_parent(self, self.root(), child)?;
        // Recorded in place when the scheduler's frame can take it, as
        // `LayoutTree` records its own insertions.
        layout_tree::external::child_attached::<Self, layout_tree::external::Ticketed>(self, child);
        Ok(())
    }

    /// Reports changes to the tree or its layout parameters whose locations are
    /// unknown. The next incremental solve captures the graph again from the
    /// live links and parameters. Initialize replacement nodes with
    /// [`NodeLayoutData::new`], even when reusing a node ID.
    fn register_structural_change(&mut self) where Self: Sized {
        layout_tree::external::unknown_changed::<Self, layout_tree::external::Ticketed>(self);
    }

    /// Repositions a subtree using its solved sizes and its parent's unrounded
    /// rectangle in logical pixels. A child can be placed independently when
    /// its parent uses [`ChildrenLayout::Free`] or its own `free_placement` is set.
    ///
    /// # Errors
    ///
    /// Returns [`FreePlacementError`] before writing output if the target is
    /// the root, is detached, participates in its parent's flow, belongs to
    /// a disabled subtree, or has visible nodes without the sizing values used
    /// by placement. A wrapping container also needs each in-flow child's
    /// cross-axis base size and applicable bounds. Supply a live ID accepted
    /// by the adapter's accessors.
    fn place_free_placed_subtree(&mut self, node: Self::NodeId, parent_rect: XyRect) -> Result<(), FreePlacementError>
    where Self: Sized {
        layout_tree::external::place_free::<Self, layout_tree::external::Ticketed>(self, node, parent_rect)
    }
}

pub(crate) use TreeAdapter as Kernel;

impl core::fmt::Display for AttachmentError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::Root => "the layout root has no parent to notify",
            Self::Detached => "the node is detached from the layout root",
        })
    }
}

impl core::error::Error for AttachmentError {}

impl core::fmt::Display for FreePlacementError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::Root => "the layout window positions the root",
            Self::Detached => "the node is detached from the layout root",
            Self::Disabled => "the node belongs to a disabled subtree",
            Self::InFlow => "the parent positions this in-flow child",
            Self::Unsolved => "a visible node in the subtree lacks a solved size",
        })
    }
}

impl core::error::Error for FreePlacementError {}

/// A warning about a potential problem in the user's layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum LayoutWarning<Id> {
    /// A node is stuck in a dependency cycle.
    Cycle {
        /// The id of the node stuck in the cycle.
        node: Id,
        /// Which of the node's dimensions is stuck in the cycle.
        axis: Axis
    },
    /// The node's size is `AspectRatio` on both axes.
    /// 
    /// This also shows up as a `Cycle`.
    AspectRatioOnBothAxes {
        /// The id of the problematic node.
        node: Id,
    },
    /// A `FitContent` node only has `Fill` or `Frac` children, so its size collapsed to zero.
    FitContentCollapsed {
        /// The id of the problematic node.
        node: Id,
        /// Which of the node's dimensions the problem was found in.
        axis: Axis
    },
    /// The node's min size is bigger than its max size.
    MinAboveMax {
        /// The id of the problematic node.
        node: Id,
        /// Which of the node's dimensions the problem was found in.
        axis: Axis
    },
    /// A `FitContent` node couldn't determine consistent sizes for its `Frac` children, because they add up to more than 100%.
    ImpossibleFracChildren {
        /// The id of the problematic node.
        node: Id,
        /// Which of the node's dimensions the problem was found in.
        axis: Axis
    },
    /// The node's size is infinite.
    NotFinite {
        /// The id of the problematic node.
        node: Id,
        /// Which of the node's dimensions the problem was found in.
        axis: Axis
    },
}

impl<Id> LayoutWarning<Id> {
    pub(crate) fn map_node<Other>(self, map: impl FnOnce(Id) -> Other) -> LayoutWarning<Other> {
        match self {
            Self::Cycle { node, axis } => LayoutWarning::Cycle { node: map(node), axis },
            Self::AspectRatioOnBothAxes { node } => LayoutWarning::AspectRatioOnBothAxes { node: map(node) },
            Self::FitContentCollapsed { node, axis } => LayoutWarning::FitContentCollapsed { node: map(node), axis },
            Self::MinAboveMax { node, axis } => LayoutWarning::MinAboveMax { node: map(node), axis },
            Self::ImpossibleFracChildren { node, axis } => LayoutWarning::ImpossibleFracChildren { node: map(node), axis },
            Self::NotFinite { node, axis } => LayoutWarning::NotFinite { node: map(node), axis },
        }
    }
}

impl<Id: Debug> core::fmt::Display for LayoutWarning<Id> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            LayoutWarning::Cycle { node, axis } => write!(f,
                "The {axis:?} size of node '{node:?}' is stuck in a dependency cycle."
            ),
            LayoutWarning::AspectRatioOnBothAxes { node } => write!(f,
                "Node '{node:?}' is `AspectRatio` on both axes. This will also show up as a cycle."
            ),
            LayoutWarning::FitContentCollapsed { node, axis } => write!(f,
                "The {axis:?} size of node '{node:?}' is `FitContent`, but it only has `Fill` or `Frac` children and no intrinsic content, so its size collapsed to zero."
            ),
            LayoutWarning::MinAboveMax { node, axis } => write!(f,
                "On the {axis:?} axis, the '{node:?}' node's min size is bigger than its max size. "
            ),
            LayoutWarning::ImpossibleFracChildren { node, axis } => write!(f,
                "On the {axis:?} axis, the '{node:?}' `FitContent` node couldn't determine consistent sizes for its `Frac` children, because they add up to more than 100%."
            ),
            LayoutWarning::NotFinite { node, axis } => write!(f,
                "The {axis:?} size of node '{node:?}' is infinite."
            ),
        }
    }
}

/// Inputs to a custom intrinsic content measurement.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ContentMeasureInput {
    /// The dimension the solver is measuring.
    pub axis: Axis,
    /// Resolved content-box dimensions required by the measurement mode, in logical pixels.
    pub known_dimensions: Xy<Option<Lu>>,
    /// Explicit pixel maximums for the content box. The solver also enforces bounds declared
    /// with other size rules.
    pub max_size: Xy<Option<Lu>>,
}

impl measurement::Request {
    /// Encodes the width argument of `Kernel::measure_text_height`.
    #[inline]
    pub fn text_height(wrap_width: Option<Lu>) -> Self {
        Self::TextHeight { wrap_width: wrap_width.map(Lu::to_bits) }
    }
}

impl From<ContentMeasureInput> for measurement::Request {
    #[inline]
    fn from(input: ContentMeasureInput) -> Self {
        Self::Content {
            axis: match input.axis {
                X => measurement::Axis::X,
                Y => measurement::Axis::Y,
            },
            known_dimensions: [input.known_dimensions.x, input.known_dimensions.y].map(|value| value.map(Lu::to_bits)),
            max_size: [input.max_size.x, input.max_size.y].map(|value| value.map(Lu::to_bits)),
        }
    }
}

impl measurement::SizeBits {
    /// Decodes the result for a `Kernel` measurement callback.
    #[inline]
    pub fn to_size(self) -> Xy<Lu> {
        Xy::new(Lu::from_bits(self.x), Lu::from_bits(self.y))
    }
}

/// A positive finite number of physical pixels per logical pixel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PixelScale(Factor);

impl PixelScale {
    /// One physical pixel per logical pixel.
    pub const ONE: Self = Self(Factor::ONE);

    /// Returns the scale if it is positive and finite.
    pub const fn new(scale: Factor) -> Option<Self> {
        if scale.units() > 0 && scale.is_finite() { Some(Self(scale)) } else { None }
    }

    /// The number of physical pixels per logical pixel.
    pub const fn get(self) -> Factor {
        self.0
    }
}

/// The supplied pixel scale was outside the positive finite range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidPixelScale;

impl core::fmt::Display for InvalidPixelScale {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("pixel scale must be positive and finite")
    }
}

impl core::error::Error for InvalidPixelScale {}

impl TryFrom<Factor> for PixelScale {
    type Error = InvalidPixelScale;

    fn try_from(scale: Factor) -> Result<Self, Self::Error> {
        Self::new(scale).ok_or(InvalidPixelScale)
    }
}

/// Solver data and output settings for the whole tree.
#[derive(Debug, Clone)]
pub struct LayoutData<I> {
    pub(crate) fills_scratch: Vec<FillChild>,
    /// Each content grid's tracks across an axis as its Final resolved them
    /// from its items (`grid_content`), read by the items' sizes and placement.
    pub(crate) content_tracks: Vec<(I, bool, crate::grid_sizing::SizedTracks)>,
    /// Where each chain's fold stands in the pass under way
    /// (`Solve::chained_lane_along`): cleared when a pass starts.
    pub(crate) lane_memos: Vec<crate::solve::LaneMemo<I>>,
    /// The batch scheduler's previous-sibling links for the children of
    /// chaining nodes, by row: 0 unknown, 1 a first child, else the
    /// previous row plus 2. Empty without such nodes.
    pub(crate) chain_previous: Vec<u32>,
    pub(crate) occupied_scratch: Vec<u64>,
    /// The `window_size` of the last solve.
    pub(crate) window_size: Xy<crate::units::Lu>,
    pub(crate) pixel_scale: Option<Factor>,
    pub(crate) placement_scale_changed: bool,
    pub(crate) prepare_stack: Vec<(prepare_frame::PrepareFrame<I>, I)>,
    pub(crate) sizing_stack: Vec<SizingTask<I>>,
    pub(crate) packed_stack_leaves: crate::packed_stack_leaf::PackedStackLeaves<I>,
    pub(crate) has_cycle: bool,
    pub(crate) has_flow: bool,
    pub(crate) n_nodes_solved: u32,
    /// During a full solve, 1 + the highest level of the dependencies of the slot that is being solved.
    pub(crate) current_level: u16,
    pub(crate) sizing_warned: bool,
    // The batch scheduler of a custom adapter's tree.
    pub(crate) adapter: layout_tree::external::AdapterSlot<I>,

}

impl<I> LayoutData<I> {
    /// Creates a new [`LayoutData`].
    pub const fn new() -> Self {
        LayoutData {
            packed_stack_leaves: crate::packed_stack_leaf::PackedStackLeaves::new(),
            has_cycle: false,
            has_flow: false,
            n_nodes_solved: 0,
            current_level: 0,
            sizing_warned: false,
            adapter: layout_tree::external::AdapterSlot::new(),
            fills_scratch: Vec::new(),
            content_tracks: Vec::new(),
            lane_memos: Vec::new(),
            chain_previous: Vec::new(),
            occupied_scratch: Vec::new(),
            window_size: Xy::new(crate::units::Lu::ZERO, crate::units::Lu::ZERO),
            pixel_scale: None,
            placement_scale_changed: false,
            prepare_stack: Vec::new(),
            sizing_stack: Vec::new(),
        }
    }
}

impl<I> LayoutData<I> {
    /// Enable output rounding at the given number of physical pixels per logical pixel.
    /// The setting applies at the next placement. Pass `None` for fractional output.
    pub fn set_pixel_scale(&mut self, scale: Option<PixelScale>) {
        let scale = scale.map(PixelScale::get);
        placement_adapter::set_scale::<placement_geometry::RustFloat>(
            &mut self.pixel_scale, &mut self.placement_scale_changed, scale,
        );
    }
}

impl<I> Default for LayoutData<I> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod numeric_input_tests {
    use crate::Lu;
    use super::{Factor, InvalidPixelScale, Margin, PixelScale};

    #[test]
    fn pixel_scale_accepts_only_positive_finite_values() {
        const MIN_SCALE: Factor = Factor::from_units(1);
        const SMALLEST: Option<PixelScale> = PixelScale::new(MIN_SCALE);
        const INVALID: Option<PixelScale> = PixelScale::new(Factor::INFINITY);
        const LARGEST: Factor = Factor::from_units(i64::MAX - 1);

        assert_eq!(PixelScale::ONE.get(), Factor::ONE);
        assert_eq!(SMALLEST.unwrap().get().units(), 1);
        assert_eq!(PixelScale::try_from(LARGEST).unwrap().get(), LARGEST);
        assert_eq!(INVALID, None);
        for scale in [Factor::ZERO, -Factor::ONE, -MIN_SCALE, -Factor::INFINITY] {
            assert_eq!(PixelScale::try_from(scale), Err(InvalidPixelScale));
        }
    }

    #[test]
    fn pixel_margin_accepts_signed_finite_values_and_keeps_auto_distinct() {
        const NEGATIVE: Option<Margin> = Margin::px(Lu::from_units(-81_920));
        const INVALID: Option<Margin> = Margin::px(Lu::INFINITY);

        assert_eq!(NEGATIVE.unwrap().as_px(), Some(Lu::from_px(-1.25)));
        assert_eq!(Margin::px(Lu::MAX).unwrap().as_px(), Some(Lu::MAX));
        assert_eq!(Margin::px(Lu::ZERO), Some(Margin::ZERO));
        assert_eq!(Margin::ZERO.as_px().unwrap().units(), 0);
        assert_eq!(Margin::px(Lu::INFINITY), None);
        assert_eq!(Margin::px(Lu::NEG_INFINITY), None);
        assert_eq!(INVALID, None);
    }
}
