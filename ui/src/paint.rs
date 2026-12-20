//! The scene a frame produces, in paint order: quads, rings, glyph runs,
//! paths, icons and clips. Renderers replay it: the canvas renderer on the
//! web (see `web`), and an SVG writer for tests and snapshots. Text arrives
//! shaped, as positioned glyphs that renderers fill from the font's outlines.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::style::{Rgba, Shadow, TextAlign};
use crate::text::{FontKey, GlyphPlanes, PlacedGlyph};
use alloc::rc::Rc;
use core::fmt::Write;

/// An axis-aligned rectangle in window coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Bounds {
    /// Left edge, in logical pixels.
    pub x: f32,
    /// Top edge, in logical pixels.
    pub y: f32,
    /// Width, in logical pixels.
    pub width: f32,
    /// Height, in logical pixels.
    pub height: f32,
}

impl Bounds {
    /// A rectangle at `x`, `y` with the given size.
    pub fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self { x, y, width, height }
    }

    /// The right edge.
    pub fn right(&self) -> f32 {
        self.x + self.width
    }

    /// The bottom edge.
    pub fn bottom(&self) -> f32 {
        self.y + self.height
    }

    /// Whether the point is inside (the right and bottom edges are outside).
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    /// The center point.
    pub fn center(&self) -> (f32, f32) {
        (self.x + self.width / 2.0, self.y + self.height / 2.0)
    }

    /// The overlap of both; empty if they do not meet.
    pub fn intersect(&self, other: &Bounds) -> Bounds {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        let right = self.right().min(other.right());
        let bottom = self.bottom().min(other.bottom());
        Bounds::new(x, y, (right - x).max(0.0), (bottom - y).max(0.0))
    }

    /// The smallest rectangle covering both.
    pub fn union(&self, other: &Bounds) -> Bounds {
        let x = self.x.min(other.x);
        let y = self.y.min(other.y);
        Bounds::new(x, y, self.right().max(other.right()) - x, self.bottom().max(other.bottom()) - y)
    }

    /// This rectangle shrunk by `amount` on every side, never below zero size.
    pub fn inset(&self, amount: f32) -> Bounds {
        Bounds::new(self.x + amount, self.y + amount, (self.width - 2.0 * amount).max(0.0), (self.height - 2.0 * amount).max(0.0))
    }
}

use crate::style::Background;
use crate::open_enum;

/// A path command in a canvas's own coordinates.
#[open_enum]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PathCommand {
    /// Start a new subpath at a point.
    MoveTo(f32, f32),
    /// A straight line to a point.
    LineTo(f32, f32),
    /// A quadratic curve: a control point, then the end point.
    QuadTo(f32, f32, f32, f32),
    /// A cubic curve: two control points, then the end point.
    CubicTo(f32, f32, f32, f32, f32, f32),
    /// An elliptical arc to a point, as SVG's `A`: radii, large-arc and sweep flags.
    ArcTo(f32, f32, bool, bool, f32, f32),
    /// A line back to the subpath's start, closing it.
    Close,
}

/// One paint operation.
#[open_enum]
#[derive(Clone, Debug, PartialEq)]
pub enum PaintOp {
    /// Draw what follows, up to the matching `PopClip`, through `matrix`
    /// (`[a, b, c, d, e, f]`: `x' = a x + c y + e`, `y' = b x + d y + f`, in
    /// logical pixels), composed with any open transform: a rotated subtree.
    PushTransform {
        /// The affine matrix `[a, b, c, d, e, f]`.
        matrix: [f32; 6],
    },
    /// A box: its background, borders (widths and colors top, right,
    /// bottom, left), corner radii, its corners' superellipse exponent
    /// (`corners`, 2 round: `Style::corners`) and box shadows (the first on
    /// top).
    Quad {
        /// Where the box is, in logical pixels.
        bounds: Bounds,
        /// Its fill, if any: a color or a gradient.
        background: Option<Background>,
        /// Border widths: top, right, bottom, left.
        border: [f32; 4],
        /// Border colors: top, right, bottom, left.
        border_color: [Rgba; 4],
        /// Whether the border is dashed.
        dashed: bool,
        /// Corner radii: top left, top right, bottom right, bottom left.
        radius: [f32; 4],
        /// The corners' superellipse exponent (2 is round).
        corners: f32,
        /// Box shadows, the first on top.
        shadows: Vec<Shadow>,
        /// Its opacity, 0 to 1, with its ancestors' folded in.
        opacity: f32,
    },
    /// Shaped glyphs `start..end` of [`Scene::glyphs`], with baseline
    /// positions, filled from `font`'s outlines at `size` pixels. `skew`
    /// slants them for a synthetic italic.
    Glyphs {
        /// The font the glyphs are from.
        font: FontKey,
        /// The font size, in pixels.
        size: f32,
        /// The glyphs' fill.
        color: Rgba,
        /// The slant of a synthetic italic (0 for none).
        skew: f32,
        /// Its opacity, 0 to 1, with its ancestors' folded in.
        opacity: f32,
        /// The first glyph, an index into `Scene::glyphs`.
        start: u32,
        /// One past the last glyph.
        end: u32,
    },
    /// A path drawn in `bounds`, its commands in a `view` × `view` box.
    Path {
        /// Where the path is drawn, in logical pixels.
        bounds: Bounds,
        /// The size of the box its commands are in, scaled to `bounds`.
        view: (f32, f32),
        /// The path's commands.
        commands: Vec<PathCommand>,
        /// Its fill color, if filled.
        fill: Option<Rgba>,
        /// Its stroke color and width, if stroked.
        stroke: Option<(Rgba, f32)>,
        /// Its opacity, 0 to 1, with its ancestors' folded in.
        opacity: f32,
    },
    /// An SVG icon: path data in a 24 × 24 box, stroked like Lucide icons.
    Icon {
        /// Where the icon is drawn, in logical pixels.
        bounds: Bounds,
        /// Its SVG path data, in a 24 × 24 box.
        data: &'static str,
        /// Its stroke (or fill) color.
        color: Rgba,
        /// Its stroke width, in the 24 × 24 box's units.
        stroke_width: f32,
        /// Whether it is filled rather than stroked.
        fill: bool,
        /// Its opacity, 0 to 1, with its ancestors' folded in.
        opacity: f32,
    },
    /// An image (`crate::image`) stretched over `bounds`. For an external
    /// surface the host draws its own pixels there; what is painted after
    /// covers it as usual.
    Image {
        /// Where the image is stretched, in logical pixels.
        bounds: Bounds,
        /// The image's handle (`crate::image`).
        image: u32,
        /// Its opacity, 0 to 1, with its ancestors' folded in.
        opacity: f32,
    },
    /// A clip on what follows, up to the `PopClip` closing it: `bounds`, rounded as a `Quad` is.
    PushClip {
        /// The clip's rectangle, in logical pixels.
        bounds: Bounds,
        /// Its corner radii, as a `Quad`'s.
        radius: [f32; 4],
        /// Its corners' superellipse exponent, as a `Quad`'s.
        corners: f32,
    },
    /// What follows, up to the `PopClip` closing it, is one group
    /// composited at `opacity`: its members' own opacities already include
    /// it (so the frame's damage logic needs nothing new), and a renderer
    /// draws each at its opacity over the open layers' and composites the
    /// group at this one.
    PushLayer {
        /// The group's opacity, 0 to 1.
        opacity: f32,
    },
    /// Closes the innermost open clip or layer.
    PopClip,
    /// What follows (up to the next `Shift`) lands `x`, `y` whole device
    /// pixels away from where its coordinates say: a scroll container's
    /// offset, kept apart from the operations so that a renderer can move
    /// them exactly (a pixel's coverage then depends only on where it is
    /// relative to the operation). A clip pushed under it moves with it.
    /// [`Scene::resolved`] folds it into the coordinates.
    Shift {
        /// Whole device pixels to the right.
        x: i32,
        /// Whole device pixels down.
        y: i32,
    },
}

