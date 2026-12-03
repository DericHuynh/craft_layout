//! Layout facts (`ui/STYLING.md` §4.3): what a solved layout says about a
//! node beyond its rectangle. Whether its content overflows its box on an
//! axis, and, for a wrap container's item, which line it lies on. Styles
//! read them as conditions ("+3 more" badges, collapsing toolbars) without
//! measuring.
//!
//! The kernels are verified against their specifications with the engine's
//! float model (`FrameFloat`): comparisons are its `at_most` and
//! `number_eq`, so the specs hold for the arithmetic the placement emits.
#![allow(unexpected_cfgs)]

#[allow(unused_imports)]
use crate::Lu;
#[allow(unused_imports)]
use crate::units::Num;
/// Where a grid's tracks are (`NodeView::grid_geometry`): each column's
/// and row's `[start, end]`.
#[cfg(not(verus_keep_ghost))]
#[derive(Debug, Clone, PartialEq)]
pub struct GridGeometry {
    /// The tracks along X.
    pub columns: alloc::vec::Vec<[Lu; 2]>,
    /// The tracks along Y.
    pub rows: alloc::vec::Vec<[Lu; 2]>,
    /// The axis the grid fills first (its `main_axis`).
    pub main_axis: crate::Axis,
}

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;
use crate::prepare_frame::FrameFloat;

#[cfg(verus_keep_ghost)]
verus! {

/// Item `i` of a wrap container's in-flow items starts a new line: it
/// begins before the previous item ends along the main axis (it went back
/// to the start of a line).
pub(crate) open spec fn breaks<F: FrameFloat>(starts: Seq<Num>, ends: Seq<Num>, i: int) -> bool {
    0 < i < starts.len() && i - 1 < ends.len()
        && F::at_most(starts[i], ends[i - 1]) && !F::number_eq(starts[i], ends[i - 1])
}

/// The line item `i` lies on: the breaks up to it.
pub(crate) open spec fn line_of<F: FrameFloat>(starts: Seq<Num>, ends: Seq<Num>, i: int) -> nat
    decreases i,
{
    if i <= 0 { 0 } else { line_of::<F>(starts, ends, i - 1) + if breaks::<F>(starts, ends, i) { 1nat } else { 0nat } }
}

/// The range `r` reaches outside `inner`.
pub(crate) open spec fn escapes<F: FrameFloat>(inner: [Num; 2], r: [Num; 2]) -> bool {
    (F::at_most(r[0], inner[0]) && !F::number_eq(r[0], inner[0]))
        || (F::at_most(inner[1], r[1]) && !F::number_eq(inner[1], r[1]))
}

} // verus!

/// Each item's line into `lines`, for items whose main-axis ranges are
/// `starts[i]` to `ends[i]` in placement order (along a flipped axis,
/// mirrored first).
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires starts.len() == ends.len(), old(lines).len() == starts.len(), starts.len() < u32::MAX,
    ensures final(lines)@.len() == starts@.len(),
        forall|i: int| 0 <= i < starts@.len() ==> final(lines)@[i] as nat == #[trigger] line_of::<F>(starts@, ends@, i),
    no_unwind
))]
pub(crate) fn wrap_lines<F: FrameFloat>(starts: &[Num], ends: &[Num], lines: &mut [u32]) {
    let mut line: u32 = 0;
    let mut i: usize = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant starts.len() == ends.len(), lines.len() == starts.len(), starts.len() < u32::MAX, i <= starts.len(),
            line <= i, i > 0 ==> line as nat == line_of::<F>(starts@, ends@, i as int - 1),
            forall|k: int| 0 <= k < i ==> lines@[k] as nat == #[trigger] line_of::<F>(starts@, ends@, k),
        decreases starts.len() - i,
    ))]
    while i < starts.len() {
        if i > 0 && F::less_than(starts[i], ends[i - 1]) {
            line = line + 1;
        }
        lines[i] = line;
        i = i + 1;
    }
}

/// Whether any of `ranges` reaches outside `inner`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    ensures out == exists|i: int| 0 <= i < ranges@.len() && #[trigger] escapes::<F>(inner, ranges@[i]),
    no_unwind
))]
pub(crate) fn overflows<F: FrameFloat>(inner: [Num; 2], ranges: &[[Num; 2]]) -> bool {
    let mut i: usize = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= ranges.len(), forall|k: int| 0 <= k < i ==> !#[trigger] escapes::<F>(inner, ranges@[k]),
        decreases ranges.len() - i,
    ))]
    while i < ranges.len() {
        let r = ranges[i];
        if F::less_than(r[0], inner[0]) || F::less_than(inner[1], r[1]) {
            #[cfg(verus_keep_ghost)]
            proof! { assert(escapes::<F>(inner, ranges@[i as int])); }
            return true;
        }
        i = i + 1;
    }
    false
}

/// What a solved layout says about a node (see the module docs).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LayoutFacts {
    /// Its in-flow children reach outside its padded box, per axis.
    pub overflowing: [bool; 2],
    /// For an in-flow item of a wrap container: its line, from 0.
    pub line: Option<u32>,
    /// For a wrap item: whether it is the first, and the last, on its line.
    pub first_in_line: bool,
    pub last_in_line: bool,
}
