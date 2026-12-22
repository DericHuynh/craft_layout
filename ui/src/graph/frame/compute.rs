//! Building an element's segment (`compute_segment`) from its resolved
//! style and layout, what its ancestors pass down (`Inherited`) and its
//! place, with the footprint and opaque interior of each operation.
//!
//! Invariants:
//! - The segment is a function of those inputs: the same inputs build the
//!   same segment. `Graph::moved_segment` and `Graph::carry` rely on it to
//!   reuse a segment that only moved.
//! - Footprints may be larger than what an operation paints, never
//!   smaller; opaque interiors may be smaller, never larger.

use super::*;

/// Glyph IDs are local to the face that shaped them, including in canvas
/// labels. Keep contiguous glyphs from the same face in a single draw.
fn font_runs(fonts: Option<Vec<u32>>, primary: u32, start: u32, end: u32, mut emit: impl FnMut(u32, u32, u32)) {
    let Some(fonts) = fonts.filter(|f| f.len() as u32 == end - start) else {
        return emit(primary, start, end);
    };
    let mut run = start;
    for group in fonts.chunk_by(|a, b| a == b) {
        let next = run + group.len() as u32;
        emit(group[0], run, next);
        run = next;
    }
}

pub(crate) const UNCLIPPED: IRect = IRect { x0: i32::MIN / 4, y0: i32::MIN / 4, x1: i32::MAX / 4, y1: i32::MAX / 4 };

/// `r` moved by `shift` (see `space::shifted`, verified).
pub(super) fn shifted(r: IRect, (dx, dy): (i32, i32)) -> IRect {
    crate::space::shifted(&crate::space::bounded(&r), dx, dy)
}

/// The device pixels a logical rectangle touches, grown by `margin` device
/// pixels. Non-finite edges cover everything.
pub(super) fn px(x0: f32, y0: f32, x1: f32, y1: f32, scale: f32, margin: i32) -> IRect {
    let edges = [x0 * scale, y0 * scale, x1 * scale, y1 * scale];
    if edges.iter().any(|edge| !edge.is_finite()) {
        return UNCLIPPED;
    }
    let lo = |v: f32| (crate::math::floor(v).max((i32::MIN / 4) as f32) as i32).saturating_sub(margin);
    let hi = |v: f32| (crate::math::ceil(v).min((i32::MAX / 4) as f32) as i32).saturating_add(margin);
    IRect { x0: lo(edges[0]), y0: lo(edges[1]), x1: hi(edges[2]), y1: hi(edges[3]) }
}

/// The device pixels lying entirely inside a logical rectangle.
pub(super) fn inner_px(x0: f32, y0: f32, x1: f32, y1: f32, scale: f32) -> IRect {
    let edges = [x0 * scale, y0 * scale, x1 * scale, y1 * scale];
    if edges.iter().any(|edge| !edge.is_finite() || edge.abs() > (i32::MAX / 4) as f32) {
        return IRect::default();
    }
    let r = IRect {
        x0: crate::math::ceil(edges[0]) as i32,
        y0: crate::math::ceil(edges[1]) as i32,
        x1: crate::math::floor(edges[2]) as i32,
        y1: crate::math::floor(edges[3]) as i32,
    };
    if damage::is_empty(&r) { IRect::default() } else { r }
}

pub(super) fn px_bounds(bounds: &Bounds, grow: f32, scale: f32, margin: i32) -> IRect {
    px(bounds.x - grow, bounds.y - grow, bounds.right() + grow, bounds.bottom() + grow, scale, margin)
}

pub(super) fn max4(values: &[f32; 4]) -> f32 {
    values.iter().fold(0.0f32, |max, &v| max.max(v))
}

/// A color as the frame buffer stores it: RGBA, eight bits each.
pub(crate) fn rgba8(color: Rgba) -> u32 {
    let channel = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
    (channel(color.r) << 24) | (channel(color.g) << 16) | (channel(color.b) << 8) | channel(color.a)
}

/// The two rectangles a rounded rectangle holds whole, as device pixels
/// lying entirely inside: its full height between the corner columns, and
/// its full width between the corner rows. Together, all but its corners.
pub(super) fn rounded_cross(x0: f32, y0: f32, x1: f32, y1: f32, radius: f32, scale: f32) -> [IRect; 2] {
    [inner_px(x0 + radius, y0, x1 - radius, y1, scale), inner_px(x0, y0 + radius, x1, y1 - radius, scale)]
}

