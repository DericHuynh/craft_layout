// craft_ui's GPU renderer: every paint operation is one or more instanced
// boxes in device pixels, shaded by kind. Coverage is analytic, so frames
// need no multisampling and draw straight into a texture that keeps its
// pixels: an incremental frame's damage is a scissor, as the 2D canvas's is
// a clip, and a pixel comes out the same whichever frame paints it.
//
// Instances are 40 floats (`encode.rs` writes them):
//   0..4   device bounds x0 y0 x1 y1 (what is rasterized)
//   4..10  device to local: x = a X + c Y + e, y = b X + d Y + f
//   10     kind (u32)            11 innermost clip (u32, NONE for none)
//   12..16 color, straight RGBA (its alpha includes the opacity)
//   16..20 rect x y w h (local)  20..24 radii tl tr br bl
//   24..36 three parameter vectors, by kind
//   36..38 whole device shift (glyph origin for text), then two padding words
// Clips are 20 floats: device to local (6), rect (4), radii (4), parent (u32).

const NONE: u32 = 0xffffffffu;
const FILL: u32 = 0u;
const GRADIENT: u32 = 1u;
const SHADOW: u32 = 2u;
const INSET: u32 = 3u;
const BORDER: u32 = 4u;
const FILL_PATH: u32 = 5u;
const STROKE_PATH: u32 = 6u;
const COMPOSITE: u32 = 7u;
// An image (`craft_ui::image`) over `rect`: its texture is bound as `layer`.
const IMAGE: u32 = 8u;

/// The target a pass draws into: the device pixels from `origin`, `size`
/// of them (the frame's texture, or a layer holding part of the frame).
struct Uniforms {
    size: vec2<f32>,
    origin: vec2<f32>,
}

@group(0) @binding(0) var<uniform> u: Uniforms;
// Instances (nine vec4s each) and clips (four each), read a vector at a
// time: bounds; map a b c d; map e f, kind, clip; color; rect; radii; three
// parameters. A clip: map a b c d; map e f, rect x y; rect w h, radii 0 1;
// radii 2 3, parent.
@group(0) @binding(1) var<storage, read> inst: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read> clips: array<vec4<f32>>;
@group(0) @binding(3) var<storage, read> data: array<f32>;
@group(0) @binding(4) var<storage, read> stops: array<f32>;
@group(1) @binding(0) var layer: texture_2d<f32>;

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) @interpolate(flat) id: u32,
}

fn device_vertex(v: u32, i: u32) -> vec4<f32> {
    let bounds = inst[i * 10u];
    var corners = array<vec2<f32>, 6>(vec2(0.0, 0.0), vec2(1.0, 0.0), vec2(0.0, 1.0), vec2(0.0, 1.0), vec2(1.0, 0.0), vec2(1.0, 1.0));
    let corner = corners[v];
    let x = mix(bounds.x, bounds.z, corner.x);
    let y = mix(bounds.y, bounds.w, corner.y);
    return vec4((x - u.origin.x) / u.size.x * 2.0 - 1.0, 1.0 - (y - u.origin.y) / u.size.y * 2.0, 0.0, 1.0);
}

@vertex
fn vs(@builtin(vertex_index) v: u32, @builtin(instance_index) i: u32) -> VOut {
    return VOut(device_vertex(v, i), i);
}

// Only whole-pixel clears and the proven opaque interiors of solid fills
// enter the replace pipeline. Culling leaves their fringes on fs_box.
struct Solid {
    @builtin(position) pos: vec4<f32>,
    @location(0) @interpolate(flat) color: vec4<f32>,
}

@vertex
fn vs_solid(@builtin(vertex_index) v: u32, @builtin(instance_index) i: u32) -> Solid {
    let c = inst[i * 10u + 3u];
    return Solid(device_vertex(v, i), vec4(c.rgb * c.a, c.a));
}

@fragment
fn fs_solid(input: Solid) -> @location(0) vec4<f32> {
    return input.color;
}


/// A map from device pixels to local units.
struct Map {
    a: f32, b: f32, c: f32, d: f32, e: f32, f: f32,
}

fn apply(m: Map, p: vec2<f32>) -> vec2<f32> {
    return vec2(m.a * p.x + m.c * p.y + m.e, m.b * p.x + m.d * p.y + m.f);
}

/// Device pixels per local unit.
fn scale_of(m: Map) -> f32 {
    return 1.0 / sqrt(max(abs(m.a * m.d - m.b * m.c), 1e-20));
}

