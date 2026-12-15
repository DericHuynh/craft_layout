//! Geometry in layout (craft_layout's `GEOMETRY.md`): a node's outline,
//! what it keeps its children inside, how its children are spaced by their
//! shapes, and how its parent sees its frame (turned, or through a linear
//! map).
//!
//! The numerics are craft_layout's (`geometry`), step for step, so both give
//! the same units: curves in `f64` pixels (`libm`), rounded outward where a
//! box must hold a shape and inward where it must fit inside one. A length
//! of [`INF`] is an unbounded one (craft_layout's `Lu::INFINITY`).

use crate::{Align, Axis, Bound, Frame, Kind, Len, NONE, PX, Size, Stack, Tree, nearest_even};

/// A node's shape as layout reads it (craft_layout's `Outline`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Outline {
    /// Its box.
    #[default]
    Rect,
    /// Its box with rounded corners: radii top left, top right, bottom
    /// right, bottom left, each drawn at most half its shorter side.
    Rounded([Len; 4]),
    /// Its box with semicircular ends: radius half its shorter side.
    Capsule,
    /// Its box with superellipse corners of these radii and exponent (of
    /// 65536): convex from one up, concave below.
    Superellipse([Len; 4], Len),
    /// The ellipse inscribed in its box.
    Ellipse,
}

/// What a node keeps its children inside (craft_layout's `Containment`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Containment {
    /// Its padding box.
    #[default]
    Box,
    /// Its outline: each side inset by its padding or by what its corners
    /// ask at the other side's depth; fitting its content, the least box
    /// whose region holds it. Its length is capped at what its declarations
    /// bound it to ([`declared_bound`]), which its corners read across.
    AvoidCorners,
    /// As `AvoidCorners`, item by item in a stack that does not wrap: its
    /// first and last children take the full insets, the others across only
    /// what its outline reaches a gap in (none of them pulled back by a
    /// negative margin along it).
    AvoidCornersPerItem,
    /// Its text's lines follow its outline, each in the interval its shape
    /// allows at the line's height: drawn so by its host. Laid out as
    /// `Box`.
    FollowShape,
    /// As `FollowShape`, its text block centred down the shape.
    FollowShapeCenter,
}

/// A linear map from a node's frame to its parent's, entries of 65536: a
/// local `(x, y)` lands at `(a·x + c·y, b·x + d·y)` (craft_layout's
/// `Linear`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Linear {
    pub a: Len,
    pub b: Len,
    pub c: Len,
    pub d: Len,
}

/// How a transformed node's local box would follow its parent's room
/// (craft_layout's `Fit`): carried, not read, as a turn applies only to a
/// node its declarations size ([`Shape::turn`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Fit {
    MaxArea,
    Scale,
    Reflow,
}

/// A layout transform: the node laid out in its own frame, taking its
/// footprint in its parent's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Transform {
    pub linear: Linear,
    pub fit: Fit,
}

/// How a node's parent sees its frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Turn {
    /// As its own.
    #[default]
    None,
    /// Turned a quarter: as its box with its axes swapped.
    Quarter,
    /// Through a linear map: as its outline's footprint ([`footprint`]).
    Linear(Transform),
}

/// A node's geometry in layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Shape {
    pub outline: Outline,
    /// What it keeps its children inside: a stack's (a wrap's too), a
    /// leaf's or a text's; not a grid's.
    pub containment: Containment,
    /// A stack that does not wrap: its children's gaps are between their
    /// shapes (their outlines), not their boxes, each moved back toward the
    /// one before as far as both keep the gap; fitting them, it saves what
    /// that saves where its children's sizes are their declarations'.
    pub contour: bool,
    /// How its parent sees its frame: it takes a slot of its turned size or
    /// footprint, and is laid out as its own box centred there. Only for a
    /// node whose declarations fix its size on both axes ([`exact_extent`]);
    /// elsewhere none.
    pub turn: Turn,
}

impl Shape {
    /// A box, its children in its padding box, its frame its parent's.
    pub const NONE: Shape = Shape { outline: Outline::Rect, containment: Containment::Box, contour: false, turn: Turn::None };

    /// Whether it keeps its children off its corners.
    pub fn avoids_corners(&self) -> bool { matches!(self.containment, Containment::AvoidCorners | Containment::AvoidCornersPerItem) }
}

// --- Lengths as craft_layout's `Lu` ----------------------------------------

/// Unbounded (craft_layout's `Lu::INFINITY`).
pub const INF: Len = Len::MAX;
/// Its negative.
const NEG_INF: Len = Len::MIN;
/// The largest finite length.
const MAX: Len = Len::MAX - 1;

fn finite(v: Len) -> bool { v != INF && v != NEG_INF }

/// A length's pixels (or a factor's value), the infinities the float ones.
fn to_px(v: Len) -> f64 {
    match v { INF => f64::INFINITY, NEG_INF => f64::NEG_INFINITY, u => u as f64 / PX as f64 }
}

/// craft_layout's `Lu::add`: infinities absorb, finite sums saturate.
fn add(a: Len, b: Len) -> Len {
    const LIMIT: Len = 0x4000_0000_0000_0000;
    if -LIMIT < a && a < LIMIT && -LIMIT < b && b < LIMIT { return a + b; }
    if a == INF || b == INF { INF } else if a == NEG_INF || b == NEG_INF { NEG_INF } else { (a as i128 + b as i128).clamp(-(MAX as i128), MAX as i128) as Len }
}

/// craft_layout's `Lu::sub`.
fn sub(a: Len, b: Len) -> Len {
    const LIMIT: Len = 0x4000_0000_0000_0000;
    if -LIMIT < a && a < LIMIT && -LIMIT < b && b < LIMIT { return a - b; }
    if a == INF || b == NEG_INF { INF } else if a == NEG_INF || b == INF { NEG_INF } else { (a as i128 - b as i128).clamp(-(MAX as i128), MAX as i128) as Len }
}

/// A whole number of units as a length: the infinities past the range.
fn to_units(units: f64) -> Len {
    if units.is_nan() { 0 } else if units >= MAX as f64 { INF } else if units <= -(MAX as f64) { NEG_INF } else { units as Len }
}

