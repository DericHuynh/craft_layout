//! Outlines prepared for the Scanline Sweeper and their coverage, the CPU
//! reference of the GPU renderer's shader (`ui/gpu/src/shader.wgsl`).
//!
//! An outline (a glyph's, an icon's, a path's) becomes a record: its
//! monotonic quadratic pieces on an integer grid (`sweep`, verified),
//! grouped in horizontal bands so a pixel reads only the curves near it.
//! [`cover`] computes a pixel's coverage from a record as the shader does:
//! the pixel's footprint as a window in the outline's units, every piece
//! crossing it swept to the right (Rook, "The Scanline Sweeper", §3 and
//! §8), the signed areas summed. The sweep follows the paper's listing and
//! the CPU implementation at <https://github.com/fireblade2534/scanline-sweeper>
//! (Apache-2.0), whose root formula it uses.
//!
//! A record, in 32-bit words (floats, or integers as their bits):
//! `bands, origin, height, units, x0, y0, x1, y1`, then per band its first
//! curve (relative to the record) and curve count, then the curves: six
//! floats for a fill's quadratic, four for a stroke's segment.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::sweep::{self, Quad, MAX_COORD};

/// The grid an outline is quantized onto spans at most this many units:
/// fine enough for any size it is drawn at (an em in 8192 units), small
/// enough for `f32` to hold every product the sweep forms.
pub const GRID: f32 = 16384.0;

/// The most bands a record has.
pub const MAX_BANDS: usize = 32;

/// The words before a record's band table.
pub const HEADER: usize = 8;

/// Grid units per local unit for an outline whose coordinates reach
/// `extent`: a power of two, so quantizing is exact scaling.
pub fn units_for(extent: f32) -> f32 {
    let mut units = 1.0f32;
    if !(extent > 0.0) || !extent.is_finite() {
        return units;
    }
    while extent * units * 2.0 <= GRID && units < 65536.0 {
        units *= 2.0;
    }
    while extent * units > GRID && units > 1.0 / 65536.0 {
        units *= 0.5;
    }
    units
}

/// One path element, in local units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Element {
    /// Starts a new contour at a point.
    Move([f32; 2]),
    /// A straight line to a point.
    Line([f32; 2]),
    /// A quadratic curve through a control point to an end point.
    Quad([f32; 2], [f32; 2]),
    /// A cubic curve through two control points to an end point.
    Cubic([f32; 2], [f32; 2], [f32; 2]),
    /// Closes the contour back to its start.
    Close,
}

/// A glyph outline in `TextSystem::outline`'s encoding (ems, y up):
/// `0 x y` move, `1 x y` line, `2 cx cy x y` quadratic, `3 ...` cubic, `4` close.
pub fn glyph_elements(words: &[f32]) -> Vec<Element> {
    let mut out = Vec::new();
    let at = |i: usize| [words.get(i).copied().unwrap_or(0.0), words.get(i + 1).copied().unwrap_or(0.0)];
    let mut i = 0;
    while i < words.len() {
        match words[i] as u32 {
            0 => { out.push(Element::Move(at(i + 1))); i += 3; }
            1 => { out.push(Element::Line(at(i + 1))); i += 3; }
            2 => { out.push(Element::Quad(at(i + 1), at(i + 3))); i += 5; }
            3 => { out.push(Element::Cubic(at(i + 1), at(i + 3), at(i + 5))); i += 7; }
            _ => { out.push(Element::Close); i += 1; }
        }
    }
    out
}

/// The largest coordinate magnitude of `elements`.
pub fn extent(elements: &[Element]) -> f32 {
    let mut most = 0.0f32;
    let mut see = |p: &[f32; 2]| most = most.max(p[0].abs()).max(p[1].abs());
    for element in elements {
        match element {
            Element::Move(p) | Element::Line(p) => see(p),
            Element::Quad(c, p) => { see(c); see(p); }
            Element::Cubic(a, b, p) => { see(a); see(b); see(p); }
            Element::Close => {}
        }
    }
    most
}

fn quantize(p: [f32; 2], units: f32) -> (i64, i64) {
    let q = |v: f32| {
        let v = libm::roundf(v * units);
        if v.is_nan() { 0 } else { (v as i64).clamp(-MAX_COORD, MAX_COORD) }
    };
    (q(p[0]), q(p[1]))
}

/// A fill's monotonic pieces (nonzero winding, every subpath closed), on
/// the grid at `units` per local unit.
pub fn fill_pieces(elements: &[Element], units: f32) -> Vec<Quad> {
    resolve_overlaps(&fill_pieces_raw(elements, units))
}

