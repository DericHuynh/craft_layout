//! Placement of sibling runs using the host's measured slots and declarations.
#![allow(unexpected_cfgs)]

#[allow(unused_imports)]
use crate::units::Lu;
#[allow(unused_imports)]
use alloc::vec::Vec;
#[cfg(not(verus_keep_ghost))]
use crate::placement_geometry as geometry;
#[cfg(not(verus_keep_ghost))]
use super::placement_node as node;
#[cfg(not(verus_keep_ghost))]
use super::placement_batch as batch;
#[cfg(verus_keep_ghost)]
use super::{geometry, node, PlacementWork};
#[cfg(verus_keep_ghost)]
use crate::placement_batch::{clean_tail, kernel as batch};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;
use geometry::{Anchor, Arrange, FloatBounds, Pos, WindowOverflow};
use node::{Edges, NodeTarget};
use crate::declarations::{Axis, ChildrenLayout, LayoutParams, Margin};
use crate::arrangement::{Arranged, Grid, Sequence, arranged};
#[cfg(not(verus_keep_ghost))]
use crate::solve::Kind;
#[cfg(verus_keep_ghost)]
use crate::cycles::kernel::Kind;
use crate::vec_memory::VecMemory;
use crate::packed_stack_leaf::PreparedStackLeaf;
use crate::work_stack::WorkStack;
#[cfg(not(verus_keep_ghost))]
use super::stack_line::between_gaps;
#[cfg(verus_keep_ghost)]
use crate::stack_line::between_gaps;
#[cfg(not(verus_keep_ghost))]
use super::placement_walk;
#[cfg(verus_keep_ghost)]
use crate::placement_walk;

#[derive(Clone, Copy)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) struct Frame {
    pub edges: Edges,
    pub origin: [Lu; 2],
    pub padding: Edges,
    pub flipped: [bool; 2],
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verifier::allow(autoderive_clone_without_spec))]
#[derive(Clone, Copy)]
pub(crate) struct Branch<I> {
    pub parent: I,
    pub first: I,
    pub rect: Edges,
    pub origin: [Lu; 2],
    pub partial: bool,
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) struct FreeStyle {
    pub pos: [Pos; 2],
    pub anchor: [Anchor; 2],
    pub overflow: [WindowOverflow; 2],
    /// Start and end margins per axis, as declared.
    pub margin: [[Margin; 2]; 2],
    /// Whether the margins move the placed box (`LayoutParams::free_margins`).
    pub margins_move: bool,
}

#[cfg(verus_keep_ghost)]
verus! {
pub(crate) trait FreePlacementInputs<I> {
    spec fn free_declarations(&self) -> spec_fn(I) -> LayoutParams;
    spec fn placement_window(&self) -> [Lu; 2];
}
}

#[cfg(not(verus_keep_ghost))]
pub(crate) trait FreePlacementInputs<I> {}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) trait SiblingTarget<I>: NodeTarget<I> + FreePlacementInputs<I> {
    #[cfg_attr(verus_keep_ghost, verus_spec(sibling => ensures sibling == self.links().next(id), no_unwind))]
    fn next_sibling(&self, id: I) -> Option<I>;

    #[cfg_attr(verus_keep_ghost, verus_spec(returns (self.hidden())(id), no_unwind))]
    fn disabled(&self, id: I) -> bool;

    #[cfg_attr(verus_keep_ghost, verus_spec(returns self.solved_size(id), no_unwind))]
    fn size(&self, id: I) -> [Lu; 2];

    #[cfg_attr(verus_keep_ghost, verus_spec(style =>
        ensures style == crate::placement_adapter::free_style_from((self.free_declarations())(id)), no_unwind
    ))]
    fn free_style(&self, id: I) -> FreeStyle;

    #[cfg_attr(verus_keep_ghost, verus_spec(style =>
        ensures style.disabled == (self.hidden())(id), no_unwind
    ))]
    fn align_style(&self, id: I) -> StackStyle;

    #[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
    fn margins(&self, id: I, x: bool) -> [Lu; 2];

    #[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
    fn declaration(&self, id: I, x: bool, kind: Kind) -> Option<crate::declarations::Size>;

    #[cfg_attr(verus_keep_ghost, verus_spec(size =>
        ensures size == (old(self).placement_window())@[if x { 0 } else { 1 }],
            final(self).placement_window() == old(self).placement_window(),
            final(self).free_declarations() == old(self).free_declarations(),
            final(self).links() == old(self).links(), final(self).written() == old(self).written(),
            final(self).hidden() == old(self).hidden(),
                final(self).plain() == old(self).plain(),
            final(self).rectangles() == old(self).rectangles(), final(self).rounding() == old(self).rounding(),
            forall|id: I| #[trigger] final(self).mark(id) == old(self).mark(id),
            forall|node: I| #[trigger] final(self).relative_offset(node) == old(self).relative_offset(node),
        no_unwind
    ))]
    fn window_size(&mut self, x: bool) -> Lu;
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) struct StackStyle {
    pub disabled: bool,
    pub free: bool,
    pub pos: [Pos; 2],
    pub anchor: [Anchor; 2],
    pub margin: Edges,
    pub zero_margins: bool,
    /// `LayoutParams::safe`.
    pub safe: [bool; 2],
}

#[cfg(verus_keep_ghost)]
verus! {
pub(crate) trait StackDataModel {
    spec fn placement_mark(&self) -> Option<PlacementWork>;
    spec fn enabled(&self) -> bool;
    spec fn pixel_size(&self) -> [Lu; 2];
}
}

#[cfg(not(verus_keep_ghost))]
pub(crate) trait StackDataModel {}

#[cfg(verus_keep_ghost)]
verus! {
/// No margin on any side, automatic ones included.
pub(crate) open spec fn no_margins(params: LayoutParams) -> bool {
    &&& params.item.margin.x[0].is_zero() && params.item.margin.x[1].is_zero()
    &&& params.item.margin.y[0].is_zero() && params.item.margin.y[1].is_zero()
    &&& !params.item.auto_margins.x[0] && !params.item.auto_margins.x[1] && !params.item.auto_margins.y[0] && !params.item.auto_margins.y[1]
}

pub(crate) open spec fn aligned_start_style(params: LayoutParams, cross: Axis) -> bool {
    &&& !params.node.disabled && !params.item.free_placement
    &&& no_margins(params)
    &&& (if cross is X { params.item.position.x } else { params.item.position.y }) is Start
}

pub(crate) open spec fn plain_start_child<I, T: StackTarget<I>>(tree: &T, id: I, horizontal: bool) -> bool {
    &&& (tree.start_aligned())(id, horizontal) && tree.links().first(id).is_none()
    // Nor moved by a relative offset: its published box is the placed one.
    &&& node::unmoved(tree, id)
}
}

/// The packed values read before advancing the sibling link on the Stack path.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) trait StackData: StackDataModel {
    #[cfg_attr(verus_keep_ghost, verus_spec(returns self.pixel_size(), no_unwind))]
    fn stack_size(&self) -> [Lu; 2];

    #[cfg_attr(verus_keep_ghost, verus_spec(dirty => ensures dirty == dirty_work(self.placement_mark()), no_unwind))]
    fn dirty(&self) -> bool;
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) trait StackTarget<I>: SiblingTarget<I> + batch::BatchTarget<I, [Lu; 4]> {
    // `Copy`: no drop glue for a `no_unwind` caller to run.
    type Data: StackData + Copy;

    #[cfg_attr(verus_keep_ghost, verus_spec(data =>
        ensures data.placement_mark() == self.mark(id), data.enabled() == !(self.hidden())(id),
            data.pixel_size() == self.solved_size(id), no_unwind
    ))]
    fn stack_data(&self, id: I) -> Self::Data;

    #[cfg_attr(verus_keep_ghost, verus_spec(params =>
        ensures params.node.disabled == (self.hidden())(id),
            (self.start_aligned())(id, true) == aligned_start_style(*params, Axis::Y),
            (self.start_aligned())(id, false) == aligned_start_style(*params, Axis::X),
        no_unwind
    ))]
    fn stack_params(&self, id: I) -> &LayoutParams;

    #[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
    fn stack_align(params: &LayoutParams) -> StackStyle;

    /// Where a child whose box at box spacing is `rect` may start under
    /// contour spacing after `previous`, clear of the boxes before it, which
    /// end at most at `earlier` (`geometry::contour_start_after`).
    #[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
    fn contour_start(previous: crate::geometry::Outline, previous_rect: Edges, outline: crate::geometry::Outline, rect: Edges, x: bool, earlier: Option<Lu>) -> Lu;

    /// The furthest end along the axis of `earlier` and `rect`
    /// (`geometry::furthest_end`).
    #[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
    fn furthest_end(earlier: Option<Lu>, rect: Edges, x: bool) -> Option<Lu>;

    /// Whether `id` is its parent's first or last in-flow child.
    #[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
    fn edge_item(&self, id: I) -> bool;

    #[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
    fn snapping(&self) -> bool;

    #[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
    fn full_unsnapped(&self) -> bool;
}

/// Operations provided by the checked stack-line kernel instantiated for `Lu`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) trait StackMath: crate::prepare_frame::FrameFloat {
    #[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
    fn negate(value: Lu) -> Lu;

    #[cfg_attr(verus_keep_ghost, verus_spec(returns adjusted::<Self>(x, margin), no_unwind))]
    fn with_margin(x: Lu, margin: Lu) -> Lu;

    #[cfg_attr(verus_keep_ghost, verus_spec(edges =>
        ensures (edges, *final(cursor)) == axis_step::<Self>(*old(cursor), flipped, range, size, margin, gap),
        no_unwind
    ))]
    fn place(cursor: &mut Lu, flipped: bool, range: [Lu; 2], size: Lu, margin: [Lu; 2], gap: Lu) -> [Lu; 2];

    #[cfg_attr(verus_keep_ghost, verus_spec(edges =>
        ensures (edges, *final(cursor)) == start_step::<Self>(*old(cursor), cross_start, x, size, gap),
        no_unwind
    ))]
    fn place_start(cursor: &mut Lu, cross_start: Lu, x: bool, size: [Lu; 2], gap: Lu) -> Edges;

}

#[derive(Clone, Copy)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verifier::allow(autoderive_clone_without_spec))]
pub(crate) struct WrapCursor<I> {
    pub x: bool,
    pub arrange: Arrange,
    /// How the last line is arranged when lines come before it
    /// (`Lines::last_line`).
    pub last_arrange: Arrange,
    /// Whether a line has been arranged.
    pub lined: bool,
    pub spacing: Lu,
    pub line_spacing: Lu,
    pub next_line: Option<I>,
    pub ready_cross: bool,
    pub ready_start: bool,
    pub cross_position: Lu,
    pub cross_edges: [Lu; 2],
    pub main_position: Lu,
    pub gap: Lu,
    /// What each line grows by across the wrap (`Lines::stretch`).
    pub line_extra: Lu,
    /// `LayoutParams::safe_arrange`, along each line.
    pub safe: bool,
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) struct PlacedLine<I> {
    pub next: Option<I>,
    pub main: Lu,
    pub cross: Lu,
    pub count: u32,
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) trait WrapTarget<I>: SiblingTarget<I> {
    /// How the wrap `id` arranges its last line.
    #[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
    fn wrap_last_line(&self, id: I) -> crate::declarations::LastLine;

    #[cfg_attr(verus_keep_ghost, verus_spec(ready => ensures self.plain() ==> !ready, no_unwind))]
    fn ready_wrap_lines(&self, id: I) -> bool;

    #[cfg_attr(verus_keep_ghost, verus_spec(ready =>
        ensures ready ==> enabled_siblings(self.links(), self.hidden(), self.links().first(id)), no_unwind
    ))]
    fn ready_wrap_start(&self, id: I) -> bool;

    #[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
    fn wrap_line_height(&self, id: I) -> Lu;

    #[cfg_attr(verus_keep_ghost, verus_spec(same => ensures same == (next == Some(id)), no_unwind))]
    fn same_cursor(&self, next: Option<I>, id: I) -> bool;

    #[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
    fn wrap_in_flow(&self, id: I) -> bool;

    #[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
    fn wrap_marked(&self, id: I) -> bool;

    #[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
    fn wrap_slot(&self, id: I, x: bool, kind: Kind) -> Lu;
}





#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) struct GridStyle {
    pub align: StackStyle,
    pub span: [u16; 2],
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) trait GridTarget<I>: SiblingTarget<I> {
    #[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
    fn grid_lines(&self, parent: I) -> [Lu; 2];

    #[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
    fn grid_cell(&self, id: I) -> [Lu; 2];

    #[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
    fn grid_style(&self, id: I) -> GridStyle;

    /// A subgrid's columns and gap: the parent tracks it spans.
    #[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
    fn subgrid_template(&self, grid: I) -> (crate::declarations::GridTracks, Lu);

    /// A grid's tracks across its main axis (`LayoutParams::grid_rows`).
    #[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
    fn grid_rows(&self, grid: I) -> Option<crate::declarations::GridTracks>;

    /// A subgrid's rows and the gap between them, the parent's rows it
    /// spans (`LayoutParams::subgrid_rows`); `None` for a grid of its own rows.
    #[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
    fn subgrid_rows(&self, grid: I) -> Option<(crate::declarations::GridTracks, Lu)>;

    /// On an axis whose tracks are sized by its items, the offset (from its
    /// inner start) and extent of `span` tracks from track `start`.
    #[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
    fn track_edges(&self, grid: I, vertical: bool, start: Lu, span: u16) -> Option<(Lu, Lu)>;

    /// Fixed-width hardware entry for the forward Start-aligned fast path.
    #[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
    fn grid_start(origin: [Lu; 2], step: [Lu; 2], cell: [Lu; 2], size: [Lu; 2]) -> Edges;

    /// Whether `parent` keeps its items off its corners cell by cell
    /// (`LayoutParams::per_cell_grid`): their frames reach past their cells.
    #[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
    fn per_cell(&self, parent: I) -> bool;

    /// A per-cell grid's item's cell `edges`, widened toward the box sides
    /// its cell is on (`geometry::grid_cell_extensions`), for cell `cell`
    /// spanning `span` among `lines` tracks.
    #[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
    fn extend_cell(&self, parent: I, cell: [Lu; 2], span: [u16; 2], lines: [Lu; 2], edges: Edges) -> Edges;
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) struct ParentStyle {
    pub layout: ChildrenLayout,
    pub padding: Edges,
    pub flipped: [bool; 2],
    /// Its sequence's gaps are between shapes (`LayoutParams::contour_spacing`).
    pub contour: bool,
    /// Its sequence's middle items' cross-axis padding, when it keeps its
    /// items off its corners one by one (`geometry::item_insets`).
    pub items: Option<[Lu; 2]>,
    /// `LayoutParams::safe_arrange`.
    pub safe_arrange: bool,
}

#[cfg(verus_keep_ghost)]
verus! {
pub(crate) trait ParentModel<I> {
    spec fn parent_layout(&self, id: I) -> ParentStyle;
    spec fn packed_rows(&self) -> Seq<PreparedStackLeaf<I>>;
    spec fn packed_span(&self, parent: I) -> Option<[usize; 2]>;
    spec fn uniform_rows(&self, parent: I) -> Option<([Lu; 2], Seq<I>)>;
}
}

#[cfg(not(verus_keep_ghost))]
pub(crate) trait ParentModel<I> {}
#[cfg(not(verus_keep_ghost))]
impl<I, T: ?Sized> ParentModel<I> for T {}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) trait ParentTarget<I>: StackTarget<I> + WrapTarget<I> + GridTarget<I> + ParentModel<I> {
    #[cfg_attr(verus_keep_ghost, verus_spec(ready =>
        ensures self.plain() ==> !ready,
            ready ==> {
                let pair = self.links().leaf_pair(id);
                &&& pair.is_some()
                &&& !(self.hidden())(pair.unwrap().0) && !(self.hidden())(pair.unwrap().1)
                &&& node::unmoved(self, pair.unwrap().0) && node::unmoved(self, pair.unwrap().1)
            },
        no_unwind
    ))]
    fn ready_pair(&self, id: I) -> bool;

    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        ensures final(self).links() == old(self).links(), final(self).written() == old(self).written(),
            final(self).parent_layout(id) == old(self).parent_layout(id),
            final(self).packed_rows() == old(self).packed_rows(),
            final(self).rectangles() == old(self).rectangles(),
            final(self).plain() == old(self).plain(), final(self).hidden() == old(self).hidden(),
            old(self).plain() ==> result.is_none(),
            result.is_some() ==> {
                let [start, end] = result.unwrap();
                &&& result == old(self).packed_span(id)
                &&& start < end <= old(self).packed_rows().len()
                &&& leaf_path(old(self).links(), old(self).hidden(), old(self).links().first(id),
                    packed_ids(old(self).packed_rows(), start as int, end as int), None)
                &&& forall|k: int| start <= k < end ==> node::unmoved(old(self), #[trigger] old(self).packed_rows()[k].id)
            },
            forall|other: I| #[trigger] final(self).mark(other) == old(self).mark(other),
            forall|node: I| #[trigger] final(self).relative_offset(node) == old(self).relative_offset(node),
        no_unwind
    ))]
    fn packed_leaf_span(&mut self, id: I) -> Option<[usize; 2]>;

    #[cfg_attr(verus_keep_ghost, verus_spec(same => ensures same == (left == right), no_unwind))]
    fn same_packed_id(&self, left: I, right: I) -> bool;

    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        ensures final(self).links() == old(self).links(), final(self).written() == old(self).written(),
            final(self).parent_layout(id) == old(self).parent_layout(id),
            final(self).rectangles() == old(self).rectangles(),
            final(self).plain() == old(self).plain(), final(self).hidden() == old(self).hidden(),
            old(self).plain() ==> result.is_none(),
            result.is_some() ==> {
                let rows = result.unwrap().1@;
                &&& old(self).uniform_rows(id) == Some((result.unwrap().0, rows))
                &&& leaf_path(old(self).links(), old(self).hidden(), old(self).links().first(id), rows, None)
                &&& forall|k: int| 0 <= k < rows.len() ==> node::unmoved(old(self), #[trigger] rows[k])
            },
            forall|other: I| #[trigger] final(self).mark(other) == old(self).mark(other),
            forall|node: I| #[trigger] final(self).relative_offset(node) == old(self).relative_offset(node),
        no_unwind
    ))]
    fn take_uniform_leaves(&mut self, id: I) -> Option<([Lu; 2], Vec<I>)>;

    #[cfg_attr(verus_keep_ghost, verus_spec(
        ensures final(self).links() == old(self).links(), final(self).written() == old(self).written(),
            final(self).rectangles() == old(self).rectangles(),
            final(self).hidden() == old(self).hidden(), final(self).plain() == old(self).plain(),
            forall|other: I| #[trigger] final(self).mark(other) == old(self).mark(other),
            forall|node: I| #[trigger] final(self).relative_offset(node) == old(self).relative_offset(node),
        no_unwind
    ))]
    fn recycle_uniform_leaves(&mut self, ids: Vec<I>);

    #[cfg_attr(verus_keep_ghost, verus_spec(rows =>
        ensures final(self).links() == old(self).links(), final(self).written() == old(self).written(),
            final(self).rectangles() == old(self).rectangles(), rows@ == old(self).packed_rows(),
            final(self).hidden() == old(self).hidden(), final(self).plain() == old(self).plain(),
            forall|other: I| #[trigger] final(self).mark(other) == old(self).mark(other),
            forall|node: I| #[trigger] final(self).relative_offset(node) == old(self).relative_offset(node),
        no_unwind
    ))]
    fn take_packed_leaves(&mut self) -> Vec<PreparedStackLeaf<I>>;

    #[cfg_attr(verus_keep_ghost, verus_spec(
        ensures final(self).links() == old(self).links(), final(self).written() == old(self).written(),
            final(self).rectangles() == old(self).rectangles(), final(self).packed_rows() == rows@,
            final(self).hidden() == old(self).hidden(), final(self).plain() == old(self).plain(),
            forall|other: I| #[trigger] final(self).mark(other) == old(self).mark(other),
            forall|node: I| #[trigger] final(self).relative_offset(node) == old(self).relative_offset(node),
        no_unwind
    ))]
    fn put_packed_leaves(&mut self, rows: Vec<PreparedStackLeaf<I>>);

    #[cfg_attr(verus_keep_ghost, verus_spec(returns self.parent_layout(id), no_unwind))]
    fn parent_style(&self, id: I) -> ParentStyle;

    #[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
    fn free_placement(&self, id: I) -> bool;

    #[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
    fn prefers_batch(&self) -> bool;

    #[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
    fn placed_children(&self, id: I) -> u32;

}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) trait RootTarget<I>: SiblingTarget<I> {
    #[cfg_attr(verus_keep_ghost, verus_spec(
        ensures final(self).links() == old(self).links(), final(self).hidden() == old(self).hidden(),
            final(self).plain() == old(self).plain(), final(self).written() == old(self).written(),
            final(self).rectangles() == old(self).rectangles(),
            final(self).root_key() == old(self).root_key(),
            final(self).solved_size(old(self).root_key()) == old(self).solved_size(old(self).root_key()),
            final(self).configured_scale() == old(self).configured_scale(),
            forall|id: I| #[trigger] final(self).mark(id) == old(self).mark(id),
        no_unwind
    ))]
    fn clear_scale_changed(&mut self);

    #[cfg_attr(verus_keep_ghost, verus_spec(root =>
        ensures self.links().cost(Some(root)) > 0, root == self.root_key(), no_unwind
    ))]
    fn root_id(&self) -> I;

    #[cfg_attr(verus_keep_ghost, verus_spec(scale =>
        ensures final(self).links() == old(self).links(), final(self).hidden() == old(self).hidden(),
            final(self).plain() == old(self).plain(), final(self).written() == old(self).written(),
            final(self).rectangles() == old(self).rectangles(),
            final(self).root_key() == old(self).root_key(),
            scale == old(self).configured_scale(),
            forall|id: I| #[trigger] final(self).mark(id) == old(self).mark(id),
        no_unwind
    ))]
    fn pixel_scale(&mut self) -> Option<crate::units::Factor>;
}

/// What passes from one child to the next while their parent places them
/// (`docs/history/LAYOUT.md` §2.2's `Chain`): nothing in an overlay; a sequence's cursor,
/// or its line in progress when it wraps; a grid's lanes. It is carried with
/// the siblings' cursor (`Siblings`), not in the placement functions:
/// placing an item with children leaves its siblings and comes back to
/// them, and the chain carries over.
#[cfg_attr(verus_keep_ghost, verus_verify)]
enum Chain<I, M> {
    Overlay,
    /// `auto_share`: what each automatic margin on the axis takes
    /// (`LayoutParams::auto_margins`), once known.
    Stack { x: bool, position: Lu, gap: Lu, batch: bool, paired_leaves: bool, contour: bool, items: Option<[Lu; 2]>, auto_share: Option<Lu> },
    Wrap(WrapCursor<I>),
    /// `lanes`: the main axis's index when its items stack into lanes.
    /// `lane_state`: where each lane ends so far. The track templates are
    /// the parent's, read per item (`grid_templates`): a cursor stays small.
    Grid { parent: I, spacing: [Lu; 2], lanes: Option<usize>, lane_state: crate::lanes::Lanes<crate::length::Fl<M>> },
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) struct Siblings<I, M> {
    next: Option<I>,
    frame: Frame,
    partial: bool,
    mode: Chain<I, M>,
}

// By hand: `M` is only the float type the lanes compute with (a phantom), so
// copying needs no `M: Copy`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
impl<I: Copy, M> Clone for Chain<I, M> {
    #[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == *self))]
    fn clone(&self) -> Self { *self }
}

impl<I: Copy, M> Copy for Chain<I, M> {}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl<I: Copy, M> Clone for Siblings<I, M> {
    #[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == *self))]
    fn clone(&self) -> Self { *self }
}

impl<I: Copy, M> Copy for Siblings<I, M> {}

