//! A frame's passes as instances for the shader (`shader.wgsl`), with the
//! 2D canvas renderer's semantics (`web/craft-canvas.js`, `drawFrame`),
//! operation by operation: each pass clears its damage rectangle to the
//! background and replays its operations scissored to exactly it; shadows,
//! fill, inset shadows and borders of a box in that order; glyphs, icons and
//! paths through the open transforms; clips as rounded rectangles; a layer
//! drawn apart and composited at its opacity through the clips open outside
//! it. Nothing is drawn outside a pass's rectangle, and every pixel inside it
//! is computed from its own position alone, so an incremental frame leaves
//! exactly the pixels a full repaint would.

use crate::outlines::Outlines;
use craft_ui::render::cull;
use craft_ui::render::damage::IRect;
use core::sync::atomic::{AtomicBool, Ordering};

static CULLING: AtomicBool = AtomicBool::new(true);

/// Whether frames are culled (`craft_ui::render::cull`, verified): each instance
/// shades only pixels where it can still change the result. On by default;
/// off to compare against the unculled frame.
pub fn set_culling(on: bool) {
    CULLING.store(on, Ordering::Relaxed);
}
use craft_ui::exhaustive;
use craft_ui::render::{PaintOp, Scene, corner_radii};
use craft_ui::style::{Background, Rgba};
use craft_ui::text::FontKey;

pub(crate) const STRIDE: usize = 40;
pub(crate) const CLIP_STRIDE: usize = 20;
pub(crate) const NONE: u32 = u32::MAX;

pub(crate) const FILL: u32 = 0;
pub(crate) const GRADIENT: u32 = 1;
pub(crate) const SHADOW: u32 = 2;
pub(crate) const INSET: u32 = 3;
pub(crate) const BORDER: u32 = 4;
pub(crate) const FILL_PATH: u32 = 5;
pub(crate) const STROKE_PATH: u32 = 6;
pub(crate) const COMPOSITE: u32 = 7;
/// An image over its box, its texture bound as the draw's source.
pub(crate) const IMAGE: u32 = 8;
/// A draw source naming an image (`craft_ui::image`) rather than a layer:
/// this bit and the image's id.
pub(crate) const IMAGE_SOURCE: u32 = 1 << 31;

/// A run of instances drawn into one target under one scissor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Draw {
    /// 0: the frame's texture; `k + 1`: layer `k`.
    pub target: u32,
    pub scissor: [u32; 4],
    pub first: u32,
    pub count: u32,
    /// Replace the pixels (clears) instead of blending over them.
    pub replace: bool,
    /// Layer index, image id with IMAGE_SOURCE, atlas::SOURCE, or NONE.
    pub source: u32,
    /// Glyphs, icons and paths. Atlas preparation can redirect glyphs.
    pub path: bool,
}

#[derive(Default)]
pub(crate) struct Frame {
    pub instances: Vec<f32>,
    pub clips: Vec<f32>,
    pub stops: Vec<f32>,
    pub draws: Vec<Draw>,
    /// Each layer's device rectangle `[x0, y0, x1, y1]`: where its members
    /// drew (empty when none did). A layer's texture holds just that.
    pub layers: Vec<[u32; 4]>,
    /// The layers in the order they closed: each after the layers inside
    /// it, whose composites it draws, so drawing them in this order and the
    /// frame's texture last leaves every layer complete before it is read.
    pub order: Vec<u32>,
    /// The frame's texture starts as this color (premultiplied) instead of
    /// keeping its pixels: the first pass is the whole target.
    pub clear: Option<[f32; 4]>,
    /// Each instance's pixels, where it writes whatever lies below and
    /// where it changes nothing, for culling.
    meta: Vec<cull::Draw>,
    /// The first instance of each pass.
    pass_starts: Vec<usize>,
}

/// An affine map `[a, b, c, d, e, f]`: `x' = a x + c y + e`, `y' = b x + d y + f`.
type Affine = [f64; 6];

const IDENTITY: Affine = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

fn compose(p: Affine, q: Affine) -> Affine {
    [
        p[0] * q[0] + p[2] * q[1],
        p[1] * q[0] + p[3] * q[1],
        p[0] * q[2] + p[2] * q[3],
        p[1] * q[2] + p[3] * q[3],
        p[0] * q[4] + p[2] * q[5] + p[4],
        p[1] * q[4] + p[3] * q[5] + p[5],
    ]
}

fn invert(m: Affine) -> Option<Affine> {
    let det = m[0] * m[3] - m[1] * m[2];
    if det.abs() < 1e-18 || !det.is_finite() {
        return None;
    }
    let (a, b, c, d) = (m[3] / det, -m[1] / det, -m[2] / det, m[0] / det);
    Some([a, b, c, d, -(a * m[4] + c * m[5]), -(b * m[4] + d * m[5])])
}

fn apply(m: Affine, x: f64, y: f64) -> (f64, f64) {
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}

/// The device box holding local `[x0, y0, x1, y1]` through `m`, a pixel wider.
fn device_bounds(m: Affine, r: [f64; 4]) -> [f64; 4] {
    let corners = [apply(m, r[0], r[1]), apply(m, r[2], r[1]), apply(m, r[0], r[3]), apply(m, r[2], r[3])];
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for (x, y) in corners {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    }
    [x0 - 1.0, y0 - 1.0, x1 + 1.0, y1 + 1.0]
}