/// The pieces before overlaps are resolved.
pub fn fill_pieces_raw(elements: &[Element], units: f32) -> Vec<Quad> {
    struct Builder {
        units: f32,
        pieces: Vec<Quad>,
        current: (i64, i64),
        start: (i64, i64),
        local: [f32; 2],
    }
    impl Builder {
        // Horizontal pieces are kept here: they add nothing to a sweep,
        // but where they cross other pieces is where overlaps begin.
        fn line(&mut self, to: (i64, i64)) {
            if to != self.current {
                self.pieces.push(sweep::line_quad(self.current, to));
            }
            self.current = to;
        }
        fn quad(&mut self, control: (i64, i64), to: (i64, i64)) {
            let (pieces, n) = sweep::monotone_pieces(Quad { p0: self.current, p1: control, p2: to });
            for piece in &pieces[..n] {
                if piece.p0 != piece.p2 {
                    self.pieces.push(*piece);
                }
            }
            self.current = to;
        }
        fn close(&mut self) {
            let start = self.start;
            self.line(start);
        }
        /// A cubic as quadratics: halved until each half is close to one
        /// (its third difference small), each then the quadratic through
        /// its ends whose control is the cubic's controls' average.
        fn cubic(&mut self, a: [f32; 2], b: [f32; 2], c: [f32; 2], d: [f32; 2]) {
            let mut stack = vec![(a, b, c, d, 0u32)];
            let tolerance = 1.0 / (self.units * self.units);
            while let Some((p0, p1, p2, p3, depth)) = stack.pop() {
                let dx = p0[0] - 3.0 * p1[0] + 3.0 * p2[0] - p3[0];
                let dy = p0[1] - 3.0 * p1[1] + 3.0 * p2[1] - p3[1];
                if dx * dx + dy * dy <= tolerance || depth >= 12 {
                    let control = [(3.0 * (p1[0] + p2[0]) - p0[0] - p3[0]) * 0.25, (3.0 * (p1[1] + p2[1]) - p0[1] - p3[1]) * 0.25];
                    let to = quantize(p3, self.units);
                    self.quad(quantize(control, self.units), to);
                } else {
                    let mid = |u: [f32; 2], v: [f32; 2]| [(u[0] + v[0]) * 0.5, (u[1] + v[1]) * 0.5];
                    let (p01, p12, p23) = (mid(p0, p1), mid(p1, p2), mid(p2, p3));
                    let (p012, p123) = (mid(p01, p12), mid(p12, p23));
                    let m = mid(p012, p123);
                    stack.push((m, p123, p23, p3, depth + 1));
                    stack.push((p0, p01, p012, m, depth + 1));
                }
            }
        }
    }
    let mut b = Builder { units, pieces: Vec::new(), current: (0, 0), start: (0, 0), local: [0.0, 0.0] };
    let mut open = false;
    for element in elements {
        match *element {
            Element::Move(p) => {
                if open {
                    b.close();
                }
                b.current = quantize(p, units);
                b.start = b.current;
                b.local = p;
                open = true;
            }
            Element::Line(p) => {
                b.line(quantize(p, units));
                b.local = p;
            }
            Element::Quad(c, p) => {
                b.quad(quantize(c, units), quantize(p, units));
                b.local = p;
            }
            Element::Cubic(c1, c2, p) => {
                let from = b.local;
                b.cubic(from, c1, c2, p);
                // The last piece ends exactly on the quantized end point.
                b.current = quantize(p, units);
                b.local = p;
            }
            Element::Close => {
                b.close();
                open = false;
            }
        }
    }
    if open {
        b.close();
    }
    b.pieces
}

// Overlaps (Rook §4.3). Summed sweeps integrate the winding number, which
// is the coverage only where contours do not overlap; variable fonts keep
// overlapping contours, and paths may cross themselves. So the pieces are
// replaced by the boundary of their nonzero region: pieces that cross others
// are flattened finely and split where they cross, and a piece is kept,
// turned to have the inside on its right, only when exactly one of its two
// sides is inside. Their sweeps then sum to the nonzero region's area.

/// Where a monotonic piece crosses height `y` (counting its lower end, not
/// its upper), and which way it runs there.
fn crossing(q: &Quad, y: f64) -> Option<(f64, i32)> {
    let (y0, y1, y2) = (q.p0.1 as f64, q.p1.1 as f64, q.p2.1 as f64);
    let (lo, hi) = (y0.min(y2), y0.max(y2));
    if !(lo <= y && y < hi) {
        return None;
    }
    let a = y0 - 2.0 * y1 + y2;
    let b = 2.0 * (y1 - y0);
    let c = y0 - y;
    let t = if a.abs() < 1e-12 {
        -c / b
    } else {
        let d = libm::sqrt((b * b - 4.0 * a * c).max(0.0));
        let (r1, r2) = ((-b + d) / (2.0 * a), (-b - d) / (2.0 * a));
        if (-1e-9..=1.0 + 1e-9).contains(&r1) { r1 } else { r2 }
    }
    .clamp(0.0, 1.0);
    let u = 1.0 - t;
    let x = u * u * q.p0.0 as f64 + 2.0 * u * t * q.p1.0 as f64 + t * t * q.p2.0 as f64;
    Some((x, if y2 > y0 { 1 } else { -1 }))
}

fn winding_at(pieces: &[Quad], p: [f64; 2]) -> i32 {
    pieces.iter().filter_map(|q| crossing(q, p[1])).filter(|&(x, _)| x < p[0]).map(|(_, s)| s).sum()
}

/// A monotonic piece as a polyline within a quarter unit of it.
fn flatten(q: &Quad) -> Vec<[f64; 2]> {
    let f = |p: (i64, i64)| [p.0 as f64, p.1 as f64];
    let (p0, p1, p2) = (f(q.p0), f(q.p1), f(q.p2));
    let (ex, ey) = (p0[0] - 2.0 * p1[0] + p2[0], p0[1] - 2.0 * p1[1] + p2[1]);
    let deviation = libm::sqrt(ex * ex + ey * ey) / 4.0;
    let n = (libm::ceil(libm::sqrt(deviation / 0.25)) as usize).clamp(1, 256);
    (0..=n).map(|k| {
        let t = k as f64 / n as f64;
        let u = 1.0 - t;
        [u * u * p0[0] + 2.0 * u * t * p1[0] + t * t * p2[0], u * u * p0[1] + 2.0 * u * t * p1[1] + t * t * p2[1]]
    }).collect()
}