/// The larger of `rounded_cross`'s rectangles.
pub(super) fn rounded_interior(x0: f32, y0: f32, x1: f32, y1: f32, radius: f32, scale: f32) -> IRect {
    let [tall, wide] = rounded_cross(x0, y0, x1, y1, radius, scale);
    let area = |r: &IRect| if damage::is_empty(r) { 0 } else { (r.x1 - r.x0) as i64 * (r.y1 - r.y0) as i64 };
    if area(&tall) >= area(&wide) { tall } else { wide }
}

/// Pixels a clip with these bounds and radii leaves whole: inside its edges
/// and away from its rounded corners.
pub(super) fn clip_interior(bounds: &Bounds, radius: &[f32; 4], scale: f32) -> IRect {
    rounded_interior(bounds.x, bounds.y, bounds.right(), bounds.bottom(), max4(radius), scale)
}

/// A solid fill's opaque interior: inside its border and away from its
/// rounded corners, every pixel is the fill color, whatever lies below.
pub(super) fn opaque_of(op: &PaintOp, scale: f32) -> (IRect, u32) {
    if let PaintOp::Quad { bounds, background: Some(Background::Solid(fill)), border, radius, opacity, .. } = op {
        let color = rgba8(*fill);
        if *opacity == 1.0 && color & 0xff == 0xff {
            // Inside the border; the inner corners curve no more than the
            // outer ones.
            let inset = max4(border);
            let rect = rounded_interior(bounds.x + inset, bounds.y + inset, bounds.right() - inset, bounds.bottom() - inset, max4(radius), scale);
            if !damage::is_empty(&rect) {
                return (rect, color);
            }
        }
    }
    (IRect::default(), 0)
}

/// Where `op` covers pixels only wholly or not at all. A quad with
/// whole-pixel edges and borders, square corners and no shadow: everywhere.
/// Another quad: inside its border ring, away from its corners (filled
/// wholly, or not at all), unless a shadow could show through a
/// translucent fill. Anything else: its opaque interior.
pub(super) fn flat_of(op: &PaintOp, opaque: IRect, scale: f32) -> [IRect; 2] {
    if let PaintOp::Quad { bounds, background, border, dashed, radius, shadows, opacity, .. } = op {
        let whole = |v: f32| (v * scale - crate::math::round(v * scale)).abs() < 1e-3;
        let solid = matches!(background, None | Some(Background::Solid(_)));
        if shadows.is_empty()
            && solid
            && !*dashed
            && radius.iter().all(|&r| r == 0.0)
            && [bounds.x, bounds.y, bounds.right(), bounds.bottom()].into_iter().chain(*border).all(whole)
        {
            let all = px_bounds(bounds, 0.0, scale, 0);
            return [all, all];
        }
        let see_through = *opacity < 1.0 || !matches!(background, Some(Background::Solid(fill)) if rgba8(*fill) & 0xff == 0xff);
        // An inset shadow draws inside the box: nothing is flat there.
        if shadows.iter().any(|shadow| shadow.inset) {
            return [opaque, IRect::default()];
        }
        if shadows.is_empty() || !see_through {
            let inset = max4(border);
            return rounded_cross(bounds.x + inset, bounds.y + inset, bounds.right() - inset, bounds.bottom() - inset, max4(radius), scale);
        }
    }
    [opaque, IRect::default()]
}

/// A glyph's ink box at `size` pixels with baseline origin `(x, y)`,
/// slanted by `skew`, in logical pixels: `[left, top, right, bottom]`.
/// The renderer maps an outline point (gx, gy) to
/// (x + size * (gx + skew * gy), y - size * gy).
pub(super) fn glyph_box(ink: [f32; 4], x: f32, y: f32, size: f32, skew: f32) -> [f32; 4] {
    let [x0, y0, x1, y1] = ink;
    let (slant0, slant1) = (skew * size * y0, skew * size * y1);
    [x + size * x0 + slant0.min(slant1), y - size * y1, x + size * x1 + slant0.max(slant1), y - size * y0]
}

/// A glyph's footprint: the pixels its ink box touches. Antialiasing only
/// shades pixels the outline passes through, and the outline stays within
/// its control points.
pub(super) fn glyph_footprint(ink: Option<[f32; 4]>, x: f32, y: f32, size: f32, skew: f32, scale: f32) -> IRect {
    let Some(ink) = ink else { return IRect::default() };
    let [left, top, right, bottom] = glyph_box(ink, x, y, size, skew);
    px(left, top, right, bottom, scale, 0)
}