/// A corner exponent as the shader's instances carry it (`shader.wgsl`'s
/// `corner_n`): convex as it is; concave (`Shape::corners` below 1) as
/// `−1/n`, a notch as `−10⁴`, since an unused slot's zero reads as round.
fn gpu_corners(n: f32) -> f32 {
    let n = craft_ui::render::shape::exponent(n);
    if n >= 1.0 { n } else if n > 0.0 { -1.0 / n } else { -1.0e4 }
}

fn intersect(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])]
}

fn color(c: Rgba, opacity: f32) -> [f32; 4] {
    [c.r, c.g, c.b, (c.a * opacity).clamp(0.0, 1.0)]
}


/// One instance before it is written.
#[derive(Clone, Copy)]
struct Inst {
    kind: u32,
    /// Device bounds before the scissor and clips.
    bounds: [f64; 4],
    /// Device to local.
    inverse: Affine,
    color: [f32; 4],
    rect: [f32; 4],
    radii: [f32; 4],
    a: [f32; 4],
    b: [f32; 4],
    c: [f32; 4],
    /// Whole device pixels the instance is moved by (its `bounds` are
    /// already moved; its map is not: the shader takes the shift off the
    /// pixel first).
    shift: [f32; 2],
    /// Device rectangles (whole pixels) where its coverage is exactly 1 and
    /// its color opaque, before the clips: it writes them whatever lies
    /// below (the renderer's premise, tested in `tests/cull.rs`).
    opaque: [[f64; 4]; 3],
    /// Device rectangles where its coverage is exactly 0.
    zero: [[f64; 4]; 2],
}

const NOWHERE: [f64; 4] = [0.0; 4];

/// The whole pixels inside `r` (device). An edge within a fiftieth of a
/// pixel of a pixel boundary gives up that pixel row too: the shader's
/// float math may then see the pixel reach past the edge.
fn snap_in(r: [f64; 4]) -> [f64; 4] {
    const EPS: f64 = 0.02;
    let lo = |v: f64| if v.ceil() - v < EPS { v.ceil() + 1.0 } else { v.ceil() };
    let hi = |v: f64| if v - v.floor() < EPS { v.floor() - 1.0 } else { v.floor() };
    [lo(r[0]), lo(r[1]), hi(r[2]), hi(r[3])]
}

/// A device rectangle as an `IRect` (empty when inverted).
fn irect(r: [f64; 4]) -> IRect {
    let lim = f64::from(i32::MAX / 4);
    let c = |v: f64| v.clamp(-lim, lim) as i32;
    if !(r[2] > r[0] && r[3] > r[1]) {
        return IRect::default();
    }
    IRect { x0: c(r[0]), y0: c(r[1]), x1: c(r[2]), y1: c(r[3]) }
}

const EVERYWHERE: [f64; 4] = [f64::MIN, f64::MIN, f64::MAX, f64::MAX];

enum Group {
    Clip { clip: u32, clip_bounds: [f64; 4], clip_full: [f64; 4] },
    Transform { matrix: Affine },
    /// `id`: the layer's index; `first`: its first member instance.
    Layer { target: u32, clip: u32, clip_bounds: [f64; 4], clip_full: [f64; 4], alpha: f32, outer: f32, id: u32, first: usize },
}

struct Pass<'a, 'b> {
    frame: &'a mut Frame,
    outlines: &'a mut Outlines,
    glyph: &'a mut dyn FnMut(FontKey, u32) -> Vec<f32>,
    scene: &'b Scene,
    scissor: [u32; 4],
    scissor_f: [f64; 4],
    dpr: f64,
    /// The open transforms, composed, in logical pixels.
    matrix: Affine,
    target: u32,
    clip: u32,
    clip_bounds: [f64; 4],
    /// Where the open clips' coverage is exactly 1.
    clip_full: [f64; 4],
    layer_alpha: f32,
    groups: Vec<Group>,
    /// The scene's current `Shift`, in device pixels.
    shift: (f64, f64),
}

impl Pass<'_, '_> {
    /// Logical local units to device pixels, through the open transforms,
    /// before the shift (`moved`). Under a transform the shift goes inside
    /// it, in logical pixels, as the transform expects.
    fn device(&self, local: Affine) -> Affine {
        let base = if self.matrix == IDENTITY || self.shift == (0.0, 0.0) {
            self.matrix
        } else {
            compose(self.matrix, [1.0, 0.0, 0.0, 1.0, self.shift.0 / self.dpr, self.shift.1 / self.dpr])
        };
        let m = compose(base, local);
        m.map(|v| v * self.dpr)
    }

    /// The whole-pixel shift device rectangles move by: the scene's shift,
    /// unless a transform took it in.
    fn moved(&self) -> (f64, f64) {
        if self.matrix == IDENTITY { self.shift } else { (0.0, 0.0) }
    }

    fn shifted(&self, r: [f64; 4]) -> [f64; 4] {
        let (x, y) = self.moved();
        [r[0] + x, r[1] + y, r[2] + x, r[3] + y]
    }

    /// The run the instance about to be written at index `first` joins.
    fn draw_run(&mut self, replace: bool, source: u32, first: u32, path: bool) -> &mut Draw {
        let (target, scissor) = (self.target, self.scissor);
        let same = self.frame.draws.last().is_some_and(|d| d.target == target && d.scissor == scissor && d.replace == replace && d.source == source && d.path == path && d.first + d.count == first);
        if !same {
            self.frame.draws.push(Draw { target, scissor, first, count: 0, replace, source, path });
        }
        self.frame.draws.last_mut().unwrap()
    }

    fn push(&mut self, inst: Inst) {
        self.push_with(inst, false, NONE, self.clip, self.clip_bounds);
    }

