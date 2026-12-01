//! Text: HarfBuzz shaping (harfrust) on OpenType fonts, UAX #14 line breaking
//! and glyph outlines (skrifa) for the renderers.
//!
//! Shaping runs once per distinct string and font instance and is shared by
//! every node that shows it. A node's [`TextBlock`] scales that shaping to
//! its size and caches the lines for the last wrap width, so the layout
//! solver's measurements and the painter read the same lines.

pub mod sweep;
pub mod outline;

/// A plain 16 px format, for tests.
#[cfg(test)]
pub(crate) fn tests_format() -> TextFormat {
    TextFormat { size: 16.0, weight: 400, italic: false, tracking: 0.0, line_height: 24.0, rtl: false }
}
#[allow(unused_imports)]
use crate::alloc_prelude::*;
use alloc::rc::Rc;
use core::cell::RefCell;
use harfrust::{FontRef, ShapeOptions, ShapePlan, ShaperData, ShaperInstance, UnicodeBuffer};
use hashbrown::HashMap;
use skrifa::MetadataProvider;
use skrifa::raw::TableProvider;
use skrifa::instance::{Location, Size as FontSize};
use skrifa::outline::{DrawSettings, OutlinePen};

/// Inter (variable weight 100–900, Latin subset), the default UI font.
/// SIL Open Font License 1.1; see `assets/fonts/Inter-LICENSE.txt`.
#[cfg(feature = "font-inter")]
pub static INTER: &[u8] = include_bytes!("../assets/fonts/Inter.ttf");

/// A shaped font: a face at one weight. Glyph runs carry it to the renderer.
pub type FontKey = u32;

/// Add an OpenType (TrueType or CFF) font for text, such as one fetched at
/// startup on the web. Faces are chosen by weight and italic; a variable
/// font's weight axis covers every weight. Returns false when the font
/// cannot be read.
pub fn add_font(data: &'static [u8]) -> bool {
    crate::graph::add_font(data)
}

/// Drop the shaping and outline caches, keeping the fonts: for benchmarks
/// that measure cold text.
#[doc(hidden)]
pub fn clear_caches() {
    crate::graph::clear_text_caches();
}

/// How a text node's glyphs are set.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextFormat {
    /// Font size in logical pixels.
    pub size: f32,
    pub weight: u16,
    pub italic: bool,
    /// Extra advance after each glyph, in ems (Tailwind's `tracking-*`).
    pub tracking: f32,
    /// Line box height in logical pixels.
    pub line_height: f32,
    /// Paragraphs run right to left (the element's `Dir`): bidi's base level
    /// is right to left, so neutral characters at the ends go to its side.
    pub rtl: bool,
}

/// Vertical metrics of a font instance, in ems.
#[derive(Clone, Copy, Debug, Default)]
struct VMetrics {
    ascent: f32,
    descent: f32,
    underline: (f32, f32),
    strikeout: (f32, f32),
}

struct Instance {
    weight: f32,
    shaper: ShaperInstance,
    location: Location,
    metrics: VMetrics,
    plans: Vec<(harfrust::Script, harfrust::Direction, ShapePlan)>,
}

struct Face {
    font: FontRef<'static>,
    data: ShaperData,
    upem: f32,
    /// The weight axis range of a variable font.
    weight_axis: Option<(f32, f32)>,
    weight: f32,
    italic: bool,
    instances: Vec<Instance>,
}

/// Where a line may end: the glyph the next line starts at, and the end of
/// the visible glyphs before it (trailing spaces hang).
#[derive(Clone, Copy, Debug)]
struct Break {
    next: u32,
    end: u32,
}

/// A shaped paragraph, shared by every node that shows the same string in
/// the same font. Glyph data is stored as planes (one array per field), in
/// ems, so placement copies and adds whole runs with vector instructions.
struct Shaped {
    ids: Vec<u32>,
    advances: Vec<f32>,
    /// Glyph offsets, empty when every offset is zero (most Latin text).
    dx: Vec<f32>,
    dy: Vec<f32>,
    breaks: Vec<Break>,
    /// Each glyph's cluster: the byte its text starts at.
    clusters: Vec<u32>,
    /// Each glyph's bidi embedding level (odd: right to left); empty when
    /// the whole paragraph runs left to right.
    levels: Vec<u8>,
    /// Each glyph's font, when some come from a fallback font; empty when
    /// all are the paragraph's font.
    fonts: Vec<FontKey>,
}

impl Shaped {
    fn len(&self) -> usize {
        self.ids.len()
    }
}

/// The fonts and caches. One per UI.
pub(crate) struct TextSystem {
    faces: Vec<Face>,
    shaped: HashMap<(FontKey, bool), HashMap<Box<str>, Rc<Shaped>>>,
    shaped_count: usize,
    outlines: HashMap<(FontKey, u32), Rc<[f32]>>,
    /// Each font instance's glyph ink boxes, by glyph id, from the
    /// outlines: NaN not read yet, `x0 > x1` no ink.
    ink: Vec<(FontKey, Vec<[f32; 4]>)>,
}

const SHAPE_CACHE_LIMIT: usize = 16_384;

impl TextSystem {
    pub(crate) fn new() -> Self {
        #[allow(unused_mut)]
        let mut system = Self { faces: Vec::new(), shaped: HashMap::new(), shaped_count: 0, outlines: HashMap::new(), ink: Vec::new() };
        #[cfg(feature = "font-inter")]
        system.add_font(INTER);
        system
    }