#[cfg(verus_keep_ghost)]
verus! {
/// The math model keeps each operation in `stack_line` in source order.
pub(crate) open spec fn adjusted<M: crate::prepare_frame::FrameFloat + ?Sized>(start: Lu, margin: Lu) -> Lu {
    if crate::units::word_zero(M::word(margin)) { start } else { M::sum(start, margin) }
}

pub(crate) open spec fn stack_advance<M: crate::prepare_frame::FrameFloat + ?Sized>(start: Lu, size: Lu, after: Lu, gap: Lu) -> Lu {
    M::sum(start, M::sum(adjusted::<M>(size, after), gap))
}

pub(crate) open spec fn axis_step<M: crate::prepare_frame::FrameFloat + ?Sized>(
    cursor: Lu, flipped: bool, range: [Lu; 2], size: Lu, margin: [Lu; 2], gap: Lu,
) -> ([Lu; 2], Lu) {
    let start = adjusted::<M>(cursor, if flipped { margin[1] } else { margin[0] });
    let end = M::difference(M::sum(range[0], range[1]), start);
    let edges = if flipped { [M::difference(end, size), end] } else { [start, M::sum(start, size)] };
    (edges, stack_advance::<M>(start, size, if flipped { margin[0] } else { margin[1] }, gap))
}

pub(crate) open spec fn start_step<M: crate::prepare_frame::FrameFloat + ?Sized>(
    cursor: Lu, cross_start: Lu, x: bool, size: [Lu; 2], gap: Lu,
) -> (Edges, Lu) {
    let (left, top) = if x { (cursor, cross_start) } else { (cross_start, cursor) };
    let edges = [[left, M::sum(left, size[0])], [top, M::sum(top, size[1])]];
    (edges, M::sum(cursor, M::sum(if x { size[0] } else { size[1] }, gap)))
}

pub(crate) open spec fn put_rect<I, T: node::NodeModel<I>>(
    rects: Map<I, (Edges, Edges)>, id: I, raw: Edges, origin: [Lu; 2],
) -> Map<I, (Edges, Edges)> {
    rects.insert(id, (node::published_edges::<I, T>(raw),
        node::published_edges::<I, T>(node::relative_edges::<I, T>(raw, origin))))
}

/// Each cached row executes the same ordered arithmetic before the
/// common absolute and parent-local publication path.
#[verifier::opaque]
spec fn draw_rows<I, T: node::NodeModel<I>, R, State>(
    initial: Map<I, (Edges, Edges)>, rows: Seq<R>, state: State, origin: [Lu; 2],
    step: spec_fn(R, State) -> (I, Edges, State),
) -> (Map<I, (Edges, Edges)>, State)
    decreases rows.len(),
{
    if rows.len() == 0 {
        (initial, state)
    } else {
        let (prior, cursor) = draw_rows::<I, T, R, State>(initial, rows.drop_last(), state, origin, step);
        let (id, rect, next) = step(rows.last(), cursor);
        (put_rect::<I, T>(prior, id, rect, origin), next)
    }
}

spec fn solved_start_step<I, T: node::NodeModel<I>, M: StackMath>(
    source: &T, cross_start: Lu, x: bool, gap: Lu,
) -> spec_fn(I, Lu) -> (I, Edges, Lu) {
    |id: I, cursor: Lu| {
        let (edges, next) = start_step::<M>(cursor, cross_start, x, source.solved_size(id), gap);
        (id, (source.rounding())(edges), next)
    }
}

pub(crate) closed spec fn paired_start_rects<I, T: node::NodeModel<I>, M: StackMath>(
    source: &T, ids: Seq<I>, cursor: Lu, frame: &Frame, x: bool, gap: Lu,
) -> (Map<I, (Edges, Edges)>, Lu) {
    let cross = if x { 1int } else { 0int };
    let start = M::sum(frame.edges[cross][0], frame.padding[cross][0]);
    draw_rows::<I, T, _, _>(source.rectangles(), ids, cursor, frame.origin,
        solved_start_step::<I, T, M>(source, start, x, gap))
}

fn save_rect_cursor<I, T: node::NodeModel<I>>(source: &T, cursor: Lu)
    -> (saved: Ghost<(Map<I, (Edges, Edges)>, Lu)>)
    ensures saved@ == (source.rectangles(), cursor),
    no_unwind
{ Ghost((source.rectangles(), cursor)) }

proof fn paired_rect_push<I, T: node::NodeModel<I>, M: StackMath>(
    source: &T, ids: Seq<I>, id: I, cursor: Lu, frame: &Frame, x: bool, gap: Lu,
)
    ensures ({
        let (prior, position) = paired_start_rects::<I, T, M>(source, ids, cursor, frame, x, gap);
        let cross = if x { 1int } else { 0int };
        let start = M::sum(frame.edges[cross][0], frame.padding[cross][0]);
        let (raw, next) = start_step::<M>(position, start, x, source.solved_size(id), gap);
        paired_start_rects::<I, T, M>(source, ids.push(id), cursor, frame, x, gap)
            == (put_rect::<I, T>(prior, id, (source.rounding())(raw), frame.origin), next)
    }),
{
    reveal(draw_rows);
    assert(ids.push(id).drop_last() =~= ids);
}

spec fn uniform_step<I, M: StackMath>(
    cross_start: Lu, x: bool, size: [Lu; 2], gap: Lu,
) -> spec_fn(I, Lu) -> (I, Edges, Lu) {
    |id: I, cursor: Lu| {
        let (edges, next) = start_step::<M>(cursor, cross_start, x, size, gap);
        (id, edges, next)
    }
}

pub(crate) open spec fn packed_stack_step<I, M: StackMath>(cross_start: Lu, x: bool)
    -> spec_fn(PreparedStackLeaf<I>, Lu) -> (I, Edges, Lu)
{
    |row: PreparedStackLeaf<I>, position: Lu| {
        let from = adjusted::<M>(position, row.main_leading);
        let across = adjusted::<M>(cross_start, row.cross_leading);
        let (left, top) = if x { (from, across) } else { (across, from) };
        let edges = [[left, M::sum(left, row.size[0])], [top, M::sum(top, row.size[1])]];
        (row.id, edges, M::sum(from, row.advance))
    }
}

pub(crate) open spec fn forward_step<M: StackMath>(
    cursor: Lu, cross_start: Lu, margin: Edges, x: bool, size: [Lu; 2], gap: Lu,
) -> (Edges, Lu) {
    let (main, cross): (int, int) = if x { (0, 1) } else { (1, 0) };
    let across = adjusted::<M>(cross_start, margin[cross][0]);
    let other = [across, M::sum(across, size[cross])];
    let (along, next) = axis_step::<M>(cursor, false, [Lu::ZERO, Lu::ZERO], size[main], margin[main], gap);
    (if x { [along, other] } else { [other, along] }, next)
}

pub(crate) proof fn packed_stack_matches_forward<I, M: StackMath>(
    row: PreparedStackLeaf<I>, cursor: Lu, cross_start: Lu, margin: Edges, x: bool, gap: Lu,
)
    requires ({
        let (main, cross): (int, int) = if x { (0, 1) } else { (1, 0) };
        &&& row.main_leading == margin[main][0]
        &&& row.cross_leading == margin[cross][0]
        &&& row.advance == M::sum(adjusted::<M>(row.size[main], margin[main][1]), gap)
    }),
    ensures ({
        let (edges, next) = forward_step::<M>(cursor, cross_start, margin, x, row.size, gap);
        packed_stack_step::<I, M>(cross_start, x)(row, cursor) == (row.id, edges, next)
    }),
{
    if x {} else {}
}

fn save_cursor(value: Lu) -> (out: Ghost<Lu>)
    ensures out@ == value,
    no_unwind
{ Ghost(value) }

pub(crate) open spec fn packed_wrap_step<I, M: StackMath>(main_start: Lu, line_spacing: Lu, x: bool)
    -> spec_fn(PreparedStackLeaf<I>, (Lu, Lu, Lu)) -> (I, Edges, (Lu, Lu, Lu))
{
    |row: PreparedStackLeaf<I>, state: (Lu, Lu, Lu)| {
        let (position, cross_position, cross_start) = state;
        let (main, cross_next, cross) = if crate::units::word_zero(M::word(row.main_leading)) {
            state
        } else {
            (main_start, M::sum(cross_position, M::sum(row.cross_leading, line_spacing)), M::sum(cross_position, Lu::ZERO))
        };
        let (left, top) = if x { (main, cross) } else { (cross, main) };
        let edges = [[left, M::sum(left, row.size[0])], [top, M::sum(top, row.size[1])]];
        (row.id, edges, (M::sum(main, row.advance), cross_next, cross))
    }
}

pub(crate) proof fn packed_wrap_matches_forward<I, M: StackMath>(
    row: PreparedStackLeaf<I>, state: (Lu, Lu, Lu), main_start: Lu,
    line_start: bool, line_height: Lu, spacing: Lu, line_spacing: Lu, x: bool,
)
    requires crate::units::word_zero(M::word(Lu::ZERO)),
        line_start == (!crate::units::word_zero(M::word(row.main_leading))),
        line_start ==> row.cross_leading == line_height,
        row.advance == M::sum(if x { row.size[0] } else { row.size[1] }, spacing),
    ensures ({
        let (cursor, cross_position, prior_cross) = state;
        let (cross_edges, after_cross) = axis_step::<M>(cross_position, false, [Lu::ZERO, Lu::ZERO], line_height,
            [Lu::ZERO, Lu::ZERO], line_spacing);
        let main = if line_start { main_start } else { cursor };
        let cross = if line_start { M::sum(cross_edges[0], Lu::ZERO) } else { prior_cross };
        let (rect, after_main) = start_step::<M>(main, cross, x, row.size, spacing);
        packed_wrap_step::<I, M>(main_start, line_spacing, x)(row, state)
            == (row.id, rect, (after_main, if line_start { after_cross } else { cross_position }, cross))
    }),
{
    if line_start {} else {}
}

spec fn packed_rects<I, T: ParentTarget<I>, M: StackMath>(
    tree: &T, branch: &Branch<I>, start: usize, end: usize,
) -> Map<I, (Edges, Edges)> {
    let style = tree.parent_layout(branch.parent);
    let rows = tree.packed_rows().subrange(start as int, end as int);
    match style.layout {
        ChildrenLayout::Sequence { axis, arrange: Arrange::Start, lines: None, .. } => {
            let x = axis is X;
            let (main, cross): (int, int) = if x { (0, 1) } else { (1, 0) };
            let position = M::sum(branch.rect[main][0], style.padding[main][0]);
            let cross_start = M::sum(branch.rect[cross][0], style.padding[cross][0]);
            draw_rows::<I, T, _, _>(tree.rectangles(), rows, position, branch.origin, packed_stack_step::<I, M>(cross_start, x)).0
        },
        ChildrenLayout::Sequence { axis, arrange: Arrange::Start, lines: Some(crate::declarations::Lines { gap: line_spacing, .. }), .. } => {
            let x = axis is X;
            let (main, cross): (int, int) = if x { (0, 1) } else { (1, 0) };
            let position = M::sum(branch.rect[main][0], style.padding[main][0]);
            let cross_start = M::sum(branch.rect[cross][0], style.padding[cross][0]);
            draw_rows::<I, T, _, _>(tree.rectangles(), rows, (position, cross_start, Lu::ZERO), branch.origin,
                packed_wrap_step::<I, M>(position, (line_spacing), x)).0
        },
        _ => tree.rectangles(),
    }
}

pub(crate) closed spec fn uniform_rects<I, T: ParentTarget<I>, M: StackMath>(
    tree: &T, branch: &Branch<I>, size: [Lu; 2], ids: Seq<I>,
) -> Map<I, (Edges, Edges)> {
    let style = tree.parent_layout(branch.parent);
    if let ChildrenLayout::Sequence { axis, arrange: Arrange::Start, spacing, lines: None } = style.layout {
        let x = axis is X;
        let (main, cross): (int, int) = if x { (0, 1) } else { (1, 0) };
        let position = M::sum(branch.rect[main][0], style.padding[main][0]);
        let cross_start = M::sum(branch.rect[cross][0], style.padding[cross][0]);
        draw_rows::<I, T, _, _>(tree.rectangles(), ids, position, branch.origin, uniform_step::<I, M>(cross_start, x, size, (spacing))).0
    } else { tree.rectangles() }
}

proof fn uniform_fold_uses_solved_sizes<I, T: node::NodeModel<I>, M: StackMath>(
    source: &T, frame: &Frame, ids: Seq<I>, cursor: Lu, x: bool, size: [Lu; 2], gap: Lu,
)
    requires forall|i: int| 0 <= i < ids.len() ==> {
            let resolved = source.solved_size(#[trigger] ids[i]);
            &&& M::word(resolved[0]) == M::word(size[0])
            &&& M::word(resolved[1]) == M::word(size[1])
        },
        forall|edges: Edges| #[trigger] (source.rounding())(edges) == edges,
    ensures ({
        let cross = if x { 1int } else { 0int };
        let start = M::sum(frame.edges[cross][0], frame.padding[cross][0]);
        paired_start_rects::<I, T, M>(source, ids, cursor, frame, x, gap)
            == draw_rows::<I, T, _, _>(source.rectangles(), ids, cursor, frame.origin,
                uniform_step::<I, M>(start, x, size, gap))
    }),
    decreases ids.len(),
{
    reveal(draw_rows);
    if ids.len() > 0 {
        let prefix = ids.drop_last();
        assert forall|i: int| 0 <= i < prefix.len() implies {
            let resolved = source.solved_size(#[trigger] prefix[i]);
            &&& M::word(resolved[0]) == M::word(size[0])
            &&& M::word(resolved[1]) == M::word(size[1])
        } by {
            assert(prefix[i] == ids[i]);
        };
        uniform_fold_uses_solved_sizes::<I, T, M>(source, frame, prefix, cursor, x, size, gap);
        assert(ids.last() == ids[ids.len() - 1]);
        let resolved = source.solved_size(ids.last());
        crate::prepare_frame::same_float_word::<M>(resolved[0], size[0]);
        crate::prepare_frame::same_float_word::<M>(resolved[1], size[1]);
        assert(resolved =~= size);
    }
}

pub(crate) proof fn uniform_matches_paired_recipe<I, T: ParentTarget<I>, M: StackMath>(
    source: &T, branch: &Branch<I>, ids: Seq<I>, size: [Lu; 2], x: bool, spacing: Lu,
)
    requires match source.parent_layout(branch.parent).layout {
            ChildrenLayout::Sequence { axis, arrange: Arrange::Start, spacing: declared, lines: None } =>
                axis == (if x { Axis::X } else { Axis::Y }) && (declared) == spacing,
            _ => false,
        },
        forall|i: int| 0 <= i < ids.len() ==> {
            let resolved = source.solved_size(#[trigger] ids[i]);
            &&& M::word(resolved[0]) == M::word(size[0])
            &&& M::word(resolved[1]) == M::word(size[1])
        },
        forall|edges: Edges| #[trigger] (source.rounding())(edges) == edges,
    ensures ({
        let style = source.parent_layout(branch.parent);
        let frame = Frame { edges: branch.rect, origin: branch.origin, padding: style.padding, flipped: style.flipped };
        let main = if x { 0int } else { 1int };
        let cursor = M::sum(frame.edges[main][0], frame.padding[main][0]);
        uniform_rects::<I, T, M>(source, branch, size, ids)
            == paired_start_rects::<I, T, M>(source, ids, cursor, &frame, x, spacing).0
    }),
{
    let style = source.parent_layout(branch.parent);
    let frame = Frame { edges: branch.rect, origin: branch.origin, padding: style.padding, flipped: style.flipped };
    let main = if x { 0int } else { 1int };
    let cursor = M::sum(frame.edges[main][0], frame.padding[main][0]);
    uniform_fold_uses_solved_sizes::<I, T, M>(source, &frame, ids, cursor, x, size, spacing);
}

pub(crate) open spec fn dirty_work(work: Option<PlacementWork>) -> bool {
    work.is_some() && work != Some(PlacementWork::Clean)
}

spec fn leaf_prefix<I>(links: node::PlacementLinks<I>, start: Option<I>, count: nat) -> (Seq<I>, Option<I>)
    decreases count,
{
    if count == 0 {
        (Seq::empty(), start)
    } else {
        let (prior, next) = leaf_prefix(links, start, (count - 1) as nat);
        match next {
            Some(node) => (prior.push(node), links.next(node)),
            None => (prior, None),
        }
    }
}

/// The consumed list is an actual physical sibling prefix of enabled leaves.
#[verifier::opaque]
pub(crate) open spec fn leaf_path<I>(links: node::PlacementLinks<I>, hidden: spec_fn(I) -> bool,
    first: Option<I>, rows: Seq<I>, next: Option<I>,
) -> bool
    decreases rows.len(),
{
    if rows.len() == 0 {
        first == next
    } else {
        let id = rows.first();
        &&& first == Some(id)
        &&& !hidden(id) && links.first(id).is_none()
        &&& leaf_path(links, hidden, links.next(id), rows.drop_first(), next)
    }
}

pub(crate) proof fn leaf_path_push<I>(links: node::PlacementLinks<I>, hidden: spec_fn(I) -> bool,
    first: Option<I>, rows: Seq<I>, next: I,
)
    requires leaf_path(links, hidden, first, rows, Some(next)), !hidden(next), links.first(next).is_none(),
    ensures leaf_path(links, hidden, first, rows.push(next), links.next(next)),
    decreases rows.len(),
{
    reveal_with_fuel(leaf_path, 2);
    let published = rows.push(next);
    assert(published.len() == rows.len() + 1);
    if rows.len() > 0 {
        leaf_path_push(links, hidden, links.next(rows.first()), rows.drop_first(), next);
        assert(published.first() == rows.first());
        assert(published.drop_first() =~= rows.drop_first().push(next));
        assert(leaf_path(links, hidden, links.next(rows.first()), published.drop_first(), links.next(next)));
    } else {
        assert(first == Some(next));
        assert(published.first() == next);
        assert(published.drop_first() =~= Seq::<I>::empty());
        assert(leaf_path(links, hidden, links.next(next), published.drop_first(), links.next(next)));
    }
    assert(leaf_path(links, hidden, first, published, links.next(next)));
}

/// A consumed prefix identifies the next child of the same physical roster.
proof fn roster_prefix<I>(links: node::PlacementLinks<I>, hidden: spec_fn(I) -> bool,
    first: Option<I>, all: Seq<I>, prefix: Seq<I>, next: Option<I>)
    requires leaf_path(links, hidden, first, all, None), leaf_path(links, hidden, first, prefix, next),
    ensures prefix.len() <= all.len(), prefix == all.take(prefix.len() as int),
        next == if prefix.len() < all.len() { Some(all[prefix.len() as int]) } else { None },
    decreases prefix.len(),
{
    reveal(leaf_path);
    if prefix.len() == 0 {
        assert(prefix =~= all.take(0));
    } else {
        assert(all.len() > 0);
        let head = prefix.first();
        assert(head == all.first());
        let tail = prefix.drop_first();
        let remaining = all.drop_first();
        roster_prefix(links, hidden, links.next(head), remaining, tail, next);
        assert(tail.len() + 1 == prefix.len());
        assert(remaining.len() + 1 == all.len());
        assert(prefix.len() <= all.len());
        let consumed = all.take(prefix.len() as int);
        assert(consumed.len() == prefix.len());
        assert forall |i: int| 0 <= i < prefix.len() implies #[trigger] prefix[i] == consumed[i] by {
            if i == 0 {
                assert(prefix[i] == head && all[i] == head);
            } else {
                assert(prefix[i] == tail[i - 1]);
                assert(tail[i - 1] == remaining[i - 1]);
                assert(remaining[i - 1] == all[i]);
            }
        };
        assert(prefix =~= consumed);
        if prefix.len() < all.len() {
            assert(tail.len() < remaining.len());
            assert(remaining[tail.len() as int] == all[prefix.len() as int]);
        }
    }
}

pub(crate) proof fn paired_consumes_admitted_roster<I, T: StackTarget<I>>(
    source: &T, first: Option<I>, all: Seq<I>, prefix: Seq<I>, stop: Option<I>, x: bool,
)
    requires leaf_path(source.links(), source.hidden(), first, all, None),
        leaf_path(source.links(), source.hidden(), first, prefix, stop),
        forall|i: int| 0 <= i < all.len() ==> plain_start_child(source, #[trigger] all[i], x),
        stop.is_some() ==> !plain_start_child(source, stop.unwrap(), x),
    ensures stop.is_none(), prefix == all,
{
    roster_prefix(source.links(), source.hidden(), first, all, prefix, stop);
    if let Some(remaining) = stop {
        assert(remaining == all[prefix.len() as int]);
        assert(plain_start_child(source, remaining, x));
    }
    assert(prefix =~= all);
}

fn start_leaf_prefix() -> (count: Ghost<nat>)
    ensures count@ == 0,
    no_unwind
{ Ghost(0nat) }

fn step_leaf_prefix(count: Ghost<nat>) -> (following: Ghost<nat>)
    ensures following@ == count@ + 1,
    no_unwind
{ Ghost(count@ + 1) }

pub(crate) open spec fn consistent_cursor<I>(links: node::PlacementLinks<I>, next: Option<I>) -> bool {
    next.is_some() ==> links.cost(next) > 0
}

#[verifier::opaque]
pub(crate) closed spec fn enabled_siblings<I>(
    links: node::PlacementLinks<I>, hidden: spec_fn(I) -> bool, next: Option<I>,
) -> bool
    decreases links.cost(next),
{
    match next {
        Some(id) if links.covers(id) => !hidden(id) && enabled_siblings(links, hidden, links.next(id)),
        None => true,
        _ => false,
    }
}

proof fn advance_enabled_sibling<I>(links: node::PlacementLinks<I>, hidden: spec_fn(I) -> bool, id: I)
    requires links.covers(id), enabled_siblings(links, hidden, Some(id)),
    ensures !hidden(id), enabled_siblings(links, hidden, links.next(id)),
{
    reveal(enabled_siblings);
}

pub(crate) proof fn complete_leaf_path_is_enabled<I>(links: node::PlacementLinks<I>, hidden: spec_fn(I) -> bool,
    first: Option<I>, rows: Seq<I>)
    requires links.finite(), consistent_cursor(links, first), leaf_path(links, hidden, first, rows, None),
    ensures enabled_siblings(links, hidden, first),
    decreases rows.len(),
{
    reveal(leaf_path);
    reveal(enabled_siblings);
    if rows.len() > 0 {
        let id = rows.first();
        complete_leaf_path_is_enabled(links, hidden, links.next(id), rows.drop_first());
    }
}

pub(crate) closed spec fn wrap_admitted<I, M>(links: node::PlacementLinks<I>, hidden: spec_fn(I) -> bool, cursor: Siblings<I, M>) -> bool {
    match cursor.mode {
        Chain::Wrap(wrap) => wrap.ready_start && enabled_siblings(links, hidden, cursor.next),
        _ => false,
    }
}

pub(crate) closed spec fn cursor_admitted<I, M>(links: node::PlacementLinks<I>, hidden: spec_fn(I) -> bool, cursor: Siblings<I, M>) -> bool {
    ordinary_siblings(cursor, cursor.partial) || wrap_admitted(links, hidden, cursor)
}

pub(crate) closed spec fn ordinary_siblings<I, M>(cursor: Siblings<I, M>, partial: bool) -> bool {
    match cursor.mode {
        Chain::Stack { batch, .. } => partial ==> !batch,
        Chain::Wrap(wrap) => !wrap.ready_start,
        _ => true,
    }
}

pub(crate) open spec fn sibling_progress<I>(
    links: node::PlacementLinks<I>, before: Option<I>, next: Option<I>, branch: Option<Branch<I>>,
) -> bool {
    &&& consistent_cursor(links, next)
    &&& match branch {
        Some(branch) => links.cost(Some(branch.first)) > 0
            && links.cost(Some(branch.first)) + links.cost(next) < links.cost(before),
        None => next.is_none(),
    }
}

pub(crate) struct SiblingWrites<I> {
    pub writes: Seq<I>,
    pub resume: Option<I>,
    pub branch: Option<(I, I, bool)>,
}

#[verifier::reject_recursive_types(I)]
pub(crate) struct SiblingInputs<I> {
    pub links: node::PlacementLinks<I>,
    pub hidden: spec_fn(I) -> bool,
    pub work: spec_fn(I) -> Option<PlacementWork>,
}

pub(crate) open spec fn sibling_inputs<I, T: NodeTarget<I>>(tree: &T) -> SiblingInputs<I> {
    SiblingInputs { links: tree.links(), hidden: tree.hidden(), work: |id: I| tree.mark(id) }
}

/// All placement marks at and after a preorder rank are still original.
#[verifier::opaque]
pub(crate) closed spec fn marks_from<I>(before: SiblingInputs<I>, after: SiblingInputs<I>, first: nat) -> bool {
    forall|id: I| before.links.rank(id) >= first ==> #[trigger] (after.work)(id) == (before.work)(id)
}

pub(crate) open spec fn cursor_rank<I>(links: node::PlacementLinks<I>, initial: Option<I>, next: Option<I>) -> nat {
    match next {
        Some(id) => links.rank(id),
        None => match initial { Some(id) => links.limit(id), None => 0 },
    }
}

pub(crate) open spec fn marks_after_siblings<I, T: NodeTarget<I>>(
    before: &T, after: &T, first: Option<I>, branch: Option<Branch<I>>,
) -> bool {
    let rank = match branch {
        Some(branch) => before.links().rank(branch.parent) + 1,
        None => cursor_rank(before.links(), first, None),
    };
    marks_from(sibling_inputs(before), sibling_inputs(after), rank)
}

#[verifier::opaque]
spec fn writes_before<I>(links: node::PlacementLinks<I>, writes: Seq<I>, rank: nat) -> bool {
    forall|i: int| 0 <= i < writes.len() ==> links.rank(#[trigger] writes[i]) < rank
}

pub(crate) proof fn preserved_marks<I>(before: SiblingInputs<I>, after: SiblingInputs<I>, first: nat)
    requires forall|id: I| #[trigger] (after.work)(id) == (before.work)(id),
    ensures marks_from(before, after, first),
{
    reveal(marks_from);
}

proof fn later_marks<I>(before: SiblingInputs<I>, after: SiblingInputs<I>, first: nat, later: nat)
    requires first <= later, marks_from(before, after, first),
    ensures marks_from(before, after, later),
{
    reveal(marks_from);
}

proof fn mark_at<I>(before: SiblingInputs<I>, after: SiblingInputs<I>, first: nat, id: I)
    requires first <= before.links.rank(id), marks_from(before, after, first),
    ensures (after.work)(id) == (before.work)(id),
{
    reveal(marks_from);
}

proof fn empty_writes_before<I>(links: node::PlacementLinks<I>, rank: nat)
    ensures writes_before(links, Seq::<I>::empty(), rank),
{
    reveal(writes_before);
}

proof fn later_writes<I>(links: node::PlacementLinks<I>, writes: Seq<I>, first: nat, later: nat)
    requires writes_before(links, writes, first), first <= later,
    ensures writes_before(links, writes, later),
{
    reveal(writes_before);
}

proof fn extend_staged<I>(links: node::PlacementLinks<I>, prior: Seq<I>, current: I, next: Seq<I>, until: nat)
    requires writes_before(links, prior, links.rank(current)), links.rank(current) < until,
        next.len() == 0 || next == prior || next == prior.push(current),
    ensures writes_before(links, prior, until), writes_before(links, next, until),
{
    reveal(writes_before);
    assert forall|i: int| 0 <= i < next.len() implies links.rank(#[trigger] next[i]) < until by {
        if i < prior.len() { assert(next[i] == prior[i]); }
        else { assert(next[i] == current); }
    };
}

proof fn staged_marks<I>(
    before: SiblingInputs<I>, after: SiblingInputs<I>, staged: Seq<I>, current: Option<I>, first: nat,
)
    requires writes_before(before.links, staged, first),
        current.is_some() ==> before.links.rank(current.unwrap()) < first,
        forall|id: I| current != Some(id) && !staged.contains(id)
            ==> #[trigger] (after.work)(id) == (before.work)(id),
    ensures marks_from(before, after, first),
{
    reveal(marks_from);
    reveal(writes_before);
    assert forall|id: I| before.links.rank(id) >= first implies #[trigger] (after.work)(id) == (before.work)(id) by {
        assert(current != Some(id));
        if staged.contains(id) {
            let index = choose|i: int| 0 <= i < staged.len() && staged[i] == id;
            assert(before.links.rank(staged[index]) < first);
        }
    };
}

pub(crate) open spec fn branch_keys<I>(branch: Option<Branch<I>>) -> Option<(I, I, bool)> {
    match branch { Some(b) => Some((b.parent, b.first, b.partial)), None => None }
}

pub(crate) open spec fn executed_sibling_plan<I, T: NodeTarget<I>>(
    before: &T, after: &T, first: Option<I>, resume: Option<I>, branch: Option<Branch<I>>, partial: bool,
) -> bool {
    let expected = sibling_writes(sibling_inputs(before), first, partial);
    &&& after.written() == before.written() + expected.writes
    &&& resume == expected.resume
    &&& branch_keys(branch) == expected.branch
    &&& marks_after_siblings(before, after, first, branch)
}

pub(crate) open spec fn sibling_write<I>(inputs: SiblingInputs<I>, id: I, partial: bool) -> Seq<I> {
    if !(inputs.hidden)(id) && node::writes((inputs.work)(id), partial) { seq![id] } else { Seq::empty() }
}

pub(crate) open spec fn sibling_child<I>(inputs: SiblingInputs<I>, id: I, partial: bool) -> Option<(I, I, bool)> {
    if !(inputs.hidden)(id) && node::visits((inputs.work)(id), partial) {
        match inputs.links.first(id) {
            Some(child) => Some((id, child, partial && !node::writes((inputs.work)(id), partial))),
            None => None,
        }
    } else {
        None
    }
}

#[verifier::opaque]
pub(crate) closed spec fn sibling_writes<I>(
    inputs: SiblingInputs<I>, cursor: Option<I>, partial: bool,
) -> SiblingWrites<I>
    decreases inputs.links.cost(cursor),
{
    match cursor {
        Some(id) if inputs.links.covers(id) => {
            let writes = sibling_write(inputs, id, partial);
            let branch = sibling_child(inputs, id, partial);
            let following = inputs.links.next(id);
            if branch.is_some() {
                SiblingWrites { writes, resume: following, branch }
            } else {
                let tail = sibling_writes(inputs, following, partial);
                SiblingWrites { writes: writes + tail.writes, ..tail }
            }
        },
        _ => SiblingWrites { writes: Seq::empty(), resume: None, branch: None },
    }
}

/// Ordered geometry writes from a sibling suffix and its selected subtrees.
#[verifier::opaque]
pub(crate) closed spec fn forest_writes<I>(
    inputs: SiblingInputs<I>, cursor: Option<I>, partial: bool,
) -> Seq<I>
    decreases inputs.links.cost(cursor),
{
    match cursor {
        Some(id) if inputs.links.covers(id) => {
            let prefix = sibling_write(inputs, id, partial);
            let children = match sibling_child(inputs, id, partial) {
                Some((_, child, child_partial)) => forest_writes(inputs, Some(child), child_partial),
                None => Seq::empty(),
            };
            prefix + children + forest_writes(inputs, inputs.links.next(id), partial)
        },
        _ => Seq::empty(),
    }
}

pub(crate) open spec fn subtree_writes<I>(inputs: SiblingInputs<I>, root: I, partial: bool) -> Seq<I> {
    let children = match sibling_child(inputs, root, partial) {
        Some((_, child, child_partial)) => forest_writes(inputs, Some(child), child_partial),
        None => Seq::empty(),
    };
    sibling_write(inputs, root, partial) + children
}

pub(crate) proof fn forest_starts_with_subtree<I>(inputs: SiblingInputs<I>, head: I, partial: bool)
    requires inputs.links.covers(head),
    ensures forest_writes(inputs, Some(head), partial) == subtree_writes(inputs, head, partial)
        + forest_writes(inputs, inputs.links.next(head), partial),
        forest_writes(inputs, None, partial).len() == 0,
{
    reveal(forest_writes);
}

proof fn sibling_step<I>(inputs: SiblingInputs<I>, head: I, partial: bool)
    requires inputs.links.covers(head),
    ensures ({
        let next = inputs.links.next(head);
        let own = sibling_write(inputs, head, partial);
        let branch = sibling_child(inputs, head, partial);
        let tail = sibling_writes(inputs, next, partial);
        sibling_writes(inputs, Some(head), partial) == if branch.is_some() {
            SiblingWrites { writes: own, resume: next, branch }
        } else {
            SiblingWrites { writes: own + tail.writes, ..tail }
        }
    }),
{
    reveal(sibling_writes);
}

/// Splitting a walk at a real mode's next descent preserves callback order.
pub(crate) proof fn sibling_plan_splits_forest<I>(
    inputs: SiblingInputs<I>, cursor: Option<I>, partial: bool,
)
    requires inputs.links.finite(), consistent_cursor(inputs.links, cursor),
    ensures ({
        let step = sibling_writes(inputs, cursor, partial);
        let children = match step.branch {
            Some((_, child, child_partial)) => forest_writes(inputs, Some(child), child_partial),
            None => Seq::empty(),
        };
        forest_writes(inputs, cursor, partial) == step.writes + children + forest_writes(inputs, step.resume, partial)
    }),
    decreases inputs.links.cost(cursor),
{
    if let Some(id) = cursor {
        assert(inputs.links.covers(id));
        sibling_step(inputs, id, partial);
        forest_starts_with_subtree(inputs, id, partial);
        let next = inputs.links.next(id);
        if sibling_child(inputs, id, partial).is_none() {
            sibling_plan_splits_forest(inputs, next, partial);
            let step = sibling_writes(inputs, next, partial);
            let children = match step.branch {
                Some((_, child, child_partial)) => forest_writes(inputs, Some(child), child_partial),
                None => Seq::empty(),
            };
            let prefix = sibling_write(inputs, id, partial);
            let resume = forest_writes(inputs, step.resume, partial);
            assert(forest_writes(inputs, next, partial) == step.writes + children + resume);
            assert(prefix + (step.writes + children + resume) =~= prefix + step.writes + children + resume);
        }
    } else {
        reveal(sibling_writes);
        reveal(forest_writes);
    }
}

proof fn leaves_split_siblings<I>(inputs: SiblingInputs<I>, first: Option<I>, rows: Seq<I>, next: Option<I>)
    requires inputs.links.finite(), consistent_cursor(inputs.links, first),
        leaf_path(inputs.links, inputs.hidden, first, rows, next),
    ensures ({
        let original = sibling_writes(inputs, first, false);
        let following = sibling_writes(inputs, next, false);
        &&& original.writes == rows + following.writes
        &&& original.resume == following.resume && original.branch == following.branch
    }),
    decreases rows.len(),
{
    reveal(leaf_path);
    reveal(sibling_writes);
    if rows.len() == 0 {
        assert(rows =~= Seq::<I>::empty());
    } else {
        let id = rows.first();
        assert(inputs.links.covers(id));
        leaves_split_siblings(inputs, inputs.links.next(id), rows.drop_first(), next);
        let tail = sibling_writes(inputs, next, false).writes;
        assert(sibling_writes(inputs, first, false).writes =~= rows + tail);
    }
}

proof fn complete_leaf_forest<I>(inputs: SiblingInputs<I>, first: Option<I>, rows: Seq<I>)
    requires inputs.links.finite(), consistent_cursor(inputs.links, first),
        leaf_path(inputs.links, inputs.hidden, first, rows, None),
    ensures forest_writes(inputs, first, false) == rows,
{
    leaves_split_siblings(inputs, first, rows, None);
    sibling_plan_splits_forest(inputs, first, false);
    reveal(sibling_writes);
    reveal(forest_writes);
}

proof fn packets_keep_unvisited_marks<I>(first: SiblingInputs<I>, second: SiblingInputs<I>, cursor: Option<I>, partial: bool)
    requires first.links.finite(), first.links == second.links, first.hidden == second.hidden,
        consistent_cursor(first.links, cursor),
        partial && cursor.is_some() ==> marks_from(first, second, first.links.rank(cursor.unwrap())),
    ensures sibling_writes(first, cursor, partial) == sibling_writes(second, cursor, partial),
    decreases first.links.cost(cursor),
{
    reveal(sibling_writes);
    if let Some(id) = cursor {
        assert(first.links.covers(id));
        if partial { mark_at(first, second, first.links.rank(id), id); }
        if sibling_child(first, id, partial).is_none() {
            let next = first.links.next(id);
            if partial && next.is_some() {
                later_marks(first, second, first.links.rank(id), first.links.rank(next.unwrap()));
            }
            packets_keep_unvisited_marks(first, second, next, partial);
        }
    }
}

proof fn packet_stays_in_scope<I>(inputs: SiblingInputs<I>, first: I, partial: bool)
    requires inputs.links.finite(), inputs.links.cost(Some(first)) > 0,
    ensures ({
        let links = inputs.links;
        let step = sibling_writes(inputs, Some(first), partial);
        match step.branch {
            Some((parent, child, child_partial)) => {
                &&& child_partial ==> partial
                &&& links.first(parent) == Some(child)
                &&& links.cost(Some(parent)) > 0
                &&& links.rank(first) <= links.rank(parent) < links.rank(child)
                &&& links.limit(child) <= links.limit(first)
                &&& step.resume.is_some() ==> links.limit(child) <= links.rank(step.resume.unwrap())
                    < links.limit(first) && links.limit(step.resume.unwrap()) == links.limit(first)
            },
            None => step.resume.is_none(),
        }
    }),
    decreases inputs.links.cost(Some(first)),
{
    reveal(sibling_writes);
    let links = inputs.links;
    assert(links.covers(first));
    if let Some((parent, child, _)) = sibling_child(inputs, first, partial) {
        assert(parent == first && links.first(first) == Some(child));
        assert(links.rank(first) < links.rank(child));
        assert(links.limit(child) == links.end(first));
    } else if let Some(next) = links.next(first) {
        packet_stays_in_scope(inputs, next, partial);
        assert(links.rank(first) < links.rank(next));
        assert(links.limit(first) == links.limit(next));
        assert(sibling_writes(inputs, Some(first), partial).branch == sibling_writes(inputs, Some(next), partial).branch);
        assert(sibling_writes(inputs, Some(first), partial).resume == sibling_writes(inputs, Some(next), partial).resume);
    } else {
        assert(sibling_writes(inputs, None, partial).branch.is_none());
        assert(sibling_writes(inputs, None, partial).resume.is_none());
    }
}

proof fn forests_keep_unvisited_marks<I>(first: SiblingInputs<I>, second: SiblingInputs<I>, cursor: Option<I>, partial: bool)
    requires first.links.finite(), first.links == second.links, first.hidden == second.hidden,
        consistent_cursor(first.links, cursor),
        partial && cursor.is_some() ==> marks_from(first, second, first.links.rank(cursor.unwrap())),
    ensures forest_writes(first, cursor, partial) == forest_writes(second, cursor, partial),
    decreases first.links.cost(cursor),
{
    reveal(forest_writes);
    if let Some(id) = cursor {
        assert(first.links.covers(id));
        if partial { mark_at(first, second, first.links.rank(id), id); }
        if let Some((_, child, child_partial)) = sibling_child(first, id, partial) {
            if child_partial { later_marks(first, second, first.links.rank(id), first.links.rank(child)); }
            forests_keep_unvisited_marks(first, second, Some(child), child_partial);
        }
        let next = first.links.next(id);
        if partial && next.is_some() {
            later_marks(first, second, first.links.rank(id), first.links.rank(next.unwrap()));
        }
        forests_keep_unvisited_marks(first, second, next, partial);
    }
}

pub(crate) proof fn subtrees_keep_unvisited_marks<I>(first: SiblingInputs<I>, second: SiblingInputs<I>, root: I, partial: bool)
    requires first.links.finite(), first.links == second.links, first.hidden == second.hidden,
        first.links.cost(Some(root)) > 0,
        partial ==> marks_from(first, second, first.links.rank(root)),
    ensures subtree_writes(first, root, partial) == subtree_writes(second, root, partial),
{
    assert(first.links.covers(root));
    if partial { mark_at(first, second, first.links.rank(root), root); }
    if let Some((_, child, child_partial)) = sibling_child(first, root, partial) {
        if child_partial { later_marks(first, second, first.links.rank(root), first.links.rank(child)); }
        forests_keep_unvisited_marks(first, second, Some(child), child_partial);
    }
}

spec fn frontier_writes<I, M>(inputs: SiblingInputs<I>, cursors: Seq<Siblings<I, M>>) -> Seq<I>
    decreases cursors.len(),
{
    if cursors.len() == 0 {
        Seq::empty()
    } else {
        forest_writes(inputs, cursors.first().next, cursors.first().partial) + frontier_writes(inputs, cursors.drop_first())
    }
}

#[verifier::opaque]
spec fn pending_scopes<I, M>(links: node::PlacementLinks<I>, pending: Seq<Siblings<I, M>>) -> bool {
    &&& forall|i: int| 0 <= i < pending.len() ==> (#[trigger] pending[i]).next.is_some()
    &&& forall|i: int, j: int| 0 <= i < j < pending.len() ==> {
        let earlier = #[trigger] pending[j];
        let later = #[trigger] pending[i];
        links.limit(earlier.next.unwrap()) <= links.rank(later.next.unwrap())
    }
}

#[verifier::opaque]
spec fn scope_before_pending<I, M>(
    links: node::PlacementLinks<I>, cursor: Siblings<I, M>, pending: Seq<Siblings<I, M>>,
) -> bool {
    cursor.next.is_some() && forall|i: int| 0 <= i < pending.len()
        ==> links.limit(cursor.next.unwrap()) <= links.rank((#[trigger] pending[i]).next.unwrap())
}

proof fn marks_from_both<I>(first: SiblingInputs<I>, middle: SiblingInputs<I>, last: SiblingInputs<I>, a: nat, b: nat, later: nat)
    requires first.links == middle.links, marks_from(first, middle, a), marks_from(middle, last, b), a <= later, b <= later,
    ensures marks_from(first, last, later),
{
    reveal(marks_from);
    assert forall|id: I| first.links.rank(id) >= later implies #[trigger] (last.work)(id) == (first.work)(id) by {
        assert((last.work)(id) == (middle.work)(id));
        assert((middle.work)(id) == (first.work)(id));
    };
}

proof fn replacing_cursor<I, M>(
    inputs: SiblingInputs<I>, previous: Siblings<I, M>, resume: Siblings<I, M>,
    child: Option<Siblings<I, M>>, pending: Seq<Siblings<I, M>>,
)
    requires inputs.links.finite(), consistent_cursor(inputs.links, previous.next),
        ({
            let selected = sibling_writes(inputs, previous.next, previous.partial);
            &&& selected.resume == resume.next
            &&& match selected.branch {
                Some((_, first, partial)) => child.is_some() && child.unwrap().next == Some(first)
                    && child.unwrap().partial == partial,
                None => child.is_none(),
            }
        }), resume.partial == previous.partial,
    ensures ({
        let selected = sibling_writes(inputs, previous.next, previous.partial);
        let prior = placement_walk::frontier(Some(previous), pending);
        let next = placement_walk::next_frontier(child, resume, resume.next.is_some(), pending);
        frontier_writes(inputs, prior) == selected.writes + frontier_writes(inputs, next)
    }),
{
    let partial = previous.partial;
    let selected = sibling_writes(inputs, previous.next, partial);
    let incoming = placement_walk::pending_in_visit_order(pending);
    let prior = placement_walk::frontier(Some(previous), pending);
    let next = placement_walk::next_frontier(child, resume, resume.next.is_some(), pending);
    assert(prior.first() == previous);
    assert(prior.drop_first() =~= incoming);
    reveal(frontier_writes);
    assert(frontier_writes(inputs, prior) == forest_writes(inputs, previous.next, partial) + frontier_writes(inputs, incoming));
    sibling_plan_splits_forest(inputs, previous.next, partial);
    if let Some(inside) = child {
        let later = placement_walk::frontier(if resume.next.is_some() { Some(resume) } else { None }, pending);
        assert(next.first() == inside);
        assert(next.drop_first() =~= later);
        assert(frontier_writes(inputs, next) == forest_writes(inputs, inside.next, inside.partial) + frontier_writes(inputs, later));
        if resume.next.is_some() {
            assert(later.first() == resume);
            assert(later.drop_first() =~= incoming);
            assert(frontier_writes(inputs, later) == forest_writes(inputs, resume.next, partial) + frontier_writes(inputs, incoming));
        } else {
            reveal(forest_writes);
        }
        assert(selected.branch.is_some());
        no_descent_no_resume(inputs, previous.next, partial);
        assert(selected.branch.unwrap().2 == inside.partial);
        assert(selected.branch.unwrap().1 == inside.next.unwrap());
        assert(forest_writes(inputs, previous.next, partial) == selected.writes
            + forest_writes(inputs, inside.next, inside.partial) + forest_writes(inputs, resume.next, partial));
        assert(selected.writes + frontier_writes(inputs, next) =~= frontier_writes(inputs, prior));
    } else {
        reveal(sibling_writes);
        reveal(forest_writes);
        assert(selected.branch.is_none() ==> selected.resume.is_none()) by {
            no_descent_no_resume(inputs, previous.next, partial);
        };
        reveal_with_fuel(frontier_writes, 2);
        assert(selected.writes + frontier_writes(inputs, next) =~= frontier_writes(inputs, prior));
    }
}

proof fn replacing_forced_cursor<I, M>(
    inputs: SiblingInputs<I>, previous: Siblings<I, M>, resume: Siblings<I, M>,
    child: Option<Siblings<I, M>>, pending: Seq<Siblings<I, M>>,
    before: Seq<I>, after: Seq<I>,
)
    requires !previous.partial, !resume.partial,
        child.is_some() ==> !child.unwrap().partial,
        child.is_none() ==> resume.next.is_none(),
        ({
            let children = if let Some(inside) = child { forest_writes(inputs, inside.next, false) } else { Seq::empty() };
            after + children + forest_writes(inputs, resume.next, false)
                == before + forest_writes(inputs, previous.next, false)
        }),
    ensures ({
        let prior = placement_walk::frontier(Some(previous), pending);
        let next = placement_walk::next_frontier(child, resume, resume.next.is_some(), pending);
        after + frontier_writes(inputs, next) == before + frontier_writes(inputs, prior)
    }),
{
    let incoming = placement_walk::pending_in_visit_order(pending);
    let prior = placement_walk::frontier(Some(previous), pending);
    let next = placement_walk::next_frontier(child, resume, resume.next.is_some(), pending);
    assert(prior.first() == previous);
    assert(prior.drop_first() =~= incoming);
    reveal(frontier_writes);
    assert(frontier_writes(inputs, prior) == forest_writes(inputs, previous.next, false) + frontier_writes(inputs, incoming));
    let siblings = forest_writes(inputs, resume.next, false);
    let children = if let Some(inside) = child { forest_writes(inputs, inside.next, false) } else { Seq::empty() };
    if let Some(inside) = child {
        let later = placement_walk::frontier(if resume.next.is_some() { Some(resume) } else { None }, pending);
        assert(next.first() == inside);
        assert(next.drop_first() =~= later);
        if resume.next.is_some() {
            assert(later.first() == resume);
            assert(later.drop_first() =~= incoming);
        } else {
            reveal(forest_writes);
            assert(later == incoming);
        }
        assert(frontier_writes(inputs, later) =~= siblings + frontier_writes(inputs, incoming));
        assert(frontier_writes(inputs, next) == children + frontier_writes(inputs, later));
    } else {
        reveal(forest_writes);
    }
    assert(frontier_writes(inputs, next) =~= children + siblings + frontier_writes(inputs, incoming));
    assert(after + frontier_writes(inputs, next) =~= (after + children + siblings) + frontier_writes(inputs, incoming));
}

proof fn no_descent_no_resume<I>(inputs: SiblingInputs<I>, cursor: Option<I>, partial: bool)
    requires inputs.links.finite(), consistent_cursor(inputs.links, cursor),
    ensures sibling_writes(inputs, cursor, partial).branch.is_none()
        ==> sibling_writes(inputs, cursor, partial).resume.is_none(),
        sibling_writes(inputs, cursor, partial).branch.is_some()
            && sibling_writes(inputs, cursor, partial).branch.unwrap().2
            ==> partial,
    decreases inputs.links.cost(cursor),
{
    reveal(sibling_writes);
    if let Some(id) = cursor {
        assert(inputs.links.covers(id));
        if sibling_child(inputs, id, partial).is_none() {
            no_descent_no_resume(inputs, inputs.links.next(id), partial);
        }
    }
}

proof fn empty_sibling_plan<I>(inputs: SiblingInputs<I>, partial: bool)
    ensures sibling_writes(inputs, None, partial) == (SiblingWrites {
        writes: Seq::<I>::empty(), resume: None, branch: None,
    }),
{
    reveal(sibling_writes);
}

/// Close one sibling step after the mode has supplied its actual write. The
/// mode's numerical expressions need no unfolding to establish the roster.
proof fn consume_sibling<I>(
    initial: SiblingInputs<I>, before: SiblingInputs<I>, after: SiblingInputs<I>,
    id: I, next: Option<I>, prefix: Seq<I>, emitted: Seq<I>, cutoff: nat, partial: bool,
)
    requires before.links.finite(), before.links.covers(id), next == before.links.next(id),
        initial.links == before.links, after.links == before.links, after.hidden == before.hidden,
        marks_from(initial, before, before.links.rank(id)),
        marks_from(before, after, before.links.rank(id) + 1),
        before.links.rank(id) < cutoff,
        next.is_some() ==> cutoff == before.links.rank(next.unwrap()),
        emitted == prefix + sibling_write(before, id, partial),
    ensures ({
        let plan = sibling_writes(before, Some(id), partial);
        let child = sibling_child(before, id, partial);
        if child.is_some() {
            &&& plan.branch == child && plan.resume == next
            &&& emitted == prefix + plan.writes
            &&& marks_from(initial, after, before.links.rank(id) + 1)
        } else {
            let tail = sibling_writes(after, next, partial);
            &&& plan.branch == tail.branch && plan.resume == tail.resume
            &&& emitted + tail.writes == prefix + plan.writes
            &&& marks_from(initial, after, cutoff)
        }
    }),
{
    reveal(sibling_writes);
    let rank = before.links.rank(id) + 1;
    if sibling_child(before, id, partial).is_some() {
        marks_from_both(initial, before, after, before.links.rank(id), rank, rank);
    } else {
        marks_from_both(initial, before, after, before.links.rank(id), rank, cutoff);
        later_marks(before, after, rank, cutoff);
        packets_keep_unvisited_marks(before, after, next, partial);
        let plan = sibling_writes(before, Some(id), partial);
        let tail = sibling_writes(after, next, partial);
        assert(emitted + tail.writes =~= prefix + plan.writes);
    }
}

fn saved_sibling<I, T: NodeTarget<I>>(tree: &T) -> (out: Ghost<(SiblingInputs<I>, Seq<I>)>)
    ensures out@ == (sibling_inputs(tree), tree.written()),
    no_unwind
{ Ghost((sibling_inputs(tree), tree.written())) }

fn saved_next<I: Copy>(next: &Option<I>) -> (out: Ghost<Option<I>>)
    ensures out@ == *next,
    no_unwind
{ Ghost(*next) }

fn projected_leaf_prefix<I: Copy, T: StackTarget<I>>(
    tree: &T, previous: Ghost<(SiblingInputs<I>, Seq<I>)>, first: Ghost<Option<I>>, next: &Option<I>,
) -> (rows: Ghost<Seq<I>>)
    requires exists|count: nat| {
        let prefix = #[trigger] leaf_prefix(previous@.0.links, first@, count);
        &&& prefix.1 == *next
        &&& tree.written() == previous@.1 + prefix.0
        &&& leaf_path(previous@.0.links, previous@.0.hidden, first@, prefix.0, *next)
    },
    ensures tree.written() == previous@.1 + rows@,
        leaf_path(previous@.0.links, previous@.0.hidden, first@, rows@, *next),
    no_unwind
{
    let ghost count = choose|count: nat| {
        let prefix = #[trigger] leaf_prefix(previous@.0.links, first@, count);
        &&& prefix.1 == *next
        &&& tree.written() == previous@.1 + prefix.0
        &&& leaf_path(previous@.0.links, previous@.0.hidden, first@, prefix.0, *next)
    };
    Ghost(leaf_prefix(previous@.0.links, first@, count).0)
}

fn empty_staged_writes<I>() -> (out: Ghost<Seq<I>>)
    ensures out@ == Seq::<I>::empty(),
    no_unwind
{ Ghost(Seq::empty()) }

spec fn staged_writes<I: Copy>(batch: Option<batch::Buffer<I, [Lu; 4]>>) -> Seq<I> {
    match batch {
        Some(buffer) => buffer.ids@.take(buffer.pending.len as int),
        None => Seq::empty(),
    }
}

fn saved_staged_writes<I: Copy>(batch: &Option<batch::Buffer<I, [Lu; 4]>>) -> (out: Ghost<Seq<I>>)
    ensures out@ == staged_writes(*batch),
    no_unwind
{ Ghost(staged_writes(*batch)) }

fn saved_branch_keys<I>(branch: &Option<Branch<I>>) -> (out: Ghost<Option<(I, I, bool)>>)
    ensures out@ == branch_keys(*branch),
    no_unwind
{ Ghost(branch_keys(*branch)) }

pub(crate) open spec fn packed_ids<I>(rows: Seq<PreparedStackLeaf<I>>, start: int, end: int) -> Seq<I> {
    Seq::new((end - start) as nat, |i: int| rows[start + i].id)
}

pub(crate) proof fn packed_ids_push<I>(rows: Seq<PreparedStackLeaf<I>>, start: int, index: int)
    requires 0 <= start <= index < rows.len(),
    ensures packed_ids(rows, start, index + 1) == packed_ids(rows, start, index).push(rows[index].id),
{
    assert(packed_ids(rows, start, index + 1) =~= packed_ids(rows, start, index).push(rows[index].id));
}

spec fn wrote_group<I>(before: Seq<I>, after: Seq<I>, first: I) -> bool {
    &&& after.len() > before.len()
    &&& after.take(before.len() as int) == before
    &&& after[before.len() as int] == first
}

#[verifier::opaque]
spec fn pending_cost<I, M>(links: node::PlacementLinks<I>, stack: Seq<Siblings<I, M>>) -> nat
    decreases stack.len(),
{
    if stack.len() == 0 { 0 }
    else { pending_cost(links, stack.drop_last()) + links.cost(stack.last().next) }
}

proof fn empty_pending_scope<I, M>(links: node::PlacementLinks<I>, cursor: Siblings<I, M>, pending: Seq<Siblings<I, M>>)
    requires pending.len() == 0, cursor.next.is_some(),
    ensures pending_scopes(links, pending), scope_before_pending(links, cursor, pending),
{
    reveal(pending_scopes);
    reveal(scope_before_pending);
}

proof fn pending_scope_step<I, M>(
    links: node::PlacementLinks<I>, previous: Siblings<I, M>, resume: Siblings<I, M>,
    child: Option<Siblings<I, M>>, upcoming: Siblings<I, M>,
    prior: Seq<Siblings<I, M>>, pending: Seq<Siblings<I, M>>,
)
    requires pending_scopes(links, prior), scope_before_pending(links, previous, prior),
        if let Some(inside) = child {
            &&& inside == upcoming && inside.next.is_some()
            &&& links.limit(inside.next.unwrap()) <= links.limit(previous.next.unwrap())
            &&& if let Some(next) = resume.next {
                &&& pending == prior.push(resume)
                &&& links.limit(inside.next.unwrap()) <= links.rank(next)
                &&& links.limit(next) == links.limit(previous.next.unwrap())
            } else { pending == prior }
        } else {
            &&& prior.len() > 0 && upcoming == prior.last()
            &&& pending == prior.drop_last()
        },
    ensures pending_scopes(links, pending), scope_before_pending(links, upcoming, pending),
        child.is_none() ==> links.limit(previous.next.unwrap()) <= links.rank(upcoming.next.unwrap()),
{
    reveal(pending_scopes);
    reveal(scope_before_pending);
    if child.is_none() {
        assert(upcoming == prior[prior.len() - 1]);
    }
    assert forall |i: int| 0 <= i < pending.len() implies {
        let item = #[trigger] pending[i];
        &&& item.next.is_some()
        &&& links.limit(upcoming.next.unwrap()) <= links.rank(item.next.unwrap())
    } by {
        if i < prior.len() {
            assert(pending[i] == prior[i]);
            if child.is_none() {
                assert(i < prior.len() - 1);
            }
        } else {
            assert(pending[i] == resume);
        }
    };
    assert forall |i: int, j: int| 0 <= i < j < pending.len() implies {
        let earlier = #[trigger] pending[j];
        let later = #[trigger] pending[i];
        links.limit(earlier.next.unwrap()) <= links.rank(later.next.unwrap())
    } by {
        assert(pending[i] == prior[i]);
        if j < prior.len() {
            assert(pending[j] == prior[j]);
        } else {
            assert(pending[j] == resume);
        }
    };
}

proof fn pending_cost_step<I, M>(
    links: node::PlacementLinks<I>, previous: Siblings<I, M>, resume: Siblings<I, M>,
    child: Option<Siblings<I, M>>, upcoming: Siblings<I, M>,
    prior: Seq<Siblings<I, M>>, pending: Seq<Siblings<I, M>>,
)
    requires links.cost(previous.next) > 0,
        forall |i: int| 0 <= i < prior.len() ==> links.cost((#[trigger] prior[i]).next) > 0,
        if let Some(inside) = child {
            &&& upcoming == inside && links.cost(inside.next) > 0
            &&& links.cost(inside.next) + links.cost(resume.next) < links.cost(previous.next)
            &&& if resume.next.is_some() {
                &&& links.cost(resume.next) > 0
                &&& pending == prior.push(resume)
            } else { pending == prior }
        } else {
            &&& prior.len() > 0 && upcoming == prior.last()
            &&& pending == prior.drop_last()
        },
    ensures links.cost(upcoming.next) > 0,
        forall |i: int| 0 <= i < pending.len() ==> links.cost((#[trigger] pending[i]).next) > 0,
        links.cost(upcoming.next) + pending_cost(links, pending)
            < links.cost(previous.next) + pending_cost(links, prior),
{
    reveal(pending_cost);
    if child.is_some() {
        if resume.next.is_some() {
            assert(pending.drop_last() =~= prior);
            assert(pending.last() == resume);
            assert forall |i: int| 0 <= i < pending.len()
                implies links.cost((#[trigger] pending[i]).next) > 0 by {
                if i < prior.len() { assert(pending[i] == prior[i]); }
                else { assert(pending[i] == resume); }
            }
        }
    } else {
        assert(prior.last() == prior[prior.len() - 1]);
        assert forall |i: int| 0 <= i < pending.len()
            implies links.cost((#[trigger] pending[i]).next) > 0 by {
            assert(pending[i] == prior[i]);
        }
    }
}

spec fn admitted_for_walk<I, M>(links: node::PlacementLinks<I>, hidden: spec_fn(I) -> bool,
    cursor: Siblings<I, M>, forced: bool, plain: bool) -> bool
{
    &&& cursor_admitted(links, hidden, cursor)
    &&& forced ==> !cursor.partial
    &&& plain ==> ordinary_siblings(cursor, cursor.partial)
}

#[verifier::opaque]
spec fn pending_admitted<I, M>(links: node::PlacementLinks<I>, hidden: spec_fn(I) -> bool,
    pending: Seq<Siblings<I, M>>, forced: bool, plain: bool) -> bool
{
    forall |i: int| 0 <= i < pending.len() ==>
        admitted_for_walk(links, hidden, #[trigger] pending[i], forced, plain)
}

proof fn empty_pending_admitted<I, M>(links: node::PlacementLinks<I>, hidden: spec_fn(I) -> bool,
    pending: Seq<Siblings<I, M>>, forced: bool, plain: bool)
    requires pending.len() == 0,
    ensures pending_admitted(links, hidden, pending, forced, plain),
{
    reveal(pending_admitted);
}

proof fn pending_admission_step<I, M>(links: node::PlacementLinks<I>, hidden: spec_fn(I) -> bool,
    resume: Siblings<I, M>, child: Option<Siblings<I, M>>, upcoming: Siblings<I, M>,
    prior: Seq<Siblings<I, M>>, pending: Seq<Siblings<I, M>>, forced: bool, plain: bool)
    requires pending_admitted(links, hidden, prior, forced, plain),
        admitted_for_walk(links, hidden, resume, forced, plain),
        if let Some(inside) = child {
            &&& upcoming == inside
            &&& admitted_for_walk(links, hidden, inside, forced, plain)
            &&& pending == (if resume.next.is_some() { prior.push(resume) } else { prior })
        } else {
            &&& prior.len() > 0
            &&& upcoming == prior.last()
            &&& pending == prior.drop_last()
        },
    ensures admitted_for_walk(links, hidden, upcoming, forced, plain),
        pending_admitted(links, hidden, pending, forced, plain),
{
    reveal(pending_admitted);
    if child.is_some() {
        if resume.next.is_some() {
            assert forall |i: int| 0 <= i < pending.len()
                implies admitted_for_walk(links, hidden, #[trigger] pending[i], forced, plain) by {
                if i < prior.len() { assert(pending[i] == prior[i]); }
                else { assert(pending[i] == resume); }
            }
        }
    } else {
        assert(upcoming == prior[prior.len() - 1]);
        assert forall |i: int| 0 <= i < pending.len()
            implies admitted_for_walk(links, hidden, #[trigger] pending[i], forced, plain) by {
            assert(pending[i] == prior[i]);
        }
    }
}

fn saved<I: Copy, T: ParentTarget<I>, const N: usize, M>(
    tree: &T, stack: &WorkStack<Siblings<I, M>, N>, cursor: &Siblings<I, M>,
) -> (out: Ghost<(Seq<Siblings<I, M>>, nat, Siblings<I, M>)>)
    ensures out@ == (stack.items(), tree.links().cost(cursor.next), *cursor),
    no_unwind
{ Ghost((stack.items(), tree.links().cost(cursor.next), *cursor)) }
}

// Consume one link before its rectangle callback and stop at the next descent.
macro_rules! positioned_siblings {
    ($tree:ident, $next:ident, $id:ident, $partial:ident; $item:block) => {
        positioned_siblings!($tree, $next, $id, $partial; [true] {} $item {})
    };
    ($tree:ident, $next:ident, $id:ident, $partial:ident;
        [$covered:expr $(, $bounds:expr)*] { $($before:tt)* } $item:block $finish:block
    ) => {
        positioned_siblings!($tree, $next, $id, $partial;
            [$covered $(, $bounds)*] [Seq::<I>::empty(), empty_staged_writes::<I>()] { $($before)* } $item $finish)
    };
    ($tree:ident, $next:ident, $id:ident, $partial:ident;
        [$covered:expr $(, $bounds:expr)*] [$staged:expr, $saved:expr] { $($before:tt)* } $item:block $finish:block
    ) => {{
        #[cfg(verus_keep_ghost)]
        proof! {
            let inputs = sibling_inputs($tree);
            let rank = cursor_rank(inputs.links, *old($next), *$next);
            preserved_marks(sibling_inputs(old($tree)), inputs, rank);
            assert($staged =~= Seq::<I>::empty());
            empty_writes_before(inputs.links, rank);
        }
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant $tree.links() == old($tree).links(), $tree.links().finite(),
                $tree.hidden() == old($tree).hidden(), $tree.plain() == old($tree).plain(),
                consistent_cursor($tree.links(), *$next), $tree.links().cost(*$next) <= $tree.links().cost(*old($next)),
                match *$next {
                    Some(id) => old($next).is_some() && $tree.links().limit(id)
                        == $tree.links().limit(old($next).unwrap()),
                    None => true,
                },
                $($bounds,)*
                (!($covered) || {
                    let expected = sibling_writes(sibling_inputs(old($tree)), *old($next), $partial);
                    let suffix = sibling_writes(sibling_inputs($tree), *$next, $partial);
                    let rank = cursor_rank($tree.links(), *old($next), *$next);
                    $tree.written() + ($staged) + suffix.writes == old($tree).written() + expected.writes
                        && suffix.resume == expected.resume && suffix.branch == expected.branch
                        && marks_from(sibling_inputs(old($tree)), sibling_inputs($tree), rank)
                        && writes_before($tree.links(), $staged, rank)
                }),
            decreases $tree.links().cost(*$next),
        ))]
        loop {
            let Some($id) = *$next else {
                #[cfg(verus_keep_ghost)]
                let before = saved_sibling($tree);
                #[cfg(verus_keep_ghost)]
                let staged_before = $saved;
                let _ = $finish;
                #[cfg(verus_keep_ghost)]
                proof! {
                    if $covered {
                        let rank = cursor_rank($tree.links(), *old($next), None);
                        empty_sibling_plan(before@.0, $partial);
                        staged_marks(before@.0, sibling_inputs($tree), staged_before@, None, rank);
                        marks_from_both(sibling_inputs(old($tree)), before@.0, sibling_inputs($tree), rank, rank, rank);
                        assert(marks_after_siblings(old($tree), $tree, *old($next), None));
                    }
                }
                return None;
            };
            #[cfg(verus_keep_ghost)]
            let before = saved_sibling($tree);
            #[cfg(verus_keep_ghost)]
            let staged_before = $saved;
            #[cfg(verus_keep_ghost)]
            proof! { assert($tree.links().covers($id)); }
            $($before)*
            *$next = $tree.next_sibling($id);
            let branch = $item;
            #[cfg(verus_keep_ghost)]
            proof! {
                if $covered {
                    let (inputs, written) = before@;
                    let slice = sibling_write(inputs, $id, $partial);
                    let child = sibling_child(inputs, $id, $partial);
                    assert(branch_keys(branch) == child);
                    assert($tree.written() + ($staged) =~= written + staged_before@ + slice);
                    let rank = inputs.links.rank($id) + 1;
                    let following = cursor_rank(inputs.links, *old($next), *$next);
                    assert(rank <= following);
                    let after = sibling_inputs($tree);
                    let staged = $staged;
                    extend_staged(inputs.links, staged_before@, $id, staged, rank);
                    staged_marks(inputs, after, staged_before@, Some($id), rank);
                    later_writes(inputs.links, staged, rank, following);
                    consume_sibling(sibling_inputs(old($tree)), inputs, after, $id, *$next,
                        written + staged_before@, $tree.written() + staged, following, $partial);
                    if child.is_some() {
                        assert(($staged).len() == 0);
                        assert(marks_after_siblings(old($tree), $tree, *old($next), branch));
                    }
                }
            }
            if let Some(branch) = branch { return Some(branch); }
        }
    }};
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(branch =>
    ensures final(tree).links() == old(tree).links(),
        final(tree).hidden() == old(tree).hidden(),
            final(tree).plain() == old(tree).plain(),
        forall|other: I| other != id ==> #[trigger] final(tree).mark(other) == old(tree).mark(other),
        final(tree).rounding() == old(tree).rounding(),
        final(tree).rectangles() == node::resulting_rectangles(old(tree), id, rect, origin, PARTIAL),
        final(tree).written() == (if node::writes(old(tree).mark(id), PARTIAL) {
            old(tree).written().push(id)
        } else { old(tree).written() }),
        match branch {
            Some(b) => node::visits(old(tree).mark(id), PARTIAL) && b.parent == id
                && Some(b.first) == old(tree).links().first(id) && b.rect == node::shifted(old(tree), id, rect)
                && b.origin == node::snapped_origin(node::shifted(old(tree), id, (old(tree).rounding())(rect)))
                && b.partial == (PARTIAL && !node::writes(old(tree).mark(id), PARTIAL)),
            None => !node::visits(old(tree).mark(id), PARTIAL) || old(tree).links().first(id).is_none(),
        },
    no_unwind
))]
pub(crate) fn emit<I: Copy, T: SiblingTarget<I>, const PARTIAL: bool>(tree: &mut T, id: I, rect: Edges, origin: [Lu; 2]) -> Option<Branch<I>> {
    // Its children are placed in its frame as moved by its offset.
    let moved = node::shift(tree, id, rect);
    let Some((first, origin, partial)) = node::publish::<_, _, PARTIAL>(tree, id, rect, origin) else { return None };
    Some(Branch { parent: id, first, rect: moved, origin, partial })
}

#[cfg(verus_keep_ghost)]
verus! {
pub(crate) open spec fn free_axis<F: crate::prepare_frame::FrameFloat>(
    edges: [Lu; 2], padding: [Lu; 2], placement: (Pos, Anchor, WindowOverflow),
    flipped: bool, size: Lu, window: Lu, margin: [Margin; 2], margins_move: bool,
) -> [Lu; 2] {
    let (position, anchor, overflow) = placement;
    let inner = geometry::padded_range::<F>(edges, padding);
    let placed = geometry::positioned::<F>(inner, position, anchor, flipped, size);
    let rect = if !margins_move || margin[0].is_zero() && margin[1].is_zero() { placed } else {
        geometry::shifted::<F>(placed, geometry::margin_shift::<F>([F::margin_value(margin[0]), F::margin_value(margin[1])],
            geometry::margin_fraction(position, anchor), flipped), flipped)
    };
    if overflow is Ignore { rect } else { geometry::fit_window::<F>(window, overflow, flipped, anchor, rect) }
}

/// The raw edges use the two physical sizes and the exact padded parent frame.
pub(crate) open spec fn free_rect_value<F: crate::prepare_frame::FrameFloat>(
    style: FreeStyle, frame: Frame, size: [Lu; 2], window: [Lu; 2],
) -> Edges {
    let [edges_x, edges_y] = frame.edges;
    let [pad_x, pad_y] = frame.padding;
    let [flip_x, flip_y] = frame.flipped;
    let [pos_x, pos_y] = style.pos;
    let [anchor_x, anchor_y] = style.anchor;
    let [overflow_x, overflow_y] = style.overflow;
    let [width, height] = size;
    let [window_x, window_y] = window;
    let [margin_x, margin_y] = style.margin;
    [free_axis::<F>(edges_x, pad_x, (pos_x, anchor_x, overflow_x), flip_x, width, window_x, margin_x, style.margins_move),
        free_axis::<F>(edges_y, pad_y, (pos_y, anchor_y, overflow_y), flip_y, height, window_y, margin_y, style.margins_move)]
}

pub(crate) open spec fn free_node_rect<I, T: SiblingTarget<I>>(tree: &T, id: I, frame: Frame) -> Edges {
    free_rect_value::<T::PublicationFloat>(
        crate::placement_adapter::free_style_from((tree.free_declarations())(id)),
        frame, tree.solved_size(id), tree.placement_window(),
    )
}

/// Recomputing a selected Free node uses the same rectangle words as the
/// full pass when its stored size, frame, and current inputs agree.
pub(crate) proof fn same_written_free_node<I, T: SiblingTarget<I>>(
    retained: &T, fresh: &T, id: I, frame: Frame,
)
    requires retained.solved_size(id) == fresh.solved_size(id),
        crate::placement_adapter::free_style_from((retained.free_declarations())(id))
            == crate::placement_adapter::free_style_from((fresh.free_declarations())(id)),
        retained.placement_window() == fresh.placement_window(), retained.rounding() == fresh.rounding(),
        retained.relative_offset(id) == fresh.relative_offset(id),
        node::writes(retained.mark(id), true),
    ensures node::resulting_rectangles(retained, id, free_node_rect(retained, id, frame), frame.origin, true)[id]
        == node::resulting_rectangles(fresh, id, free_node_rect(fresh, id, frame), frame.origin, false)[id],
{
    assert(node::writes(fresh.mark(id), false));
}
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    ensures out == free_rect_value::<T::PublicationFloat>(
        crate::placement_adapter::free_style_from((old(tree).free_declarations())(id)),
        *frame, size, old(tree).placement_window()),
        final(tree).placement_window() == old(tree).placement_window(),
        final(tree).free_declarations() == old(tree).free_declarations(),
        final(tree).links() == old(tree).links(), final(tree).written() == old(tree).written(),
        final(tree).hidden() == old(tree).hidden(),
            final(tree).plain() == old(tree).plain(),
        final(tree).rectangles() == old(tree).rectangles(), final(tree).rounding() == old(tree).rounding(),
        forall|id: I| #[trigger] final(tree).mark(id) == old(tree).mark(id),
        forall|id: I| #[trigger] final(tree).relative_offset(id) == old(tree).relative_offset(id),
    no_unwind
))]
pub(crate) fn free_rect<I: Copy, T: SiblingTarget<I>>(tree: &mut T, id: I, frame: &Frame, size: [Lu; 2]) -> Edges {
    let [width, height] = size;
    let FreeStyle { pos: [x, y], anchor: [ax, ay], overflow: [ox, oy], margin: [margin_x, margin_y], margins_move } = tree.free_style(id);
    let still_x = !margins_move || margin_x[0].is_zero() && margin_x[1].is_zero();
    let still_y = !margins_move || margin_y[0].is_zero() && margin_y[1].is_zero();
    let [edges_x, edges_y] = frame.edges;
    let [padding_x, padding_y] = frame.padding;
    let [[left, right], [top, bottom]] = [
        geometry::inner_range::<T::PublicationFloat>(edges_x, padding_x),
        geometry::inner_range::<T::PublicationFloat>(edges_y, padding_y),
    ];
    if still_x && still_y && matches!((x, y, ox, oy), (Pos::Center, Pos::Center, WindowOverflow::Ignore, WindowOverflow::Ignore)) {
        return [geometry::centered_range::<T::PublicationFloat>(left, right, width), geometry::centered_range::<T::PublicationFloat>(top, bottom, height)];
    }
    let [flip_x, flip_y] = frame.flipped;
    let mut horizontal = geometry::resolve_position::<T::PublicationFloat>([left, right], x, ax, flip_x, width);
    let mut vertical = geometry::resolve_position::<T::PublicationFloat>([top, bottom], y, ay, flip_y, height);
    if !still_x {
        let margin = [<T::PublicationFloat as crate::prepare_frame::FrameFloat>::margin(margin_x[0]), <T::PublicationFloat as crate::prepare_frame::FrameFloat>::margin(margin_x[1])];
        horizontal = geometry::shift_by_margins::<T::PublicationFloat>(horizontal, margin, geometry::margin_fraction(x, ax), flip_x);
    }
    if !still_y {
        let margin = [<T::PublicationFloat as crate::prepare_frame::FrameFloat>::margin(margin_y[0]), <T::PublicationFloat as crate::prepare_frame::FrameFloat>::margin(margin_y[1])];
        vertical = geometry::shift_by_margins::<T::PublicationFloat>(vertical, margin, geometry::margin_fraction(y, ay), flip_y);
    }
    if !matches!(ox, WindowOverflow::Ignore) {
        horizontal = geometry::window_overflow::<T::PublicationFloat>(tree.window_size(true), ox, flip_x, ax, horizontal);
    }
    if !matches!(oy, WindowOverflow::Ignore) {
        vertical = geometry::window_overflow::<T::PublicationFloat>(tree.window_size(false), oy, flip_y, ay, vertical);
    }
    [horizontal, vertical]
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(branch =>
    ensures final(tree).links() == old(tree).links(),
        final(tree).hidden() == old(tree).hidden(), final(tree).plain() == old(tree).plain(),
        final(tree).rounding() == old(tree).rounding(),
        forall|other: I| other != id ==> #[trigger] final(tree).mark(other) == old(tree).mark(other),
        final(tree).rectangles() == node::resulting_rectangles(old(tree), id, free_node_rect(old(tree), id, *frame), frame.origin, PARTIAL),
        final(tree).written() == (if node::writes(old(tree).mark(id), PARTIAL) {
            old(tree).written().push(id)
        } else { old(tree).written() }),
        match branch {
            Some(b) => node::visits(old(tree).mark(id), PARTIAL) && b.parent == id
                && Some(b.first) == old(tree).links().first(id) && b.rect == node::shifted(old(tree), id, free_node_rect(old(tree), id, *frame))
                && b.origin == node::snapped_origin(node::shifted(old(tree), id, (old(tree).rounding())(free_node_rect(old(tree), id, *frame))))
                && b.partial == (PARTIAL && !node::writes(old(tree).mark(id), PARTIAL)),
            None => !node::visits(old(tree).mark(id), PARTIAL) || old(tree).links().first(id).is_none(),
        },
    no_unwind
))]
fn emit_free_node<I: Copy, T: SiblingTarget<I>, const PARTIAL: bool>(tree: &mut T, id: I, frame: &Frame) -> Option<Branch<I>> {
    let size = tree.size(id);
    let rect = free_rect(tree, id, frame, size);
    emit::<_, _, PARTIAL>(tree, id, rect, frame.origin)
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(branch =>
    requires old(tree).links().finite(), consistent_cursor(old(tree).links(), *old(next)),
    ensures final(tree).links() == old(tree).links(), final(tree).hidden() == old(tree).hidden(),
        final(tree).plain() == old(tree).plain(),
        sibling_progress(old(tree).links(), *old(next), *final(next), branch),
        executed_sibling_plan(old(tree), final(tree), *old(next), *final(next), branch, PARTIAL),
    no_unwind
))]
pub(crate) fn free<I: Copy, T: SiblingTarget<I>, const PARTIAL: bool>(
    tree: &mut T, next: &mut Option<I>, frame: &Frame,
) -> Option<Branch<I>> {
    positioned_siblings!(tree, next, id, PARTIAL; {
        if tree.disabled(id) || node::skip_clean::<_, _, PARTIAL>(tree, id) {
            None
        } else {
            emit_free_node::<_, _, PARTIAL>(tree, id, frame)
        }
    })
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(axes =>
    ensures axes.0 < 2, axes.1 < 2, axes.0 != axes.1, axes == if x { (0, 1) } else { (1, 0) },
    no_unwind
))]
fn axes(x: bool) -> (usize, usize) {
    if x { (0, 1) } else { (1, 0) }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires axis < 2, no_unwind
))]
fn aligned_axis<M: StackMath>(frame: &Frame, axis: usize, size: Lu, pos: Pos, anchor: Anchor, [start, end]: [Lu; 2], safe: bool) -> [Lu; 2] {
    let [left, right] = geometry::inner_range::<M>(frame.edges[axis], frame.padding[axis]);
    let range = [M::with_margin(left, start), M::with_margin(right, M::negate(end))];
    // Safe: larger than its space, it starts at the space's start.
    if safe && size.0 > range[1].sub(range[0]).0 {
        return geometry::resolve_position::<M>(range, Pos::Start, Anchor::Start, frame.flipped[axis], size);
    }
    geometry::resolve_position::<M>(range, pos, anchor, frame.flipped[axis], size)
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
pub(crate) fn stack_item<M: StackMath>(frame: &Frame, style: StackStyle, size: [Lu; 2], x: bool, position: &mut Lu, gap: Lu) -> Edges {
    let (main, cross) = axes(x);
    let other = aligned_axis::<M>(frame, cross, size[cross], style.pos[cross], style.anchor[cross], style.margin[cross], style.safe[cross]);
    let range = geometry::inner_range::<M>(frame.edges[main], frame.padding[main]);
    let along = M::place(position, frame.flipped[main], range, size[main], style.margin[main], gap);
    if x { [along, other] } else { [other, along] }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(edges =>
    ensures (edges, *final(position)) == forward_step::<M>(*old(position), cross_start, margin, x, size, gap),
    no_unwind
))]
fn stack_start_with_margin<M: StackMath>(
    cross_start: Lu, margin: Edges, size: [Lu; 2], x: bool, position: &mut Lu, gap: Lu,
) -> Edges {
    let (main, cross) = axes(x);
    // Forward Start alignment uses only the padded leading edge and margin.
    let cross_start = M::with_margin(cross_start, margin[cross][0]);
    let other = [cross_start, M::add(cross_start, size[cross])];
    let along = M::place(position, false, [Lu::ZERO, Lu::ZERO], size[main], margin[main], gap);
    if x { [along, other] } else { [other, along] }
}

#[cfg(test)]
#[test]
fn forward_start_with_margin_matches_stack_edges_and_cursor() {
    use crate::placement_geometry::RustFloat;

    let frame = Frame {
        edges: [[Lu::ZERO, Lu::px(114)], [Lu::ZERO, Lu::px(212)]], origin: [Lu::ZERO, Lu::ZERO],
        padding: [[Lu::ZERO, Lu::from_px(0.25)], [Lu::ZERO, Lu::HALF]], flipped: [false, false],
    };
    let margin = [[Lu::from_px(0.125), Lu::from_px(0.125)], [Lu::ZERO, Lu::from_px(-0.25)]];
    for x in [false, true] {
        let (_, cross) = axes(x);
        let [cross_start, _] = geometry::inner_range::<RustFloat>(frame.edges[cross], frame.padding[cross]);
        let style = StackStyle {
            disabled: false, free: false, pos: [Pos::Start, Pos::Start], anchor: [Anchor::End; 2],
            margin, zero_margins: false, safe: [false; 2],
        };
        let size = [Lu::ZERO, Lu::from_px(1.0 / 3.0)];
        let gap = Lu::from_px(1.0 / 7.0);
        let mut normal_cursor = Lu::ZERO;
        let mut fast_cursor = normal_cursor;
        let normal = stack_item::<RustFloat>(&frame, style, size, x, &mut normal_cursor, gap);
        let fast = stack_start_with_margin::<RustFloat>(cross_start, margin, size, x, &mut fast_cursor, gap);
        assert_eq!(fast.map(|axis| axis.map(Lu::to_bits)), normal.map(|axis| axis.map(Lu::to_bits)));
        assert_eq!(fast_cursor.to_bits(), normal_cursor.to_bits());
    }
}

#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires old(buffer).pending.len < batch::CAPACITY, clean_tail(old(buffer).pending),
    ensures final(tree).links() == old(tree).links(), final(tree).hidden() == old(tree).hidden(),
        final(tree).plain() == old(tree).plain(),
        final(buffer).pending.len == 0, clean_tail(final(buffer).pending),
        final(tree).written() == old(tree).written() + old(buffer).ids@.take(old(buffer).pending.len as int),
        forall|other: I| !old(buffer).ids@.take(old(buffer).pending.len as int).contains(other)
            ==> #[trigger] final(tree).mark(other) == old(tree).mark(other),
    no_unwind
))]
fn flush<I: Copy, T: StackTarget<I>>(tree: &mut T, buffer: &mut batch::Buffer<I, [Lu; 4]>, origin: [Lu; 2]) {
    let run = buffer.drain();
    if !run.is_empty() { run.publish(&buffer.ids, &mut buffer.edges, tree, origin); }
}

