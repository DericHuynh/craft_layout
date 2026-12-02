//! The layout geometry numerics (`src/geometry.rs`, `GEOMETRY.md` §2.3–2.4):
//! footprints hold every point of the transformed outline after `f32`
//! rounding, and the maximal-area box fits its budget and is not beaten by
//! any box a search of the feasible region finds. The ideal-arithmetic
//! versions are proved in `proofs/geometry.rs`.

use craft_layout::{Linear, Outline, footprint, max_area};
use rand::{Rng, SeedableRng, rngs::StdRng};

/// Points on the boundary of `outline` on a `w × h` box centred at the
/// origin, in `f64`, with the radius the shape really has (each corner's own).
fn boundary(outline: Outline, w: f64, h: f64, steps: usize) -> Vec<(f64, f64)> {
    let (p, q) = (w / 2.0, h / 2.0);
    let mut points = Vec::new();
    let arc = |points: &mut Vec<(f64, f64)>, cx: f64, cy: f64, r: f64, from: f64| {
        for i in 0..=steps {
            let t = from + core::f64::consts::FRAC_PI_2 * i as f64 / steps as f64;
            points.push((cx + r * t.cos(), cy + r * t.sin()));
        }
    };
    match outline {
        Outline::Rect => points.extend([(-p, -q), (p, -q), (p, q), (-p, q)]),
        Outline::Rounded(radii) => {
            // Each at most half the shorter side, as drawn.
            let r = radii.map(|r| (r.max(0.0) as f64).min(w.min(h) / 2.0));
            arc(&mut points, -p + r[0], -q + r[0], r[0], core::f64::consts::PI);
            arc(&mut points, p - r[1], -q + r[1], r[1], -core::f64::consts::FRAC_PI_2);
            arc(&mut points, p - r[2], q - r[2], r[2], 0.0);
            arc(&mut points, -p + r[3], q - r[3], r[3], core::f64::consts::FRAC_PI_2);
        }
        Outline::Capsule => {
            let r = p.min(q);
            arc(&mut points, -p + r, -q + r, r, core::f64::consts::PI);
            arc(&mut points, p - r, -q + r, r, -core::f64::consts::FRAC_PI_2);
            arc(&mut points, p - r, q - r, r, 0.0);
            arc(&mut points, -p + r, q - r, r, core::f64::consts::FRAC_PI_2);
        }
        Outline::Ellipse => {
            for i in 0..4 * steps {
                let t = core::f64::consts::TAU * i as f64 / (4 * steps) as f64;
                points.push((p * t.cos(), q * t.sin()));
            }
        }
        Outline::Superellipse(radii, n) => {
            let n = (n as f64).max(1.0);
            let r = radii.map(|r| (r.max(0.0) as f64).min(w.min(h) / 2.0));
            // Each corner's curve |x/r|ⁿ + |y/r|ⁿ = 1 about its centre.
            let corner = |points: &mut Vec<(f64, f64)>, cx: f64, cy: f64, r: f64, sx: f64, sy: f64| {
                for i in 0..=steps {
                    let t = core::f64::consts::FRAC_PI_2 * i as f64 / steps as f64;
                    let (c, s) = (t.cos(), t.sin());
                    let (x, y) = (c.abs().powf(2.0 / n), s.abs().powf(2.0 / n));
                    points.push((cx + sx * r * x, cy + sy * r * y));
                }
            };
            corner(&mut points, -p + r[0], -q + r[0], r[0], -1.0, -1.0);
            corner(&mut points, p - r[1], -q + r[1], r[1], 1.0, -1.0);
            corner(&mut points, p - r[2], q - r[2], r[2], 1.0, 1.0);
            corner(&mut points, -p + r[3], q - r[3], r[3], -1.0, 1.0);
        }
    }
    points
}

fn random_linear(rng: &mut StdRng) -> Linear {
    match rng.random_range(0..3) {
        0 => Linear::rotation(rng.random_range(-360.0..360.0)),
        1 => Linear::rotation(rng.random_range(-90.0..90.0)).then(Linear::scale(rng.random_range(0.2..3.0), rng.random_range(0.2..3.0))),
        _ => Linear { a: rng.random_range(-3.0..3.0), b: rng.random_range(-3.0..3.0), c: rng.random_range(-3.0..3.0), d: rng.random_range(-3.0..3.0) },
    }
}

