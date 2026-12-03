//! Which grid axes size their tracks from the items in them
//! (`grid_sizing`): a template with a track that reads its items, or
//! implicit tracks (`LayoutParams::implicit_tracks`).
//!
//! On such an axis the grid's Final lists its items' declarations among its
//! inputs and, once published, sizes the tracks (`FinishEffect::ResolveTracks`);
//! its items' extents and placement read those sizes. Other axes keep the
//! template kernels (`grid_template`) or the uniform cells.
#![allow(unexpected_cfgs)]

#[allow(unused_imports)]
use crate::units::Num;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;
use crate::declarations::{Axis, ChildrenLayout, GridTracks, LayoutParams, MainAxisCellSize, MAX_GRID_TRACKS, Track, TrackMax, TrackMin};
use crate::prepare_frame::FrameFloat;
#[cfg(verus_keep_ghost)]
use crate::grid_template::tracks_len;

#[cfg(verus_keep_ghost)]
verus! {

/// A track sized by the space alone: fixed (`px`, both bounds the same
/// number) or flexible over a fixed floor (`fr`, `minmax(px, fr)`).
pub(crate) open spec fn sized_by_space<F: FrameFloat>(track: Track) -> bool {
    match track.min {
        TrackMin::Px(low) => match track.max {
            TrackMax::Px(high) => F::number_eq(F::length_value(low), F::length_value(high)),
            TrackMax::Fr(_) => true,
            _ => false,
        },
        _ => false,
    }
}

/// Some track of `t` reads the items in it (or grows between two fixed sizes).
pub(crate) open spec fn reads_items<F: FrameFloat>(t: GridTracks) -> bool {
    exists|k: int| 0 <= k < tracks_len(t) && !#[trigger] sized_by_space::<F>(t.tracks[k])
}

/// A grid whose tracks across `vertical` are sized by their items: its
/// template there has a track that reads them, or it has implicit tracks
/// there. Implicit columns count only beside a column template. Lanes have
/// no rows (their items stack by their content), so none across the main
/// axis of a grid in lanes.
pub(crate) open spec fn sized_axis<F: FrameFloat>(params: LayoutParams, vertical: bool) -> bool {
    match params.children_layout {
        ChildrenLayout::Grid { columns, main_axis, lanes, .. } => {
            let implicit = (if vertical { params.implicit_tracks.y } else { params.implicit_tracks.x }) is Some;
            if (main_axis is Y) == vertical {
                match columns { MainAxisCellSize::Tracks(t) => implicit || reads_items::<F>(t), _ => false }
            } else {
                !lanes && (implicit || match params.grid_rows { Some(t) => reads_items::<F>(t), None => false })
            }
        },
        _ => false,
    }
}

/// Track `k` of a grid across `vertical`: its template's, or past it its
/// implicit track.
pub(crate) open spec fn track_at(params: LayoutParams, vertical: bool, k: nat) -> Option<Track> {
    match params.children_layout {
        ChildrenLayout::Grid { columns, main_axis, .. } => {
            let template = if (main_axis is Y) == vertical {
                match columns { MainAxisCellSize::Tracks(t) => Some(t), _ => None }
            } else { params.grid_rows };
            let implicit = if vertical { params.implicit_tracks.y } else { params.implicit_tracks.x };
            match template {
                Some(t) if k < tracks_len(t) => Some(t.tracks[k as int]),
                _ => implicit,
            }
        },
        _ => None,
    }
}

/// Over `n` tracks from `start`: whether one has an `auto` lower bound, and
/// whether one is flexible.
pub(crate) open spec fn spanned_bounds(params: LayoutParams, vertical: bool, start: nat, n: nat) -> (bool, bool)
    decreases n,
{
    if n == 0 { (false, false) } else {
        let (auto, flexible) = spanned_bounds(params, vertical, start, (n - 1) as nat);
        let track = track_at(params, vertical, (start + n - 1) as nat);
        (auto || (track is Some && track->Some_0.min is Auto), flexible || (track is Some && track->Some_0.max is Fr))
    }
}

/// Whether an item's automatic minimum (`Size::Automatic`) is a floor: in a
/// grid, when it spans across `vertical` (from its `column` on the main
/// axis, its `row` across it) a track with an `auto` lower bound and,
/// spanning several, no flexible one; outside a grid, always.
pub(crate) open spec fn automatic_floor(parent: LayoutParams, vertical: bool, column: u32, row: u32, span: u16) -> bool {
    match parent.children_layout {
        ChildrenLayout::Grid { main_axis, .. } => {
            let start = if (main_axis is Y) == vertical { column } else { row };
            let n: nat = if span == 0 { 1 } else { span as nat };
            let (auto, flexible) = spanned_bounds(parent, vertical, start as nat, n);
            auto && (n == 1 || !flexible)
        },
        _ => true,
    }
}

/// Over `n` tracks from `start`: their fixed (`px`) maxima and the `gap`s
/// between them, summed in order, when every one has a fixed maximum.
pub(crate) open spec fn fixed_limit<F: FrameFloat>(params: LayoutParams, vertical: bool, start: nat, n: nat, gap: Num) -> Option<Num>
    decreases n,
{
    if n == 0 { Some(Num::ZERO) } else {
        match fixed_limit::<F>(params, vertical, start, (n - 1) as nat, gap) {
            Some(before) => match track_at(params, vertical, (start + n - 1) as nat) {
                Some(track) => match track.max {
                    TrackMax::Px(px) => Some(if n == 1 { F::sum(before, F::length_value(px)) } else { F::sum(F::sum(before, gap), F::length_value(px)) }),
                    _ => None,
                },
                None => None,
            },
            None => None,
        }
    }
}

/// CSS's cap on an item's automatic minimum in a grid: when every track it
/// spans across `vertical` has a fixed maximum, their extent (with the gaps).
pub(crate) open spec fn automatic_cap<F: FrameFloat>(parent: LayoutParams, vertical: bool, column: u32, row: u32, span: u16) -> Option<Num> {
    match parent.children_layout {
        ChildrenLayout::Grid { main_axis, spacing_x, spacing_y, .. } => {
            let start = if (main_axis is Y) == vertical { column } else { row };
            let n: nat = if span == 0 { 1 } else { span as nat };
            fixed_limit::<F>(parent, vertical, start as nat, n, if vertical { F::length_value(spacing_y) } else { F::length_value(spacing_x) })
        },
        _ => None,
    }
}

proof fn fixed_step<F: FrameFloat>(params: LayoutParams, vertical: bool, start: nat, n: nat, gap: Num)
    ensures fixed_limit::<F>(params, vertical, start, n + 1, gap) == match fixed_limit::<F>(params, vertical, start, n, gap) {
        Some(before) => match track_at(params, vertical, start + n) {
            Some(track) => match track.max {
                TrackMax::Px(px) => Some(if n == 0 { F::sum(before, F::length_value(px)) } else { F::sum(F::sum(before, gap), F::length_value(px)) }),
                _ => None,
            },
            None => None,
        },
        None => None,
    },
{
    reveal_with_fuel(fixed_limit, 2);
}

proof fn spanned_step(params: LayoutParams, vertical: bool, start: nat, n: nat)
    ensures spanned_bounds(params, vertical, start, n + 1) == {
        let (auto, flexible) = spanned_bounds(params, vertical, start, n);
        let track = track_at(params, vertical, start + n);
        (auto || (track is Some && track->Some_0.min is Auto), flexible || (track is Some && track->Some_0.max is Fr))
    },
{
    reveal_with_fuel(spanned_bounds, 2);
}

} // verus!