    /// Add an OpenType font. Returns false when it cannot be read.
    pub(crate) fn add_font(&mut self, data: &'static [u8]) -> bool {
        let Ok(font) = FontRef::new(data) else { return false };
        let shaper_data = ShaperData::new(&font);
        let upem = font.head().map_or(1000.0, |head| f32::from(head.units_per_em()));
        let weight_axis = font.axes().iter().find(|axis| axis.tag() == harfrust::Tag::new(b"wght")).map(|axis| (axis.min_value(), axis.max_value()));
        let (weight, italic) = font.os2().map_or((400.0, false), |os2| (f32::from(os2.us_weight_class()), os2.fs_selection().bits() & 1 != 0));
        self.faces.push(Face { font, data: shaper_data, upem, weight_axis, weight, italic, instances: Vec::new() });
        true
    }

    pub(crate) fn clear_caches(&mut self) {
        self.shaped.clear();
        self.shaped_count = 0;
        self.outlines.clear();
        self.ink.clear();
    }

    /// The font instance for `weight` and `italic`: a variable face set to the
    /// weight, or the static face nearest to it.
    pub(crate) fn select(&mut self, weight: u16, italic: bool) -> Option<FontKey> {
        let weight = f32::from(weight);
        let face_index = (0..self.faces.len()).min_by_key(|&index| {
            let face = &self.faces[index];
            let distance = match face.weight_axis {
                Some((min, max)) if weight >= min && weight <= max => 0.0,
                _ => (face.weight - weight).abs(),
            };
            (u32::from(face.italic != italic) << 16) + distance as u32
        })?;
        Some(self.instance(face_index, weight))
    }

    /// Face `face_index` at `weight` (its nearest, for a static face).
    fn instance(&mut self, face_index: usize, weight: f32) -> FontKey {
        let face = &mut self.faces[face_index];
        let target = match face.weight_axis {
            Some((min, max)) => weight.clamp(min, max),
            None => face.weight,
        };
        let instance_index = match face.instances.iter().position(|instance| instance.weight == target) {
            Some(index) => index,
            None => {
                let variations = face.weight_axis.map(|_| ("wght", target));
                let shaper = ShaperInstance::from_variations(&face.font, variations);
                let location = face.font.axes().location(variations);
                let metrics = face.font.metrics(FontSize::unscaled(), &location);
                let em = |value: f32| value / face.upem;
                let decoration = |decoration: Option<skrifa::metrics::Decoration>, offset: f32, thickness: f32| {
                    decoration.map_or((offset, thickness), |d| (em(d.offset), em(d.thickness)))
                };
                let metrics = VMetrics {
                    ascent: em(metrics.ascent),
                    descent: em(-metrics.descent),
                    underline: decoration(metrics.underline, -0.1, 0.07),
                    strikeout: decoration(metrics.strikeout, 0.3, 0.07),
                };
                face.instances.push(Instance { weight: target, shaper, location, metrics, plans: Vec::new() });
                face.instances.len() - 1
            }
        };
        ((face_index as u32) << 16) | instance_index as u32
    }

    /// The first face other than `primary`'s that has every character of
    /// `text` (whitespace aside), for glyphs the primary lacks.
    fn fallback_face(&self, primary: FontKey, text: &str) -> Option<usize> {
        let primary_face = (primary >> 16) as usize;
        (0..self.faces.len()).filter(|&f| f != primary_face).find(|&f| {
            let charmap = self.faces[f].font.charmap();
            text.chars().filter(|c| !c.is_whitespace()).all(|c| charmap.map(c).is_some_and(|g| g.to_u32() != 0))
        })
    }

    fn face(&self, font: FontKey) -> (&Face, &Instance) {
        let face = &self.faces[(font >> 16) as usize];
        (face, &face.instances[(font & 0xffff) as usize])
    }

    /// Shape one run of `text` in one direction: glyph ids, advances (ems),
    /// offsets (ems), and clusters (bytes into `text`), in logical order.
    fn shape_run(&mut self, font: FontKey, text: &str, rtl: Option<bool>) -> (Vec<u32>, Vec<f32>, Vec<f32>, Vec<f32>, Vec<u32>) {
        let face = &mut self.faces[(font >> 16) as usize];
        let instance_index = (font & 0xffff) as usize;
        let scale = 1.0 / face.upem;
        let mut buffer = UnicodeBuffer::new();
        buffer.push_str(text);
        buffer.guess_segment_properties();
        if let Some(rtl) = rtl {
            buffer.set_direction(if rtl { harfrust::Direction::RightToLeft } else { harfrust::Direction::LeftToRight });
        }
        let (script, direction) = (buffer.script(), buffer.direction());
        // The plans are keyed by the segment properties; take them out while
        // the shaper borrows the instance.
        let mut plans = core::mem::take(&mut face.instances[instance_index].plans);
        let shaper = face.data.shaper(&face.font).instance(Some(&face.instances[instance_index].shaper)).build();
        let plan_index = match plans.iter().position(|(s, d, _)| *s == script && *d == direction) {
            Some(index) => index,
            None => {
                let language = buffer.language();
                plans.push((script, direction, ShapePlan::new(&shaper, direction, Some(script), language.as_ref(), &[])));
                plans.len() - 1
            }
        };
        let output = shaper.shape(buffer, ShapeOptions::new().plan(Some(&plans[plan_index].2)));
        face.instances[instance_index].plans = plans;
        let infos = output.glyph_infos();
        let positions = output.glyph_positions();
        let mut ids: Vec<u32> = infos.iter().map(|info| info.glyph_id).collect();
        let mut advances: Vec<f32> = positions.iter().map(|position| position.x_advance as f32 * scale).collect();
        let mut dx: Vec<f32> = positions.iter().map(|p| p.x_offset as f32 * scale).collect();
        let mut dy: Vec<f32> = positions.iter().map(|p| p.y_offset as f32 * scale).collect();
        let mut clusters: Vec<u32> = infos.iter().map(|info| info.cluster).collect();
        // A right-to-left run comes out in visual order: keep logical order,
        // and reorder per line when placing.
        if direction == harfrust::Direction::RightToLeft {
            ids.reverse();
            advances.reverse();
            dx.reverse();
            dy.reverse();
            clusters.reverse();
        }
        (ids, advances, dx, dy, clusters)
    }