/// A glyph run's footprint: the pixels its glyphs' ink boxes touch. Kept
/// out of line: inlined into the segment loop it measured slower (callgrind,
/// full repaint of 10,000 rows).
#[allow(clippy::too_many_arguments)]
#[inline(never)]
pub(super) fn run_footprint(text: &mut TextSystem, glyphs: &GlyphPlanes, font: u32, size: f32, skew: f32, start: usize, end: usize, scale: f32) -> IRect {
    let mut b = [f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY];
    let slot = text.ink_slot(font);
    for g in start..end {
        if let Some(ink) = text.ink_in(slot, font, glyphs.ids[g]) {
            let [left, top, right, bottom] = glyph_box(ink, glyphs.x[g], glyphs.y[g], size, skew);
            b = [b[0].min(left), b[1].min(top), b[2].max(right), b[3].max(bottom)];
        }
    }
    if b[0] > b[2] { IRect::default() } else { px(b[0], b[1], b[2], b[3], scale, 0) }
}

/// A conservative footprint of `op`: every pixel a renderer can
/// change while drawing it, antialiasing and shadows included. Shapes shade
/// only the pixels their outline touches; shadows blur beyond it. A glyph
/// run's is `run`, from its glyphs.
pub(super) fn footprint(op: &PaintOp, run: IRect, scale: f32) -> IRect {
    match op {
        PaintOp::Quad { bounds, shadows, .. } => {
            let mut rect = px_bounds(bounds, 0.0, scale, 0);
            // An inset shadow stays inside the box.
            for shadow in shadows.iter().filter(|shadow| !shadow.inset) {
                // A canvas shadow blurs with sigma blur / 2; three sigma,
                // the spread and the offset bound it.
                let reach = 2.0 * shadow.blur + shadow.spread.max(0.0) + shadow.x.abs().max(shadow.y.abs());
                rect = damage::union(&rect, &px_bounds(bounds, reach, scale, 2));
            }
            rect
        }
        PaintOp::Glyphs { .. } => run,
        PaintOp::Path { bounds, view, commands, stroke, .. } => {
            let sx = if view.0 > 0.0 { bounds.width / view.0 } else { 1.0 };
            let sy = if view.1 > 0.0 { bounds.height / view.1 } else { 1.0 };
            let (mut x0, mut y0, mut x1, mut y1) = (f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY);
            let mut add = |x: f32, y: f32, r: f32| {
                x0 = x0.min(x - r);
                y0 = y0.min(y - r);
                x1 = x1.max(x + r);
                y1 = y1.max(y + r);
            };
            for command in commands {
                match *command {
                    PathCommand::MoveTo(x, y) | PathCommand::LineTo(x, y) => add(x, y, 0.0),
                    PathCommand::QuadTo(cx, cy, x, y) => {
                        add(cx, cy, 0.0);
                        add(x, y, 0.0);
                    }
                    PathCommand::CubicTo(ax, ay, bx, by, x, y) => {
                        add(ax, ay, 0.0);
                        add(bx, by, 0.0);
                        add(x, y, 0.0);
                    }
                    // An arc stays within its radii of its endpoint (and of
                    // the previous point, already added).
                    PathCommand::ArcTo(rx, ry, _, _, x, y) => add(x, y, 2.0 * rx.abs().max(ry.abs())),
                    PathCommand::Close => {}
                }
            }
            if x0 > x1 {
                return IRect::default();
            }
            let grow = stroke.map_or(0.0, |(_, width)| width);
            px(bounds.x + x0 * sx - grow, bounds.y + y0 * sy - grow, bounds.x + x1 * sx + grow, bounds.y + y1 * sy + grow, scale, 1)
        }
        PaintOp::Icon { bounds, stroke_width, .. } => {
            let unit = bounds.width.min(bounds.height) / 24.0;
            px_bounds(bounds, stroke_width * unit, scale, 1)
        }
        PaintOp::Image { bounds, .. } => px_bounds(bounds, 0.0, scale, 1),
        PaintOp::PushClip { .. } | PaintOp::PushLayer { .. } | PaintOp::PushTransform { .. } | PaintOp::PopClip | PaintOp::Shift { .. } => IRect::default(),
    }
}

/// A dirty walk can reuse the previous element's retired allocations
/// once the diff has read both segments. One head and two small bodies
/// per frame, keeping text buffers separate from boxes with no glyphs.
#[derive(Default)]
pub(super) struct SegmentRecycle {
    head: Option<Box<SegmentHead>>,
    bodies: [Option<Box<SegmentBody>>; 2],
}

impl SegmentRecycle {
    pub(super) fn retire(&mut self, kind: NodeKind, old: Segment) {
        let Some(mut head) = old.head else { return };
        if let Some(body) = head.body.take() {
            self.keep_body(kind, body);
        }
        *head = SegmentHead::default();
        self.head = Some(head);
    }