/// Half the local extent of a device pixel on each axis.
fn half_pixel(m: Map) -> vec2<f32> {
    return 0.5 * vec2(abs(m.a) + abs(m.c), abs(m.b) + abs(m.d));
}

fn axis_aligned(m: Map) -> bool {
    return abs(m.b) < 1e-7 && abs(m.c) < 1e-7;
}

/// How much of the interval `[c - half, c + half]` lies in `[lo, hi]`.
fn span_cover(lo: f32, hi: f32, c: f32, half: f32) -> f32 {
    // Exactly 1 inside, whatever the rounding of the difference below.
    if lo <= c - half && c + half <= hi {
        return 1.0;
    }
    return clamp((min(hi, c + half) - max(lo, c - half)) / (2.0 * half), 0.0, 1.0);
}

/// A rounded rectangle's coverage of the pixel at local `p`: exact area on
/// its straight edges when the map keeps axes (as the canvas antialiases a
/// rectangle), the distance to its outline on corners and under rotation.
/// Radii are clamped to half the shorter side, as `roundRect` clamps them.
fn rrect_cover(p: vec2<f32>, rect: vec4<f32>, radii: vec4<f32>, m: Map) -> f32 {
    return shape_cover(p, rect, radii, 2.0, m);
}

/// A corner exponent as instances carry it (`encode::gpu_corners`): from 1
/// up convex; a negative `−m` the concave curve of exponent `m` (a notch
/// from 10³); and anything else (an unused slot's zero) round.
fn corner_n(v: f32) -> f32 {
    return select(2.0, v, v >= 1.0 || v < 0.0);
}

/// `rrect_cover` with superellipse corners of exponent `n` (`Style::corners`):
/// in a corner's square, the distance to `|x/r|ⁿ + |y/r|ⁿ = 1` estimated as
/// the `n`-norm's excess over `r` divided by its gradient's length (exact
/// for a circle, `n = 2`).
fn shape_cover(p: vec2<f32>, rect: vec4<f32>, radii: vec4<f32>, n: f32, m: Map) -> f32 {
    let w = max(rect.z, 0.0);
    let h = max(rect.w, 0.0);
    if w <= 0.0 || h <= 0.0 {
        return 0.0;
    }
    // Radii arrive from `paint::corner_radii`: none past the middle, so a
    // pixel's corner is its quadrant's (`paint::within_corners`).
    let r4 = max(radii, vec4(0.0));
    let half = vec2(w, h) * 0.5;
    let q = p - (rect.xy + half);
    var r = r4.x;
    if q.x >= 0.0 && q.y < 0.0 { r = r4.y; }
    if q.x >= 0.0 && q.y >= 0.0 { r = r4.z; }
    if q.x < 0.0 && q.y >= 0.0 { r = r4.w; }
    let scale = scale_of(m);
    let k = abs(q) - (half - vec2(r));
    if r > 0.0 && k.x > 0.0 && k.y > 0.0 {
        if n == 2.0 {
            return clamp(0.5 - (length(k) - r) * scale, 0.0, 1.0);
        }
        if n < 0.0 {
            // Concave (`corner_n`): the pixel's distances from the box's
            // corner, in radii, past the mirrored curve `aᵐ + bᵐ = 1`.
            let a = max(vec2(r) - k, vec2(0.0)) / r;
            let mm = -n;
            if mm >= 1000.0 {
                // A notch: its square is cut out.
                return clamp(0.5 - r * (1.0 - max(a.x, a.y)) * scale, 0.0, 1.0);
            }
            let norm = pow(pow(a.x, mm) + pow(a.y, mm), 1.0 / mm);
            let grad = length(pow(a / max(norm, 1e-6), vec2(mm - 1.0)));
            let d = r * (1.0 - norm) / max(grad, 1e-6);
            return clamp(0.5 - d * scale, 0.0, 1.0);
        }
        let u = k / r;
        let norm = pow(pow(u.x, n) + pow(u.y, n), 1.0 / n);
        let grad = length(pow(u / max(norm, 1e-6), vec2(n - 1.0)));
        let d = r * (norm - 1.0) / max(grad, 1e-6);
        return clamp(0.5 - d * scale, 0.0, 1.0);
    }
    if axis_aligned(m) {
        let hp = half_pixel(m);
        return span_cover(rect.x, rect.x + w, p.x, hp.x) * span_cover(rect.y, rect.y + h, p.y, hp.y);
    }
    let o = abs(q) - half;
    let d = length(max(o, vec2(0.0))) + min(max(o.x, o.y), 0.0);
    return clamp(0.5 - d * scale, 0.0, 1.0);
}

