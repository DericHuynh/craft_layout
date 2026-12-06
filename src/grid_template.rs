//! Grid track templates (`MainAxisCellSize::Tracks`, `ui/STYLING.md` §4.4):
//! the size of each track from the grid's inner size, and an item's extent
//! across the tracks it spans.
//!
//! The space left after every track's base is shared by `fr` weight. A
//! flexible track whose share falls below its base freezes at the base and
//! the rest is shared again among the others, as CSS's `fr` resolution does
//! with `minmax(base, fr)` tracks. The kernels are verified against these
//! specifications in the engine's float model (`FrameFloat`), operation by
//! operation, so the specs hold for the arithmetic the solver runs.
#![allow(unexpected_cfgs)]

#[allow(unused_imports)]
use crate::units::{Factor, Lu};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;
use crate::declarations::{GridTracks, MAX_GRID_TRACKS, Track, TrackMax, TrackMin};
use crate::prepare_frame::FrameFloat;

/// Rounds of freezing: each round that freezes freezes at least one of the
/// at most eight flexible tracks.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const FREEZE_ROUNDS: usize = MAX_GRID_TRACKS;

#[cfg(verus_keep_ghost)]
verus! {
/// A space-sized track's fixed floor: its lower bound in pixels, zero for a
/// content bound (resolved before these kernels run).
pub(crate) open spec fn base_value<F: FrameFloat>(track: Track) -> Lu {
    match track.min { TrackMin::Px(px) => (px), _ => Lu::ZERO }
}

/// A track's weight in the free space: its `fr` (a 16.16 weight), zero when
/// it is not flexible.
pub(crate) open spec fn fr_value<F: FrameFloat>(track: Track) -> Factor {
    match track.max { TrackMax::Fr(fr) => (fr), _ => Factor::ZERO }
}
}

/// `base_value`.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == base_value::<F>(track), no_unwind))]
pub(crate) fn base_of<F: FrameFloat>(track: Track) -> Lu {
    match track.min { TrackMin::Px(px) => px, _ => Lu::ZERO }
}

/// `fr_value`.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == fr_value::<F>(track), no_unwind))]
pub(crate) fn fr_of<F: FrameFloat>(track: Track) -> Factor {
    match track.max { TrackMax::Fr(fr) => fr, _ => Factor::ZERO }
}

