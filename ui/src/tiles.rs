//! Tiles: the squares of `TILE` device pixels a composited layer keeps its
//! pixels in between frames, and `retile`, which decides each frame which
//! tiles a layer keeps, which it drops and which it rasters.
//!
//! Verified with Verus (`ui/proofs/repaint.rs` includes this file). The
//! contract of `retile` is what compositing relies on:
//!
//! - every pixel of a tile it holds is rastered this frame (its damage
//!   covers it), or was in a tile held before and outside the damage then:
//!   a tile's pixels are never shown stale (`fresh_or_true`);
//! - every pixel it is asked for (`ahead`) is in a tile it holds, so what
//!   the layer shows is rastered (`ahead_held`);
//! - it holds only tiles it was asked to keep (meeting `keep`) or to raster
//!   (meeting `ahead`), and every tile it held before it holds still or
//!   evicts.
#![allow(unexpected_cfgs)]

#[allow(unused_imports)]
use alloc::vec::Vec;
use crate::damage::{IRect, add_damage, intersects};
#[cfg(verus_keep_ghost)]
use crate::damage::{MAX_RECTS, contains, covered, meets};
use crate::memory::VecMemory;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// A tile's side, in device pixels.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const TILE: i32 = 256;

/// The largest tile coordinate on each axis: its tile's far edge,
/// `(MAX_TILE + 1) * TILE`, still fits an `i32`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const MAX_TILE: i32 = 8_388_606;

/// The far edge of the last tile on each axis: pixels from 0 up to here
/// can lie in tiles.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const REACH: i32 = 2_147_483_392;