/// Track `k` of a grid across `vertical` (`track_at`).
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out => ensures out == track_at(*params, vertical, k as nat), no_unwind))]
fn track_of(params: &LayoutParams, vertical: bool, k: u64) -> Option<Track> {
    let ChildrenLayout::Grid { columns, main_axis, .. } = params.children_layout else { return None; };
    let template = if matches!(main_axis, Axis::Y) == vertical {
        match columns { MainAxisCellSize::Tracks(t) => Some(t), _ => None }
    } else { params.grid_rows };
    let implicit = if vertical { params.implicit_tracks.y } else { params.implicit_tracks.x };
    match template {
        Some(t) if k < len_of(&t) as u64 => Some(t.tracks[k as usize]),
        _ => implicit,
    }
}

/// Whether an item's automatic minimum is a floor (`automatic_floor`).
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out => ensures out == automatic_floor(*parent, vertical, column, row, span), no_unwind))]
pub(crate) fn automatic_floor_of(parent: &LayoutParams, vertical: bool, column: u32, row: u32, span: u16) -> bool {
    let ChildrenLayout::Grid { main_axis, .. } = parent.children_layout else { return true; };
    let start = if matches!(main_axis, Axis::Y) == vertical { column } else { row };
    let n: u32 = if span == 0 { 1 } else { span as u32 };
    let mut auto = false;
    let mut flexible = false;
    let mut i = 0u32;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= n, n >= 1, n <= u16::MAX as u32,
            (auto, flexible) == spanned_bounds(*parent, vertical, start as nat, i as nat),
        decreases n - i,
    ))]
    while i < n {
        #[cfg(verus_keep_ghost)]
        proof! { spanned_step(*parent, vertical, start as nat, i as nat); }
        if let Some(track) = track_of(parent, vertical, start as u64 + i as u64) {
            if matches!(track.min, TrackMin::Auto) { auto = true; }
            if matches!(track.max, TrackMax::Fr(_)) { flexible = true; }
        }
        i += 1;
    }
    auto && (n == 1 || !flexible)
}

