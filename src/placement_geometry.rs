//! One-axis geometry for placement. The host supplies already read declarations
//! and measured values, while arithmetic keeps the published operation order.
#![allow(unexpected_cfgs)]

#[allow(unused_imports)]
use crate::units::{Factor, Lu};
#[cfg(verus_keep_ghost)]
use crate::stack_line::{between_gaps, evenly_spaced_gaps};
#[cfg(not(verus_keep_ghost))]
use crate::place::stack_line::{between_gaps, evenly_spaced_gaps};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;
use crate::prepare_frame::FrameFloat;

#[derive(Debug, Clone, Copy, PartialEq)]
/// The "origin" of a layout node inside its own rectangle.
///
/// For example, an element with `Size::Pixels(10.0)` and `Pos::Pixels(0.0)` on an axis will be placed at `[0.0, 10.0]`, `[-5.0, 5.0]` or `[-10.0, 0.0]` if its `Anchor` is `Start`, `Center` or `End` respectively.
///
/// Has no effect in a stack's main axis, or for `Pos` values other than `Pixels` and `Frac`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub enum Anchor {
    /// The left or top edge of the element's rectangle.
    Start,
    /// The center of the element's rectangle.
    Center,
    /// The right or bottom edge of the element's rectangle.
    End,
    /// Any fraction, with `0.0` corresponding to the left or top edge and `1.0` corresponding to the right or bottom edge.
    Frac(Factor),
}

#[derive(Debug, Clone, Copy, PartialEq)]
/// The position of a layout node in the space of its parent.
///
/// If the node is a child of a stack, its `Pos` value on the stack's main axis is ignored, as the stack positions the child according to its own logic.
///
/// In a grid, the `Pos` value controls how the node is placed within the space of a grid cell.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub enum Pos {
    /// The left or top side of the parent.
    Start,
    /// The center of the parent.
    Center,
    /// The right or bottom side of the parent.
    End,
    /// A fixed number of pixels starting from the left or top side of the parent.
    Pixels(Lu),
    /// A fixed number of pixels in from the right or bottom side of the parent, as CSS `right`
    /// and `bottom`. With `Anchor::End`, the node's far edge sits that far inside the parent's.
    PixelsFromEnd(Lu),
    /// A fraction of the parent's size starting from its left or top side.
    Frac(Factor),
}

/// What to do if a freely placed node would extend past the edges of the window. It has no effect on the children of a `Stack` or a `Grid`, unless they are `free_placement`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub enum WindowOverflow {
    /// Leave the node where it is, even if it extends past the window edge.
    #[default]
    Ignore,
    /// Push the node back inside the window.
    Clamp,
    /// Mirror the node to the other side of its anchor point, as a right-click context menu does. If the mirrored node also doesn't fit, push it back inside the window.
    Flip,
}

/// The way that a stack's children are arranged along its main axis.
#[derive(Debug, Clone, Copy, Hash, PartialEq)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub enum Arrange {
    /// The children are arranged close together at the start of the stack.
    Start,
    /// The children are arranged close together at the end of the stack.
    End,
    /// The children are arranged close together in the center of the stack.
    Center,
    /// The free space is divided equally between the children, with no space at the edges.
    SpaceBetween,
    /// Each child gets an equal amount of free space on both sides, so the space at the edges is half the space between the children.
    SpaceAround,
    /// The free space is divided equally between the children and the edges.
    SpaceEvenly,
}

#[cfg(verus_keep_ghost)]
verus! {
pub(crate) trait FloatClassification {
    spec fn finite_word(value: Lu) -> bool;
    spec fn maximum(left: Lu, right: Lu) -> Lu;
    spec fn minimum(left: Lu, right: Lu) -> Lu;
}
}

#[cfg(not(verus_keep_ghost))]
pub(crate) trait FloatClassification {}

#[cfg(not(verus_keep_ghost))]
impl<T> FloatClassification for T {}

/// The larger and smaller of two lengths, outside the arithmetic kernel.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) trait FloatBounds: FloatClassification {
    #[cfg_attr(verus_keep_ghost, verus_spec(result => ensures result == Self::maximum(left, right), no_unwind))]
    fn max(left: Lu, right: Lu) -> Lu;

    #[cfg_attr(verus_keep_ghost, verus_spec(result => ensures result == Self::minimum(left, right), no_unwind))]
    fn min(left: Lu, right: Lu) -> Lu;
}

/// The native implementation of the engine's arithmetic traits: `Lu`'s
/// verified operations.
#[cfg(not(verus_keep_ghost))]
#[derive(Clone, Copy)]
pub(crate) struct RustFloat;

