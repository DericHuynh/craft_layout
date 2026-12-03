//! The arrangement interface (`LAYOUT.md` §2.2): what each arrangement's
//! phases read, declared once.
//!
//! A node is constraints applied to an arrangement of its children. The
//! three arrangements, `Overlay`, `Sequence` and `Grid`, implement one
//! interface, and the engine matches on the layout once (`layout_reads`) and
//! calls the arrangement. Each declares, per phase and axis, what it reads
//! beyond the defaults every arrangement shares:
//!
//! - **Allocate** (a child's budget from this node): its Final along the
//!   axis, always; `share` when a child's `Fill` takes its even share there;
//!   `line` when a child takes its line's extent, the node's Flow words;
//!   `across` when a child also reads its Final across; `margins` when the
//!   children's margins count in their budgets and the node's content size.
//! - **Intrinsic** (the node's content size): its in-flow children's
//!   contributions, unless `line` (its own Flow gives it); `across` when it
//!   reads its own Final across (its track count comes from there).
//! - **Finish** (its Final): `items` when it resolves its tracks from its
//!   items' declarations; `tracks` when it writes tracks for its children.
//!
//! The scheduler's graph comes from these: the host's topology predicates
//! (`solve.rs`), the proofs' link premises (`sizing_finish::parent_links`,
//! `intrinsic_links`) and the edit seeds' contexts (`incremental::readers`)
//! are all computed from `layout_reads`, not written per mode.
#![allow(unexpected_cfgs)]
#[allow(unused_imports)]
use crate::units::Num;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;
use crate::Arrange;
use crate::declarations::{Axis, ChildrenLayout, LayoutParams, Lines, MainAxisCellSize};
use crate::prepare_frame::FrameFloat;

/// A phase of an arrangement (`LAYOUT.md` §2.2).
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(verus_keep_ghost), derive(Debug))]
pub enum Phase {
    /// Up: the node's content size from its children's contributions.
    Intrinsic,
    /// Down: each child's budget from the node's final size.
    Allocate,
    /// The node's Final itself.
    Finish,
}

/// What a phase reads along an axis beyond its defaults, in the
/// dispatcher's vocabulary (`dependency_rules::Input`).
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(verus_keep_ghost), derive(Debug))]
pub struct Reads {
    /// The node's even share along the axis (`Input::ParentShare`).
    pub share: bool,
    /// The node's line words, its Flow.
    pub line: bool,
    /// The node's Final across the axis.
    pub across: bool,
    /// Its in-flow children's declarations.
    pub items: bool,
    /// Its in-flow children's margins along the axis.
    pub margins: bool,
    /// Finish: it writes its tracks for its children, their count and cells
    /// or their sizes (`Sizing::finish` runs only where this is declared).
    pub tracks: bool,
    /// Its children are chained along the axis: each one's budget there
    /// reads where the one before it ended across it (its Final), and the
    /// node's content across is where the last one ends. A grid whose lanes
    /// are a template: an item's width is its lane's, and its lane is the
    /// one that ends highest once the items before it are placed.
    pub chain: bool,
}

/// No read beyond the defaults.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
#[cfg_attr(verus_keep_ghost, verus_spec(returns nothing(), no_unwind))]
pub(crate) fn nothing() -> Reads {
    Reads { share: false, line: false, across: false, items: false, margins: false, tracks: false, chain: false }
}

/// An overlay: each child alone in the content box.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
pub(crate) struct Overlay;

/// A sequence along `axis`, in lines when it has `lines`
/// (`ChildrenLayout::Sequence`'s parameters).
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
pub(crate) struct Sequence {
    pub axis: Axis,
    pub arrange: Arrange,
    pub spacing: Num,
    pub lines: Option<Lines>,
}