    /// Shape one paragraph (no newlines), cached by string and font. Mixed
    /// directions (Arabic or Hebrew with Latin, say) are shaped by bidi
    /// level runs (Unicode's algorithm, `unicode_bidi`), and each glyph
    /// keeps its level, so lines break in logical order and `visual_xs`
    /// reorders each line for display.
    fn shape(&mut self, font: FontKey, text: &str, rtl: bool) -> Rc<Shaped> {
        if let Some(shaped) = self.shaped.get(&(font, rtl)).and_then(|strings| strings.get(text)) {
            return shaped.clone();
        }
        if self.shaped_count >= SHAPE_CACHE_LIMIT {
            self.shaped.clear();
            self.shaped_count = 0;
        }
        let (mut ids, mut advances, mut dx, mut dy, mut clusters, mut levels) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
        // Right to left, the paragraph's base level is right to left, so
        // even plain ASCII goes through bidi (its ends' neutrals move).
        let base = rtl.then(unicode_bidi::Level::rtl);
        let bidi = rtl || (!text.is_ascii() && {
            let info = unicode_bidi::BidiInfo::new(text, None);
            info.levels.iter().any(|level| level.number() != 0)
        });
        if bidi {
            let info = unicode_bidi::BidiInfo::new(text, base);
            let mut start = 0;
            while start < text.len() {
                let level = info.levels[start].number();
                let mut end = start;
                while end < text.len() && info.levels[end].number() == level {
                    end += text[end..].chars().next().map_or(1, char::len_utf8);
                }
                let (i, a, x, y, c) = self.shape_run(font, &text[start..end], Some(level % 2 == 1));
                levels.extend(core::iter::repeat_n(level, i.len()));
                clusters.extend(c.iter().map(|&c| c + start as u32));
                ids.extend(i);
                advances.extend(a);
                dx.extend(x);
                dy.extend(y);
                start = end;
            }
        } else {
            (ids, advances, dx, dy, clusters) = self.shape_run(font, text, None);
        }
        // Font fallback: runs of glyphs the font lacks (glyph 0), shaped
        // again with the first other font that has their characters.
        let mut fonts: Vec<FontKey> = Vec::new();
        if self.faces.len() > 1 && ids.contains(&0) {
            let weight = self.faces[(font >> 16) as usize].instances[(font & 0xffff) as usize].weight;
            fonts = alloc::vec![font; ids.len()];
            let mut g = 0;
            while g < ids.len() {
                if ids[g] != 0 {
                    g += 1;
                    continue;
                }
                let mut h = g;
                while h < ids.len() && ids[h] == 0 {
                    h += 1;
                }
                let from = clusters[g] as usize;
                let to = if h < clusters.len() { clusters[h] as usize } else { text.len() };
                let (from, to) = (from.min(to), from.max(to).min(text.len()));
                if from < to
                    && text.is_char_boundary(from)
                    && text.is_char_boundary(to)
                    && let Some(face) = self.fallback_face(font, &text[from..to])
                {
                    let key = self.instance(face, weight);
                    let rtl = levels.get(g).map(|level| level % 2 == 1);
                    let (i, a, x, y, c) = self.shape_run(key, &text[from..to], rtl);
                    let n = i.len();
                    ids.splice(g..h, i);
                    advances.splice(g..h, a);
                    dx.splice(g..h, x);
                    dy.splice(g..h, y);
                    clusters.splice(g..h, c.iter().map(|&c| c + from as u32));
                    fonts.splice(g..h, core::iter::repeat_n(key, n));
                    if !levels.is_empty() {
                        let level = levels[g];
                        levels.splice(g..h, core::iter::repeat_n(level, n));
                    }
                    g += n;
                } else {
                    g = h;
                }
            }
            if fonts.iter().all(|&f| f == font) {
                fonts.clear();
            }
        }
        if dx.iter().chain(&dy).all(|&v| v == 0.0) {
            dx.clear();
            dy.clear();
        }
        let space: Vec<bool> = clusters.iter().map(|&cluster| text[cluster as usize..].chars().next().is_some_and(char::is_whitespace)).collect();
        // Map each break opportunity (a byte offset) to the first glyph of
        // the cluster that starts there.
        let mut breaks = Vec::new();
        for (offset, _) in unicode_linebreak::linebreaks(text) {
            if offset == 0 || offset >= text.len() {
                continue;
            }
            let next = clusters.partition_point(|&cluster| (cluster as usize) < offset) as u32;
            let mut end = next;
            while end > 0 && space[end as usize - 1] {
                end -= 1;
            }
            breaks.push(Break { next, end });
        }
        let shaped = Rc::new(Shaped { ids, advances, dx, dy, breaks, clusters, levels, fonts });
        self.shaped.entry((font, rtl)).or_default().insert(text.into(), shaped.clone());
        self.shaped_count += 1;
        shaped
    }

    /// Shape `text` for a node.
    pub(crate) fn layout(&mut self, text: &str, format: TextFormat) -> TextBlock {
        let font = self.select(format.weight, format.italic);
        let Some(font) = font else {
            return TextBlock::empty(format);
        };
        let size = format.size;
        let tracking = format.tracking * size;
        let mut base = 0usize;
        let paragraphs: Vec<Paragraph> = text
            .split('\n')
            .map(|paragraph| {
                let start = base;
                base += paragraph.len() + 1;
                let paragraph = paragraph.strip_suffix('\r').unwrap_or(paragraph);
                let shaped = self.shape(font, paragraph, format.rtl);
                let mut xs = Vec::with_capacity(shaped.len() + 1);
                let mut x = 0.0;
                for &advance in &shaped.advances {
                    xs.push(x);
                    x += advance * size + tracking;
                }
                xs.push(x);
                Paragraph { shaped, base: start, len: paragraph.len(), xs }
            })
            .collect();
        let width = paragraphs.iter().map(Paragraph::width).fold(0.0, f32::max);
        let metrics = self.face(font).1.metrics;
        TextBlock { format, font: Some(font), paragraphs, width, metrics, lines: RefCell::new(None) }
    }

