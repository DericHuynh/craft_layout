//! The ideal-arithmetic facts behind `src/geometry.rs` (`GEOMETRY.md` §2.3,
//! §2.4 and §4), over the integers.
//!
//! Every statement here is a homogeneous polynomial inequality, so it holds
//! for rationals too: multiply all variables by a common denominator. The
//! `f32` values layout computes with are rationals, and each square root is
//! an upper bound `s ≥ 0` with `s² ≥ x`, as the rounded-up evaluation in
//! `footprint` gives, so these are the facts `footprint` and `max_area`
//! rest on. Their rounding is checked natively (`tests/geometry.rs`), and
//! `fit_budget` checks its fit at run time (`proofs/view.rs`).
//!
//! Lengths here are half-extents about the box's centre: a point of the
//! outline is `(x, y)` with the bounds below, and its image along a parent
//! axis is `a·x + c·y` for that axis's row `(a, c)` of the map.
#![allow(unused_imports)]
use vstd::prelude::*;
use vstd::arithmetic::mul::*;

verus! {

pub open spec fn abs(v: int) -> int { if v < 0 { -v } else { v } }

proof fn abs_product(a: int, x: int)
    ensures abs(a * x) == abs(a) * abs(x),
{
    if a < 0 && x < 0 { assert(a * x == (-a) * (-x)) by (nonlinear_arith); }
    else if a < 0 { assert(abs(a * x) == (-a) * x) by (nonlinear_arith) requires a < 0, x >= 0; }
    else if x < 0 { assert(abs(a * x) == a * (-x)) by (nonlinear_arith) requires a >= 0, x < 0; }
    else { assert(a * x >= 0) by (nonlinear_arith) requires a >= 0, x >= 0; }
}

proof fn bounded_product(a: int, x: int, bound: int)
    requires abs(x) <= bound,
    ensures abs(a * x) <= abs(a) * bound,
{
    abs_product(a, x);
    lemma_mul_inequality(abs(x), bound, abs(a));
    lemma_mul_is_commutative(abs(x), abs(a));
    lemma_mul_is_commutative(bound, abs(a));
}

/// The rectangle's support (§2.4): a point of a `2P × 2Q` box maps within
/// `|a|·P + |c|·Q` of the centre, so the box's footprint, twice that, holds
/// it. This is `footprint`'s `Rect` case.
pub proof fn rect_holds_its_points(a: int, c: int, x: int, y: int, p: int, q: int)
    requires abs(x) <= p, abs(y) <= q,
    ensures abs(a * x + c * y) <= abs(a) * p + abs(c) * q,
{
    bounded_product(a, x, p);
    bounded_product(c, y, q);
}

/// Cauchy–Schwarz in two dimensions, through Lagrange's identity:
/// `(a·u + c·v)² + (a·v − c·u)² = (a² + c²)(u² + v²)`.
pub proof fn cauchy_schwarz(a: int, c: int, u: int, v: int)
    ensures (a * u + c * v) * (a * u + c * v) <= (a * a + c * c) * (u * u + v * v),
{
    let (au, cv, av, cu) = (a * u, c * v, a * v, c * u);
    assert((au + cv) * (au + cv) == au * au + 2 * (au * cv) + cv * cv) by (nonlinear_arith);
    assert((av - cu) * (av - cu) == av * av - 2 * (av * cu) + cu * cu) by (nonlinear_arith);
    assert(au * cv == av * cu) by (nonlinear_arith) requires au == a * u, cv == c * v, av == a * v, cu == c * u;
    assert(au * au + av * av == (a * a) * (u * u + v * v)) by (nonlinear_arith) requires au == a * u, av == a * v;
    assert(cv * cv + cu * cu == (c * c) * (u * u + v * v)) by (nonlinear_arith) requires cv == c * v, cu == c * u;
    assert((a * a) * (u * u + v * v) + (c * c) * (u * u + v * v) == (a * a + c * c) * (u * u + v * v)) by (nonlinear_arith);
    assert((av - cu) * (av - cu) >= 0) by (nonlinear_arith);
}

/// From `t² ≤ s²` and `s ≥ 0`, `|t| ≤ s`.
pub proof fn root_bound(t: int, s: int)
    requires s >= 0, t * t <= s * s,
    ensures abs(t) <= s,
{
    if abs(t) > s {
        assert(abs(t) * abs(t) > s * s) by (nonlinear_arith) requires abs(t) > s, s >= 0;
        assert(abs(t) * abs(t) == t * t) by (nonlinear_arith);
    }
}

/// A rounded corner's arc (§2.4): a point `r·(u, v)/U` with `u² + v² ≤ U²`
/// maps within `r·s` when `s ≥ ‖(a, c)‖` (`s ≥ 0`, `s² ≥ a² + c²`):
/// `U·|a·u + c·v| ≤ U·s·U`, i.e. `|a·u + c·v| ≤ s·U`.
pub proof fn arc_holds_its_points(a: int, c: int, u: int, v: int, unit: int, s: int)
    requires unit >= 0, s >= 0, u * u + v * v <= unit * unit, s * s >= a * a + c * c,
    ensures abs(a * u + c * v) <= s * unit,
{
    cauchy_schwarz(a, c, u, v);
    assert(a * a + c * c >= 0 && u * u + v * v >= 0) by (nonlinear_arith);
    lemma_mul_inequality(a * a + c * c, s * s, u * u + v * v);
    lemma_mul_inequality(u * u + v * v, unit * unit, s * s);
    lemma_mul_is_commutative(a * a + c * c, u * u + v * v);
    lemma_mul_is_commutative(s * s, u * u + v * v);
    lemma_mul_is_commutative(s * s, unit * unit);
    assert(s * s >= 0) by (nonlinear_arith);
    assert((s * s) * (unit * unit) == (s * unit) * (s * unit)) by (nonlinear_arith);
    assert(s * unit >= 0) by (nonlinear_arith) requires s >= 0, unit >= 0;
    root_bound(a * u + c * v, s * unit);
}

/// The rounded rectangle's support (`footprint`'s `Rounded` and `Capsule`
/// cases): a point of a `2P × 2Q` box rounded by `r` is a point of the
/// inner `2(P − r) × 2(Q − r)` box plus a point of a disc of radius `r`,
/// written over a common unit `U`: `(x·U + r·u, y·U + r·v)` with
/// `u² + v² ≤ U²`. Its image is within `U·(|a|(P − r) + |c|(Q − r) + r·s)`.
pub proof fn rounded_holds_its_points(a: int, c: int, x: int, y: int, u: int, v: int,
    p: int, q: int, r: int, unit: int, s: int)
    requires 0 <= r, r <= p, r <= q, abs(x) <= p - r, abs(y) <= q - r,
        unit >= 0, s >= 0, u * u + v * v <= unit * unit, s * s >= a * a + c * c,
    ensures abs(a * (x * unit + r * u) + c * (y * unit + r * v))
        <= unit * (abs(a) * (p - r) + abs(c) * (q - r) + r * s),
{
    rect_holds_its_points(a, c, x, y, p - r, q - r);
    arc_holds_its_points(a, c, u, v, unit, s);
    let inner = a * x + c * y;
    let arc = a * u + c * v;
    assert(a * (x * unit + r * u) == unit * (a * x) + r * (a * u)) by (nonlinear_arith);
    assert(c * (y * unit + r * v) == unit * (c * y) + r * (c * v)) by (nonlinear_arith);
    lemma_mul_is_distributive_add(unit, a * x, c * y);
    lemma_mul_is_distributive_add(r, a * u, c * v);
    bounded_product(unit, inner, abs(a) * (p - r) + abs(c) * (q - r));
    assert(abs(unit) == unit);
    bounded_product(r, arc, s * unit);
    assert(abs(r) == r);
    assert(r * (s * unit) == unit * (r * s)) by (nonlinear_arith);
    assert(unit * (abs(a) * (p - r) + abs(c) * (q - r)) + unit * (r * s)
        == unit * (abs(a) * (p - r) + abs(c) * (q - r) + r * s)) by (nonlinear_arith);
}

/// The ellipse's support (`footprint`'s `Ellipse` case): a point with
/// `x²Q² + y²P² ≤ P²Q²` maps within `s` when `s² ≥ (aP)² + (cQ)²`.
/// Cauchy–Schwarz on `(aP, cQ)` and `(xQ, yP)`: `PQ·|ax + cy| ≤ s·PQ`.
pub proof fn ellipse_holds_its_points(a: int, c: int, x: int, y: int, p: int, q: int, s: int)
    requires p > 0, q > 0, s >= 0, x * x * (q * q) + y * y * (p * p) <= p * p * (q * q),
        s * s >= (a * p) * (a * p) + (c * q) * (c * q),
    ensures abs(a * x + c * y) <= s,
{
    let pq = p * q;
    assert(pq > 0) by (nonlinear_arith) requires p > 0, q > 0, pq == p * q;
    // (aP)(xQ) + (cQ)(yP) = PQ·(ax + cy), and ‖(xQ, yP)‖ ≤ PQ.
    assert((a * p) * (x * q) == pq * (a * x)) by (nonlinear_arith) requires pq == p * q;
    assert((c * q) * (y * p) == pq * (c * y)) by (nonlinear_arith) requires pq == p * q;
    lemma_mul_is_distributive_add(pq, a * x, c * y);
    assert((x * q) * (x * q) + (y * p) * (y * p) <= pq * pq) by (nonlinear_arith)
        requires x * x * (q * q) + y * y * (p * p) <= p * p * (q * q), pq == p * q;
    arc_holds_its_points(a * p, c * q, x * q, y * p, pq, s);
    // |PQ·(ax + cy)| ≤ s·PQ, and PQ > 0.
    abs_product(pq, a * x + c * y);
    assert(abs(pq) == pq);
    if abs(a * x + c * y) > s {
        assert(pq * abs(a * x + c * y) > pq * s) by (nonlinear_arith) requires pq > 0, abs(a * x + c * y) > s;
        assert(pq * s == s * pq) by (nonlinear_arith);
    }
}

/// The footprint's bounds of a transformed box (§2.3): a `w × h` box
/// (full sides) has footprint `|a|w + |c|h` across and `|b|w + |d|h` down.
pub open spec fn bounds_x(a: int, c: int, w: int, h: int) -> int { abs(a) * w + abs(c) * h }
pub open spec fn bounds_y(b: int, d: int, w: int, h: int) -> int { abs(b) * w + abs(d) * h }

/// The maximal-area rule's bound (§2.3): along a constraint line
/// `A·w + C·h ≤ W` (with `A, C > 0`), every box has `4AC·w·h ≤ W²`
/// (`(Aw − Ch)² ≥ 0`), and the line's midpoint `(W/2A, W/2C)` attains it.
/// So when that midpoint meets the other constraint it is the maximum,
/// which is why `max_area` offers it.
pub proof fn constraint_area_bound(aa: int, cc: int, budget: int, w: int, h: int)
    requires aa > 0, cc > 0, w >= 0, h >= 0, aa * w + cc * h <= budget,
    ensures 4 * aa * cc * (w * h) <= budget * budget,
{
    assert((aa * w - cc * h) * (aa * w - cc * h) >= 0) by (nonlinear_arith);
    assert(4 * aa * cc * (w * h) == (aa * w + cc * h) * (aa * w + cc * h) - (aa * w - cc * h) * (aa * w - cc * h))
        by (nonlinear_arith);
    assert(aa * w + cc * h >= 0) by (nonlinear_arith) requires aa > 0, cc > 0, w >= 0, h >= 0;
    assert((aa * w + cc * h) * (aa * w + cc * h) <= budget * budget) by (nonlinear_arith)
        requires 0 <= aa * w + cc * h, aa * w + cc * h <= budget;
}

/// The midpoint attains the bound: with `2A·w = W` and `2C·h = W`,
/// `4AC·w·h = W²` and `A·w + C·h = W`.
pub proof fn midpoint_attains(aa: int, cc: int, budget: int, w: int, h: int)
    requires 2 * aa * w == budget, 2 * cc * h == budget,
    ensures 4 * aa * cc * (w * h) == budget * budget, aa * w + cc * h == budget,
{
    assert(4 * aa * cc * (w * h) == (2 * aa * w) * (2 * cc * h)) by (nonlinear_arith);
    assert(2 * (aa * w) == budget && 2 * (cc * h) == budget) by (nonlinear_arith)
        requires 2 * aa * w == budget, 2 * cc * h == budget;
}

/// A box within both midpoints' halves fits both constraints: if
/// `2|a|w ≤ W`, `2|c|h ≤ W`, `2|b|w ≤ H` and `2|d|h ≤ H` then its bounds
/// fit `W × H` (WPF's starting point before it scales to the corner).
pub proof fn halves_fit(a: int, b: int, c: int, d: int, w: int, h: int, bw: int, bh: int)
    requires w >= 0, h >= 0, 2 * abs(a) * w <= bw, 2 * abs(c) * h <= bw, 2 * abs(b) * w <= bh, 2 * abs(d) * h <= bh,
    ensures bounds_x(a, c, w, h) <= bw, bounds_y(b, d, w, h) <= bh,
{
    assert(2 * (abs(a) * w) <= bw && 2 * (abs(c) * h) <= bw && 2 * (abs(b) * w) <= bh && 2 * (abs(d) * h) <= bh)
        by (nonlinear_arith) requires 2 * abs(a) * w <= bw, 2 * abs(c) * h <= bw, 2 * abs(b) * w <= bh, 2 * abs(d) * h <= bh;
}

/// Scaling a box by `e/E` (with `e ≤ E` chosen as the smaller of the two
/// budgets' ratios to its bounds) keeps it inside: if `E·W' ≤ … ` — in
/// the multiplied-out form, from `e·X ≤ E·W` and `e·Y ≤ E·H` the scaled
/// bounds `(e/E)·X` and `(e/E)·Y` fit. Bounds are linear in the box, so
/// the scaled box's bounds are the bounds scaled.
pub proof fn scaled_bounds(a: int, b: int, c: int, d: int, w: int, h: int, e: int)
    ensures bounds_x(a, c, e * w, e * h) == e * bounds_x(a, c, w, h),
        bounds_y(b, d, e * w, e * h) == e * bounds_y(b, d, w, h),
{
    assert(abs(a) * (e * w) + abs(c) * (e * h) == e * (abs(a) * w + abs(c) * h)) by (nonlinear_arith);
    assert(abs(b) * (e * w) + abs(d) * (e * h) == e * (abs(b) * w + abs(d) * h)) by (nonlinear_arith);
}

/// The aspect fit (`Fit::Scale`, `aspect_area`): a box `w × h` of aspect
/// `r = w / h` (here `h·r = w`) with `w·(|a|·r + |c|) ≤ W·r` — that is,
/// `w ≤ W / (|a| + |c|/r)` — has bounds `|a|w + |c|h ≤ W` across; down is
/// the same with `(b, d, H)`.
pub proof fn aspect_box_fits(a: int, c: int, w: int, h: int, r: int, budget: int)
    requires r > 0, w >= 0, h >= 0, h * r == w, w * (abs(a) * r + abs(c)) <= budget * r,
    ensures abs(a) * w + abs(c) * h <= budget,
{
    assert((abs(a) * w + abs(c) * h) * r == w * (abs(a) * r + abs(c))) by (nonlinear_arith)
        requires h * r == w;
    if abs(a) * w + abs(c) * h > budget {
        assert((abs(a) * w + abs(c) * h) * r > budget * r) by (nonlinear_arith)
            requires abs(a) * w + abs(c) * h > budget, r > 0;
    }
}

/// Corner avoidance (§4, `Containment::AvoidCorners`): a content corner
/// inset `i` from both sides at a corner of radius `r`, with
/// `2(r − i)² ≤ r²` (`i ≥ k·r`, `k = 1 − 1/√2`), is inside the arc, and so
/// is every content point (`x, y ≥ i` from the corner): within the corner's
/// square its distance from the arc's centre is at most `√2·(r − i) ≤ r`.
pub proof fn corner_avoided(r: int, i: int, x: int, y: int)
    requires 0 <= i <= r, 2 * ((r - i) * (r - i)) <= r * r, i <= x <= r, i <= y <= r,
    ensures (r - x) * (r - x) + (r - y) * (r - y) <= r * r,
{
    assert((r - x) * (r - x) <= (r - i) * (r - i)) by (nonlinear_arith) requires i <= x <= r;
    assert((r - y) * (r - y) <= (r - i) * (r - i)) by (nonlinear_arith) requires i <= y <= r;
}

/// An ellipse with semi-axes `A × B`: a content box with half-extents `u, v`
/// where `2u² ≤ A²` and `2v² ≤ B²` (insets `≥ k·A`, `k·B`) has its corners
/// inside: `u²B² + v²A² ≤ A²B²`.
pub proof fn ellipse_corner_avoided(a: int, b: int, u: int, v: int)
    requires a > 0, b > 0, 2 * (u * u) <= a * a, 2 * (v * v) <= b * b,
    ensures (u * u) * (b * b) + (v * v) * (a * a) <= (a * a) * (b * b),
{
    assert(2 * ((u * u) * (b * b)) <= (a * a) * (b * b)) by (nonlinear_arith)
        requires 2 * (u * u) <= a * a, b * b >= 0;
    assert(2 * ((v * v) * (a * a)) <= (b * b) * (a * a)) by (nonlinear_arith)
        requires 2 * (v * v) <= b * b, a * a >= 0;
    assert((b * b) * (a * a) == (a * a) * (b * b)) by (nonlinear_arith);
}

/// The radius bound `insets` reads (§4): a corner is drawn with radius
/// `min(r, s/2)`, `s` the box's shorter side (`paint::corner_radii`), and
/// `s ≤ E` for the box's extent `E` along either axis, so the drawn radius
/// is at most `min(r, E/2)`, which reads that axis alone.
pub proof fn drawn_radius_bound(r: int, s: int, e: int)
    requires 0 <= s <= e,
    ensures (if 2 * r <= s { r } else { s / 2 }) <= (if 2 * r <= e { r } else { e / 2 }),
{
    if 2 * r > s && 2 * r <= e {
        assert(s / 2 <= r) by (nonlinear_arith) requires 2 * r > s, s >= 0;
    }
    if 2 * r > e {
        assert(s / 2 <= e / 2) by (nonlinear_arith) requires s <= e, s >= 0;
    }
}

/// The content region `E − inset(E)` grows with `E` when the insets grow
/// more slowly than the box (each side's slope is `k·share ≤ k/2·2 < 1`):
/// so the extents that hold `c` are those at or above one least extent, the
/// least is `contain(c)`, `region(contain(c)) ≥ c`, and `contain` grows with
/// `c` (a larger `c` is held only higher up).
pub proof fn region_grows(inset: spec_fn(int) -> int, x: int, y: int)
    requires x <= y, inset(y) - inset(x) <= y - x,
    ensures x - inset(x) <= y - inset(y),
{
}

pub proof fn held_above(inset: spec_fn(int) -> int, c: int, x: int, y: int)
    requires x <= y, inset(y) - inset(x) <= y - x, x - inset(x) >= c,
    ensures y - inset(y) >= c,
{
    region_grows(inset, x, y);
}

/// Contour spacing (§5): the previous shape dilated by the gap `d` holds
/// every point within `d` of it. For a corner disk of radius `r` (the
/// rounded rectangle is the hull of its corner disks and sides): a point
/// `p` within `d` of a point `q` of the disk centred at `c` is within
/// `r + d` of `c`, so the dilated corner is the disk of radius `r + d`
/// (with `u = p − q`, `v = q − c`: `|u + v|² ≤ (d + r)²` by Cauchy–Schwarz).
pub proof fn dilated_disk_holds(ux: int, uy: int, vx: int, vy: int, d: int, r: int)
    requires d >= 0, r >= 0, ux * ux + uy * uy <= d * d, vx * vx + vy * vy <= r * r,
    ensures (ux + vx) * (ux + vx) + (uy + vy) * (uy + vy) <= (d + r) * (d + r),
{
    // u·v ≤ |u||v| ≤ d·r.
    cauchy_schwarz(ux, uy, vx, vy);
    let dot = ux * vx + uy * vy;
    assert(ux * ux + uy * uy >= 0 && vx * vx + vy * vy >= 0) by (nonlinear_arith);
    lemma_mul_inequality(ux * ux + uy * uy, d * d, vx * vx + vy * vy);
    lemma_mul_inequality(vx * vx + vy * vy, r * r, d * d);
    lemma_mul_is_commutative(ux * ux + uy * uy, vx * vx + vy * vy);
    lemma_mul_is_commutative(d * d, vx * vx + vy * vy);
    lemma_mul_is_commutative(r * r, d * d);
    assert(d * d >= 0) by (nonlinear_arith);
    assert((d * d) * (r * r) == (d * r) * (d * r)) by (nonlinear_arith);
    assert(d * r >= 0) by (nonlinear_arith) requires d >= 0, r >= 0;
    root_bound(dot, d * r);
    assert((ux + vx) * (ux + vx) + (uy + vy) * (uy + vy) == (ux * ux + uy * uy) + 2 * dot + (vx * vx + vy * vy)) by (nonlinear_arith)
        requires dot == ux * vx + uy * vy;
    assert((d + r) * (d + r) == d * d + 2 * (d * r) + r * r) by (nonlinear_arith);
}

/// The profile step of contour spacing (§5): if every point of the dilated
/// previous shape at cross position `y` is at or left of `right(y)`, every
/// point of the child (starting at `s`) at `y` is at or right of
/// `s + left(y)`, and `s ≥ right(y) − left(y)` at every shared `y`, then no
/// child point is left of a dilated point at the same `y`: the child meets
/// the dilated shape at most on its boundary, so the shapes are at least
/// `d` apart.
pub proof fn profiles_separate(right: spec_fn(int) -> int, left: spec_fn(int) -> int, s: int, y: int, xa: int, xb: int)
    requires xa <= right(y), xb >= s + left(y), s >= right(y) - left(y),
    ensures xa <= xb,
{
}

/// Per-item corner avoidance (§4): a middle item (any after the first)
/// starts at least a gap after the first item, which starts at or after
/// the main-axis inset, so it starts at or after `inset + gap`; the end is
/// the same from the other side. So its band lies in `item_insets`' band.
pub proof fn middle_items_in_band(inset: int, first_start: int, first_size: int, gap: int, start: int)
    requires first_start >= inset, first_size >= 0, start >= first_start + first_size + gap,
    ensures start >= inset + gap,
{
}

/// `band_span` (§6) and `item_insets` read a band's ends only: a convex
/// edge profile (how far a convex shape's left edge is in, as a function
/// of height) lies under its chord, so over `[a, b]` it is at most its
/// larger end value (multiplied out: `(b − a)·f(x) ≤ (b − x)·f(a) + (x − a)·f(b)`).
pub proof fn convex_profile_at_ends(a: int, b: int, x: int, fa: int, fb: int, fx: int)
    requires a < b, a <= x <= b, (b - a) * fx <= (b - x) * fa + (x - a) * fb,
    ensures fx <= if fa >= fb { fa } else { fb },
{
    let top = if fa >= fb { fa } else { fb };
    assert((b - x) * fa + (x - a) * fb <= (b - x) * top + (x - a) * top) by (nonlinear_arith)
        requires a <= x <= b, fa <= top, fb <= top;
    assert((b - x) * top + (x - a) * top == (b - a) * top) by (nonlinear_arith);
    if fx > top {
        assert((b - a) * fx > (b - a) * top) by (nonlinear_arith) requires fx > top, b - a > 0;
    }
}

/// A corner family (§4) in a corner's own frame. `cut(ρ, a, b)`: the point
/// `a` in from one side and `b` from the other is cut away by a corner of
/// extent `ρ`; `clear(ρ, t)`: how far in the shape starts at depth `t` (its
/// clearance); `kd(ρ)`: its diagonal depth. Round, superellipse, scoop and
/// notch corners alike: the cut is symmetric and downward closed (a point
/// further in on both axes than one left whole is left whole), and the
/// clearance's point and the diagonal's are left whole.
pub open spec fn corner_family(cut: spec_fn(int, int, int) -> bool, clear: spec_fn(int, int) -> int, kd: spec_fn(int) -> int) -> bool {
    &&& forall|r: int, a: int, b: int| #[trigger] cut(r, a, b) == cut(r, b, a)
    &&& forall|r: int, a: int, b: int, x: int, y: int| #![trigger cut(r, a, b), cut(r, x, y)]
        !cut(r, a, b) && a <= x && b <= y ==> !cut(r, x, y)
    &&& forall|r: int, t: int| 0 <= t ==> !cut(r, #[trigger] clear(r, t), t)
    &&& forall|r: int| !cut(r, #[trigger] kd(r), kd(r))
}

/// What a corner asks of the axis whose other axis has padding `q`
/// (`corner_reach`): the clearance at that depth when it is past the
/// diagonal, else the diagonal.
pub open spec fn corner_need(clear: spec_fn(int, int) -> int, kd: spec_fn(int) -> int, r: int, q: int) -> int {
    if q > kd(r) { clear(r, q) } else { kd(r) }
}

/// One axis's corner inset (`side_insets`): its padding `p`, or what the
/// corner asks.
pub open spec fn corner_inset(clear: spec_fn(int, int) -> int, kd: spec_fn(int) -> int, r: int, p: int, q: int) -> int {
    let need = corner_need(clear, kd, r, q);
    if p >= need { p } else { need }
}

/// The corner rule leaves the content corner whole (§4): where the padding
/// across is past the diagonal, the content corner is past the clearance
/// there; otherwise, past the diagonal on both axes.
pub proof fn corner_rule_clears(cut: spec_fn(int, int, int) -> bool, clear: spec_fn(int, int) -> int, kd: spec_fn(int) -> int, r: int, px: int, py: int)
    requires corner_family(cut, clear, kd), px >= 0, py >= 0,
    ensures !cut(r, corner_inset(clear, kd, r, px, py), corner_inset(clear, kd, r, py, px)),
{
    let (a, b) = (corner_inset(clear, kd, r, px, py), corner_inset(clear, kd, r, py, px));
    if py > kd(r) {
        assert(!cut(r, clear(r, py), py));
        assert(a >= clear(r, py) && b >= py);
        assert(!cut(r, a, b));
    } else if px > kd(r) {
        assert(!cut(r, clear(r, px), px));
        assert(cut(r, px, clear(r, px)) == cut(r, clear(r, px), px));
        assert(a >= px && b >= clear(r, px));
        assert(!cut(r, a, b));
    } else {
        assert(!cut(r, kd(r), kd(r)));
        assert(a >= kd(r) && b >= kd(r));
        assert(!cut(r, a, b));
    }
}

/// The clearance shrinks with depth and grows with the corner's extent, as
/// the diagonal grows; past the diagonal it is at most the diagonal; and
/// both are lengths, at least zero.
pub open spec fn corner_order(clear: spec_fn(int, int) -> int, kd: spec_fn(int) -> int) -> bool {
    &&& forall|r: int, t: int| 0 <= #[trigger] clear(r, t)
    &&& forall|r: int| 0 <= r ==> 0 <= #[trigger] kd(r)
    &&& forall|r: int, s: int, t: int| 0 <= s <= t ==> #[trigger] clear(r, t) <= #[trigger] clear(r, s)
    &&& forall|r: int, s: int, t: int| 0 <= r <= s ==> #[trigger] clear(r, t) <= #[trigger] clear(s, t)
    &&& forall|r: int, s: int| 0 <= r <= s ==> #[trigger] kd(r) <= #[trigger] kd(s)
    &&& forall|r: int| #[trigger] clear(r, kd(r)) <= kd(r)
}

/// What a corner asks grows with its extent (§4): so insets read at an
/// upper bound on the corner (`declared_bound` across) are at least those
/// of the corner drawn.
pub proof fn corner_need_grows(clear: spec_fn(int, int) -> int, kd: spec_fn(int) -> int, r: int, s: int, q: int)
    requires corner_order(clear, kd), 0 <= r <= s, q >= 0,
    ensures corner_need(clear, kd, r, q) <= corner_need(clear, kd, s, q),
{
    assert(kd(r) <= kd(s));
    if q > kd(s) {
        assert(clear(r, q) <= clear(s, q));
    } else if q > kd(r) {
        // Past the smaller corner's diagonal, short of the larger's.
        assert(clear(r, q) <= clear(r, kd(r)));
        assert(clear(r, kd(r)) <= kd(r));
    }
}

/// Insets read at upper bounds `rx`, `ry` on a corner's extent `r` (each
/// axis with the other's declared bound) leave its content corner whole.
pub proof fn bounded_corner_clears(cut: spec_fn(int, int, int) -> bool, clear: spec_fn(int, int) -> int, kd: spec_fn(int) -> int,
    r: int, rx: int, ry: int, px: int, py: int)
    requires corner_family(cut, clear, kd), corner_order(clear, kd), 0 <= r <= rx, r <= ry, px >= 0, py >= 0,
    ensures !cut(r, corner_inset(clear, kd, rx, px, py), corner_inset(clear, kd, ry, py, px)),
{
    corner_rule_clears(cut, clear, kd, r, px, py);
    corner_need_grows(clear, kd, r, rx, py);
    corner_need_grows(clear, kd, r, ry, px);
    let (a, b) = (corner_inset(clear, kd, r, px, py), corner_inset(clear, kd, r, py, px));
    let (x, y) = (corner_inset(clear, kd, rx, px, py), corner_inset(clear, kd, ry, py, px));
    assert(a <= x && b <= y);
    assert(!cut(r, a, b));
    assert(!cut(r, x, y));
}

/// The scale of a corner family: the clearance is `ρ·φ(t/ρ)` with `φ`
/// nonincreasing, so at a depth no larger a share of a larger corner it is
/// no smaller; the diagonal is a fixed share; and the curve is symmetric, so
/// the clearance at the clearance's depth is back within the depth.
pub open spec fn corner_scale(clear: spec_fn(int, int) -> int, kd: spec_fn(int) -> int) -> bool {
    &&& forall|r: int, s: int, t: int, u: int| 0 < r <= s && 0 <= t && 0 <= u && t * s >= u * r ==> #[trigger] clear(r, t) <= #[trigger] clear(s, u)
    &&& forall|r: int, s: int| 0 < r && 0 < s ==> #[trigger] kd(r) * s == #[trigger] kd(s) * r
    &&& forall|r: int, t: int| 0 <= t ==> #[trigger] clear(r, clear(r, t)) <= t
}

/// A middle item's cross inset at a corner (`item_insets`): its padding
/// `pc`, or the clearance a gap past the main-axis inset the corner asks
/// (`pm` the main padding there), at most the whole corner's ask.
pub open spec fn middle_inset(clear: spec_fn(int, int) -> int, kd: spec_fn(int) -> int, r: int, pc: int, pm: int, gap: int) -> int {
    let whole = corner_need(clear, kd, r, pm);
    let reach = clear(r, corner_inset(clear, kd, r, pm, pc) + gap);
    let least = if reach <= whole { reach } else { whole };
    if pc >= least { pc } else { least }
}

/// A middle item, at least a gap past the end item's inset, is left whole
/// by the corner (§4).
pub proof fn middle_item_clears(cut: spec_fn(int, int, int) -> bool, clear: spec_fn(int, int) -> int, kd: spec_fn(int) -> int,
    r: int, pc: int, pm: int, gap: int, depth: int)
    requires corner_family(cut, clear, kd), corner_order(clear, kd), pc >= 0, pm >= 0, gap >= 0,
        depth >= corner_inset(clear, kd, r, pm, pc) + gap,
    ensures !cut(r, middle_inset(clear, kd, r, pc, pm, gap), depth),
{
    let b = corner_inset(clear, kd, r, pm, pc);
    let x = middle_inset(clear, kd, r, pc, pm, gap);
    let reach = clear(r, b + gap);
    if reach <= corner_need(clear, kd, r, pm) {
        // Past the clearance at the band's start.
        assert(b + gap >= 0) by { assert(b >= pm); }
        assert(!cut(r, clear(r, b + gap), b + gap));
        assert(x >= reach && depth >= b + gap);
        assert(!cut(r, x, depth));
    } else {
        // The whole corner inset, at least the end item's depth.
        corner_rule_clears(cut, clear, kd, r, pc, pm);
        assert(x == corner_inset(clear, kd, r, pc, pm));
        assert(!cut(r, corner_inset(clear, kd, r, pc, pm), b));
        assert(!cut(r, x, depth));
    }
}

/// The middle inset grows with the corner's extent (§4), so reading it at
/// an upper bound is safe: where the cross padding is past the diagonal it
/// is the padding (the clearance at the clearance's depth is back within
/// it); otherwise the band starts at the same share of the corner or less.
pub proof fn middle_inset_grows(clear: spec_fn(int, int) -> int, kd: spec_fn(int) -> int, r: int, s: int, pc: int, pm: int, gap: int)
    requires corner_order(clear, kd), corner_scale(clear, kd), 0 < r <= s, pc >= 0, pm >= 0, gap >= 0,
    ensures middle_inset(clear, kd, r, pc, pm, gap) <= middle_inset(clear, kd, s, pc, pm, gap),
{
    let (kr, ks) = (kd(r), kd(s));
    assert(kr >= 0 && ks >= 0);
    assert(kr <= ks);
    let br = corner_inset(clear, kd, r, pm, pc);
    let bs = corner_inset(clear, kd, s, pm, pc);
    if pc > kr {
        // The padding past the diagonal: the reach is within it, so the
        // inset is the padding, and the larger corner's is at least that.
        let cp = clear(r, pc);
        assert(cp >= 0);
        assert(br >= cp);
        assert(clear(r, br + gap) <= clear(r, cp));
        assert(clear(r, cp) <= pc);
        assert(middle_inset(clear, kd, r, pc, pm, gap) == pc);
        assert(middle_inset(clear, kd, s, pc, pm, gap) >= pc);
    } else {
        assert(pc <= ks);
        assert(br == if pm >= kr { pm } else { kr });
        assert(bs == if pm >= ks { pm } else { ks });
        // The same share of the corner or less: (br + g)·s ≥ (bs + g)·r.
        assert(kr * s == ks * r);
        assert((br + gap) * s >= (bs + gap) * r) by (nonlinear_arith)
            requires 0 < r <= s, gap >= 0, pm >= 0, 0 <= kr <= ks, kr * s == ks * r,
                br == if pm >= kr { pm } else { kr }, bs == if pm >= ks { pm } else { ks };
        assert(clear(r, br + gap) <= clear(s, bs + gap));
        corner_need_grows(clear, kd, r, s, pm);
    }
}

/// Contour spacing never places a child after box spacing would (§5), when
/// it places none before it later: its start is the larger of its contour
/// start against its previous sibling (at most its box position after that
/// sibling), that sibling's start, and the boxes' gap `d` past the earlier
/// boxes' furthest end; each is at most box spacing's start `d` past the
/// previous box.
pub proof fn contour_never_past_boxes(contour: int, prev_start: int, prev_end: int, box_prev_start: int, box_prev_end: int,
    earlier: int, box_earlier: int, d: int, start: int)
    requires d >= 0, prev_start <= box_prev_start, prev_end <= box_prev_end, box_prev_start <= box_prev_end,
        earlier <= box_earlier, box_earlier <= box_prev_end,
        start == { let near = if contour <= prev_end + d { contour } else { prev_end + d };
            let near = if near >= prev_start { near } else { prev_start };
            if near >= earlier + d { near } else { earlier + d } },
    ensures start <= box_prev_end + d,
{
}

/// The round corner (§4): a point `a`, `b` in from the box's corner is cut
/// when it is in the corner's square but outside its circle of radius `r`
/// about `(r, r)`, or outside the box.
pub open spec fn round_cut(r: int, a: int, b: int) -> bool {
    a < r && b < r && (a < 0 || b < 0 || (r - a) * (r - a) + (r - b) * (r - b) > r * r)
}

/// A scoop (§4, `corner_shape(-1)`): cut inside the circle of radius `r`
/// about the box's corner, or outside the box.
pub open spec fn scoop_cut(r: int, a: int, b: int) -> bool {
    a < r && b < r && (a < 0 || b < 0 || a * a + b * b < r * r)
}

/// A notch (§4, `corner_shape(−∞)`): its corner's square is cut.
pub open spec fn notch_cut(r: int, a: int, b: int) -> bool {
    a < r && b < r
}

/// Round corners are a corner family (`corner_family`): with a clearance
/// `r − s` whose `s` bounds the square root `√(r² − (r − t)²)` from below
/// (so the clearance is rounded up, as `clearance` rounds it), and a
/// diagonal `k` with `2(r − k)² ≤ r²` (`1 − 1/√2` rounded up).
pub proof fn round_corners_are_a_family(clear: spec_fn(int, int) -> int, kd: spec_fn(int) -> int)
    requires
        forall|r: int, t: int| 0 <= t < r ==> 0 <= #[trigger] clear(r, t) <= r
            && (r - clear(r, t)) * (r - clear(r, t)) + (r - t) * (r - t) <= r * r,
        forall|r: int, t: int| r <= t ==> #[trigger] clear(r, t) == 0,
        forall|r: int| 0 <= #[trigger] kd(r),
        forall|r: int| 0 <= r ==> 2 * (r - #[trigger] kd(r)) * (r - kd(r)) <= r * r,
    ensures corner_family(|r: int, a: int, b: int| round_cut(r, a, b), clear, kd),
{
    let cut = |r: int, a: int, b: int| round_cut(r, a, b);
    assert forall|r: int, a: int, b: int, x: int, y: int| #![trigger cut(r, a, b), cut(r, x, y)]
        !cut(r, a, b) && a <= x && b <= y implies !cut(r, x, y) by {
        if x < r && y < r && a >= 0 && b >= 0 && a < r && b < r {
            assert((r - x) * (r - x) + (r - y) * (r - y) <= (r - a) * (r - a) + (r - b) * (r - b)) by (nonlinear_arith)
                requires 0 <= a <= x < r, 0 <= b <= y < r;
        }
    }
    assert forall|r: int, t: int| 0 <= t implies !cut(r, #[trigger] clear(r, t), t) by {
        if t < r { assert(0 <= clear(r, t)); }
    }
    assert forall|r: int| !cut(r, #[trigger] kd(r), kd(r)) by {
        if 0 <= r && kd(r) < r {
            let k = kd(r);
            assert(2 * (r - k) * (r - k) <= r * r);
            assert((r - k) * (r - k) + (r - k) * (r - k) <= r * r) by (nonlinear_arith)
                requires 2 * (r - k) * (r - k) <= r * r;
        }
    }
}

/// Scoops are a corner family: with a clearance `s ≥ √(r² − t²)` (rounded
/// up) and a diagonal `k` with `2k² ≥ r²` (`1/√2` rounded up).
pub proof fn scoops_are_a_family(clear: spec_fn(int, int) -> int, kd: spec_fn(int) -> int)
    requires
        forall|r: int, t: int| 0 <= t < r ==> 0 <= #[trigger] clear(r, t) && clear(r, t) * clear(r, t) + t * t >= r * r,
        forall|r: int, t: int| r <= t ==> #[trigger] clear(r, t) == 0,
        forall|r: int| 0 <= #[trigger] kd(r) && 2 * kd(r) * kd(r) >= r * r,
    ensures corner_family(|r: int, a: int, b: int| scoop_cut(r, a, b), clear, kd),
{
    let cut = |r: int, a: int, b: int| scoop_cut(r, a, b);
    assert forall|r: int, a: int, b: int, x: int, y: int| #![trigger cut(r, a, b), cut(r, x, y)]
        !cut(r, a, b) && a <= x && b <= y implies !cut(r, x, y) by {
        if x < r && y < r && a >= 0 && b >= 0 && a < r && b < r {
            assert(x * x + y * y >= a * a + b * b) by (nonlinear_arith) requires 0 <= a <= x, 0 <= b <= y;
        }
    }
    assert forall|r: int, t: int| 0 <= t implies !cut(r, #[trigger] clear(r, t), t) by {}
    assert forall|r: int| !cut(r, #[trigger] kd(r), kd(r)) by {
        let k = kd(r);
        assert(2 * k * k >= r * r);
        assert(k * k + k * k >= r * r) by (nonlinear_arith) requires 2 * k * k >= r * r;
    }
}

/// Notches are a corner family: a clearance of the whole square short of
/// its depth, none past it, and the square's corner as diagonal.
pub proof fn notches_are_a_family(clear: spec_fn(int, int) -> int, kd: spec_fn(int) -> int)
    requires
        forall|r: int, t: int| #[trigger] clear(r, t) == if t < r { r } else { 0 },
        forall|r: int| #[trigger] kd(r) == r,
    ensures corner_family(|r: int, a: int, b: int| notch_cut(r, a, b), clear, kd),
{
    let cut = |r: int, a: int, b: int| notch_cut(r, a, b);
    assert forall|r: int, a: int, b: int, x: int, y: int| #![trigger cut(r, a, b), cut(r, x, y)]
        !cut(r, a, b) && a <= x && b <= y implies !cut(r, x, y) by {}
    assert forall|r: int, t: int| 0 <= t implies !cut(r, #[trigger] clear(r, t), t) by {}
    assert forall|r: int| !cut(r, #[trigger] kd(r), kd(r)) by {}
}

/// Where a grid's track `t` starts along an axis: its tracks lie from the
/// inset `start`, each of extent `sizes[i]` and `gap` apart.
pub open spec fn track_start(start: int, sizes: Seq<int>, gap: int, t: nat) -> int
    decreases t,
{
    if t == 0 { start } else { track_start(start, sizes, gap, (t - 1) as nat) + sizes[t - 1] + gap }
}

/// A grid item on track `t` lies at least `t` gaps past the inset (§4,
/// `cell_extensions`): tracks have no negative extent. So its depth across
/// from that side is at least the inset there plus its gaps before it, the
/// depth its cell extension reads.
pub proof fn grid_item_depth(start: int, sizes: Seq<int>, gap: int, t: nat)
    requires gap >= 0, t <= sizes.len(), forall|i: int| 0 <= i < sizes.len() ==> #[trigger] sizes[i] >= 0,
    ensures track_start(start, sizes, gap, t) >= start + t * gap,
    decreases t,
{
    if t > 0 {
        grid_item_depth(start, sizes, gap, (t - 1) as nat);
        assert(track_start(start, sizes, gap, t) == track_start(start, sizes, gap, (t - 1) as nat) + sizes[t - 1] + gap);
        assert(sizes[t - 1] >= 0);
        assert((t - 1) * gap + gap == t * gap) by (nonlinear_arith);
    } else {
        assert(t * gap == 0) by (nonlinear_arith) requires t == 0;
    }
}

/// A per-cell grid's item on a side's first track starts at the tracks'
/// start less its extension, the whole-box inset less the relieved one
/// (`cell_extensions`): no nearer the side than the relieved inset, since
/// the tracks start at or past the whole-box inset (rounded up) and the
/// extension is rounded down.
pub proof fn cell_extension_keeps_relief(tracks: int, whole: int, relieved: int, extension: int)
    requires tracks >= whole, relieved <= whole, 0 <= extension <= whole - relieved,
    ensures tracks - extension >= relieved,
{
}

/// A negative contour gap is an overlap (§5): the previous shape is eroded
/// by `e`, so its corner keeps its centre with radius `r − e`. A child disk
/// of radius `rb` whose centre stays at `dist ≥ (r − e) + rb` from it (as
/// the profile step keeps it outside the eroded disk) reaches into the
/// previous disk by `r + rb − dist ≤ e` at most; with squares, for
/// `dist² ≥ (r − e + rb)²` and lengths at least zero.
pub proof fn eroded_disk_overlap(r: int, rb: int, e: int, dist: int)
    requires 0 <= e <= r, rb >= 0, dist >= 0, dist * dist >= (r - e + rb) * (r - e + rb),
    ensures r + rb - dist <= e,
{
    let k = r - e + rb;
    assert(k >= 0);
    if dist < k {
        assert(dist * dist < k * k) by (nonlinear_arith) requires 0 <= dist < k;
    }
}

/// Concentric radii (§3.1, phase G1): a child corner inset `(dx, dy)` from
/// its parent's corner of radius `R`, with radius `R − max(dx, dy)`, lies
/// inside the parent's corner: its circle's centre is `|dx − dy|` from the
/// parent's along one axis, and `|dx − dy| + R − max(dx, dy) ≤ R`.
pub proof fn concentric_stays_inside(radius: int, dx: int, dy: int)
    requires dx >= 0, dy >= 0, radius >= dx, radius >= dy,
    ensures abs(dx - dy) + (radius - if dx >= dy { dx } else { dy }) <= radius,
{
}

} // verus!

fn main() {}
