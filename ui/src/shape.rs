//! Resolved shapes: an element's box and its corner radii, as painting,
//! clipping and hit testing all use them (`GEOMETRY.md` §3).
//!
//! A `Shape` is built through [`crate::paint::corner_radii`], the one
//! definition of a box's corners (none past the middle of the shorter
//! side), so every reader sees the radii the renderer draws. Its queries:
//!
//! - [`Shape::contains`]: whether a point is inside, computed in `f64`.
//!   The differences of `f32` coordinates and their squares, which `f32`
//!   rounds, are exact there for coordinates of a canvas's range, so the
//!   test is the shape's, not a rounding of it. (The renderer draws the
//!   same shape antialiased: a pixel whose centre is inside is at least
//!   half covered, but painting and hit testing are not claimed equal
//!   pixel for pixel; they share the shape.)
//! - [`Shape::support`] and [`Shape::boundary`]: how far the shape reaches
//!   in a direction, and the point where it does. Convex shapes are the
//!   envelope of their corner circles (a sharp corner is a circle of
//!   radius 0), so both are a maximum over the four corners. A shape with
//!   concave corners reaches as its hull does, whose corners are bevels.
//! - [`concentric`]: the radii a box inside another takes so its corners
//!   follow the outer box's (`GEOMETRY.md` §3.1).

/// A box `[x, y, width, height]` with corner radii (top-left, top-right,
/// bottom-right, bottom-left), clamped by `corner_radii`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    /// The box `[x, y, width, height]`.
    pub rect: [f32; 4],
    /// The corner radii: top-left, top-right, bottom-right, bottom-left.
    pub radii: [f32; 4],
    /// The corners' superellipse exponent `n` (`Style::corners`, CSS
    /// `corner-shape: superellipse(K)` with `n = 2^K`). From 1 up convex:
    /// in each corner's square, `|dx/r|ⁿ + |dy/r|ⁿ ≤ 1` from its centre (2
    /// round, 1 a bevel). Below 1 concave: the convex curve of exponent
    /// `1/n` mirrored about the box's corner (½ a scoop, a quarter circle cut
    /// from the corner), and 0 a notch, the corner's square cut out.
    pub corners: f32,
}

impl Shape {
    /// The box `rect` asking for `radius`: its radii as drawn, its corners
    /// round.
    pub fn new(rect: [f32; 4], radius: [f32; 4]) -> Self {
        Self { rect, radii: crate::paint::corner_radii(rect[2], rect[3], radius), corners: 2.0 }
    }

    /// The same box with superellipse corners of exponent `n` (`exponent`).
    pub fn with_corners(self, n: f32) -> Self {
        Self { corners: exponent(n), ..self }
    }

    /// The exponent of its hull's corners: its own when convex, a bevel's
    /// (1) when concave, whose corner points span the cut.
    fn n(&self) -> f64 {
        f64::from(exponent(self.corners).max(1.0))
    }

    /// The four corner circles' centres, in corner order.
    fn centres(&self) -> [(f64, f64); 4] {
        let [x, y, w, h] = self.rect.map(f64::from);
        let [tl, tr, br, bl] = self.radii.map(f64::from);
        [(x + tl, y + tl), (x + w - tr, y + tr), (x + w - br, y + h - br), (x + bl, y + h - bl)]
    }

    /// Whether `(px, py)` lies in the shape: in the box, and within its
    /// corners.
    pub fn contains(&self, px: f32, py: f32) -> bool {
        let [x, y, w, h] = self.rect.map(f64::from);
        let (fx, fy) = (f64::from(px), f64::from(py));
        fx >= x && fx <= x + w && fy >= y && fy <= y + h && self.within_corners(px, py)
    }

    /// Whether `(px, py)` is within the corners: in each corner's square
    /// (`radius` on a side), within that corner's curve (on the far side of
    /// it from the box's corner when concave; never, for a notch). Points
    /// in no corner's square are left to the rectangle.
    pub fn within_corners(&self, px: f32, py: f32) -> bool {
        let (px, py) = (f64::from(px), f64::from(py));
        let centres = self.centres();
        let zone = [px < centres[0].0 && py < centres[0].1, px > centres[1].0 && py < centres[1].1, px > centres[2].0 && py > centres[2].1, px < centres[3].0 && py > centres[3].1];
        (0..4).all(|i| {
            let r = f64::from(self.radii[i]);
            if !(r > 0.0 && zone[i]) {
                return true;
            }
            let (dx, dy) = (px - centres[i].0, py - centres[i].1);
            let n = exponent(self.corners);
            if self.corners == 2.0 {
                dx * dx + dy * dy <= r * r
            } else if n >= 1.0 {
                let n = f64::from(n);
                libm::pow(dx.abs() / r, n) + libm::pow(dy.abs() / r, n) <= 1.0
            } else if n > 0.0 {
                // Concave: past the mirrored curve, from the box's corner.
                let m = 1.0 / f64::from(n);
                let (a, b) = (r - dx.abs(), r - dy.abs());
                libm::pow(a / r, m) + libm::pow(b / r, m) >= 1.0
            } else {
                // A notch: its corner's square is cut out.
                false
            }
        })
    }