    /// The ellipsis glyph and its advance at `size`, for truncation.
    pub(crate) fn ellipsis(&mut self, font: FontKey, size: f32) -> Option<(u32, f32)> {
        let shaped = self.shape(font, "…", false);
        shaped.ids.first().map(|&id| (id, shaped.advances[0] * size))
    }

    /// A glyph's outline in ems, y up: `0 x y` move, `1 x y` line,
    /// `2 cx cy x y` quadratic, `3 c1x c1y c2x c2y x y` cubic, `4` close.
    pub(crate) fn outline(&mut self, font: FontKey, glyph: u32) -> Rc<[f32]> {
        if let Some(outline) = self.outlines.get(&(font, glyph)) {
            return outline.clone();
        }
        let (face, instance) = self.face(font);
        let mut pen = EmPen { scale: 1.0 / face.upem, out: Vec::new() };
        if let Some(outline) = face.font.outline_glyphs().get(skrifa::GlyphId::new(glyph)) {
            let _ = outline.draw(DrawSettings::unhinted(FontSize::unscaled(), &instance.location), &mut pen);
        }
        let outline: Rc<[f32]> = pen.out.into();
        self.outlines.insert((font, glyph), outline.clone());
        outline
    }
}

impl TextSystem {
    /// The box holding every point of `glyph`'s outline, in ems with y up
    /// (`[x0, y0, x1, y1]`): the curves stay within their control points.
    /// `None` for a glyph with no outline, such as a space.
    pub(crate) fn ink(&mut self, font: FontKey, glyph: u32) -> Option<[f32; 4]> {
        let slot = self.ink_slot(font);
        self.ink_in(slot, font, glyph)
    }

    /// The ink table of `font`, for `ink_in`.
    pub(crate) fn ink_slot(&mut self, font: FontKey) -> usize {
        match self.ink.iter().position(|(key, _)| *key == font) {
            Some(slot) => slot,
            None => {
                self.ink.push((font, Vec::new()));
                self.ink.len() - 1
            }
        }
    }

    /// `ink` with the font's table looked up once (`ink_slot`).
    #[inline]
    pub(crate) fn ink_in(&mut self, slot: usize, font: FontKey, glyph: u32) -> Option<[f32; 4]> {
        if let Some(&ink) = self.ink[slot].1.get(glyph as usize)
            && !ink[0].is_nan()
        {
            return (ink[0] <= ink[2]).then_some(ink);
        }
        let outline = self.outline(font, glyph);
        let mut ink: Option<[f32; 4]> = None;
        let mut i = 0;
        while i < outline.len() {
            let points = match outline[i] as u8 {
                0 | 1 => 1,
                2 => 2,
                3 => 3,
                _ => 0,
            };
            for p in 0..points {
                let (x, y) = (outline[i + 1 + 2 * p], outline[i + 2 + 2 * p]);
                ink = Some(match ink {
                    None => [x, y, x, y],
                    Some([x0, y0, x1, y1]) => [x0.min(x), y0.min(y), x1.max(x), y1.max(y)],
                });
            }
            i += 1 + 2 * points;
        }
        let table = &mut self.ink[slot].1;
        if table.len() <= glyph as usize {
            table.resize(glyph as usize + 1, [f32::NAN; 4]);
        }
        table[glyph as usize] = ink.unwrap_or([1.0, 1.0, 0.0, 0.0]);
        ink
    }
}

struct EmPen {
    scale: f32,
    out: Vec<f32>,
}

impl OutlinePen for EmPen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.out.extend([0.0, x * self.scale, y * self.scale]);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.out.extend([1.0, x * self.scale, y * self.scale]);
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let s = self.scale;
        self.out.extend([2.0, cx * s, cy * s, x * s, y * s]);
    }

    fn curve_to(&mut self, c1x: f32, c1y: f32, c2x: f32, c2y: f32, x: f32, y: f32) {
        let s = self.scale;
        self.out.extend([3.0, c1x * s, c1y * s, c2x * s, c2y * s, x * s, y * s]);
    }

    fn close(&mut self) {
        self.out.push(4.0);
    }
}

/// One paragraph of a node's text at its size.
struct Paragraph {
    shaped: Rc<Shaped>,
    /// Where the paragraph's text starts in the block's text, in bytes, and
    /// how long it is.
    base: usize,
    len: usize,
    /// The pen position before each glyph, and the paragraph's width last.
    xs: Vec<f32>,
}

impl Paragraph {
    fn width(&self) -> f32 {
        self.visible_width(0, self.shaped.len() as u32)
    }

    /// The width of glyphs `start..end`, without the tracking after the last.
    fn visible_width(&self, start: u32, end: u32) -> f32 {
        self.xs[end as usize] - self.xs[start as usize]
    }

