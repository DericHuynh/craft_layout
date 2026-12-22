//! The frame format `web::encode_frame` writes and `web/craft-headless.js`
//! replays, as a grammar, verified with Verus (`ui/proofs/repaint.rs`
//! includes this file). `frame_ok` states it; `validate` decides it, proven
//! equal to it, without a panic or an out-of-bounds read.
//!
//! A frame is `DAMAGE color full n` and then `n` passes `x0 y0 x1 y1 words`,
//! each followed by exactly `words` words of commands, ending the buffer.
//! A full frame has one pass. Every command has the operands its code and
//! counts say (see `web::op`), its flags are 0 or 1, and in each pass
//! every `POP_CLIP` closes an open `PUSH_CLIP` or `PUSH_LAYER` and none is
//! left open: the
//! replay saves the canvas state at a pass and restores it after, so an
//! unbalanced clip would leak into the next pass or undo the pass's own
//! damage clip. `web/craft-headless.js` replays exactly this grammar, and
//! rejects anything else; `ui/tests/wire.mjs` checks it decodes the frames
//! Rust writes command for command as `commands` does.
#![allow(unexpected_cfgs)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const DAMAGE: u32 = 1;
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const QUAD: u32 = 2;
// Code 3 was a focus ring; outlines are quads now. It stays unused, so
// the other codes keep their numbers.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const GLYPHS: u32 = 4;
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const PATH: u32 = 5;
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const ICON: u32 = 6;
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const PUSH_CLIP: u32 = 7;
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const POP_CLIP: u32 = 8;
/// `PUSH_LAYER alpha`: what follows, up to the `POP_CLIP` closing it, is
/// drawn as one group and composited at `alpha` (group opacity). One
/// `POP_CLIP` closes the innermost open clip or layer.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const PUSH_LAYER: u32 = 9;
/// `PUSH_TRANSFORM a b c d e f`: what follows, up to the `POP_CLIP` closing
/// it, is drawn through that matrix, composed with the open ones.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const PUSH_TRANSFORM: u32 = 10;
/// `SHIFT x y`: what follows is moved by `(x, y)` whole device pixels (as
/// `i32` bits), replacing the shift before it (not a group: no `POP_CLIP`
/// closes it). A scroll offset travels this way so the renderer moves
/// pixels exactly, as a composited layer moves them.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const SHIFT: u32 = 11;
/// `IMAGE x y w h alpha id`: image `id` (`crate::image`) stretched over the
/// box at `alpha`; an external one is drawn by the host there.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const IMAGE: u32 = 12;

