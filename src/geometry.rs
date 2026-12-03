//! Geometry that takes part in layout (`GEOMETRY.md`): a node's outline
//! and its layout transform, and the two functions every reader shares.
//!
//! - `footprint`: the extent a node's outline occupies along one of its
//!   parent's axes once its linear layout transform maps it, rounded outward
//!   to `f32`, so the stored box contains the transformed shape (§2.4).
//! - `max_area`: the largest-area local box whose transformed bounds fit a
//!   budget (WPF's `FindMaximalAreaLocalSpaceRect`, §2.3).
//!
//! Both are pure functions of their inputs and are computed by layout only:
//! the parent's sizing, its placement and the published rectangles read the
//! same values. The ideal-arithmetic facts behind them (the footprint holds
//! every point of the transformed shape; the chosen box's bounds fit the
//! budget) are proved in `proofs/geometry.rs`. The exact `f32` rounding is
//! checked by `tests/geometry.rs`, and `fit_budget` checks the fit at run
//! time, so its result fits by construction.
#![allow(unexpected_cfgs)]
use crate::units::{Lu, Num};

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;
use crate::declarations::LayoutParams;

/// A linear map, as WPF's `Matrix` without its offset: a local point
/// `(x, y)` lands at `(a·x + c·y, b·x + d·y)` in the parent's frame
/// (`M11 = a`, `M12 = b`, `M21 = c`, `M22 = d`). Rotation by θ clockwise is
/// `a = d = cos θ`, `b = sin θ`, `c = −sin θ`.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verifier::allow(autoderive_clone_without_spec))]
pub struct Linear {
    /// How far a local x step moves along the parent's x (`M11`).
    pub a: Lu,
    /// How far a local x step moves along the parent's y (`M12`).
    pub b: Lu,
    /// How far a local y step moves along the parent's x (`M21`).
    pub c: Lu,
    /// How far a local y step moves along the parent's y (`M22`).
    pub d: Lu,
}

impl Linear {
    /// The identity.
    pub const IDENTITY: Linear = Linear { a: Lu::ONE, b: Lu::ZERO, c: Lu::ZERO, d: Lu::ONE };

    /// Rotation by `degrees`, clockwise (CSS `rotate` on a y-down screen).
    /// Multiples of 90° are exact.
    #[cfg(not(verus_keep_ghost))]
    pub fn rotation(degrees: Lu) -> Linear {
        let (sin, cos) = sin_cos_degrees(degrees);
        Linear { a: cos, b: sin, c: -sin, d: cos }
    }

    /// Scale by `x` and `y`.
    pub const fn scale(x: Lu, y: Lu) -> Linear {
        Linear { a: x, b: Lu::ZERO, c: Lu::ZERO, d: y }
    }

    /// Skew by angles from the y axis (`x_degrees`) and the x axis
    /// (`y_degrees`), as CSS `skew`.
    #[cfg(not(verus_keep_ghost))]
    pub fn skew(x_degrees: Lu, y_degrees: Lu) -> Linear {
        let tan = |degrees: Lu| Lu::from_px(libm::tan(degrees.to_px().to_radians()));
        Linear { a: Lu::ONE, b: tan(y_degrees), c: tan(x_degrees), d: Lu::ONE }
    }

    /// `inner`, then this.
    #[cfg(not(verus_keep_ghost))]
    pub fn then(self, inner: Linear) -> Linear {
        Linear {
            a: self.a * inner.a + self.c * inner.b,
            b: self.b * inner.a + self.d * inner.b,
            c: self.a * inner.c + self.c * inner.d,
            d: self.b * inner.c + self.d * inner.d,
        }
    }
}

/// `sin` and `cos` of `degrees`, exact at multiples of 90°.
#[cfg(not(verus_keep_ghost))]
pub fn sin_cos_degrees(degrees: Lu) -> (Lu, Lu) {
    let quarter = Lu::px(90).units();
    if degrees.units() % quarter == 0 {
        match (degrees.units() / quarter).rem_euclid(4) {
            0 => (Lu::ZERO, Lu::ONE),
            1 => (Lu::ONE, Lu::ZERO),
            2 => (Lu::ZERO, -Lu::ONE),
            _ => (-Lu::ONE, Lu::ZERO),
        }
    } else {
        let radians = degrees.to_px().to_radians();
        (Lu::from_px(libm::sin(radians)), Lu::from_px(libm::cos(radians)))
    }
}

/// How a transformed node's local box follows its parent's budget (§2.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verifier::allow(autoderive_clone_without_spec))]
pub enum Fit {
    /// The largest-area local box whose transformed bounds fit the budget
    /// (WPF): what its `Fill` and fractions read.
    MaxArea,
    /// The largest box of its aspect ratio (`aspect_of`: its `AspectRatio`
    /// declaration, `width / height`) whose transformed bounds fit the
    /// budget: fixed-aspect content scales uniformly with the space it has.
    Scale,
    /// Its text's width: the widest whose footprint, with the text's
    /// height at that width, fits the budget (`reflow_width`), among the
    /// widths where its lines break differently. For a turned label that
    /// wraps. Its height reads the maximal-area box, as `MaxArea`.
    Reflow,
}

/// A node's aspect ratio, `width / height`, as `Fit::Scale` reads it: its
/// `AspectRatio` declaration on either axis, or square.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
#[cfg_attr(verus_keep_ghost, verus_spec(returns aspect_of(params), no_unwind))]
pub(crate) fn aspect_of(params: &crate::declarations::LayoutParams) -> Lu {
    match (params.size.x, params.size.y) {
        (_, crate::declarations::Size::AspectRatio(ratio)) => ratio,
        (crate::declarations::Size::AspectRatio(ratio), _) => ratio,
        _ => Lu::ONE,
    }
}

/// A layout transform (WPF's `LayoutTransform`): a linear map applied
/// before layout. The node is laid out in its own frame and occupies its
/// footprint in its parent's.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verifier::allow(autoderive_clone_without_spec))]
pub struct LayoutTransform {
    /// The map from the node's frame to its parent's.
    pub linear: Linear,
    /// How its local box follows its parent's budget.
    pub fit: Fit,
}

/// What a node's children are kept inside (`GEOMETRY.md` §4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verifier::allow(autoderive_clone_without_spec))]
pub enum Containment {
    /// Its padding box.
    #[default]
    Box,
    /// Its outline: at each corner, each side's inset is its padding, or
    /// the curve's clearance at the other side's padding when that is past
    /// the corner's diagonal, or the diagonal (`k·ρ`, `k = 1 − 1/√2` round),
    /// which puts the content box's corners on or past the curves
    /// (`insets`). The radius `ρ` is read from the box's extent on the axis
    /// and its declared bound on the other (`declared_bound`), at most half
    /// of either. A content-sized node is the smallest whose content region
    /// holds its content (`contain`).
    AvoidCorners,
    /// As `AvoidCorners`, item by item in a sequence (`GEOMETRY.md` §4):
    /// its first and last items take the full insets, and the others only
    /// what the outline's edge reaches across the band between the first
    /// gap and the last (`item_insets`), since each starts at least a gap
    /// after the first item and ends a gap before the last. Its own content
    /// size holds its first and last items, as `AvoidCorners`.
    AvoidCornersPerItem,
    /// Its text's lines follow its outline (`GEOMETRY.md` §6): each line
    /// takes the interval its shape allows over the line's band
    /// (`band_span`). Its own size is its padding box's, as `Box`.
    FollowShape,
    /// As `FollowShape`, with its text block centred down the shape: it
    /// starts on the row that keeps every line on the shape's rows with the
    /// most even room above and below (the top when none does).
    FollowShapeCenter,
}

impl Containment {
    /// Whether it keeps its children off its corners (`AvoidCorners`,
    /// item by item or not): its content region is its outline's.
    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
    #[cfg_attr(verus_keep_ghost, verus_spec(returns self.avoids_corners(), no_unwind))]
    pub fn avoids_corners(self) -> bool {
        matches!(self, Containment::AvoidCorners | Containment::AvoidCornersPerItem)
    }
}

/// Where a grid item sits, for its cell's extension (`cell_extension`,
/// `GEOMETRY.md` §4): its first track and span along the axis it is sized
/// on, that axis's track count when it is exact, and its first track and
/// span across.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verifier::allow(autoderive_clone_without_spec))]
pub struct GridCell {
    pub along: u32,
    pub span: u16,
    pub count: Option<Num>,
    pub across: u32,
    pub span_across: u16,
}

/// A node's shape as layout reads it (§3): what a layout transform's
/// footprint holds.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verifier::allow(autoderive_clone_without_spec))]
pub enum Outline {
    /// Its box.
    #[default]
    Rect,
    /// Its box with rounded corners: radii in logical pixels, top left, top
    /// right, bottom right, bottom left, each at most half the box's shorter
    /// side, as craft_ui draws and hit-tests them (`paint::corner_radii`,
    /// the canvas's `roundRect` with its radii clamped).
    Rounded([Lu; 4]),
    /// Its box with semicircular ends: radius half its shorter side.
    Capsule,
    /// Its box with superellipse corners (CSS `corner-shape:
    /// superellipse(K)`, exponent `n = 2^K`): in each corner's `r × r`
    /// square, `|x/r|ⁿ + |y/r|ⁿ ≤ 1` from the corner's centre. Radii as
    /// `Rounded`; `n ≥ 1` convex (1 a bevel, 2 round, 4 a squircle, large
    /// square). Below 1 concave (CSS `K < 0`): the convex curve of exponent
    /// `1/n` mirrored about the box's corner (½ a scoop), 0 a notch;
    /// footprints hold its hull, whose corners are bevels.
    Superellipse([Lu; 4], Lu),
    /// The ellipse inscribed in its box.
    Ellipse,
}