#[cfg(verus_keep_ghost)]
verus! {

/// Track `lo + k` of `t`; past the end, its first track (a window never
/// reads past its length).
pub(crate) open spec fn shifted(t: GridTracks, lo: nat, k: nat) -> Track {
    if lo + k < MAX_GRID_TRACKS as nat { t.tracks[(lo + k) as int] } else { t.tracks[0] }
}

/// The `n` tracks of `t` from `lo`, as a template of their own: what a
/// subgrid spanning them resolves.
pub(crate) open spec fn window_of(t: GridTracks, lo: nat, n: nat) -> GridTracks {
    GridTracks {
        len: n as u8,
        tracks: [shifted(t, lo, 0), shifted(t, lo, 1), shifted(t, lo, 2), shifted(t, lo, 3),
            shifted(t, lo, 4), shifted(t, lo, 5), shifted(t, lo, 6), shifted(t, lo, 7)],
        shrink: t.shrink,
    }
}

/// `n` equal flexible tracks: a uniform grid's cells, for a subgrid.
pub(crate) open spec fn uniform(n: nat) -> GridTracks {
    let flexible = Track { min: TrackMin::Px(crate::units::Lu(0)), max: TrackMax::Fr(crate::units::Factor(crate::units::PER_ONE)) };
    GridTracks { len: n as u8, tracks: [flexible, flexible, flexible, flexible, flexible, flexible, flexible, flexible], shrink: false }
}

/// The tracks a template holds, at most `MAX_GRID_TRACKS` whatever its count says.
pub(crate) open spec fn tracks_len(t: GridTracks) -> nat {
    if t.len as nat <= MAX_GRID_TRACKS as nat { t.len as nat } else { MAX_GRID_TRACKS as nat }
}

pub(crate) open spec fn gap_count(t: GridTracks) -> u32 {
    if tracks_len(t) > 0 { (tracks_len(t) - 1) as u32 } else { 0u32 }
}

pub(crate) open spec fn below<F: FrameFloat>(left: Lu, right: Lu) -> bool {
    F::at_most(left, right) && !F::number_eq(left, right)
}

/// Track `k` still shares the free space: it is flexible and not frozen.
pub(crate) open spec fn movable<F: FrameFloat>(t: GridTracks, frozen: Seq<bool>, k: int) -> bool {
    0 <= k < tracks_len(t) && k < frozen.len() && !frozen[k] && fr_value::<F>(t.tracks[k]).0 > 0
}

/// The bases of the tracks that no longer share, and the weight of those
/// that do, over the first `i` tracks, summed in order.
pub(crate) open spec fn totals<F: FrameFloat>(t: GridTracks, frozen: Seq<bool>, i: nat) -> (Lu, Factor)
    decreases i,
{
    if i == 0 { (Lu::ZERO, Factor::ZERO) } else {
        let (fixed, weight) = totals::<F>(t, frozen, (i - 1) as nat);
        let k = i - 1;
        if k >= tracks_len(t) { (fixed, weight) }
        else if movable::<F>(t, frozen, k) { (fixed, crate::units::factor_sum(weight, fr_value::<F>(t.tracks[k]))) }
        else { (F::sum(fixed, base_value::<F>(t.tracks[k])), weight) }
    }
}

/// The free space per unit of weight, never below zero.
pub(crate) open spec fn unit_of<F: FrameFloat>(budget: Lu, fixed: Lu, weight: Factor) -> Factor {
    if weight.0 > 0 {
        let unit = crate::units::per_weight(F::difference(budget, fixed), weight);
        if unit.0 > 0 { unit } else { Factor(0) }
    } else { Factor(0) }
}

/// Track `k` shares less than its base at `unit`.
pub(crate) open spec fn violates<F: FrameFloat>(t: GridTracks, frozen: Seq<bool>, unit: Factor, k: int) -> bool {
    movable::<F>(t, frozen, k) && below::<F>(crate::units::apportioned(unit, fr_value::<F>(t.tracks[k])), base_value::<F>(t.tracks[k]))
}

pub(crate) open spec fn frozen_after<F: FrameFloat>(t: GridTracks, frozen: Seq<bool>, unit: Factor) -> Seq<bool> {
    Seq::new(MAX_GRID_TRACKS as nat, |k: int| frozen[k] || violates::<F>(t, frozen, unit, k))
}

pub(crate) open spec fn any_violation<F: FrameFloat>(t: GridTracks, frozen: Seq<bool>, unit: Factor) -> bool {
    exists|k: int| 0 <= k < MAX_GRID_TRACKS && violates::<F>(t, frozen, unit, k)
}

/// The unit the freeze rounds settle on, with `fuel` rounds left.
pub(crate) open spec fn resolve<F: FrameFloat>(t: GridTracks, budget: Lu, frozen: Seq<bool>, fuel: nat) -> Factor
    decreases fuel,
{
    let (fixed, weight) = totals::<F>(t, frozen, MAX_GRID_TRACKS as nat);
    let unit = unit_of::<F>(budget, fixed, weight);
    if fuel == 0 || !any_violation::<F>(t, frozen, unit) { unit }
    else { resolve::<F>(t, budget, frozen_after::<F>(t, frozen, unit), (fuel - 1) as nat) }
}

pub(crate) open spec fn no_frozen() -> Seq<bool> {
    Seq::new(MAX_GRID_TRACKS as nat, |k: int| false)
}

/// The space the tracks share: the inner size less the gaps between them.
pub(crate) open spec fn shared_space<F: FrameFloat>(t: GridTracks, inner: Lu, spacing: Lu) -> Lu {
    F::maximum(F::difference(inner, F::product(spacing, F::count_value(gap_count(t)))), Lu::ZERO)
}

pub(crate) open spec fn unit<F: FrameFloat>(t: GridTracks, inner: Lu, spacing: Lu) -> Factor {
    resolve::<F>(t, shared_space::<F>(t, inner, spacing), no_frozen(), FREEZE_ROUNDS as nat)
}

/// The bases of the first `i` tracks, summed in order.
pub(crate) open spec fn base_total<F: FrameFloat>(t: GridTracks, i: nat) -> Lu
    decreases i,
{
    if i == 0 { Lu::ZERO } else {
        let before = base_total::<F>(t, (i - 1) as nat);
        if i - 1 < tracks_len(t) { F::sum(before, base_value::<F>(t.tracks[i - 1])) } else { before }
    }
}

/// The factor every track scales by when the bases overflow the space and
/// the template shrinks them.
pub(crate) open spec fn scale_of<F: FrameFloat>(t: GridTracks, space: Lu) -> Option<Factor> {
    let total = base_total::<F>(t, MAX_GRID_TRACKS as nat);
    if t.shrink && below::<F>(space, total) { Some(crate::units::ratio_of(space, total)) } else { None }
}

/// Track `k`'s size at `unit`: its base, or its share when that is more;
/// its scaled base when the bases overflow.
pub(crate) open spec fn track_size<F: FrameFloat>(track: Track, unit: Factor, scale: Option<Factor>) -> Lu {
    match scale {
        Some(factor) => crate::units::scaled(base_value::<F>(track), factor),
        None => if fr_value::<F>(track).0 > 0 { F::maximum(base_value::<F>(track), crate::units::apportioned(unit, fr_value::<F>(track))) } else { base_value::<F>(track) },
    }
}

/// The `count` tracks from `start` and the gaps between them, summed in order.
pub(crate) open spec fn span_sum<F: FrameFloat>(t: GridTracks, unit: Factor, scale: Option<Factor>, spacing: Lu, start: nat, count: nat) -> Lu
    decreases count,
{
    if count == 0 { Lu::ZERO } else {
        let before = span_sum::<F>(t, unit, scale, spacing, start, (count - 1) as nat);
        let size = track_size::<F>(t.tracks[start + count - 1], unit, scale);
        if count == 1 { F::sum(before, size) } else { F::sum(F::sum(before, spacing), size) }
    }
}

/// How many tracks an item at `column` spanning `span` covers.
pub(crate) open spec fn covered(t: GridTracks, column: u32, span: u16) -> nat {
    let span = if span == 0 { 1nat } else { span as nat };
    let len = tracks_len(t);
    if column as nat >= len { 0 } else if column as nat + span > len { (len - column as nat) as nat } else { span }
}

/// The extent of an item at `column` spanning `span` in a grid `inner` wide.
pub(crate) open spec fn span_extent<F: FrameFloat>(t: GridTracks, inner: Lu, spacing: Lu, column: u32, span: u16) -> Lu {
    let start = if column as nat >= tracks_len(t) { 0nat } else { column as nat };
    span_sum::<F>(t, unit::<F>(t, inner, spacing), scale_of::<F>(t, shared_space::<F>(t, inner, spacing)), spacing,
        start, covered(t, column, span))
}

/// A grid sized by its content: every track at `cell` per `fr` unit (or
/// its base), and the gaps.
pub(crate) open spec fn content_extent<F: FrameFloat>(t: GridTracks, cell: Lu, spacing: Lu) -> Lu {
    span_sum::<F>(t, crate::units::per_weight(cell, Factor(crate::units::PER_ONE)), None, spacing, 0, tracks_len(t))
}

proof fn base_step<F: FrameFloat>(t: GridTracks, i: nat)
    ensures base_total::<F>(t, i + 1) == if i < tracks_len(t) { F::sum(base_total::<F>(t, i), base_value::<F>(t.tracks[i as int])) }
        else { base_total::<F>(t, i) },
{
    reveal_with_fuel(base_total, 2);
}

proof fn totals_step<F: FrameFloat>(t: GridTracks, frozen: Seq<bool>, i: nat)
    ensures totals::<F>(t, frozen, i + 1) == {
        let (fixed, weight) = totals::<F>(t, frozen, i);
        if i >= tracks_len(t) { (fixed, weight) }
        else if movable::<F>(t, frozen, i as int) { (fixed, crate::units::factor_sum(weight, fr_value::<F>(t.tracks[i as int]))) }
        else { (F::sum(fixed, base_value::<F>(t.tracks[i as int])), weight) }
    },
{
    reveal_with_fuel(totals, 2);
}

proof fn span_step<F: FrameFloat>(t: GridTracks, unit: Factor, scale: Option<Factor>, spacing: Lu, start: nat, count: nat)
    ensures span_sum::<F>(t, unit, scale, spacing, start, count + 1) == {
        let before = span_sum::<F>(t, unit, scale, spacing, start, count);
        let size = track_size::<F>(t.tracks[(start + count) as int], unit, scale);
        if count == 0 { F::sum(before, size) } else { F::sum(F::sum(before, spacing), size) }
    },
{
    reveal_with_fuel(span_sum, 2);
}

} // verus!

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out => ensures out as nat == tracks_len(*t), out <= MAX_GRID_TRACKS, no_unwind))]
fn len_of(t: &GridTracks) -> usize {
    if t.len as usize <= MAX_GRID_TRACKS { t.len as usize } else { MAX_GRID_TRACKS }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    requires frozen@.len() == MAX_GRID_TRACKS,
    ensures out == totals::<F>(*t, frozen@, MAX_GRID_TRACKS as nat),
    no_unwind
))]
fn sum_tracks<F: FrameFloat>(t: &GridTracks, frozen: &[bool; MAX_GRID_TRACKS]) -> (Lu, Factor) {
    let len = len_of(t);
    let mut fixed = Lu::ZERO;
    let mut weight = Factor::ZERO;
    let mut k = 0usize;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant k <= MAX_GRID_TRACKS, frozen@.len() == MAX_GRID_TRACKS, len as nat == tracks_len(*t),
            (fixed, weight) == totals::<F>(*t, frozen@, k as nat),
        decreases MAX_GRID_TRACKS - k,
    ))]
    while k < MAX_GRID_TRACKS {
        #[cfg(verus_keep_ghost)]
        proof! { totals_step::<F>(*t, frozen@, k as nat); }
        if k < len {
            let track = t.tracks[k];
            if !frozen[k] && fr_of::<F>(track).0 > 0 {
                weight = weight.add(fr_of::<F>(track));
            } else {
                fixed = F::add(fixed, base_of::<F>(track));
            }
        }
        k += 1;
    }
    (fixed, weight)
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out => ensures out == unit_of::<F>(budget, fixed, weight), no_unwind))]
fn unit_from<F: FrameFloat>(budget: Lu, fixed: Lu, weight: Factor) -> Factor {
    if weight.0 > 0 {
        let unit = F::subtract(budget, fixed).per(weight);
        if unit.0 > 0 { unit } else { Factor::ZERO }
    } else { Factor::ZERO }
}

