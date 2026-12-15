//! A software renderer for small displays: it draws a frame one line at a
//! time into a buffer the caller owns, so a screen of any height needs one
//! line of memory, as a microcontroller's display driver takes it (sheet
//! row 78). Text uses the same coverage as the GPU renderer
//! (`text::outline::cover`); glyph records are kept per glyph.
//!
//! Drawn: boxes (solid and linear fills, rounded corners, borders), text,
//! images, rectangular clips, group opacity (a translucent subtree is
//! drawn into a line of its own, then faded onto the line below, as CSS
//! `opacity` does) and shifts. Not drawn: box
//! shadows, paths and icons (a small display's UI is boxes, text and
//! images); transforms other than shifts are ignored.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::paint::{Bounds, PaintOp, Scene};
use crate::style::{Background, Rgba};
use crate::text::outline::{self, Record};
use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use alloc::vec::Vec;

/// Glyph records, built on first use and kept: a display shows few
/// distinct glyphs.
#[derive(Default)]
pub struct Glyphs {
    records: BTreeMap<(u32, u32), Option<Record>>,
}

impl Glyphs {
    /// No glyph records yet.
    pub fn new() -> Self { Self::default() }
    fn record(&mut self, font: u32, id: u32, outline: &mut dyn FnMut(u32, u32) -> Rc<[f32]>) -> Option<&Record> {
        self.records.entry((font, id)).or_insert_with(|| {
            let elements = outline::glyph_elements(&outline(font, id));
            let units = outline::units_for(outline::extent(&elements));
            outline::fill_record(&outline::fill_pieces(&elements, units), units)
        }).as_ref()
    }
    /// How many glyph records are kept.
    pub fn len(&self) -> usize { self.records.len() }
    /// Whether no glyph records are kept.
    pub fn is_empty(&self) -> bool { self.records.is_empty() }
}

/// A rounded rectangle's coverage of the pixel centered at `(x, y)`.
fn rect_cover(b: &Bounds, radius: &[f32; 4], x: f32, y: f32) -> f32 {
    let (cx, cy) = (b.x + b.width / 2.0, b.y + b.height / 2.0);
    let (hw, hh) = (b.width / 2.0, b.height / 2.0);
    // The corner's radius: top-left, top-right, bottom-right, bottom-left.
    let r = match (x >= cx, y >= cy) { (false, false) => radius[0], (true, false) => radius[1], (true, true) => radius[2], (false, true) => radius[3] };
    let r = r.min(hw).min(hh).max(0.0);
    let (qx, qy) = ((x - cx).abs() - hw + r, (y - cy).abs() - hh + r);
    let outside = libm::hypotf(qx.max(0.0), qy.max(0.0));
    let d = outside + qx.max(qy).min(0.0) - r;
    (0.5 - d).clamp(0.0, 1.0)
}

/// A background's color at `(x, y)` in its box.
fn fill_at(background: &Background, b: &Bounds, x: f32, y: f32) -> Rgba {
    match background {
        Background::Solid(c) => *c,
        Background::Linear(angle, stops) if !stops.is_empty() => {
            // CSS: 0 degrees points up, clockwise.
            let a = angle.to_radians();
            let (dx, dy) = (libm::sinf(a), -libm::cosf(a));
            let half = (b.width * dx.abs() + b.height * dy.abs()) / 2.0;
            let t = if half > 0.0 { (((x - b.x - b.width / 2.0) * dx + (y - b.y - b.height / 2.0) * dy) / half * 0.5 + 0.5).clamp(0.0, 1.0) } else { 0.0 };
            let mut prev = stops[0];
            for &(at, color) in stops {
                if t <= at {
                    let span = at - prev.0;
                    return if span > 0.0 { prev.1.mix(color, (t - prev.0) / span) } else { color };
                }
                prev = (at, color);
            }
            prev.1
        }
        Background::Linear(..) => Rgba::TRANSPARENT,
        // Radial and conic fills: their first stop's color.
        Background::Radial(_, stops) | Background::Conic(_, _, stops) => stops.first().map_or(Rgba::TRANSPARENT, |s| s.1),
    }
}

/// `src` at `alpha` over `dst`. Lines hold premultiplied color, so a
/// layer's line starts transparent and is composited whole (`fade_onto`).
fn blend(dst: &mut Rgba, src: Rgba, alpha: f32) {
    let a = (src.a * alpha).clamp(0.0, 1.0);
    if a <= 0.0 { return; }
    dst.r = src.r * a + dst.r * (1.0 - a);
    dst.g = src.g * a + dst.g * (1.0 - a);
    dst.b = src.b * a + dst.b * (1.0 - a);
    dst.a = a + dst.a * (1.0 - a);
}

