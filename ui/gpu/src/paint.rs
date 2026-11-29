//! A craft_ui [`Scene`] as a Vello scene, drawn as `web/craft-canvas.js`
//! draws it with the 2D canvas.

use craft_ui::paint::{PaintOp, PathCommand, Scene};
use craft_ui::style::{Background, Rgba, Shadow};
use craft_ui::text::FontKey;
use std::collections::HashMap;
use vello::kurbo::{Affine, BezPath, Cap, Join, Point, Rect, RoundedRect, RoundedRectRadii, Stroke, SvgArc, Vec2};
use vello::peniko::{Color, Fill, Gradient};

/// Translates scenes, keeping the glyph and icon paths it has built.
#[derive(Default)]
pub struct Painter {
    glyphs: HashMap<(FontKey, u32), BezPath>,
    icons: HashMap<usize, BezPath>,
}

/// A color with `opacity` folded into its alpha, as the canvas's
/// `globalAlpha` does.
fn color(color: Rgba, opacity: f32) -> Color {
    Color::new([color.r, color.g, color.b, color.a * opacity])
}

/// A rounded rectangle with each radius clamped to `[0, min(w, h) / 2]`,
/// as the canvas's `roundRect` call is given it.
fn rounded(x: f64, y: f64, w: f64, h: f64, radius: [f32; 4]) -> RoundedRect {
    let (w, h) = (w.max(0.0), h.max(0.0));
    let max = (w.min(h) / 2.0).max(0.0);
    let r = radius.map(|r| f64::from(r).clamp(0.0, max));
    RoundedRect::from_rect(Rect::new(x, y, x + w, y + h), RoundedRectRadii::new(r[0], r[1], r[2], r[3]))
}

/// A glyph outline in ems with y up, as `WebApp::glyph_outline` encodes it.
fn outline_path(words: &[f32]) -> BezPath {
    let mut path = BezPath::new();
    let at = |i: usize| f64::from(words.get(i).copied().unwrap_or(0.0));
    let mut i = 0;
    while i < words.len() {
        match words[i] as u32 {
            0 => {
                path.move_to((at(i + 1), at(i + 2)));
                i += 3;
            }
            1 => {
                path.line_to((at(i + 1), at(i + 2)));
                i += 3;
            }
            2 => {
                path.quad_to((at(i + 1), at(i + 2)), (at(i + 3), at(i + 4)));
                i += 5;
            }
            3 => {
                path.curve_to((at(i + 1), at(i + 2)), (at(i + 3), at(i + 4)), (at(i + 5), at(i + 6)));
                i += 7;
            }
            _ => {
                path.close_path();
                i += 1;
            }
        }
    }
    path
}

/// A path's commands in its `view` box.
fn commands_path(commands: &[PathCommand]) -> BezPath {
    let mut path = BezPath::new();
    let mut current = Point::ZERO;
    let mut start = Point::ZERO;
    for command in commands {
        match *command {
            PathCommand::MoveTo(x, y) => {
                current = Point::new(x.into(), y.into());
                start = current;
                path.move_to(current);
            }
            PathCommand::LineTo(x, y) => {
                current = Point::new(x.into(), y.into());
                path.line_to(current);
            }
            PathCommand::QuadTo(cx, cy, x, y) => {
                current = Point::new(x.into(), y.into());
                path.quad_to((f64::from(cx), f64::from(cy)), (current.x, current.y));
            }
            PathCommand::CubicTo(c1x, c1y, c2x, c2y, x, y) => {
                current = Point::new(x.into(), y.into());
                path.curve_to((f64::from(c1x), f64::from(c1y)), (f64::from(c2x), f64::from(c2y)), (current.x, current.y));
            }
            PathCommand::ArcTo(rx, ry, large, sweep, x, y) => {
                let to = Point::new(x.into(), y.into());
                let arc = SvgArc { from: current, to, radii: Vec2::new(rx.into(), ry.into()), x_rotation: 0.0, large_arc: large, sweep };
                match vello::kurbo::Arc::from_svg_arc(&arc) {
                    Some(arc) => arc.to_cubic_beziers(0.1, |c1, c2, p| path.curve_to(c1, c2, p)),
                    None => path.line_to(to),
                }
                current = to;
            }
            PathCommand::Close => {
                path.close_path();
                current = start;
            }
        }
    }
    path
}