/// The distance from `p` to the outline of a box with concave corners
/// (`corner_n` below 0), in local units: in the quadrant of `p`'s nearest
/// corner, the nearest of the side past the cut on each axis and the cut
/// itself (a scoop's arc about the box's corner, the mirrored curve by its
/// gradient's estimate, or a notch's two edges).
fn concave_path_distance(p: vec2<f32>, rect: vec4<f32>, radii: vec4<f32>, n: f32) -> f32 {
    let half = max(rect.zw, vec2(0.0)) * 0.5;
    let q = p - (rect.xy + half);
    let r4 = max(radii, vec4(0.0));
    var r = r4.x;
    if q.x >= 0.0 && q.y < 0.0 { r = r4.y; }
    if q.x >= 0.0 && q.y >= 0.0 { r = r4.z; }
    if q.x < 0.0 && q.y >= 0.0 { r = r4.w; }
    // In from the corner's two sides.
    let u = half - abs(q);
    // The horizontal side from the cut on, and the vertical one.
    var d = select(length(u - vec2(r, 0.0)), abs(u.y), u.x >= r);
    d = min(d, select(length(u - vec2(0.0, r)), abs(u.x), u.y >= r));
    if r > 0.0 && u.x >= 0.0 && u.y >= 0.0 && u.x <= r && u.y <= r {
        let mm = -n;
        if mm >= 1000.0 {
            // A notch's two edges.
            d = min(d, min(abs(u.x - r), abs(u.y - r)));
        } else if mm == 2.0 {
            d = min(d, abs(length(u) - r));
        } else {
            let a = u / r;
            let norm = pow(pow(a.x, mm) + pow(a.y, mm), 1.0 / mm);
            let grad = length(pow(a / max(norm, 1e-6), vec2(mm - 1.0)));
            d = min(d, abs(r * (1.0 - norm) / max(grad, 1e-6)));
        }
    }
    return d;
}

fn clip_cover(first: u32, pos: vec2<f32>) -> f32 {
    var cover = 1.0;
    var at = first;
    for (var depth = 0u; depth < 32u && at != NONE; depth++) {
        let c = at * 5u;
        let c0 = clips[c];
        let c1 = clips[c + 1u];
        let c2 = clips[c + 2u];
        let c3 = clips[c + 3u];
        // The clip's whole-pixel shift, taken off first: exact.
        let shift = clips[c + 4u].xy;
        let m = Map(c0.x, c0.y, c0.z, c0.w, c1.x, c1.y);
        cover *= shape_cover(apply(m, pos - shift), vec4(c1.zw, c2.xy), vec4(c2.zw, c3.xy), corner_n(c3.w), m);
        at = bitcast<u32>(c3.z);
    }
    return cover;
}

// Shadows: a rounded rectangle convolved with a Gaussian of deviation
// `sigma` (the canvas's shadowBlur is twice the deviation). Exact, as a
// product of error functions, without corners; with them, integrated along
// y in steps (Evan Wallace's construction).

fn erf_approx(x: f32) -> f32 {
    // Abramowitz and Stegun 7.1.26: within 1.5e-7.
    let s = sign(x);
    let a = abs(x);
    let t = 1.0 / (1.0 + 0.3275911 * a);
    let y = 1.0 - (((((1.061405429 * t - 1.453152027) * t) + 1.421413741) * t - 0.284496736) * t + 0.254829592) * t * exp(-a * a);
    return s * y;
}

fn erf2(x: vec2<f32>) -> vec2<f32> {
    return vec2(erf_approx(x.x), erf_approx(x.y));
}

fn shadow_row(x: f32, y: f32, sigma: f32, corner: f32, half: vec2<f32>) -> f32 {
    let delta = min(half.y - corner - abs(y), 0.0);
    let curved = half.x - corner + sqrt(max(0.0, corner * corner - delta * delta));
    let integral = 0.5 + 0.5 * erf2((x + vec2(-curved, curved)) * (0.70710678 / sigma));
    return integral.y - integral.x;
}