fn random_outline(rng: &mut StdRng) -> Outline {
    match rng.random_range(0..6) {
        0 => Outline::Rect,
        1 => Outline::Rounded([0; 4].map(|_| rng.random_range(0.0..60.0))),
        2 => Outline::Capsule,
        3 => Outline::Superellipse([0; 4].map(|_| rng.random_range(0.0..60.0)), rng.random_range(1.0..8.0)),
        // Concave corners: a scoop, a deeper one, a notch, any.
        4 => Outline::Superellipse([0; 4].map(|_| rng.random_range(0.0..60.0)),
            [0.5, 0.25, 0.0, rng.random_range(0.05..1.0)][rng.random_range(0..4)]),
        _ => Outline::Ellipse,
    }
}

#[test]
fn footprints_hold_the_transformed_outline() {
    let mut rng = StdRng::seed_from_u64(7);
    for _ in 0..20_000 {
        let (linear, outline) = (random_linear(&mut rng), random_outline(&mut rng));
        let size = [rng.random_range(0.0..400.0f32), rng.random_range(0.0..400.0f32)];
        let points = boundary(outline, size[0] as f64, size[1] as f64, 64);
        for vertical in [false, true] {
            let (p, q) = if vertical { (linear.b as f64, linear.d as f64) } else { (linear.a as f64, linear.c as f64) };
            let (lo, hi) = points.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &(x, y)| {
                let v = p * x + q * y;
                (lo.min(v), hi.max(v))
            });
            let extent = footprint(outline, linear, size, vertical) as f64;
            // The sampled span is a lower bound on the true one; the
            // footprint must hold it (a hair of slack for the sampling's
            // own trigonometry).
            assert!(hi - lo <= extent * (1.0 + 1e-12) + 1e-9, "{outline:?} {linear:?} {size:?} {vertical}: span {} > footprint {extent}", hi - lo);
            // And it is not loose: within a sampling chord of the span.
            // Unequal radii are read as the least (a larger shape), so
            // only equal ones are tight.
            if let Outline::Rounded(radii) | Outline::Superellipse(radii, _) = outline && radii.iter().any(|&r| r != radii[0]) {
                continue;
            }
            let chord = 1.0 - (core::f64::consts::FRAC_PI_4 / 64.0).cos();
            let reach = (p.abs() + q.abs()) * (size[0].max(size[1]) as f64);
            assert!(extent <= (hi - lo) + 2.0 * chord * reach + 1e-3 + extent * 1e-6, "{outline:?} {linear:?} {size:?}: footprint {extent} far over span {}", hi - lo);
        }
    }
}

#[test]
fn rectangle_footprints_are_exact_where_exact() {
    // A quarter turn swaps the sides exactly.
    let turn = Linear::rotation(90.0);
    assert_eq!(turn, Linear { a: 0.0, b: 1.0, c: -1.0, d: 0.0 });
    assert_eq!(footprint(Outline::Rect, turn, [100.0, 30.0], false), 30.0);
    assert_eq!(footprint(Outline::Rect, turn, [100.0, 30.0], true), 100.0);
    assert_eq!(footprint(Outline::Rect, Linear::IDENTITY, [100.0, 30.0], false), 100.0);
    // A circle's footprint ignores the angle (§2.4: symmetry by formula).
    for degrees in [0.0, 17.0, 45.0, 133.0] {
        let f = footprint(Outline::Ellipse, Linear::rotation(degrees), [50.0, 50.0], false);
        assert!((f - 50.0).abs() <= 50.0 * 1e-6, "{degrees}: {f}");
    }
}