#[cfg(verus_keep_ghost)]
verus! {

/// The fields of a node's parameters its shape reads: its region,
/// containment, item region, declared bound and cell extensions, and as a
/// contour-spaced sequence what it saves. The shape model's values take
/// these alone, so two nodes that agree on them agree on every shape value
/// (edit seeding's field-level read model, `LAYOUT.md`).
pub struct ShapeFields {
    pub outline: Outline,
    pub padding: crate::declarations::Xy<[Lu; 2]>,
    pub size: crate::declarations::Xy<crate::declarations::Size>,
    pub size_rule: crate::declarations::Xy<crate::declarations::SizeRule>,
    pub min_size: crate::declarations::Xy<Option<crate::declarations::Size>>,
    pub max_size: crate::declarations::Xy<Option<crate::declarations::Size>>,
    pub children_layout: crate::declarations::ChildrenLayout,
    pub containment: Containment,
    pub children_origin_flipped: crate::declarations::Xy<bool>,
    pub grid_rows: Option<crate::declarations::GridTracks>,
    pub contour_spacing: bool,
    pub children_clearance: crate::declarations::Xy<[Lu; 2]>,
}

pub open spec fn shape_fields(p: LayoutParams) -> ShapeFields {
    ShapeFields {
        outline: p.outline,
        padding: p.padding,
        size: p.size,
        size_rule: p.size_rule,
        min_size: p.min_size,
        max_size: p.max_size,
        children_layout: p.children_layout,
        containment: p.containment,
        children_origin_flipped: p.children_origin_flipped,
        grid_rows: p.grid_rows,
        contour_spacing: p.contour_spacing,
        children_clearance: p.children_clearance,
    }
}

/// The fields of a child's parameters its parent's contour saving reads.
pub struct ChildShape {
    pub outline: Outline,
    pub turned: bool,
    pub transformed: bool,
    pub position: crate::declarations::Xy<crate::Pos>,
    pub size: crate::declarations::Xy<crate::declarations::Size>,
    pub size_rule: crate::declarations::Xy<crate::declarations::SizeRule>,
    pub min_size: crate::declarations::Xy<Option<crate::declarations::Size>>,
    pub max_size: crate::declarations::Xy<Option<crate::declarations::Size>>,
    pub margin: crate::declarations::Xy<[crate::declarations::Margin; 2]>,
}

pub open spec fn child_shape(p: LayoutParams) -> ChildShape {
    ChildShape {
        outline: p.outline,
        turned: p.turned,
        transformed: p.transform is Some,
        position: p.position,
        size: p.size,
        size_rule: p.size_rule,
        min_size: p.min_size,
        max_size: p.max_size,
        margin: p.margin,
    }
}

/// A sequence's in-flow children as its contour saving reads them.
pub open spec fn child_shapes(children: Seq<Option<LayoutParams>>) -> Seq<Option<ChildShape>> {
    children.map_values(|c: Option<LayoutParams>| match c { Some(p) => Some(child_shape(p)), None => None })
}

/// The footprint and maximal-area values, as a float model computes them
/// (`footprint` and `max_area` below): functions of their arguments, as
/// `FrameWords`'s arithmetic is.
pub trait ShapeModel {
    spec fn footprint_value(outline: Outline, linear: Linear, size: [Num; 2], vertical: bool) -> Num;
    spec fn max_area_value(linear: Linear, budget: [Num; 2]) -> [Num; 2];
    spec fn aspect_area_value(linear: Linear, ratio: Lu, budget: [Num; 2]) -> [Num; 2];
    /// A contained node's content extent along `vertical` at a box of
    /// extent `outer` there (`region`, with its declared bound across).
    spec fn region_value(params: ShapeFields, outer: Num, vertical: bool) -> Num;
    /// The least extent along `vertical` whose region holds `content` (`contain`).
    spec fn contain_value(params: ShapeFields, content: Num, vertical: bool) -> Num;
    /// A per-item sequence's middle items' extent across it at a box of
    /// extent `outer` there (`item_region`).
    spec fn item_region_value(params: ShapeFields, outer: Num, vertical: bool) -> Num;
    /// What contour spacing saves a content-sized sequence along `axis`,
    /// from its parameters and its children's in order, `None` for those
    /// out of flow (`contour_saving`).
    spec fn contour_saving_value(params: ShapeFields, axis: crate::declarations::Axis, children: Seq<Option<ChildShape>>) -> Num;
    /// An upper bound on a node's Final along `axis` from its declarations
    /// (`declared_bound`): what its insets read across, and what the
    /// finisher caps a corner-avoiding node's Final at.
    spec fn declared_bound_value(params: ShapeFields, axis: crate::declarations::Axis) -> Num;
    /// How far a per-cell grid's item extends past its cell along
    /// `vertical`'s axis at a box of extent `outer` there, both sides
    /// together (`cell_extension`).
    spec fn cell_extension_value(params: ShapeFields, outer: Num, vertical: bool, cell: GridCell) -> Num;
}

}

#[cfg(not(verus_keep_ghost))]
pub trait ShapeModel {}
#[cfg(not(verus_keep_ghost))]
impl<T> ShapeModel for T {}

/// The footprint and maximal-area operations, beside `FrameFloat`'s.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) trait ShapeFloat: ShapeModel {
    #[cfg_attr(verus_keep_ghost, verus_spec(extent =>
        ensures extent == Self::footprint_value(outline, linear, size, vertical),
        no_unwind
    ))]
    fn footprint(outline: Outline, linear: Linear, size: [Num; 2], vertical: bool) -> Num;

    #[cfg_attr(verus_keep_ghost, verus_spec(size =>
        ensures size == Self::max_area_value(linear, budget),
        no_unwind
    ))]
    fn max_area(linear: Linear, budget: [Num; 2]) -> [Num; 2];

    #[cfg_attr(verus_keep_ghost, verus_spec(size =>
        ensures size == Self::aspect_area_value(linear, ratio, budget),
        no_unwind
    ))]
    fn aspect_area(linear: Linear, ratio: Lu, budget: [Num; 2]) -> [Num; 2];

    #[cfg_attr(verus_keep_ghost, verus_spec(extent =>
        ensures extent == Self::region_value(shape_fields(*params), outer, vertical),
        no_unwind
    ))]
    fn region(params: &LayoutParams, outer: Num, vertical: bool) -> Num;

    #[cfg_attr(verus_keep_ghost, verus_spec(extent =>
        ensures extent == Self::contain_value(shape_fields(*params), content, vertical),
        no_unwind
    ))]
    fn contain(params: &LayoutParams, content: Num, vertical: bool) -> Num;

    #[cfg_attr(verus_keep_ghost, verus_spec(extent =>
        ensures extent == Self::item_region_value(shape_fields(*params), outer, vertical),
        no_unwind
    ))]
    fn item_region(params: &LayoutParams, outer: Num, vertical: bool) -> Num;

    #[cfg_attr(verus_keep_ghost, verus_spec(bound =>
        ensures bound == Self::declared_bound_value(shape_fields(*params), axis),
        no_unwind
    ))]
    fn declared_bound(params: &LayoutParams, axis: crate::declarations::Axis) -> Num;

    #[cfg_attr(verus_keep_ghost, verus_spec(extent =>
        ensures extent == Self::cell_extension_value(shape_fields(*params), outer, vertical, cell),
        no_unwind
    ))]
    fn cell_extension(params: &LayoutParams, outer: Num, vertical: bool, cell: GridCell) -> Num;
}

#[cfg(not(verus_keep_ghost))]
impl ShapeFloat for crate::fill_compaction::RustFloat {
    #[inline]
    fn region(params: &LayoutParams, outer: Num, vertical: bool) -> Num { node_region(params, outer, vertical) }

    #[inline]
    fn contain(params: &LayoutParams, content: Num, vertical: bool) -> Num { node_contain(params, content, vertical) }

    #[inline]
    fn item_region(params: &LayoutParams, outer: Num, vertical: bool) -> Num { node_item_region(params, outer, vertical) }

    #[inline]
    fn declared_bound(params: &LayoutParams, axis: crate::declarations::Axis) -> Num { declared_bound(params, axis) }

    #[inline]
    fn cell_extension(params: &LayoutParams, outer: Num, vertical: bool, cell: GridCell) -> Num {
        let [start, end] = cell_extensions(params, outer, vertical, cell);
        start + end
    }

    #[inline]
    fn footprint(outline: Outline, linear: Linear, size: [Num; 2], vertical: bool) -> Num {
        footprint(outline, linear, size, vertical)
    }

    #[inline]
    fn aspect_area(linear: Linear, ratio: Lu, budget: [Num; 2]) -> [Num; 2] {
        aspect_area(linear, ratio, budget)
    }

    #[inline]
    fn max_area(linear: Linear, budget: [Num; 2]) -> [Num; 2] {
        max_area(linear, budget)
    }
}

#[cfg(not(verus_keep_ghost))]
impl ShapeFloat for crate::placement_geometry::RustFloat {
    #[inline]
    fn region(params: &LayoutParams, outer: Num, vertical: bool) -> Num { node_region(params, outer, vertical) }

    #[inline]
    fn contain(params: &LayoutParams, content: Num, vertical: bool) -> Num { node_contain(params, content, vertical) }

    #[inline]
    fn item_region(params: &LayoutParams, outer: Num, vertical: bool) -> Num { node_item_region(params, outer, vertical) }

    #[inline]
    fn declared_bound(params: &LayoutParams, axis: crate::declarations::Axis) -> Num { declared_bound(params, axis) }

    #[inline]
    fn cell_extension(params: &LayoutParams, outer: Num, vertical: bool, cell: GridCell) -> Num {
        let [start, end] = cell_extensions(params, outer, vertical, cell);
        start + end
    }

    #[inline]
    fn footprint(outline: Outline, linear: Linear, size: [Num; 2], vertical: bool) -> Num {
        footprint(outline, linear, size, vertical)
    }

    #[inline]
    fn aspect_area(linear: Linear, ratio: Lu, budget: [Num; 2]) -> [Num; 2] {
        aspect_area(linear, ratio, budget)
    }

    #[inline]
    fn max_area(linear: Linear, budget: [Num; 2]) -> [Num; 2] {
        max_area(linear, budget)
    }
}

