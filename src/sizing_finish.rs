//! Value reads and publication for a slot whose sizing dependencies are ready.
#![allow(unexpected_cfgs)]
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

use crate::declarations::{Axis, ChildrenLayout, FillUnit, GridTracks, SizeBase, LayoutParams, MainAxisCellSize, MAX_GRID_TRACKS, Size};
use crate::node_flags::NodeFlags;
#[cfg(not(verus_keep_ghost))]
use crate::flow::wrap_metrics;
#[cfg(verus_keep_ghost)]
use crate::wrap_metrics::kernel as wrap_metrics;
use cycle_rules::{Kind, N_SLOTS};
use sizing_requests::{Request, target};

#[path = "sizing_finish/intrinsic.rs"]
mod intrinsic;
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
    spec fn finish_values(&self, node: Self::Id) -> [f32; N_SLOTS];
    spec fn finish_child_count(&self, node: Self::Id) -> u32;
    /// The main-axis track a grid child was assigned, before sizing.
    spec fn finish_grid_column(&self, node: Self::Id) -> u32;
    /// The cross-axis track (the row) a grid child was assigned, before sizing.
    spec fn finish_grid_row(&self, node: Self::Id) -> u32;
    /// The extent of `span` tracks from `start` (and the gaps between them)
    /// across `vertical` of a grid whose tracks there are sized by its items
    /// (`grid_content::sized_axis`), as its Final sized them.
    spec fn finish_track_span(&self, node: Self::Id, vertical: bool, start: u32, span: u16) -> f32;
    /// A content grid's extent across `vertical` sized by its items, each
    /// flexible track `cell` per `fr` unit.
    spec fn finish_content_extent(&self, node: Self::Id, vertical: bool, cell: f32) -> f32;
    spec fn finish_window(&self) -> crate::declarations::Xy<f32>;
    spec fn finish_effects(&self) -> Seq<FinishEffect<Self::Id>>;
    spec fn wrap_effects(&self) -> Seq<flow::LineWrite<Self::Id>>;
    spec fn wrap_words(&self) -> Map<Self::Id, (u32, u32)>;
}

pub(crate) enum FinishEffect<I> {
    Warning(Request<I>, Warning),
    Publish(Request<I>, f32),
    AssignWidthGrid(Request<I>, f32, f32, bool),
    ResolveTracks(Request<I>),
}

/// The track a grid child starts at across `vertical`: its column on the
/// grid's main axis, its row across it.
pub(crate) open spec fn grid_track_of<A: FinishModel + ?Sized>(access: &A, child: A::Id, main_axis: Axis, vertical: bool) -> u32 {
    if (main_axis is Y) == vertical { access.finish_grid_column(child) } else { access.finish_grid_row(child) }
}

pub(crate) open spec fn assigns_width_grid(params: LayoutParams, axis: Axis) -> bool {
    match params.children_layout {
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
}

pub(crate) open spec fn permits_direct_final(params: LayoutParams, axis: Axis, flags: NodeFlags) -> bool {
    exists |fit: bool| has_unbounded_final_inputs(params, axis, fit)
        && (!fit || flags.0 & NodeFlags::flex_child(axis) == 0)
}

pub(crate) open spec fn direct_regular<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>) -> f32 {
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
) -> Option<Seq<u32>> {
    if free_intrinsic(access, slot) {
        Some(seq![A::Float::word(free_intrinsic_value(access, slot))])
    } else { None }
}

/// The packed result of an intrinsic main-axis Stack or Wrap request.
pub(crate) open spec fn stack_intrinsic_datum<A: FinishModel + IntrinsicOracle<A::Id> + ?Sized>(
    access: &A, slot: Request<A::Id>,
) -> Option<Seq<u32>> {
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

pub(crate) open spec fn parent_inner<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>, parent: A::Id) -> f32 {
    inner_extent::<A::Float>(
        access.finish_values(parent)[key(target(parent, slot.vertical, Kind::Final)).1 as int],
        pad_extent::<A::Float>(access.finish_layout(parent), slot.axis()),
    )
}

pub(crate) open spec fn line_extent<A: FinishModel + ?Sized>(
    access: &A, child: A::Id, phase: u32, metric: wrap_metrics::Metric,
) -> f32 {
    if phase == cycle_rules::SOLVED {
        let (share, cross) = access.wrap_words()[child];
        A::Float::decode(if metric is Share { share } else { cross })
    } else { 0.0f32 }
}

pub(crate) open spec fn producer_phase<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>) -> u32 {
    cycle_rules::read_state(access.finish_flags(slot.node).0, key(slot).1 as u32)
}

pub(crate) open spec fn grid_track_word<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>) -> f32 {
    let values = access.finish_values(slot.node);
    if slot.vertical { values[cycle_rules::slot_index(1, Kind::Flow) as int] }
    else { values[cycle_rules::slot_index(0, Kind::EvenShare) as int] }
}

pub(crate) open spec fn grid_track<F: FrameFloat>(inner: f32, tracks: f32, spacing: f32) -> GridTrack {
    let count = F::maximum(tracks, 1.0f32);
    let gaps = F::product(spacing, F::difference(tracks, 1.0f32));
    let cell = F::maximum(F::quotient(F::difference(inner, gaps), count), 0.0f32);
    GridTrack { count, cell, spacing }
}

pub(crate) open spec fn grid_span<F: FrameFloat>(grid: GridTrack, span: u16) -> f32 {
    let span = F::minimum(F::count_value(if span == 0 { 1u32 } else { span as u32 }), grid.count);
    F::sum(F::product(span, grid.cell), F::product(F::difference(span, 1.0f32), grid.spacing))
}

/// A subgrid's columns along its main axis, from its parameters, its
/// parent's and its assigned column: the window of the parent's template
/// it spans, or as many equal tracks as its span, with the parent's gap
/// when the parent is a grid on that axis.
pub(crate) open spec fn subgrid_from(params: LayoutParams, parent: Option<LayoutParams>, column: u32) -> (GridTracks, f32) {
    match params.children_layout {
        ChildrenLayout::Grid { main_axis, spacing_x, spacing_y, .. } => {
            let own = if main_axis is Y { spacing_y } else { spacing_x };
            let span = if main_axis is Y { params.grid_span.y } else { params.grid_span.x };
            let n: nat = if span == 0 { 1 } else if span as nat > MAX_GRID_TRACKS as nat { MAX_GRID_TRACKS as nat } else { span as nat };
            match parent {
                Some(outer) => match outer.children_layout {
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
        _ => (crate::grid_template::uniform(1), 0.0f32),
    }
}

pub(crate) open spec fn subgrid_tracks<A: FinishModel + ?Sized>(access: &A, grid: A::Id) -> (GridTracks, f32) {
    subgrid_from(access.finish_layout(grid), match (access.topology().parent)(grid) {
        Some(parent) => Some(access.finish_layout(parent)), None => None,
    }, access.finish_grid_column(grid))
}

/// The child's extent uses the same physical parent records as the native read.
pub(crate) open spec fn parent_extent<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>, fill: bool) -> f32 {
    match (access.topology().parent)(slot.node) {
        None => viewport_extent(access, slot.axis()),
        Some(parent) => {
            let params = access.finish_layout(slot.node);
            let layout = access.finish_layout(parent).children_layout;
            let inner = parent_inner(access, slot, parent);
            if params.free_placement { inner } else {
                let available = match layout {
                    ChildrenLayout::Sequence { axis, lines: Some(_), .. } if axis.index() != slot.axis().index() => {
                        let phase = producer_phase(access, target(parent, slot.vertical, Kind::Flow));
                        line_extent(access, slot.node, phase, wrap_metrics::Metric::Cross)
                    },
                    // Tracks sized by their items: the extent its Final sized.
                    ChildrenLayout::Grid { main_axis, .. }
                        if crate::grid_content::sized_axis::<A::Float>(access.finish_layout(parent), slot.vertical) => {
                        let span = if slot.vertical { params.grid_span.y } else { params.grid_span.x };
                        access.finish_track_span(parent, slot.vertical, grid_track_of(access, slot.node, main_axis, slot.vertical), span)
                    },
                    ChildrenLayout::Grid { columns: MainAxisCellSize::Tracks(template), main_axis, spacing_x, spacing_y, .. }
                        if main_axis.index() == slot.axis().index() => {
                        let spacing = if slot.vertical { spacing_y } else { spacing_x };
                        let span = if slot.vertical { params.grid_span.y } else { params.grid_span.x };
                        crate::grid_template::span_extent::<A::Float>(template, inner, spacing, access.finish_grid_column(slot.node), span)
                    },
                    ChildrenLayout::Grid { columns: MainAxisCellSize::Subgrid, main_axis, .. }
                        if main_axis.index() == slot.axis().index() => {
                        let span = if slot.vertical { params.grid_span.y } else { params.grid_span.x };
                        let (template, spacing) = subgrid_tracks(access, parent);
                        crate::grid_template::span_extent::<A::Float>(template, inner, spacing,
                            access.finish_grid_column(slot.node), span)
                    },
                    // A row template across the main axis: the rows the child
                    // spans from its assigned row.
                    ChildrenLayout::Grid { main_axis, spacing_x, spacing_y, .. }
                        if main_axis.index() != slot.axis().index() && access.finish_layout(parent).grid_rows is Some => {
                        let spacing = if slot.vertical { spacing_y } else { spacing_x };
                        let span = if slot.vertical { params.grid_span.y } else { params.grid_span.x };
                        crate::grid_template::span_extent::<A::Float>(access.finish_layout(parent).grid_rows->Some_0,
                            inner, spacing, access.finish_grid_row(slot.node), span)
                    },
                    ChildrenLayout::Grid { spacing_x, spacing_y, .. } => {
                        let spacing = if slot.vertical { spacing_y } else { spacing_x };
                        let span = if slot.vertical { params.grid_span.y } else { params.grid_span.x };
                        let tracks = grid_track_word(access, target(parent, slot.vertical, Kind::Final));
                        grid_span::<A::Float>(grid_track::<A::Float>(inner, tracks, spacing), span)
                    },
                    ChildrenLayout::Sequence { axis, lines: None, .. } if axis.index() == slot.axis().index() =>
                        A::Float::maximum(A::Float::difference(inner, declared_gaps(access, parent, slot.axis())), 0.0f32),
                    _ => inner,
                };
                if fill && !(layout is Free) {
                    subtract_margins::<A::Float>(available, margin_pair::<A::Float>(params, slot.axis()))
                } else { available }
            }
        },
    }
}

pub(crate) open spec fn shared_fill_extent<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>, parent: A::Id) -> f32 {
    let share = target(parent, slot.vertical, Kind::EvenShare);
    let value = if access.finish_flags(parent).0 & NodeFlags::WRAP_CONTAINER == 0 {
        access.finish_values(parent)[key(share).1 as int]
    } else {
        line_extent(access, slot.node, producer_phase(access, share), wrap_metrics::Metric::Share)
    };
    A::Float::product(value, access.finish_layout(slot.node).fill_weight)
}

pub(crate) open spec fn scalar_declaration<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>) -> Option<Size> {
    if !(slot.kind is Regular || slot.kind is Min || slot.kind is Max) { None } else {
        let flags = access.finish_flags(slot.node);
        sizing_requests::resolved_size(access.finish_layout(slot.node), slot.vertical, slot.kind)
    }
}