    /// Each glyph of `start..end`'s x from the line's left edge, in display
    /// order: Unicode's rule L2 reverses every run at each level from the
    /// highest down to the lowest odd one. Logical order when all is
    /// left to right.
    fn visual_xs(&self, start: u32, end: u32) -> Vec<f32> {
        let (s, e) = (start as usize, end as usize);
        let base = self.xs[s];
        let levels = &self.shaped.levels;
        if levels.is_empty() {
            return self.xs[s..e].iter().map(|x| x - base).collect();
        }
        let mut order: Vec<usize> = (s..e).collect();
        let line = &levels[s..e];
        let (max, min_odd) = (line.iter().copied().max().unwrap_or(0), line.iter().copied().filter(|l| l % 2 == 1).min().unwrap_or(u8::MAX));
        let mut level = max;
        while level >= min_odd && level > 0 {
            let mut i = 0;
            while i < order.len() {
                if levels[order[i]] >= level {
                    let mut j = i;
                    while j < order.len() && levels[order[j]] >= level {
                        j += 1;
                    }
                    order[i..j].reverse();
                    i = j;
                } else {
                    i += 1;
                }
            }
            level -= 1;
        }
        let mut out = alloc::vec![0.0; e - s];
        let mut x = 0.0;
        for g in order {
            out[g - s] = x;
            x += self.xs[g + 1] - self.xs[g];
        }
        out
    }

    /// Whether glyph `g` runs right to left.
    fn rtl(&self, g: usize) -> bool {
        self.shaped.levels.get(g).is_some_and(|level| level % 2 == 1)
    }
}

/// A laid-out line: glyphs `start..end` of paragraph `paragraph`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Line {
    pub paragraph: u32,
    pub start: u32,
    pub end: u32,
    pub width: f32,
}

/// A node's shaped text and its lines for the last wrap width.
pub(crate) struct TextBlock {
    pub format: TextFormat,
    pub font: Option<FontKey>,
    paragraphs: Vec<Paragraph>,
    /// The width without wrapping.
    #[allow(dead_code)]
    pub width: f32,
    metrics: VMetrics,
    lines: RefCell<Option<(u32, Rc<[Line]>)>>,
}

/// A glyph placed by [`TextBlock::place`]: id and baseline position.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlacedGlyph {
    pub id: u32,
    pub x: f32,
    pub y: f32,
}

/// Placed glyphs as planes: ids, baseline x and baseline y in separate
/// arrays, which placement fills and the canvas encoder copies in bulk.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GlyphPlanes {
    pub ids: Vec<u32>,
    pub x: Vec<f32>,
    pub y: Vec<f32>,
}

impl GlyphPlanes {
    pub fn with_capacity(capacity: usize) -> Self {
        Self { ids: Vec::with_capacity(capacity), x: Vec::with_capacity(capacity), y: Vec::with_capacity(capacity) }
    }

    pub fn len(&self) -> usize {
        self.ids.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    pub fn get(&self, index: usize) -> PlacedGlyph {
        PlacedGlyph { id: self.ids[index], x: self.x[index], y: self.y[index] }
    }

    fn push(&mut self, glyph: PlacedGlyph) {
        self.ids.push(glyph.id);
        self.x.push(glyph.x);
        self.y.push(glyph.y);
    }
}

impl TextBlock {
    fn empty(format: TextFormat) -> Self {
        Self { format, font: None, paragraphs: Vec::new(), width: 0.0, metrics: VMetrics::default(), lines: RefCell::new(None) }
    }

    /// The lines for `wrap` (no wrapping when `None`), greedy at the break
    /// opportunities; a word wider than the line breaks between glyphs.
    pub(crate) fn lines(&self, wrap: Option<f32>) -> Rc<[Line]> {
        let key = wrap.map_or(u32::MAX, f32::to_bits);
        if let Some((cached, lines)) = &*self.lines.borrow()
            && *cached == key
        {
            return lines.clone();
        }
        let mut lines = Vec::new();
        for (index, paragraph) in self.paragraphs.iter().enumerate() {
            let count = paragraph.shaped.len() as u32;
            let paragraph_index = index as u32;
            let Some(wrap) = wrap.filter(|&wrap| paragraph.width() > wrap + 0.01) else {
                lines.push(Line { paragraph: paragraph_index, start: 0, end: count, width: paragraph.width() });
                continue;
            };
            let limit = wrap + 0.01;
            let mut start = 0u32;
            let mut breaks = paragraph.shaped.breaks.iter().peekable();
            while start < count {
                // The furthest break whose line fits.
                let mut fit: Option<Break> = None;
                while let Some(&&candidate) = breaks.peek() {
                    if candidate.next <= start {
                        breaks.next();
                        continue;
                    }
                    if paragraph.visible_width(start, candidate.end) <= limit {
                        fit = Some(candidate);
                        breaks.next();
                    } else {
                        break;
                    }
                }
                let rest_fits = paragraph.visible_width(start, count) <= limit;
                if rest_fits {
                    lines.push(Line { paragraph: paragraph_index, start, end: count, width: paragraph.visible_width(start, count) });
                    break;
                }
                let (end, next) = match fit {
                    Some(fit) if fit.end > start => (fit.end, fit.next),
                    _ => {
                        // No break fits: break inside the word, keeping at
                        // least one glyph on the line.
                        let mut end = start + 1;
                        while end < count && paragraph.visible_width(start, end + 1) <= limit {
                            end += 1;
                        }
                        (end, end)
                    }
                };
                lines.push(Line { paragraph: paragraph_index, start, end, width: paragraph.visible_width(start, end) });
                start = next;
            }
        }
        if lines.is_empty() {
            lines.push(Line { paragraph: 0, start: 0, end: 0, width: 0.0 });
        }
        let lines: Rc<[Line]> = lines.into();
        *self.lines.borrow_mut() = Some((key, lines.clone()));
        lines
    }

    /// The lines in a box `width` wide after its edges were snapped to
    /// `scale` device pixels. Snapping moves each edge by under half a
    /// device pixel, so the box can be up to one device pixel narrower than
    /// the width layout wrapped at: wrapping at `width` plus that pixel
    /// keeps the lines layout measured, so rounding cannot add a break.
    /// Painting, carets and hit testing all use it, so they agree.
    pub(crate) fn lines_within(&self, width: f32, scale: f32) -> Rc<[Line]> {
        self.lines(Some(width + 1.0 / scale.max(1.0e-3)))
    }