/// A layer's line (premultiplied) faded to `opacity` onto `dst`.
fn fade_onto(dst: &mut [Rgba], layer: &[Rgba], opacity: f32) {
    for (d, s) in dst.iter_mut().zip(layer) {
        let a = s.a * opacity;
        if a <= 0.0 { continue; }
        d.r = s.r * opacity + d.r * (1.0 - a);
        d.g = s.g * opacity + d.g * (1.0 - a);
        d.b = s.b * opacity + d.b * (1.0 - a);
        d.a = a + d.a * (1.0 - a);
    }
}

/// One line of the display, as a [`Backend`](crate::paint::Backend): it
/// draws what each operation puts on row `y`.
struct Line<'a, 'o> {
    y: usize,
    width: usize,
    pixels: &'a mut [Rgba],
    glyphs: &'a mut Glyphs,
    outline: &'a mut (dyn FnMut(u32, u32) -> Rc<[f32]> + 'o),
    /// The open clips, transforms and layers, innermost last; a layer
    /// draws into `layers[n]` until it closes.
    open: Vec<Option<(usize, f32)>>,
    /// Lines for open layers, kept across lines and frames.
    layers: &'a mut Vec<Vec<Rgba>>,
    /// How many of `layers` are in use.
    depth: usize,
}

impl Line<'_, '_> {
    /// Where drawing goes: the innermost open layer's line, else the
    /// display's.
    fn target(&mut self) -> &mut [Rgba] {
        match self.depth {
            0 => &mut *self.pixels,
            n => &mut self.layers[n - 1][..self.width],
        }
    }
}

impl crate::paint::Backend for Line<'_, '_> {
    fn push(&mut self, op: &PaintOp, _: &crate::paint::Open) {
        let PaintOp::PushLayer { opacity } = op else { self.open.push(None); return };
        if self.layers.len() == self.depth { self.layers.push(alloc::vec![Rgba::TRANSPARENT; self.width]); }
        let layer = &mut self.layers[self.depth];
        layer.resize(self.width, Rgba::TRANSPARENT);
        layer.fill(Rgba::TRANSPARENT);
        self.depth += 1;
        self.open.push(Some((self.depth, opacity.clamp(0.0, 1.0))));
    }

    fn pop(&mut self, _: &crate::paint::Open) {
        let Some(Some((depth, opacity))) = self.open.pop() else { return };
        self.depth = depth - 1;
        let width = self.width;
        let layer = core::mem::take(&mut self.layers[depth - 1]);
        fade_onto(self.target(), &layer[..width], opacity);
        self.layers[depth - 1] = layer;
    }