/// Freeze the tracks that share less than their base at `unit`; whether any did.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(any =>
    requires old(frozen)@.len() == MAX_GRID_TRACKS,
    ensures final(frozen)@ == frozen_after::<F>(*t, old(frozen)@, unit),
        any == any_violation::<F>(*t, old(frozen)@, unit),
    no_unwind
))]
fn freeze<F: FrameFloat>(t: &GridTracks, frozen: &mut [bool; MAX_GRID_TRACKS], unit: Factor) -> bool {
    #[cfg(verus_keep_ghost)]
    let before = ghost_frozen(frozen);
    let len = len_of(t);
    let mut any = false;
    let mut k = 0usize;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant k <= MAX_GRID_TRACKS, frozen@.len() == MAX_GRID_TRACKS, before@.len() == MAX_GRID_TRACKS,
            len as nat == tracks_len(*t),
            forall|j: int| 0 <= j < k ==> frozen@[j] == (before@[j] || violates::<F>(*t, before@, unit, j)),
            forall|j: int| k <= j < MAX_GRID_TRACKS ==> frozen@[j] == before@[j],
            any ==> exists|j: int| 0 <= j < k && #[trigger] violates::<F>(*t, before@, unit, j),
            !any ==> forall|j: int| 0 <= j < k ==> !#[trigger] violates::<F>(*t, before@, unit, j),
        decreases MAX_GRID_TRACKS - k,
    ))]
    while k < MAX_GRID_TRACKS {
        #[cfg(verus_keep_ghost)]
        proof! { assert(frozen@[k as int] == before@[k as int]); }
        let hit = if k < len {
            let track = t.tracks[k];
            !frozen[k] && fr_of::<F>(track).0 > 0 && F::less_than(unit.apportion(fr_of::<F>(track)), base_of::<F>(track))
        } else { false };
        #[cfg(verus_keep_ghost)]
        proof! { assert(hit == violates::<F>(*t, before@, unit, k as int)); }
        if hit {
            frozen[k] = true;
            any = true;
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            if hit {
                assert(violates::<F>(*t, before@, unit, k as int));
            } else if any {
                let j = choose|j: int| 0 <= j < k && #[trigger] violates::<F>(*t, before@, unit, j);
                assert(0 <= j < k + 1 && violates::<F>(*t, before@, unit, j));
            } else {
                assert forall|j: int| 0 <= j < k + 1 implies !#[trigger] violates::<F>(*t, before@, unit, j) by {
                    if j == k { assert(!hit); }
                }
            }
        }
        k += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(frozen@ =~= frozen_after::<F>(*t, before@, unit));
        if any {
            let j = choose|j: int| 0 <= j < MAX_GRID_TRACKS && #[trigger] violates::<F>(*t, before@, unit, j);
            assert(any_violation::<F>(*t, before@, unit));
        } else {
            assert(!any_violation::<F>(*t, before@, unit));
        }
    }
    any
}