    fn wrapped(&self, wrap: Option<(f32, f32)>) -> Rc<[Line]> {
        match wrap {
            Some((width, scale)) => self.lines_within(width, scale),
            None => self.lines(None),
        }
    }

    /// The width of the widest glyph: the narrowest the text wraps to when
    /// lines may break inside words (`lines` keeps a glyph on each line).
    pub(crate) fn widest_glyph(&self) -> f32 {
        let mut widest = 0.0f32;
        for paragraph in &self.paragraphs {
            for g in 0..paragraph.shaped.len() as u32 {
                widest = widest.max(paragraph.visible_width(g, g + 1));
            }
        }
        widest
    }

    /// The width of the longest run between break opportunities: the
    /// narrowest the text wraps to without breaking inside a word (CSS's
    /// min-content width).
    pub(crate) fn min_content_width(&self) -> f32 {
        let mut widest = 0.0f32;
        for paragraph in &self.paragraphs {
            let count = paragraph.shaped.len() as u32;
            let mut start = 0u32;
            for candidate in paragraph.shaped.breaks.iter() {
                if candidate.end > start {
                    widest = widest.max(paragraph.visible_width(start, candidate.end.min(count)));
                }
                start = start.max(candidate.next.min(count));
            }
            if count > start {
                widest = widest.max(paragraph.visible_width(start, count));
            }
        }
        widest
    }

    /// The size of the text with lines wrapped at `wrap`.
    pub(crate) fn measure(&self, wrap: Option<f32>) -> (f32, f32) {
        if self.paragraphs.is_empty() {
            return (0.0, self.format.line_height);
        }
        let lines = self.lines(wrap);
        let width = lines.iter().map(|line| line.width).fold(0.0, f32::max);
        (width, lines.len() as f32 * self.format.line_height)
    }

    /// The font of each glyph `place` puts out for `lines` (with an
    /// ellipsis after the first line when `ellipsis`), when any comes from a
    /// fallback font: the paint splits its glyphs by font.
    pub(crate) fn placed_fonts(&self, lines: &[Line], width: f32, ellipsis: Option<(u32, f32)>) -> Option<Vec<FontKey>> {
        let primary = self.font?;
        if self.paragraphs.iter().all(|p| p.shaped.fonts.is_empty()) {
            return None;
        }
        let mut out = Vec::new();
        for line in lines {
            let Some(paragraph) = self.paragraphs.get(line.paragraph as usize) else { continue };
            let mut end = line.end;
            let mut trailing = false;
            if let Some((_, advance)) = ellipsis
                && line.width > width + 0.01
            {
                while end > line.start && paragraph.visible_width(line.start, end) + advance > width + 0.01 {
                    end -= 1;
                }
                trailing = true;
            }
            for g in line.start..end {
                out.push(paragraph.shaped.fonts.get(g as usize).copied().unwrap_or(primary));
            }
            if trailing {
                out.push(primary);
            }
        }
        Some(out)
    }

    /// Where a caret before byte `byte` of the text sits, with lines wrapped
    /// at `wrap`: `(x, top of its line)` from the block's top left.
    /// Where a caret before `byte` sits, with lines as [`lines_within`]
    /// gives them (`wrap`: the box width and pixel scale; `None` for no
    /// wrapping).
    ///
    /// [`lines_within`]: TextBlock::lines_within
    pub(crate) fn caret(&self, byte: usize, wrap: Option<(f32, f32)>) -> (f32, f32) {
        let lines = self.wrapped(wrap);
        let mut answer = (0.0, 0.0);
        for (index, line) in lines.iter().enumerate() {
            let Some(paragraph) = self.paragraphs.get(line.paragraph as usize) else { continue };
            if byte < paragraph.base {
                break;
            }
            let top = index as f32 * self.format.line_height;
            let xs = paragraph.visual_xs(line.start, line.end);
            let advance = |g: u32| paragraph.xs[g as usize + 1] - paragraph.xs[g as usize];
            let clusters = &paragraph.shaped.clusters;
            let local = byte - paragraph.base;
            // The first glyph of the line at or after the byte: the caret
            // sits at its leading edge (its right edge when it runs right
            // to left).
            let glyph = (line.start..line.end).find(|&g| clusters[g as usize] as usize >= local);
            match glyph {
                Some(g) => {
                    let x = xs[(g - line.start) as usize];
                    return (if paragraph.rtl(g as usize) { x + advance(g) } else { x }, top);
                }
                None if local <= paragraph.len => {
                    // After the line's last logical glyph.
                    let x = match line.end.checked_sub(1).filter(|&g| g >= line.start) {
                        Some(g) if paragraph.rtl(g as usize) => xs[(g - line.start) as usize],
                        Some(g) => xs[(g - line.start) as usize] + advance(g),
                        None => 0.0,
                    };
                    answer = (x, top);
                }
                None => {}
            }
        }
        answer
    }