/// A grid (`ChildrenLayout::Grid`'s parameters). Its columns are borrowed:
/// a template is large, and the arrangement is made for one call. Its other
/// parameters stay in the node's (`grid_rows`, `implicit_tracks`); `sized`
/// says on which axes its items size its tracks
/// (`grid_content::sized_axis`), which reads them, and is false where only
/// the layout is known (`layout_reads`).
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
pub(crate) struct Grid<'a> {
    pub columns: &'a MainAxisCellSize,
    pub main_axis: Axis,
    pub spacing_x: Num,
    pub spacing_y: Num,
    pub backfill: bool,
    pub lanes: bool,
    pub sized_x: bool,
    pub sized_y: bool,
}

/// A layout's arrangement. The engine matches on a layout here, once, and
/// calls the arrangement (`LAYOUT.md` §2.2): `Arranged` implements the
/// interface by handing each phase to its case.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
pub(crate) enum Arranged<'a> {
    Overlay(Overlay),
    Sequence(Sequence),
    Grid(Grid<'a>),
}

/// `layout`'s arrangement, with its parameters. A grid's `sized` is false:
/// the layout alone does not say (`arranged_with`).
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
#[cfg_attr(verus_keep_ghost, verus_spec(returns arranged(layout), no_unwind))]
pub(crate) fn arranged(layout: &ChildrenLayout) -> Arranged<'_> {
    arranged_with(layout, false, false)
}

/// `arranged`, with a grid's item-sized axes given.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
#[cfg_attr(verus_keep_ghost, verus_spec(returns arranged_with(layout, sized_x, sized_y), no_unwind))]
pub(crate) fn arranged_with(layout: &ChildrenLayout, sized_x: bool, sized_y: bool) -> Arranged<'_> {
    match layout {
        ChildrenLayout::Free => Arranged::Overlay(Overlay),
        ChildrenLayout::Sequence { axis, arrange, spacing, lines } =>
            Arranged::Sequence(Sequence { axis: *axis, arrange: *arrange, spacing: crate::units::from_px(*spacing), lines: *lines }),
        ChildrenLayout::Grid { columns, main_axis, spacing_x, spacing_y, backfill, lanes } =>
            Arranged::Grid(Grid { columns, main_axis: *main_axis, spacing_x: crate::units::from_px(*spacing_x), spacing_y: crate::units::from_px(*spacing_y), backfill: *backfill, lanes: *lanes, sized_x, sized_y }),
    }
}

#[cfg(verus_keep_ghost)]
verus! {

/// What an arrangement declares, logically.
pub(crate) trait ArrangementModel {
    /// Whether this is `layout`'s arrangement, with its parameters.
    spec fn of(&self, layout: ChildrenLayout) -> bool;
    spec fn declared(&self, phase: Phase, vertical: bool) -> Reads;
}

impl ArrangementModel for Overlay {
    open spec fn of(&self, layout: ChildrenLayout) -> bool { layout is Free }
    open spec fn declared(&self, phase: Phase, vertical: bool) -> Reads { nothing() }
}

impl ArrangementModel for Sequence {
    open spec fn of(&self, layout: ChildrenLayout) -> bool {
        layout == (ChildrenLayout::Sequence { axis: self.axis, arrange: self.arrange, spacing: self.spacing, lines: self.lines })
    }
    open spec fn declared(&self, phase: Phase, vertical: bool) -> Reads { sequence_reads(*self, phase, vertical) }
}

impl<'a> ArrangementModel for Grid<'a> {
    open spec fn of(&self, layout: ChildrenLayout) -> bool {
        layout == (ChildrenLayout::Grid { columns: *self.columns, main_axis: self.main_axis, spacing_x: self.spacing_x,
            spacing_y: self.spacing_y, backfill: self.backfill, lanes: self.lanes })
    }
    open spec fn declared(&self, phase: Phase, vertical: bool) -> Reads { grid_reads(*self, phase, vertical) }
}

impl<'a> ArrangementModel for Arranged<'a> {
    open spec fn of(&self, layout: ChildrenLayout) -> bool {
        match *self {
            Arranged::Overlay(overlay) => overlay.of(layout),
            Arranged::Sequence(sequence) => sequence.of(layout),
            Arranged::Grid(grid) => grid.of(layout),
        }
    }
    open spec fn declared(&self, phase: Phase, vertical: bool) -> Reads {
        match *self {
            Arranged::Overlay(overlay) => overlay.declared(phase, vertical),
            Arranged::Sequence(sequence) => sequence.declared(phase, vertical),
            Arranged::Grid(grid) => grid.declared(phase, vertical),
        }
    }
}

/// What `layout`'s arrangement reads in `phase` along `vertical`, but for
/// `items`, which reads its tracks (`reads`).
pub(crate) open spec fn layout_reads(layout: ChildrenLayout, phase: Phase, vertical: bool) -> Reads {
    arranged(&layout).declared(phase, vertical)
}

/// `params`' arrangement, with a grid's item-sized axes.
pub(crate) open spec fn arranged_params<F: FrameFloat>(params: LayoutParams) -> Arranged<'static> {
    arranged_with(&params.children_layout,
        crate::grid_content::sized_axis::<F>(params, false), crate::grid_content::sized_axis::<F>(params, true))
}