#[cfg(verus_keep_ghost)]
verus! {

/// `size`'s footprint fits `budget` on both axes.
pub(crate) open spec fn fits<F: crate::prepare_frame::FrameFloat>(outline: Outline, linear: Linear, size: [Num; 2], budget: [Num; 2]) -> bool {
    &&& F::at_most(F::footprint_value(outline, linear, size, false), budget[0])
    &&& F::at_most(F::footprint_value(outline, linear, size, true), budget[1])
}

/// The box `fit` chooses for `budget`, before its footprint is checked.
pub(crate) open spec fn candidate<F: crate::prepare_frame::FrameFloat>(transform: LayoutTransform, ratio: Lu, budget: [Num; 2]) -> [Num; 2] {
    match transform.fit {
        Fit::Scale => F::aspect_area_value(transform.linear, ratio, budget),
        _ => F::max_area_value(transform.linear, budget),
    }
}

/// What `fit_budget` gives: the fit's candidate when its footprint fits,
/// otherwise the empty box.
pub(crate) open spec fn fitted<F: crate::prepare_frame::FrameFloat>(outline: Outline, transform: LayoutTransform, ratio: Lu, budget: [Num; 2]) -> [Num; 2] {
    let candidate = candidate::<F>(transform, ratio, budget);
    if fits::<F>(outline, transform.linear, candidate, budget) { candidate } else { [Num::ZERO, Num::ZERO] }
}

}

/// The local box a transformed node may fill within `budget` (its parent's
/// content box): its fit's box, kept only when its footprint fits. The
/// run-time check makes the fit hold whatever the rounding.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(size =>
    ensures size == fitted::<F>(outline, transform, ratio, budget),
        size == [Num::ZERO, Num::ZERO] || fits::<F>(outline, transform.linear, size, budget),
    no_unwind
))]
pub(crate) fn fit_budget<F: crate::prepare_frame::FrameFloat>(outline: Outline, transform: LayoutTransform, ratio: Lu, budget: [Num; 2]) -> [Num; 2] {
    let linear = transform.linear;
    let candidate = match transform.fit {
        Fit::Scale => F::aspect_area(linear, ratio, budget),
        _ => F::max_area(linear, budget),
    };
    let x = F::footprint(outline, linear, candidate, false);
    let y = F::footprint(outline, linear, candidate, true);
    if F::less_or_equal(x, budget[0]) && F::less_or_equal(y, budget[1]) { candidate } else { [Num::ZERO, Num::ZERO] }
}

// --- Native arithmetic -----------------------------------------------------

// The curves below are evaluated in `f64` pixels: a length's pixels are
// exact there below 2^37 px. Results go back to lengths rounded outward
// (`round_up`) where they must hold a shape and inward (`round_down`)
// where they must fit inside one.

/// The least length at or above `value` pixels; NaN gives zero.
#[cfg(not(verus_keep_ghost))]
#[inline]
fn round_up(value: f64) -> Lu {
    // Scaling by a power of two is exact, so `ceil` rounds once.
    to_units(libm::ceil(value * Lu::PER_PX as f64))
}

/// The greatest length at or below `value` pixels; NaN gives zero.
#[cfg(not(verus_keep_ghost))]
#[inline]
fn round_down(value: f64) -> Lu {
    to_units(libm::floor(value * Lu::PER_PX as f64))
}

/// A whole number of units as a length: the infinities past the range.
#[cfg(not(verus_keep_ghost))]
#[inline]
fn to_units(units: f64) -> Lu {
    if units.is_nan() { Lu::ZERO }
    else if units >= Lu::MAX.units() as f64 { Lu::INFINITY }
    else if units <= -(Lu::MAX.units() as f64) { Lu::NEG_INFINITY }
    else { Lu::from_units(units as i64) }
}

/// A length's pixels, at least zero.
#[cfg(not(verus_keep_ghost))]
#[inline]
fn px(length: Lu) -> f64 { length.to_px().max(0.0) }

/// Relative headroom for the `f64` evaluation's rounding. Every term below
/// is non-negative, so each of the at most eight operations (sums,
/// products, one square root) is off by at most half an ulp, 2⁻⁵³, of a
/// non-negative partial result: the total relative error is under 2⁻⁵⁰.
#[cfg(not(verus_keep_ghost))]
const HEADROOM: f64 = 1.0 + 1.0 / (1u64 << 48) as f64;

/// The corner radius layout uses for `radii` on a `width × height` box:
/// the smallest, each clamped to half the shorter side as drawn. A smaller
/// radius is a larger shape, so the footprint still holds every corner.
#[cfg(not(verus_keep_ghost))]
fn least_radius(radii: [Lu; 4], width: f64, height: f64) -> f64 {
    let half = (width.min(height) * 0.5).max(0.0);
    radii.map(|r| if r.is_finite() && r > Lu::ZERO { r.to_px().min(half) } else { 0.0 }).into_iter().fold(f64::INFINITY, f64::min)
}

/// The extent `outline` on a `size` box occupies along the parent's x axis
/// (`vertical` false) or y axis once `linear` maps it: the support function
/// in the directions `±(a, c)` or `±(b, d)`, summed. Rounded up.
///
/// - `Rect`: `|p|·w + |q|·h`.
/// - Rounded by `r`: `|p|·(w − 2r) + |q|·(h − 2r) + 2r·‖(p, q)‖`.
/// - `Ellipse`: `‖(p·w, q·h)‖`.
///
/// A negative size is taken as zero; an infinite one stays infinite.
#[cfg(not(verus_keep_ghost))]
pub fn footprint(outline: Outline, linear: Linear, size: [Lu; 2], vertical: bool) -> Lu {
    let (p, q) = if vertical { (linear.b, linear.d) } else { (linear.a, linear.c) };
    let size = size.map(|s| s.max(Lu::ZERO));
    if !(size[0].is_finite() && size[1].is_finite() && p.is_finite() && q.is_finite()) {
        let along = |k: Lu, s: Lu| if k == Lu::ZERO || s == Lu::ZERO { Lu::ZERO } else { Lu::INFINITY };
        return along(p, size[0]).add(along(q, size[1]));
    }
    // A box's footprint is exact in units, rounded up once: a quarter
    // turn's footprint is exactly the other side.
    if let Outline::Rect = outline {
        let per = i128::from(Lu::PER_PX);
        let sum = i128::from(p.units()).abs() * i128::from(size[0].units()) + i128::from(q.units()).abs() * i128::from(size[1].units());
        let units = (sum + per - 1) / per;
        return if units >= i128::from(Lu::MAX.units()) { Lu::INFINITY } else { Lu::from_units(units as i64) };
    }
    let (p, q) = (p.to_px().abs(), q.to_px().abs());
    let [w, h] = size.map(Lu::to_px);
    let extent = match outline {
        Outline::Rect => unreachable!(),
        Outline::Rounded(radii) => {
            let r = least_radius(radii, w, h);
            rounded_extent(p, q, w, h, r)
        }
        Outline::Capsule => rounded_extent(p, q, w, h, w.min(h) * 0.5),
        Outline::Ellipse => libm::sqrt((p * w) * (p * w) + (q * h) * (q * h)),
        Outline::Superellipse(radii, n) => {
            // A corner is the `r`-scaled unit ball of the `n`-norm, whose
            // support is the dual norm (`n* = n / (n − 1)`). A smaller
            // radius is a larger shape, so the least holds every corner.
            let r = least_radius(radii, w, h);
            let (sw, sh) = ((w - 2.0 * r).max(0.0), (h - 2.0 * r).max(0.0));
            p * sw + q * sh + 2.0 * r * dual_norm(p, q, exponent(n))
        }
    };
    round_up(extent * HEADROOM)
}

/// A superellipse's exponent as layout reads it: at least 1 (convex).
#[cfg(not(verus_keep_ghost))]
fn exponent(n: Lu) -> f64 {
    n.to_px().clamp(1.0, 1.0e4)
}

/// The norm dual to the `n`-norm of `(p, q)` (both non-negative): the
/// support of the `n`-norm unit ball in that direction.
#[cfg(not(verus_keep_ghost))]
fn dual_norm(p: f64, q: f64, n: f64) -> f64 {
    if n <= 1.0 + 1e-9 { return p.max(q); }
    let dual = n / (n - 1.0);
    let top = p.max(q);
    if top == 0.0 { return 0.0; }
    // Scaled by the larger term, so neither power overflows.
    top * libm::pow(libm::pow(p / top, dual) + libm::pow(q / top, dual), 1.0 / dual)
}

#[cfg(not(verus_keep_ghost))]
fn rounded_extent(p: f64, q: f64, w: f64, h: f64, r: f64) -> f64 {
    // `w − 2r` and `h − 2r` are exact: differences of whole units.
    let (sw, sh) = ((w - 2.0 * r).max(0.0), (h - 2.0 * r).max(0.0));
    p * sw + q * sh + 2.0 * r * libm::sqrt(p * p + q * q)
}