/// The scalar declaration reads its physical inputs before publishing a size.
pub(crate) open spec fn declared_scalar<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>) -> Option<f32> {
    match scalar_declaration(access, slot) {
        Some(Size::Pixels(px)) => Some(px),
        Some(Size::AspectRatio(ratio)) => Some(aspect::<A::Float>(slot.axis(),
            access.finish_values(slot.node)[key(target(slot.node, !slot.vertical, Kind::Final)).1 as int], ratio)),
        Some(Size::Frac(fraction)) => Some(A::Float::product(parent_extent(access, slot, false), fraction)),
        Some(Size::Fill) => Some(match (access.topology().stack_parent)(slot) {
            Some(parent) => shared_fill_extent(access, slot, parent),
            None => parent_extent(access, slot, true),
        }),
        _ => None,
    }
}

pub(crate) open spec fn scalar_effects_stable<A: FinishModel + ?Sized>(before: &A, after: &A) -> bool {
    &&& intrinsic_effects_stable(before, after)
    &&& after.measurement_requests() == before.measurement_requests()
}

pub(crate) open spec fn viewport_extent<A: FinishModel + ?Sized>(access: &A, axis: Axis) -> f32 {
    if axis is X { access.finish_window().x } else { access.finish_window().y }
}

pub(crate) open spec fn reads_parent_extent<A: FinishModel + ?Sized>(
    access: &A, slot: Request<A::Id>,
) -> bool {
    match (access.topology().form)(slot) {
        Some(Form::Fraction) => true,
        Some(Form::Fill) => (access.topology().stack_parent)(slot).is_none(),
        _ => false,
    }
}

pub(crate) open spec fn wrap_cross<I>(context: ParentContext, slot: Request<I>) -> bool {
    !context.child.free_placement && match context.layout {
        ChildrenLayout::Sequence { axis, lines: Some(_), .. } => axis.index() != slot.vertical as usize,
        _ => false,
    }
}

pub(crate) open spec fn grid_other_axis<I>(context: ParentContext, slot: Request<I>) -> bool {
    !context.child.free_placement && match context.layout {
        ChildrenLayout::Grid { columns: MainAxisCellSize::Width(_) | MainAxisCellSize::FitWidth(_), main_axis, .. } =>
            main_axis.index() != slot.vertical as usize,
        _ => false,
    }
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
    ensures is_ready(access, target(slot.node, !slot.vertical, Kind::Final)),
{
    let other = target(slot.node, !slot.vertical, Kind::Final);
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
    assert(all == declared + sizing_requests::content_inputs(access.topology(), slot));
    assert(prefix == if form(regular).is_some() { Seq::<Request<A::Id>>::empty().push(regular) } else { Seq::empty() });
    assert(through_min == if form(min).is_some() { prefix.push(min) } else { prefix });
    assert(declared == if form(max).is_some() { through_min.push(max) } else { through_min });
    let wanted = if kind is Regular { 0 } else if kind is Min { prefix.len() as int } else { through_min.len() as int };
    assert(0 <= wanted < declared.len());
    assert(declared[wanted] == target(slot.node, slot.vertical, kind));
    assert(all[wanted] == declared[wanted]);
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
    fn words(&self, slot: Request<Self::Id>) -> &[f32; N_SLOTS];

    #[cfg_attr(verus_keep_ghost, verus_spec(parent =>
        ensures parent == (self.topology().stack_parent)(slot),
        no_unwind
    ))]
    fn stack_parent(&self, slot: Request<Self::Id>) -> Option<Self::Id>;

    #[cfg_attr(verus_keep_ghost, verus_spec(params => ensures *params == self.finish_layout(node), no_unwind))]
    fn params(&self, node: Self::Id) -> &LayoutParams;

    #[cfg_attr(verus_keep_ghost, verus_spec(flags => ensures flags == self.finish_flags(node), no_unwind))]
    fn flags(&self, node: Self::Id) -> NodeFlags;

    #[cfg_attr(verus_keep_ghost, verus_spec(words =>
        ensures (words[0], words[1]) == self.wrap_words()[node],
        no_unwind
    ))]
    fn line_words(&self, node: Self::Id) -> &[u32; 2];

    #[cfg_attr(verus_keep_ghost, verus_spec(parent =>
        ensures parent == (self.topology().parent)(node),
        no_unwind
    ))]
    fn parent(&self, node: Self::Id) -> Option<Self::Id>;

    #[cfg_attr(verus_keep_ghost, verus_spec(context =>
        ensures wrap_cross(context, slot) == (self.topology().parent_flow)(slot, parent),
            grid_other_axis(context, slot) == (self.topology().parent_other)(slot, parent),
            *context.child == self.finish_layout(slot.node),
            context.layout == self.finish_layout(parent).children_layout,
        no_unwind
    ))]
    fn parent_context(&self, slot: Request<Self::Id>, parent: Self::Id) -> ParentContext<'_>;

    #[cfg_attr(verus_keep_ghost, verus_spec(extent =>
        ensures extent == viewport_extent(old(self), axis),
            final(self).topology() == old(self).topology(), final(self).ready() == old(self).ready(),
            scalar_effects_stable(old(self), final(self)),
        no_unwind
    ))]
    fn window_extent(&mut self, axis: Axis) -> f32;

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
    fn track_span(&self, node: Self::Id, vertical: bool, start: u32, span: u16) -> f32;

    /// Grid `node`'s extent across `vertical` from what its items contribute.
    #[cfg_attr(verus_keep_ghost, verus_spec(extent => ensures extent == self.finish_content_extent(node, vertical, cell), no_unwind))]
    fn content_extent(&self, node: Self::Id, vertical: bool, cell: f32) -> f32;

    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_spec(gaps => ensures gaps == declared_gaps(self, node, axis), no_unwind))]
    fn stack_gaps(&self, node: Self::Id, axis: Axis) -> f32 {
        let layout = self.params(node).children_layout;
        let ChildrenLayout::Sequence { axis: main, spacing, .. } = layout else {
            return 0.0;
        };
        if main.index() != axis.index() { return 0.0; }
        stack_gap_total::<Self::Float>(spacing, self.placed_child_count(node))
    }

    #[cfg_attr(verus_keep_ghost, verus_spec(result => ensures result == margin_pair::<Self::Float>(*params, axis), no_unwind))]
    fn margins(params: &LayoutParams, axis: Axis) -> [f32; 2];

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
fn read<A: FinishAccess>(access: &A, slot: Request<A::Id>) -> f32 {
    cycle_rules::read_slot(access.words(slot), slot.vertical as usize, slot.kind)
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(tracks => ensures tracks == grid_track_word(access, slot), no_unwind))]
fn grid_tracks<A: FinishAccess + ?Sized>(access: &A, slot: Request<A::Id>) -> f32 {
    let kind = if slot.vertical { Kind::Flow } else { Kind::EvenShare };
    access.words(slot)[crate::node_flags::slot_index(slot.axis(), kind)]
}