fn blurred(p: vec2<f32>, rect: vec4<f32>, radii: vec4<f32>, sigma: f32, m: Map) -> f32 {
    if sigma < 1e-3 {
        return rrect_cover(p, rect, radii, m);
    }
    let w = max(rect.z, 0.0);
    let h = max(rect.w, 0.0);
    let half = vec2(w, h) * 0.5;
    let q = p - (rect.xy + half);
    // From `paint::corner_radii`, as `rrect_cover` reads them.
    let r4 = max(radii, vec4(0.0));
    var corner = r4.x;
    if q.x >= 0.0 && q.y < 0.0 { corner = r4.y; }
    if q.x >= 0.0 && q.y >= 0.0 { corner = r4.z; }
    if q.x < 0.0 && q.y >= 0.0 { corner = r4.w; }
    let k = 0.70710678 / sigma;
    if corner <= 0.0 {
        let ix = 0.5 * (erf_approx((q.x + half.x) * k) - erf_approx((q.x - half.x) * k));
        let iy = 0.5 * (erf_approx((q.y + half.y) * k) - erf_approx((q.y - half.y) * k));
        return ix * iy;
    }
    let low = q.y - half.y;
    let high = q.y + half.y;
    let start = clamp(-3.0 * sigma, low, high);
    let end = clamp(3.0 * sigma, low, high);
    let steps = 16u;
    let step = (end - start) / f32(steps);
    var y = start + step * 0.5;
    var value = 0.0;
    for (var i = 0u; i < steps; i++) {
        let g = exp(-(y * y) / (2.0 * sigma * sigma)) / (2.5066283 * sigma);
        value += shadow_row(q.x, q.y - y, sigma, corner, half) * g * step;
        y += step;
    }
    return value;
}

// Gradients: the canvas's linear, radial and conic gradients, from stops
// (offset, straight RGBA) interpolated premultiplied.

fn gradient_color(t: f32, first: u32, stop_count: u32) -> vec4<f32> {
    let count = min(stop_count, 256u);
    if count == 0u {
        return vec4(0.0);
    }
    let at = clamp(t, 0.0, 1.0);
    var before = vec4(stops[first * 5u + 1u], stops[first * 5u + 2u], stops[first * 5u + 3u], stops[first * 5u + 4u]);
    var before_t = stops[first * 5u];
    if at <= before_t {
        return vec4(before.rgb * before.a, before.a);
    }
    for (var i = 1u; i < count; i++) {
        let s = (first + i) * 5u;
        let next = vec4(stops[s + 1u], stops[s + 2u], stops[s + 3u], stops[s + 4u]);
        let next_t = stops[s];
        if at <= next_t {
            let span = next_t - before_t;
            let f = select(1.0, (at - before_t) / span, span > 0.0);
            let a = vec4(before.rgb * before.a, before.a);
            let b = vec4(next.rgb * next.a, next.a);
            return mix(a, b, f);
        }
        before = next;
        before_t = next_t;
    }
    return vec4(before.rgb * before.a, before.a);
}

// Dashes: where along a rounded rectangle's outline a point lies, from the
// canvas's start (the top edge, after the top-left corner) clockwise.

fn along(p: vec2<f32>, rect: vec4<f32>, r: vec4<f32>) -> f32 {
    let x0 = rect.x;
    let y0 = rect.y;
    let x1 = rect.x + rect.z;
    let y1 = rect.y + rect.w;
    let quarter = 1.5707964;
    let top = max(rect.z - r.x - r.y, 0.0);
    let right = max(rect.w - r.y - r.z, 0.0);
    let bottom = max(rect.z - r.z - r.w, 0.0);
    let left = max(rect.w - r.w - r.x, 0.0);
    var best = 1e30;
    var s = 0.0;
    // Top, then the top-right arc, the right side, and so on.
    var start = 0.0;
    var d = select(1e30, abs(p.y - y0), p.x >= x0 + r.x && p.x <= x1 - r.y);
    if d < best { best = d; s = start + (p.x - (x0 + r.x)); }
    start += top;
    var c = vec2(x1 - r.y, y0 + r.y);
    if p.x > c.x && p.y < c.y {
        d = abs(length(p - c) - r.y);
        if d < best { best = d; s = start + r.y * atan2(p.x - c.x, c.y - p.y); }
    }
    start += quarter * r.y;
    d = select(1e30, abs(p.x - x1), p.y >= y0 + r.y && p.y <= y1 - r.z);
    if d < best { best = d; s = start + (p.y - (y0 + r.y)); }
    start += right;
    c = vec2(x1 - r.z, y1 - r.z);
    if p.x > c.x && p.y > c.y {
        d = abs(length(p - c) - r.z);
        if d < best { best = d; s = start + r.z * atan2(p.y - c.y, p.x - c.x); }
    }
    start += quarter * r.z;
    d = select(1e30, abs(p.y - y1), p.x >= x0 + r.w && p.x <= x1 - r.z);
    if d < best { best = d; s = start + ((x1 - r.z) - p.x); }
    start += bottom;
    c = vec2(x0 + r.w, y1 - r.w);
    if p.x < c.x && p.y > c.y {
        d = abs(length(p - c) - r.w);
        if d < best { best = d; s = start + r.w * atan2(c.x - p.x, p.y - c.y); }
    }
    start += quarter * r.w;
    d = select(1e30, abs(p.x - x0), p.y >= y0 + r.x && p.y <= y1 - r.w);
    if d < best { best = d; s = start + ((y1 - r.w) - p.y); }
    start += left;
    c = vec2(x0 + r.x, y0 + r.x);
    if p.x < c.x && p.y < c.y {
        d = abs(length(p - c) - r.x);
        if d < best { best = d; s = start + r.x * atan2(c.y - p.y, c.x - p.x); }
    }
    // A sharp corner: the corner point itself, where the sides meet.
    if best >= 1e29 {
        s = 0.0;
    }
    return s;
}

