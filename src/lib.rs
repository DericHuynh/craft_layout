#![doc = include_str!("../README.md")]

#![warn(missing_docs)]

#[macro_use]
mod child_walk;
#[macro_use]
mod solve;
mod declarations;
#[allow(dead_code)] // The standalone experiment also uses the slice-based kernel API.
mod batch_order;
mod fill_budget;
mod flow;
mod input_words;
mod margin_storage;
mod node_data;
mod node_flags;
pub mod measurement;
mod place;
mod placement_adapter;
mod placement_geometry;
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
mod fixed_leaf_cache;
mod region_policy;
mod retained_branch;
mod structural_changes;
mod layout_tree;


use std::fmt::Debug;

pub use declarations::{Axis, ChildrenLayout, ContentMeasure, LayoutParams, MainAxisCellSize, Margin, Size, TextContent, Xy, XyRect};
pub(crate) use declarations::{X, Y};
pub use placement_geometry::{Anchor, Arrange, Pos, WindowOverflow};
pub use solve::NodeLayoutData;
pub(crate) use solve::*;
pub(crate) use flow::*;
pub(crate) use incremental::*;
pub(crate) use structural_changes::StructuralChange;
pub(crate) use placement_work::PlacementWork;
pub(crate) use place::Place;
pub use place::FreePlacementError;
pub use layout_tree::{ChildId, Destination, LayoutTree, NodeId, TreeError, measure_monospace_text};
pub use layout_tree::{BatchLayoutError, BatchLayoutStats};
pub use tree_walk::AttachmentError;

/// The solver kernels' view of a tree: links, declarations, per-node records,
/// measurement callbacks and output. The batch scheduler implements it over its
/// own dense frame.
pub(crate) trait Kernel {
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
    /// Read a the [`LayoutParams`] of the node corresponding to `i`.
    fn node_layout_params(&self, i: Self::NodeId) -> &LayoutParams;
    /// Access the [`NodeLayoutData`] of the node corresponding to `i`.
    fn node_layout_data(&self, i: Self::NodeId) -> &NodeLayoutData;
    /// Get a mutable reference to the [`NodeLayoutData`] of the node corresponding to `i`.
    fn node_layout_data_mut(&mut self, i: Self::NodeId) -> &mut NodeLayoutData;
    /// The layout data for the whole tree.
    fn layout_data(&mut self) -> &mut LayoutData<Self::NodeId>;
    /// The width of the text in a node, without any wrapping, in logical pixels.
    fn measure_text_width(&mut self, _i: Self::NodeId) -> f32 { 0.0 }
    
    /// The height of the text in a node, with its width optionally fixed to `wrap_width`, in logical pixels.
    fn measure_text_height(&mut self, _i: Self::NodeId, _wrap_width: Option<f32>) -> f32 { 0.0 }

    /// Measures arbitrary intrinsic content. Return its content-box size in logical pixels.
    ///
    /// The solver uses the component requested by `input.axis`. It adds padding and applies
    /// size bounds itself. Enable the callback with `LayoutParams::content_measure`.
    fn measure_content(&mut self, _i: Self::NodeId, _input: ContentMeasureInput) -> Xy<f32> { Xy::new_symm(0.0) }
    /// Called when the layout solver computes the end result for a node's rectangle.
    /// The output is provided in both absolute coordinates and relative to the parent, in logical pixels.
    /// NaN edges use the quiet NaN encoding `0x7fc00000`.
    fn write_output_rect(&mut self, i: Self::NodeId, rect: XyRect, local_rect: XyRect);

    /// Whether the adapter keeps the last written bits of both rectangles for
    /// each live node until it receives a replacement write. Return true to
    /// skip writes to unchanged subtrees during structural relayout.
    fn retains_output_rects(&self) -> bool { false }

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

}

impl std::fmt::Display for AttachmentError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Root => "the layout root has no parent to notify",
            Self::Detached => "the node is detached from the layout root",
        })
    }
}

impl std::error::Error for AttachmentError {}

impl std::fmt::Display for FreePlacementError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Root => "the layout window positions the root",
            Self::Detached => "the node is detached from the layout root",
            Self::Disabled => "the node belongs to a disabled subtree",
            Self::InFlow => "the parent positions this in-flow child",
            Self::Unsolved => "a visible node in the subtree lacks a solved size",
        })
    }
}

impl std::error::Error for FreePlacementError {}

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
    /// The node's size is infinite or NaN.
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

impl<Id: Debug> std::fmt::Display for LayoutWarning<Id> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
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
                "The {axis:?} size of node '{node:?}' is infinite or NaN."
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
    pub known_dimensions: Xy<Option<f32>>,
    /// Explicit pixel maximums for the content box. The solver also enforces bounds declared
    /// with other size rules.
    pub max_size: Xy<Option<f32>>,
}

impl measurement::Request {
    /// Encodes the width argument of `Kernel::measure_text_height`.
    #[inline]
    pub fn text_height(wrap_width: Option<f32>) -> Self {
        Self::TextHeight { wrap_width: wrap_width.map(f32::to_bits) }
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
            known_dimensions: [input.known_dimensions.x, input.known_dimensions.y].map(|value| value.map(f32::to_bits)),
            max_size: [input.max_size.x, input.max_size.y].map(|value| value.map(f32::to_bits)),
        }
    }
}