    fn push_with(&mut self, inst: Inst, replace: bool, source: u32, mut clip: u32, clip_bounds: [f64; 4]) {
        let b = intersect(intersect(inst.bounds, self.scissor_f), clip_bounds);
        if !(b[2] > b[0] && b[3] > b[1]) {
            return;
        }
        // Where the open clips let everything through, they change nothing:
        // no fragment walks them.
        let f = self.clip_full;
        if clip == self.clip && f[0] <= b[0] && f[1] <= b[1] && b[2] <= f[2] && b[3] <= f[3] {
            clip = NONE;
        }
        let bounds = [b[0].floor(), b[1].floor(), b[2].ceil(), b[3].ceil()].map(|v| v as f32);
        // Where it writes whatever lies below: a clear everywhere (it
        // replaces); else its opaque pixels where the clips let all through.
        let whole = irect(bounds.map(f64::from));
        let (opaque0, opaque1, opaque2) = if replace {
            (whole, IRect::default(), IRect::default())
        } else if source != NONE {
            (IRect::default(), IRect::default(), IRect::default())
        } else {
            let full = if clip == NONE { EVERYWHERE } else { snap_in(self.clip_full) };
            (irect(intersect(inst.opaque[0], full)), irect(intersect(inst.opaque[1], full)), irect(intersect(inst.opaque[2], full)))
        };
        self.frame.meta.push(cull::Draw { bounds: whole, opaque0, opaque1, opaque2, zero0: irect(inst.zero[0]), zero1: irect(inst.zero[1]) });
        let index = (self.frame.instances.len() / STRIDE) as u32;
        let path = inst.kind == FILL_PATH || inst.kind == STROKE_PATH;
        self.draw_run(replace, source, index, path).count += 1;
        let out = &mut self.frame.instances;
        out.extend_from_slice(&bounds);
        out.extend(inst.inverse.map(|v| v as f32));
        out.push(f32::from_bits(inst.kind));
        out.push(f32::from_bits(clip));
        out.extend_from_slice(&inst.color);
        out.extend_from_slice(&inst.rect);
        out.extend_from_slice(&inst.radii);
        out.extend_from_slice(&inst.a);
        out.extend_from_slice(&inst.b);
        out.extend_from_slice(&inst.c);
        out.extend_from_slice(&[inst.shift[0], inst.shift[1], 0.0, 0.0]);
    }

    /// The whole pixels of local `r` (axis-aligned under the open maps)
    /// with coverage exactly 1 for corners of radius up to `reach` (device
    /// pixels): a cross of two rectangles clear of the corner squares, and
    /// a third inset `reach (1 - 1/√2)` plus a pixel on every side, whose
    /// corner pixels lie well inside each corner's circle (their centers
    /// within `reach - √2·1.5` of its center); nothing under rotation. A
    /// superellipse corner of exponent `n ≥ 2` holds its circle, so the same
    /// holds; one below 2 (toward a bevel) cuts deeper, and keeps only the
    /// cross.
    fn inner_cross3(&self, r: [f64; 4], reach: f64, n: f32) -> [[f64; 4]; 3] {
        let [a, b] = self.inner_cross(r, reach);
        let c = match self.device_inner(r, 0.0) {
            Some(d) if r[2] > r[0] && r[3] > r[1] && reach > 0.0 && n >= 2.0 => {
                let t = reach * (1.0 - core::f64::consts::FRAC_1_SQRT_2) + 1.0;
                snap_in([d[0] + t, d[1] + t, d[2] - t, d[3] - t])
            }
            _ => NOWHERE,
        };
        [a, b, c]
    }

    /// The whole pixels of local `r` (axis-aligned under the open maps)
    /// away from its corners' reach `reach` (device pixels), as a cross of
    /// two rectangles; nothing under rotation.
    fn inner_cross(&self, r: [f64; 4], reach: f64) -> [[f64; 4]; 2] {
        // An inverted rectangle (a border wider than half its box) has no
        // inside: the shader clamps it to nothing.
        if !(r[2] > r[0] && r[3] > r[1]) {
            return [NOWHERE; 2];
        }
        match self.device_inner(r, 0.0) {
            Some(d) => [snap_in([d[0] + reach, d[1], d[2] - reach, d[3]]), snap_in([d[0], d[1] + reach, d[2], d[3] - reach])],
            None => [NOWHERE; 2],
        }
    }

    /// Whether `inst`, an opaque square-cornered fill over the whole target
    /// drawn before anything else into a frame that starts cleared, became
    /// the clear color instead: every pixel it would cover fully.
    fn fold_into_clear(&mut self, inst: &Inst) -> bool {
        if self.target != 0 || self.frame.clear.is_none() || !self.frame.instances.is_empty() || self.clip != NONE || inst.color[3] < 1.0 || inst.radii.iter().any(|r| *r > 0.0) {
            return false;
        }
        let [x, y, w, h] = inst.rect.map(f64::from);
        let Some(device) = self.device_inner([x, y, x + w, y + h], 0.0) else { return false };
        let s = self.scissor_f;
        if !(device[0] <= s[0] && device[1] <= s[1] && s[2] <= device[2] && s[3] <= device[3]) {
            return false;
        }
        self.frame.clear = Some(inst.color);
        true
    }

