//! Value reads and publication for a slot whose sizing dependencies are ready.
#![allow(unexpected_cfgs)]
#[allow(unused_imports)]
use crate::units::{Factor, Lu};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg(not(verus_keep_ghost))]
use super::{cycle_rules, grid_state, sizing_requests};
#[cfg(verus_keep_ghost)]
use crate::cycles::kernel as cycle_rules;
#[cfg(verus_keep_ghost)]
use crate::grid::frame::state as grid_state;
#[cfg(verus_keep_ghost)]
use super::sizing_requests;

#[cfg(not(verus_keep_ghost))]
use crate::{placement_geometry::FloatBounds, prepare_leaf::aspect_size};
#[cfg(verus_keep_ghost)]
use crate::{placement::geometry::{FloatBounds, FloatClassification}, prepare_frame::FrameWords,
    prepare_leaf::{aspect, aspect_size}};
use crate::prepare_frame::FrameFloat;
use crate::arrangement::{Phase, arranged};
#[cfg(verus_keep_ghost)]
use crate::arrangement::{ArrangementModel, layout_reads};

use crate::declarations::{Axis, ChildrenLayout, FillUnit, GridTracks, SizeBase, LayoutParams, MainAxisCellSize, MAX_GRID_TRACKS, Size};
use crate::node_flags::NodeFlags;
#[cfg(not(verus_keep_ghost))]
use crate::flow::wrap_metrics;
#[cfg(verus_keep_ghost)]
use crate::wrap_metrics::kernel as wrap_metrics;
use cycle_rules::{Kind, N_SLOTS};
use sizing_requests::{Request, target};

#[path = "sizing_finish/intrinsic.rs"]
pub(crate) mod intrinsic;
use intrinsic::fit_content;
pub(crate) use intrinsic::{IntrinsicContent, IntrinsicRows};
#[cfg(verus_keep_ghost)]
pub(crate) use intrinsic::{IntrinsicOracle, intrinsic_content};
#[cfg(verus_keep_ghost)]
pub(crate) use intrinsic::{flow_intrinsic, flow_intrinsic_value, free_intrinsic, free_intrinsic_value,
    grid_intrinsic, grid_intrinsic_value, intrinsic_flow_word, largest_intrinsic,
    largest_intrinsic_value, measurement_requests_for, opposite_content, own_extent, stack_intrinsic,
    stack_intrinsic_value, stack_intrinsic_warnings, stack_rows};
#[cfg(verus_keep_ghost)]
use intrinsic::{intrinsic_effects_stable, measurement_inputs_stable, text_request};

#[path = "sizing_finish/arrange.rs"]
mod arrange;
use arrange::Sizing;
#[cfg(verus_keep_ghost)]
use arrange::SizingModel;

#[path = "sizing_finish/flow.rs"]
mod flow;
use flow::measure_flow;
pub(crate) use flow::{FlowAccess, FlowShareModel, measure_share};

#[path = "sizing_finish/phase.rs"]
pub(crate) mod phase;

#[cfg(verus_keep_ghost)]
use super::rules::Form;

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) enum Warning {
    MinAboveMax,
    FitContentCollapsed,
    ImpossibleFracChildren,
    NotFinite,
}

// The child declarations stay borrowed while sizing its parent's cell.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) struct ParentContext<'a> {
    pub(crate) child: &'a LayoutParams,
    pub(crate) layout: ChildrenLayout,
}

#[cfg(not(verus_keep_ghost))]
pub(crate) trait FinishModel {
    type Id: Copy + Eq;
    type Float: FrameFloat;
}

#[cfg(verus_keep_ghost)]
verus! {

pub(crate) trait FinishModel: IntrinsicOracle<Self::Id> {
    type Id: Copy + Eq;
    type Float: FrameFloat;
    spec fn topology(&self) -> sizing_requests::Topology<Self::Id>;
    spec fn ready(&self) -> Set<(Self::Id, usize)>;
    spec fn finish_layout(&self, node: Self::Id) -> LayoutParams;
    spec fn finish_flags(&self, node: Self::Id) -> NodeFlags;
    spec fn finish_values(&self, node: Self::Id) -> [Lu; N_SLOTS];
    spec fn finish_child_count(&self, node: Self::Id) -> u32;
    /// The main-axis track a grid child was assigned, before sizing.
    spec fn finish_grid_column(&self, node: Self::Id) -> u32;
    /// The cross-axis track (the row) a grid child was assigned, before sizing.
    spec fn finish_grid_row(&self, node: Self::Id) -> u32;
    /// The extent of `span` tracks from `start` (and the gaps between them)
    /// across `vertical` of a grid whose tracks there are sized by its items
    /// (`grid_content::sized_axis`), as its Final sized them.
    spec fn finish_track_span(&self, node: Self::Id, vertical: bool, start: u32, span: u16) -> Lu;
    /// A content grid's extent across `vertical` sized by its items, each
    /// flexible track `cell` per `fr` unit; under a min-content constraint
    /// when `min` (its min-content size), else a max-content one.
    spec fn finish_content_extent(&self, node: Self::Id, vertical: bool, cell: Lu, min: bool) -> Lu;
    /// A subgrid's window of its parent's tracks as the parent's Final
    /// sized them, as fixed tracks with the parent's gap: its columns, or
    /// (`rows`) its rows across its main axis. `None` unless the parent's
    /// tracks there read their items: a template of fixed and flexible
    /// tracks is the same in the subgrid's extent as in the parent's.
    spec fn finish_subgrid_window(&self, grid: Self::Id, rows: bool) -> Option<(GridTracks, Lu)>;
    spec fn finish_window(&self) -> crate::declarations::Xy<Lu>;
    /// The host's `Fit::Reflow` width for `node`'s text under `linear` in
    /// `budget` (`geometry::reflow_width` over its measured heights).
    spec fn finish_reflow(&self, node: Self::Id, linear: crate::geometry::Linear, budget: [Lu; 2]) -> Lu;
    spec fn finish_effects(&self) -> Seq<FinishEffect<Self::Id>>;
    spec fn wrap_effects(&self) -> Seq<flow::LineWrite<Self::Id>>;
    spec fn wrap_words(&self) -> Map<Self::Id, (crate::units::Word, crate::units::Word)>;
}

pub(crate) enum FinishEffect<I> {
    Warning(Request<I>, Warning),
    Publish(Request<I>, Lu),
    AssignWidthGrid(Request<I>, Lu, Lu, bool),
    ResolveTracks(Request<I>),
}

/// The axis a child is read on when its parent reads `vertical`: the other
/// one for a turned child (`sizing_requests::across`).
pub(crate) open spec fn child_vertical<A: FinishModel + ?Sized>(access: &A, vertical: bool, child: A::Id) -> bool {
    sizing_requests::across(vertical, (access.topology().turned)(child))
}

/// The axis a node reads its parent on for `slot`: the other one when the
/// node is turned.
pub(crate) open spec fn parent_vertical<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>) -> bool {
    sizing_requests::across(slot.vertical, (access.topology().turned)(slot.node))
}

/// `slot` seen from its parent: the same node and kind, on the parent's
/// axis it lies along. Everything a node reads of its parent (its Final, its
/// share and flow, its tracks, its padding) and of its own item properties
/// (margins, spans) is on this axis.
pub(crate) open spec fn parent_slot<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>) -> Request<A::Id> {
    target(slot.node, parent_vertical(access, slot), slot.kind)
}

/// The track a grid child starts at across `vertical`: its column on the
/// grid's main axis, its row across it.
pub(crate) open spec fn grid_track_of<A: FinishModel + ?Sized>(access: &A, child: A::Id, main_axis: Axis, vertical: bool) -> u32 {
    if (main_axis is Y) == vertical { access.finish_grid_column(child) } else { access.finish_grid_row(child) }
}

pub(crate) open spec fn assigns_width_grid(params: LayoutParams, axis: Axis) -> bool {
    match params.layout.arrangement {
        ChildrenLayout::Grid { main_axis, columns: MainAxisCellSize::Width(_) | MainAxisCellSize::FitWidth(_), .. } =>
            main_axis.index() == axis.index(),
        _ => false,
    }
}

pub(crate) open spec fn has_unbounded_final_inputs(params: LayoutParams, axis: Axis, fit: bool) -> bool {
    &&& sizing_requests::raw_size(params, axis.index() == 1, Kind::Min).is_none()
    &&& sizing_requests::raw_size(params, axis.index() == 1, Kind::Max).is_none()
    &&& fit == (sizing_requests::raw_size(params, axis.index() == 1, Kind::Regular)
        is Some && sizing_requests::raw_size(params, axis.index() == 1, Kind::Regular).unwrap() is FitContent)
    // A corner-avoiding node's Final is capped at its declared bound.
    &&& !params.layout.containment.avoids_corners()
    // A flex item's Final adds its share to its Regular.
    &&& !params.flexes_on(axis)
    // A ratio across a flex line takes the flexed size (`final_base`).
    &&& !(sizing_requests::raw_size(params, axis.index() == 1, Kind::Regular).unwrap() is AspectRatio
        && params.flexes_on(if axis.index() == 1 { Axis::X } else { Axis::Y }))
}

pub(crate) open spec fn permits_direct_final(params: LayoutParams, axis: Axis, flags: NodeFlags) -> bool {
    exists |fit: bool| has_unbounded_final_inputs(params, axis, fit)
        && (!fit || flags.0 & NodeFlags::flex_child(axis) == 0)
}

pub(crate) open spec fn direct_regular<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>) -> Lu {
    access.finish_values(slot.node)[cycle_rules::slot_index(slot.vertical as usize, Kind::Regular) as int]
}

pub(crate) open spec fn canonical_direct_final<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>) -> bool {
    &&& slot.kind is Final
    &&& permits_direct_final(access.finish_layout(slot.node), slot.axis(), access.finish_flags(slot.node))
    &&& !assigns_width_grid(access.finish_layout(slot.node), slot.axis())
    &&& !crate::grid_content::templated(access.finish_layout(slot.node), slot.vertical)
    &&& A::Float::finite_word(direct_regular(access, slot))
}

/// The singleton packed result of a Free intrinsic producer with no in-flow children.
pub(crate) open spec fn free_intrinsic_datum<A: FinishModel + IntrinsicOracle<A::Id> + ?Sized>(
    access: &A, slot: Request<A::Id>,
) -> Option<Seq<crate::units::Word>> {
    if free_intrinsic(access, slot) {
        Some(seq![A::Float::word(free_intrinsic_value(access, slot))])
    } else { None }
}

/// The packed result of an intrinsic main-axis Stack or Wrap request.
pub(crate) open spec fn stack_intrinsic_datum<A: FinishModel + IntrinsicOracle<A::Id> + ?Sized>(
    access: &A, slot: Request<A::Id>,
) -> Option<Seq<crate::units::Word>> {
    if stack_intrinsic(access, slot) {
        Some(seq![A::Float::word(stack_intrinsic_value(access, slot))])
    } else { None }
}

pub(crate) open spec fn form(declaration: Option<Size>) -> Option<Form> {
    match declaration {
        None => None,
        Some(size) => Some(size.dependency_form()),
    }
}

pub(crate) open spec fn key<I>(slot: Request<I>) -> (I, usize) {
    (slot.node, cycle_rules::slot_index(slot.vertical as usize, slot.kind))
}

pub(crate) open spec fn is_ready<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>) -> bool {
    access.ready().contains(key(slot))
}

pub(crate) open spec fn all_inputs_ready<I: Copy>(
    topology: sizing_requests::Topology<I>, ready: Set<(I, usize)>, slot: Request<I>,
) -> bool {
    forall |input: Request<I>| sizing_requests::inputs(topology, slot).contains(input)
        ==> #[trigger] ready.contains(key(input))
}

pub(crate) open spec fn ready_inputs<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>) -> bool {
    all_inputs_ready(access.topology(), access.ready(), slot)
}

pub(crate) open spec fn regular_present<A: FinishModel>(access: &A, slot: Request<A::Id>) -> bool {
    (access.topology().form)(target(slot.node, slot.vertical, Kind::Regular)).is_some()
}

pub(crate) open spec fn parent_inner<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>, parent: A::Id) -> Lu {
    content_extent::<A::Float>(access.finish_layout(parent), slot.axis(),
        access.finish_values(parent)[key(target(parent, slot.vertical, Kind::Final)).1 as int])
}

pub(crate) open spec fn line_extent<A: FinishModel + ?Sized>(
    access: &A, child: A::Id, phase: u32, metric: wrap_metrics::Metric,
) -> Lu {
    if phase == cycle_rules::SOLVED {
        let (share, cross) = access.wrap_words()[child];
        A::Float::decode(if metric is Share { share } else { cross })
    } else { Lu::ZERO }
}

pub(crate) open spec fn producer_phase<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>) -> u32 {
    cycle_rules::read_state(access.finish_flags(slot.node).0, key(slot).1 as u32)
}

pub(crate) open spec fn grid_track_word<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>) -> Lu {
    let values = access.finish_values(slot.node);
    if slot.vertical { values[cycle_rules::slot_index(1, Kind::Flow) as int] }
    else { values[cycle_rules::slot_index(0, Kind::EvenShare) as int] }
}

pub(crate) open spec fn grid_track<F: FrameFloat>(inner: Lu, tracks: Lu, spacing: Lu) -> GridTrack {
    let count = F::maximum(tracks, Lu::ONE);
    let gaps = F::product(spacing, F::difference(tracks, Lu::ONE));
    let cell = F::maximum(F::quotient(F::difference(inner, gaps), count), Lu::ZERO);
    GridTrack { count, cell, spacing }
}

pub(crate) open spec fn grid_span<F: FrameFloat>(grid: GridTrack, span: u16) -> Lu {
    let span = F::minimum(F::count_value(if span == 0 { 1u32 } else { span as u32 }), grid.count);
    F::sum(F::product(span, grid.cell), F::product(F::difference(span, Lu::ONE), grid.spacing))
}

/// A subgrid's columns along its main axis, from its parameters, its
/// parent's and its assigned column: the window of the parent's template
/// it spans, or as many equal tracks as its span, with the parent's gap
/// when the parent is a grid on that axis.
pub(crate) open spec fn subgrid_from(params: LayoutParams, parent: Option<LayoutParams>, column: u32) -> (GridTracks, Lu) {
    match params.layout.arrangement {
        ChildrenLayout::Grid { main_axis, spacing_x, spacing_y, .. } => {
            let own = if main_axis is Y { spacing_y } else { spacing_x };
            let span = if main_axis is Y { params.item.grid_span.y } else { params.item.grid_span.x };
            let n: nat = if span == 0 { 1 } else if span as nat > MAX_GRID_TRACKS as nat { MAX_GRID_TRACKS as nat } else { span as nat };
            match parent {
                Some(outer) => match outer.layout.arrangement {
                    ChildrenLayout::Grid { columns: MainAxisCellSize::Tracks(template), main_axis: axis, spacing_x: gx, spacing_y: gy, .. }
                        if axis.index() == main_axis.index() => {
                        let start: nat = if column as nat >= crate::grid_template::tracks_len(template) { 0 } else { column as nat };
                        (crate::grid_template::window_of(template, start, crate::grid_template::covered(template, column, span)),
                            if main_axis is Y { gy } else { gx })
                    },
                    ChildrenLayout::Grid { columns: MainAxisCellSize::Subgrid, .. } => (crate::grid_template::uniform(n), own),
                    ChildrenLayout::Grid { main_axis: axis, spacing_x: gx, spacing_y: gy, .. } if axis.index() == main_axis.index() =>
                        (crate::grid_template::uniform(n), if main_axis is Y { gy } else { gx }),
                    _ => (crate::grid_template::uniform(n), own),
                },
                None => (crate::grid_template::uniform(n), own),
            }
        },
        _ => (crate::grid_template::uniform(1), crate::units::Lu::ZERO),
    }
}

pub(crate) open spec fn subgrid_tracks<A: FinishModel + ?Sized>(access: &A, grid: A::Id) -> (GridTracks, Lu) {
    // The parent's tracks as it sized them from its items, where it does.
    match access.finish_subgrid_window(grid, false) {
        Some(window) => window,
        None => {
            let (tracks, gap) = subgrid_from(access.finish_layout(grid), match (access.topology().parent)(grid) {
                Some(parent) => Some(access.finish_layout(parent)), None => None,
            }, access.finish_grid_column(grid));
            (tracks, (gap))
        },
    }
}

/// A subgrid's rows across its main axis (`LayoutParams::subgrid_rows`),
/// from its parameters, its parent's and its assigned row: the window of
/// the parent's row template it spans with the parent's gap across, when
/// the parent is a grid on the same main axis with one; otherwise as many
/// equal tracks as it spans, with its own gap.
pub(crate) open spec fn subgrid_rows_from(params: LayoutParams, parent: Option<LayoutParams>, row: u32) -> (GridTracks, Lu) {
    match params.layout.arrangement {
        ChildrenLayout::Grid { main_axis, spacing_x, spacing_y, .. } => {
            let own = if main_axis is Y { spacing_x } else { spacing_y };
            let span = if main_axis is Y { params.item.grid_span.x } else { params.item.grid_span.y };
            let n: nat = if span == 0 { 1 } else if span as nat > MAX_GRID_TRACKS as nat { MAX_GRID_TRACKS as nat } else { span as nat };
            match parent {
                Some(outer) => match (outer.layout.arrangement, outer.layout.grid_rows) {
                    (ChildrenLayout::Grid { main_axis: axis, spacing_x: gx, spacing_y: gy, .. }, Some(template))
                        if axis.index() == main_axis.index() => {
                        let start: nat = if row as nat >= crate::grid_template::tracks_len(template) { 0 } else { row as nat };
                        (crate::grid_template::window_of(template, start, crate::grid_template::covered(template, row, span)),
                            if main_axis is Y { gx } else { gy })
                    },
                    _ => (crate::grid_template::uniform(n), own),
                },
                None => (crate::grid_template::uniform(n), own),
            }
        },
        _ => (crate::grid_template::uniform(1), crate::units::Lu::ZERO),
    }
}

pub(crate) open spec fn subgrid_rows_tracks<A: FinishModel + ?Sized>(access: &A, grid: A::Id) -> (GridTracks, Lu) {
    match access.finish_subgrid_window(grid, true) {
        Some(window) => window,
        None => {
            let (tracks, gap) = subgrid_rows_from(access.finish_layout(grid), match (access.topology().parent)(grid) {
                Some(parent) => Some(access.finish_layout(parent)), None => None,
            }, access.finish_grid_row(grid));
            (tracks, (gap))
        },
    }
}

/// The child's extent uses the same physical parent records as the native read.
/// A transformed node's is its budget's maximal-area box (`transformed_extent`).
pub(crate) open spec fn parent_extent<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>, fill: bool) -> Lu {
    if (access.topology().transformed)(slot.node) { transformed_extent(access, slot) }
    else { parent_extent_in(access, parent_slot(access, slot), fill) }
}

pub(crate) open spec fn axis_of(vertical: bool) -> Axis {
    if vertical { Axis::Y } else { Axis::X }
}

/// A transformed node's budget along `vertical` (`GEOMETRY.md` §2.3): its
/// parent's content box there, less its margins unless it is free-placed;
/// the viewport at the root. Not its cell or line: a transform's footprint
/// is placed as one item.
pub(crate) open spec fn budget_on<A: FinishModel + ?Sized>(access: &A, node: A::Id, vertical: bool) -> Lu {
    match (access.topology().parent)(node) {
        None => viewport_extent(access, axis_of(vertical)),
        Some(parent) => {
            let params = access.finish_layout(node);
            let inner = parent_inner(access, target(node, vertical, Kind::Final), parent);
            if params.item.free_placement { inner }
            else { subtract_margins::<A::Float>(inner, margin_pair::<A::Float>(params, axis_of(vertical))) }
        },
    }
}

/// A transformed node's local extent along `slot`'s axis that its Fill and
/// fractions read: the maximal-area box whose footprint fits its budget
/// (`geometry::fit_budget`).
pub(crate) open spec fn transformed_extent<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>) -> Lu {
    let params = access.finish_layout(slot.node);
    let transform = params.node.transform.unwrap();
    let budget = [budget_on(access, slot.node, false), budget_on(access, slot.node, true)];
    let size = crate::geometry::fitted::<A::Float>(params.node.outline, transform, crate::geometry::aspect_of(&params), budget);
    // Reflowed text: its width is the host's (`Fit::Reflow`).
    if !slot.vertical && transform.fit is Reflow { access.finish_reflow(slot.node, transform.linear, budget) }
    else if slot.vertical { size[1] } else { size[0] }
}

/// `parent_extent` for `slot` already on its parent's axis.
pub(crate) open spec fn parent_extent_in<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>, fill: bool) -> Lu {
    match (access.topology().parent)(slot.node) {
        None => viewport_extent(access, slot.axis()),
        Some(parent) => {
            let params = access.finish_layout(slot.node);
            let layout = access.finish_layout(parent).layout.arrangement;
            let inner = parent_inner(access, slot, parent);
            // Out of the flow, a Fill is its parent's content box less its
            // margins, as in the flow (CSS: an absolutely positioned box
            // between opposite insets).
            if params.item.free_placement {
                if fill { subtract_margins::<A::Float>(inner, margin_pair::<A::Float>(params, slot.axis())) } else { inner }
            } else {
                let reads = layout_reads(layout, Phase::Allocate, slot.vertical);
                // Its line's extent, or its budget from the parent's box
                // as the parent's arrangement gives it.
                let available = if reads.line {
                    let phase = producer_phase(access, target(parent, slot.vertical, Kind::Flow));
                    line_extent(access, slot.node, phase, wrap_metrics::Metric::Cross)
                } else {
                    arranged(&layout).budget_value(access, slot, parent, inner)
                };
                if fill && reads.margins {
                    subtract_margins::<A::Float>(available, margin_pair::<A::Float>(params, slot.axis()))
                } else { available }
            }
        },
    }
}

/// Where a grid item sits along `slot`'s axis, for its cell's extension.
pub(crate) open spec fn grid_cell<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>, main_axis: Axis, count: Option<Lu>) -> crate::geometry::GridCell {
    let params = access.finish_layout(slot.node);
    crate::geometry::GridCell {
        along: grid_track_of(access, slot.node, main_axis, slot.vertical),
        span: if slot.vertical { params.item.grid_span.y } else { params.item.grid_span.x },
        count,
        across: grid_track_of(access, slot.node, main_axis, !slot.vertical),
        span_across: if slot.vertical { params.item.grid_span.x } else { params.item.grid_span.y },
    }
}

/// A per-cell grid's item's extent along `slot`'s axis: its cell's
/// `extent`, extended toward the box sides its cell is on
/// (`geometry::cell_extensions`, `GEOMETRY.md` §4); `count` is the axis's
/// track count where it is exact. It reads the grid's parameters and Final
/// there, and the item's cell, which the item's extent reads already.
pub(crate) open spec fn extended<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>, parent: A::Id, extent: Lu, count: Option<Lu>) -> Lu {
    let p = access.finish_layout(parent);
    if p.per_cell_grid() {
        let main_axis = match p.layout.arrangement { ChildrenLayout::Grid { main_axis, .. } => main_axis, _ => Axis::X };
        let outer = access.finish_values(parent)[key(target(parent, slot.vertical, Kind::Final)).1 as int];
        A::Float::sum(extent, <A::Float as crate::geometry::ShapeModel>::cell_extension_value(crate::geometry::shape_fields(p), outer, slot.vertical,
            grid_cell(access, slot, main_axis, count)))
    } else { extent }
}

/// The share of `slot`'s line: its stack's `EvenShare`, or in a wrap its
/// own line's.
pub(crate) open spec fn line_share<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>, parent: A::Id) -> Lu {
    let share = target(parent, parent_vertical(access, slot), Kind::EvenShare);
    if access.finish_flags(parent).0 & NodeFlags::WRAP_CONTAINER == 0 {
        access.finish_values(parent)[key(share).1 as int]
    } else {
        line_extent(access, slot.node, producer_phase(access, share), wrap_metrics::Metric::Share)
    }
}

pub(crate) open spec fn shared_fill_extent<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>, parent: A::Id) -> Lu {
    let value = line_share(access, slot, parent);
    // A line of flex items shares a negative amount when it shrinks; a
    // `Fill` child then keeps nothing.
    crate::units::apportioned(Factor(A::Float::maximum(value, Lu::ZERO).0), access.finish_layout(slot.node).item.fill_weight)
}

pub(crate) open spec fn scalar_declaration<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>) -> Option<Size> {
    if !(slot.kind is Regular || slot.kind is Min || slot.kind is Max) { None } else {
        let flags = access.finish_flags(slot.node);
        sizing_requests::resolved_size(access.finish_layout(slot.node), slot.vertical, slot.kind)
    }
}

/// The scalar declaration reads its physical inputs before publishing a size.
pub(crate) open spec fn declared_scalar<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>) -> Option<Lu> {
    match scalar_declaration(access, slot) {
        Some(Size::Pixels(px)) => Some((px)),
        Some(Size::AspectRatio(ratio)) => Some(aspect::<A::Float>(slot.axis(),
            access.finish_values(slot.node)[key(sizing_requests::ratio_source(access.topology(), slot)).1 as int], ratio)),
        Some(Size::Frac(fraction)) => Some(crate::units::scaled(parent_extent(access, slot, false), fraction)),
        Some(Size::Fill) => Some(match (access.topology().stack_parent)(slot) {
            Some(parent) if !(access.topology().transformed)(slot.node) => shared_fill_extent(access, slot, parent),
            _ => parent_extent(access, slot, true),
        }),
        _ => None,
    }
}

pub(crate) open spec fn scalar_effects_stable<A: FinishModel + ?Sized>(before: &A, after: &A) -> bool {
    &&& intrinsic_effects_stable(before, after)
    &&& after.measurement_requests() == before.measurement_requests()
}

pub(crate) open spec fn viewport_extent<A: FinishModel + ?Sized>(access: &A, axis: Axis) -> Lu {
    if axis is X { access.finish_window().x } else { access.finish_window().y }
}