/// What `params`' arrangement reads in `phase` along `vertical`.
pub(crate) open spec fn reads<F: FrameFloat>(params: LayoutParams, phase: Phase, vertical: bool) -> Reads {
    arranged_params::<F>(params).declared(phase, vertical)
}

/// The axis a layout's lines run along, when it has lines: a child reads
/// its line across it.
pub(crate) open spec fn line_axis(layout: ChildrenLayout) -> Option<Axis> {
    if layout_reads(layout, Phase::Allocate, true).line { Some(Axis::X) }
    else if layout_reads(layout, Phase::Allocate, false).line { Some(Axis::Y) }
    else { None }
}

/// The axis along which a layout shares its extent among its children.
pub(crate) open spec fn share_axis(layout: ChildrenLayout) -> Option<Axis> {
    if layout_reads(layout, Phase::Allocate, false).share { Some(Axis::X) }
    else if layout_reads(layout, Phase::Allocate, true).share { Some(Axis::Y) }
    else { None }
}

/// The axis whose extent a layout's children also read from across it.
pub(crate) open spec fn counted_axis(layout: ChildrenLayout) -> Option<Axis> {
    if layout_reads(layout, Phase::Allocate, true).across { Some(Axis::X) }
    else if layout_reads(layout, Phase::Allocate, false).across { Some(Axis::Y) }
    else { None }
}

/// The derived axes in closed form, for every layout: the rules the engine
/// wrote per mode before the declarations.
pub(crate) proof fn derived_axes(layout: ChildrenLayout)
    ensures
        share_axis(layout) == (match layout { ChildrenLayout::Sequence { axis, .. } => Some(axis), _ => None }),
        line_axis(layout) == (match layout { ChildrenLayout::Sequence { axis, lines: Some(_), .. } => Some(axis), _ => None }),
        counted_axis(layout) == (match layout {
            ChildrenLayout::Grid { columns: MainAxisCellSize::Width(_) | MainAxisCellSize::FitWidth(_), main_axis, .. } => Some(main_axis),
            _ => None,
        }),
        layout_reads(layout, Phase::Allocate, false).margins == !(layout is Free),
        layout_reads(layout, Phase::Allocate, true).margins == !(layout is Free),
{
}

/// The declared reads in closed form on one axis.
pub(crate) proof fn derived_reads(layout: ChildrenLayout, vertical: bool)
    ensures
        layout_reads(layout, Phase::Allocate, vertical).share == (match layout {
            ChildrenLayout::Sequence { axis, .. } => (axis is Y) == vertical,
            _ => false,
        }),
        layout_reads(layout, Phase::Allocate, vertical).line == (match layout {
            ChildrenLayout::Sequence { axis, lines: Some(_), .. } => (axis is Y) != vertical,
            _ => false,
        }),
        layout_reads(layout, Phase::Intrinsic, vertical).line == layout_reads(layout, Phase::Allocate, vertical).line,
        layout_reads(layout, Phase::Allocate, vertical).across == (match layout {
            ChildrenLayout::Grid { columns: MainAxisCellSize::Width(_) | MainAxisCellSize::FitWidth(_), main_axis, .. } => (main_axis is Y) != vertical,
            _ => false,
        }),
        layout_reads(layout, Phase::Intrinsic, vertical).across == layout_reads(layout, Phase::Allocate, vertical).across,
{
}