    /// Local `[x0, y0, x1, y1]` in device pixels, when the open transforms
    /// keep rectangles axis-aligned; with `inset` device pixels taken off
    /// each side.
    fn device_inner(&self, r: [f64; 4], inset: f64) -> Option<[f64; 4]> {
        let m = self.device(IDENTITY);
        if m[1] != 0.0 || m[2] != 0.0 {
            return None;
        }
        let (a, c) = (apply(m, r[0], r[1]), apply(m, r[2], r[3]));
        let out = [a.0.min(c.0) + inset, a.1.min(c.1) + inset, a.0.max(c.0) - inset, a.1.max(c.1) - inset];
        (out[2] > out[0] && out[3] > out[1]).then_some(self.shifted(out))
    }

    /// Device pixels per local unit, at least (for an axis-aligned map).
    fn device_scale(&self) -> f64 {
        let m = self.device(IDENTITY);
        m[0].abs().min(m[3].abs())
    }

    /// An instance over local `[x, y, w, h]` (grown by `margin` local
    /// units) under the open transforms.
    fn local(&self, kind: u32, rect: [f32; 4], margin: f32, local: Affine) -> Option<Inst> {
        let m = self.device(local);
        let inverse = invert(m)?;
        let g = f64::from(margin);
        let [x, y, w, h] = rect.map(f64::from);
        let (sx, sy) = self.moved();
        Some(Inst {
            kind,
            bounds: self.shifted(device_bounds(m, [x - g, y - g, x + w + g, y + h + g])),
            inverse,
            color: [0.0; 4],
            rect,
            radii: [0.0; 4],
            a: [0.0; 4],
            b: [0.0; 4],
            c: [0.0; 4],
            shift: [sx as f32, sy as f32],
            opaque: [NOWHERE; 3],
            zero: [NOWHERE; 2],
        })
    }

    fn device_rect(&self, kind: u32, color: [f32; 4]) -> Inst {
        let s = self.scissor_f;
        Inst {
            kind,
            bounds: s,
            inverse: IDENTITY,
            color,
            rect: [s[0], s[1], s[2] - s[0], s[3] - s[1]].map(|v| v as f32),
            radii: [0.0; 4],
            a: [0.0; 4],
            b: [0.0; 4],
            c: [0.0; 4],
            shift: [0.0; 2],
            opaque: [NOWHERE; 3],
            zero: [NOWHERE; 2],
        }
    }

    fn own(&self, opacity: f32) -> f32 {
        if self.layer_alpha > 0.0 { (opacity / self.layer_alpha).min(1.0) } else { 0.0 }
    }

    fn stops(&mut self, stops: &[(f32, Rgba)]) -> (u32, u32) {
        let first = (self.frame.stops.len() / 5) as u32;
        for (at, c) in stops {
            self.frame.stops.extend_from_slice(&[at.clamp(0.0, 1.0), c.r, c.g, c.b, c.a]);
        }
        (first, stops.len() as u32)
    }