#[cfg(verus_keep_ghost)]
verus! {

/// Words `[i, i + n)` exist.
pub open spec fn within(u: Seq<u32>, i: int, n: int) -> bool {
    0 <= i && 0 <= n && i + n <= u.len()
}

pub open spec fn flag(v: u32) -> bool {
    v == 0 || v == 1
}

/// The words a path command takes, by its code (0 for an unknown code).
pub open spec fn command_len(code: u32) -> int {
    if code == 0 || code == 1 { 3 } else if code == 2 { 5 } else if code == 3 || code == 5 { 7 } else if code == 4 { 1 } else { 0 }
}

/// The path command at `i` is whole, with an arc's flags 0 or 1.
pub open spec fn command_ok(u: Seq<u32>, i: int) -> bool {
    within(u, i, 1) && command_len(u[i]) > 0 && within(u, i, command_len(u[i])) && (u[i] != 5 || (flag(u[i + 3]) && flag(u[i + 4])))
}

/// The end of `n` path commands starting at `i`.
pub open spec fn commands_end(u: Seq<u32>, i: int, n: nat) -> Option<int>
    decreases n,
{
    if n == 0 {
        Some(i)
    } else if command_ok(u, i) {
        commands_end(u, i + command_len(u[i]), (n - 1) as nat)
    } else {
        None
    }
}

/// A quad's operands from `i`: box, radii, corner exponent, opacity, background (none,
/// solid, or a gradient's angle and stops), borders, color, dashed, shadow.
pub open spec fn quad_end(u: Seq<u32>, i: int) -> Option<int> {
    let k = i + 10;
    let background = if !within(u, k, 1) {
        None
    } else if u[k] == 0 {
        Some(k + 1)
    } else if u[k] == 1 && within(u, k + 1, 1) {
        Some(k + 2)
    } else if u[k] == 2 && within(u, k + 1, 2) && within(u, k + 3, 2 * u[k + 2]) {
        Some(k + 3 + 2 * u[k + 2])
    } else if u[k] == 3 && within(u, k + 1, 3) && within(u, k + 4, 2 * u[k + 3]) {
        Some(k + 4 + 2 * u[k + 3])
    } else if u[k] == 4 && within(u, k + 1, 4) && within(u, k + 5, 2 * u[k + 4]) {
        Some(k + 5 + 2 * u[k + 4])
    } else {
        None
    };
    // Four widths, four colors, the dashed flag, then the shadows' count
    // and six words each.
    match background {
        Some(j) => if within(u, j, 10) && flag(u[j + 8]) && within(u, j + 10, 6 * u[j + 9]) {
            Some(j + 10 + 6 * u[j + 9])
        } else {
            None
        },
        None => None,
    }
}

/// Glyphs' operands from `i`: font, size, color, skew, opacity, `n`, and
/// three planes of `n`.
pub open spec fn glyphs_end(u: Seq<u32>, i: int) -> Option<int> {
    if within(u, i, 6) && within(u, i + 6, 3 * u[i + 5]) { Some(i + 6 + 3 * u[i + 5]) } else { None }
}

/// A path's operands from `i`: origin, scale, opacity, fill, stroke, `n`
/// commands.
pub open spec fn path_end(u: Seq<u32>, i: int) -> Option<int> {
    let f = i + 5;
    let fill = if !within(u, f, 1) {
        None
    } else if u[f] == 0 {
        Some(f + 1)
    } else if u[f] == 1 && within(u, f, 2) {
        Some(f + 2)
    } else {
        None
    };
    let stroke = match fill {
        Some(s) => if !within(u, s, 1) {
            None
        } else if u[s] == 0 {
            Some(s + 1)
        } else if u[s] == 1 && within(u, s, 3) {
            Some(s + 3)
        } else {
            None
        },
        None => None,
    };
    match stroke {
        Some(c) => if within(u, c, 1) { commands_end(u, c + 1, u[c] as nat) } else { None },
        None => None,
    }
}

/// The command at `i` under `depth` open clips: where the next starts and
/// how many clips are open after it.
pub open spec fn step(u: Seq<u32>, i: int, depth: nat) -> Option<(int, nat)> {
    if !within(u, i, 1) {
        None
    } else {
        let code = u[i];
        let a = i + 1;
        if code == QUAD {
            match quad_end(u, a) { Some(j) => Some((j, depth)), None => None }
        } else if code == GLYPHS {
            match glyphs_end(u, a) { Some(j) => Some((j, depth)), None => None }
        } else if code == PATH {
            match path_end(u, a) { Some(j) => Some((j, depth)), None => None }
        } else if code == ICON {
            if within(u, a, 9) && flag(u[a + 6]) { Some((a + 9, depth)) } else { None }
        } else if code == IMAGE {
            if within(u, a, 6) { Some((a + 6, depth)) } else { None }
        } else if code == PUSH_CLIP {
            if within(u, a, 9) { Some((a + 9, depth + 1)) } else { None }
        } else if code == PUSH_LAYER {
            if within(u, a, 1) { Some((a + 1, depth + 1)) } else { None }
        } else if code == PUSH_TRANSFORM {
            if within(u, a, 6) { Some((a + 6, depth + 1)) } else { None }
        } else if code == SHIFT {
            if within(u, a, 2) { Some((a + 2, depth)) } else { None }
        } else if code == POP_CLIP {
            if depth > 0 { Some((a, (depth - 1) as nat)) } else { None }
        } else {
            None
        }
    }
}

/// The commands from `i` end exactly at `end`, with every clip closed.
pub open spec fn ops_ok(u: Seq<u32>, i: int, end: int, depth: nat) -> bool
    decreases end - i,
{
    if i == end {
        depth == 0
    } else {
        match step(u, i, depth) {
            Some((j, d)) => i < j && j <= end && ops_ok(u, j, end, d),
            None => false,
        }
    }
}

/// `n` passes from `at`, ending the buffer.
pub open spec fn passes_ok(u: Seq<u32>, at: int, n: nat) -> bool
    decreases n,
{
    if n == 0 {
        at == u.len()
    } else {
        within(u, at, 5) && within(u, at + 5, u[at + 4] as int) && ops_ok(u, at + 5, at + 5 + u[at + 4], 0)
            && passes_ok(u, at + 5 + u[at + 4], (n - 1) as nat)
    }
}

/// `u` is a frame.
pub open spec fn frame_ok(u: Seq<u32>) -> bool {
    within(u, 0, 4) && u[0] == DAMAGE && (u[2] == 0 || (u[2] == 1 && u[3] == 1)) && passes_ok(u, 4, u[3] as nat)
}

pub open spec fn opt(o: Option<usize>) -> Option<int> {
    match o { Some(j) => Some(j as int), None => None }
}

} // verus!