#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires old(buffer).pending.len < batch::CAPACITY, clean_tail(old(buffer).pending),
    ensures final(tree).links() == old(tree).links(), final(tree).hidden() == old(tree).hidden(),
        final(tree).plain() == old(tree).plain(),
        final(buffer).pending.len < batch::CAPACITY, clean_tail(final(buffer).pending),
        final(tree).written() + final(buffer).ids@.take(final(buffer).pending.len as int)
            == (old(tree).written() + old(buffer).ids@.take(old(buffer).pending.len as int)).push(id),
        final(buffer).pending.len == 0 || final(buffer).ids@.take(final(buffer).pending.len as int)
            == old(buffer).ids@.take(old(buffer).pending.len as int).push(id),
        forall|other: I| other != id && !old(buffer).ids@.take(old(buffer).pending.len as int).contains(other)
            ==> #[trigger] final(tree).mark(other) == old(tree).mark(other),
    no_unwind
))]
fn batch_leaf<I: Copy, T: StackTarget<I>>(
    tree: &mut T, buffer: &mut batch::Buffer<I, [Lu; 4]>, id: I,
    [[left, right], [top, bottom]]: Edges, dirty: bool, origin: [Lu; 2],
) {
    if let Some(run) = buffer.push(id, [left, right, top, bottom], dirty) {
        run.publish(&buffer.ids, &mut buffer.edges, tree, origin);
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        let prior = old(buffer).ids@.take(old(buffer).pending.len as int);
        assert(old(tree).written() + prior.push(id) =~= (old(tree).written() + prior).push(id));
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(branch =>
    requires old(tree).links().finite(), consistent_cursor(old(tree).links(), *old(next)), !BATCH || !PARTIAL,
    ensures final(tree).links() == old(tree).links(), final(tree).hidden() == old(tree).hidden(),
        final(tree).plain() == old(tree).plain(),
        sibling_progress(old(tree).links(), *old(next), *final(next), branch),
        executed_sibling_plan(old(tree), final(tree), *old(next), *final(next), branch, PARTIAL),
    no_unwind
))]
pub(crate) fn stack<I: Copy, T: StackTarget<I>, M: StackMath, const PARTIAL: bool, const BATCH: bool>(
    tree: &mut T, next: &mut Option<I>, frame: &Frame, x: bool, position: &mut Lu, gap: Lu, contour: bool,
    items: Option<[Lu; 2]>, auto_share: &mut Option<Lu>,
) -> Option<Branch<I>> {
    // Contour spacing: the previous in-flow child's shape and box, and the
    // furthest end of the ones before it.
    let mut previous: Option<(crate::geometry::Outline, Edges)> = None;
    let mut earlier: Option<Lu> = None;
    let [flip_x, flip_y] = frame.flipped;
    let forward = !flip_x && !flip_y;
    let Some(first) = *next else {
        #[cfg(verus_keep_ghost)]
        proof! {
            reveal(sibling_writes);
            preserved_marks(sibling_inputs(old(tree)), sibling_inputs(tree), 0);
        }
        return None;
    };
    let mut batch = if BATCH && tree.snapping() { Some(batch::empty_buffer(first, [Lu::ZERO, Lu::ZERO, Lu::ZERO, Lu::ZERO])) } else { None };
    positioned_siblings!(tree, next, id, PARTIAL;
        [true, batch.is_none() || (BATCH && !PARTIAL),
            batch.is_none() || batch.unwrap().pending.len < batch::CAPACITY && clean_tail(batch.unwrap().pending)]
        [staged_writes(batch), saved_staged_writes(&batch)] {
        let child = tree.stack_data(id);
        let style = Some(tree.stack_params(id));
        #[cfg(verus_keep_ghost)]
        proof! {
            assert((tree.hidden())(id) == match style { Some(params) => params.node.disabled, None => false });
            assert(batch.is_some() ==> !PARTIAL);
        }
    } {
        if matches!(style, Some(params) if params.node.disabled) {
            None
        } else {
            let size = child.stack_size();
            #[cfg(verus_keep_ghost)]
            let original = saved_sibling(tree);
            #[cfg(verus_keep_ghost)]
            let staged = saved_staged_writes(&batch);
            let rect = match style {
                Some(style) if style.item.free_placement => {
                    let static_position = style.item.static_position;
                    if let Some(buffer) = &mut batch { flush(tree, buffer, frame.origin); }
                    let rect = free_rect(tree, id, frame, size);
                    // At its static position: moved along the stack by how
                    // far its cursor has come (the frame's way if flipped).
                    let along: usize = if x { 0 } else { 1 };
                    Some(if static_position {
                        let [start, _] = geometry::inner_range::<M>(frame.edges[along], frame.padding[along]);
                        let moved = M::subtract(*position, start);
                        let moved = if frame.flipped[along] { M::negate(moved) } else { moved };
                        let mut rect = rect;
                        rect[along] = [M::add(rect[along][0], moved), M::add(rect[along][1], moved)];
                        rect
                    } else { rect })
                }
                _ => {
                    // A middle item of a sequence that keeps its items off
                    // its corners one by one: its own cross padding.
                    let item_frame = match items {
                        Some(edges) if !tree.edge_item(id) => {
                            let mut padding = frame.padding;
                            if x { padding[1] = edges; } else { padding[0] = edges; }
                            Frame { padding, ..*frame }
                        }
                        _ => *frame,
                    };
                    let frame = &item_frame;
                    let across: usize = if x { 1 } else { 0 };
                    let [cross_start, _] = geometry::inner_range::<M>(frame.edges[across], frame.padding[across]);
                    let rect = match style {
                        Some(style) => {
                            let mut align = T::stack_align(style);
                            // Automatic margins on the axis take their
                            // share of the space the line leaves.
                            let [auto_start, auto_end] = if x { style.item.auto_margins.x } else { style.item.auto_margins.y };
                            if auto_start || auto_end {
                                let share = match *auto_share {
                                    Some(share) => share,
                                    None => {
                                        let share = auto_space::<_, _, M>(tree, id, frame, x, *position, gap);
                                        *auto_share = Some(share);
                                        share
                                    }
                                };
                                let along: usize = if x { 0 } else { 1 };
                                if auto_start { align.margin[along][0] = M::add(align.margin[along][0], share); }
                                if auto_end { align.margin[along][1] = M::add(align.margin[along][1], share); }
                            }
                            if !forward || !matches!(if x { style.item.position.y } else { style.item.position.x }, Pos::Start) {
                                stack_item::<M>(frame, align, size, x, position, gap)
                            } else if !zero_margins(style) {
                                stack_start_with_margin::<M>(cross_start, align.margin, size, x, position, gap)
                            } else {
                                M::place_start(position, cross_start, x, size, gap)
                            }
                        }
                        None => M::place_start(position, cross_start, x, size, gap),
                    };
                    let rect = if contour {
                        let outline = match style { Some(params) => params.node.outline, None => crate::geometry::Outline::Rect };
                        let rect = match previous {
                            Some((before, before_rect)) => {
                                // Back toward the previous child as far as
                                // their shapes keep the gap.
                                let start = T::contour_start(before, before_rect, outline, rect, x, earlier);
                                let along: usize = if x { 0 } else { 1 };
                                let back = M::negate(M::with_margin(rect[along][0], M::negate(start)));
                                *position = M::with_margin(*position, back);
                                let mut moved = rect;
                                moved[along] = [M::with_margin(rect[along][0], back), M::with_margin(rect[along][1], back)];
                                moved
                            }
                            None => rect,
                        };
                        if let Some((_, before_rect)) = previous { earlier = T::furthest_end(earlier, before_rect, x); }
                        previous = Some((outline, rect));
                        rect
                    } else { rect };
                    if let Some(buffer) = &mut batch {
                        if tree.first_child(id).is_none() {
                            let dirty = child.dirty();
                            batch_leaf(tree, buffer, id, rect, dirty, frame.origin);
                            None
                        } else {
                            flush(tree, buffer, frame.origin);
                            Some(rect)
                        }
                    } else {
                        Some(rect)
                    }
                }
            };
            #[cfg(verus_keep_ghost)]
            proof! {
                let (inputs, written) = original@;
                assert(!(inputs.hidden)(id));
                if rect.is_some() {
                    assert(staged_writes(batch).len() == 0);
                    assert(tree.written() == written + staged@);
                    assert(PARTIAL ==> tree.mark(id) == (inputs.work)(id));
                } else {
                    assert(!PARTIAL);
                    assert(tree.links().first(id).is_none());
                    assert(tree.written() + staged_writes(batch) =~= (written + staged@).push(id));
                    assert(staged_writes(batch).len() == 0 || staged_writes(batch) == staged@.push(id));
                }
                assert forall |other: I| other != id && !staged@.contains(other)
                    implies #[trigger] tree.mark(other) == (inputs.work)(other) by {
                    if let Some(buffer) = batch {
                        assert(buffer.pending.len == 0 || rect.is_none());
                    }
                };
            }
            match rect {
                Some(rect) => emit::<_, _, PARTIAL>(tree, id, rect, frame.origin),
                None => None,
            }
        }
    } {
        if let Some(buffer) = &mut batch { flush(tree, buffer, frame.origin); }
    })
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(zero =>
    ensures zero == no_margins(*params),
    no_unwind
))]
pub(crate) fn zero_margins(params: &LayoutParams) -> bool {
    let [left, right] = params.item.margin.x;
    let [top, bottom] = params.item.margin.y;
    let [[a, b], [c, d]] = [params.item.auto_margins.x, params.item.auto_margins.y];
    left.is_zero() && right.is_zero() && top.is_zero() && bottom.is_zero() && !a && !b && !c && !d
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
fn wrap_bound<I: Copy, T: WrapTarget<I>>(tree: &T, id: I, x: bool, kind: Kind) -> Option<Lu> {
    let Some(declared) = tree.declaration(id, x, kind) else { return None };
    if !declared.is_flex() { Some(tree.wrap_slot(id, x, kind)) } else { None }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
fn wrap_cross<I: Copy, T: WrapTarget<I>, M: StackMath + FloatBounds>(tree: &T, id: I, x: bool) -> Lu {
    let [start, end] = tree.margins(id, x);
    let initial = match tree.declaration(id, x, Kind::Regular) {
        Some(crate::declarations::Size::Fill | crate::declarations::Size::Frac(_)) => Lu::ZERO,
        _ => tree.wrap_slot(id, x, Kind::Regular),
    };
    let min = wrap_bound(tree, id, x, Kind::Min);
    let max = wrap_bound(tree, id, x, Kind::Max);
    let size = if let Some(max) = max { M::min(initial, max) } else { initial };
    let size = if let Some(min) = min { M::max(size, min) } else { size };
    M::with_margin(size, start.add(end))
}

/// Where a wrap's first line starts across it, the space between lines and
/// what each line grows by: the lines' extents (`scan_placed_line`) and the
/// room they leave, stretched into them, else arranged by `align`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires tree.links().finite(), consistent_cursor(tree.links(), Some(first)),
    no_unwind
))]
fn wrap_lines_start<I: Copy, T: WrapTarget<I>, M: StackMath + FloatBounds>(
    tree: &T, first: I, x: bool, spacing: Lu, cross_range: [Lu; 2], line_spacing: Lu, align: Arrange, stretch: bool,
) -> (Lu, Lu, Lu) {
    let mut next = Some(first);
    let mut lines = 0u32;
    let mut crosses = Lu::ZERO;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant tree.links().finite(), consistent_cursor(tree.links(), next),
        decreases tree.links().cost(next),
    ))]
    while next.is_some() {
        let line = scan_placed_line::<_, _, M>(tree, next, x, spacing);
        if line.count == 0 { break; }
        crosses = crosses.add(line.cross);
        lines = lines.saturating_add(1);
        next = line.next;
    }
    let total = if lines > 0 { crosses.add(line_spacing.mul(Lu::count_wide(between_gaps(lines) as u128))) } else { crosses };
    let free = cross_range[1].sub(cross_range[0]).sub(total);
    if stretch && lines > 0 && free.0 > 0 {
        return (cross_range[0], line_spacing, free.div(Lu::count(lines)));
    }
    let (start, gap) = geometry::line_start_and_gap::<M>(align, cross_range, total, lines, line_spacing);
    (start, gap, Lu::ZERO)
}

