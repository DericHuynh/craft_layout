//! Grid lanes (masonry, CSS's `display: grid-lanes`, `ui/STYLING.md` §5 H):
//! items in source order, each into the window of lanes that ends highest,
//! the earliest window on a tie, stacked under what those lanes hold. A
//! grid's size across its lanes is its tallest lane. The kernels are generic
//! over the length type (`length::Length`) and verified against these
//! specifications in its model, operation by operation, so sizing (over
//! pre-growth extents) and placement (over final sizes) run the same steps;
//! the lane count reads a track count, which stays a `FrameFloat` number.
#![allow(unexpected_cfgs)]

#[allow(unused_imports)]
use crate::units::Num;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;
use crate::prepare_frame::FrameFloat;
use crate::length::Length;
#[cfg(verus_keep_ghost)]
use crate::length::LengthSpec;

/// The most lanes a grid lays out; columns past it share the last lanes'
/// rows as a uniform grid would not, so wider lane grids are clamped here.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const MAX_LANES: usize = 64;

#[cfg(verus_keep_ghost)]
verus! {

pub(crate) open spec fn zero_tops<L: LengthSpec>() -> Seq<L> {
    Seq::new(MAX_LANES as nat, |i: int| L::zero_spec())
}

/// The highest end among `k` lanes from `start` (0 for none).
pub(crate) open spec fn window_top<L: LengthSpec>(tops: Seq<L>, start: int, k: nat) -> L
    decreases k,
{
    if k == 0 { L::zero_spec() } else { L::larger(window_top::<L>(tops, start, (k - 1) as nat), tops[start + k - 1]) }
}

/// The earliest of the first `starts` windows of `w` lanes that ends highest.
pub(crate) open spec fn best_start<L: LengthSpec>(tops: Seq<L>, w: nat, starts: nat) -> nat
    decreases starts,
{
    if starts <= 1 { 0 } else {
        let best = best_start::<L>(tops, w, (starts - 1) as nat);
        if L::before(window_top::<L>(tops, starts - 1, w), window_top::<L>(tops, best as int, w)) { (starts - 1) as nat } else { best }
    }
}

pub(crate) open spec fn raise<L>(tops: Seq<L>, start: int, w: int, value: L) -> Seq<L> {
    Seq::new(tops.len(), |i: int| if start <= i < start + w { value } else { tops[i] })
}

/// How many lanes an item of `span` takes among `count`.
pub(crate) open spec fn lane_width(span: u16, count: nat) -> nat {
    let w: nat = if span == 0 { 1 } else { span as nat };
    if w < count { w } else { count }
}

/// One item of `extent` and `span` placed: the lanes after it, its first
/// lane and the top it starts at.
pub(crate) open spec fn lane_step<L: LengthSpec>(tops: Seq<L>, count: nat, extent: L, span: u16, spacing: L) -> (Seq<L>, nat, L) {
    let w = lane_width(span, count);
    let start = best_start::<L>(tops, w, (count - w + 1) as nat);
    let top = window_top::<L>(tops, start as int, w);
    (raise(tops, start as int, w as int, L::sum(L::sum(top, extent), spacing)), start, top)
}

/// How far the lanes reach: the tallest, less its trailing gap.
pub(crate) open spec fn lanes_height<L: LengthSpec>(tops: Seq<L>, count: nat, placed: bool, spacing: L) -> L {
    if !placed { L::zero_spec() } else { L::larger(L::difference(window_top::<L>(tops, 0, count), spacing), L::zero_spec()) }
}

/// The lanes a grid of `tracks` columns has: one per whole track, from 1 to `MAX_LANES`.
pub(crate) open spec fn counted<F: FrameFloat>(tracks: Num, k: nat) -> nat
    decreases k,
{
    if k <= 1 { 1 } else {
        let before = counted::<F>(tracks, (k - 1) as nat);
        if before == k - 1 && F::at_most(F::count_value(k as u32), tracks) { k } else { before }
    }
}

pub(crate) open spec fn lane_count<F: FrameFloat>(tracks: Num) -> nat {
    counted::<F>(tracks, MAX_LANES as nat)
}

proof fn counted_bounds<F: FrameFloat>(tracks: Num, k: nat)
    requires k >= 1,
    ensures 1 <= counted::<F>(tracks, k) <= k,
    decreases k,
{
    if k > 1 { counted_bounds::<F>(tracks, (k - 1) as nat); }
}

proof fn best_start_bounds<L: LengthSpec>(tops: Seq<L>, w: nat, starts: nat)
    requires starts >= 1,
    ensures best_start::<L>(tops, w, starts) < starts,
    decreases starts,
{
    if starts > 1 { best_start_bounds::<L>(tops, w, (starts - 1) as nat); }
}

}