    /// How far a corner of radius `r` reaches in direction `(dx, dy)` from
    /// its centre: `r` times the norm dual to the corner's `n`-norm.
    fn corner_reach(&self, r: f64, dx: f64, dy: f64) -> f64 {
        let (ax, ay) = (dx.abs(), dy.abs());
        if self.corners == 2.0 { return r * libm::sqrt(ax * ax + ay * ay); }
        let n = self.n();
        if n <= 1.0 + 1e-9 { return r * ax.max(ay); }
        let q = n / (n - 1.0);
        let top = ax.max(ay);
        if top == 0.0 { return 0.0; }
        r * top * libm::pow(libm::pow(ax / top, q) + libm::pow(ay / top, q), 1.0 / q)
    }

    /// How far the shape reaches in direction `(dx, dy)` (not necessarily
    /// a unit vector): `max over the shape of p · d`. The shape is the
    /// envelope of its corner circles, so this is the largest
    /// `c · d + r |d|` over its corners.
    pub fn support(&self, dx: f32, dy: f32) -> f32 {
        let (dx, dy) = (f64::from(dx), f64::from(dy));
        let centres = self.centres();
        (0..4).map(|i| centres[i].0 * dx + centres[i].1 * dy + self.corner_reach(f64::from(self.radii[i]), dx, dy)).fold(f64::NEG_INFINITY, f64::max) as f32
    }

    /// The point of the shape farthest in direction `(dx, dy)`: on the
    /// corner circle that reaches farthest, where its outward normal is
    /// `d`. For a direction along an axis several corners tie; the first in
    /// corner order wins, so the point is a corner of the flat side.
    pub fn boundary(&self, dx: f32, dy: f32) -> (f32, f32) {
        let (dx, dy) = (f64::from(dx), f64::from(dy));
        let length = libm::sqrt(dx * dx + dy * dy);
        let centres = self.centres();
        let reach = |i: usize| centres[i].0 * dx + centres[i].1 * dy + self.corner_reach(f64::from(self.radii[i]), dx, dy);
        let best = (1..4).fold(0, |best, i| if reach(i) > reach(best) { i } else { best });
        let r = f64::from(self.radii[best]);
        // The point of the corner's `n`-norm ball farthest along `d`.
        let (ux, uy) = if self.corners == 2.0 {
            if length > 0.0 { (dx / length, dy / length) } else { (0.0, 0.0) }
        } else {
            let n = self.n();
            if n <= 1.0 + 1e-9 || length == 0.0 {
                // A bevel's farthest point is a vertex.
                if dx.abs() >= dy.abs() { (dx.signum(), 0.0) } else { (0.0, dy.signum()) }
            } else {
                let q = n / (n - 1.0);
                let dual = libm::pow(libm::pow(dx.abs(), q) + libm::pow(dy.abs(), q), 1.0 / q);
                let part = |v: f64| v.signum() * libm::pow(v.abs() / dual, q - 1.0);
                (part(dx), part(dy))
            }
        };
        ((centres[best].0 + r * ux) as f32, (centres[best].1 + r * uy) as f32)
    }
}

/// A corner exponent as shapes read it: 2 when not a number, at most 10⁴;
/// from 1 up convex, below 1 concave, and 0 (from 10⁻⁴ down) a notch.
pub fn exponent(n: f32) -> f32 {
    if n.is_nan() { 2.0 } else if n >= 1.0 { n.min(1.0e4) } else if n > 1.0e-4 { n } else { 0.0 }
}