/// Placement replays the saved line starts against the resolved sizes. The
/// first in-flow item is consumed even if it is marked as a line start.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(line =>
    requires tree.links().finite(), consistent_cursor(tree.links(), start),
    ensures consistent_cursor(tree.links(), line.next),
        tree.links().cost(line.next) <= tree.links().cost(start),
        line.count > 0 ==> tree.links().cost(line.next) < tree.links().cost(start),
    no_unwind
))]
fn scan_placed_line<I: Copy, T: WrapTarget<I>, M: StackMath + FloatBounds>(
    tree: &T, start: Option<I>, x: bool, spacing: Lu,
) -> PlacedLine<I> {
    let mut next = start;
    let mut count = 0u32;
    let mut main = Lu::ZERO;
    let mut cross = Lu::ZERO;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant tree.links().finite(), consistent_cursor(tree.links(), next),
            tree.links().cost(next) <= tree.links().cost(start),
            count > 0 ==> tree.links().cost(next) < tree.links().cost(start),
        decreases tree.links().cost(next),
    ))]
    while let Some(id) = next {
        #[cfg(verus_keep_ghost)]
        proof! { assert(tree.links().covers(id)); }
        if tree.wrap_in_flow(id) {
            if count != 0 && tree.wrap_marked(id) { break; }
            let size = tree.wrap_slot(id, x, Kind::Final);
            let [start, end] = tree.margins(id, x);
            let extent = M::with_margin(size, start.add(end));
            main = if count == 0 { extent } else { main.add(spacing).add(extent) };
            cross = M::max(cross, wrap_cross::<_, _, M>(tree, id, !x));
            count = count.saturating_add(1);
        }
        next = tree.next_sibling(id);
    }
    PlacedLine { next, main, cross, count }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(branch =>
    requires old(tree).links().finite(), consistent_cursor(old(tree).links(), *old(next)),
        old(cursor).ready_start ==> enabled_siblings(old(tree).links(), old(tree).hidden(), *old(next)),
    ensures final(tree).links() == old(tree).links(), final(tree).hidden() == old(tree).hidden(),
        final(tree).plain() == old(tree).plain(),
        sibling_progress(old(tree).links(), *old(next), *final(next), branch),
        final(cursor).ready_start == old(cursor).ready_start,
        final(cursor).ready_start ==> enabled_siblings(final(tree).links(), final(tree).hidden(), *final(next)),
        executed_sibling_plan(old(tree), final(tree), *old(next), *final(next), branch, PARTIAL),
    no_unwind
))]
pub(crate) fn wrap<I: Copy, T: WrapTarget<I>, M: StackMath + FloatBounds, const PARTIAL: bool>(
    tree: &mut T, next: &mut Option<I>, frame: &Frame, cursor: &mut WrapCursor<I>,
) -> Option<Branch<I>> {
    let (main, cross) = axes(cursor.x);
    let main_range = geometry::inner_range::<M>(frame.edges[main], frame.padding[main]);
    let cross_range = geometry::inner_range::<M>(frame.edges[cross], frame.padding[cross]);
    positioned_siblings!(tree, next, id, PARTIAL;
        [true, cursor.ready_start == old(cursor).ready_start, main < 2, cross < 2,
            !cursor.ready_start || enabled_siblings(tree.links(), tree.hidden(), *next)] {
        #[cfg(verus_keep_ghost)]
        proof! {
            if cursor.ready_start { advance_enabled_sibling(tree.links(), tree.hidden(), id); }
        }
        if cursor.ready_cross && (tree.same_cursor(cursor.next_line, id) || tree.wrap_marked(id)) {
            cursor.main_position = main_range[0];
            cursor.gap = cursor.spacing;
            cursor.cross_edges = M::place(
                &mut cursor.cross_position, frame.flipped[cross], cross_range, tree.wrap_line_height(id), [Lu::ZERO, Lu::ZERO], cursor.line_spacing,
            );
            cursor.next_line = None;
        } else if !cursor.ready_cross && tree.same_cursor(cursor.next_line, id) {
            let line = scan_placed_line::<_, _, M>(tree, *next, cursor.x, cursor.spacing);
            // The last line (nothing after it) of several takes its own arrangement.
            let arrange = if cursor.lined && line.next.is_none() { cursor.last_arrange } else { cursor.arrange };
            cursor.lined = true;
            let (position, gap) = safe_line_start::<M>(arrange, main_range, line.main, line.count, cursor.spacing, cursor.safe);
            cursor.main_position = position;
            cursor.gap = gap;
            cursor.cross_edges = M::place(
                &mut cursor.cross_position, frame.flipped[cross], cross_range, M::add(line.cross, cursor.line_extra), [Lu::ZERO, Lu::ZERO], cursor.line_spacing,
            );
            cursor.next_line = line.next;
        }
    } {
        let rect = if cursor.ready_start {
            // The regular line frame adds its zero cross padding, including
            // when the line edge is negative zero.
            let cross_start = M::add(cursor.cross_edges[0], Lu::ZERO);
            Some(M::place_start(&mut cursor.main_position, cross_start, cursor.x, tree.size(id), cursor.gap))
        } else {
            let style = tree.align_style(id);
            if style.disabled {
                None
            } else {
                let size = tree.size(id);
                Some(if style.free {
                    free_rect(tree, id, frame, size)
                } else {
                    let mut line_frame = *frame;
                    line_frame.edges[cross] = cursor.cross_edges;
                    line_frame.padding[cross] = [Lu::ZERO, Lu::ZERO];
                    let along = M::place(
                        &mut cursor.main_position, frame.flipped[main], main_range, size[main], style.margin[main], cursor.gap,
                    );
                    let other = aligned_axis::<M>(&line_frame, cross, size[cross], style.pos[cross], style.anchor[cross], style.margin[cross], style.safe[cross]);
                    if cursor.x { [along, other] } else { [other, along] }
                })
            }
        };
        match rect {
            Some(rect) => emit::<_, _, PARTIAL>(tree, id, rect, frame.origin),
            None => None,
        }
    } {})
}