/// `op` moved by `(dx, dy)` logical pixels.
pub(crate) fn translated(op: &PaintOp, dx: f32, dy: f32) -> PaintOp {
    let moved = |b: &Bounds| Bounds::new(b.x + dx, b.y + dy, b.width, b.height);
    match op {
        PaintOp::Quad { bounds, background, border, border_color, dashed, radius, corners, shadows, opacity } => PaintOp::Quad {
            corners: *corners,
            bounds: moved(bounds),
            background: background.clone(),
            border: *border,
            border_color: *border_color,
            dashed: *dashed,
            radius: *radius,
            shadows: shadows.clone(),
            opacity: *opacity,
        },
        PaintOp::Path { bounds, view, commands, fill, stroke, opacity } => {
            PaintOp::Path { bounds: moved(bounds), view: *view, commands: commands.clone(), fill: *fill, stroke: *stroke, opacity: *opacity }
        }
        PaintOp::Icon { bounds, data, color, stroke_width, fill, opacity } => PaintOp::Icon { bounds: moved(bounds), data, color: *color, stroke_width: *stroke_width, fill: *fill, opacity: *opacity },
        PaintOp::Image { bounds, image, opacity } => PaintOp::Image { bounds: moved(bounds), image: *image, opacity: *opacity },
        PaintOp::PushClip { bounds, radius, corners } => PaintOp::PushClip { bounds: moved(bounds), radius: *radius, corners: *corners },
        op => op.clone(),
    }
}

impl PaintOp {
    /// This operation as drawn inside open layers whose alpha multiplies to
    /// `layer` (in `(0, 1]`): its opacity without theirs, since compositing
    /// the group applies it.
    pub fn over_layer(&self, layer: f32) -> PaintOp {
        let rescale = |opacity: f32| (opacity / layer).min(1.0);
        let mut op = self.clone();
        match &mut op {
            PaintOp::Quad { opacity, .. } | PaintOp::Glyphs { opacity, .. } | PaintOp::Path { opacity, .. } | PaintOp::Icon { opacity, .. } | PaintOp::Image { opacity, .. } => *opacity = rescale(*opacity),
            PaintOp::PushClip { .. } | PaintOp::PushLayer { .. } | PaintOp::PushTransform { .. } | PaintOp::PopClip | PaintOp::Shift { .. } => {}
        }
        op
    }

    /// The operation's code on the frame wire (`crate::wire`, which the
    /// canvas host's decoder and the verified frame grammar share).
    pub fn wire_code(&self) -> u32 {
        match self {
            PaintOp::Quad { .. } => crate::wire::QUAD,
            PaintOp::Glyphs { .. } => crate::wire::GLYPHS,
            PaintOp::Path { .. } => crate::wire::PATH,
            PaintOp::Icon { .. } => crate::wire::ICON,
            PaintOp::Image { .. } => crate::wire::IMAGE,
            PaintOp::PushClip { .. } => crate::wire::PUSH_CLIP,
            PaintOp::PushLayer { .. } => crate::wire::PUSH_LAYER,
            PaintOp::PushTransform { .. } => crate::wire::PUSH_TRANSFORM,
            PaintOp::PopClip => crate::wire::POP_CLIP,
            PaintOp::Shift { .. } => crate::wire::SHIFT,
        }
    }
}