/// The lanes of one grid as items are placed: where each lane ends.
#[derive(Clone, Copy)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verifier::allow(autoderive_clone_without_spec))]
pub(crate) struct Lanes<L> {
    pub(crate) tops: [L; MAX_LANES],
    pub(crate) count: usize,
    pub(crate) placed: bool,
}

/// Empty lanes for a grid of `tracks` columns.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(made =>
    ensures made.count == lane_count::<F>(tracks), 1 <= made.count <= MAX_LANES, !made.placed,
        made.tops@ == zero_tops::<L>(),
    no_unwind
))]
pub(crate) fn lanes_for<F: FrameFloat, L: Length>(tracks: Num) -> Lanes<L> {
    let mut count = 1usize;
    let mut k = 2usize;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant 2 <= k <= MAX_LANES + 1, count == counted::<F>(tracks, (k - 1) as nat),
        decreases MAX_LANES + 1 - k,
    ))]
    while k <= MAX_LANES {
        if count == k - 1 && F::less_or_equal(F::from_count(k as u32), tracks) {
            count = k;
        }
        k += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! { counted_bounds::<F>(tracks, MAX_LANES as nat); }
    // Written out: `[x; N]` is a call that Verus cannot show never unwinds.
    let z = L::zero();
    let tops: [L; MAX_LANES] = [
        z, z, z, z, z, z, z, z,
        z, z, z, z, z, z, z, z,
        z, z, z, z, z, z, z, z,
        z, z, z, z, z, z, z, z,
        z, z, z, z, z, z, z, z,
        z, z, z, z, z, z, z, z,
        z, z, z, z, z, z, z, z,
        z, z, z, z, z, z, z, z,
    ];
    let lanes = Lanes { tops, count, placed: false };
    #[cfg(verus_keep_ghost)]
    proof! { assert(lanes.tops@ =~= zero_tops::<L>()); }
    lanes
}

impl<L: Length> Lanes<L> {
    /// The highest end among `w` lanes from `start`.
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    #[cfg_attr(verus_keep_ghost, verus_spec(top =>
        requires start + w <= MAX_LANES,
        ensures top == window_top::<L>(self.tops@, start as int, w as nat),
        no_unwind
    ))]
    fn window_top(&self, start: usize, w: usize) -> L {
        let mut top = L::zero();
        let mut k = 0usize;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant k <= w, start + w <= MAX_LANES, top == window_top::<L>(self.tops@, start as int, k as nat),
            decreases w - k,
        ))]
        while k < w {
            top = L::max(top, self.tops[start + k]);
            k += 1;
        }
        top
    }

    /// Place an item of `extent` across `span` lanes, `spacing` below it:
    /// its first lane and the top it starts at.
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    #[cfg_attr(verus_keep_ghost, verus_spec(out =>
        ensures final(self).count == old(self).count, final(self).placed,
            1 <= old(self).count <= MAX_LANES ==> {
                &&& (final(self).tops@, out.0 as nat, out.1) == lane_step::<L>(old(self).tops@, old(self).count as nat, extent, span, spacing)
                &&& out.0 + lane_width(span, old(self).count as nat) <= old(self).count
            },
        no_unwind
    ))]
    pub(crate) fn place(&mut self, extent: L, span: u16, spacing: L) -> (usize, L) {
        // Lanes from `lanes_for` always have 1 to `MAX_LANES`; clamped for any other.
        let count = if self.count == 0 { 1 } else if self.count > MAX_LANES { MAX_LANES } else { self.count };
        let w = if span == 0 { 1usize } else { span as usize };
        let w = if w < count { w } else { count };
        let starts = count - w + 1;
        let mut best = 0usize;
        let mut best_top = self.window_top(0, w);
        let mut s = 1usize;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant 1 <= s <= starts, starts == count - w + 1, 1 <= w <= count, count <= MAX_LANES,
                self.count == old(self).count, 1 <= old(self).count <= MAX_LANES ==> count == old(self).count, self.tops@ == old(self).tops@,
                best as nat == best_start::<L>(self.tops@, w as nat, s as nat), best < s,
                best_top == window_top::<L>(self.tops@, best as int, w as nat),
            decreases starts - s,
        ))]
        while s < starts {
            let top = self.window_top(s, w);
            if L::is_before(top, best_top) {
                best = s;
                best_top = top;
            }
            s += 1;
        }
        let value = L::add(L::add(best_top, extent), spacing);
        #[cfg(verus_keep_ghost)]
        let ghost_tops = save_tops(self);
        let mut k = 0usize;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant k <= w, best + w <= count, count <= MAX_LANES, self.count == old(self).count,
                self.tops@ == raise(ghost_tops@, best as int, k as int, value),
            decreases w - k,
        ))]
        while k < w {
            self.tops[best + k] = value;
            k += 1;
            #[cfg(verus_keep_ghost)]
            proof! { assert(self.tops@ =~= raise(ghost_tops@, best as int, k as int, value)); }
        }
        self.placed = true;
        #[cfg(verus_keep_ghost)]
        proof! { assert(raise(ghost_tops@, best as int, 0, value) =~= ghost_tops@); }
        (best, best_top)
    }

    /// How far the lanes reach: the tallest, less its trailing gap.
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    #[cfg_attr(verus_keep_ghost, verus_spec(height =>
        requires self.count <= MAX_LANES,
        ensures height == lanes_height::<L>(self.tops@, self.count as nat, self.placed, spacing),
        no_unwind
    ))]
    pub(crate) fn height(&self, spacing: L) -> L {
        if !self.placed { L::zero() } else { L::max(L::sub(self.window_top(0, self.count), spacing), L::zero()) }
    }
}