/// Whether words `[i, i + n)` exist.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == within(u@, i as int, n as int), u@.len() <= usize::MAX, no_unwind))]
fn fits(u: &[u32], i: usize, n: usize) -> bool {
    i <= u.len() && n <= u.len() - i
}

/// Whether `k` blocks of `m` words exist from `i` (no overflow).
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires 1 <= m <= 6,
    ensures r == within(u@, i as int, m * k as int), u@.len() <= usize::MAX,
    no_unwind
))]
fn fits_times(u: &[u32], i: usize, m: usize, k: u32) -> bool {
    if i > u.len() {
        return false;
    }
    let rest = u.len() - i;
    let r = (k as usize) <= rest / m;
    #[cfg(verus_keep_ghost)]
    proof! {
        let (kk, rr, mm) = (k as int, rest as int, m as int);
        assert((kk <= rr / mm) == (mm * kk <= rr)) by (nonlinear_arith) requires 1 <= mm <= 6, 0 <= rr, 0 <= kk;
    }
    r
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == command_len(code), no_unwind))]
fn command_len_of(code: u32) -> usize {
    match code {
        0 | 1 => 3,
        2 => 5,
        3 | 5 => 7,
        4 => 1,
        _ => 0,
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures opt(r) == commands_end(u@, i as int, n as nat), no_unwind))]
fn commands_end_of(u: &[u32], i: usize, n: u32) -> Option<usize> {
    let mut at = i;
    let mut left = n;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            commands_end(u@, i as int, n as nat) == commands_end(u@, at as int, left as nat),
        decreases left,
    ))]
    while left > 0 {
        if !fits(u, at, 1) {
            return None;
        }
        let len = command_len_of(u[at]);
        if len == 0 || !fits(u, at, len) {
            return None;
        }
        if u[at] == 5 && !((u[at + 3] == 0 || u[at + 3] == 1) && (u[at + 4] == 0 || u[at + 4] == 1)) {
            return None;
        }
        at += len;
        left -= 1;
    }
    Some(at)
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures opt(r) == quad_end(u@, i as int), no_unwind))]
fn quad_end_of(u: &[u32], i: usize) -> Option<usize> {
    if !fits(u, i, 10) || !fits(u, i + 10, 1) {
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(!within(u@, i as int + 10, 1));
        }
        return None;
    }
    let k = i + 10;
    let j = if u[k] == 0 {
        k + 1
    } else if u[k] == 1 && fits(u, k + 1, 1) {
        k + 2
    } else if u[k] == 2 && fits(u, k + 1, 2) && fits_times(u, k + 3, 2, u[k + 2]) {
        k + 3 + 2 * u[k + 2] as usize
    } else if u[k] == 3 && fits(u, k + 1, 3) && fits_times(u, k + 4, 2, u[k + 3]) {
        k + 4 + 2 * u[k + 3] as usize
    } else if u[k] == 4 && fits(u, k + 1, 4) && fits_times(u, k + 5, 2, u[k + 4]) {
        k + 5 + 2 * u[k + 4] as usize
    } else {
        return None;
    };
    if fits(u, j, 10) && (u[j + 8] == 0 || u[j + 8] == 1) && fits_times(u, j + 10, 6, u[j + 9]) {
        Some(j + 10 + 6 * u[j + 9] as usize)
    } else {
        None
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures opt(r) == glyphs_end(u@, i as int), no_unwind))]
fn glyphs_end_of(u: &[u32], i: usize) -> Option<usize> {
    if fits(u, i, 6) && fits_times(u, i + 6, 3, u[i + 5]) { Some(i + 6 + 3 * u[i + 5] as usize) } else { None }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures opt(r) == path_end(u@, i as int), no_unwind))]
fn path_end_of(u: &[u32], i: usize) -> Option<usize> {
    if !fits(u, i, 5) || !fits(u, i + 5, 1) {
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(!within(u@, i as int + 5, 1));
        }
        return None;
    }
    let f = i + 5;
    let s = if u[f] == 0 {
        f + 1
    } else if u[f] == 1 && fits(u, f, 2) {
        f + 2
    } else {
        return None;
    };
    if !fits(u, s, 1) {
        return None;
    }
    let c = if u[s] == 0 {
        s + 1
    } else if u[s] == 1 && fits(u, s, 3) {
        s + 3
    } else {
        return None;
    };
    if !fits(u, c, 1) {
        return None;
    }
    commands_end_of(u, c + 1, u[c])
}