impl PathCommand {
    /// The command's code inside a `PATH` operation.
    pub fn wire_code(&self) -> u32 {
        match self {
            PathCommand::MoveTo(..) => 0,
            PathCommand::LineTo(..) => 1,
            PathCommand::QuadTo(..) => 2,
            PathCommand::CubicTo(..) => 3,
            PathCommand::Close => 4,
            PathCommand::ArcTo(..) => 5,
        }
    }
}

/// A frame's paint operations and the glyphs its glyph runs place.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    /// The paint operations, in paint order.
    pub ops: Vec<PaintOp>,
    /// The glyphs that the glyph runs in `ops` place.
    pub glyphs: GlyphPlanes,
}

impl Scene {
    /// Every color it draws with, in paint order: fills (a gradient's
    /// stops), visible borders, shadows, text, paths and icons. What a test
    /// checks a part's appearance against (`Check::Painted`).
    pub fn colors(&self) -> Vec<Rgba> {
        let mut out = Vec::new();
        for op in &self.ops {
            match op {
                PaintOp::Quad { background, border, border_color, shadows, .. } => {
                    match background {
                        Some(Background::Solid(c)) => out.push(*c),
                        Some(Background::Linear(_, stops) | Background::Radial(_, stops) | Background::Conic(_, _, stops)) => out.extend(stops.iter().map(|s| s.1)),
                        None => {}
                    }
                    out.extend(border.iter().zip(border_color).filter(|(w, _)| **w > 0.0).map(|(_, c)| *c));
                    out.extend(shadows.iter().map(|s| s.color));
                }
                PaintOp::Glyphs { color, .. } | PaintOp::Icon { color, .. } => out.push(*color),
                PaintOp::Path { fill, stroke, .. } => out.extend(fill.iter().copied().chain(stroke.map(|s| s.0))),
                _ => {}
            }
        }
        out
    }

    /// How many icons it draws.
    pub fn icons(&self) -> usize { self.ops.iter().filter(|op| matches!(op, PaintOp::Icon { .. })).count() }

    /// This scene with its `Shift`s folded into the coordinates (at `scale`
    /// device pixels per logical pixel): every operation where it lands, in
    /// logical pixels, and no `Shift`. The 2D canvas draws these.
    pub fn resolved(&self, scale: f32) -> Scene {
        if !self.ops.iter().any(|op| matches!(op, PaintOp::Shift { .. })) {
            return self.clone();
        }
        let mut out = Scene { ops: Vec::with_capacity(self.ops.len()), glyphs: GlyphPlanes::default() };
        let (mut dx, mut dy) = (0.0f32, 0.0f32);
        for op in &self.ops {
            match *op {
                PaintOp::Shift { x, y } => (dx, dy) = (x as f32 / scale, y as f32 / scale),
                PaintOp::Glyphs { font, size, color, skew, opacity, start, end } => {
                    let base = out.glyphs.len() as u32;
                    let (s, e) = (start as usize, end as usize);
                    out.glyphs.ids.extend_from_slice(&self.glyphs.ids[s..e]);
                    crate::simd::extend_offset(&mut out.glyphs.x, &self.glyphs.x[s..e], dx);
                    crate::simd::extend_offset(&mut out.glyphs.y, &self.glyphs.y[s..e], dy);
                    out.ops.push(PaintOp::Glyphs { font, size, color, skew, opacity, start: base, end: base + (end - start) });
                }
                ref op => out.ops.push(if dx == 0.0 && dy == 0.0 { op.clone() } else { translated(op, dx, dy) }),
            }
        }
        out
    }

    /// The number of paint operations.
    pub fn len(&self) -> usize {
        self.ops.len()
    }

    /// Whether there are no paint operations.
    pub fn is_empty(&self) -> bool {
        self.ops.is_empty()
    }

    /// The paint operations, in paint order.
    pub fn iter(&self) -> core::slice::Iter<'_, PaintOp> {
        self.ops.iter()
    }

    /// The glyphs of a glyph run.
    pub fn glyphs_of(&self, start: u32, end: u32) -> impl Iterator<Item = PlacedGlyph> + '_ {
        (start as usize..end as usize).map(|index| self.glyphs.get(index))
    }
}

/// Paint commands for a canvas element, in its local coordinates.
#[derive(Default, Clone, Debug, PartialEq)]
pub struct Canvas {
    pub(crate) ops: Vec<CanvasOp>,
    path: Vec<PathCommand>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum CanvasOp {
    Path { commands: Vec<PathCommand>, fill: Option<Rgba>, stroke: Option<(Rgba, f32)> },
    Text { x: f32, y: f32, text: String, size: f32, color: Rgba, align: TextAlign },
    /// A recorded frame, its corner at `x`, `y`, scaled by `scale`.
    Scene { scene: Rc<Scene>, x: f32, y: f32, scale: f32 },
}

impl Canvas {
    /// Start a new subpath at a point.
    pub fn move_to(&mut self, x: f32, y: f32) -> &mut Self {
        self.path.push(PathCommand::MoveTo(x, y));
        self
    }

    /// Add a straight line to a point.
    pub fn line_to(&mut self, x: f32, y: f32) -> &mut Self {
        self.path.push(PathCommand::LineTo(x, y));
        self
    }

    /// Add a quadratic curve to `x`, `y` with control point `cx`, `cy`.
    pub fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) -> &mut Self {
        self.path.push(PathCommand::QuadTo(cx, cy, x, y));
        self
    }

    /// Add a cubic curve to `x`, `y` with two control points.
    pub fn cubic_to(&mut self, c1x: f32, c1y: f32, c2x: f32, c2y: f32, x: f32, y: f32) -> &mut Self {
        self.path.push(PathCommand::CubicTo(c1x, c1y, c2x, c2y, x, y));
        self
    }