/// Where segments `a` and `b` cross: their parameters, when both lie in
/// `[0, 1]` and the segments are not parallel.
fn cross(a: [[f64; 2]; 2], b: [[f64; 2]; 2]) -> Option<(f64, f64)> {
    let r = [a[1][0] - a[0][0], a[1][1] - a[0][1]];
    let s = [b[1][0] - b[0][0], b[1][1] - b[0][1]];
    let denominator = r[0] * s[1] - r[1] * s[0];
    if denominator.abs() < 1e-12 {
        return None;
    }
    let q = [b[0][0] - a[0][0], b[0][1] - a[0][1]];
    let t = (q[0] * s[1] - q[1] * s[0]) / denominator;
    let u = (q[0] * r[1] - q[1] * r[0]) / denominator;
    const E: f64 = 1e-9;
    ((-E..=1.0 + E).contains(&t) && (-E..=1.0 + E).contains(&u)).then_some((t, u))
}

/// `pieces` (closed, monotonic; horizontal ones included, for where they
/// cross) as the boundary of their nonzero region, every piece with the
/// inside on its right and none horizontal.
pub fn resolve_overlaps(pieces: &[Quad]) -> Vec<Quad> {
    let lines: Vec<Vec<[f64; 2]>> = pieces.iter().map(flatten).collect();
    let bounds: Vec<[f64; 4]> = pieces.iter().map(|q| {
        let xs = [q.p0.0, q.p1.0, q.p2.0].map(|v| v as f64);
        let ys = [q.p0.1, q.p1.1, q.p2.1].map(|v| v as f64);
        [xs.iter().copied().fold(f64::MAX, f64::min), ys.iter().copied().fold(f64::MAX, f64::min), xs.iter().copied().fold(f64::MIN, f64::max), ys.iter().copied().fold(f64::MIN, f64::max)]
    }).collect();
    // Pieces crossing another anywhere but at a shared end.
    let mut crossed = vec![false; pieces.len()];
    let mut splits: Vec<Vec<Vec<f64>>> = lines.iter().map(|l| vec![Vec::new(); l.len() - 1]).collect();
    for i in 0..pieces.len() {
        for j in i + 1..pieces.len() {
            let (a, b) = (bounds[i], bounds[j]);
            if a[2] < b[0] || b[2] < a[0] || a[3] < b[1] || b[3] < a[1] {
                continue;
            }
            for (si, sa) in lines[i].windows(2).enumerate() {
                for (sj, sb) in lines[j].windows(2).enumerate() {
                    let Some((t, u)) = cross([sa[0], sa[1]], [sb[0], sb[1]]) else { continue };
                    let at_end = |t: f64, k: usize, len: usize| (k == 0 && t < 1e-6) || (k + 1 == len && t > 1.0 - 1e-6);
                    let shared = at_end(t, si, lines[i].len() - 1) && at_end(u, sj, lines[j].len() - 1);
                    if shared {
                        continue;
                    }
                    crossed[i] = true;
                    crossed[j] = true;
                    if t > 1e-6 && t < 1.0 - 1e-6 { splits[i][si].push(t); }
                    if u > 1e-6 && u < 1.0 - 1e-6 { splits[j][sj].push(u); }
                }
            }
        }
    }
    // Crossing pieces as lines split at every crossing; the others whole.
    let mut candidates: Vec<Quad> = Vec::new();
    for (i, piece) in pieces.iter().enumerate() {
        if !crossed[i] {
            candidates.push(*piece);
            continue;
        }
        let round = |p: [f64; 2]| ((libm::round(p[0]) as i64).clamp(-MAX_COORD, MAX_COORD), (libm::round(p[1]) as i64).clamp(-MAX_COORD, MAX_COORD));
        let mut points = vec![piece.p0];
        for (k, segment) in lines[i].windows(2).enumerate() {
            let mut ts = splits[i][k].clone();
            ts.sort_by(f64::total_cmp);
            for t in ts {
                points.push(round([segment[0][0] + (segment[1][0] - segment[0][0]) * t, segment[0][1] + (segment[1][1] - segment[0][1]) * t]));
            }
            points.push(if k + 2 == lines[i].len() { piece.p2 } else { round(segment[1]) });
        }
        for w in points.windows(2) {
            if w[0] != w[1] {
                candidates.push(sweep::line_quad(w[0], w[1]));
            }
        }
    }
    // Keep the boundary: one side inside, the other not.
    let mut out = Vec::new();
    for q in candidates.iter().filter(|q| !sweep::flat(**q)) {
        let mid = {
            let t = 0.5;
            let u = 1.0 - t;
            [u * u * q.p0.0 as f64 + 2.0 * u * t * q.p1.0 as f64 + t * t * q.p2.0 as f64, u * u * q.p0.1 as f64 + 2.0 * u * t * q.p1.1 as f64 + t * t * q.p2.1 as f64]
        };
        // The tangent at the middle, and the right-hand normal (y up).
        let d = [(q.p2.0 - q.p0.0) as f64, (q.p2.1 - q.p0.1) as f64];
        let len = libm::sqrt(d[0] * d[0] + d[1] * d[1]).max(1e-12);
        let normal = [d[1] / len * 0.25, -d[0] / len * 0.25];
        let right = winding_at(&candidates, [mid[0] + normal[0], mid[1] + normal[1]]) != 0;
        let left = winding_at(&candidates, [mid[0] - normal[0], mid[1] - normal[1]]) != 0;
        match (left, right) {
            (false, true) => out.push(*q),
            (true, false) => out.push(Quad { p0: q.p2, p1: q.p1, p2: q.p0 }),
            _ => {}
        }
    }
    out
}

/// Whether some region of `pieces` winds more than once, or the pieces
/// cross: when they do, `resolve_overlaps` is needed for exact coverage.
pub fn overlaps(pieces: &[Quad]) -> bool {
    let resolved = resolve_overlaps(pieces);
    resolved.len() != pieces.len() || resolved.iter().zip(pieces).any(|(a, b)| a != b && !(a.p0 == b.p2 && a.p2 == b.p0))
}