/// The largest-area local box `(w, h)` whose transformed bounds,
/// `(|a|w + |c|h, |b|w + |d|h)`, fit `budget` (WPF's
/// `FindMaximalAreaLocalSpaceRect`).
///
/// The two constraints are lines; `w·h` along a line is a concave
/// parabola, so the maximum over the feasible polygon is the midpoint of a
/// constraint line, or a vertex: the lines' intersection, or the corner of
/// a box when each constraint bounds one coordinate. Each candidate inside
/// both constraints is kept, and the largest area wins. A coordinate that
/// no constraint bounds, or an infinite budget, gives an infinite size
/// there. An unbounded budget on one axis is the other's, as WPF assumes
/// a square.
#[cfg(not(verus_keep_ghost))]
pub fn max_area(linear: Linear, budget: [Lu; 2]) -> [Lu; 2] {
    let [mut bw, mut bh] = budget.map(px);
    match (bw.is_finite(), bh.is_finite()) {
        (false, false) => return [Lu::INFINITY; 2],
        (false, true) => bw = bh,
        (true, false) => bh = bw,
        _ => {}
    }
    if bw == 0.0 || bh == 0.0 {
        return [Lu::ZERO; 2];
    }
    let [a, b, c, d] = [linear.a, linear.b, linear.c, linear.d].map(|v| v.to_px());
    if a * d == b * c {
        // Singular: nothing of positive area maps into a box.
        return [Lu::ZERO; 2];
    }
    // The bounds of a box read the coefficients' magnitudes.
    let [a, b, c, d] = [a, b, c, d].map(f64::abs);
    let fits = |w: f64, h: f64| w >= 0.0 && h >= 0.0 && a * w + c * h <= bw * (1.0 + 1e-12) && b * w + d * h <= bh * (1.0 + 1e-12);
    let mut best: Option<(f64, f64)> = None;
    let mut offer = |w: f64, h: f64| {
        if w.is_finite() && h.is_finite() && fits(w, h) && best.is_none_or(|(bw, bh)| w * h > bw * bh) {
            best = Some((w, h));
        }
    };
    // Midpoints of each constraint line.
    if a > 0.0 && c > 0.0 { offer(bw / (2.0 * a), bw / (2.0 * c)); }
    if b > 0.0 && d > 0.0 { offer(bh / (2.0 * b), bh / (2.0 * d)); }
    // The lines' intersection.
    let det = a * d - c * b;
    if det != 0.0 {
        offer((bw * d - c * bh) / det, (a * bh - b * bw) / det);
    }
    // Vertices where a line meets an axis-parallel bound of the other.
    let w_limit = [(a, bw), (b, bh)].into_iter().filter(|&(k, _)| k > 0.0).map(|(k, s)| s / k).fold(f64::INFINITY, f64::min);
    let h_limit = [(c, bw), (d, bh)].into_iter().filter(|&(k, _)| k > 0.0).map(|(k, s)| s / k).fold(f64::INFINITY, f64::min);
    offer(w_limit, h_limit);
    if w_limit.is_finite() {
        // On each line, at the largest w: the most h left there.
        let h_at = [(c, bw - a * w_limit), (d, bh - b * w_limit)].into_iter().filter(|&(k, _)| k > 0.0).map(|(k, s)| s / k).fold(f64::INFINITY, f64::min);
        offer(w_limit, h_at.max(0.0));
    }
    if h_limit.is_finite() {
        let w_at = [(a, bw - c * h_limit), (b, bh - d * h_limit)].into_iter().filter(|&(k, _)| k > 0.0).map(|(k, s)| s / k).fold(f64::INFINITY, f64::min);
        offer(w_at.max(0.0), h_limit);
    }
    match best {
        // Rounded down, so the box stays inside the budget.
        Some((w, h)) => [round_down(w), round_down(h)],
        None => [Lu::ZERO; 2],
    }
}

/// `Fit::Reflow`'s width for text under `linear` in `budget`: the widest
/// local width `w` whose footprint with the text's height there,
/// `(|a|w + |c|h(w), |b|w + |d|h(w))`, fits. `height` is the text's height
/// at a wrap width, which greedy breaking makes non-increasing in the width
/// and constant between the widths where its lines change. On each such
/// step, with height `h`, the footprint fits exactly up to
/// `bound(h) = min((W − |c|h)/|a|, (H − |d|h)/|b|)`, which grows as the
/// steps widen, so the widest width that fits is on the widest step whose
/// narrowest width is within its bound: steps are taken from the widest
/// (one line, at `max_width`) down, each step's narrowest width found by
/// bisection over the lengths. Below `min_width` (the longest word)
/// nothing narrower is tried: it is returned when nothing fits.
#[cfg(not(verus_keep_ghost))]
pub fn reflow_width(linear: Linear, budget: [Lu; 2], min_width: Lu, max_width: Lu, mut height: impl FnMut(Lu) -> Lu) -> Lu {
    let [a, b, c, d] = [linear.a, linear.b, linear.c, linear.d].map(|v| v.to_px().abs());
    let [bw, bh] = budget.map(Lu::to_px);
    let min_width = if min_width.is_finite() { min_width.max(Lu::ZERO) } else { Lu::ZERO };
    let max_width = if max_width.is_finite() { max_width.max(min_width) } else { min_width };
    let limit = |k: f64, free: f64, h: f64, along: f64| if k > 0.0 { (free - along * h) / k } else if along * h <= free { f64::INFINITY } else { f64::NEG_INFINITY };
    let bound = |h: f64| limit(a, bw, h, c).min(limit(b, bh, h, d));
    let fits = |w: Lu, h: Lu| w.to_px() <= bound(h.to_px());
    // The narrowest width in `[lo, hi]` whose height is at most `h`, given
    // that `hi`'s is: bisection over the units.
    let narrowest = |lo: Lu, hi: Lu, h: Lu, height: &mut dyn FnMut(Lu) -> Lu| -> Lu {
        if height(lo) <= h { return lo; }
        let (mut lo, mut hi) = (lo.units(), hi.units());
        while hi - lo > 1 {
            let mid = lo + (hi - lo) / 2;
            if height(Lu::from_units(mid)) <= h { hi = mid } else { lo = mid }
        }
        Lu::from_units(hi)
    };
    // A hair past the text's width: one line there whatever the host's
    // rounding of that width (bisection finds the step's narrowest width).
    let mut w = max_width + Lu::from_units(max_width.units() / 10_000) + Lu::ONE;
    let mut upper = Lu::INFINITY;
    for _ in 0..100_000 {
        let h = height(w);
        let low = narrowest(min_width, w, h, &mut height);
        if fits(low, h) {
            let widest = bound(h.to_px()).min(if upper.is_finite() { (upper - Lu::from_units(1)).to_px() } else { f64::INFINITY });
            let widest = if widest.is_finite() { round_down(widest) } else { max_width.max(w) };
            return widest.max(low);
        }
        if low <= min_width {
            return min_width;
        }
        upper = low;
        w = low - Lu::from_units(1);
    }
    min_width
}

/// The largest box of aspect `ratio` (`width / height`) whose transformed
/// bounds fit `budget`: on the line `h = w / ratio` the bounds are
/// `w·(|a| + |c|/ratio)` across and `w·(|b| + |d|/ratio)` down, so
/// `w = min(W / (|a| + |c|/ratio), H / (|b| + |d|/ratio))`. A
/// non-positive or non-finite ratio, or a singular map, gives the empty
/// box; an unbounded budget is the other's, as `max_area` takes it.
#[cfg(not(verus_keep_ghost))]
pub fn aspect_area(linear: Linear, ratio: Lu, budget: [Lu; 2]) -> [Lu; 2] {
    let ratio = ratio.to_px();
    if !(ratio.is_finite() && ratio > 0.0) { return [Lu::ZERO; 2]; }
    let [mut bw, mut bh] = budget.map(px);
    match (bw.is_finite(), bh.is_finite()) {
        (false, false) => return [Lu::INFINITY; 2],
        (false, true) => bw = bh,
        (true, false) => bh = bw,
        _ => {}
    }
    let [a, b, c, d] = [linear.a, linear.b, linear.c, linear.d].map(|v| v.to_px());
    if a * d == b * c { return [Lu::ZERO; 2]; }
    let [a, b, c, d] = [a, b, c, d].map(f64::abs);
    let across = a + c / ratio;
    let down = b + d / ratio;
    let w = [(across, bw), (down, bh)].into_iter().filter(|&(k, _)| k > 0.0).map(|(k, s)| s / k).fold(f64::INFINITY, f64::min);
    if !w.is_finite() { return [Lu::ZERO; 2]; }
    [round_down(w), round_down(w / ratio)]
}

/// `k = 1 − 1/√2`, rounded up: an inset of `k·ρ` from a corner of radius
/// `ρ` puts the content corner on (or just inside) the arc.
/// Relative headroom for the corner curves' `f64` evaluation (a few `pow`
/// and square-root steps, each within an ulp): their values are rounded up
/// by it, and by an absolute hair for the cancellation near a curve's end.
#[cfg(not(verus_keep_ghost))]
const SAFE: f64 = 1.0 + 1.0 / (1u64 << 40) as f64;

/// A corner's curve (§4): convex, `|u|ⁿ + |v|ⁿ ≤ 1` about the corner's
/// centre with `n ≥ 1` (2 round, 4 a squircle, 1 a bevel), or concave, the
/// convex curve of exponent `m` mirrored about the box's corner (CSS
/// `corner-shape` below zero: a scoop at `m = 2`, a notch as `m → ∞`).
#[cfg(not(verus_keep_ghost))]
#[derive(Clone, Copy)]
enum Curve {
    Convex(f64),
    Concave(f64),
}

/// The curve of `outline`'s corners: a superellipse's exponent `n`, convex
/// from 1 up and concave below (`m = 1/n`, a notch from `n ≤ 10⁻⁴`); round
/// otherwise.
#[cfg(not(verus_keep_ghost))]
fn curve(outline: Outline) -> Curve {
    match outline {
        Outline::Superellipse(_, n) if n >= Lu::ONE => Curve::Convex(n.to_px().min(1.0e4)),
        Outline::Superellipse(_, n) if n.to_px() > 1.0e-4 => Curve::Concave(1.0 / n.to_px()),
        Outline::Superellipse(..) => Curve::Concave(f64::INFINITY),
        _ => Curve::Convex(2.0),
    }
}

/// Where a corner's curve meets its diagonal, as a fraction of its extent
/// from the box's corner: `1 − 2^(−1/n)` convex (`1 − 1/√2` round),
/// `2^(−1/m)` concave (1 for a notch, whose diagonal point is its square's
/// corner). An inset of this fraction on both axes puts the content corner
/// on the curve. Rounded up.
#[cfg(not(verus_keep_ghost))]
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
/// other axis, both in the corner's units: 1 at the corner, nonincreasing,
/// 0 from `x = 1`. Symmetric: the depth at which the curve is `y` in is
/// `clearance(y)`. Rounded up.
#[cfg(not(verus_keep_ghost))]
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
/// `along`, with `padding` across: the curve's clearance at that padding's
/// depth when it is past the diagonal, and the diagonal otherwise (§4). The
/// other side then takes its padding, or the diagonal: either way the
/// content corner is on or past the curve. Concave corners take the
/// diagonal, since their clearance can grow faster than their box. Grows
/// with the corner's extents: a larger corner reaches further at a given
/// depth, and the depth past the diagonal only shrinks as a fraction of it.
#[cfg(not(verus_keep_ghost))]
fn corner_reach(curve: Curve, along: f64, across: f64, padding: f64) -> f64 {
    if !(along > 0.0 && across > 0.0) { return 0.0; }
    let k = diagonal(curve);
    let depth = padding / across;
    match curve {
        Curve::Convex(_) if depth > k => along * clearance(curve, depth),
        _ => along * k,
    }
}

