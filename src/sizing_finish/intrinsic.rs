//! Intrinsic child geometry and the text and custom measurement inputs.
#![allow(unexpected_cfgs)]

#[allow(unused_imports)]
use crate::units::{Factor, Lu};
use super::*;
use crate::declarations::{ContentMeasure, TextContent, X, Xy, Y};
use crate::length::{Fl, fl};
#[cfg(verus_keep_ghost)]
use crate::length::fl_spec;

#[cfg(verus_keep_ghost)]
use crate::{measurement_contract::{Axis as MeasureAxis, Request as MeasureRequest}, prepare_leaf::on_axis};

#[cfg(verus_keep_ghost)]
verus! {
pub(crate) trait IntrinsicOracle<I> {
    spec fn measurement(&self) -> spec_fn(I, MeasureRequest) -> Lu;
    /// Requests at the measurement boundary, including hits in the host's cache.
    spec fn measurement_requests(&self) -> Seq<(I, MeasureRequest)>;
}

pub(crate) open spec fn known_limit<F: FrameFloat>(params: LayoutParams, axis: Axis) -> Option<Lu> {
    match on_axis(params.rules.max, axis) {
        Some(Size::Pixels(value)) => Some(content_extent::<F>(params, axis, (value))),
        _ => None,
    }
}

pub(crate) open spec fn measure_axis(axis: Axis) -> MeasureAxis {
    if axis is X { MeasureAxis::X } else { MeasureAxis::Y }
}

pub(crate) open spec fn measure_word<F: FrameFloat>(number: Option<Lu>) -> Option<u64> {
    match number { Some(value) => Some(F::word(value)), None => None }
}

pub(crate) open spec fn content_request<F: FrameFloat>(axis: Axis, known: Xy<Option<Lu>>, max: Xy<Option<Lu>>) -> MeasureRequest {
    MeasureRequest::Content {
        axis: measure_axis(axis),
        known_dimensions: [measure_word::<F>(known.x), measure_word::<F>(known.y)],
        max_size: [measure_word::<F>(max.x), measure_word::<F>(max.y)],
    }
}

pub(crate) open spec fn opposite_content<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>) -> Lu {
    let opposite = sizing_requests::constraint_source(access.topology(), slot);
    content_extent::<A::Float>(access.finish_layout(slot.node), opposite.axis(), access.finish_values(slot.node)[key(opposite).1 as int])
}

pub(crate) open spec fn canonical_request<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>) -> MeasureRequest {
    let params = access.finish_layout(slot.node);
    let known = if params.measure.custom.reads_other_axis(slot.axis()) {
        if slot.vertical { Xy { x: Some(opposite_content(access, slot)), y: None } }
        else { Xy { x: None, y: Some(opposite_content(access, slot)) } }
    } else { Xy { x: None, y: None } };
    content_request::<A::Float>(slot.axis(), known, Xy { x: known_limit::<A::Float>(params, X), y: known_limit::<A::Float>(params, Y) })
}

pub(crate) open spec fn measurement_inputs_stable<A: FinishModel + IntrinsicOracle<A::Id> + ?Sized>(before: &A, after: &A) -> bool {
    &&& before.measurement() == after.measurement()
    &&& forall |node: A::Id| #[trigger] after.finish_layout(node) == before.finish_layout(node)
    &&& forall |node: A::Id| #[trigger] after.finish_values(node) == before.finish_values(node)
}

/// A `MinContent` slot: its text is measured at its longest unbreakable run
/// and its children by their own min-content contributions.
pub(crate) open spec fn min_content_slot<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>) -> bool {
    child_declaration(access, slot) == Some(Size::MinContent) || child_declaration(access, slot) == Some(Size::Automatic)
}

pub(crate) open spec fn text_request<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>) -> Option<MeasureRequest> {
    let params = access.finish_layout(slot.node);
    if params.measure.text is None { None }
    else if params.text_wraps_on(slot.axis()) {
        Some(MeasureRequest::TextHeight { wrap_width: Some(A::Float::word((opposite_content(access, slot)))) })
    } else if slot.vertical {
        Some(MeasureRequest::TextHeight { wrap_width: None })
    } else if min_content_slot(access, slot) {
        Some(MeasureRequest::TextMinWidth)
    } else {
        Some(MeasureRequest::TextWidth)
    }
}

pub(crate) open spec fn measurement_requests_for<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>)
    -> Seq<(A::Id, MeasureRequest)>
{
    let text = match text_request(access, slot) { Some(req) => seq![(slot.node, req)], None => Seq::empty() };
    if access.finish_layout(slot.node).measure.custom is None { text }
    else { text.push((slot.node, canonical_request(access, slot))) }
}

pub(crate) open spec fn own_extent<A: FinishModel + IntrinsicOracle<A::Id> + ?Sized>(access: &A, slot: Request<A::Id>) -> Lu {
    let params = access.finish_layout(slot.node);
    let text = match text_request(access, slot) {
        Some(req) => (access.measurement())(slot.node, req), None => Lu::ZERO,
    };
    let with_image = match params.measure.image { Some(image) => A::Float::maximum(text, (on_axis(image, slot.axis()))), None => text };
    if params.measure.custom is None { with_image }
    else { A::Float::maximum(with_image, (access.measurement())(slot.node, canonical_request(access, slot))) }
}

pub(crate) open spec fn no_in_flow_children<A: FinishModel + ?Sized>(access: &A, node: A::Id) -> bool {
    let children = (access.topology().children)(node);
    forall |i: int| 0 <= i < children.len() ==> !(#[trigger] children[i]).in_flow
}

/// A Free item's intrinsic content has no child contribution when its
/// child list is empty or every child is disabled or freely placed.
pub(crate) open spec fn free_intrinsic<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>) -> bool {
    &&& is_intrinsic(access, slot)
    &&& access.finish_layout(slot.node).layout.arrangement is Free
    &&& no_in_flow_children(access, slot.node)
}

pub(crate) open spec fn free_intrinsic_value<A: FinishModel + IntrinsicOracle<A::Id> + ?Sized>(access: &A, slot: Request<A::Id>) -> Lu {
    inherent_outer::<A::Float>(access.finish_layout(slot.node), slot.axis(), Lu::ZERO, own_extent(access, slot), Lu::ZERO)
}

pub(crate) open spec fn child_declaration<A: FinishModel + ?Sized>(access: &A, child: Request<A::Id>) -> Option<Size> {
    let flags = access.finish_flags(child.node);
    sizing_requests::resolved_size(access.finish_layout(child.node), child.vertical, child.kind)
}

pub(crate) open spec fn pre_grow_bound<A: FinishModel + ?Sized>(access: &A, child: Request<A::Id>) -> Option<Lu> {
    match child_declaration(access, child) {
        Some(size) if !size.is_flex() => {
            let word = access.finish_values(child.node)[key(child).1 as int];
            let regular = target(child.node, child.vertical, Kind::Regular);
            // An automatic minimum is capped by a definite size that is
            // the child's declared one (CSS's specified size suggestion).
            let word = if child.kind is Min && size == Size::Automatic
                && (child_declaration(access, regular) matches Some(Size::Pixels(_)))
            {
                A::Float::minimum(word, access.finish_values(regular.node)[key(regular).1 as int])
            } else { word };
            // And by a definite maximum (css-flexbox §4.5).
            let max = target(child.node, child.vertical, Kind::Max);
            Some(if child.kind is Min && size == Size::Automatic && (child_declaration(access, max) matches Some(Size::Pixels(_))) {
                A::Float::minimum(word, access.finish_values(max.node)[key(max).1 as int])
            } else { word })
        }
        _ => None,
    }
}

/// The word and bounds read before assigning any remaining space to Fill.
pub(crate) open spec fn pre_grow_input<A: FinishModel + ?Sized>(access: &A, regular: Request<A::Id>) -> Lu {
    match child_declaration(access, regular) {
        Some(Size::Fill | Size::Frac(_)) => Lu::ZERO,
        _ => access.finish_values(regular.node)[key(regular).1 as int],
    }
}

/// What a transformed child contributes to its parent's content along the
/// parent's `vertical` (`GEOMETRY.md` §2.3): the footprint of its local
/// Final box; nothing when its own sizes read the parent, which would read
/// this content back.
pub(crate) open spec fn transformed_row<A: FinishModel + ?Sized>(access: &A, child: A::Id, vertical: bool) -> Lu {
    if sizing_requests::local_reads_parent(access.topology(), child) { Lu::ZERO } else {
        let params = access.finish_layout(child);
        let values = access.finish_values(child);
        <A::Float as crate::geometry::ShapeModel>::footprint_value(params.node.outline, params.node.transform.unwrap().linear,
            [values[key(target(child, false, Kind::Final)).1 as int], values[key(target(child, true, Kind::Final)).1 as int]],
            vertical)
    }
}

/// What a child contributes before growth to an intrinsic `slot` of its
/// parent: its min-content (its `MinContent` minimum) when both measure
/// min-content, otherwise its pre-growth size.
pub(crate) open spec fn row_input<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>, child: A::Id) -> Lu {
    if (access.topology().transformed)(child) { transformed_row(access, child, slot.vertical) } else {
    let v = child_vertical(access, slot.vertical, child);
    let min = target(child, v, Kind::Min);
    if min_content_slot(access, slot) && (child_declaration(access, min) == Some(Size::MinContent)
        || child_declaration(access, min) == Some(Size::Automatic))
        && !(child_declaration(access, target(child, v, Kind::Regular)) matches Some(Size::Pixels(_))) {
        // Its minimum as bounded (`pre_grow_bound`): under a definite maximum.
        pre_grow_bound(access, min).unwrap()
    } else {
        // A flex item's size, clamped by its basis (`SizeBase::contribution`).
        let params = access.finish_layout(child);
        (if v { params.rules.rule.y } else { params.rules.rule.x }).base
            .contribution(pre_grow_input(access, target(child, v, Kind::Regular)), params.item.fill_weight, v)
    }
    }
}

pub(crate) open spec fn row_extent<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>, child: A::Id) -> Lu {
    if (access.topology().transformed)(child) { transformed_row(access, child, slot.vertical) } else {
    clamp_extent::<A::Float>(row_input(access, slot, child),
        pre_grow_bound(access, target(child, child_vertical(access, slot.vertical, child), Kind::Min)),
        pre_grow_bound(access, target(child, child_vertical(access, slot.vertical, child), Kind::Max)))
    }
}

pub(crate) open spec fn pre_grow_extent<A: FinishModel + ?Sized>(access: &A, regular: Request<A::Id>) -> Lu {
    clamp_extent::<A::Float>(pre_grow_input(access, regular),
        pre_grow_bound(access, target(regular.node, regular.vertical, Kind::Min)),
        pre_grow_bound(access, target(regular.node, regular.vertical, Kind::Max)))
}

pub(crate) struct StackRow {
    pub(crate) regular: Lu,
    pub(crate) minimum: Option<Lu>,
    pub(crate) maximum: Option<Lu>,
    pub(crate) margins: [Lu; 2],
    pub(crate) fraction: Option<Factor>,
    pub(crate) span: u16,
    /// The span on the other axis: the lanes a lanes grid's item covers.
    pub(crate) other_span: u16,
}

