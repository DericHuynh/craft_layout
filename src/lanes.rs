//! Grid lanes (masonry, CSS's `display: grid-lanes`, `ui/STYLING.md` §5 H):
//! items in source order, each into the window of lanes that ends highest,
//! the earliest window on a tie, stacked under what those lanes hold. A
//! grid's size across its lanes is its tallest lane. The kernels are verified
//! against these specifications in the engine's float model (`FrameFloat`),
//! operation by operation, so sizing (over pre-growth extents) and placement
//! (over final sizes) run the same steps.
#![allow(unexpected_cfgs)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;
use crate::prepare_frame::FrameFloat;

/// The most lanes a grid lays out; columns past it share the last lanes'
/// rows as a uniform grid would not, so wider lane grids are clamped here.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const MAX_LANES: usize = 64;

#[cfg(verus_keep_ghost)]
verus! {

pub(crate) open spec fn zero_tops() -> Seq<f32> {
    Seq::new(MAX_LANES as nat, |i: int| 0.0f32)
}

pub(crate) open spec fn below<F: FrameFloat>(left: f32, right: f32) -> bool {
    F::at_most(left, right) && !F::number_eq(left, right)
}

/// The highest end among `k` lanes from `start` (0 for none).
pub(crate) open spec fn window_top<F: FrameFloat>(tops: Seq<f32>, start: int, k: nat) -> f32
    decreases k,
{
    if k == 0 { 0.0f32 } else { F::maximum(window_top::<F>(tops, start, (k - 1) as nat), tops[start + k - 1]) }
}

/// The earliest of the first `starts` windows of `w` lanes that ends highest.
pub(crate) open spec fn best_start<F: FrameFloat>(tops: Seq<f32>, w: nat, starts: nat) -> nat
    decreases starts,
{
    if starts <= 1 { 0 } else {
        let best = best_start::<F>(tops, w, (starts - 1) as nat);
        if below::<F>(window_top::<F>(tops, starts - 1, w), window_top::<F>(tops, best as int, w)) { (starts - 1) as nat } else { best }
    }
}

pub(crate) open spec fn raise(tops: Seq<f32>, start: int, w: int, value: f32) -> Seq<f32> {
    Seq::new(tops.len(), |i: int| if start <= i < start + w { value } else { tops[i] })
}

/// How many lanes an item of `span` takes among `count`.
pub(crate) open spec fn lane_width(span: u16, count: nat) -> nat {
    let w: nat = if span == 0 { 1 } else { span as nat };
    if w < count { w } else { count }
}

/// One item of `extent` and `span` placed: the lanes after it, its first
/// lane and the top it starts at.
pub(crate) open spec fn lane_step<F: FrameFloat>(tops: Seq<f32>, count: nat, extent: f32, span: u16, spacing: f32) -> (Seq<f32>, nat, f32) {
    let w = lane_width(span, count);
    let start = best_start::<F>(tops, w, (count - w + 1) as nat);
    let top = window_top::<F>(tops, start as int, w);
    (raise(tops, start as int, w as int, F::sum(F::sum(top, extent), spacing)), start, top)
}

/// How far the lanes reach: the tallest, less its trailing gap.
pub(crate) open spec fn lanes_height<F: FrameFloat>(tops: Seq<f32>, count: nat, placed: bool, spacing: f32) -> f32 {
    if !placed { 0.0f32 } else { F::maximum(F::difference(window_top::<F>(tops, 0, count), spacing), 0.0f32) }
}

/// The lanes a grid of `tracks` columns has: one per whole track, from 1 to `MAX_LANES`.
pub(crate) open spec fn counted<F: FrameFloat>(tracks: f32, k: nat) -> nat
    decreases k,
{
    if k <= 1 { 1 } else {
        let before = counted::<F>(tracks, (k - 1) as nat);
        if before == k - 1 && F::at_most(F::count_value(k as u32), tracks) { k } else { before }
    }
}

pub(crate) open spec fn lane_count<F: FrameFloat>(tracks: f32) -> nat {
    counted::<F>(tracks, MAX_LANES as nat)
}

proof fn counted_bounds<F: FrameFloat>(tracks: f32, k: nat)
    requires k >= 1,
    ensures 1 <= counted::<F>(tracks, k) <= k,
    decreases k,
{
    if k > 1 { counted_bounds::<F>(tracks, (k - 1) as nat); }
}

proof fn best_start_bounds<F: FrameFloat>(tops: Seq<f32>, w: nat, starts: nat)
    requires starts >= 1,
    ensures best_start::<F>(tops, w, starts) < starts,
    decreases starts,
{
    if starts > 1 { best_start_bounds::<F>(tops, w, (starts - 1) as nat); }
}

}

/// The lanes of one grid as items are placed: where each lane ends.
#[derive(Clone, Copy)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verifier::allow(autoderive_clone_without_spec))]
pub(crate) struct Lanes {
    pub(crate) tops: [f32; MAX_LANES],
    pub(crate) count: usize,
    pub(crate) placed: bool,
}