/// The four corners `outline` has on a box of extent `along` on one axis
/// and at most `across` on the other: each corner's extents `[along,
/// across]`. Corners: 0 top left, 1 top right, 2 bottom right, 3 bottom
/// left. A rounded corner is at most half the shorter side, as drawn
/// (`paint::corner_radii`), and a capsule's is half the shorter side; an
/// ellipse's corners are its quarters. With `across` an upper bound, each
/// is an upper bound on the corner drawn.
#[cfg(not(verus_keep_ghost))]
fn corners(outline: Outline, along: f64, across: f64) -> [[f64; 2]; 4] {
    let half = (along.min(across) * 0.5).max(0.0);
    match outline {
        Outline::Rect => [[0.0; 2]; 4],
        Outline::Rounded(r) | Outline::Superellipse(r, _) => r.map(|r| {
            let r = if r > Lu::ZERO { r.to_px().min(half) } else { 0.0 };
            [r, r]
        }),
        Outline::Capsule => [[half; 2]; 4],
        Outline::Ellipse => [[(along * 0.5).max(0.0), (across * 0.5).max(0.0)]; 4],
    }
}

/// Each side's two corners along x and the end across that each is at:
/// left (top left, bottom left), right (top right, bottom right).
#[cfg(not(verus_keep_ghost))]
const X_SIDES: [[(usize, usize); 2]; 2] = [[(0, 0), (3, 1)], [(1, 0), (2, 1)]];
/// Along y: top (top left, top right), bottom (bottom left, bottom right).
#[cfg(not(verus_keep_ghost))]
const Y_SIDES: [[(usize, usize); 2]; 2] = [[(0, 0), (1, 1)], [(3, 0), (2, 1)]];

#[cfg(not(verus_keep_ghost))]
#[inline]
fn pad(p: Lu) -> f64 { px(p) }

/// An upper bound across, infinite when unknown.
#[cfg(not(verus_keep_ghost))]
#[inline]
fn bound(across: Lu) -> f64 { across.to_px() }

/// The insets along one axis at a box of extent `outer` there and at most
/// `across` on the other: each side's padding, or what its corners ask
/// (`corner_reach`), in `f64`.
#[cfg(not(verus_keep_ghost))]
fn side_insets(outline: Outline, padding: [[Lu; 2]; 2], outer: f64, across: f64, vertical: bool) -> [f64; 2] {
    side_insets_clear(outline, padding, NO_CLEARANCE, outer, across, vertical)
}

/// No clearance of the children's own: their boxes keep off the curve.
#[cfg(not(verus_keep_ghost))]
const NO_CLEARANCE: [[Lu; 2]; 2] = [[Lu::ZERO; 2]; 2];

/// A child's own clearance on a side (`LayoutParams::children_clearance`):
/// at least zero, infinite for a picture.
#[cfg(not(verus_keep_ghost))]
#[inline]
fn clear(c: Lu) -> f64 { px(c) }

/// `side_insets` with the children's own clearance `clear` (`[x, y]`, each
/// `[start, end]`): their content sits that much further in than their
/// boxes, so a corner asks of a side what it asks of content as deep as the
/// other side's padding and clearance, less this side's clearance, and never
/// less than this side's padding. Every child's content corner is then on
/// or past the curve as `corner_reach` says, as each child's padding is at
/// least the clearance; with no clearance, `side_insets`.
#[cfg(not(verus_keep_ghost))]
fn side_insets_clear(outline: Outline, padding: [[Lu; 2]; 2], clearance: [[Lu; 2]; 2], outer: f64, across: f64, vertical: bool) -> [f64; 2] {
    let curve = curve(outline);
    let corners = corners(outline, outer, across);
    let (this, other) = if vertical { (padding[1], padding[0]) } else { (padding[0], padding[1]) };
    let (own, deep) = if vertical { (clearance[1], clearance[0]) } else { (clearance[0], clearance[1]) };
    let sides = if vertical { Y_SIDES } else { X_SIDES };
    [0, 1].map(|s| sides[s].iter().fold(pad(this[s]), |inset, &(c, end)| {
        let depth = pad(other[end]) + clear(deep[end]);
        let reach = if deep[end] == LEFT { reach_alone(curve, corners[c][0], corners[c][1], depth) } else { corner_reach(curve, corners[c][0], corners[c][1], depth) };
        inset.max(reach - clear(own[s]))
    }))
}

/// The clearance that marks the other axis's sides as left at their
/// padding (`carries`): this axis alone keeps the content corner off the
/// curve.
#[cfg(not(verus_keep_ghost))]
const LEFT: Lu = Lu::NEG_INFINITY;

/// What a corner asks of its side when the other side insets only `depth`
/// (`carries`): the curve's clearance at that depth, not the diagonal
/// `corner_reach` takes when both sides share it. Concave corners take
/// their whole extent.
#[cfg(not(verus_keep_ghost))]
fn reach_alone(curve: Curve, along: f64, across: f64, depth: f64) -> f64 {
    if !(along > 0.0 && across > 0.0) { return 0.0; }
    match curve {
        Curve::Convex(_) => along * clearance(curve, depth / across),
        Curve::Concave(_) => along,
    }
}

/// The start and end insets of a contained node's content region along one
/// axis (`Containment::AvoidCorners`, `GEOMETRY.md` §4), rounded up: each
/// side's padding, or what its corners ask. `padding` is `[x, y]`, each
/// `[start, end]`; `outer` the box's extent along the axis and `across` an
/// upper bound on its other extent (infinite when unknown), which bounds the
/// corners' radii. Every corner's content point is on or past its curve:
/// on the diagonal, or, where the padding across is deeper than that, at
/// the curve's clearance there.
#[cfg(not(verus_keep_ghost))]
pub fn insets(outline: Outline, padding: [[Lu; 2]; 2], outer: Lu, across: Lu, vertical: bool) -> [Lu; 2] {
    side_insets(outline, padding, outer.to_px(), bound(across), vertical).map(round_up)
}

/// `insets` with the children's own clearance (`side_insets_clear`).
#[cfg(not(verus_keep_ghost))]
pub fn insets_clear(outline: Outline, padding: [[Lu; 2]; 2], clearance: [[Lu; 2]; 2], outer: Lu, across: Lu, vertical: bool) -> [Lu; 2] {
    side_insets_clear(outline, padding, clearance, outer.to_px(), bound(across), vertical).map(round_up)
}

/// The extent of a contained node's content region along one axis at a box
/// of extent `outer` (`insets`): the box less both insets, rounded down, at
/// least zero.
#[cfg(not(verus_keep_ghost))]
pub fn region(outline: Outline, padding: [[Lu; 2]; 2], outer: Lu, across: Lu, vertical: bool) -> Lu {
    region_clear(outline, padding, NO_CLEARANCE, outer, across, vertical)
}

/// `region` with the children's own clearance (`side_insets_clear`).
#[cfg(not(verus_keep_ghost))]
pub fn region_clear(outline: Outline, padding: [[Lu; 2]; 2], clearance: [[Lu; 2]; 2], outer: Lu, across: Lu, vertical: bool) -> Lu {
    if !outer.is_finite() { return outer.max(Lu::ZERO); }
    let [start, end] = side_insets_clear(outline, padding, clearance, outer.to_px(), bound(across), vertical);
    round_down((outer.to_px() - start - end).max(0.0))
}

/// The least extent whose content region (`region`) holds `content`. The
/// region grows with the extent: each side's inset grows at most half as
/// fast (a corner's extent at most half the box's, and its reach at most
/// its extent's rate), so the least length that holds it is found by
/// bisection, after doubling from the content with its paddings and radii
/// until one does.
#[cfg(not(verus_keep_ghost))]
pub fn contain(outline: Outline, padding: [[Lu; 2]; 2], content: Lu, across: Lu, vertical: bool) -> Lu {
    contain_clear(outline, padding, NO_CLEARANCE, content, across, vertical)
}

/// `contain` with the children's own clearance (`side_insets_clear`): its
/// region grows with the extent as `region`'s does, each side's inset the
/// larger of its padding and a corner's reach less a constant.
#[cfg(not(verus_keep_ghost))]
pub fn contain_clear(outline: Outline, padding: [[Lu; 2]; 2], clearance: [[Lu; 2]; 2], content: Lu, across: Lu, vertical: bool) -> Lu {
    if !content.is_finite() { return content.max(Lu::ZERO); }
    let c = content.max(Lu::ZERO);
    let holds = |e: Lu| region_clear(outline, padding, clearance, e, across, vertical) >= c;
    if holds(c) { return c; }
    let this = if vertical { padding[1] } else { padding[0] };
    let radius = match outline {
        Outline::Rounded(r) | Outline::Superellipse(r, _) => r.iter().fold(Lu::ZERO, |m, &r| if r > m && r.is_finite() { r } else { m }),
        _ => Lu::ZERO,
    };
    let mut high = (c + this[0].max(Lu::ZERO) + this[1].max(Lu::ZERO) + radius + radius).max(Lu::ONE);
    let mut doublings = 0;
    while !holds(high) {
        if !high.is_finite() || doublings > 64 { return Lu::INFINITY; }
        high = high + high;
        doublings += 1;
    }
    // Bisection over the units: the least that holds `c`.
    let (mut low, mut high) = (c.units(), high.units());
    while high - low > 1 {
        let mid = low + (high - low) / 2;
        if holds(Lu::from_units(mid)) { high = mid } else { low = mid }
    }
    Lu::from_units(high)
}