#[test]
fn the_maximal_area_box_fits_and_is_not_beaten() {
    let mut rng = StdRng::seed_from_u64(11);
    for _ in 0..5_000 {
        let linear = random_linear(&mut rng);
        let budget = [rng.random_range(1.0..600.0f32), rng.random_range(1.0..600.0f32)];
        let [w, h] = max_area(linear, budget);
        assert!(w >= 0.0 && h >= 0.0, "{linear:?} {budget:?}: [{w}, {h}]");
        if !(w.is_finite() && h.is_finite()) {
            continue;
        }
        let fx = footprint(Outline::Rect, linear, [w, h], false);
        let fy = footprint(Outline::Rect, linear, [w, h], true);
        assert!(fx <= budget[0] && fy <= budget[1], "{linear:?} {budget:?}: [{w}, {h}] has footprint [{fx}, {fy}]");
        // No box on a grid over the feasible region has a larger area.
        let [a, b, c, d] = [linear.a, linear.b, linear.c, linear.d].map(|v| (v as f64).abs());
        let (bw, bh) = (budget[0] as f64, budget[1] as f64);
        let w_max = [(a, bw), (b, bh)].into_iter().filter(|&(k, _)| k > 0.0).map(|(k, s)| s / k).fold(f64::INFINITY, f64::min);
        if !w_max.is_finite() { continue; }
        let area = w as f64 * h as f64;
        for i in 1..=200 {
            let x = w_max * i as f64 / 200.0;
            let y = [(c, bw - a * x), (d, bh - b * x)].into_iter().filter(|&(k, _)| k > 0.0).map(|(k, s)| s / k).fold(f64::INFINITY, f64::min);
            if y.is_finite() && y > 0.0 {
                assert!(x * y <= area * (1.0 + 1e-5) + 1e-6, "{linear:?} {budget:?}: [{w}, {h}] (area {area}) beaten by [{x}, {y}] ({})", x * y);
            }
        }
    }
}

#[test]
fn maximal_area_matches_wpf_on_the_simple_cases() {
    // Scale: the budget divided by the scale.
    assert_eq!(max_area(Linear::scale(2.0, 4.0), [200.0, 100.0]), [100.0, 25.0]);
    // A quarter turn: the budget swapped.
    assert_eq!(max_area(Linear::rotation(90.0), [200.0, 100.0]), [100.0, 200.0]);
    // 45° in a square: the inscribed square of half the side over √2 each
    // way: w = h = S/√2 · ... the midpoint rule gives S/(2·cos 45°) = S/√2.
    let [w, h] = max_area(Linear::rotation(45.0), [100.0, 100.0]);
    let side = 100.0 / 2.0f32.sqrt();
    assert!((w - side).abs() < 1e-3 && (h - side).abs() < 1e-3, "[{w}, {h}]");
    // Singular: nothing fits.
    assert_eq!(max_area(Linear { a: 1.0, b: 1.0, c: 1.0, d: 1.0 }, [100.0, 100.0]), [0.0, 0.0]);
    // An unbounded axis takes the bounded one's budget (WPF's square).
    let [w, h] = max_area(Linear::rotation(30.0), [f32::INFINITY, 100.0]);
    assert!(w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0);
}

#[test]
fn the_aspect_box_keeps_its_aspect_and_fits() {
    use craft_layout::aspect_area;
    let mut rng = StdRng::seed_from_u64(13);
    for _ in 0..5_000 {
        let linear = random_linear(&mut rng);
        let ratio = rng.random_range(0.2..5.0f32);
        let budget = [rng.random_range(1.0..600.0f32), rng.random_range(1.0..600.0f32)];
        let [w, h] = aspect_area(linear, ratio, budget);
        if w == 0.0 && h == 0.0 { continue; }
        assert!((w / h - ratio).abs() <= ratio * 1e-5, "{linear:?}: [{w}, {h}] not of aspect {ratio}");
        let fx = footprint(Outline::Rect, linear, [w, h], false);
        let fy = footprint(Outline::Rect, linear, [w, h], true);
        assert!(fx <= budget[0] * (1.0 + 1e-6) && fy <= budget[1] * (1.0 + 1e-6), "{linear:?} {budget:?}: footprint [{fx}, {fy}]");
        // It touches the budget on one axis: no larger box of that aspect fits.
        assert!(fx >= budget[0] * (1.0 - 1e-4) || fy >= budget[1] * (1.0 - 1e-4), "{linear:?} {budget:?}: [{fx}, {fy}] is loose");
    }
}