#[cfg(verus_keep_ghost)]
verus! {
fn ghost_tracks(tracks: &[Track; MAX_GRID_TRACKS]) -> (out: Ghost<Seq<Track>>)
    ensures out@ == tracks@,
    no_unwind
{
    Ghost(tracks@)
}

fn ghost_frozen(frozen: &[bool; MAX_GRID_TRACKS]) -> (out: Ghost<Seq<bool>>)
    ensures out@ == frozen@,
    no_unwind
{
    Ghost(frozen@)
}
}

/// The space the tracks share in a grid `inner` wide.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out => ensures out == shared_space::<F>(*t, inner, spacing), no_unwind))]
fn space_of<F: FrameFloat>(t: &GridTracks, inner: Lu, spacing: Lu) -> Lu {
    let len = len_of(t);
    let gaps = if len > 0 { len as u32 - 1 } else { 0 };
    #[cfg(verus_keep_ghost)]
    proof! { assert(gaps == gap_count(*t)); }
    F::max(F::subtract(inner, F::multiply(spacing, F::from_count(gaps))), Lu::ZERO)
}

/// How `t` sizes its tracks in a grid `inner` wide: the unit per `fr`, and
/// the scale of overflowing bases when it shrinks them.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    ensures out.0 == unit::<F>(*t, inner, spacing), out.1 == scale_of::<F>(*t, shared_space::<F>(*t, inner, spacing)),
    no_unwind
))]
pub(crate) fn track_sizing<F: FrameFloat>(t: &GridTracks, inner: Lu, spacing: Lu) -> (Factor, Option<Factor>) {
    (track_unit::<F>(t, inner, spacing), bases_scale::<F>(t, space_of::<F>(t, inner, spacing)))
}