#[cfg(not(verus_keep_ghost))]
impl FloatBounds for RustFloat {
    #[inline(always)]
    fn max(left: Lu, right: Lu) -> Lu { left.max(right) }

    #[inline(always)]
    fn min(left: Lu, right: Lu) -> Lu { left.min(right) }
}

#[cfg(verus_keep_ghost)]
verus! {
pub(crate) open spec fn padded_range<F: FrameFloat>(edges: [Lu; 2], padding: [Lu; 2]) -> [Lu; 2] {
    let [start, end] = edges;
    let [pad_start, pad_end] = padding;
    [F::sum(start, pad_start), F::difference(end, pad_end)]
}

pub(crate) open spec fn centered<F: FrameFloat>(start: Lu, end: Lu, size: Lu) -> [Lu; 2] {
    let center = F::quotient(F::sum(start, end), Lu::TWO);
    let start = F::difference(center, F::quotient(size, Lu::TWO));
    [start, F::sum(start, size)]
}
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(returns padded_range::<F>(edges, padding), no_unwind))]
pub(crate) fn inner_range<F: FrameFloat>(edges: [Lu; 2], padding: [Lu; 2]) -> [Lu; 2] {
    let [start, end] = edges;
    let [pad_start, pad_end] = padding;
    [F::add(start, pad_start), F::subtract(end, pad_end)]
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(returns centered::<F>(start, end, size), no_unwind))]
pub(crate) fn centered_range<F: FrameFloat>(start: Lu, end: Lu, size: Lu) -> [Lu; 2] {
    // The start rounded once, and the end `size` past it, so the range
    // keeps its size exactly.
    let center = F::divide(F::add(start, end), Lu::TWO);
    let start = F::subtract(center, F::divide(size, Lu::TWO));
    [start, F::add(start, size)]
}

/// Restart a stack or wrap line at the chosen alignment.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    ensures arrange is Start ==> result == (start, spacing),
    no_unwind
))]
pub(crate) fn line_start_and_gap<F: FloatBounds>(arrange: Arrange, [start, end]: [Lu; 2], total: Lu, n: u32, spacing: Lu) -> (Lu, Lu) {
    let free = F::max((end.sub(start)).sub(total), Lu::ZERO);
    match arrange {
        Arrange::Start => (start, spacing),
        Arrange::End => (end.sub(total), spacing),
        Arrange::Center => ((start.add(end)).div(Lu::px(2)).sub(total.div(Lu::px(2))), spacing),
        Arrange::SpaceBetween => {
            let extra = if n > 1 { free.div(Lu::count_wide(between_gaps(n) as u128)) } else { Lu::ZERO };
            (start, spacing.add(extra))
        }
        Arrange::SpaceAround => {
            let extra = if n > 0 { free.div(Lu::count(n)) } else { Lu::ZERO };
            (start.add(extra.div(Lu::px(2))), spacing.add(extra))
        }
        Arrange::SpaceEvenly => {
            let extra = if n > 0 { free.div(Lu::count_wide(evenly_spaced_gaps(n) as u128)) } else { Lu::ZERO };
            (start.add(extra), spacing.add(extra))
        }
    }
}