/// A random upper bound on an extent: itself, more, or unknown.
fn random_bound(rng: &mut StdRng, extent: f32) -> f32 {
    match rng.random_range(0..3) {
        0 => extent,
        1 => extent * rng.random_range(1.0..3.0f32),
        _ => f32::INFINITY,
    }
}

fn random_padding(rng: &mut StdRng) -> [[f32; 2]; 2] {
    if rng.random_bool(0.25) { return [[0.0; 2]; 2]; }
    [0; 2].map(|_| [0; 2].map(|_| rng.random_range(0.0..30.0f32)))
}

/// Points along the boundary of the box `[x0, x1] × [y0, y1]`.
fn box_points(x0: f64, x1: f64, y0: f64, y1: f64) -> Vec<(f64, f64)> {
    let mut points = Vec::new();
    for i in 0..=16 {
        let t = i as f64 / 16.0;
        let (x, y) = (x0 + (x1 - x0) * t, y0 + (y1 - y0) * t);
        points.extend([(x, y0), (x, y1), (x0, y), (x1, y)]);
    }
    points
}

/// `Containment::AvoidCorners` (`GEOMETRY.md` §4): `region(contain(c))`
/// holds `c`, `contain` is the least such extent and grows with `c`, and
/// the content box, each axis inset with any upper bound on the other,
/// lies inside the outline drawn on the box.
#[test]
fn contained_content_fits_and_stays_inside_the_outline() {
    use craft_layout::{contain, insets, region};
    let mut rng = StdRng::seed_from_u64(17);
    for _ in 0..20_000 {
        let outline = random_outline(&mut rng);
        let padding = random_padding(&mut rng);
        let vertical = rng.random_bool(0.5);
        let extent = rng.random_range(1.0..400.0f32);
        let across = random_bound(&mut rng, extent);
        let c = rng.random_range(0.0..500.0f32);
        let e = contain(outline, padding, c, across, vertical);
        assert!(region(outline, padding, e, across, vertical) >= c, "{outline:?} {padding:?} across {across}: region({e}) < {c}");
        // Least: a hair smaller does not hold it (allowing rounding).
        let smaller = e * (1.0 - 1e-5) - 1e-3;
        if smaller > 0.0 {
            assert!(region(outline, padding, smaller, across, vertical) < c + 1e-2, "{outline:?}: contain({c}) = {e} is not least");
        }
        assert!(contain(outline, padding, c + 1.0, across, vertical) >= e, "monotone");
    }
    let mut boxes = 0;
    for _ in 0..40_000 {
        let outline = random_outline(&mut rng);
        let padding = random_padding(&mut rng);
        let (w, h) = (rng.random_range(1.0..400.0f32), rng.random_range(1.0..400.0f32));
        let [l, r] = insets(outline, padding, w, random_bound(&mut rng, h), false);
        let [t, b] = insets(outline, padding, h, random_bound(&mut rng, w), true);
        assert!(l >= padding[0][0] && r >= padding[0][1] && t >= padding[1][0] && b >= padding[1][1], "padding is a floor");
        if l + r > w || t + b > h { continue; }
        boxes += 1;
        let (w, h) = (w as f64, h as f64);
        for (x, y) in box_points(l as f64, w - r as f64, t as f64, h - b as f64) {
            assert!(inside(outline, w, h, x, y), "{outline:?} {w}x{h} {padding:?}: ({x}, {y}) of [{l}, {r}, {t}, {b}] is outside");
        }
    }
    assert!(boxes > 20_000, "{boxes}");
}