#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(branch =>
    requires old(tree).links().finite(), consistent_cursor(old(tree).links(), *old(next)),
    ensures final(tree).links() == old(tree).links(), final(tree).hidden() == old(tree).hidden(),
        final(tree).plain() == old(tree).plain(),
        sibling_progress(old(tree).links(), *old(next), *final(next), branch),
        executed_sibling_plan(old(tree), final(tree), *old(next), *final(next), branch, PARTIAL),
    no_unwind
))]
pub(crate) fn grid<I: Copy, T: GridTarget<I>, M: StackMath + FloatBounds, const PARTIAL: bool>(
    tree: &mut T, parent: I, next: &mut Option<I>, frame: &Frame, spacing: [Lu; 2],
    templates: [Option<crate::declarations::GridTracks>; 2], lanes: Option<usize>, lane_state: &mut crate::lanes::Lanes<crate::length::Fl<M>>,
) -> Option<Branch<I>> {
    let lines = tree.grid_lines(parent);
    let size = tree.size(parent);
    let cell = [
        geometry::grid_track_size::<M>(size[0], frame.padding[0], spacing[0], lines[0]),
        geometry::grid_track_size::<M>(size[1], frame.padding[1], spacing[1], lines[1]),
    ];
    let [left, _] = geometry::inner_range::<M>(frame.edges[0], frame.padding[0]);
    let [top, _] = geometry::inner_range::<M>(frame.edges[1], frame.padding[1]);
    let step = [cell[0].add(spacing[0]), cell[1].add(spacing[1])];
    // Template tracks: the unit share on their axis, once for the siblings.
    let tracks = [
        template_sizing::<M>(templates[0], size[0], frame.padding[0], spacing[0]),
        template_sizing::<M>(templates[1], size[1], frame.padding[1], spacing[1]),
    ];
    // Tracks sized by their items: their offsets and extents as sized.
    let sized = [tree.track_edges(parent, false, Lu::ZERO, 1).is_some(), tree.track_edges(parent, true, Lu::ZERO, 1).is_some()];
    let per_cell = tree.per_cell(parent);
    let forward = !frame.flipped[0] && !frame.flipped[1] && tracks[0].is_none() && tracks[1].is_none() && lanes.is_none()
        && !sized[0] && !sized[1] && !per_cell;
    // Lanes: each in-flow item, clean or not, advances the lanes it lands in.
    // Over a template the lanes differ in width, and sizing chose each
    // item's lane by this same fold over the Finals (`Reads::chain`).
    let lane_axis = match lanes { Some(main) if main < 2 => Some(main), _ => None };
    positioned_siblings!(tree, next, id, PARTIAL; {
        // The solved cell of the next sibling is independent of this rectangle.
        let landed = match lane_axis {
            Some(main) if main < 2 && !tree.disabled(id) => {
                let GridStyle { align: style, span } = tree.grid_style(id);
                if style.free { None } else {
                    let cross = 1 - main;
                    let extent = tree.size(id)[cross].add(style.margin[cross][0]).add(style.margin[cross][1]);
                    Some({ let (lane, top) = lane_state.place(crate::length::fl(extent), span[main], crate::length::fl(spacing[cross])); (lane, top.0) })
                }
            }
            _ => None,
        };
        if tree.disabled(id) || node::skip_clean::<_, _, PARTIAL>(tree, id) {
            None
        } else {
            let size = tree.size(id);
            let GridStyle { align: style, span } = tree.grid_style(id);
            let rect = if style.free {
                free_rect(tree, id, frame, size)
            } else {
                let mut child_cell = tree.grid_cell(id);
                if let (Some(main), Some((lane, _))) = (lane_axis, landed) {
                    child_cell[main] = Lu::count_wide(lane as u128);
                }
                if forward && matches!(style.pos, [Pos::Start, Pos::Start]) && style.zero_margins {
                    T::grid_start([left, top], step, child_cell, size)
                } else {
                    let mut edges = [
                        geometry::grid_cell_edges::<M>(frame.edges[0], frame.padding[0], frame.flipped[0], child_cell[0], cell[0], spacing[0], span[0], lines[0]),
                        geometry::grid_cell_edges::<M>(frame.edges[1], frame.padding[1], frame.flipped[1], child_cell[1], cell[1], spacing[1], span[1], lines[1]),
                    ];
                    edges[0] = template_edges::<M>(edges[0], frame, 0, tracks[0], child_cell[0], span[0], spacing[0]);
                    edges[1] = template_edges::<M>(edges[1], frame, 1, tracks[1], child_cell[1], span[1], spacing[1]);
                    if sized[0] { edges[0] = sized_edges::<M>(edges[0], frame, 0, tree.track_edges(parent, false, child_cell[0], span[0])); }
                    if sized[1] { edges[1] = sized_edges::<M>(edges[1], frame, 1, tree.track_edges(parent, true, child_cell[1], span[1])); }
                    // Lanes: across them, the item starts where its lanes end.
                    if let (Some(main), Some((_, at))) = (lane_axis, landed) { if main < 2 {
                        let cross = 1 - main;
                        let length = size[cross].add(style.margin[cross][0]).add(style.margin[cross][1]);
                        let [start, end] = frame.edges[cross];
                        let [pad_start, pad_end] = frame.padding[cross];
                        edges[cross] = if !frame.flipped[cross] {
                            let from = start.add(pad_start).add(at);
                            [from, from.add(length)]
                        } else {
                            let to = end.sub(pad_end).sub(at);
                            [to.sub(length), to]
                        };
                    } }
                    // Cell by cell: toward the box sides it is on, past its cell.
                    if per_cell { edges = tree.extend_cell(parent, child_cell, span, lines, edges); }
                    let bounds = Frame {
                        edges,
                        padding: [[Lu::ZERO, Lu::ZERO], [Lu::ZERO, Lu::ZERO]], ..*frame
                    };
                    [
                        aligned_axis::<M>(&bounds, 0, size[0], style.pos[0], style.anchor[0], style.margin[0], style.safe[0]),
                        aligned_axis::<M>(&bounds, 1, size[1], style.pos[1], style.anchor[1], style.margin[1], style.safe[1]),
                    ]
                }
            };
            emit::<_, _, PARTIAL>(tree, id, rect, frame.origin)
        }
    })
}