#[cfg(verus_keep_ghost)]
verus! {
fn save_tops<L>(lanes: &Lanes<L>) -> (saved: Ghost<Seq<L>>)
    ensures saved@ == lanes.tops@,
    no_unwind
{
    Ghost(lanes.tops@)
}
}

#[cfg(all(test, not(verus_keep_ghost)))]
mod tests {
    use super::*;
    use crate::length::Fl;
    use crate::placement_geometry::RustFloat;
    use crate::units::Lu;

    /// The lanes after placing items of `heights` (one lane each, `gap`
    /// between), on any length type: each item's lane and top, and the
    /// height, in pixels.
    fn run<L: Length>(heights: &[Num], gap: Num) -> (alloc::vec::Vec<(usize, Num)>, Num) {
        let mut lanes = lanes_for::<RustFloat, L>(crate::units::Lu::px(3));
        let placed = heights.iter().map(|&h| { let (lane, top) = lanes.place(L::from_lu(h), 1, L::from_lu(gap)); (lane, L::to_lu(top)) }).collect();
        (placed, L::to_lu(lanes.height(L::from_lu(gap))))
    }

    #[test]
    fn items_go_to_the_lane_that_ends_highest_earliest_on_ties() {
        let heights = [Lu::px(50), Lu::px(20), Lu::px(30), Lu::px(10), Lu::px(40)];
        // Ends after each: [60,0,0] [60,30,0] [60,30,40] [60,50,40] [60,50,90].
        let expected = (alloc::vec![(0, Lu::ZERO), (1, Lu::ZERO), (2, Lu::ZERO), (1, Lu::px(30)), (2, Lu::px(40))], Lu::px(80));
        assert_eq!(run::<Fl<RustFloat>>(&heights, Lu::px(10)), expected);
        assert_eq!(run::<Lu>(&heights, Lu::px(10)), expected, "integer lengths agree");
    }

    #[test]
    fn a_spanning_item_takes_the_window_that_ends_highest() {
        fn spans<L: Length>() -> ((usize, Num), (usize, Num)) {
            let mut lanes = lanes_for::<RustFloat, L>(crate::units::Lu::px(3));
            for h in [Lu::px(100), Lu::px(10), Lu::px(30)] { lanes.place(L::from_lu(h), 1, L::zero()); }
            // Windows of two: [0,1] ends at 100, [1,2] at 30.
            let (a, at) = lanes.place(L::from_lu(Lu::px(5)), 2, L::zero());
            let (b, bt) = lanes.place(L::from_lu(Lu::px(5)), 9, L::zero());
            ((a, L::to_lu(at)), (b, L::to_lu(bt)))
        }
        assert_eq!(spans::<Fl<RustFloat>>(), ((1, Lu::px(30)), (0, Lu::px(100))));
        assert_eq!(spans::<Lu>(), ((1, Lu::px(30)), (0, Lu::px(100))));
        assert_eq!(lanes_for::<RustFloat, Lu>(Lu::HALF).count, 1);
        assert_eq!(lanes_for::<RustFloat, Lu>(Lu::px(500)).count, MAX_LANES);
        assert_eq!(lanes_for::<RustFloat, Lu>(Lu::px(3)).height(Lu::from_px(10.0)), Lu::ZERO, "no items, no height");
    }
}