#[cfg(verus_keep_ghost)]
verus! {
pub(crate) open spec fn margin_pair<F: FrameFloat>(params: LayoutParams, axis: Axis) -> [f32; 2] {
    let margins = if axis is X { params.margin.x } else { params.margin.y };
    [F::margin_value(margins[0]), F::margin_value(margins[1])]
}

pub(crate) open spec fn gap_extent<F: FrameFloat>(spacing: f32, count: u32) -> f32 {
    F::product(spacing, F::maximum(F::difference(F::count_value(count), 1.0f32), 0.0f32))
}

pub(crate) open spec fn declared_gaps<A: FinishModel + ?Sized>(access: &A, node: A::Id, axis: Axis) -> f32 {
    match access.finish_layout(node).children_layout {
        ChildrenLayout::Sequence { axis: main, spacing, .. } =>
            if main.index() == axis.index() { gap_extent::<A::Float>(spacing, access.finish_child_count(node)) }
            else { 0.0f32 },
        _ => 0.0f32,
    }
}

pub(crate) open spec fn pad_extent<F: FrameFloat>(params: LayoutParams, axis: Axis) -> f32 {
    let pads = if axis is X { params.padding.x } else { params.padding.y };
    F::sum(pads[0], pads[1])
}

pub(crate) open spec fn inner_extent<F: FrameFloat>(size: f32, padding: f32) -> f32 {
    let extent = F::difference(size, padding);
    if 0u32 < F::word(extent) <= 0x7f80_0000u32 { extent } else { 0.0f32 }
}

pub(crate) open spec fn inherent_extent<F: FrameFloat>(children: f32, own: f32, gaps: f32, padding: f32) -> f32 {
    F::sum(F::sum(F::maximum(children, own), gaps), padding)
}

pub(crate) open spec fn subtract_margins<F: FrameFloat>(size: f32, margins: [f32; 2]) -> f32 {
    let margin = F::sum(margins[0], margins[1]);
    if F::word(margin) & 0x7fff_ffffu32 == 0 { size } else { inner_extent::<F>(size, margin) }
}
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
pub(crate) fn padding(params: &LayoutParams, axis: Axis) -> f32 {
    #[cfg(not(verus_keep_ghost))]
    { padding_for::<crate::placement_geometry::RustFloat>(params, axis) }
    #[cfg(verus_keep_ghost)]
    {
        let [start, end] = *params.padding.component(axis);
        start + end
    }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(value => ensures value == pad_extent::<F>(*params, axis), no_unwind))]
pub(crate) fn padding_for<F: FrameFloat>(params: &LayoutParams, axis: Axis) -> f32 {
    let [start, end] = *params.padding.component(axis);
    F::add(start, end)
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(gaps => ensures gaps == gap_extent::<F>(spacing, count), no_unwind))]
pub(crate) fn stack_gap_total<F: FrameFloat>(spacing: f32, count: u32) -> f32 {
    let gap_count = F::max(F::subtract(F::from_count(count), 1.0), 0.0);
    F::multiply(spacing, gap_count)
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(value => ensures value == inner_extent::<F>(size, padding), no_unwind))]
pub(crate) fn inner<F: FrameFloat>(size: f32, padding: f32) -> f32 {
    let extent = F::subtract(size, padding);
    if F::positive(extent) { extent } else { 0.0 }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(value => ensures value == subtract_margins::<F>(size, margins), no_unwind))]
pub(crate) fn inside_margins<F: FrameFloat>(size: f32, margins: [f32; 2]) -> f32 {
    let [start, end] = margins;
    let margin = F::add(start, end);
    if F::is_zero(margin) { size } else { inner::<F>(size, margin) }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(value => ensures value == inherent_extent::<F>(children, own, gaps, padding), no_unwind))]
pub(crate) fn intrinsic_extent<F: FrameFloat>(children: f32, own: f32, gaps: f32, padding: f32) -> f32 {
    F::add(F::add(F::max(children, own), gaps), padding)
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) struct GridTrack {
    pub(crate) count: f32,
    pub(crate) cell: f32,
    pub(crate) spacing: f32,
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl GridTrack {
    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(grid => ensures grid == grid_track::<F>(inner, n, spacing), no_unwind))]
    pub(crate) fn new<F: FrameFloat>(inner: f32, n: f32, spacing: f32) -> Self {
        let count = F::max(n, 1.0);
        let gaps = F::multiply(spacing, F::subtract(n, 1.0));
        let cell = F::max(F::divide(F::subtract(inner, gaps), count), 0.0);
        Self { count, cell, spacing }
    }

    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(extent => ensures extent == grid_span::<F>(*self, span), no_unwind))]
    pub(crate) fn extent<F: FrameFloat>(&self, span: u16) -> f32 {
        let span = F::min(F::from_count(if span == 0 { 1 } else { span as u32 }), self.count);
        F::add(F::multiply(span, self.cell), F::multiply(F::subtract(span, 1.0), self.spacing))
    }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(extent => ensures extent == line_extent(access, child, phase, metric), no_unwind))]
fn line_metric<A: FinishAccess>(access: &A, child: A::Id, phase: u32, metric: wrap_metrics::Metric) -> f32 {
    match wrap_metrics::ready_metric(phase == cycle_rules::SOLVED, metric) {
        Some(metric) => A::Float::from_word(wrap_metrics::read_metric(access.line_words(child), metric)),
        None => 0.0,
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
fn parent_size<A: FinishAccess>(access: &mut A, slot: Request<A::Id>, fill: bool) -> f32 {
    let axis = slot.axis();
    let Some(parent) = access.parent(slot.node) else { return access.window_extent(axis); };
    let context = access.parent_context(slot, parent);
    let params = context.child;
    let layout = context.layout;
    if !params.free_placement {
        if let ChildrenLayout::Sequence { axis: main, lines: Some(_), .. } = layout {
            if main.index() != axis.index() {
                #[cfg(verus_keep_ghost)]
                proof! {
                    let input = target(parent, slot.vertical, Kind::Flow);
                    let deps = sizing_requests::inputs(access.topology(), slot);
                    assert(wrap_cross(context, slot));
                    assert(deps == seq![input]);
                    assert(deps[0] == input);
                    read_dependency(access, slot, input);
                }
                let phase = access.flags(parent).check_state(axis, Kind::Flow);
                let extent = line_metric(access, slot.node, phase, wrap_metrics::Metric::Cross);
                return if fill { inside_margins::<A::Float>(extent, A::margins(params, axis)) } else { extent };
            }
        }
    }
    let parent_final = target(parent, slot.vertical, Kind::Final);
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(!wrap_cross(context, slot));
        let deps = sizing_requests::inputs(access.topology(), slot);
        let other = target(parent, !slot.vertical, Kind::Final);
        if (access.topology().parent_other)(slot, parent) {
            assert(deps == seq![parent_final, other]);
            assert(deps[1] == other);
            read_dependency(access, slot, other);
        } else {
            assert(deps == seq![parent_final]);
        }
        assert(deps[0] == parent_final);
        read_dependency(access, slot, parent_final);
    }
    let inner = inner::<A::Float>(read(access, parent_final), padding_for::<A::Float>(access.params(parent), axis));
    if params.free_placement {
        return inner;
    }
    let available = match layout {
        // Tracks sized by their items: the extent the grid's Final sized.
        ChildrenLayout::Grid { main_axis, .. }
            if crate::grid_content::sized_axis_of::<A::Float>(access.params(parent), slot.vertical) => {
            let start = if (matches!(main_axis, Axis::Y)) == slot.vertical { access.grid_column(slot.node) } else { access.grid_row(slot.node) };
            access.track_span(parent, slot.vertical, start, *params.grid_span.component(axis))
        }
        ChildrenLayout::Grid { columns: MainAxisCellSize::Tracks(template), main_axis, spacing_x, spacing_y, .. }
            if main_axis.index() == axis.index() => {
            // The tracks the child spans from its assigned column.
            let spacing = if slot.vertical { spacing_y } else { spacing_x };
            crate::grid_template::item_extent::<A::Float>(&template, inner, spacing,
                access.grid_column(slot.node), *params.grid_span.component(axis))
        }
        ChildrenLayout::Grid { columns: MainAxisCellSize::Subgrid, main_axis, .. } if main_axis.index() == axis.index() => {
            // The parent's tracks this subgrid spans.
            let (template, spacing) = subgrid_columns(access, parent);
            crate::grid_template::item_extent::<A::Float>(&template, inner, spacing,
                access.grid_column(slot.node), *params.grid_span.component(axis))
        }
        ChildrenLayout::Grid { main_axis, spacing_x, spacing_y, .. } if main_axis.index() != axis.index() && access.params(parent).grid_rows.is_some() => {
            // The rows the child spans from its assigned row.
            let spacing = if slot.vertical { spacing_y } else { spacing_x };
            match access.params(parent).grid_rows {
                Some(rows) => crate::grid_template::item_extent::<A::Float>(&rows,
                    inner, spacing, access.grid_row(slot.node), *params.grid_span.component(axis)),
                None => inner,
            }
        }
        ChildrenLayout::Grid { spacing_x, spacing_y, .. } => {
            let spacing = if slot.vertical { spacing_y } else { spacing_x };
            let grid = GridTrack::new::<A::Float>(inner, grid_tracks(access, parent_final), spacing);
            grid.extent::<A::Float>(*params.grid_span.component(axis))
        }
        ChildrenLayout::Sequence { axis: main, lines: None, .. } if main.index() == axis.index() => {
            A::Float::max(A::Float::subtract(inner, access.stack_gaps(parent, axis)), 0.0)
        }
        _ => inner,
    };
    if fill && !matches!(layout, ChildrenLayout::Free) {
        inside_margins::<A::Float>(available, A::margins(params, axis))
    } else {
        available
    }
}

/// A subgrid's columns and gap (`subgrid_tracks`).
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out => ensures out == subgrid_tracks(access, grid), no_unwind))]
pub(crate) fn subgrid_columns<A: FinishAccess + ?Sized>(access: &A, grid: A::Id) -> (GridTracks, f32) {
    let parent = match access.parent(grid) { Some(parent) => Some(access.params(parent)), None => None };
    subgrid_of(access.params(grid), parent, access.grid_column(grid))
}