/// The cross-axis insets of a sequence's middle items under
/// `Containment::AvoidCornersPerItem` (`GEOMETRY.md` §4), rounded up. A
/// middle item starts at least `gap` past its sequence's first item, which
/// starts at the main-axis inset, and ends `gap` before its last; so at each
/// corner it needs only the curve's clearance a gap past the depth that
/// corner asks of the main axis (`corner_reach` across), and its padding.
/// Read from the cross extent `cross` and an upper bound `main` on the main
/// one (infinite when unknown), as `insets` reads its axes: every corner's
/// need grows with its radius, so a bound in place of the box is safe.
/// The cross axis is `y` when `cross_vertical`. With a negative gap, the
/// full insets. Never more than the full insets.
#[cfg(not(verus_keep_ghost))]
pub fn item_insets(outline: Outline, padding: [[Lu; 2]; 2], gap: Lu, cross: Lu, main: Lu, cross_vertical: bool) -> [Lu; 2] {
    item_sides(outline, padding, NO_CLEARANCE, gap, cross.to_px(), bound(main), cross_vertical).map(round_up)
}

/// A middle item's extent across its sequence (`item_insets`): the box less
/// both item insets, rounded down, at least zero.
#[cfg(not(verus_keep_ghost))]
pub fn item_region(outline: Outline, padding: [[Lu; 2]; 2], gap: Lu, cross: Lu, main: Lu, cross_vertical: bool) -> Lu {
    item_region_clear(outline, padding, NO_CLEARANCE, gap, cross, main, cross_vertical)
}

/// `item_region` with the children's own clearance (`side_insets_clear`).
#[cfg(not(verus_keep_ghost))]
fn item_region_clear(outline: Outline, padding: [[Lu; 2]; 2], clearance: [[Lu; 2]; 2], gap: Lu, cross: Lu, main: Lu, cross_vertical: bool) -> Lu {
    if !cross.is_finite() { return cross.max(Lu::ZERO); }
    let [start, end] = item_sides(outline, padding, clearance, gap, cross.to_px(), bound(main), cross_vertical);
    round_down((cross.to_px() - start - end).max(0.0))
}

#[cfg(not(verus_keep_ghost))]
fn item_sides(outline: Outline, padding: [[Lu; 2]; 2], clearance: [[Lu; 2]; 2], gap: Lu, cross: f64, main: f64, cross_vertical: bool) -> [f64; 2] {
    if gap < Lu::ZERO { return side_insets_clear(outline, padding, clearance, cross, main, cross_vertical); }
    item_sides_gaps(outline, padding, clearance, [gap.to_px(); 2], cross, main, cross_vertical)
}

/// `item_sides` with its own gap past each end along the main axis:
/// `gaps[0]` for the corners at the main axis's start, `gaps[1]` at its end.
#[cfg(not(verus_keep_ghost))]
fn item_sides_gaps(outline: Outline, padding: [[Lu; 2]; 2], own: [[Lu; 2]; 2], gaps: [f64; 2], cross: f64, main: f64, cross_vertical: bool) -> [f64; 2] {
    let full = side_insets_clear(outline, padding, own, cross, main, cross_vertical);
    if !(gaps[0] >= 0.0 && gaps[1] >= 0.0) { return full; }
    let curve = curve(outline);
    let corners = corners(outline, cross, main);
    let (pc, pm) = if cross_vertical { (padding[1], padding[0]) } else { (padding[0], padding[1]) };
    let (cc, cm) = if cross_vertical { (own[1], own[0]) } else { (own[0], own[1]) };
    let sides = if cross_vertical { Y_SIDES } else { X_SIDES };
    [0, 1].map(|s| {
        let mut inset = pad(pc[s]);
        for &(c, end) in &sides[s] {
            // Its extent across (`rx`) and along the sequence (`ry`).
            let [rx, ry] = corners[c];
            if !(rx > 0.0 && ry > 0.0) { continue; }
            let alone = cm[end] == LEFT;
            let whole = if alone { reach_alone(curve, rx, ry, pad(pm[end])) } else { corner_reach(curve, rx, ry, pad(pm[end]) + clear(cm[end])) } - clear(cc[s]);
            // The end item there starts at least this deep; a middle item,
            // a gap more, and its content its own clearance more again.
            let depth = if alone { pad(pm[end]) + gaps[end] } else {
                pad(pm[end]).max(corner_reach(curve, ry, rx, pad(pc[s]) + clear(cc[s])) - clear(cm[end])) + gaps[end] + clear(cm[end])
            };
            let reach = if ry.is_finite() { rx * clearance(curve, depth / ry) - clear(cc[s]) } else { whole };
            inset = inset.max(reach.min(whole));
        }
        inset.min(full[s])
    })
}

/// The least track count along `axis` a grid's declarations give: its
/// `Count` or template on its main axis, its row template across (implicit
/// tracks only add); `None` where its layout decides it.
#[cfg(not(verus_keep_ghost))]
fn static_tracks(params: &LayoutParams, axis: crate::Axis) -> Option<u32> {
    let crate::ChildrenLayout::Grid { main_axis, columns, .. } = params.children_layout else { return None };
    if main_axis == axis { columns.fixed_count() } else { params.grid_rows.map(|rows| rows.len() as u32) }
}

/// How far a per-cell grid's item extends past its cell along `vertical`'s
/// axis, `[start, end]` (`GEOMETRY.md` §4). The grid's tracks lie in its
/// whole-box insets, as `AvoidCorners` lays them; an item whose cell is on
/// a side's first track (or last, where the axis's track count is exact)
/// may reach toward that side as far as its corners allow at the item's
/// least depth across: the inset across, plus the gaps before its cell
/// (from the start across) or after it (from the end, where its
/// declarations fix the count). That is a middle item's inset with a gap
/// per corner (`item_insets`); the extension is the whole-box inset less
/// it, rounded down.
#[cfg(not(verus_keep_ghost))]
pub(crate) fn cell_extensions(params: &LayoutParams, outer: Lu, vertical: bool, cell: GridCell) -> [Lu; 2] {
    let crate::ChildrenLayout::Grid { spacing_x, spacing_y, .. } = params.children_layout else { return [Lu::ZERO; 2] };
    if !params.per_cell_grid() || !outer.is_finite() { return [Lu::ZERO; 2]; }
    let axis = if vertical { crate::Axis::Y } else { crate::Axis::X };
    let gap = if vertical { spacing_x } else { spacing_y };
    let gap = if gap.is_finite() && gap > Num::ZERO { gap.to_px() } else { 0.0 };
    let (across, span_across) = (cell.across as u64, cell.span_across.max(1) as u64);
    let before = across as f64 * gap;
    let after = match static_tracks(params, axis.other()) {
        Some(count) if count as u64 >= across + span_across => (count as u64 - across - span_across) as f64 * gap,
        _ => 0.0,
    };
    let bound = bound(declared_bound(params, axis.other()));
    let pads = paddings(params);
    let full = side_insets(params.outline, pads, outer.to_px(), bound, vertical);
    let relieved = item_sides_gaps(params.outline, pads, NO_CLEARANCE, [before, after], outer.to_px(), bound, vertical);
    let first = cell.along == 0;
    let last = matches!(cell.count, Some(count) if count.is_finite() && Num::count_wide((cell.along as u64 + cell.span.max(1) as u64) as u128) >= count);
    let reach = |s: usize| round_down((full[s] - relieved[s]).max(0.0));
    [if first { reach(0) } else { Lu::ZERO }, if last { reach(1) } else { Lu::ZERO }]
}

/// A per-cell grid's items' extensions on a `size` box (`cell_extensions`),
/// `[x, y]` each `[start, end]`, for its item in cell `cell` (track indices)
/// spanning `span`, with `lines` tracks on each axis: as its sizing reads
/// them, each axis by the way its tracks are sized (none where its items
/// size them or a parent's tracks do).
#[cfg(not(verus_keep_ghost))]
pub(crate) fn grid_cell_extensions(params: &LayoutParams, size: [Num; 2], cell: [Num; 2], span: [u16; 2], lines: [Num; 2]) -> [[Num; 2]; 2] {
    let crate::ChildrenLayout::Grid { main_axis, columns, .. } = params.children_layout else { return [[Num::ZERO; 2]; 2] };
    if !params.per_cell_grid() { return [[Num::ZERO; 2]; 2]; }
    let index = |v: Num| if v.is_finite() && v >= Num::ZERO { v.whole() as u32 } else { 0 };
    [0usize, 1].map(|a| {
        let vertical = a == 1;
        let main = matches!(main_axis, crate::Axis::Y) == vertical;
        // As `sizing_finish::parent_extent`'s grid branches.
        let count = if crate::grid_content::sized_axis_of::<crate::placement_geometry::RustFloat>(params, vertical) {
            return [Num::ZERO; 2];
        } else if main && matches!(columns, crate::MainAxisCellSize::Tracks(_)) {
            None
        } else if main && matches!(columns, crate::MainAxisCellSize::Subgrid) {
            return [Num::ZERO; 2];
        } else if !main && params.grid_rows.is_some() {
            None
        } else {
            Some(lines[a])
        };
        cell_extensions(params, size[a], vertical, GridCell { along: index(cell[a]), span: span[a], count, across: index(cell[1 - a]), span_across: span[1 - a] })
    })
}