pub(crate) open spec fn stack_row<A: FinishModel + ?Sized>(
    access: &A, slot: Request<A::Id>, child: sizing_requests::Child<A::Id>,
) -> Option<StackRow> {
    let other = child.node;
    let v = child_vertical(access, slot.vertical, other);
    let regular = target(other, v, Kind::Regular);
    if child.in_flow && (access.topology().transformed)(other) {
        // An inflexible item of its footprint.
        Some(StackRow {
            regular: transformed_row(access, other, slot.vertical),
            minimum: None, maximum: None,
            margins: margin_pair::<A::Float>(access.finish_layout(other), slot.axis()),
            fraction: None,
            span: on_axis(access.finish_layout(other).item.grid_span, slot.axis()),
            other_span: on_axis(access.finish_layout(other).item.grid_span, slot.axis().other()),
        })
    } else if child.in_flow {
        Some(StackRow {
            regular: row_input(access, slot, other),
            minimum: pre_grow_bound(access, target(other, v, Kind::Min)),
            maximum: pre_grow_bound(access, target(other, v, Kind::Max)),
            margins: margin_pair::<A::Float>(access.finish_layout(other), slot.axis()),
            fraction: match child_declaration(access, regular) {
                Some(Size::Frac(fraction)) => Some(fraction), _ => None,
            },
            span: on_axis(access.finish_layout(other).item.grid_span, slot.axis()),
            other_span: on_axis(access.finish_layout(other).item.grid_span, slot.axis().other()),
        })
    } else { None }
}

pub(crate) closed spec fn stack_rows<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>) -> Seq<Option<StackRow>> {
    (access.topology().children)(slot.node).map_values(|child: sizing_requests::Child<A::Id>| stack_row(access, slot, child))
}

proof fn stack_rows_count<A: FinishModel>(access: &A, slot: Request<A::Id>)
    ensures stack_rows(access, slot).len() == (access.topology().children)(slot.node).len(),
{
    reveal(stack_rows);
}

proof fn stack_row_at<A: FinishModel>(access: &A, slot: Request<A::Id>, index: nat)
    requires index < (access.topology().children)(slot.node).len(),
    ensures stack_rows(access, slot)[index as int] == stack_row(access, slot,
        (access.topology().children)(slot.node)[index as int]),
{
    reveal(stack_rows);
}

pub(crate) open spec fn with_stack_margin<F: FrameFloat>(size: Lu, margin: Lu) -> Lu {
    if crate::units::word_zero(F::word(margin)) { size } else { F::sum(size, margin) }
}

pub(crate) open spec fn stack_row_extent<F: FrameFloat>(row: StackRow) -> Lu {
    with_stack_margin::<F>(clamp_extent::<F>(row.regular, row.minimum, row.maximum),
        F::sum(row.margins[0], row.margins[1]))
}

/// A fractional contribution is either accumulated into the free fraction
/// or clamped and added to the fixed extent. Each margin reaches the sum first.
/// The fixed extent is a sum of layout units (`docs/history/FRAMEWORK.md` §7): exact and
/// associative, so any grouping of the children (a sum tree) gives it.
pub(crate) open spec fn stack_row_progress<F: FrameFloat>(
    row: StackRow, estimate: Lu, current: (int, Factor, bool),
) -> (int, Factor, bool) {
    let (extent, free_frac, has_frac) = current;
    let margin = F::sum(row.margins[0], row.margins[1]);
    match row.fraction {
        Some(frac) => {
            let extent = extent + F::units(margin);
            let wanted = crate::units::scaled(estimate, frac);
            let allowed = clamp_extent::<F>(wanted, row.minimum, row.maximum);
            if F::number_eq(allowed, wanted) { (extent, crate::units::factor_sum(free_frac, frac), true) }
            else { (extent + F::units(allowed), free_frac, true) }
        }
        None => (extent + F::units(stack_row_extent::<F>(row)), free_frac, has_frac),
    }
}

/// The stack's scan over its rows: the fixed extent in units, the free
/// fraction (in the rows' order), and whether a row is a fraction.
pub(crate) closed spec fn stack_prefix<F: FrameFloat>(
    rows: Seq<Option<StackRow>>, estimate: Lu, end: nat,
) -> (int, Factor, bool)
    decreases end,
{
    if end == 0 { (0int, Factor::ZERO, false) } else {
        let before = stack_prefix::<F>(rows, estimate, (end - 1) as nat);
        match rows[end - 1] {
            Some(row) => stack_row_progress::<F>(row, estimate, before), None => before,
        }
    }
}

proof fn stack_step<F: FrameFloat>(rows: Seq<Option<StackRow>>, estimate: Lu, end: nat)
    requires end < rows.len(),
    ensures stack_prefix::<F>(rows, estimate, end + 1) == match rows[end as int] {
        Some(row) => stack_row_progress::<F>(row, estimate, stack_prefix::<F>(rows, estimate, end)),
        None => stack_prefix::<F>(rows, estimate, end),
    },
{
    reveal(stack_prefix);
}

pub(crate) open spec fn stack_intrinsic<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>) -> bool {
    &&& is_intrinsic(access, slot)
    &&& match access.finish_layout(slot.node).layout.arrangement {
        ChildrenLayout::Sequence { axis, lines: None, .. } => axis.index() == slot.axis().index(),
        ChildrenLayout::Sequence { axis, lines: Some(_), .. } => axis.index() == slot.axis().index() && !min_content_slot(access, slot),
        _ => false,
    }
}

pub(crate) open spec fn stack_intrinsic_value<A: FinishModel + IntrinsicOracle<A::Id> + ?Sized>(access: &A, slot: Request<A::Id>) -> Lu {
    let result = fit_stack_recipe::<A::Float>(stack_rows(access, slot), Lu::ZERO, false, MAX_FIT_STACK_STEPS as nat);
    inherent_outer::<A::Float>(access.finish_layout(slot.node), slot.axis(), result.0, own_extent(access, slot), content_gaps(access, slot.node, slot.axis()))
}

pub(crate) open spec fn stack_intrinsic_warnings<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>) -> Seq<FinishEffect<A::Id>> {
    let result = fit_stack_recipe::<A::Float>(stack_rows(access, slot), Lu::ZERO, false, MAX_FIT_STACK_STEPS as nat);
    if result.1 { seq![FinishEffect::Warning(slot, Warning::ImpossibleFracChildren)] }
    else { Seq::empty() }
}

pub(crate) open spec fn flow_intrinsic<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>) -> bool {
    is_intrinsic(access, slot) && intrinsic_uses_flow(slot, access.finish_layout(slot.node).layout.arrangement)
}

pub(crate) open spec fn intrinsic_flow_word<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>) -> Lu {
    access.finish_values(slot.node)[key(target(slot.node, slot.vertical, Kind::Flow)).1 as int]
}

pub(crate) open spec fn flow_intrinsic_value<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>) -> Lu {
    inherent_outer::<A::Float>(access.finish_layout(slot.node), slot.axis(), intrinsic_flow_word(access, slot), own_extent(access, slot), Lu::ZERO)
}

pub(crate) open spec fn largest_row_extent<F: FrameFloat>(row: StackRow, free: bool) -> Lu {
    let size = clamp_extent::<F>(row.regular, row.minimum, row.maximum);
    if free { size } else { with_stack_margin::<F>(size, F::sum(row.margins[0], row.margins[1])) }
}

/// Free layout ignores margins. A cross-axis Stack uses the same scan with
/// each in-flow child's margin included.
pub(crate) closed spec fn largest_prefix<F: FrameFloat>(rows: Seq<Option<StackRow>>, free: bool, end: nat) -> Lu
    decreases end,
{
    if end == 0 { Lu::ZERO } else {
        let previous = largest_prefix::<F>(rows, free, (end - 1) as nat);
        match rows[end - 1] {
            Some(row) => F::maximum(previous, largest_row_extent::<F>(row, free)),
            None => previous,
        }
    }
}

proof fn largest_step<F: FrameFloat>(rows: Seq<Option<StackRow>>, free: bool, end: nat)
    requires end < rows.len(),
    ensures largest_prefix::<F>(rows, free, end + 1) == match rows[end as int] {
        Some(row) => F::maximum(largest_prefix::<F>(rows, free, end), largest_row_extent::<F>(row, free)),
        None => largest_prefix::<F>(rows, free, end),
    },
{
    reveal(largest_prefix);
}

/// Without in-flow children, the largest child extent is zero.
pub(crate) proof fn largest_without_flow<A: FinishModel>(access: &A, slot: Request<A::Id>, free: bool, end: nat)
    requires no_in_flow_children(access, slot.node), end <= stack_rows(access, slot).len(),
    ensures largest_prefix::<A::Float>(stack_rows(access, slot), free, end) == Lu::ZERO,
    decreases end,
{
    reveal(largest_prefix);
    if end > 0 {
        let last = (end - 1) as nat;
        largest_without_flow(access, slot, free, last);
        stack_rows_count(access, slot);
        stack_row_at(access, slot, last);
        largest_step::<A::Float>(stack_rows(access, slot), free, last);
        assert(!(access.topology().children)(slot.node)[last as int].in_flow);
    }
}

pub(crate) open spec fn largest_intrinsic<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>) -> bool {
    &&& is_intrinsic(access, slot)
    &&& match access.finish_layout(slot.node).layout.arrangement {
        ChildrenLayout::Free => true,
        ChildrenLayout::Sequence { axis, lines: None, .. } => axis.index() != slot.axis().index(),
        // Each item can take a line of its own.
        ChildrenLayout::Sequence { axis, lines: Some(_), .. } => axis.index() == slot.axis().index() && min_content_slot(access, slot),
        _ => false,
    }
}

pub(crate) open spec fn largest_intrinsic_value<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>) -> Lu {
    let rows = stack_rows(access, slot);
    let layout = access.finish_layout(slot.node).layout.arrangement;
    inherent_outer::<A::Float>(access.finish_layout(slot.node), slot.axis(), largest_prefix::<A::Float>(rows, layout is Free, rows.len()), own_extent(access, slot), Lu::ZERO)
}

pub(crate) open spec fn grid_cell_extent<F: FrameFloat>(row: StackRow, tracks: Lu, spacing: Lu) -> Lu {
    let span = F::count_value(if row.span == 0 { 1u32 } else { row.span as u32 });
    let span = F::minimum(span, F::maximum(tracks, Lu::ONE));
    let footprint = largest_row_extent::<F>(row, false);
    F::quotient(F::difference(footprint, F::product(F::difference(span, Lu::ONE), spacing)), span)
}

/// The lanes after the first `end` rows of a lanes grid, each in-flow row
/// placed at its extent with its margins, across its span on the main axis.
pub(crate) closed spec fn lanes_prefix<F: FrameFloat>(rows: Seq<Option<StackRow>>, count: nat, spacing: Lu, end: nat) -> (Seq<Fl<F>>, bool)
    decreases end,
{
    if end == 0 { (crate::lanes::zero_tops::<Fl<F>>(), false) } else {
        let (tops, placed) = lanes_prefix::<F>(rows, count, spacing, (end - 1) as nat);
        match rows[end - 1] {
            Some(row) => (crate::lanes::lane_step::<Fl<F>>(tops, count, fl_spec(largest_row_extent::<F>(row, false)), row.other_span, fl_spec(spacing)).0, true),
            None => (tops, placed),
        }
    }
}

proof fn lanes_step_lemma<F: FrameFloat>(rows: Seq<Option<StackRow>>, count: nat, spacing: Lu, end: nat)
    requires end < rows.len(),
    ensures lanes_prefix::<F>(rows, count, spacing, end + 1) == match rows[end as int] {
        Some(row) => (crate::lanes::lane_step::<Fl<F>>(lanes_prefix::<F>(rows, count, spacing, end).0, count, fl_spec(largest_row_extent::<F>(row, false)), row.other_span, fl_spec(spacing)).0, true),
        None => lanes_prefix::<F>(rows, count, spacing, end),
    },
{
    reveal(lanes_prefix);
}