/// The least length at or above `value` pixels.
fn round_up(value: f64) -> Len { to_units(libm::ceil(value * PX as f64)) }

/// The greatest length at or below `value` pixels.
fn round_down(value: f64) -> Len { to_units(libm::floor(value * PX as f64)) }

/// A length's pixels, at least zero.
fn px(length: Len) -> f64 { to_px(length).max(0.0) }

/// Relative headroom for an `f64` evaluation of non-negative terms.
const HEADROOM: f64 = 1.0 + 1.0 / (1u64 << 48) as f64;

/// Relative headroom for the corner curves' `f64` evaluation.
const SAFE: f64 = 1.0 + 1.0 / (1u64 << 40) as f64;

// --- Footprints (§2.4) --------------------------------------------------------

/// The least radius, each at most half the shorter side.
fn least_radius(radii: [Len; 4], width: f64, height: f64) -> f64 {
    let half = (width.min(height) * 0.5).max(0.0);
    radii.map(|r| if finite(r) && r > 0 { to_px(r).min(half) } else { 0.0 }).into_iter().fold(f64::INFINITY, f64::min)
}

/// A superellipse's exponent as a footprint reads it: at least 1.
fn exponent(n: Len) -> f64 { to_px(n).clamp(1.0, 1.0e4) }

/// The norm dual to the `n`-norm of `(p, q)`, both non-negative.
fn dual_norm(p: f64, q: f64, n: f64) -> f64 {
    if n <= 1.0 + 1e-9 { return p.max(q); }
    let dual = n / (n - 1.0);
    let top = p.max(q);
    if top == 0.0 { return 0.0; }
    top * libm::pow(libm::pow(p / top, dual) + libm::pow(q / top, dual), 1.0 / dual)
}

fn rounded_extent(p: f64, q: f64, w: f64, h: f64, r: f64) -> f64 {
    let (sw, sh) = ((w - 2.0 * r).max(0.0), (h - 2.0 * r).max(0.0));
    p * sw + q * sh + 2.0 * r * libm::sqrt(p * p + q * q)
}

/// The extent `outline` on a `size` box occupies along its parent's x
/// (`vertical` false) or y once `linear` maps it: the support function in
/// the two opposite directions, rounded up.
pub fn footprint(outline: Outline, linear: Linear, size: [Len; 2], vertical: bool) -> Len {
    let (p, q) = if vertical { (linear.b, linear.d) } else { (linear.a, linear.c) };
    let size = size.map(|s| s.max(0));
    if !(finite(size[0]) && finite(size[1]) && finite(p) && finite(q)) {
        let along = |k: Len, s: Len| if k == 0 || s == 0 { 0 } else { INF };
        return add(along(p, size[0]), along(q, size[1]));
    }
    if let Outline::Rect = outline {
        let per = i128::from(PX);
        let sum = i128::from(p).abs() * i128::from(size[0]) + i128::from(q).abs() * i128::from(size[1]);
        let units = (sum + per - 1) / per;
        return if units >= i128::from(MAX) { INF } else { units as Len };
    }
    let (p, q) = (to_px(p).abs(), to_px(q).abs());
    let [w, h] = size.map(to_px);
    let extent = match outline {
        Outline::Rect => unreachable!(),
        Outline::Rounded(radii) => rounded_extent(p, q, w, h, least_radius(radii, w, h)),
        Outline::Capsule => rounded_extent(p, q, w, h, w.min(h) * 0.5),
        Outline::Ellipse => libm::sqrt((p * w) * (p * w) + (q * h) * (q * h)),
        Outline::Superellipse(radii, n) => {
            let r = least_radius(radii, w, h);
            let (sw, sh) = ((w - 2.0 * r).max(0.0), (h - 2.0 * r).max(0.0));
            p * sw + q * sh + 2.0 * r * dual_norm(p, q, exponent(n))
        }
    };
    round_up(extent * HEADROOM)
}

/// The slot a node of `own` size takes in its parent when it is `turn`ed:
/// its size swapped, or its footprint.
pub fn slot_of(outline: Outline, turn: Turn, own: [Len; 2]) -> [Len; 2] {
    match turn {
        Turn::None => own,
        Turn::Quarter => [own[1], own[0]],
        Turn::Linear(transform) => [false, true].map(|vertical| footprint(outline, transform.linear, own, vertical)),
    }
}

// --- Corners (§4) ---------------------------------------------------------------

/// A corner's curve: convex of exponent `n`, or the convex curve of
/// exponent `m` mirrored about the box's corner.
#[derive(Clone, Copy)]
enum Curve {
    Convex(f64),
    Concave(f64),
}

fn curve(outline: Outline) -> Curve {
    match outline {
        Outline::Superellipse(_, n) if n >= PX => Curve::Convex(to_px(n).min(1.0e4)),
        Outline::Superellipse(_, n) if to_px(n) > 1.0e-4 => Curve::Concave(1.0 / to_px(n)),
        Outline::Superellipse(..) => Curve::Concave(f64::INFINITY),
        _ => Curve::Convex(2.0),
    }
}

/// Where a corner's curve meets its diagonal, a fraction of its extent from
/// the box's corner, rounded up.
fn diagonal(curve: Curve) -> f64 {
    let k = match curve {
        Curve::Convex(n) if n == 2.0 => 1.0 - core::f64::consts::FRAC_1_SQRT_2,
        Curve::Convex(n) => 1.0 - libm::pow(2.0, -1.0 / n),
        Curve::Concave(m) if m.is_infinite() => return 1.0,
        Curve::Concave(m) => libm::pow(2.0, -1.0 / m),
    };
    (k * SAFE).min(1.0)
}

/// How far in from its side a unit corner's curve is at depth `x` along the
/// other axis, rounded up.
fn clearance(curve: Curve, x: f64) -> f64 {
    if !(x < 1.0) { return 0.0; }
    let x = x.max(0.0);
    let reach = match curve {
        Curve::Convex(n) if n == 2.0 => 1.0 - libm::sqrt(x * (2.0 - x)),
        Curve::Convex(n) => 1.0 - libm::pow(1.0 - libm::pow(1.0 - x, n), 1.0 / n),
        Curve::Concave(m) if m.is_infinite() => 1.0,
        Curve::Concave(m) => libm::pow(1.0 - libm::pow(x, m), 1.0 / m),
    };
    (reach * SAFE + 1.0e-15).min(1.0)
}