/// An upper bound on a node's Final along `axis` from its declarations
/// alone (§4): its `Pixels` size, or its `Pixels` maximum if smaller, or
/// that maximum alone whatever its size, each raised to its `Pixels`
/// minimum if larger, when nothing else can grow it (no other minimum, no
/// stretched base: its Final is its size clamped by its bounds); infinite
/// otherwise. A `Fill` minimum (a stretched item's) stops at that maximum:
/// a corner-avoiding node's Final is capped at this bound
/// (`sizing_finish::capped_extent`), as CSS clamps a stretched item by its
/// `max-height`. So a pill sized by its label with `max_h` bounds its ends'
/// radii as one with a fixed height does, stretched in its row or not.
#[cfg(not(verus_keep_ghost))]
pub fn declared_bound(params: &LayoutParams, axis: crate::Axis) -> Lu {
    use crate::declarations::{Size, SizeBase};
    if !matches!(params.size_rule.component(axis).base, SizeBase::Regular) { return Lu::INFINITY; }
    let pixels = |size: Option<Size>| match size { Some(Size::Pixels(v)) if v.is_finite() => Some(v), _ => None };
    let upper = match (pixels(Some(*params.size.component(axis))), pixels(*params.max_size.component(axis))) {
        (Some(size), Some(max)) => size.min(max),
        (Some(bound), None) | (None, Some(bound)) => bound,
        (None, None) => return Lu::INFINITY,
    };
    match *params.min_size.component(axis) {
        None => upper,
        Some(Size::Pixels(min)) if min.is_finite() => upper.max(min),
        Some(Size::Fill) if pixels(*params.max_size.component(axis)).is_some() => upper,
        _ => Lu::INFINITY,
    }
}

#[cfg(not(verus_keep_ghost))]
#[inline]
fn paddings(params: &LayoutParams) -> [[Lu; 2]; 2] { [params.padding.x, params.padding.y] }

/// Its children's own clearance, `[x, y]` (`LayoutParams::children_clearance`).
#[cfg(not(verus_keep_ghost))]
#[inline]
fn clearances(params: &LayoutParams) -> [[Lu; 2]; 2] { [params.children_clearance.x, params.children_clearance.y] }

/// Its children's clearance as its insets along `vertical` read it: with
/// that axis's own sides infinite where the other axis alone keeps its
/// content off the corners (`carries`), so its insets there are its
/// padding; and the other axis's sides `LEFT` where this one keeps it off
/// alone, so its corners ask their full curve at the other's padding.
#[cfg(not(verus_keep_ghost))]
#[inline]
fn clearances_on(params: &LayoutParams, vertical: bool) -> [[Lu; 2]; 2] {
    let mut clearance = clearances(params);
    if !carries(params, vertical) {
        clearance[vertical as usize] = [Lu::INFINITY; 2];
    } else if !carries(params, !vertical) {
        clearance[!vertical as usize] = [LEFT; 2];
    }
    clearance
}

/// Whether a node's insets along `vertical` keep its content off its
/// corners. A content corner is clear of a convex curve when either of its
/// two insets reaches the curve at the other's depth (`corner_reach`), so
/// one axis may carry it: the other then needs only its padding, at which
/// depth the carrying axis reads it. A capsule's radius is half its
/// shorter side, which the axis along an unknown extent reads as half its
/// box (§4): a pill sized by its label would pad its ends by its length.
/// So an axis whose corners are unbounded across leaves them to the other
/// when the other's corners are bounded (its own extent is declared), or,
/// with neither bounded, when it is the long one a sequence runs along: a
/// row's ends (and any other node's), a column's top and bottom; and only
/// where its padding is at least half the other's, the depth the other
/// reads. Every other node, and any outline but a capsule, carries on both
/// axes.
#[cfg(not(verus_keep_ghost))]
fn carries(params: &LayoutParams, vertical: bool) -> bool {
    if !matches!(params.outline, Outline::Capsule) { return true; }
    if declared_bound(params, across_of(vertical)).is_finite() { return true; }
    // Left to the other axis, its padding is the depth the other's curve is
    // read at: with none, the other would need its whole radius, and with
    // little, its extent grows past its content's square. So only padding
    // at least half the other's leaves it.
    let pads = paddings(params);
    let (this, other) = (pads[vertical as usize], pads[!vertical as usize]);
    let least = this[0].min(this[1]);
    if !(least > Lu::ZERO && least + least >= other[0].max(other[1])) { return true; }
    let own = if vertical { crate::Axis::Y } else { crate::Axis::X };
    if declared_bound(params, own).is_finite() { return false; }
    let runs_down = matches!(params.children_layout, crate::ChildrenLayout::Sequence { axis: crate::Axis::Y, .. });
    vertical != runs_down
}

#[cfg(not(verus_keep_ghost))]
#[inline]
fn across_of(vertical: bool) -> crate::Axis { if vertical { crate::Axis::X } else { crate::Axis::Y } }

/// A contained node's content region along `vertical` at a box of extent
/// `outer` there, with its declared bound across (`region`).
#[cfg(not(verus_keep_ghost))]
pub(crate) fn node_region(params: &LayoutParams, outer: Lu, vertical: bool) -> Lu {
    region_clear(params.outline, paddings(params), clearances_on(params, vertical), outer, declared_bound(params, across_of(vertical)), vertical)
}

/// The least extent along `vertical` whose region holds `content` (`contain`).
#[cfg(not(verus_keep_ghost))]
pub(crate) fn node_contain(params: &LayoutParams, content: Lu, vertical: bool) -> Lu {
    contain_clear(params.outline, paddings(params), clearances_on(params, vertical), content, declared_bound(params, across_of(vertical)), vertical)
}

/// A per-item sequence's middle items' extent across it, `vertical` the
/// cross axis, at a box of extent `outer` there (`item_region`).
#[cfg(not(verus_keep_ghost))]
pub(crate) fn node_item_region(params: &LayoutParams, outer: Lu, vertical: bool) -> Lu {
    let spacing = match params.children_layout { crate::ChildrenLayout::Sequence { spacing, .. } => spacing, _ => Num::ZERO };
    item_region_clear(params.outline, paddings(params), clearances_on(params, vertical), spacing, outer, declared_bound(params, across_of(vertical)), vertical)
}

/// A contained node's content insets on a `size` box, `[x, y]` (`insets`,
/// each axis with its declared bound across): what placement frames its
/// children by, so it agrees with sizing's `node_region`.
#[cfg(not(verus_keep_ghost))]
pub(crate) fn box_insets(params: &LayoutParams, size: [Lu; 2]) -> [[Lu; 2]; 2] {
    let pads = paddings(params);
    [
        insets_clear(params.outline, pads, clearances_on(params, false), size[0], declared_bound(params, crate::Axis::Y), false),
        insets_clear(params.outline, pads, clearances_on(params, true), size[1], declared_bound(params, crate::Axis::X), true),
    ]
}

/// A per-item sequence's middle items' cross insets on a `size` box
/// (`item_insets`); `None` for any other node.
#[cfg(not(verus_keep_ghost))]
pub(crate) fn middle_insets(params: &LayoutParams, size: [Lu; 2]) -> Option<[Lu; 2]> {
    let crate::ChildrenLayout::Sequence { axis, spacing, lines: None, .. } = params.children_layout else { return None };
    if params.containment != Containment::AvoidCornersPerItem { return None; }
    let cross_vertical = matches!(axis, crate::Axis::X);
    let cross = if cross_vertical { size[1] } else { size[0] };
    Some(item_sides(params.outline, paddings(params), clearances_on(params, cross_vertical), spacing, cross.to_px(), bound(declared_bound(params, axis)), cross_vertical).map(round_up))
}

/// The radii drawn for `outline` on a `w × h` box: top left, top right,
/// bottom right, bottom left, each at most half the shorter side
/// (`paint::corner_radii`); a capsule's are half its shorter side. `None`
/// for an ellipse, whose sides are not lines and arcs.
#[cfg(not(verus_keep_ghost))]
fn drawn_radii(outline: Outline, w: f64, h: f64) -> Option<[f64; 4]> {
    let half = (w.min(h) * 0.5).max(0.0);
    match outline {
        Outline::Rect => Some([0.0; 4]),
        Outline::Capsule => Some([half; 4]),
        Outline::Rounded(r) => Some(r.map(|r| if r > Lu::ZERO { r.to_px().min(half) } else { 0.0 })),
        // Not lines and arcs: contour spacing keeps the box position.
        Outline::Ellipse | Outline::Superellipse(..) => None,
    }
}

/// Where a sequence child may start along the main axis under contour
/// spacing (`GEOMETRY.md` §5): the least position at or after `previous`'s
/// start whose shape keeps at least the boxes' gap `d` from `previous`'s
/// shape (`rect` is its box at box spacing, so `d = rect.start −
/// previous.end`). The previous shape dilated by `d` is a rounded rectangle
/// with radii grown by `d`; the child clears it where its left profile
/// `L(y)` is at or right of the dilated right profile `R(y)` at every
/// shared cross position `y`, so it may start at `max R(y) − L(y)`. `R` is
/// concave and `L` convex, so the maximum is at an end of the shared range,
/// a profile breakpoint, or where two arcs meet on the line of their
/// centres. Rounded up; never after `rect`'s start, never before
/// `previous`'s. Boxes along `x` when `x`, else along `y`. An ellipse keeps
/// the box position. A negative gap `d` is an overlap: the previous shape is
/// eroded by `|d|` (its box shrunk, its radii less `|d|`, none below zero),
/// so two circles overlap by at most `|d|`.
#[cfg(not(verus_keep_ghost))]
pub fn contour_start(previous: Outline, previous_rect: [[Lu; 2]; 2], outline: Outline, rect: [[Lu; 2]; 2], x: bool) -> Lu {
    contour_start_after(previous, previous_rect, outline, rect, x, None)
}

/// `contour_start`, also keeping the boxes' gap `d` past `earlier`, the
/// furthest end along the axis of the in-flow children before `previous`.
/// Only neighbours' shapes are compared, so a child nestled into a larger
/// one's curve can end before it, and the next must still clear the larger
/// one: by its box, at least `d` past it. The child may then start after its
/// box position after a nestled `previous`, but never after where box
/// spacing puts it, so a sequence sized by its boxes still holds it.
#[cfg(not(verus_keep_ghost))]
pub fn contour_start_after(previous: Outline, previous_rect: [[Lu; 2]; 2], outline: Outline, rect: [[Lu; 2]; 2], x: bool, earlier: Option<Lu>) -> Lu {
    let start = nestled_start(previous, previous_rect, outline, rect, x);
    let m = if x { 0 } else { 1 };
    let d = rect[m][0] - previous_rect[m][1];
    match earlier {
        Some(end) if end.is_finite() && d.is_finite() && d >= Lu::ZERO => start.max(end + d),
        _ => start,
    }
}