    /// The byte nearest to `(x, y)` in the block (from its top left), with
    /// lines wrapped at `wrap`: where a click there puts the caret.
    /// The byte nearest `(x, y)`, with lines as [`TextBlock::caret`] has them.
    pub(crate) fn byte_at(&self, x: f32, y: f32, wrap: Option<(f32, f32)>) -> usize {
        let lines = self.wrapped(wrap);
        let index = (crate::math::floor(y / self.format.line_height.max(1.0)).max(0.0) as usize).min(lines.len() - 1);
        let line = lines[index];
        let Some(paragraph) = self.paragraphs.get(line.paragraph as usize) else { return 0 };
        let xs = paragraph.visual_xs(line.start, line.end);
        let clusters = &paragraph.shaped.clusters;
        let after = |g: u32| if (g as usize + 1) < clusters.len() && g + 1 < line.end { clusters[g as usize + 1] as usize } else if g + 1 >= line.end && line.end as usize >= clusters.len() { paragraph.len } else { clusters.get(g as usize + 1).map_or(paragraph.len, |&c| c as usize) };
        let mut best = (f32::MAX, paragraph.base + clusters.get(line.start as usize).map_or(0, |&c| c as usize));
        // Each glyph's two edges: before and after it in logical order.
        for g in line.start..line.end {
            let left = xs[(g - line.start) as usize];
            let right = left + (paragraph.xs[g as usize + 1] - paragraph.xs[g as usize]);
            let (lead, trail) = if paragraph.rtl(g as usize) { (right, left) } else { (left, right) };
            for (edge, byte) in [(lead, clusters[g as usize] as usize), (trail, after(g))] {
                let d = (edge - x).abs();
                if d < best.0 {
                    best = (d, paragraph.base + byte);
                }
            }
        }
        if line.start == line.end {
            best.1 = paragraph.base;
        }
        best.1
    }

    /// The baseline's offset from the top of a line box.
    pub(crate) fn baseline(&self) -> f32 {
        let size = self.format.size;
        let (ascent, descent) = (self.metrics.ascent * size, self.metrics.descent * size);
        (self.format.line_height - (ascent + descent)) / 2.0 + ascent
    }

    /// Underline and strikeout `(offset below baseline, thickness)` in pixels.
    pub(crate) fn decorations(&self) -> ((f32, f32), (f32, f32)) {
        let size = self.format.size;
        let scale = |(offset, thickness): (f32, f32)| (-offset * size, (thickness * size).max(1.0));
        (scale(self.metrics.underline), scale(self.metrics.strikeout))
    }

    /// Place the glyphs of `lines` in a box at `(x, y)` of `width`, aligned
    /// by `align` (0 left, 0.5 center, 1 right). With an ellipsis, the first
    /// line is cut to fit and ends with it.
    /// Each line's `(left, baseline, width)` goes to `spans`, for
    /// decorations.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn place(
        &self,
        lines: &[Line],
        x: f32,
        y: f32,
        width: f32,
        align: f32,
        ellipsis: Option<(u32, f32)>,
        out: &mut GlyphPlanes,
        mut spans: Option<&mut Vec<(f32, f32, f32)>>,
    ) {
        let size = self.format.size;
        let baseline = self.baseline();
        for (index, line) in lines.iter().enumerate() {
            let Some(paragraph) = self.paragraphs.get(line.paragraph as usize) else { continue };
            let mut end = line.end;
            let mut line_width = line.width;
            let mut trailing = None;
            if let Some((glyph, advance)) = ellipsis
                && line.width > width + 0.01
            {
                while end > line.start && paragraph.visible_width(line.start, end) + advance > width + 0.01 {
                    end -= 1;
                }
                let start_x = paragraph.visible_width(line.start, end);
                trailing = Some((glyph, start_x));
                line_width = start_x + advance;
            }
            let left = x + (width - line_width) * align;
            let top = y + index as f32 * self.format.line_height;
            let base = top + baseline;
            // x = (left - origin) + pen + dx * size; y = base - dy * size,
            // a run at a time.
            let shift = left - paragraph.xs[line.start as usize];
            let (start, end) = (line.start as usize, end as usize);
            let shaped = &paragraph.shaped;
            out.ids.extend_from_slice(&shaped.ids[start..end]);
            if !shaped.levels.is_empty() {
                // Mixed directions: each glyph at its place in display order.
                let xs = paragraph.visual_xs(start as u32, end as u32);
                for (i, g) in (start..end).enumerate() {
                    let (gdx, gdy) = if shaped.dx.is_empty() { (0.0, 0.0) } else { (shaped.dx[g], shaped.dy[g]) };
                    out.x.push(left + xs[i] + gdx * size);
                    out.y.push(base - gdy * size);
                }
            } else if shaped.dx.is_empty() {
                crate::simd::extend_offset(&mut out.x, &paragraph.xs[start..end], shift);
                crate::simd::extend_fill(&mut out.y, base, end - start);
            } else {
                crate::simd::extend_mul_add(&mut out.x, &paragraph.xs[start..end], &shaped.dx[start..end], size, shift);
                crate::simd::extend_scale_add(&mut out.y, &shaped.dy[start..end], -size, base);
            }
            if let Some((glyph, at)) = trailing {
                out.push(PlacedGlyph { id: glyph, x: left + at, y: base });
            }
            if let Some(spans) = spans.as_deref_mut() {
                spans.push((left, base, line_width));
            }
        }
    }
}

#[cfg(all(test, feature = "font-inter"))]
mod tests {
    use super::*;

    fn format() -> TextFormat {
        tests_format()
    }

    #[test]
    fn shapes_with_kerning_and_proportional_advances() {
        let mut system = TextSystem::new();
        let narrow = system.layout("iiii", format());
        let wide = system.layout("WWWW", format());
        assert!(wide.width > narrow.width * 2.0, "{} vs {}", wide.width, narrow.width);
        // "AV" kerns tighter than its two glyphs set apart.
        let pair = system.layout("AV", format()).width;
        let apart = system.layout("A", format()).width + system.layout("V", format()).width;
        assert!(pair < apart, "{pair} vs {apart}");
    }