/// The lanes fold as an L-attributed grammar (`crate::attribute_grammar`):
/// each row inherits the lanes the rows before it leave (`inh`), synthesizes
/// its extent (`syn`, here its own, not read from the lanes), and passes on
/// the lanes after it lands; a row that is not in flow passes them on as is.
pub(crate) open spec fn lanes_rules<F: FrameFloat>(rows: Seq<Option<StackRow>>, count: nat, spacing: Lu)
    -> crate::attribute_grammar::Rules<(Seq<Fl<F>>, bool), Lu>
{
    crate::attribute_grammar::Rules {
        init: (crate::lanes::zero_tops::<Fl<F>>(), false),
        local: |i: int, _lanes: (Seq<Fl<F>>, bool)| match rows[i] { Some(row) => largest_row_extent::<F>(row, false), None => Lu::ZERO },
        step: |i: int, lanes: (Seq<Fl<F>>, bool), extent: Lu| match rows[i] {
            Some(row) => (crate::lanes::lane_step::<Fl<F>>(lanes.0, count, fl_spec(extent), row.other_span, fl_spec(spacing)).0, true),
            None => lanes,
        },
    }
}

/// The fold sizing runs is the grammar's left-to-right evaluation, so the
/// grammar's theorems (unique solution, edits keep the prefix, early cutoff)
/// hold for it.
pub(crate) proof fn lanes_are_evaluation<F: FrameFloat>(rows: Seq<Option<StackRow>>, count: nat, spacing: Lu, k: nat)
    requires k <= rows.len(),
    ensures lanes_prefix::<F>(rows, count, spacing, k) == crate::attribute_grammar::inherited(lanes_rules::<F>(rows, count, spacing), k),
    decreases k,
{
    reveal(lanes_prefix);
    if k > 0 {
        lanes_are_evaluation::<F>(rows, count, spacing, (k - 1) as nat);
    }
}

/// Whether the slot is a lanes grid's cross axis.
pub(crate) open spec fn lanes_cross<I>(slot: Request<I>, layout: ChildrenLayout) -> bool {
    match layout {
        // Equal lanes only: in a template, lane widths differ, and an item's
        // width would depend on the lane its height chooses.
        ChildrenLayout::Grid { columns: MainAxisCellSize::Count(_) | MainAxisCellSize::Width(_) | MainAxisCellSize::FitWidth(_), lanes, main_axis, .. } =>
            lanes && main_axis.index() != slot.axis().index(),
        _ => false,
    }
}

/// A lanes grid's cross extent: its tallest lane.
pub(crate) open spec fn lanes_value<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>, spacing: Lu) -> Lu {
    let count = crate::lanes::lane_count::<A::Float>(grid_track_word(access, target(slot.node, !slot.vertical, Kind::Final)));
    let rows = stack_rows(access, slot);
    let (tops, placed) = lanes_prefix::<A::Float>(rows, count, spacing, rows.len());
    crate::lanes::lanes_height::<Fl<A::Float>>(tops, count, placed, fl_spec(spacing)).0
}

pub(crate) closed spec fn grid_prefix<F: FrameFloat>(rows: Seq<Option<StackRow>>, tracks: Lu, spacing: Lu, end: nat) -> Lu
    decreases end,
{
    if end == 0 { Lu::ZERO } else {
        let previous = grid_prefix::<F>(rows, tracks, spacing, (end - 1) as nat);
        match rows[end - 1] {
            Some(row) => F::maximum(previous, grid_cell_extent::<F>(row, tracks, spacing)),
            None => previous,
        }
    }
}

proof fn grid_step<F: FrameFloat>(rows: Seq<Option<StackRow>>, tracks: Lu, spacing: Lu, end: nat)
    requires end < rows.len(),
    ensures grid_prefix::<F>(rows, tracks, spacing, end + 1) == match rows[end as int] {
        Some(row) => F::maximum(grid_prefix::<F>(rows, tracks, spacing, end), grid_cell_extent::<F>(row, tracks, spacing)),
        None => grid_prefix::<F>(rows, tracks, spacing, end),
    },
{
    reveal(grid_prefix);
}

pub(crate) open spec fn grid_intrinsic<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>) -> bool {
    is_intrinsic(access, slot) && access.finish_layout(slot.node).layout.arrangement is Grid
}

pub(crate) open spec fn grid_extent<F: FrameFloat>(tracks: Lu, cell: Lu, spacing: Lu) -> Lu {
    F::maximum(F::sum(F::product(tracks, cell), F::product(spacing, F::difference(tracks, Lu::ONE))), Lu::ZERO)
}

pub(crate) open spec fn grid_intrinsic_value<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>) -> Lu {
    match access.finish_layout(slot.node).layout.arrangement {
        ChildrenLayout::Grid { columns, spacing_x, spacing_y, main_axis, lanes, .. } => {
            let spacing = if slot.vertical { spacing_y } else { spacing_x };
            let (tracks, cell) = match columns {
                MainAxisCellSize::Width(width) if main_axis.index() == slot.axis().index() => (Lu::ONE, (width)),
                MainAxisCellSize::FitWidth(width) if main_axis.index() == slot.axis().index() => (Lu::ONE, (width)),
                _ => {
                    let tracks = grid_track_word(access, slot);
                    let rows = stack_rows(access, slot);
                    (tracks, grid_prefix::<A::Float>(rows, tracks, (spacing), rows.len()))
                }
            };
            // A template's flexible tracks each take the widest item per `fr` unit.
            let rows = access.finish_layout(slot.node).layout.grid_rows;
            let children = match columns {
                // Lanes over a template: where the chain of its items ends.
                _ if crate::arrangement::template_lanes(&columns, lanes) && main_axis.index() != slot.axis().index() =>
                    access.finish_content_extent(slot.node, slot.vertical, cell, min_content_slot(access, slot)),
                // Tracks sized by their items: as their own sizing gives them.
                _ if crate::grid_content::sized_axis::<A::Float>(access.finish_layout(slot.node), slot.vertical) =>
                    access.finish_content_extent(slot.node, slot.vertical, cell, min_content_slot(access, slot)),
                MainAxisCellSize::Tracks(template) if main_axis.index() == slot.axis().index() =>
                    crate::grid_template::content_extent::<A::Float>(template, cell, (spacing)),
                // A row template across the main axis: as its columns' template is.
                _ if main_axis.index() != slot.axis().index() && rows is Some =>
                    crate::grid_template::content_extent::<A::Float>(rows->Some_0, cell, (spacing)),
                _ if lanes_cross(slot, access.finish_layout(slot.node).layout.arrangement) => lanes_value(access, slot, (spacing)),
                _ => grid_extent::<A::Float>(tracks, cell, (spacing)),
            };
            inherent_outer::<A::Float>(access.finish_layout(slot.node), slot.axis(), children, own_extent(access, slot), Lu::ZERO)
        },
        _ => Lu::ZERO,
    }
}

pub(crate) open spec fn intrinsic_effects_stable<A: FinishModel + ?Sized>(before: &A, after: &A) -> bool {
    after.finish_effects() == before.finish_effects() && after.wrap_effects() == before.wrap_effects()
}

}

#[cfg(not(verus_keep_ghost))]
pub(crate) trait IntrinsicOracle<I> {}
#[cfg(not(verus_keep_ghost))]
impl<T: ?Sized, I> IntrinsicOracle<I> for T {}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) trait IntrinsicContent: FinishAccess + IntrinsicOracle<Self::Id> {
    #[cfg_attr(verus_keep_ghost, verus_spec(wrap =>
        ensures wrap == self.finish_layout(slot.node).text_wraps_on(slot.axis()),
            wrap ==> slot.vertical && (self.topology().intrinsic_other)(slot),
        no_unwind
    ))]
    fn wrapping_text(&self, slot: Request<Self::Id>) -> bool;

    /// `Topology::measure_basis`.
    #[cfg_attr(verus_keep_ghost, verus_spec(result => ensures result == (self.topology().measure_basis)(slot), no_unwind))]
    fn measures_at_basis(&self, slot: Request<Self::Id>) -> bool;

    #[cfg_attr(verus_keep_ghost, verus_spec(cross =>
        ensures cross == params.measure.custom.reads_other_axis(slot.axis()),
            cross ==> (self.topology().intrinsic_other)(slot),
        no_unwind
    ))]
    fn content_needs_constraint(&self, slot: Request<Self::Id>, params: &LayoutParams) -> bool;

    #[cfg_attr(verus_keep_ghost, verus_spec(
        ensures final(self).topology() == old(self).topology(), final(self).ready() == old(self).ready(),
            measurement_inputs_stable(old(self), final(self)),
            intrinsic_effects_stable(old(self), final(self)),
            final(self).measurement_requests() == old(self).measurement_requests(),
        no_unwind
    ))]
    fn track_content(&mut self);

    #[cfg_attr(verus_keep_ghost, verus_spec(value =>
        ensures final(self).topology() == old(self).topology(), final(self).ready() == old(self).ready(),
            measurement_inputs_stable(old(self), final(self)),
            value == (old(self).measurement())(node, MeasureRequest::TextWidth),
            intrinsic_effects_stable(old(self), final(self)),
            final(self).measurement_requests() == old(self).measurement_requests().push((node, MeasureRequest::TextWidth)),
        no_unwind
    ))]
    fn text_width(&mut self, node: Self::Id) -> Lu;

    #[cfg_attr(verus_keep_ghost, verus_spec(value =>
        ensures final(self).topology() == old(self).topology(), final(self).ready() == old(self).ready(),
            measurement_inputs_stable(old(self), final(self)),
            value == (old(self).measurement())(node, MeasureRequest::TextMinWidth),
            intrinsic_effects_stable(old(self), final(self)),
            final(self).measurement_requests() == old(self).measurement_requests().push((node, MeasureRequest::TextMinWidth)),
        no_unwind
    ))]
    fn text_min_width(&mut self, node: Self::Id) -> Lu;

    #[cfg_attr(verus_keep_ghost, verus_spec(value =>
        ensures final(self).topology() == old(self).topology(), final(self).ready() == old(self).ready(),
            measurement_inputs_stable(old(self), final(self)),
            value == (old(self).measurement())(node, MeasureRequest::TextHeight { wrap_width: measure_word::<Self::Float>(width) }),
            intrinsic_effects_stable(old(self), final(self)),
            final(self).measurement_requests() == old(self).measurement_requests().push((node, MeasureRequest::TextHeight { wrap_width: measure_word::<Self::Float>(width) })),
        no_unwind
    ))]
    fn text_height(&mut self, node: Self::Id, width: Option<Lu>) -> Lu;

    #[cfg_attr(verus_keep_ghost, verus_spec(value =>
        ensures final(self).topology() == old(self).topology(), final(self).ready() == old(self).ready(),
            measurement_inputs_stable(old(self), final(self)),
            value == (old(self).measurement())(node, content_request::<Self::Float>(axis, known, maximum)),
            intrinsic_effects_stable(old(self), final(self)),
            final(self).measurement_requests() == old(self).measurement_requests().push((node, content_request::<Self::Float>(axis, known, maximum))),
        no_unwind
    ))]
    fn content_size(
        &mut self, node: Self::Id, axis: Axis, known: Xy<Option<Lu>>, maximum: Xy<Option<Lu>>,
    ) -> Lu;
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    requires *params == access.finish_layout(node),
    ensures result == known_limit::<A::Float>(*params, axis),
    no_unwind
))]
fn pixel_max<A: IntrinsicContent>(access: &A, node: A::Id, params: &LayoutParams, axis: Axis) -> Option<Lu> {
    match *params.rules.max.component(axis) {
        Some(Size::Pixels(pixels)) => Some(content_of::<A::Float>(access.params(node), axis, pixels)),
        _ => None,
    }
}

/// `sizing_requests::constraint_source`.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(result => ensures result == sizing_requests::constraint_source(access.topology(), slot), no_unwind))]
fn constraint_source<A: IntrinsicContent + ?Sized>(access: &A, slot: Request<A::Id>) -> Request<A::Id> {
    target(slot.node, !slot.vertical, if access.measures_at_basis(slot) { Kind::Regular } else { Kind::Final })
}