/// A prepared record and its bounds in local units.
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    /// The encoded record, as the renderer reads it.
    pub words: Vec<f32>,
    /// Its bounds: left, top, right, bottom.
    pub bounds: [f32; 4],
}

fn band_layout(spans: &[(i64, i64)], x_range: (i64, i64), units: f32) -> Option<(Vec<f32>, Vec<Vec<usize>>)> {
    if spans.is_empty() {
        return None;
    }
    // A horizontal segment (a stroke's) spans one unit, so it has a band;
    // the bands cover these spans, so `band_span`'s precondition holds for
    // every one of them, the last included.
    let spans: Vec<(i64, i64)> = spans.iter().map(|&(a, b)| if b > a { (a, b) } else { (a, a + 1) }).collect();
    let lo = spans.iter().map(|s| s.0).min()?;
    let hi = spans.iter().map(|s| s.1).max()?;
    let span = (hi - lo).max(1);
    let count = (spans.len() / 4).clamp(1, MAX_BANDS).min(span as usize);
    let height = (span + count as i64 - 1) / count as i64;
    let mut members = vec![Vec::new(); count];
    for (i, &(a, b)) in spans.iter().enumerate() {
        let (first, last) = sweep::band_span(a, b, lo, height, count);
        for band in &mut members[first..=last] {
            band.push(i);
        }
    }
    let mut header = vec![f32::from_bits(count as u32), lo as f32, height as f32, units, x_range.0 as f32, lo as f32, x_range.1 as f32, hi as f32];
    header.resize(HEADER + 2 * count, 0.0);
    Some((header, members))
}

/// A fill's record: its pieces in bands, each band listing every piece
/// crossing it (`sweep::band_span`). `None` for an empty outline.
pub fn fill_record(pieces: &[Quad], units: f32) -> Option<Record> {
    let spans: Vec<(i64, i64)> = pieces.iter().map(|q| (q.p0.1.min(q.p2.1), q.p0.1.max(q.p2.1))).collect();
    let x0 = pieces.iter().map(|q| q.p0.0.min(q.p2.0)).min()?;
    let x1 = pieces.iter().map(|q| q.p0.0.max(q.p2.0)).max()?;
    let (mut words, members) = band_layout(&spans, (x0, x1), units)?;
    for (band, list) in members.iter().enumerate() {
        words[HEADER + 2 * band] = f32::from_bits(words.len() as u32);
        words[HEADER + 2 * band + 1] = f32::from_bits(list.len() as u32);
        for &i in list {
            let q = pieces[i];
            words.extend([q.p0.0, q.p0.1, q.p1.0, q.p1.1, q.p2.0, q.p2.1].map(|v| v as f32));
        }
    }
    let bounds = [x0 as f32 / units, spans.iter().map(|s| s.0).min()? as f32 / units, x1 as f32 / units, spans.iter().map(|s| s.1).max()? as f32 / units];
    Some(Record { words, bounds })
}

/// A stroke's record: its segments (grid units) in bands by their vertical
/// span; the shader widens its query by the stroke's half-width.
pub fn stroke_record(segments: &[[i64; 4]], units: f32) -> Option<Record> {
    let spans: Vec<(i64, i64)> = segments.iter().map(|s| (s[1].min(s[3]), s[1].max(s[3]))).collect();
    let x0 = segments.iter().map(|s| s[0].min(s[2])).min()?;
    let x1 = segments.iter().map(|s| s[0].max(s[2])).max()?;
    let (mut words, members) = band_layout(&spans, (x0, x1), units)?;
    for (band, list) in members.iter().enumerate() {
        words[HEADER + 2 * band] = f32::from_bits(words.len() as u32);
        words[HEADER + 2 * band + 1] = f32::from_bits(list.len() as u32);
        for &i in list {
            words.extend(segments[i].map(|v| v as f32));
        }
    }
    let y0 = spans.iter().map(|s| s.0).min()?;
    let y1 = spans.iter().map(|s| s.1).max()?;
    Some(Record { words, bounds: [x0 as f32 / units, y0 as f32 / units, x1 as f32 / units, y1 as f32 / units] })
}

