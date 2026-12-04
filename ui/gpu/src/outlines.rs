//! Outline records for the shader, built once and kept: glyphs from the
//! app's outlines (ems), icons from their SVG data, paths from their
//! commands. Fills go through `craft_ui::render::outline` (the verified
//! monotonic decomposition and band layout, overlaps resolved); strokes are
//! flattened to segments, whose round-capped, round-joined stroke is the set
//! of points within half the width of them.

use craft_ui::exhaustive;
use craft_ui::render::PathCommand;
use craft_ui::text::FontKey;
use craft_ui::render::outline::{self, Element, Record};
use kurbo::{BezPath, PathEl, Point, SvgArc, Vec2};
use std::collections::HashMap;

/// A record's place in the outline buffer and its bounds in local units.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Entry {
    pub offset: u32,
    pub bounds: [f32; 4],
}

/// The records, as the buffer the shader reads holds them.
#[derive(Default)]
pub(crate) struct Outlines {
    pub words: Vec<f32>,
    glyphs: HashMap<(FontKey, u32), Option<Entry>>,
    icons: HashMap<(usize, bool), Option<Entry>>,
    paths: HashMap<(u64, bool), Option<Entry>>,
}

fn elements(path: &BezPath) -> Vec<Element> {
    let f = |p: Point| [p.x as f32, p.y as f32];
    path.elements().iter().map(|el| match *el {
        PathEl::MoveTo(p) => Element::Move(f(p)),
        PathEl::LineTo(p) => Element::Line(f(p)),
        PathEl::QuadTo(c, p) => Element::Quad(f(c), f(p)),
        PathEl::CurveTo(a, b, p) => Element::Cubic(f(a), f(b), f(p)),
        PathEl::ClosePath => Element::Close,
    }).collect()
}

fn fill(elements: &[Element]) -> Option<Record> {
    let units = outline::units_for(outline::extent(elements));
    outline::fill_record(&outline::fill_pieces(elements, units), units)
}

/// A path's stroke as segments within `tolerance` of it, in a record.
fn stroke(path: &BezPath, tolerance: f64) -> Option<Record> {
    let mut points: Vec<[f64; 4]> = Vec::new();
    let (mut current, mut start) = (Point::ZERO, Point::ZERO);
    kurbo::flatten(path.elements().iter().copied(), tolerance, |el| match el {
        PathEl::MoveTo(p) => {
            current = p;
            start = p;
            // A lone point still draws a dot.
            points.push([p.x, p.y, p.x, p.y]);
        }
        PathEl::LineTo(p) => {
            points.push([current.x, current.y, p.x, p.y]);
            current = p;
        }
        PathEl::ClosePath => {
            points.push([current.x, current.y, start.x, start.y]);
            current = start;
        }
        _ => {}
    });
    let extent = points.iter().flatten().fold(0.0f64, |m, v| m.max(v.abs())) as f32;
    let units = outline::units_for(extent);
    let q = |v: f64| (v * f64::from(units)).round() as i64;
    let segments: Vec<[i64; 4]> = points.iter().map(|s| s.map(q)).collect();
    outline::stroke_record(&segments, units)
}

/// A path's commands, in its view box.
pub(crate) fn commands_path(commands: &[PathCommand]) -> BezPath {
    let mut path = BezPath::new();
    let mut current = Point::ZERO;
    let mut start = Point::ZERO;
    for command in commands {
        match (*command).into_exhaustive() {
            exhaustive::PathCommand::MoveTo(x, y) => {
                current = Point::new(x.into(), y.into());
                start = current;
                path.move_to(current);
            }
            exhaustive::PathCommand::LineTo(x, y) => {
                current = Point::new(x.into(), y.into());
                path.line_to(current);
            }
            exhaustive::PathCommand::QuadTo(cx, cy, x, y) => {
                current = Point::new(x.into(), y.into());
                path.quad_to(Point::new(cx.into(), cy.into()), current);
            }
            exhaustive::PathCommand::CubicTo(c1x, c1y, c2x, c2y, x, y) => {
                current = Point::new(x.into(), y.into());
                path.curve_to(Point::new(c1x.into(), c1y.into()), Point::new(c2x.into(), c2y.into()), current);
            }
            exhaustive::PathCommand::ArcTo(rx, ry, large, sweep, x, y) => {
                let to = Point::new(x.into(), y.into());
                let arc = SvgArc { from: current, to, radii: Vec2::new(rx.into(), ry.into()), x_rotation: 0.0, large_arc: large, sweep };
                match kurbo::Arc::from_svg_arc(&arc) {
                    Some(arc) => arc.to_cubic_beziers(0.1, |c1, c2, p| path.curve_to(c1, c2, p)),
                    None => path.line_to(to),
                }
                current = to;
            }
            exhaustive::PathCommand::Close => {
                path.close_path();
                current = start;
            }
        }
    }
    path
}

fn hash_commands(commands: &[PathCommand]) -> u64 {
    // FNV-1a over the commands' text form: their floats, exactly.
    let text = format!("{commands:?}");
    text.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

impl Outlines {
    fn add(&mut self, record: Option<Record>) -> Option<Entry> {
        let record = record?;
        let offset = self.words.len() as u32;
        self.words.extend_from_slice(&record.words);
        Some(Entry { offset, bounds: record.bounds })
    }

    /// A glyph's fill, its outline (ems, y up) from `outline` the first time.
    pub(crate) fn glyph(&mut self, font: FontKey, id: u32, outline: impl FnOnce() -> Vec<f32>) -> Option<Entry> {
        if let Some(entry) = self.glyphs.get(&(font, id)) {
            return *entry;
        }
        let entry = self.add(fill(&outline::glyph_elements(&outline())));
        self.glyphs.insert((font, id), entry);
        entry
    }

    /// An icon's fill or stroke, from its SVG data in a 24 × 24 box.
    pub(crate) fn icon(&mut self, data: &'static str, filled: bool) -> Option<Entry> {
        let key = (data.as_ptr() as usize, filled);
        if let Some(entry) = self.icons.get(&key) {
            return *entry;
        }
        let path = BezPath::from_svg(data).unwrap_or_default();
        let record = if filled { fill(&elements(&path)) } else { stroke(&path, 0.01) };
        let entry = self.add(record);
        self.icons.insert(key, entry);
        entry
    }

    /// A path's fill or stroke, in its view box of `view` units.
    pub(crate) fn path(&mut self, commands: &[PathCommand], view: (f32, f32), filled: bool) -> Option<Entry> {
        let key = (hash_commands(commands), filled);
        if let Some(entry) = self.paths.get(&key) {
            return *entry;
        }
        let path = commands_path(commands);
        let tolerance = (f64::from(view.0.max(view.1)) / 4000.0).max(1e-4);
        let record = if filled { fill(&elements(&path)) } else { stroke(&path, tolerance) };
        let entry = self.add(record);
        self.paths.insert(key, entry);
        entry
    }
}