#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(value =>
    requires ready_inputs(old(access), slot), is_intrinsic(old(access), slot),
    ensures final(access).topology() == old(access).topology(), final(access).ready() == old(access).ready(),
        value == (old(access).measurement())(slot.node, canonical_request(old(access), slot)),
        measurement_inputs_stable(old(access), final(access)),
        intrinsic_effects_stable(old(access), final(access)),
        final(access).measurement_requests() == old(access).measurement_requests().push((slot.node, canonical_request(old(access), slot))),
    no_unwind
))]
fn custom_content<A: IntrinsicContent>(access: &mut A, slot: Request<A::Id>) -> Lu {
    access.track_content();
    let params = access.params(slot.node);
    let known = if access.content_needs_constraint(slot, params) {
        let other = constraint_source(access, slot);
        #[cfg(verus_keep_ghost)]
        proof! { intrinsic_constraint_is_ready(access, slot); }
        let content = content_of::<A::Float>(access.params(slot.node), other.axis(), read(access, other));
        if slot.vertical { Xy::new(Some(content), None) } else { Xy::new(None, Some(content)) }
    } else { Xy::new(None, None) };
    let maximum = Xy::new(pixel_max(access, slot.node, params, X), pixel_max(access, slot.node, params, Y));
    access.content_size(slot.node, slot.axis(), known, maximum)
}

/// Child geometry is combined with text, image and custom measurements in the
/// same order as the host callbacks. Only constrained measurements read Final.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(value =>
    requires ready_inputs(old(access), slot), is_intrinsic(old(access), slot),
    ensures final(access).topology() == old(access).topology(), final(access).ready() == old(access).ready(),
        measurement_inputs_stable(old(access), final(access)),
        intrinsic_effects_stable(old(access), final(access)),
        final(access).measurement_requests() == old(access).measurement_requests() + measurement_requests_for(old(access), slot),
        value == inherent_outer::<A::Float>(old(access).finish_layout(slot.node), slot.axis(), children, own_extent(old(access), slot), gaps),
    no_unwind
))]
pub(crate) fn intrinsic_content<A: IntrinsicContent>(access: &mut A, slot: Request<A::Id>, children: Lu, gaps: Lu) -> Lu {
    let axis = slot.axis();
    let mut own = match access.params(slot.node).measure.text {
        TextContent::None => Lu::ZERO,
        _ => {
            access.track_content();
            if access.wrapping_text(slot) {
                let input = constraint_source(access, slot);
                #[cfg(verus_keep_ghost)]
                proof! { intrinsic_constraint_is_ready(access, slot); }
                let width = content_of::<A::Float>(access.params(slot.node), X, read(access, input));
                access.text_height(slot.node, Some(width))
            } else if slot.vertical {
                access.text_height(slot.node, None)
            } else if matches!(access.declaration(slot), Some(Size::MinContent | Size::Automatic)) {
                access.text_min_width(slot.node)
            } else {
                access.text_width(slot.node)
            }
        }
    };
    if let Some(image) = access.params(slot.node).measure.image {
        own = A::Float::max(own, *image.component(axis));
    }
    if !matches!(access.params(slot.node).measure.custom, ContentMeasure::None) {
        own = A::Float::max(own, custom_content(access, slot));
    }
    outer_of::<A::Float>(access.params(slot.node), axis, children, own, gaps)
}

#[cfg(verus_keep_ghost)]
verus! {

pub(crate) open spec fn intrinsic_uses_flow<I>(slot: Request<I>, layout: ChildrenLayout) -> bool {
    layout_reads(layout, Phase::Intrinsic, slot.vertical).line
}

pub(crate) open spec fn intrinsic_tracks_need_other<I>(slot: Request<I>, layout: ChildrenLayout) -> bool {
    layout_reads(layout, Phase::Intrinsic, slot.vertical).across
}

pub(crate) open spec fn child_bound<A: FinishModel>(access: &A, slot: Request<A::Id>, cursor: nat) -> bool {
    let children = (access.topology().children)(slot.node);
    &&& cursor < children.len()
    &&& children[cursor as int].in_flow
}

proof fn child_prefix_preserves<A: FinishModel>(
    access: &A, slot: Request<A::Id>, through: nat, input: Request<A::Id>,
)
    requires through < (access.topology().children)(slot.node).len(),
        sizing_requests::child_prefix(access.topology(), slot, through).contains(input),
    ensures sizing_requests::child_prefix(access.topology(), slot, (access.topology().children)(slot.node).len()).contains(input),
    decreases (access.topology().children)(slot.node).len() - through,
{
    let topology = access.topology();
    let prior = sizing_requests::child_prefix(topology, slot, through);
    let grown = sizing_requests::child_prefix(topology, slot, through + 1);
    let at = choose |i: int| 0 <= i < prior.len() && #[trigger] prior[i] == input;
    assert(grown[at] == prior[at]);
    assert(0 <= at < grown.len() && grown[at] == input);
    if through + 1 < (topology.children)(slot.node).len() {
        child_prefix_preserves(access, slot, through + 1, input);
    }
}

proof fn child_value_ready<A: FinishModel>(
    access: &A, slot: Request<A::Id>, input: Request<A::Id>, cursor: nat,
)
    requires is_intrinsic(access, slot), ready_inputs(access, slot),
        !(access.topology().intrinsic_flow)(slot), child_bound(access, slot, cursor),
        input == target((access.topology().children)(slot.node)[cursor as int].node,
            child_vertical(access, slot.vertical, (access.topology().children)(slot.node)[cursor as int].node), input.kind),
        input.kind is Regular || input.kind is Min || input.kind is Max,
        sizing_requests::selected((access.topology().form)(input), true),
        !(access.topology().transformed)((access.topology().children)(slot.node)[cursor as int].node),
    ensures is_ready(access, input),
{
    let layout = access.topology();
    let rows = (layout.children)(slot.node);
    let child = rows[cursor as int];
    let v = child_vertical(access, slot.vertical, child.node);
    let row_slot = target(child.node, v, slot.kind);
    reveal_with_fuel(sizing_requests::declaration_prefix, 4);
    let order = cycle_rules::declaration_order(Kind::Regular, Kind::Min, Kind::Max);
    assert(order@[0] == Kind::Regular && order@[1] == Kind::Min && order@[2] == Kind::Max);
    let regular = target(child.node, v, Kind::Regular);
    let min = target(child.node, v, Kind::Min);
    let max = target(child.node, v, Kind::Max);
    let prefix = sizing_requests::declaration_prefix(layout, row_slot, true, 1);
    let through_min = sizing_requests::declaration_prefix(layout, row_slot, true, 2);
    let all = sizing_requests::declaration_prefix(layout, row_slot, true, 3);
    let form = layout.form;
    assert(prefix == if sizing_requests::selected(form(regular), true) {
        Seq::<Request<A::Id>>::empty().push(regular)
    } else { Seq::empty() });
    assert(through_min == if sizing_requests::selected(form(min), true) { prefix.push(min) } else { prefix });
    assert(all == if sizing_requests::selected(form(max), true) { through_min.push(max) } else { through_min });
    let local = if input.kind is Regular { 0 } else if input.kind is Min { prefix.len() as int } else { through_min.len() as int };
    assert(0 <= local < all.len() && all[local] == input);
    let offset = sizing_requests::child_prefix(layout, slot, cursor).len() + local;
    let next = sizing_requests::child_prefix(layout, slot, cursor + 1);
    assert(offset < next.len() && next[offset] == input);
    if cursor + 1 < rows.len() {
        child_prefix_preserves(access, slot, cursor + 1, input);
    }
    let requested = sizing_requests::inputs(layout, slot);
    let geometry = sizing_requests::child_prefix(layout, slot, rows.len());
    let at = choose |i: int| 0 <= i < geometry.len() && #[trigger] geometry[i] == input;
    assert(0 <= at < requested.len() && requested[at] == input);
    read_dependency(access, slot, input);
}

/// A transformed child's local Final is an input of its parent's content
/// slot when its own sizes do not read the parent (`transformed_reads`).
proof fn child_final_ready<A: FinishModel>(
    access: &A, slot: Request<A::Id>, input: Request<A::Id>, cursor: nat,
)
    requires is_intrinsic(access, slot), ready_inputs(access, slot),
        !(access.topology().intrinsic_flow)(slot), child_bound(access, slot, cursor),
        (access.topology().transformed)((access.topology().children)(slot.node)[cursor as int].node),
        !sizing_requests::local_reads_parent(access.topology(), (access.topology().children)(slot.node)[cursor as int].node),
        input == target((access.topology().children)(slot.node)[cursor as int].node, input.vertical, Kind::Final),
    ensures is_ready(access, input),
{
    let layout = access.topology();
    let rows = (layout.children)(slot.node);
    let child = rows[cursor as int];
    let reads = sizing_requests::transformed_reads(layout, child.node);
    let local: int = if input.vertical { 1 } else { 0 };
    assert(reads[local] == input);
    let offset = sizing_requests::child_prefix(layout, slot, cursor).len() + local;
    let next = sizing_requests::child_prefix(layout, slot, cursor + 1);
    assert(offset < next.len() && next[offset] == input);
    if cursor + 1 < rows.len() {
        child_prefix_preserves(access, slot, cursor + 1, input);
    }
    let requested = sizing_requests::inputs(layout, slot);
    let geometry = sizing_requests::child_prefix(layout, slot, rows.len());
    let at = choose |i: int| 0 <= i < geometry.len() && #[trigger] geometry[i] == input;
    assert(0 <= at < requested.len() && requested[at] == input);
    read_dependency(access, slot, input);
}

fn start_children() -> (cursor: Ghost<nat>)
    ensures cursor@ == 0nat,
    no_unwind
{
    Ghost(0nat)
}

fn step_child(cursor: Ghost<nat>) -> (next: Ghost<nat>)
    ensures next@ == cursor@ + 1,
    no_unwind
{
    Ghost(cursor@ + 1)
}

} // verus!

#[cfg(verus_keep_ghost)]
verus! {
/// A node has fewer than 2^32 children (rows are `u32`-indexed), so a sum
/// of their units fits in `i128`.
pub(crate) trait ChildCount: FinishModel {
    proof fn children_bounded(&self, node: Self::Id)
        ensures (self.topology().children)(node).len() <= 0xffff_ffff;
}
}
#[cfg(not(verus_keep_ghost))]
pub(crate) trait ChildCount {}
#[cfg(not(verus_keep_ghost))]
impl<T: ?Sized> ChildCount for T {}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) trait IntrinsicRows: IntrinsicContent + ChildCount {
    #[cfg_attr(verus_keep_ghost, verus_spec(layout =>
        ensures layout == self.finish_layout(slot.node).layout.arrangement,
            intrinsic_uses_flow(slot, layout) == (self.topology().intrinsic_flow)(slot),
            intrinsic_tracks_need_other(slot, layout) ==> (self.topology().intrinsic_other)(slot),
            // A node that scans its own tracks reads its Final across.
            intrinsic_tracks_need_other(slot, layout) ==> !(self.topology().measure_basis)(slot),
        no_unwind
    ))]
    fn intrinsic_layout(&self, slot: Request<Self::Id>) -> ChildrenLayout;

    #[cfg_attr(verus_keep_ghost, verus_spec(child =>
        ensures child == sizing_requests::child_at((self.topology().children)(parent), 0),
        no_unwind
    ))]
    fn first_child(&self, parent: Self::Id) -> Option<Self::Id>;

    #[cfg_attr(verus_keep_ghost, verus_spec(row =>
        ensures forall |i: nat|
            #[trigger] sizing_requests::child_at((self.topology().children)(parent), i) == Some(child)
            ==> row == (sizing_requests::child_at((self.topology().children)(parent), i + 1),
                        (self.topology().children)(parent)[i as int].in_flow),
        no_unwind
    ))]
    fn child(&self, parent: Self::Id, child: Self::Id) -> (Option<Self::Id>, bool);

    /// The stack's fixed extent in units when the host keeps it summed (a
    /// sum tree, `docs/history/FRAMEWORK.md` §5.3) and no child is a fraction: then it is
    /// the scan's (trusted: the host maintains its tree by the same per-child
    /// step, `child_units`).
    #[cfg_attr(verus_keep_ghost, verus_spec(units =>
        ensures units matches Some(u) ==>
            stack_prefix::<Self::Float>(stack_rows(self, slot), Lu::ZERO, stack_rows(self, slot).len()) == (u as int, Factor::ZERO, false),
        no_unwind
    ))]
    fn stack_units(&self, slot: Request<Self::Id>) -> Option<i128>;
}

