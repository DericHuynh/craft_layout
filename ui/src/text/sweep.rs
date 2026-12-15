//! Glyph and icon outlines prepared for the Scanline Sweeper (Rook, "The
//! Scanline Sweeper: A Glyph Rendering Algorithm", 2026, §3.1): the GPU
//! renderer computes each pixel's coverage analytically from directed
//! quadratic Béziers, and needs every one of them monotonic in both x and y,
//! so that any scanline crosses it at most once and its bounding box is the
//! box of its endpoints.
//!
//! Points are integers in font units (fonts sit on a 1024- or 2048-unit
//! grid; callers scale implicit half-unit points by two). A quadratic with
//! an extremum on an axis is split exactly there (its derivative's root),
//! the split point rounded to the grid, and every piece then has its control
//! point clamped between its endpoints. The clamp is what the proofs rest
//! on: whatever the rounding does, every piece is monotonic, pieces chain
//! end to start, and the curve keeps its endpoints (`monotone_pieces`).
#![allow(unexpected_cfgs)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// The largest coordinate magnitude accepted: products of three stay well
/// inside `i128`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const MAX_COORD: i64 = 16_777_216;

/// A quadratic Bézier: start, control, end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Quad {
    /// The start point.
    pub p0: (i64, i64),
    /// The control point.
    pub p1: (i64, i64),
    /// The end point.
    pub p2: (i64, i64),
}

#[cfg(verus_keep_ghost)]
verus! {

pub open spec fn between(m: i64, a: i64, b: i64) -> bool {
    (a <= m && m <= b) || (b <= m && m <= a)
}

pub open spec fn in_range(p: (i64, i64)) -> bool {
    -MAX_COORD <= p.0 <= MAX_COORD && -MAX_COORD <= p.1 <= MAX_COORD
}

pub open spec fn bounded(q: Quad) -> bool {
    in_range(q.p0) && in_range(q.p1) && in_range(q.p2)
}

/// Monotonic in both axes: the control point lies between the endpoints on
/// each, so the curve's coordinates never turn back.
pub open spec fn monotone(q: Quad) -> bool {
    between(q.p1.0, q.p0.0, q.p2.0) && between(q.p1.1, q.p0.1, q.p2.1)
}

/// `n` pieces from `q.p0` to `q.p2`, each one's end the next one's start.
pub open spec fn chain(q: Quad, pieces: [Quad; 4], n: usize) -> bool {
    &&& 1 <= n <= 4
    &&& pieces[0].p0 == q.p0
    &&& pieces[n as int - 1].p2 == q.p2
    &&& forall |i: int| 0 <= i < n - 1 ==> #[trigger] pieces[i].p2 == pieces[i + 1].p0
}

}

/// `m` moved between `a` and `b`, unchanged when already there.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    ensures between(out, a, b), between(m, a, b) ==> out == m,
        (a <= b ==> a <= out <= b), (b <= a ==> b <= out <= a),
    no_unwind
))]
pub fn clamp_between(m: i64, a: i64, b: i64) -> i64 {
    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
    if m < lo { lo } else if m > hi { hi } else { m }
}

/// The piece with its control point clamped between its endpoints.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    requires bounded(q),
    ensures monotone(out), out.p0 == q.p0, out.p2 == q.p2, bounded(out),
        monotone(q) ==> out == q,
    no_unwind
))]
pub fn tame(q: Quad) -> Quad {
    Quad { p0: q.p0, p1: (clamp_between(q.p1.0, q.p0.0, q.p2.0), clamp_between(q.p1.1, q.p0.1, q.p2.1)), p2: q.p2 }
}

/// The smallest and largest of three values.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    ensures out.0 <= a && out.0 <= b && out.0 <= c, out.1 >= a && out.1 >= b && out.1 >= c,
        out.0 == a || out.0 == b || out.0 == c, out.1 == a || out.1 == b || out.1 == c,
    no_unwind
))]
fn hull(a: i64, b: i64, c: i64) -> (i64, i64) {
    let lo = if a <= b { a } else { b };
    let lo = if lo <= c { lo } else { c };
    let hi = if a >= b { a } else { b };
    let hi = if hi >= c { hi } else { c };
    (lo, hi)
}