/// `subgrid_from`, for sizing and placement alike.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    ensures out == subgrid_from(*params, match parent { Some(outer) => Some(*outer), None => None }, column),
    no_unwind
))]
pub(crate) fn subgrid_of(params: &LayoutParams, parent: Option<&LayoutParams>, column: u32) -> (GridTracks, f32) {
    let ChildrenLayout::Grid { main_axis, spacing_x, spacing_y, .. } = params.children_layout else {
        return (crate::grid_template::uniform_tracks(1), 0.0);
    };
    let own = if matches!(main_axis, Axis::Y) { spacing_y } else { spacing_x };
    let span = *params.grid_span.component(main_axis);
    let n = if span == 0 { 1 } else if span as usize > MAX_GRID_TRACKS { MAX_GRID_TRACKS } else { span as usize };
    let Some(outer) = parent else { return (crate::grid_template::uniform_tracks(n), own) };
    match outer.children_layout {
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

#[cfg(verus_keep_ghost)]
verus! {
pub(crate) open spec fn clamp_extent<F: FloatBounds>(size: f32, min: Option<f32>, max: Option<f32>) -> f32 {
    let capped = match max { Some(upper) => F::minimum(size, upper), None => size };
    match min { Some(lower) => F::maximum(capped, lower), None => capped }
}

/// Whether a node's automatic minimum is a floor: it does not scroll, and in
/// its parent the minimum applies (`grid_content::automatic_floor`).
pub(crate) open spec fn automatic_floor_at<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>) -> bool {
    !(if slot.vertical { access.finish_layout(slot.node).scrolls.y } else { access.finish_layout(slot.node).scrolls.x })
    && match (access.topology().parent)(slot.node) {
        Some(parent) => crate::grid_content::automatic_floor(access.finish_layout(parent), slot.vertical,
            access.finish_grid_column(slot.node), access.finish_grid_row(slot.node),
            if slot.vertical { access.finish_layout(slot.node).grid_span.y } else { access.finish_layout(slot.node).grid_span.x }),
        None => true,
    }
}

/// CSS's cap on a node's automatic minimum from the grid tracks it spans
/// (`grid_content::automatic_cap`).
pub(crate) open spec fn automatic_cap_at<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>) -> Option<f32> {
    match (access.topology().parent)(slot.node) {
        Some(parent) => crate::grid_content::automatic_cap::<A::Float>(access.finish_layout(parent), slot.vertical,
            access.finish_grid_column(slot.node), access.finish_grid_row(slot.node),
            if slot.vertical { access.finish_layout(slot.node).grid_span.y } else { access.finish_layout(slot.node).grid_span.x }),
        None => None,
    }
}

pub(crate) open spec fn bound_word<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>, kind: Kind) -> Option<f32> {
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
            Some(match automatic_cap_at(access, slot) { Some(cap) => A::Float::minimum(sized, cap), None => sized })
        } else { Some(word) }
    } else { None }
}

/// A `Fill` bound counted in units of the node's content: it is the share
/// times the weight, and the content multiplies it (`FillUnit::Content`).
pub(crate) open spec fn scales_fill<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>, kind: Kind) -> bool {
    let bound = target(slot.node, slot.vertical, kind);
    &&& (if slot.vertical { access.finish_layout(slot.node).size_rule.y } else { access.finish_layout(slot.node).size_rule.x }).fill_unit is Content
    &&& scalar_declaration(access, bound) == Some(Size::Fill)
    &&& (access.topology().stack_parent)(bound).is_some()
    &&& scalar_declaration(access, target(slot.node, slot.vertical, Kind::Regular)) != Some(Size::Fill)
    &&& 0u32 < A::Float::word(direct_regular(access, slot)) <= 0x7f80_0000u32
}

pub(crate) open spec fn final_bound<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>, kind: Kind) -> Option<f32> {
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
    &&& (if slot.vertical { access.finish_layout(slot.node).size_rule.y } else { access.finish_layout(slot.node).size_rule.x }).base is Maximum
    &&& scalar_declaration(access, max) == Some(Size::Fill)
    &&& (access.topology().stack_parent)(max).is_none()
}