    fn draw(&mut self, op: &PaintOp, planes: &crate::text::GlyphPlanes, open: &crate::paint::Open) {
        let width = self.width;
        let py = self.y as f32 + 0.5;
        let (x0, y0, x1, y1) = (open.clip.x, open.clip.y, open.clip.right(), open.clip.bottom());
        if py < y0 || py >= y1 { return; }
        // Layers are composited on `pop`: their opacity is not this one's.
        let alpha = 1.0;
        match op {
            PaintOp::Quad { bounds: b, background: fill, border, border_color, radius, opacity, .. } => {
                if py < b.y - 1.0 || py > b.bottom() + 1.0 { return; }
                let line = self.target();
                let (from, to) = ((b.x.max(x0) - 1.0).max(0.0) as usize, ((b.right().min(x1)) + 1.0).min(width as f32) as usize);
                let bw = border[0].max(border[1]).max(border[2]).max(border[3]);
                let inner = Bounds::new(b.x + border[3], b.y + border[0], b.width - border[1] - border[3], b.height - border[0] - border[2]);
                let inner_radius = radius.map(|r| (r - bw).max(0.0));
                for x in from..to {
                    let px = x as f32 + 0.5;
                    if px < x0 || px >= x1 { continue; }
                    let outer = rect_cover(b, radius, px, py);
                    if outer <= 0.0 { continue; }
                    if let Some(fill) = fill {
                        blend(&mut line[x], fill_at(fill, b, px, py), outer * opacity * alpha);
                    }
                    if bw > 0.0 {
                        let ring = (outer - rect_cover(&inner, &inner_radius, px, py)).max(0.0);
                        blend(&mut line[x], border_color[0], ring * opacity * alpha);
                    }
                }
            }
            PaintOp::Glyphs { font, size, color, skew, opacity, start, end } => {
                let s = *size;
                if s <= 0.0 { return; }
                for g in *start as usize..(*end as usize).min(planes.ids.len()) {
                    let (gx, gy) = (planes.x[g], planes.y[g]);
                    // A glyph reaches at most its size above and below its baseline.
                    if py < gy - s * 1.2 || py > gy + s * 0.5 { continue; }
                    // The target and the glyph cache, borrowed apart.
                    let line: &mut [Rgba] = match self.depth { 0 => &mut *self.pixels, n => &mut self.layers[n - 1][..width] };
                    let Some(record) = self.glyphs.record(*font, planes.ids[g], &mut *self.outline) else { continue };
                    // Ems, y up, to pixels, y down.
                    let ly = (gy - py) / s;
                    let [bx0, _, bx1, _] = record.bounds;
                    let from = (gx + bx0 * s + skew * s * ly - 1.0).max(x0).max(0.0) as usize;
                    let to = (gx + bx1 * s + skew * s * ly + 2.0).min(x1).min(width as f32) as usize;
                    for x in from..to {
                        let lx = (x as f32 + 0.5 - gx) / s - skew * ly;
                        let k = outline::cover(&record.words, [lx, ly], [0.5 / s, 0.5 / s]);
                        if k > 0.0 { blend(&mut line[x], *color, k * opacity * alpha); }
                    }
                }
            }
            PaintOp::Image { bounds: b, image, opacity } => {
                if py < b.y || py >= b.bottom() || b.width <= 0.0 || b.height <= 0.0 { return; }
                let id = crate::image::ImageId(*image);
                let (Some((w, h)), Some(pixels)) = (crate::image::size(id), crate::image::pixels(id)) else { return };
                let iy = (((py - b.y) / b.height * h as f32) as usize).min(h as usize - 1);
                let line = self.target();
                for x in (b.x.max(x0).max(0.0) as usize)..(b.right().min(x1).min(width as f32) as usize) {
                    let ix = (((x as f32 + 0.5 - b.x) / b.width * w as f32) as usize).min(w as usize - 1);
                    let p = &pixels[(iy * w as usize + ix) * 4..][..4];
                    let c = Rgba { r: p[0] as f32 / 255.0, g: p[1] as f32 / 255.0, b: p[2] as f32 / 255.0, a: p[3] as f32 / 255.0 };
                    blend(&mut line[x], c, opacity * alpha);
                }
            }
            _ => {}
        }
    }
}

/// Draw `scene` (`Scene::resolved` or a harness paint) on a `width` ×
/// `height` display over `background`, line by line: for each line `y`,
/// `line` is filled and handed to `emit(y, line)`. `line` must hold
/// `width` pixels; it is all the frame memory used. `outline(font, glyph)`
/// gives a glyph's outline (`WebApp::glyph_outline`), read once per glyph.
pub fn render_lines(
    scene: &Scene,
    width: usize,
    height: usize,
    background: Rgba,
    glyphs: &mut Glyphs,
    outline: &mut dyn FnMut(u32, u32) -> Rc<[f32]>,
    line: &mut [Rgba],
    mut emit: impl FnMut(usize, &[Rgba]),
) {
    assert!(line.len() >= width, "the line buffer holds a whole line");
    let line = &mut line[..width];
    let screen = Bounds::new(0.0, 0.0, width as f32, height as f32);
    // A line per open layer, made when a layer first opens and reused.
    let mut layers: Vec<Vec<Rgba>> = Vec::new();
    // Premultiplied, as the lines are.
    let ground = Rgba { r: background.r * background.a, g: background.g * background.a, b: background.b * background.a, a: background.a };
    for y in 0..height {
        line.fill(ground);
        scene.replay(&mut Line { y, width, pixels: &mut *line, glyphs: &mut *glyphs, outline: &mut *outline, open: Vec::new(), layers: &mut layers, depth: 0 }, screen, 1.0);
        emit(y, line);
    }
}

/// A pixel as RGB565, the format of many small displays.
pub fn rgb565(c: Rgba) -> u16 {
    let q = |v: f32, bits: u32| (v.clamp(0.0, 1.0) * ((1u32 << bits) - 1) as f32 + 0.5) as u16;
    (q(c.r, 5) << 11) | (q(c.g, 6) << 5) | q(c.b, 5)
}
