//! The arrangements' sizing phases (`LAYOUT.md` §2.2).
//!
//! Each arrangement gives, for its Allocate phase, an in-flow child's budget
//! from its parent's box, says what that reads, and proves it reads nothing
//! else (`budget_local`). The finishers call `Arranged`, which hands the
//! phase to the layout's arrangement: the one match on the layout. Finish
//! locality (`sizing_finish::parent_locality`) is then a theorem over the
//! interface, with the obligation each arrangement discharges here.
#![allow(unexpected_cfgs)]

#[allow(unused_imports)]
use crate::units::Num;
use super::*;
use crate::arrangement::{Arranged, Arrangement, Grid, Overlay, Sequence};
#[cfg(verus_keep_ghost)]
use crate::arrangement::ArrangementModel;

#[cfg(verus_keep_ghost)]
verus! {

/// An arrangement's sizing phases, logically.
pub(crate) trait SizingModel: ArrangementModel {
    /// An in-flow child's budget along `slot`'s axis, the slot on its
    /// parent's axis, from the parent's content extent there, `inner`.
    spec fn budget_value<A: FinishModel + ?Sized>(&self, access: &A, slot: Request<A::Id>, parent: A::Id, inner: Num) -> Num;

    /// What the budget reads besides the two nodes' parameters and the
    /// parent's Final along the axis: state the parent's producers wrote.
    spec fn same_budget_reads<A: FinishModel>(&self, a: &A, b: &A, slot: Request<A::Id>, parent: A::Id) -> bool;

    /// The arrangement's obligation: its budget reads nothing else.
    proof fn budget_local<A: FinishModel>(&self, a: &A, b: &A, slot: Request<A::Id>, parent: A::Id, inner: Num)
        requires
            super::scalar_fields(a.finish_layout(slot.node)) == super::scalar_fields(b.finish_layout(slot.node)),
            super::same_fields(a.finish_layout(parent), b.finish_layout(parent)),
            a.finish_values(parent)[key(target(parent, slot.vertical, Kind::Final)).1 as int]
                == b.finish_values(parent)[key(target(parent, slot.vertical, Kind::Final)).1 as int],
            self.same_budget_reads(a, b, slot, parent),
        ensures self.budget_value(a, slot, parent, inner) == self.budget_value(b, slot, parent, inner);

    /// Its second obligation: those reads are data and state the scheduler
    /// tracks for the child's slot (`same_scalar_data`: its scalar fields
    /// and its parent's, and `same_state`), `slot` being
    /// the dispatcher's.
    proof fn budget_reads_tracked<A: FinishModel>(&self, a: &A, b: &A, slot: Request<A::Id>, parent: A::Id)
        requires
            super::same_scalar_data(a, b, slot), same_state(a, b, slot),
            (a.topology().parent)(slot.node) == Some(parent),
            self.of(a.finish_layout(parent).children_layout),
        ensures self.same_budget_reads(a, b, parent_slot(a, slot), parent);

    /// Intrinsic: the extent the node's children give along `slot`'s axis
    /// from their contributions (`stack_rows`), and the gaps to add.
    spec fn content_value<A: FinishModel + ?Sized>(&self, access: &A, slot: Request<A::Id>) -> (Num, Num);

    /// The warnings the phase raises.
    spec fn content_warnings<A: FinishModel + ?Sized>(&self, access: &A, slot: Request<A::Id>) -> Seq<FinishEffect<A::Id>>;

    /// What the content reads besides the node's parameters and its
    /// children's contributions.
    spec fn same_content_reads<A: FinishModel>(&self, a: &A, b: &A, slot: Request<A::Id>) -> bool;

    /// The obligation: its content reads nothing else.
    proof fn content_local<A: FinishModel>(&self, a: &A, b: &A, slot: Request<A::Id>)
        requires
            super::same_fields(a.finish_layout(slot.node), b.finish_layout(slot.node)),
            stack_rows(a, slot) == stack_rows(b, slot),
            self.same_content_reads(a, b, slot),
        ensures
            self.content_value(a, slot) == self.content_value(b, slot),
            self.content_warnings(a, slot) == self.content_warnings(b, slot);

    /// And those reads are tracked for the node's slot: its data and state,
    /// its child count and its in-flow children's parameters.
    proof fn content_reads_tracked<A: FinishModel>(&self, a: &A, b: &A, slot: Request<A::Id>)
        requires
            same_data(a, b, slot), same_state(a, b, slot),
            a.finish_child_count(slot.node) == b.finish_child_count(slot.node),
            super::flow_fields(a, slot.node) == super::flow_fields(b, slot.node),
        ensures self.same_content_reads(a, b, slot);

    /// Finish: what the node's Final along `slot`'s axis leaves for its
    /// children to read, as the effects it raises once published.
    spec fn finishing<A: FinishModel + ?Sized>(&self, access: &A, slot: Request<A::Id>) -> Seq<FinishEffect<A::Id>>;
}

/// Whether a sequence's content along `slot`'s axis is its items' sum: along
/// its axis, unless it wraps and each item can take a line of its own.
pub(crate) open spec fn sums<A: FinishModel + ?Sized>(sequence: Sequence, access: &A, slot: Request<A::Id>) -> bool {
    sequence.axis.index() == slot.axis().index() && (sequence.lines is None || !intrinsic::min_content_slot(access, slot))
}

/// An overlay's child has the whole content box.
impl SizingModel for Overlay {
    open spec fn budget_value<A: FinishModel + ?Sized>(&self, access: &A, slot: Request<A::Id>, parent: A::Id, inner: Num) -> Num {
        inner
    }

    open spec fn same_budget_reads<A: FinishModel>(&self, a: &A, b: &A, slot: Request<A::Id>, parent: A::Id) -> bool {
        true
    }

    proof fn budget_local<A: FinishModel>(&self, a: &A, b: &A, slot: Request<A::Id>, parent: A::Id, inner: Num) {
    }

    proof fn budget_reads_tracked<A: FinishModel>(&self, a: &A, b: &A, slot: Request<A::Id>, parent: A::Id) {
    }

    /// Its largest child, margins aside.
    open spec fn content_value<A: FinishModel + ?Sized>(&self, access: &A, slot: Request<A::Id>) -> (Num, Num) {
        let rows = stack_rows(access, slot);
        (intrinsic::largest_prefix::<A::Float>(rows, true, rows.len()), Num::ZERO)
    }

    open spec fn content_warnings<A: FinishModel + ?Sized>(&self, access: &A, slot: Request<A::Id>) -> Seq<FinishEffect<A::Id>> {
        Seq::empty()
    }

    open spec fn same_content_reads<A: FinishModel>(&self, a: &A, b: &A, slot: Request<A::Id>) -> bool {
        true
    }

    proof fn content_local<A: FinishModel>(&self, a: &A, b: &A, slot: Request<A::Id>) {
    }

    proof fn content_reads_tracked<A: FinishModel>(&self, a: &A, b: &A, slot: Request<A::Id>) {
    }

    open spec fn finishing<A: FinishModel + ?Sized>(&self, access: &A, slot: Request<A::Id>) -> Seq<FinishEffect<A::Id>> {
        Seq::empty()
    }
}

/// A sequence's child: along a single line, the extent less the gaps;
/// across it, the content box, or the middle-item region under per-item
/// corner avoidance (`middle_item`). A wrapping sequence's child takes its
/// line's extent across, which the driver reads (`Reads::line`).
impl SizingModel for Sequence {
    open spec fn budget_value<A: FinishModel + ?Sized>(&self, access: &A, slot: Request<A::Id>, parent: A::Id, inner: Num) -> Num {
        if self.lines is None && self.axis.index() == slot.axis().index() {
            A::Float::maximum(A::Float::difference(inner, declared_gaps(access, parent, slot.axis())), Num::ZERO)
        } else if middle_item(access, slot, parent) {
            item_extent(access, slot, parent)
        } else {
            inner
        }
    }

    open spec fn same_budget_reads<A: FinishModel>(&self, a: &A, b: &A, slot: Request<A::Id>, parent: A::Id) -> bool {
        // Whether it is a middle item: its siblings' margins and its place among them.
        &&& middle_item(a, slot, parent) == middle_item(b, slot, parent)
        // The gap count.
        &&& a.finish_child_count(parent) == b.finish_child_count(parent)
    }

    proof fn budget_local<A: FinishModel>(&self, a: &A, b: &A, slot: Request<A::Id>, parent: A::Id, inner: Num) {
        assert(declared_gaps(a, parent, slot.axis()) == declared_gaps(b, parent, slot.axis()));
    }

    proof fn budget_reads_tracked<A: FinishModel>(&self, a: &A, b: &A, slot: Request<A::Id>, parent: A::Id) {
        let ps = parent_slot(a, slot);
        assert(super::same_fields(a.finish_layout(parent), b.finish_layout(parent)));
        assert(super::finish_fields(a.finish_layout(parent)).containment == super::finish_fields(b.finish_layout(parent)).containment);
        assert(super::finish_fields(a.finish_layout(slot.node)).free_placement == super::finish_fields(b.finish_layout(slot.node)).free_placement);
        if a.finish_layout(parent).containment is AvoidCornersPerItem {
            super::flow_fields_reads(a, b, parent);
        }
        assert(middle_item(a, ps, parent) == middle_item(b, ps, parent));
    }

    /// Along its axis, its items' sum with fractions resolved
    /// (`fit_stack_recipe`) and the gaps between them; otherwise its largest
    /// item with its margins.
    open spec fn content_value<A: FinishModel + ?Sized>(&self, access: &A, slot: Request<A::Id>) -> (Num, Num) {
        let rows = stack_rows(access, slot);
        if sums(*self, access, slot) {
            (intrinsic::fit_stack_recipe::<A::Float>(rows, Num::ZERO, false, intrinsic::MAX_FIT_STACK_STEPS as nat).0,
                content_gaps(access, slot.node, slot.axis()))
        } else {
            (intrinsic::largest_prefix::<A::Float>(rows, false, rows.len()), Num::ZERO)
        }
    }

    open spec fn content_warnings<A: FinishModel + ?Sized>(&self, access: &A, slot: Request<A::Id>) -> Seq<FinishEffect<A::Id>> {
        if sums(*self, access, slot) { stack_intrinsic_warnings(access, slot) } else { Seq::empty() }
    }

    open spec fn same_content_reads<A: FinishModel>(&self, a: &A, b: &A, slot: Request<A::Id>) -> bool {
        // The gaps: the count, and what contour spacing saves.
        content_gaps(a, slot.node, slot.axis()) == content_gaps(b, slot.node, slot.axis())
    }

    proof fn content_local<A: FinishModel>(&self, a: &A, b: &A, slot: Request<A::Id>) {
    }

    proof fn content_reads_tracked<A: FinishModel>(&self, a: &A, b: &A, slot: Request<A::Id>) {
        super::content_gaps_local(a, b, slot.node, slot.axis());
    }

    /// Its lines and shares are slots of their own (Flow, EvenShare).
    open spec fn finishing<A: FinishModel + ?Sized>(&self, access: &A, slot: Request<A::Id>) -> Seq<FinishEffect<A::Id>> {
        Seq::empty()
    }
}

/// A grid's child: the tracks it spans, from whichever sizes them on the
/// axis (its items, a template, the parent's tracks for a subgrid, the row
/// template, or equal tracks), extended toward the box sides in a per-cell
/// grid (`extended`).
impl<'a> SizingModel for Grid<'a> {
    open spec fn budget_value<A: FinishModel + ?Sized>(&self, access: &A, slot: Request<A::Id>, parent: A::Id, inner: Num) -> Num {
        let params = access.finish_layout(slot.node);
        let span = if slot.vertical { params.grid_span.y } else { params.grid_span.x };
        let spacing = if slot.vertical { self.spacing_y } else { self.spacing_x };
        let along = self.main_axis.index() == slot.axis().index();
        // Tracks sized by their items: the extent its Final sized.
        if crate::grid_content::sized_axis::<A::Float>(access.finish_layout(parent), slot.vertical) {
            access.finish_track_span(parent, slot.vertical, grid_track_of(access, slot.node, self.main_axis, slot.vertical), span)
        } else {
            match *self.columns {
                MainAxisCellSize::Tracks(template) if along =>
                    extended(access, slot, parent,
                        crate::grid_template::span_extent::<A::Float>(template, inner, A::Float::length_value(spacing), access.finish_grid_column(slot.node), span), None),
                MainAxisCellSize::Subgrid if along => {
                    let (template, spacing) = subgrid_tracks(access, parent);
                    crate::grid_template::span_extent::<A::Float>(template, inner, spacing, access.finish_grid_column(slot.node), span)
                },
                // Its parent's rows, for a subgrid across its main axis. Lanes
                // have no rows: neither these nor a row template apply.
                _ if !along && !self.lanes && access.finish_layout(parent).subgrid_rows => {
                    let (template, spacing) = subgrid_rows_tracks(access, parent);
                    crate::grid_template::span_extent::<A::Float>(template, inner, spacing, access.finish_grid_row(slot.node), span)
                },
                // A row template across the main axis: the rows the child
                // spans from its assigned row.
                _ if !along && !self.lanes && access.finish_layout(parent).grid_rows is Some =>
                    extended(access, slot, parent, crate::grid_template::span_extent::<A::Float>(access.finish_layout(parent).grid_rows->Some_0,
                        inner, A::Float::length_value(spacing), access.finish_grid_row(slot.node), span), None),
                _ => {
                    let tracks = grid_track_word(access, target(parent, slot.vertical, Kind::Final));
                    extended(access, slot, parent, grid_span::<A::Float>(grid_track::<A::Float>(inner, tracks, A::Float::length_value(spacing)), span), Some(tracks))
                },
            }
        }
    }

    open spec fn same_budget_reads<A: FinishModel>(&self, a: &A, b: &A, slot: Request<A::Id>, parent: A::Id) -> bool {
        let parent_final = target(parent, slot.vertical, Kind::Final);
        // The track count its Final wrote, and the child's assigned cell.
        &&& grid_track_word(a, parent_final) == grid_track_word(b, parent_final)
        &&& a.finish_grid_column(slot.node) == b.finish_grid_column(slot.node)
        &&& a.finish_grid_row(slot.node) == b.finish_grid_row(slot.node)
        // The tracks its Final sized from its items.
        &&& forall|start: u32, span: u16| #[trigger] a.finish_track_span(parent, slot.vertical, start, span)
            == b.finish_track_span(parent, slot.vertical, start, span)
        // A subgrid's window of its own parent's tracks, columns and rows.
        &&& subgrid_tracks(a, parent) == subgrid_tracks(b, parent)
        &&& subgrid_rows_tracks(a, parent) == subgrid_rows_tracks(b, parent)
    }

    proof fn budget_local<A: FinishModel>(&self, a: &A, b: &A, slot: Request<A::Id>, parent: A::Id, inner: Num) {
    }

    proof fn budget_reads_tracked<A: FinishModel>(&self, a: &A, b: &A, slot: Request<A::Id>, parent: A::Id) {
        let ps = parent_slot(a, slot);
        let parent_final = target(parent, parent_vertical(a, slot), Kind::Final);
        assert(ps.vertical == parent_vertical(a, slot) && ps.node == slot.node);
        // The parent's words in `same_state`.
        assert(grid_track_word(a, parent_final) == grid_track_word(b, parent_final));
    }

    /// Its tracks' extent: as its items size them, a template's content
    /// size, its tallest lane, or its equal cells and the gaps between.
    open spec fn content_value<A: FinishModel + ?Sized>(&self, access: &A, slot: Request<A::Id>) -> (Num, Num) {
        let params = access.finish_layout(slot.node);
        let spacing = if slot.vertical { self.spacing_y } else { self.spacing_x };
        let along = self.main_axis.index() == slot.axis().index();
        let (tracks, cell) = match *self.columns {
            MainAxisCellSize::Width(width) if along => (Num::ONE, A::Float::length_value(width)),
            MainAxisCellSize::FitWidth(width) if along => (Num::ONE, A::Float::length_value(width)),
            _ => {
                let tracks = grid_track_word(access, slot);
                let rows = stack_rows(access, slot);
                (tracks, intrinsic::grid_prefix::<A::Float>(rows, tracks, A::Float::length_value(spacing), rows.len()))
            },
        };
        let rows = params.grid_rows;
        let children = match *self.columns {
            // Lanes over a template: where the chain of its items ends,
            // its tallest lane once each is placed at its final size.
            _ if crate::arrangement::template_lanes(self.columns, self.lanes) && !along =>
                access.finish_content_extent(slot.node, slot.vertical, cell),
            // Tracks sized by their items: as their own sizing gives them.
            _ if crate::grid_content::sized_axis::<A::Float>(params, slot.vertical) =>
                access.finish_content_extent(slot.node, slot.vertical, cell),
            // A template's flexible tracks each take the widest item per `fr` unit.
            MainAxisCellSize::Tracks(template) if along =>
                crate::grid_template::content_extent::<A::Float>(template, cell, A::Float::length_value(spacing)),
            // A row template across the main axis: as its columns' template is.
            _ if !along && rows is Some =>
                crate::grid_template::content_extent::<A::Float>(rows->Some_0, cell, A::Float::length_value(spacing)),
            _ if intrinsic::lanes_cross(slot, params.children_layout) => intrinsic::lanes_value(access, slot, A::Float::length_value(spacing)),
            _ => intrinsic::grid_extent::<A::Float>(tracks, cell, A::Float::length_value(spacing)),
        };
        (children, Num::ZERO)
    }

    open spec fn content_warnings<A: FinishModel + ?Sized>(&self, access: &A, slot: Request<A::Id>) -> Seq<FinishEffect<A::Id>> {
        Seq::empty()
    }

    open spec fn same_content_reads<A: FinishModel>(&self, a: &A, b: &A, slot: Request<A::Id>) -> bool {
        let across = target(slot.node, !slot.vertical, Kind::Final);
        // The track counts its Finals wrote, and its item-sized tracks.
        &&& grid_track_word(a, slot) == grid_track_word(b, slot)
        &&& grid_track_word(a, across) == grid_track_word(b, across)
        &&& forall|cell: Num| #[trigger] a.finish_content_extent(slot.node, slot.vertical, cell) == b.finish_content_extent(slot.node, slot.vertical, cell)
    }

    proof fn content_local<A: FinishModel>(&self, a: &A, b: &A, slot: Request<A::Id>) {
    }

    proof fn content_reads_tracked<A: FinishModel>(&self, a: &A, b: &A, slot: Request<A::Id>) {
    }

    /// On a counted main axis, the track count and its children's cells;
    /// on an axis whose tracks its items size, their sizes.
    open spec fn finishing<A: FinishModel + ?Sized>(&self, access: &A, slot: Request<A::Id>) -> Seq<FinishEffect<A::Id>> {
        let spacing = if slot.vertical { self.spacing_y } else { self.spacing_x };
        let main = grid_state::writes_width_grid(true, self.main_axis.index() == slot.vertical as usize);
        let assigned = match *self.columns {
            MainAxisCellSize::Width(width) if main => seq![FinishEffect::AssignWidthGrid(slot, A::Float::length_value(width), A::Float::length_value(spacing), self.backfill)],
            MainAxisCellSize::FitWidth(width) if main => seq![FinishEffect::AssignWidthGrid(slot, A::Float::length_value(width), A::Float::length_value(spacing), self.backfill)],
            _ => Seq::empty(),
        };
        if crate::grid_content::sized_axis::<A::Float>(access.finish_layout(slot.node), slot.vertical) {
            assigned.push(FinishEffect::ResolveTracks(slot))
        } else {
            assigned
        }
    }
}

/// The driver's one match.
impl<'a> SizingModel for Arranged<'a> {
    open spec fn budget_value<A: FinishModel + ?Sized>(&self, access: &A, slot: Request<A::Id>, parent: A::Id, inner: Num) -> Num {
        match *self {
            Arranged::Overlay(overlay) => overlay.budget_value(access, slot, parent, inner),
            Arranged::Sequence(sequence) => sequence.budget_value(access, slot, parent, inner),
            Arranged::Grid(grid) => grid.budget_value(access, slot, parent, inner),
        }
    }

    open spec fn same_budget_reads<A: FinishModel>(&self, a: &A, b: &A, slot: Request<A::Id>, parent: A::Id) -> bool {
        match *self {
            Arranged::Overlay(overlay) => overlay.same_budget_reads(a, b, slot, parent),
            Arranged::Sequence(sequence) => sequence.same_budget_reads(a, b, slot, parent),
            Arranged::Grid(grid) => grid.same_budget_reads(a, b, slot, parent),
        }
    }

    proof fn budget_local<A: FinishModel>(&self, a: &A, b: &A, slot: Request<A::Id>, parent: A::Id, inner: Num) {
        match *self {
            Arranged::Overlay(overlay) => overlay.budget_local(a, b, slot, parent, inner),
            Arranged::Sequence(sequence) => sequence.budget_local(a, b, slot, parent, inner),
            Arranged::Grid(grid) => grid.budget_local(a, b, slot, parent, inner),
        }
    }

    proof fn budget_reads_tracked<A: FinishModel>(&self, a: &A, b: &A, slot: Request<A::Id>, parent: A::Id) {
        match *self {
            Arranged::Overlay(overlay) => overlay.budget_reads_tracked(a, b, slot, parent),
            Arranged::Sequence(sequence) => sequence.budget_reads_tracked(a, b, slot, parent),
            Arranged::Grid(grid) => grid.budget_reads_tracked(a, b, slot, parent),
        }
    }

    open spec fn content_value<A: FinishModel + ?Sized>(&self, access: &A, slot: Request<A::Id>) -> (Num, Num) {
        match *self {
            Arranged::Overlay(overlay) => overlay.content_value(access, slot),
            Arranged::Sequence(sequence) => sequence.content_value(access, slot),
            Arranged::Grid(grid) => grid.content_value(access, slot),
        }
    }

    open spec fn content_warnings<A: FinishModel + ?Sized>(&self, access: &A, slot: Request<A::Id>) -> Seq<FinishEffect<A::Id>> {
        match *self {
            Arranged::Overlay(overlay) => overlay.content_warnings(access, slot),
            Arranged::Sequence(sequence) => sequence.content_warnings(access, slot),
            Arranged::Grid(grid) => grid.content_warnings(access, slot),
        }
    }

    open spec fn same_content_reads<A: FinishModel>(&self, a: &A, b: &A, slot: Request<A::Id>) -> bool {
        match *self {
            Arranged::Overlay(overlay) => overlay.same_content_reads(a, b, slot),
            Arranged::Sequence(sequence) => sequence.same_content_reads(a, b, slot),
            Arranged::Grid(grid) => grid.same_content_reads(a, b, slot),
        }
    }

    proof fn content_local<A: FinishModel>(&self, a: &A, b: &A, slot: Request<A::Id>) {
        match *self {
            Arranged::Overlay(overlay) => overlay.content_local(a, b, slot),
            Arranged::Sequence(sequence) => sequence.content_local(a, b, slot),
            Arranged::Grid(grid) => grid.content_local(a, b, slot),
        }
    }

    proof fn content_reads_tracked<A: FinishModel>(&self, a: &A, b: &A, slot: Request<A::Id>) {
        match *self {
            Arranged::Overlay(overlay) => overlay.content_reads_tracked(a, b, slot),
            Arranged::Sequence(sequence) => sequence.content_reads_tracked(a, b, slot),
            Arranged::Grid(grid) => grid.content_reads_tracked(a, b, slot),
        }
    }

    open spec fn finishing<A: FinishModel + ?Sized>(&self, access: &A, slot: Request<A::Id>) -> Seq<FinishEffect<A::Id>> {
        match *self {
            Arranged::Overlay(overlay) => overlay.finishing(access, slot),
            Arranged::Sequence(sequence) => sequence.finishing(access, slot),
            Arranged::Grid(grid) => grid.finishing(access, slot),
        }
    }
}

}