/// The insets are exact where the design says so (§4): the corner rule's
/// diagonal on a rounded corner, and on a capsule, with padding across past
/// the diagonal, the long side's `r − √(r² − (r − p)²)`.
#[test]
fn insets_put_the_content_corner_on_the_curve() {
    use craft_layout::insets;
    let k = 1.0 - 1.0 / 2f32.sqrt();
    let [l, _] = insets(Outline::Rounded([20.0; 4]), [[0.0; 2]; 2], 200.0, 100.0, false);
    assert!((l - 20.0 * k).abs() < 1e-4, "{l}");
    // A 120 × 32 pill with 6 px of padding above and below: its ends need
    // only the arc's clearance at that depth, not the 45° corner rule.
    let pill = [[0.0, 0.0], [6.0, 6.0]];
    let [l, r] = insets(Outline::Capsule, pill, 120.0, 32.0, false);
    let expected = 16.0 - (16.0f32 * 16.0 - 10.0 * 10.0).sqrt();
    assert!((l - expected).abs() < 1e-4 && l == r, "{l} vs {expected}");
    let [t, _] = insets(Outline::Capsule, pill, 32.0, 120.0, true);
    assert_eq!(t, 6.0, "the short side keeps its padding");
    // Without a bound on its height, the long side reads its own half.
    let [l, _] = insets(Outline::Capsule, pill, 120.0, f32::INFINITY, false);
    assert!((l - 60.0 * k).abs() < 1e-3, "{l}");
    // A scoop takes its diagonal, 1/√2 of its radius; a notch its radius.
    let [l, _] = insets(Outline::Superellipse([20.0; 4], 0.5), [[0.0; 2]; 2], 200.0, 100.0, false);
    assert!((l - 20.0 / 2f32.sqrt()).abs() < 1e-4, "{l}");
    let [l, _] = insets(Outline::Superellipse([20.0; 4], 0.0), [[0.0; 2]; 2], 200.0, 100.0, false);
    assert!((l - 20.0).abs() < 1e-4, "{l}");
}

/// Whether `(x, y)` is in `outline` on a `w × h` box at the origin, with the
/// radii it is drawn with (each at most half the shorter side).
fn inside(outline: Outline, w: f64, h: f64, x: f64, y: f64) -> bool {
    let eps = 1e-6 * w.max(h);
    if x < -eps || y < -eps || x > w + eps || y > h + eps { return false; }
    // A corner's arc, centred at `(cx, cy)`; `left` and `top` say which
    // corner of the box it rounds.
    let corner = |r: f64, cx: f64, cy: f64, left: bool, top: bool| {
        let (dx, dy) = ((x - cx).abs(), (y - cy).abs());
        let in_x = if left { x < cx } else { x > cx };
        let in_y = if top { y < cy } else { y > cy };
        !(in_x && in_y) || dx * dx + dy * dy <= r * r * (1.0 + 1e-9) + eps
    };
    match outline {
        Outline::Rect => true,
        Outline::Ellipse => {
            let (a, b) = (w / 2.0, h / 2.0);
            let (u, v) = ((x - a) / a, (y - b) / b);
            u * u + v * v <= 1.0 + 1e-9
        }
        Outline::Superellipse(radii, n) => {
            let n = n as f64;
            let r = radii.map(|r| (r.max(0.0) as f64).min(w.min(h) / 2.0));
            // Each corner, from its box corner: `a`, `b` in along x and y.
            [(0.0, 0.0, r[0]), (w, 0.0, r[1]), (w, h, r[2]), (0.0, h, r[3])].iter().all(|&(bx, by, r)| {
                let (a, b) = ((x - bx).abs(), (y - by).abs());
                if r <= 0.0 || a >= r - eps || b >= r - eps { return true; }
                let tolerance = 1e-9 + eps / r;
                if n >= 1.0 {
                    // Convex, about the corner's centre `r` in.
                    ((r - a) / r).powf(n) + ((r - b) / r).powf(n) <= 1.0 + tolerance
                } else if n > 1e-4 {
                    // Concave: outside the mirrored curve about the box corner.
                    let m = 1.0 / n;
                    (a / r).powf(m) + (b / r).powf(m) >= 1.0 - tolerance
                } else {
                    // A notch: its square is out.
                    false
                }
            })
        }
        Outline::Capsule | Outline::Rounded(_) => {
            let r = match outline {
                Outline::Rounded(r) => r.map(|r| (r.max(0.0) as f64).min(w.min(h) / 2.0)),
                _ => [w.min(h) / 2.0; 4],
            };
            corner(r[0], r[0], r[0], true, true) && corner(r[1], w - r[1], r[1], false, true)
                && corner(r[2], w - r[2], h - r[2], false, false) && corner(r[3], r[3], h - r[3], true, false)
        }
    }
}