/// A coordinate at the split `t = n/d` from its three values on that axis,
/// `((d-n)² a + 2n(d-n) b + n² c) / d²`, kept inside their hull (where the
/// exact value lies; the division only rounds).
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    requires 0 < n < d, d <= 4 * MAX_COORD + 4,
        -MAX_COORD <= a <= MAX_COORD, -MAX_COORD <= b <= MAX_COORD, -MAX_COORD <= c <= MAX_COORD,
    ensures -MAX_COORD <= out <= MAX_COORD,
    no_unwind
))]
fn at_split(a: i64, b: i64, c: i64, n: i64, d: i64) -> i64 {
    let m = (d - n) as i128;
    let (a, b, c, n, d) = (a as i128, b as i128, c as i128, n as i128, d as i128);
    #[cfg(verus_keep_ghost)]
    proof! {
        // d ≤ 4·2^24 + 4 = 67108868, |a|, |b|, |c| ≤ 2^24 = 16777216.
        assert(0 < m < d);
        assert(m * m <= 67108868 * 67108868 && n * m <= 67108868 * 67108868 && n * n <= 67108868 * 67108868) by(nonlinear_arith)
            requires 0 < m <= 67108868, 0 < n <= 67108868;
        assert(0 < m * m && 0 < n * m && 0 < n * n) by(nonlinear_arith) requires 0 < m, 0 < n;
        assert(-(67108868 * 67108868 * 16777216) <= m * m * a <= 67108868 * 67108868 * 16777216) by(nonlinear_arith)
            requires 0 < m * m <= 67108868 * 67108868, -16777216 <= a <= 16777216;
        assert(-(67108868 * 67108868 * 16777216) <= n * m * b <= 67108868 * 67108868 * 16777216) by(nonlinear_arith)
            requires 0 < n * m <= 67108868 * 67108868, -16777216 <= b <= 16777216;
        assert(-(67108868 * 67108868 * 16777216) <= n * n * c <= 67108868 * 67108868 * 16777216) by(nonlinear_arith)
            requires 0 < n * n <= 67108868 * 67108868, -16777216 <= c <= 16777216;
        assert(0 < d * d <= 67108868 * 67108868) by(nonlinear_arith) requires 0 < d <= 67108868;
    }
    let num = m * m * a + 2 * (n * m * b) + n * n * c;
    let raw = num / (d * d);
    let (lo, hi) = hull(a as i64, b as i64, c as i64);
    let raw = if raw < lo as i128 { lo as i128 } else if raw > hi as i128 { hi as i128 } else { raw };
    raw as i64
}

/// `a + (b - a) n / d`, kept between `a` and `b`, for `0 < n < d`.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    requires 0 < n < d, d <= 4 * MAX_COORD + 4, -MAX_COORD <= a <= MAX_COORD, -MAX_COORD <= b <= MAX_COORD,
    ensures between(out, a, b),
    no_unwind
))]
fn lerp(a: i64, b: i64, n: i64, d: i64) -> i64 {
    let (a2, b2, n2, d2) = (a as i128, b as i128, n as i128, d as i128);
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(-(16777216 * 67108868) <= a2 * (d2 - n2) <= 16777216 * 67108868) by(nonlinear_arith)
            requires -16777216 <= a2 <= 16777216, 0 < d2 - n2 <= 67108868;
        assert(-(16777216 * 67108868) <= b2 * n2 <= 16777216 * 67108868) by(nonlinear_arith)
            requires -16777216 <= b2 <= 16777216, 0 < n2 <= 67108868;
    }
    let raw = (a2 * (d2 - n2) + b2 * n2) / d2;
    let raw = if raw < -(MAX_COORD as i128) { -MAX_COORD } else if raw > MAX_COORD as i128 { MAX_COORD } else { raw as i64 };
    clamp_between(raw, a, b)
}