/// The `n` tracks of `t` from `lo` (`n` at most `MAX_GRID_TRACKS`).
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    requires n <= MAX_GRID_TRACKS,
    ensures out == window_of(*t, lo as nat, n as nat),
    no_unwind
))]
pub(crate) fn window(t: &GridTracks, lo: usize, n: usize) -> GridTracks {
    let empty = Track { min: TrackMin::Px(Lu::ZERO), max: TrackMax::Px(Lu::ZERO) };
    let mut tracks = [empty, empty, empty, empty, empty, empty, empty, empty];
    let mut k = 0usize;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant k <= MAX_GRID_TRACKS,
            forall|j: int| 0 <= j < k ==> tracks[j] == shifted(*t, lo as nat, j as nat),
        decreases MAX_GRID_TRACKS - k,
    ))]
    while k < MAX_GRID_TRACKS {
        let inside = lo < MAX_GRID_TRACKS && k < MAX_GRID_TRACKS - lo;
        #[cfg(verus_keep_ghost)]
        proof! { assert(inside == ((lo as nat + k as nat) < MAX_GRID_TRACKS as nat)); }
        let value = if inside { t.tracks[lo + k] } else { t.tracks[0] };
        #[cfg(verus_keep_ghost)]
        proof! {
            if inside { assert(value == t.tracks[(lo as nat + k as nat) as int]); }
            assert(value == shifted(*t, lo as nat, k as nat));
        }
        #[cfg(verus_keep_ghost)]
        let before = ghost_tracks(&tracks);
        tracks[k] = value;
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|j: int| 0 <= j < k + 1 implies tracks[j] == shifted(*t, lo as nat, j as nat) by {
                if j < k { assert(tracks[j] == before@[j]); }
            }
        }
        k += 1;
    }
    let out = GridTracks { len: n as u8, tracks, shrink: t.shrink };
    #[cfg(verus_keep_ghost)]
    proof! {
        let expected = window_of(*t, lo as nat, n as nat);
        assert forall|j: int| 0 <= j < MAX_GRID_TRACKS implies out.tracks[j] == expected.tracks[j] by {
            assert(tracks[j] == shifted(*t, lo as nat, j as nat));
        }
        assert(out.tracks@ =~= expected.tracks@);
        assert(out.tracks == expected.tracks);
    }
    out
}