fn bezier(p0: [f32; 2], p1: [f32; 2], p2: [f32; 2], t: f32) -> [f32; 2] {
    let lerp = |a: f32, b: f32| a + (b - a) * t;
    let a = [lerp(p0[0], p1[0]), lerp(p0[1], p1[1])];
    let b = [lerp(p1[0], p2[0]), lerp(p1[1], p2[1])];
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

/// Where a monotonic quadratic with coordinates `c0 c1 c2` on one axis
/// reaches `target`, in `[0, 1]` (the reference's citardauq form).
pub fn intersect_monotonic(c0: f32, c1: f32, c2: f32, target: f32) -> f32 {
    let slope = 2.0 * (c1 - c0);
    let curvature = c0 - 2.0 * c1 + c2;
    let distance = c0 - target;
    let disc = slope * slope - 4.0 * curvature * distance;
    let rising = if c2 > c0 { 1.0 } else { -1.0 };
    let root = if disc > 0.0 { libm::sqrtf(disc) } else { 0.0 };
    let denominator = -slope - rising * (root + 1e-12);
    (2.0 * distance / denominator).clamp(0.0, 1.0)
}

fn sign(v: f32) -> f32 {
    if v > 0.0 { 1.0 } else if v < 0.0 { -1.0 } else { 0.0 }
}

/// The signed area of the `size` window at `offset` that the monotonic
/// quadratic `a b c` covers when swept to the right: positive moving up the
/// y axis, negative moving down. The paper's §8.3 listing.
pub fn scanline_sweep(size: [f32; 2], offset: [f32; 2], a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> f32 {
    if a[1].max(c[1]) <= offset[1] || a[1].min(c[1]) >= offset[1] + size[1] {
        return 0.0;
    }
    let delta = [c[0] - a[0], c[1] - a[1]];
    let p0 = [a[0] - offset[0], a[1] - offset[1]];
    let p1 = [b[0] - offset[0], b[1] - offset[1]];
    let p2 = [c[0] - offset[0], c[1] - offset[1]];
    if p0[0] == p1[0] && p0[0] == p2[0] {
        if p0[0] >= size[0] {
            return 0.0;
        }
        let top = p0[1].max(p2[1]).min(size[1]);
        let bottom = p0[1].min(p2[1]).max(0.0);
        let width = size[0].min(size[0] - p0[0]);
        return sign(delta[1]) * width * (top - bottom);
    }
    let bt = intersect_monotonic(p0[1], p1[1], p2[1], 0.0);
    let tt = intersect_monotonic(p0[1], p1[1], p2[1], size[1]);
    let up = delta[1] > 0.0;
    let (v_min_t, v_max_t) = if up { (bt, tt) } else { (tt, bt) };
    let v_min = bezier(p0, p1, p2, v_min_t.clamp(0.0, 1.0));
    let v_max = bezier(p0, p1, p2, v_max_t.clamp(0.0, 1.0));
    if v_min[0].max(v_max[0]) <= 0.0 {
        return (v_max[1] - v_min[1]) * size[0];
    }
    if v_min[0].min(v_max[0]) >= size[0] {
        return 0.0;
    }
    let (lower, upper, mut target, low_t) = if delta[0] > 0.0 { (p0[0], p2[0], 0.0, 0.0) } else { (p2[0], p0[0], size[0], 1.0) };
    let crossing = |target: f32| {
        if lower >= target { low_t } else if upper <= target { 1.0 - low_t } else { intersect_monotonic(p0[0], p1[0], p2[0], target) }
    };
    let h_min_t = crossing(target);
    target = size[0] - target;
    let h_max_t = crossing(target);
    let min_t = v_min_t.max(h_min_t).clamp(0.0, 1.0);
    let max_t = v_max_t.min(h_max_t).clamp(0.0, 1.0);
    let q0 = if v_min_t >= h_min_t { v_min } else { bezier(p0, p1, p2, min_t) };
    let q1 = if v_max_t <= h_max_t { v_max } else { bezier(p0, p1, p2, max_t) };
    let mut coverage = 0.0;
    if min_t > 0.0 && delta[0] > 0.0 {
        let h = if up { q0[1] - p0[1].max(0.0) } else { size[1].min(p0[1]) - q0[1] };
        coverage = sign(delta[1]) * h * size[0];
    }
    if max_t < 1.0 && delta[0] < 0.0 {
        let h = if up { size[1].min(p2[1]) - q1[1] } else { q1[1] - p2[1].max(0.0) };
        coverage += sign(delta[1]) * h * size[0];
    }
    // The part inside the window as two trapezoids, split at its middle
    // parameter (§3.3, Figure 6): curves bend little within a window, and
    // one subdivision takes most of what bending they do.
    let qm = bezier(p0, p1, p2, 0.5 * (min_t + max_t));
    let xm = qm[0].clamp(0.0, size[0]);
    coverage + (size[0] - 0.5 * (q0[0] + xm)) * (qm[1] - q0[1]) + (size[0] - 0.5 * (xm + q1[0])) * (q1[1] - qm[1])
}

fn word(words: &[f32], i: usize) -> usize {
    words.get(i).map_or(0, |w| w.to_bits() as usize)
}

/// The coverage of the pixel whose footprint, in the record's local units,
/// is centered at `at` with half-extents `half`: as the shader computes it.
pub fn cover(words: &[f32], at: [f32; 2], half: [f32; 2]) -> f32 {
    if words.len() < HEADER {
        return 0.0;
    }
    let bands = word(words, 0);
    let (origin, height, units) = (words[1], words[2], words[3]);
    let size = [(2.0 * half[0] * units).max(1e-4), (2.0 * half[1] * units).max(1e-4)];
    let window = [at[0] * units - size[0] * 0.5, at[1] * units - size[1] * 0.5];
    let (lo, hi) = (window[1], window[1] + size[1]);
    let band_of = |y: f32| (libm::floorf((y - origin) / height).max(0.0) as usize).min(bands.saturating_sub(1));
    let mut area = 0.0;
    for band in band_of(lo)..=band_of(hi) {
        let slab_lo = lo.max(origin + band as f32 * height);
        let slab_hi = hi.min(origin + (band + 1) as f32 * height);
        if slab_hi <= slab_lo {
            continue;
        }
        let start = word(words, HEADER + 2 * band);
        let count = word(words, HEADER + 2 * band + 1);
        for i in 0..count {
            let k = start + 6 * i;
            let Some(c) = words.get(k..k + 6) else { break };
            area += scanline_sweep([size[0], slab_hi - slab_lo], [window[0], slab_lo], [c[0], c[1]], [c[2], c[3]], [c[4], c[5]]);
        }
    }
    (area.abs() / (size[0] * size[1])).clamp(0.0, 1.0)
}

#[cfg(all(test, feature = "std"))]
mod tests {
    use super::*;
    use std::eprintln;

    /// The outline flattened finely, in f64, for counting windings.
    fn polyline(elements: &[Element]) -> Vec<Vec<[f64; 2]>> {
        let mut out: Vec<Vec<[f64; 2]>> = Vec::new();
        let mut current = [0.0f64; 2];
        let f = |p: [f32; 2]| [f64::from(p[0]), f64::from(p[1])];
        for element in elements {
            match *element {
                Element::Move(p) => { current = f(p); out.push(vec![current]); }
                Element::Line(p) => { current = f(p); out.last_mut().unwrap().push(current); }
                Element::Quad(c, p) => {
                    let (c, p) = (f(c), f(p));
                    for k in 1..=64 {
                        let t = f64::from(k) / 64.0;
                        let u = 1.0 - t;
                        out.last_mut().unwrap().push([u * u * current[0] + 2.0 * u * t * c[0] + t * t * p[0], u * u * current[1] + 2.0 * u * t * c[1] + t * t * p[1]]);
                    }
                    current = p;
                }
                Element::Cubic(a, b, p) => {
                    let (a, b, p) = (f(a), f(b), f(p));
                    for k in 1..=96 {
                        let t = f64::from(k) / 96.0;
                        let u = 1.0 - t;
                        let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
                        out.last_mut().unwrap().push([w[0] * current[0] + w[1] * a[0] + w[2] * b[0] + w[3] * p[0], w[0] * current[1] + w[1] * a[1] + w[2] * b[1] + w[3] * p[1]]);
                    }
                    current = p;
                }
                Element::Close => {}
            }
        }
        out
    }

    /// The x spans inside the outline (nonzero winding) along height `y`.
    fn inside_spans(contours: &[Vec<[f64; 2]>], y: f64) -> Vec<(f64, f64)> {
        let mut crossings: Vec<(f64, i32)> = Vec::new();
        for contour in contours {
            for i in 0..contour.len() {
                let (a, b) = (contour[i], contour[(i + 1) % contour.len()]);
                if (a[1] <= y) != (b[1] <= y) {
                    crossings.push((a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0]), if b[1] > a[1] { 1 } else { -1 }));
                }
            }
        }
        crossings.sort_by(|p, q| p.0.total_cmp(&q.0));
        let mut spans = Vec::new();
        let mut winding = 0;
        for k in 0..crossings.len() {
            winding += crossings[k].1;
            if winding != 0 && k + 1 < crossings.len() {
                spans.push((crossings[k].0, crossings[k + 1].0));
            }
        }
        spans
    }

    /// Each pixel's coverage along a row of pixels `2 half` tall centered at
    /// `y`: 32 sub-scanlines, each exact in x.
    fn sampled_row(contours: &[Vec<[f64; 2]>], y: f64, half: f64, xs: &[f64]) -> Vec<f64> {
        let mut out = vec![0.0; xs.len()];
        for j in 0..32 {
            let sy = y - half + (f64::from(j) + 0.5) / 32.0 * 2.0 * half;
            for (a, b) in inside_spans(contours, sy) {
                for (k, &x) in xs.iter().enumerate() {
                    let overlap = (b.min(x + half) - a.max(x - half)).max(0.0);
                    out[k] += overlap / (2.0 * half) / 32.0;
                }
            }
        }
        out
    }

    #[test]
    fn coverage_matches_supersampling_on_the_fonts_glyphs() {
        let mut system = crate::text::TextSystem::new();
        let mut checked = 0usize;
        let (mut worst, mut total, mut count) = (0.0f64, 0.0f64, 0usize);
        for weight in [400, 700] {
            let font = system.select(&crate::text::TextFormat { weight, ..crate::text::TextFormat::default() }).unwrap();
            let text = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789&@%$#?!";
            let block = system.layout(text, crate::text::tests_format());
            let ids: Vec<u32> = block.paragraphs[0].shaped.ids.clone();
            for id in ids {
                let elements = glyph_elements(&system.outline(font, id));
                let units = units_for(extent(&elements));
                let pieces = fill_pieces(&elements, units);
                let Some(record) = fill_record(&pieces, units) else { continue };
                let contours = polyline(&elements);
                checked += 1;
                // A 12 px em (a pixel is 1/12 em) and a 40 px em, offset by a
                // fraction of a pixel.
                for px in [12.0f64, 40.0] {
                    let half = 0.5 / px;
                    let [x0, y0, x1, y1] = record.bounds.map(f64::from);
                    let mut y = y0 - 2.0 * half + 0.37 * half;
                    while y < y1 + 2.0 * half {
                        let mut xs = Vec::new();
                        let mut x = x0 - 2.0 * half + 0.21 * half;
                        while x < x1 + 2.0 * half {
                            xs.push(x);
                            x += 2.0 * half;
                        }
                        let truth = sampled_row(&contours, y, half, &xs);
                        for (k, &x) in xs.iter().enumerate() {
                            let ours = f64::from(cover(&record.words, [x as f32, y as f32], [half as f32, half as f32]));
                            let error = (ours - truth[k]).abs();
                            worst = worst.max(error);
                            total += error;
                            count += 1;
                        }
                        y += 2.0 * half;
                    }
                }
            }
        }
        let mean = total / count as f64;
        eprintln!("{checked} glyphs, {count} pixels: mean error {mean:.5}, worst {worst:.4}");
        assert!(checked > 100, "{checked}");
        // The truth itself resolves rows to 1/32 of a pixel.
        assert!(mean < 0.001, "mean coverage error {mean}");
        assert!(worst < 0.05, "worst coverage error {worst}");
    }

    /// The reference's sweep (fireblade2534/scanline-sweeper, `font.rs`),
    /// transcribed with its curve precomputation inlined, for comparing ours to.
    fn reference_sweep(a: [f32; 2], b: [f32; 2], c: [f32; 2], window: [f32; 2], pixel: f32) -> f32 {
        let (min_y, max_y) = (a[1].min(c[1]), a[1].max(c[1]));
        if window[1] >= max_y || window[1] + pixel <= min_y {
            return 0.0;
        }
        let upward = if a[1] < c[1] { 1.0 } else { -1.0 };
        let rightward = if a[0] < c[0] { 1.0 } else { -1.0 };
        let curvature = [a[0] - 2.0 * b[0] + c[0], a[1] - 2.0 * b[1] + c[1]];
        let slope = [2.0 * (b[0] - a[0]), 2.0 * (b[1] - a[1])];
        let at = |t: f32, k: usize| t * (t * curvature[k] + slope[k]) + a[k];
        let intersect = |target: f32, k: usize, dir: f32| {
            let distance = a[k] - target;
            let disc = slope[k] * slope[k] - 4.0 * curvature[k] * distance;
            let denominator = -slope[k] - dir * (disc.max(0.0).sqrt() + 1e-12);
            (2.0 * distance / denominator).clamp(0.0, 1.0)
        };
        let (dx, dy) = (c[0] - a[0], c[1] - a[1]);
        let vertical = (a[0] - b[0]).abs() < 1e-4 && (a[0] - c[0]).abs() < 1e-4;
        if vertical {
            if a[0] >= window[0] + pixel { return 0.0; }
            let top = max_y.min(window[1] + pixel);
            let bottom = min_y.max(window[1]);
            return dy.signum() * pixel.min(window[0] + pixel - a[0]) * (top - bottom);
        }
        let lower = intersect(window[1], 1, upward);
        let upper = intersect(window[1] + pixel, 1, upward);
        let (vmin_t, vmax_t) = if dy > 0.0 { (lower, upper) } else { (upper, lower) };
        let (vmin_x, vmin_y, vmax_x, vmax_y) = (at(vmin_t, 0), at(vmin_t, 1), at(vmax_t, 0), at(vmax_t, 1));
        if vmin_x.max(vmax_x) <= window[0] { return (vmax_y - vmin_y) * pixel; }
        if vmin_x.min(vmax_x) >= window[0] + pixel { return 0.0; }
        let check_z = window[0] + if rightward == 1.0 { 0.0 } else { pixel };
        let check_w = if rightward == 1.0 { 0.0 } else { 1.0 };
        let (cmin_x, cmax_x) = if dx > 0.0 { (a[0], c[0]) } else { (c[0], a[0]) };
        let h = |z: f32| if cmin_x >= z { check_w } else if cmax_x <= z { 1.0 - check_w } else { intersect(z, 0, rightward) };
        let hmin_t = h(check_z);
        let hmax_t = h(if dx > 0.0 { window[0] + pixel } else { window[0] });
        let min_t = vmin_t.max(hmin_t).clamp(0.0, 1.0);
        let max_t = vmax_t.min(hmax_t).clamp(0.0, 1.0);
        let (sx, sy) = if vmin_t >= hmin_t { (vmin_x, vmin_y) } else { (at(min_t, 0), at(min_t, 1)) };
        let (ex, ey) = if vmax_t <= hmax_t { (vmax_x, vmax_y) } else { (at(max_t, 0), at(max_t, 1)) };
        let mut coverage = 0.0;
        if min_t > 0.0 && dx > 0.0 {
            let height = if dy > 0.0 { sy - a[1].max(window[1]) } else { (window[1] + pixel).min(a[1]) - sy };
            coverage += upward * height * pixel;
        }
        if max_t < 1.0 && dx < 0.0 {
            let height = if dy > 0.0 { (window[1] + pixel).min(c[1]) - ey } else { ey - c[1].max(window[1]) };
            coverage += upward * height * pixel;
        }
        coverage + (-0.5 * ((sx - window[0]) + (ex - window[0])) + pixel) * (ey - sy)
    }

    /// The exact swept area, numerically: across the window's height, how
    /// much of each row lies right of the curve, signed by its direction.
    fn exact_sweep(a: [f32; 2], b: [f32; 2], c: [f32; 2], window: [f32; 2], pixel: f32) -> f64 {
        let q = Quad { p0: (a[0] as i64, a[1] as i64), p1: (b[0] as i64, b[1] as i64), p2: (c[0] as i64, c[1] as i64) };
        let rows = 4000;
        let mut area = 0.0;
        for k in 0..rows {
            let y = f64::from(window[1]) + (f64::from(k) + 0.5) / f64::from(rows) * f64::from(pixel);
            if let Some((x, sign)) = crossing(&q, y) {
                let inside = (f64::from(window[0]) + f64::from(pixel) - x.clamp(f64::from(window[0]), f64::from(window[0] + pixel))).max(0.0);
                area += f64::from(sign) * inside * f64::from(pixel) / f64::from(rows);
            }
        }
        area
    }

    #[test]
    fn our_sweep_agrees_with_the_reference_implementation() {
        // Monotonic pieces of random quadratics, on the grid, against
        // random square windows.
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        let mut next = move || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed };
        let mut compared = 0;
        let mut worst = 0.0f32;
        let (mut better, mut curved) = (0usize, 0usize);
        for _ in 0..4000 {
            let mut p = || ((next() % 4001) as i64 - 2000, (next() % 4001) as i64 - 2000);
            let (pieces, n) = sweep::monotone_pieces(Quad { p0: p(), p1: p(), p2: p() });
            for piece in &pieces[..n] {
                if sweep::flat(*piece) { continue; }
                let f = |q: (i64, i64)| [q.0 as f32, q.1 as f32];
                let (a, b, c) = (f(piece.p0), f(piece.p1), f(piece.p2));
                for _ in 0..8 {
                    let pixel = 1.0 + (next() % 400) as f32;
                    let window = [(next() % 4800) as f32 - 2400.0, (next() % 4800) as f32 - 2400.0];
                    let ours = scanline_sweep([pixel, pixel], window, a, b, c);
                    let theirs = reference_sweep(a, b, c, window, pixel);
                    // Both in f32: ours in window-relative coordinates, the
                    // reference's absolute, so rounding scales with them.
                    let magnitude = [a, b, c].iter().flatten().chain(window.iter()).fold(0.0f32, |m, v| m.max(v.abs()));
                    let error = (ours - theirs).abs() / (pixel * pixel);
                    worst = worst.max(error);
                    compared += 1;
                    // On straight pieces the two agree to rounding. On curves ours
                    // subdivides the trapezoid once and the reference does not:
                    // ours must be no further from the exact swept area.
                    let straight = (a[0] - 2.0 * b[0] + c[0]).abs() + (a[1] - 2.0 * b[1] + c[1]).abs() < 1.0;
                    let rounding = 1e-6 * magnitude * pixel + 1e-5 * pixel * pixel;
                    let exact = exact_sweep(a, b, c, window, pixel) as f32;
                    if !straight {
                        better += usize::from((ours - exact).abs() < (theirs - exact).abs());
                        curved += 1;
                    }
                    let allowed = if straight { rounding } else { (theirs - exact).abs() + rounding + 1e-3 * pixel * pixel };
                    assert!(straight && (ours - theirs).abs() <= rounding || !straight && (ours - exact).abs() <= allowed, "{a:?} {b:?} {c:?} window {window:?} {pixel}: ours {ours}, reference {theirs}");
                }
            }
        }
        eprintln!("{compared} sweeps checked against the reference; on {curved} curved ones ours is closer to the exact area in {better}; worst {worst:e} of a window");
    }

    #[test]
    fn splitting_a_window_at_band_edges_adds_up() {
        // A circle-ish outline: the coverage of a window is the sum of its
        // slabs', so banding never double counts.
        let k = 0.5523;
        let elements = [
            Element::Move([1.0, 0.0]),
            Element::Cubic([1.0, k], [k, 1.0], [0.0, 1.0]),
            Element::Cubic([-k, 1.0], [-1.0, k], [-1.0, 0.0]),
            Element::Cubic([-1.0, -k], [-k, -1.0], [0.0, -1.0]),
            Element::Cubic([k, -1.0], [1.0, -k], [1.0, 0.0]),
            Element::Close,
        ];
        let units = units_for(extent(&elements));
        let pieces = fill_pieces(&elements, units);
        let record = fill_record(&pieces, units).unwrap();
        assert!(word(&record.words, 0) > 1, "several bands");
        // The disc's area over a window covering it whole.
        let whole = cover(&record.words, [0.0, 0.0], [1.1, 1.1]) * 4.0 * 1.1 * 1.1;
        assert!((whole - core::f32::consts::PI).abs() < 2e-3, "{whole}");
        // Inside, fully; outside, not at all.
        assert!(cover(&record.words, [0.0, 0.0], [0.01, 0.01]) > 0.9999);
        assert_eq!(cover(&record.words, [2.0, 2.0], [0.01, 0.01]), 0.0);
    }

    #[test]
    fn every_stroke_segment_is_in_a_band_the_lowest_and_highest_too() {
        // Lucide's menu icon: three horizontal lines, the last at the bottom.
        let units = 256.0;
        let q = |v: f32| (v * units) as i64;
        let segments: Vec<[i64; 4]> = [6.0, 12.0, 18.0].iter().map(|&y| [q(4.0), q(y), q(20.0), q(y)]).collect();
        let record = stroke_record(&segments, units).unwrap();
        let bands = word(&record.words, 0);
        let listed: usize = (0..bands).map(|b| word(&record.words, HEADER + 2 * b + 1)).sum();
        assert!(listed >= 3, "each of the 3 lines is listed: {listed}");
        for y in [6.0f32, 12.0, 18.0] {
            let at = q(y) as f32;
            let found = (0..bands).any(|b| {
                let (start, count) = (word(&record.words, HEADER + 2 * b), word(&record.words, HEADER + 2 * b + 1));
                (0..count).any(|i| record.words[start + 4 * i + 1] == at)
            });
            assert!(found, "the line at {y} is in a band");
        }
    }

    #[test]
    fn pieces_are_monotone_chained_and_closed() {
        let elements = glyph_elements(&[0.0, 0.1, 0.1, 2.0, 0.5, 0.9, 0.9, 0.1, 3.0, 0.9, -0.3, 0.4, 0.6, 0.1, 0.1, 4.0]);
        let units = units_for(extent(&elements));
        let pieces = fill_pieces(&elements, units);
        let between = |m: i64, a: i64, b: i64| (a <= m && m <= b) || (b <= m && m <= a);
        assert!(pieces.iter().all(|q| between(q.p1.0, q.p0.0, q.p2.0) && between(q.p1.1, q.p0.1, q.p2.1) && q.p0.1 != q.p2.1));
        // Every vertical crossing is balanced: the boundary is closed.
        let net: i64 = pieces.iter().map(|q| q.p2.1 - q.p0.1).sum();
        assert_eq!(net, 0);
        // A figure eight (one contour crossing itself) and two overlapping
        // squares: their resolved pieces cover each point once.
        let squares = [
            Element::Move([0.0, 0.0]), Element::Line([2.0, 0.0]), Element::Line([2.0, 2.0]), Element::Line([0.0, 2.0]), Element::Close,
            Element::Move([1.0, 1.0]), Element::Line([3.0, 1.0]), Element::Line([3.0, 3.0]), Element::Line([1.0, 3.0]), Element::Close,
        ];
        let units = units_for(extent(&squares));
        let record = fill_record(&fill_pieces(&squares, units), units).unwrap();
        // The overlap [1, 2]² is covered once, not twice: a window over it
        // and half outside it is half covered.
        let c = cover(&record.words, [2.5, 1.5], [0.25, 0.25]);
        assert!((c - 1.0).abs() < 1e-4, "{c}");
        let c = cover(&record.words, [1.5, 1.5], [1.5, 1.5]);
        assert!((c - 7.0 / 9.0).abs() < 1e-3, "the union holds 7 of the 9 units of [0, 3]²: {c}");
    }
}