    /// Add an elliptical arc to a point, as SVG's `A`: radii, large-arc and sweep flags.
    pub fn arc_to(&mut self, rx: f32, ry: f32, large: bool, sweep: bool, x: f32, y: f32) -> &mut Self {
        self.path.push(PathCommand::ArcTo(rx, ry, large, sweep, x, y));
        self
    }

    /// Close the current subpath with a line back to its start.
    pub fn close(&mut self) -> &mut Self {
        self.path.push(PathCommand::Close);
        self
    }

    /// Add a rectangle to the current path.
    pub fn rect(&mut self, x: f32, y: f32, width: f32, height: f32) -> &mut Self {
        self.move_to(x, y).line_to(x + width, y).line_to(x + width, y + height).line_to(x, y + height).close()
    }

    /// Add a circle to the current path.
    pub fn circle(&mut self, cx: f32, cy: f32, r: f32) -> &mut Self {
        self.move_to(cx + r, cy).arc_to(r, r, false, true, cx - r, cy).arc_to(r, r, false, true, cx + r, cy).close()
    }

    /// Fill the current path and start a new one.
    pub fn fill(&mut self, color: Rgba) -> &mut Self {
        let commands = core::mem::take(&mut self.path);
        self.ops.push(CanvasOp::Path { commands, fill: Some(color), stroke: None });
        self
    }

    /// Stroke the current path and start a new one.
    pub fn stroke(&mut self, color: Rgba, width: f32) -> &mut Self {
        let commands = core::mem::take(&mut self.path);
        self.ops.push(CanvasOp::Path { commands, fill: None, stroke: Some((color, width)) });
        self
    }

    /// Draw a recorded frame (`Harness::paint`, a `trace` step's) with its
    /// corner at `x`, `y`, scaled by `scale`: a test's window, inset.
    pub fn scene(&mut self, scene: Rc<Scene>, x: f32, y: f32, scale: f32) -> &mut Self {
        self.ops.push(CanvasOp::Scene { scene, x, y, scale });
        self
    }

    /// Draw a line of text with its baseline at `y`.
    pub fn text(&mut self, x: f32, y: f32, text: impl Into<String>, size: f32, color: Rgba, align: TextAlign) -> &mut Self {
        self.ops.push(CanvasOp::Text { x, y, text: text.into(), size, color, align });
        self
    }
}

fn color_attr(color: Rgba) -> String {
    if color.a >= 0.999 {
        color.hex()
    } else {
        format!("{}\" fill-opacity=\"{:.3}", color.hex(), color.a)
    }
}

fn stroke_attr(color: Rgba, width: f32) -> String {
    let mut out = format!("stroke=\"{}\" stroke-width=\"{width}\"", color.hex());
    if color.a < 0.999 {
        let _ = write!(out, " stroke-opacity=\"{:.3}\"", color.a);
    }
    out
}

/// The corner radii (top-left, top-right, bottom-right, bottom-left) a box
/// `width` × `height` asking for `radius` is drawn with: each between none
/// and half the box's shorter side (so `rounded_full` is a pill or a
/// circle). The one definition of a box's shape: painting emits radii
/// through it (boxes, outlines, clips, through transforms), every renderer
/// draws them as given, and hit testing tests the same shape
/// (`within_corners`). Applying it again changes nothing. (CSS instead
/// shrinks every radius by one factor when two corners along a side ask
/// for more than the side; that differs only when a corner asks for more
/// than half the shorter side while its neighbors ask for less. The GPU
/// shader's corner test relies on no corner passing the middle.)
pub fn corner_radii(width: f32, height: f32, radius: [f32; 4]) -> [f32; 4] {
    let most = width.min(height) / 2.0;
    // `!(r > 0)` also turns NaN into no radius.
    radius.map(|r| if r > 0.0 { if r < most { r } else { most.max(0.0) } } else { 0.0 })
}

/// Whether `(x, y)` is inside the corners of the box `[x, y, width,
/// height]` with corner radii `radii` (from `corner_radii`): in each
/// corner's square (`radius` on a side), within that corner's circle.
/// Points in no corner's square are left to the rectangle. The GPU
/// shader's `rrect_cover` draws the same shape (`gpu/src/shader.wgsl`).
pub fn within_corners(rect: [f32; 4], radii: [f32; 4], x: f32, y: f32) -> bool {
    within_shape(rect, radii, 2.0, x, y)
}

/// `within_corners` for corners of superellipse exponent `corners`
/// (`Style::corners`).
pub fn within_shape(rect: [f32; 4], radii: [f32; 4], corners: f32, x: f32, y: f32) -> bool {
    crate::shape::Shape { rect, radii, corners: crate::shape::exponent(corners) }.within_corners(x, y)
}