    fn keep_body(&mut self, kind: NodeKind, mut body: Box<SegmentBody>) {
        let slot = &mut self.bodies[usize::from(kind == NodeKind::Text)];
        if slot.is_some() { return; }
        // Refuse a previous frame's document or chart sized arrays.
        // Exhaustive destructuring makes adding a field require a reset.
        let SegmentBody { ops, glyphs: GlyphPlanes { ids, x, y }, footprints, opaque, flat, clip, transformed_glyphs } = &mut *body;
        if ops.capacity().max(footprints.capacity()).max(opaque.capacity()).max(flat.capacity()) > 16
            || ids.capacity().max(x.capacity()).max(y.capacity()) > 256
        {
            return;
        }
        ops.clear();
        ids.clear();
        x.clear();
        y.clear();
        footprints.clear();
        opaque.clear();
        flat.clear();
        *clip = None;
        *transformed_glyphs = false;
        *slot = Some(body);
    }
}

/// Compute `el`'s segment from its style, layout and inherited state.
pub(crate) fn compute_segment(tree: &Elements, text: &mut TextSystem, el: El, data: &Node, inherited: &Inherited, scale: f32) -> Segment {
    // The reference path always starts with fresh storage.
    compute_segment_at(tree, text, el, data, inherited, scale, || raw_bounds(tree, el), &mut SegmentRecycle::default())
}