impl measurement::SizeBits {
    /// Decodes the result for a `Kernel` measurement callback.
    #[inline]
    pub fn to_size(self) -> Xy<f32> {
        Xy::new(f32::from_bits(self.x), f32::from_bits(self.y))
    }
}

/// A positive finite number of physical pixels per logical pixel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PixelScale(f32);

impl PixelScale {
    /// One physical pixel per logical pixel.
    pub const ONE: Self = Self(1.0);

    /// Returns the scale if it is positive and finite.
    pub const fn new(scale: f32) -> Option<Self> {
        if input_words::positive_finite(scale.to_bits()) { Some(Self(scale)) } else { None }
    }

    /// The number of physical pixels per logical pixel.
    pub const fn get(self) -> f32 {
        self.0
    }
}

/// The supplied pixel scale was outside the positive finite range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidPixelScale;

impl std::fmt::Display for InvalidPixelScale {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("pixel scale must be positive and finite")
    }
}

impl std::error::Error for InvalidPixelScale {}

impl TryFrom<f32> for PixelScale {
    type Error = InvalidPixelScale;

    fn try_from(scale: f32) -> Result<Self, Self::Error> {
        Self::new(scale).ok_or(InvalidPixelScale)
    }
}

/// Solver data and output settings for the whole tree.
#[derive(Debug, Clone)]
pub struct LayoutData<I> {
    pub(crate) fills_scratch: Vec<FillChild>,
    pub(crate) occupied_scratch: Vec<u64>,
    /// The `window_size` of the last solve.
    pub(crate) window_size: Xy<f32>,
    pub(crate) pixel_scale: Option<f32>,
    pub(crate) placement_scale_changed: bool,
    pub(crate) block_margins: Vec<BlockMargins>,
    pub(crate) prepare_stack: Vec<(prepare_frame::PrepareFrame<I>, I)>,
    pub(crate) sizing_stack: Vec<SizingTask<I>>,

    pub(crate) margin_scratch: Vec<BlockMargins>,
    pub(crate) packed_stack_leaves: crate::packed_stack_leaf::PackedStackLeaves<I>,
    pub(crate) has_cycle: bool,
    pub(crate) has_flow: bool,
    pub(crate) n_nodes_solved: u32,
    /// During a full solve, 1 + the highest level of the dependencies of the slot that is being solved.
    pub(crate) current_level: u16,
    pub(crate) sizing_warned: bool,

    #[cfg(any())]
    _marker: std::marker::PhantomData<I>,
}

impl<I> LayoutData<I> {
    /// Creates a new [`LayoutData`].
    pub const fn new() -> Self {
        LayoutData {
            margin_scratch: Vec::new(),
            packed_stack_leaves: crate::packed_stack_leaf::PackedStackLeaves::new(),
            has_cycle: false,
            has_flow: false,
            n_nodes_solved: 0,
            current_level: 0,
            sizing_warned: false,
            fills_scratch: Vec::new(),
            occupied_scratch: Vec::new(),
            window_size: Xy::new(0.0, 0.0),
            pixel_scale: None,
            placement_scale_changed: false,
            block_margins: Vec::new(),
            prepare_stack: Vec::new(),
            sizing_stack: Vec::new(),
            #[cfg(any())]
            _marker: std::marker::PhantomData,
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
        #[cfg(any())]
        { self.pixel_scale = scale; }
    }
}

impl<I> Default for LayoutData<I> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod numeric_input_tests {
    use super::{InvalidPixelScale, Margin, PixelScale};

    #[test]
    fn pixel_scale_accepts_only_positive_finite_values() {
        const MIN_SCALE: f32 = f32::from_bits(1);
        const SUBNORMAL: Option<PixelScale> = PixelScale::new(MIN_SCALE);
        const INVALID: Option<PixelScale> = PixelScale::new(f32::INFINITY);

        assert_eq!(PixelScale::ONE.get(), 1.0);
        assert_eq!(SUBNORMAL.unwrap().get().to_bits(), 1);
        assert_eq!(PixelScale::try_from(f32::MAX).unwrap().get(), f32::MAX);
        assert_eq!(INVALID, None);
        for scale in [0.0, -0.0, -1.0, -MIN_SCALE, f32::NAN, f32::NEG_INFINITY] {
            assert_eq!(PixelScale::try_from(scale), Err(InvalidPixelScale));
        }
    }

    #[test]
    fn pixel_margin_accepts_signed_finite_values_and_keeps_auto_distinct() {
        const NEGATIVE: Option<Margin> = Margin::px(-1.25);
        const INVALID: Option<Margin> = Margin::px(f32::NAN);

        assert_eq!(NEGATIVE.unwrap().as_px(), Some(-1.25));
        assert_eq!(Margin::px(f32::MAX).unwrap().as_px(), Some(f32::MAX));
        assert_eq!(Margin::px(-0.0), Some(Margin::ZERO));
        assert_eq!(Margin::ZERO.as_px().unwrap().to_bits(), 0);
        assert_eq!(Margin::AUTO.as_px(), None);
        assert_ne!(Margin::AUTO, Margin::ZERO);
        assert_eq!(Margin::px(f32::INFINITY), None);
        assert_eq!(Margin::px(f32::NEG_INFINITY), None);
        assert_eq!(INVALID, None);
    }
}