#[cfg(verus_keep_ghost)]
verus! {
pub(crate) open spec fn anchored<F: FrameFloat>(reference: Lu, anchor: Anchor, flipped: bool, size: Lu) -> [Lu; 2] {
    let offset = crate::units::scaled(size, anchor_fraction(anchor));
    if !flipped {
        let low = F::difference(reference, offset);
        [low, F::sum(low, size)]
    } else {
        let high = F::sum(reference, offset);
        [F::difference(high, size), high]
    }
}

pub(crate) open spec fn positioned<F: FrameFloat>(range: [Lu; 2], position: Pos, anchor: Anchor,
    flipped: bool, size: Lu,
) -> [Lu; 2] {
    let [inner_start, inner_end] = range;
    let origin = if !flipped { inner_start } else { inner_end };
    let far = if !flipped { inner_end } else { inner_start };
    match position {
        Pos::Start => if !flipped { [origin, F::sum(origin, size)] } else { [F::difference(origin, size), origin] },
        Pos::End => if !flipped { [F::difference(far, size), far] } else { [far, F::sum(far, size)] },
        Pos::Pixels(pixels) => anchored::<F>(if !flipped { F::sum(origin, (pixels)) }
            else { F::difference(origin, (pixels)) }, anchor, flipped, size),
        Pos::PixelsFromEnd(pixels) => anchored::<F>(if !flipped { F::difference(far, (pixels)) }
            else { F::sum(far, (pixels)) }, anchor, flipped, size),
        Pos::Frac(frac) => {
            let offset = crate::units::scaled(F::difference(inner_end, inner_start), frac);
            anchored::<F>(if !flipped { F::sum(origin, offset) }
                else { F::difference(origin, offset) }, anchor, flipped, size)
        },
        Pos::Center => centered::<F>(inner_start, inner_end, size),
    }
}

/// How a free node's two margins move it, as CSS moves an absolutely
/// positioned box: placed from its start the start margin pushes it in; from
/// its end the end margin pulls it back; anchored between, both weighed by
/// the anchor. The shift is `start - f * (start + end)`, along the frame.
/// Margins are physical (`LayoutParams::margin`): on a flipped axis the
/// frame starts at the physical end, so its start margin is `margin[1]`.
pub(crate) open spec fn margin_shift<F: FrameFloat>(margin: [Lu; 2], fraction: Factor, flipped: bool) -> Lu {
    let start = if flipped { margin[1] } else { margin[0] };
    F::difference(start, crate::units::scaled(F::sum(margin[0], margin[1]), fraction))
}

/// `rect` moved by `shift` along the axis, the logical way when `flipped`.
pub(crate) open spec fn shifted<F: FrameFloat>(rect: [Lu; 2], shift: Lu, flipped: bool) -> [Lu; 2] {
    if !flipped { [F::sum(rect[0], shift), F::sum(rect[1], shift)] }
    else { [F::difference(rect[0], shift), F::difference(rect[1], shift)] }
}

pub(crate) open spec fn strict<F: FrameFloat>(left: Lu, right: Lu) -> bool {
    F::at_most(left, right) && !F::number_eq(left, right)
}

pub(crate) open spec fn fit_window<F: FrameFloat>(win_high: Lu, behavior: WindowOverflow,
    flipped: bool, anchor: Anchor, rect: [Lu; 2],
) -> [Lu; 2] {
    let win_low = Lu::ZERO;
    let [lo, hi] = rect;
    let size = F::difference(hi, lo);
    if F::at_most(F::difference(win_high, win_low), size) {
        [win_low, F::sum(win_low, size)]
    } else {
        let [lo, hi] = if behavior is Flip {
            let offset = crate::units::scaled(size, anchor_fraction(anchor));
            let a = if !flipped { F::sum(lo, offset) } else { F::difference(hi, offset) };
            let twice = F::sum(a, a);
            let low = F::difference(twice, hi);
            let high = F::difference(twice, lo);
            if strict::<F>(win_high, hi) && F::at_most(win_low, low)
                || strict::<F>(lo, win_low) && F::at_most(high, win_high)
            { [low, high] } else { rect }
        } else { rect };
        let size = F::difference(hi, lo);
        let (lo, hi) = if strict::<F>(win_high, hi) { (F::difference(win_high, size), win_high) }
            else { (lo, hi) };
        if strict::<F>(lo, win_low) { [win_low, F::sum(win_low, size)] } else { [lo, hi] }
    }
}
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
#[cfg_attr(verus_keep_ghost, verus_spec(returns anchor_fraction(anchor), no_unwind))]
pub(crate) fn anchor_fraction(anchor: Anchor) -> Factor {
    match anchor {
        Anchor::Start => Factor::ZERO,
        Anchor::Center => Factor::HALF,
        Anchor::End => Factor::ONE,
        Anchor::Frac(f) => f,
    }
}

/// Which margin a free node's position follows (see [`margin_shift`]): the
/// start's for `Pos::Start`, the end's for `Pos::End`, both halved when
/// centered, else its anchor's.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
#[cfg_attr(verus_keep_ghost, verus_spec(returns margin_fraction(position, anchor), no_unwind))]
pub(crate) fn margin_fraction(position: Pos, anchor: Anchor) -> Factor {
    match position {
        Pos::Start => Factor::ZERO,
        Pos::End => Factor::ONE,
        Pos::Center => Factor::HALF,
        _ => anchor_fraction(anchor),
    }
}

/// `rect` moved by the free node's margins (see [`margin_shift`]).
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(returns shifted::<F>(rect, margin_shift::<F>(margin, fraction, flipped), flipped), no_unwind))]
pub(crate) fn shift_by_margins<F: FrameFloat>(rect: [Lu; 2], margin: [Lu; 2], fraction: Factor, flipped: bool) -> [Lu; 2] {
    let start = if flipped { margin[1] } else { margin[0] };
    let shift = F::subtract(start, F::add(margin[0], margin[1]).scale(fraction));
    if !flipped { [F::add(rect[0], shift), F::add(rect[1], shift)] }
    else { [F::subtract(rect[0], shift), F::subtract(rect[1], shift)] }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(returns anchored::<F>(reference, anchor, flipped, child_size), no_unwind))]