/// The `[4, 3]` dash pattern's coverage at distance `s` along the outline.
fn dash_cover(s: f32, scale: f32) -> f32 {
    let m = s - 7.0 * floor(s / 7.0);
    if m < 4.0 {
        return clamp(min(m, 4.0 - m) * scale + 0.5, 0.0, 1.0);
    }
    return clamp(0.5 - min(m - 4.0, 7.0 - m) * scale, 0.0, 1.0);
}

// The Scanline Sweeper (Rook 2026, §3 and §8): a pixel's window in the
// outline's units, every monotonic quadratic crossing it swept to the right,
// the signed areas summed. A record (`outline.rs`) holds its bands: at `o`,
// the band count, the bands' origin and height, the units per local unit,
// the bounds, then each band's first curve and count; a curve is six floats.

fn bezier(p0: vec2<f32>, p1: vec2<f32>, p2: vec2<f32>, t: f32) -> vec2<f32> {
    return mix(mix(p0, p1, t), mix(p1, p2, t), t);
}

/// Where a monotonic quadratic with coordinates `c0 c1 c2` on one axis
/// reaches `goal`, in [0, 1]: the root in citardauq form, as the CPU
/// reference (fireblade2534/scanline-sweeper) computes it, which has no
/// cancellation and needs no special case for nearly straight curves.
fn intersect_monotonic(c0: f32, c1: f32, c2: f32, goal: f32) -> f32 {
    let slope = 2.0 * (c1 - c0);
    let curvature = c0 - 2.0 * c1 + c2;
    let distance = c0 - goal;
    let disc = slope * slope - 4.0 * curvature * distance;
    let rising = select(-1.0, 1.0, c2 > c0);
    let denominator = -slope - rising * (sqrt(max(disc, 0.0)) + 1e-12);
    return clamp(2.0 * distance / denominator, 0.0, 1.0);
}