pub(crate) open spec fn reads_parent_extent<A: FinishModel + ?Sized>(
    access: &A, slot: Request<A::Id>,
) -> bool {
    match (access.topology().form)(slot) {
        Some(Form::Fraction) => true,
        Some(Form::Fill) => (access.topology().stack_parent)(slot).is_none() || (access.topology().transformed)(slot.node),
        _ => false,
    }
}

pub(crate) open spec fn wrap_cross<I>(context: ParentContext, slot: Request<I>) -> bool {
    !context.child.item.free_placement && layout_reads(context.layout, Phase::Allocate, slot.vertical).line
}

/// Whether `child` is its parent's first or last in-flow child.
pub(crate) open spec fn edge_item<I>(topology: sizing_requests::Topology<I>, parent: I, child: I) -> bool {
    let rows = (topology.children)(parent);
    exists |i: int| 0 <= i < rows.len() && #[trigger] rows[i].node == child && rows[i].in_flow
        && ((forall |j: int| 0 <= j < i ==> !(#[trigger] rows[j]).in_flow)
            || (forall |j: int| i < j < rows.len() ==> !(#[trigger] rows[j]).in_flow))
}

/// Whether one of `node`'s in-flow children has a negative margin along
/// `axis` (`Margin::pulls`): it can pull a sibling past where box spacing
/// puts it, out of the band per-item avoidance assumes.
pub(crate) open spec fn pulled<A: FinishModel + ?Sized>(access: &A, node: A::Id, axis: Axis) -> bool {
    let rows = flow_params(access, node);
    exists|j: int| 0 <= j < rows.len() && #[trigger] rows[j] is Some && {
        let m = if axis is X { rows[j]->Some_0.item.margin.x } else { rows[j]->Some_0.item.margin.y };
        m[0].pulls() || m[1].pulls()
    }
}

/// A sequence's middle item on its cross axis, under per-item corner
/// avoidance: its extent there is its parent's middle-item region
/// (`geometry::item_region`), which reads only the parent's Final there and
/// its parameters.
pub(crate) open spec fn middle_item<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>, parent: A::Id) -> bool {
    let p = access.finish_layout(parent);
    &&& p.layout.containment is AvoidCornersPerItem
    &&& !access.finish_layout(slot.node).item.free_placement
    &&& match p.layout.arrangement {
        ChildrenLayout::Sequence { axis, lines: None, .. } => axis.index() != slot.axis().index() && !pulled(access, parent, axis),
        _ => false,
    }
    &&& !edge_item(access.topology(), parent, slot.node)
}

/// A middle item's cross extent: its parent's cross Final less the
/// middle-item insets (`geometry::item_region`).
pub(crate) open spec fn item_extent<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>, parent: A::Id) -> Lu {
    let same = access.finish_values(parent)[key(target(parent, slot.vertical, Kind::Final)).1 as int];
    <A::Float as crate::geometry::ShapeModel>::item_region_value(crate::geometry::shape_fields(access.finish_layout(parent)), same, slot.vertical)
}

pub(crate) open spec fn grid_other_axis<I>(context: ParentContext, slot: Request<I>) -> bool {
    !context.child.item.free_placement && layout_reads(context.layout, Phase::Allocate, slot.vertical).across
}

proof fn read_dependency<A: FinishModel>(access: &A, slot: Request<A::Id>, input: Request<A::Id>)
    requires ready_inputs(access, slot), sizing_requests::inputs(access.topology(), slot).contains(input),
    ensures is_ready(access, input),
{
    assert(is_ready(access, input));
}

pub(crate) open spec fn is_intrinsic<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>) -> bool {
    &&& slot.kind is Regular || slot.kind is Min || slot.kind is Max
    &&& (access.topology().form)(slot) == Some(Form::Intrinsic)
}

proof fn intrinsic_constraint_is_ready<A: FinishModel>(access: &A, slot: Request<A::Id>)
    requires is_intrinsic(access, slot), ready_inputs(access, slot), (access.topology().intrinsic_other)(slot),
    ensures is_ready(access, sizing_requests::constraint_source(access.topology(), slot)),
{
    let other = sizing_requests::constraint_source(access.topology(), slot);
    let inputs = sizing_requests::inputs(access.topology(), slot);
    assert(inputs.len() > 0 && inputs[inputs.len() - 1] == other);
    read_dependency(access, slot, other);
}

proof fn is_final_input<A: FinishModel>(access: &A, slot: Request<A::Id>, kind: Kind)
    requires slot.kind is Final, kind is Regular || kind is Min || kind is Max,
        (access.topology().form)(target(slot.node, slot.vertical, kind)).is_some(),
    ensures sizing_requests::inputs(access.topology(), slot).contains(target(slot.node, slot.vertical, kind)),
{
    reveal_with_fuel(sizing_requests::declaration_prefix, 4);
    let order = cycle_rules::declaration_order(Kind::Regular, Kind::Min, Kind::Max);
    assert(order@[0] == Kind::Regular && order@[1] == Kind::Min && order@[2] == Kind::Max);
    let regular = target(slot.node, slot.vertical, Kind::Regular);
    let min = target(slot.node, slot.vertical, Kind::Min);
    let max = target(slot.node, slot.vertical, Kind::Max);
    let form = access.topology().form;
    let prefix = sizing_requests::declaration_prefix(access.topology(), slot, false, 1);
    let through_min = sizing_requests::declaration_prefix(access.topology(), slot, false, 2);
    let declared = sizing_requests::declaration_prefix(access.topology(), slot, false, 3);
    let all = sizing_requests::inputs(access.topology(), slot);
    // Its declarations come first; its content inputs, chain input, line
    // share and ratio input follow.
    let head = sizing_requests::chained(access.topology(), slot, declared + sizing_requests::content_inputs(access.topology(), slot));
    let tail = sizing_requests::flex_input(access.topology(), slot) + sizing_requests::ratio_final_input(access.topology(), slot);
    assert(all == head + tail);
    assert forall|i: int| 0 <= i < declared.len() implies #[trigger] all[i] == declared[i] by {
        assert(head[i] == declared[i]);
    }
    assert(prefix == if form(regular).is_some() { Seq::<Request<A::Id>>::empty().push(regular) } else { Seq::empty() });
    assert(through_min == if form(min).is_some() { prefix.push(min) } else { prefix });
    assert(declared == if form(max).is_some() { through_min.push(max) } else { through_min });
    let wanted = if kind is Regular { 0 } else if kind is Min { prefix.len() as int } else { through_min.len() as int };
    assert(0 <= wanted < declared.len());
    assert(declared[wanted] == target(slot.node, slot.vertical, kind));
    assert(all[wanted] == declared[wanted]);
}

/// A flex item's Final reads its line's share: its last input.
proof fn flex_share_input<A: FinishModel>(access: &A, slot: Request<A::Id>, parent: A::Id)
    requires slot.kind is Final, (access.topology().flex_parent)(slot) == Some(parent),
    ensures sizing_requests::inputs(access.topology(), slot).contains(
        target(parent, sizing_requests::across(slot.vertical, (access.topology().turned)(slot.node)), Kind::EvenShare)),
{
    let t = access.topology();
    let share = target(parent, sizing_requests::across(slot.vertical, (t.turned)(slot.node)), Kind::EvenShare);
    let base = sizing_requests::chained(t, slot, sizing_requests::declaration_prefix(t, slot, false, 3) + sizing_requests::content_inputs(t, slot));
    let all = sizing_requests::inputs(t, slot);
    assert(sizing_requests::flex_input(t, slot) == seq![share]);
    assert(all == base + seq![share] + sizing_requests::ratio_final_input(t, slot));
    assert(all[base.len() as int] == share);
}

proof fn ratio_final_read<A: FinishModel>(access: &A, slot: Request<A::Id>)
    requires slot.kind is Final, sizing_requests::ratio_across_flex(access.topology(), slot),
    ensures sizing_requests::inputs(access.topology(), slot).contains(target(slot.node, !slot.vertical, Kind::Final)),
{
    let t = access.topology();
    let other = target(slot.node, !slot.vertical, Kind::Final);
    let base = sizing_requests::chained(t, slot, sizing_requests::declaration_prefix(t, slot, false, 3) + sizing_requests::content_inputs(t, slot))
        + sizing_requests::flex_input(t, slot);
    let all = sizing_requests::inputs(t, slot);
    assert(sizing_requests::ratio_final_input(t, slot) == seq![other]);
    assert(all == base + seq![other]);
    assert(all[base.len() as int] == other);
}

} // verus!

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) trait FinishAccess: FinishModel {
    #[cfg_attr(verus_keep_ghost, verus_spec(size =>
        ensures form(size) == (self.topology().form)(slot),
            size == sizing_requests::resolved_size(self.finish_layout(slot.node), slot.vertical, slot.kind),
            slot.kind is Regular ==> size.is_some(),
        no_unwind
    ))]
    fn declaration(&self, slot: Request<Self::Id>) -> Option<Size>;

    // The record words are initialized in every phase. Computed-size routing
    // additionally establishes request readiness for each semantic read.
    #[cfg_attr(verus_keep_ghost, verus_spec(words => ensures *words == self.finish_values(slot.node), no_unwind))]
    fn words(&self, slot: Request<Self::Id>) -> &[Lu; N_SLOTS];

    #[cfg_attr(verus_keep_ghost, verus_spec(parent =>
        ensures parent == (self.topology().stack_parent)(slot),
        no_unwind
    ))]
    fn stack_parent(&self, slot: Request<Self::Id>) -> Option<Self::Id>;

    /// The stack parent whose share a flex item takes (`Topology::flex_parent`).
    #[cfg_attr(verus_keep_ghost, verus_spec(parent =>
        ensures parent == (self.topology().flex_parent)(slot),
            parent is Some ==> self.finish_layout(slot.node).flexes_on(slot.axis()),
        no_unwind
    ))]
    fn flex_parent(&self, slot: Request<Self::Id>) -> Option<Self::Id>;

    #[cfg_attr(verus_keep_ghost, verus_spec(params => ensures *params == self.finish_layout(node), no_unwind))]
    fn params(&self, node: Self::Id) -> &LayoutParams;

    /// Whether `node` is turned (`sizing_requests::across`), as the
    /// dispatcher's topology says.
    #[cfg_attr(verus_keep_ghost, verus_spec(turned => ensures turned == (self.topology().turned)(node), no_unwind))]
    fn turned(&self, node: Self::Id) -> bool;

    /// Whether `node` has a layout transform, as the dispatcher's topology
    /// says (`forms_match` ties it to the parameters).
    #[cfg_attr(verus_keep_ghost, verus_spec(transformed =>
        ensures transformed == (self.topology().transformed)(node),
            transformed == self.finish_layout(node).node.transform is Some,
        no_unwind
    ))]
    fn transformed(&self, node: Self::Id) -> bool;

    /// Whether one of `node`'s in-flow children has a negative margin along
    /// `axis` (`pulled`).
    #[cfg_attr(verus_keep_ghost, verus_spec(pulls => ensures pulls == pulled(self, node, axis), no_unwind))]
    fn pulled(&self, node: Self::Id, axis: Axis) -> bool;

    /// Whether `child` is `parent`'s first or last in-flow child (`edge_item`).
    #[cfg_attr(verus_keep_ghost, verus_spec(edge => ensures edge == edge_item(self.topology(), parent, child), no_unwind))]
    fn edge_item(&self, parent: Self::Id, child: Self::Id) -> bool;

    /// `Fit::Reflow`'s width for `node`'s text (`finish_reflow`): the host
    /// measures the text's heights, which no slot's inputs record.
    #[cfg_attr(verus_keep_ghost, verus_spec(width =>
        ensures width == old(self).finish_reflow(node, linear, budget),
            final(self).topology() == old(self).topology(), final(self).ready() == old(self).ready(),
            final(self).finish_window() == old(self).finish_window(),
            forall |n: Self::Id| #[trigger] final(self).finish_layout(n) == old(self).finish_layout(n),
            scalar_effects_stable(old(self), final(self)),
        no_unwind
    ))]
    fn reflow_width(&mut self, node: Self::Id, linear: crate::geometry::Linear, budget: [Lu; 2]) -> Lu;

    #[cfg_attr(verus_keep_ghost, verus_spec(flags => ensures flags == self.finish_flags(node), no_unwind))]
    fn flags(&self, node: Self::Id) -> NodeFlags;

    #[cfg_attr(verus_keep_ghost, verus_spec(words =>
        ensures (words[0], words[1]) == self.wrap_words()[node],
        no_unwind
    ))]
    fn line_words(&self, node: Self::Id) -> &[crate::units::Word; 2];

    #[cfg_attr(verus_keep_ghost, verus_spec(parent =>
        ensures parent == (self.topology().parent)(node),
        no_unwind
    ))]
    fn parent(&self, node: Self::Id) -> Option<Self::Id>;

    #[cfg_attr(verus_keep_ghost, verus_spec(context =>
        ensures wrap_cross(context, parent_slot(self, slot)) == (self.topology().parent_flow)(slot, parent),
            grid_other_axis(context, parent_slot(self, slot)) == (self.topology().parent_other)(slot, parent),
            *context.child == self.finish_layout(slot.node),
            context.layout == self.finish_layout(parent).layout.arrangement,
        no_unwind
    ))]
    fn parent_context(&self, slot: Request<Self::Id>, parent: Self::Id) -> ParentContext<'_>;

    #[cfg_attr(verus_keep_ghost, verus_spec(extent =>
        ensures extent == viewport_extent(old(self), axis),
            final(self).topology() == old(self).topology(), final(self).ready() == old(self).ready(),
            final(self).finish_window() == old(self).finish_window(),
            forall |n: Self::Id, l: crate::geometry::Linear, b: [Lu; 2]|
                #[trigger] final(self).finish_reflow(n, l, b) == old(self).finish_reflow(n, l, b),
            scalar_effects_stable(old(self), final(self)),
        no_unwind
    ))]
    fn window_extent(&mut self, axis: Axis) -> Lu;

    #[cfg_attr(verus_keep_ghost, verus_spec(count => ensures count == self.finish_child_count(node), no_unwind))]
    fn placed_child_count(&self, node: Self::Id) -> u32;

    #[cfg_attr(verus_keep_ghost, verus_spec(column => ensures column == self.finish_grid_column(node), no_unwind))]
    fn grid_column(&self, node: Self::Id) -> u32;

    /// The track across the main axis (the row) a grid child was assigned.
    #[cfg_attr(verus_keep_ghost, verus_spec(row => ensures row == self.finish_grid_row(node), no_unwind))]
    fn grid_row(&self, node: Self::Id) -> u32;

    /// The extent of `span` tracks from `start` across `vertical` of grid
    /// `node`, as its Final sized them.
    #[cfg_attr(verus_keep_ghost, verus_spec(extent => ensures extent == self.finish_track_span(node, vertical, start, span), no_unwind))]
    fn track_span(&self, node: Self::Id, vertical: bool, start: u32, span: u16) -> Lu;

    /// Grid `node`'s extent across `vertical` from what its items contribute.
    #[cfg_attr(verus_keep_ghost, verus_spec(extent => ensures extent == self.finish_content_extent(node, vertical, cell, min), no_unwind))]
    fn content_extent(&self, node: Self::Id, vertical: bool, cell: Lu, min: bool) -> Lu;

    /// Subgrid `grid`'s window of its parent's item-sized tracks, as sized
    /// (`finish_subgrid_window`).
    #[cfg_attr(verus_keep_ghost, verus_spec(window => ensures window == self.finish_subgrid_window(grid, rows), no_unwind))]
    fn subgrid_window(&self, grid: Self::Id, rows: bool) -> Option<(GridTracks, Lu)>;

    /// What contour spacing saves `node`'s content along `axis` (`contour_saving`).
    #[cfg_attr(verus_keep_ghost, verus_spec(saving => ensures saving == contour_saving(self, node, axis), no_unwind))]
    fn contour_saving(&self, node: Self::Id, axis: Axis) -> Lu;

    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_spec(gaps => ensures gaps == declared_gaps(self, node, axis), no_unwind))]
    fn stack_gaps(&self, node: Self::Id, axis: Axis) -> Lu {
        let layout = self.params(node).layout.arrangement;
        let ChildrenLayout::Sequence { axis: main, spacing, .. } = layout else {
            return Lu::ZERO;
        };
        if main.index() != axis.index() { return Lu::ZERO; }
        stack_gap_total::<Self::Float>(spacing, self.placed_child_count(node))
    }

    #[cfg_attr(verus_keep_ghost, verus_spec(result => ensures result == margin_pair::<Self::Float>(*params, axis), no_unwind))]
    fn margins(params: &LayoutParams, axis: Axis) -> [Lu; 2];

    #[cfg_attr(verus_keep_ghost, verus_spec(
        ensures final(self).topology() == old(self).topology(), final(self).ready() == old(self).ready(),
            final(self).finish_effects() == old(self).finish_effects().push(FinishEffect::Warning(slot, warning)),
            final(self).measurement() == old(self).measurement(),
            final(self).measurement_requests() == old(self).measurement_requests(),
            final(self).wrap_effects() == old(self).wrap_effects(),
            final(self).wrap_words() == old(self).wrap_words(),
            forall |node: Self::Id| #[trigger] final(self).finish_child_count(node) == old(self).finish_child_count(node),
            forall |node: Self::Id| #[trigger] final(self).finish_values(node) == old(self).finish_values(node),
            forall |node: Self::Id| #[trigger] final(self).finish_flags(node) == old(self).finish_flags(node),
            forall |node: Self::Id| #[trigger] final(self).finish_layout(node) == old(self).finish_layout(node),
        no_unwind
    ))]
    fn warn(&mut self, slot: Request<Self::Id>, warning: Warning);
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(value =>
    requires is_ready(access, slot),
    ensures value == access.finish_values(slot.node)[key(slot).1 as int],
    no_unwind
))]
fn read<A: FinishAccess>(access: &A, slot: Request<A::Id>) -> Lu {
    cycle_rules::read_slot(access.words(slot), slot.vertical as usize, slot.kind)
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(tracks => ensures tracks == grid_track_word(access, slot), no_unwind))]
fn grid_tracks<A: FinishAccess + ?Sized>(access: &A, slot: Request<A::Id>) -> Lu {
    let kind = if slot.vertical { Kind::Flow } else { Kind::EvenShare };
    access.words(slot)[crate::node_flags::slot_index(slot.axis(), kind)]
}

#[cfg(verus_keep_ghost)]
verus! {
pub(crate) open spec fn margin_pair<F: FrameFloat>(params: LayoutParams, axis: Axis) -> [Lu; 2] {
    let margins = if axis is X { params.item.margin.x } else { params.item.margin.y };
    [F::margin_value(margins[0]), F::margin_value(margins[1])]
}

pub(crate) open spec fn gap_extent<F: FrameFloat>(spacing: Lu, count: u32) -> Lu {
    F::product(spacing, F::maximum(F::difference(F::count_value(count), Lu::ONE), Lu::ZERO))
}

pub(crate) open spec fn declared_gaps<A: FinishModel + ?Sized>(access: &A, node: A::Id, axis: Axis) -> Lu {
    match access.finish_layout(node).layout.arrangement {
        ChildrenLayout::Sequence { axis: main, spacing, .. } =>
            if main.index() == axis.index() { gap_extent::<A::Float>((spacing), access.finish_child_count(node)) }
            else { Lu::ZERO },
        _ => Lu::ZERO,
    }
}

/// `node`'s children's parameters in order, `None` for those out of flow.
pub(crate) open spec fn flow_params<A: FinishModel + ?Sized>(access: &A, node: A::Id) -> Seq<Option<LayoutParams>> {
    (access.topology().children)(node).map_values(|c: sizing_requests::Child<A::Id>|
        if c.in_flow { Some(access.finish_layout(c.node)) } else { None })
}

/// What contour spacing saves `node`'s content along `axis`
/// (`geometry::contour_saving`): read from its parameters and its in-flow
/// children's, which its stack rows read already.
pub(crate) open spec fn contour_saving<A: FinishModel + ?Sized>(access: &A, node: A::Id, axis: Axis) -> Lu {
    <A::Float as crate::geometry::ShapeModel>::contour_saving_value(crate::geometry::shape_fields(access.finish_layout(node)), axis, crate::geometry::child_shapes(flow_params(access, node)))
}

/// The gaps a sequence's content counts along `axis`: its declared gaps,
/// less what contour spacing saves (`GEOMETRY.md` §5).
pub(crate) open spec fn content_gaps<A: FinishModel + ?Sized>(access: &A, node: A::Id, axis: Axis) -> Lu {
    let gaps = declared_gaps(access, node, axis);
    if access.finish_layout(node).layout.contour_spacing { A::Float::difference(gaps, contour_saving(access, node, axis)) } else { gaps }
}

pub(crate) open spec fn pad_extent<F: FrameFloat>(params: LayoutParams, axis: Axis) -> Lu {
    let pads = if axis is X { params.rules.padding.x } else { params.rules.padding.y };
    F::sum((pads[0]), (pads[1]))
}

pub(crate) open spec fn inner_extent<F: FrameFloat>(size: Lu, padding: Lu) -> Lu {
    let extent = F::difference(size, padding);
    if crate::units::word_positive(F::word(extent)) { extent } else { Lu::ZERO }
}

pub(crate) open spec fn inherent_extent<F: FrameFloat>(children: Lu, own: Lu, gaps: Lu, padding: Lu) -> Lu {
    F::sum(F::sum(F::maximum(children, own), gaps), padding)
}

/// The node's padding along `axis`, start and end.
pub(crate) open spec fn pad_pair(params: LayoutParams, axis: Axis) -> [Lu; 2] {
    if axis is X { params.rules.padding.x } else { params.rules.padding.y }
}

/// A node's content region along `axis` at an outer extent `outer`: less its
/// padding, or its outline's insets when it avoids its corners
/// (`GEOMETRY.md` §4, `geometry::region`).
pub(crate) open spec fn content_extent<F: FrameFloat>(params: LayoutParams, axis: Axis, outer: Lu) -> Lu {
    if params.layout.containment.avoids_corners() { F::region_value(crate::geometry::shape_fields(params), outer, axis is Y) }
    else { inner_extent::<F>(outer, pad_extent::<F>(params, axis)) }
}

/// A content-sized node's extent along `axis`: its content (the larger of
/// its children and its own, plus gaps) with its padding, or the least
/// extent whose region holds it when it avoids its corners (`geometry::contain`).
pub(crate) open spec fn inherent_outer<F: FrameFloat>(params: LayoutParams, axis: Axis, children: Lu, own: Lu, gaps: Lu) -> Lu {
    if params.layout.containment.avoids_corners() {
        F::contain_value(crate::geometry::shape_fields(params), F::sum(F::maximum(children, own), gaps), axis is Y)
    } else { inherent_extent::<F>(children, own, gaps, pad_extent::<F>(params, axis)) }
}

pub(crate) open spec fn subtract_margins<F: FrameFloat>(size: Lu, margins: [Lu; 2]) -> Lu {
    let margin = F::sum(margins[0], margins[1]);
    if crate::units::word_zero(F::word(margin)) { size } else { inner_extent::<F>(size, margin) }
}
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
pub(crate) fn padding(params: &LayoutParams, axis: Axis) -> Lu {
    #[cfg(not(verus_keep_ghost))]
    { padding_for::<crate::placement_geometry::RustFloat>(params, axis) }
    // Verified callers read `padding_for::<F>`; this stand-in has its shape.
    #[cfg(verus_keep_ghost)]
    {
        let _ = (params, axis);
        Lu::ZERO
    }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(value => ensures value == pad_extent::<F>(*params, axis), no_unwind))]
pub(crate) fn padding_for<F: FrameFloat>(params: &LayoutParams, axis: Axis) -> Lu {
    let [start, end] = *params.rules.padding.component(axis);
    F::add(start, end)
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(gaps => ensures gaps == gap_extent::<F>(spacing, count), no_unwind))]
pub(crate) fn stack_gap_total<F: FrameFloat>(spacing: Lu, count: u32) -> Lu {
    let gap_count = F::max(F::subtract(F::from_count(count), Lu::ONE), Lu::ZERO);
    F::multiply(spacing, gap_count)
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(value => ensures value == inner_extent::<F>(size, padding), no_unwind))]
pub(crate) fn inner<F: FrameFloat>(size: Lu, padding: Lu) -> Lu {
    let extent = F::subtract(size, padding);
    if F::positive(extent) { extent } else { Lu::ZERO }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(value => ensures value == subtract_margins::<F>(size, margins), no_unwind))]
pub(crate) fn inside_margins<F: FrameFloat>(size: Lu, margins: [Lu; 2]) -> Lu {
    let [start, end] = margins;
    let margin = F::add(start, end);
    if F::is_zero(margin) { size } else { inner::<F>(size, margin) }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(value => ensures value == inherent_extent::<F>(children, own, gaps, padding), no_unwind))]
pub(crate) fn intrinsic_extent<F: FrameFloat>(children: Lu, own: Lu, gaps: Lu, padding: Lu) -> Lu {
    F::add(F::add(F::max(children, own), gaps), padding)
}

/// `content_gaps`.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(gaps => ensures gaps == content_gaps(access, node, axis), no_unwind))]
pub(crate) fn content_gaps_of<A: FinishAccess + ?Sized>(access: &A, node: A::Id, axis: Axis) -> Lu {
    let gaps = access.stack_gaps(node, axis);
    if access.params(node).layout.contour_spacing { A::Float::subtract(gaps, access.contour_saving(node, axis)) } else { gaps }
}

/// `content_extent`.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(value => ensures value == content_extent::<F>(*params, axis, outer), no_unwind))]
pub(crate) fn content_of<F: FrameFloat>(params: &LayoutParams, axis: Axis, outer: Lu) -> Lu {
    if params.layout.containment.avoids_corners() {
        F::region(params, outer, matches!(axis, Axis::Y))
    } else {
        inner::<F>(outer, padding_for::<F>(params, axis))
    }
}