/// What one child adds to its stack's extent along the stack.
#[cfg(not(verus_keep_ghost))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StackContribution {
    /// Hidden or out of flow: no extent and no gap.
    OutOfFlow,
    /// Its fixed extent, margins included, in units, and one gap.
    Units(i128),
    /// A fraction, which the fit iterates: no fixed extent.
    Fraction,
}

/// One child's contribution to its stack's extent, by the kernel's own step.
/// For hosts that keep the sum (`IntrinsicRows::stack_units`).
#[cfg(not(verus_keep_ghost))]
pub(crate) fn child_units<A: IntrinsicRows>(access: &A, slot: Request<A::Id>, child: A::Id) -> StackContribution {
    let (_, in_flow) = access.child(slot.node, child);
    if !in_flow { return StackContribution::OutOfFlow; }
    let (units, _, fraction) = scan_stack_child(access, slot, child, Lu::ZERO, (0, Factor::ZERO, false));
    if fraction { StackContribution::Fraction } else { StackContribution::Units(units) }
}

/// The scan's fixed extent in units, or `None` with a fraction among the
/// children (a check of a host's sum).
#[cfg(all(not(verus_keep_ghost), debug_assertions))]
pub(crate) fn scanned_units<A: IntrinsicRows>(access: &A, slot: Request<A::Id>) -> Option<i128> {
    let (units, _, fraction) = scan_stack(access, slot, Lu::ZERO);
    (!fraction).then_some(units)
}

/// An automatic minimum `word` of `input` capped by a definite maximum.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    requires is_intrinsic(access, slot), ready_inputs(access, slot), !(access.topology().intrinsic_flow)(slot),
        child_bound(access, slot, cursor@),
        child == (access.topology().children)(slot.node)[cursor@ as int].node,
        input.node == child, input.kind is Min, !(access.topology().transformed)(child),
        input.vertical == child_vertical(access, slot.vertical, child),
    ensures ({
        let max = target(child, input.vertical, Kind::Max);
        result == if child_declaration(access, max) matches Some(Size::Pixels(_)) {
            A::Float::minimum(word, access.finish_values(max.node)[key(max).1 as int])
        } else { word }
    }),
    no_unwind
))]
fn automatic_under_max<A: IntrinsicRows>(access: &A, slot: Request<A::Id>, child: A::Id, input: Request<A::Id>, word: Lu,
    #[cfg(verus_keep_ghost)] cursor: Ghost<nat>,
) -> Lu {
    // The slot reads the maximum as an input; only the proof names it.
    #[cfg(not(verus_keep_ghost))]
    let _ = slot;
    let max = target(child, input.vertical, Kind::Max);
    if matches!(access.declaration(max), Some(Size::Pixels(_))) {
        #[cfg(verus_keep_ghost)]
        proof! { child_value_ready(access, slot, max, cursor@); }
        A::Float::min(word, read(access, max))
    } else { word }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    requires is_intrinsic(access, slot), ready_inputs(access, slot), !(access.topology().intrinsic_flow)(slot),
        child_bound(access, slot, cursor@),
        child == (access.topology().children)(slot.node)[cursor@ as int].node,
        kind is Min || kind is Max, !(access.topology().transformed)(child),
    ensures result == pre_grow_bound(access, target(child, child_vertical(access, slot.vertical, child), kind)),
    no_unwind
))]
fn intrinsic_bound<A: IntrinsicRows>(access: &A, slot: Request<A::Id>, child: A::Id, kind: Kind,
    #[cfg(verus_keep_ghost)] cursor: Ghost<nat>,
) -> Option<Lu> {
    let input = target(child, sizing_requests::across(slot.vertical, access.turned(child)), kind);
    let Some(size) = access.declaration(input) else { return None; };
    if size.is_flex() { return None; }
    #[cfg(verus_keep_ghost)]
    proof! { child_value_ready(access, slot, input, cursor@); }
    let word = read(access, input);
    let regular = target(child, input.vertical, Kind::Regular);
    // An automatic minimum is capped by a definite declared size.
    if matches!(kind, Kind::Min) && matches!(size, Size::Automatic)
        && matches!(access.declaration(regular), Some(Size::Pixels(_)))
    {
        #[cfg(verus_keep_ghost)]
        proof! { child_value_ready(access, slot, regular, cursor@); }
        let word = A::Float::min(word, read(access, regular));
        return Some(automatic_under_max(access, slot, child, input, word, #[cfg(verus_keep_ghost)] cursor));
    }
    if matches!(kind, Kind::Min) && matches!(size, Size::Automatic) {
        return Some(automatic_under_max(access, slot, child, input, word, #[cfg(verus_keep_ghost)] cursor));
    }
    Some(word)
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(value =>
    requires is_intrinsic(access, slot), ready_inputs(access, slot), !(access.topology().intrinsic_flow)(slot),
        child_bound(access, slot, cursor@),
        child == (access.topology().children)(slot.node)[cursor@ as int].node,
    ensures value == row_extent(access, slot, child),
    no_unwind
))]
fn pre_grow<A: IntrinsicRows>(access: &A, slot: Request<A::Id>, child: A::Id,
    #[cfg(verus_keep_ghost)] cursor: Ghost<nat>,
) -> Lu {
    if access.transformed(child) {
        return transformed_contribution(access, slot, child, #[cfg(verus_keep_ghost)] cursor);
    }
    let v = sizing_requests::across(slot.vertical, access.turned(child));
    let regular = target(child, v, Kind::Regular);
    let min = intrinsic_bound(access, slot, child, Kind::Min, #[cfg(verus_keep_ghost)] cursor);
    let max = intrinsic_bound(access, slot, child, Kind::Max, #[cfg(verus_keep_ghost)] cursor);
    // Both measure min-content: the child's is its MinContent (or automatic)
    // minimum, unless it has a definite size.
    let measured = matches!(access.declaration(target(child, v, Kind::Min)), Some(Size::MinContent | Size::Automatic))
        && matches!(access.declaration(slot), Some(Size::MinContent | Size::Automatic))
        && !matches!(access.declaration(regular), Some(Size::Pixels(_)));
    let size = match min {
        Some(floor) if measured => floor,
        _ => match access.declaration(regular) {
            Some(Size::Fill | Size::Frac(_)) => Lu::ZERO,
            _ => {
                #[cfg(verus_keep_ghost)]
                proof! { child_value_ready(access, slot, regular, cursor@); }
                read(access, regular)
            }
        },
    };
    // A flex item's size, clamped by its basis (`SizeBase::contribution`).
    let size = if min.is_some() && measured { size } else {
        let params = access.params(child);
        params.rules.rule.component(regular.axis()).base.contribution(size, params.item.fill_weight, regular.vertical)
    };
    clamp::<A::Float>(size, min, max)
}

/// A transformed child's contribution (`transformed_row`).
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(value =>
    requires is_intrinsic(access, slot), ready_inputs(access, slot), !(access.topology().intrinsic_flow)(slot),
        child_bound(access, slot, cursor@),
        child == (access.topology().children)(slot.node)[cursor@ as int].node,
        (access.topology().transformed)(child),
    ensures value == transformed_row(access, child, slot.vertical),
    no_unwind
))]
fn transformed_contribution<A: IntrinsicRows>(access: &A, slot: Request<A::Id>, child: A::Id,
    #[cfg(verus_keep_ghost)] cursor: Ghost<nat>,
) -> Lu {
    if !access.transformed(child) || declares_flex(access, child) { return Lu::ZERO; }
    let x = target(child, false, Kind::Final);
    let y = target(child, true, Kind::Final);
    #[cfg(verus_keep_ghost)]
    proof! {
        child_final_ready(access, slot, x, cursor@);
        child_final_ready(access, slot, y, cursor@);
    }
    let params = access.params(child);
    let linear = match params.node.transform { Some(transform) => transform.linear, None => crate::geometry::Linear { a: Factor::ONE, b: Factor::ZERO, c: Factor::ZERO, d: Factor::ONE } };
    <A::Float as crate::geometry::ShapeFloat>::footprint(params.node.outline, linear, [read(access, x), read(access, y)], slot.vertical)
}

/// Whether one of `node`'s declarations is a Fill or a fraction
/// (`local_reads_parent`).
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(flex =>
    ensures flex == sizing_requests::local_reads_parent(access.topology(), node),
    no_unwind
))]
fn declares_flex<A: FinishAccess>(access: &A, node: A::Id) -> bool {
    let flex = flex_at(access, target(node, false, Kind::Regular)) || flex_at(access, target(node, false, Kind::Min))
        || flex_at(access, target(node, false, Kind::Max)) || flex_at(access, target(node, true, Kind::Regular))
        || flex_at(access, target(node, true, Kind::Min)) || flex_at(access, target(node, true, Kind::Max));
    #[cfg(verus_keep_ghost)]
    proof! {
        let topology = access.topology();
        if sizing_requests::local_reads_parent(topology, node) {
            let (v, k) = choose |v: bool, k: Kind| (k is Regular || k is Min || k is Max)
                && sizing_requests::reads_parent_form(#[trigger] (topology.form)(target(node, v, k)));
            assert(sizing_requests::reads_parent_form((topology.form)(target(node, v, k))));
        }
    }
    flex
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(flex =>
    ensures flex == sizing_requests::reads_parent_form((access.topology().form)(slot)),
    no_unwind
))]
fn flex_at<A: FinishAccess>(access: &A, slot: Request<A::Id>) -> bool {
    let size = access.declaration(slot);
    matches!(size, Some(Size::Fill | Size::Frac(_)))
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(super) enum Extent {
    Largest { free: bool },
    Grid { tracks: Lu, spacing: Lu },
}

#[cfg(verus_keep_ghost)]
verus! {
pub(super) open spec fn free_scan(measure: Extent) -> bool {
    match measure { Extent::Largest { free } => free, _ => false }
}

pub(super) open spec fn grid_scan(measure: Extent) -> (Lu, Lu) {
    match measure { Extent::Grid { tracks, spacing } => (tracks, spacing), _ => (Lu::ZERO, Lu::ZERO) }
}
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(value => ensures value == with_stack_margin::<F>(size, margin), no_unwind))]
fn add_margin<F: FrameFloat>(size: Lu, margin: Lu) -> Lu {
    if F::is_zero(margin) { size } else { F::add(size, margin) }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(next =>
    requires is_intrinsic(access, slot), ready_inputs(access, slot), !(access.topology().intrinsic_flow)(slot),
        child_bound(access, slot, cursor@),
        child == (access.topology().children)(slot.node)[cursor@ as int].node,
        -(cursor@ as int) * 0x8000_0000_0000_0000int <= current.0 <= (cursor@ as int) * 0x8000_0000_0000_0000int,
        cursor@ < 0x1_0000_0000,
    ensures (next.0 as int, next.1, next.2) == stack_row_progress::<A::Float>(stack_rows(access, slot)[cursor@ as int].unwrap(), estimate, (current.0 as int, current.1, current.2)),
        -(cursor@ as int + 1) * 0x8000_0000_0000_0000int <= next.0 <= (cursor@ as int + 1) * 0x8000_0000_0000_0000int,
    no_unwind
))]
fn scan_stack_child<A: IntrinsicRows>(
    access: &A, slot: Request<A::Id>, child: A::Id, estimate: Lu, current: (i128, Factor, bool),
    #[cfg(verus_keep_ghost)] cursor: Ghost<nat>,
) -> (i128, Factor, bool) {
    let (extent, free_frac, has_frac) = current;
    // A transformed child is an inflexible item (`stack_row`).
    let declaration = if access.transformed(child) { None }
        else { access.declaration(target(child, sizing_requests::across(slot.vertical, access.turned(child)), Kind::Regular)) };
    let [start, end] = A::margins(access.params(child), slot.axis());
    let margin = A::Float::add(start, end);
    #[cfg(verus_keep_ghost)]
    proof! { stack_row_at(access, slot, cursor@); }
    if let Some(Size::Frac(frac)) = declaration {
        let margin_units = A::Float::to_units(margin);
        #[cfg(verus_keep_ghost)]
        proof! { A::Float::units_bounded(margin); }
        let extent = extent + margin_units;
        let wanted = estimate.scale(frac);
        let minimum = intrinsic_bound(access, slot, child, Kind::Min, #[cfg(verus_keep_ghost)] cursor);
        let maximum = intrinsic_bound(access, slot, child, Kind::Max, #[cfg(verus_keep_ghost)] cursor);
        let allowed = clamp::<A::Float>(wanted, minimum, maximum);
        if A::Float::equal_numbers(allowed, wanted) { (extent, free_frac.add(frac), true) }
        else {
            let allowed_units = A::Float::to_units(allowed);
            #[cfg(verus_keep_ghost)]
            proof! { A::Float::units_bounded(allowed); }
            (extent + allowed_units, free_frac, true)
        }
    } else {
        let size = pre_grow(access, slot, child, #[cfg(verus_keep_ghost)] cursor);
        let footprint = add_margin::<A::Float>(size, margin);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(footprint == stack_row_extent::<A::Float>(stack_rows(access, slot)[cursor@ as int].unwrap()));
            A::Float::units_bounded(footprint);
        }
        (extent + A::Float::to_units(footprint), free_frac, has_frac)
    }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(next =>
    requires is_intrinsic(access, slot), ready_inputs(access, slot), !(access.topology().intrinsic_flow)(slot),
        child_bound(access, slot, cursor@),
        child == (access.topology().children)(slot.node)[cursor@ as int].node,
    ensures next == A::Float::maximum(extent, largest_row_extent::<A::Float>(stack_rows(access, slot)[cursor@ as int].unwrap(), free)),
    no_unwind
))]
fn scan_largest_child<A: IntrinsicRows>(
    access: &A, slot: Request<A::Id>, child: A::Id, free: bool, extent: Lu,
    #[cfg(verus_keep_ghost)] cursor: Ghost<nat>,
) -> Lu {
    let size = pre_grow(access, slot, child, #[cfg(verus_keep_ghost)] cursor);
    let size = if free { size } else {
        let [start, end] = A::margins(access.params(child), slot.axis());
        add_margin::<A::Float>(size, A::Float::add(start, end))
    };
    #[cfg(verus_keep_ghost)]
    proof! { stack_row_at(access, slot, cursor@); }
    A::Float::max(extent, size)
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(next =>
    requires is_intrinsic(access, slot), ready_inputs(access, slot), !(access.topology().intrinsic_flow)(slot),
        child_bound(access, slot, cursor@),
        child == (access.topology().children)(slot.node)[cursor@ as int].node,
    ensures next == A::Float::maximum(extent,
        grid_cell_extent::<A::Float>(stack_rows(access, slot)[cursor@ as int].unwrap(), tracks, spacing)),
    no_unwind
))]
fn scan_grid_child<A: IntrinsicRows>(
    access: &A, slot: Request<A::Id>, child: A::Id, tracks: Lu, spacing: Lu, extent: Lu,
    #[cfg(verus_keep_ghost)] cursor: Ghost<nat>,
) -> Lu {
    let axis = slot.axis();
    let span = *access.params(child).item.grid_span.component(axis);
    let span = A::Float::from_count(if span == 0 { 1 } else { span as u32 });
    let span = A::Float::min(span, A::Float::max(tracks, Lu::ONE));
    let [start, end] = A::margins(access.params(child), axis);
    let size = pre_grow(access, slot, child, #[cfg(verus_keep_ghost)] cursor);
    let footprint = add_margin::<A::Float>(size, A::Float::add(start, end));
    let gaps = A::Float::multiply(A::Float::subtract(span, Lu::ONE), spacing);
    let extent = A::Float::max(extent, A::Float::divide(A::Float::subtract(footprint, gaps), span));
    #[cfg(verus_keep_ghost)]
    proof! { stack_row_at(access, slot, cursor@); }
    extent
}

#[cfg_attr(debug_assertions, inline)]
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(scan =>
    requires is_intrinsic(access, slot), ready_inputs(access, slot), !(access.topology().intrinsic_flow)(slot),
    ensures no_in_flow_children(access, slot.node) ==> scan == (Lu::ZERO, Factor::ZERO, false),
        measure is Largest ==> {
            let rows = stack_rows(access, slot);
            scan == (largest_prefix::<A::Float>(rows, free_scan(measure), rows.len()), Factor::ZERO, false)
        },
        measure is Grid ==> {
            let rows = stack_rows(access, slot);
            let (tracks, spacing) = grid_scan(measure);
            scan == (grid_prefix::<A::Float>(rows, tracks, spacing, rows.len()), Factor::ZERO, false)
        },
    no_unwind
))]
pub(super) fn scan_extent<A: IntrinsicRows>(access: &A, slot: Request<A::Id>, measure: Extent) -> (Lu, Factor, bool) {
    let mut next = access.first_child(slot.node);
    let mut extent = Lu::ZERO;
    let free_frac = Factor::ZERO;
    let has_frac = false;
    #[cfg(verus_keep_ghost)]
    let mut cursor = start_children();
    #[cfg(verus_keep_ghost)]
    proof! {
        reveal(stack_prefix);
        reveal(largest_prefix);
        reveal(grid_prefix);
        stack_rows_count(access, slot);
    }
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant is_intrinsic(access, slot), ready_inputs(access, slot),
            !(access.topology().intrinsic_flow)(slot),
            cursor@ <= (access.topology().children)(slot.node).len(),
            next == sizing_requests::child_at((access.topology().children)(slot.node), cursor@),
            no_in_flow_children(access, slot.node) ==> extent == Lu::ZERO && free_frac == Factor::ZERO && !has_frac,
            stack_rows(access, slot).len() == (access.topology().children)(slot.node).len(),
            measure is Largest ==> (extent, free_frac, has_frac)
                == (largest_prefix::<A::Float>(stack_rows(access, slot), free_scan(measure), cursor@), Factor::ZERO, false),
            measure is Grid ==> {
                let (tracks, spacing) = grid_scan(measure);
                (extent, free_frac, has_frac)
                    == (grid_prefix::<A::Float>(stack_rows(access, slot), tracks, spacing, cursor@), Factor::ZERO, false)
            },
        ensures cursor@ == (access.topology().children)(slot.node).len(),
        decreases (access.topology().children)(slot.node).len() - cursor@,
    ))]
    while let Some(child) = next {
        let (following, in_flow) = access.child(slot.node, child);
        next = following;
        #[cfg(verus_keep_ghost)]
        proof! {
            let rows = (access.topology().children)(slot.node);
            assert(cursor@ < rows.len());
            assert(rows[cursor@ as int].node == child && rows[cursor@ as int].in_flow == in_flow);
        }
        if in_flow {
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(cursor@ < (access.topology().children)(slot.node).len());
                assert((access.topology().children)(slot.node)[cursor@ as int].in_flow);
            }

            match measure {
                Extent::Largest { free } => {
                    extent = scan_largest_child(access, slot, child, free, extent, #[cfg(verus_keep_ghost)] cursor);
                }
                Extent::Grid { tracks, spacing } => {
                    extent = scan_grid_child(access, slot, child, tracks, spacing, extent, #[cfg(verus_keep_ghost)] cursor);
                }
            }
        }
        #[cfg(verus_keep_ghost)]
        {
            proof! {
                if measure is Largest {
                    let ordered = stack_rows(access, slot);
                    stack_row_at(access, slot, cursor@);
                    assert(ordered[cursor@ as int].is_some() == in_flow);
                    largest_step::<A::Float>(ordered, free_scan(measure), cursor@);
                    assert(extent == largest_prefix::<A::Float>(ordered, free_scan(measure), cursor@ + 1));
                }
                if measure is Grid {
                    let ordered = stack_rows(access, slot);
                    let (tracks, spacing) = grid_scan(measure);
                    stack_row_at(access, slot, cursor@);
                    assert(ordered[cursor@ as int].is_some() == in_flow);
                    grid_step::<A::Float>(ordered, tracks, spacing, cursor@);
                    assert(extent == grid_prefix::<A::Float>(ordered, tracks, spacing, cursor@ + 1));
                }
            }
            cursor = step_child(cursor);
        }
    }
    (extent, free_frac, has_frac)
}