fn scanline_sweep(size: vec2<f32>, offset: vec2<f32>, a: vec2<f32>, b: vec2<f32>, c: vec2<f32>) -> f32 {
    if max(a.y, c.y) <= offset.y || min(a.y, c.y) >= offset.y + size.y {
        return 0.0;
    }
    let delta = c - a;
    let p0 = a - offset;
    let p1 = b - offset;
    let p2 = c - offset;
    if p0.x == p1.x && p0.x == p2.x {
        if p0.x >= size.x {
            return 0.0;
        }
        let top = min(max(p0.y, p2.y), size.y);
        let bottom = max(min(p0.y, p2.y), 0.0);
        let width = min(size.x, size.x - p0.x);
        return sign(delta.y) * width * (top - bottom);
    }
    let bt = intersect_monotonic(p0.y, p1.y, p2.y, 0.0);
    let tt = intersect_monotonic(p0.y, p1.y, p2.y, size.y);
    let v_min_t = select(tt, bt, delta.y > 0.0);
    let v_max_t = select(bt, tt, delta.y > 0.0);
    let v_min = bezier(p0, p1, p2, clamp(v_min_t, 0.0, 1.0));
    let v_max = bezier(p0, p1, p2, clamp(v_max_t, 0.0, 1.0));
    if max(v_min.x, v_max.x) <= 0.0 {
        return (v_max.y - v_min.y) * size.x;
    }
    if min(v_min.x, v_max.x) >= size.x {
        return 0.0;
    }
    var check = select(vec4(p2.x, p0.x, size.x, 1.0), vec4(p0.x, p2.x, 0.0, 0.0), delta.x > 0.0);
    var h_min_t: f32;
    var h_max_t: f32;
    if check.x >= check.z {
        h_min_t = check.w;
    } else if check.y <= check.z {
        h_min_t = 1.0 - check.w;
    } else {
        h_min_t = intersect_monotonic(p0.x, p1.x, p2.x, check.z);
    }
    check.z = size.x - check.z;
    if check.x >= check.z {
        h_max_t = check.w;
    } else if check.y <= check.z {
        h_max_t = 1.0 - check.w;
    } else {
        h_max_t = intersect_monotonic(p0.x, p1.x, p2.x, check.z);
    }
    let min_t = clamp(max(v_min_t, h_min_t), 0.0, 1.0);
    let max_t = clamp(min(v_max_t, h_max_t), 0.0, 1.0);
    let q0 = select(bezier(p0, p1, p2, min_t), v_min, v_min_t >= h_min_t);
    let q1 = select(bezier(p0, p1, p2, max_t), v_max, v_max_t <= h_max_t);
    var coverage = 0.0;
    if min_t > 0.0 && delta.x > 0.0 {
        let h = select(min(size.y, p0.y) - q0.y, q0.y - max(0.0, p0.y), delta.y > 0.0);
        coverage = sign(delta.y) * h * size.x;
    }
    if max_t < 1.0 && delta.x < 0.0 {
        let h = select(q1.y - max(0.0, p2.y), min(size.y, p2.y) - q1.y, delta.y > 0.0);
        coverage += sign(delta.y) * h * size.x;
    }
    // Two trapezoids, split at the middle parameter (§3.3, Figure 6).
    let qm = bezier(p0, p1, p2, 0.5 * (min_t + max_t));
    let xm = clamp(qm.x, 0.0, size.x);
    coverage += (size.x - 0.5 * (q0.x + xm)) * (qm.y - q0.y) + (size.x - 0.5 * (xm + q1.x)) * (q1.y - qm.y);
    return coverage;
}

fn record_window(o: u32, p: vec2<f32>, m: Map) -> vec4<f32> {
    let units = data[o + 3u];
    let size = 2.0 * half_pixel(m) * units;
    let at = p * units;
    return vec4(at - size * 0.5, max(size, vec2(1e-4)));
}

// Records come from `outline.rs`, but the loops never trust them: a band
// count, a height or a curve count outside what a record can hold ends the
// loop, so bad data can never hang the GPU (a browser loses the device).
const MAX_BANDS: u32 = 32u;
const MAX_CURVES: u32 = 65536u;

fn fill_cover(o: u32, p: vec2<f32>, m: Map) -> f32 {
    let bands = bitcast<u32>(data[o]);
    let origin = data[o + 1u];
    let height = data[o + 2u];
    if bands == 0u || bands > MAX_BANDS || !(height > 0.0) || !(data[o + 3u] > 0.0) {
        return 0.0;
    }
    let window = record_window(o, p, m);
    let lo = window.y;
    let hi = window.y + window.w;
    let first = u32(clamp(floor((lo - origin) / height), 0.0, f32(bands - 1u)));
    let last = u32(clamp(floor((hi - origin) / height), 0.0, f32(bands - 1u)));
    var area = 0.0;
    for (var band = first; band <= last; band++) {
        // This band's part of the window: each band lists every curve
        // crossing it, so no curve is counted twice.
        let slab_lo = max(lo, origin + f32(band) * height);
        let slab_hi = min(hi, origin + f32(band + 1u) * height);
        if slab_hi <= slab_lo {
            continue;
        }
        let start = o + bitcast<u32>(data[o + 8u + 2u * band]);
        let count = min(bitcast<u32>(data[o + 9u + 2u * band]), MAX_CURVES);
        let size = vec2(window.z, slab_hi - slab_lo);
        let offset = vec2(window.x, slab_lo);
        for (var i = 0u; i < count; i++) {
            let k = start + 6u * i;
            area += scanline_sweep(size, offset, vec2(data[k], data[k + 1u]), vec2(data[k + 2u], data[k + 3u]), vec2(data[k + 4u], data[k + 5u]));
        }
    }
    return clamp(abs(area) / (window.z * window.w), 0.0, 1.0);
}

fn segment_distance(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let ab = b - a;
    let len2 = dot(ab, ab);
    let t = select(clamp(dot(p - a, ab) / len2, 0.0, 1.0), 0.0, len2 <= 0.0);
    return length(p - (a + ab * t));
}