/// `inherent_outer`.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(value => ensures value == inherent_outer::<F>(*params, axis, children, own, gaps), no_unwind))]
pub(crate) fn outer_of<F: FrameFloat>(params: &LayoutParams, axis: Axis, children: Lu, own: Lu, gaps: Lu) -> Lu {
    if params.layout.containment.avoids_corners() {
        F::contain(params, F::add(F::max(children, own), gaps), matches!(axis, Axis::Y))
    } else {
        intrinsic_extent::<F>(children, own, gaps, padding_for::<F>(params, axis))
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) struct GridTrack {
    pub(crate) count: Lu,
    pub(crate) cell: Lu,
    pub(crate) spacing: Lu,
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl GridTrack {
    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(grid => ensures grid == grid_track::<F>(inner, n, spacing), no_unwind))]
    pub(crate) fn new<F: FrameFloat>(inner: Lu, n: Lu, spacing: Lu) -> Self {
        let count = F::max(n, Lu::ONE);
        let gaps = F::multiply(spacing, F::subtract(n, Lu::ONE));
        let cell = F::max(F::divide(F::subtract(inner, gaps), count), Lu::ZERO);
        Self { count, cell, spacing }
    }

    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(extent => ensures extent == grid_span::<F>(*self, span), no_unwind))]
    pub(crate) fn extent<F: FrameFloat>(&self, span: u16) -> Lu {
        let span = F::min(F::from_count(if span == 0 { 1 } else { span as u32 }), self.count);
        F::add(F::multiply(span, self.cell), F::multiply(F::subtract(span, Lu::ONE), self.spacing))
    }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(extent => ensures extent == line_extent(access, child, phase, metric), no_unwind))]
fn line_metric<A: FinishAccess>(access: &A, child: A::Id, phase: u32, metric: wrap_metrics::Metric) -> Lu {
    match wrap_metrics::ready_metric(phase == cycle_rules::SOLVED, metric) {
        Some(metric) => A::Float::from_word(wrap_metrics::read_metric(access.line_words(child), metric)),
        None => Lu::ZERO,
    }
}

#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(extent =>
    requires ready_inputs(old(access), slot), reads_parent_extent(old(access), slot),
        slot.kind is Regular || slot.kind is Min || slot.kind is Max,
    ensures final(access).topology() == old(access).topology(), final(access).ready() == old(access).ready(),
        extent == parent_extent(old(access), slot, fill),
        scalar_effects_stable(old(access), final(access)),
    no_unwind
))]
fn parent_size<A: FinishAccess>(access: &mut A, slot: Request<A::Id>, fill: bool) -> Lu {
    if access.transformed(slot.node) {
        let params = *access.params(slot.node);
        let (x, y) = match access.parent(slot.node) {
            Some(parent) => (budget(&*access, slot, parent, false), budget(&*access, slot, parent, true)),
            // At the root, the window.
            None => {
                let x = access.window_extent(Axis::X);
                let y = access.window_extent(Axis::Y);
                (x, y)
            }
        };
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(x == budget_on(&*old(access), slot.node, false));
            assert(y == budget_on(&*old(access), slot.node, true));
        }
        let transform = match params.node.transform {
            Some(transform) => transform,
            None => crate::geometry::LayoutTransform { linear: crate::geometry::Linear { a: Factor::ONE, b: Factor::ZERO, c: Factor::ZERO, d: Factor::ONE }, fit: crate::geometry::Fit::MaxArea },
        };
        if !slot.vertical && matches!(transform.fit, crate::geometry::Fit::Reflow) {
            return access.reflow_width(slot.node, transform.linear, [x, y]);
        }
        let size = crate::geometry::fit_budget::<A::Float>(params.node.outline, transform, crate::geometry::aspect_of(&params), [x, y]);
        return if slot.vertical { size[1] } else { size[0] };
    }
    // The dispatcher's slot, and the same slot on the parent's axis
    // (`parent_slot`): everything read of the parent is on that axis.
    let request = slot;
    let slot = target(request.node, sizing_requests::across(request.vertical, access.turned(request.node)), request.kind);
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(slot.node == request.node && slot.kind == request.kind
            && slot.vertical == sizing_requests::across(request.vertical, (access.topology().turned)(request.node)));
        assert(slot == parent_slot(&*old(access), request));
    }
    let axis = slot.axis();
    let Some(parent) = access.parent(slot.node) else { return access.window_extent(axis); };
    let context = access.parent_context(request, parent);
    let params = context.child;
    let layout = context.layout;
    let reads = crate::arrangement::layout_reads_of(&layout, Phase::Allocate, slot.vertical);
    if !params.item.free_placement && reads.line {
        // Its line's extent, from the parent's Flow.
        #[cfg(verus_keep_ghost)]
        proof! {
            let input = target(parent, slot.vertical, Kind::Flow);
            let deps = sizing_requests::inputs(access.topology(), request);
            assert(wrap_cross(context, slot));
            assert(deps == seq![input]);
            assert(deps[0] == input);
            read_dependency(access, request, input);
        }
        let phase = access.flags(parent).check_state(axis, Kind::Flow);
        let extent = line_metric(access, slot.node, phase, wrap_metrics::Metric::Cross);
        return if fill { inside_margins::<A::Float>(extent, A::margins(params, axis)) } else { extent };
    }
    let parent_final = target(parent, slot.vertical, Kind::Final);
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(!wrap_cross(context, slot));
        let deps = sizing_requests::inputs(access.topology(), request);
        let other = target(parent, !slot.vertical, Kind::Final);
        // The parent's Finals come first; a chain input follows them.
        if (access.topology().parent_other)(request, parent) {
            assert(deps == sizing_requests::chained(access.topology(), request, seq![parent_final, other]));
            assert(deps[1] == other);
            read_dependency(access, request, other);
        } else {
            assert(deps == sizing_requests::chained(access.topology(), request, seq![parent_final]));
        }
        assert(deps[0] == parent_final);
        read_dependency(access, request, parent_final);
    }
    let outer = read(access, parent_final);
    let inner = content_of::<A::Float>(access.params(parent), axis, outer);
    if params.item.free_placement {
        return if fill { inside_margins::<A::Float>(inner, A::margins(params, axis)) } else { inner };
    }
    #[cfg(verus_keep_ghost)]
    proof! { crate::arrangement::arranged_is_of(layout); }
    // The parent's arrangement gives the budget from its box.
    let available = arranged(&layout).budget(&*access, slot, parent, outer, inner);
    if fill && reads.margins {
        inside_margins::<A::Float>(available, A::margins(params, axis))
    } else {
        available
    }
}

/// A transformed node's budget along `vertical` (`budget_on`), from the
/// parent Finals the dispatcher lists for it.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(extent =>
    requires ready_inputs(access, slot), (access.topology().transformed)(slot.node),
        (access.topology().parent)(slot.node) == Some(parent),
        slot.kind is Regular || slot.kind is Min || slot.kind is Max,
        reads_parent_extent(access, slot),
    ensures extent == budget_on(access, slot.node, vertical),
    no_unwind
))]
fn budget<A: FinishAccess>(access: &A, slot: Request<A::Id>, parent: A::Id, vertical: bool) -> Lu {
    let axis = if vertical { Axis::Y } else { Axis::X };
    let parent_final = target(parent, vertical, Kind::Final);
    #[cfg(verus_keep_ghost)]
    proof! {
        let deps = sizing_requests::inputs(access.topology(), slot);
        assert(deps == seq![target(parent, false, Kind::Final), target(parent, true, Kind::Final)]);
        assert(deps[if vertical { 1int } else { 0int }] == parent_final);
        read_dependency(access, slot, parent_final);
    }
    let params = access.params(slot.node);
    let inner = content_of::<A::Float>(access.params(parent), axis, read(access, parent_final));
    if params.item.free_placement { inner } else { inside_margins::<A::Float>(inner, A::margins(params, axis)) }
}

/// `extended`: a per-cell grid's item's cell extent, extended toward the
/// sides its cell is on; `outer` is the grid's Final along the axis.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(value =>
    requires outer == access.finish_values(parent)[key(target(parent, slot.vertical, Kind::Final)).1 as int],
    ensures value == extended(access, slot, parent, extent, count),
    no_unwind
))]
fn extend_cell<A: FinishAccess>(access: &A, slot: Request<A::Id>, parent: A::Id, outer: Lu, extent: Lu, count: Option<Lu>) -> Lu {
    let p = access.params(parent);
    if !p.per_cell_grid() { return extent; }
    let ChildrenLayout::Grid { main_axis, .. } = p.layout.arrangement else { return extent; };
    let params = access.params(slot.node);
    let along_main = (matches!(main_axis, Axis::Y)) == slot.vertical;
    let (column, row) = (access.grid_column(slot.node), access.grid_row(slot.node));
    let cell = crate::geometry::GridCell {
        along: if along_main { column } else { row },
        span: if slot.vertical { params.item.grid_span.y } else { params.item.grid_span.x },
        count,
        across: if along_main { row } else { column },
        span_across: if slot.vertical { params.item.grid_span.x } else { params.item.grid_span.y },
    };
    A::Float::add(extent, <A::Float as crate::geometry::ShapeFloat>::cell_extension(p, outer, slot.vertical, cell))
}

/// A subgrid's columns and gap (`subgrid_tracks`).
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out => ensures out == subgrid_tracks(access, grid), no_unwind))]
pub(crate) fn subgrid_columns<A: FinishAccess + ?Sized>(access: &A, grid: A::Id) -> (GridTracks, Lu) {
    if let Some(window) = access.subgrid_window(grid, false) { return window; }
    let parent = match access.parent(grid) { Some(parent) => Some(access.params(parent)), None => None };
    let (tracks, gap) = subgrid_of(access.params(grid), parent, access.grid_column(grid));
    (tracks, (gap))
}

/// `subgrid_from`, for sizing and placement alike.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    ensures out == subgrid_from(*params, match parent { Some(outer) => Some(*outer), None => None }, column),
    no_unwind
))]
pub(crate) fn subgrid_of(params: &LayoutParams, parent: Option<&LayoutParams>, column: u32) -> (GridTracks, Lu) {
    let ChildrenLayout::Grid { main_axis, spacing_x, spacing_y, .. } = params.layout.arrangement else {
        return (crate::grid_template::uniform_tracks(1), Lu::ZERO);
    };
    let own = if matches!(main_axis, Axis::Y) { spacing_y } else { spacing_x };
    let span = *params.item.grid_span.component(main_axis);
    let n = if span == 0 { 1 } else if span as usize > MAX_GRID_TRACKS { MAX_GRID_TRACKS } else { span as usize };
    let Some(outer) = parent else { return (crate::grid_template::uniform_tracks(n), own) };
    match outer.layout.arrangement {
        ChildrenLayout::Grid { columns: MainAxisCellSize::Tracks(template), main_axis: axis, spacing_x: gx, spacing_y: gy, .. }
            if axis.index() == main_axis.index() => {
            let len = if template.len as usize <= MAX_GRID_TRACKS { template.len as usize } else { MAX_GRID_TRACKS };
            let span = if span == 0 { 1usize } else { span as usize };
            let start = column as usize;
            let count = if start >= len { 0 } else if start + span > len { len - start } else { span };
            let start = if start >= len { 0 } else { start };
            (crate::grid_template::window(&template, start, count), if matches!(main_axis, Axis::Y) { gy } else { gx })
        }
        ChildrenLayout::Grid { columns: MainAxisCellSize::Subgrid, .. } => (crate::grid_template::uniform_tracks(n), own),
        ChildrenLayout::Grid { main_axis: axis, spacing_x: gx, spacing_y: gy, .. } if axis.index() == main_axis.index() =>
            (crate::grid_template::uniform_tracks(n), if matches!(main_axis, Axis::Y) { gy } else { gx }),
        _ => (crate::grid_template::uniform_tracks(n), own),
    }
}

/// A subgrid's rows and the gap between them (`subgrid_rows_tracks`).
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out => ensures out == subgrid_rows_tracks(access, grid), no_unwind))]
pub(crate) fn subgrid_rows<A: FinishAccess + ?Sized>(access: &A, grid: A::Id) -> (GridTracks, Lu) {
    if let Some(window) = access.subgrid_window(grid, true) { return window; }
    let parent = match access.parent(grid) { Some(parent) => Some(access.params(parent)), None => None };
    let (tracks, gap) = subgrid_rows_of(access.params(grid), parent, access.grid_row(grid));
    (tracks, (gap))
}

/// `subgrid_rows_from`, for sizing and placement alike.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    ensures out == subgrid_rows_from(*params, match parent { Some(outer) => Some(*outer), None => None }, row),
    no_unwind
))]
pub(crate) fn subgrid_rows_of(params: &LayoutParams, parent: Option<&LayoutParams>, row: u32) -> (GridTracks, Lu) {
    let ChildrenLayout::Grid { main_axis, spacing_x, spacing_y, .. } = params.layout.arrangement else {
        return (crate::grid_template::uniform_tracks(1), Lu::ZERO);
    };
    let own = if matches!(main_axis, Axis::Y) { spacing_x } else { spacing_y };
    let span = if matches!(main_axis, Axis::Y) { params.item.grid_span.x } else { params.item.grid_span.y };
    let n = if span == 0 { 1 } else if span as usize > MAX_GRID_TRACKS { MAX_GRID_TRACKS } else { span as usize };
    let Some(outer) = parent else { return (crate::grid_template::uniform_tracks(n), own) };
    match (outer.layout.arrangement, outer.layout.grid_rows) {
        (ChildrenLayout::Grid { main_axis: axis, spacing_x: gx, spacing_y: gy, .. }, Some(template))
            if axis.index() == main_axis.index() => {
            let len = if template.len as usize <= MAX_GRID_TRACKS { template.len as usize } else { MAX_GRID_TRACKS };
            let span = if span == 0 { 1usize } else { span as usize };
            let start = row as usize;
            let count = if start >= len { 0 } else if start + span > len { len - start } else { span };
            let start = if start >= len { 0 } else { start };
            (crate::grid_template::window(&template, start, count), if matches!(main_axis, Axis::Y) { gx } else { gy })
        }
        _ => (crate::grid_template::uniform_tracks(n), own),
    }
}

#[cfg(verus_keep_ghost)]
verus! {
pub(crate) open spec fn clamp_extent<F: FloatBounds>(size: Lu, min: Option<Lu>, max: Option<Lu>) -> Lu {
    let capped = match max { Some(upper) => F::minimum(size, upper), None => size };
    match min { Some(lower) => F::maximum(capped, lower), None => capped }
}

/// Whether a node's automatic minimum is a floor: it does not scroll, and in
/// its parent the minimum applies (`grid_content::automatic_floor`).
pub(crate) open spec fn automatic_floor_at<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>) -> bool {
    let pv = parent_vertical(access, slot);
    !(if slot.vertical { access.finish_layout(slot.node).rules.scrolls.y } else { access.finish_layout(slot.node).rules.scrolls.x })
    && match (access.topology().parent)(slot.node) {
        Some(parent) => crate::grid_content::automatic_floor(access.finish_layout(parent), pv,
            access.finish_grid_column(slot.node), access.finish_grid_row(slot.node),
            if pv { access.finish_layout(slot.node).item.grid_span.y } else { access.finish_layout(slot.node).item.grid_span.x }),
        None => true,
    }
}

/// CSS's cap on a node's automatic minimum from the grid tracks it spans
/// (`grid_content::automatic_cap`).
pub(crate) open spec fn automatic_cap_at<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>) -> Option<Lu> {
    let pv = parent_vertical(access, slot);
    match (access.topology().parent)(slot.node) {
        Some(parent) => crate::grid_content::automatic_cap::<A::Float>(access.finish_layout(parent), pv,
            access.finish_grid_column(slot.node), access.finish_grid_row(slot.node),
            if pv { access.finish_layout(slot.node).item.grid_span.y } else { access.finish_layout(slot.node).item.grid_span.x }),
        None => None,
    }
}

pub(crate) open spec fn bound_word<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>, kind: Kind) -> Option<Lu> {
    let params = access.finish_layout(slot.node);
    let flags = access.finish_flags(slot.node);
    let resolved = sizing_requests::resolved_size(params, slot.vertical, kind);
    if resolved.is_some() && !(kind is Min && resolved == Some(Size::Automatic) && !automatic_floor_at(access, slot)) {
        let word = access.finish_values(slot.node)[key(target(slot.node, slot.vertical, kind)).1 as int];
        if kind is Min && resolved == Some(Size::Automatic) {
            // A content-based minimum is capped by a definite size, and by
            // the fixed tracks it spans.
            let sized = if sizing_requests::resolved_size(params, slot.vertical, Kind::Regular) matches Some(Size::Pixels(_)) {
                A::Float::minimum(word, direct_regular(access, slot))
            } else { word };
            // And by a definite maximum (css-flexbox §4.5).
            let sized = if sizing_requests::resolved_size(params, slot.vertical, Kind::Max) matches Some(Size::Pixels(_)) {
                A::Float::minimum(sized, access.finish_values(slot.node)[key(target(slot.node, slot.vertical, Kind::Max)).1 as int])
            } else { sized };
            Some(match automatic_cap_at(access, slot) { Some(cap) => A::Float::minimum(sized, cap), None => sized })
        } else { Some(word) }
    } else { None }
}

/// A `Fill` bound counted in units of the node's content: it is the share
/// times the weight, and the content multiplies it (`FillUnit::Content`).
pub(crate) open spec fn scales_fill<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>, kind: Kind) -> bool {
    let bound = target(slot.node, slot.vertical, kind);
    &&& (if slot.vertical { access.finish_layout(slot.node).rules.rule.y } else { access.finish_layout(slot.node).rules.rule.x }).fill_unit is Content
    &&& scalar_declaration(access, bound) == Some(Size::Fill)
    &&& (access.topology().stack_parent)(bound).is_some()
    &&& scalar_declaration(access, target(slot.node, slot.vertical, Kind::Regular)) != Some(Size::Fill)
    &&& crate::units::word_positive(A::Float::word(direct_regular(access, slot)))
}

pub(crate) open spec fn final_bound<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>, kind: Kind) -> Option<Lu> {
    match bound_word(access, slot, kind) {
        Some(bound) if scales_fill(access, slot, kind) =>
            Some(A::Float::product(bound, direct_regular(access, slot))),
        other => other,
    }
}

/// A node that takes its `Fill` maximum, its parent's space, as its size
/// (`LayoutParams::stretch`), where that maximum is not a stack share.
pub(crate) open spec fn stretches<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>) -> bool {
    let max = target(slot.node, slot.vertical, Kind::Max);
    &&& (if slot.vertical { access.finish_layout(slot.node).rules.rule.y } else { access.finish_layout(slot.node).rules.rule.x }).base is Maximum
    &&& (scalar_declaration(access, max) == Some(Size::Fill) || scalar_declaration(access, max) matches Some(Size::Frac(_)))
    &&& (access.topology().stack_parent)(max).is_none()
}

/// A flex item's Final (css-flexbox §9.7): its basis (`SizeBase::basis_of`) plus
/// its grow factor times its line's share, or its shrink factor times its
/// basis times a negative share, clamped by its bounds.
pub(crate) open spec fn flex_extent<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>, parent: A::Id) -> Lu {
    let share = line_share(access, slot, parent);
    let params = access.finish_layout(slot.node);
    let basis = (if slot.vertical { params.rules.rule.y } else { params.rules.rule.x }).base.basis_of(direct_regular(access, slot));
    let shrink = match (if slot.vertical { params.rules.rule.y } else { params.rules.rule.x }).base {
        crate::declarations::SizeBase::Flex { shrink, .. } => shrink, _ => Factor::ZERO,
    };
    let weight = if share.0 < 0 { crate::units::weighed(shrink, basis) } else { params.item.fill_weight };
    clamp_extent::<A::Float>(A::Float::sum(basis, crate::units::apportioned(Factor(share.0), weight)),
        final_bound(access, slot, Kind::Min), final_bound(access, slot, Kind::Max))
}

pub(crate) open spec fn final_extent<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>) -> Lu {
    match (access.topology().flex_parent)(slot) {
        Some(parent) => flex_extent(access, slot, parent),
        None => non_flex_extent(access, slot),
    }
}

/// What a Final clamps: its Regular, or across a flex line from a ratio
/// (`sizing_requests::ratio_across_flex`) the ratio of the other axis's
/// flexed Final, where its Regular transferred the basis.
pub(crate) open spec fn final_base<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>) -> Lu {
    match sizing_requests::resolved_size(access.finish_layout(slot.node), slot.vertical, Kind::Regular) {
        Some(Size::AspectRatio(ratio)) if sizing_requests::ratio_across_flex(access.topology(), slot) =>
            aspect::<A::Float>(slot.axis(), access.finish_values(slot.node)[key(target(slot.node, !slot.vertical, Kind::Final)).1 as int], ratio),
        _ => direct_regular(access, slot),
    }
}

pub(crate) open spec fn non_flex_extent<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>) -> Lu {
    let size = if stretches(access, slot) {
        let space = match final_bound(access, slot, Kind::Max) { Some(space) => space, None => final_base(access, slot) };
        clamp_extent::<A::Float>(space, final_bound(access, slot, Kind::Min), None)
    } else {
        clamp_extent::<A::Float>(final_base(access, slot), final_bound(access, slot, Kind::Min),
            final_bound(access, slot, Kind::Max))
    };
    capped_extent::<A::Float>(access.finish_layout(slot.node), slot.axis(), size)
}

/// A corner-avoiding node's Final, capped at its declared bound
/// (`geometry::declared_bound`): its insets read that bound across in place
/// of its box, which is safe only when its box is no larger, so the cap
/// makes that hold by construction. It never binds for a declared size:
/// the bound is that size, or the minimum above it.
pub(crate) open spec fn capped_extent<F: FloatBounds + crate::geometry::ShapeModel>(params: LayoutParams, axis: Axis, size: Lu) -> Lu {
    if params.layout.containment.avoids_corners() { F::minimum(size, F::declared_bound_value(crate::geometry::shape_fields(params), axis)) } else { size }
}
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(value => ensures value == clamp_extent::<F>(size, min, max), no_unwind))]
pub(crate) fn clamp<F: FloatBounds>(size: Lu, min: Option<Lu>, max: Option<Lu>) -> Lu {
    let size = match max { Some(max) => F::min(size, max), None => size };
    match min { Some(min) => F::max(size, min), None => size }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(value =>
    requires slot.kind is Final, kind is Min || kind is Max, ready_inputs(access, slot),
    ensures value == bound_word(access, slot, kind),
        sizing_requests::raw_size(access.finish_layout(slot.node), slot.vertical, kind).is_none() ==> value.is_none(),
    no_unwind
))]
fn bound<A: FinishAccess>(access: &A, slot: Request<A::Id>, kind: Kind) -> Option<Lu> {
    let input = target(slot.node, slot.vertical, kind);
    let Some(declared) = access.declaration(input) else { return None; };
    // An automatic minimum that is no floor in its parent.
    if matches!(kind, Kind::Min) && matches!(declared, Size::Automatic) {
        // In its parent's frame (`parent_slot`): its spans and tracks there.
        let pv = sizing_requests::across(slot.vertical, access.turned(slot.node));
        let paxis = if pv { Axis::Y } else { Axis::X };
        let floor = !*access.params(slot.node).rules.scrolls.component(slot.axis()) && match access.parent(slot.node) {
            Some(parent) => crate::grid_content::automatic_floor_of(access.params(parent), pv,
                access.grid_column(slot.node), access.grid_row(slot.node), *access.params(slot.node).item.grid_span.component(paxis)),
            None => true,
        };
        if !floor { return None; }
        // A content-based minimum is capped by a definite size, and by the
        // fixed tracks it spans.
        let cap = match access.parent(slot.node) {
            Some(parent) => crate::grid_content::automatic_cap_of::<A::Float>(access.params(parent), pv,
                access.grid_column(slot.node), access.grid_row(slot.node), *access.params(slot.node).item.grid_span.component(paxis)),
            None => None,
        };
        let regular = target(slot.node, slot.vertical, Kind::Regular);
        #[cfg(verus_keep_ghost)]
        proof! {
            is_final_input(access, slot, kind);
            read_dependency(access, slot, input);
        }
        let word = read(access, input);
        let sized = if matches!(access.declaration(regular), Some(Size::Pixels(_))) {
            #[cfg(verus_keep_ghost)]
            proof! {
                is_final_input(access, slot, Kind::Regular);
                read_dependency(access, slot, regular);
            }
            A::Float::min(word, read(access, regular))
        } else { word };
        // And by a definite maximum (css-flexbox §4.5).
        let max = target(slot.node, slot.vertical, Kind::Max);
        let sized = if matches!(access.declaration(max), Some(Size::Pixels(_))) {
            #[cfg(verus_keep_ghost)]
            proof! {
                is_final_input(access, slot, Kind::Max);
                read_dependency(access, slot, max);
            }
            A::Float::min(sized, read(access, max))
        } else { sized };
        return Some(match cap { Some(cap) => A::Float::min(sized, cap), None => sized });
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        is_final_input(access, slot, kind);
        read_dependency(access, slot, input);
    }
    Some(read(access, input))
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(value =>
    requires slot.kind is Final, kind is Min || kind is Max, ready_inputs(access, slot),
        regular == direct_regular(access, slot),
    ensures value == final_bound(access, slot, kind),
    no_unwind
))]
fn scaled_bound<A: FinishAccess>(access: &A, slot: Request<A::Id>, kind: Kind, regular: Lu) -> Option<Lu> {
    let value = bound(access, slot, kind)?;
    let input = target(slot.node, slot.vertical, kind);
    if matches!(access.params(slot.node).rules.rule.component(slot.axis()).fill_unit, FillUnit::Content) && matches!(access.declaration(input), Some(Size::Fill))
        && access.stack_parent(input).is_some()
        && !matches!(access.declaration(target(slot.node, slot.vertical, Kind::Regular)), Some(Size::Fill))
        && A::Float::positive(regular)
    {
        Some(A::Float::multiply(value, regular))
    } else {
        Some(value)
    }
}