/// CSS's cap on an item's automatic minimum (`automatic_cap`).
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out => ensures out == automatic_cap::<F>(*parent, vertical, column, row, span), no_unwind))]
pub(crate) fn automatic_cap_of<F: FrameFloat>(parent: &LayoutParams, vertical: bool, column: u32, row: u32, span: u16) -> Option<Num> {
    let ChildrenLayout::Grid { main_axis, spacing_x, spacing_y, .. } = parent.children_layout else { return None; };
    let start = if matches!(main_axis, Axis::Y) == vertical { column } else { row };
    let n: u32 = if span == 0 { 1 } else { span as u32 };
    let gap = F::length(if vertical { spacing_y } else { spacing_x });
    let mut limit: Option<Num> = Some(Num::ZERO);
    let mut i = 0u32;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= n, n >= 1, n <= u16::MAX as u32,
            limit == fixed_limit::<F>(*parent, vertical, start as nat, i as nat, gap),
        decreases n - i,
    ))]
    while i < n {
        #[cfg(verus_keep_ghost)]
        proof! { fixed_step::<F>(*parent, vertical, start as nat, i as nat, gap); }
        limit = match limit {
            Some(before) => match track_of(parent, vertical, start as u64 + i as u64) {
                Some(track) => match track.max {
                    TrackMax::Px(px) => Some(if i == 0 { F::add(before, F::length(px)) } else { F::add(F::add(before, gap), F::length(px)) }),
                    _ => None,
                },
                None => None,
            },
            None => None,
        };
        i += 1;
    }
    limit
}

/// Whether a grid's tracks across `vertical` come from a template or
/// implicit tracks: its columns template on its main axis, its rows across
/// it. Its Final there then runs in the solve (a sized axis resolves its
/// tracks), never seeded or published directly.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
#[cfg_attr(verus_keep_ghost, verus_spec(returns templated(params, vertical), no_unwind))]
pub(crate) fn templated(params: LayoutParams, vertical: bool) -> bool {
    match params.children_layout {
        ChildrenLayout::Grid { columns, main_axis, .. } => {
            if (match main_axis { Axis::Y => true, Axis::X => false }) == vertical {
                match columns { MainAxisCellSize::Tracks(_) => true, _ => false }
            } else { params.grid_rows.is_some() || (if vertical { params.implicit_tracks.y } else { params.implicit_tracks.x }).is_some() }
        }
        _ => false,
    }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out => ensures out as nat == tracks_len(*t), out <= MAX_GRID_TRACKS, no_unwind))]
fn len_of(t: &GridTracks) -> usize {
    if t.len as usize <= MAX_GRID_TRACKS { t.len as usize } else { MAX_GRID_TRACKS }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out => ensures out == sized_by_space::<F>(track), no_unwind))]
fn space_sized<F: FrameFloat>(track: Track) -> bool {
    match track.min {
        TrackMin::Px(low) => match track.max {
            TrackMax::Px(high) => F::equal_numbers(F::length(low), F::length(high)),
            TrackMax::Fr(_) => true,
            _ => false,
        },
        _ => false,
    }
}

/// Whether some track of `t` reads the items in it.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out => ensures out == reads_items::<F>(*t), no_unwind))]
pub(crate) fn tracks_read_items<F: FrameFloat>(t: &GridTracks) -> bool {
    let len = len_of(t);
    let mut k = 0usize;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant k <= len, len as nat == tracks_len(*t),
            forall|j: int| 0 <= j < k ==> #[trigger] sized_by_space::<F>(t.tracks[j]),
        decreases len - k,
    ))]
    while k < len {
        if !space_sized::<F>(t.tracks[k]) { return true; }
        k += 1;
    }
    false
}

/// Whether a grid's tracks across `vertical` are sized by their items (`sized_axis`).
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out => ensures out == sized_axis::<F>(*params, vertical), no_unwind))]
pub(crate) fn sized_axis_of<F: FrameFloat>(params: &LayoutParams, vertical: bool) -> bool {
    let ChildrenLayout::Grid { columns, main_axis, lanes, .. } = params.children_layout else { return false; };
    let implicit = (if vertical { params.implicit_tracks.y } else { params.implicit_tracks.x }).is_some();
    if matches!(main_axis, Axis::Y) == vertical {
        match columns { MainAxisCellSize::Tracks(t) => implicit || tracks_read_items::<F>(&t), _ => false }
    } else {
        !lanes && (implicit || match params.grid_rows { Some(t) => tracks_read_items::<F>(&t), None => false })
    }
}