/// A grid item's edges on `axis` from the offset and extent of the tracks
/// it spans (`GridTarget::track_edges`), or `edges` without them.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(requires axis < 2, no_unwind))]
fn sized_edges<M: StackMath + FloatBounds>(edges: [Lu; 2], frame: &Frame, axis: usize, tracks: Option<(Lu, Lu)>) -> [Lu; 2] {
    let Some((offset, length)) = tracks else { return edges };
    let [start, end] = frame.edges[axis];
    let [pad_start, pad_end] = frame.padding[axis];
    if !frame.flipped[axis] {
        let from = M::add(M::add(start, pad_start), offset);
        [from, M::add(from, length)]
    } else {
        let to = M::subtract(M::subtract(end, pad_end), offset);
        [M::subtract(to, length), to]
    }
}

/// A template's sizing in a grid `size` wide with `padding`: the template,
/// its unit per `fr`, its scale and the grid's inner size.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
fn template_sizing<M: StackMath + FloatBounds>(
    template: Option<crate::declarations::GridTracks>, size: Lu, padding: [Lu; 2], spacing: Lu,
) -> Option<(crate::declarations::GridTracks, Lu, Option<crate::units::Factor>, Lu)> {
    let Some(tracks) = template else { return None };
    let inner = M::max(size.sub(padding[0]).sub(padding[1]), Lu::ZERO);
    let (unit, scale) = crate::grid_template::track_sizing::<M>(&tracks, inner, spacing);
    Some((tracks, unit, scale, inner))
}

/// A grid item's edges on `axis` from the template there (`tracks`: the
/// template, its unit per `fr`, its scale and the grid's inner size), or
/// `edges` without one.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(requires axis < 2, no_unwind))]
fn template_edges<M: StackMath + FloatBounds>(
    edges: [Lu; 2], frame: &Frame, axis: usize, tracks: Option<(crate::declarations::GridTracks, Lu, Option<crate::units::Factor>, Lu)>, cell: Lu, span: u16, spacing: Lu,
) -> [Lu; 2] {
    let Some((tracks, unit, scale, inner)) = tracks else { return edges };
    let track = if cell.0 >= 0 && cell.0 < (Lu::px(1024)).0 { cell.whole() as u32 } else { 0 };
    let offset = crate::grid_template::track_offset::<M>(&tracks, unit, scale, spacing, track);
    let length = crate::grid_template::item_extent::<M>(&tracks, inner, spacing, track, span);
    let [start, end] = frame.edges[axis];
    let [pad_start, pad_end] = frame.padding[axis];
    if !frame.flipped[axis] {
        let from = M::add(M::add(start, pad_start), offset);
        [from, M::add(from, length)]
    } else {
        let to = M::subtract(M::subtract(end, pad_end), offset);
        [M::subtract(to, length), to]
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(start =>
    requires tree.links().finite(), tree.links().cost(Some(first)) > 0,
    ensures arrange is Start ==> {
        let main = if x { 0int } else { 1int };
        (start.0, start.1) == (M::sum(frame.edges[main][0], frame.padding[main][0]), spacing)
    },
    no_unwind
))]
fn stack_start<I: Copy, T: ParentTarget<I>, M: StackMath + FloatBounds>(
    tree: &T, first: I, frame: &Frame, x: bool, arrange: Arrange, spacing: Lu, safe: bool,
) -> (Lu, Lu, Option<Lu>) {
    let (main, _) = axes(x);
    // A start arrangement learns the automatic margins' share as it meets
    // the first (`auto_space`); the others measure the line here anyway.
    let mut autos = 0u32;
    let (total, count) = if matches!(arrange, Arrange::Start) {
        (Lu::ZERO, 0)
    } else {
        let mut count = 0u32;
        let mut widths = Lu::ZERO;
        let mut next = Some(first);
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant tree.links().finite(), consistent_cursor(tree.links(), next), main < 2,
            decreases tree.links().cost(next),
        ))]
        while let Some(id) = next {
            #[cfg(verus_keep_ghost)]
            proof! { assert(tree.links().covers(id)); }
            next = tree.next_sibling(id);
            if !tree.disabled(id) && !tree.free_placement(id) {
                let [start, end] = tree.margins(id, x);
                widths = widths.add(M::with_margin(tree.size(id)[main], start.add(end)));
                count = count.saturating_add(1);
                autos = autos.saturating_add(automatic_margins(tree.stack_params(id), x));
            }
        }
        let total = if count > 0 { widths.add(spacing.mul(Lu::count_wide(between_gaps(count) as u128))) } else { widths };
        (total, count)
    };
    let range = geometry::inner_range::<M>(frame.edges[main], frame.padding[main]);
    if matches!(arrange, Arrange::Start) {
        let (start, gap) = geometry::line_start_and_gap::<M>(arrange, range, total, count, spacing);
        return (start, gap, None);
    }
    // Space left for automatic margins leaves none to arrange.
    let free = range[1].sub(range[0]).sub(total);
    if autos > 0 && free.0 > 0 {
        return (range[0], spacing, Some(free.div(Lu::count(autos))));
    }
    let (start, gap) = safe_line_start::<M>(arrange, range, total, count, spacing, safe);
    (start, gap, Some(Lu::ZERO))
}

/// `line_start_and_gap`, except that a safe arrangement whose children
/// overflow starts them at the start (`LayoutParams::safe_arrange`).
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    ensures arrange is Start ==> result == (range[0], spacing),
    no_unwind
))]
fn safe_line_start<M: FloatBounds>(arrange: Arrange, range: [Lu; 2], total: Lu, n: u32, spacing: Lu, safe: bool) -> (Lu, Lu) {
    if safe && range[1].sub(range[0]).0 < total.0 { return (range[0], spacing); }
    geometry::line_start_and_gap::<M>(arrange, range, total, n, spacing)
}

/// How many of a child's margins on the axis are automatic.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
fn automatic_margins(params: &LayoutParams, x: bool) -> u32 {
    let [start, end] = if x { params.item.auto_margins.x } else { params.item.auto_margins.y };
    (if start { 1 } else { 0 }) + (if end { 1 } else { 0 })
}

/// The share of each automatic margin on the axis, from `from` (the first
/// child that has one) on: the line's inner end less the cursor, the
/// children from `from` with their margins, and the gaps between them,
/// split among their automatic margins; nothing when that is not positive.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires tree.links().finite(), consistent_cursor(tree.links(), Some(from)),
    no_unwind
))]
fn auto_space<I: Copy, T: StackTarget<I>, M: StackMath>(tree: &T, from: I, frame: &Frame, x: bool, position: Lu, gap: Lu) -> Lu {
    let (main, _) = axes(x);
    let mut count = 0u32;
    let mut autos = 0u32;
    let mut widths = Lu::ZERO;
    let mut next = Some(from);
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant tree.links().finite(), consistent_cursor(tree.links(), next), main < 2,
        decreases tree.links().cost(next),
    ))]
    while let Some(id) = next {
        #[cfg(verus_keep_ghost)]
        proof! { assert(tree.links().covers(id)); }
        next = tree.next_sibling(id);
        let params = tree.stack_params(id);
        if !params.node.disabled && !params.item.free_placement {
            let [start, end] = tree.margins(id, x);
            widths = widths.add(M::with_margin(tree.size(id)[main], start.add(end)));
            count = count.saturating_add(1);
            autos = autos.saturating_add(automatic_margins(params, x));
        }
    }
    let total = if count > 0 { widths.add(gap.mul(Lu::count_wide(between_gaps(count) as u128))) } else { widths };
    let range = geometry::inner_range::<M>(frame.edges[main], frame.padding[main]);
    let free = range[1].sub(position).sub(total);
    if autos > 0 && free.0 > 0 { free.div(Lu::count(autos)) } else { Lu::ZERO }
}


/// A grid's spacing and track templates on each physical axis: the main
/// axis's (its own, or a subgrid's parent's with its gap), and the rows
/// across it (its own, or the parent's it spans with their gap).
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
fn grid_templates<I: Copy, T: ParentTarget<I>, M: StackMath + FloatBounds>(
    tree: &T, parent: I, layout: &ChildrenLayout,
) -> ([Lu; 2], [Option<crate::declarations::GridTracks>; 2]) {
    let ChildrenLayout::Grid { spacing_x, spacing_y, columns, main_axis, .. } = *layout else {
        return ([Lu::ZERO, Lu::ZERO], [None, None]);
    };
    let mut spacing = [(spacing_x), (spacing_y)];
    let along = match columns {
        crate::declarations::MainAxisCellSize::Tracks(tracks) => Some(tracks),
        crate::declarations::MainAxisCellSize::Subgrid => {
            // The parent's tracks and gap along the main axis.
            let (tracks, gap) = tree.subgrid_template(parent);
            if main_axis.index() == 0 { spacing[0] = gap; } else { spacing[1] = gap; }
            Some(tracks)
        }
        _ => None,
    };
    let across = match tree.subgrid_rows(parent) {
        Some((tracks, gap)) => {
            if main_axis.index() == 0 { spacing[1] = gap; } else { spacing[0] = gap; }
            Some(tracks)
        }
        None => tree.grid_rows(parent),
    };
    (spacing, if main_axis.index() == 0 { [along, across] } else { [across, along] })
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    requires tree.links().finite(), tree.links().cost(Some(branch.first)) > 0,
        tree.links().first(branch.parent) == Some(branch.first),
    ensures out.next == Some(branch.first), out.partial == branch.partial,
        cursor_admitted(tree.links(), tree.hidden(), out),
        tree.plain() ==> ordinary_siblings(out, branch.partial),
    no_unwind
))]
fn cursor_for<I: Copy, T: ParentTarget<I>, M: StackMath + FloatBounds>(tree: &T, branch: Branch<I>) -> Siblings<I, M> {
    let Branch { parent, first, rect, origin, partial } = branch;
    let ParentStyle { layout, padding, flipped, contour, items, safe_arrange } = tree.parent_style(parent);
    let frame = Frame { edges: rect, origin, padding, flipped };
    // The parent's arrangement starts the chain its children are placed along.
    let mode = match arranged(&layout) {
        Arranged::Overlay(_) => Chain::Overlay,
        Arranged::Sequence(Sequence { axis, arrange, spacing, lines: None }) => {
            let x = matches!(axis, Axis::X);
            let (position, gap, auto_share) = stack_start::<_, _, M>(tree, first, &frame, x, arrange, spacing, safe_arrange);
            // Contour spacing reads each child's shape after the one before:
            // neither the batch nor the paired leaves.
            let plain = !contour && items.is_none();
            let batch = plain && !partial && tree.prefers_batch() && tree.placed_children(parent) >= batch::CAPACITY as u32;
            let paired_leaves = plain && !partial && tree.full_unsnapped() && !flipped[0] && !flipped[1]
                && matches!(arrange, Arrange::Start) && tree.placed_children(parent) >= 8;
            Chain::Stack { x, position, gap, batch, paired_leaves, contour: contour && !flipped[0] && !flipped[1], items, auto_share }
        }
        Arranged::Sequence(Sequence { axis, arrange, spacing, lines: Some(crate::declarations::Lines { gap: line_spacing, align, stretch, .. }) }) => {
            let x = matches!(axis, Axis::X);
            let (_, cross) = axes(x);
            let cross_range = geometry::inner_range::<M>(frame.edges[cross], frame.padding[cross]);
            // Lines arranged across the wrap: their extents first.
            let packed = matches!(align, Arrange::Start) && !stretch;
            let (cross_position, line_spacing, line_extra) = if packed {
                (cross_range[0], line_spacing, Lu::ZERO)
            } else {
                wrap_lines_start::<_, _, M>(tree, first, x, spacing, cross_range, line_spacing, align, stretch)
            };
            let ready_cross = !partial && packed && matches!(arrange, Arrange::Start) && tree.ready_wrap_lines(parent);
            let last_arrange = match tree.wrap_last_line(parent) {
                crate::declarations::LastLine::Same => arrange,
                crate::declarations::LastLine::Start => Arrange::Start,
                crate::declarations::LastLine::Center => Arrange::Center,
                crate::declarations::LastLine::End => Arrange::End,
            };
            Chain::Wrap(WrapCursor {
                x, arrange, last_arrange, lined: false, spacing: (spacing), line_spacing: (line_spacing), next_line: Some(first), cross_position,
                ready_cross,
                ready_start: ready_cross && !flipped[0] && !flipped[1] && tree.ready_wrap_start(parent),
                cross_edges: [Lu::ZERO, Lu::ZERO], main_position: Lu::ZERO, gap: Lu::ZERO, line_extra, safe: safe_arrange,
            })
        }
        Arranged::Grid(Grid { columns, main_axis, lanes, .. }) => {
            let (spacing, templates) = grid_templates::<_, _, M>(tree, parent, &layout);
            let along = templates[main_axis.index()];
            let lines = tree.grid_lines(parent);
            // Lanes: equal ones, or a template's tracks, its own or (a
            // subgrid) its parent's it spans, which sizing chains
            // (`arrangement::template_lanes`).
            let (laned, lane_count) = match (columns, along) {
                (crate::declarations::MainAxisCellSize::Tracks(tracks), _) => (lanes, M::from_count(tracks.len as u32)),
                (crate::declarations::MainAxisCellSize::Subgrid, Some(tracks)) => (lanes, M::from_count(tracks.len as u32)),
                (crate::declarations::MainAxisCellSize::Subgrid, None) => (false, Lu::ONE),
                _ => (lanes, if main_axis.index() < 2 { lines[main_axis.index()] } else { Lu::ONE }),
            };
            let lane_state = crate::lanes::lanes_for::<M, crate::length::Fl<M>>(if laned { lane_count } else { Lu::ONE });
            Chain::Grid { parent, spacing, lanes: if laned { Some(main_axis.index()) } else { None }, lane_state }
        }
    };
    let out = Siblings { next: Some(first), frame, partial, mode };
    #[cfg(verus_keep_ghost)]
    proof! { reveal(ordinary_siblings); reveal(wrap_admitted); reveal(cursor_admitted); }
    out
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
struct PlainLeaf<I> {
    id: I,
    size: [Lu; 2],
    dirty: bool,
    next: Option<I>,
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(leaf =>
    ensures leaf.is_some() == plain_start_child(tree, id, x),
        leaf.is_some() ==> {
        let leaf = leaf.unwrap();
        &&& leaf.id == id
        &&& leaf.size == tree.solved_size(id)
        &&& !(tree.hidden())(id)
        &&& tree.links().first(id).is_none()
        &&& leaf.next == tree.links().next(id)
        &&& leaf.dirty == dirty_work(tree.mark(id))
    },
    no_unwind
))]
fn load_plain_leaf<I: Copy, T: StackTarget<I>>(tree: &T, id: I, x: bool) -> Option<PlainLeaf<I>> {
    let params = tree.stack_params(id);
    if params.node.disabled || params.item.free_placement || !matches!(if x { params.item.position.y } else { params.item.position.x }, Pos::Start)
        || !zero_margins(params) || tree.first_child(id).is_some()
    {
        return None;
    }
    let [moved_x, moved_y] = tree.offset(id);
    if moved_x.0 != 0 || moved_y.0 != 0 { return None; }
    let child = tree.stack_data(id);
    Some(PlainLeaf { id, size: child.stack_size(), dirty: child.dirty(), next: tree.next_sibling(id) })
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires leaf.dirty == dirty_work(old(tree).mark(leaf.id)),
        node::unmoved(old(tree), leaf.id),
    ensures final(tree).links() == old(tree).links(),
        final(tree).hidden() == old(tree).hidden(), final(tree).plain() == old(tree).plain(),
        final(tree).written() == old(tree).written().push(leaf.id),
        final(tree).rounding() == old(tree).rounding(),
        final(tree).start_aligned() == old(tree).start_aligned(),
        forall|node: I| #[trigger] final(tree).relative_offset(node) == old(tree).relative_offset(node),
        forall|id: I| #[trigger] final(tree).solved_size(id) == old(tree).solved_size(id),
        ({
            let (raw, cursor) = start_step::<M>(*old(position), cross, x, leaf.size, gap);
            &&& *final(position) == cursor
            &&& final(tree).rectangles() == put_rect::<I, T>(old(tree).rectangles(), leaf.id,
                (old(tree).rounding())(raw), origin)
        }),
        !dirty_work(final(tree).mark(leaf.id)),
        forall|other: I| other != leaf.id ==> #[trigger] final(tree).mark(other) == old(tree).mark(other),
    no_unwind
))]
fn emit_plain_leaf<I: Copy, T: StackTarget<I>, M: StackMath>(
    tree: &mut T, leaf: &PlainLeaf<I>, position: &mut Lu, cross: Lu, x: bool, gap: Lu, origin: [Lu; 2],
) {
    let rect = M::place_start(position, cross, x, leaf.size, gap);
    if leaf.dirty { tree.clear_work(leaf.id); }
    let output = NodeTarget::snap(tree, rect);
    node::write_snapped(tree, leaf.id, output, origin, false);
}