/// A numeric Final can publish its Regular directly when no bound or grid
/// assignment has to run. Report whether the intrinsic warning check applies.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    ensures out.is_some() ==> has_unbounded_final_inputs(*params, axis, out.unwrap())
        && !assigns_width_grid(*params, axis) && !crate::grid_content::templated(*params, axis is Y),
    no_unwind
))]
pub(crate) fn unbounded_final_input(params: &LayoutParams, axis: Axis) -> Option<bool> {
    if params.rules.min.component(axis).is_some() || params.rules.max.component(axis).is_some()
        || params.layout.containment.avoids_corners()
        // A flex item's Final adds its share to its Regular.
        || params.flexes_on(axis)
        // A ratio across a flex line takes the flexed size (`final_base`).
        || (matches!(*params.rules.size.component(axis), Size::AspectRatio(_))
            && params.flexes_on(if axis.index() == 1 { Axis::X } else { Axis::Y }))
        || matches!(params.layout.arrangement, ChildrenLayout::Grid {
            main_axis, columns: MainAxisCellSize::Width(_), ..
        } if main_axis.index() == axis.index())
        || matches!(params.layout.arrangement, ChildrenLayout::Grid {
            main_axis, columns: MainAxisCellSize::FitWidth(_), ..
        } if main_axis.index() == axis.index())
        || crate::grid_content::templated(*params, matches!(axis, Axis::Y))
    {
        return None;
    }
    Some(matches!(*params.rules.size.component(axis), Size::FitContent))
}

/// `final_base`: the Regular, or the ratio of the other axis's flexed Final.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(value =>
    requires slot.kind is Final, ready_inputs(access, slot), regular == direct_regular(access, slot),
    ensures value == final_base(access, slot),
        permits_direct_final(access.finish_layout(slot.node), slot.axis(), access.finish_flags(slot.node)) ==> value == regular,
    no_unwind
))]
fn final_base_of<A: FinishAccess>(access: &A, slot: Request<A::Id>, regular: Lu) -> Lu {
    let declared = target(slot.node, slot.vertical, Kind::Regular);
    match access.declaration(declared) {
        Some(Size::AspectRatio(ratio)) => {
            if access.flex_parent(target(slot.node, !slot.vertical, Kind::Regular)).is_none() {
                return regular;
            }
            let other = target(slot.node, !slot.vertical, Kind::Final);
            #[cfg(verus_keep_ghost)]
            proof! {
                // The other axis flexes (`flex_parent`), so no direct Final.
                let params = access.finish_layout(slot.node);
                assert(target(slot.node, !slot.vertical, Kind::Regular).axis() == (if slot.axis().index() == 1 { Axis::X } else { Axis::Y }));
                assert(sizing_requests::raw_size(params, slot.axis().index() == 1, Kind::Regular).unwrap() is AspectRatio);
                assert(!permits_direct_final(params, slot.axis(), access.finish_flags(slot.node)));
                assert(sizing_requests::ratio_across_flex(access.topology(), slot));
                ratio_final_read(access, slot);
                read_dependency(access, slot, other);
            }
            aspect_size::<A::Float>(slot.axis(), read(access, other), ratio)
        }
        _ => regular,
    }
}

#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(value =>
    requires slot.kind is Final, regular_present(old(access), slot), ready_inputs(old(access), slot),
    ensures value == final_extent(old(access), slot),
        final(access).topology() == old(access).topology(), final(access).ready() == old(access).ready(),
        slot.kind is Final && permits_direct_final(old(access).finish_layout(slot.node), slot.axis(),
            old(access).finish_flags(slot.node)) ==> value == direct_regular(old(access), slot)
                && final(access).finish_effects() == old(access).finish_effects()
                && final(access).finish_layout(slot.node) == old(access).finish_layout(slot.node),
    no_unwind
))]
fn final_size<A: FinishAccess>(access: &mut A, slot: Request<A::Id>) -> Lu {
    let regular = target(slot.node, slot.vertical, Kind::Regular);
    #[cfg(verus_keep_ghost)]
    proof! {
        is_final_input(access, slot, Kind::Regular);
        read_dependency(access, slot, regular);
    }
    let initial = read(access, regular);
    let min = scaled_bound(access, slot, Kind::Min, initial);
    let max = scaled_bound(access, slot, Kind::Max, initial);
    // A minimum above a `Fill` maximum only means the share ran out: the
    // floor wins, as declared. Only declared sizes conflict.
    if let (Some(min), Some(max)) = (min, max) {
        if min.0 > max.0 && !matches!(access.declaration(target(slot.node, slot.vertical, Kind::Max)), Some(Size::Fill)) {
            access.warn(slot, Warning::MinAboveMax);
        }
    }
    let axis = slot.axis();
    let flags = access.flags(slot.node);
    let max_slot = target(slot.node, slot.vertical, Kind::Max);
    // A flex item: its basis plus its share of its line (css-flexbox §9.7).
    if let Some(parent) = access.flex_parent(slot) {
        let shrink = match access.params(slot.node).rules.rule.component(axis).base { SizeBase::Flex { shrink, .. } => shrink, _ => Factor::ZERO };
        {
            let share_slot = target(parent, sizing_requests::across(slot.vertical, access.turned(slot.node)), Kind::EvenShare);
            #[cfg(verus_keep_ghost)]
            proof! { flex_share_input(access, slot, parent); read_dependency(access, slot, share_slot); }
            // A wrap keeps each line's share with its items.
            let flags = access.flags(parent);
            let share = if flags.0 & NodeFlags::WRAP_CONTAINER == 0 {
                read(access, share_slot)
            } else {
                line_metric(access, slot.node, flags.check_state(slot.axis(), Kind::EvenShare), wrap_metrics::Metric::Share)
            };
            // Its grow factor when the line grows, its shrink factor times
            // its basis when it shrinks; then clamped (`FlexTerm::size`).
            let basis = access.params(slot.node).rules.rule.component(axis).base.basis_of(initial);
            let weight = if share.0 < 0 { shrink.weigh(basis) } else { access.params(slot.node).item.fill_weight };
            let grown = A::Float::add(basis, share.as_share().apportion(weight));
            return clamp::<A::Float>(grown, min, max);
        }
    }
    let base = final_base_of(access, slot, initial);
    let stretched = matches!(access.params(slot.node).rules.rule.component(axis).base, SizeBase::Maximum)
        && matches!(access.declaration(max_slot), Some(Size::Fill | Size::Frac(_))) && access.stack_parent(max_slot).is_none();
    let size = if stretched {
        // The parent's space is the size; the minimum still floors it.
        let space = match max { Some(space) => space, None => base };
        clamp::<A::Float>(space, min, None)
    } else {
        clamp::<A::Float>(base, min, max)
    };
    // Capped at its declared bound when it avoids its corners (`capped_extent`).
    let size = if access.params(slot.node).layout.containment.avoids_corners() {
        A::Float::min(size, <A::Float as crate::geometry::ShapeFloat>::declared_bound(access.params(slot.node), axis))
    } else { size };
    if flags.0 & NodeFlags::flex_child(axis) != 0
        && size.0 <= padding_for::<A::Float>(access.params(slot.node), axis).0
        && matches!(*access.params(slot.node).rules.size.component(axis), Size::FitContent)
        && !access.params(slot.node).layout.arrangement.wraps()
    {
        access.warn(slot, Warning::FitContentCollapsed);
    }
    size
}

#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(value =>
    requires ready_inputs(old(access), slot), slot.kind is Final ==> regular_present(old(access), slot),
    ensures slot.kind is Final ==> value == final_extent(old(access), slot),
        slot.kind is EvenShare ==> value == flow::even_share_value(old(access), slot),
        slot.kind is Flow ==> match old(access).finish_layout(slot.node).layout.arrangement {
            ChildrenLayout::Sequence { axis, lines: Some(crate::declarations::Lines { gap: line_spacing, .. }), .. } => {
                &&& flow::cross_writes_from(old(access), final(access), slot, axis, None)
                &&& flow::cross_extent_and_words(old(access), final(access), slot, (line_spacing), value)
            },
            _ => true,
        },
        final(access).topology() == old(access).topology(), final(access).ready() == old(access).ready(),
        slot.kind is Final && permits_direct_final(old(access).finish_layout(slot.node), slot.axis(),
            old(access).finish_flags(slot.node)) ==> value == direct_regular(old(access), slot)
                && final(access).finish_effects() == old(access).finish_effects()
                && final(access).finish_layout(slot.node) == old(access).finish_layout(slot.node),
        declared_scalar(old(access), slot).is_some() ==> {
            &&& value == declared_scalar(old(access), slot).unwrap()
            &&& scalar_effects_stable(old(access), final(access))
        },
        (slot.kind is Min || slot.kind is Max) && scalar_declaration(old(access), slot) is None ==>
            value == A::Float::decode(cycle_rules::provisional_bits(slot.kind is Max)),
        slot.kind is Flow && (old(access).topology().flow_mode)(slot.node) is Other ==> value == Lu::ZERO,
        free_intrinsic(old(access), slot) ==> {
            &&& value == free_intrinsic_value(old(access), slot)
            &&& intrinsic_effects_stable(old(access), final(access))
            &&& measurement_inputs_stable(old(access), final(access))
            &&& final(access).measurement_requests() == old(access).measurement_requests() + measurement_requests_for(old(access), slot)
        },
        grid_intrinsic(old(access), slot) ==> {
            &&& value == grid_intrinsic_value(old(access), slot)
            &&& intrinsic_effects_stable(old(access), final(access))
            &&& measurement_inputs_stable(old(access), final(access))
            &&& final(access).measurement_requests() == old(access).measurement_requests() + measurement_requests_for(old(access), slot)
        },
        flow_intrinsic(old(access), slot) ==> {
            &&& value == flow_intrinsic_value(old(access), slot)
            &&& intrinsic_effects_stable(old(access), final(access))
            &&& measurement_inputs_stable(old(access), final(access))
            &&& final(access).measurement_requests() == old(access).measurement_requests() + measurement_requests_for(old(access), slot)
        },
        largest_intrinsic(old(access), slot) ==> {
            &&& value == largest_intrinsic_value(old(access), slot)
            &&& intrinsic_effects_stable(old(access), final(access))
            &&& measurement_inputs_stable(old(access), final(access))
            &&& final(access).measurement_requests() == old(access).measurement_requests() + measurement_requests_for(old(access), slot)
        },
        stack_intrinsic(old(access), slot) ==> {
            &&& value == stack_intrinsic_value(old(access), slot)
            &&& final(access).finish_effects() == old(access).finish_effects() + stack_intrinsic_warnings(old(access), slot)
            &&& final(access).wrap_effects() == old(access).wrap_effects()
            &&& measurement_inputs_stable(old(access), final(access))
            &&& final(access).measurement_requests() == old(access).measurement_requests() + measurement_requests_for(old(access), slot)
        },
    no_unwind
))]
pub(crate) fn compute_size<A: FlowAccess>(access: &mut A, slot: Request<A::Id>) -> Lu {
    match slot.kind {
        Kind::Final => final_size(access, slot),
        Kind::EvenShare => measure_share(access, slot),
        Kind::Flow => measure_flow(access, slot),
        _ => match access.declaration(slot) {
            None => A::Float::from_word(cycle_rules::provisional_bits(matches!(slot.kind, Kind::Max))),
            Some(Size::Pixels(pixels)) => pixels,
            Some(Size::AspectRatio(ratio)) => {
                // The basis across a flex line, else the other Final (`ratio_source`).
                let basis = target(slot.node, !slot.vertical, Kind::Regular);
                let opposite = if access.flex_parent(basis).is_some() { basis } else { target(slot.node, !slot.vertical, Kind::Final) };
                #[cfg(verus_keep_ghost)]
                proof! {
                    let deps = sizing_requests::inputs(access.topology(), slot);
                    assert(deps == seq![opposite]);
                    assert(deps[0] == opposite);
                    read_dependency(access, slot, opposite);
                }
                let size = read(access, opposite);
                aspect_size::<A::Float>(slot.axis(), size, ratio)
            }
            Some(Size::Frac(fraction)) => parent_size(access, slot, false).scale(fraction),
            Some(Size::FitContent | Size::MinContent | Size::Automatic) => fit_content(access, slot),
            Some(Size::Fill) => {
                // A transformed node fills its budget, never a share.
                let shared = if access.transformed(slot.node) { None } else { access.stack_parent(slot) };
                if let Some(parent) = shared {
                    let share = target(parent, sizing_requests::across(slot.vertical, access.turned(slot.node)), Kind::EvenShare);
                    #[cfg(verus_keep_ghost)]
                    proof! {
                        let deps = sizing_requests::inputs(access.topology(), slot);
                        assert(deps == seq![share]);
                        assert(deps[0] == share);
                        read_dependency(access, slot, share);
                    }
                    let flags = access.flags(parent);
                    let value = if flags.0 & NodeFlags::WRAP_CONTAINER == 0 {
                        read(access, share)
                    } else {
                        line_metric(access, slot.node, flags.check_state(slot.axis(), Kind::EvenShare), wrap_metrics::Metric::Share)
                    };
                    // A line of flex items shares a negative amount when it
                    // shrinks; a `Fill` child (basis and shrink factor zero)
                    // then keeps nothing, not a negative size.
                    let value = A::Float::max(value, Lu::ZERO);
                    value.as_share().apportion(access.params(slot.node).item.fill_weight)
                } else {
                    parent_size(access, slot, true)
                }
            }
        },
    }
}


#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) trait FinishPublication: FlowAccess {
    #[cfg_attr(verus_keep_ghost, verus_spec(finite => ensures finite == Self::Float::finite_word(value), no_unwind))]
    fn finite(value: Lu) -> bool;

    #[cfg_attr(verus_keep_ghost, verus_spec(stored =>
        ensures stored.slot == slot, stored.value == value,
            final(self).topology() == old(self).topology(),
            final(self).ready() == old(self).ready().insert(key(slot)),
            final(self).finish_layout(slot.node) == old(self).finish_layout(slot.node),
            final(self).finish_values(slot.node)@ == old(self).finish_values(slot.node)@.update(key(slot).1 as int, value),
            final(self).finish_flags(slot.node).0 == cycle_rules::phase_word(old(self).finish_flags(slot.node).0,
                key(slot).1 as u32, cycle_rules::SOLVED),
            cycle_rules::read_state(final(self).finish_flags(slot.node).0, key(slot).1 as u32) == cycle_rules::SOLVED,
            final(self).finish_effects() == old(self).finish_effects().push(FinishEffect::Publish(slot, value)),
            final(self).measurement_requests() == old(self).measurement_requests(),
            final(self).wrap_effects() == old(self).wrap_effects(),
            final(self).wrap_words() == old(self).wrap_words(),
        no_unwind
    ))]
    fn publish(&mut self, slot: Request<Self::Id>, value: Lu) -> StoredSize<Self::Id>;

    #[cfg_attr(verus_keep_ghost, verus_spec(
        requires slot.kind is Final, is_ready(old(self), slot),
        ensures final(self).topology() == old(self).topology(), final(self).ready() == old(self).ready(),
            final(self).finish_values(slot.node)[key(slot).1 as int] == old(self).finish_values(slot.node)[key(slot).1 as int],
            cycle_rules::read_state(final(self).finish_flags(slot.node).0, key(slot).1 as u32)
                == cycle_rules::read_state(old(self).finish_flags(slot.node).0, key(slot).1 as u32),
            final(self).finish_effects() == old(self).finish_effects().push(FinishEffect::AssignWidthGrid(slot, width, spacing, backfill)),
        no_unwind
    ))]
    fn assign_width_grid(&mut self, slot: Request<Self::Id>, width: Lu, spacing: Lu, backfill: bool);

    /// Resolve the content tracks of a grid's template across the slot's
    /// axis from what its items contribute, in the just-published Final.
    #[cfg_attr(verus_keep_ghost, verus_spec(
        requires slot.kind is Final, is_ready(old(self), slot),
        ensures final(self).topology() == old(self).topology(), final(self).ready() == old(self).ready(),
            final(self).finish_values(slot.node)[key(slot).1 as int] == old(self).finish_values(slot.node)[key(slot).1 as int],
            cycle_rules::read_state(final(self).finish_flags(slot.node).0, key(slot).1 as u32)
                == cycle_rules::read_state(old(self).finish_flags(slot.node).0, key(slot).1 as u32),
            final(self).finish_effects() == old(self).finish_effects().push(FinishEffect::ResolveTracks(slot)),
        no_unwind
    ))]
    fn resolve_content_tracks(&mut self, slot: Request<Self::Id>);
}

/// A value stored for the specified packed sizing slot. The receipt is erased
/// from ordinary builds.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) struct StoredSize<I> {
    #[cfg(verus_keep_ghost)]
    pub(crate) slot: Request<I>,
    #[cfg(verus_keep_ghost)]
    pub(crate) value: Lu,
    #[cfg(not(verus_keep_ghost))]
    slot: core::marker::PhantomData<I>,
}

/// Store one word in the record borrowed for this request.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(stored =>
    ensures stored.slot == slot, stored.value == value,
        final(record).values@ == old(record).values@.update(key(slot).1 as int, value),
        final(record).flags.0 == cycle_rules::phase_word(old(record).flags.0, key(slot).1 as u32, cycle_rules::SOLVED),
        cycle_rules::read_state(final(record).flags.0, key(slot).1 as u32) == cycle_rules::SOLVED,
        forall |other: u32| other < 16 && other != key(slot).1 ==>
            #[trigger] cycle_rules::read_state(final(record).flags.0, other) == cycle_rules::read_state(old(record).flags.0, other),
        *final(record) == (crate::node_data::NodeLayoutData {
            flags: final(record).flags, values: final(record).values, ..*old(record)
        }),
    no_unwind
))]
pub(crate) fn store_size<I: Copy>(record: &mut crate::node_data::NodeLayoutData, slot: Request<I>, value: Lu) -> StoredSize<I> {
    record.publish_slot(crate::node_flags::slot_index(slot.axis(), slot.kind), value);
    #[cfg(verus_keep_ghost)]
    { StoredSize { slot, value } }
    #[cfg(not(verus_keep_ghost))]
    { StoredSize { slot: core::marker::PhantomData } }
}

/// Width-derived grid cells consume the just-published Final, so this write
/// precedes the grid scan even when the declaration produced a nonfinite value.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(stored =>
    requires ready_inputs(old(access), slot), slot.kind is Final ==> regular_present(old(access), slot),
    ensures final(access).topology() == old(access).topology(),
        final(access).ready() == old(access).ready().insert(key(slot)),
        canonical_direct_final(old(access), slot) ==> final(access).finish_effects()
            == old(access).finish_effects().push(FinishEffect::Publish(slot, direct_regular(old(access), slot))),
        stored.slot == slot, stored.value == final(access).finish_values(slot.node)[key(slot).1 as int],
        slot.kind is Final ==> stored.value == final_extent(old(access), slot),
        cycle_rules::read_state(final(access).finish_flags(slot.node).0, key(slot).1 as u32) == cycle_rules::SOLVED,
        (slot.kind is Min || slot.kind is Max) && scalar_declaration(old(access), slot) is None ==>
            stored.value == A::Float::decode(cycle_rules::provisional_bits(slot.kind is Max)),
        local_slot(old(access), slot) ==> stored.value == local_value(old(access), slot),
        slot.kind is Flow && (old(access).topology().flow_mode)(slot.node) is Other ==> stored.value == Lu::ZERO,
        declared_scalar(old(access), slot).is_some() ==> {
            &&& stored.value == declared_scalar(old(access), slot).unwrap()
            &&& final(access).finish_effects() == old(access).finish_effects().push(FinishEffect::Publish(slot, stored.value))
            &&& final(access).wrap_effects() == old(access).wrap_effects()
            &&& final(access).measurement_requests() == old(access).measurement_requests()
        },
        slot.kind is EvenShare ==> stored.value == flow::even_share_value(old(access), slot),
        slot.kind is Flow ==> match old(access).finish_layout(slot.node).layout.arrangement {
            ChildrenLayout::Sequence { axis, lines: Some(crate::declarations::Lines { gap: line_spacing, .. }), .. } => {
                &&& flow::cross_writes_from(old(access), final(access), slot, axis, None)
                &&& flow::cross_extent_and_words(old(access), final(access), slot, (line_spacing), stored.value)
            },
            _ => true,
        },
        canonical_direct_final(old(access), slot) ==> stored.value == direct_regular(old(access), slot),
        free_intrinsic(old(access), slot) ==> {
            &&& stored.value == free_intrinsic_value(old(access), slot)
            &&& free_intrinsic_datum(old(access), slot) == Some(seq![A::Float::word(stored.value)])
            &&& final(access).finish_values(slot.node)@ == old(access).finish_values(slot.node)@.update(key(slot).1 as int, stored.value)
            &&& final(access).finish_effects() == old(access).finish_effects().push(FinishEffect::Publish(slot, stored.value))
            &&& final(access).wrap_effects() == old(access).wrap_effects()
            &&& final(access).measurement_requests() == old(access).measurement_requests() + measurement_requests_for(old(access), slot)
        },
        grid_intrinsic(old(access), slot) ==> {
            &&& stored.value == grid_intrinsic_value(old(access), slot)
            &&& final(access).finish_values(slot.node)@ == old(access).finish_values(slot.node)@.update(key(slot).1 as int, stored.value)
            &&& final(access).finish_effects() == old(access).finish_effects().push(FinishEffect::Publish(slot, stored.value))
            &&& final(access).wrap_effects() == old(access).wrap_effects()
            &&& final(access).measurement_requests() == old(access).measurement_requests() + measurement_requests_for(old(access), slot)
        },
        flow_intrinsic(old(access), slot) ==> {
            &&& stored.value == flow_intrinsic_value(old(access), slot)
            &&& final(access).finish_values(slot.node)@ == old(access).finish_values(slot.node)@.update(key(slot).1 as int, stored.value)
            &&& final(access).finish_effects() == old(access).finish_effects().push(FinishEffect::Publish(slot, stored.value))
            &&& final(access).wrap_effects() == old(access).wrap_effects()
            &&& final(access).measurement_requests() == old(access).measurement_requests() + measurement_requests_for(old(access), slot)
        },
        largest_intrinsic(old(access), slot) ==> {
            &&& stored.value == largest_intrinsic_value(old(access), slot)
            &&& final(access).finish_values(slot.node)@ == old(access).finish_values(slot.node)@.update(key(slot).1 as int, stored.value)
            &&& final(access).finish_effects() == old(access).finish_effects().push(FinishEffect::Publish(slot, stored.value))
            &&& final(access).wrap_effects() == old(access).wrap_effects()
            &&& final(access).measurement_requests() == old(access).measurement_requests() + measurement_requests_for(old(access), slot)
        },
        stack_intrinsic(old(access), slot) ==> {
            &&& stored.value == stack_intrinsic_value(old(access), slot)
            &&& stack_intrinsic_datum(old(access), slot) == Some(seq![A::Float::word(stored.value)])
            &&& final(access).finish_values(slot.node)@ == old(access).finish_values(slot.node)@.update(key(slot).1 as int, stored.value)
            &&& final(access).finish_effects() == (old(access).finish_effects() + stack_intrinsic_warnings(old(access), slot))
                .push(FinishEffect::Publish(slot, stored.value))
            &&& final(access).wrap_effects() == old(access).wrap_effects()
            &&& final(access).measurement_requests() == old(access).measurement_requests() + measurement_requests_for(old(access), slot)
        },
    no_unwind
))]
pub(crate) fn finish_size<A: FinishPublication>(access: &mut A, slot: Request<A::Id>) -> StoredSize<A::Id> {
    #[cfg(verus_keep_ghost)]
    proof! { if local_slot(access, slot) { local_cases(access, slot); } }
    let size = compute_size(access, slot);
    let is_final = matches!(slot.kind, Kind::Final);
    if is_final && !A::finite(size) {
        access.warn(slot, Warning::NotFinite);
    }
    let stored = access.publish(slot, size);
    if is_final {
        // Where its arrangement declares that its Final writes tracks,
        // it writes what its children read of the Final.
        if crate::arrangement::reads_of::<A::Float>(access.params(slot.node), Phase::Finish, slot.vertical).tracks {
            let layout = access.params(slot.node).layout.arrangement;
            #[cfg(verus_keep_ghost)]
            proof! { crate::arrangement::arranged_is_of(layout); }
            arranged(&layout).finish(access, slot);
        }
    }
    stored
}