/// An SVG path for a rectangle with corner radii (top-left, top-right,
/// bottom-right, bottom-left) and corners of superellipse exponent
/// `corners` (2 round: arcs; otherwise points on each corner's curve).
/// The points on a box's superellipse corners, clockwise from the top
/// left's end on the top side: each corner's curve `|x/r|ⁿ + |y/r|ⁿ = 1`
/// sampled in `steps` pieces (the canvas and SVG renderers draw them as
/// lines; the GPU computes the curve itself).
pub(crate) fn superellipse_points(b: &Bounds, radii: [f32; 4], n: f32, steps: usize) -> Vec<(f32, f32)> {
    let mut points = Vec::with_capacity(4 * (steps + 1));
    let (x, y, r, bt) = (b.x, b.y, b.right(), b.bottom());
    // Corner centres and the quadrant each corner's curve sweeps.
    let corners = [(r - radii[1], y + radii[1], radii[1], 1.0f32, -1.0f32, true), (r - radii[2], bt - radii[2], radii[2], 1.0, 1.0, false),
        (x + radii[3], bt - radii[3], radii[3], -1.0, 1.0, true), (x + radii[0], y + radii[0], radii[0], -1.0, -1.0, false)];
    let n = crate::shape::exponent(n);
    // A corner's curve from one side to the next, `(u, v)` outward from its
    // centre: on the unit curve for angles 0..π/2 when convex; mirrored
    // about the box's corner when concave (`Shape::corners`), `(1 − b,
    // 1 − a)` for a point `(a, b)` of the convex curve of exponent `1/n`;
    // through its centre for a notch.
    let curve: Vec<(f32, f32)> = if n > 0.0 {
        let (power, concave) = if n >= 1.0 { (2.0 / n, false) } else { (2.0 * n, true) };
        (0..=steps).map(|i| {
            let t = core::f32::consts::FRAC_PI_2 * i as f32 / steps as f32;
            let (a, b) = (libm::powf(libm::cosf(t).abs(), power), libm::powf(libm::sinf(t).abs(), power));
            if concave { (1.0 - b, 1.0 - a) } else { (a, b) }
        }).collect()
    } else {
        Vec::from([(1.0, 0.0), (0.0, 0.0), (0.0, 1.0)])
    };
    for (cx, cy, rad, sx, sy, from_top) in corners {
        for &(u, v) in &curve {
            // Clockwise: top right from the top side, then the right side, …
            let (px, py) = if from_top { (v, u) } else { (u, v) };
            points.push((cx + sx * rad * px, cy + sy * rad * py));
        }
    }
    points
}

fn superellipse_path(b: &Bounds, radii: [f32; 4], n: f32) -> String {
    let points = superellipse_points(b, radii, n, 24);
    let mut d = String::new();
    for (i, (px, py)) in points.iter().enumerate() {
        let _ = write!(d, "{}{px:.2},{py:.2} ", if i == 0 { "M" } else { "L" });
    }
    d.push('Z');
    d
}

fn rounded_rect_path(b: &Bounds, radius: [f32; 4], corners: f32) -> String {
    if corners != 2.0 {
        return superellipse_path(b, corner_radii(b.width, b.height, radius), crate::shape::exponent(corners));
    }
    let [tl, tr, br, bl] = corner_radii(b.width, b.height, radius);
    let (x, y, r, bt) = (b.x, b.y, b.right(), b.bottom());
    format!(
        "M{:.2},{:.2} H{:.2} A{tr:.2},{tr:.2} 0 0 1 {:.2},{:.2} V{:.2} A{br:.2},{br:.2} 0 0 1 {:.2},{:.2} H{:.2} A{bl:.2},{bl:.2} 0 0 1 {:.2},{:.2} V{:.2} A{tl:.2},{tl:.2} 0 0 1 {:.2},{:.2} Z",
        x + tl,
        y,
        r - tr,
        r,
        y + tr,
        bt - br,
        r - br,
        bt,
        x + bl,
        x,
        bt - bl,
        y + tl,
        x + tl,
        y
    )
}

fn path_data(commands: &[PathCommand], scale_x: f32, scale_y: f32, dx: f32, dy: f32) -> String {
    let mut out = String::new();
    let p = |x: f32, y: f32| (dx + x * scale_x, dy + y * scale_y);
    for command in commands {
        match *command {
            PathCommand::MoveTo(x, y) => {
                let (x, y) = p(x, y);
                let _ = write!(out, "M{x:.2},{y:.2} ");
            }
            PathCommand::LineTo(x, y) => {
                let (x, y) = p(x, y);
                let _ = write!(out, "L{x:.2},{y:.2} ");
            }
            PathCommand::QuadTo(cx, cy, x, y) => {
                let (cx, cy) = p(cx, cy);
                let (x, y) = p(x, y);
                let _ = write!(out, "Q{cx:.2},{cy:.2} {x:.2},{y:.2} ");
            }
            PathCommand::CubicTo(ax, ay, bx, by, x, y) => {
                let (ax, ay) = p(ax, ay);
                let (bx, by) = p(bx, by);
                let (x, y) = p(x, y);
                let _ = write!(out, "C{ax:.2},{ay:.2} {bx:.2},{by:.2} {x:.2},{y:.2} ");
            }
            PathCommand::ArcTo(rx, ry, large, sweep, x, y) => {
                let (x, y) = p(x, y);
                let _ = write!(out, "A{:.2},{:.2} 0 {} {} {x:.2},{y:.2} ", rx * scale_x, ry * scale_y, u8::from(large), u8::from(sweep));
            }
            PathCommand::Close => out.push_str("Z "),
        }
    }
    out
}

/// SVG path data for a glyph outline in ems, y up (see
/// [`crate::text`]'s outline encoding).
fn outline_path(outline: &[f32]) -> String {
    let mut out = String::new();
    let mut i = 0;
    while i < outline.len() {
        let v = &outline[i..];
        match v[0] as u8 {
            0 => {
                let _ = write!(out, "M{:.4} {:.4}", v[1], v[2]);
                i += 3;
            }
            1 => {
                let _ = write!(out, "L{:.4} {:.4}", v[1], v[2]);
                i += 3;
            }
            2 => {
                let _ = write!(out, "Q{:.4} {:.4} {:.4} {:.4}", v[1], v[2], v[3], v[4]);
                i += 5;
            }
            3 => {
                let _ = write!(out, "C{:.4} {:.4} {:.4} {:.4} {:.4} {:.4}", v[1], v[2], v[3], v[4], v[5], v[6]);
                i += 7;
            }
            _ => {
                out.push('Z');
                i += 1;
            }
        }
    }
    out
}