/// `n` equal flexible tracks (`n` at most `MAX_GRID_TRACKS`).
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out => requires n <= MAX_GRID_TRACKS, ensures out == uniform(n as nat), no_unwind))]
pub(crate) fn uniform_tracks(n: usize) -> GridTracks {
    let flexible = Track { min: TrackMin::Px(Lu::ZERO), max: TrackMax::Fr(Factor::ONE) };
    GridTracks { len: n as u8, tracks: [flexible, flexible, flexible, flexible, flexible, flexible, flexible, flexible], shrink: false }
}

/// The free space per `fr` unit of `t` in a grid `inner` wide.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out => ensures out == unit::<F>(*t, inner, spacing), no_unwind))]
pub(crate) fn track_unit<F: FrameFloat>(t: &GridTracks, inner: Lu, spacing: Lu) -> Factor {
    let budget = space_of::<F>(t, inner, spacing);
    let mut frozen = [false, false, false, false, false, false, false, false];
    #[cfg(verus_keep_ghost)]
    proof! { assert(frozen@ =~= no_frozen()); }
    let mut fuel = FREEZE_ROUNDS;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant frozen@.len() == MAX_GRID_TRACKS, fuel <= FREEZE_ROUNDS,
            resolve::<F>(*t, budget, frozen@, fuel as nat) == unit::<F>(*t, inner, spacing),
        decreases fuel,
    ))]
    loop {
        let (fixed, weight) = sum_tracks::<F>(t, &frozen);
        let unit = unit_from::<F>(budget, fixed, weight);
        if fuel == 0 { return unit; }
        #[cfg(verus_keep_ghost)]
        let before = ghost_frozen(&frozen);
        if !freeze::<F>(t, &mut frozen, unit) { return unit; }
        #[cfg(verus_keep_ghost)]
        proof! { assert(resolve::<F>(*t, budget, before@, fuel as nat) == resolve::<F>(*t, budget, frozen@, (fuel - 1) as nat)); }
        fuel -= 1;
    }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out => ensures out == track_size::<F>(track, unit, scale), no_unwind))]
fn size_of<F: FrameFloat>(track: Track, unit: Factor, scale: Option<Factor>) -> Lu {
    match scale {
        Some(factor) => base_of::<F>(track).scale(factor),
        None => if fr_of::<F>(track).0 > 0 { F::max(base_of::<F>(track), unit.apportion(fr_of::<F>(track))) } else { base_of::<F>(track) },
    }
}