/// The command at `i` under `depth` open clips (see `step`). (Matches, not
/// `Option::map`: Verus verifies them directly.)
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    ensures
        match r {
            Some((j, d)) => step(u@, i as int, depth as nat) == Some((j as int, d as nat)),
            None => step(u@, i as int, depth as nat) is None || depth == usize::MAX,
        },
    no_unwind
))]
#[allow(clippy::manual_map)]
fn step_of(u: &[u32], i: usize, depth: usize) -> Option<(usize, usize)> {
    if !fits(u, i, 1) {
        return None;
    }
    let code = u[i];
    let a = i + 1;
    if code == QUAD {
        match quad_end_of(u, a) {
            Some(j) => Some((j, depth)),
            None => None,
        }
    } else if code == GLYPHS {
        match glyphs_end_of(u, a) {
            Some(j) => Some((j, depth)),
            None => None,
        }
    } else if code == PATH {
        match path_end_of(u, a) {
            Some(j) => Some((j, depth)),
            None => None,
        }
    } else if code == ICON {
        if fits(u, a, 9) && (u[a + 6] == 0 || u[a + 6] == 1) { Some((a + 9, depth)) } else { None }
    } else if code == IMAGE {
        if fits(u, a, 6) { Some((a + 6, depth)) } else { None }
    } else if code == PUSH_CLIP {
        if fits(u, a, 9) && depth < usize::MAX { Some((a + 9, depth + 1)) } else { None }
    } else if code == PUSH_LAYER {
        if fits(u, a, 1) && depth < usize::MAX { Some((a + 1, depth + 1)) } else { None }
    } else if code == PUSH_TRANSFORM {
        if fits(u, a, 6) && depth < usize::MAX { Some((a + 6, depth + 1)) } else { None }
    } else if code == SHIFT {
        if fits(u, a, 2) { Some((a + 2, depth)) } else { None }
    } else if code == POP_CLIP {
        if depth > 0 { Some((a, depth - 1)) } else { None }
    } else {
        None
    }
}

/// Whether the commands in `[i, end)` form a pass (see `ops_ok`).
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires i <= end <= u@.len(),
    ensures r == ops_ok(u@, i as int, end as int, 0),
    no_unwind
))]
fn ops_ok_of(u: &[u32], i: usize, end: usize) -> bool {
    let mut at = i;
    let mut depth: usize = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            i <= at <= end <= u@.len(),
            depth <= at,
            ops_ok(u@, i as int, end as int, 0) == ops_ok(u@, at as int, end as int, depth as nat),
        decreases end - at,
    ))]
    while at < end {
        match step_of(u, at, depth) {
            Some((j, d)) => {
                if !(at < j && j <= end) {
                    return false;
                }
                #[cfg(verus_keep_ghost)]
                proof! {
                    // A push takes at least 2 words (a layer's; a clip's
                    // 9), so open groups stay below the index.
                    assert(d <= depth + 1);
                    assert(d > depth ==> j >= at + 2);
                }
                at = j;
                depth = d;
            }
            None => {
                #[cfg(verus_keep_ghost)]
                proof! {
                    assert(depth < usize::MAX);
                }
                return false;
            }
        }
    }
    depth == 0
}

/// Whether `u` is a frame (`frame_ok`).
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == frame_ok(u@), no_unwind))]
pub fn validate(u: &[u32]) -> bool {
    if !fits(u, 0, 4) || u[0] != DAMAGE || !(u[2] == 0 || (u[2] == 1 && u[3] == 1)) {
        return false;
    }
    let mut at: usize = 4;
    let mut left = u[3];
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            at <= u@.len(),
            frame_ok(u@) == passes_ok(u@, at as int, left as nat),
        decreases left,
    ))]
    while left > 0 {
        if !fits(u, at, 5) || !fits(u, at + 5, u[at + 4] as usize) {
            return false;
        }
        let end = at + 5 + u[at + 4] as usize;
        if !ops_ok_of(u, at + 5, end) {
            return false;
        }
        at = end;
        left -= 1;
    }
    at == u.len()
}