/// An SVG document being written, as a [`Backend`]: clips, transforms and
/// layers become groups; a layer's members are drawn at their opacity
/// over its own, which its `<g opacity>` adds back.
struct Svg<'o> {
    defs: String,
    body: String,
    next_id: usize,
    groups: usize,
    glyph_defs: hashbrown::HashSet<(FontKey, u32)>,
    outline: &'o mut dyn FnMut(FontKey, u32) -> Rc<[f32]>,
}

impl Backend for Svg<'_> {
    fn draw(&mut self, op: &PaintOp, planes: &GlyphPlanes, _: &Open) {
        let Svg { defs, body, next_id, glyph_defs, outline, .. } = self;
        match op {
            PaintOp::Quad { bounds, background, border, border_color, dashed, radius, corners, shadows, opacity } => {
                if bounds.width <= 0.0 || bounds.height <= 0.0 {
                    return;
                }
                let shape = rounded_rect_path(bounds, *radius, *corners);
                let group_opacity = if *opacity < 0.999 { format!(" opacity=\"{opacity:.3}\"") } else { String::new() };
                // CSS lists the top shadow first: draw them last to first.
                for shadow in shadows.iter().rev().filter(|shadow| !shadow.inset) {
                    let grown = bounds.inset(-shadow.spread);
                    let _ = writeln!(
                        body,
                        "<path d=\"{}\" fill=\"{}\" fill-opacity=\"{:.3}\" transform=\"translate({} {})\" style=\"filter: blur({:.1}px)\"{group_opacity}/>",
                        rounded_rect_path(&grown, radius.map(|r| (r + shadow.spread).max(0.0)), *corners),
                        shadow.color.hex(),
                        (shadow.color.a * 1.5).min(1.0),
                        shadow.x,
                        shadow.y,
                        shadow.blur / 2.0
                    );
                }
                match background {
                    Some(Background::Solid(color)) if color.a > 0.0 => {
                        let _ = writeln!(body, "<path d=\"{shape}\" fill=\"{}\"{group_opacity}/>", color_attr(*color));
                    }
                    Some(Background::Radial(center, stops)) => {
                        let id = format!("g{next_id}");
                        *next_id += 1;
                        // To the farthest corner, in the box's own units.
                        let r = [(0.0f32, 0.0f32), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)]
                            .into_iter()
                            .map(|(x, y)| crate::math::sqrt((x - center[0]) * (x - center[0]) + (y - center[1]) * (y - center[1])))
                            .fold(0.0, f32::max);
                        let _ = write!(defs, "<radialGradient id=\"{id}\" cx=\"{:.3}\" cy=\"{:.3}\" r=\"{r:.3}\">", center[0], center[1]);
                        for (offset, color) in stops {
                            let _ = write!(defs, "<stop offset=\"{offset:.3}\" stop-color=\"{}\" stop-opacity=\"{:.3}\"/>", color.hex(), color.a);
                        }
                        defs.push_str("</radialGradient>\n");
                        let _ = writeln!(body, "<path d=\"{shape}\" fill=\"url(#{id})\"{group_opacity}/>");
                    }
                    // SVG has no sweep gradient: its first stop stands in.
                    Some(Background::Conic(_, _, stops)) => {
                        if let Some((_, color)) = stops.first() {
                            let _ = writeln!(body, "<path d=\"{shape}\" fill=\"{}\"{group_opacity}/>", color_attr(*color));
                        }
                    }
                    Some(Background::Linear(angle, stops)) => {
                        let id = format!("g{next_id}");
                        *next_id += 1;
                        let radians = (angle - 90.0).to_radians();
                        let (dx, dy) = (crate::math::cos(radians) / 2.0, crate::math::sin(radians) / 2.0);
                        let _ = write!(
                            defs,
                            "<linearGradient id=\"{id}\" x1=\"{:.3}\" y1=\"{:.3}\" x2=\"{:.3}\" y2=\"{:.3}\">",
                            0.5 - dx,
                            0.5 - dy,
                            0.5 + dx,
                            0.5 + dy
                        );
                        for (offset, color) in stops {
                            let _ = write!(defs, "<stop offset=\"{offset:.3}\" stop-color=\"{}\" stop-opacity=\"{:.3}\"/>", color.hex(), color.a);
                        }
                        defs.push_str("</linearGradient>\n");
                        let _ = writeln!(body, "<path d=\"{shape}\" fill=\"url(#{id})\"{group_opacity}/>");
                    }
                    _ => {}
                }
                for shadow in shadows.iter().rev().filter(|shadow| shadow.inset) {
                    let id = format!("c{next_id}");
                    *next_id += 1;
                    let _ = writeln!(defs, "<clipPath id=\"{id}\"><path d=\"{shape}\"/></clipPath>");
                    let width = 2.0 * shadow.blur + shadow.spread.max(0.0);
                    let _ = writeln!(
                        body,
                        "<path d=\"{shape}\" fill=\"none\" {} transform=\"translate({} {})\" clip-path=\"url(#{id})\" style=\"filter: blur({:.1}px)\"{group_opacity}/>",
                        stroke_attr(shadow.color, width),
                        shadow.x,
                        shadow.y,
                        shadow.blur / 2.0
                    );
                }
                if border.iter().any(|&width| width > 0.0) && border_color.iter().any(|color| color.a > 0.0) {
                    let uniform = border.iter().all(|&width| width == border[0]) && border_color.iter().all(|color| *color == border_color[0]);
                    let dash = if *dashed { " stroke-dasharray=\"4 3\"" } else { "" };
                    if uniform {
                        let half = border[0] / 2.0;
                        let inner = bounds.inset(half);
                        let radius = radius.map(|r| (r - half).max(0.0));
                        let _ = writeln!(
                            body,
                            "<path d=\"{}\" fill=\"none\" {}{dash}{group_opacity}/>",
                            rounded_rect_path(&inner, radius, *corners),
                            stroke_attr(border_color[0], border[0])
                        );
                    } else {
                        let [top, right, bottom, left] = *border;
                        let lines = [
                            (top, bounds.x, bounds.y + top / 2.0, bounds.right(), bounds.y + top / 2.0),
                            (right, bounds.right() - right / 2.0, bounds.y, bounds.right() - right / 2.0, bounds.bottom()),
                            (bottom, bounds.x, bounds.bottom() - bottom / 2.0, bounds.right(), bounds.bottom() - bottom / 2.0),
                            (left, bounds.x + left / 2.0, bounds.y, bounds.x + left / 2.0, bounds.bottom()),
                        ];
                        for (side, (width, x1, y1, x2, y2)) in lines.into_iter().enumerate() {
                            if width > 0.0 && border_color[side].a > 0.0 {
                                let _ = writeln!(
                                    body,
                                    "<line x1=\"{x1:.2}\" y1=\"{y1:.2}\" x2=\"{x2:.2}\" y2=\"{y2:.2}\" {}{dash}{group_opacity}/>",
                                    stroke_attr(border_color[side], width)
                                );
                            }
                        }
                    }
                }
            }
            PaintOp::Glyphs { font, size, color, skew, opacity, start, end } => {
                let alpha = color.a * opacity;
                let fill_opacity = if alpha < 0.999 { format!(" fill-opacity=\"{alpha:.3}\"") } else { String::new() };
                let _ = writeln!(body, "<g fill=\"{}\"{fill_opacity}>", color.hex());
                for glyph in (*start as usize..(*end as usize).min(planes.ids.len())).map(|g| crate::text::PlacedGlyph { id: planes.ids[g], x: planes.x[g], y: planes.y[g] }) {
                    if glyph_defs.insert((*font, glyph.id)) {
                        let data = (outline)(*font, glyph.id);
                        let _ = writeln!(defs, "<path id=\"f{font}g{}\" d=\"{}\"/>", glyph.id, outline_path(&data));
                    }
                    // Ems, y up, to pixels, y down, slanted by `skew`.
                    let _ = writeln!(
                        body,
                        "<use xlink:href=\"#f{font}g{}\" transform=\"matrix({size} 0 {:.3} {} {:.2} {:.2})\"/>",
                        glyph.id,
                        skew * size,
                        -size,
                        glyph.x,
                        glyph.y
                    );
                }
                body.push_str("</g>\n");
            }
            PaintOp::Path { bounds, view, commands, fill, stroke, opacity } => {
                let sx = if view.0 > 0.0 { bounds.width / view.0 } else { 1.0 };
                let sy = if view.1 > 0.0 { bounds.height / view.1 } else { 1.0 };
                let d = path_data(commands, sx, sy, bounds.x, bounds.y);
                let fill = fill.map_or("none".to_string(), color_attr);
                let stroke = stroke.map_or(String::new(), |(color, width)| format!(" {} stroke-linecap=\"round\" stroke-linejoin=\"round\"", stroke_attr(color, width)));
                let group_opacity = if *opacity < 0.999 { format!(" opacity=\"{opacity:.3}\"") } else { String::new() };
                let _ = writeln!(body, "<path d=\"{d}\" fill=\"{fill}\"{stroke}{group_opacity}/>");
            }
            PaintOp::Icon { bounds, data, color, stroke_width, fill, opacity } => {
                let scale = bounds.width.min(bounds.height) / 24.0;
                let paint = if *fill {
                    format!("fill=\"{}\" stroke=\"none\"", color.hex())
                } else {
                    format!("fill=\"none\" stroke=\"{}\" stroke-width=\"{stroke_width}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"", color.hex())
                };
                let group_opacity = (*opacity * color.a).min(1.0);
                let _ = writeln!(
                    body,
                    "<g transform=\"translate({:.2} {:.2}) scale({scale:.4})\" {paint} opacity=\"{group_opacity:.3}\"><path d=\"{data}\"/></g>",
                    bounds.x, bounds.y
                );
            }
            PaintOp::Image { bounds, image, opacity } => {
                // The pixels are the app's: the drawing names the image.
                let _ = writeln!(body, "<image href=\"craft-image:{image}\" x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\" opacity=\"{opacity:.3}\" preserveAspectRatio=\"none\"/>", bounds.x, bounds.y, bounds.width, bounds.height);
            }
            _ => {}
        }
    }

    fn push(&mut self, op: &PaintOp, _: &Open) {
        let (defs, body) = (&mut self.defs, &mut self.body);
        match op {
            PaintOp::PushClip { bounds, radius, corners } => {
                let id = format!("c{}", self.next_id);
                self.next_id += 1;
                let _ = writeln!(defs, "<clipPath id=\"{id}\"><path d=\"{}\"/></clipPath>", rounded_rect_path(bounds, *radius, *corners));
                let _ = writeln!(body, "<g clip-path=\"url(#{id})\">");
            }
            PaintOp::PushTransform { matrix: [a, b, c, d, e, f] } => {
                let _ = writeln!(body, "<g transform=\"matrix({a} {b} {c} {d} {e} {f})\">");
            }
            PaintOp::PushLayer { opacity } => {
                let _ = writeln!(body, "<g opacity=\"{:.3}\">", opacity.clamp(0.0, 1.0));
            }
            _ => return,
        }
        self.groups += 1;
    }

    fn pop(&mut self, _: &Open) {
        if self.groups > 0 {
            self.body.push_str("</g>\n");
            self.groups -= 1;
        }
    }
}

