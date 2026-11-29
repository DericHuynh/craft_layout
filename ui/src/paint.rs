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
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Bounds {
    pub fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self { x, y, width, height }
    }

    pub fn right(&self) -> f32 {
        self.x + self.width
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.height
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    pub fn center(&self) -> (f32, f32) {
        (self.x + self.width / 2.0, self.y + self.height / 2.0)
    }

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

    pub fn inset(&self, amount: f32) -> Bounds {
        Bounds::new(self.x + amount, self.y + amount, (self.width - 2.0 * amount).max(0.0), (self.height - 2.0 * amount).max(0.0))
    }
}

pub use crate::style::Background;

/// A path command in a canvas's own coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PathCommand {
    MoveTo(f32, f32),
    LineTo(f32, f32),
    QuadTo(f32, f32, f32, f32),
    CubicTo(f32, f32, f32, f32, f32, f32),
    /// An elliptical arc to a point, as SVG's `A`: radii, large-arc and sweep flags.
    ArcTo(f32, f32, bool, bool, f32, f32),
    Close,
}

/// One paint operation.
#[derive(Clone, Debug, PartialEq)]
pub enum PaintOp {
    Quad {
        bounds: Bounds,
        background: Option<Background>,
        border: [f32; 4],
        border_color: Rgba,
        dashed: bool,
        radius: [f32; 4],
        shadow: Option<Shadow>,
        opacity: f32,
    },
    Ring {
        bounds: Bounds,
        width: f32,
        color: Rgba,
        radius: [f32; 4],
    },
    /// Shaped glyphs `start..end` of [`Scene::glyphs`], with baseline
    /// positions, filled from `font`'s outlines at `size` pixels. `skew`
    /// slants them for a synthetic italic.
    Glyphs {
        font: FontKey,
        size: f32,
        color: Rgba,
        skew: f32,
        opacity: f32,
        start: u32,
        end: u32,
    },
    /// A path drawn in `bounds`, its commands in a `view` × `view` box.
    Path {
        bounds: Bounds,
        view: (f32, f32),
        commands: Vec<PathCommand>,
        fill: Option<Rgba>,
        stroke: Option<(Rgba, f32)>,
        opacity: f32,
    },
    /// An SVG icon: path data in a 24 × 24 box, stroked like Lucide icons.
    Icon {
        bounds: Bounds,
        data: &'static str,
        color: Rgba,
        stroke_width: f32,
        fill: bool,
        opacity: f32,
    },
    PushClip {
        bounds: Bounds,
        radius: [f32; 4],
    },
    PopClip,
}

/// A frame's paint operations and the glyphs its glyph runs place.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    pub ops: Vec<PaintOp>,
    pub glyphs: GlyphPlanes,
}

impl Scene {
    /// The number of paint operations.
    pub fn len(&self) -> usize {
        self.ops.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ops.is_empty()
    }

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
}

impl Canvas {
    pub fn move_to(&mut self, x: f32, y: f32) -> &mut Self {
        self.path.push(PathCommand::MoveTo(x, y));
        self
    }

    pub fn line_to(&mut self, x: f32, y: f32) -> &mut Self {
        self.path.push(PathCommand::LineTo(x, y));
        self
    }

    pub fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) -> &mut Self {
        self.path.push(PathCommand::QuadTo(cx, cy, x, y));
        self
    }

    pub fn cubic_to(&mut self, c1x: f32, c1y: f32, c2x: f32, c2y: f32, x: f32, y: f32) -> &mut Self {
        self.path.push(PathCommand::CubicTo(c1x, c1y, c2x, c2y, x, y));
        self
    }

    pub fn arc_to(&mut self, rx: f32, ry: f32, large: bool, sweep: bool, x: f32, y: f32) -> &mut Self {
        self.path.push(PathCommand::ArcTo(rx, ry, large, sweep, x, y));
        self
    }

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

