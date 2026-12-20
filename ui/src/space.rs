//! Content spaces on the canvas, verified with Verus (`ui/proofs/repaint.rs`
//! includes this file). A segment lives in its content space; a place maps
//! it onto the canvas by an integer device-pixel shift (minus the scroll
//! offsets of the scroll containers around it) and clips it to its
//! ancestors' clips. These functions compute that mapping exactly, pixel by
//! pixel, for coordinates within `LIMIT` (content rectangles are clamped to
//! a quarter of `i32`'s range, and shifts to `LIMIT`), so a shifted
//! rectangle holds exactly the shifted pixels and nothing overflows.
#![allow(unexpected_cfgs)]

use crate::damage::*;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// The largest coordinate or shift magnitude these functions take.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const LIMIT: i32 = 0x2000_0000;

#[cfg(verus_keep_ghost)]
verus! {

/// Every coordinate of `r` lies within `LIMIT`.
pub open spec fn small(r: IRect) -> bool {
    -LIMIT <= r.x0 <= LIMIT && -LIMIT <= r.y0 <= LIMIT && -LIMIT <= r.x1 <= LIMIT && -LIMIT <= r.y1 <= LIMIT
}

/// A shift within `LIMIT`.
pub open spec fn small_shift(dx: i32, dy: i32) -> bool {
    -LIMIT <= dx <= LIMIT && -LIMIT <= dy <= LIMIT
}

/// The canvas pixel `(x, y)` shows content pixel `(x - dx, y - dy)` of `r`,
/// within `clip`.
pub open spec fn on_canvas(r: IRect, dx: int, dy: int, clip: IRect, x: int, y: int) -> bool {
    contains(r, x - dx, y - dy) && contains(clip, x, y)
}

} // verus!

/// `v` clamped to `[-LIMIT, LIMIT]`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    ensures -LIMIT <= out <= LIMIT, (-LIMIT <= v <= LIMIT) ==> out == v, v < -LIMIT ==> out == -LIMIT, v > LIMIT ==> out == LIMIT,
    no_unwind
))]
pub fn clamp(v: i64) -> i32 {
    if v < -(LIMIT as i64) {
        -LIMIT
    } else if v > LIMIT as i64 {
        LIMIT
    } else {
        v as i32
    }
}

/// A shift moved by minus `(sx, sy)` (a scroll offset), within `LIMIT`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    ensures small_shift(out.0, out.1),
        small_shift(dx, dy) && small_shift(sx, sy) && -LIMIT <= dx - sx <= LIMIT && -LIMIT <= dy - sy <= LIMIT
            ==> out.0 == dx - sx && out.1 == dy - sy,
    no_unwind
))]
pub fn scrolled(dx: i32, dy: i32, sx: i32, sy: i32) -> (i32, i32) {
    (clamp(dx as i64 - sx as i64), clamp(dy as i64 - sy as i64))
}

/// `r` moved by `(dx, dy)`: exactly the moved pixels.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    requires small(*r), small_shift(dx, dy),
    ensures forall|x: int, y: int| #[trigger] contains(out, x, y) == contains(*r, x - dx, y - dy),
    no_unwind
))]
pub fn shifted(r: &IRect, dx: i32, dy: i32) -> IRect {
    IRect { x0: r.x0 + dx, y0: r.y0 + dy, x1: r.x1 + dx, y1: r.y1 + dy }
}

/// Content rectangle `r` on the canvas: moved by `(dx, dy)` and clipped to
/// `clip`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    requires small(*r), small_shift(dx, dy),
    ensures forall|x: int, y: int| #[trigger] contains(out, x, y) == on_canvas(*r, dx as int, dy as int, *clip, x, y),
    no_unwind
))]
pub fn device(r: &IRect, dx: i32, dy: i32, clip: &IRect) -> IRect {
    let moved = shifted(r, dx, dy);
    let out = intersection(&moved, clip);
    #[cfg(verus_keep_ghost)]
    proof! {
        assert forall|x: int, y: int| #[trigger] contains(out, x, y) == on_canvas(*r, dx as int, dy as int, *clip, x, y) by {
            assert(contains(moved, x, y) == contains(*r, x - dx, y - dy));
        }
    }
    out
}

/// `r` clamped into `LIMIT` (pixels beyond it do not exist on any canvas).
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    ensures small(out),
        forall|x: int, y: int| #[trigger] contains(out, x, y) ==> contains(*r, x, y),
        forall|x: int, y: int| -LIMIT <= x < LIMIT && -LIMIT <= y < LIMIT && contains(*r, x, y) ==> #[trigger] contains(out, x, y),
    no_unwind
))]
pub fn bounded(r: &IRect) -> IRect {
    IRect { x0: clamp(r.x0 as i64), y0: clamp(r.y0 as i64), x1: clamp(r.x1 as i64), y1: clamp(r.y1 as i64) }
}

/// Whether canvas pixel `(x, y)` shows a pixel of content rectangle `r`
/// placed `(dx, dy)` from the canvas.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out => ensures out == contains(*r, x - dx, y - dy), no_unwind))]
pub fn holds(r: &IRect, dx: i32, dy: i32, x: i32, y: i32) -> bool {
    let (px, py) = (x as i64 - dx as i64, y as i64 - dy as i64);
    r.x0 as i64 <= px && px < r.x1 as i64 && r.y0 as i64 <= py && py < r.y1 as i64
}

/// A scroll container's device shift: `offset` (device pixels) kept within
/// `[0, max]`, the furthest its content can scroll (and within `LIMIT`).
/// Whatever the logical offset holds, the content painting and hit testing
/// place never scrolls past either end.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    ensures 0 <= out <= LIMIT, out <= max || max < 0 && out == 0,
        0 <= offset <= max <= LIMIT ==> out == offset,
        offset < 0 || max <= 0 ==> out == 0,
    no_unwind
))]
pub fn scroll_px(offset: i64, max: i64) -> i32 {
    let top = if max < 0 { 0 } else if max > LIMIT as i64 { LIMIT as i64 } else { max };
    if offset < 0 {
        0
    } else if offset > top {
        top as i32
    } else {
        offset as i32
    }
}