#[cfg(verus_keep_ghost)]
verus! {

/// `u` and `v` hold the same words `[a, b)`.
pub open spec fn agree(u: Seq<u32>, v: Seq<u32>, a: int, b: int) -> bool {
    0 <= a <= b && b <= u.len() && b <= v.len() && forall|k: int| a <= k < b ==> u[k] == v[k]
}

proof fn agree_within(u: Seq<u32>, v: Seq<u32>, a: int, b: int, c: int, d: int)
    requires agree(u, v, a, b), a <= c, c <= d, d <= b,
    ensures agree(u, v, c, d),
{
}

proof fn commands_end_ge(u: Seq<u32>, i: int, n: nat)
    requires commands_end(u, i, n) is Some,
    ensures commands_end(u, i, n).unwrap() >= i,
    decreases n,
{
    if n > 0 { commands_end_ge(u, i + command_len(u[i]), (n - 1) as nat); }
}

proof fn commands_agree(u: Seq<u32>, v: Seq<u32>, i: int, n: nat)
    requires commands_end(u, i, n) is Some, agree(u, v, i, commands_end(u, i, n).unwrap()),
    ensures commands_end(v, i, n) == commands_end(u, i, n),
    decreases n,
{
    if n > 0 {
        let next = i + command_len(u[i]);
        commands_end_ge(u, next, (n - 1) as nat);
        assert(u[i] == v[i]);
        if u[i] == 5 { assert(u[i + 3] == v[i + 3] && u[i + 4] == v[i + 4]); }
        commands_agree(u, v, next, (n - 1) as nat);
    }
}

/// The command at `i` reads only its own words, and moves past them.
proof fn step_agree(u: Seq<u32>, v: Seq<u32>, i: int, depth: nat)
    requires step(u, i, depth) is Some, agree(u, v, i, step(u, i, depth).unwrap().0),
    ensures step(v, i, depth) == step(u, i, depth),
{
    step_advances(u, i, depth);
    let a = i + 1;
    assert(u[i] == v[i]);
    if u[i] == QUAD {
        let k = a + 10;
        assert(u[k] == v[k]);
        if u[k] == 2 { assert(u[k + 2] == v[k + 2]); }
        if u[k] == 3 { assert(u[k + 3] == v[k + 3]); }
        if u[k] == 4 { assert(u[k + 4] == v[k + 4]); }
        let j = if u[k] == 0 { k + 1 } else if u[k] == 1 { k + 2 } else if u[k] == 2 { k + 3 + 2 * u[k + 2] }
            else if u[k] == 3 { k + 4 + 2 * u[k + 3] } else { k + 5 + 2 * u[k + 4] };
        assert(u[j + 8] == v[j + 8] && u[j + 9] == v[j + 9]);
    } else if u[i] == GLYPHS {
        assert(u[a + 5] == v[a + 5]);
    } else if u[i] == PATH {
        let f = a + 5;
        let s = if u[f] == 0 { f + 1 } else { f + 2 };
        let c = if u[s] == 0 { s + 1 } else { s + 3 };
        commands_end_ge(u, c + 1, u[c] as nat);
        assert(u[f] == v[f]);
        assert(u[s] == v[s]);
        assert(u[c] == v[c]);
        commands_agree(u, v, c + 1, u[c] as nat);
    } else if u[i] == ICON {
        assert(u[a + 6] == v[a + 6]);
    }
}

proof fn step_advances(u: Seq<u32>, i: int, depth: nat)
    requires step(u, i, depth) is Some,
    ensures i < step(u, i, depth).unwrap().0 <= u.len(),
{
    let a = i + 1;
    if u[i] == PATH {
        let f = a + 5;
        let s = if u[f] == 0 { f + 1 } else { f + 2 };
        let c = if u[s] == 0 { s + 1 } else { s + 3 };
        commands_end_ge(u, c + 1, u[c] as nat);
        commands_le(u, c + 1, u[c] as nat);
    }
}

proof fn commands_le(u: Seq<u32>, i: int, n: nat)
    requires commands_end(u, i, n) is Some, 0 <= i <= u.len(),
    ensures commands_end(u, i, n).unwrap() <= u.len(),
    decreases n,
{
    if n > 0 { commands_le(u, i + command_len(u[i]), (n - 1) as nat); }
}

/// The commands `[i, end)` take `d0` open clips to `d1`.
pub open spec fn reach(u: Seq<u32>, i: int, end: int, d0: nat, d1: nat) -> bool
    decreases end - i,
{
    if i >= end {
        i == end && d0 == d1
    } else {
        match step(u, i, d0) {
            Some((j, d)) => i < j && j <= end && reach(u, j, end, d, d1),
            None => false,
        }
    }
}

proof fn reach_agree(u: Seq<u32>, v: Seq<u32>, i: int, end: int, d0: nat, d1: nat)
    requires reach(u, i, end, d0, d1), agree(u, v, i, end),
    ensures reach(v, i, end, d0, d1),
    decreases end - i,
{
    if i < end {
        let (j, d) = step(u, i, d0).unwrap();
        step_agree(u, v, i, d0);
        reach_agree(u, v, j, end, d, d1);
    }
}

proof fn reach_append(u: Seq<u32>, i: int, j: int, d0: nat, d: nat)
    requires reach(u, i, j, d0, d), step(u, j, d) is Some, j < step(u, j, d).unwrap().0, i <= j,
    ensures reach(u, i, step(u, j, d).unwrap().0, d0, step(u, j, d).unwrap().1),
    decreases j - i,
{
    let (k, d2) = step(u, j, d).unwrap();
    if i < j {
        let (m, dm) = step(u, i, d0).unwrap();
        reach_append(u, m, j, dm, d);
    } else {
        assert(reach(u, k, k, d2, d2));
    }
}

proof fn reach_ops(u: Seq<u32>, i: int, end: int, d0: nat)
    requires reach(u, i, end, d0, 0),
    ensures ops_ok(u, i, end, d0),
    decreases end - i,
{
    if i < end {
        let (j, d) = step(u, i, d0).unwrap();
        reach_ops(u, j, end, d);
    }
}

/// `n` passes from `at` end exactly at `end`.
pub open spec fn passes_to(u: Seq<u32>, at: int, end: int, n: nat) -> bool
    decreases n,
{
    if n == 0 {
        at == end
    } else {
        within(u, at, 5) && at + 5 + u[at + 4] <= end && ops_ok(u, at + 5, at + 5 + u[at + 4], 0)
            && passes_to(u, at + 5 + u[at + 4], end, (n - 1) as nat)
    }
}

proof fn passes_ge(u: Seq<u32>, at: int, end: int, n: nat)
    requires passes_to(u, at, end, n),
    ensures at <= end,
    decreases n,
{
    if n > 0 { passes_ge(u, at + 5 + u[at + 4], end, (n - 1) as nat); }
}

proof fn ops_agree(u: Seq<u32>, v: Seq<u32>, i: int, end: int, d: nat)
    requires ops_ok(u, i, end, d), agree(u, v, i, end),
    ensures ops_ok(v, i, end, d),
    decreases end - i,
{
    if i != end {
        let (j, d2) = step(u, i, d).unwrap();
        step_agree(u, v, i, d);
        ops_agree(u, v, j, end, d2);
    }
}

proof fn passes_agree(u: Seq<u32>, v: Seq<u32>, at: int, end: int, n: nat)
    requires passes_to(u, at, end, n), agree(u, v, at, end),
    ensures passes_to(v, at, end, n),
    decreases n,
{
    if n > 0 {
        let e = at + 5 + u[at + 4];
        assert(u[at + 4] == v[at + 4]);
        passes_ge(u, e, end, (n - 1) as nat);
        ops_agree(u, v, at + 5, e, 0);
        passes_agree(u, v, e, end, (n - 1) as nat);
    }
}

proof fn passes_append(u: Seq<u32>, at: int, end: int, n: nat)
    requires passes_to(u, at, end, n), within(u, end, 5), ops_ok(u, end + 5, end + 5 + u[end + 4], 0),
        end + 5 + u[end + 4] <= u.len(),
    ensures passes_to(u, at, end + 5 + u[end + 4], n + 1),
    decreases n,
{
    if n > 0 {
        passes_append(u, at + 5 + u[at + 4], end, (n - 1) as nat);
    } else {
        assert(passes_to(u, end + 5 + u[end + 4], end + 5 + u[end + 4], 0));
    }
}

proof fn passes_whole(u: Seq<u32>, at: int, n: nat)
    requires passes_to(u, at, u.len() as int, n),
    ensures passes_ok(u, at, n),
    decreases n,
{
    if n > 0 { passes_whole(u, at + 5 + u[at + 4], (n - 1) as nat); }
}

} // verus!