/// Empty lanes for a grid of `tracks` columns.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(made =>
    ensures made.count == lane_count::<F>(tracks), 1 <= made.count <= MAX_LANES, !made.placed,
        made.tops@ == zero_tops(),
    no_unwind
))]
pub(crate) fn lanes_for<F: FrameFloat>(tracks: f32) -> Lanes {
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
    let tops: [f32; MAX_LANES] = [
        0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32,
        0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32,
        0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32,
        0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32,
        0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32,
        0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32,
        0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32,
        0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32,
    ];
    let lanes = Lanes { tops, count, placed: false };
    #[cfg(verus_keep_ghost)]
    proof! { assert(lanes.tops@ =~= zero_tops()); }
    lanes
}

impl Lanes {
    /// The highest end among `w` lanes from `start`.
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    #[cfg_attr(verus_keep_ghost, verus_spec(top =>
        requires start + w <= MAX_LANES,
        ensures top == window_top::<F>(self.tops@, start as int, w as nat),
        no_unwind
    ))]
    fn window_top<F: FrameFloat>(&self, start: usize, w: usize) -> f32 {
        let mut top = 0.0f32;
        let mut k = 0usize;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant k <= w, start + w <= MAX_LANES, top == window_top::<F>(self.tops@, start as int, k as nat),
            decreases w - k,
        ))]
        while k < w {
            top = F::max(top, self.tops[start + k]);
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
                &&& (final(self).tops@, out.0 as nat, out.1) == lane_step::<F>(old(self).tops@, old(self).count as nat, extent, span, spacing)
                &&& out.0 + lane_width(span, old(self).count as nat) <= old(self).count
            },
        no_unwind
    ))]
    pub(crate) fn place<F: FrameFloat>(&mut self, extent: f32, span: u16, spacing: f32) -> (usize, f32) {
        // Lanes from `lanes_for` always have 1 to `MAX_LANES`; clamped for any other.
        let count = if self.count == 0 { 1 } else if self.count > MAX_LANES { MAX_LANES } else { self.count };
        let w = if span == 0 { 1usize } else { span as usize };
        let w = if w < count { w } else { count };
        let starts = count - w + 1;
        let mut best = 0usize;
        let mut best_top = self.window_top::<F>(0, w);
        let mut s = 1usize;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant 1 <= s <= starts, starts == count - w + 1, 1 <= w <= count, count <= MAX_LANES,
                self.count == old(self).count, 1 <= old(self).count <= MAX_LANES ==> count == old(self).count, self.tops@ == old(self).tops@,
                best as nat == best_start::<F>(self.tops@, w as nat, s as nat), best < s,
                best_top == window_top::<F>(self.tops@, best as int, w as nat),
            decreases starts - s,
        ))]
        while s < starts {
            let top = self.window_top::<F>(s, w);
            if F::less_than(top, best_top) {
                best = s;
                best_top = top;
            }
            s += 1;
        }
        let value = F::add(F::add(best_top, extent), spacing);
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
        ensures height == lanes_height::<F>(self.tops@, self.count as nat, self.placed, spacing),
        no_unwind
    ))]
    pub(crate) fn height<F: FrameFloat>(&self, spacing: f32) -> f32 {
        if !self.placed { 0.0f32 } else { F::max(F::subtract(self.window_top::<F>(0, self.count), spacing), 0.0f32) }
    }
}

#[cfg(verus_keep_ghost)]
verus! {
fn save_tops(lanes: &Lanes) -> (saved: Ghost<Seq<f32>>)
    ensures saved@ == lanes.tops@,
    no_unwind
{
    Ghost(lanes.tops@)
}
}

#[cfg(all(test, not(verus_keep_ghost)))]
mod tests {
    use super::*;
    use crate::placement_geometry::RustFloat;

    #[test]
    fn items_go_to_the_lane_that_ends_highest_earliest_on_ties() {
        let mut lanes = lanes_for::<RustFloat>(3.0);
        assert_eq!(lanes.count, 3);
        let placed: alloc::vec::Vec<(usize, f32)> = [50.0, 20.0, 30.0, 10.0, 40.0].iter().map(|&h| lanes.place::<RustFloat>(h, 1, 10.0)).collect();
        // Ends after each: [60,0,0] [60,30,0] [60,30,40] [60,50,40] [60,50,90].
        assert_eq!(placed, [(0, 0.0), (1, 0.0), (2, 0.0), (1, 30.0), (2, 40.0)]);
        assert_eq!(lanes.height::<RustFloat>(10.0), 80.0);
    }

    #[test]
    fn a_spanning_item_takes_the_window_that_ends_highest() {
        let mut lanes = lanes_for::<RustFloat>(3.0);
        lanes.place::<RustFloat>(100.0, 1, 0.0);
        lanes.place::<RustFloat>(10.0, 1, 0.0);
        lanes.place::<RustFloat>(30.0, 1, 0.0);
        // Windows of two: [0,1] ends at 100, [1,2] at 30.
        assert_eq!(lanes.place::<RustFloat>(5.0, 2, 0.0), (1, 30.0));
        assert_eq!(lanes.place::<RustFloat>(5.0, 9, 0.0), (0, 100.0), "a span past the lanes takes them all");
        assert_eq!(lanes_for::<RustFloat>(0.5).count, 1);
        assert_eq!(lanes_for::<RustFloat>(500.0).count, MAX_LANES);
        assert_eq!(lanes_for::<RustFloat>(3.0).height::<RustFloat>(10.0), 0.0, "no items, no height");
    }
}