#[cfg(verus_keep_ghost)]
verus! {

/// Tile coordinates within range.
pub open spec fn valid(t: (i32, i32)) -> bool {
    0 <= t.0 <= MAX_TILE && 0 <= t.1 <= MAX_TILE
}

/// The pixel `(x, y)` lies in tile `t`.
pub open spec fn in_tile(t: (i32, i32), x: int, y: int) -> bool {
    t.0 * 256 <= x < t.0 * 256 + 256 && t.1 * 256 <= y < t.1 * 256 + 256
}

/// Tile `t` is one of `tiles`.
pub open spec fn has(tiles: Seq<(i32, i32)>, t: (i32, i32)) -> bool {
    exists|i: int| 0 <= i < tiles.len() && #[trigger] tiles[i] == t
}

/// Some pixel of tile `t` lies in `r`.
pub open spec fn tile_meets(t: (i32, i32), r: IRect) -> bool {
    exists|x: int, y: int| #[trigger] in_tile(t, x, y) && contains(r, x, y)
}

/// The pixel `(x, y)` lies in one of `tiles`.
pub open spec fn held(tiles: Seq<(i32, i32)>, x: int, y: int) -> bool {
    exists|i: int| 0 <= i < tiles.len() && #[trigger] in_tile(tiles[i], x, y)
}

/// Every pixel of each of `tiles` is rastered (in `damage`), or lies in a
/// tile of `before` and was outside the damage then (`before_damage`): it
/// still holds what it showed.
pub open spec fn fresh_or_true(tiles: Seq<(i32, i32)>, damage: Seq<IRect>, before: Seq<(i32, i32)>, before_damage: Seq<IRect>) -> bool {
    forall|i: int, x: int, y: int| 0 <= i < tiles.len() && #[trigger] in_tile(tiles[i], x, y)
        ==> covered(damage, x, y) || (has(before, tiles[i]) && !covered(before_damage, x, y))
}

/// Every pixel of `r` from 0 up to `REACH` lies in one of `tiles`.
pub open spec fn ahead_held(tiles: Seq<(i32, i32)>, r: IRect) -> bool {
    forall|x: int, y: int| #[trigger] contains(r, x, y) && 0 <= x < REACH && 0 <= y < REACH ==> held(tiles, x, y)
}

/// Some tile of `tiles` sits at column `a`, row `b`.
pub open spec fn has_at(tiles: Seq<(i32, i32)>, a: int, b: int) -> bool {
    exists|i: int| 0 <= i < tiles.len() && #[trigger] tiles[i] == tiles[i] && tiles[i].0 == a && tiles[i].1 == b
}

/// What `add_ahead` keeps true while it adds tiles to `before`: `before`
/// stays a prefix, every tile is valid, the damage only grows (within its
/// bound), and each added tile meets `ahead`, is damaged whole and, if it
/// meets `view`, set `fresh`.
pub open spec fn added(tiles: Seq<(i32, i32)>, before: Seq<(i32, i32)>, damage: Seq<IRect>, before_damage: Seq<IRect>, ahead: IRect, view: IRect, fresh: bool) -> bool {
    &&& tiles.len() >= before.len()
    &&& forall|i: int| 0 <= i < before.len() ==> tiles[i] == before[i]
    &&& forall|i: int| 0 <= i < tiles.len() ==> valid(#[trigger] tiles[i])
    &&& damage.len() <= MAX_RECTS
    &&& forall|x: int, y: int| #[trigger] covered(before_damage, x, y) ==> covered(damage, x, y)
    &&& forall|i: int| before.len() <= i < tiles.len() ==> tile_meets(#[trigger] tiles[i], ahead) && (tile_meets(tiles[i], view) ==> fresh)
    &&& forall|i: int, x: int, y: int| before.len() <= i < tiles.len() && #[trigger] in_tile(tiles[i], x, y) ==> covered(damage, x, y)
}

/// A pixel coordinate's tile: the one `x / 256` names holds it.
pub proof fn tile_of(x: int)
    requires 0 <= x,
    ensures 0 <= x / 256, (x / 256) * 256 <= x < (x / 256) * 256 + 256,
{
    assert(0 <= x / 256 && (x / 256) * 256 <= x < (x / 256) * 256 + 256) by (nonlinear_arith) requires 0 <= x;
}

/// Pushing a tile keeps every tile there and adds it.
pub proof fn lemma_push_has(s: Seq<(i32, i32)>, t: (i32, i32))
    ensures
        forall|a: int, b: int| has_at(s, a, b) ==> #[trigger] has_at(s.push(t), a, b),
        has_at(s.push(t), t.0 as int, t.1 as int),
{
    assert forall|a: int, b: int| has_at(s, a, b) implies #[trigger] has_at(s.push(t), a, b) by {
        let i = choose|i: int| 0 <= i < s.len() && #[trigger] s[i] == s[i] && s[i].0 == a && s[i].1 == b;
        assert(s.push(t)[i] == s[i]);
    }
    assert(s.push(t)[s.len() as int] == t);
}

} // verus!

/// A tile's rectangle in its layer's space.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires valid(t),
    ensures forall|x: int, y: int| #[trigger] contains(r, x, y) == in_tile(t, x, y),
    no_unwind))]
pub fn tile_rect(t: (i32, i32)) -> IRect {
    IRect { x0: t.0 * TILE, y0: t.1 * TILE, x1: t.0 * TILE + TILE, y1: t.1 * TILE + TILE }
}

/// Whether `r` meets one of `tiles`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(met =>
    requires forall|i: int| 0 <= i < tiles@.len() ==> valid(#[trigger] tiles@[i]),
    ensures
        met ==> exists|i: int, x: int, y: int| 0 <= i < tiles@.len() && #[trigger] in_tile(tiles@[i], x, y) && contains(*r, x, y),
        !met ==> forall|i: int, x: int, y: int| 0 <= i < tiles@.len() && #[trigger] in_tile(tiles@[i], x, y) ==> !contains(*r, x, y),
    no_unwind))]
#[allow(clippy::ptr_arg)]
fn meets_tiles(tiles: &Vec<(i32, i32)>, r: &IRect) -> bool {
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            i <= tiles@.len(),
            forall|k: int| 0 <= k < tiles@.len() ==> valid(#[trigger] tiles@[k]),
            forall|k: int, x: int, y: int| 0 <= k < i && #[trigger] in_tile(tiles@[k], x, y) ==> !contains(*r, x, y),
        decreases tiles@.len() - i
    ))]
    while i < tiles.len() {
        let rect = tile_rect(tiles[i]);
        if intersects(&rect, r) {
            #[cfg(verus_keep_ghost)]
            proof! {
                let (x, y) = choose|x: int, y: int| #[trigger] contains(rect, x, y) && contains(*r, x, y);
                assert(in_tile(tiles@[i as int], x, y));
            }
            return true;
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|x: int, y: int| #[trigger] in_tile(tiles@[i as int], x, y) implies !contains(*r, x, y) by {
                assert(contains(rect, x, y));
            }
        }
        i += 1;
    }
    false
}