#[cfg(verus_keep_ghost)]
verus! {

/// Own-content inputs shared by independent numeric and full sizing runs.
/// Only active measurement constraints and requests need to agree.
pub(crate) open spec fn same_parent_inputs<A: FinishModel>(numeric: &A, full: &A, slot: Request<A::Id>) -> bool {
    &&& (numeric.topology().turned)(slot.node) == (full.topology().turned)(slot.node)
    &&& (numeric.topology().transformed)(slot.node) == (full.topology().transformed)(slot.node)
    &&& if (numeric.topology().transformed)(slot.node) { same_budget_inputs(numeric, full, slot.node) }
        else { same_parent_inputs_in(numeric, full, parent_slot(numeric, slot)) }
}

/// What a transformed node's budget reads (`budget_on`): its parameters,
/// and its parent's padding and two Finals, or the window at the root.
pub(crate) open spec fn same_budget_inputs<A: FinishModel>(numeric: &A, full: &A, node: A::Id) -> bool {
    let parent = (numeric.topology().parent)(node);
    &&& parent == (full.topology().parent)(node)
    &&& numeric.finish_layout(node) == full.finish_layout(node)
    &&& forall|l: crate::geometry::Linear, budget: [Lu; 2]| #[trigger] numeric.finish_reflow(node, l, budget) == full.finish_reflow(node, l, budget)
    &&& match parent {
        None => numeric.finish_window() == full.finish_window(),
        Some(parent) => {
            // Its parameters: its content region reads its padding, outline
            // and containment, and its declared sizes (`geometry::declared_bound`).
            &&& numeric.finish_layout(parent) == full.finish_layout(parent)
            &&& numeric.finish_values(parent)[key(target(parent, false, Kind::Final)).1 as int]
                == full.finish_values(parent)[key(target(parent, false, Kind::Final)).1 as int]
            &&& numeric.finish_values(parent)[key(target(parent, true, Kind::Final)).1 as int]
                == full.finish_values(parent)[key(target(parent, true, Kind::Final)).1 as int]
        },
    }
}

/// `same_parent_inputs` for `slot` already on its parent's axis.
pub(crate) open spec fn same_parent_inputs_in<A: FinishModel>(numeric: &A, full: &A, slot: Request<A::Id>) -> bool {
    let parent = (numeric.topology().parent)(slot.node);
    &&& parent == (full.topology().parent)(slot.node)
    &&& numeric.finish_layout(slot.node) == full.finish_layout(slot.node)
    &&& match parent {
        None => viewport_extent(numeric, slot.axis()) == viewport_extent(full, slot.axis()),
        Some(parent) => {
            let child_free = numeric.finish_layout(slot.node).item.free_placement;
            let params = numeric.finish_layout(parent);
            let context = ParentContext { child: &numeric.finish_layout(slot.node), layout: params.layout.arrangement };
            let parent_final = target(parent, slot.vertical, Kind::Final);
            &&& params.layout.arrangement == full.finish_layout(parent).layout.arrangement
            &&& if wrap_cross(context, slot) {
                let flow = target(parent, slot.vertical, Kind::Flow);
                &&& producer_phase(numeric, flow) == producer_phase(full, flow)
                &&& producer_phase(numeric, flow) == cycle_rules::SOLVED ==>
                    numeric.wrap_words()[slot.node].1 == full.wrap_words()[slot.node].1
            } else {
                // The parent's parameters, which its content region reads
                // (`content_extent`, `geometry::declared_bound`).
                &&& params == full.finish_layout(parent)
                &&& numeric.finish_values(parent)[key(parent_final).1 as int]
                    == full.finish_values(parent)[key(parent_final).1 as int]
                // What its arrangement's budget reads besides (`same_budget_reads`).
                &&& !child_free ==> arranged(&params.layout.arrangement).same_budget_reads(numeric, full, slot, parent)
            }
        },
    }
}

pub(crate) open spec fn same_shared_fill_inputs<A: FinishModel>(
    numeric: &A, full: &A, slot: Request<A::Id>, parent: A::Id,
) -> bool {
    let wrap = numeric.finish_flags(parent).0 & NodeFlags::WRAP_CONTAINER != 0;
    let share = target(parent, parent_vertical(numeric, slot), Kind::EvenShare);
    &&& wrap == (full.finish_flags(parent).0 & NodeFlags::WRAP_CONTAINER != 0)
    &&& if wrap {
        &&& producer_phase(numeric, share) == producer_phase(full, share)
        &&& producer_phase(numeric, share) == cycle_rules::SOLVED ==>
            numeric.wrap_words()[slot.node].0 == full.wrap_words()[slot.node].0
    } else {
        numeric.finish_values(parent)[key(share).1 as int] == full.finish_values(parent)[key(share).1 as int]
    }
}

/// Compare the physical inputs of Pixels, AspectRatio, Frac and Fill producers.
pub(crate) open spec fn same_scalar_inputs<A: FinishModel>(numeric: &A, full: &A, slot: Request<A::Id>) -> bool {
    let declaration = scalar_declaration(numeric, slot);
    &&& declaration == scalar_declaration(full, slot)
    &&& match declaration {
        Some(Size::Pixels(_)) => true,
        Some(Size::AspectRatio(_)) => {
            let opposite = sizing_requests::ratio_source(numeric.topology(), slot);
            &&& opposite == sizing_requests::ratio_source(full.topology(), slot)
            &&& numeric.finish_values(slot.node)[key(opposite).1 as int] == full.finish_values(slot.node)[key(opposite).1 as int]
        },
        Some(Size::Frac(_)) => same_parent_inputs(numeric, full, slot),
        Some(Size::Fill) => {
            let shared_parent = (numeric.topology().stack_parent)(slot);
            &&& shared_parent == (full.topology().stack_parent)(slot)
            &&& (numeric.topology().transformed)(slot.node) == (full.topology().transformed)(slot.node)
            &&& match shared_parent {
                Some(parent) if !(numeric.topology().transformed)(slot.node) => {
                    &&& numeric.finish_layout(slot.node).item.fill_weight == full.finish_layout(slot.node).item.fill_weight
                    &&& same_shared_fill_inputs(numeric, full, slot, parent)
                },
                _ => same_parent_inputs(numeric, full, slot),
            }
        },
        _ => false,
    }
}

proof fn matching_parent_extent<A: FinishModel>(numeric: &A, full: &A, slot: Request<A::Id>, fill: bool)
    requires same_parent_inputs(numeric, full, slot),
    ensures parent_extent(numeric, slot, fill) == parent_extent(full, slot, fill),
{
    assert(parent_slot(numeric, slot) == parent_slot(full, slot));
    if (numeric.topology().transformed)(slot.node) {
        assert(budget_on(numeric, slot.node, false) == budget_on(full, slot.node, false));
        assert(budget_on(numeric, slot.node, true) == budget_on(full, slot.node, true));
    } else {
        let ps = parent_slot(numeric, slot);
        if let Some(parent) = (numeric.topology().parent)(slot.node) {
            let params = numeric.finish_layout(parent);
            let context = ParentContext { child: &numeric.finish_layout(slot.node), layout: params.layout.arrangement };
            if !wrap_cross(context, ps) && !numeric.finish_layout(slot.node).item.free_placement {
                // The arrangement's obligation.
                arranged(&params.layout.arrangement).budget_local(numeric, full, ps, parent, parent_inner(numeric, ps, parent));
            }
        }
    }
}

proof fn matching_scalar_value<A: FinishModel>(numeric: &A, full: &A, slot: Request<A::Id>)
    requires same_scalar_inputs(numeric, full, slot),
    ensures declared_scalar(numeric, slot).is_some(), declared_scalar(numeric, slot) == declared_scalar(full, slot),
{
    match scalar_declaration(numeric, slot) {
        Some(Size::Frac(_)) => matching_parent_extent(numeric, full, slot, false),
        Some(Size::Fill) if (numeric.topology().stack_parent)(slot).is_none() || (numeric.topology().transformed)(slot.node) =>
            matching_parent_extent(numeric, full, slot, true),
        _ => {},
    }
}

/// The native finishers publish the same scalar from matching physical inputs.
pub(crate) fn compare_scalar_producers<A: FinishPublication>(
    numeric: &mut A, full: &mut A, slot: Request<A::Id>,
) -> (stored: (StoredSize<A::Id>, StoredSize<A::Id>))
    requires slot.kind is Regular || slot.kind is Min || slot.kind is Max,
        ready_inputs(old(numeric), slot), ready_inputs(old(full), slot),
        same_scalar_inputs(old(numeric), old(full), slot),
    ensures stored.0.slot == slot, stored.1.slot == slot, stored.0.value == stored.1.value,
        final(numeric).finish_values(slot.node)[key(slot).1 as int] == final(full).finish_values(slot.node)[key(slot).1 as int],
        final(numeric).finish_effects() == old(numeric).finish_effects().push(FinishEffect::Publish(slot, stored.1.value)),
        final(full).finish_effects() == old(full).finish_effects().push(FinishEffect::Publish(slot, stored.1.value)),
        final(numeric).wrap_effects() == old(numeric).wrap_effects(),
        final(full).wrap_effects() == old(full).wrap_effects(),
        final(numeric).measurement_requests() == old(numeric).measurement_requests(),
        final(full).measurement_requests() == old(full).measurement_requests(),
    no_unwind
{
    proof { matching_scalar_value(numeric, full, slot); }
    let incremental = finish_size(numeric, slot);
    let reference = finish_size(full, slot);
    (incremental, reference)
}

/// The Stack share uses the same ordered budget and constrained child terms.
pub(crate) fn compare_stack_share_producers<A: FinishPublication>(
    numeric: &mut A, full: &mut A, slot: Request<A::Id>,
) -> (stored: (StoredSize<A::Id>, StoredSize<A::Id>))
    requires slot.kind is EvenShare, ready_inputs(old(numeric), slot), ready_inputs(old(full), slot),
        flow::same_stack_share_inputs(old(numeric), old(full), slot),
    ensures stored.0.slot == slot, stored.1.slot == slot, stored.0.value == stored.1.value,
        final(numeric).finish_values(slot.node)[key(slot).1 as int] == final(full).finish_values(slot.node)[key(slot).1 as int],
    no_unwind
{
    proof {
        assert(flow::share_inner(numeric, slot) == flow::share_inner(full, slot));
        assert(declared_gaps(numeric, slot.node, slot.axis()) == declared_gaps(full, slot.node, slot.axis()));
        assert(flow::even_share_value(numeric, slot) == flow::even_share_value(full, slot));
    }
    let incremental = finish_size(numeric, slot);
    let reference = finish_size(full, slot);
    (incremental, reference)
}

/// Compare the packed Wrap Flow size and every stamped line word.
pub(crate) fn compare_wrap_flow_producers<A: FinishPublication>(
    numeric: &mut A, full: &mut A, slot: Request<A::Id>, axis: Axis, line_spacing: Lu,
) -> (stored: (StoredSize<A::Id>, StoredSize<A::Id>))
    requires slot.kind is Flow, ready_inputs(old(numeric), slot), ready_inputs(old(full), slot),
        old(numeric).finish_layout(slot.node).layout.arrangement == old(full).finish_layout(slot.node).layout.arrangement,
        match old(full).finish_layout(slot.node).layout.arrangement {
            ChildrenLayout::Sequence { axis: main, lines: Some(crate::declarations::Lines { gap: spacing, .. }), .. } => main == axis && (spacing) == line_spacing,
            _ => false,
        },
        flow::same_cross_inputs(old(numeric), old(full), slot, axis),
    ensures stored.0.slot == slot, stored.1.slot == slot, stored.0.value == stored.1.value,
        final(numeric).finish_values(slot.node)[key(slot).1 as int] == final(full).finish_values(slot.node)[key(slot).1 as int],
        old(numeric).wrap_words() == old(full).wrap_words() ==> final(numeric).wrap_words() == final(full).wrap_words(),
        final(numeric).wrap_effects().skip(old(numeric).wrap_effects().len() as int)
            == final(full).wrap_effects().skip(old(full).wrap_effects().len() as int),
    no_unwind
{
    let incremental = finish_size(numeric, slot);
    let reference = finish_size(full, slot);
    proof {
        match old(numeric).finish_layout(slot.node).layout.arrangement {
            ChildrenLayout::Sequence { lines: Some(crate::declarations::Lines { gap, .. }), .. } => {
                flow::matching_wrap_flow(old(numeric), old(full), numeric, full, slot, axis, gap,
                    incremental.value, reference.value);
            },
            _ => {},
        }
    }
    (incremental, reference)
}

pub(crate) open spec fn same_intrinsic_leaf_inputs<A: FinishModel + IntrinsicOracle<A::Id>>(
    numeric: &A, full: &A, slot: Request<A::Id>,
) -> bool {
    let params = numeric.finish_layout(slot.node);
    let opposite = sizing_requests::constraint_source(numeric.topology(), slot);
    let requests = measurement_requests_for(numeric, slot);
    &&& params == full.finish_layout(slot.node)
    &&& (numeric.topology().measure_basis)(slot) == (full.topology().measure_basis)(slot)
    &&& (params.text_wraps_on(slot.axis()) || params.measure.custom.reads_other_axis(slot.axis()))
        ==> numeric.finish_values(slot.node)[key(opposite).1 as int] == full.finish_values(slot.node)[key(opposite).1 as int]
    &&& forall |i: int| 0 <= i < requests.len() ==> {
        let (node, request) = #[trigger] requests[i];
        (numeric.measurement())(node, request) == (full.measurement())(node, request)
    }
}

pub(crate) proof fn matching_own_content<A: FinishModel + IntrinsicOracle<A::Id>>(
    numeric: &A, full: &A, slot: Request<A::Id>,
)
    requires same_intrinsic_leaf_inputs(numeric, full, slot),
    ensures measurement_requests_for(numeric, slot) == measurement_requests_for(full, slot),
        own_extent(numeric, slot) == own_extent(full, slot),
{
    assert(text_request(numeric, slot) == text_request(full, slot));
    assert(measurement_requests_for(numeric, slot) == measurement_requests_for(full, slot));
    let requests = measurement_requests_for(numeric, slot);
    if text_request(numeric, slot).is_some() {
        assert(requests[0] == (slot.node, text_request(numeric, slot).unwrap()));
    }
    if !(numeric.finish_layout(slot.node).measure.custom is None) {
        assert(requests[requests.len() - 1] == (slot.node, intrinsic::canonical_request(numeric, slot)));
    }
}

/// Both native sizing routes call the canonical finisher for this declared
/// slot. Compare its physical receipts without assuming equal slot results.
pub(crate) fn compare_free_intrinsic_producers<A: FinishPublication>(
    numeric: &mut A, full: &mut A, slot: Request<A::Id>,
) -> (stored: (StoredSize<A::Id>, StoredSize<A::Id>))
    requires free_intrinsic(old(numeric), slot), free_intrinsic(old(full), slot),
        ready_inputs(old(numeric), slot), ready_inputs(old(full), slot),
        same_intrinsic_leaf_inputs(old(numeric), old(full), slot),
    ensures stored.0.slot == slot, stored.1.slot == slot, stored.0.value == stored.1.value,
        final(numeric).finish_values(slot.node)[key(slot).1 as int] == final(full).finish_values(slot.node)[key(slot).1 as int],
        final(numeric).measurement_requests() == old(numeric).measurement_requests() + measurement_requests_for(old(full), slot),
        final(full).measurement_requests() == old(full).measurement_requests() + measurement_requests_for(old(full), slot),
        final(numeric).finish_effects() == old(numeric).finish_effects().push(FinishEffect::Publish(slot, stored.1.value)),
        final(full).finish_effects() == old(full).finish_effects().push(FinishEffect::Publish(slot, stored.1.value)),
    no_unwind
{
    proof {
        matching_own_content(numeric, full, slot);
        assert(free_intrinsic_value(numeric, slot) == free_intrinsic_value(full, slot));
    }
    let incremental = finish_size(numeric, slot);
    let reference = finish_size(full, slot);
    (incremental, reference)
}

/// Grid width on its main axis supplies both operands from its declaration.
pub(crate) open spec fn reads_intrinsic_grid_scan<A: FinishModel>(access: &A, slot: Request<A::Id>) -> bool {
    match access.finish_layout(slot.node).layout.arrangement {
        ChildrenLayout::Grid { columns: MainAxisCellSize::Width(_) | MainAxisCellSize::FitWidth(_), main_axis, .. } =>
            main_axis.index() != slot.axis().index(),
        ChildrenLayout::Grid { .. } => true,
        _ => false,
    }
}

/// Input observations consumed by a declared intrinsic size producer.
pub(crate) open spec fn same_intrinsic_inputs<A: FinishModel + IntrinsicOracle<A::Id>>(
    numeric: &A, full: &A, slot: Request<A::Id>,
) -> bool {
    &&& same_intrinsic_leaf_inputs(numeric, full, slot)
    &&& stack_intrinsic(numeric, slot) ==> numeric.finish_child_count(slot.node) == full.finish_child_count(slot.node)
    // Its content gaps read its in-flow children's parameters (`contour_saving`).
    &&& stack_intrinsic(numeric, slot) ==> flow_params(numeric, slot.node) == flow_params(full, slot.node)
    &&& (stack_intrinsic(numeric, slot) || largest_intrinsic(numeric, slot) || reads_intrinsic_grid_scan(numeric, slot))
        ==> stack_rows(numeric, slot) == stack_rows(full, slot)
    &&& reads_intrinsic_grid_scan(numeric, slot) ==> grid_track_word(numeric, slot) == grid_track_word(full, slot)
    &&& reads_intrinsic_grid_scan(numeric, slot) ==> grid_track_word(numeric, target(slot.node, !slot.vertical, Kind::Final))
        == grid_track_word(full, target(slot.node, !slot.vertical, Kind::Final))
    &&& flow_intrinsic(numeric, slot) ==> intrinsic_flow_word(numeric, slot) == intrinsic_flow_word(full, slot)
    &&& forall|cell: Lu, min: bool| #[trigger] numeric.finish_content_extent(slot.node, slot.vertical, cell, min)
        == full.finish_content_extent(slot.node, slot.vertical, cell, min)
}

pub(crate) open spec fn intrinsic_warnings<A: FinishModel>(access: &A, slot: Request<A::Id>) -> Seq<FinishEffect<A::Id>> {
    if stack_intrinsic(access, slot) { stack_intrinsic_warnings(access, slot) } else { Seq::empty() }
}

pub(crate) open spec fn intrinsic_datum<A: FinishModel + IntrinsicOracle<A::Id>>(
    access: &A, slot: Request<A::Id>,
) -> Option<Seq<crate::units::Word>> {
    if !is_intrinsic(access, slot) {
        None
    } else {
        let value = if stack_intrinsic(access, slot) {
            stack_intrinsic_value(access, slot)
        } else if grid_intrinsic(access, slot) {
            grid_intrinsic_value(access, slot)
        } else if flow_intrinsic(access, slot) {
            flow_intrinsic_value(access, slot)
        } else {
            largest_intrinsic_value(access, slot)
        };
        Some(seq![A::Float::word(value)])
    }
}

/// Compare the actual packed `Auto` and `FitContent` writes for every layout.
/// Also compare the measurement requests and warning effects issued in order.
pub(crate) fn compare_intrinsic_producers<A: FinishPublication>(
    numeric: &mut A, full: &mut A, slot: Request<A::Id>,
) -> (stored: (StoredSize<A::Id>, StoredSize<A::Id>))
    requires is_intrinsic(old(numeric), slot), is_intrinsic(old(full), slot),
        ready_inputs(old(numeric), slot), ready_inputs(old(full), slot),
        same_intrinsic_inputs(old(numeric), old(full), slot),
    ensures stored.0.slot == slot, stored.1.slot == slot, stored.0.value == stored.1.value,
        intrinsic_datum(old(full), slot) == Some(seq![A::Float::word(stored.1.value)]),
        intrinsic_datum(old(full), slot) == intrinsic_datum(old(numeric), slot),
        final(numeric).finish_values(slot.node)[key(slot).1 as int] == final(full).finish_values(slot.node)[key(slot).1 as int],
        final(numeric).measurement_requests() == old(numeric).measurement_requests() + measurement_requests_for(old(full), slot),
        final(full).measurement_requests() == old(full).measurement_requests() + measurement_requests_for(old(full), slot),
        final(numeric).finish_effects() == (old(numeric).finish_effects() + intrinsic_warnings(old(full), slot))
            .push(FinishEffect::Publish(slot, stored.1.value)),
        final(full).finish_effects() == (old(full).finish_effects() + intrinsic_warnings(old(full), slot))
            .push(FinishEffect::Publish(slot, stored.1.value)),
        final(numeric).wrap_effects() == old(numeric).wrap_effects(),
        final(full).wrap_effects() == old(full).wrap_effects(),
    no_unwind
{
    proof {
        matching_own_content(numeric, full, slot);
        assert(stack_intrinsic(numeric, slot) == stack_intrinsic(full, slot));
        assert(largest_intrinsic(numeric, slot) == largest_intrinsic(full, slot));
        assert(flow_intrinsic(numeric, slot) == flow_intrinsic(full, slot));
        assert(grid_intrinsic(numeric, slot) == grid_intrinsic(full, slot));
        assert(stack_intrinsic(numeric, slot) || largest_intrinsic(numeric, slot)
            || flow_intrinsic(numeric, slot) || grid_intrinsic(numeric, slot));
        if stack_intrinsic(numeric, slot) {
            assert(stack_intrinsic_value(numeric, slot) == stack_intrinsic_value(full, slot));
            assert(stack_intrinsic_warnings(numeric, slot) == stack_intrinsic_warnings(full, slot));
        } else if largest_intrinsic(numeric, slot) {
            assert(largest_intrinsic_value(numeric, slot) == largest_intrinsic_value(full, slot));
        } else if flow_intrinsic(numeric, slot) {
            assert(flow_intrinsic_value(numeric, slot) == flow_intrinsic_value(full, slot));
        } else {
            assert(grid_intrinsic_value(numeric, slot) == grid_intrinsic_value(full, slot));
        }
    }
    let incremental = finish_size(numeric, slot);
    let reference = finish_size(full, slot);
    (incremental, reference)
}

/// Compare the native ordered child folds using the input words each route
/// reads. Each route publishes exactly one intrinsic size word.
pub(crate) fn compare_stack_intrinsic_producers<A: FinishPublication>(
    numeric: &mut A, full: &mut A, slot: Request<A::Id>,
) -> (stored: (StoredSize<A::Id>, StoredSize<A::Id>))
    requires stack_intrinsic(old(numeric), slot), stack_intrinsic(old(full), slot),
        ready_inputs(old(numeric), slot), ready_inputs(old(full), slot),
        same_intrinsic_leaf_inputs(old(numeric), old(full), slot),
        old(numeric).finish_child_count(slot.node) == old(full).finish_child_count(slot.node),
        stack_rows(old(numeric), slot) == stack_rows(old(full), slot),
        flow_params(old(numeric), slot.node) == flow_params(old(full), slot.node),
    ensures stored.0.slot == slot, stored.1.slot == slot, stored.0.value == stored.1.value,
        final(numeric).finish_values(slot.node)[key(slot).1 as int] == final(full).finish_values(slot.node)[key(slot).1 as int],
        final(numeric).measurement_requests() == old(numeric).measurement_requests() + measurement_requests_for(old(full), slot),
        final(full).measurement_requests() == old(full).measurement_requests() + measurement_requests_for(old(full), slot),
        final(numeric).finish_effects() == (old(numeric).finish_effects() + stack_intrinsic_warnings(old(full), slot))
            .push(FinishEffect::Publish(slot, stored.1.value)),
        final(full).finish_effects() == (old(full).finish_effects() + stack_intrinsic_warnings(old(full), slot))
            .push(FinishEffect::Publish(slot, stored.1.value)),
    no_unwind
{
    proof {
        matching_own_content(numeric, full, slot);
        assert(stack_intrinsic_value(numeric, slot) == stack_intrinsic_value(full, slot));
        assert(stack_intrinsic_warnings(numeric, slot) == stack_intrinsic_warnings(full, slot));
    }
    let incremental = finish_size(numeric, slot);
    let reference = finish_size(full, slot);
    (incremental, reference)
}

/// Compare the two executable finishers with the same declarations and packed words.
/// The caller provides the already-ready inputs of a Final dependency.
fn compare_unbounded_final<A: FinishPublication>(
    reference: &mut A, direct: &mut crate::node_data::NodeLayoutData, slot: Request<A::Id>,
) -> (accepted: bool)
    where A::Float: crate::prepare_frame::FrameFloat,
    requires slot.kind is Final, ready_inputs(old(reference), slot), regular_present(old(reference), slot),
        old(direct).values == old(reference).finish_values(slot.node),
        old(direct).flags == old(reference).finish_flags(slot.node),
    ensures
        accepted ==> {
            &&& final(reference).finish_effects() == old(reference).finish_effects().push(
                FinishEffect::Publish(slot, final(direct).values[key(slot).1 as int]))
        },
        !accepted ==> *final(reference) == *old(reference) && *final(direct) == *old(direct),
    no_unwind
{
    let axis = slot.axis();
    let Some(fit) = unbounded_final_input(reference.params(slot.node), axis) else { return false; };
    if !direct.try_finish_unbounded_final::<A::Float>(axis, fit) { return false; }
    proof {
        assert(has_unbounded_final_inputs(reference.finish_layout(slot.node), axis, fit));
        assert(permits_direct_final(reference.finish_layout(slot.node), axis, reference.finish_flags(slot.node))) by {
            assert(exists |mode: bool| has_unbounded_final_inputs(reference.finish_layout(slot.node), axis, mode)
                && (!mode || reference.finish_flags(slot.node).0 & NodeFlags::flex_child(axis) == 0));
        }
        assert(canonical_direct_final(reference, slot));
    }
    finish_size(reference, slot);
    true
}
}