/// A round-capped, round-joined stroke of half-width `radius` (local
/// units): the points within `radius` of the flattened path.
fn stroke_cover(o: u32, p: vec2<f32>, m: Map, radius: f32) -> f32 {
    let bands = bitcast<u32>(data[o]);
    let origin = data[o + 1u];
    let height = data[o + 2u];
    let units = data[o + 3u];
    if bands == 0u || bands > MAX_BANDS || !(height > 0.0) || !(units > 0.0) {
        return 0.0;
    }
    let at = p * units;
    let reach = radius * units + 2.0 * max(half_pixel(m).x, half_pixel(m).y) * units;
    let first = u32(clamp(floor((at.y - reach - origin) / height), 0.0, f32(bands - 1u)));
    let last = u32(clamp(floor((at.y + reach - origin) / height), 0.0, f32(bands - 1u)));
    var best = 1e30;
    for (var band = first; band <= last; band++) {
        let start = o + bitcast<u32>(data[o + 8u + 2u * band]);
        let count = min(bitcast<u32>(data[o + 9u + 2u * band]), MAX_CURVES);
        for (var i = 0u; i < count; i++) {
            let k = start + 4u * i;
            best = min(best, segment_distance(at, vec2(data[k], data[k + 1u]), vec2(data[k + 2u], data[k + 3u])));
        }
    }
    let scale = scale_of(m);
    let distance = best / units * scale;
    let half_width = radius * scale;
    return clamp(min(half_width - distance + 0.5, 2.0 * half_width), 0.0, 1.0);
}

struct Shaded {
    out: vec4<f32>,
    cover: f32,
}

/// What every kind reads of its instance, at this pixel.
struct Ctx {
    b: u32,
    pos: vec2<f32>,
    kind: u32,
    clip: u32,
    m: Map,
    p: vec2<f32>,
    color: vec4<f32>,
    rect: vec4<f32>,
    radii: vec4<f32>,
    pa: vec4<f32>,
    pb: vec4<f32>,
    pc: vec4<f32>,
}

fn context(input: VOut) -> Ctx {
    let b = input.id * 10u;
    // Device pixels, wherever the target holds them.
    let pos = input.pos.xy + u.origin;
    let v1 = inst[b + 1u];
    let v2 = inst[b + 2u];
    let m = Map(v1.x, v1.y, v1.z, v1.w, v2.x, v2.y);
    // The instance's whole-pixel shift comes off before its map: a pixel's
    // place relative to the instance, and so its value, is the same at any
    // shift.
    let shift = inst[b + 9u].xy;
    return Ctx(
        b, pos, bitcast<u32>(v2.z), bitcast<u32>(v2.w), m, apply(m, pos - shift),
        inst[b + 3u], inst[b + 4u], inst[b + 5u], inst[b + 6u], inst[b + 7u], inst[b + 8u],
    );
}

fn finish(c: Ctx, out: vec4<f32>, cover: f32) -> vec4<f32> {
    var k = cover;
    if c.clip != NONE {
        k *= clip_cover(c.clip, c.pos);
    }
    return out * k;
}

// Separate entry points, so boxes (most of a frame's pixels) are not shaded by a
// program sized for the sweeper's loops: the compiler keeps only what each
// reaches, and the renderer draws each run with its own pipeline.