    fn op(&mut self, op: &PaintOp) {
        let scaled;
        let op = if self.layer_alpha < 1.0 && self.layer_alpha > 0.0 {
            scaled = op.over_layer(self.layer_alpha);
            &scaled
        } else {
            op
        };
        match op.as_exhaustive() {
            exhaustive::PaintOpRef::Quad { bounds, background, border, border_color, dashed, radius, corners, shadows, opacity } => {
                // The corners' superellipse exponent, in a slot each kind
                // leaves free (`shader.wgsl`'s `corner_n`).
                let n = gpu_corners(*corners);
                let (x, y, w, h) = (bounds.x, bounds.y, bounds.width, bounds.height);
                let alpha = *opacity;
                // Outer shadows, the top one last.
                if w > 0.0 && h > 0.0 {
                    for shadow in shadows.iter().rev().filter(|s| !s.inset) {
                        let s = shadow.spread;
                        let rect = [x - s + shadow.x, y - s + shadow.y, w + 2.0 * s, h + 2.0 * s];
                        let sigma = shadow.blur / 2.0;
                        if let Some(mut inst) = self.local(SHADOW, rect, 3.0 * sigma + 1.0, IDENTITY_F32) {
                            // As the 2D canvas draws it: the box grown by the
                            // spread, its corners grown with it.
                            inst.radii = corner_radii(rect[2], rect[3], radius.map(|v| if v > 0.0 { v + s } else { 0.0 }));
                            inst.color = color(shadow.color, alpha);
                            inst.a = [sigma, 0.0, 0.0, 0.0];
                            // The fill drawn next hides what lies under it
                            // (culling, `craft_ui::render::cull`).
                            self.push(inst);
                        }
                    }
                }
                let radii = corner_radii(w, h, *radius);
                match background.as_ref().map(Background::as_exhaustive) {
                    Some(exhaustive::BackgroundRef::Solid(fill)) => {
                        if let Some(mut inst) = self.local(FILL, [x, y, w, h], 0.0, IDENTITY_F32) {
                            inst.radii = radii;
                            inst.color = color(*fill, alpha);
                            inst.a = [n, 0.0, 0.0, 0.0];
                            if inst.color[3] >= 1.0 {
                                // Coverage is exactly 1 a pixel inside its
                                // edges, past its corners' reach.
                                let reach = f64::from(radii.iter().fold(0.0f32, |m, r| m.max(*r))) * self.device_scale();
                                inst.opaque = self.inner_cross3([x, y, x + w, y + h].map(f64::from), reach, n);
                            }
                            if !self.fold_into_clear(&inst) {
                                self.push(inst);
                            }
                        }
                    }
                    Some(gradient) => {
                        let (params, stops) = match gradient {
                            exhaustive::BackgroundRef::Linear(angle, stops) => {
                                let a = f64::from(*angle).to_radians();
                                let (dx, dy) = (a.sin(), -a.cos());
                                let half = ((f64::from(w) * dx).abs() + (f64::from(h) * dy).abs()) / 2.0;
                                let (cx, cy) = (f64::from(x + w / 2.0), f64::from(y + h / 2.0));
                                ([f32::from_bits(0), (cx - dx * half) as f32, (cy - dy * half) as f32, (cx + dx * half) as f32], ((cy + dy * half) as f32, stops))
                            }
                            exhaustive::BackgroundRef::Radial(center, stops) => {
                                let (cx, cy) = (x + w * center[0], y + h * center[1]);
                                let reach = [(x, y), (x + w, y), (x, y + h), (x + w, y + h)].iter().map(|(px, py)| (px - cx).hypot(py - cy)).fold(0.0f32, f32::max);
                                ([f32::from_bits(1), cx, cy, reach], (0.0, stops))
                            }
                            exhaustive::BackgroundRef::Conic(from, center, stops) => {
                                let start = (from - 90.0).to_radians();
                                ([f32::from_bits(2), start, x + w * center[0], y + h * center[1]], (0.0, stops))
                            }
                            exhaustive::BackgroundRef::Solid(_) => unreachable!(),
                        };
                        let (extra, stops) = stops;
                        let (first, count) = self.stops(stops);
                        if let Some(mut inst) = self.local(GRADIENT, [x, y, w, h], 0.0, IDENTITY_F32) {
                            inst.radii = radii;
                            inst.color = [0.0, 0.0, 0.0, alpha.clamp(0.0, 1.0)];
                            inst.a = params;
                            inst.b = [extra, f32::from_bits(first), f32::from_bits(count), 0.0];
                            inst.c = [n, 0.0, 0.0, 0.0];
                            self.push(inst);
                        }
                    }
                    None => {}
                }
                // Inset shadows, inside the shape.
                if w > 0.0 && h > 0.0 {
                    for shadow in shadows.iter().rev().filter(|s| s.inset) {
                        let s = shadow.spread;
                        let inner = [x + s + shadow.x, y + s + shadow.y, (w - 2.0 * s).max(0.0), (h - 2.0 * s).max(0.0)];
                        if let Some(mut inst) = self.local(INSET, [x, y, w, h], 0.0, IDENTITY_F32) {
                            inst.radii = radii;
                            inst.color = color(shadow.color, alpha);
                            inst.a = inner;
                            inst.b = corner_radii(inner[2], inner[3], radius.map(|v| v - s));
                            inst.c = [shadow.blur / 2.0, n, 0.0, 0.0];
                            self.push(inst);
                        }
                    }
                }
                // Borders: one stroked outline when all sides match, else a
                // rectangle per side (top, bottom, left, right), as the canvas.
                if border.iter().any(|b| *b > 0.0) {
                    let uniform = border.iter().all(|b| *b == border[0]) && border_color.iter().all(|c| *c == border_color[0]);
                    if uniform {
                        let width = border[0];
                        let half = width / 2.0;
                        let path = [x + half, y + half, w - width, h - width];
                        if let Some(mut inst) = self.local(BORDER, path, half + 1.0, IDENTITY_F32) {
                            inst.radii = corner_radii(path[2], path[3], radius.map(|v| v - half));
                            inst.color = color(border_color[0], alpha);
                            inst.a = [width, if *dashed { 1.0 } else { 0.0 }, n, 0.0];
                            // Inside the inner edge, past its corners'
                            // reach, the outline's coverage is exactly zero
                            // (outer and inner coverage both exactly 1).
                            let inner_radius = radius.iter().fold(0.0f32, |m, r| m.max(*r)) - width;
                            let reach = f64::from(inner_radius.max(0.0)) * self.device_scale();
                            inst.zero = self.inner_cross([x + width, y + width, x + w - width, y + h - width].map(f64::from), reach);
                            self.push(inst);
                        }
                    } else {
                        let [t, r, b, l] = *border;
                        let sides = [
                            (t, border_color[0], [x, y, w, t]),
                            (b, border_color[2], [x, y + h - b, w, b]),
                            (l, border_color[3], [x, y, l, h]),
                            (r, border_color[1], [x + w - r, y, r, h]),
                        ];
                        for (width, side, rect) in sides {
                            if width > 0.0 {
                                if let Some(mut inst) = self.local(FILL, rect, 0.0, IDENTITY_F32) {
                                    inst.color = color(side, alpha);
                                    self.push(inst);
                                }
                            }
                        }
                    }
                }
            }
            exhaustive::PaintOpRef::Glyphs { font, size, color: ink, skew, opacity, start, end } => {
                let glyphs = &self.scene.glyphs;
                let ink = color(*ink, *opacity);
                let s = f64::from(*size);
                for g in *start as usize..(*end as usize).min(glyphs.ids.len()) {
                    let id = glyphs.ids[g];
                    let glyph = &mut *self.glyph;
                    let Some(entry) = self.outlines.glyph(*font, id, || glyph(*font, id)) else { continue };
                    // Ems with y up to pixels with y down, slanted by `skew`.
                    let place = [s, 0.0, f64::from(*skew) * s, -s, f64::from(glyphs.x[g]), f64::from(glyphs.y[g])];
                    self.outline_instance(FILL_PATH, entry, place, ink, 0.0, true);
                }
            }
            exhaustive::PaintOpRef::Path { bounds, view, commands, fill, stroke, opacity } => {
                let sx = if view.0 > 0.0 { bounds.width / view.0 } else { 1.0 };
                let sy = if view.1 > 0.0 { bounds.height / view.1 } else { 1.0 };
                let place = [f64::from(sx), 0.0, 0.0, f64::from(sy), f64::from(bounds.x), f64::from(bounds.y)];
                if let Some(fill) = fill {
                    if let Some(entry) = self.outlines.path(commands, *view, true) {
                        self.outline_instance(FILL_PATH, entry, place, color(*fill, *opacity), 0.0, false);
                    }
                }
                if let Some((line, width)) = stroke {
                    if let Some(entry) = self.outlines.path(commands, *view, false) {
                        self.outline_instance(STROKE_PATH, entry, place, color(*line, *opacity), width / sx / 2.0, false);
                    }
                }
            }
            exhaustive::PaintOpRef::Icon { bounds, data, color: ink, stroke_width, fill, opacity } => {
                let scale = f64::from(bounds.width.min(bounds.height)) / 24.0;
                let place = [scale, 0.0, 0.0, scale, f64::from(bounds.x), f64::from(bounds.y)];
                if let Some(entry) = self.outlines.icon(data, *fill) {
                    let (kind, radius) = if *fill { (FILL_PATH, 0.0) } else { (STROKE_PATH, stroke_width / 2.0) };
                    self.outline_instance(kind, entry, place, color(*ink, *opacity), radius, false);
                }
            }
            exhaustive::PaintOpRef::Image { bounds, image, opacity } => {
                let rect = [bounds.x, bounds.y, bounds.width, bounds.height];
                if bounds.width > 0.0 && bounds.height > 0.0
                    && let Some(mut inst) = self.local(IMAGE, rect, 0.0, IDENTITY_F32)
                {
                    inst.color = [1.0, 1.0, 1.0, self.own(*opacity)];
                    let (clip, clip_bounds) = (self.clip, self.clip_bounds);
                    self.push_with(inst, false, IMAGE_SOURCE | *image, clip, clip_bounds);
                }
            }
            exhaustive::PaintOpRef::PushClip { bounds, radius, corners } => {
                let rect = [bounds.x, bounds.y, bounds.width, bounds.height];
                let m = self.device(IDENTITY);
                let previous = (self.clip, self.clip_bounds);
                self.groups.push(Group::Clip { clip: previous.0, clip_bounds: previous.1, clip_full: self.clip_full });
                let reach = f64::from(radius.iter().fold(0.0f32, |m, r| m.max(*r))) * self.device_scale() + 2.0;
                let [x, y, w, h] = rect.map(f64::from);
                self.clip_full = match self.device_inner([x, y, x + w, y + h], reach) {
                    Some(inner) => intersect(self.clip_full, inner),
                    None => [0.0; 4],
                };
                if let Some(inverse) = invert(m) {
                    let index = (self.frame.clips.len() / CLIP_STRIDE) as u32;
                    self.frame.clips.extend(inverse.map(|v| v as f32));
                    self.frame.clips.extend_from_slice(&rect);
                    self.frame.clips.extend_from_slice(&corner_radii(rect[2], rect[3], *radius));
                    self.frame.clips.push(f32::from_bits(previous.0));
                    // Its corners' superellipse exponent (`corner_n`).
                    self.frame.clips.push(gpu_corners(*corners));
                    let (sx, sy) = self.moved();
                    self.frame.clips.extend_from_slice(&[sx as f32, sy as f32, 0.0, 0.0]);
                    let [x, y, w, h] = rect.map(f64::from);
                    self.clip = index;
                    self.clip_bounds = intersect(previous.1, self.shifted(device_bounds(m, [x, y, x + w, y + h])));
                }
            }
            exhaustive::PaintOpRef::PushTransform { matrix } => {
                self.groups.push(Group::Transform { matrix: self.matrix });
                self.matrix = compose(self.matrix, matrix.map(f64::from));
            }
            exhaustive::PaintOpRef::PushLayer { opacity } => {
                let alpha = opacity.clamp(0.0, 1.0);
                let id = self.frame.layers.len() as u32;
                self.frame.layers.push([0; 4]);
                let (target, clip, clip_bounds, clip_full, outer) = (self.target, self.clip, self.clip_bounds, self.clip_full, self.layer_alpha);
                self.target = id + 1;
                // The layer starts clear (its texture is cleared when its
                // pass begins), with no clip: its members carry the clips
                // opened inside it, its composite the ones outside.
                self.clip = NONE;
                self.clip_bounds = self.scissor_f;
                self.clip_full = EVERYWHERE;
                let first = self.frame.instances.len() / STRIDE;
                self.groups.push(Group::Layer { target, clip, clip_bounds, clip_full, alpha, outer, id, first });
                self.layer_alpha *= alpha;
            }
            exhaustive::PaintOpRef::Shift { x, y } => self.shift = (f64::from(*x), f64::from(*y)),
            exhaustive::PaintOpRef::PopClip => match self.groups.pop() {
                Some(Group::Clip { clip, clip_bounds, clip_full }) => {
                    self.clip = clip;
                    self.clip_bounds = clip_bounds;
                    self.clip_full = clip_full;
                }
                Some(Group::Transform { matrix }) => self.matrix = matrix,
                Some(Group::Layer { target, clip, clip_bounds, clip_full, alpha, outer, id, first }) => {
                    let own = self.target;
                    self.target = target;
                    self.clip = clip;
                    self.clip_bounds = clip_bounds;
                    self.clip_full = clip_full;
                    self.layer_alpha = outer;
                    // The layer holds only where its members drew (a fading
                    // dialog is small; the damage may be the whole canvas).
                    self.frame.order.push(id);
                    if let Some(b) = self.members_bounds(first) {
                        let rect = b.map(|v| v.max(0.0) as u32);
                        self.frame.layers[id as usize] = rect;
                        let mut composite = self.device_rect(COMPOSITE, [0.0, 0.0, 0.0, alpha]);
                        composite.bounds = rect.map(f64::from);
                        composite.a = [rect[0] as f32, rect[1] as f32, 0.0, 0.0];
                        self.push_with(composite, false, own, clip, clip_bounds);
                    }
                }
                None => {}
            },
        }
    }