/// `compute_segment` for an element whose `raw_bounds` `bounds` gives.
pub(super) fn compute_segment_at(tree: &Elements, text: &mut TextSystem, el: El, data: &Node, inherited: &Inherited, scale: f32, bounds: impl FnOnce() -> Option<Bounds>, recycle: &mut SegmentRecycle) -> Segment {
    if !inherited.visible || !Graph::visible(data) {
        return Segment::default();
    }
    // Built where it is laid out, then moved where it shows (`mapped`).
    let Some(absolute) = bounds() else { return Segment::default() };
    let mut segment = Segment { head: recycle.head.take(), ..Segment::default() };
    let shown = tree.view(el).map_or(Affine2::IDENTITY, transform_of);
    // Local unless it is turned or reads its children's places (gap rules).
    let (bounds, origin, local) = if is_local(data, &shown) {
        localized(&absolute, scale)
    } else {
        (absolute, (0, 0), None)
    };
    let resolved_text = if *data.sets_text { data.style.text.inherit(&inherited.text) } else { inherited.text };
    let opacity = if data.effect_root { inherited.opacity } else { inherited.opacity * data.style.opacity };
    segment.shown_opacity = if inherited.visible && Graph::visible(data) { inherited.opacity * data.style.opacity } else { 0.0 };
    let sided_style = sided(data);
    let style = &*sided_style;
    segment.bounds = px_bounds(&shown.rect(&bounds), 0.0, scale, 0);
    // Keep the initial body on the stack. Empty boxes never need a heap body.
    let mut spare = recycle.bodies[usize::from(data.kind == NodeKind::Text)].take();
    let mut fresh = SegmentBody::default();
    let body = spare.as_deref_mut().unwrap_or(&mut fresh);
    let ops = &mut body.ops;
    let glyphs = &mut body.glyphs;
    // Whether a recorded scene brought clips, transforms or layers (`CanvasOp::Scene`).
    let mut groups = false;
    if style.visible.unwrap_or(!inherited.hidden) {
        let has_border = style.border.iter().any(|&w| w > 0.0);
        if style.bg.is_some() || has_border || !style.shadows.is_empty() {
            let theme_border = || crate::theme::colors().border.resolve(&crate::theme::current_theme());
            // Written out: the array `map` here is not always inlined, and
            // this runs for every box painted.
            let sides = &style.border_color;
            let border_color = [sides[0].unwrap_or_else(theme_border), sides[1].unwrap_or_else(theme_border), sides[2].unwrap_or_else(theme_border), sides[3].unwrap_or_else(theme_border)];
            let radius = crate::paint::corner_radii(bounds.width, bounds.height, style.radius);
            ops.push(PaintOp::Quad { bounds, background: style.bg.clone(), border: style.border, border_color, dashed: style.dashed, radius, corners: style.corners, shadows: style.shadows.clone(), opacity });
        }
        if style.gap_rules.iter().any(Option::is_some) {
            gap_rules(tree, el, style, opacity, ops);
        }
        if style.outline.iter().any(|&w| w > 0.0) {
            let color = style.outline_color.unwrap_or_else(|| crate::theme::colors().ring.resolve(&crate::theme::current_theme()));
            ops.push(outline_quad(bounds, style, color, opacity));
        }
        let content = Bounds::new(
            bounds.x + style.padding[3] + style.border[3],
            bounds.y + style.padding[0] + style.border[0],
            bounds.width - style.padding[1] - style.padding[3] - style.border[1] - style.border[3],
            bounds.height - style.padding[0] - style.padding[2] - style.border[0] - style.border[2],
        );
        // An image fills the content box, under the element's text and
        // drawing and under its children.
        if let Some(image) = data.image() {
            ops.push(PaintOp::Image { bounds: content, image, opacity });
        }
        if data.kind == NodeKind::Text
            && let Some(own) = data.block()
            && own.font.is_some()
        {
            let resolved = &mut data.text_style();
            // `text_fit`: the text set again at the size that fits the box.
            let fitted = if resolved.fit && own.width > content.width + 0.01 && own.width > 0.0 {
                let ratio = (content.width / own.width).max(0.05);
                resolved.size *= ratio;
                resolved.line_height *= ratio;
                Some(text.layout_rich(data.text(), crate::text::TextFormat { size: own.format.size * ratio, line_height: own.format.line_height * ratio, ..own.format }, &[], data.text_spans()))
            } else {
                None
            };
            let block = fitted.as_ref().unwrap_or(own);
            let font = block.font.or(own.font).unwrap_or_default();
            // A fitting text is one line, at the size that fits.
            // The last row its shape leaves room on, when its lines follow it.
            let mut shape_last = None;
            let lines = if resolved.no_wrap || resolved.fit { block.lines(None) }
                else if matches!(style.containment, craft_flat::declare::Containment::FollowShape | craft_flat::declare::Containment::FollowShapeCenter) {
                    // Its lines follow its outline (`GEOMETRY.md` §6).
                    let rows = crate::text::shaped_rows(style.radius, style.corners, [bounds.width, bounds.height],
                        [content.x - bounds.x, content.y - bounds.y, content.width, content.height], block.format.line_height);
                    shape_last = rows.last().map(|row| row.row);
                    if style.containment == craft_flat::declare::Containment::FollowShapeCenter { block.centred_shaped_lines(&rows, content.width, scale) }
                    else { block.shaped_lines(&rows, content.width, scale) }
                }
                else { block.wrapped_lines(content.width, scale, resolved.wrap) };
            let (shown, cut) = resolved.shown_shaped_lines(&lines, shape_last);
            let ellipsis = if resolved.ellipsis || cut { text.ellipsis(font, resolved.size) } else { None };
            let lines = &lines[..shown];
            let align = match sided_align(resolved.align, data.rtl()) {
                TextAlign::Left => 0.0,
                TextAlign::Center => 0.5,
                TextAlign::Right => 1.0,
            };
            let start = glyphs.len() as u32;
            let mut spans = Vec::new();
            // Runs with their own styles (`Text::spans`); a text transform
            // moves the bytes they cover, so it drops them.
            let runs = if resolved.transform == crate::style::Transform::None { data.text_spans() } else { &[] };
            let decorated = resolved.decoration != Decoration::None
                || runs.iter().any(|run| run.style.decoration.is_some_and(|decoration| decoration != Decoration::None));
            let cuts = crate::text::Cut { ellipsis, last: cut, middle: resolved.middle };
            // A box sized to its text is snapped to device pixels and may end
            // a fraction of one short of it: that is no overflow, and does not
            // cut the text (an ellipsis would take whole letters).
            let room = if block.width > content.width && (block.width - content.width) * scale <= 1.0 { block.width } else { content.width };
            block.place(lines, content.x, content.y, room, align, cuts, glyphs, decorated.then_some(&mut spans));
            let end = glyphs.len() as u32;
            let skew = if resolved.italic { 0.2 } else { 0.0 };
            // Bound a long text run's footprint so incremental replay can
            // skip the glyphs above and below a scrolling viewport.
            let band_rows = 8;
            let banded = lines.len() > 64 && (!runs.is_empty() || (!decorated && ellipsis.is_none()));
            let grouped = banded || !runs.is_empty();
            let placed = if grouped { block.placed(lines, room, cuts) } else { Vec::new() };
            if grouped && placed.len() as u32 == end - start {
                // Rich text: each glyph takes its run's color, slant and
                // decoration by the byte it starts at (an ellipsis takes the
                // element's), and its font from the shaping.
                let mut lookup = crate::text::SpanLookup::new(runs);
                let mut look = |glyph: &crate::text::Placed| {
                    let style = lookup.at(glyph.byte);
                    (
                        glyph.font,
                        style.color.unwrap_or(resolved.color),
                        if style.italic.unwrap_or(resolved.italic) { 0.2 } else { 0.0 },
                        style.decoration.unwrap_or(resolved.decoration),
                    )
                };
                // One glyph run per stretch of one font, color and slant.
                if let Some((first, rest)) = placed.split_first() {
                    let (mut font, mut color, mut skew, _) = look(first);
                    let mut band = first.line / band_rows;
                    let mut run = start;
                    for (i, glyph) in rest.iter().enumerate() {
                        let (next_font, next_color, next_skew, _) = look(glyph);
                        let next_band = glyph.line / band_rows;
                        if (font, color, skew) != (next_font, next_color, next_skew) || (banded && band != next_band) {
                            let stop = start + i as u32 + 1;
                            ops.push(PaintOp::Glyphs { font, size: resolved.size, color, skew, opacity, start: run, end: stop });
                            (font, color, skew) = (next_font, next_color, next_skew);
                            band = next_band;
                            run = stop;
                        }
                    }
                    ops.push(PaintOp::Glyphs { font, size: resolved.size, color, skew, opacity, start: run, end });
                }
                // Decorations: under each stretch of glyphs of one line,
                // decoration and color that touch.
                if decorated {
                    let (underline, strikeout) = block.decorations();
                    let mut open: Option<(u32, Decoration, Rgba, f32, f32)> = None;
                    let mut marks = Vec::new();
                    for (i, glyph) in placed.iter().enumerate() {
                        let (_, color, _, decoration) = look(glyph);
                        if decoration == Decoration::None { continue; }
                        let left = glyphs.get(start as usize + i).x;
                        let right = left + glyph.advance;
                        match &mut open {
                            Some((line, kind, tint, from, to)) if *line == glyph.line && *kind == decoration && *tint == color && left <= *to + 0.5 && right >= *from - 0.5 => {
                                *from = from.min(left);
                                *to = to.max(right);
                            }
                            _ => {
                                marks.extend(open.take());
                                open = Some((glyph.line, decoration, color, left, right));
                            }
                        }
                    }
                    marks.extend(open);
                    for (line, decoration, color, from, to) in marks {
                        let Some(&(_, baseline, _)) = spans.get(line as usize) else { continue };
                        let (offset, thickness) = if decoration == Decoration::Underline { underline } else { strikeout };
                        ops.push(PaintOp::Quad {
                            bounds: Bounds::new(from, baseline + offset, to - from, thickness),
                            background: Some(Background::Solid(color)),
                            border: [0.0; 4],
                            border_color: [Rgba::TRANSPARENT; 4],
                            dashed: false,
                            radius: [0.0; 4],
                            corners: 2.0,
                            shadows: Vec::new(),
                            opacity,
                        });
                    }
                }
            } else {
                font_runs(block.placed_fonts(lines, room, cuts), font, start, end, |font, start, end| {
                    ops.push(PaintOp::Glyphs { font, size: resolved.size, color: resolved.color, skew, opacity, start, end });
                });
            if decorated {
                let (underline, strikeout) = block.decorations();
                let (offset, thickness) = if resolved.decoration == Decoration::Underline { underline } else { strikeout };
                for (left, baseline, width) in spans {
                    ops.push(PaintOp::Quad {
                        bounds: Bounds::new(left, baseline + offset, width, thickness),
                        background: Some(Background::Solid(resolved.color)),
                        border: [0.0; 4],
                        border_color: [Rgba::TRANSPARENT; 4],
                        dashed: false,
                        radius: [0.0; 4],
                        corners: 2.0,
                        shadows: Vec::new(),
                        opacity,
                    });
                }
            }
            }
        }
        if let Some(canvas) = data.canvas() {
            for op in canvas.iter() {
                match op {
                    CanvasOp::Path { commands, fill, stroke } => ops.push(PaintOp::Path {
                        bounds: Bounds::new(bounds.x, bounds.y, 1.0, 1.0),
                        view: (1.0, 1.0),
                        commands: commands.clone(),
                        fill: *fill,
                        stroke: *stroke,
                        opacity,
                    }),
                    CanvasOp::Text { x, y, text: label, size, color, align } => {
                        let format = TextFormat { size: *size, line_height: size * 1.2, ..TextFormat::default() };
                        let block = text.layout(label, format);
                        let Some(font) = block.font else { continue };
                        let lines = block.lines(None);
                        let width = lines.first().map_or(0.0, |line| line.width);
                        let left = match align {
                            TextAlign::Left => *x,
                            TextAlign::Center => x - width / 2.0,
                            TextAlign::Right => x - width,
                        };
                        let start = glyphs.len() as u32;
                        // `y` is the baseline; place the line box around it.
                        let top = bounds.y + y - block.baseline();
                        block.place(&lines, bounds.x + left, top, width, 0.0, crate::text::Cut::default(), glyphs, None);
                        let end = glyphs.len() as u32;
                        font_runs(block.placed_fonts(&lines, width, crate::text::Cut::default()), font, start, end, |font, start, end| {
                            ops.push(PaintOp::Glyphs { font, size: *size, color: *color, skew: 0.0, opacity, start, end });
                        });
                    }
                    CanvasOp::Scene { scene, x, y, scale: zoom } => {
                        // Trace frames already use logical coordinates. Resolve
                        // device offsets in a raw frame before scaling it.
                        let resolved;
                        let scene = if scene.iter().any(|op| matches!(op, PaintOp::Shift { .. })) {
                            resolved = scene.resolved(scale);
                            &resolved
                        } else {
                            scene.as_ref()
                        };
                        let at = Affine2 { sx: *zoom, sy: *zoom, tx: bounds.x + x, ty: bounds.y + y };
                        let offset = glyphs.len() as u32;
                        let mut open = 0usize;
                        for op in scene.iter() {
                            let mut op = mapped(op, at);
                            match &mut op {
                                PaintOp::PushTransform { .. } | PaintOp::PushClip { .. } | PaintOp::PushLayer { .. } => {
                                    open += 1;
                                    groups = true;
                                }
                                PaintOp::PopClip if open == 0 => continue,
                                PaintOp::PopClip => open -= 1,
                                PaintOp::Shift { .. } => continue,
                                PaintOp::Glyphs { opacity: own, start, end, .. } => {
                                    *own *= opacity;
                                    *start += offset;
                                    *end += offset;
                                }
                                PaintOp::Quad { opacity: own, .. } | PaintOp::Path { opacity: own, .. }
                                | PaintOp::Icon { opacity: own, .. } | PaintOp::Image { opacity: own, .. } => *own *= opacity,
                            }
                            ops.push(op);
                        }
                        // An incomplete recording cannot clip the rest of the host.
                        ops.extend((0..open).map(|_| PaintOp::PopClip));
                        let placed = &scene.glyphs;
                        glyphs.ids.extend_from_slice(&placed.ids);
                        glyphs.x.extend(placed.x.iter().map(|x| at.sx * x + at.tx));
                        glyphs.y.extend(placed.y.iter().map(|y| at.sy * y + at.ty));
                    }
                }
            }
        }
        if let Some(icon) = data.icon() {
            let path = if data.rtl() { icon.mirrored.unwrap_or(icon.data) } else { icon.data };
            ops.push(PaintOp::Icon { bounds: content, data: path, color: resolved_text.color, stroke_width: icon.stroke_width, fill: icon.fill, opacity });
        }
    }
    if !shown.is_identity() {
        for op in &mut body.ops { *op = mapped(op, shown); }
        for x in &mut body.glyphs.x {
            *x = shown.sx * *x + shown.tx;
        }
        for y in &mut body.glyphs.y {
            *y = shown.sy * *y + shown.ty;
        }
    }
    body.footprints.reserve_exact(body.ops.len());
    body.opaque.reserve_exact(body.ops.len());
    body.flat.reserve_exact(body.ops.len());
    for op in &body.ops {
        let run = match *op {
            PaintOp::Glyphs { font, size, skew, start, end, .. } => run_footprint(text, &body.glyphs, font, size, skew, start as usize, end as usize, scale),
            _ => IRect::default(),
        };
        let opaque = opaque_of(op, scale);
        body.footprints.push(footprint(op, run, scale));
        body.opaque.push(opaque);
        body.flat.push(flat_of(op, opaque.0, scale));
    }
    if groups {
        nested_groups(body, scale);
    }
    segment.drawn = body.footprints.iter().fold(IRect::default(), |drawn, footprint| damage::union(&drawn, footprint));
    if clips(data) {
        body.clip = Some(segment_clip(&absolute, data, &shown));
    }
    // At opacity 0 every operation leaves every pixel as it is: it paints
    // nothing, so an element that mounts or sits invisible costs no repaint.
    if opacity <= 0.0 {
        body.ops.clear();
        body.glyphs = GlyphPlanes::default();
        body.footprints.clear();
        body.opaque.clear();
        body.flat.clear();
        segment.drawn = IRect::default();
    }
    if !body.ops.is_empty() || body.clip.is_some() {
        segment.body = Some(spare.unwrap_or_else(|| Box::new(fresh)));
    } else if let Some(body) = spare {
        recycle.keep_body(data.kind, body);
    }
    segment.set_local(local);
    segment.translate(origin.0, origin.1);
    segment
}