/// What a corner of extents `along × across` asks of its side along
/// `along`, with `padding` across: its curve's clearance there when past
/// the diagonal, else the diagonal.
fn corner_reach(curve: Curve, along: f64, across: f64, padding: f64) -> f64 {
    if !(along > 0.0 && across > 0.0) { return 0.0; }
    let k = diagonal(curve);
    let depth = padding / across;
    match curve {
        Curve::Convex(_) if depth > k => along * clearance(curve, depth),
        _ => along * k,
    }
}

/// What a corner asks of its side when the other side insets only `depth`.
fn reach_alone(curve: Curve, along: f64, across: f64, depth: f64) -> f64 {
    if !(along > 0.0 && across > 0.0) { return 0.0; }
    match curve {
        Curve::Convex(_) => along * clearance(curve, depth / across),
        Curve::Concave(_) => along,
    }
}

/// The four corners (top left, top right, bottom right, bottom left) of
/// `outline` on a box of extent `along` on one axis and at most `across` on
/// the other: each one's extents.
fn corners(outline: Outline, along: f64, across: f64) -> [[f64; 2]; 4] {
    let half = (along.min(across) * 0.5).max(0.0);
    match outline {
        Outline::Rect => [[0.0; 2]; 4],
        Outline::Rounded(r) | Outline::Superellipse(r, _) => r.map(|r| {
            let r = if r > 0 { to_px(r).min(half) } else { 0.0 };
            [r, r]
        }),
        Outline::Capsule => [[half; 2]; 4],
        Outline::Ellipse => [[(along * 0.5).max(0.0), (across * 0.5).max(0.0)]; 4],
    }
}

/// Each side's two corners along x and the end across each is at.
const X_SIDES: [[(usize, usize); 2]; 2] = [[(0, 0), (3, 1)], [(1, 0), (2, 1)]];
/// Along y.
const Y_SIDES: [[(usize, usize); 2]; 2] = [[(0, 0), (1, 1)], [(3, 0), (2, 1)]];

/// The clearance that marks the other axis's sides as left at their padding.
const LEFT: Len = NEG_INF;

/// The insets along one axis at a box of extent `outer` there and at most
/// `across` on the other, the children's own clearance `clearance` read, in
/// `f64` (craft_layout's `side_insets_clear`).
fn side_insets(outline: Outline, padding: [[Len; 2]; 2], clearance: [[Len; 2]; 2], outer: f64, across: f64, vertical: bool) -> [f64; 2] {
    let curve = curve(outline);
    let corners = corners(outline, outer, across);
    let (this, other) = if vertical { (padding[1], padding[0]) } else { (padding[0], padding[1]) };
    let (own, deep) = if vertical { (clearance[1], clearance[0]) } else { (clearance[0], clearance[1]) };
    let sides = if vertical { Y_SIDES } else { X_SIDES };
    [0, 1].map(|s| sides[s].iter().fold(px(this[s]), |inset, &(c, end)| {
        let depth = px(other[end]) + px(deep[end]);
        let reach = if deep[end] == LEFT { reach_alone(curve, corners[c][0], corners[c][1], depth) } else { corner_reach(curve, corners[c][0], corners[c][1], depth) };
        inset.max(reach - px(own[s]))
    }))
}

/// A middle item's insets across a sequence, with a gap past each end
/// along it (craft_layout's `item_sides_gaps`).
fn item_sides_gaps(outline: Outline, padding: [[Len; 2]; 2], own: [[Len; 2]; 2], gaps: [f64; 2], cross: f64, main: f64, cross_vertical: bool) -> [f64; 2] {
    let full = side_insets(outline, padding, own, cross, main, cross_vertical);
    if !(gaps[0] >= 0.0 && gaps[1] >= 0.0) { return full; }
    let curve = curve(outline);
    let corners = corners(outline, cross, main);
    let (pc, pm) = if cross_vertical { (padding[1], padding[0]) } else { (padding[0], padding[1]) };
    let (cc, cm) = if cross_vertical { (own[1], own[0]) } else { (own[0], own[1]) };
    let sides = if cross_vertical { Y_SIDES } else { X_SIDES };
    [0, 1].map(|s| {
        let mut inset = px(pc[s]);
        for &(c, end) in &sides[s] {
            let [rx, ry] = corners[c];
            if !(rx > 0.0 && ry > 0.0) { continue; }
            let alone = cm[end] == LEFT;
            let whole = if alone { reach_alone(curve, rx, ry, px(pm[end])) } else { corner_reach(curve, rx, ry, px(pm[end]) + px(cm[end])) } - px(cc[s]);
            let depth = if alone { px(pm[end]) + gaps[end] } else {
                px(pm[end]).max(corner_reach(curve, ry, rx, px(pc[s]) + px(cc[s])) - px(cm[end])) + gaps[end] + px(cm[end])
            };
            let reach = if ry.is_finite() { rx * clearance(curve, depth / ry) - px(cc[s]) } else { whole };
            inset = inset.max(reach.min(whole));
        }
        inset.min(full[s])
    })
}

/// `item_sides_gaps` with one gap at both ends; the full insets for a
/// negative gap.
fn item_sides(outline: Outline, padding: [[Len; 2]; 2], clearance: [[Len; 2]; 2], gap: Len, cross: f64, main: f64, cross_vertical: bool) -> [f64; 2] {
    if gap < 0 { return side_insets(outline, padding, clearance, cross, main, cross_vertical); }
    item_sides_gaps(outline, padding, clearance, [to_px(gap); 2], cross, main, cross_vertical)
}