/// The furthest end along the axis (`x` or `y`) of `earlier` and `rect`.
#[cfg(not(verus_keep_ghost))]
pub(crate) fn furthest_end<T: PartialOrd + Copy>(earlier: Option<T>, rect: [[T; 2]; 2], x: bool) -> Option<T> {
    let end = rect[if x { 0 } else { 1 }][1];
    Some(match earlier { Some(e) if e >= end => e, _ => end })
}

/// A node's extent along `axis` when its declarations fix it: its `Pixels`
/// size clamped by `Pixels` bounds (as `final_size` clamps: the maximum,
/// then the minimum), and no stretched base; `None` otherwise.
#[cfg(not(verus_keep_ghost))]
fn exact_extent(params: &LayoutParams, axis: crate::Axis) -> Option<Lu> {
    use crate::declarations::{Size, SizeBase};
    let Size::Pixels(size) = *params.size.component(axis) else { return None };
    if !size.is_finite() || !matches!(params.size_rule.component(axis).base, SizeBase::Regular) { return None; }
    let bound = |b: Option<Size>| match b { None => Some(None), Some(Size::Pixels(v)) if v.is_finite() => Some(Some(v)), _ => None };
    let (min, max) = (bound(*params.min_size.component(axis))?, bound(*params.max_size.component(axis))?);
    let size = match max { Some(max) => size.min(max), None => size };
    Some(match min { Some(min) => size.max(min), None => size })
}

/// What contour spacing saves a content-sized sequence along its axis
/// (`GEOMETRY.md` §5): its in-flow `children` placed as `stack` places them
/// (forward, each at its margins, its box moved back to its contour start
/// and kept clear of the boxes before its previous sibling), against box
/// spacing's extent, less 2⁻¹⁰ a child for the rounding of placement's
/// absolute positions. Only where sizing knows what placement will: every
/// child's extents fixed by its declarations, at the start across, not
/// reframed; and the sequence forward, not per item. Anywhere else it saves
/// nothing, and box spacing's extent holds the children, since contour
/// spacing never places one later than box spacing would.
#[cfg(not(verus_keep_ghost))]
pub(crate) fn contour_saving<'a>(parent: &LayoutParams, axis: crate::Axis, children: impl Iterator<Item = &'a LayoutParams>) -> Lu {
    let crate::ChildrenLayout::Sequence { axis: main, spacing: gap, lines: None, .. } = parent.children_layout else { return Lu::ZERO };
    if !parent.contour_spacing || main != axis || parent.children_origin_flipped.x || parent.children_origin_flipped.y
        || parent.containment == Containment::AvoidCornersPerItem || !gap.is_finite() {
        return Lu::ZERO;
    }
    let x = matches!(axis, crate::Axis::X);
    let (along, across) = if x { (0, 1) } else { (1, 0) };
    let cross = axis.other();
    // Placement's walk, from the content box's start.
    let mut cursor = Lu::ZERO;
    let mut previous: Option<(Outline, [[Lu; 2]; 2])> = None;
    let mut earlier: Option<Lu> = None;
    let (mut boxed, mut end, mut count) = (0.0f64, f64::NEG_INFINITY, 0u32);
    for child in children {
        if child.turned || child.transform.is_some() || !matches!(child.position.component(cross), crate::Pos::Start) { return Lu::ZERO; }
        let (Some(size), Some(thickness)) = (exact_extent(child, axis), exact_extent(child, cross)) else { return Lu::ZERO };
        let [m0, m1] = crate::flow::margins(child, axis);
        let c0 = crate::flow::margins(child, cross)[0];
        if !(m0.is_finite() && m1.is_finite() && c0.is_finite()) { return Lu::ZERO; }
        let start = cursor + m0;
        let mut rect = [[Lu::ZERO; 2]; 2];
        rect[along] = [start, start + size];
        rect[across] = [c0, c0 + thickness];
        cursor = start + size + m1 + gap;
        if let Some((before, before_rect)) = previous {
            let moved = contour_start_after(before, before_rect, child.outline, rect, x, earlier);
            let back = moved - rect[along][0];
            cursor += back;
            rect[along] = [rect[along][0] + back, rect[along][1] + back];
            earlier = furthest_end(earlier, before_rect, x);
        }
        previous = Some((child.outline, rect));
        boxed += size.to_px() + m0.to_px() + m1.to_px();
        end = end.max(rect[along][1].to_px() + m1.to_px());
        count += 1;
    }
    if count < 2 { return Lu::ZERO; }
    boxed += gap.to_px() * (count - 1) as f64;
    let saving = boxed - end - count as f64 / 1024.0;
    if saving > 0.0 { round_down(saving) } else { Lu::ZERO }
}

/// Where a child may start after `previous` alone (`contour_start`).
#[cfg(not(verus_keep_ghost))]
fn nestled_start(previous: Outline, previous_rect: [[Lu; 2]; 2], outline: Outline, rect: [[Lu; 2]; 2], x: bool) -> Lu {
    let (m, c) = if x { (0, 1) } else { (1, 0) };
    let at = |r: [[Lu; 2]; 2], axis: usize, edge: usize| r[axis][edge].to_px();
    let box_start = rect[m][0];
    let (a0, a1, ac0, ac1) = (at(previous_rect, m, 0), at(previous_rect, m, 1), at(previous_rect, c, 0), at(previous_rect, c, 1));
    let (b0, b1, bc0, bc1) = (at(rect, m, 0), at(rect, m, 1), at(rect, c, 0), at(rect, c, 1));
    let d = b0 - a1;
    if !d.is_finite() || ![a0, a1, ac0, ac1, b0, b1, bc0, bc1].iter().all(|v| v.is_finite()) { return box_start; }
    let floor = previous_rect[m][0];
    // A negative gap is an overlap: the previous shape eroded by it, its box
    // shrunk and its radii less it (none below zero); none left, no limit.
    if a1 + d < a0 - d.min(0.0) { return floor.min(box_start).max(floor); }
    let (Some(ra), Some(rb)) = (drawn_radii(previous, a1 - a0, ac1 - ac0), drawn_radii(outline, b1 - b0, bc1 - bc0)) else { return box_start; };
    // In main/cross terms: the previous shape's far-side corners (its
    // "top" and "bottom" along the cross axis), the child's near-side ones.
    // Corners: 0 top left, 1 top right, 2 bottom right, 3 bottom left.
    let (far_start, far_end, near_start, near_end) = if x { (ra[1], ra[2], rb[0], rb[3]) } else { (ra[3], ra[2], rb[0], rb[1]) };
    // The dilated (or, for an overlap, eroded) previous shape's far-side
    // profile: the same rounded box grown by `d`, its radii grown with it.
    let (top_a, bot_a) = (ac0 - d, ac1 + d);
    let (r_top, r_bot) = ((far_start + d).max(0.0), (far_end + d).max(0.0));
    let edge = a1 + d;
    let (cy_top, cy_bot) = (top_a + r_top, bot_a - r_bot);
    let right = |y: f64| -> f64 {
        if y < cy_top { let dy = cy_top - y; edge - r_top + libm::sqrt((r_top * r_top - dy * dy).max(0.0)) }
        else if y > cy_bot { let dy = y - cy_bot; edge - r_bot + libm::sqrt((r_bot * r_bot - dy * dy).max(0.0)) }
        else { edge }
    };
    // The child's near-side profile, from its own start.
    let (cb_top, cb_bot) = (bc0 + near_start, bc1 - near_end);
    let left = |y: f64| -> f64 {
        if y < cb_top { let dy = cb_top - y; near_start - libm::sqrt((near_start * near_start - dy * dy).max(0.0)) }
        else if y > cb_bot { let dy = y - cb_bot; near_end - libm::sqrt((near_end * near_end - dy * dy).max(0.0)) }
        else { 0.0 }
    };
    let (lo, hi) = (top_a.max(bc0), bot_a.min(bc1));
    if !(lo <= hi) {
        // No shared cross range: only the order holds it back.
        return floor.min(box_start).max(floor);
    }
    let mut ys = [lo, hi, cy_top, cy_bot, cb_top, cb_bot, 0.0, 0.0, 0.0, 0.0];
    // Arc meets arc on the line of their centres.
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

/// The interval inside `outline` on a `w × h` box at every height in the
/// band `[y0, y1]` (from the box's top), as offsets from its left edge;
/// `None` when the band leaves the box or has no room. Each side is in by
/// its top corner's clearance at the height, which only shrinks going down,
/// or its bottom corner's, which only grows (`corners`, `clearance`): over
/// a band each side is furthest in at an end of it, convex corners or
/// concave. Rounded inward.
#[cfg(not(verus_keep_ghost))]
pub fn band_span(outline: Outline, w: Lu, h: Lu, y0: Lu, y1: Lu) -> Option<[Lu; 2]> {
    let (w, h, y0, y1) = (w.to_px(), h.to_px(), y0.to_px(), y1.to_px());
    if !(w > 0.0 && h > 0.0 && 0.0 <= y0 && y0 <= y1 && y1 <= h) { return None; }
    let curve = curve(outline);
    let corners = corners(outline, w, h);
    // How far in each side is at height `y`: corners 0 top left, 1 top
    // right, 2 bottom right, 3 bottom left.
    let at = |c: usize, depth: f64| {
        let [rx, ry] = corners[c];
        if rx > 0.0 && ry > 0.0 { rx * clearance(curve, depth / ry) } else { 0.0 }
    };
    let inset = |y: f64| [at(0, y).max(at(3, h - y)), at(1, y).max(at(2, h - y))];
    let ([l0, r0], [l1, r1]) = (inset(y0), inset(y1));
    let (left, right) = (round_up(l0.max(l1)), round_down(w - r0.max(r1)));
    (left < right).then_some([left, right])
}