/// A recorded frame's groups live inside one segment. Changes to either
/// delimiter must damage everything drawn through it. Clips and transforms
/// also invalidate the original opaque interiors of their contents.
fn nested_groups(body: &mut SegmentBody, scale: f32) {
    // Each drawable contributes only to its innermost group. On close,
    // forward the group's union once to its parent, even for deeply
    // nested clips. All footprints are in the same device space.
    struct Group {
        start: usize,
        outer: Option<Mat>,
        held: IRect,
    }
    let mut open = Vec::new();
    let mut transform: Option<Mat> = None;
    for i in 0..body.ops.len() {
        match body.ops[i] {
            PaintOp::PushTransform { matrix: [a, b, c, d, e, f] } => {
                open.push(Group { start: i, outer: transform, held: IRect::default() });
                let local = Mat { a, b, c, d, e: e * scale, f: f * scale };
                transform = Some(transform.map_or(local, |outer| outer.then(local)));
            }
            PaintOp::PushClip { .. } | PaintOp::PushLayer { .. } => {
                open.push(Group { start: i, outer: transform, held: IRect::default() });
            }
            PaintOp::PopClip => {
                let Some(Group { start, outer, held }) = open.pop() else { continue };
                body.footprints[start] = held;
                body.footprints[i] = held;
                transform = outer;
                if let Some(parent) = open.last_mut() { parent.held = damage::union(&parent.held, &held); }
            }
            _ => {
                let Some(group) = open.last_mut() else { continue };
                if let Some(matrix) = transform {
                    body.footprints[i] = matrix.rect(body.footprints[i]);
                    body.transformed_glyphs |= matches!(body.ops[i], PaintOp::Glyphs { .. });
                }
                group.held = damage::union(&group.held, &body.footprints[i]);
                body.opaque[i] = (IRect::default(), 0);
                body.flat[i] = [IRect::default(); 2];
            }
        }
    }
}