#[cfg(not(verus_keep_ghost))]
pub(crate) trait SizingModel {}
#[cfg(not(verus_keep_ghost))]
impl<T> SizingModel for T {}

/// An arrangement's sizing phases.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) trait Sizing: SizingModel + Arrangement {
    /// Allocate: an in-flow child's budget along `slot`'s axis
    /// (`budget_value`). `outer` is the parent's Final there and `inner` its
    /// content extent (`parent_inner`).
    #[cfg_attr(verus_keep_ghost, verus_spec(extent =>
        requires
            self.of(access.finish_layout(parent).children_layout),
            !access.finish_layout(slot.node).free_placement,
            outer == access.finish_values(parent)[key(target(parent, slot.vertical, Kind::Final)).1 as int],
            inner == parent_inner(access, slot, parent),
        ensures extent == self.budget_value(access, slot, parent, inner),
        no_unwind
    ))]
    fn budget<A: FinishAccess>(&self, access: &A, slot: Request<A::Id>, parent: A::Id, outer: Num, inner: Num) -> Num;

    /// Intrinsic: the node's children's extent along `slot`'s axis and the
    /// gaps to add (`content_value`), raising `content_warnings`. Not for an
    /// axis whose content is its line words (`Reads::line`).
    #[cfg_attr(verus_keep_ghost, verus_spec(content =>
        requires
            is_intrinsic(old(access), slot), ready_inputs(old(access), slot), !(old(access).topology().intrinsic_flow)(slot),
            self.of(old(access).finish_layout(slot.node).children_layout),
        ensures
            final(access).topology() == old(access).topology(), final(access).ready() == old(access).ready(),
            content == self.content_value(old(access), slot),
            final(access).finish_effects() == old(access).finish_effects() + self.content_warnings(old(access), slot),
            final(access).wrap_effects() == old(access).wrap_effects(),
            measurement_inputs_stable(old(access), final(access)),
            final(access).finish_child_count(slot.node) == old(access).finish_child_count(slot.node),
            final(access).measurement_requests() == old(access).measurement_requests(),
        no_unwind
    ))]
    fn content<A: intrinsic::IntrinsicRows>(&self, access: &mut A, slot: Request<A::Id>) -> (Num, Num);

    /// Finish: after the node's Final along `slot`'s axis is published,
    /// write what its children read of it (`finishing`).
    #[cfg_attr(verus_keep_ghost, verus_spec(
        requires
            slot.kind is Final, is_ready(old(access), slot),
            self.of(old(access).finish_layout(slot.node).children_layout),
        ensures
            final(access).topology() == old(access).topology(), final(access).ready() == old(access).ready(),
            final(access).finish_values(slot.node)[key(slot).1 as int] == old(access).finish_values(slot.node)[key(slot).1 as int],
            cycle_rules::read_state(final(access).finish_flags(slot.node).0, key(slot).1 as u32)
                == cycle_rules::read_state(old(access).finish_flags(slot.node).0, key(slot).1 as u32),
            final(access).finish_effects() == old(access).finish_effects() + self.finishing(old(access), slot),
        no_unwind
    ))]
    fn finish<A: FinishPublication>(&self, access: &mut A, slot: Request<A::Id>);
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl Sizing for Overlay {
    #[inline(always)]
    fn budget<A: FinishAccess>(&self, _access: &A, _slot: Request<A::Id>, _parent: A::Id, _outer: Num, inner: Num) -> Num {
        inner
    }

    #[inline(always)]
    fn content<A: intrinsic::IntrinsicRows>(&self, access: &mut A, slot: Request<A::Id>) -> (Num, Num) {
        let (largest, _, _) = intrinsic::scan_extent(&*access, slot, intrinsic::Extent::Largest { free: true });
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(access.finish_effects() + Seq::<FinishEffect<A::Id>>::empty() =~= access.finish_effects());
        }
        (largest, Num::ZERO)
    }

    #[inline(always)]
    fn finish<A: FinishPublication>(&self, _access: &mut A, _slot: Request<A::Id>) {
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(_access.finish_effects() + Seq::<FinishEffect<A::Id>>::empty() =~= _access.finish_effects());
        }
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl Sizing for Sequence {
    #[inline(always)]
    fn budget<A: FinishAccess>(&self, access: &A, slot: Request<A::Id>, parent: A::Id, outer: Num, inner: Num) -> Num {
        let axis = slot.axis();
        if self.lines.is_none() {
            if self.axis.index() == axis.index() {
                return A::Float::max(A::Float::subtract(inner, access.stack_gaps(parent, axis)), Num::ZERO);
            }
            if matches!(access.params(parent).containment, crate::geometry::Containment::AvoidCornersPerItem)
                && !access.pulled(parent, self.axis) && !access.edge_item(parent, slot.node)
            {
                // A middle item: its parent's box less the middle-item insets.
                return <A::Float as crate::geometry::ShapeFloat>::item_region(access.params(parent), outer, slot.vertical);
            }
        }
        inner
    }

    #[inline(always)]
    fn content<A: intrinsic::IntrinsicRows>(&self, access: &mut A, slot: Request<A::Id>) -> (Num, Num) {
        let axis = slot.axis();
        if self.axis.index() == axis.index()
            && (self.lines.is_none() || !matches!(access.declaration(slot), Some(Size::MinContent | Size::Automatic)))
        {
            // Read before the rows: the saving reads the children's parameters.
            let gaps = content_gaps_of(&*access, slot.node, axis);
            let fitted = intrinsic::fit_stack(access, slot);
            #[cfg(verus_keep_ghost)]
            proof! {
                let effects = old(access).finish_effects();
                assert(effects + Seq::<FinishEffect<A::Id>>::empty() =~= effects);
                assert(effects + seq![FinishEffect::Warning(slot, Warning::ImpossibleFracChildren)]
                    =~= effects.push(FinishEffect::Warning(slot, Warning::ImpossibleFracChildren)));
            }
            (fitted, gaps)
        } else {
            // Each item on a line of its own, or side by side across the axis.
            let (largest, _, _) = intrinsic::scan_extent(&*access, slot, intrinsic::Extent::Largest { free: false });
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(access.finish_effects() + Seq::<FinishEffect<A::Id>>::empty() =~= access.finish_effects());
            }
            (largest, Num::ZERO)
        }
    }

    #[inline(always)]
    fn finish<A: FinishPublication>(&self, _access: &mut A, _slot: Request<A::Id>) {
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(_access.finish_effects() + Seq::<FinishEffect<A::Id>>::empty() =~= _access.finish_effects());
        }
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl<'a> Sizing for Grid<'a> {
    #[inline(always)]
    fn budget<A: FinishAccess>(&self, access: &A, slot: Request<A::Id>, parent: A::Id, outer: Num, inner: Num) -> Num {
        let axis = slot.axis();
        let span = *access.params(slot.node).grid_span.component(axis);
        let spacing = if slot.vertical { self.spacing_y } else { self.spacing_x };
        let along = self.main_axis.index() == axis.index();
        if crate::grid_content::sized_axis_of::<A::Float>(access.params(parent), slot.vertical) {
            let start = if (matches!(self.main_axis, Axis::Y)) == slot.vertical { access.grid_column(slot.node) } else { access.grid_row(slot.node) };
            return access.track_span(parent, slot.vertical, start, span);
        }
        match self.columns {
            // The tracks the child spans from its assigned column.
            MainAxisCellSize::Tracks(template) if along => {
                let extent = crate::grid_template::item_extent::<A::Float>(template, inner, A::Float::length(spacing), access.grid_column(slot.node), span);
                extend_cell(access, slot, parent, outer, extent, None)
            }
            // The parent's tracks this subgrid spans.
            MainAxisCellSize::Subgrid if along => {
                let (template, spacing) = subgrid_columns(access, parent);
                crate::grid_template::item_extent::<A::Float>(&template, inner, spacing, access.grid_column(slot.node), span)
            }
            _ => {
                if !along && !self.lanes && access.params(parent).subgrid_rows {
                    // The parent's rows this subgrid spans.
                    let (template, spacing) = subgrid_rows(access, parent);
                    return crate::grid_template::item_extent::<A::Float>(&template, inner, spacing, access.grid_row(slot.node), span);
                }
                if !along && !self.lanes {
                    // The rows the child spans from its assigned row.
                    if let Some(rows) = access.params(parent).grid_rows {
                        let extent = crate::grid_template::item_extent::<A::Float>(&rows, inner, A::Float::length(spacing), access.grid_row(slot.node), span);
                        return extend_cell(access, slot, parent, outer, extent, None);
                    }
                }
                let tracks = grid_tracks(access, target(parent, slot.vertical, Kind::Final));
                let grid = GridTrack::new::<A::Float>(inner, tracks, A::Float::length(spacing));
                let extent = grid.extent::<A::Float>(span);
                extend_cell(access, slot, parent, outer, extent, Some(tracks))
            }
        }
    }

    #[inline(always)]
    fn content<A: intrinsic::IntrinsicRows>(&self, access: &mut A, slot: Request<A::Id>) -> (Num, Num) {
        let axis = slot.axis();
        let spacing = if slot.vertical { self.spacing_y } else { self.spacing_x };
        let along = self.main_axis.index() == axis.index();
        let (n, cell) = match self.columns {
            MainAxisCellSize::Width(width) if along => (Num::ONE, A::Float::length(*width)),
            MainAxisCellSize::FitWidth(width) if along => (Num::ONE, A::Float::length(*width)),
            _ => {
                let tracks = grid_tracks(&*access, slot);
                let (cell, _, _) = intrinsic::scan_extent(&*access, slot, intrinsic::Extent::Grid { tracks, spacing: A::Float::length(spacing) });
                (tracks, cell)
            }
        };
        // Equal lanes only (`lanes_cross`).
        let equal_lanes = self.lanes && !along
            && match self.columns { MainAxisCellSize::Tracks(_) | MainAxisCellSize::Subgrid => false, _ => true };
        let rows = access.params(slot.node).grid_rows;
        let children = match self.columns {
            // Lanes over a template: where the chain of its items ends.
            _ if crate::arrangement::template_lanes(self.columns, self.lanes) && !along =>
                access.content_extent(slot.node, slot.vertical, cell),
            // Tracks sized by their items: as their own sizing gives them.
            _ if crate::grid_content::sized_axis_of::<A::Float>(access.params(slot.node), slot.vertical) =>
                access.content_extent(slot.node, slot.vertical, cell),
            MainAxisCellSize::Tracks(template) if along =>
                crate::grid_template::content_size::<A::Float>(template, cell, A::Float::length(spacing)),
            // A row template across the main axis: as its columns' template is.
            _ if !along && rows.is_some() => match rows {
                Some(template) => crate::grid_template::content_size::<A::Float>(&template, cell, A::Float::length(spacing)),
                None => Num::ZERO,
            },
            _ if equal_lanes => intrinsic::scan_lanes(&*access, slot, A::Float::length(spacing)),
            _ => {
                let occupied = A::Float::multiply(n, cell);
                let gaps = A::Float::multiply(A::Float::length(spacing), A::Float::subtract(n, Num::ONE));
                A::Float::max(A::Float::add(occupied, gaps), Num::ZERO)
            }
        };
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(access.finish_effects() + Seq::<FinishEffect<A::Id>>::empty() =~= access.finish_effects());
        }
        (children, Num::ZERO)
    }

    #[inline(always)]
    fn finish<A: FinishPublication>(&self, access: &mut A, slot: Request<A::Id>) {
        // Read before the writes: which tracks its items size.
        let sized = crate::grid_content::sized_axis_of::<A::Float>(access.params(slot.node), slot.vertical);
        let spacing = if slot.vertical { self.spacing_y } else { self.spacing_x };
        let main = grid_state::writes_width_grid(true, self.main_axis.index() == slot.vertical as usize);
        #[cfg(verus_keep_ghost)]
        proof! {
            let effects = old(access).finish_effects();
            assert(effects + Seq::<FinishEffect<A::Id>>::empty() =~= effects);
        }
        match self.columns {
            // Width-derived cells consume the just-published Final.
            MainAxisCellSize::Width(width) if main => access.assign_width_grid(slot, A::Float::length(*width), A::Float::length(spacing), self.backfill),
            MainAxisCellSize::FitWidth(width) if main => access.assign_width_grid(slot, A::Float::length(*width), A::Float::length(spacing), self.backfill),
            _ => {}
        }
        if sized {
            access.resolve_content_tracks(slot);
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(access.finish_effects() =~= old(access).finish_effects() + self.finishing(old(access), slot));
        }
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl<'a> Sizing for Arranged<'a> {
    #[inline(always)]
    fn budget<A: FinishAccess>(&self, access: &A, slot: Request<A::Id>, parent: A::Id, outer: Num, inner: Num) -> Num {
        match self {
            Arranged::Overlay(overlay) => overlay.budget(access, slot, parent, outer, inner),
            Arranged::Sequence(sequence) => sequence.budget(access, slot, parent, outer, inner),
            Arranged::Grid(grid) => grid.budget(access, slot, parent, outer, inner),
        }
    }

    #[inline(always)]
    fn content<A: intrinsic::IntrinsicRows>(&self, access: &mut A, slot: Request<A::Id>) -> (Num, Num) {
        match self {
            Arranged::Overlay(overlay) => overlay.content(access, slot),
            Arranged::Sequence(sequence) => sequence.content(access, slot),
            Arranged::Grid(grid) => grid.content(access, slot),
        }
    }

    #[inline(always)]
    fn finish<A: FinishPublication>(&self, access: &mut A, slot: Request<A::Id>) {
        match self {
            Arranged::Overlay(overlay) => overlay.finish(access, slot),
            Arranged::Sequence(sequence) => sequence.finish(access, slot),
            Arranged::Grid(grid) => grid.finish(access, slot),
        }
    }
}