/// A layout's arrangement is that layout's.
pub(crate) proof fn arranged_is_of(layout: ChildrenLayout)
    ensures arranged(&layout).of(layout),
{
}

/// A grid's Final reads its items exactly on the axes whose tracks they size.
pub(crate) proof fn derived_items<F: FrameFloat>(params: LayoutParams, vertical: bool)
    ensures reads::<F>(params, Phase::Finish, vertical).items == crate::grid_content::sized_axis::<F>(params, vertical),
{
}

}

#[cfg(not(verus_keep_ghost))]
pub(crate) trait ArrangementModel {}
#[cfg(not(verus_keep_ghost))]
impl<T> ArrangementModel for T {}

/// The interface every arrangement implements (`LAYOUT.md` §2.2).
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) trait Arrangement: ArrangementModel + Copy {
    /// The declared reads of `phase` along `vertical`.
    #[cfg_attr(verus_keep_ghost, verus_spec(reads => ensures reads == self.declared(phase, vertical), no_unwind))]
    fn reads(&self, phase: Phase, vertical: bool) -> Reads;
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl Arrangement for Overlay {
    #[inline(always)]
    fn reads(&self, _phase: Phase, _vertical: bool) -> Reads { nothing() }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl Arrangement for Sequence {
    #[inline(always)]
    fn reads(&self, phase: Phase, vertical: bool) -> Reads { sequence_reads(*self, phase, vertical) }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl<'a> Arrangement for Grid<'a> {
    #[inline(always)]
    fn reads(&self, phase: Phase, vertical: bool) -> Reads { grid_reads(*self, phase, vertical) }
}

/// A sequence's reads: along its axis its children share its extent; when
/// it wraps, across it a child takes its line's extent, and the sequence's
/// own extent there is its lines'.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
#[cfg_attr(verus_keep_ghost, verus_spec(returns sequence_reads(sequence, phase, vertical), no_unwind))]
pub(crate) fn sequence_reads(sequence: Sequence, phase: Phase, vertical: bool) -> Reads {
    sequence_reads_from(sequence.axis, sequence.lines.is_some(), phase, vertical)
}

/// `sequence_reads` from what it reads of the sequence: its axis and
/// whether it wraps.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
#[cfg_attr(verus_keep_ghost, verus_spec(returns sequence_reads_from(axis, wraps, phase, vertical), no_unwind))]
pub(crate) fn sequence_reads_from(axis: Axis, wraps: bool, phase: Phase, vertical: bool) -> Reads {
    let along = (match axis { Axis::Y => true, Axis::X => false }) == vertical;
    match phase {
        Phase::Allocate => Reads { share: along, line: wraps && !along, across: false, items: false, margins: true, tracks: false, chain: false },
        Phase::Intrinsic => Reads { share: false, line: wraps && !along, across: false, items: false, margins: true, tracks: false, chain: false },
        Phase::Finish => nothing(),
    }
}

/// A grid's reads: across a counted main axis, a child's cell and the
/// grid's content size read the extent the count came from; its Final on an
/// axis whose tracks its items size reads them.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
#[cfg_attr(verus_keep_ghost, verus_spec(returns grid_reads(grid, phase, vertical), no_unwind))]
pub(crate) fn grid_reads(grid: Grid<'_>, phase: Phase, vertical: bool) -> Reads {
    grid_reads_from(counted(grid.columns), grid.main_axis, if vertical { grid.sized_y } else { grid.sized_x },
        template_lanes(grid.columns, grid.lanes), phase, vertical)
}

/// Whether a grid's lanes are a template's tracks, its own or (a subgrid)
/// the ones of its parent's it spans: unequal lanes, whose items are
/// chained (`Reads::chain`). Equal lanes are not: an item's width is the
/// same in every lane.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
#[cfg_attr(verus_keep_ghost, verus_spec(returns template_lanes(columns, lanes), no_unwind))]
pub(crate) fn template_lanes(columns: &MainAxisCellSize, lanes: bool) -> bool {
    lanes && match columns {
        MainAxisCellSize::Tracks(_) => true,
        MainAxisCellSize::Subgrid => true,
        _ => false,
    }
}

/// `grid_reads` from what it reads of the grid: whether its main-axis
/// tracks are counted, its main axis, whether its items size its tracks
/// along `vertical`, and whether its lanes are a template (`template_lanes`).
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
#[cfg_attr(verus_keep_ghost, verus_spec(returns grid_reads_from(counted, main_axis, sized, chained, phase, vertical), no_unwind))]
pub(crate) fn grid_reads_from(counted: bool, main_axis: Axis, sized: bool, chained: bool, phase: Phase, vertical: bool) -> Reads {
    let along = (match main_axis { Axis::Y => true, Axis::X => false }) == vertical;
    match phase {
        // Template lanes chain the items' budgets along the lanes.
        Phase::Allocate => Reads { share: false, line: false, across: counted && !along, items: false, margins: true, tracks: false, chain: chained && along },
        // And the grid's content across them is where the chain ends.
        Phase::Intrinsic => Reads { share: false, line: false, across: counted && !along, items: false, margins: true, tracks: false, chain: chained && !along },
        // Its Final on a counted main axis writes the count and its
        // children's cells; where its items size its tracks, their sizes.
        Phase::Finish => Reads { share: false, line: false, across: false, items: sized, margins: false, tracks: counted && along || sized, chain: false },
    }
}

/// Whether a grid's main-axis tracks are counted from its extent there.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
#[cfg_attr(verus_keep_ghost, verus_spec(returns counted(columns), no_unwind))]
pub(crate) fn counted(columns: &MainAxisCellSize) -> bool {
    match columns {
        MainAxisCellSize::Width(_) | MainAxisCellSize::FitWidth(_) => true,
        _ => false,
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl<'a> Arrangement for Arranged<'a> {
    #[inline(always)]
    fn reads(&self, phase: Phase, vertical: bool) -> Reads {
        match self {
            Arranged::Overlay(overlay) => overlay.reads(phase, vertical),
            Arranged::Sequence(sequence) => sequence.reads(phase, vertical),
            Arranged::Grid(grid) => grid.reads(phase, vertical),
        }
    }
}

/// How a container folds its children into its content size along an axis
/// (`FRAMEWORK.md` §4.2, §5.1): the label of the aggregate hyperedge from its
/// child sequence. `Sum` and `Max` are folds of each in-flow child's
/// contribution (`sizing_finish::intrinsic::stack_prefix_is_sum_fold`,
/// `largest_prefix_is_max_fold`); `Lines` and `Tracks` are not monoids
/// (line breaking, grid track sizing).
// Read by the sum trees (`FRAMEWORK.md` F3); proved against the kernels now.
#[allow(dead_code)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Aggregate { Sum, Max, Lines, Tracks }

/// The aggregate of a container's content size along `vertical`: a stack
/// sums along its axis and takes the largest across it; a free container
/// takes the largest; a wrapping sequence breaks lines along its axis; a
/// grid sizes tracks.
#[allow(dead_code)]
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
#[cfg_attr(verus_keep_ghost, verus_spec(returns content_aggregate(layout, vertical), no_unwind))]
pub(crate) fn content_aggregate(layout: ChildrenLayout, vertical: bool) -> Aggregate {
    match layout {
        ChildrenLayout::Free => Aggregate::Max,
        ChildrenLayout::Sequence { axis, lines: None, .. } => if axis.index() == (if vertical { 1 } else { 0 }) { Aggregate::Sum } else { Aggregate::Max },
        ChildrenLayout::Sequence { lines: Some(_), .. } => Aggregate::Lines,
        ChildrenLayout::Grid { .. } => Aggregate::Tracks,
    }
}

/// `layout_reads`, reading only what the reads depend on: the layout is
/// not copied into its arrangement.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out => ensures out == layout_reads(*layout, phase, vertical), no_unwind))]
pub(crate) fn layout_reads_of(layout: &ChildrenLayout, phase: Phase, vertical: bool) -> Reads {
    match layout {
        ChildrenLayout::Free => nothing(),
        ChildrenLayout::Sequence { axis, lines, .. } => sequence_reads_from(*axis, lines.is_some(), phase, vertical),
        ChildrenLayout::Grid { columns, main_axis, lanes, .. } => grid_reads_from(counted(columns), *main_axis, false, template_lanes(columns, *lanes), phase, vertical),
    }
}

/// `reads`: with a grid's item-sized axis, which only its Finish reads.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out => ensures out == reads::<F>(*params, phase, vertical), no_unwind))]
pub(crate) fn reads_of<F: FrameFloat>(params: &LayoutParams, phase: Phase, vertical: bool) -> Reads {
    match &params.children_layout {
        ChildrenLayout::Grid { columns, main_axis, lanes, .. } if matches!(phase, Phase::Finish) =>
            grid_reads_from(counted(columns), *main_axis, crate::grid_content::sized_axis_of::<F>(params, vertical),
                template_lanes(columns, *lanes), phase, vertical),
        layout => layout_reads_of(layout, phase, vertical),
    }
}

/// `line_axis`.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out => ensures out == line_axis(*layout), no_unwind))]
pub(crate) fn line_axis_of(layout: &ChildrenLayout) -> Option<Axis> {
    if layout_reads_of(layout, Phase::Allocate, true).line { Some(Axis::X) }
    else if layout_reads_of(layout, Phase::Allocate, false).line { Some(Axis::Y) }
    else { None }
}

/// `share_axis`.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out => ensures out == share_axis(*layout), no_unwind))]
pub(crate) fn share_axis_of(layout: &ChildrenLayout) -> Option<Axis> {
    if layout_reads_of(layout, Phase::Allocate, false).share { Some(Axis::X) }
    else if layout_reads_of(layout, Phase::Allocate, true).share { Some(Axis::Y) }
    else { None }
}

/// `counted_axis`.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out => ensures out == counted_axis(*layout), no_unwind))]
pub(crate) fn counted_axis_of(layout: &ChildrenLayout) -> Option<Axis> {
    if layout_reads_of(layout, Phase::Allocate, true).across { Some(Axis::X) }
    else if layout_reads_of(layout, Phase::Allocate, false).across { Some(Axis::Y) }
    else { None }
}

// Specializations (`LAYOUT.md` §2.2).
//
// A batch fast path is one arrangement's implementation for the layouts it
// was written for. Each is recognized here, by a function that takes the
// layout apart field by field: no pattern below ends in `..`, so a new
// policy does not compile until each function says whether its fast paths
// handle it, and they do not until then. The fast paths ask these functions
// and never match on the layout themselves.

/// A single-line sequence's policies (`stack`).
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verifier::allow(autoderive_clone_without_spec))]
#[derive(Clone, Copy)]
pub(crate) struct Stack {
    pub(crate) axis: Axis,
    pub(crate) arrange: Arrange,
    pub(crate) spacing: Num,
}

/// A wrapping sequence's policies (`wrap`).
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verifier::allow(autoderive_clone_without_spec))]
#[derive(Clone, Copy)]
pub(crate) struct Wrap {
    pub(crate) axis: Axis,
    pub(crate) arrange: Arrange,
    pub(crate) spacing: Num,
    pub(crate) lines: Lines,
}

/// The stack specialization: a sequence on one line. Its fast paths (paired
/// leaves, fill and ratio stacks, shares, stack placement) handle every
/// arrangement of its content and any gap.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
#[cfg_attr(verus_keep_ghost, verus_spec(returns stack(layout), no_unwind))]
pub(crate) fn stack(layout: &ChildrenLayout) -> Option<Stack> {
    match *layout {
        ChildrenLayout::Free => None,
        ChildrenLayout::Sequence { axis, arrange, spacing, lines } => match lines {
            None => Some(Stack { axis, arrange, spacing: crate::units::from_px(spacing) }),
            Some(_) => None,
        },
        ChildrenLayout::Grid { columns: _, spacing_x: _, spacing_y: _, main_axis: _, backfill: _, lanes: _ } => None,
    }
}

/// The wrap specialization: a sequence that breaks into lines, whatever its
/// line policies (`greedy` says which the roster handles).
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
#[cfg_attr(verus_keep_ghost, verus_spec(returns wrap(layout), no_unwind))]
pub(crate) fn wrap(layout: &ChildrenLayout) -> Option<Wrap> {
    match *layout {
        ChildrenLayout::Free => None,
        ChildrenLayout::Sequence { axis, arrange, spacing, lines } => match lines {
            Some(lines) => Some(Wrap { axis, arrange, spacing: crate::units::from_px(spacing), lines }),
            None => None,
        },
        ChildrenLayout::Grid { columns: _, spacing_x: _, spacing_y: _, main_axis: _, backfill: _, lanes: _ } => None,
    }
}

/// Lines broken greedily with the last arranged like the others: what the
/// wrap leaf roster and the wrap placement memo are written for.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
#[cfg_attr(verus_keep_ghost, verus_spec(returns greedy(lines), no_unwind))]
pub(crate) fn greedy(lines: &Lines) -> bool {
    let Lines { gap: _, balance, last_line } = *lines;
    !balance && match last_line { crate::declarations::LastLine::Same => true, _ => false }
}

/// A layout with no line or track state of its own: an overlay or a stack.
/// What the leaf specializations accept as the leaf's own layout.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
#[cfg_attr(verus_keep_ghost, verus_spec(returns lineless(layout), no_unwind))]
pub(crate) fn lineless(layout: &ChildrenLayout) -> bool {
    match *layout {
        ChildrenLayout::Free => true,
        ChildrenLayout::Sequence { axis: _, arrange: _, spacing: _, lines } => lines.is_none(),
        ChildrenLayout::Grid { columns: _, spacing_x: _, spacing_y: _, main_axis: _, backfill: _, lanes: _ } => false,
    }
}

/// The equal-cell grid specialization: columns by count or by width, every
/// row as tall as the others. A child's `Fill` there is its cell
/// (`DirectSize::GridFill`). A template on either axis, a subgrid, or rows
/// its items size take the general path; lanes keep equal columns, and
/// their items' extents across come the general way.
#[inline(always)]
pub(crate) fn equal_cells(params: &LayoutParams) -> bool {
    let equal_columns = match params.children_layout {
        ChildrenLayout::Free => false,
        ChildrenLayout::Sequence { axis: _, arrange: _, spacing: _, lines: _ } => false,
        ChildrenLayout::Grid { columns, spacing_x: _, spacing_y: _, main_axis: _, backfill: _, lanes: _ } => match columns {
            MainAxisCellSize::Count(_) | MainAxisCellSize::Width(_) | MainAxisCellSize::FitWidth(_) => true,
            MainAxisCellSize::Tracks(_) | MainAxisCellSize::Subgrid => false,
        },
    };
    equal_columns && params.grid_rows.is_none() && !params.subgrid_rows
}

/// Any grid, whatever its policies: for what every grid shares (its cells
/// and its track counts), never for choosing a fast path.
#[inline(always)]
pub(crate) fn any_grid(layout: &ChildrenLayout) -> bool {
    match *layout {
        ChildrenLayout::Free => false,
        ChildrenLayout::Sequence { axis: _, arrange: _, spacing: _, lines: _ } => false,
        ChildrenLayout::Grid { columns: _, spacing_x: _, spacing_y: _, main_axis: _, backfill: _, lanes: _ } => true,
    }
}