/// The radii of a box `inner` placed inside `outer` (both `[x, y, width,
/// height]` in one space) whose corners follow the outer box's: per corner,
/// the outer radius `R` less the larger of the inner box's two insets from
/// that corner, `R − max(dx, dy)`, kept within `[0, R]`.
///
/// With equal insets this is exactly concentric. With unequal ones the
/// inner corner's circle is centred `|dx − dy|` from the outer's and has
/// radius `R − max(dx, dy)`, so it stays inside the outer corner
/// (`|dx − dy| + R − max(dx, dy) ≤ R`). A box farther from a corner than
/// its radius has a square corner there.
pub fn concentric(outer: [f32; 4], outer_radii: [f32; 4], inner: [f32; 4]) -> [f32; 4] {
    let [ox, oy, ow, oh] = outer;
    let [ix, iy, iw, ih] = inner;
    let (left, top, right, bottom) = (ix - ox, iy - oy, (ox + ow) - (ix + iw), (oy + oh) - (iy + ih));
    let insets = [(left, top), (right, top), (right, bottom), (left, bottom)];
    core::array::from_fn(|i| {
        let r = outer_radii[i];
        let (dx, dy) = insets[i];
        if r > 0.0 { (r - dx.max(dy)).clamp(0.0, r) } else { 0.0 }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A superellipse corner's support and boundary point match its curve,
    /// sampled.
    #[test]
    fn superellipse_support_matches_its_curve() {
        for n in [1.0f32, 1.5, 3.0, 4.0, 7.0] {
            let shape = Shape::new([0.0, 0.0, 120.0, 80.0], [30.0, 10.0, 25.0, 0.0]).with_corners(n);
            // The outline, sampled: on every grid line (every 0.4 px, the
            // edges included) the points inside are one run (the shape is
            // convex), so its two ends are where a direction reaches
            // furthest along the line.
            let mut ends = alloc::vec::Vec::new();
            let mut run = |points: &mut dyn Iterator<Item = (f32, f32)>| {
                let inside: alloc::vec::Vec<(f32, f32)> = points.filter(|&(x, y)| shape.contains(x, y)).collect();
                ends.extend(inside.first().copied());
                ends.extend(inside.last().copied());
            };
            for j in (0..=800).step_by(4) { run(&mut (0..=1200).map(|i| (i as f32 * 0.1, j as f32 * 0.1))); }
            for i in (0..=1200).step_by(4) { run(&mut (0..=800).map(|j| (i as f32 * 0.1, j as f32 * 0.1))); }
            for k in 0..32 {
                let t = core::f32::consts::TAU * k as f32 / 32.0;
                let (dx, dy) = (libm::cosf(t), libm::sinf(t));
                // The largest p · d over points on the outline, sampled.
                let most = ends.iter().fold(f32::NEG_INFINITY, |most, &(x, y)| most.max(x * dx + y * dy));
                let h = shape.support(dx, dy);
                assert!((h - most).abs() < 0.2, "n {n}, direction {t}: support {h} vs sampled {most}");
                let (bx, by) = shape.boundary(dx, dy);
                assert!((bx * dx + by * dy - h).abs() < 0.05, "the boundary point reaches the support");
            }
        }
    }

    #[test]
    fn equal_insets_are_concentric() {
        let radii = concentric([0.0, 0.0, 200.0, 100.0], [24.0; 4], [8.0, 8.0, 184.0, 84.0]);
        assert_eq!(radii, [16.0; 4]);
    }

    #[test]
    fn unequal_insets_stay_inside_and_far_children_are_square() {
        let outer = Shape::new([0.0, 0.0, 200.0, 100.0], [24.0; 4]);
        let rect = [4.0, 12.0, 150.0, 60.0];
        let inner = Shape::new(rect, concentric(outer.rect, outer.radii, rect));
        assert_eq!(inner.radii[0], 12.0);
        // Far from the right corners: square there.
        assert_eq!(inner.radii[1], 0.0);
        // Every point of the inner shape is in the outer one.
        for i in 0..=400 {
            for j in 0..=200 {
                let (x, y) = (i as f32 * 0.5, j as f32 * 0.5);
                assert!(!inner.contains(x, y) || outer.contains(x, y), "({x}, {y}) in the inner shape only");
            }
        }
    }

    #[test]
    fn support_and_boundary_of_a_circle_and_a_box() {
        let circle = Shape::new([0.0, 0.0, 40.0, 40.0], [999.0; 4]);
        let s = libm::sqrtf(0.5);
        let (x, y) = circle.boundary(1.0, 1.0);
        assert!((x - (20.0 + 20.0 * s)).abs() < 1e-4 && (y - (20.0 + 20.0 * s)).abs() < 1e-4);
        assert!((circle.support(1.0, 0.0) - 40.0).abs() < 1e-4);
        let square = Shape::new([10.0, 20.0, 30.0, 40.0], [0.0; 4]);
        assert_eq!(square.boundary(1.0, 1.0), (40.0, 60.0));
        assert_eq!(square.support(0.0, -1.0), -20.0);
        // A rounded box reaches less far along a diagonal than its box.
        let rounded = Shape::new([0.0, 0.0, 100.0, 50.0], [16.0; 4]);
        assert!(rounded.support(1.0, 1.0) < 150.0);
        assert!(rounded.contains(50.0, 25.0) && !rounded.contains(0.5, 0.5) && rounded.contains(16.0, 0.0));
    }
}