// Finish locality, with parameters counted as data: a slot's value depends
// only on its node's and its parent's parameters and flags, the parent's
// placed child count, the window, and the values of the inputs the request
// dispatcher lists (`sizing_requests::inputs`). Shown here for the scalar
// declarations and Final over Free and Stack parents. Grids are excluded:
// their children read the parent's track words, which are not inputs (the
// scheduler relies on the grid memo there); so is Wrap, whose children read
// line words.
#[cfg(verus_keep_ghost)]
verus! {

/// The flag bit the finishers read: wrap container.
pub(crate) open spec fn same_flag_data(f: NodeFlags, g: NodeFlags) -> bool {
    (f.0 & NodeFlags::WRAP_CONTAINER != 0) == (g.0 & NodeFlags::WRAP_CONTAINER != 0)
}

/// The fields of a node's parameters the finishers read (edit seeding's
/// field-level read model, `LAYOUT.md`): all but its placement-only
/// ones (`track_align`, `anchor`, `window_overflow`,
/// `grid_start`, `disabled`).
pub(crate) struct FinishFields {
    pub position: crate::declarations::Xy<crate::Pos>,
    pub size: crate::declarations::Xy<Size>,
    pub min_size: crate::declarations::Xy<Option<Size>>,
    pub max_size: crate::declarations::Xy<Option<Size>>,
    pub padding: crate::declarations::Xy<[Lu; 2]>,
    pub margin: crate::declarations::Xy<[crate::declarations::Margin; 2]>,
    pub children_layout: ChildrenLayout,
    pub free_placement: bool,
    pub free_margins: bool,
    pub grid_rows: Option<crate::declarations::GridTracks>,
    pub subgrid_rows: bool,
    pub implicit_tracks: crate::declarations::Xy<Option<crate::declarations::Track>>,
    pub scrolls: crate::declarations::Xy<bool>,
    pub grid_span: crate::declarations::Xy<u16>,
    pub children_origin_flipped: crate::declarations::Xy<bool>,
    pub turned: bool,
    pub transform: Option<crate::geometry::LayoutTransform>,
    pub outline: crate::geometry::Outline,
    pub containment: crate::geometry::Containment,
    pub contour_spacing: bool,
    pub children_clearance: crate::declarations::Xy<[Lu; 2]>,
    pub fill_weight: Factor,
    pub size_rule: crate::declarations::Xy<crate::declarations::SizeRule>,
    pub text: crate::declarations::TextContent,
    pub content_measure: crate::declarations::ContentMeasure,
    pub image: Option<crate::declarations::Xy<Lu>>,
}

pub(crate) open spec fn finish_fields(p: LayoutParams) -> FinishFields {
    FinishFields {
        position: p.item.position,
        size: p.rules.size,
        min_size: p.rules.min,
        max_size: p.rules.max,
        padding: p.rules.padding,
        margin: p.item.margin,
        children_layout: p.layout.arrangement,
        free_placement: p.item.free_placement,
        free_margins: p.item.free_margins,
        grid_rows: p.layout.grid_rows,
        subgrid_rows: p.layout.subgrid_rows,
        implicit_tracks: p.layout.implicit_tracks,
        scrolls: p.rules.scrolls,
        grid_span: p.item.grid_span,
        children_origin_flipped: p.layout.origin_flipped,
        turned: p.node.turned,
        transform: p.node.transform,
        outline: p.node.outline,
        containment: p.layout.containment,
        contour_spacing: p.layout.contour_spacing,
        children_clearance: p.layout.clearance,
        fill_weight: p.item.fill_weight,
        size_rule: p.rules.rule,
        text: p.measure.text,
        content_measure: p.measure.custom,
        image: p.measure.image,
    }
}

/// Two nodes' parameters agree on every field the finishers read.
pub(crate) open spec fn same_fields(p: LayoutParams, q: LayoutParams) -> bool {
    finish_fields(p) == finish_fields(q)
}

/// `node`'s in-flow children's fields, in order (`flow_params`).
pub(crate) open spec fn flow_fields<A: FinishModel + ?Sized>(access: &A, node: A::Id) -> Seq<Option<FinishFields>> {
    flow_params(access, node).map_values(|c: Option<LayoutParams>| match c { Some(p) => Some(finish_fields(p)), None => None })
}

/// Children agreeing on their fields agree on what a sequence reads of
/// them: whether one pulls, and their contour shapes.
pub(crate) proof fn flow_fields_reads<A: FinishModel>(a: &A, b: &A, node: A::Id)
    requires flow_fields(a, node) == flow_fields(b, node),
    ensures
        forall|axis: Axis| #[trigger] pulled(a, node, axis) == pulled(b, node, axis),
        crate::geometry::child_shapes(flow_params(a, node)) == crate::geometry::child_shapes(flow_params(b, node)),
{
    let (fa, fb) = (flow_params(a, node), flow_params(b, node));
    assert(fa.len() == flow_fields(a, node).len() && fb.len() == flow_fields(b, node).len());
    assert forall|j: int| 0 <= j < fa.len() implies (fa[j] is Some) == (fb[j] is Some)
        && (fa[j] is Some ==> finish_fields(fa[j]->Some_0) == finish_fields(fb[j]->Some_0)) by {
        assert(flow_fields(a, node)[j] == flow_fields(b, node)[j]);
    }
    assert forall|axis: Axis| #[trigger] pulled(a, node, axis) == pulled(b, node, axis) by {
        if pulled(a, node, axis) {
            let j = choose|j: int| 0 <= j < fa.len() && #[trigger] fa[j] is Some && {
                let m = if axis is X { fa[j]->Some_0.item.margin.x } else { fa[j]->Some_0.item.margin.y };
                m[0].pulls() || m[1].pulls()
            };
            assert(finish_fields(fa[j]->Some_0).margin == finish_fields(fb[j]->Some_0).margin);
            assert(fb[j] is Some);
        }
        if pulled(b, node, axis) {
            let j = choose|j: int| 0 <= j < fb.len() && #[trigger] fb[j] is Some && {
                let m = if axis is X { fb[j]->Some_0.item.margin.x } else { fb[j]->Some_0.item.margin.y };
                m[0].pulls() || m[1].pulls()
            };
            assert(fa[j] is Some);
            assert(finish_fields(fa[j]->Some_0).margin == finish_fields(fb[j]->Some_0).margin);
        }
    }
    let (sa, sb) = (crate::geometry::child_shapes(fa), crate::geometry::child_shapes(fb));
    assert forall|j: int| 0 <= j < sa.len() implies sa[j] == sb[j] by {
        if fa[j] is Some {
            let (x, y) = (finish_fields(fa[j]->Some_0), finish_fields(fb[j]->Some_0));
            assert(x.outline == y.outline && x.turned == y.turned && x.transform == y.transform && x.position == y.position);
            assert(x.size == y.size && x.size_rule == y.size_rule && x.min_size == y.min_size && x.max_size == y.max_size && x.margin == y.margin);
        }
    }
    assert(sa =~= sb);
}

/// A sequence's content gaps (declared, less what contour spacing saves)
/// read its fields, its child count and its in-flow children's fields.
pub(crate) proof fn content_gaps_local<A: FinishModel>(a: &A, b: &A, node: A::Id, axis: Axis)
    requires
        same_fields(a.finish_layout(node), b.finish_layout(node)),
        a.finish_child_count(node) == b.finish_child_count(node),
        flow_fields(a, node) == flow_fields(b, node),
    ensures content_gaps(a, node, axis) == content_gaps(b, node, axis),
{
    flow_fields_reads(a, b, node);
    let (x, y) = (finish_fields(a.finish_layout(node)), finish_fields(b.finish_layout(node)));
    assert(x.children_layout == y.children_layout && x.contour_spacing == y.contour_spacing);
    assert(crate::geometry::shape_fields(a.finish_layout(node)) == crate::geometry::shape_fields(b.finish_layout(node)));
    assert(declared_gaps(a, node, axis) == declared_gaps(b, node, axis));
    assert(contour_saving(a, node, axis) == contour_saving(b, node, axis));
}

/// A grid's tracks and what spanning them gives read only the fields.
pub(crate) proof fn same_fields_spans<F: FrameFloat>(p: LayoutParams, q: LayoutParams, vertical: bool, start: nat, n: nat, gap: Lu)
    requires same_fields(p, q),
    ensures
        crate::grid_content::spanned_bounds(p, vertical, start, n) == crate::grid_content::spanned_bounds(q, vertical, start, n),
        crate::grid_content::fixed_limit::<F>(p, vertical, start, n, gap) == crate::grid_content::fixed_limit::<F>(q, vertical, start, n, gap),
    decreases n,
{
    assert(finish_fields(p).children_layout == finish_fields(q).children_layout);
    assert(p.layout.grid_rows == q.layout.grid_rows && p.layout.implicit_tracks == q.layout.implicit_tracks);
    if n > 0 {
        same_fields_spans::<F>(p, q, vertical, start, (n - 1) as nat, gap);
        assert(crate::grid_content::track_at(p, vertical, (start + n - 1) as nat) == crate::grid_content::track_at(q, vertical, (start + n - 1) as nat));
    }
}

/// An item's automatic floor and cap in its grid parent read only the
/// parent's fields.
pub(crate) proof fn same_fields_automatic<F: FrameFloat>(p: LayoutParams, q: LayoutParams, vertical: bool, column: u32, row: u32, span: u16)
    requires same_fields(p, q),
    ensures
        crate::grid_content::automatic_floor(p, vertical, column, row, span) == crate::grid_content::automatic_floor(q, vertical, column, row, span),
        crate::grid_content::automatic_cap::<F>(p, vertical, column, row, span) == crate::grid_content::automatic_cap::<F>(q, vertical, column, row, span),
{
    assert(finish_fields(p).children_layout == finish_fields(q).children_layout);
    if let ChildrenLayout::Grid { main_axis, spacing_x, spacing_y, .. } = p.layout.arrangement {
        let start = if (main_axis is Y) == vertical { column } else { row };
        let n: nat = if span == 0 { 1 } else { span as nat };
        same_fields_spans::<F>(p, q, vertical, start as nat, n, if vertical { (spacing_y) } else { (spacing_x) });
    }
}

/// The data `slot`'s finisher may read besides input values.
pub(crate) open spec fn same_data<A: FinishModel>(a: &A, b: &A, slot: Request<A::Id>) -> bool {
    &&& a.topology() == b.topology()
    &&& same_fields(a.finish_layout(slot.node), b.finish_layout(slot.node))
    &&& same_flag_data(a.finish_flags(slot.node), b.finish_flags(slot.node))
    &&& a.finish_window() == b.finish_window()
    &&& forall|l: crate::geometry::Linear, budget: [Lu; 2]| #[trigger] a.finish_reflow(slot.node, l, budget) == b.finish_reflow(slot.node, l, budget)
    &&& forall|p: A::Id| (a.topology().parent)(slot.node) == Some(p) ==> {
        &&& #[trigger] same_fields(a.finish_layout(p), b.finish_layout(p))
        &&& same_flag_data(a.finish_flags(p), b.finish_flags(p))
        &&& a.finish_child_count(p) == b.finish_child_count(p)
        // A per-item sequence's middle items read whether a sibling pulls (`pulled`).
        &&& a.finish_layout(p).layout.containment is AvoidCornersPerItem ==> flow_fields(a, p) == flow_fields(b, p)
    }
}

/// The fields of a node's parameters its own scalar slots (Regular, Min,
/// Max) read, with what they read through its parent (its share, its
/// budget, its line): its declarations, fill weight, margins, placement,
/// grid span and frame. Not its padding, its children's layout, its grid
/// templates, its scrolling, its containment or its content.
pub(crate) struct ScalarFields {
    pub size: crate::declarations::Xy<Size>,
    pub min_size: crate::declarations::Xy<Option<Size>>,
    pub max_size: crate::declarations::Xy<Option<Size>>,
    pub size_rule: crate::declarations::Xy<crate::declarations::SizeRule>,
    pub fill_weight: Factor,
    pub margin: crate::declarations::Xy<[crate::declarations::Margin; 2]>,
    pub free_placement: bool,
    pub free_margins: bool,
    pub position: crate::declarations::Xy<crate::Pos>,
    pub grid_span: crate::declarations::Xy<u16>,
    pub outline: crate::geometry::Outline,
    pub transform: Option<crate::geometry::LayoutTransform>,
    pub turned: bool,
}

pub(crate) open spec fn scalar_fields(p: LayoutParams) -> ScalarFields {
    ScalarFields {
        size: p.rules.size, min_size: p.rules.min, max_size: p.rules.max, size_rule: p.rules.rule, fill_weight: p.item.fill_weight,
        margin: p.item.margin, free_placement: p.item.free_placement, free_margins: p.item.free_margins, position: p.item.position,
        grid_span: p.item.grid_span, outline: p.node.outline, transform: p.node.transform, turned: p.node.turned,
    }
}

/// `same_data` for a scalar slot: its own scalar fields (not all its
/// fields), and its parent's as `same_data` has them.
pub(crate) open spec fn same_scalar_data<A: FinishModel>(a: &A, b: &A, slot: Request<A::Id>) -> bool {
    &&& a.topology() == b.topology()
    &&& scalar_fields(a.finish_layout(slot.node)) == scalar_fields(b.finish_layout(slot.node))
    &&& same_flag_data(a.finish_flags(slot.node), b.finish_flags(slot.node))
    &&& a.finish_window() == b.finish_window()
    &&& forall|l: crate::geometry::Linear, budget: [Lu; 2]| #[trigger] a.finish_reflow(slot.node, l, budget) == b.finish_reflow(slot.node, l, budget)
    &&& forall|p: A::Id| (a.topology().parent)(slot.node) == Some(p) ==> {
        &&& #[trigger] same_fields(a.finish_layout(p), b.finish_layout(p))
        &&& same_flag_data(a.finish_flags(p), b.finish_flags(p))
        &&& a.finish_child_count(p) == b.finish_child_count(p)
        &&& a.finish_layout(p).layout.containment is AvoidCornersPerItem ==> flow_fields(a, p) == flow_fields(b, p)
    }
}

/// Agreeing on all of a node's fields, they agree on its scalar ones.
pub(crate) proof fn same_data_scalar<A: FinishModel>(a: &A, b: &A, slot: Request<A::Id>)
    requires same_data(a, b, slot),
    ensures same_scalar_data(a, b, slot),
{
    let (x, y) = (finish_fields(a.finish_layout(slot.node)), finish_fields(b.finish_layout(slot.node)));
    assert(x.size == y.size && x.min_size == y.min_size && x.max_size == y.max_size && x.size_rule == y.size_rule);
    assert(x.fill_weight == y.fill_weight && x.margin == y.margin && x.free_placement == y.free_placement && x.free_margins == y.free_margins);
    assert(x.position == y.position && x.grid_span == y.grid_span && x.outline == y.outline && x.transform == y.transform && x.turned == y.turned);
}

/// The fields of a node's parameters its own Final reads: its declarations
/// and their rule, its scrolling and grid span (where an automatic minimum
/// applies), its frame, and its shape (a corner-avoiding node's declared
/// bound). Not its margins, fill weight, placement or content.
pub(crate) struct FinalFields {
    pub size: crate::declarations::Xy<Size>,
    pub min_size: crate::declarations::Xy<Option<Size>>,
    pub max_size: crate::declarations::Xy<Option<Size>>,
    pub size_rule: crate::declarations::Xy<crate::declarations::SizeRule>,
    pub scrolls: crate::declarations::Xy<bool>,
    pub grid_span: crate::declarations::Xy<u16>,
    pub transform: Option<crate::geometry::LayoutTransform>,
    pub turned: bool,
    pub shape: crate::geometry::ShapeFields,
    /// A flex item's grow factor (`SizeBase::Flex`).
    pub fill_weight: Factor,
}

pub(crate) open spec fn final_fields(p: LayoutParams) -> FinalFields {
    FinalFields {
        size: p.rules.size, min_size: p.rules.min, max_size: p.rules.max, size_rule: p.rules.rule, scrolls: p.rules.scrolls,
        grid_span: p.item.grid_span, transform: p.node.transform, turned: p.node.turned, shape: crate::geometry::shape_fields(p),
        fill_weight: p.item.fill_weight,
    }
}

/// `same_data` for a Final slot: its own Final fields, its parent's as
/// `same_data` has them.
pub(crate) open spec fn same_final_data<A: FinishModel>(a: &A, b: &A, slot: Request<A::Id>) -> bool {
    &&& a.topology() == b.topology()
    &&& final_fields(a.finish_layout(slot.node)) == final_fields(b.finish_layout(slot.node))
    &&& same_flag_data(a.finish_flags(slot.node), b.finish_flags(slot.node))
    &&& a.finish_window() == b.finish_window()
    &&& forall|p: A::Id| (a.topology().parent)(slot.node) == Some(p) ==> {
        &&& #[trigger] same_fields(a.finish_layout(p), b.finish_layout(p))
        // A flex item reads whether its parent wraps (its line's share).
        &&& same_flag_data(a.finish_flags(p), b.finish_flags(p))
    }
}

/// Agreeing on all of a node's fields, they agree on its Final ones.
pub(crate) proof fn same_data_final<A: FinishModel>(a: &A, b: &A, slot: Request<A::Id>)
    requires same_data(a, b, slot),
    ensures same_final_data(a, b, slot),
{
    let (x, y) = (finish_fields(a.finish_layout(slot.node)), finish_fields(b.finish_layout(slot.node)));
    assert(x.fill_weight == y.fill_weight);
    assert(x.size == y.size && x.min_size == y.min_size && x.max_size == y.max_size && x.size_rule == y.size_rule);
    assert(x.scrolls == y.scrolls && x.grid_span == y.grid_span && x.transform == y.transform && x.turned == y.turned);
    assert(x.outline == y.outline && x.padding == y.padding && x.children_layout == y.children_layout && x.containment == y.containment);
    assert(x.children_origin_flipped == y.children_origin_flipped && x.grid_rows == y.grid_rows && x.contour_spacing == y.contour_spacing);
}

/// `same_data` for a sequence's EvenShare: its own shape fields (its
/// layout of its children, padding, declarations it bounds by) and frame,
/// not its margins, fill weight, placement, scrolling or content; its
/// parent's as `same_data` has them.
pub(crate) open spec fn same_share_data<A: FinishModel>(a: &A, b: &A, slot: Request<A::Id>) -> bool {
    &&& a.topology() == b.topology()
    &&& crate::geometry::shape_fields(a.finish_layout(slot.node)) == crate::geometry::shape_fields(b.finish_layout(slot.node))
    &&& a.finish_layout(slot.node).node.turned == b.finish_layout(slot.node).node.turned
    &&& a.finish_layout(slot.node).node.transform == b.finish_layout(slot.node).node.transform
    &&& same_flag_data(a.finish_flags(slot.node), b.finish_flags(slot.node))
    &&& a.finish_window() == b.finish_window()
    &&& forall|l: crate::geometry::Linear, budget: [Lu; 2]| #[trigger] a.finish_reflow(slot.node, l, budget) == b.finish_reflow(slot.node, l, budget)
    &&& forall|p: A::Id| (a.topology().parent)(slot.node) == Some(p) ==> {
        &&& #[trigger] same_fields(a.finish_layout(p), b.finish_layout(p))
        &&& same_flag_data(a.finish_flags(p), b.finish_flags(p))
        &&& a.finish_child_count(p) == b.finish_child_count(p)
        &&& a.finish_layout(p).layout.containment is AvoidCornersPerItem ==> flow_fields(a, p) == flow_fields(b, p)
    }
}

/// Agreeing on all of a node's fields, they agree on its share ones.
pub(crate) proof fn same_data_share<A: FinishModel>(a: &A, b: &A, slot: Request<A::Id>)
    requires same_data(a, b, slot),
    ensures same_share_data(a, b, slot),
{
    let (x, y) = (finish_fields(a.finish_layout(slot.node)), finish_fields(b.finish_layout(slot.node)));
    assert(x.size == y.size && x.min_size == y.min_size && x.size_rule == y.size_rule && x.transform == y.transform && x.turned == y.turned);
    assert(x.outline == y.outline && x.padding == y.padding && x.children_layout == y.children_layout && x.containment == y.containment);
    assert(x.children_origin_flipped == y.children_origin_flipped && x.grid_rows == y.grid_rows && x.contour_spacing == y.contour_spacing);
}

/// The two runs agree on every input the dispatcher lists for `slot`.
pub(crate) open spec fn same_input_values<A: FinishModel>(a: &A, b: &A, slot: Request<A::Id>) -> bool {
    forall|input: Request<A::Id>| #[trigger] sizing_requests::inputs(a.topology(), slot).contains(input)
        ==> a.finish_values(input.node)[key(input).1 as int] == b.finish_values(input.node)[key(input).1 as int]
}

/// State the parent's producers write for the slot's node, and the
/// node's own grid track words: the line words of a Wrap child, the phases
/// of the parent's Flow and Share, and grid track words.
pub(crate) open spec fn same_state<A: FinishModel>(a: &A, b: &A, slot: Request<A::Id>) -> bool {
    &&& a.wrap_words()[slot.node] == b.wrap_words()[slot.node]
    &&& a.finish_grid_column(slot.node) == b.finish_grid_column(slot.node)
    &&& a.finish_grid_row(slot.node) == b.finish_grid_row(slot.node)
    &&& grid_track_word(a, target(slot.node, slot.vertical, Kind::Final)) == grid_track_word(b, target(slot.node, slot.vertical, Kind::Final))
    &&& grid_track_word(a, target(slot.node, !slot.vertical, Kind::Final)) == grid_track_word(b, target(slot.node, !slot.vertical, Kind::Final))
    &&& forall|cell: Lu, min: bool| #[trigger] a.finish_content_extent(slot.node, slot.vertical, cell, min) == b.finish_content_extent(slot.node, slot.vertical, cell, min)
    &&& forall|p: A::Id| (a.topology().parent)(slot.node) == Some(p) ==> {
        &&& #[trigger] grid_track_word(a, target(p, parent_vertical(a, slot), Kind::Final)) == grid_track_word(b, target(p, parent_vertical(a, slot), Kind::Final))
        &&& subgrid_tracks(a, p) == subgrid_tracks(b, p)
        &&& subgrid_rows_tracks(a, p) == subgrid_rows_tracks(b, p)
        &&& forall|start: u32, span: u16| #[trigger] a.finish_track_span(p, parent_vertical(a, slot), start, span)
            == b.finish_track_span(p, parent_vertical(a, slot), start, span)
        &&& producer_phase(a, target(p, parent_vertical(a, slot), Kind::Flow)) == producer_phase(b, target(p, parent_vertical(a, slot), Kind::Flow))
        &&& producer_phase(a, target(p, parent_vertical(a, slot), Kind::EvenShare)) == producer_phase(b, target(p, parent_vertical(a, slot), Kind::EvenShare))
    }
}

/// The host's links between the dispatcher's topology and the parameters:
/// a Fill's stack parent and a flex item's flex parent are its parent, and a slot reads its parent's Flow
/// exactly when it is a Wrap item's cross axis.
pub(crate) open spec fn parent_links<A: FinishModel>(a: &A, slot: Request<A::Id>) -> bool {
    &&& forall|p: A::Id| (a.topology().stack_parent)(slot) == Some(p) ==> #[trigger] (a.topology().parent)(slot.node) == Some(p)
    &&& forall|p: A::Id| (a.topology().flex_parent)(slot) == Some(p) ==> #[trigger] (a.topology().parent)(slot.node) == Some(p)
    &&& forall|p: A::Id| #[trigger] (a.topology().parent)(slot.node) == Some(p) ==>
        (a.topology().parent_flow)(slot, p) == wrap_cross(
            ParentContext { child: &a.finish_layout(slot.node), layout: a.finish_layout(p).layout.arrangement }, parent_slot(a, slot))
}

/// The host's standing premise: the dispatcher's form of each declaration
/// is the form of the declaration the node's parameters resolve to.
pub(crate) open spec fn forms_match<A: FinishModel>(a: &A, node: A::Id, vertical: bool) -> bool {
    &&& forall|kind: Kind| (kind is Regular || kind is Min || kind is Max) ==>
        #[trigger] (a.topology().form)(target(node, vertical, kind))
            == form(scalar_declaration(a, target(node, vertical, kind)))
    // Whether it is a flex item is its parameters' `flexes_on`.
    &&& (a.topology().flexes)(target(node, vertical, Kind::Regular))
        == a.finish_layout(node).flexes_on(if vertical { crate::declarations::Axis::Y } else { crate::declarations::Axis::X })
    // Whether it is turned is its parameters' `turned`.
    &&& (a.topology().turned)(node) == a.finish_layout(node).node.turned
    // Whether it is transformed is whether its parameters hold a transform.
    &&& (a.topology().transformed)(node) == a.finish_layout(node).node.transform is Some
}

/// A scalar declaration (Pixels, AspectRatio, Frac, Fill) is local.
pub(crate) proof fn scalar_locality<A: FinishModel>(a: &A, b: &A, slot: Request<A::Id>)
    requires
        slot.kind is Regular || slot.kind is Min || slot.kind is Max,
        same_scalar_data(a, b, slot), same_state(a, b, slot), same_input_values(a, b, slot), parent_links(a, slot),
        forms_match(a, slot.node, slot.vertical),
    ensures declared_scalar(a, slot) == declared_scalar(b, slot),
{
    let t = a.topology();
    let inputs = sizing_requests::inputs(t, slot);
    assert(target(slot.node, slot.vertical, slot.kind) == slot);
    assert((t.form)(slot) == form(scalar_declaration(a, slot)));
    assert(scalar_declaration(a, slot) == scalar_declaration(b, slot));
    match scalar_declaration(a, slot) {
        Some(Size::AspectRatio(_)) => {
            let opposite = sizing_requests::ratio_source(t, slot);
            assert(inputs == seq![opposite]);
            assert(inputs.contains(opposite)) by { assert(inputs[0] == opposite); }
        },
        Some(Size::Frac(_)) => {
            parent_locality(a, b, slot, false);
        },
        Some(Size::Fill) => {
            match (t.stack_parent)(slot) {
                Some(p) if !(t.transformed)(slot.node) => {
                    let pv = parent_vertical(a, slot);
                    let share = target(p, pv, Kind::EvenShare);
                    assert(inputs == seq![share]);
                    assert(inputs.contains(share)) by { assert(inputs[0] == share); }
                    assert((t.parent)(slot.node) == Some(p));
                    assert(same_fields(a.finish_layout(p), b.finish_layout(p)));
                    assert(grid_track_word(a, target(p, pv, Kind::Final)) == grid_track_word(b, target(p, pv, Kind::Final)));
                    assert(shared_fill_extent(a, slot, p) == shared_fill_extent(b, slot, p));
                },
                _ => parent_locality(a, b, slot, true),
            }
        },
        _ => {},
    }
}