    /// The union of the bounds of instances `first..` (all drawn into the
    /// layer being closed, or into layers inside it).
    fn members_bounds(&self, first: usize) -> Option<[f32; 4]> {
        let mut out: Option<[f32; 4]> = None;
        for b in self.frame.instances[first * STRIDE..].chunks(STRIDE) {
            let b = [b[0], b[1], b[2], b[3]];
            out = Some(match out {
                None => b,
                Some(o) => [o[0].min(b[0]), o[1].min(b[1]), o[2].max(b[2]), o[3].max(b[3])],
            });
        }
        out
    }

    fn outline_instance(&mut self, kind: u32, entry: crate::outlines::Entry, place: Affine, ink: [f32; 4], radius: f32, glyph: bool) {
        let m = self.device(place);

        let [x0, y0, x1, y1] = entry.bounds.map(f64::from);
        let g = f64::from(radius);
        let bounds = self.shifted(device_bounds(m, [x0 - g, y0 - g, x1 + g, y1 + g]));
        let (sx, sy) = self.moved();
        // Normalize before narrowing to f32. Moving by whole pixels keeps
        // the identical map for direct rasterization and cached coverage.
        // Store full bounds before scissoring, even for a one-pixel repaint.
        let mut local = m;
        let mut shift = [sx as f32, sy as f32];
        let mut rect = [0.0; 4];
        if glyph {
            let x = bounds[0].floor();
            let y = bounds[1].floor();
            local[4] -= x - sx;
            local[5] -= y - sy;
            shift = [x as f32, y as f32];
            rect = [shift[0], shift[1], (bounds[2].ceil() - x) as f32, (bounds[3].ceil() - y) as f32];
        }
        let Some(inverse) = invert(local) else { return };
        let inst = Inst {
            kind,
            bounds,
            inverse,
            color: ink,
            rect,
            radii: [0.0; 4],
            a: [f32::from_bits(entry.offset), radius, 0.0, 0.0],
            b: [0.0; 4],
            c: [0.0; 4],
            shift,
            opaque: [NOWHERE; 3],
            zero: [NOWHERE; 2],
        };
        self.push(inst);
    }
}