impl Painter {
    /// Draw `scene` over `background` into `out`, scaled by `scale` device
    /// pixels per logical pixel. `outline(font, glyph)` gives a glyph's
    /// outline (in `WebApp::glyph_outline`'s encoding) the first time it is
    /// drawn.
    pub fn paint(&mut self, out: &mut vello::Scene, scene: &Scene, background: Rgba, size: (u32, u32), scale: f32, mut outline: impl FnMut(FontKey, u32) -> Vec<f32>) {
        let base = Affine::scale(scale.into());
        out.fill(Fill::NonZero, Affine::IDENTITY, color(background, 1.0), None, &Rect::new(0.0, 0.0, size.0.into(), size.1.into()));
        for op in &scene.ops {
            match op {
                PaintOp::Quad { bounds, background, border, border_color, dashed, radius, shadow, opacity } => {
                    let (x, y, w, h) = (f64::from(bounds.x), f64::from(bounds.y), f64::from(bounds.width), f64::from(bounds.height));
                    let shape = rounded(x, y, w, h, *radius);
                    if let Some(Shadow { y: dy, blur, alpha }) = shadow
                        && w > 0.0
                        && h > 0.0
                    {
                        // The canvas's shadowBlur is twice the deviation.
                        let corner = radius.iter().copied().fold(0.0f32, f32::max);
                        let rect = Rect::new(x, y + f64::from(*dy), x + w, y + h + f64::from(*dy));
                        out.draw_blurred_rounded_rect(base, rect, Color::new([0.0, 0.0, 0.0, alpha * opacity]), corner.into(), f64::from(*blur) / 2.0);
                    }
                    match background {
                        Some(Background::Solid(fill)) => out.fill(Fill::NonZero, base, color(*fill, *opacity), None, &shape),
                        Some(Background::Linear(angle, stops)) => {
                            let angle = f64::from(*angle).to_radians();
                            let (dx, dy) = (angle.sin(), -angle.cos());
                            let half = ((w * dx).abs() + (h * dy).abs()) / 2.0;
                            let (cx, cy) = (x + w / 2.0, y + h / 2.0);
                            let gradient = Gradient::new_linear((cx - dx * half, cy - dy * half), (cx + dx * half, cy + dy * half))
                                .with_stops(stops.iter().map(|&(at, stop)| (at.clamp(0.0, 1.0), color(stop, *opacity))).collect::<Vec<_>>().as_slice());
                            out.fill(Fill::NonZero, base, &gradient, None, &shape);
                        }
                        None => {}
                    }
                    if border.iter().any(|&b| b > 0.0) {
                        let line = color(*border_color, *opacity);
                        if border.iter().all(|&b| b == border[0]) {
                            let width = f64::from(border[0]);
                            let half = width / 2.0;
                            let inset = rounded(x + half, y + half, w - width, h - width, radius.map(|r| r - border[0] / 2.0));
                            let stroke = Stroke::new(width).with_join(Join::Miter).with_caps(Cap::Butt);
                            let stroke = if *dashed { stroke.with_dashes(0.0, [4.0, 3.0]) } else { stroke };
                            out.stroke(&stroke, base, line, None, &inset);
                        } else {
                            let [top, right, bottom, left] = border.map(f64::from);
                            for rect in [Rect::new(x, y, x + w, y + top), Rect::new(x, y + h - bottom, x + w, y + h), Rect::new(x, y, x + left, y + h), Rect::new(x + w - right, y, x + w, y + h)] {
                                if rect.area() > 0.0 {
                                    out.fill(Fill::NonZero, base, line, None, &rect);
                                }
                            }
                        }
                    }
                }
                PaintOp::Ring { bounds, width, color: ring, radius } => {
                    let width = *width;
                    let (x, y) = (f64::from(bounds.x - width / 2.0), f64::from(bounds.y - width / 2.0));
                    let shape = rounded(x, y, f64::from(bounds.width + width), f64::from(bounds.height + width), radius.map(|r| r + width / 2.0));
                    out.stroke(&Stroke::new(width.into()).with_join(Join::Miter).with_caps(Cap::Butt), base, color(*ring, 1.0), None, &shape);
                }
                PaintOp::Glyphs { font, size, color: ink, skew, opacity, start, end } => {
                    let ink = color(*ink, *opacity);
                    let s = f64::from(*size);
                    let glyphs = &scene.glyphs;
                    for g in *start as usize..(*end as usize).min(glyphs.ids.len()) {
                        let id = glyphs.ids[g];
                        let path = self.glyphs.entry((*font, id)).or_insert_with(|| outline_path(&outline(*font, id)));
                        if path.elements().is_empty() {
                            continue;
                        }
                        // Ems with y up to pixels with y down, slanted by `skew`.
                        let place = Affine::new([s, 0.0, f64::from(*skew) * s, -s, glyphs.x[g].into(), glyphs.y[g].into()]);
                        out.fill(Fill::NonZero, base * place, ink, None, &*path);
                    }
                }
                PaintOp::Path { bounds, view, commands, fill, stroke, opacity } => {
                    let sx = if view.0 > 0.0 { bounds.width / view.0 } else { 1.0 };
                    let sy = if view.1 > 0.0 { bounds.height / view.1 } else { 1.0 };
                    let place = base * Affine::new([sx.into(), 0.0, 0.0, sy.into(), bounds.x.into(), bounds.y.into()]);
                    let path = commands_path(commands);
                    if let Some(fill) = fill {
                        out.fill(Fill::NonZero, place, color(*fill, *opacity), None, &path);
                    }
                    if let Some((line, width)) = stroke {
                        let stroke = Stroke::new(f64::from(width / sx)).with_caps(Cap::Round).with_join(Join::Round);
                        out.stroke(&stroke, place, color(*line, *opacity), None, &path);
                    }
                }
                PaintOp::Icon { bounds, data, color: ink, stroke_width, fill, opacity } => {
                    let path = self.icons.entry(data.as_ptr() as usize).or_insert_with(|| BezPath::from_svg(data).unwrap_or_default());
                    let scale = f64::from(bounds.width.min(bounds.height)) / 24.0;
                    let place = base * Affine::new([scale, 0.0, 0.0, scale, bounds.x.into(), bounds.y.into()]);
                    let ink = color(*ink, *opacity);
                    if *fill {
                        out.fill(Fill::NonZero, place, ink, None, &*path);
                    } else {
                        let stroke = Stroke::new(f64::from(*stroke_width)).with_caps(Cap::Round).with_join(Join::Round);
                        out.stroke(&stroke, place, ink, None, &*path);
                    }
                }
                PaintOp::PushClip { bounds, radius } => {
                    let shape = rounded(bounds.x.into(), bounds.y.into(), bounds.width.into(), bounds.height.into(), *radius);
                    out.push_clip_layer(Fill::NonZero, base, &shape);
                }
                PaintOp::PopClip => out.pop_layer(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use craft_ui::prelude::*;

    /// Every operation the gallery's kinds of UI produce translates, and
    /// glyph outlines are fetched once per glyph.
    #[test]
    fn scenes_translate() {
        let harness = Harness::new(400.0, 300.0, |cx| {
            let n = cx.signal(1);
            v_flex()
                .p_4()
                .gap_2()
                .rounded_lg()
                .shadow_md()
                .border_1()
                .bg(linear_gradient(45.0, rgb(0x6366f1), rgb(0xec4899)))
                .child(text(move || format!("Count {}", n.get())))
                .child(div().overflow_hidden().rounded_md().size_8().border_dashed().border_2().child(div().size_16().bg(rgb(0x334155))))
                .child(canvas(|c, b| {
                    c.move_to(0.0, 0.0).line_to(b.width, b.height).arc_to(4.0, 4.0, false, true, 0.0, 0.0).close().fill(rgb(0x22c55e)).stroke(rgb(0x111111), 2.0);
                }).size_8())
                .child(button().id("b").child("Go"))
                .into_view()
        });
        let scene = harness.paint();
        let mut painter = Painter::default();
        let mut fetched = 0;
        let mut out = vello::Scene::new();
        painter.paint(&mut out, &scene, harness.background(), (800, 600), 2.0, |_, _| {
            fetched += 1;
            vec![0.0, 0.0, 0.0, 1.0, 0.5, 0.0, 1.0, 0.0, 0.5, 4.0]
        });
        assert!(fetched > 0, "glyph outlines were fetched");
        assert!(scene.ops.iter().any(|op| matches!(op, PaintOp::PushClip { .. })), "the scene clips");
        let first = fetched;
        painter.paint(&mut vello::Scene::new(), &scene, harness.background(), (800, 600), 2.0, |_, _| {
            fetched += 1;
            Vec::new()
        });
        assert_eq!(fetched, first, "outlines are kept");
    }
}