/// A Frac or parentless Fill reads its parent's Final through its inputs,
/// or a Wrap line's cross extent, or a grid's track words.
proof fn parent_locality<A: FinishModel>(a: &A, b: &A, slot: Request<A::Id>, fill: bool)
    requires
        same_scalar_data(a, b, slot), same_state(a, b, slot), same_input_values(a, b, slot), parent_links(a, slot),
        sizing_requests::inputs(a.topology(), slot) == sizing_requests::parent_inputs(a.topology(), slot),
    ensures parent_extent(a, slot, fill) == parent_extent(b, slot, fill),
{
    let t = a.topology();
    if (t.transformed)(slot.node) {
        // Its budget: its parent's padding and two Finals, its inputs.
        if let Some(p) = (t.parent)(slot.node) {
            let inputs = sizing_requests::inputs(t, slot);
            let x = target(p, false, Kind::Final);
            let y = target(p, true, Kind::Final);
            assert(inputs == seq![x, y]);
            assert(inputs.contains(x)) by { assert(inputs[0] == x); }
            assert(inputs.contains(y)) by { assert(inputs[1] == y); }
            assert(same_fields(a.finish_layout(p), b.finish_layout(p)));
            assert(parent_inner(a, target(slot.node, false, Kind::Final), p) == parent_inner(b, target(slot.node, false, Kind::Final), p));
            assert(parent_inner(a, target(slot.node, true, Kind::Final), p) == parent_inner(b, target(slot.node, true, Kind::Final), p));
        }
        assert(budget_on(a, slot.node, false) == budget_on(b, slot.node, false));
        assert(budget_on(a, slot.node, true) == budget_on(b, slot.node, true));
        return;
    }
    // On the parent's axis (`parent_slot`), the same in both runs.
    let ps = parent_slot(a, slot);
    assert(parent_slot(b, slot) == ps);
    match (t.parent)(slot.node) {
        None => {},
        Some(p) => {
            let same = target(p, ps.vertical, Kind::Final);
            let inputs = sizing_requests::inputs(t, slot);
            let layout = a.finish_layout(p).layout.arrangement;
            assert(same_fields(a.finish_layout(p), b.finish_layout(p)));
            // The parent's words in `same_state`: its Flow's phase for a line.
            assert(grid_track_word(a, same) == grid_track_word(b, same));
            if !(t.parent_flow)(slot, p) {
                // Its parent's Final along the axis is listed.
                assert(inputs.contains(same)) by { assert(inputs[0] == same); }
                assert(parent_inner(a, ps, p) == parent_inner(b, ps, p));
                if !a.finish_layout(slot.node).item.free_placement {
                    // The arrangement's obligations: its budget reads only
                    // what it says, and that is data and state tracked here.
                    crate::arrangement::arranged_is_of(layout);
                    arranged(&layout).budget_reads_tracked(a, b, slot, p);
                    arranged(&layout).budget_local(a, b, ps, p, parent_inner(a, ps, p));
                }
            }
        },
    }
}

/// Final is local: it reads its own Regular, Min and Max, which are inputs.
pub(crate) proof fn final_locality<A: FinishModel>(a: &A, b: &A, slot: Request<A::Id>)
    requires
        slot.kind is Final, regular_present(a, slot),
        same_final_data(a, b, slot), same_input_values(a, b, slot),
        forms_match(a, slot.node, slot.vertical), same_state(a, b, slot), parent_links(a, slot),
    ensures final_extent(a, slot) == final_extent(b, slot),
{
    let t = a.topology();
    let inputs = sizing_requests::inputs(t, slot);
    let regular = target(slot.node, slot.vertical, Kind::Regular);
    is_final_input(a, slot, Kind::Regular);
    assert(direct_regular(a, slot) == direct_regular(b, slot));
    if let Some(parent) = (t.parent)(slot.node) {
        let pv = parent_vertical(a, slot);
        let span = if pv { a.finish_layout(slot.node).item.grid_span.y } else { a.finish_layout(slot.node).item.grid_span.x };
        assert(final_fields(a.finish_layout(slot.node)).grid_span == final_fields(b.finish_layout(slot.node)).grid_span);
        same_fields_automatic::<A::Float>(a.finish_layout(parent), b.finish_layout(parent), pv, a.finish_grid_column(slot.node), a.finish_grid_row(slot.node), span);
    }
    assert(final_fields(a.finish_layout(slot.node)).scrolls == final_fields(b.finish_layout(slot.node)).scrolls);
    assert(automatic_floor_at(a, slot) == automatic_floor_at(b, slot));
    assert(automatic_cap_at(a, slot) == automatic_cap_at(b, slot));
    assert forall|kind: Kind| kind is Min || kind is Max implies
        #[trigger] bound_word(a, slot, kind) == bound_word(b, slot, kind) by {
        let bound = target(slot.node, slot.vertical, kind);
        assert(scalar_declaration(a, bound) == sizing_requests::resolved_size(a.finish_layout(slot.node), slot.vertical, kind));
        if bound_word(a, slot, kind).is_some() {
            assert((t.form)(bound) == form(scalar_declaration(a, bound)));
            is_final_input(a, slot, kind);
            // An automatic minimum reads the definite maximum too.
            let max = target(slot.node, slot.vertical, Kind::Max);
            assert(scalar_declaration(a, max) == sizing_requests::resolved_size(a.finish_layout(slot.node), slot.vertical, Kind::Max));
            if sizing_requests::resolved_size(a.finish_layout(slot.node), slot.vertical, Kind::Max) is Some {
                assert((t.form)(max) == form(scalar_declaration(a, max)));
                is_final_input(a, slot, Kind::Max);
            }
        }
    }
    assert(bound_word(a, slot, Kind::Min) == bound_word(b, slot, Kind::Min));
    assert(bound_word(a, slot, Kind::Max) == bound_word(b, slot, Kind::Max));
    // A ratio across a flex line reads the other axis's flexed Final.
    if sizing_requests::ratio_across_flex(t, slot) {
        ratio_final_read(a, slot);
        let other = target(slot.node, !slot.vertical, Kind::Final);
        assert(inputs.contains(other));
        assert(a.finish_values(slot.node)[key(other).1 as int] == b.finish_values(slot.node)[key(other).1 as int]);
    }
    assert(final_base(a, slot) == final_base(b, slot));
    // A flex item: its line's share is an input too.
    if let Some(parent) = (t.flex_parent)(slot) {
        flex_share_input(a, slot, parent);
        let share_slot = target(parent, sizing_requests::across(slot.vertical, (t.turned)(slot.node)), Kind::EvenShare);
        assert(inputs.contains(share_slot));
        assert(a.finish_values(parent)[key(share_slot).1 as int] == b.finish_values(parent)[key(share_slot).1 as int]);
        assert(a.finish_layout(slot.node).item.fill_weight == b.finish_layout(slot.node).item.fill_weight);
        assert(a.finish_layout(slot.node).rules.rule == b.finish_layout(slot.node).rules.rule);
        assert((t.parent)(slot.node) == Some(parent));
        assert(same_fields(a.finish_layout(parent), b.finish_layout(parent)));
        assert(same_flag_data(a.finish_flags(parent), b.finish_flags(parent)));
        assert(share_slot == target(parent, parent_vertical(a, slot), Kind::EvenShare));
        assert(grid_track_word(a, target(parent, parent_vertical(a, slot), Kind::Final)) == grid_track_word(b, target(parent, parent_vertical(a, slot), Kind::Final)));
        assert(producer_phase(a, share_slot) == producer_phase(b, share_slot));
        assert(a.wrap_words()[slot.node] == b.wrap_words()[slot.node]);
        assert(line_share(a, slot, parent) == line_share(b, slot, parent));
        assert(flex_extent(a, slot, parent) == flex_extent(b, slot, parent));
    }
}


/// A request of row `i` is among the first `n` rows' requests.
/// A transformed child's two local Finals are among a stack's or wrap's
/// Share and Flow inputs (`transformed_row`, `wrap_slot`).
proof fn transformed_wrap_reads<I: Copy>(t: sizing_requests::Topology<I>, node: I, main: bool,
    p: crate::wrap_schedule::kernel::Producer, j: int)
    requires 0 <= j < (t.children)(node).len(), (t.children)(node)[j].in_flow, (t.transformed)((t.children)(node)[j].node),
    ensures ({
        let c = (t.children)(node)[j].node;
        let inputs = sizing_requests::wrap_inputs(t, node, main, p);
        &&& inputs.contains(target(c, false, Kind::Final))
        &&& inputs.contains(target(c, true, Kind::Final))
    }),
{
    let c = (t.children)(node)[j].node;
    let wrows = sizing_requests::wrap_rows(t, node, main);
    let row = wrows[j];
    assert(row == sizing_requests::transformed_row((t.children)(node)[j]));
    reveal_with_fuel(crate::wrap_schedule::declarations, 4);
    let reqs = crate::wrap_schedule::child_requests(wrows, p, wrows.len());
    let project = |request: crate::wrap_schedule::kernel::Request<I>| sizing_requests::wrap_slot(node, main, request,
        sizing_requests::request_turned(t, request), sizing_requests::request_transformed(t, request));
    let inputs = sizing_requests::wrap_inputs(t, node, main, p);
    assert(inputs == seq![project(crate::wrap_schedule::own(p))] + reqs.map_values(project));
    let rr = crate::wrap_schedule::row_requests(row, p);
    let (rx, ry) = if p is Share {
        (crate::wrap_schedule::kernel::Request::MainDeclaration(c, 0usize), crate::wrap_schedule::kernel::Request::MainDeclaration(c, 1usize))
    } else {
        (crate::wrap_schedule::kernel::Request::MainFinal(c), crate::wrap_schedule::kernel::Request::CrossDeclaration(c, 1usize))
    };
    let d = crate::wrap_schedule::declarations(c, p, if p is Share { &row.share } else { &row.cross }, 3);
    if p is Share {
        assert(rr == d);
        assert(d[0] == rx && d[1] == ry);
    } else {
        assert(rr == seq![rx] + d);
        assert(rr[0] == rx && rr[1] == ry);
    }
    assert(rr.contains(rx) && rr.contains(ry));
    row_listed(wrows, p, wrows.len(), j, rx);
    row_listed(wrows, p, wrows.len(), j, ry);
    let mx = choose|m: int| 0 <= m < reqs.len() && reqs[m] == rx;
    let my = choose|m: int| 0 <= m < reqs.len() && reqs[m] == ry;
    assert(inputs[1 + mx] == project(rx));
    assert(inputs[1 + my] == project(ry));
    assert(project(rx) == target(c, false, Kind::Final));
    assert(project(ry) == target(c, true, Kind::Final));
}

proof fn row_listed<I>(rows: Seq<crate::wrap_schedule::Child<I>>, p: crate::wrap_schedule::kernel::Producer, n: nat, i: int,
    r: crate::wrap_schedule::kernel::Request<I>)
    requires 0 <= i < n <= rows.len(), crate::wrap_schedule::row_requests(rows[i], p).contains(r),
    ensures crate::wrap_schedule::child_requests(rows, p, n).contains(r),
    decreases n,
{
    let before = crate::wrap_schedule::child_requests(rows, p, (n - 1) as nat);
    let last = crate::wrap_schedule::row_requests(rows[n - 1], p);
    assert(crate::wrap_schedule::child_requests(rows, p, n) == before + last);
    if i == n - 1 {
        let k = choose|k: int| 0 <= k < last.len() && last[k] == r;
        assert((before + last)[before.len() + k] == r);
    } else {
        row_listed(rows, p, (n - 1) as nat, i, r);
        let k = choose|k: int| 0 <= k < before.len() && before[k] == r;
        assert((before + last)[k] == r);
    }
}

/// The Stack share is local: it reads its own Final, parameters and child
/// count, and each in-flow child's layout, flag bits and the words its fill
/// terms take, which are the child requests the dispatcher lists.
pub(crate) proof fn share_locality<A: flow::FlowShareModel>(a: &A, b: &A, slot: Request<A::Id>)
    requires
        slot.kind is EvenShare,
        same_share_data(a, b, slot), a.finish_child_count(slot.node) == b.finish_child_count(slot.node),
        same_input_values(a, b, slot),
        forall|j: int| 0 <= j < (a.topology().children)(slot.node).len()
            && (#[trigger] (a.topology().children)(slot.node)[j]).in_flow ==> {
            let c = (a.topology().children)(slot.node)[j].node;
            &&& same_fields(a.finish_layout(c), b.finish_layout(c))
            &&& same_flag_data(a.finish_flags(c), b.finish_flags(c))
            &&& forms_match(a, c, child_vertical(a, slot.vertical, c))
        },
    ensures flow::even_share_value(a, slot) == flow::even_share_value(b, slot),
{
    if !a.finish_layout(slot.node).layout.arrangement.wraps() {
        let t = a.topology();
        let v = slot.vertical;
        let inputs = sizing_requests::inputs(t, slot);
        let wrows = sizing_requests::wrap_rows(t, slot.node, v);
        let p = crate::wrap_schedule::kernel::Producer::Share;
        let reqs = crate::wrap_schedule::child_requests(wrows, p, wrows.len());
        let project = |request: crate::wrap_schedule::kernel::Request<A::Id>| sizing_requests::wrap_slot(slot.node, v, request, sizing_requests::request_turned(a.topology(), request), sizing_requests::request_transformed(a.topology(), request));
        assert(inputs == seq![sizing_requests::wrap_slot(slot.node, v, crate::wrap_schedule::own(p), sizing_requests::request_turned(a.topology(), crate::wrap_schedule::own(p)), sizing_requests::request_transformed(a.topology(), crate::wrap_schedule::own(p)))] + reqs.map_values(project));
        // Its own Final.
        let own = target(slot.node, v, Kind::Final);
        assert(inputs[0] == own);
        assert(inputs.contains(own));
        assert(flow::share_inner(a, slot) == flow::share_inner(b, slot));
        assert(declared_gaps(a, slot.node, slot.axis()) == declared_gaps(b, slot.node, slot.axis()));
        // Each in-flow child's fill reads.
        let rows = (t.children)(slot.node);
        let vertical = slot.axis().index() == 1;
        assert(vertical == v);
        let first = sizing_requests::child_at(flow::cache_rows(a, slot), 0);
        let seg = flow::line_segment(a, slot, first, None);
        assert forall|k: int| 0 <= k < seg.len() && (#[trigger] seg[k]).1 implies
            flow::child_fill_data(a, b, seg[k].0, vertical) by {
            let start = rows.len() - flow::remaining(rows, first);
            if rows.len() > 0 { assert(sizing_requests::child_at(rows, 0) == first); }
            let j = start + k;
            assert(0 <= j < rows.len());
            let c = rows[j].node;
            assert(seg[k] == (c, rows[j].in_flow));
            assert(rows[j].in_flow);
            // The child's own axis: the share reads it there.
            let cv = child_vertical(a, v, c);
            assert(forms_match(a, c, cv));
            let x = flow::child_inputs(a, c);
            let y = flow::child_inputs(b, c);
            assert(same_fields(x.layout, y.layout));
            if (t.transformed)(c) {
                transformed_wrap_reads(t, slot.node, v, p, j);
                assert(inputs.contains(target(c, false, Kind::Final)) && inputs.contains(target(c, true, Kind::Final)));
                assert(super::sizing_child::finals_agree(flow::child_inputs(a, c), flow::child_inputs(b, c)));
            }
            assert forall|kind: Kind| #[trigger] super::sizing_child::fill_reads(x, v, kind)
                implies super::sizing_child::input_word(x, v, kind) == super::sizing_child::input_word(y, v, kind) by {
              if (t.transformed)(c) {
                assert(super::sizing_child::transformed(x));
              } else {
                let wanted = target(c, cv, kind);
                let row = wrows[j];
                assert(row.id == c && row.in_flow);
                let r: crate::wrap_schedule::kernel::Request<A::Id> = if row.has_fill {
                    crate::wrap_schedule::kernel::Request::MainDeclaration(c,
                        if kind is Regular { 0usize } else if kind is Min { 1usize } else { 2usize })
                } else {
                    crate::wrap_schedule::kernel::Request::MainFinal(c)
                };
                let resolved = |k: Kind| sizing_requests::resolved_size(x.layout, cv, k);
                assert forall|k: Kind| (k is Regular || k is Min || k is Max) implies
                    #[trigger] (t.form)(target(c, cv, k)) == form(resolved(k)) by {
                    assert(scalar_declaration(a, target(c, cv, k)) == resolved(k));
                }
                if row.has_fill {
                    assert(sizing_requests::wrap_has_fill(t, c, cv));
                    // The child declares a Fill, so the kind is a declared non-Fill one.
                    assert(kind is Regular || kind is Min || kind is Max);
                    let idx: int = if kind is Regular { 0 } else if kind is Min { 1 } else { 2 };
                    assert(row.share[idx]);
                    reveal_with_fuel(crate::wrap_schedule::declarations, 4);
                    let d = crate::wrap_schedule::declarations(c, p, &row.share, 3);
                    let d2 = crate::wrap_schedule::declarations(c, p, &row.share, 2);
                    let d1 = crate::wrap_schedule::declarations(c, p, &row.share, 1);
                    if idx == 0 { assert(d1[d1.len() - 1] == r); assert(d2.contains(r) || d2 == d1); }
                    assert(d.contains(r)) by {
                        if idx == 2 { assert(d[d.len() - 1] == r); }
                        else if idx == 1 { assert(d2[d2.len() - 1] == r); assert(d.subrange(0, d2.len() as int) =~= d2 || d == d2); }
                        else { assert(d1[0] == r); }
                    }
                } else {
                    assert(!sizing_requests::wrap_has_fill(t, c, cv));
                    assert(kind is Final);
                    assert(crate::wrap_schedule::row_requests(row, p) == seq![r]);
                    assert(crate::wrap_schedule::row_requests(row, p)[0] == r);
                }
                assert(crate::wrap_schedule::row_requests(row, p).contains(r));
                row_listed(wrows, p, wrows.len(), j, r);
                let m = choose|m: int| 0 <= m < reqs.len() && reqs[m] == r;
                assert(sizing_requests::wrap_slot(slot.node, v, r, sizing_requests::request_turned(a.topology(), r), sizing_requests::request_transformed(a.topology(), r)) == wanted);
                assert(inputs[1 + m] == wanted);
                assert(inputs.contains(wanted));
              }
            }
        }
        flow::segment_rows_local(a, b, slot, slot.axis(), first, None);
    }
}

/// A declaration the intrinsic dispatcher selects is in the prefix.
proof fn intrinsic_declaration_listed<I: Copy>(t: sizing_requests::Topology<I>, s: Request<I>, kind: Kind)
    requires kind is Regular || kind is Min || kind is Max,
        sizing_requests::selected((t.form)(target(s.node, s.vertical, kind)), true),
    ensures sizing_requests::declaration_prefix(t, s, true, 3).contains(target(s.node, s.vertical, kind)),
{
    reveal_with_fuel(sizing_requests::declaration_prefix, 4);
    let order = cycle_rules::declaration_order(Kind::Regular, Kind::Min, Kind::Max);
    assert(order@[0] == Kind::Regular && order@[1] == Kind::Min && order@[2] == Kind::Max);
    let p1 = sizing_requests::declaration_prefix(t, s, true, 1);
    let p2 = sizing_requests::declaration_prefix(t, s, true, 2);
    let p3 = sizing_requests::declaration_prefix(t, s, true, 3);
    let want = target(s.node, s.vertical, kind);
    if kind is Regular {
        assert(p1[p1.len() - 1] == want);
        assert(p2 == p1 || p2 == p1.push(target(s.node, s.vertical, Kind::Min)));
        assert(p2[0] == want);
        assert(p3[0] == want);
    } else if kind is Min {
        assert(p2[p2.len() - 1] == want);
        assert(p3 == p2 || p3 == p2.push(target(s.node, s.vertical, Kind::Max)));
        assert(p3[p2.len() - 1] == want);
    } else {
        assert(p3[p3.len() - 1] == want);
    }
}

/// A request of in-flow child `j` is among the first `n` children's.
proof fn child_listed<I: Copy>(t: sizing_requests::Topology<I>, slot: Request<I>, n: nat, j: int, r: Request<I>)
    requires 0 <= j < n <= (t.children)(slot.node).len(), (t.children)(slot.node)[j].in_flow,
        sizing_requests::child_reads(t, slot, (t.children)(slot.node)[j]).contains(r),
    ensures sizing_requests::child_prefix(t, slot, n).contains(r),
    decreases n,
{
    let before = sizing_requests::child_prefix(t, slot, (n - 1) as nat);
    let child = (t.children)(slot.node)[n - 1];
    let last = sizing_requests::child_reads(t, slot, child);
    assert(sizing_requests::child_prefix(t, slot, n) == before + last);
    if j == n - 1 {
        let k = choose|k: int| 0 <= k < last.len() && last[k] == r;
        assert((before + last)[before.len() + k] == r);
    } else {
        child_listed(t, slot, (n - 1) as nat, j, r);
        let k = choose|k: int| 0 <= k < before.len() && before[k] == r;
        assert((before + last)[k] == r);
    }
}

/// The children's extent and gaps an intrinsic slot's content takes: what
/// the node's Flow measured where its content is its lines
/// (`Reads::line`), and otherwise what its arrangement gives
/// (`SizingModel::content_value`).
pub(crate) open spec fn intrinsic_children<A: FinishModel + ?Sized>(a: &A, slot: Request<A::Id>) -> (Lu, Lu) {
    let layout = a.finish_layout(slot.node).layout.arrangement;
    if layout_reads(layout, Phase::Intrinsic, slot.vertical).line { (intrinsic::intrinsic_flow_word(a, slot), Lu::ZERO) }
    else { arranged(&layout).content_value(a, slot) }
}

/// The value an intrinsic slot's producer gives: its children's extent and
/// its own content, in its box (`inherent_outer`).
pub(crate) open spec fn intrinsic_value<A: FinishModel + IntrinsicOracle<A::Id>>(a: &A, slot: Request<A::Id>) -> Lu {
    let (children, gaps) = intrinsic_children(a, slot);
    inherent_outer::<A::Float>(a.finish_layout(slot.node), slot.axis(), children, own_extent(a, slot), gaps)
}

/// `intrinsic_value` by producer, in the order `compute_size`'s contract
/// lists them.
pub(crate) proof fn intrinsic_cases<A: FinishModel + IntrinsicOracle<A::Id>>(a: &A, slot: Request<A::Id>)
    requires is_intrinsic(a, slot),
    ensures
        flow_intrinsic(a, slot) ==> intrinsic_value(a, slot) == flow_intrinsic_value(a, slot),
        !flow_intrinsic(a, slot) && grid_intrinsic(a, slot) ==> intrinsic_value(a, slot) == grid_intrinsic_value(a, slot),
        !flow_intrinsic(a, slot) && free_intrinsic(a, slot) ==> intrinsic_value(a, slot) == free_intrinsic_value(a, slot),
        !flow_intrinsic(a, slot) && stack_intrinsic(a, slot) ==> intrinsic_value(a, slot) == stack_intrinsic_value(a, slot),
        !flow_intrinsic(a, slot) && !stack_intrinsic(a, slot) && largest_intrinsic(a, slot)
            ==> intrinsic_value(a, slot) == largest_intrinsic_value(a, slot),
        flow_intrinsic(a, slot) || grid_intrinsic(a, slot) || stack_intrinsic(a, slot) || largest_intrinsic(a, slot),
{
    if free_intrinsic(a, slot) {
        intrinsic::largest_without_flow(a, slot, true, intrinsic::stack_rows(a, slot).len());
    }
}

/// The host's link for intrinsic slots: it takes its own Flow exactly when
/// its layout measures through Flow, and lists its opposite Final when its
/// text or content measure reads that axis.
pub(crate) open spec fn intrinsic_links<A: FinishModel>(a: &A, slot: Request<A::Id>) -> bool {
    &&& (a.topology().intrinsic_flow)(slot) == intrinsic::intrinsic_uses_flow(slot, a.finish_layout(slot.node).layout.arrangement)
    &&& a.finish_layout(slot.node).intrinsic_reads_other_axis(slot.axis()) ==> (a.topology().intrinsic_other)(slot)
}