/// Write the scene as an SVG document of `width` × `height`. Glyphs are
/// filled from `outline(font, glyph)`, the glyph's outline in ems.
pub fn to_svg(scene: &Scene, width: f32, height: f32, background: Rgba, outline: &mut dyn FnMut(FontKey, u32) -> Rc<[f32]>) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\">");
    let _ = writeln!(out, "<rect width=\"100%\" height=\"100%\" fill=\"{}\"/>", color_attr(background));
    let mut svg = Svg { defs: String::new(), body: String::new(), next_id: 0, groups: 0, glyph_defs: hashbrown::HashSet::new(), outline };
    scene.replay(&mut svg, Bounds::new(0.0, 0.0, width, height), 1.0);
    for _ in 0..svg.groups {
        svg.body.push_str("</g>\n");
    }
    if !svg.defs.is_empty() {
        let _ = writeln!(out, "<defs>\n{}</defs>", svg.defs);
    }
    out.push_str(&svg.body);
    out.push_str("</svg>\n");
    out
}

/// What is open where a [`Backend`] draws an operation: the rectangle the
/// open clips leave (their bounds intersected; rounded corners are the
/// backend's to honor through `push` if it can) and the open layers'
/// opacity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Open {
    /// The rectangle the open clips leave.
    pub clip: Bounds,
    /// The open layers' opacity, multiplied. A layer is faded as one
    /// group (CSS `opacity`): a backend composites it on `pop` and ignores
    /// this. A backend that cannot may multiply each operation's opacity by
    /// it instead, which blends overlapping members through each other.
    pub alpha: f32,
    /// How many clips, groups and transforms are open.
    pub depth: usize,
}