/// Keep a layer's tiles for this frame. `tiles` are the tiles holding
/// pixels and `damage` what must be rastered again in them, both from the
/// last frame. Tiles meeting `keep` stay and the rest go to `evict`; damage
/// meeting no tile held goes (nothing holds its pixels); then every tile
/// meeting `ahead` not held yet is added and damaged whole. Returns whether
/// an added tile meets `view` (what the layer shows comes into it).
///
/// Only the parts of `ahead` from 0 up to `REACH` get tiles.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(fresh =>
    requires
        forall|i: int| 0 <= i < old(tiles)@.len() ==> valid(#[trigger] old(tiles)@[i]),
        old(damage)@.len() <= MAX_RECTS,
    ensures
        forall|i: int| 0 <= i < final(tiles)@.len() ==> valid(#[trigger] final(tiles)@[i]),
        final(damage)@.len() <= MAX_RECTS,
        fresh_or_true(final(tiles)@, final(damage)@, old(tiles)@, old(damage)@),
        ahead_held(final(tiles)@, *ahead),
        // It holds only tiles kept or asked for; each tile held before is
        // held still or evicted.
        forall|i: int| 0 <= i < final(tiles)@.len()
            ==> (has(old(tiles)@, #[trigger] final(tiles)@[i]) && tile_meets(final(tiles)@[i], *keep)) || tile_meets(final(tiles)@[i], *ahead),
        forall|j: int| 0 <= j < old(tiles)@.len() ==> has(final(tiles)@, #[trigger] old(tiles)@[j]) || has(final(evict)@, old(tiles)@[j]),
        // A tile not held before that meets `view`, rastered.
        forall|i: int| 0 <= i < final(tiles)@.len() && !has(old(tiles)@, #[trigger] final(tiles)@[i]) && tile_meets(final(tiles)@[i], *view) ==> fresh,
    no_unwind))]
pub fn retile<M: VecMemory>(tiles: &mut Vec<(i32, i32)>, damage: &mut Vec<IRect>, keep: &IRect, ahead: &IRect, view: &IRect, evict: &mut Vec<(i32, i32)>) -> bool {
    // The tiles meeting `keep` stay.
    let mut out: Vec<(i32, i32)> = M::empty();
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            i <= tiles@.len(),
            tiles@ == old(tiles)@,
            forall|k: int| 0 <= k < tiles@.len() ==> valid(#[trigger] tiles@[k]),
            forall|k: int| 0 <= k < out@.len() ==> valid(#[trigger] out@[k]) && has(tiles@, out@[k]) && tile_meets(out@[k], *keep),
            forall|j: int| 0 <= j < i ==> has(out@, #[trigger] tiles@[j]) || has(evict@, tiles@[j]),
        decreases tiles@.len() - i
    ))]
    while i < tiles.len() {
        let t = tiles[i];
        let rect = tile_rect(t);
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost (before_out, before_evict) = (out@, evict@); }
        if intersects(&rect, keep) {
            M::append(&mut out, t);
            #[cfg(verus_keep_ghost)]
            proof! {
                let (x, y) = choose|x: int, y: int| #[trigger] contains(rect, x, y) && contains(*keep, x, y);
                assert(in_tile(t, x, y));
                assert(out@[before_out.len() as int] == t);
                assert(has(tiles@, t)) by { assert(tiles@[i as int] == t); }
                assert forall|j: int| 0 <= j < i + 1 implies has(out@, #[trigger] tiles@[j]) || has(evict@, tiles@[j]) by {
                    if j < i {
                        if has(before_out, tiles@[j]) {
                            let k = choose|k: int| 0 <= k < before_out.len() && before_out[k] == tiles@[j];
                            assert(out@[k] == tiles@[j]);
                        }
                    } else {
                        assert(out@[before_out.len() as int] == tiles@[j]);
                    }
                }
                assert forall|k: int| 0 <= k < out@.len() implies valid(#[trigger] out@[k]) && has(tiles@, out@[k]) && tile_meets(out@[k], *keep) by {
                    if k < before_out.len() { assert(out@[k] == before_out[k]); }
                }
            }
        } else {
            M::append(evict, t);
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(evict@[before_evict.len() as int] == t);
                assert forall|j: int| 0 <= j < i + 1 implies has(out@, #[trigger] tiles@[j]) || has(evict@, tiles@[j]) by {
                    if j < i {
                        if has(before_evict, tiles@[j]) {
                            let k = choose|k: int| 0 <= k < before_evict.len() && before_evict[k] == tiles@[j];
                            assert(evict@[k] == tiles@[j]);
                        }
                    } else {
                        assert(evict@[before_evict.len() as int] == tiles@[j]);
                    }
                }
            }
        }
        i += 1;
    }
    // Damage meeting no tile held goes: nothing holds its pixels.
    let mut kept: Vec<IRect> = M::empty();
    let mut d = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            d <= damage@.len(),
            damage@ == old(damage)@,
            damage@.len() <= MAX_RECTS,
            kept@.len() <= d,
            forall|k: int| 0 <= k < out@.len() ==> valid(#[trigger] out@[k]),
            forall|e: int, x: int, y: int| 0 <= e < d && #[trigger] contains(damage@[e], x, y) && held(out@, x, y) ==> covered(kept@, x, y),
        decreases damage@.len() - d
    ))]
    while d < damage.len() {
        let r = damage[d];
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost before = kept@; }
        if meets_tiles(&out, &r) {
            M::append(&mut kept, r);
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(kept@[before.len() as int] == r);
                assert forall|e: int, x: int, y: int| 0 <= e < d + 1 && #[trigger] contains(damage@[e], x, y) && held(out@, x, y) implies covered(kept@, x, y) by {
                    if e < d {
                        let k = choose|k: int| 0 <= k < before.len() && #[trigger] contains(before[k], x, y);
                        assert(kept@[k] == before[k]);
                    } else {
                        assert(contains(kept@[before.len() as int], x, y));
                    }
                }
            }
        } else {
            #[cfg(verus_keep_ghost)]
            proof! {
                assert forall|e: int, x: int, y: int| 0 <= e < d + 1 && #[trigger] contains(damage@[e], x, y) && held(out@, x, y) implies covered(kept@, x, y) by {
                    if e == d {
                        let k = choose|k: int| 0 <= k < out@.len() && #[trigger] in_tile(out@[k], x, y);
                        assert(!contains(r, x, y));
                    }
                }
            }
        }
        d += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        // A kept tile's pixel damaged before is damaged still.
        assert forall|i: int, x: int, y: int| 0 <= i < out@.len() && #[trigger] in_tile(out@[i], x, y)
            implies covered(kept@, x, y) || (has(old(tiles)@, out@[i]) && !covered(old(damage)@, x, y)) by {
            if covered(old(damage)@, x, y) {
                let e = choose|e: int| 0 <= e < old(damage)@.len() && #[trigger] contains(old(damage)@[e], x, y);
                assert(held(out@, x, y));
            }
        }
    }
    let fresh = add_ahead::<M>(&mut out, &mut kept, ahead, view);
    *tiles = out;
    *damage = kept;
    fresh
}