    #[test]
    fn right_to_left_runs_display_reversed_between_left_to_right_text() {
        let mut system = TextSystem::new();
        // "ab", a Hebrew word (three letters, two bytes each), "cd".
        let text = "ab \u{5d0}\u{5d1}\u{5d2} cd";
        let block = system.layout(text, format());
        let lines = block.lines(None);
        let mut planes = GlyphPlanes::default();
        block.place(&lines, 0.0, 0.0, 1000.0, 0.0, None, &mut planes, None);
        let paragraph = &block.paragraphs[0];
        let x_of = |byte: u32| {
            let g = paragraph.shaped.clusters.iter().position(|&c| c == byte).unwrap();
            planes.x[g]
        };
        let (a, alef, bet, gimel, c) = (x_of(0), x_of(3), x_of(5), x_of(7), x_of(10));
        assert!(a < gimel && gimel < bet && bet < alef && alef < c, "a {a} gimel {gimel} bet {bet} alef {alef} c {c}");
        // The caret before alef sits at its right edge; a press there finds it.
        let (caret, _) = block.caret(3, None);
        assert!(caret > alef, "{caret} vs {alef}");
        assert_eq!(block.byte_at(caret, 1.0, None) == 3 || block.byte_at(caret, 1.0, None) == 9, true);
    }

    /// Characters the main font lacks come from the next font that has
    /// them (here DejaVu Sans for Hebrew, when the machine has it).
    #[cfg(feature = "std")]
    #[test]
    fn missing_glyphs_fall_back_to_a_font_that_has_them() {
        let Ok(data) = std::fs::read("/usr/share/fonts/TTF/DejaVuSans.ttf") else {
            std::eprintln!("skipping: no DejaVu Sans");
            return;
        };
        let mut system = TextSystem::new();
        let alone = system.layout("ab \u{5d0}\u{5d1} cd", format());
        assert!(alone.paragraphs[0].shaped.ids.contains(&0), "Inter lacks Hebrew");
        assert!(system.add_font(Box::leak(data.into_boxed_slice())));
        system.clear_caches();
        let block = system.layout("ab \u{5d0}\u{5d1} cd", format());
        let shaped = &block.paragraphs[0].shaped;
        assert!(!shaped.ids.contains(&0), "every glyph found a font: {:?}", shaped.ids);
        let primary = block.font.unwrap();
        assert!(shaped.fonts.iter().any(|&f| f != primary) && shaped.fonts.iter().any(|&f| f == primary), "{:?}", shaped.fonts);
        let lines = block.lines(None);
        let fonts = block.placed_fonts(&lines, 1000.0, None).unwrap();
        assert_eq!(fonts.len(), shaped.ids.len());
    }

    #[test]
    fn left_to_right_text_keeps_the_fast_path() {
        let mut system = TextSystem::new();
        let block = system.layout("plain ascii", format());
        assert!(block.paragraphs[0].shaped.levels.is_empty());
    }

    #[test]
    fn weight_changes_the_instance() {
        let mut system = TextSystem::new();
        let regular = system.layout("Hamburgefonstiv", format());
        let bold = system.layout("Hamburgefonstiv", TextFormat { weight: 700, ..format() });
        assert_ne!(regular.font, bold.font);
        assert!(bold.width > regular.width);
    }

    /// A box snapped to device pixels can lose up to one device pixel of
    /// width; text that fit the width layout measured stays on its lines,
    /// whatever was wrapped or measured before.
    #[test]
    fn snapped_boxes_keep_their_lines() {
        let mut system = TextSystem::new();
        let block = system.layout("41", format());
        let natural = block.width;
        for scale in [1.0f32, 1.25, 1.5, 2.0, 3.0] {
            // As narrow as snapping can make it, after another wrap (a
            // min-content measure) filled the cache.
            let _ = block.lines(Some(0.0));
            let snapped = natural - 0.99 / scale;
            assert_eq!(block.lines_within(snapped, scale).len(), 1, "at scale {scale}");
            let _ = block.lines(Some(0.0));
            assert_eq!(block.caret(2, Some((snapped, scale))).1, 0.0, "the caret stays on the first line");
        }
    }

    #[test]
    fn wraps_at_spaces_and_hangs_them() {
        let mut system = TextSystem::new();
        let block = system.layout("hello world again", format());
        let one = system.layout("hello world", format()).width;
        let lines = block.lines(Some(one + 1.0));
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].width, one);
        let (_, height) = block.measure(Some(one + 1.0));
        assert_eq!(height, 48.0);
        // Greedy lines at their own widest line break the same way.
        let widest = lines.iter().map(|line| line.width).fold(0.0, f32::max);
        assert_eq!(&*block.lines(Some(widest)), &*lines);
    }

    #[test]
    fn a_word_wider_than_the_line_breaks_inside() {
        let mut system = TextSystem::new();
        let block = system.layout("abcdefghijklmnop", format());
        let lines = block.lines(Some(30.0));
        assert!(lines.len() > 2);
        assert!(lines.iter().all(|line| line.width <= 30.01 || line.end - line.start == 1));
    }

    #[test]
    fn outlines_are_in_ems() {
        let mut system = TextSystem::new();
        let font = system.select(400, false).unwrap();
        let block = system.layout("H", format());
        let glyph = block.paragraphs[0].shaped.ids[0];
        let outline = system.outline(font, glyph);
        assert_eq!(outline.first(), Some(&0.0), "{outline:?}");
        // Walk the commands: every coordinate is within a couple of ems.
        let mut i = 0;
        let mut points = 0;
        while i < outline.len() {
            let count = match outline[i] as u8 {
                0 | 1 => 2,
                2 => 4,
                3 => 6,
                4 => 0,
                code => panic!("command {code}"),
            };
            assert!(outline[i + 1..i + 1 + count].iter().all(|v| v.abs() < 2.0));
            points += count / 2;
            i += 1 + count;
        }
        // "H" has two stems and a bar: at least 12 points.
        assert!(points >= 12, "{points}");
    }
}