/// `node`'s in-flow children's parameters agree when the topology does and
/// each in-flow child's parameters do.
pub(crate) proof fn flow_params_local<A: FinishModel>(a: &A, b: &A, node: A::Id)
    requires a.topology() == b.topology(),
        forall|j: int| 0 <= j < (a.topology().children)(node).len() && (#[trigger] (a.topology().children)(node)[j]).in_flow
            ==> same_fields(a.finish_layout((a.topology().children)(node)[j].node), b.finish_layout((a.topology().children)(node)[j].node)),
    ensures flow_fields(a, node) == flow_fields(b, node),
{
    let (fa, fb) = (flow_fields(a, node), flow_fields(b, node));
    assert forall|j: int| 0 <= j < fa.len() implies fa[j] == fb[j] by {
        let c = (a.topology().children)(node)[j];
        if c.in_flow { assert(same_fields(a.finish_layout(c.node), b.finish_layout(c.node))); }
    }
    assert(fa =~= fb);
}

/// Each in-flow child's parameters and flag bits agree, and its forms match.
pub(crate) open spec fn same_children<A: FinishModel>(a: &A, b: &A, node: A::Id, vertical: bool) -> bool {
    forall|j: int| 0 <= j < (a.topology().children)(node).len()
        && (#[trigger] (a.topology().children)(node)[j]).in_flow ==> {
        let c = (a.topology().children)(node)[j].node;
        &&& same_fields(a.finish_layout(c), b.finish_layout(c))
        &&& same_flag_data(a.finish_flags(c), b.finish_flags(c))
        &&& forms_match(a, c, child_vertical(a, vertical, c))
    }
}

/// The intrinsic producers are local. Besides the data the others read,
/// they read the node's measurements, its child count and track words, its
/// own Flow when measuring through it, each in-flow child's parameters,
/// flag bits and declared non-flex words otherwise, and its opposite Final
/// when its text or content measure reads that axis.
pub(crate) proof fn intrinsic_locality<A: FinishModel + IntrinsicOracle<A::Id>>(a: &A, b: &A, slot: Request<A::Id>)
    requires
        is_intrinsic(a, slot),
        same_data(a, b, slot), same_state(a, b, slot), a.finish_child_count(slot.node) == b.finish_child_count(slot.node),
        same_input_values(a, b, slot), intrinsic_links(a, slot),
        forall|req: crate::measurement_contract::Request| #[trigger] (a.measurement())(slot.node, req) == (b.measurement())(slot.node, req),
        same_children(a, b, slot.node, slot.vertical),
    ensures intrinsic_value(a, slot) == intrinsic_value(b, slot),
{
    let t = a.topology();
    let v = slot.vertical;
    let inputs = sizing_requests::inputs(t, slot);
    let children = (t.children)(slot.node);
    let prefix = sizing_requests::child_prefix(t, slot, children.len());
    let flowing = (t.intrinsic_flow)(slot);
    // Its line words or its children's declarations, then its chain's end,
    // then its opposite Final.
    let base = sizing_requests::chained(t, slot, if flowing { seq![target(slot.node, v, Kind::Flow)] } else { prefix });
    assert(target(slot.node, slot.vertical, slot.kind) == slot);
    assert(inputs == sizing_requests::intrinsic_inputs(t, slot));
    assert(inputs == if (t.intrinsic_other)(slot) { base.push(sizing_requests::constraint_source(t, slot)) } else { base });
    if a.finish_layout(slot.node).intrinsic_reads_other_axis(slot.axis()) {
        let opposite = sizing_requests::constraint_source(t, slot);
        assert(inputs[inputs.len() - 1] == opposite);
        assert(inputs.contains(opposite));
    }
    intrinsic::own_extent_local(a, b, slot);
    // The content gaps read the in-flow children's parameters.
    assert forall|j: int| 0 <= j < (a.topology().children)(slot.node).len() && (#[trigger] (a.topology().children)(slot.node)[j]).in_flow
        implies same_fields(a.finish_layout((a.topology().children)(slot.node)[j].node), b.finish_layout((a.topology().children)(slot.node)[j].node)) by {}
    flow_params_local(a, b, slot.node);
    content_gaps_local(a, b, slot.node, slot.axis());
    assert(flow_intrinsic(a, slot) == flow_intrinsic(b, slot));
    if flowing {
        let flow = target(slot.node, v, Kind::Flow);
        assert(inputs[0] == flow);
        assert(inputs.contains(flow));
        assert(intrinsic::intrinsic_flow_word(a, slot) == intrinsic::intrinsic_flow_word(b, slot));
    } else {
        assert forall|j: int| 0 <= j < children.len() && (#[trigger] children[j]).in_flow implies
            intrinsic::child_row_data(a, b, children[j].node, child_vertical(a, v, children[j].node)) by {
            let c = children[j].node;
            // The child's own axis.
            let cv = child_vertical(a, v, c);
            assert(forms_match(a, c, cv));
            if (t.transformed)(c) && !sizing_requests::local_reads_parent(t, c) {
                // Its two local Finals, listed for it (`transformed_reads`).
                let reads = sizing_requests::transformed_reads(t, c);
                assert(reads[0] == target(c, false, Kind::Final) && reads[1] == target(c, true, Kind::Final));
                child_listed(t, slot, children.len(), j, target(c, false, Kind::Final));
                child_listed(t, slot, children.len(), j, target(c, true, Kind::Final));
                let kx = choose|k: int| 0 <= k < prefix.len() && prefix[k] == target(c, false, Kind::Final);
                let ky = choose|k: int| 0 <= k < prefix.len() && prefix[k] == target(c, true, Kind::Final);
                assert(inputs[kx] == target(c, false, Kind::Final) && inputs[ky] == target(c, true, Kind::Final));
                assert(inputs.contains(target(c, false, Kind::Final)) && inputs.contains(target(c, true, Kind::Final)));
            }
            if !(t.transformed)(c) {
            assert forall|kind: Kind| (kind is Regular || kind is Min || kind is Max)
                && #[trigger] intrinsic::child_declaration(a, target(c, cv, kind)) is Some
                && !intrinsic::child_declaration(a, target(c, cv, kind)).unwrap().is_flex()
                implies a.finish_values(c)[key(target(c, cv, kind)).1 as int] == b.finish_values(c)[key(target(c, cv, kind)).1 as int] by {
                let want = target(c, cv, kind);
                assert(scalar_declaration(a, want) == intrinsic::child_declaration(a, want));
                assert((t.form)(want) == form(scalar_declaration(a, want)));
                let s2 = target(c, cv, slot.kind);
                assert(target(s2.node, s2.vertical, kind) == want);
                intrinsic_declaration_listed(t, s2, kind);
                child_listed(t, slot, children.len(), j, want);
                let k = choose|k: int| 0 <= k < prefix.len() && prefix[k] == want;
                assert(inputs[k] == want);
                assert(inputs.contains(want));
            }
            }
        }
        assert(intrinsic::min_content_slot(a, slot) == intrinsic::min_content_slot(b, slot));
        // The children's contributions agree, and the arrangement's content
        // reads only them and what is tracked for the slot.
        intrinsic::stack_rows_local(a, b, slot);
        let layout = a.finish_layout(slot.node).layout.arrangement;
        arranged(&layout).content_reads_tracked(a, b, slot);
        arranged(&layout).content_local(a, b, slot);
    }
}

/// The slots locality covers: every slot whose dispatcher forms match its
/// node's declarations and whose topology agrees with the parameters
/// (`parent_links`, `intrinsic_links`). A Wrap's Flow, whose value relates
/// the states before and after its scan, has its own theorem
/// (`wrap_flow_locality`).
pub(crate) open spec fn local_slot<A: FinishModel>(a: &A, slot: Request<A::Id>) -> bool {
    &&& slot.kind is Flow ==> !((a.topology().flow_mode)(slot.node) is Wrap)
    &&& forms_match(a, slot.node, slot.vertical)
    &&& parent_links(a, slot)
    &&& intrinsic_links(a, slot)
    &&& slot.kind is Final ==> regular_present(a, slot)
}

/// What `finish_size` publishes for such a slot.
pub(crate) open spec fn local_value<A: FlowAccess>(a: &A, slot: Request<A::Id>) -> Lu {
    if slot.kind is Final { final_extent(a, slot) }
    else if slot.kind is Flow { Lu::ZERO }
    else if slot.kind is EvenShare { flow::even_share_value(a, slot) }
    else if declared_scalar(a, slot).is_some() { declared_scalar(a, slot).unwrap() }
    else if scalar_declaration(a, slot) is None { A::Float::decode(cycle_rules::provisional_bits(slot.kind is Max)) }
    else { intrinsic_value(a, slot) }
}

/// Finish locality: two runs that agree on a slot's data, on the state its
/// parent's producers wrote for it, and on the values of the inputs the
/// dispatcher lists publish the same value. See the lemmas above for what
/// each producer reads.
pub(crate) proof fn finish_locality<A: FlowAccess>(a: &A, b: &A, slot: Request<A::Id>)
    requires
        local_slot(a, slot),
        same_data(a, b, slot), same_state(a, b, slot), a.finish_child_count(slot.node) == b.finish_child_count(slot.node),
        same_input_values(a, b, slot),
        forall|req: crate::measurement_contract::Request| #[trigger] (a.measurement())(slot.node, req) == (b.measurement())(slot.node, req),
        same_children(a, b, slot.node, slot.vertical),
    ensures local_value(a, slot) == local_value(b, slot),
{
    let t = a.topology();
    assert(same_fields(b.finish_layout(slot.node), a.finish_layout(slot.node)));
    if slot.kind is Final {
        same_data_final(a, b, slot);
        final_locality(a, b, slot);
    } else if slot.kind is Flow {
    } else if slot.kind is EvenShare {
        same_data_share(a, b, slot);
        share_locality(a, b, slot);
    } else {
        assert(scalar_declaration(a, slot) == scalar_declaration(b, slot));
        assert(target(slot.node, slot.vertical, slot.kind) == slot);
        assert((t.form)(slot) == form(scalar_declaration(a, slot)));
        same_data_scalar(a, b, slot);
        scalar_locality(a, b, slot);
        if declared_scalar(a, slot).is_none() && scalar_declaration(a, slot) is Some {
            assert(is_intrinsic(a, slot));
            intrinsic_locality(a, b, slot);
        }
    }
}

/// Which producer a covered slot takes, as `local_value` reads it.
pub(crate) proof fn local_cases<A: FlowAccess>(a: &A, slot: Request<A::Id>)
    requires local_slot(a, slot),
    ensures
        slot.kind is Final || slot.kind is Flow || slot.kind is EvenShare || declared_scalar(a, slot).is_some()
            || ((slot.kind is Min || slot.kind is Max) && scalar_declaration(a, slot) is None)
            || (flow_intrinsic(a, slot) && local_value(a, slot) == flow_intrinsic_value(a, slot))
            || (!flow_intrinsic(a, slot) && grid_intrinsic(a, slot) && local_value(a, slot) == grid_intrinsic_value(a, slot))
            || (!flow_intrinsic(a, slot) && !grid_intrinsic(a, slot) && free_intrinsic(a, slot) && local_value(a, slot) == free_intrinsic_value(a, slot))
            || (!flow_intrinsic(a, slot) && !grid_intrinsic(a, slot) && !free_intrinsic(a, slot) && stack_intrinsic(a, slot)
                && local_value(a, slot) == stack_intrinsic_value(a, slot))
            || (!flow_intrinsic(a, slot) && !grid_intrinsic(a, slot) && !free_intrinsic(a, slot) && !stack_intrinsic(a, slot)
                && largest_intrinsic(a, slot) && local_value(a, slot) == largest_intrinsic_value(a, slot)),
{
    if !(slot.kind is Final || slot.kind is Flow || slot.kind is EvenShare) && declared_scalar(a, slot).is_none() {
        if slot.kind is Regular {
            sizing_requests::regular_is_present(a.finish_layout(slot.node), slot.vertical);
        }
        if scalar_declaration(a, slot) is Some {
            assert(target(slot.node, slot.vertical, slot.kind) == slot);
            assert((a.topology().form)(slot) == form(scalar_declaration(a, slot)));
            assert(is_intrinsic(a, slot));
            intrinsic_cases(a, slot);
        }
    }
}

/// A Wrap's flow is local: it reads its own Share's phase and each in-flow
/// child's parameters, flag bits, line-start mark and declared cross words,
/// which are listed inputs. Two runs from agreeing states write the same
/// line words and reach the same extent.
pub(crate) proof fn wrap_flow_locality<A: flow::FlowShareModel>(a0: &A, a1: &A, b0: &A, b1: &A, slot: Request<A::Id>,
    axis: Axis, spacing: Lu, ea: Lu, eb: Lu)
    requires
        slot.kind is Flow, (a0.topology().flow_mode)(slot.node) == sizing_requests::FlowMode::Wrap(axis is Y),
        a0.topology() == b0.topology(), same_input_values(a0, b0, slot),
        flow::uses_wrap_starts(a0, slot, axis) == flow::uses_wrap_starts(b0, slot, axis),
        forall|j: int| 0 <= j < (a0.topology().children)(slot.node).len()
            && (#[trigger] (a0.topology().children)(slot.node)[j]).in_flow ==> {
            let c = (a0.topology().children)(slot.node)[j].node;
            &&& a0.finish_layout(c) == b0.finish_layout(c)
            &&& same_flag_data(a0.finish_flags(c), b0.finish_flags(c))
            &&& (a0.finish_flags(c).0 & NodeFlags::WRAP_LINE_START != 0) == (b0.finish_flags(c).0 & NodeFlags::WRAP_LINE_START != 0)
            &&& forms_match(a0, c, child_vertical(a0, !(axis is Y), c))
        },
        flow::cross_writes_from(a0, a1, slot, axis, None), flow::cross_writes_from(b0, b1, slot, axis, None),
        flow::cross_extent_and_words(a0, a1, slot, spacing, ea), flow::cross_extent_and_words(b0, b1, slot, spacing, eb),
    ensures ea == eb,
        a1.wrap_effects().skip(a0.wrap_effects().len() as int) == b1.wrap_effects().skip(b0.wrap_effects().len() as int),
{
    let t = a0.topology();
    let main = axis is Y;
    let cross = axis.index() != 1;
    assert(cross == !main);
    let inputs = sizing_requests::inputs(t, slot);
    let wrows = sizing_requests::wrap_rows(t, slot.node, main);
    let p = crate::wrap_schedule::kernel::Producer::Cross;
    let reqs = crate::wrap_schedule::child_requests(wrows, p, wrows.len());
    let project = |request: crate::wrap_schedule::kernel::Request<A::Id>| sizing_requests::wrap_slot(slot.node, main, request, sizing_requests::request_turned(a0.topology(), request), sizing_requests::request_transformed(a0.topology(), request));
    assert(inputs == seq![sizing_requests::wrap_slot(slot.node, main, crate::wrap_schedule::own(p), sizing_requests::request_turned(a0.topology(), crate::wrap_schedule::own(p)), sizing_requests::request_transformed(a0.topology(), crate::wrap_schedule::own(p)))] + reqs.map_values(project));
    let rows = (t.children)(slot.node);
    assert forall|j: int| 0 <= j < flow::cache_rows(a0, slot).len() && (#[trigger] flow::cache_rows(a0, slot)[j]).in_flow
        implies flow::child_cross_data(a0, b0, flow::cache_rows(a0, slot)[j].node, cross) by {
        let c = rows[j].node;
        // The child's own main axis: its cross reads are across that.
        let cmain = child_vertical(a0, main, c);
        assert(child_vertical(a0, !main, c) == !cmain);
        assert(forms_match(a0, c, !cmain));
        let x = flow::child_inputs(a0, c);
        let y = flow::child_inputs(b0, c);
        if (t.transformed)(c) {
            transformed_wrap_reads(t, slot.node, main, p, j);
            assert(inputs.contains(target(c, false, Kind::Final)) && inputs.contains(target(c, true, Kind::Final)));
            assert(super::sizing_child::finals_agree(x, y));
        }
        assert forall|kind: Kind| #[trigger] super::sizing_child::growth_reads(x, cross, true, kind)
            implies super::sizing_child::input_word(x, cross, kind) == super::sizing_child::input_word(y, cross, kind) by {
          if (t.transformed)(c) {
            assert(super::sizing_child::transformed(x));
          } else {
            let want = target(c, !cmain, kind);
            let row = wrows[j];
            assert(row.id == c && row.in_flow);
            let idx: usize = if kind is Regular { 0 } else if kind is Min { 1 } else { 2 };
            let r = crate::wrap_schedule::kernel::Request::CrossDeclaration(c, idx);
            assert(scalar_declaration(a0, want) == sizing_requests::resolved_size(x.layout, !cmain, kind));
            assert((t.form)(want) == form(scalar_declaration(a0, want)));
            assert(target(c, main, kind).node == c);
            assert(row.cross[idx as int]);
            reveal_with_fuel(crate::wrap_schedule::declarations, 4);
            let d = crate::wrap_schedule::declarations(c, p, &row.cross, 3);
            let d2 = crate::wrap_schedule::declarations(c, p, &row.cross, 2);
            let d1 = crate::wrap_schedule::declarations(c, p, &row.cross, 1);
            assert(d.contains(r)) by {
                if idx == 2 { assert(d[d.len() - 1] == r); }
                else if idx == 1 { assert(d2[d2.len() - 1] == r); assert(d == d2 || d == d2.push(crate::wrap_schedule::declaration(c, p, 2))); assert(d[d2.len() - 1] == r); }
                else { assert(d1[0] == r); assert(d2 == d1 || d2 == d1.push(crate::wrap_schedule::declaration(c, p, 1))); assert(d2[0] == r);
                    assert(d == d2 || d == d2.push(crate::wrap_schedule::declaration(c, p, 2))); assert(d[0] == r); }
            }
            let rr = crate::wrap_schedule::row_requests(row, p);
            assert(rr == seq![crate::wrap_schedule::kernel::Request::MainFinal(c)] + d);
            let q = choose|q: int| 0 <= q < d.len() && d[q] == r;
            assert(rr[1 + q] == r);
            assert(rr.contains(r));
            row_listed(wrows, p, wrows.len(), j, r);
            let m = choose|m: int| 0 <= m < reqs.len() && reqs[m] == r;
            assert(sizing_requests::wrap_slot(slot.node, main, r, sizing_requests::request_turned(a0.topology(), r), sizing_requests::request_transformed(a0.topology(), r)) == want);
            assert(inputs[1 + m] == want);
            assert(inputs.contains(want));
          }
        }
    }
    flow::cross_inputs_local(a0, b0, slot, axis);
    flow::wrap_flow_local(a0, a1, b0, b1, slot, axis, spacing, ea, eb);
}

/// The children's share reads are local: each in-flow child's fill words
/// are the share requests the dispatcher lists.
proof fn share_child_reads<A: flow::FlowShareModel>(a: &A, b: &A, slot: Request<A::Id>)
    requires
        slot.kind is EvenShare, a.topology() == b.topology(), same_input_values(a, b, slot),
        forall|j: int| 0 <= j < (a.topology().children)(slot.node).len()
            && (#[trigger] (a.topology().children)(slot.node)[j]).in_flow ==> {
            let c = (a.topology().children)(slot.node)[j].node;
            &&& same_fields(a.finish_layout(c), b.finish_layout(c))
            &&& same_flag_data(a.finish_flags(c), b.finish_flags(c))
            &&& forms_match(a, c, child_vertical(a, slot.vertical, c))
        },
    ensures
        forall|j: int| 0 <= j < flow::cache_rows(a, slot).len() && (#[trigger] flow::cache_rows(a, slot)[j]).in_flow
            ==> flow::child_fill_data(a, b, flow::cache_rows(a, slot)[j].node, slot.axis().index() == 1),
{
    let t = a.topology();
    let v = slot.vertical;
    let inputs = sizing_requests::inputs(t, slot);
    let wrows = sizing_requests::wrap_rows(t, slot.node, v);
    let p = crate::wrap_schedule::kernel::Producer::Share;
    let reqs = crate::wrap_schedule::child_requests(wrows, p, wrows.len());
    let project = |request: crate::wrap_schedule::kernel::Request<A::Id>| sizing_requests::wrap_slot(slot.node, v, request, sizing_requests::request_turned(a.topology(), request), sizing_requests::request_transformed(a.topology(), request));
    assert(inputs == seq![sizing_requests::wrap_slot(slot.node, v, crate::wrap_schedule::own(p), sizing_requests::request_turned(a.topology(), crate::wrap_schedule::own(p)), sizing_requests::request_transformed(a.topology(), crate::wrap_schedule::own(p)))] + reqs.map_values(project));
    let rows = (t.children)(slot.node);
    assert(slot.axis().index() == 1 <==> v);
    assert forall|j: int| 0 <= j < rows.len() && (#[trigger] rows[j]).in_flow implies
        flow::child_fill_data(a, b, rows[j].node, v) by {
        let c = rows[j].node;
        let cv = child_vertical(a, v, c);
        assert(forms_match(a, c, cv));
        let x = flow::child_inputs(a, c);
        let y = flow::child_inputs(b, c);
        if (t.transformed)(c) {
            transformed_wrap_reads(t, slot.node, v, p, j);
            assert(inputs.contains(target(c, false, Kind::Final)) && inputs.contains(target(c, true, Kind::Final)));
            assert(super::sizing_child::finals_agree(flow::child_inputs(a, c), flow::child_inputs(b, c)));
        }
        assert forall|kind: Kind| #[trigger] super::sizing_child::fill_reads(x, v, kind)
            implies super::sizing_child::input_word(x, v, kind) == super::sizing_child::input_word(y, v, kind) by {
          if (t.transformed)(c) {
            assert(super::sizing_child::transformed(x));
          } else {
            let wanted = target(c, cv, kind);
            let row = wrows[j];
            assert(row.id == c && row.in_flow);
            let r: crate::wrap_schedule::kernel::Request<A::Id> = if row.has_fill {
                crate::wrap_schedule::kernel::Request::MainDeclaration(c,
                    if kind is Regular { 0usize } else if kind is Min { 1usize } else { 2usize })
            } else {
                crate::wrap_schedule::kernel::Request::MainFinal(c)
            };
            let resolved = |k: Kind| sizing_requests::resolved_size(x.layout, cv, k);
            assert forall|k: Kind| (k is Regular || k is Min || k is Max) implies
                #[trigger] (t.form)(target(c, cv, k)) == form(resolved(k)) by {
                assert(scalar_declaration(a, target(c, cv, k)) == resolved(k));
            }
            if row.has_fill {
                assert(sizing_requests::wrap_has_fill(t, c, cv));
                assert(kind is Regular || kind is Min || kind is Max);
                let idx: int = if kind is Regular { 0 } else if kind is Min { 1 } else { 2 };
                assert(row.share[idx]);
                reveal_with_fuel(crate::wrap_schedule::declarations, 4);
                let d = crate::wrap_schedule::declarations(c, p, &row.share, 3);
                let d2 = crate::wrap_schedule::declarations(c, p, &row.share, 2);
                let d1 = crate::wrap_schedule::declarations(c, p, &row.share, 1);
                if idx == 0 { assert(d1[d1.len() - 1] == r); assert(d2.contains(r) || d2 == d1); }
                assert(d.contains(r)) by {
                    if idx == 2 { assert(d[d.len() - 1] == r); }
                    else if idx == 1 { assert(d2[d2.len() - 1] == r); assert(d.subrange(0, d2.len() as int) =~= d2 || d == d2); }
                    else { assert(d1[0] == r); }
                }
            } else {
                assert(!sizing_requests::wrap_has_fill(t, c, cv));
                assert(kind is Final);
                assert(crate::wrap_schedule::row_requests(row, p) == seq![r]);
                assert(crate::wrap_schedule::row_requests(row, p)[0] == r);
            }
            assert(crate::wrap_schedule::row_requests(row, p).contains(r));
            row_listed(wrows, p, wrows.len(), j, r);
            let m = choose|m: int| 0 <= m < reqs.len() && reqs[m] == r;
            assert(sizing_requests::wrap_slot(slot.node, v, r, sizing_requests::request_turned(a.topology(), r), sizing_requests::request_transformed(a.topology(), r)) == wanted);
            assert(inputs[1 + m] == wanted);
            assert(inputs.contains(wanted));
          }
        }
    }
}

/// A Wrap's share is local in what it writes: two runs that agree on its
/// own Final, parameters and flag bits, and on each in-flow child's
/// parameters, flag bits and listed fill words, write the same lines.
pub(crate) proof fn wrap_share_locality<A: flow::FlowShareModel>(a: &A, b: &A, slot: Request<A::Id>, spacing: Lu,
    wa: Seq<flow::LineWrite<A::Id>>, wb: Seq<flow::LineWrite<A::Id>>)
    requires
        slot.kind is EvenShare,
        same_data(a, b, slot), same_input_values(a, b, slot),
        forall|j: int| 0 <= j < (a.topology().children)(slot.node).len()
            && (#[trigger] (a.topology().children)(slot.node)[j]).in_flow ==> {
            let c = (a.topology().children)(slot.node)[j].node;
            &&& same_fields(a.finish_layout(c), b.finish_layout(c))
            &&& same_flag_data(a.finish_flags(c), b.finish_flags(c))
            &&& forms_match(a, c, child_vertical(a, slot.vertical, c))
        },
        flow::share_trace(a, slot, slot.axis(), flow::share_inner(a, slot),
            flow::break_limit(a, slot, slot.axis(), sizing_requests::child_at(flow::cache_rows(a, slot), 0), flow::share_inner(a, slot), spacing),
            spacing, sizing_requests::child_at(flow::cache_rows(a, slot), 0), wa, None),
        flow::share_trace(b, slot, slot.axis(), flow::share_inner(b, slot),
            flow::break_limit(b, slot, slot.axis(), sizing_requests::child_at(flow::cache_rows(b, slot), 0), flow::share_inner(b, slot), spacing),
            spacing, sizing_requests::child_at(flow::cache_rows(b, slot), 0), wb, None),
    ensures wa == wb,
{
    let t = a.topology();
    let inputs = sizing_requests::inputs(t, slot);
    let own = target(slot.node, slot.vertical, Kind::Final);
    let wrows = sizing_requests::wrap_rows(t, slot.node, slot.vertical);
    let p = crate::wrap_schedule::kernel::Producer::Share;
    let reqs = crate::wrap_schedule::child_requests(wrows, p, wrows.len());
    let project = |request: crate::wrap_schedule::kernel::Request<A::Id>| sizing_requests::wrap_slot(slot.node, slot.vertical, request, sizing_requests::request_turned(a.topology(), request), sizing_requests::request_transformed(a.topology(), request));
    assert(inputs == seq![sizing_requests::wrap_slot(slot.node, slot.vertical, crate::wrap_schedule::own(p), sizing_requests::request_turned(a.topology(), crate::wrap_schedule::own(p)), sizing_requests::request_transformed(a.topology(), crate::wrap_schedule::own(p)))] + reqs.map_values(project));
    assert(inputs[0] == own);
    assert(inputs.contains(own));
    assert(flow::share_inner(a, slot) == flow::share_inner(b, slot));
    share_child_reads(a, b, slot);
    flow::share_reads_local(a, b, slot, slot.axis());
    let rows = flow::cache_rows(a, slot);
    let first = sizing_requests::child_at(rows, 0);
    if rows.len() > 0 { assert(sizing_requests::child_at(rows, 0) == first); }
    // Both break at the same width: the same declaration, over items with
    // the same extents.
    let own_inner = flow::share_inner(a, slot);
    let limit = flow::break_limit(a, slot, slot.axis(), first, own_inner, spacing);
    assert(flow::cache_rows(a, slot) == flow::cache_rows(b, slot));
    if a.finish_layout(slot.node).layout.arrangement.balanced() && first.is_some() {
        flow::share_extents_agree(flow::suffix_scan_rows(a, slot, slot.axis(), first, false), flow::suffix_scan_rows(b, slot, slot.axis(), first, false));
    }
    assert(flow::break_limit(b, slot, slot.axis(), first, own_inner, spacing) == limit);
    flow::share_traces_agree(a, b, slot, slot.axis(), own_inner, limit, spacing, first, wa, wb);
}
} // verus!