/// The least extent whose region (`region`) holds `content`: by bisection,
/// after doubling from the content with its paddings and radii until one
/// does (craft_layout's `contain_clear`).
fn contain(outline: Outline, padding: [[Len; 2]; 2], clearance: [[Len; 2]; 2], content: Len, across: Len, vertical: bool) -> Len {
    if !finite(content) { return content.max(0); }
    let c = content.max(0);
    let holds = |e: Len| region(outline, padding, clearance, e, across, vertical) >= c;
    if holds(c) { return c; }
    let this = if vertical { padding[1] } else { padding[0] };
    let radius = match outline {
        Outline::Rounded(r) | Outline::Superellipse(r, _) => r.iter().fold(0, |m, &r| if r > m && finite(r) { r } else { m }),
        _ => 0,
    };
    let mut high = add(add(add(add(c, this[0].max(0)), this[1].max(0)), radius), radius).max(PX);
    let mut doublings = 0;
    while !holds(high) {
        if !finite(high) || doublings > 64 { return INF; }
        high = add(high, high);
        doublings += 1;
    }
    let (mut low, mut high) = (c, high);
    while high - low > 1 {
        let mid = low + (high - low) / 2;
        if holds(mid) { high = mid } else { low = mid }
    }
    high
}

/// A contained node's content extent along one axis at a box of extent
/// `outer`: the box less both insets, rounded down, at least zero
/// (craft_layout's `region_clear`).
fn region(outline: Outline, padding: [[Len; 2]; 2], clearance: [[Len; 2]; 2], outer: Len, across: Len, vertical: bool) -> Len {
    if !finite(outer) { return outer.max(0); }
    let [start, end] = side_insets(outline, padding, clearance, to_px(outer), to_px(across), vertical);
    round_down((to_px(outer) - start - end).max(0.0))
}

/// An upper bound on a node's length along `axis` from its declarations
/// alone (craft_layout's `declared_bound`): its fixed size, or its fixed
/// maximum where smaller, or that maximum alone, raised to a fixed minimum,
/// where nothing else can grow it (a `Fill` minimum stops at a fixed
/// maximum); [`INF`] otherwise. What a corner-avoiding node's corners read
/// across, and what its length is capped at.
pub fn declared_bound(frame: &Frame, axis: Axis) -> Len {
    if frame.rule[axis].stretch { return INF; }
    let pixels = |v: Len| finite(v).then_some(v);
    let max = match frame.max[axis] { Some(Bound::Px(v)) => pixels(v), _ => None };
    let size = match frame.size[axis] { Size::Px(v) => pixels(v), _ => None };
    let upper = match (size, max) {
        (Some(size), Some(max)) => size.min(max),
        (Some(bound), None) | (None, Some(bound)) => bound,
        (None, None) => return INF,
    };
    match frame.min[axis] {
        None => upper,
        Some(Bound::Px(min)) if finite(min) => upper.max(min),
        Some(Bound::Fill) if max.is_some() => upper,
        _ => INF,
    }
}

/// A node's length along `axis` where its declarations fix it: its fixed
/// size within fixed bounds (the maximum, then the minimum), not stretched
/// (craft_layout's `exact_extent`).
pub fn exact_extent(frame: &Frame, axis: Axis) -> Option<Len> {
    let Size::Px(size) = frame.size[axis] else { return None };
    if !finite(size) || frame.rule[axis].stretch { return None; }
    let bound = |b: Option<Bound>| match b { None => Some(None), Some(Bound::Px(v)) if finite(v) => Some(Some(v)), _ => None };
    let (min, max) = (bound(frame.min[axis])?, bound(frame.max[axis])?);
    let size = match max { Some(max) => size.min(max), None => size };
    Some(match min { Some(min) => size.max(min), None => size })
}

/// What a contained node's corners read of it: its outline and padding, its
/// children's clearance, its declared bounds, whether its children run down.
#[derive(Clone, Copy)]
struct Corners {
    outline: Outline,
    padding: [[Len; 2]; 2],
    clearance: [[Len; 2]; 2],
    bound: [Len; 2],
    runs_down: bool,
}

impl Corners {
    /// Whether its insets along `vertical` keep its content off its corners
    /// (craft_layout's `carries`): one axis of a capsule may leave them to
    /// the other.
    fn carries(&self, vertical: bool) -> bool {
        if self.outline != Outline::Capsule { return true; }
        if finite(self.bound[!vertical as usize]) { return true; }
        let (this, other) = (self.padding[vertical as usize], self.padding[!vertical as usize]);
        let least = this[0].min(this[1]);
        if !(least > 0 && add(least, least) >= other[0].max(other[1])) { return true; }
        if finite(self.bound[vertical as usize]) { return false; }
        vertical != self.runs_down
    }

    /// Its children's clearance as its insets along `vertical` read it
    /// (craft_layout's `clearances_on`).
    fn clearance_on(&self, vertical: bool) -> [[Len; 2]; 2] {
        let mut clearance = self.clearance;
        if !self.carries(vertical) {
            clearance[vertical as usize] = [INF; 2];
        } else if !self.carries(!vertical) {
            clearance[!vertical as usize] = [LEFT; 2];
        }
        clearance
    }

    fn region(&self, axis: Axis, outer: Len) -> Len {
        region(self.outline, self.padding, self.clearance_on(axis == 1), outer, self.bound[1 - axis], axis == 1)
    }

    fn contain(&self, axis: Axis, content: Len) -> Len {
        contain(self.outline, self.padding, self.clearance_on(axis == 1), content, self.bound[1 - axis], axis == 1)
    }

    /// Its content insets on a `size` box, `[x, y]` each `[start, end]`.
    fn insets(&self, size: [Len; 2]) -> [[Len; 2]; 2] {
        [0, 1].map(|axis| side_insets(self.outline, self.padding, self.clearance_on(axis == 1), to_px(size[axis]), to_px(self.bound[1 - axis]), axis == 1).map(round_up))
    }

    /// Its middle items' extent across, `axis`, at a box of extent `outer`
    /// there, its children `gap` apart (craft_layout's `item_region`).
    fn item_region(&self, axis: Axis, outer: Len, gap: Len) -> Len {
        if !finite(outer) { return outer.max(0); }
        let vertical = axis == 1;
        let [start, end] = item_sides(self.outline, self.padding, self.clearance_on(vertical), gap, to_px(outer), to_px(self.bound[1 - axis]), vertical);
        round_down((to_px(outer) - start - end).max(0.0))
    }

    /// Its middle items' insets across, `axis`, on a box of extent `outer`
    /// there (craft_layout's `middle_insets`).
    fn item_insets(&self, axis: Axis, outer: Len, gap: Len) -> [Len; 2] {
        let vertical = axis == 1;
        item_sides(self.outline, self.padding, self.clearance_on(vertical), gap, to_px(outer), to_px(self.bound[1 - axis]), vertical).map(round_up)
    }
}