/// The scale for overflowing bases in `space`, when the template shrinks them.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out => ensures out == scale_of::<F>(*t, space), no_unwind))]
fn bases_scale<F: FrameFloat>(t: &GridTracks, space: Lu) -> Option<Factor> {
    let len = len_of(t);
    let mut total = Lu::ZERO;
    let mut k = 0usize;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant k <= MAX_GRID_TRACKS, len as nat == tracks_len(*t), total == base_total::<F>(*t, k as nat),
        decreases MAX_GRID_TRACKS - k,
    ))]
    while k < MAX_GRID_TRACKS {
        #[cfg(verus_keep_ghost)]
        proof! { base_step::<F>(*t, k as nat); }
        if k < len { total = F::add(total, base_of::<F>(t.tracks[k])); }
        k += 1;
    }
    if t.shrink && F::less_than(space, total) { Some(space.ratio_to(total)) } else { None }
}

/// The tracks from `start`, `count` of them, at `unit`, with the gaps between.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    requires start + count <= tracks_len(*t),
    ensures out == span_sum::<F>(*t, unit, scale, spacing, start as nat, count as nat),
    no_unwind
))]
fn sum_span<F: FrameFloat>(t: &GridTracks, unit: Factor, scale: Option<Factor>, spacing: Lu, start: usize, count: usize) -> Lu {
    let mut total = Lu::ZERO;
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= count, start + count <= tracks_len(*t), tracks_len(*t) <= MAX_GRID_TRACKS,
            total == span_sum::<F>(*t, unit, scale, spacing, start as nat, i as nat),
        decreases count - i,
    ))]
    while i < count {
        #[cfg(verus_keep_ghost)]
        proof! { span_step::<F>(*t, unit, scale, spacing, start as nat, i as nat); }
        let size = size_of::<F>(t.tracks[start + i], unit, scale);
        total = if i == 0 { F::add(total, size) } else { F::add(F::add(total, spacing), size) };
        i += 1;
    }
    total
}

/// The extent of an item at `column` spanning `span` tracks of `t`, in a
/// grid whose inner size is `inner`.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    ensures out == span_extent::<F>(*t, inner, spacing, column, span),
    no_unwind
))]
pub(crate) fn item_extent<F: FrameFloat>(t: &GridTracks, inner: Lu, spacing: Lu, column: u32, span: u16) -> Lu {
    let (unit, scale) = track_sizing::<F>(t, inner, spacing);
    let len = len_of(t);
    let span = if span == 0 { 1usize } else { span as usize };
    let start = column as usize;
    let count = if start >= len { 0 } else if start + span > len { len - start } else { span };
    let start = if start >= len { 0 } else { start };
    sum_span::<F>(t, unit, scale, spacing, start, count)
}

/// The extent of a grid sized by its content, each flexible track `cell`
/// per `fr` unit.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    ensures out == content_extent::<F>(*t, cell, spacing),
    no_unwind
))]
pub(crate) fn content_size<F: FrameFloat>(t: &GridTracks, cell: Lu, spacing: Lu) -> Lu {
    // A share of `cell` per unit `fr`.
    sum_span::<F>(t, cell.per(Factor::ONE), None, spacing, 0, len_of(t))
}

/// Where the track `column` starts, from the grid's inner start: the tracks
/// before it and a gap after each.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
pub(crate) fn track_offset<F: FrameFloat>(t: &GridTracks, unit: Factor, scale: Option<Factor>, spacing: Lu, column: u32) -> Lu {
    let len = len_of(t);
    let end = if (column as usize) < len { column as usize } else { len };
    let mut offset = Lu::ZERO;
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost, verus_spec(invariant i <= end, end <= len, len <= MAX_GRID_TRACKS, decreases end - i))]
    while i < end {
        offset = F::add(F::add(offset, size_of::<F>(t.tracks[i], unit, scale)), spacing);
        i += 1;
    }
    offset
}

#[cfg(all(test, not(verus_keep_ghost)))]
mod tests {
    use crate::Lu;
    use super::*;
    use crate::placement_geometry::RustFloat;