/// Writes a frame that is valid by construction (`frame_ok`), whatever its
/// caller appends. The caller appends a command's words (`push`, `extend`)
/// and `commit`s it: a command the grammar rejects there (a malformed one,
/// or a `POP_CLIP` with no clip open) is dropped. Passes close their open
/// clips, and the counts in the header and each pass are written by the
/// writer. Words before the last commit can't be touched.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct FrameWriter<M> {
    out: alloc::vec::Vec<u32>,
    /// The end of the committed words.
    mark: usize,
    /// The open pass's first word.
    start: usize,
    depth: usize,
    passes: u32,
    open: bool,
    full: bool,
    memory: core::marker::PhantomData<M>,
}

#[cfg(verus_keep_ghost)]
verus! {
impl<M> FrameWriter<M> {
    pub closed spec fn inv(&self) -> bool {
        let u = self.out@;
        &&& 4 <= self.mark <= u.len() && u[0] == DAMAGE && (u[2] == 0 || u[2] == 1)
        &&& self.passes < u32::MAX
        &&& !self.open ==> passes_to(u, 4, self.mark as int, self.passes as nat)
        &&& self.open ==> self.passes < u32::MAX - 1 && 4 <= self.start && self.start + 5 <= self.mark
            && passes_to(u, 4, self.start as int, self.passes as nat)
            && reach(u, self.start + 5, self.mark as int, 0, self.depth as nat)
            && self.mark - (self.start + 5) + self.depth <= u32::MAX
    }
}

proof fn writer_agree(u: Seq<u32>, v: Seq<u32>, mark: int, start: int, depth: nat, passes: nat, open: bool)
    requires
        agree(u, v, 0, mark), 4 <= mark,
        !open ==> passes_to(u, 4, mark, passes),
        open ==> 4 <= start && start + 5 <= mark && passes_to(u, 4, start, passes) && reach(u, start + 5, mark, 0, depth),
    ensures
        !open ==> passes_to(v, 4, mark, passes),
        open ==> passes_to(v, 4, start, passes) && reach(v, start + 5, mark, 0, depth),
        u[0] == v[0] && u[2] == v[2],
{
    if open {
        passes_ge(u, 4, start, passes);
        passes_agree(u, v, 4, start, passes);
        reach_agree(u, v, start + 5, mark, 0, depth);
    } else {
        passes_agree(u, v, 4, mark, passes);
    }
}
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl<M: crate::memory::VecMemory> FrameWriter<M> {
    /// A frame in `out` (replacing its words), clearing to `background`;
    /// `full` repaints the whole canvas in one pass.
    #[cfg_attr(verus_keep_ghost, verus_spec(w => ensures w.inv(), no_unwind))]
    pub fn new(out: alloc::vec::Vec<u32>, background: u32, full: bool) -> Self {
        let mut out = out;
        M::cut(&mut out, 0);
        M::append(&mut out, DAMAGE);
        M::append(&mut out, background);
        M::append(&mut out, if full { 1 } else { 0 });
        M::append(&mut out, 0);
        let w = FrameWriter { out, mark: 4, start: 0, depth: 0, passes: 0, open: false, full, memory: core::marker::PhantomData };
        #[cfg(verus_keep_ghost)]
        proof! { assert(passes_to(w.out@, 4, 4, 0)); }
        w
    }

    /// Append a word of the command being written.
    #[cfg_attr(verus_keep_ghost, verus_spec(requires old(self).inv(), ensures final(self).inv(), no_unwind))]
    pub fn push(&mut self, word: u32) {
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost u = self.out@; }
        M::append(&mut self.out, word);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(agree(u, self.out@, 0, self.mark as int));
            writer_agree(u, self.out@, self.mark as int, self.start as int, self.depth as nat, self.passes as nat, self.open);
        }
    }

    /// Append words of the command being written.
    #[cfg_attr(verus_keep_ghost, verus_spec(requires old(self).inv(), ensures final(self).inv(), no_unwind))]
    pub fn extend(&mut self, words: &[u32]) {
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost u = self.out@; }
        M::extend(&mut self.out, words);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(agree(u, self.out@, 0, self.mark as int)) by {
                assert forall|k: int| 0 <= k < self.mark implies u[k] == self.out@[k] by { assert((u + words@)[k] == u[k]); }
            }
            writer_agree(u, self.out@, self.mark as int, self.start as int, self.depth as nat, self.passes as nat, self.open);
        }
    }

    /// Drop the words appended since the last commit.
    #[cfg_attr(verus_keep_ghost, verus_spec(
        requires old(self).inv(),
        ensures final(self).inv(), final(self).out@.len() == final(self).mark,
            final(self).open == old(self).open, final(self).start == old(self).start,
            final(self).depth == old(self).depth, final(self).passes == old(self).passes, final(self).mark == old(self).mark,
            final(self).full == old(self).full,
        no_unwind
    ))]
    fn drop_pending(&mut self) {
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost u = self.out@; }
        M::cut(&mut self.out, self.mark);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(agree(u, self.out@, 0, self.mark as int));
            writer_agree(u, self.out@, self.mark as int, self.start as int, self.depth as nat, self.passes as nat, self.open);
        }
    }

    /// Keep the words appended since the last commit if they are exactly
    /// one command the grammar allows here; otherwise drop them.
    #[cfg_attr(verus_keep_ghost, verus_spec(kept => requires old(self).inv(), ensures final(self).inv(), no_unwind))]
    pub fn commit(&mut self) -> bool {
        if !self.open {
            self.drop_pending();
            return false;
        }
        let len = self.out.len();
        match step_of(self.out.as_slice(), self.mark, self.depth) {
            Some((j, d)) => {
                #[cfg(verus_keep_ghost)]
                proof! { step_advances(self.out@, self.mark as int, self.depth as nat); }
                let used = j - (self.start + 5);
                if j == len && d <= u32::MAX as usize && used <= u32::MAX as usize - d {
                    #[cfg(verus_keep_ghost)]
                    proof! { reach_append(self.out@, self.start + 5, self.mark as int, 0, self.depth as nat); }
                    self.mark = j;
                    self.depth = d;
                    true
                } else {
                    self.drop_pending();
                    false
                }
            }
            None => {
                self.drop_pending();
                false
            }
        }
    }

    /// Close the open pass: drop what was not committed, close its open
    /// clips and write its length.
    #[cfg_attr(verus_keep_ghost, verus_spec(
        requires old(self).inv(),
        ensures final(self).inv(), !final(self).open, final(self).out@.len() == final(self).mark,
            final(self).full == old(self).full,
        no_unwind
    ))]
    fn end_pass(&mut self) {
        self.drop_pending();
        if !self.open {
            return;
        }
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant self.inv(), self.open, self.out@.len() == self.mark, self.full == old(self).full,
            decreases self.depth,
        ))]
        while self.depth > 0 {
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost u = self.out@; }
            M::append(&mut self.out, POP_CLIP);
            #[cfg(verus_keep_ghost)]
            proof! {
                let v = self.out@;
                assert(agree(u, v, 0, self.mark as int));
                writer_agree(u, v, self.mark as int, self.start as int, self.depth as nat, self.passes as nat, true);
                assert(step(v, self.mark as int, self.depth as nat) == Some((self.mark + 1, (self.depth - 1) as nat)));
                reach_append(v, self.start + 5, self.mark as int, 0, self.depth as nat);
            }
            self.mark = self.out.len();
            self.depth = self.depth - 1;
        }
        let words = self.mark - (self.start + 5);
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost u = self.out@; }
        M::replace(&mut self.out, self.start + 4, words as u32);
        #[cfg(verus_keep_ghost)]
        proof! {
            let v = self.out@;
            let s = self.start as int;
            let m = self.mark as int;
            passes_ge(u, 4, s, self.passes as nat);
            passes_agree(u, v, 4, s, self.passes as nat);
            reach_agree(u, v, s + 5, m, 0, 0);
            reach_ops(v, s + 5, m, 0);
            assert(v[s + 4] == words);
            passes_append(v, 4, s, self.passes as nat);
        }
        self.passes = self.passes + 1;
        self.open = false;
    }

    /// Start a pass repainting `rect` (`x0 y0 x1 y1`), closing the open one.
    /// Past `u32::MAX - 1` passes, the rest are dropped.
    #[cfg_attr(verus_keep_ghost, verus_spec(requires old(self).inv(), ensures final(self).inv(), no_unwind))]
    pub fn begin_pass(&mut self, rect: [u32; 4]) {
        self.end_pass();
        if self.passes >= u32::MAX - 1 {
            return;
        }
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost u = self.out@; }
        M::append(&mut self.out, rect[0]);
        M::append(&mut self.out, rect[1]);
        M::append(&mut self.out, rect[2]);
        M::append(&mut self.out, rect[3]);
        M::append(&mut self.out, 0);
        #[cfg(verus_keep_ghost)]
        proof! {
            let v = self.out@;
            assert(agree(u, v, 0, self.mark as int));
            writer_agree(u, v, self.mark as int, self.start as int, self.depth as nat, self.passes as nat, false);
            assert(reach(v, self.mark + 5, self.mark + 5, 0, 0));
        }
        self.start = self.mark;
        self.mark = self.out.len();
        self.depth = 0;
        self.open = true;
    }

    /// The frame's words.
    #[cfg_attr(verus_keep_ghost, verus_spec(out => requires self.inv(), ensures frame_ok(out@), no_unwind))]
    pub fn finish(self) -> alloc::vec::Vec<u32> {
        let mut w = self;
        w.end_pass();
        let passes = w.passes;
        let full = w.full && passes == 1;
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost u = w.out@; }
        M::replace(&mut w.out, 3, passes);
        M::replace(&mut w.out, 2, if full { 1 } else { 0 });
        #[cfg(verus_keep_ghost)]
        proof! {
            let v = w.out@;
            assert(agree(u, v, 4, w.mark as int));
            passes_agree(u, v, 4, w.mark as int, passes as nat);
            passes_whole(v, 4, passes as nat);
        }
        w.out
    }
}

/// The commands of a valid frame, pass by pass: each command's code and
/// first operand word, in order (for checking a decoder against it).
#[cfg(any(test, feature = "std"))]
pub fn commands(u: &[u32]) -> Option<alloc::vec::Vec<alloc::vec::Vec<(u32, usize)>>> {
    if !validate(u) {
        return None;
    }
    let mut passes = alloc::vec::Vec::new();
    let mut at = 4;
    for _ in 0..u[3] {
        let end = at + 5 + u[at + 4] as usize;
        let mut pass = alloc::vec::Vec::new();
        let (mut i, mut depth) = (at + 5, 0);
        while i < end {
            pass.push((u[i], i + 1));
            (i, depth) = step_of(u, i, depth)?;
        }
        passes.push(pass);
        at = end;
    }
    Some(passes)
}