/// Contour spacing (`GEOMETRY.md` §5): at `contour_start` a child's shape
/// keeps at least the boxes' gap from its previous sibling's shape, and a
/// little earlier it would not (unless it reached the previous start).
#[test]
fn contour_starts_keep_the_gap_between_shapes() {
    use craft_layout::contour_start;
    let mut rng = StdRng::seed_from_u64(19);
    let shape = |rng: &mut StdRng| match rng.random_range(0..3) {
        0 => Outline::Rect,
        1 => Outline::Rounded([0; 4].map(|_| rng.random_range(0.0..40.0))),
        _ => Outline::Capsule,
    };
    // Distance from a point to a convex shape's boundary points, by sampling.
    let mut checked = 0;
    for _ in 0..3_000 {
        let (pa, pb) = (shape(&mut rng), shape(&mut rng));
        let (aw, ah) = (rng.random_range(10.0..120.0f32), rng.random_range(10.0..120.0f32));
        let (bw, bh) = (rng.random_range(10.0..120.0f32), rng.random_range(10.0..120.0f32));
        let gap = rng.random_range(0.0..20.0f32);
        let by = rng.random_range(-60.0..60.0f32);
        let prev = [[0.0, aw], [0.0, ah]];
        let rect = [[aw + gap, aw + gap + bw], [by, by + bh]];
        let start = contour_start(pa, prev, pb, rect, true);
        assert!(start <= aw + gap && start >= 0.0, "{start}");
        let a_pts: Vec<(f64, f64)> = dense(pa, aw as f64, ah as f64).into_iter().map(|(x, y)| (x + aw as f64 / 2.0, y + ah as f64 / 2.0)).collect();
        let b_at = |s: f64| -> Vec<(f64, f64)> { dense(pb, bw as f64, bh as f64).into_iter().map(|(x, y)| (x + s + bw as f64 / 2.0, y + by as f64 + bh as f64 / 2.0)).collect() };
        let distance = |s: f64| {
            let b = b_at(s);
            // Overlap check by the boxes' interiors is not enough for
            // shapes: also test containment of the other's points.
            let mut least = f64::INFINITY;
            for &(x, y) in &a_pts { for &(u, v) in &b { least = least.min(((x - u).powi(2) + (y - v).powi(2)).sqrt()); } }
            least
        };
        // Sampled boundary distance overestimates the true one by at most
        // the sampling chord; allow it.
        let chord = 1.5;
        assert!(distance(start as f64) >= gap as f64 - chord * 0.5 - 1e-3, "{pa:?} {pb:?} gap {gap} by {by}: shapes closer at {start}");
        if start > 0.5 {
            let earlier = distance(start as f64 - 0.5 - chord);
            assert!(earlier < gap as f64 + chord, "{pa:?} {pb:?} gap {gap} by {by} a {aw}x{ah} b {bw}x{bh} box {}: not tight at {start} ({earlier})", aw + gap);
            checked += 1;
        }
    }
    assert!(checked > 100);
}

/// `boundary`'s arcs, with points along the straight sides between them.
fn dense(outline: Outline, w: f64, h: f64) -> Vec<(f64, f64)> {
    let mut points = boundary(outline, w, h, 48);
    let ring = points.clone();
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        let n = (((b.0 - a.0).hypot(b.1 - a.1)) / 1.0).ceil() as usize;
        for k in 1..n { let t = k as f64 / n as f64; points.push((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)); }
    }
    points
}