/// Add every tile meeting `ahead` (from 0 up to `REACH`) that `tiles` does
/// not hold, each damaged whole; whether an added tile meets `view`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(fresh =>
    requires
        forall|i: int| 0 <= i < old(tiles)@.len() ==> valid(#[trigger] old(tiles)@[i]),
        old(damage)@.len() <= MAX_RECTS,
    ensures
        final(tiles)@.len() >= old(tiles)@.len(),
        forall|i: int| 0 <= i < old(tiles)@.len() ==> final(tiles)@[i] == old(tiles)@[i],
        forall|i: int| 0 <= i < final(tiles)@.len() ==> valid(#[trigger] final(tiles)@[i]),
        final(damage)@.len() <= MAX_RECTS,
        forall|x: int, y: int| #[trigger] covered(old(damage)@, x, y) ==> covered(final(damage)@, x, y),
        // Each added tile meets `ahead` and is damaged whole.
        forall|i: int| old(tiles)@.len() <= i < final(tiles)@.len() ==> tile_meets(#[trigger] final(tiles)@[i], *ahead),
        forall|i: int, x: int, y: int| old(tiles)@.len() <= i < final(tiles)@.len() && #[trigger] in_tile(final(tiles)@[i], x, y) ==> covered(final(damage)@, x, y),
        forall|i: int| old(tiles)@.len() <= i < final(tiles)@.len() && tile_meets(#[trigger] final(tiles)@[i], *view) ==> fresh,
        ahead_held(final(tiles)@, *ahead),
    no_unwind))]
fn add_ahead<M: VecMemory>(tiles: &mut Vec<(i32, i32)>, damage: &mut Vec<IRect>, ahead: &IRect, view: &IRect) -> bool {
    let x0 = if ahead.x0 > 0 { ahead.x0 } else { 0 };
    let y0 = if ahead.y0 > 0 { ahead.y0 } else { 0 };
    let x1 = if ahead.x1 < REACH { ahead.x1 } else { REACH };
    let y1 = if ahead.y1 < REACH { ahead.y1 } else { REACH };
    if x0 >= x1 || y0 >= y1 {
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|x: int, y: int| #[trigger] contains(*ahead, x, y) && 0 <= x < REACH && 0 <= y < REACH implies held(tiles@, x, y) by {
                assert(x0 <= x < x1 && y0 <= y < y1);
            }
        }
        return false;
    }
    // The tile columns and rows `ahead` spans, inclusive.
    let (gx0, gx1, gy0, gy1) = (x0 / TILE, (x1 - 1) / TILE, y0 / TILE, (y1 - 1) / TILE);
    #[cfg(verus_keep_ghost)]
    proof! {
        tile_of(x0 as int);
        tile_of(x1 - 1);
        tile_of(y0 as int);
        tile_of(y1 - 1);
    }
    // Per row, the columns `tiles` held before this call.
    let width = (gx1 - gx0 + 1) as usize;
    let mut marks: Vec<bool> = M::empty();
    let mut c = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant c <= width, marks@.len() == c,
        decreases width - c
    ))]
    while c < width {
        M::append(&mut marks, false);
        c += 1;
    }
    let before = tiles.len();
    let mut fresh = false;
    let mut ty = gy0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            0 <= gx0 <= gx1 <= MAX_TILE, 0 <= gy0 <= gy1 <= MAX_TILE, gy0 <= ty <= gy1 + 1,
            width == gx1 - gx0 + 1, marks@.len() == width,
            gx0 * 256 <= x0 < gx0 * 256 + 256, gx1 * 256 <= x1 - 1 < gx1 * 256 + 256,
            gy0 * 256 <= y0 < gy0 * 256 + 256, gy1 * 256 <= y1 - 1 < gy1 * 256 + 256,
            ahead.x0 <= x0 < x1 <= ahead.x1 && ahead.y0 <= y0 < y1 <= ahead.y1,
            before == old(tiles)@.len(),
            added(tiles@, old(tiles)@, damage@, old(damage)@, *ahead, *view, fresh),
            forall|a: int, b: int| gx0 <= a <= gx1 && gy0 <= b < ty ==> #[trigger] has_at(tiles@, a, b),
        decreases gy1 + 1 - ty
    ))]
    while ty <= gy1 {
        let mut c = 0;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant c <= width, marks@.len() == width, forall|k: int| 0 <= k < c ==> !#[trigger] marks@[k],
            decreases width - c
        ))]
        while c < width {
            M::replace(&mut marks, c, false);
            c += 1;
        }
        let mut i = 0;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                i <= before, before <= tiles@.len(), marks@.len() == width, width == gx1 - gx0 + 1, 0 <= gx0,
                forall|k: int| 0 <= k < width && #[trigger] marks@[k] ==> has_at(tiles@, gx0 + k, ty as int),
            decreases before - i
        ))]
        while i < before {
            let t = tiles[i];
            if t.1 == ty && gx0 <= t.0 && t.0 <= gx1 {
                M::replace(&mut marks, (t.0 - gx0) as usize, true);
                #[cfg(verus_keep_ghost)]
                proof! { assert(tiles@[i as int] == t); }
            }
            i += 1;
        }
        let mut tx = gx0;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                0 <= gx0 <= gx1 <= MAX_TILE, 0 <= gy0 <= ty <= gy1 <= MAX_TILE, gx0 <= tx <= gx1 + 1,
                width == gx1 - gx0 + 1, marks@.len() == width,
                gx0 * 256 <= x0 < gx0 * 256 + 256, gx1 * 256 <= x1 - 1 < gx1 * 256 + 256,
                gy0 * 256 <= y0 < gy0 * 256 + 256, gy1 * 256 <= y1 - 1 < gy1 * 256 + 256,
                ahead.x0 <= x0 < x1 <= ahead.x1 && ahead.y0 <= y0 < y1 <= ahead.y1,
                before == old(tiles)@.len(),
                added(tiles@, old(tiles)@, damage@, old(damage)@, *ahead, *view, fresh),
                forall|k: int| 0 <= k < width && #[trigger] marks@[k] ==> has_at(tiles@, gx0 + k, ty as int),
                forall|a: int, b: int| gx0 <= a <= gx1 && gy0 <= b < ty ==> #[trigger] has_at(tiles@, a, b),
                forall|a: int| gx0 <= a < tx ==> #[trigger] has_at(tiles@, a, ty as int),
            decreases gx1 + 1 - tx
        ))]
        while tx <= gx1 {
            if !marks[(tx - gx0) as usize] {
                let t = (tx, ty);
                let rect = tile_rect(t);
                #[cfg(verus_keep_ghost)]
                proof_decl! { let ghost (s, d) = (tiles@, damage@); }
                M::append(tiles, t);
                add_damage::<M>(damage, rect);
                let meets_view = intersects(&rect, view);
                fresh = fresh || meets_view;
                #[cfg(verus_keep_ghost)]
                proof! {
                    lemma_push_has(s, t);
                    // A pixel of the clamped `ahead` lies in the new tile.
                    let px = if tx * 256 > x0 { tx * 256 } else { x0 as int };
                    let py = if ty * 256 > y0 { ty * 256 } else { y0 as int };
                    assert(tx * 256 <= px < tx * 256 + 256);
                    assert(ty * 256 <= py < ty * 256 + 256);
                    assert(in_tile(t, px, py));
                    assert(x0 <= px < x1 && y0 <= py < y1);
                    assert(contains(*ahead, px, py));
                    assert(tile_meets(t, *ahead));
                    if tile_meets(t, *view) {
                        let (x, y) = choose|x: int, y: int| #[trigger] in_tile(t, x, y) && contains(*view, x, y);
                        assert(contains(rect, x, y));
                    }
                    assert forall|i: int, x: int, y: int| old(tiles)@.len() <= i < tiles@.len() && #[trigger] in_tile(tiles@[i], x, y) implies covered(damage@, x, y) by {
                        if i < s.len() { assert(tiles@[i] == s[i]); } else { assert(contains(rect, x, y)); }
                    }
                    assert forall|i: int| old(tiles)@.len() <= i < tiles@.len() implies tile_meets(#[trigger] tiles@[i], *ahead) && (tile_meets(tiles@[i], *view) ==> fresh) by {
                        if i < s.len() { assert(tiles@[i] == s[i]); }
                    }
                    assert forall|i: int| 0 <= i < tiles@.len() implies valid(#[trigger] tiles@[i]) by {
                        if i < s.len() { assert(tiles@[i] == s[i]); }
                    }
                }
            }
            tx += 1;
        }
        ty += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert forall|x: int, y: int| #[trigger] contains(*ahead, x, y) && 0 <= x < REACH && 0 <= y < REACH implies held(tiles@, x, y) by {
            tile_of(x);
            tile_of(y);
            let (a, b) = (x / 256, y / 256);
            assert(gx0 <= a <= gx1 && gy0 <= b <= gy1);
            assert(has_at(tiles@, a, b));
            let i = choose|i: int| 0 <= i < tiles@.len() && #[trigger] tiles@[i] == tiles@[i] && tiles@[i].0 == a && tiles@[i].1 == b;
            assert(in_tile(tiles@[i], x, y));
        }
    }
    fresh
}