pub(crate) open spec fn final_extent<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>) -> f32 {
    if stretches(access, slot) {
        let space = match final_bound(access, slot, Kind::Max) { Some(space) => space, None => direct_regular(access, slot) };
        clamp_extent::<A::Float>(space, final_bound(access, slot, Kind::Min), None)
    } else {
        clamp_extent::<A::Float>(direct_regular(access, slot), final_bound(access, slot, Kind::Min),
            final_bound(access, slot, Kind::Max))
    }
}
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(value => ensures value == clamp_extent::<F>(size, min, max), no_unwind))]
pub(crate) fn clamp<F: FloatBounds>(size: f32, min: Option<f32>, max: Option<f32>) -> f32 {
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
fn bound<A: FinishAccess>(access: &A, slot: Request<A::Id>, kind: Kind) -> Option<f32> {
    let input = target(slot.node, slot.vertical, kind);
    let Some(declared) = access.declaration(input) else { return None; };
    // An automatic minimum that is no floor in its parent.
    if matches!(kind, Kind::Min) && matches!(declared, Size::Automatic) {
        let floor = !*access.params(slot.node).scrolls.component(slot.axis()) && match access.parent(slot.node) {
            Some(parent) => crate::grid_content::automatic_floor_of(access.params(parent), slot.vertical,
                access.grid_column(slot.node), access.grid_row(slot.node), *access.params(slot.node).grid_span.component(slot.axis())),
            None => true,
        };
        if !floor { return None; }
        // A content-based minimum is capped by a definite size, and by the
        // fixed tracks it spans.
        let cap = match access.parent(slot.node) {
            Some(parent) => crate::grid_content::automatic_cap_of::<A::Float>(access.params(parent), slot.vertical,
                access.grid_column(slot.node), access.grid_row(slot.node), *access.params(slot.node).grid_span.component(slot.axis())),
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
fn scaled_bound<A: FinishAccess>(access: &A, slot: Request<A::Id>, kind: Kind, regular: f32) -> Option<f32> {
    let value = bound(access, slot, kind)?;
    let input = target(slot.node, slot.vertical, kind);
    if matches!(access.params(slot.node).size_rule.component(slot.axis()).fill_unit, FillUnit::Content) && matches!(access.declaration(input), Some(Size::Fill))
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
    if params.min_size.component(axis).is_some() || params.max_size.component(axis).is_some()
        || matches!(params.children_layout, ChildrenLayout::Grid {
            main_axis, columns: MainAxisCellSize::Width(_), ..
        } if main_axis.index() == axis.index())
        || matches!(params.children_layout, ChildrenLayout::Grid {
            main_axis, columns: MainAxisCellSize::FitWidth(_), ..
        } if main_axis.index() == axis.index())
        || crate::grid_content::templated(*params, matches!(axis, Axis::Y))
    {
        return None;
    }
    Some(matches!(*params.size.component(axis), Size::FitContent))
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
fn final_size<A: FinishAccess>(access: &mut A, slot: Request<A::Id>) -> f32 {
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
        if min > max && !matches!(access.declaration(target(slot.node, slot.vertical, Kind::Max)), Some(Size::Fill)) {
            access.warn(slot, Warning::MinAboveMax);
        }
    }
    let axis = slot.axis();
    let flags = access.flags(slot.node);
    let max_slot = target(slot.node, slot.vertical, Kind::Max);
    let stretched = matches!(access.params(slot.node).size_rule.component(axis).base, SizeBase::Maximum)
        && matches!(access.declaration(max_slot), Some(Size::Fill)) && access.stack_parent(max_slot).is_none();
    let size = if stretched {
        // The parent's space is the size; the minimum still floors it.
        let space = match max { Some(space) => space, None => initial };
        clamp::<A::Float>(space, min, None)
    } else {
        clamp::<A::Float>(initial, min, max)
    };
    if flags.0 & NodeFlags::flex_child(axis) != 0
        && size <= padding_for::<A::Float>(access.params(slot.node), axis)
        && matches!(*access.params(slot.node).size.component(axis), Size::FitContent)
        && !access.params(slot.node).children_layout.wraps()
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
        slot.kind is Flow ==> match old(access).finish_layout(slot.node).children_layout {
            ChildrenLayout::Sequence { axis, lines: Some(crate::declarations::Lines { gap: line_spacing, .. }), .. } => {
                &&& flow::cross_writes_from(old(access), final(access), slot, axis, None)
                &&& flow::cross_extent_and_words(old(access), final(access), slot, line_spacing, value)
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
        slot.kind is Flow && (old(access).topology().flow_mode)(slot.node) is Other ==> value == 0.0f32,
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
pub(crate) fn compute_size<A: FlowAccess>(access: &mut A, slot: Request<A::Id>) -> f32 {
    match slot.kind {
        Kind::Final => final_size(access, slot),
        Kind::EvenShare => measure_share(access, slot),
        Kind::Flow => measure_flow(access, slot),
        _ => match access.declaration(slot) {
            None => A::Float::from_word(cycle_rules::provisional_bits(matches!(slot.kind, Kind::Max))),
            Some(Size::Pixels(pixels)) => pixels,
            Some(Size::AspectRatio(ratio)) => {
                let opposite = target(slot.node, !slot.vertical, Kind::Final);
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
            Some(Size::Frac(fraction)) => A::Float::multiply(parent_size(access, slot, false), fraction),
            Some(Size::FitContent | Size::MinContent | Size::Automatic) => fit_content(access, slot),
            Some(Size::Fill) => {
                if let Some(parent) = access.stack_parent(slot) {
                    let share = target(parent, slot.vertical, Kind::EvenShare);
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
                    A::Float::multiply(value, access.params(slot.node).fill_weight)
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
    fn finite(value: f32) -> bool;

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
    fn publish(&mut self, slot: Request<Self::Id>, value: f32) -> StoredSize<Self::Id>;

    #[cfg_attr(verus_keep_ghost, verus_spec(
        requires slot.kind is Final, is_ready(old(self), slot),
        ensures final(self).topology() == old(self).topology(), final(self).ready() == old(self).ready(),
            final(self).finish_values(slot.node)[key(slot).1 as int] == old(self).finish_values(slot.node)[key(slot).1 as int],
            cycle_rules::read_state(final(self).finish_flags(slot.node).0, key(slot).1 as u32)
                == cycle_rules::read_state(old(self).finish_flags(slot.node).0, key(slot).1 as u32),
            final(self).finish_effects() == old(self).finish_effects().push(FinishEffect::AssignWidthGrid(slot, width, spacing, backfill)),
        no_unwind
    ))]
    fn assign_width_grid(&mut self, slot: Request<Self::Id>, width: f32, spacing: f32, backfill: bool);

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
    pub(crate) value: f32,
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
pub(crate) fn store_size<I: Copy>(record: &mut crate::node_data::NodeLayoutData, slot: Request<I>, value: f32) -> StoredSize<I> {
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
        slot.kind is Flow && (old(access).topology().flow_mode)(slot.node) is Other ==> stored.value == 0.0f32,
        declared_scalar(old(access), slot).is_some() ==> {
            &&& stored.value == declared_scalar(old(access), slot).unwrap()
            &&& final(access).finish_effects() == old(access).finish_effects().push(FinishEffect::Publish(slot, stored.value))
            &&& final(access).wrap_effects() == old(access).wrap_effects()
            &&& final(access).measurement_requests() == old(access).measurement_requests()
        },
        slot.kind is EvenShare ==> stored.value == flow::even_share_value(old(access), slot),
        slot.kind is Flow ==> match old(access).finish_layout(slot.node).children_layout {
            ChildrenLayout::Sequence { axis, lines: Some(crate::declarations::Lines { gap: line_spacing, .. }), .. } => {
                &&& flow::cross_writes_from(old(access), final(access), slot, axis, None)
                &&& flow::cross_extent_and_words(old(access), final(access), slot, line_spacing, stored.value)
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
        if let ChildrenLayout::Grid {
            columns: MainAxisCellSize::Width(width) | MainAxisCellSize::FitWidth(width), spacing_x, spacing_y, main_axis, backfill, ..
        } = access.params(slot.node).children_layout {
            if grid_state::writes_width_grid(true, main_axis.index() == slot.vertical as usize) {
                let spacing = if slot.vertical { spacing_y } else { spacing_x };
                access.assign_width_grid(slot, width, spacing, backfill);
            }
        }
        if crate::grid_content::sized_axis_of::<A::Float>(access.params(slot.node), slot.vertical) {
            access.resolve_content_tracks(slot);
        }
    }
    stored
}

#[cfg(verus_keep_ghost)]
verus! {

/// Own-content inputs shared by independent numeric and full sizing runs.
/// Only active measurement constraints and requests need to agree.
pub(crate) open spec fn same_parent_inputs<A: FinishModel>(numeric: &A, full: &A, slot: Request<A::Id>) -> bool {
    let parent = (numeric.topology().parent)(slot.node);
    &&& parent == (full.topology().parent)(slot.node)
    &&& numeric.finish_layout(slot.node) == full.finish_layout(slot.node)
    &&& match parent {
        None => viewport_extent(numeric, slot.axis()) == viewport_extent(full, slot.axis()),
        Some(parent) => {
            let child_free = numeric.finish_layout(slot.node).free_placement;
            let params = numeric.finish_layout(parent);
            let context = ParentContext { child: &numeric.finish_layout(slot.node), layout: params.children_layout };
            let parent_final = target(parent, slot.vertical, Kind::Final);
            &&& params.children_layout == full.finish_layout(parent).children_layout
            &&& if wrap_cross(context, slot) {
                let flow = target(parent, slot.vertical, Kind::Flow);
                &&& producer_phase(numeric, flow) == producer_phase(full, flow)
                &&& producer_phase(numeric, flow) == cycle_rules::SOLVED ==>
                    numeric.wrap_words()[slot.node].1 == full.wrap_words()[slot.node].1
            } else {
                &&& params.padding == full.finish_layout(parent).padding
                &&& numeric.finish_values(parent)[key(parent_final).1 as int]
                    == full.finish_values(parent)[key(parent_final).1 as int]
                &&& !child_free ==> match params.children_layout {
                    ChildrenLayout::Sequence { axis, lines: None, .. } if axis.index() == slot.axis().index() =>
                        numeric.finish_child_count(parent) == full.finish_child_count(parent),
                    ChildrenLayout::Grid { .. } => grid_track_word(numeric, parent_final) == grid_track_word(full, parent_final)
                        && numeric.finish_grid_column(slot.node) == full.finish_grid_column(slot.node)
                        && numeric.finish_grid_row(slot.node) == full.finish_grid_row(slot.node)
                        && params.grid_rows == full.finish_layout(parent).grid_rows
                        && params.implicit_tracks == full.finish_layout(parent).implicit_tracks
                        && (forall|start: u32, span: u16| #[trigger] numeric.finish_track_span(parent, slot.vertical, start, span)
                            == full.finish_track_span(parent, slot.vertical, start, span))
                        && subgrid_tracks(numeric, parent) == subgrid_tracks(full, parent),
                    _ => true,
                }
            }
        },
    }
}

pub(crate) open spec fn same_shared_fill_inputs<A: FinishModel>(
    numeric: &A, full: &A, slot: Request<A::Id>, parent: A::Id,
) -> bool {
    let wrap = numeric.finish_flags(parent).0 & NodeFlags::WRAP_CONTAINER != 0;
    let share = target(parent, slot.vertical, Kind::EvenShare);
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
            let opposite = target(slot.node, !slot.vertical, Kind::Final);
            numeric.finish_values(slot.node)[key(opposite).1 as int] == full.finish_values(slot.node)[key(opposite).1 as int]
        },
        Some(Size::Frac(_)) => same_parent_inputs(numeric, full, slot),
        Some(Size::Fill) => {
            let shared_parent = (numeric.topology().stack_parent)(slot);
            &&& shared_parent == (full.topology().stack_parent)(slot)
            &&& match shared_parent {
                Some(parent) => {
                    &&& numeric.finish_layout(slot.node).fill_weight == full.finish_layout(slot.node).fill_weight
                    &&& same_shared_fill_inputs(numeric, full, slot, parent)
                },
                None => same_parent_inputs(numeric, full, slot),
            }
        },
        _ => false,
    }
}

proof fn matching_parent_extent<A: FinishModel>(numeric: &A, full: &A, slot: Request<A::Id>, fill: bool)
    requires same_parent_inputs(numeric, full, slot),
    ensures parent_extent(numeric, slot, fill) == parent_extent(full, slot, fill),
{}

proof fn matching_scalar_value<A: FinishModel>(numeric: &A, full: &A, slot: Request<A::Id>)
    requires same_scalar_inputs(numeric, full, slot),
    ensures declared_scalar(numeric, slot).is_some(), declared_scalar(numeric, slot) == declared_scalar(full, slot),
{
    match scalar_declaration(numeric, slot) {
        Some(Size::Frac(_)) => matching_parent_extent(numeric, full, slot, false),
        Some(Size::Fill) if (numeric.topology().stack_parent)(slot).is_none() => matching_parent_extent(numeric, full, slot, true),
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
    numeric: &mut A, full: &mut A, slot: Request<A::Id>, axis: Axis, line_spacing: f32,
) -> (stored: (StoredSize<A::Id>, StoredSize<A::Id>))
    requires slot.kind is Flow, ready_inputs(old(numeric), slot), ready_inputs(old(full), slot),
        old(numeric).finish_layout(slot.node).children_layout == old(full).finish_layout(slot.node).children_layout,
        match old(full).finish_layout(slot.node).children_layout {
            ChildrenLayout::Sequence { axis: main, lines: Some(crate::declarations::Lines { gap: spacing, .. }), .. } => main == axis && spacing == line_spacing,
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
        flow::matching_wrap_flow(old(numeric), old(full), numeric, full, slot, axis, line_spacing,
            incremental.value, reference.value);
    }
    (incremental, reference)
}

pub(crate) open spec fn same_intrinsic_leaf_inputs<A: FinishModel + IntrinsicOracle<A::Id>>(
    numeric: &A, full: &A, slot: Request<A::Id>,
) -> bool {
    let params = numeric.finish_layout(slot.node);
    let opposite = target(slot.node, !slot.vertical, Kind::Final);
    let requests = measurement_requests_for(numeric, slot);
    &&& params == full.finish_layout(slot.node)
    &&& (params.text_wraps_on(slot.axis()) || params.content_measure.reads_other_axis(slot.axis()))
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
    if !(numeric.finish_layout(slot.node).content_measure is None) {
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
    match access.finish_layout(slot.node).children_layout {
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
    &&& (stack_intrinsic(numeric, slot) || largest_intrinsic(numeric, slot) || reads_intrinsic_grid_scan(numeric, slot))
        ==> stack_rows(numeric, slot) == stack_rows(full, slot)
    &&& reads_intrinsic_grid_scan(numeric, slot) ==> grid_track_word(numeric, slot) == grid_track_word(full, slot)
    &&& reads_intrinsic_grid_scan(numeric, slot) ==> grid_track_word(numeric, target(slot.node, !slot.vertical, Kind::Final))
        == grid_track_word(full, target(slot.node, !slot.vertical, Kind::Final))
    &&& flow_intrinsic(numeric, slot) ==> intrinsic_flow_word(numeric, slot) == intrinsic_flow_word(full, slot)
    &&& forall|cell: f32| #[trigger] numeric.finish_content_extent(slot.node, slot.vertical, cell)
        == full.finish_content_extent(slot.node, slot.vertical, cell)
}

pub(crate) open spec fn intrinsic_warnings<A: FinishModel>(access: &A, slot: Request<A::Id>) -> Seq<FinishEffect<A::Id>> {
    if stack_intrinsic(access, slot) { stack_intrinsic_warnings(access, slot) } else { Seq::empty() }
}

pub(crate) open spec fn intrinsic_datum<A: FinishModel + IntrinsicOracle<A::Id>>(
    access: &A, slot: Request<A::Id>,
) -> Option<Seq<u32>> {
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

/// The data `slot`'s finisher may read besides input values.
pub(crate) open spec fn same_data<A: FinishModel>(a: &A, b: &A, slot: Request<A::Id>) -> bool {
    &&& a.topology() == b.topology()
    &&& a.finish_layout(slot.node) == b.finish_layout(slot.node)
    &&& same_flag_data(a.finish_flags(slot.node), b.finish_flags(slot.node))
    &&& a.finish_window() == b.finish_window()
    &&& forall|p: A::Id| (a.topology().parent)(slot.node) == Some(p) ==> {
        &&& #[trigger] a.finish_layout(p) == b.finish_layout(p)
        &&& same_flag_data(a.finish_flags(p), b.finish_flags(p))
        &&& a.finish_child_count(p) == b.finish_child_count(p)
    }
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
    &&& forall|cell: f32| #[trigger] a.finish_content_extent(slot.node, slot.vertical, cell) == b.finish_content_extent(slot.node, slot.vertical, cell)
    &&& forall|p: A::Id| (a.topology().parent)(slot.node) == Some(p) ==> {
        &&& #[trigger] grid_track_word(a, target(p, slot.vertical, Kind::Final)) == grid_track_word(b, target(p, slot.vertical, Kind::Final))
        &&& subgrid_tracks(a, p) == subgrid_tracks(b, p)
        &&& forall|start: u32, span: u16| #[trigger] a.finish_track_span(p, slot.vertical, start, span)
            == b.finish_track_span(p, slot.vertical, start, span)
        &&& producer_phase(a, target(p, slot.vertical, Kind::Flow)) == producer_phase(b, target(p, slot.vertical, Kind::Flow))
        &&& producer_phase(a, target(p, slot.vertical, Kind::EvenShare)) == producer_phase(b, target(p, slot.vertical, Kind::EvenShare))
    }
}

/// The host's links between the dispatcher's topology and the parameters:
/// a Fill's stack parent is its parent, and a slot reads its parent's Flow
/// exactly when it is a Wrap item's cross axis.
pub(crate) open spec fn parent_links<A: FinishModel>(a: &A, slot: Request<A::Id>) -> bool {
    &&& forall|p: A::Id| (a.topology().stack_parent)(slot) == Some(p) ==> #[trigger] (a.topology().parent)(slot.node) == Some(p)
    &&& forall|p: A::Id| #[trigger] (a.topology().parent)(slot.node) == Some(p) ==>
        (a.topology().parent_flow)(slot, p) == wrap_cross(
            ParentContext { child: &a.finish_layout(slot.node), layout: a.finish_layout(p).children_layout }, slot)
}

/// The host's standing premise: the dispatcher's form of each declaration
/// is the form of the declaration the node's parameters resolve to.
pub(crate) open spec fn forms_match<A: FinishModel>(a: &A, node: A::Id, vertical: bool) -> bool {
    forall|kind: Kind| (kind is Regular || kind is Min || kind is Max) ==>
        #[trigger] (a.topology().form)(target(node, vertical, kind))
            == form(scalar_declaration(a, target(node, vertical, kind)))
}

/// A scalar declaration (Pixels, AspectRatio, Frac, Fill) is local.
pub(crate) proof fn scalar_locality<A: FinishModel>(a: &A, b: &A, slot: Request<A::Id>)
    requires
        slot.kind is Regular || slot.kind is Min || slot.kind is Max,
        same_data(a, b, slot), same_state(a, b, slot), same_input_values(a, b, slot), parent_links(a, slot),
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
            let opposite = target(slot.node, !slot.vertical, Kind::Final);
            assert(inputs == seq![opposite]);
            assert(inputs.contains(opposite)) by { assert(inputs[0] == opposite); }
        },
        Some(Size::Frac(_)) => {
            parent_locality(a, b, slot, false);
        },
        Some(Size::Fill) => {
            match (t.stack_parent)(slot) {
                Some(p) => {
                    let share = target(p, slot.vertical, Kind::EvenShare);
                    assert(inputs == seq![share]);
                    assert(inputs.contains(share)) by { assert(inputs[0] == share); }
                    assert((t.parent)(slot.node) == Some(p));
                    assert(a.finish_layout(p) == b.finish_layout(p));
                    assert(grid_track_word(a, target(p, slot.vertical, Kind::Final)) == grid_track_word(b, target(p, slot.vertical, Kind::Final)));
                    assert(shared_fill_extent(a, slot, p) == shared_fill_extent(b, slot, p));
                },
                None => parent_locality(a, b, slot, true),
            }
        },
        _ => {},
    }
}

/// A Frac or parentless Fill reads its parent's Final through its inputs,
/// or a Wrap line's cross extent, or a grid's track words.
proof fn parent_locality<A: FinishModel>(a: &A, b: &A, slot: Request<A::Id>, fill: bool)
    requires
        same_data(a, b, slot), same_state(a, b, slot), same_input_values(a, b, slot), parent_links(a, slot),
        sizing_requests::inputs(a.topology(), slot) == sizing_requests::parent_inputs(a.topology(), slot),
    ensures parent_extent(a, slot, fill) == parent_extent(b, slot, fill),
{
    let t = a.topology();
    match (t.parent)(slot.node) {
        None => {},
        Some(p) => {
            let same = target(p, slot.vertical, Kind::Final);
            let inputs = sizing_requests::inputs(t, slot);
            assert(a.finish_layout(p) == b.finish_layout(p));
            assert(grid_track_word(a, same) == grid_track_word(b, same));
            if !(t.parent_flow)(slot, p) {
                assert(inputs.contains(same)) by { assert(inputs[0] == same); }
                assert(parent_inner(a, slot, p) == parent_inner(b, slot, p));
            }
            assert(declared_gaps(a, p, slot.axis()) == declared_gaps(b, p, slot.axis()));
        },
    }
}

/// Final is local: it reads its own Regular, Min and Max, which are inputs.
pub(crate) proof fn final_locality<A: FinishModel>(a: &A, b: &A, slot: Request<A::Id>)
    requires
        slot.kind is Final, regular_present(a, slot),
        same_data(a, b, slot), same_input_values(a, b, slot),
        forms_match(a, slot.node, slot.vertical),
        // The cell its parent assigned it: where an automatic minimum applies.
        a.finish_grid_column(slot.node) == b.finish_grid_column(slot.node),
        a.finish_grid_row(slot.node) == b.finish_grid_row(slot.node),
    ensures final_extent(a, slot) == final_extent(b, slot),
{
    let t = a.topology();
    let inputs = sizing_requests::inputs(t, slot);
    let regular = target(slot.node, slot.vertical, Kind::Regular);
    is_final_input(a, slot, Kind::Regular);
    assert(direct_regular(a, slot) == direct_regular(b, slot));
    assert(automatic_floor_at(a, slot) == automatic_floor_at(b, slot));
    assert(automatic_cap_at(a, slot) == automatic_cap_at(b, slot));
    assert forall|kind: Kind| kind is Min || kind is Max implies
        #[trigger] bound_word(a, slot, kind) == bound_word(b, slot, kind) by {
        let bound = target(slot.node, slot.vertical, kind);
        assert(scalar_declaration(a, bound) == sizing_requests::resolved_size(a.finish_layout(slot.node), slot.vertical, kind));
        if bound_word(a, slot, kind).is_some() {
            assert((t.form)(bound) == form(scalar_declaration(a, bound)));
            is_final_input(a, slot, kind);
        }
    }
    assert(bound_word(a, slot, Kind::Min) == bound_word(b, slot, Kind::Min));
    assert(bound_word(a, slot, Kind::Max) == bound_word(b, slot, Kind::Max));
}


/// A request of row `i` is among the first `n` rows' requests.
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
        same_data(a, b, slot), a.finish_child_count(slot.node) == b.finish_child_count(slot.node),
        same_input_values(a, b, slot),
        forall|j: int| 0 <= j < (a.topology().children)(slot.node).len()
            && (#[trigger] (a.topology().children)(slot.node)[j]).in_flow ==> {
            let c = (a.topology().children)(slot.node)[j].node;
            &&& a.finish_layout(c) == b.finish_layout(c)
            &&& same_flag_data(a.finish_flags(c), b.finish_flags(c))
            &&& forms_match(a, c, slot.vertical)
        },
    ensures flow::even_share_value(a, slot) == flow::even_share_value(b, slot),
{
    if !a.finish_layout(slot.node).children_layout.wraps() {
        let t = a.topology();
        let v = slot.vertical;
        let inputs = sizing_requests::inputs(t, slot);
        let wrows = sizing_requests::wrap_rows(t, slot.node, v);
        let p = crate::wrap_schedule::kernel::Producer::Share;
        let reqs = crate::wrap_schedule::child_requests(wrows, p, wrows.len());
        let project = |request: crate::wrap_schedule::kernel::Request<A::Id>| sizing_requests::wrap_slot(slot.node, v, request);
        assert(inputs == seq![sizing_requests::wrap_slot(slot.node, v, crate::wrap_schedule::own(p))] + reqs.map_values(project));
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
            assert(forms_match(a, c, v));
            let x = flow::child_inputs(a, c);
            let y = flow::child_inputs(b, c);
            assert(x.layout == y.layout);
            assert forall|kind: Kind| #[trigger] super::sizing_child::fill_reads(x, v, kind)
                implies super::sizing_child::input_word(x, v, kind) == super::sizing_child::input_word(y, v, kind) by {
                let wanted = target(c, v, kind);
                let row = wrows[j];
                assert(row.id == c && row.in_flow);
                let r: crate::wrap_schedule::kernel::Request<A::Id> = if row.has_fill {
                    crate::wrap_schedule::kernel::Request::MainDeclaration(c,
                        if kind is Regular { 0usize } else if kind is Min { 1usize } else { 2usize })
                } else {
                    crate::wrap_schedule::kernel::Request::MainFinal(c)
                };
                let resolved = |k: Kind| sizing_requests::resolved_size(x.layout, v, k);
                assert forall|k: Kind| (k is Regular || k is Min || k is Max) implies
                    #[trigger] (t.form)(target(c, v, k)) == form(resolved(k)) by {
                    assert(scalar_declaration(a, target(c, v, k)) == resolved(k));
                }
                if row.has_fill {
                    assert(sizing_requests::wrap_has_fill(t, c, v));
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
                    assert(!sizing_requests::wrap_has_fill(t, c, v));
                    assert(kind is Final);
                    assert(crate::wrap_schedule::row_requests(row, p) == seq![r]);
                    assert(crate::wrap_schedule::row_requests(row, p)[0] == r);
                }
                assert(crate::wrap_schedule::row_requests(row, p).contains(r));
                row_listed(wrows, p, wrows.len(), j, r);
                let m = choose|m: int| 0 <= m < reqs.len() && reqs[m] == r;
                assert(sizing_requests::wrap_slot(slot.node, v, r) == wanted);
                assert(inputs[1 + m] == wanted);
                assert(inputs.contains(wanted));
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
        sizing_requests::declaration_prefix(t, target((t.children)(slot.node)[j].node, slot.vertical, slot.kind), true, 3).contains(r),
    ensures sizing_requests::child_prefix(t, slot, n).contains(r),
    decreases n,
{
    let before = sizing_requests::child_prefix(t, slot, (n - 1) as nat);
    let child = (t.children)(slot.node)[n - 1];
    let last = if child.in_flow {
        sizing_requests::declaration_prefix(t, target(child.node, slot.vertical, slot.kind), true, 3)
    } else { Seq::empty() };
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

/// The value an intrinsic slot's producer gives, in the order
/// `compute_size` dispatches.
pub(crate) open spec fn intrinsic_value<A: FinishModel + IntrinsicOracle<A::Id>>(a: &A, slot: Request<A::Id>) -> f32 {
    if flow_intrinsic(a, slot) { flow_intrinsic_value(a, slot) }
    else if grid_intrinsic(a, slot) { grid_intrinsic_value(a, slot) }
    else if free_intrinsic(a, slot) { free_intrinsic_value(a, slot) }
    else if stack_intrinsic(a, slot) { stack_intrinsic_value(a, slot) }
    else { largest_intrinsic_value(a, slot) }
}

/// The host's link for intrinsic slots: it takes its own Flow exactly when
/// its layout measures through Flow, and lists its opposite Final when its
/// text or content measure reads that axis.
pub(crate) open spec fn intrinsic_links<A: FinishModel>(a: &A, slot: Request<A::Id>) -> bool {
    &&& (a.topology().intrinsic_flow)(slot) == intrinsic::intrinsic_uses_flow(slot, a.finish_layout(slot.node).children_layout)
    &&& a.finish_layout(slot.node).intrinsic_reads_other_axis(slot.axis()) ==> (a.topology().intrinsic_other)(slot)
}

/// Each in-flow child's parameters and flag bits agree, and its forms match.
pub(crate) open spec fn same_children<A: FinishModel>(a: &A, b: &A, node: A::Id, vertical: bool) -> bool {
    forall|j: int| 0 <= j < (a.topology().children)(node).len()
        && (#[trigger] (a.topology().children)(node)[j]).in_flow ==> {
        let c = (a.topology().children)(node)[j].node;
        &&& a.finish_layout(c) == b.finish_layout(c)
        &&& same_flag_data(a.finish_flags(c), b.finish_flags(c))
        &&& forms_match(a, c, vertical)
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
    let base = if flowing { seq![target(slot.node, v, Kind::Flow)] } else { prefix };
    assert(target(slot.node, slot.vertical, slot.kind) == slot);
    assert(inputs == sizing_requests::intrinsic_inputs(t, slot));
    assert(inputs == if (t.intrinsic_other)(slot) { base.push(target(slot.node, !v, Kind::Final)) } else { base });
    if a.finish_layout(slot.node).intrinsic_reads_other_axis(slot.axis()) {
        let opposite = target(slot.node, !v, Kind::Final);
        assert(inputs[inputs.len() - 1] == opposite);
        assert(inputs.contains(opposite));
    }
    intrinsic::own_extent_local(a, b, slot);
    assert(flow_intrinsic(a, slot) == flow_intrinsic(b, slot));
    if flowing {
        let flow = target(slot.node, v, Kind::Flow);
        assert(inputs[0] == flow);
        assert(inputs.contains(flow));
        assert(intrinsic::intrinsic_flow_word(a, slot) == intrinsic::intrinsic_flow_word(b, slot));
    } else {
        assert forall|j: int| 0 <= j < children.len() && (#[trigger] children[j]).in_flow implies
            intrinsic::child_row_data(a, b, children[j].node, v) by {
            let c = children[j].node;
            assert(forms_match(a, c, v));
            assert forall|kind: Kind| (kind is Regular || kind is Min || kind is Max)
                && #[trigger] intrinsic::child_declaration(a, target(c, v, kind)) is Some
                && !intrinsic::child_declaration(a, target(c, v, kind)).unwrap().is_flex()
                implies a.finish_values(c)[key(target(c, v, kind)).1 as int] == b.finish_values(c)[key(target(c, v, kind)).1 as int] by {
                let want = target(c, v, kind);
                assert(scalar_declaration(a, want) == intrinsic::child_declaration(a, want));
                assert((t.form)(want) == form(scalar_declaration(a, want)));
                let s2 = target(c, v, slot.kind);
                assert(target(s2.node, s2.vertical, kind) == want);
                intrinsic_declaration_listed(t, s2, kind);
                child_listed(t, slot, children.len(), j, want);
                let k = choose|k: int| 0 <= k < prefix.len() && prefix[k] == want;
                assert(inputs[k] == want);
                assert(inputs.contains(want));
            }
        }
        assert(intrinsic::min_content_slot(a, slot) == intrinsic::min_content_slot(b, slot));
        intrinsic::stack_rows_local(a, b, slot);
        assert(declared_gaps(a, slot.node, slot.axis()) == declared_gaps(b, slot.node, slot.axis()));
        assert(grid_track_word(a, slot) == grid_track_word(b, slot));
        assert(grid_intrinsic_value(a, slot) == grid_intrinsic_value(b, slot));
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
pub(crate) open spec fn local_value<A: FlowAccess>(a: &A, slot: Request<A::Id>) -> f32 {
    if slot.kind is Final { final_extent(a, slot) }
    else if slot.kind is Flow { 0.0f32 }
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
    assert(b.finish_layout(slot.node) == a.finish_layout(slot.node));
    if slot.kind is Final {
        final_locality(a, b, slot);
    } else if slot.kind is Flow {
    } else if slot.kind is EvenShare {
        share_locality(a, b, slot);
    } else {
        assert(scalar_declaration(a, slot) == scalar_declaration(b, slot));
        assert(target(slot.node, slot.vertical, slot.kind) == slot);
        assert((t.form)(slot) == form(scalar_declaration(a, slot)));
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
        }
    }
}

/// A Wrap's flow is local: it reads its own Share's phase and each in-flow
/// child's parameters, flag bits, line-start mark and declared cross words,
/// which are listed inputs. Two runs from agreeing states write the same
/// line words and reach the same extent.
pub(crate) proof fn wrap_flow_locality<A: flow::FlowShareModel>(a0: &A, a1: &A, b0: &A, b1: &A, slot: Request<A::Id>,
    axis: Axis, spacing: f32, ea: f32, eb: f32)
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
            &&& forms_match(a0, c, !(axis is Y))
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
    let project = |request: crate::wrap_schedule::kernel::Request<A::Id>| sizing_requests::wrap_slot(slot.node, main, request);
    assert(inputs == seq![sizing_requests::wrap_slot(slot.node, main, crate::wrap_schedule::own(p))] + reqs.map_values(project));
    let rows = (t.children)(slot.node);
    assert forall|j: int| 0 <= j < flow::cache_rows(a0, slot).len() && (#[trigger] flow::cache_rows(a0, slot)[j]).in_flow
        implies flow::child_cross_data(a0, b0, flow::cache_rows(a0, slot)[j].node, cross) by {
        let c = rows[j].node;
        assert(forms_match(a0, c, !main));
        let x = flow::child_inputs(a0, c);
        let y = flow::child_inputs(b0, c);
        assert forall|kind: Kind| #[trigger] super::sizing_child::growth_reads(x, cross, true, kind)
            implies super::sizing_child::input_word(x, cross, kind) == super::sizing_child::input_word(y, cross, kind) by {
            let want = target(c, !main, kind);
            let row = wrows[j];
            assert(row.id == c && row.in_flow);
            let idx: usize = if kind is Regular { 0 } else if kind is Min { 1 } else { 2 };
            let r = crate::wrap_schedule::kernel::Request::CrossDeclaration(c, idx);
            assert(scalar_declaration(a0, want) == sizing_requests::resolved_size(x.layout, !main, kind));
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
            assert(sizing_requests::wrap_slot(slot.node, main, r) == want);
            assert(inputs[1 + m] == want);
            assert(inputs.contains(want));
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
            &&& a.finish_layout(c) == b.finish_layout(c)
            &&& same_flag_data(a.finish_flags(c), b.finish_flags(c))
            &&& forms_match(a, c, slot.vertical)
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
    let project = |request: crate::wrap_schedule::kernel::Request<A::Id>| sizing_requests::wrap_slot(slot.node, v, request);
    assert(inputs == seq![sizing_requests::wrap_slot(slot.node, v, crate::wrap_schedule::own(p))] + reqs.map_values(project));
    let rows = (t.children)(slot.node);
    assert(slot.axis().index() == 1 <==> v);
    assert forall|j: int| 0 <= j < rows.len() && (#[trigger] rows[j]).in_flow implies
        flow::child_fill_data(a, b, rows[j].node, v) by {
        let c = rows[j].node;
        assert(forms_match(a, c, v));
        let x = flow::child_inputs(a, c);
        let y = flow::child_inputs(b, c);
        assert forall|kind: Kind| #[trigger] super::sizing_child::fill_reads(x, v, kind)
            implies super::sizing_child::input_word(x, v, kind) == super::sizing_child::input_word(y, v, kind) by {
            let wanted = target(c, v, kind);
            let row = wrows[j];
            assert(row.id == c && row.in_flow);
            let r: crate::wrap_schedule::kernel::Request<A::Id> = if row.has_fill {
                crate::wrap_schedule::kernel::Request::MainDeclaration(c,
                    if kind is Regular { 0usize } else if kind is Min { 1usize } else { 2usize })
            } else {
                crate::wrap_schedule::kernel::Request::MainFinal(c)
            };
            let resolved = |k: Kind| sizing_requests::resolved_size(x.layout, v, k);
            assert forall|k: Kind| (k is Regular || k is Min || k is Max) implies
                #[trigger] (t.form)(target(c, v, k)) == form(resolved(k)) by {
                assert(scalar_declaration(a, target(c, v, k)) == resolved(k));
            }
            if row.has_fill {
                assert(sizing_requests::wrap_has_fill(t, c, v));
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
                assert(!sizing_requests::wrap_has_fill(t, c, v));
                assert(kind is Final);
                assert(crate::wrap_schedule::row_requests(row, p) == seq![r]);
                assert(crate::wrap_schedule::row_requests(row, p)[0] == r);
            }
            assert(crate::wrap_schedule::row_requests(row, p).contains(r));
            row_listed(wrows, p, wrows.len(), j, r);
            let m = choose|m: int| 0 <= m < reqs.len() && reqs[m] == r;
            assert(sizing_requests::wrap_slot(slot.node, v, r) == wanted);
            assert(inputs[1 + m] == wanted);
            assert(inputs.contains(wanted));
        }
    }
}

/// A Wrap's share is local in what it writes: two runs that agree on its
/// own Final, parameters and flag bits, and on each in-flow child's
/// parameters, flag bits and listed fill words, write the same lines.
pub(crate) proof fn wrap_share_locality<A: flow::FlowShareModel>(a: &A, b: &A, slot: Request<A::Id>, spacing: f32,
    wa: Seq<flow::LineWrite<A::Id>>, wb: Seq<flow::LineWrite<A::Id>>)
    requires
        slot.kind is EvenShare,
        same_data(a, b, slot), same_input_values(a, b, slot),
        forall|j: int| 0 <= j < (a.topology().children)(slot.node).len()
            && (#[trigger] (a.topology().children)(slot.node)[j]).in_flow ==> {
            let c = (a.topology().children)(slot.node)[j].node;
            &&& a.finish_layout(c) == b.finish_layout(c)
            &&& same_flag_data(a.finish_flags(c), b.finish_flags(c))
            &&& forms_match(a, c, slot.vertical)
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
    let project = |request: crate::wrap_schedule::kernel::Request<A::Id>| sizing_requests::wrap_slot(slot.node, slot.vertical, request);
    assert(inputs == seq![sizing_requests::wrap_slot(slot.node, slot.vertical, crate::wrap_schedule::own(p))] + reqs.map_values(project));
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
    if a.finish_layout(slot.node).children_layout.balanced() && first.is_some() {
        flow::share_extents_agree(flow::suffix_scan_rows(a, slot, slot.axis(), first, false), flow::suffix_scan_rows(b, slot, slot.axis(), first, false));
    }
    assert(flow::break_limit(b, slot, slot.axis(), first, own_inner, spacing) == limit);
    flow::share_traces_agree(a, b, slot, slot.axis(), own_inner, limit, spacing, first, wa, wb);
}
} // verus!