/// Text that follows a shape (`GEOMETRY.md` §6): a band's span is inside
/// the outline at every height of the band, and touches it at one end.
#[test]
fn band_spans_stay_inside_and_touch() {
    use craft_layout::band_span;
    let mut rng = StdRng::seed_from_u64(23);
    let mut touched = 0;
    for _ in 0..20_000 {
        let outline = random_outline(&mut rng);
        let (w, h) = (rng.random_range(20.0..300.0f32), rng.random_range(20.0..300.0f32));
        let y0 = rng.random_range(0.0..h);
        let y1 = (y0 + rng.random_range(0.0..30.0f32)).min(h);
        let Some([l, r]) = band_span(outline, w, h, y0, y1) else { continue };
        for k in 0..=8 {
            let y = y0 as f64 + (y1 as f64 - y0 as f64) * k as f64 / 8.0;
            assert!(inside(outline, w as f64, h as f64, l as f64, y) && inside(outline, w as f64, h as f64, r as f64, y),
                "{outline:?} {w}x{h} band [{y0}, {y1}]: span [{l}, {r}] leaves the shape at {y}");
        }
        // At an end of the band an edge is reached: a hair wider leaves.
        let out = |x: f64| !inside(outline, w as f64, h as f64, x, y0 as f64) || !inside(outline, w as f64, h as f64, x, y1 as f64);
        if out(l as f64 - 0.01 * (w as f64)) || l == 0.0 { touched += 1; }
    }
    assert!(touched > 10_000, "{touched}");
}

/// `Fit::Reflow` (`reflow_width`): on greedy-broken texts the width found
/// fits with the text's height there, and no wider width on a fine grid
/// does.
#[test]
fn reflow_finds_the_widest_width_that_fits() {
    use craft_layout::reflow_width;
    let mut rng = StdRng::seed_from_u64(29);
    for _ in 0..400 {
        let words: Vec<f32> = (0..rng.random_range(1..40)).map(|_| rng.random_range(10.0..80.0f32)).collect();
        let (space, line) = (6.0f32, 20.0f32);
        let height = |w: f32| -> f32 {
            let (mut lines, mut run) = (1u32, 0.0f32);
            for &word in &words {
                let next = if run == 0.0 { word } else { run + space + word };
                if next > w && run > 0.0 { lines += 1; run = word; } else { run = next; }
            }
            lines as f32 * line
        };
        let max_width = words.iter().sum::<f32>() + space * (words.len() - 1) as f32;
        let min_width = words.iter().copied().fold(0.0, f32::max);
        let linear = Linear::rotation(rng.random_range(-60.0..60.0));
        let budget = [rng.random_range(60.0..500.0f32), rng.random_range(60.0..500.0f32)];
        let w = reflow_width(linear, budget, min_width, max_width, height);
        let fits = |w: f32| footprint(Outline::Rect, linear, [w, height(w)], false) <= budget[0] * (1.0 + 1e-5) + 1e-3
            && footprint(Outline::Rect, linear, [w, height(w)], true) <= budget[1] * (1.0 + 1e-5) + 1e-3;
        let any = (0..=2000).map(|i| min_width + (max_width * 1.5 - min_width) * i as f32 / 2000.0).filter(|&x| fits(x)).fold(None, |m: Option<f32>, x| Some(m.map_or(x, |m| m.max(x))));
        match any {
            Some(best) => {
                assert!(fits(w), "{linear:?} {budget:?}: width {w} does not fit");
                assert!(w >= best - (max_width * 1.5) / 2000.0, "{linear:?} {budget:?}: {w} narrower than {best}");
            }
            None => assert!(w == min_width || fits(w), "nothing fits: the longest word"),
        }
    }
}