/// The clip an element applies to its children, in content space.
pub(super) fn segment_clip(absolute: &Bounds, data: &Node, shown: &Affine2) -> (Bounds, [f32; 4]) {
    let (inner, radius) = clip_box(absolute, data);
    shape_of(&inner, radius, shown)
}

/// `bounds` as a local segment builds it: at its remainder of a whole
/// device pixel, with that pixel (the origin) and the segment's key. A
/// position within 1/1024 device pixel of a whole one counts as whole, so
/// that snapped layouts (whose edges are whole device pixels up to
/// rounding) move without changing their operations.
#[inline]
pub(super) fn localized(bounds: &Bounds, scale: f32) -> (Bounds, (i32, i32), Option<[u32; 5]>) {
    let split = |v: f32| split_px(v, scale);
    match (split(bounds.x), split(bounds.y)) {
        (Some((ix, fx)), Some((iy, fy))) => {
            let key = [fx.to_bits(), fy.to_bits(), bounds.width.to_bits(), bounds.height.to_bits(), scale.to_bits()];
            (Bounds::new(fx, fy, bounds.width, bounds.height), (ix, iy), Some(key))
        }
        _ => (*bounds, (0, 0), None),
    }
}

/// Append an operation at the segment origin. An embedded transform acts
/// after the renderer's Shift, so its pivot must include the place offset too.
pub(crate) fn append_op(
    scene: &mut Scene, segment: &Segment, index: usize, (dx, dy): (f32, f32), shift: (f32, f32),
) {
    match segment.ops[index] {
        PaintOp::PushTransform { .. } => {
            let translation = Affine2 { tx: dx + shift.0, ty: dy + shift.1, ..Affine2::IDENTITY };
            scene.ops.push(mapped(&segment.ops[index], translation));
        }
        PaintOp::Glyphs { font, size, color, skew, opacity, start, end } => {
            let base = scene.glyphs.len() as u32;
            let (s, e) = (start as usize, end as usize);
            scene.glyphs.ids.extend_from_slice(&segment.glyphs.ids[s..e]);
            crate::simd::extend_offset(&mut scene.glyphs.x, &segment.glyphs.x[s..e], dx);
            crate::simd::extend_offset(&mut scene.glyphs.y, &segment.glyphs.y[s..e], dy);
            scene.ops.push(PaintOp::Glyphs { font, size, color, skew, opacity, start: base, end: base + (end - start) });
        }
        ref op => scene.ops.push(if dx == 0.0 && dy == 0.0 { op.clone() } else { crate::paint::translated(op, dx, dy) }),
    }
}