@fragment
fn fs_box(input: VOut) -> @location(0) vec4<f32> {
    let c = context(input);
    let p = c.p;
    let m = c.m;
    let rect = c.rect;
    let radii = c.radii;
    let pa = c.pa;
    let pb = c.pb;
    let pc = c.pc;
    var out = vec4(c.color.rgb * c.color.a, c.color.a);
    var cover = 1.0;
    switch c.kind {
        case FILL: {
            cover = shape_cover(p, rect, radii, corner_n(pa.x), m);
        }
        case GRADIENT: {
            cover = shape_cover(p, rect, radii, corner_n(pc.x), m);
            let gkind = bitcast<u32>(pa.x);
            var t = 0.0;
            if gkind == 0u {
                let start = vec2(pa.y, pa.z);
                let stop = vec2(pa.w, pb.x);
                let dir = stop - start;
                t = dot(p - start, dir) / max(dot(dir, dir), 1e-12);
            } else if gkind == 1u {
                t = length(p - vec2(pa.y, pa.z)) / max(pa.w, 1e-6);
            } else {
                // Clockwise from the start angle (radians, y down), as createConicGradient.
                let angle = atan2(p.y - pa.w, p.x - pa.z) - pa.y;
                t = fract(angle / 6.2831853 + 2.0);
            }
            out = gradient_color(t, bitcast<u32>(pb.y), bitcast<u32>(pb.z)) * c.color.a;
        }
        case SHADOW: {
            cover = blurred(p, rect, radii, pa.x, m);
        }
        case INSET: {
            cover = (1.0 - blurred(p, pa, pb, pc.x, m)) * shape_cover(p, rect, radii, corner_n(pc.y), m);
        }
        case BORDER: {
            let width = pa.x;
            let half = width * 0.5;
            let outer = vec4(rect.xy - vec2(half), rect.zw + vec2(width));
            let outer_radii = select(vec4(0.0), radii + vec4(half), radii > vec4(0.0));
            let inner = vec4(rect.xy + vec2(half), max(rect.zw - vec2(width), vec2(0.0)));
            let inner_radii = max(radii - vec4(half), vec4(0.0));
            let n = corner_n(pa.z);
            if n < 0.0 {
                // Concave corners: the stroke of the middle path, as the
                // canvas strokes it (a concave corner's offset is no concave
                // corner of the offset box).
                cover = clamp(0.5 + (half - concave_path_distance(p, rect, radii, n)) * scale_of(m), 0.0, 1.0);
            } else {
                cover = max(shape_cover(p, outer, outer_radii, n, m) - shape_cover(p, inner, inner_radii, n, m), 0.0);
            }
            if pa.y > 0.5 {
                cover *= dash_cover(along(p, rect, radii), scale_of(m));
            }
        }
        case COMPOSITE: {
            // The layer holds the device pixels from its origin, `pa.xy`.
            out = textureLoad(layer, vec2<i32>(floor(c.pos) - c.pa.xy), 0) * c.color.a;
        }
        case IMAGE: {
            // The local point's place in the image, filtered between the
            // four nearest pixels (straight alpha in the texture).
            cover = shape_cover(p, rect, vec4(0.0), 2.0, m);
            let size = vec2<f32>(textureDimensions(layer));
            let t = clamp((p - rect.xy) / max(rect.zw, vec2(1e-6)), vec2(0.0), vec2(1.0)) * size - 0.5;
            let base = floor(t);
            let fr = t - base;
            let hi = vec2<i32>(size) - 1;
            let i0 = clamp(vec2<i32>(base), vec2(0), hi);
            let i1 = clamp(vec2<i32>(base) + 1, vec2(0), hi);
            // Premultiplied before filtering, so transparent pixels lend no color.
            let s00 = textureLoad(layer, i0, 0);
            let s10 = textureLoad(layer, vec2(i1.x, i0.y), 0);
            let s01 = textureLoad(layer, vec2(i0.x, i1.y), 0);
            let s11 = textureLoad(layer, i1, 0);
            let p00 = vec4(s00.rgb * s00.a, s00.a);
            let p10 = vec4(s10.rgb * s10.a, s10.a);
            let p01 = vec4(s01.rgb * s01.a, s01.a);
            let p11 = vec4(s11.rgb * s11.a, s11.a);
            out = mix(mix(p00, p10, fr.x), mix(p01, p11, fr.x), fr.y) * c.color.a;
        }
        default: {
            cover = 0.0;
        }
    }
    return finish(c, out, cover);
}

@fragment
fn fs_path(input: VOut) -> @location(0) vec4<f32> {
    let c = context(input);
    let out = vec4(c.color.rgb * c.color.a, c.color.a);
    var cover = 0.0;
    if c.kind == FILL_PATH {
        cover = fill_cover(bitcast<u32>(c.pa.x), c.p, c.m);
    } else if c.kind == STROKE_PATH {
        cover = stroke_cover(bitcast<u32>(c.pa.x), c.p, c.m, c.pa.y);
    }
    return finish(c, out, cover);
}

// Misses use the same outline records, inverse map and Scanline Sweeper.
// R32Float keeps coverage unquantized until final compositing.
@fragment
fn fs_glyph_mask(input: VOut) -> @location(0) f32 {
    let c = context(input);
    return fill_cover(bitcast<u32>(c.pa.x), c.p, c.m);
}

// Hit and miss both composite from the atlas. No filtering across cells.
// Clip and color stay in the destination pass and are never cached.
@fragment
fn fs_glyph(input: VOut) -> @location(0) vec4<f32> {
    let c = context(input);
    let texel = vec2<i32>(c.pos - c.rect.xy + c.pa.zw);
    let cover = textureLoad(layer, texel, 0).r;
    return finish(c, vec4(c.color.rgb * c.color.a, c.color.a), cover);
}