    fn tracks(list: &[Track]) -> GridTracks { GridTracks::new(list).unwrap() }

    #[test]
    fn fixed_and_flexible_tracks_share_the_rest() {
        let t = tracks(&[Track::px(Lu::px(100)), Track::fr(Factor::ONE), Track::fr(Factor::whole(3))]);
        // 500 inner, two 10 gaps: 380 to share after 100, 1:3.
        let extents: [Lu; 3] = core::array::from_fn(|c| item_extent::<RustFloat>(&t, Lu::px(500), Lu::px(10), c as u32, 1));
        assert_eq!(extents, [Lu::px(100), Lu::px(95), Lu::px(285)]);
        assert_eq!(item_extent::<RustFloat>(&t, Lu::px(500), Lu::px(10), 1, 2), Lu::px(390), "two tracks and the gap between");
        assert_eq!(item_extent::<RustFloat>(&t, Lu::px(500), Lu::px(10), 2, 5), Lu::px(285), "a span past the end stops at the last track");
    }

    #[test]
    fn a_minmax_track_freezes_at_its_base() {
        let t = tracks(&[Track::minmax(Lu::px(150), Factor::ONE), Track::fr(Factor::ONE)]);
        // 200 to share: 100 each would put the first below 150, so it
        // freezes there and the other gets 50.
        assert_eq!([item_extent::<RustFloat>(&t, Lu::px(200), Lu::ZERO, 0, 1), item_extent::<RustFloat>(&t, Lu::px(200), Lu::ZERO, 1, 1)], [Lu::px(150), Lu::px(50)]);
        // With room, both share evenly.
        assert_eq!([item_extent::<RustFloat>(&t, Lu::px(400), Lu::ZERO, 0, 1), item_extent::<RustFloat>(&t, Lu::px(400), Lu::ZERO, 1, 1)], [Lu::px(200), Lu::px(200)]);
    }

    #[test]
    fn content_size_fits_the_widest_item_per_fr() {
        let t = tracks(&[Track::px(Lu::px(50)), Track::fr(Factor::ONE), Track::fr(Factor::whole(2))]);
        assert_eq!(content_size::<RustFloat>(&t, Lu::px(30), Lu::px(4)), Lu::px(50) + Lu::px(4) + Lu::px(30) + Lu::px(4) + Lu::px(60));
        assert_eq!(track_offset::<RustFloat>(&t, Lu::px(30).per(Factor::ONE), None, Lu::px(4), 2), Lu::px(50) + Lu::px(4) + Lu::px(30) + Lu::px(4));
    }

    #[test]
    fn overflowing_bases_overflow_unless_the_template_shrinks_them() {
        let t = tracks(&[Track::px(Lu::px(200)), Track::minmax(Lu::px(100), Factor::ONE)]);
        // 150 for 300 of bases: they overflow.
        assert_eq!([item_extent::<RustFloat>(&t, Lu::px(150), Lu::ZERO, 0, 1), item_extent::<RustFloat>(&t, Lu::px(150), Lu::ZERO, 1, 1)], [Lu::px(200), Lu::px(100)]);
        // Shrunk in proportion: half each.
        let t = t.shrink_bases();
        assert_eq!([item_extent::<RustFloat>(&t, Lu::px(150), Lu::ZERO, 0, 1), item_extent::<RustFloat>(&t, Lu::px(150), Lu::ZERO, 1, 1)], [Lu::px(100), Lu::px(50)]);
        let (unit, scale) = track_sizing::<RustFloat>(&t, Lu::px(150), Lu::ZERO);
        assert_eq!(track_offset::<RustFloat>(&t, unit, scale, Lu::ZERO, 1), Lu::px(100));
        // With room, a shrinking template sizes as any other.
        assert_eq!([item_extent::<RustFloat>(&t, Lu::px(400), Lu::ZERO, 0, 1), item_extent::<RustFloat>(&t, Lu::px(400), Lu::ZERO, 1, 1)], [Lu::px(200), Lu::px(200)]);
    }
}