/// Look ahead by one leaf so the next node's loads can run alongside the
/// current write. Each accepted leaf is read once and published in order.
#[inline(never)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires old(tree).links().finite(), consistent_cursor(old(tree).links(), *old(next)),
    ensures final(tree).links() == old(tree).links(), consistent_cursor(old(tree).links(), *final(next)),
        final(tree).hidden() == old(tree).hidden(), final(tree).plain() == old(tree).plain(),
        final(tree).rounding() == old(tree).rounding(),
        final(tree).start_aligned() == old(tree).start_aligned(),
        forall|node: I| #[trigger] final(tree).relative_offset(node) == old(tree).relative_offset(node),
        final(next).is_some() ==> !plain_start_child(old(tree), final(next).unwrap(), X),
        forall|id: I| #[trigger] final(tree).solved_size(id) == old(tree).solved_size(id),
        old(tree).links().cost(*final(next)) <= old(tree).links().cost(*old(next)),
        final(next).is_some() ==> old(next).is_some()
            && old(tree).links().limit(final(next).unwrap()) == old(tree).links().limit(old(next).unwrap()),
        marks_from(sibling_inputs(old(tree)), sibling_inputs(final(tree)), cursor_rank(old(tree).links(), *old(next), *final(next))),
        exists|count: nat| {
            let prefix = #[trigger] leaf_prefix(old(tree).links(), *old(next), count);
            &&& prefix.1 == *final(next)
            &&& final(tree).written() == old(tree).written() + prefix.0
            &&& leaf_path(old(tree).links(), old(tree).hidden(), *old(next), prefix.0, *final(next))
            &&& (final(tree).rectangles(), *final(position)) ==
                paired_start_rects::<I, T, M>(old(tree), prefix.0, *old(position), frame, X, gap)
        },
    no_unwind
))]
fn paired_start_leaves<I: Copy, T: StackTarget<I>, M: StackMath, const X: bool>(
    tree: &mut T, next: &mut Option<I>, frame: &Frame, position: &mut Lu, gap: Lu,
) {
    let (_, axis) = axes(X);
    let [cross, _] = geometry::inner_range::<M>(frame.edges[axis], frame.padding[axis]);
    #[cfg(verus_keep_ghost)]
    let mut count = start_leaf_prefix();
    #[cfg(verus_keep_ghost)]
    proof! {
        reveal(leaf_path);
        reveal(draw_rows);
        if X { assert(axis == 1); } else { assert(axis == 0); }
        preserved_marks(sibling_inputs(old(tree)), sibling_inputs(tree), cursor_rank(tree.links(), *old(next), *next));
    }
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant tree.links() == old(tree).links(), tree.links().finite(), consistent_cursor(tree.links(), *next),
            tree.hidden() == old(tree).hidden(), tree.plain() == old(tree).plain(),
            tree.rounding() == old(tree).rounding(),
            tree.start_aligned() == old(tree).start_aligned(),
            forall|node: I| #[trigger] tree.relative_offset(node) == old(tree).relative_offset(node),
            cross == (if X { M::sum(frame.edges[1][0], frame.padding[1][0]) }
                else { M::sum(frame.edges[0][0], frame.padding[0][0]) }),
            forall|id: I| #[trigger] tree.solved_size(id) == old(tree).solved_size(id),
            (tree.rectangles(), *position) == paired_start_rects::<I, T, M>(old(tree),
                leaf_prefix(tree.links(), *old(next), count@).0, *old(position), frame, X, gap),
            tree.links().cost(*next) <= tree.links().cost(*old(next)),
            next.is_some() ==> old(next).is_some() && tree.links().limit(next.unwrap()) == tree.links().limit(old(next).unwrap()),
            leaf_prefix(tree.links(), *old(next), count@).1 == *next,
            tree.written() == old(tree).written() + leaf_prefix(tree.links(), *old(next), count@).0,
            leaf_path(tree.links(), tree.hidden(), *old(next), leaf_prefix(tree.links(), *old(next), count@).0, *next),
            marks_from(sibling_inputs(old(tree)), sibling_inputs(tree), cursor_rank(tree.links(), *old(next), *next)),
        ensures next.is_none(),
        decreases tree.links().cost(*next),
    ))]
    while let Some(first) = *next {
        #[cfg(verus_keep_ghost)]
        proof! { assert(tree.links().covers(first)); }
        let Some(leaf) = load_plain_leaf(tree, first, X) else {
            #[cfg(verus_keep_ghost)]
            proof! { assert(!plain_start_child(old(tree), first, X)); }
            return;
        };
        let following = match leaf.next {
            Some(id) => load_plain_leaf(tree, id, X),
            None => None,
        };
        #[cfg(verus_keep_ghost)]
        let before = saved_sibling(tree);
        #[cfg(verus_keep_ghost)]
        proof! {
            if following.is_none() && leaf.next.is_some() {
                assert(!plain_start_child(old(tree), leaf.next.unwrap(), X));
            }
        }
        #[cfg(verus_keep_ghost)]
        let saved_rects = save_rect_cursor::<I, T>(tree, *position);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(leaf.size == old(tree).solved_size(first));
            if let Some(second) = &following { assert(second.size == old(tree).solved_size(second.id)); }
            let rows = leaf_prefix(tree.links(), *old(next), count@).0;
            assert(saved_rects@ == paired_start_rects::<I, T, M>(old(tree), rows, *old(position), frame, X, gap));
        }
        emit_plain_leaf::<_, _, M>(tree, &leaf, position, cross, X, gap, frame.origin);
        #[cfg(verus_keep_ghost)]
        proof! {
            let prior = leaf_prefix(tree.links(), *old(next), count@);
            let prefix = leaf_prefix(tree.links(), *old(next), count@ + 1);
            assert(prefix.0 == prior.0.push(first));
            paired_rect_push::<I, T, M>(old(tree), prior.0, first, *old(position), frame, X, gap);
            let (raw, resulting) = start_step::<M>(saved_rects@.1, cross, X, leaf.size, gap);
            assert((tree.rectangles(), *position) == (put_rect::<I, T>(saved_rects@.0, first,
                (old(tree).rounding())(raw), frame.origin), resulting));
            assert((tree.rectangles(), *position) ==
                paired_start_rects::<I, T, M>(old(tree), prefix.0, *old(position), frame, X, gap));
            assert((old(tree).written() + prefix.0) =~= before@.1.push(first));
            leaf_path_push(tree.links(), tree.hidden(), *old(next), prior.0, first);
            let rank = cursor_rank(tree.links(), *old(next), prefix.1);
            assert(tree.links().rank(first) < rank);
            empty_writes_before(tree.links(), rank);
            staged_marks(before@.0, sibling_inputs(tree), Seq::empty(), Some(first), rank);
            marks_from_both(sibling_inputs(old(tree)), before@.0, sibling_inputs(tree), tree.links().rank(first), rank, rank);
        }
        #[cfg(verus_keep_ghost)]
        { count = step_leaf_prefix(count); }
        if let Some(leaf) = following {
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(tree.links().covers(leaf.id));
                assert(leaf.id != first);
            }
            #[cfg(verus_keep_ghost)]
            let before = saved_sibling(tree);
            #[cfg(verus_keep_ghost)]
            let saved_rects = save_rect_cursor::<I, T>(tree, *position);
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(leaf.size == old(tree).solved_size(leaf.id));
                let rows = leaf_prefix(tree.links(), *old(next), count@).0;
                assert(saved_rects@ == paired_start_rects::<I, T, M>(old(tree), rows, *old(position), frame, X, gap));
            }
            emit_plain_leaf::<_, _, M>(tree, &leaf, position, cross, X, gap, frame.origin);
            #[cfg(verus_keep_ghost)]
            proof! {
                let prior = leaf_prefix(tree.links(), *old(next), count@);
                let prefix = leaf_prefix(tree.links(), *old(next), count@ + 1);
                assert(prefix.0 == prior.0.push(leaf.id));
                paired_rect_push::<I, T, M>(old(tree), prior.0, leaf.id, *old(position), frame, X, gap);
                let (raw, resulting) = start_step::<M>(saved_rects@.1, cross, X, leaf.size, gap);
                assert((tree.rectangles(), *position) == (put_rect::<I, T>(saved_rects@.0, leaf.id,
                    (old(tree).rounding())(raw), frame.origin), resulting));
                assert((tree.rectangles(), *position) ==
                    paired_start_rects::<I, T, M>(old(tree), prefix.0, *old(position), frame, X, gap));
                assert((old(tree).written() + prefix.0) =~= before@.1.push(leaf.id));
                leaf_path_push(tree.links(), tree.hidden(), *old(next), prior.0, leaf.id);
                let rank = cursor_rank(tree.links(), *old(next), prefix.1);
                assert(tree.links().rank(leaf.id) < rank);
                empty_writes_before(tree.links(), rank);
                staged_marks(before@.0, sibling_inputs(tree), Seq::empty(), Some(leaf.id), rank);
                marks_from_both(sibling_inputs(old(tree)), before@.0, sibling_inputs(tree), tree.links().rank(leaf.id), rank, rank);
            }
            #[cfg(verus_keep_ghost)]
            { count = step_leaf_prefix(count); }
            *next = leaf.next;
        } else {
            *next = leaf.next;
            return;
        }
    }
}

#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(branch =>
    requires old(tree).links().finite(), consistent_cursor(old(tree).links(), old(siblings).next),
        old(siblings).partial == PARTIAL,
        cursor_admitted(old(tree).links(), old(tree).hidden(), *old(siblings)),
    ensures final(tree).links() == old(tree).links(),
        sibling_progress(old(tree).links(), old(siblings).next, final(siblings).next, branch),
        final(siblings).partial == old(siblings).partial,
        final(tree).plain() == old(tree).plain(), final(tree).hidden() == old(tree).hidden(),
        executed_sibling_plan(old(tree), final(tree), old(siblings).next, final(siblings).next, branch, PARTIAL),
        cursor_admitted(final(tree).links(), final(tree).hidden(), *final(siblings)),
        ordinary_siblings(*old(siblings), PARTIAL) ==> ordinary_siblings(*final(siblings), PARTIAL),
    no_unwind
))]
// Matches every mode (a lanes grid's among them): over the default budget.
#[cfg_attr(verus_keep_ghost, verifier::rlimit(150))]
fn dispatch<I: Copy, T: ParentTarget<I>, M: StackMath + FloatBounds, const PARTIAL: bool>(
    tree: &mut T, siblings: &mut Siblings<I, M>,
) -> Option<Branch<I>> {
    #[cfg(verus_keep_ghost)]
    proof! { reveal(ordinary_siblings); reveal(wrap_admitted); reveal(cursor_admitted); }
    let Siblings { next, frame, mode, .. } = siblings;
    match mode {
        Chain::Overlay => free::<_, _, PARTIAL>(tree, next, frame),
        Chain::Wrap(cursor) => wrap::<_, _, M, PARTIAL>(tree, next, frame, cursor),
        Chain::Grid { parent, spacing, lanes, lane_state } => {
            let layout = tree.parent_style(*parent).layout;
            let (_, templates) = grid_templates::<_, _, M>(&*tree, *parent, &layout);
            grid::<_, _, M, PARTIAL>(tree, *parent, next, frame, *spacing, templates, *lanes, lane_state)
        }
        Chain::Stack { x, position, gap, batch, paired_leaves, contour, items, auto_share } => {
            #[cfg(verus_keep_ghost)]
            let mut prefix = empty_staged_writes::<I>();
            #[cfg(verus_keep_ghost)]
            let original = saved_sibling(tree);
            #[cfg(verus_keep_ghost)]
            let initial = saved_next(next);
            #[cfg(verus_keep_ghost)]
            proof! {
                let before = sibling_inputs(old(tree));
                reveal(leaf_path);
                preserved_marks(before, sibling_inputs(tree), cursor_rank(before.links, old(siblings).next, *next));
            }
            if !PARTIAL && *paired_leaves {
                if *x {
                    paired_start_leaves::<_, _, M, true>(tree, next, frame, position, *gap);
                } else {
                    paired_start_leaves::<_, _, M, false>(tree, next, frame, position, *gap);
                }
                *paired_leaves = false;
                #[cfg(verus_keep_ghost)]
                { prefix = projected_leaf_prefix(tree, original, initial, next); }
                if next.is_none() {
                    #[cfg(verus_keep_ghost)]
                    proof! {
                        let inputs = sibling_inputs(old(tree));
                        leaves_split_siblings(inputs, old(siblings).next, prefix@, None);
                        reveal(sibling_writes);
                    }
                    return None;
                }
            }
            #[cfg(verus_keep_ghost)]
            let after_prefix = saved_sibling(tree);
            #[cfg(verus_keep_ghost)]
            let remaining = saved_next(next);
            let result = if *batch { stack::<_, _, M, false, true>(tree, next, frame, *x, position, *gap, false, None, auto_share) }
                else { stack::<_, _, M, PARTIAL, false>(tree, next, frame, *x, position, *gap, *contour, *items, auto_share) };
            #[cfg(verus_keep_ghost)]
            proof! {
                if !PARTIAL {
                    let before = sibling_inputs(old(tree));
                    let mid = after_prefix@.0;
                    let after = sibling_inputs(tree);
                    let first = old(siblings).next;
                    let tail = remaining@;
                    leaves_split_siblings(before, first, prefix@, tail);
                    packets_keep_unvisited_marks(before, mid, tail, false);
                    let original = sibling_writes(before, first, false);
                    let pending = sibling_writes(mid, tail, false);
                    assert(tree.written() == after_prefix@.1 + pending.writes);
                    assert(tree.written() =~= old(tree).written() + original.writes);
                    if let Some(branch) = result {
                        let rank = before.links.rank(branch.parent) + 1;
                        packet_stays_in_scope(mid, tail.unwrap(), false);
                        marks_from_both(before, mid, after, cursor_rank(before.links, first, tail), rank, rank);
                    } else {
                        let end = cursor_rank(before.links, first, None);
                        let tail_end = cursor_rank(before.links, tail, None);
                        assert(end == tail_end);
                        marks_from_both(before, mid, after, cursor_rank(before.links, first, tail), tail_end, end);
                    }
                }
            }
            result
        }
    }
}

/// The fresh preparation marker describes two in-flow Start leaves. Both
/// records have clean placement work and this path runs without a snapper.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(placed =>
    ensures final(tree).links() == old(tree).links(), final(tree).hidden() == old(tree).hidden(),
        final(tree).plain() == old(tree).plain(),
        old(tree).plain() ==> !placed && final(tree).plain() && final(tree).hidden() == old(tree).hidden()
            && (forall|other: I| #[trigger] final(tree).mark(other) == old(tree).mark(other)),
        if placed {
            old(tree).links().next(branch.first).is_some()
                && final(tree).written() == old(tree).written().push(branch.first)
                    .push(old(tree).links().next(branch.first).unwrap())
        } else { final(tree).written() == old(tree).written() },
        placed && old(tree).links().finite() && old(tree).links().cost(Some(branch.parent)) > 0
            && old(tree).links().first(branch.parent) == Some(branch.first) ==>
                final(tree).written() == old(tree).written()
                    + forest_writes(sibling_inputs(old(tree)), Some(branch.first), false),
        if placed {
            let style = old(tree).parent_layout(branch.parent);
            match style.layout {
                ChildrenLayout::Sequence { axis, arrange: Arrange::Start, spacing, lines: None } => {
                    let (main, cross): (int, int) = if axis is X { (0, 1) } else { (1, 0) };
                    let position = M::sum(branch.rect[main][0], style.padding[main][0]);
                    let cross_start = M::sum(branch.rect[cross][0], style.padding[cross][0]);
                    let second = old(tree).links().next(branch.first).unwrap();
                    let (first_rect, next) = start_step::<M>(position, cross_start, axis is X, old(tree).solved_size(branch.first), (spacing));
                    let (second_rect, _) = start_step::<M>(next, cross_start, axis is X, old(tree).solved_size(second), (spacing));
                    let first = put_rect::<I, T>(old(tree).rectangles(), branch.first, first_rect, branch.origin);
                    final(tree).rectangles() == put_rect::<I, T>(first, second, second_rect, branch.origin)
                },
                _ => false,
            }
        } else { final(tree).rectangles() == old(tree).rectangles() },
        !placed ==> (forall|other: I| #[trigger] final(tree).mark(other) == old(tree).mark(other)),
    no_unwind
))]
fn place_pair<I: Copy, T: ParentTarget<I>, M: StackMath>(tree: &mut T, branch: &Branch<I>) -> bool {
    if branch.partial || !tree.ready_pair(branch.parent) { return false; }
    let ParentStyle { layout, padding, flipped, contour, items, .. } = tree.parent_style(branch.parent);
    let contour = contour || items.is_some();
    let ChildrenLayout::Sequence { axis, arrange: Arrange::Start, spacing, lines: None } = layout else { return false; };
    let spacing = spacing;
    if flipped[0] || flipped[1] || contour { return false; }
    let Some(second) = tree.next_sibling(branch.first) else { return false; };
    // Moved leaves publish more than their placed boxes.
    let ([first_x, first_y], [second_x, second_y]) = (tree.offset(branch.first), tree.offset(second));
    if first_x.0 != 0 || first_y.0 != 0 || second_x.0 != 0 || second_y.0 != 0 { return false; }
    let x = matches!(axis, Axis::X);
    let (main, cross) = axes(x);
    let mut position = M::add(branch.rect[main][0], padding[main][0]);
    let cross_start = M::add(branch.rect[cross][0], padding[cross][0]);
    let a = M::place_start(&mut position, cross_start, x, tree.size(branch.first), spacing);
    let b = M::place_start(&mut position, cross_start, x, tree.size(second), spacing);
    node::write_snapped(tree, branch.first, a, branch.origin, false);
    node::write_snapped(tree, second, b, branch.origin, false);
    #[cfg(verus_keep_ghost)]
    proof! {
        let links = old(tree).links();
        if links.finite() && links.cost(Some(branch.parent)) > 0 && links.first(branch.parent) == Some(branch.first) {
            assert(links.leaf_pair(branch.parent) == Some((branch.first, second)));
            assert(links.covers(branch.parent));
            assert(links.covers(branch.first));
            assert(links.covers(second));
            reveal_with_fuel(forest_writes, 3);
            assert(forest_writes(sibling_inputs(old(tree)), Some(branch.first), false) =~= seq![branch.first, second]);
            assert(old(tree).written().push(branch.first).push(second) =~= old(tree).written() + seq![branch.first, second]);
        }
    }
    true
}

/// Recompute absolute Start positions using compact inputs from fresh sizing.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(placed =>
    ensures final(tree).links() == old(tree).links(), final(tree).hidden() == old(tree).hidden(),
        final(tree).plain() == old(tree).plain(),
        old(tree).plain() ==> !placed && final(tree).plain() && final(tree).hidden() == old(tree).hidden()
            && (forall|other: I| #[trigger] final(tree).mark(other) == old(tree).mark(other)),
        placed && old(tree).links().finite() && old(tree).links().cost(Some(branch.first)) > 0
            && old(tree).links().first(branch.parent) == Some(branch.first) ==>
                final(tree).written() == old(tree).written()
                    + forest_writes(sibling_inputs(old(tree)), Some(branch.first), false),
        if placed {
            let span = old(tree).packed_span(branch.parent);
            let [start, end] = span.unwrap();
            &&& span.is_some() && start < end <= old(tree).packed_rows().len()
            &&& final(tree).written() == old(tree).written() + packed_ids(old(tree).packed_rows(), start as int, end as int)
            &&& wrote_group(old(tree).written(), final(tree).written(), branch.first)
            &&& final(tree).rectangles() == packed_rects::<I, T, M>(old(tree), branch, start, end)
        } else { final(tree).written() == old(tree).written() && final(tree).rectangles() == old(tree).rectangles() },
        !placed ==> (forall|other: I| #[trigger] final(tree).mark(other) == old(tree).mark(other)),
    no_unwind
))]
fn place_packed_leaves<I: Copy, T: ParentTarget<I>, M: StackMath>(tree: &mut T, branch: &Branch<I>) -> bool {
    if branch.partial { return false; }
    let Some([start, end]) = tree.packed_leaf_span(branch.parent) else { return false; };
    let ParentStyle { layout, padding, flipped, contour, items, .. } = tree.parent_style(branch.parent);
    let contour = contour || items.is_some();
    if contour { return false; }
    let (axis, wrap) = match layout {
        ChildrenLayout::Sequence { axis, arrange: Arrange::Start, lines: None, .. } => (axis, None),
        // Lines packed at the start; arranged or stretched lines take the cursor.
        ChildrenLayout::Sequence { axis, arrange: Arrange::Start, lines: Some(crate::declarations::Lines { gap: line_spacing, align: Arrange::Start, stretch: false, .. }), .. } => (axis, Some(line_spacing)),
        _ => return false,
    };
    if flipped[0] || flipped[1] { return false; }
    let rows = tree.take_packed_leaves();
    if start >= end || end > rows.len() || !tree.same_packed_id(rows[start].id, branch.first) {
        tree.put_packed_leaves(rows);
        return false;
    }
    let x = matches!(axis, Axis::X);
    let (main, cross) = axes(x);
    let position = M::add(branch.rect[main][0], padding[main][0]);
    let cross_start = M::add(branch.rect[cross][0], padding[cross][0]);
    match (x, wrap) {
        (true, Some(line_spacing)) => {
            publish_packed_wrap::<_, _, M, true>(tree, branch, &rows, start, end, position, cross_start, line_spacing);
        }
        (false, Some(line_spacing)) => {
            publish_packed_wrap::<_, _, M, false>(tree, branch, &rows, start, end, position, cross_start, line_spacing);
        }
        (true, None) => publish_packed_stack::<_, _, M, true>(tree, branch, rows.as_slice(), start, end, position, cross_start),
        (false, None) => publish_packed_stack::<_, _, M, false>(tree, branch, rows.as_slice(), start, end, position, cross_start),
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        let written = tree.written();
        assert(written == old(tree).written() + packed_ids(rows@, start as int, end as int));
        assert(written.take(old(tree).written().len() as int) =~= old(tree).written());
        assert(wrote_group(old(tree).written(), written, branch.first));
        let inputs = sibling_inputs(old(tree));
        if inputs.links.finite() && inputs.links.cost(Some(branch.first)) > 0
            && inputs.links.first(branch.parent) == Some(branch.first) {
            complete_leaf_forest(inputs, Some(branch.first), packed_ids(rows@, start as int, end as int));
        }
    }
    tree.put_packed_leaves(rows);
    true
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires start <= end <= rows.len(),
        forall|k: int| start <= k < end ==> node::unmoved(old(tree), #[trigger] rows@[k].id),
    ensures final(tree).links() == old(tree).links(), final(tree).hidden() == old(tree).hidden(),
        final(tree).plain() == old(tree).plain(),
        final(tree).written() == old(tree).written() + packed_ids(rows@, start as int, end as int),
        final(tree).rectangles() == draw_rows::<I, T, _, _>(old(tree).rectangles(), rows@.subrange(start as int, end as int),
            position, branch.origin, packed_stack_step::<I, M>(cross_start, HORIZONTAL)).0,
    no_unwind
))]
fn publish_packed_stack<I: Copy, T: ParentTarget<I>, M: StackMath, const HORIZONTAL: bool>(
    tree: &mut T, branch: &Branch<I>, rows: &[PreparedStackLeaf<I>], start: usize, end: usize,
    position: Lu, cross_start: Lu,
) {
    let mut at = start;
    let mut cursor = position;
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(packed_ids(rows@, start as int, start as int) =~= Seq::<I>::empty());
        reveal(draw_rows);
    }
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant start <= at <= end <= rows.len(),
            tree.links() == old(tree).links(),
            forall|node: I| #[trigger] tree.relative_offset(node) == old(tree).relative_offset(node),
            forall|k: int| start <= k < end ==> node::unmoved(old(tree), #[trigger] rows@[k].id),
            tree.hidden() == old(tree).hidden(), tree.plain() == old(tree).plain(),
            tree.written() == old(tree).written() + packed_ids(rows@, start as int, at as int),
            (tree.rectangles(), cursor) == draw_rows::<I, T, _, _>(old(tree).rectangles(), rows@.subrange(start as int, at as int),
                position, branch.origin, packed_stack_step::<I, M>(cross_start, HORIZONTAL)),
        decreases end - at,
    ))]
    while at < end {
        let row = rows[at];
        #[cfg(verus_keep_ghost)]
        let before = save_cursor(cursor);
        let from = M::with_margin(cursor, row.main_leading);
        cursor = M::add(from, row.advance);
        let across = M::with_margin(cross_start, row.cross_leading);
        let (left, top) = if HORIZONTAL { (from, across) } else { (across, from) };
        let [width, height] = row.size;
        let rect = [[left, M::add(left, width)], [top, M::add(top, height)]];
        #[cfg(verus_keep_ghost)]
        proof! { assert(node::unmoved(old(tree), rows@[at as int].id)); assert(tree.relative_offset(row.id) == old(tree).relative_offset(row.id)); }
        node::write_snapped(tree, row.id, rect, branch.origin, false);
        #[cfg(verus_keep_ghost)]
        proof! {
            packed_ids_push(rows@, start as int, at as int);
            let taken = rows@.subrange(start as int, at as int + 1);
            assert(taken.len() == at - start + 1);
            assert(taken.last() == row);
            assert(taken.drop_last() =~= rows@.subrange(start as int, at as int));
            let step = packed_stack_step::<I, M>(cross_start, HORIZONTAL);
            let prior = draw_rows::<I, T, _, _>(old(tree).rectangles(), taken.drop_last(), position, branch.origin, step);
            assert(prior.1 == before@);
            assert(from == adjusted::<M>(before@, row.main_leading));
            assert(across == adjusted::<M>(cross_start, row.cross_leading));
            assert(cursor == M::sum(from, row.advance));
            assert(step(row, before@) == (row.id, rect, cursor));
            reveal(draw_rows);
            assert(draw_rows::<I, T, _, _>(old(tree).rectangles(), taken, position, branch.origin, step)
                == (tree.rectangles(), cursor));
            assert((old(tree).written() + packed_ids(rows@, start as int, at as int)).push(row.id)
                =~= old(tree).written() + packed_ids(rows@, start as int, at as int + 1));
        }
        at += 1;
    }
}

#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires start <= end <= rows.len(),
        forall|k: int| start <= k < end ==> node::unmoved(old(tree), #[trigger] rows@[k].id),
    ensures final(tree).links() == old(tree).links(), final(tree).hidden() == old(tree).hidden(),
        final(tree).plain() == old(tree).plain(),
        final(tree).written() == old(tree).written() + packed_ids(rows@, start as int, end as int),
        final(tree).rectangles() == draw_rows::<I, T, _, _>(old(tree).rectangles(), rows@.subrange(start as int, end as int),
            (main_start, cross_position, Lu::ZERO), branch.origin, packed_wrap_step::<I, M>(main_start, line_spacing, HORIZONTAL)).0,
    no_unwind
))]
fn publish_packed_wrap<I: Copy, T: ParentTarget<I>, M: StackMath, const HORIZONTAL: bool>(
    tree: &mut T, branch: &Branch<I>, rows: &Vec<PreparedStackLeaf<I>>, start: usize, end: usize,
    main_start: Lu, cross_position: Lu, line_spacing: Lu,
) {
    let mut position = main_start;
    let mut cross_cursor = cross_position;
    let mut cross_start = Lu::ZERO;
    let mut at = start;
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(packed_ids(rows@, start as int, start as int) =~= Seq::<I>::empty());
        reveal(draw_rows);
    }
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant start <= at <= end <= rows.len(), tree.links() == old(tree).links(),
            forall|node: I| #[trigger] tree.relative_offset(node) == old(tree).relative_offset(node),
            forall|k: int| start <= k < end ==> node::unmoved(old(tree), #[trigger] rows@[k].id),
            tree.hidden() == old(tree).hidden(), tree.plain() == old(tree).plain(),
            tree.written() == old(tree).written() + packed_ids(rows@, start as int, at as int),
            (tree.rectangles(), (position, cross_cursor, cross_start)) == draw_rows::<I, T, _, _>(old(tree).rectangles(),
                rows@.subrange(start as int, at as int), (main_start, cross_position, Lu::ZERO), branch.origin,
                packed_wrap_step::<I, M>(main_start, line_spacing, HORIZONTAL)),
        decreases end - at,
    ))]
    while at < end {
        let row = rows[at];
        if let Some(height) = row.line_height::<M>() {
            position = main_start;
            cross_start = M::add(cross_cursor, Lu::ZERO);
            cross_cursor = M::add(cross_cursor, M::add(height, line_spacing));
        }
        let [width, height] = row.size;
        let (left, top) = if HORIZONTAL { (position, cross_start) } else { (cross_start, position) };
        let rect = [[left, M::add(left, width)], [top, M::add(top, height)]];
        position = M::add(position, row.advance);
        #[cfg(verus_keep_ghost)]
        proof! { assert(node::unmoved(old(tree), rows@[at as int].id)); assert(tree.relative_offset(row.id) == old(tree).relative_offset(row.id)); }
        node::write_snapped(tree, row.id, rect, branch.origin, false);
        #[cfg(verus_keep_ghost)]
        proof! {
            packed_ids_push(rows@, start as int, at as int);
            let taken = rows@.subrange(start as int, at as int + 1);
            assert(taken.last() == row && taken.drop_last() =~= rows@.subrange(start as int, at as int));
            reveal(draw_rows);
            assert((old(tree).written() + packed_ids(rows@, start as int, at as int)).push(row.id)
                =~= old(tree).written() + packed_ids(rows@, start as int, at as int + 1));
        }
        at += 1;
    }
}