fn position_at<F: FrameFloat>(reference: Lu, anchor: Anchor, flipped: bool, child_size: Lu) -> [Lu; 2] {
    let offset = child_size.scale(anchor_fraction(anchor));
    if !flipped {
        let low = F::subtract(reference, offset);
        [low, F::add(low, child_size)]
    } else {
        let high = F::add(reference, offset);
        [F::subtract(high, child_size), high]
    }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(returns positioned::<F>(range, position, anchor, flipped, child_size), no_unwind))]
pub(crate) fn resolve_position<F: FrameFloat>(range: [Lu; 2], position: Pos, anchor: Anchor,
    flipped: bool, child_size: Lu,
) -> [Lu; 2] {
    let [inner_start, inner_end] = range;
    let origin_edge = if !flipped { inner_start } else { inner_end };
    let far_edge = if !flipped { inner_end } else { inner_start };
    match position {
        Pos::Start => {
            if !flipped { [origin_edge, F::add(origin_edge, child_size)] }
            else { [F::subtract(origin_edge, child_size), origin_edge] }
        }
        Pos::End => {
            if !flipped { [F::subtract(far_edge, child_size), far_edge] }
            else { [far_edge, F::add(far_edge, child_size)] }
        }
        Pos::Pixels(pixels) => {
            let pixels = pixels;
            let reference = if !flipped { F::add(origin_edge, pixels) } else { F::subtract(origin_edge, pixels) };
            position_at::<F>(reference, anchor, flipped, child_size)
        }
        Pos::PixelsFromEnd(pixels) => {
            let pixels = pixels;
            let reference = if !flipped { F::subtract(far_edge, pixels) } else { F::add(far_edge, pixels) };
            position_at::<F>(reference, anchor, flipped, child_size)
        }
        Pos::Frac(frac) => {
            let static_pos = F::subtract(inner_end, inner_start).scale(frac);
            let reference = if !flipped { F::add(origin_edge, static_pos) } else { F::subtract(origin_edge, static_pos) };
            position_at::<F>(reference, anchor, flipped, child_size)
        }
        Pos::Center => centered_range::<F>(inner_start, inner_end, child_size),
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(returns fit_window::<F>(win_high, behavior, flipped, anchor, rect), no_unwind))]
pub(crate) fn window_overflow<F: FrameFloat>(win_high: Lu, behavior: WindowOverflow, flipped: bool,
    anchor: Anchor, rect: [Lu; 2],
) -> [Lu; 2] {
    let win_low = Lu::ZERO;
    let [lo, hi] = rect;
    let size = F::subtract(hi, lo);

    if F::less_or_equal(F::subtract(win_high, win_low), size) {
        return [win_low, F::add(win_low, size)];
    }

    let mut out = rect;
    if let WindowOverflow::Flip = behavior {
        // Mirror about the fixed point on the node, such as the cursor.
        let offset = size.scale(anchor_fraction(anchor));
        let a = if !flipped { F::add(lo, offset) } else { F::subtract(hi, offset) };
        let twice = F::add(a, a);
        let reflected = [F::subtract(twice, hi), F::subtract(twice, lo)];
        let should_reflect = F::less_than(win_high, hi) && F::less_or_equal(win_low, reflected[0])
            || F::less_than(lo, win_low) && F::less_or_equal(reflected[1], win_high);
        if should_reflect {
            out = reflected;
        }
    }

    // Clamp, including when a flip would still overflow.
    let [mut lo, mut hi] = out;
    let size = F::subtract(hi, lo);
    if F::less_than(win_high, hi) {
        hi = win_high;
        lo = F::subtract(hi, size);
    }
    if F::less_than(lo, win_low) {
        lo = win_low;
        hi = F::add(lo, size);
    }
    [lo, hi]
}

#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
pub(crate) fn grid_track_size<F: FloatBounds>(size: Lu, [pad_start, pad_end]: [Lu; 2], spacing: Lu, n: Lu) -> Lu {
    F::max((size.sub(pad_start).sub(pad_end).sub(spacing.mul(n.sub(Lu::ONE)))).div(F::max(n, Lu::ONE)), Lu::ZERO)
}