const IDENTITY_F32: Affine = IDENTITY;

/// Encode `passes` (each a device rectangle and the operations meeting it)
/// for a `size` target at `dpr` device pixels per logical pixel.
pub(crate) fn encode(
    passes: &[(IRect, &Scene)], background: Rgba, size: (u32, u32), dpr: f32, outlines: &mut Outlines,
    glyph: &mut dyn FnMut(FontKey, u32) -> Vec<f32>,
) -> Frame {
    encode_at(passes, background, size, (0, 0), dpr, true, outlines, glyph)
}

/// `encode` into a target that holds device pixels `origin` to `origin +
/// size` (a layer's tile); coordinates stay the scene's own.
/// Without `clear`, a pass draws over what its rectangle holds (a settled
/// overlay's rim, drawn onto the composited canvas).
#[allow(clippy::too_many_arguments)]
pub(crate) fn encode_at(
    passes: &[(IRect, &Scene)], background: Rgba, size: (u32, u32), origin: (u32, u32), dpr: f32, clear: bool, outlines: &mut Outlines,
    glyph: &mut dyn FnMut(FontKey, u32) -> Vec<f32>,
) -> Frame {
    let mut frame = Frame::default();
    let (ox, oy) = (origin.0 as i32, origin.1 as i32);
    for (index, (rect, scene)) in passes.iter().enumerate() {
        let x0 = rect.x0.clamp(ox, ox + size.0 as i32) as u32;
        let y0 = rect.y0.clamp(oy, oy + size.1 as i32) as u32;
        let x1 = rect.x1.clamp(ox, ox + size.0 as i32) as u32;
        let y1 = rect.y1.clamp(oy, oy + size.1 as i32) as u32;
        if x1 <= x0 || y1 <= y0 {
            continue;
        }
        let scissor = [x0, y0, x1, y1];
        let scissor_f = scissor.map(f64::from);
        frame.pass_starts.push(frame.instances.len() / STRIDE);
        let mut pass = Pass {
            frame: &mut frame,
            outlines,
            glyph,
            scene,
            scissor,
            scissor_f,
            dpr: f64::from(dpr),
            matrix: IDENTITY,
            target: 0,
            clip: NONE,
            clip_bounds: scissor_f,
            clip_full: EVERYWHERE,
            layer_alpha: 1.0,
            groups: Vec::new(),
            shift: (0.0, 0.0),
        };
        if !clear {
            // Over what is there.
        } else if index == 0 && scissor == [origin.0, origin.1, origin.0 + size.0, origin.1 + size.1] {
            // The whole target: clear it as the pass begins, so its old
            // pixels are neither loaded nor shaded over.
            pass.frame.clear = Some([background.r, background.g, background.b, background.a]);
        } else {
            let clear = pass.device_rect(FILL, [background.r, background.g, background.b, background.a]);
            pass.push_with(clear, true, NONE, NONE, scissor_f);
        }
        for op in &scene.ops {
            pass.op(op);
        }
    }
    if CULLING.load(Ordering::Relaxed) {
        cull_frame(&mut frame);
    }
    frame
}