#[cfg(test)]
mod tests {
    use super::{TILE, retile, tile_rect};
    use crate::damage::{self, IRect};
    use alloc::vec;
    use alloc::vec::Vec;

    fn rect(x0: i32, y0: i32, x1: i32, y1: i32) -> IRect {
        IRect { x0, y0, x1, y1 }
    }

    #[test]
    fn tiles_come_into_view_damaged_whole_and_far_ones_go() {
        let (mut tiles, mut dmg, mut evict) = (vec![(0, 0), (0, 1), (0, 5)], vec![rect(0, 0, 10, 10), rect(0, 5 * TILE, 10, 5 * TILE + 10)], Vec::new());
        let view = rect(0, TILE, TILE, 3 * TILE);
        let keep = rect(0, 0, TILE, 4 * TILE);
        let fresh = retile::<crate::memory::RustVec>(&mut tiles, &mut dmg, &keep, &view, &view, &mut evict);
        assert!(fresh);
        assert_eq!(evict, vec![(0, 5)]);
        let mut held = tiles.clone();
        held.sort_unstable();
        assert_eq!(held, vec![(0, 0), (0, 1), (0, 2)]);
        // The new tile is damaged whole; damage in the evicted tile went.
        assert!(damage::within_damage(&dmg, &tile_rect((0, 2))));
        assert!(!dmg.iter().any(|r| damage::intersects(r, &tile_rect((0, 5)))));
        assert!(damage::within_damage(&dmg, &rect(0, 0, 10, 10)));
    }