/// A stack's scan (`stack_prefix`): the fixed extent summed in layout units,
/// the free fraction and whether any row is a fraction.
#[cfg_attr(debug_assertions, inline)]
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(scan =>
    requires is_intrinsic(access, slot), ready_inputs(access, slot), !(access.topology().intrinsic_flow)(slot),
    ensures (scan.0 as int, scan.1, scan.2) == stack_prefix::<A::Float>(stack_rows(access, slot), estimate, stack_rows(access, slot).len()),
        no_in_flow_children(access, slot.node) ==> scan == (0i128, Factor::ZERO, false),
    no_unwind
))]
pub(super) fn scan_stack<A: IntrinsicRows>(access: &A, slot: Request<A::Id>, estimate: Lu) -> (i128, Factor, bool) {
    let mut next = access.first_child(slot.node);
    let mut extent = 0i128;
    let mut free_frac = Factor::ZERO;
    let mut has_frac = false;
    #[cfg(verus_keep_ghost)]
    let mut cursor = start_children();
    #[cfg(verus_keep_ghost)]
    proof! {
        reveal(stack_prefix);
        stack_rows_count(access, slot);
        access.children_bounded(slot.node);
    }
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant is_intrinsic(access, slot), ready_inputs(access, slot),
            !(access.topology().intrinsic_flow)(slot),
            cursor@ <= (access.topology().children)(slot.node).len(),
            (access.topology().children)(slot.node).len() <= 0xffff_ffff,
            next == sizing_requests::child_at((access.topology().children)(slot.node), cursor@),
            no_in_flow_children(access, slot.node) ==> extent == 0i128 && free_frac == Factor::ZERO && !has_frac,
            stack_rows(access, slot).len() == (access.topology().children)(slot.node).len(),
            (extent as int, free_frac, has_frac) == stack_prefix::<A::Float>(stack_rows(access, slot), estimate, cursor@),
            -(cursor@ as int) * 0x8000_0000_0000_0000int <= extent <= (cursor@ as int) * 0x8000_0000_0000_0000int,
        ensures cursor@ == (access.topology().children)(slot.node).len(),
        decreases (access.topology().children)(slot.node).len() - cursor@,
    ))]
    while let Some(child) = next {
        let (following, in_flow) = access.child(slot.node, child);
        next = following;
        #[cfg(verus_keep_ghost)]
        proof! {
            let rows = (access.topology().children)(slot.node);
            assert(cursor@ < rows.len());
            assert(rows[cursor@ as int].node == child && rows[cursor@ as int].in_flow == in_flow);
        }
        if in_flow {
            #[cfg(verus_keep_ghost)]
            proof! {
                assert((access.topology().children)(slot.node)[cursor@ as int].in_flow);
            }
            let progress = scan_stack_child(access, slot, child, estimate, (extent, free_frac, has_frac), #[cfg(verus_keep_ghost)] cursor);
            extent = progress.0;
            free_frac = progress.1;
            has_frac = progress.2;
        }
        #[cfg(verus_keep_ghost)]
        {
            proof! {
                let ordered = stack_rows(access, slot);
                stack_row_at(access, slot, cursor@);
                assert(ordered[cursor@ as int].is_some() == in_flow);
                stack_step::<A::Float>(ordered, estimate, cursor@);
                assert((extent as int, free_frac, has_frac) == stack_prefix::<A::Float>(ordered, estimate, cursor@ + 1));
            }
            cursor = step_child(cursor);
        }
    }
    (extent, free_frac, has_frac)
}