/// `q` split where it turns back on axis `y` (`false`: x), if it does: two
/// pieces sharing the turning point, else `q` itself.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    requires bounded(q),
    ensures bounded(out.0), out.0.p0 == q.p0,
        match out.1 { Some(second) => bounded(second) && out.0.p2 == second.p0 && second.p2 == q.p2, None => out.0.p2 == q.p2 },
    no_unwind
))]
pub fn split_turn(q: Quad, y: bool) -> (Quad, Option<Quad>) {
    let (a, b, c) = if y { (q.p0.1, q.p1.1, q.p2.1) } else { (q.p0.0, q.p1.0, q.p2.0) };
    if (a <= b && b <= c) || (c <= b && b <= a) {
        return (q, None);
    }
    // The derivative's root t = (a - b) / (a - 2b + c), inside (0, 1) when
    // the control point lies outside its endpoints.
    let (mut n, mut d) = (a - b, a - 2 * b + c);
    if d < 0 {
        n = -n;
        d = -d;
    }
    if !(0 < n && n < d) {
        return (q, None);
    }
    let turn = (at_split(q.p0.0, q.p1.0, q.p2.0, n, d), at_split(q.p0.1, q.p1.1, q.p2.1, n, d));
    let left = (lerp(q.p0.0, q.p1.0, n, d), lerp(q.p0.1, q.p1.1, n, d));
    let right = (lerp(q.p1.0, q.p2.0, n, d), lerp(q.p1.1, q.p2.1, n, d));
    (Quad { p0: q.p0, p1: left, p2: turn }, Some(Quad { p0: turn, p1: right, p2: q.p2 }))
}

/// `q` as at most four pieces, each monotonic on both axes, chained from its
/// start to its end: split at its turn in x, each part at its turn in y,
/// then every control point clamped between its piece's endpoints.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    requires bounded(q),
    ensures chain(q, out.0, out.1), forall |i: int| 0 <= i < out.1 ==> #[trigger] monotone(out.0[i]),
    no_unwind
))]
pub fn monotone_pieces(q: Quad) -> ([Quad; 4], usize) {
    let (first, second) = split_turn(q, false);
    let (a, b) = split_turn(first, true);
    let mut out = [tame(a), tame(a), tame(a), tame(a)];
    let mut n = 1usize;
    if let Some(b) = b {
        out[n] = tame(b);
        n += 1;
    }
    if let Some(second) = second {
        let (c, e) = split_turn(second, true);
        out[n] = tame(c);
        n += 1;
        if let Some(e) = e {
            out[n] = tame(e);
            n += 1;
        }
    }
    (out, n)
}

/// A line as a quadratic, its control point at the midpoint: monotonic.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    requires in_range(p0), in_range(p2),
    ensures monotone(out), out.p0 == p0, out.p2 == p2, bounded(out),
    no_unwind
))]
pub fn line_quad(p0: (i64, i64), p2: (i64, i64)) -> Quad {
    let x = clamp_between((p0.0 + p2.0) / 2, p0.0, p2.0);
    let y = clamp_between((p0.1 + p2.1) / 2, p0.1, p2.1);
    Quad { p0, p1: (x, y), p2 }
}

/// Whether a piece is horizontal: a sweep to the right covers nothing of
/// it, and the shader's crossings would divide by its zero height, so it is
/// left out.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    ensures out == (q.p0.1 == q.p2.1), monotone(q) && out ==> q.p1.1 == q.p0.1,
    no_unwind
))]
pub fn flat(q: Quad) -> bool {
    q.p0.1 == q.p2.1
}

#[cfg(verus_keep_ghost)]
verus! {

/// A span `[lo, hi]` meets the band `[a, b]` with positive height.
pub open spec fn meets(lo: int, hi: int, a: int, b: int) -> bool {
    lo < b && hi > a
}

proof fn div_bounds(x: int, h: int, b: int)
    requires x >= 0, h > 0,
    ensures (x / h <= b) == (x < (b + 1) * h), (x / h >= b) == (x >= b * h),
{
    vstd::arithmetic::div_mod::lemma_fundamental_div_mod(x, h);
    let q = x / h;
    let r = x % h;
    if q <= b {
        assert(x < (b + 1) * h) by(nonlinear_arith) requires x == h * q + r, 0 <= r < h, q <= b, h > 0;
    } else {
        assert(x >= (b + 1) * h) by(nonlinear_arith) requires x == h * q + r, 0 <= r, q >= b + 1, h > 0;
    }
    if q >= b {
        assert(x >= b * h) by(nonlinear_arith) requires x == h * q + r, 0 <= r, q >= b, h > 0;
    } else {
        assert(x < b * h) by(nonlinear_arith) requires x == h * q + r, r < h, q <= b - 1, h > 0;
    }
}

}