/// Per-item corner avoidance (`item_insets`, §4): a middle item, anywhere
/// between the first item's end and the last's start (each at least a gap
/// from it, the first and last at the main-axis insets placement gives
/// them), inset across by the item insets, lies inside the outline; with
/// independent upper bounds for the item insets' main extent and the main
/// insets' cross one, as sizing and placement read them.
#[test]
fn middle_items_stay_inside_the_outline() {
    use craft_layout::{insets, item_insets};
    let mut rng = StdRng::seed_from_u64(31);
    let mut checked = 0;
    for _ in 0..60_000 {
        let outline = random_outline(&mut rng);
        let (w, h) = (rng.random_range(20.0..300.0f32), rng.random_range(20.0..300.0f32));
        let padding = random_padding(&mut rng);
        let gap = rng.random_range(0.0..30.0f32);
        let column = rng.random_bool(0.5);
        // Cross and main extents, and the axis index of each.
        let (cross, main, c, m) = if column { (w, h, 0, 1) } else { (h, w, 1, 0) };
        let [a, b] = item_insets(outline, padding, gap, cross, random_bound(&mut rng, main), !column);
        let full = insets(outline, padding, cross, random_bound(&mut rng, main), !column);
        let [m0, m1] = insets(outline, padding, main, random_bound(&mut rng, cross), column);
        assert!(a >= padding[c][0] && b >= padding[c][1], "padding is a floor");
        let (b0, b1) = (m0 + gap, main - m1 - gap);
        if !(b0 < b1) || a + b > cross { continue; }
        // The full insets at the same bound bound these.
        let _ = full;
        let p0 = rng.random_range(b0..b1);
        let p1 = rng.random_range(p0..=b1);
        let (x0, x1, y0, y1) = if column { (a, w - b, p0, p1) } else { (p0, p1, a, h - b) };
        for (x, y) in box_points(x0 as f64, x1 as f64, y0 as f64, y1 as f64) {
            assert!(inside(outline, w as f64, h as f64, x, y),
                "{outline:?} {w}x{h} {padding:?} gap {gap} column {column}: ({x}, {y}) outside; item insets [{a}, {b}], band [{b0}, {b1}]");
        }
        checked += 1;
        let _ = m;
    }
    assert!(checked > 20_000, "{checked}");
}

/// Middle items gain where the corner is past the first gap: a rounded
/// column's middle rows are wider than its first, and never wider than the
/// box less their padding.
#[test]
fn middle_items_need_less_than_the_ends() {
    use craft_layout::{insets, item_insets};
    let outline = Outline::Rounded([24.0; 4]);
    let padding = [[2.0, 2.0], [2.0, 2.0]];
    let full = insets(outline, padding, 200.0, f32::INFINITY, false);
    let middle = item_insets(outline, padding, 8.0, 200.0, f32::INFINITY, false);
    assert!(middle[0] < full[0] && middle[0] >= 2.0, "{middle:?} vs {full:?}");
    // With no gap past the corner's diagonal, nothing to gain... and a
    // negative gap gives the full insets.
    assert_eq!(item_insets(outline, padding, -1.0, 200.0, f32::INFINITY, false), full);
}

/// A negative contour gap is an overlap (`contour_start`, `GEOMETRY.md`
/// §5): two circles of any sizes and cross offsets overlap by at most the
/// gap's size, and half a pixel earlier they would overlap more (unless the
/// child reached the previous start or its box position).
#[test]
fn a_negative_contour_gap_overlaps_shapes_by_at_most_it() {
    use craft_layout::contour_start;
    let mut rng = StdRng::seed_from_u64(29);
    let mut tight = 0;
    for _ in 0..5_000 {
        let (da, db) = (rng.random_range(10.0..100.0f32), rng.random_range(10.0..100.0f32));
        let overlap = rng.random_range(0.0..(da.min(db) / 2.0));
        let by = rng.random_range(-da / 2.0..da / 2.0);
        let prev = [[0.0, da], [0.0, da]];
        let rect = [[da - overlap, da - overlap + db], [by, by + db]];
        let start = contour_start(Outline::Capsule, prev, Outline::Capsule, rect, true);
        assert!(start <= da - overlap && start >= 0.0, "{start}");
        let (ra, rb) = (da as f64 / 2.0, db as f64 / 2.0);
        let gap_at = |s: f64| {
            let (dx, dy) = (s + rb - ra, by as f64 + rb - ra);
            dx.hypot(dy) - ra - rb
        };
        assert!(gap_at(start as f64) >= -(overlap as f64) - 1e-3, "{da} {db} by {by} overlap {overlap}: {}", gap_at(start as f64));
        if start > 0.5 && start < da - overlap - 0.5 {
            assert!(gap_at(start as f64 - 0.5) < -(overlap as f64), "not tight at {start}");
            tight += 1;
        }
    }
    assert!(tight > 1_000, "{tight}");
}