/// One in-flow child of a lanes grid: its extent with margins, and its span
/// across the lanes.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    requires is_intrinsic(access, slot), ready_inputs(access, slot), !(access.topology().intrinsic_flow)(slot),
        child_bound(access, slot, cursor@),
        child == (access.topology().children)(slot.node)[cursor@ as int].node,
    ensures out.0 == largest_row_extent::<A::Float>(stack_rows(access, slot)[cursor@ as int].unwrap(), false),
        out.1 == stack_rows(access, slot)[cursor@ as int].unwrap().other_span,
    no_unwind
))]
fn lane_child<A: IntrinsicRows>(
    access: &A, slot: Request<A::Id>, child: A::Id,
    #[cfg(verus_keep_ghost)] cursor: Ghost<nat>,
) -> (Lu, u16) {
    let axis = slot.axis();
    let span = *access.params(child).item.grid_span.component(axis.other());
    let [start, end] = A::margins(access.params(child), axis);
    let size = pre_grow(access, slot, child, #[cfg(verus_keep_ghost)] cursor);
    let footprint = add_margin::<A::Float>(size, A::Float::add(start, end));
    #[cfg(verus_keep_ghost)]
    proof! { stack_row_at(access, slot, cursor@); }
    (footprint, span)
}

/// A lanes grid's cross extent: its in-flow children in order through the
/// lanes kernel (`crate::lanes`), as placement runs it over final sizes.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(height =>
    requires is_intrinsic(access, slot), ready_inputs(access, slot), !(access.topology().intrinsic_flow)(slot),
    ensures height == lanes_value(access, slot, spacing),
    no_unwind
))]
pub(super) fn scan_lanes<A: IntrinsicRows>(access: &A, slot: Request<A::Id>, spacing: Lu) -> Lu {
    let tracks = grid_tracks(access, target(slot.node, !slot.vertical, Kind::Final));
    let mut lanes = crate::lanes::lanes_for::<A::Float, Fl<A::Float>>(tracks);
    let mut next = access.first_child(slot.node);
    #[cfg(verus_keep_ghost)]
    let mut cursor = start_children();
    #[cfg(verus_keep_ghost)]
    proof! {
        reveal(lanes_prefix);
        stack_rows_count(access, slot);
    }
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant is_intrinsic(access, slot), ready_inputs(access, slot),
            !(access.topology().intrinsic_flow)(slot),
            cursor@ <= (access.topology().children)(slot.node).len(),
            next == sizing_requests::child_at((access.topology().children)(slot.node), cursor@),
            stack_rows(access, slot).len() == (access.topology().children)(slot.node).len(),
            lanes.count as nat == crate::lanes::lane_count::<A::Float>(tracks),
            1 <= lanes.count <= crate::lanes::MAX_LANES,
            (lanes.tops@, lanes.placed) == lanes_prefix::<A::Float>(stack_rows(access, slot), lanes.count as nat, spacing, cursor@),
        ensures cursor@ == (access.topology().children)(slot.node).len(),
        decreases (access.topology().children)(slot.node).len() - cursor@,
    ))]
    while let Some(child) = next {
        let (following, in_flow) = access.child(slot.node, child);
        next = following;
        #[cfg(verus_keep_ghost)]
        proof! {
            let rows = (access.topology().children)(slot.node);
            assert(cursor@ < rows.len());
            assert(rows[cursor@ as int].node == child && rows[cursor@ as int].in_flow == in_flow);
            stack_row_at(access, slot, cursor@);
        }
        if in_flow {
            let (extent, span) = lane_child(access, slot, child, #[cfg(verus_keep_ghost)] cursor);
            lanes.place(fl(extent), span, fl(spacing));
        }
        #[cfg(verus_keep_ghost)]
        {
            proof! {
                let ordered = stack_rows(access, slot);
                assert(ordered[cursor@ as int].is_some() == in_flow);
                lanes_step_lemma::<A::Float>(ordered, lanes.count as nat, spacing, cursor@);
            }
            cursor = step_child(cursor);
        }
    }
    lanes.height(fl(spacing)).0
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
/// 0.999.
const MAX_FIT_STACK_FRAC: Factor = crate::units::Factor(65470);
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const MAX_FIT_STACK_STEPS: usize = 64;
#[cfg_attr(verus_keep_ghost, verus_verify)]
/// One part in 2^16.
const FIT_STACK_EPSILON: Factor = crate::units::Factor(1);

#[cfg(verus_keep_ghost)]
verus! {

spec fn fit_iteration<F: FrameFloat>(
    scan: (int, Factor, bool), estimate: Lu, overflow: bool,
) -> ((Lu, bool), bool) {
    let (units, free_frac, has_frac) = scan;
    let fixed = F::of_units(units);
    if !has_frac { ((fixed, false), true) } else {
        let within = free_frac.0 <= MAX_FIT_STACK_FRAC.0;
        let next = if within { crate::units::unscaled(fixed, crate::units::factor_difference(Factor::ONE, free_frac)) } else { fixed };
        let settled = F::at_most(F::magnitude(F::difference(next, estimate)),
            crate::units::scaled(F::maximum(F::magnitude(next), Lu::ONE), FIT_STACK_EPSILON));
        ((next, overflow || !within), settled)
    }
}

#[verifier::opaque]
pub(crate) closed spec fn fit_stack_recipe<F: FrameFloat>(
    rows: Seq<Option<StackRow>>, estimate: Lu, overflow: bool, remaining: nat,
) -> (Lu, bool)
    decreases remaining,
{
    if remaining == 0 {
        (estimate, overflow)
    } else {
        let scan = stack_prefix::<F>(rows, estimate, rows.len());
        let (next, settled) = fit_iteration::<F>(scan, estimate, overflow);
        if settled { next }
        else { fit_stack_recipe::<F>(rows, next.0, next.1, (remaining - 1) as nat) }
    }
}

proof fn fit_done<F: FrameFloat>(rows: Seq<Option<StackRow>>, estimate: Lu, overflow: bool)
    ensures fit_stack_recipe::<F>(rows, estimate, overflow, 0) == (estimate, overflow),
{ reveal(fit_stack_recipe); }

proof fn fit_next<F: FrameFloat>(
    rows: Seq<Option<StackRow>>, estimate: Lu, overflow: bool, remaining: nat, scan: (int, Factor, bool),
)
    requires remaining > 0, scan == stack_prefix::<F>(rows, estimate, rows.len()),
    ensures fit_stack_recipe::<F>(rows, estimate, overflow, remaining) == {
        let (next, settled) = fit_iteration::<F>(scan, estimate, overflow);
        if settled { next }
        else { fit_stack_recipe::<F>(rows, next.0, next.1, (remaining - 1) as nat) }
    },
{ reveal(fit_stack_recipe); }

fn initial_stack_fit<A: FinishModel>(access: &A, slot: Request<A::Id>) -> (program: Ghost<(Lu, bool)>)
    ensures program@ == fit_stack_recipe::<A::Float>(stack_rows(access, slot), Lu::ZERO, false, MAX_FIT_STACK_STEPS as nat),
    no_unwind
{
    Ghost(fit_stack_recipe::<A::Float>(stack_rows(access, slot), Lu::ZERO, false, MAX_FIT_STACK_STEPS as nat))
}

}

#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(value =>
    requires is_intrinsic(old(access), slot), ready_inputs(old(access), slot), !(old(access).topology().intrinsic_flow)(slot),
    ensures final(access).topology() == old(access).topology(), final(access).ready() == old(access).ready(),
        measurement_inputs_stable(old(access), final(access)),
        final(access).finish_child_count(slot.node) == old(access).finish_child_count(slot.node),
        final(access).measurement_requests() == old(access).measurement_requests(),
        final(access).wrap_effects() == old(access).wrap_effects(),
        ({
            let result = fit_stack_recipe::<A::Float>(stack_rows(old(access), slot), Lu::ZERO, false, MAX_FIT_STACK_STEPS as nat);
            &&& value == result.0
            &&& final(access).finish_effects() == if result.1 {
                old(access).finish_effects().push(FinishEffect::Warning(slot, Warning::ImpossibleFracChildren))
            } else { old(access).finish_effects() }
        }),
    no_unwind
))]
pub(super) fn fit_stack<A: IntrinsicRows>(access: &mut A, slot: Request<A::Id>) -> Lu {
    // A summed stack without fractions: its fixed extent is the fit.
    if let Some(units) = access.stack_units(slot) {
        #[cfg(verus_keep_ghost)]
        proof! {
            let rows = stack_rows(access, slot);
            fit_next::<A::Float>(rows, Lu::ZERO, false, MAX_FIT_STACK_STEPS as nat, (units as int, Factor::ZERO, false));
        }
        return A::Float::from_units(units);
    }
    let mut estimate = Lu::ZERO;
    let mut overflow = false;
    let mut step = 0usize;
    #[cfg(verus_keep_ghost)]
    let program = initial_stack_fit(access, slot);
    #[cfg_attr(verus_keep_ghost, verifier::loop_isolation(false))]
    #[cfg_attr(verus_keep_ghost, verifier::allow_complex_invariants)]
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant_except_break step <= MAX_FIT_STACK_STEPS, access.topology() == old(access).topology(),
            access.ready() == old(access).ready(), is_intrinsic(access, slot),
            ready_inputs(access, slot), !(access.topology().intrinsic_flow)(slot),
            *access == *old(access),
            program@ == fit_stack_recipe::<A::Float>(stack_rows(access, slot), estimate, overflow,
                (MAX_FIT_STACK_STEPS - step) as nat),
        ensures *access == *old(access), program@ == (estimate, overflow),
        decreases MAX_FIT_STACK_STEPS - step,
    ))]
    loop {
        if step == MAX_FIT_STACK_STEPS {
            #[cfg(verus_keep_ghost)]
            proof! { fit_done::<A::Float>(stack_rows(access, slot), estimate, overflow); }
            break;
        }
        let scan = scan_stack(access, slot, estimate);
        let (units, free_frac, has_frac) = scan;
        let fixed = A::Float::from_units(units);
        #[cfg(verus_keep_ghost)]
        proof! {
            fit_next::<A::Float>(stack_rows(access, slot), estimate, overflow, (MAX_FIT_STACK_STEPS - step) as nat, (scan.0 as int, scan.1, scan.2));
        }
        if !has_frac { return fixed; }
        let next = if free_frac.0 <= MAX_FIT_STACK_FRAC.0 {
            fixed.unscale(Factor::ONE.sub(free_frac))
        } else {
            overflow = true;
            fixed
        };
        let settled = A::Float::less_or_equal(
            A::Float::absolute(A::Float::subtract(next, estimate)),
            A::Float::max(A::Float::absolute(next), Lu::ONE).scale(FIT_STACK_EPSILON),
        );
        estimate = next;
        if settled { break; }
        step += 1;
    }
    if overflow { access.warn(slot, Warning::ImpossibleFracChildren); }
    estimate
}