// --- Contour spacing (§5) -------------------------------------------------------

/// The radii drawn for `outline` on a `w × h` box; `None` where its sides
/// are not lines and arcs.
fn drawn_radii(outline: Outline, w: f64, h: f64) -> Option<[f64; 4]> {
    let half = (w.min(h) * 0.5).max(0.0);
    match outline {
        Outline::Rect => Some([0.0; 4]),
        Outline::Capsule => Some([half; 4]),
        Outline::Rounded(r) => Some(r.map(|r| if r > 0 { to_px(r).min(half) } else { 0.0 })),
        Outline::Ellipse | Outline::Superellipse(..) => None,
    }
}

/// Where a sequence child of box `rect` (`[x, y]` each `[start, end]`) may
/// start along x (`x`) or y after `previous`'s shape on `previous_rect`,
/// keeping the boxes' gap, and past `earlier` (the furthest end of the
/// boxes before that one) by it too (craft_layout's `contour_start_after`).
fn contour_start(previous: Outline, previous_rect: [[Len; 2]; 2], outline: Outline, rect: [[Len; 2]; 2], x: bool, earlier: Option<Len>) -> Len {
    let start = nestled_start(previous, previous_rect, outline, rect, x);
    let m = if x { 0 } else { 1 };
    let d = sub(rect[m][0], previous_rect[m][1]);
    match earlier {
        Some(end) if finite(end) && finite(d) && d >= 0 => start.max(add(end, d)),
        _ => start,
    }
}

/// The furthest end along the axis of `earlier` and `rect`.
fn furthest_end(earlier: Option<Len>, rect: [[Len; 2]; 2], x: bool) -> Option<Len> {
    let end = rect[if x { 0 } else { 1 }][1];
    Some(match earlier { Some(e) if e >= end => e, _ => end })
}

/// Where a child may start after `previous` alone (craft_layout's
/// `nestled_start`): never after its box position, never before
/// `previous`'s start.
fn nestled_start(previous: Outline, previous_rect: [[Len; 2]; 2], outline: Outline, rect: [[Len; 2]; 2], x: bool) -> Len {
    let (m, c) = if x { (0, 1) } else { (1, 0) };
    let at = |r: [[Len; 2]; 2], axis: usize, edge: usize| to_px(r[axis][edge]);
    let box_start = rect[m][0];
    let (a0, a1, ac0, ac1) = (at(previous_rect, m, 0), at(previous_rect, m, 1), at(previous_rect, c, 0), at(previous_rect, c, 1));
    let (b0, b1, bc0, bc1) = (at(rect, m, 0), at(rect, m, 1), at(rect, c, 0), at(rect, c, 1));
    let d = b0 - a1;
    if !d.is_finite() || ![a0, a1, ac0, ac1, b0, b1, bc0, bc1].iter().all(|v| v.is_finite()) { return box_start; }
    let floor = previous_rect[m][0];
    if a1 + d < a0 - d.min(0.0) { return floor.min(box_start).max(floor); }
    let (Some(ra), Some(rb)) = (drawn_radii(previous, a1 - a0, ac1 - ac0), drawn_radii(outline, b1 - b0, bc1 - bc0)) else { return box_start };
    let (far_start, far_end, near_start, near_end) = if x { (ra[1], ra[2], rb[0], rb[3]) } else { (ra[3], ra[2], rb[0], rb[1]) };
    let (top_a, bot_a) = (ac0 - d, ac1 + d);
    let (r_top, r_bot) = ((far_start + d).max(0.0), (far_end + d).max(0.0));
    let edge = a1 + d;
    let (cy_top, cy_bot) = (top_a + r_top, bot_a - r_bot);
    let right = |y: f64| -> f64 {
        if y < cy_top { let dy = cy_top - y; edge - r_top + libm::sqrt((r_top * r_top - dy * dy).max(0.0)) }
        else if y > cy_bot { let dy = y - cy_bot; edge - r_bot + libm::sqrt((r_bot * r_bot - dy * dy).max(0.0)) }
        else { edge }
    };
    let (cb_top, cb_bot) = (bc0 + near_start, bc1 - near_end);
    let left = |y: f64| -> f64 {
        if y < cb_top { let dy = cb_top - y; near_start - libm::sqrt((near_start * near_start - dy * dy).max(0.0)) }
        else if y > cb_bot { let dy = y - cb_bot; near_end - libm::sqrt((near_end * near_end - dy * dy).max(0.0)) }
        else { 0.0 }
    };
    let (lo, hi) = (top_a.max(bc0), bot_a.min(bc1));
    if !(lo <= hi) { return floor.min(box_start).max(floor); }
    let mut ys = [lo, hi, cy_top, cy_bot, cb_top, cb_bot, 0.0, 0.0, 0.0, 0.0];
    let arcs_a = [(edge - r_top, cy_top, r_top), (edge - r_bot, cy_bot, r_bot)];
    let arcs_b = [(near_start, cb_top, near_start), (near_end, cb_bot, near_end)];
    let mut k = 6;
    for &(_, ya, rra) in &arcs_a {
        for &(_, yb, rrb) in &arcs_b {
            ys[k] = if rra + rrb > 0.0 { ya + (yb - ya) * rra / (rra + rrb) } else { ya };
            k += 1;
        }
    }
    let mut start = f64::NEG_INFINITY;
    for y in ys {
        let y = y.clamp(lo, hi);
        start = start.max(right(y) - left(y));
    }
    let start = round_up(start * if start >= 0.0 { HEADROOM } else { 1.0 / HEADROOM });
    start.min(box_start).max(floor)
}

/// A contour-spaced stack's place in its walk: the previous in-flow child's
/// outline and box, and the furthest end of the boxes before it.
#[derive(Clone, Copy, Default)]
pub(crate) struct Nestle {
    previous: Option<(Outline, [[Len; 2]; 2])>,
    earlier: Option<Len>,
}

impl Tree {
    /// Slot `s`'s shape.
    #[inline]
    fn shape(&self, s: usize) -> &Shape { &self.frame(s).shape }