/// An SVG path for a rectangle with corner radii (top-left, top-right,
/// bottom-right, bottom-left).
fn rounded_rect_path(b: &Bounds, radius: [f32; 4]) -> String {
    let max = b.width.min(b.height) / 2.0;
    let [tl, tr, br, bl] = radius.map(|r| r.min(max).max(0.0));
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

/// Write the scene as an SVG document of `width` × `height`. Glyphs are
/// filled from `outline(font, glyph)`, the glyph's outline in ems.
pub fn to_svg(scene: &Scene, width: f32, height: f32, background: Rgba, outline: &mut dyn FnMut(FontKey, u32) -> Rc<[f32]>) -> String {
    let ops = &scene.ops;
    let mut out = String::new();
    let _ = writeln!(out, "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\">");
    let mut glyph_defs: hashbrown::HashSet<(FontKey, u32)> = hashbrown::HashSet::new();
    let _ = writeln!(out, "<rect width=\"100%\" height=\"100%\" fill=\"{}\"/>", color_attr(background));
    let mut defs = String::new();
    let mut body = String::new();
    let mut next_id = 0usize;
    let mut clips = 0usize;
    for op in ops {
        match op {
            PaintOp::Quad { bounds, background, border, border_color, dashed, radius, shadow, opacity } => {
                if bounds.width <= 0.0 || bounds.height <= 0.0 {
                    continue;
                }
                let shape = rounded_rect_path(bounds, *radius);
                let group_opacity = if *opacity < 0.999 { format!(" opacity=\"{opacity:.3}\"") } else { String::new() };
                if let Some(shadow) = shadow {
                    let _ = writeln!(
                        body,
                        "<path d=\"{shape}\" fill=\"#000\" fill-opacity=\"{:.3}\" transform=\"translate(0 {})\" style=\"filter: blur({:.1}px)\"{group_opacity}/>",
                        shadow.alpha * 1.5,
                        shadow.y,
                        shadow.blur / 2.0
                    );
                }
                match background {
                    Some(Background::Solid(color)) if color.a > 0.0 => {
                        let _ = writeln!(body, "<path d=\"{shape}\" fill=\"{}\"{group_opacity}/>", color_attr(*color));
                    }
                    Some(Background::Linear(angle, stops)) => {
                        let id = format!("g{next_id}");
                        next_id += 1;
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
                if border.iter().any(|&width| width > 0.0) && border_color.a > 0.0 {
                    let uniform = border.iter().all(|&width| width == border[0]);
                    let dash = if *dashed { " stroke-dasharray=\"4 3\"" } else { "" };
                    if uniform {
                        let half = border[0] / 2.0;
                        let inner = bounds.inset(half);
                        let radius = radius.map(|r| (r - half).max(0.0));
                        let _ = writeln!(
                            body,
                            "<path d=\"{}\" fill=\"none\" {}{dash}{group_opacity}/>",
                            rounded_rect_path(&inner, radius),
                            stroke_attr(*border_color, border[0])
                        );
                    } else {
                        let [top, right, bottom, left] = *border;
                        let lines = [
                            (top, bounds.x, bounds.y + top / 2.0, bounds.right(), bounds.y + top / 2.0),
                            (right, bounds.right() - right / 2.0, bounds.y, bounds.right() - right / 2.0, bounds.bottom()),
                            (bottom, bounds.x, bounds.bottom() - bottom / 2.0, bounds.right(), bounds.bottom() - bottom / 2.0),
                            (left, bounds.x + left / 2.0, bounds.y, bounds.x + left / 2.0, bounds.bottom()),
                        ];
                        for (width, x1, y1, x2, y2) in lines {
                            if width > 0.0 {
                                let _ = writeln!(
                                    body,
                                    "<line x1=\"{x1:.2}\" y1=\"{y1:.2}\" x2=\"{x2:.2}\" y2=\"{y2:.2}\" {}{dash}{group_opacity}/>",
                                    stroke_attr(*border_color, width)
                                );
                            }
                        }
                    }
                }
            }
            PaintOp::Ring { bounds, width, color, radius } => {
                let outer = Bounds::new(bounds.x - width / 2.0, bounds.y - width / 2.0, bounds.width + width, bounds.height + width);
                let radius = radius.map(|r| r + width / 2.0);
                let _ = writeln!(body, "<path d=\"{}\" fill=\"none\" {}/>", rounded_rect_path(&outer, radius), stroke_attr(*color, *width));
            }
            PaintOp::Glyphs { font, size, color, skew, opacity, start, end } => {
                let alpha = color.a * opacity;
                let fill_opacity = if alpha < 0.999 { format!(" fill-opacity=\"{alpha:.3}\"") } else { String::new() };
                let _ = writeln!(body, "<g fill=\"{}\"{fill_opacity}>", color.hex());
                for glyph in scene.glyphs_of(*start, *end) {
                    if glyph_defs.insert((*font, glyph.id)) {
                        let data = outline(*font, glyph.id);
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
            PaintOp::PushClip { bounds, radius } => {
                let id = format!("c{next_id}");
                next_id += 1;
                let _ = writeln!(defs, "<clipPath id=\"{id}\"><path d=\"{}\"/></clipPath>", rounded_rect_path(bounds, *radius));
                let _ = writeln!(body, "<g clip-path=\"url(#{id})\">");
                clips += 1;
            }
            PaintOp::PopClip => {
                if clips > 0 {
                    body.push_str("</g>\n");
                    clips -= 1;
                }
            }
        }
    }
    for _ in 0..clips {
        body.push_str("</g>\n");
    }
    if !defs.is_empty() {
        let _ = writeln!(out, "<defs>\n{defs}</defs>");
    }
    out.push_str(&body);
    out.push_str("</svg>\n");
    out
}