#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
pub(crate) fn grid_cell_edges<F: FloatBounds>([start, end]: [Lu; 2], [pad_start, pad_end]: [Lu; 2],
    flipped: bool, index: Lu, cell: Lu, spacing: Lu, span: u16, lines: Lu,
) -> [Lu; 2] {
    let span = if span == 0 { 1 } else { span };
    let span = F::min(Lu::count(span as u32), F::max(lines, Lu::ONE));
    let offset = index.mul(cell.add(spacing));
    let length = span.mul(cell).add((span.sub(Lu::ONE)).mul(spacing));
    if !flipped {
        let start = start.add(pad_start).add(offset);
        [start, start.add(length)]
    } else {
        let end = end.sub(pad_end).sub(offset);
        [end.sub(length), end]
    }
}

#[cfg(any(not(target_arch = "x86_64"), test, verus_keep_ghost))]
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
pub(crate) fn grid_start_edges(origin: Lu, step: Lu, cell: Lu, size: Lu) -> [Lu; 2] {
    let start = (origin.add(cell.mul(step))).add(Lu::ZERO);
    [start, start.add(size)]
}

#[cfg(test)]
mod tests {
    use crate::Lu;
    use super::*;

    #[test]
    fn pixels_from_end_measures_in_from_the_far_edge() {
        let at = |pos, anchor, flipped| resolve_position::<RustFloat>([Lu::ZERO, Lu::px(800)], pos, anchor, flipped, Lu::px(100));
        // CSS `right: 16px` on a 100px box in an 800px parent.
        assert_eq!(at(Pos::PixelsFromEnd(Lu::px(16)), Anchor::End, false), [Lu::px(684), Lu::px(784)]);
        assert_eq!(at(Pos::PixelsFromEnd(Lu::ZERO), Anchor::End, false), at(Pos::End, Anchor::Start, false));
        assert_eq!(at(Pos::PixelsFromEnd(Lu::px(16)), Anchor::Center, false), [Lu::px(734), Lu::px(834)]);
        // In a flipped (right-to-left) axis the far edge is the left one.
        assert_eq!(at(Pos::PixelsFromEnd(Lu::px(16)), Anchor::End, true), [Lu::px(16), Lu::px(116)]);
        // It mirrors `Pixels` from the origin edge.
        assert_eq!(at(Pos::Pixels(Lu::px(16)), Anchor::Start, true), [Lu::px(684), Lu::px(784)]);
    }

    #[test]
    fn margins_offset_a_free_box_as_css_does() {
        let placed = |pos, anchor, flipped, margin| {
            let rect = resolve_position::<RustFloat>([Lu::ZERO, Lu::px(800)], pos, anchor, flipped, Lu::px(100));
            shift_by_margins::<RustFloat>(rect, margin, margin_fraction(pos, anchor), flipped)
        };
        // `left: 50%; margin-left: -8px`: a slider thumb centered on its value.
        assert_eq!(placed(Pos::Frac(Factor::HALF), Anchor::Start, false, [Lu::px(-8), Lu::ZERO]), [Lu::px(392), Lu::px(492)]);
        // `left: 16px; margin-left: 4px`: the start margin pushes it in.
        assert_eq!(placed(Pos::Pixels(Lu::px(16)), Anchor::Start, false, [Lu::px(4), Lu::px(30)]), [Lu::px(20), Lu::px(120)]);
        // `right: 16px; margin-right: 4px`: the end margin pulls it back.
        assert_eq!(placed(Pos::PixelsFromEnd(Lu::px(16)), Anchor::End, false, [Lu::px(30), Lu::px(4)]), [Lu::px(680), Lu::px(780)]);
        // Centered: the two margins weigh equally.
        assert_eq!(placed(Pos::Center, Anchor::Start, false, [Lu::px(10), Lu::px(4)]), [Lu::px(353), Lu::px(453)]);
        // A flipped axis moves the other way: its start is the right edge,
        // and its start margin the right one (margins are physical).
        assert_eq!(placed(Pos::Pixels(Lu::px(16)), Anchor::Start, true, [Lu::ZERO, Lu::px(4)]), [Lu::px(680), Lu::px(780)]);
        // There the left margin is its end margin: placed from the start
        // (the right), it does not move it.
        assert_eq!(placed(Pos::Pixels(Lu::px(16)), Anchor::Start, true, [Lu::px(4), Lu::ZERO]), [Lu::px(684), Lu::px(784)]);
        // No margins, no move.
        assert_eq!(placed(Pos::Frac(Factor::from_f64(0.25)), Anchor::Start, false, [Lu::ZERO, Lu::ZERO]), [Lu::px(200), Lu::px(300)]);
    }
}