/// The bands from `origin`, each `height` tall, that a piece spanning
/// `[lo, hi]` vertically meets: exactly those from `first` to `last`, so a
/// band's list holds every piece crossing it (the shader reads one band's
/// list for the part of a pixel's window inside that band).
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    requires 0 < height <= 2 * MAX_COORD, 0 < count <= 64, -MAX_COORD <= origin <= lo, lo < hi <= MAX_COORD,
        hi <= origin + (count as i64) * height,
    ensures out.0 <= out.1 < count,
        forall |b: int| 0 <= b < count ==> (#[trigger] meets(lo as int, hi as int, origin + b * height, origin + (b + 1) * height)
            == (out.0 <= b <= out.1)),
    no_unwind
))]
pub fn band_span(lo: i64, hi: i64, origin: i64, height: i64, count: usize) -> (usize, usize) {
    let _ = count;
    let first = (lo - origin) / height;
    let last = (hi - origin - 1) / height;
    #[cfg(verus_keep_ghost)]
    proof! {
        let (x, y, h) = ((lo - origin) as int, (hi - origin - 1) as int, height as int);
        div_bounds(x, h, count as int - 1);
        div_bounds(y, h, count as int - 1);
        assert(y < count as int * h);
        assert forall |b: int| 0 <= b < count implies #[trigger] meets(lo as int, hi as int, origin + b * height, origin + (b + 1) * height)
            == (first <= b <= last) by {
            div_bounds(x, h, b);
            div_bounds(y, h, b);
            assert(origin + (b + 1) * h == origin as int + (b + 1) * h);
        }
        div_bounds(y, h, y / h);
        div_bounds(x, h, y / h);
        div_bounds(x, h, 0);
        div_bounds(y, h, 0);
        assert(x <= y);
    }
    (first as usize, last as usize)
}

#[cfg(all(test, not(verus_keep_ghost)))]
mod tests {
    use super::*;

    fn monotone(q: &Quad) -> bool {
        let between = |m: i64, a: i64, b: i64| (a <= m && m <= b) || (b <= m && m <= a);
        between(q.p1.0, q.p0.0, q.p2.0) && between(q.p1.1, q.p0.1, q.p2.1)
    }

    fn at(q: &Quad, t: f64) -> (f64, f64) {
        let f = |a: i64, b: i64, c: i64| (1.0 - t) * (1.0 - t) * a as f64 + 2.0 * t * (1.0 - t) * b as f64 + t * t * c as f64;
        (f(q.p0.0, q.p1.0, q.p2.0), f(q.p0.1, q.p1.1, q.p2.1))
    }

    #[test]
    fn an_arch_splits_at_its_top_into_monotone_pieces_that_follow_it() {
        // Up and back down: its top is at t = 1/2, (500, 500).
        let arch = Quad { p0: (0, 0), p1: (500, 1000), p2: (1000, 0) };
        let (pieces, n) = monotone_pieces(arch);
        assert_eq!(n, 2);
        assert_eq!(pieces[0].p2, (500, 500));
        assert!(pieces[..n].iter().all(monotone));
        // Every piece stays within a font unit of the original curve.
        for piece in &pieces[..n] {
            for k in 0..=16 {
                let (x, y) = at(piece, k as f64 / 16.0);
                let nearest = (0..=1000).map(|j| { let (ox, oy) = at(&arch, j as f64 / 1000.0); (ox - x).hypot(oy - y) }).fold(f64::INFINITY, f64::min);
                assert!(nearest < 1.5, "piece point ({x}, {y}) is {nearest} from the curve");
            }
        }
    }

    #[test]
    fn turns_on_both_axes_make_up_to_three_pieces_and_monotone_curves_stay_whole() {
        let hook = Quad { p0: (0, 0), p1: (2000, 1000), p2: (0, 300) };
        let (pieces, n) = monotone_pieces(hook);
        assert!((2..=4).contains(&n));
        assert!(pieces[..n].iter().all(monotone));
        assert_eq!((pieces[0].p0, pieces[n - 1].p2), (hook.p0, hook.p2));
        assert!(pieces[..n].windows(2).all(|w| w[0].p2 == w[1].p0));
        let gentle = Quad { p0: (0, 0), p1: (10, 5), p2: (20, 20) };
        assert_eq!(monotone_pieces(gentle).1, 1);
        assert_eq!(monotone_pieces(gentle).0[0], gentle);
    }
}