    #[test]
    fn sparse_tiles_sample_fresh_pixels_after_scroll_eviction_and_edits() {
        // A one-pixel scanline through three tiles. Keep an independent
        // full image and poison every pixel the cache no longer holds.
        let mut full = vec![0; (3 * TILE) as usize];
        let mut cache = vec![None; full.len()];
        let mut tiles = Vec::new();
        let steps = [
            (0, 0, 0),
            (TILE - 1, TILE - 2, TILE + 2),
            (2 * TILE, 5, 12),
            (2 * TILE, 3 * TILE - 3, 3 * TILE),
            (0, TILE, TILE + 1),
        ];
        for (frame, (left, start, end)) in steps.into_iter().enumerate() {
            full[start as usize..end as usize].fill(frame + 1);
            let view = rect(left, 0, left + TILE, 1);
            let mut damage = Vec::new();
            if start < end {
                damage.push(rect(start, 0, end, 1));
            }
            retile::<crate::memory::Heap>(&mut tiles, &mut damage, &view, &view, &view, &mut Vec::new());
            for (index, pixel) in cache.iter_mut().enumerate() {
                let x = index as i32;
                let held = tiles.contains(&(x / TILE, 0));
                if !held {
                    *pixel = None;
                } else if damage.iter().any(|r| r.x0 <= x && x < r.x1 && r.y0 <= 0 && 0 < r.y1) {
                    *pixel = Some(full[index]);
                }
                if held || (view.x0..view.x1).contains(&x) {
                    assert_eq!(*pixel, Some(full[index]), "frame {frame}, x={x}");
                }
            }
        }
    }

    #[test]
    fn nothing_new_in_view_is_not_fresh() {
        let (mut tiles, mut dmg, mut evict) = (vec![(1, 1)], Vec::new(), Vec::new());
        let view = rect(TILE + 5, TILE + 5, TILE + 20, TILE + 20);
        let fresh = retile::<crate::memory::RustVec>(&mut tiles, &mut dmg, &view, &view, &view, &mut evict);
        assert!(!fresh && dmg.is_empty() && evict.is_empty());
        assert_eq!(tiles, vec![(1, 1)]);
    }
}