/// Publish one prepared run without visiting its per-leaf records.
#[inline(never)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires forall|k: int| 0 <= k < ids@.len() ==> node::unmoved(old(tree), #[trigger] ids@[k]),
    ensures final(tree).links() == old(tree).links(), final(tree).hidden() == old(tree).hidden(),
        final(tree).plain() == old(tree).plain(),
        final(tree).written() == old(tree).written() + ids@,
        final(tree).rectangles() == ({
            let (main, cross): (int, int) = if X { (0, 1) } else { (1, 0) };
            let position = M::sum(branch.rect[main][0], padding[main][0]);
            let cross_start = M::sum(branch.rect[cross][0], padding[cross][0]);
            draw_rows::<I, T, _, _>(old(tree).rectangles(), ids@, position, branch.origin, uniform_step::<I, M>(cross_start, X, size, gap)).0
        }),
    no_unwind
))]
fn emit_uniform_leaves<I: Copy, T: ParentTarget<I>, M: StackMath, const X: bool>(
    tree: &mut T, ids: &[I], size: [Lu; 2], branch: &Branch<I>, padding: Edges, gap: Lu,
) {
    let (main, cross) = axes(X);
    let position = M::add(branch.rect[main][0], padding[main][0]);
    let cross_start = M::add(branch.rect[cross][0], padding[cross][0]);
    let mut cursor = position;
    let mut at = 0;
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(ids@.take(0) =~= Seq::<I>::empty());
        reveal(draw_rows);
    }
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant at <= ids.len(), tree.links() == old(tree).links(),
            forall|node: I| #[trigger] tree.relative_offset(node) == old(tree).relative_offset(node),
            forall|k: int| 0 <= k < ids@.len() ==> node::unmoved(old(tree), #[trigger] ids@[k]),
            tree.hidden() == old(tree).hidden(), tree.plain() == old(tree).plain(),
            tree.written() == old(tree).written() + ids@.take(at as int),
            (tree.rectangles(), cursor) == draw_rows::<I, T, _, _>(old(tree).rectangles(), ids@.take(at as int), position,
                branch.origin, uniform_step::<I, M>(cross_start, X, size, gap)),
        decreases ids.len() - at,
    ))]
    while at < ids.len() {
        let id = ids[at];
        let rect = M::place_start(&mut cursor, cross_start, X, size, gap);
        #[cfg(verus_keep_ghost)]
        proof! { assert(node::unmoved(old(tree), ids@[at as int])); assert(tree.relative_offset(id) == old(tree).relative_offset(id)); }
        node::write_snapped(tree, id, rect, branch.origin, false);
        #[cfg(verus_keep_ghost)]
        proof! {
            let taken = ids@.take(at as int + 1);
            assert(taken.last() == id && taken.drop_last() =~= ids@.take(at as int));
            reveal(draw_rows);
            assert(ids@.take(at as int + 1) =~= ids@.take(at as int).push(id));
        }
        at += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! { assert(ids@.take(ids.len() as int) =~= ids@); }
}

#[inline(never)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(placed =>
    requires forall|k: int| 0 <= k < rows@.len() ==> node::unmoved(old(tree), #[trigger] rows@[k]),
    ensures final(tree).links() == old(tree).links(), final(tree).hidden() == old(tree).hidden(),
        final(tree).plain() == old(tree).plain(),
        if placed {
            final(tree).written() == old(tree).written() + rows@
                && rows.len() > 0 && rows@[0] == branch.first
                && wrote_group(old(tree).written(), final(tree).written(), branch.first)
                && final(tree).rectangles() == uniform_rects::<I, T, M>(old(tree), branch, size, rows@)
        } else { final(tree).written() == old(tree).written() && final(tree).rectangles() == old(tree).rectangles() },
        !placed ==> (forall|other: I| #[trigger] final(tree).mark(other) == old(tree).mark(other)),
    no_unwind
))]
fn replay_uniform_leaves<I: Copy, T: ParentTarget<I>, M: StackMath>(
    tree: &mut T, branch: &Branch<I>, size: [Lu; 2], rows: Vec<I>,
) -> bool {
    let ParentStyle { layout, padding, flipped, contour, items, .. } = tree.parent_style(branch.parent);
    let contour = contour || items.is_some();
    let mut placed = false;
    if let ChildrenLayout::Sequence { axis, arrange: Arrange::Start, spacing, lines: None } = layout {
        if !flipped[0] && !flipped[1] && !contour && !rows.is_empty() && tree.same_packed_id(rows[0], branch.first) {
            if matches!(axis, Axis::X) {
                emit_uniform_leaves::<_, _, M, true>(tree, rows.as_slice(), size, branch, padding, spacing);
            } else {
                emit_uniform_leaves::<_, _, M, false>(tree, rows.as_slice(), size, branch, padding, spacing);
            }
            placed = true;
        }
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        if placed {
            assert(tree.written().take(old(tree).written().len() as int) =~= old(tree).written());
            assert(wrote_group(old(tree).written(), tree.written(), branch.first));
        }
    }
    tree.recycle_uniform_leaves(rows);
    placed
}

#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(placed =>
    ensures final(tree).links() == old(tree).links(), final(tree).hidden() == old(tree).hidden(),
        final(tree).plain() == old(tree).plain(),
        old(tree).plain() ==> !placed && final(tree).plain() && final(tree).hidden() == old(tree).hidden()
            && (forall|other: I| #[trigger] final(tree).mark(other) == old(tree).mark(other)),
        placed && old(tree).links().finite() && old(tree).links().cost(Some(branch.first)) > 0
            && old(tree).links().first(branch.parent) == Some(branch.first) ==>
                final(tree).written() == old(tree).written()
                    + forest_writes(sibling_inputs(old(tree)), Some(branch.first), false),
        if placed {
            let payload = old(tree).uniform_rows(branch.parent);
            &&& payload.is_some()
            &&& final(tree).written() == old(tree).written() + payload.unwrap().1
            &&& wrote_group(old(tree).written(), final(tree).written(), branch.first)
            &&& final(tree).rectangles() == uniform_rects::<I, T, M>(old(tree), branch, payload.unwrap().0, payload.unwrap().1)
        } else { final(tree).written() == old(tree).written() && final(tree).rectangles() == old(tree).rectangles() },
        !placed ==> (forall|other: I| #[trigger] final(tree).mark(other) == old(tree).mark(other)),
    no_unwind
))]
fn place_uniform_leaves<I: Copy, T: ParentTarget<I>, M: StackMath>(tree: &mut T, branch: &Branch<I>) -> bool {
    if branch.partial { return false; }
    let Some((size, rows)) = tree.take_uniform_leaves(branch.parent) else { return false; };
    #[cfg(verus_keep_ghost)]
    proof! {
        let inputs = sibling_inputs(old(tree));
        if inputs.links.finite() && inputs.links.cost(Some(branch.first)) > 0
            && inputs.links.first(branch.parent) == Some(branch.first) {
            complete_leaf_forest(inputs, Some(branch.first), rows@);
        }
    }
    replay_uniform_leaves::<_, _, M>(tree, branch, size, rows)
}

// All three shortcuts either leave the child forest to the cursor or publish it in full.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(placed =>
    requires old(tree).links().finite(), old(tree).links().cost(Some(branch.parent)) > 0,
        old(tree).links().cost(Some(branch.first)) > 0,
        old(tree).links().first(branch.parent) == Some(branch.first), !branch.partial,
    ensures final(tree).links() == old(tree).links(), final(tree).hidden() == old(tree).hidden(),
        final(tree).plain() == old(tree).plain(), old(tree).plain() ==> !placed,
        if placed {
            final(tree).written() == old(tree).written()
                + forest_writes(sibling_inputs(old(tree)), Some(branch.first), false)
        } else {
            final(tree).written() == old(tree).written()
                && (forall|other: I| #[trigger] final(tree).mark(other) == old(tree).mark(other))
        },
    no_unwind
))]
fn place_prepared_branch<I: Copy, T: ParentTarget<I>, M: StackMath>(tree: &mut T, branch: &Branch<I>) -> bool {
    if place_pair::<_, _, M>(tree, branch) { return true; }
    #[cfg(verus_keep_ghost)]
    proof! {
        forests_keep_unvisited_marks(sibling_inputs(old(tree)), sibling_inputs(tree), Some(branch.first), false);
    }
    if place_packed_leaves::<_, _, M>(tree, branch) { return true; }
    #[cfg(verus_keep_ghost)]
    proof! {
        forests_keep_unvisited_marks(sibling_inputs(old(tree)), sibling_inputs(tree), Some(branch.first), false);
    }
    place_uniform_leaves::<_, _, M>(tree, branch)
}

#[cfg(verus_keep_ghost)]
verus! {
spec fn branch_writes<I>(inputs: SiblingInputs<I>, branch: Option<Branch<I>>) -> Seq<I> {
    match branch {
        Some(branch) => forest_writes(inputs, Some(branch.first), branch.partial),
        None => Seq::empty(),
    }
}
}

#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(child =>
    requires old(tree).links().finite(), consistent_cursor(old(tree).links(), old(cursor).next),
        cursor_admitted(old(tree).links(), old(tree).hidden(), *old(cursor)),
    ensures final(tree).links() == old(tree).links(), final(tree).hidden() == old(tree).hidden(),
        final(tree).plain() == old(tree).plain(),
        cursor_admitted(final(tree).links(), final(tree).hidden(), *final(cursor)),
        !old(cursor).partial ==> (
            final(tree).written() + branch_writes(sibling_inputs(old(tree)), child)
                + forest_writes(sibling_inputs(old(tree)), final(cursor).next, false)
            == old(tree).written() + forest_writes(sibling_inputs(old(tree)), old(cursor).next, false)
        ),
        final(cursor).partial == old(cursor).partial,
        old(tree).plain() && ordinary_siblings(*old(cursor), old(cursor).partial) ==> {
            &&& final(tree).plain() && final(tree).hidden() == old(tree).hidden()
            &&& ordinary_siblings(*final(cursor), old(cursor).partial)
            &&& executed_sibling_plan(old(tree), final(tree), old(cursor).next, final(cursor).next, child, old(cursor).partial)
        },
        consistent_cursor(old(tree).links(), final(cursor).next),
        match child {
            Some(child) => old(tree).links().first(child.parent) == Some(child.first)
                && (child.partial ==> old(cursor).partial)
                && old(tree).links().cost(Some(child.first)) > 0
                && old(tree).links().cost(Some(child.first)) + old(tree).links().cost(final(cursor).next)
                    < old(tree).links().cost(old(cursor).next),
            None => final(cursor).next.is_none(),
        },
    no_unwind
))]
// The cursor's modes (a lanes grid's axis among them) make this loop's
// obligations larger than the default budget.
#[cfg_attr(verus_keep_ghost, verifier::rlimit(40))]
fn advance<I: Copy, T: ParentTarget<I>, M: StackMath + FloatBounds>(
    tree: &mut T, cursor: &mut Siblings<I, M>,
) -> Option<Branch<I>> {
    let partial = cursor.partial;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant tree.links() == old(tree).links(), tree.links().finite(),
            tree.hidden() == old(tree).hidden(), tree.plain() == old(tree).plain(),
            cursor_admitted(tree.links(), tree.hidden(), *cursor),
            !partial ==> tree.written() + forest_writes(sibling_inputs(old(tree)), cursor.next, false)
                == old(tree).written() + forest_writes(sibling_inputs(old(tree)), old(cursor).next, false),
            consistent_cursor(tree.links(), cursor.next),
            tree.links().cost(cursor.next) <= tree.links().cost(old(cursor).next),
            cursor.partial == partial, old(cursor).partial == partial,
            old(tree).plain() && ordinary_siblings(*old(cursor), partial) ==> {
                &&& tree.plain() && *cursor == *old(cursor)
                &&& sibling_inputs(tree) == sibling_inputs(old(tree))
                &&& tree.written() == old(tree).written()
            },
        decreases tree.links().cost(cursor.next),
    ))]
    loop {
        #[cfg(verus_keep_ghost)]
        let before = saved_sibling(tree);
        #[cfg(verus_keep_ghost)]
        let first = saved_next(&cursor.next);
        let branch = if partial { dispatch::<_, _, M, true>(tree, cursor) }
            else { dispatch::<_, _, M, false>(tree, cursor) };
        #[cfg(verus_keep_ghost)]
        proof! {
            let inputs = sibling_inputs(old(tree));
            if let Some(id) = first@ {
                packet_stays_in_scope(before@.0, id, partial);
            } else {
                empty_sibling_plan(before@.0, partial);
            }
            if !partial {
                packets_keep_unvisited_marks(inputs, before@.0, first@, false);
                sibling_plan_splits_forest(inputs, first@, false);
                let children = branch_writes(inputs, branch);
                let resume = forest_writes(inputs, cursor.next, false);
                assert(tree.written() + children + resume =~= before@.1 + forest_writes(inputs, first@, false));
            }
        }
        let Some(branch) = branch else { return None; };
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(tree.links().cost(Some(branch.parent)) > 0);
            assert(tree.links().first(branch.parent) == Some(branch.first));
            assert(branch.partial ==> partial);
        }
        #[cfg(verus_keep_ghost)]
        let dispatched = saved_sibling(tree);
        #[cfg(verus_keep_ghost)]
        proof! {
            if old(tree).plain() && ordinary_siblings(*old(cursor), partial) {
                let cutoff = tree.links().rank(branch.parent) + 1;
                assert(marks_from(sibling_inputs(old(tree)), dispatched@.0, cutoff));
            }
        }
        if partial || !place_prepared_branch::<_, _, M>(tree, &branch) {
            #[cfg(verus_keep_ghost)]
            proof! {
                if old(tree).plain() && ordinary_siblings(*old(cursor), partial) {
                    let cutoff = tree.links().rank(branch.parent) + 1;
                    preserved_marks(dispatched@.0, sibling_inputs(tree), cutoff);
                    marks_from_both(sibling_inputs(old(tree)), dispatched@.0, sibling_inputs(tree), cutoff, cutoff, cutoff);
                }
            }
            return Some(branch);
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            let inputs = sibling_inputs(old(tree));
            let children = forest_writes(inputs, Some(branch.first), false);
            forests_keep_unvisited_marks(inputs, dispatched@.0, Some(branch.first), false);
            assert(tree.written() == dispatched@.1 + children);
        }
    }
}

/// Traverse the real mode cursors in preorder, including branches deep enough
/// to use spill storage. Each dispatch consumes at least the published node.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires old(tree).links().finite(), old(tree).links().cost(Some(start.first)) > 0,
        old(tree).links().first(start.parent) == Some(start.first),
    ensures final(tree).links() == old(tree).links(), final(tree).hidden() == old(tree).hidden(),
        final(tree).plain() == old(tree).plain(),
        (old(tree).plain() || !start.partial) ==> final(tree).written() == old(tree).written()
            + forest_writes(sibling_inputs(old(tree)), Some(start.first), start.partial),
    no_unwind
))]
pub(crate) fn walk<I: Copy, T: ParentTarget<I>, M: StackMath + FloatBounds, V: VecMemory, const N: usize>(
    tree: &mut T, start: Branch<I>,
) {
    if place_uniform_leaves::<_, _, M>(tree, &start) { return; }
    let mut pending: WorkStack<Siblings<I, M>, N> = crate::work_stack::work_stack::<_, N, V>(V::empty());
    let mut cursor = cursor_for::<_, _, M>(tree, start);
    #[cfg(verus_keep_ghost)]
    proof! {
        empty_pending_admitted(tree.links(), tree.hidden(), pending.items(), !start.partial, old(tree).plain());
        if old(tree).plain() || !start.partial {
            let inputs = sibling_inputs(old(tree));
            assert(tree.plain() == old(tree).plain() && tree.hidden() == old(tree).hidden());
            assert(cursor.partial == start.partial);
            assert(old(tree).plain() ==> ordinary_siblings(cursor, cursor.partial));
            assert(tree.written() == old(tree).written());
            preserved_marks(inputs, sibling_inputs(tree), inputs.links.rank(start.first));
            assert(pending.items() =~= Seq::<Siblings<I, M>>::empty());
            empty_pending_scope(inputs.links, cursor, pending.items());
            let first = placement_walk::frontier(Some(cursor), pending.items());
            assert(first =~= seq![cursor]);
            assert(first.first() == cursor && first.drop_first().len() == 0);
            reveal_with_fuel(frontier_writes, 2);
            assert(frontier_writes(inputs, first) == forest_writes(inputs, Some(start.first), start.partial));
        }
    }
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant pending.valid(), tree.links().finite(), tree.links() == old(tree).links(),
            tree.plain() == old(tree).plain(), tree.hidden() == old(tree).hidden(),
            tree.links().cost(cursor.next) > 0,
            old(tree).plain() ==> ordinary_siblings(cursor, cursor.partial),
            cursor_admitted(tree.links(), tree.hidden(), cursor), !start.partial ==> !cursor.partial,
            forall |i: int| 0 <= i < pending.items().len() ==> tree.links().cost((#[trigger] pending.items()[i]).next) > 0,
            pending_admitted(tree.links(), tree.hidden(), pending.items(), !start.partial, old(tree).plain()),
            !start.partial ==> tree.written() + frontier_writes(sibling_inputs(old(tree)),
                placement_walk::frontier(Some(cursor), pending.items()))
                == old(tree).written() + forest_writes(sibling_inputs(old(tree)), Some(start.first), false),
            (old(tree).plain() && start.partial) ==> {
                &&& marks_from(sibling_inputs(old(tree)), sibling_inputs(tree), tree.links().rank(cursor.next.unwrap()))
                &&& scope_before_pending(tree.links(), cursor, pending.items())
                &&& pending_scopes(tree.links(), pending.items())
                &&& tree.written() + frontier_writes(sibling_inputs(old(tree)),
                    placement_walk::frontier(Some(cursor), pending.items()))
                    == old(tree).written() + forest_writes(sibling_inputs(old(tree)), Some(start.first), start.partial)
            },
        decreases tree.links().cost(cursor.next) + pending_cost(tree.links(), pending.items()),
    ))]
    loop {
        #[cfg(verus_keep_ghost)]
        let before = saved(tree, &pending, &cursor);
        #[cfg(verus_keep_ghost)]
        let before_write = saved_sibling(tree);
        let branch = advance::<_, _, M>(tree, &mut cursor);
        #[cfg(verus_keep_ghost)]
        let keys = saved_branch_keys(&branch);
        let child = match branch {
            Some(branch) => Some(cursor_for::<_, _, M>(tree, branch)),
            None => None,
        };
        let more = cursor.next.is_some();
        let upcoming = placement_walk::next::<_, N, V>(&mut pending, child, &cursor, more);
        #[cfg(verus_keep_ghost)]
        proof! {
            if !start.partial {
                let inputs = sibling_inputs(old(tree));
                let (previous_pending, _, previous) = before@;
                let (before_inputs, written) = before_write@;
                forests_keep_unvisited_marks(inputs, before_inputs, previous.next, false);
                forests_keep_unvisited_marks(inputs, before_inputs, cursor.next, false);
                if let Some(inside) = child {
                    forests_keep_unvisited_marks(inputs, before_inputs, inside.next, false);
                }
                replacing_forced_cursor(inputs, previous, cursor, child, previous_pending, written, tree.written());
                let next = placement_walk::frontier(upcoming, pending.items());
                assert(tree.written() + frontier_writes(inputs, next) =~=
                    old(tree).written() + forest_writes(inputs, Some(start.first), false));
                if upcoming.is_none() {
                    assert(next.len() == 0);
                    reveal(frontier_writes);
                }
            }
            if old(tree).plain() && start.partial {
                let inputs = sibling_inputs(old(tree));
                let (previous_pending, _, previous) = before@;
                let (before_inputs, written) = before_write@;
                let links = inputs.links;
                let id = previous.next.unwrap();
                assert(links.covers(id));
                let selected = sibling_writes(inputs, previous.next, previous.partial);
                packets_keep_unvisited_marks(inputs, before_inputs, previous.next, previous.partial);
                assert(selected.branch == keys@);
                packet_stays_in_scope(inputs, id, previous.partial);
                assert(tree.written() == written + selected.writes);
                replacing_cursor(inputs, previous, cursor, child, previous_pending);
                let cutoff = match selected.branch {
                    Some((parent, first, _)) => {
                        assert(links.covers(first));
                        assert(links.rank(parent) < links.rank(first) < links.limit(first));
                        links.rank(parent) + 1
                    },
                    None => links.limit(id),
                };
                assert(links.rank(id) <= cutoff <= links.limit(id));
                assert(marks_from(before_inputs, sibling_inputs(tree), cutoff));
                let next_frontier = placement_walk::frontier(upcoming, pending.items());
                assert(tree.written() + frontier_writes(inputs, next_frontier) =~=
                    old(tree).written() + forest_writes(inputs, Some(start.first), start.partial));
                assert(tree.plain() && tree.hidden() == old(tree).hidden());
                if let Some(resumed) = upcoming {
                    assert(ordinary_siblings(cursor, cursor.partial));
                    pending_scope_step(links, previous, cursor, child, resumed, previous_pending, pending.items());
                    if let Some(inside) = child {
                        assert(ordinary_siblings(inside, inside.partial));
                        assert(resumed == inside);
                        assert(cutoff <= links.rank(inside.next.unwrap()));
                        assert(links.limit(inside.next.unwrap()) <= links.limit(id));
                    } else {
                        assert(previous_pending.len() > 0 && resumed == previous_pending.last());
                        assert(previous_pending.last() == previous_pending[previous_pending.len() - 1]);
                        assert(links.limit(id) <= links.rank(resumed.next.unwrap()));
                    }
                    let rank = links.rank(resumed.next.unwrap());
                    marks_from_both(inputs, before_inputs, sibling_inputs(tree), links.rank(id), cutoff, rank);
                } else {
                    assert(next_frontier.len() == 0);
                    reveal(frontier_writes);
                    assert(tree.written() == old(tree).written() + forest_writes(inputs, Some(start.first), start.partial));
                }
            }
        }
        let Some(upcoming) = upcoming else {
            #[cfg(verus_keep_ghost)]
            proof! {
                assert((old(tree).plain() || !start.partial) ==> tree.written() == old(tree).written()
                    + forest_writes(sibling_inputs(old(tree)), Some(start.first), start.partial));
            }
            return;
        };
        #[cfg(verus_keep_ghost)]
        proof! {
            let prior = before@.0;
            pending_cost_step(tree.links(), before@.2, cursor, child, upcoming, prior, pending.items());
            pending_admission_step(tree.links(), tree.hidden(), cursor, child, upcoming, prior, pending.items(),
                !start.partial, old(tree).plain());
        }
        cursor = upcoming;
    }
}

/// Publish a subtree root before entering the checked sibling cursor loop.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires old(tree).links().finite(), old(tree).links().cost(Some(root)) > 0,
    ensures final(tree).links() == old(tree).links(),
        (old(tree).plain() || !PARTIAL) && !(old(tree).hidden())(root) ==>
            final(tree).written() == old(tree).written() + subtree_writes(sibling_inputs(old(tree)), root, PARTIAL),
        (!node::visits(old(tree).mark(root), PARTIAL) || old(tree).links().first(root).is_none())
            ==> final(tree).rectangles() == node::resulting_rectangles(old(tree), root, rect, origin, PARTIAL),
    no_unwind
))]
pub(crate) fn place_subtree<
    I: Copy, T: ParentTarget<I>, M: StackMath + FloatBounds, V: VecMemory, const N: usize, const PARTIAL: bool,
>(tree: &mut T, root: I, rect: Edges, origin: [Lu; 2]) {
    #[cfg(verus_keep_ghost)]
    proof! { assert(tree.links().covers(root)); }
    if let Some(branch) = emit::<_, _, PARTIAL>(tree, root, rect, origin) {
        #[cfg(verus_keep_ghost)]
        proof! {
            if (old(tree).plain() || !PARTIAL) && !(old(tree).hidden())(root) {
                assert(tree.links().rank(root) < tree.links().rank(branch.first));
                let rank = tree.links().rank(branch.first);
                empty_writes_before(tree.links(), rank);
                staged_marks(sibling_inputs(old(tree)), sibling_inputs(tree), Seq::empty(), Some(root), rank);
                forests_keep_unvisited_marks(sibling_inputs(old(tree)), sibling_inputs(tree), Some(branch.first), branch.partial);
            }
        }
        walk::<_, _, M, V, N>(tree, branch);
    }
}

#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(plan =>
    ensures final(tree).links() == old(tree).links(),
        final(tree).hidden() == old(tree).hidden(), final(tree).plain() == old(tree).plain(),
        final(tree).root_key() == old(tree).root_key(), final(tree).written() == old(tree).written(),
        forall|id: I| #[trigger] final(tree).mark(id) == old(tree).mark(id),
        plan.is_some() <==> !(old(tree).hidden())(old(tree).root_key()),
        old(tree).links().cost(Some(old(tree).root_key())) > 0,
        plan.is_some() ==> ({
            let root = old(tree).root_key();
            let [width, height] = old(tree).solved_size(root);
            plan.unwrap() == (root, [[Lu::ZERO, width], [Lu::ZERO, height]], old(tree).configured_scale())
        }),
    no_unwind
))]
pub(crate) fn root_plan<I: Copy, T: RootTarget<I>>(tree: &mut T) -> Option<(I, Edges, Option<crate::units::Factor>)> {
    tree.clear_scale_changed();
    let root = tree.root_id();
    if tree.disabled(root) { return None; }
    let [width, height] = tree.size(root);
    Some((root, [[Lu::ZERO, width], [Lu::ZERO, height]], tree.pixel_scale()))
}