/// A rendering target for a [`Scene`], driven by [`Scene::replay`], which
/// does the bookkeeping every target needs: shifts are applied to the
/// operations it hands over (no `Shift` reaches the backend), and the open
/// clips and layers are tracked. An operation inside a layer comes with its
/// own opacity, without the layer's: the layer is faded as a whole when it
/// closes (`PushLayer` to its `pop`), as the GPU renderer, the software
/// renderer and the SVG writer do. A target implements `draw`, and `push`
/// and `pop` when it uses the structure itself (rounded clips, layers,
/// transforms).
pub trait Backend {
    /// A drawing operation (a quad, glyphs, a path, an icon, an image),
    /// already shifted, with what is open around it.
    fn draw(&mut self, op: &PaintOp, glyphs: &GlyphPlanes, open: &Open);
    /// A clip, group or transform opens.
    fn push(&mut self, op: &PaintOp, open: &Open) { let _ = (op, open); }
    /// The innermost one closes.
    fn pop(&mut self, open: &Open) { let _ = open; }
}

impl Scene {
    /// Hand this scene to `backend`, operation by operation, on a target of
    /// `bounds` (logical pixels, after the shifts the scene carries at
    /// `scale` device pixels per logical pixel).
    pub fn replay(&self, backend: &mut dyn Backend, bounds: Bounds, scale: f32) {
        let mut stack: Vec<(Bounds, f32)> = Vec::new();
        let (mut dx, mut dy) = (0.0f32, 0.0f32);
        let open = |stack: &[(Bounds, f32)]| Open {
            clip: stack.iter().fold(bounds, |a, (c, _)| intersect(&a, c)),
            alpha: stack.iter().map(|(_, a)| *a).product(),
            depth: stack.len(),
        };
        let mut moved_glyphs: Option<GlyphPlanes> = None;
        for op in &self.ops {
            match op {
                PaintOp::Shift { x, y } => {
                    (dx, dy) = (*x as f32 / scale, *y as f32 / scale);
                    moved_glyphs = None;
                }
                PaintOp::PushClip { bounds: b, .. } => {
                    let shifted = translated(op, dx, dy);
                    let at = Bounds::new(b.x + dx, b.y + dy, b.width, b.height);
                    stack.push((at, 1.0));
                    backend.push(&shifted, &open(&stack));
                }
                PaintOp::PushLayer { opacity } => { stack.push((bounds, *opacity)); backend.push(op, &open(&stack)); }
                PaintOp::PushTransform { .. } => { stack.push((bounds, 1.0)); backend.push(op, &open(&stack)); }
                PaintOp::PopClip => { if stack.pop().is_some() { backend.pop(&open(&stack)); } }
                _ => {
                    let open = open(&stack);
                    // The scene carries a layer's opacity in each member
                    // (for targets that draw no layers): taken out, since
                    // the layer applies it.
                    let own;
                    let op = if open.alpha > 0.0 && open.alpha < 1.0 { own = op.over_layer(open.alpha); &own } else { op };
                    if let PaintOp::Glyphs { .. } = op && (dx != 0.0 || dy != 0.0) {
                        let glyphs = moved_glyphs.get_or_insert_with(|| GlyphPlanes {
                            ids: self.glyphs.ids.clone(),
                            x: self.glyphs.x.iter().map(|x| x + dx).collect(),
                            y: self.glyphs.y.iter().map(|y| y + dy).collect(),
                        });
                        backend.draw(op, glyphs, &open);
                    } else {
                        backend.draw(&translated(op, dx, dy), &self.glyphs, &open);
                    }
                }
            }
        }
    }
}

fn intersect(a: &Bounds, b: &Bounds) -> Bounds {
    let (x0, y0) = (a.x.max(b.x), a.y.max(b.y));
    let (x1, y1) = (a.right().min(b.right()), a.bottom().min(b.bottom()));
    Bounds::new(x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0))
}