    /// Whether slot `s` keeps its children off its corners.
    #[inline]
    pub(crate) fn avoids(&self, s: usize) -> bool { self.shape(s).avoids_corners() }

    /// Whether slot `s`'s parent sees it turned or transformed: a slot of
    /// its turned size or footprint, its own box centred there.
    #[inline]
    pub(crate) fn reframed(&self, s: usize) -> bool { self.shape(s).turn != Turn::None }

    /// Whether what slot `s` gives its children, or where it places them,
    /// reads their shapes and declarations, not only their lengths: it keeps
    /// them off its corners, or spaces them by their shapes.
    pub(crate) fn reads_shapes(&self, s: usize) -> bool {
        let shape = self.shape(s);
        shape.avoids_corners() || shape.contour
    }

    /// Whether slot `s`'s children are placed one by one by their shapes or
    /// their places among their siblings: contour spaced, or kept off its
    /// corners item by item.
    pub(crate) fn places_by_shape(&self, s: usize) -> bool {
        let shape = self.shape(s);
        shape.contour || shape.containment == Containment::AvoidCornersPerItem
    }

    /// Slot `s`'s own box where it is reframed: its declared size, as its
    /// declarations fix it.
    fn own_box(&self, s: usize) -> [Len; 2] {
        let frame = self.declared_frame(s);
        [0, 1].map(|axis| exact_extent(frame, axis).unwrap_or(0))
    }

    /// The least padding of slot `s`'s shown children in its flow on each
    /// side, `[x, y]` each `[start, end]` (craft_layout's `clearance_of`):
    /// none for a reframed child; unbounded for a childless one that spans
    /// its parent (a band); none at all for a node of content of its own or
    /// of no such children.
    fn clearance_of(&self, s: usize) -> [[Len; 2]; 2] {
        let none = [[0; 2]; 2];
        if matches!(self.kind[s], Kind::Text) || self.has_content_decl(s) && self.kind[s] == Kind::Leaf { return none; }
        let mut least = [[INF; 2]; 2];
        let mut any = false;
        for c in self.shown(s) {
            let c = c as usize;
            any = true;
            let frame = self.frame(c);
            let spans = |size: Size| matches!(size, Size::Fill | Size::Frac(_));
            let band = !matches!(self.kind[c], Kind::Text) && !(self.kind[c] == Kind::Leaf && self.has_content_decl(c)) && (spans(frame.size[0]) || spans(frame.size[1]));
            let own = if self.reframed(c) { none }
                else if self.first_of(c) == NONE && band { [[INF; 2]; 2] }
                else { frame.padding.map(|p| p.map(|v| v.max(0))) };
            for axis in 0..2 { for side in 0..2 { least[axis][side] = least[axis][side].min(own[axis][side]); } }
        }
        if any { least } else { none }
    }

    /// What slot `s`'s corners read of it (it keeps its children off them).
    fn corners_of(&self, s: usize) -> Corners {
        let declared = self.declared_frame(s);
        let outline = declared.shape.outline;
        // A box's corners ask nothing: its children's clearance is not read.
        let clearance = if outline == Outline::Rect { [[0; 2]; 2] } else { self.clearance_of(s) };
        let runs_down = match self.kind[s] {
            Kind::Stack | Kind::Free => self.stacks.list[self.payload[s] as usize].axis == 1,
            Kind::Leaf | Kind::Text => true,
            Kind::Grid => false,
        };
        Corners { outline, padding: declared.padding, clearance, bound: [declared_bound(declared, 0), declared_bound(declared, 1)], runs_down }
    }

    /// Slot `s`'s content box along `axis` at its length `outer` there: less
    /// its padding (at least nothing), or its outline's insets where it
    /// keeps its children off its corners; a reframed node's from its own
    /// box, whatever its slot.
    pub(crate) fn content_length(&self, s: usize, axis: Axis, outer: Len) -> Len {
        let outer = if self.reframed(s) { self.own_box(s)[axis] } else { outer };
        if self.avoids(s) { return self.corners_of(s).region(axis, outer); }
        let padding = self.frame(s).padding[axis];
        (outer - padding[0] - padding[1]).max(0)
    }

    /// Slot `s`'s length along `axis` that holds `content` (its children's
    /// or its own, with gaps): with its padding, or the least whose region
    /// holds it where it keeps its children off its corners.
    pub(crate) fn outer_length(&self, s: usize, axis: Axis, content: Len) -> Len {
        if self.avoids(s) { return self.corners_of(s).contain(axis, content); }
        let padding = self.frame(s).padding[axis];
        content + padding[0] + padding[1]
    }

    /// Where slot `s` of `size` (its own box) places its children from its
    /// corner, `[x, y]` each `[start, end]`: its padding, or its outline's
    /// insets.
    pub(crate) fn insets(&self, s: usize, size: [Len; 2]) -> [[Len; 2]; 2] {
        if self.avoids(s) { self.corners_of(s).insets(size) } else { self.frame(s).padding }
    }

    /// `length` capped at slot `s`'s declared bound along `axis` where it
    /// keeps its children off its corners (craft_layout's `capped_extent`).
    #[inline]
    pub(crate) fn capped(&self, s: usize, axis: Axis, length: Len) -> Len {
        if !self.avoids(s) || self.reframed(s) { return length; }
        length.min(declared_bound(self.frame(s), axis))
    }

    /// A reframed slot's own box `[origin, size]`, centred in its slot at
    /// `origin` of `size`: each axis's start `(slot − own) / 2` in, half to
    /// even, the rest at the end. Any other slot's as given.
    pub(crate) fn unturned(&self, s: usize, origin: [Len; 2], size: [Len; 2]) -> ([Len; 2], [Len; 2]) {
        if !self.reframed(s) { return (origin, size); }
        let own = self.own_box(s);
        (core::array::from_fn(|axis| origin[axis] + nearest_even(size[axis] - own[axis], 2)), own)
    }

    /// Stack slot `s`'s middle items' room across at its length `own`
    /// there (`axis`, across its axis), and its first and last children in
    /// its flow: where it keeps its children off its corners item by item
    /// and none pulls back along it (a negative margin).
    pub(crate) fn middle_room(&self, s: usize, stack: &Stack, axis: Axis, own: Len) -> Option<(Len, [u32; 2])> {
        let edges = self.middle_edges(s, stack)?;
        let outer = if self.reframed(s) { self.own_box(s)[axis] } else { own };
        Some((self.corners_of(s).item_region(axis, outer, stack.gap), edges))
    }