/// Replace each instance by the pieces of it that can still change a pixel
/// (`craft_ui::render::cull::cull`, verified: per pass and target, in order, each
/// piece within the instance, the pieces disjoint, and every pixel left out
/// one the instance leaves alone or a later one writes opaquely), and
/// rebuild the draw runs around them.
fn cull_frame(frame: &mut Frame) {
    let n = frame.instances.len() / STRIDE;
    if n == 0 || frame.meta.len() != n {
        return;
    }
    // Each instance's run: target, scissor, pipeline, source.
    let mut keys = vec![None; n];
    for d in &frame.draws {
        for i in d.first..d.first + d.count {
            keys[i as usize] = Some((d.target, d.scissor, d.replace, d.source, d.path));
        }
    }
    // Each instance's pieces: `all[ranges[i].0..ranges[i].1]`.
    let mut all: Vec<IRect> = Vec::with_capacity(n * 2);
    let mut ranges: Vec<(usize, usize)> = vec![(0, 0); n];
    let mut ends = frame.pass_starts.clone();
    ends.push(n);
    let (mut draws, mut pieces, mut start, mut end) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for pass in 0..frame.pass_starts.len() {
        let (a, b) = (ends[pass], ends[pass + 1]);
        let mut targets: Vec<u32> = (a..b).filter_map(|i| keys[i].map(|k| k.0)).collect();
        targets.sort_unstable();
        targets.dedup();
        let mut members = Vec::new();
        for t in targets {
            members.clear();
            members.extend((a..b).filter(|&i| keys[i].is_some_and(|k| k.0 == t)));
            draws.clear();
            draws.extend(members.iter().map(|&i| frame.meta[i]));
            cull::cull::<craft_ui::memory::RustVec>(&draws, &mut pieces, &mut start, &mut end);
            for (m, &i) in members.iter().enumerate() {
                let at = all.len();
                all.extend_from_slice(&pieces[start[m]..end[m]]);
                ranges[i] = (at, all.len());
            }
        }
    }
    let old = core::mem::take(&mut frame.instances);
    frame.draws.clear();
    let (mut rest, mut next) = (Vec::new(), Vec::new());
    let mut parts: Vec<(IRect, bool)> = Vec::new();
    for i in 0..n {
        let Some((target, scissor, replace, source, path)) = keys[i] else { continue };
        // An opaque fill's pixels inside its opaque rectangles write its
        // color whatever lies below, so blending them changes nothing: they
        // draw with blending off, which lets a tiled GPU drop what they
        // hide and skips reading the target. Its other pixels blend.
        let m = frame.meta[i];
        let opaque = [m.opaque0, m.opaque1, m.opaque2];
        let solid = !replace && !path && source == NONE && old[i * STRIDE + 10].to_bits() == FILL && opaque.iter().any(|r| !craft_ui::render::damage::is_empty(r));
        parts.clear();
        for piece in &all[ranges[i].0..ranges[i].1] {
            if !solid {
                parts.push((*piece, replace));
                continue;
            }
            // Disjoint: each opaque rectangle takes what the earlier ones
            // left (`cull::cut_away`, verified), the rest blends.
            rest.clear();
            rest.push(*piece);
            for o in opaque.iter().filter(|r| !craft_ui::render::damage::is_empty(r)) {
                for r in &rest {
                    let inside = craft_ui::render::damage::intersection(r, o);
                    if !craft_ui::render::damage::is_empty(&inside) {
                        parts.push((inside, true));
                    }
                }
                cull::cut_away::<craft_ui::memory::RustVec>(&rest, o, &mut next);
                core::mem::swap(&mut rest, &mut next);
            }
            parts.extend(rest.iter().map(|r| (*r, false)));
        }
        for &(piece, replace) in &parts {
            let piece = &piece;
            let first = (frame.instances.len() / STRIDE) as u32;
            frame.instances.extend_from_slice(&old[i * STRIDE..(i + 1) * STRIDE]);
            frame.instances[first as usize * STRIDE..][..4].copy_from_slice(&[piece.x0 as f32, piece.y0 as f32, piece.x1 as f32, piece.y1 as f32]);
            let same = frame.draws.last().is_some_and(|d| d.target == target && d.scissor == scissor && d.replace == replace && d.source == source && d.path == path && d.first + d.count == first);
            if !same {
                frame.draws.push(Draw { target, scissor, first, count: 0, replace, source, path });
            }
            if let Some(d) = frame.draws.last_mut() {
                d.count += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_draw_stays_inside_its_pass() {
        // Damage confinement: each run's scissor is its pass's rectangle
        // within the target, and each instance's bounds lie inside it.
        let scene = Scene::default();
        let mut outlines = Outlines::default();
        let rect = IRect { x0: -5, y0: 10, x1: 50, y1: 900 };
        let frame = encode(&[(rect, &scene)], Rgba::WHITE, (40, 600), 2.0, &mut outlines, &mut |_, _| Vec::new());
        assert_eq!(frame.draws.len(), 1);
        assert_eq!(frame.draws[0].scissor, [0, 10, 40, 600]);
        assert_eq!((frame.draws[0].first, frame.draws[0].count), (0, 1), "the runs cover the instances from the first");
        let b = &frame.instances[..4];
        assert!(b[0] >= 0.0 && b[1] >= 10.0 && b[2] <= 40.0 && b[3] <= 600.0, "{b:?}");
    }
}