#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(value =>
    requires is_intrinsic(old(access), slot), ready_inputs(old(access), slot),
    ensures final(access).topology() == old(access).topology(), final(access).ready() == old(access).ready(),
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
pub(super) fn fit_content<A: IntrinsicRows>(access: &mut A, slot: Request<A::Id>) -> Lu {
    let layout = access.intrinsic_layout(slot);
    #[cfg(verus_keep_ghost)]
    proof! {
        if intrinsic_tracks_need_other(slot, layout) { intrinsic_constraint_is_ready(access, slot); }
        crate::arrangement::arranged_is_of(layout);
        stack_rows_count(access, slot);
        if no_in_flow_children(access, slot.node) {
            largest_without_flow(access, slot, true, stack_rows(access, slot).len());
        }
    }
    // The node's arrangement gives its children's extent and gaps; a
    // sequence across its lines reads what its Flow measured.
    let (children, gaps) = if crate::arrangement::layout_reads_of(&layout, Phase::Intrinsic, slot.vertical).line {
        (read_own_flow(access, slot), Lu::ZERO)
    } else {
        arranged(&layout).content(access, slot)
    };
    #[cfg(verus_keep_ghost)]
    proof! {
        let effects = old(access).finish_effects();
        assert(effects + Seq::<FinishEffect<A::Id>>::empty() =~= effects);
        assert(effects + seq![FinishEffect::Warning(slot, Warning::ImpossibleFracChildren)]
            =~= effects.push(FinishEffect::Warning(slot, Warning::ImpossibleFracChildren)));
    }
    intrinsic_content(access, slot, children, gaps)
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(value =>
    requires is_intrinsic(access, slot), ready_inputs(access, slot), (access.topology().intrinsic_flow)(slot),
    ensures value == intrinsic_flow_word(access, slot),
    no_unwind
))]
fn read_own_flow<A: IntrinsicRows>(access: &A, slot: Request<A::Id>) -> Lu {
    let flow = target(slot.node, slot.vertical, Kind::Flow);
    #[cfg(verus_keep_ghost)]
    proof! {
        let deps = sizing_requests::inputs(access.topology(), slot);
        assert(deps.len() > 0 && deps[0] == flow);
        read_dependency(access, slot, flow);
    }
    read(access, flow)
}

#[cfg(verus_keep_ghost)]
verus! {
/// Two runs agree on what a child's stack row reads along `vertical`: its
/// layout, its flag bits, and its declared non-flex Regular, Min and Max
/// words.
pub(crate) open spec fn child_row_data<A: FinishModel + ?Sized>(a: &A, b: &A, child: A::Id, vertical: bool) -> bool {
    &&& super::same_fields(a.finish_layout(child), b.finish_layout(child))
    // A transformed child: its two local Finals, the footprint's inputs.
    &&& (a.topology().transformed)(child) && !sizing_requests::local_reads_parent(a.topology(), child) ==> {
        &&& a.finish_values(child)[key(target(child, false, Kind::Final)).1 as int] == b.finish_values(child)[key(target(child, false, Kind::Final)).1 as int]
        &&& a.finish_values(child)[key(target(child, true, Kind::Final)).1 as int] == b.finish_values(child)[key(target(child, true, Kind::Final)).1 as int]
    }
    &&& !(a.topology().transformed)(child) ==> forall|kind: Kind| (kind is Regular || kind is Min || kind is Max)
        && #[trigger] child_declaration(a, target(child, vertical, kind)) is Some
        && !child_declaration(a, target(child, vertical, kind)).unwrap().is_flex()
        ==> a.finish_values(child)[key(target(child, vertical, kind)).1 as int]
            == b.finish_values(child)[key(target(child, vertical, kind)).1 as int]
}

/// A node's stack rows are local to its in-flow children's row data.
pub(crate) proof fn stack_rows_local<A: FinishModel>(a: &A, b: &A, slot: Request<A::Id>)
    requires
        a.topology() == b.topology(),
        min_content_slot(a, slot) == min_content_slot(b, slot),
        forall|j: int| 0 <= j < (a.topology().children)(slot.node).len()
            && (#[trigger] (a.topology().children)(slot.node)[j]).in_flow
            ==> child_row_data(a, b, (a.topology().children)(slot.node)[j].node,
                child_vertical(a, slot.vertical, (a.topology().children)(slot.node)[j].node)),
    ensures stack_rows(a, slot) == stack_rows(b, slot),
{
    reveal(stack_rows);
    let children = (a.topology().children)(slot.node);
    assert forall|j: int| 0 <= j < children.len() implies stack_rows(a, slot)[j] == stack_rows(b, slot)[j] by {
        let child = children[j];
        if child.in_flow && (a.topology().transformed)(child.node) {
            let c = child.node;
            let v = child_vertical(a, slot.vertical, c);
            assert(child_row_data(a, b, c, v));
            assert(transformed_row(a, c, slot.vertical) == transformed_row(b, c, slot.vertical));
        } else if child.in_flow {
            let c = child.node;
            let v = child_vertical(a, slot.vertical, c);
            assert(child_vertical(b, slot.vertical, c) == v);
            assert(child_row_data(a, b, c, v));
            let regular = target(c, v, Kind::Regular);
            sizing_requests::regular_is_present(a.finish_layout(c), v);
            assert(child_declaration(a, regular) == child_declaration(b, regular));
            assert(child_declaration(a, regular) is Some);
            assert(pre_grow_input(a, regular) == pre_grow_input(b, regular));
            let min = target(c, v, Kind::Min);
            let max = target(c, v, Kind::Max);
            assert(child_declaration(a, min) == child_declaration(b, min));
            assert(row_input(a, slot, c) == row_input(b, slot, c));
            assert(child_declaration(a, max) == child_declaration(b, max));
            assert(pre_grow_bound(a, min) == pre_grow_bound(b, min));
            assert(pre_grow_bound(a, max) == pre_grow_bound(b, max));
        }
    }
    assert(stack_rows(a, slot) =~= stack_rows(b, slot));
}

/// A node's own content extent reads its layout, its measurements, and its
/// opposite Final only when its text or content measure reads that axis.
pub(crate) proof fn own_extent_local<A: FinishModel + IntrinsicOracle<A::Id>>(a: &A, b: &A, slot: Request<A::Id>)
    requires
        super::same_fields(a.finish_layout(slot.node), b.finish_layout(slot.node)),
        forall|req: MeasureRequest| #[trigger] (a.measurement())(slot.node, req) == (b.measurement())(slot.node, req),
        a.topology() == b.topology(),
        a.finish_layout(slot.node).intrinsic_reads_other_axis(slot.axis()) ==> {
            let opposite = sizing_requests::constraint_source(a.topology(), slot);
            a.finish_values(slot.node)[key(opposite).1 as int] == b.finish_values(slot.node)[key(opposite).1 as int]
        },
    ensures own_extent(a, slot) == own_extent(b, slot),
{
    let params = a.finish_layout(slot.node);
    if !(params.measure.text is None) && params.text_wraps_on(slot.axis()) {
        assert(opposite_content(a, slot) == opposite_content(b, slot));
    }
    assert(text_request(a, slot) == text_request(b, slot));
    if !(params.measure.custom is None) {
        if params.measure.custom.reads_other_axis(slot.axis()) {
            assert(opposite_content(a, slot) == opposite_content(b, slot));
        }
        assert(canonical_request(a, slot) == canonical_request(b, slot));
    }
}

// The aggregates of the grammar (`docs/history/FRAMEWORK.md` §4.2): a stack's content size
// along its axis is the fold by addition of its in-flow children's extents
// (when none is a fraction), and the largest one across its axis or in a free
// container is the fold by maximum. The order of the fold is the children's,
// as the kernels compute it.

/// The extents the first `end` rows of a stack contribute, in order.
pub(crate) open spec fn stack_contributions<F: FrameFloat>(rows: Seq<Option<StackRow>>, end: nat) -> Seq<int>
    decreases end,
{
    if end == 0 { Seq::empty() } else {
        let before = stack_contributions::<F>(rows, (end - 1) as nat);
        match rows[end - 1] { Some(row) => before.push(F::units(stack_row_extent::<F>(row))), None => before }
    }
}

/// What the first `end` rows contribute to a largest-extent scan, in order.
pub(crate) open spec fn largest_contributions<F: FrameFloat>(rows: Seq<Option<StackRow>>, free: bool, end: nat) -> Seq<Lu>
    decreases end,
{
    if end == 0 { Seq::empty() } else {
        let before = largest_contributions::<F>(rows, free, (end - 1) as nat);
        match rows[end - 1] { Some(row) => before.push(largest_row_extent::<F>(row, free)), None => before }
    }
}

pub(crate) open spec fn no_fractions(rows: Seq<Option<StackRow>>, end: nat) -> bool {
    forall |i: int| 0 <= i < end ==> (#[trigger] rows[i]) is Some ==> rows[i].unwrap().fraction is None
}

/// Addition of units: a monoid (`units_add_is_monoid`), so the sum may be
/// regrouped.
pub(crate) open spec fn sum_fold() -> crate::attribute_grammar::Monoid<int> {
    crate::attribute_grammar::Monoid { zero: 0int, op: |a: int, b: int| a + b }
}

pub(crate) proof fn units_add_is_monoid()
    ensures crate::attribute_grammar::is_monoid(sum_fold()),
{}

pub(crate) open spec fn max_fold<F: FrameFloat>() -> crate::attribute_grammar::Monoid<Lu> {
    crate::attribute_grammar::Monoid { zero: Lu::ZERO, op: |a: Lu, b: Lu| F::maximum(a, b) }
}

/// A stack without fractions sums its children's extents in units.
pub(crate) proof fn stack_prefix_is_sum_fold<F: FrameFloat>(rows: Seq<Option<StackRow>>, estimate: Lu, end: nat)
    requires end <= rows.len(), no_fractions(rows, end),
    ensures stack_prefix::<F>(rows, estimate, end).0 == crate::attribute_grammar::fold(sum_fold(), stack_contributions::<F>(rows, end)),
    decreases end,
{
    reveal(stack_prefix);
    if end > 0 {
        let m = (end - 1) as nat;
        stack_prefix_is_sum_fold::<F>(rows, estimate, m);
        let before = stack_contributions::<F>(rows, m);
        match rows[m as int] {
            Some(row) => {
                assert(row.fraction is None);
                assert(before.push(F::units(stack_row_extent::<F>(row))).drop_last() =~= before);
            }
            None => {}
        }
    }
}

/// A largest-extent scan is the fold by maximum of its rows' extents.
pub(crate) proof fn largest_prefix_is_max_fold<F: FrameFloat>(rows: Seq<Option<StackRow>>, free: bool, end: nat)
    requires end <= rows.len(),
    ensures largest_prefix::<F>(rows, free, end) == crate::attribute_grammar::fold(max_fold::<F>(), largest_contributions::<F>(rows, free, end)),
    decreases end,
{
    reveal(largest_prefix);
    if end > 0 {
        let m = (end - 1) as nat;
        largest_prefix_is_max_fold::<F>(rows, free, m);
        match rows[m as int] {
            Some(row) => {
                let before = largest_contributions::<F>(rows, free, m);
                assert(before.push(largest_row_extent::<F>(row, free)).drop_last() =~= before);
            }
            None => {}
        }
    }
}

pub(crate) open spec fn plain_sequence(layout: ChildrenLayout) -> bool {
    match layout { ChildrenLayout::Sequence { lines: None, .. } => true, _ => false }
}

pub(crate) open spec fn wrapping_sequence(layout: ChildrenLayout) -> bool {
    match layout { ChildrenLayout::Sequence { lines: Some(_), .. } => true, _ => false }
}

/// The label matches the kernel: a stack slot sums, a largest-extent slot
/// takes the maximum (or breaks lines, for a wrap's min-content).
pub(crate) proof fn aggregates_label_the_kernels<A: FinishModel + ?Sized>(access: &A, slot: Request<A::Id>)
    ensures
        stack_intrinsic(access, slot) && plain_sequence(access.finish_layout(slot.node).layout.arrangement)
            ==> crate::arrangement::content_aggregate(access.finish_layout(slot.node).layout.arrangement, slot.vertical) == crate::arrangement::Aggregate::Sum,
        largest_intrinsic(access, slot) && !wrapping_sequence(access.finish_layout(slot.node).layout.arrangement)
            ==> crate::arrangement::content_aggregate(access.finish_layout(slot.node).layout.arrangement, slot.vertical) == crate::arrangement::Aggregate::Max,
{
}
} // verus!