    /// The room slot `parent` of `size` gives child `c`: its content box
    /// ([`room`](Self::room)), but across a stack that keeps its children off
    /// its corners item by item, an in-flow middle item's band
    /// ([`middle_room`](Self::middle_room)).
    pub(crate) fn room_for(&self, parent: usize, c: u32, size: [Len; 2]) -> [Len; 2] {
        let mut room = self.room(parent, size);
        if let Some(stack) = self.stack(parent) && self.shape(parent).containment == Containment::AvoidCornersPerItem {
            let cross = 1 - stack.axis;
            room[cross] = self.room_along(parent, c, cross, size[cross]);
        }
        room
    }

    /// [`room_for`](Self::room_for) along `axis` alone, `parent` of `length` there.
    pub(crate) fn room_along(&self, parent: usize, c: u32, axis: Axis, length: Len) -> Len {
        if let Some(stack) = self.stack(parent).filter(|stack| stack.axis != axis && self.shape(parent).containment == Containment::AvoidCornersPerItem && !self.item_of(c).free)
            && let Some((band, edges)) = self.middle_room(parent, stack, axis, length) && !edges.contains(&c) {
            return band;
        }
        self.content_length(parent, axis, length)
    }

    /// How far grid slot `s` (`lines` tracks `[columns, rows]`, of length
    /// `outer` along `axis`) extends its item at `cell` (`[column, row]`)
    /// spanning `span` past its cell toward its box's sides along `axis`,
    /// `[start, end]`, where it keeps its children off its corners cell by
    /// cell (unmirrored, no lanes): its whole-box inset less a middle
    /// item's with a gap per track before it across, and after it where
    /// its declarations fix the count across, rounded down; only off its
    /// first track, and its last where its declarations do not size its
    /// tracks along `axis` (no template there); none along an axis whose
    /// tracks its items size (craft_layout's `grid_cell_extensions`).
    pub(crate) fn cell_reach(&self, s: usize, axis: Axis, outer: Len, cell: [usize; 2], span: [usize; 2], lines: [usize; 2]) -> [Len; 2] {
        let frame = self.frame(s);
        let Some(grid) = self.grid(s) else { return [0; 2] };
        let per_cell = !grid.lanes && frame.shape.containment == Containment::AvoidCornersPerItem && !frame.flipped[0] && !frame.flipped[1];
        if !per_cell || !finite(outer) { return [0; 2]; }
        let template = if axis == 0 { grid.template } else { grid.rows };
        // Tracks sized by their items: none.
        if template.is_some_and(|t| t.reads_items()) { return [0; 2]; }
        let across = 1 - axis;
        // The track count across its declarations fix: its columns' count
        // or template's, its row template's.
        let fixed = if across == 0 {
            match (grid.template, grid.fill) { (Some(t), _) => Some(t.len()), (None, None) => Some(grid.columns.max(1) as usize), (None, Some(_)) => None }
        } else { grid.rows.map(|t| t.len()) };
        let gap = grid.gap[across];
        let gap = if finite(gap) && gap > 0 { to_px(gap) } else { 0.0 };
        let before = cell[across] as f64 * gap;
        let after = fixed.map_or(0.0, |count| count.saturating_sub(cell[across] + span[across]) as f64 * gap);
        let bound = to_px(declared_bound(frame, across));
        let none = [[0; 2]; 2];
        let vertical = axis == 1;
        let outline = frame.shape.outline;
        let full = side_insets(outline, frame.padding, none, to_px(outer), bound, vertical);
        let relieved = item_sides_gaps(outline, frame.padding, none, [before, after], to_px(outer), bound, vertical);
        let reach = |side: usize| round_down((full[side] - relieved[side]).max(0.0));
        let last = template.is_none() && cell[axis] + span[axis] >= lines[axis];
        [if cell[axis] == 0 { reach(0) } else { 0 }, if last { reach(1) } else { 0 }]
    }

    /// Stack slot `s`'s first and last children in its flow, where its
    /// middle ones take their own insets across.
    fn middle_edges(&self, s: usize, stack: &Stack) -> Option<[u32; 2]> {
        if self.shape(s).containment != Containment::AvoidCornersPerItem || stack.wrap.is_some() { return None; }
        let (mut first, mut last) = (NONE, NONE);
        for c in self.shown(s) {
            if self.item_of(c).margin[stack.axis].iter().any(|&m| m < 0) { return None; }
            if first == NONE { first = c; }
            last = c;
        }
        Some([first, last])
    }

    /// Where stack slot `s` of `size` (its own box) at `corner` places its
    /// middle items: their content corner and box, and its first and last
    /// children in its flow (which take its whole insets).
    pub(crate) fn middle_frame(&self, s: usize, stack: &Stack, corner: [Len; 2], size: [Len; 2], origin: [Len; 2], inner: [Len; 2]) -> Option<([Len; 2], [Len; 2], [u32; 2])> {
        let edges = self.middle_edges(s, stack)?;
        let cross = 1 - stack.axis;
        let [start, end] = self.corners_of(s).item_insets(cross, size[cross], stack.gap);
        let (mut origin, mut inner) = (origin, inner);
        origin[cross] = corner[cross] + start;
        inner[cross] = size[cross] - start - end;
        Some((origin, inner, edges))
    }

    /// Whether stack slot `s` places its children by their shapes: contour
    /// spaced, along neither axis mirrored.
    pub(crate) fn nestles(&self, s: usize) -> bool {
        let frame = self.frame(s);
        frame.shape.contour && self.stack(s).is_some_and(|stack| stack.wrap.is_none()) && !frame.flipped[0] && !frame.flipped[1]
    }

    /// Child `c` of a contour-spaced stack along `x` or y, at `origin` of
    /// `size` (its slot) in box spacing: moved back toward the child before
    /// as far as their shapes keep the gap. How far back (none or less).
    pub(crate) fn nestle(&self, c: u32, origin: &mut [Len; 2], size: [Len; 2], x: bool, at: &mut Nestle) -> Len {
        let along = if x { 0 } else { 1 };
        let outline = self.shape(c as usize).outline;
        let mut rect = [[origin[0], origin[0] + size[0]], [origin[1], origin[1] + size[1]]];
        let mut back = 0;
        if let Some((before, before_rect)) = at.previous {
            let start = contour_start(before, before_rect, outline, rect, x, at.earlier);
            back = sub(start, rect[along][0]);
            rect[along] = [add(rect[along][0], back), add(rect[along][1], back)];
            origin[along] = rect[along][0];
            at.earlier = furthest_end(at.earlier, before_rect, x);
        }
        at.previous = Some((outline, rect));
        back
    }

    /// What contour spacing saves stack slot `s` along `axis` where it fits
    /// its children (craft_layout's `contour_saving`): its shown children
    /// placed as its walk places them from nothing, against box spacing,
    /// less 2⁻¹⁰ px a child. Nothing but along a contour-spaced stack that
    /// does not wrap, is not mirrored nor kept off its corners item by
    /// item, nor where a child's size is not its declarations' alone, is
    /// reframed, or sits other than at the start across.
    pub(crate) fn contour_saving(&self, s: usize, axis: Axis) -> Len {
        let frame = self.frame(s);
        let Some(stack) = self.stack(s) else { return 0 };
        if !frame.shape.contour || stack.wrap.is_some() || stack.axis != axis || frame.flipped[0] || frame.flipped[1]
            || frame.shape.containment == Containment::AvoidCornersPerItem || !finite(stack.gap) {
            return 0;
        }
        let gap = stack.gap;
        let x = axis == 0;
        let (along, across) = (axis, 1 - axis);
        let mut cursor: Len = 0;
        let mut previous: Option<(Outline, [[Len; 2]; 2])> = None;
        let mut earlier: Option<Len> = None;
        let (mut boxed, mut end, mut count) = (0.0f64, f64::NEG_INFINITY, 0u32);
        for c in self.shown(s) {
            let child = self.declared_frame(c as usize);
            let item = self.item_of(c);
            if child.shape.turn != Turn::None || item.align[across] != Align::Start { return 0; }
            let (Some(size), Some(thickness)) = (exact_extent(child, along), exact_extent(child, across)) else { return 0 };
            let [m0, m1] = item.margin[along];
            let c0 = item.margin[across][0];
            let start = add(cursor, m0);
            let mut rect = [[0; 2]; 2];
            rect[along] = [start, add(start, size)];
            rect[across] = [c0, add(c0, thickness)];
            cursor = add(add(add(start, size), m1), gap);
            if let Some((before, before_rect)) = previous {
                let moved = contour_start(before, before_rect, child.shape.outline, rect, x, earlier);
                let back = sub(moved, rect[along][0]);
                cursor = add(cursor, back);
                rect[along] = [add(rect[along][0], back), add(rect[along][1], back)];
                earlier = furthest_end(earlier, before_rect, x);
            }
            previous = Some((child.shape.outline, rect));
            boxed += to_px(size) + to_px(m0) + to_px(m1);
            end = end.max(to_px(rect[along][1]) + to_px(m1));
            count += 1;
        }
        if count < 2 { return 0; }
        boxed += to_px(gap) * (count - 1) as f64;
        let saving = boxed - end - count as f64 / 1024.0;
        if saving > 0.0 { round_down(saving) } else { 0 }
    }

    /// Slot `s`'s minimum along `axis` from a ratio ([`Bound::Aspect`]):
    /// its length `across` (along the other axis) times it.
    pub(crate) fn aspect_min(&self, s: usize, axis: Axis, across: impl FnOnce() -> Len) -> Option<Len> {
        match self.frame(s).min[axis] { Some(Bound::Aspect(ratio)) => Some(crate::aspect(axis, across(), ratio)), _ => None }
    }
}

impl Frame {
    /// The frame its parent sees: where it is turned or transformed (and
    /// its declarations fix its size), a fixed size of its slot
    /// ([`slot_of`]) and no bounds; else as declared.
    pub fn seen(&self) -> Frame {
        if self.shape.turn == Turn::None { return *self; }
        let (Some(w), Some(h)) = (exact_extent(self, 0), exact_extent(self, 1)) else { return Frame { shape: Shape { turn: Turn::None, ..self.shape }, ..*self } };
        let slot = slot_of(self.shape.outline, self.shape.turn, [w, h]);
        Frame { size: slot.map(Size::Px), min: [None; 2], max: [None; 2], rule: Default::default(), ..*self }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A quarter turn's footprint is exactly the other side; a rotated
    /// box's holds its corners.
    #[test]
    fn footprints() {
        let quarter = Linear { a: 0, b: PX, c: -PX, d: 0 };
        assert_eq!(footprint(Outline::Rect, quarter, [100 * PX, 30 * PX], false), 30 * PX);
        assert_eq!(footprint(Outline::Rect, quarter, [100 * PX, 30 * PX], true), 100 * PX);
        let (s, c) = (libm::sin(0.5), libm::cos(0.5));
        let turn = Linear { a: (c * 65536.0) as Len, b: (s * 65536.0) as Len, c: -(s * 65536.0) as Len, d: (c * 65536.0) as Len };
        assert!(footprint(Outline::Ellipse, turn, [100 * PX, 20 * PX], false) < footprint(Outline::Rect, turn, [100 * PX, 20 * PX], false));
    }

    /// A box's insets are its padding; a rounded one's corners ask more
    /// than none, and the least box that holds content has it in its region.
    #[test]
    fn regions() {
        let padding = [[2 * PX; 2]; 2];
        let none = [[0; 2]; 2];
        assert_eq!(region(Outline::Rect, padding, none, 50 * PX, INF, false), 46 * PX);
        let round = Outline::Rounded([12 * PX; 4]);
        let inner = region(round, padding, none, 50 * PX, 50 * PX, false);
        assert!(inner < 46 * PX);
        let outer = contain(round, padding, none, inner, 50 * PX, false);
        assert!(outer <= 50 * PX && region(round, padding, none, outer, 50 * PX, false) >= inner);
        assert!(region(round, padding, none, outer - 1, 50 * PX, false) < inner);
    }
}
