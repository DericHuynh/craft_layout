//! Text: HarfBuzz shaping (harfrust) on OpenType fonts, UAX #14 line breaking
//! and glyph outlines (skrifa) for the renderers.
//!
//! Shaping runs once per distinct string and font instance and is shared by
//! every node that shows it. A node's `TextBlock` scales that shaping to
//! its size and caches the lines for the last wrap width, so the layout
//! solver's measurements and the painter read the same lines.

pub(crate) mod sweep;
pub(crate) mod outline;
mod shaped_lines;

/// A plain 16 px format, for tests.
#[cfg(test)]
pub(crate) fn tests_format() -> TextFormat {
    TextFormat { size: 16.0, line_height: 24.0, ..TextFormat::default() }
}
#[allow(unused_imports)]
use crate::alloc_prelude::*;
use alloc::rc::Rc;
use alloc::sync::Arc;
use core::cell::RefCell;
use harfrust::{FontRef, ShapeOptions, ShapePlan, ShaperData, ShaperInstance, UnicodeBuffer};
use hashbrown::HashMap;
use skrifa::MetadataProvider;
use skrifa::raw::TableProvider;
use skrifa::instance::{Location, Size as FontSize};
use skrifa::outline::{DrawSettings, OutlinePen};
use crate::open_enum;

/// Inter (variable weight 100–900, Latin subset), the default UI font.
/// SIL Open Font License 1.1; see `assets/fonts/Inter-LICENSE.txt`.
#[cfg(feature = "font-inter")]
pub static INTER: &[u8] = include_bytes!("../assets/fonts/Inter.ttf");

/// Noto Sans Hebrew (regular), a fallback for Hebrew on hosts with no
/// fonts of their own to fall back to (the web). SIL Open Font License
/// 1.1; see `assets/fonts/NotoSansHebrew-LICENSE.txt`.
#[cfg(feature = "font-hebrew")]
pub static NOTO_SANS_HEBREW: &[u8] = include_bytes!("../assets/fonts/NotoSansHebrew.ttf");

/// Noto Sans Arabic fallback. See `assets/fonts/NotoSansArabic-LICENSE.txt`.
#[cfg(feature = "font-arabic")]
pub static NOTO_SANS_ARABIC: &[u8] = include_bytes!("../assets/fonts/NotoSansArabic.ttf");

/// Japanese kana, punctuation and JIS X 0208 kanji. See `assets/fonts/NotoSansJP-LICENSE.txt`.
#[cfg(feature = "font-japanese")]
pub static NOTO_SANS_JP: &[u8] = include_bytes!("../assets/fonts/NotoSansJP.otf");

/// A shaped font: a face at one weight. Glyph runs carry it to the renderer.
pub type FontKey = u32;

/// Add an OpenType (TrueType or CFF) font for text, such as one fetched at
/// startup on the web. Faces are chosen by weight and italic; a variable
/// font's weight axis covers every weight. Returns false when the font
/// cannot be read.
pub fn add_font(data: &'static [u8]) -> bool {
    crate::graph::add_font(data)
}

/// Code points missing from the compiled fonts and supplied fallbacks.
/// This checks the shipped faces only, without relying on OS font discovery.
/// Rendering tests still need to check shaping and face selection.
pub fn missing_glyphs(text: &str, fallbacks: &[&'static [u8]]) -> Vec<char> {
    let mut system = TextSystem::new();
    for font in fallbacks { system.add_font(font); }
    let mut chars: alloc::collections::BTreeSet<_> = text.chars().collect();
    chars.retain(|&c| !c.is_whitespace() && !c.is_control()
        && !matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{FE0E}' | '\u{FE0F}')
        && !system.faces.iter().any(|face| face.font.charmap().map(c).is_some_and(|id| id.to_u32() != 0)));
    chars.into_iter().collect()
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
    /// Font weight, 100 to 900 (400 regular, 700 bold).
    pub weight: u16,
    /// Italic.
    pub italic: bool,
    /// Extra advance after each glyph, in ems (Tailwind's `tracking-*`).
    pub tracking: f32,
    /// Line box height in logical pixels.
    pub line_height: f32,
    /// Paragraphs run right to left (the element's `Dir`): bidi's base level
    /// is right to left, so neutral characters at the ends go to its side.
    pub rtl: bool,
    /// Each paragraph chooses its own direction by its first strong
    /// character (`Dir::Auto`): `rtl` stands only for the first paragraphs
    /// with nothing strong in them, and a paragraph's lines align to its
    /// own start.
    pub auto: bool,
    /// The font families to try, in order ([`font_stack`]); 0: any face.
    pub family: u16,
    /// OpenType features on ([`FontFeature`] bits).
    pub features: u32,
    /// The width axis, in percent of normal (CSS `font-stretch`).
    pub stretch: f32,
}

impl Default for TextFormat {
    fn default() -> Self {
        TextFormat { size: 16.0, weight: 400, italic: false, tracking: 0.0, line_height: 24.0, rtl: false, auto: false, family: 0, features: 0, stretch: 100.0 }
    }
}

/// What a run of a rich text sets apart from its element's style
/// ([`Text::spans`](crate::rx::Text::spans)). An unset field follows the
/// element.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct SpanStyle {
    /// Font weight, 100 to 900.
    pub weight: Option<u16>,
    /// Italic, or upright.
    pub italic: Option<bool>,
    /// Text color.
    pub color: Option<crate::style::Rgba>,
    /// Underline or strikethrough.
    pub decoration: Option<crate::style::Decoration>,
    /// The font families to try ([`font_stack`]): code in a sentence.
    pub family: Option<u16>,
}

/// A byte range of an element's text with its own style.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TextSpan {
    pub start: u32,
    pub end: u32,
    pub style: SpanStyle,
}

/// Finds the first matching span in start order. Most glyphs stay inside
/// the previous match or gap. For overlapping spans, prefix ends retain
/// first-match precedence even when individual ends run out of order.
pub(crate) struct SpanLookup<'a> {
    spans: &'a [TextSpan],
    prefix_ends: Vec<u32>,
    cached: (u32, u32, SpanStyle),
}

impl<'a> SpanLookup<'a> {
    pub(crate) fn new(spans: &'a [TextSpan]) -> Self {
        debug_assert!(spans.windows(2).all(|pair| pair[0].start <= pair[1].start));
        let mut prefix_ends = Vec::new();
        if spans.windows(2).any(|pair| pair[0].end > pair[1].end) {
            let mut last = 0;
            prefix_ends.extend(spans.iter().map(|span| { last = last.max(span.end); last }));
        }
        Self { spans, prefix_ends, cached: (0, 0, SpanStyle::default()) }
    }

    #[inline]
    pub(crate) fn at(&mut self, byte: u32) -> SpanStyle {
        let (start, end, style) = self.cached;
        if start <= byte && byte < end { return style; }
        if byte == u32::MAX { return SpanStyle::default(); }
        let index = if self.prefix_ends.is_empty() {
            self.spans.partition_point(|span| span.end <= byte)
        } else {
            self.prefix_ends.partition_point(|&end| end <= byte)
        };
        let after = if index == 0 { 0 } else {
            self.prefix_ends.get(index - 1).copied().unwrap_or(self.spans[index - 1].end)
        };
        self.cached = match self.spans.get(index) {
            Some(span) if span.start <= byte => (after.max(span.start), span.end, span.style),
            Some(span) => (after, span.start, SpanStyle::default()),
            None => (after, u32::MAX, SpanStyle::default()),
        };
        self.cached.2
    }
}

/// `[start, end)` cut where the font changes: each of `runs`' parts in it
/// (byte ranges with their font, in order), and `base` between them.
/// One run's glyphs: ids, advances (ems), offsets (ems) and clusters
/// (bytes into its text), in logical order.
type RunOut = (Vec<u32>, Vec<f32>, Vec<f32>, Vec<f32>, Vec<u32>);

/// Whether a paragraph runs right to left: the format's direction, or
/// under `auto` its first strong character's, else that of the paragraph
/// before (`last`, which it updates; the format's for the first), as
/// `intl::line_direction` has it.
fn paragraph_rtl(paragraph: &str, format: &TextFormat, last: &mut bool) -> bool {
    if !format.auto { return format.rtl; }
    if let Some(dir) = crate::intl::direction(paragraph) { *last = dir == crate::style::Dir::Rtl; }
    *last
}

/// A run's buffer, its segment properties guessed and its direction set.
fn run_buffer(text: &str, rtl: Option<bool>) -> UnicodeBuffer {
    let mut buffer = UnicodeBuffer::new();
    buffer.push_str(text);
    buffer.guess_segment_properties();
    if let Some(rtl) = rtl {
        buffer.set_direction(if rtl { harfrust::Direction::RightToLeft } else { harfrust::Direction::LeftToRight });
    }
    buffer
}

/// A plan for `buffer`'s segment properties in `instance`.
fn new_plan(face: &Face, instance: &Instance, buffer: &UnicodeBuffer, features: u32) -> ShapePlan {
    let shaper = face.data.shaper(&face.font).instance(Some(&instance.shaper)).build();
    let language = buffer.language();
    ShapePlan::new(&shaper, buffer.direction(), Some(buffer.script()), language.as_ref(), &feature_settings(features))
}

/// `buffer` shaped in `instance` of `face` with `plan`.
fn run_with(face: &Face, data: &ShaperData, instance: &Instance, buffer: UnicodeBuffer, plan: &ShapePlan) -> RunOut {
    let scale = 1.0 / face.upem;
    let direction = buffer.direction();
    let shaper = data.shaper(&face.font).instance(Some(&instance.shaper)).build();
    let output = shaper.shape(buffer, ShapeOptions::new().plan(Some(plan)));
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

/// A run shaped from `faces` alone (a thread of a batch, `prepare`): with
/// the instance's plan for its segment properties, else one made here
/// (kept in `made` for the batch's other runs).
#[cfg(feature = "std")]
fn shape_run_shared(faces: &[Face], made: &mut Vec<(FontKey, harfrust::Script, harfrust::Direction, u32, ShapePlan)>, font: FontKey, text: &str, rtl: Option<bool>, features: u32) -> RunOut {
    let face = &faces[(font >> 16) as usize];
    let instance = &face.instances[(font & 0xffff) as usize];
    let data = craft_scene::__worker().and_then(|w| face.workers.get(w)).unwrap_or(&face.data);
    let buffer = run_buffer(text, rtl);
    let (script, direction) = (buffer.script(), buffer.direction());
    if let Some((.., plan)) = instance.plans.iter().find(|(s, d, f, _)| *s == script && *d == direction && *f == features) {
        return run_with(face, data, instance, buffer, plan);
    }
    let at = match made.iter().position(|(k, s, d, f, _)| *k == font && *s == script && *d == direction && *f == features) {
        Some(at) => at,
        None => { let plan = new_plan(face, instance, &buffer, features); made.push((font, script, direction, features, plan)); made.len() - 1 }
    };
    run_with(face, data, instance, buffer, &made[at].4)
}

/// A paragraph's glyphs before fallback (`TextSystem::shape`).
struct Glyphs {
    ids: Vec<u32>,
    advances: Vec<f32>,
    dx: Vec<f32>,
    dy: Vec<f32>,
    clusters: Vec<u32>,
    levels: Vec<u8>,
    fonts: Vec<FontKey>,
}

/// A paragraph's glyphs in its font (and its runs' fonts), by bidi level
/// runs: `run` shapes each run.
fn shape_primary(text: &str, font: FontKey, rtl: bool, features: u32, isolates: &[(u32, u32)], runs: &[(u32, u32, FontKey)], run: &mut dyn FnMut(FontKey, &str, Option<bool>, u32) -> RunOut) -> Glyphs {
    let (mut ids, mut advances, mut dx, mut dy, mut clusters, mut levels) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    // Each glyph's font, kept while the text has runs of their own.
    let mut fonts: Vec<FontKey> = Vec::new();
    // Right to left, the paragraph's base level is right to left, so
    // even plain ASCII goes through bidi (its ends' neutrals move).
    // The paragraph level is the element's direction (CSS), not the
    // first strong character's (UAX9 P2, which only `dir=auto` uses).
    let base = Some(if rtl { unicode_bidi::Level::rtl() } else { unicode_bidi::Level::ltr() });
    let bidi = rtl || (!text.is_ascii() && {
        let info = unicode_bidi::BidiInfo::new(text, None);
        info.levels.iter().any(|level| level.number() != 0)
    });
    if bidi {
        let byte_levels = bidi_levels(text, base, isolates);
        let mut start = 0;
        while start < text.len() {
            let level = byte_levels[start];
            let mut end = start;
            while end < text.len() && byte_levels[end] == level {
                end += text[end..].chars().next().map_or(1, char::len_utf8);
            }
            // A level run, a font at a time, in logical order.
            for (from, to, piece) in font_pieces(runs, font, start, end) {
                let (i, a, x, y, c) = run(piece, &text[from..to], Some(level % 2 == 1), features);
                levels.extend(core::iter::repeat_n(level, i.len()));
                if !runs.is_empty() { fonts.extend(core::iter::repeat_n(piece, i.len())); }
                clusters.extend(c.iter().map(|&c| c + from as u32));
                ids.extend(i);
                advances.extend(a);
                dx.extend(x);
                dy.extend(y);
            }
            start = end;
        }
    } else if runs.is_empty() {
        (ids, advances, dx, dy, clusters) = run(font, text, None, features);
    } else {
        for (from, to, piece) in font_pieces(runs, font, 0, text.len()) {
            let (i, a, x, y, c) = run(piece, &text[from..to], None, features);
            fonts.extend(core::iter::repeat_n(piece, i.len()));
            clusters.extend(c.iter().map(|&c| c + from as u32));
            ids.extend(i);
            advances.extend(a);
            dx.extend(x);
            dy.extend(y);
        }
    }
    Glyphs { ids, advances, dx, dy, clusters, levels, fonts }
}

/// A paragraph's glyphs, its fallback done, with its break opportunities.
fn finish(text: &str, font: FontKey, glyphs: Glyphs) -> Shaped {
    let Glyphs { ids, advances, mut dx, mut dy, clusters, levels, mut fonts } = glyphs;
    if fonts.iter().all(|&f| f == font) {
        fonts.clear();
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
    Shaped { ids, advances, dx, dy, breaks, clusters, levels, fonts }
}

fn font_pieces(runs: &[(u32, u32, FontKey)], base: FontKey, start: usize, end: usize) -> Vec<(usize, usize, FontKey)> {
    let mut pieces = Vec::new();
    let mut at = start;
    for &(a, b, font) in runs {
        let (a, b) = ((a as usize).max(start), (b as usize).min(end));
        if a >= b { continue; }
        if a > at { pieces.push((at, a, base)); }
        pieces.push((a, b, font));
        at = b;
    }
    if at < end { pieces.push((at, end, base)); }
    pieces
}

/// An OpenType feature a text turns on (CSS `font-variant-*`,
/// `font-feature-settings`).
#[open_enum]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FontFeature {
    /// Figures of one width, for columns of numbers (`tnum`).
    TabularNums,
    /// Figures of their own widths (`pnum`).
    ProportionalNums,
    /// Figures as tall as capitals (`lnum`).
    LiningNums,
    /// Figures with ascenders and descenders, for running text (`onum`).
    OldstyleNums,
    /// A zero with a slash, told apart from O (`zero`).
    SlashedZero,
    /// Ordinal markers: 1st, 2nd (`ordn`).
    Ordinal,
    /// 1/2 as a fraction (`frac`).
    DiagonalFractions,
    /// Lowercase as small capitals (`smcp`).
    SmallCaps,
    /// Capitals as small capitals too (`c2sc`).
    AllSmallCaps,
    /// No common or contextual ligatures (`liga` and `clig` off).
    NoLigatures,
    /// Case-sensitive punctuation, for all caps (`case`).
    CaseSensitive,
    /// The font's first stylistic set (`ss01`).
    StylisticSet1,
    /// The font's second stylistic set (`ss02`).
    StylisticSet2,
    /// The font's third stylistic set (`ss03`).
    StylisticSet3,
    /// The font's fourth stylistic set (`ss04`).
    StylisticSet4,
}

impl FontFeature {
    /// This feature's bit in [`TextFormat::features`].
    pub fn bit(self) -> u32 {
        1 << match self.into_exhaustive() {
            font_feature_views::Owned::TabularNums => 0,
            font_feature_views::Owned::ProportionalNums => 1,
            font_feature_views::Owned::LiningNums => 2,
            font_feature_views::Owned::OldstyleNums => 3,
            font_feature_views::Owned::SlashedZero => 4,
            font_feature_views::Owned::Ordinal => 5,
            font_feature_views::Owned::DiagonalFractions => 6,
            font_feature_views::Owned::SmallCaps => 7,
            font_feature_views::Owned::AllSmallCaps => 8,
            font_feature_views::Owned::NoLigatures => 9,
            font_feature_views::Owned::CaseSensitive => 10,
            font_feature_views::Owned::StylisticSet1 => 11,
            font_feature_views::Owned::StylisticSet2 => 12,
            font_feature_views::Owned::StylisticSet3 => 13,
            font_feature_views::Owned::StylisticSet4 => 14,
        }
    }
}

/// Each byte's bidi level in `text`, with `isolates` treated as isolated
/// sequences: the algorithm runs on a copy with U+2068 (first strong
/// isolate) and U+2069 (pop directional isolate) around each range, and the
/// levels map back to `text`'s bytes.
fn bidi_levels(text: &str, base: Option<unicode_bidi::Level>, isolates: &[(u32, u32)]) -> Vec<u8> {
    if isolates.is_empty() {
        return unicode_bidi::BidiInfo::new(text, base).levels.iter().map(|l| l.number()).collect();
    }
    let (fsi, pdi) = ('\u{2068}', '\u{2069}');
    let mut copy = String::with_capacity(text.len() + isolates.len() * 6);
    let mut map = Vec::with_capacity(text.len());
    for (i, ch) in text.char_indices() {
        for &(a, _) in isolates { if a as usize == i { copy.push(fsi); } }
        for _ in 0..ch.len_utf8() { map.push(copy.len()); }
        copy.push(ch);
        for &(_, b) in isolates { if b as usize == i + ch.len_utf8() { copy.push(pdi); } }
    }
    let info = unicode_bidi::BidiInfo::new(&copy, base);
    // Each byte of a character takes the level of its first byte in the copy.
    let mut out = Vec::with_capacity(text.len());
    let mut i = 0;
    for ch in text.chars() {
        let level = info.levels[map[i]].number();
        for _ in 0..ch.len_utf8() { out.push(level); }
        i += ch.len_utf8();
    }
    out
}

/// The OpenType settings for feature bits.
fn feature_settings(bits: u32) -> Vec<harfrust::Feature> {
    let tag = |t: &[u8; 4]| harfrust::Tag::new(t);
    let table: [(&[&[u8; 4]], u32); 15] = [
        (&[b"tnum"], 1), (&[b"pnum"], 1), (&[b"lnum"], 1), (&[b"onum"], 1), (&[b"zero"], 1), (&[b"ordn"], 1), (&[b"frac"], 1),
        (&[b"smcp"], 1), (&[b"c2sc", b"smcp"], 1), (&[b"liga", b"clig"], 0), (&[b"case"], 1),
        (&[b"ss01"], 1), (&[b"ss02"], 1), (&[b"ss03"], 1), (&[b"ss04"], 1),
    ];
    let mut out = Vec::new();
    for (bit, (tags, value)) in table.iter().enumerate() {
        if bits & (1 << bit) != 0 {
            out.extend(tags.iter().map(|t| harfrust::Feature::new(tag(t), *value, ..)));
        }
    }
    out
}

crate::local::ui_local! {
    static STACKS: RefCell<Vec<Vec<String>>> = RefCell::new(alloc::vec![Vec::new()]);
    static FONT_SOURCE: core::cell::Cell<Option<FontSource>> = core::cell::Cell::new(None);
}

/// Where fonts a stack names come from when they are not loaded: the
/// host's platform fonts. Given a family name (lowercase), the font files
/// of that family.
pub type FontSource = fn(&str) -> Vec<&'static [u8]>;

/// Installs the host's font source, or none ([`env::FontSource`](crate::env::FontSource)).
pub(crate) fn set_font_source(source: Option<FontSource>) {
    FONT_SOURCE.with(|cell| cell.set(source));
}

pub(crate) fn font_source() -> Option<FontSource> {
    FONT_SOURCE.with(|cell| cell.get())
}

/// Where a font comes from for a character no loaded font has (a name in
/// a script the app never chose a font for): the platform's fonts. Given
/// the character, a font file and the index of the face in it that has it.
pub type FallbackSource = fn(char) -> Option<(&'static [u8], u32)>;

crate::local::ui_local! {
    static FALLBACK_SOURCE: core::cell::Cell<Option<FallbackSource>> = core::cell::Cell::new(None);
}

/// Installs the host's fallback source, or none ([`env::FallbackSource`](crate::env::FallbackSource)).
pub(crate) fn set_fallback_source(source: Option<FallbackSource>) {
    FALLBACK_SOURCE.with(|cell| cell.set(source));
}

pub(crate) fn fallback_source() -> Option<FallbackSource> {
    FALLBACK_SOURCE.with(|cell| cell.get())
}

/// The platform's fonts as a [`FallbackSource`]: font files (collections
/// included) are searched for a face that has the character, in an order
/// that tries the likeliest first (file names naming the character's
/// script, then sans-serif and regular faces), and each face's coverage is
/// kept once read, so a search reads each file at most once.
#[cfg(all(feature = "std", not(target_arch = "wasm32")))]
pub fn system_fallback_source(c: char) -> Option<(&'static [u8], u32)> {
    use std::sync::Mutex;
    struct File { path: std::path::PathBuf, name: String, faces: Option<Vec<Vec<(u32, u32)>>>, data: Option<&'static [u8]> }
    static FILES: Mutex<Option<Vec<File>>> = Mutex::new(None);
    let mut files = FILES.lock().ok()?;
    let files = files.get_or_insert_with(|| {
        let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
        let mut stack: Vec<std::path::PathBuf> = ["/usr/share/fonts", "/usr/local/share/fonts", "/System/Library/Fonts", "/Library/Fonts", "C:\\Windows\\Fonts"].iter().map(std::path::PathBuf::from).collect();
        if let Some(home) = home { stack.extend([home.join(".local/share/fonts"), home.join(".fonts"), home.join("Library/Fonts")]); }
        let mut out = Vec::new();
        while let Some(dir) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else { continue };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() { stack.push(path); continue; }
                let ext = path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase);
                if !matches!(ext.as_deref(), Some("ttf" | "otf" | "ttc" | "otc")) { continue; }
                if entry.metadata().map_or(true, |m| m.len() > 64 << 20) { continue; }
                let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("").to_ascii_lowercase();
                out.push(File { path, name, faces: None, data: None });
            }
        }
        out
    });
    // The script's name as font files spell it.
    let u = c as u32;
    let hint: &[&str] = match u {
        0x0600..=0x06FF | 0x0750..=0x077F | 0x08A0..=0x08FF | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF => &["arabic", "naskh", "kufi"],
        0x0590..=0x05FF => &["hebrew"],
        0x0900..=0x097F => &["devanagari"],
        0x0E00..=0x0E7F => &["thai"],
        0x0400..=0x04FF => &["sans"],
        0x3040..=0x30FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x2FFFF | 0xFF00..=0xFFEF => &["cjk", "jp", "sc", "tc", "kr"],
        0xAC00..=0xD7AF | 0x1100..=0x11FF => &["cjk", "kr", "hangul"],
        0x1F000..=0x1FAFF => &["emoji", "symbol"],
        _ => &["symbol", "dejavu", "math", "sans"],
    };
    let rank = |name: &str| {
        let mut r = 0;
        if hint.iter().any(|h| name.contains(h)) { r -= 100; }
        if name.contains("sans") { r -= 10; }
        if name.contains("regular") || !name.contains('-') { r -= 5; }
        if name.contains("serif") && !name.contains("sans") { r += 3; }
        if name.contains("bold") || name.contains("italic") || name.contains("light") || name.contains("thin") || name.contains("black") { r += 4; }
        r
    };
    let mut order: Vec<usize> = (0..files.len()).collect();
    order.sort_by_key(|&i| (rank(&files[i].name), files[i].name.clone()));
    for i in order {
        let file = &mut files[i];
        if file.faces.is_none() {
            // Its coverage is kept; its bytes only if it is used.
            let Ok(bytes) = std::fs::read(&file.path) else { file.faces = Some(Vec::new()); continue };
            let data: &[u8] = &bytes;
            let count = skrifa::raw::FileRef::new(data).map_or(0, |f| f.fonts().count() as u32);
            let mut faces = Vec::new();
            for index in 0..count {
                let ranges = FontRef::from_index(data, index).map(|font| {
                    let mut ranges: Vec<(u32, u32)> = Vec::new();
                    for (code, _) in font.charmap().mappings() {
                        match ranges.last_mut() { Some(last) if last.1 + 1 == code => last.1 = code, _ => ranges.push((code, code)) }
                    }
                    ranges
                }).unwrap_or_default();
                faces.push(ranges);
            }
            file.faces = Some(faces);
        }
        let faces = file.faces.as_ref().unwrap();
        for (index, ranges) in faces.iter().enumerate() {
            let covered = ranges.binary_search_by(|&(lo, hi)| if hi < u { core::cmp::Ordering::Less } else if lo > u { core::cmp::Ordering::Greater } else { core::cmp::Ordering::Equal }).is_ok();
            if covered {
                if file.data.is_none() {
                    file.data = std::fs::read(&file.path).ok().map(|bytes| &*Box::leak(bytes.into_boxed_slice()));
                }
                return file.data.map(|d| (d, index as u32));
            }
        }
    }
    None
}

/// The platform's font folders (Linux, macOS, Windows), as a [`FontSource`]:
/// they are indexed by family once, and a family's files are read when
/// first asked for. Collections (`.ttc`) and files over 32 MB are skipped.
#[cfg(all(feature = "std", not(target_arch = "wasm32")))]
pub fn system_font_source(family: &str) -> Vec<&'static [u8]> {
    use std::sync::OnceLock;
    static INDEX: OnceLock<Vec<(String, std::path::PathBuf)>> = OnceLock::new();
    let index = INDEX.get_or_init(|| {
        let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
        let mut roots: Vec<std::path::PathBuf> = ["/usr/share/fonts", "/usr/local/share/fonts", "/System/Library/Fonts", "/Library/Fonts", "C:\\Windows\\Fonts"].iter().map(std::path::PathBuf::from).collect();
        if let Some(home) = home {
            roots.extend([home.join(".local/share/fonts"), home.join(".fonts"), home.join("Library/Fonts")]);
        }
        let mut out = Vec::new();
        let mut stack = roots;
        while let Some(dir) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else { continue };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() { stack.push(path); continue; }
                let ext = path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase);
                if !matches!(ext.as_deref(), Some("ttf" | "otf")) { continue; }
                if entry.metadata().map_or(true, |m| m.len() > 32 << 20) { continue; }
                let Ok(data) = std::fs::read(&path) else { continue };
                let Ok(font) = FontRef::new(&data) else { continue };
                let name = |id| font.localized_strings(id).english_or_first().map(|s| s.chars().collect::<String>());
                if let Some(family) = name(skrifa::string::StringId::TYPOGRAPHIC_FAMILY_NAME).or_else(|| name(skrifa::string::StringId::FAMILY_NAME)) {
                    out.push((family.to_lowercase(), path));
                }
            }
        }
        out
    });
    index.iter().filter(|(f, _)| f == family).filter_map(|(_, path)| std::fs::read(path).ok()).map(|data| &*Box::leak(data.into_boxed_slice())).collect()
}

/// The key of a list of font families, tried in order (CSS
/// `font-family`), for [`TextFormat::family`]. Names compare without case;
/// `system-ui` and `sans-serif` mean any face that is not monospaced,
/// `monospace` one that is.
pub fn font_stack(families: &[impl AsRef<str>]) -> u16 {
    // Each entry may itself be a CSS list: `"Inter, system-ui"`.
    let names: Vec<String> = families.iter()
        .flat_map(|f| f.as_ref().split(',').map(|n| n.trim().trim_matches(|c| c == '"' || c == '\'').to_lowercase()).collect::<Vec<_>>())
        .filter(|n| !n.is_empty())
        .collect();
    if names.is_empty() { return 0; }
    STACKS.with(|stacks| {
        let mut stacks = stacks.borrow_mut();
        match stacks.iter().position(|s| *s == names) {
            Some(i) => i as u16,
            None => { stacks.push(names); (stacks.len() - 1).min(usize::from(u16::MAX)) as u16 }
        }
    })
}

fn stack_names(key: u16) -> Vec<String> {
    STACKS.with(|stacks| stacks.borrow().get(usize::from(key)).cloned().unwrap_or_default())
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
    stretch: f32,
    opsz: f32,
    shaper: ShaperInstance,
    location: Location,
    metrics: VMetrics,
    plans: Vec<(harfrust::Script, harfrust::Direction, u32, ShapePlan)>,
}

struct Face {
    font: FontRef<'static>,
    data: ShaperData,
    upem: f32,
    /// The weight axis range of a variable font.
    weight_axis: Option<(f32, f32)>,
    weight: f32,
    italic: bool,
    /// The family name, lowercase (typographic family, else family).
    family: String,
    /// A fixed-pitch face (`post.isFixedPitch`).
    mono: bool,
    /// The width and optical size axis ranges of a variable font.
    width_axis: Option<(f32, f32)>,
    opsz_axis: Option<(f32, f32)>,
    instances: Vec<Instance>,
    /// A shaper's data per pool thread (`prepare`): shaping writes the
    /// data's lookup caches, which threads sharing one would contend on.
    #[cfg_attr(not(feature = "std"), allow(dead_code))]
    workers: Vec<ShaperData>,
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

/// A paragraph's shaping inputs. Look up borrowed ranges without
/// serializing them or copying the paragraph on a cache hit.
#[derive(Clone, Hash, Eq, PartialEq)]
struct ShapeKey {
    font: FontKey,
    rtl: bool,
    features: u32,
    text: Box<str>,
    isolates: Box<[(u32, u32)]>,
    runs: Box<[(u32, u32, FontKey)]>,
}

#[derive(Hash)]
struct ShapeQuery<'a> {
    font: FontKey,
    rtl: bool,
    features: u32,
    text: &'a str,
    isolates: &'a [(u32, u32)],
    runs: &'a [(u32, u32, FontKey)],
}

impl ShapeQuery<'_> {
    fn to_key(&self) -> ShapeKey {
        ShapeKey { font: self.font, rtl: self.rtl, features: self.features, text: self.text.into(), isolates: self.isolates.into(), runs: self.runs.into() }
    }
}

impl hashbrown::Equivalent<ShapeKey> for ShapeQuery<'_> {
    fn equivalent(&self, key: &ShapeKey) -> bool {
        self.font == key.font && self.rtl == key.rtl && self.features == key.features
            && self.text == &*key.text && self.isolates == &*key.isolates && self.runs == &*key.runs
    }
}

/// The fonts and caches. One per UI.
pub(crate) struct TextSystem {
    faces: Vec<Face>,
    shaped: HashMap<ShapeKey, Arc<Shaped>>,
    outlines: HashMap<(FontKey, u32), Rc<[f32]>>,
    /// Each font instance's glyph ink boxes, by glyph id, from the
    /// outlines: NaN not read yet, `x0 > x1` no ink.
    ink: Vec<(FontKey, Vec<[f32; 4]>)>,
    /// Families already asked of the font source.
    asked: Vec<String>,
    /// Characters already asked of the fallback source.
    asked_chars: alloc::collections::BTreeSet<char>,
    /// The blocks lately laid out, most recent first (`shared`).
    blocks: Vec<(Box<str>, TextFormat, Box<[(u32, u32)]>, Arc<TextBlock>)>,
}

/// Blocks kept to share, at most: more than a list row's texts.
const BLOCKS_KEPT: usize = 48;

const SHAPE_CACHE_LIMIT: usize = 16_384;

impl TextSystem {
    pub(crate) fn new() -> Self {
        #[allow(unused_mut)]
        let mut system = Self { faces: Vec::new(), shaped: HashMap::new(), outlines: HashMap::new(), ink: Vec::new(), asked: Vec::new(), asked_chars: alloc::collections::BTreeSet::new(), blocks: Vec::new() };
        #[cfg(feature = "font-inter")]
        system.add_font(INTER);
        #[cfg(feature = "font-hebrew")]
        system.add_font(NOTO_SANS_HEBREW);
        #[cfg(feature = "font-arabic")]
        system.add_font(NOTO_SANS_ARABIC);
        #[cfg(feature = "font-japanese")]
        system.add_font(NOTO_SANS_JP);
        system
    }

    /// Add an OpenType font. Returns false when it cannot be read.
    pub(crate) fn add_font(&mut self, data: &'static [u8]) -> bool {
        self.add_face(data, 0)
    }

    /// Add face `index` of a font file (a collection, `.ttc`, has several).
    pub(crate) fn add_face(&mut self, data: &'static [u8], index: u32) -> bool {
        let Ok(font) = FontRef::from_index(data, index) else { return false };
        let shaper_data = ShaperData::new(&font);
        let upem = font.head().map_or(1000.0, |head| f32::from(head.units_per_em()));
        let weight_axis = font.axes().iter().find(|axis| axis.tag() == harfrust::Tag::new(b"wght")).map(|axis| (axis.min_value(), axis.max_value()));
        let (weight, italic) = font.os2().map_or((400.0, false), |os2| (f32::from(os2.us_weight_class()), os2.fs_selection().bits() & 1 != 0));
        let axis = |name: &[u8; 4]| font.axes().iter().find(|axis| axis.tag() == harfrust::Tag::new(name)).map(|axis| (axis.min_value(), axis.max_value()));
        let (width_axis, opsz_axis) = (axis(b"wdth"), axis(b"opsz"));
        let name = |id| font.localized_strings(id).english_or_first().map(|s| s.chars().collect::<String>());
        let family = name(skrifa::string::StringId::TYPOGRAPHIC_FAMILY_NAME).or_else(|| name(skrifa::string::StringId::FAMILY_NAME)).unwrap_or_default().to_lowercase();
        let mono = font.post().is_ok_and(|post| post.is_fixed_pitch() != 0) || family.contains("mono");
        self.faces.push(Face { font, data: shaper_data, upem, weight_axis, weight, italic, family, mono, width_axis, opsz_axis, instances: Vec::new(), workers: Vec::new() });
        // A block laid out before may choose this face now.
        self.blocks.clear();
        true
    }

    pub(crate) fn clear_caches(&mut self) {
        self.shaped.clear();
        self.blocks.clear();
        self.outlines.clear();
        self.ink.clear();
    }

    /// Whether `face` answers to the family `name` (or the generic families
    /// `system-ui`, `sans-serif`, `ui-sans-serif`, `monospace`,
    /// `ui-monospace`).
    fn in_family(face: &Face, name: &str) -> bool {
        match name {
            "system-ui" | "sans-serif" | "ui-sans-serif" => !face.mono,
            "monospace" | "ui-monospace" => face.mono,
            _ => face.family == name,
        }
    }

    /// Load the faces of the stack's families that no font has, from the
    /// host's font source, once per family.
    fn load_missing(&mut self, family: u16) {
        let Some(source) = font_source() else { return };
        for name in stack_names(family) {
            if matches!(name.as_str(), "system-ui" | "sans-serif" | "ui-sans-serif" | "monospace" | "ui-monospace") || self.asked.contains(&name) {
                continue;
            }
            self.asked.push(name.clone());
            if !self.faces.iter().any(|f| f.family == name) {
                for data in source(&name) {
                    self.add_font(data);
                }
            }
        }
    }

    /// The faces of stack `family`, in its order of families (each family's
    /// faces in the order added); all faces when none matches or no stack.
    fn candidates(&self, family: u16) -> Vec<usize> {
        let mut out = Vec::new();
        for name in stack_names(family) {
            let first = self.faces.iter().enumerate().filter(|(i, f)| !out.contains(i) && Self::in_family(f, &name)).map(|(i, _)| i).collect::<Vec<_>>();
            if !first.is_empty() {
                // The first family with faces is the one; the rest are
                // its fallbacks, in order.
                out.extend(first);
            }
        }
        if out.is_empty() { (0..self.faces.len()).collect() } else { out }
    }

    /// The font instance for `weight` and `italic` in the first family of
    /// `format`'s stack that the fonts have: a variable face set to the
    /// weight, width and optical size, or the static face nearest to them.
    pub(crate) fn select(&mut self, format: &TextFormat) -> Option<FontKey> {
        self.load_missing(format.family);
        let (weight, italic) = (f32::from(format.weight), format.italic);
        let candidates = self.candidates(format.family);
        let first = *candidates.first()?;
        let family = &self.faces[first].family.clone();
        let face_index = candidates.into_iter().filter(|&i| self.faces[i].family == *family || format.family == 0).min_by_key(|&index| {
            let face = &self.faces[index];
            let distance = match face.weight_axis {
                Some((min, max)) if weight >= min && weight <= max => 0.0,
                _ => (face.weight - weight).abs(),
            };
            (u32::from(face.italic != italic) << 16) + distance as u32
        })?;
        Some(self.instance(face_index, weight, format.stretch, format.size))
    }

    /// Face `face_index` at `weight`, `stretch` and the optical size for
    /// `size` (its nearest, for a static face).
    fn instance(&mut self, face_index: usize, weight: f32, stretch: f32, size: f32) -> FontKey {
        let face = &mut self.faces[face_index];
        let target = match face.weight_axis {
            Some((min, max)) => weight.clamp(min, max),
            None => face.weight,
        };
        let stretch = face.width_axis.map_or(100.0, |(min, max)| stretch.clamp(min, max));
        // Optical size follows the font size (CSS `font-optical-sizing:
        // auto`), to whole points so instances stay few.
        let opsz = face.opsz_axis.map_or(0.0, |(min, max)| libm::roundf(size * 0.75).clamp(min, max));
        let instance_index = match face.instances.iter().position(|instance| instance.weight == target && instance.stretch == stretch && instance.opsz == opsz) {
            Some(index) => index,
            None => {
                let mut variations: Vec<(&str, f32)> = Vec::new();
                if face.weight_axis.is_some() { variations.push(("wght", target)); }
                if face.width_axis.is_some() { variations.push(("wdth", stretch)); }
                if face.opsz_axis.is_some() { variations.push(("opsz", opsz)); }
                let shaper = ShaperInstance::from_variations(&face.font, variations.iter().copied());
                let location = face.font.axes().location(variations.iter().copied());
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
                face.instances.push(Instance { weight: target, stretch, opsz, shaper, location, metrics, plans: Vec::new() });
                face.instances.len() - 1
            }
        };
        ((face_index as u32) << 16) | instance_index as u32
    }

    /// [`fallback_face`](Self::fallback_face), else a face the host's
    /// fallback source finds for the text's first character no font has,
    /// loaded and tried (each character asked once).
    fn fallback_or_discover(&mut self, primary: FontKey, text: &str, family: u16) -> Option<usize> {
        if let Some(face) = self.fallback_face(primary, text, family) { return Some(face); }
        let source = fallback_source()?;
        let mut added = false;
        for c in text.chars().filter(|c| !c.is_whitespace()) {
            let covered = self.faces.iter().any(|f| f.font.charmap().map(c).is_some_and(|g| g.to_u32() != 0));
            if covered || !self.asked_chars.insert(c) { continue; }
            if let Some((data, index)) = source(c) && self.add_face(data, index) { added = true; }
        }
        if added { self.fallback_face(primary, text, family) } else { None }
    }

    /// The first face other than `primary`'s that has every character of
    /// `text` (whitespace aside), for glyphs the primary lacks.
    fn fallback_face(&self, primary: FontKey, text: &str, family: u16) -> Option<usize> {
        let primary_face = (primary >> 16) as usize;
        // The stack's families first, then every other face.
        let mut order = self.candidates(family);
        let rest: Vec<usize> = (0..self.faces.len()).filter(|f| !order.contains(f)).collect();
        order.extend(rest);
        order.into_iter().filter(|&f| f != primary_face).find(|&f| {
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
    fn shape_run(&mut self, font: FontKey, text: &str, rtl: Option<bool>, features: u32) -> RunOut {
        let face = &mut self.faces[(font >> 16) as usize];
        let instance_index = (font & 0xffff) as usize;
        let buffer = run_buffer(text, rtl);
        let (script, direction) = (buffer.script(), buffer.direction());
        // The plans are keyed by the segment properties; take them out while
        // the shaper borrows the instance.
        let mut plans = core::mem::take(&mut face.instances[instance_index].plans);
        let plan_index = match plans.iter().position(|(s, d, f, _)| *s == script && *d == direction && *f == features) {
            Some(index) => index,
            None => {
                plans.push((script, direction, features, new_plan(face, &face.instances[instance_index], &buffer, features)));
                plans.len() - 1
            }
        };
        let out = run_with(face, &face.data, &face.instances[instance_index], buffer, &plans[plan_index].3);
        face.instances[instance_index].plans = plans;
        out
    }

    /// Shape one paragraph (no newlines), cached by string and font. Mixed
    /// directions (Arabic or Hebrew with Latin, say) are shaped by bidi
    /// level runs (Unicode's algorithm, `unicode_bidi`), and each glyph
    /// keeps its level, so lines break in logical order and `visual_xs`
    /// reorders each line for display.
    fn shape(&mut self, font: FontKey, text: &str, format: &TextFormat, isolates: &[(u32, u32)], runs: &[(u32, u32, FontKey)]) -> Arc<Shaped> {
        let (rtl, features) = (format.rtl, format.features);
        let query = ShapeQuery { font, rtl, features, text, isolates, runs };
        if let Some(shaped) = self.shaped.get(&query) {
            return shaped.clone();
        }
        if self.shaped.len() >= SHAPE_CACHE_LIMIT {
            self.shaped.clear();
        }
        let Glyphs { mut ids, mut advances, mut dx, mut dy, mut clusters, mut levels, mut fonts } = shape_primary(text, font, rtl, features, isolates, runs, &mut |f, t, r, feat| self.shape_run(f, t, r, feat));
        // Font fallback: runs of glyphs the font lacks (glyph 0), shaped
        // again with the first other font that has their characters.
        if (self.faces.len() > 1 || fallback_source().is_some()) && ids.contains(&0) {
            if fonts.is_empty() {
                fonts = alloc::vec![font; ids.len()];
            }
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
                    && let Some(face) = self.fallback_or_discover(font, &text[from..to], format.family)
                {
                    // At the weight of the run it stands in for.
                    let weight = self.faces[(fonts[g] >> 16) as usize].instances[(fonts[g] & 0xffff) as usize].weight;
                    let key = self.instance(face, weight, format.stretch, format.size);
                    let rtl = levels.get(g).map(|level| level % 2 == 1);
                    let (i, a, x, y, c) = self.shape_run(key, &text[from..to], rtl, features);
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
        }
        let shaped = Arc::new(finish(text, font, Glyphs { ids, advances, dx, dy, clusters, levels, fonts }));
        self.shaped.insert(query.to_key(), shaped.clone());
        shaped
    }

    /// Shapes the paragraphs of `texts` (without styled runs) that the
    /// cache lacks, together on craft_scene's pool, so that laying each out
    /// (`shared`) finds them shaped. A paragraph needing a fallback font
    /// is left to that (fallback fonts load on this thread).
    #[cfg(feature = "std")]
    pub(crate) fn prepare(&mut self, texts: &[(&str, TextFormat, &[(u32, u32)])]) {
        let mut misses = Vec::new();
        let mut seen = hashbrown::HashSet::new();
        // A group's first paragraph is shaped here: its instance makes its
        // plans once, for the threads to share.
        let mut warmed: Vec<(FontKey, bool, u32)> = Vec::new();
        for &(text, format, isolates) in texts {
            if self.blocks.iter().any(|(t, f, iso, _)| &**t == text && *f == format && **iso == *isolates) { continue; }
            let Some(font) = self.select(&format) else { continue };
            let features = format.features;
            let mut base = 0usize;
            let mut last = format.rtl;
            for paragraph in text.split('\n') {
                let start = base;
                base += paragraph.len() + 1;
                let paragraph = paragraph.strip_suffix('\r').unwrap_or(paragraph);
                let rtl = paragraph_rtl(paragraph, &format, &mut last);
                let format = TextFormat { rtl, ..format };
                let local: Vec<(u32, u32)> = isolates.iter()
                    .filter_map(|&(a, b)| {
                        let (a, b) = ((a as usize).max(start), (b as usize).min(start + paragraph.len()));
                        (a < b).then(|| ((a - start) as u32, (b - start) as u32))
                    })
                    .collect();
                let query = ShapeQuery { font, rtl, features, text: paragraph, isolates: &local, runs: &[] };
                if self.shaped.contains_key(&query) { continue; }
                if !warmed.contains(&(font, rtl, features)) {
                    warmed.push((font, rtl, features));
                    self.shape(font, paragraph, &format, &local, &[]);
                    continue;
                }
                let key = query.to_key();
                if !seen.insert(key.clone()) { continue; }
                misses.push(key);
            }
        }
        if misses.is_empty() { return; }
        let fallback = self.faces.len() > 1 || fallback_source().is_some();
        // Each pool thread its own shaper data for the faces it shapes in.
        let threads = craft_scene::__threads();
        for m in &misses {
            let face = &mut self.faces[(m.font >> 16) as usize];
            while face.workers.len() < threads { let data = ShaperData::new(&face.font); face.workers.push(data); }
        }
        let faces = &self.faces[..];
        let _s = crate::stages::span("shape.par");
        crate::stages::count("shape.misses", misses.len());
        // In chunks, each with the plans it makes for segment properties
        // the instances lack (a plan costs more than a short paragraph).
        let chunk = misses.len().div_ceil(64).max(16);
        let chunks: Vec<&[ShapeKey]> = misses.chunks(chunk).collect();
        let shaped: Vec<Option<Shaped>> = craft_scene::__par_map_by(&chunks, 1, |part| {
            let mut made = Vec::new();
            part.iter().map(|m| {
                let glyphs = shape_primary(&m.text, m.font, m.rtl, m.features, &m.isolates, &[], &mut |f, t, r, feat| shape_run_shared(faces, &mut made, f, t, r, feat));
                (!(fallback && glyphs.ids.contains(&0))).then(|| finish(&m.text, m.font, glyphs))
            }).collect::<Vec<_>>()
        }).into_iter().flatten().collect();
        for (m, shaped) in misses.into_iter().zip(shaped) {
            let Some(shaped) = shaped else { continue };
            if self.shaped.len() >= SHAPE_CACHE_LIMIT {
                self.shaped.clear();
            }
            self.shaped.insert(m, Arc::new(shaped));
        }
    }

    /// Shape `text` for a node.
    /// `text` laid out, shared with the element that lately showed the same
    /// words with the same format and isolates (a list's rows: their
    /// labels and buttons say the same, laid out once). Text with styled
    /// runs is its own.
    pub(crate) fn shared(&mut self, text: &str, format: TextFormat, isolates: &[(u32, u32)], spans: &[TextSpan]) -> Arc<TextBlock> {
        if !spans.is_empty() { return Arc::new(self.layout_rich(text, format, isolates, spans)); }
        if let Some(i) = self.blocks.iter().position(|(t, f, iso, _)| &**t == text && *f == format && **iso == *isolates) {
            let found = self.blocks[i].3.clone();
            if i > 0 { self.blocks[..=i].rotate_right(1); }
            return found;
        }
        let block = Arc::new(self.layout_rich(text, format, isolates, &[]));
        if self.blocks.len() == BLOCKS_KEPT { self.blocks.pop(); }
        self.blocks.insert(0, (text.into(), format, isolates.into(), block.clone()));
        block
    }

    pub(crate) fn layout(&mut self, text: &str, format: TextFormat) -> TextBlock {
        self.layout_isolated(text, format, &[])
    }

    /// Shape `text` with `isolates`: byte ranges of inserted values (a
    /// message's arguments) that bidi treats as isolated, as if each were
    /// between U+2068 and U+2069, without those characters in the text.
    pub(crate) fn layout_isolated(&mut self, text: &str, format: TextFormat, isolates: &[(u32, u32)]) -> TextBlock {
        self.layout_rich(text, format, isolates, &[])
    }

    /// Shape `text` with `isolates` and `spans`: byte ranges with a weight,
    /// a slant or a family of their own take their own font, inside one paragraph
    /// (one bidi resolution, one set of break opportunities). Glyphs do not
    /// kern or join across a change of font, as in browsers. A span's color
    /// and decoration are the painter's (`TextBlock::placed`).
    pub(crate) fn layout_rich(&mut self, text: &str, format: TextFormat, isolates: &[(u32, u32)], spans: &[TextSpan]) -> TextBlock {
        let font = self.select(&format);
        let Some(font) = font else {
            return TextBlock::empty(format);
        };
        let size = format.size;
        let tracking = format.tracking * size;
        // The spans that change the font, with theirs.
        let mut fonts: Vec<(u32, u32, FontKey)> = Vec::new();
        for span in spans {
            let (weight, italic, family) = (span.style.weight.unwrap_or(format.weight), span.style.italic.unwrap_or(format.italic), span.style.family.unwrap_or(format.family));
            if (weight, italic, family) == (format.weight, format.italic, format.family) || span.start >= span.end { continue; }
            if let Some(key) = self.select(&TextFormat { weight, italic, family, ..format })
                && key != font
            {
                fonts.push((span.start, span.end, key));
            }
        }
        fonts.sort_by_key(|run| run.0);
        let mut next_font = 0;
        let mut active_fonts = Vec::new();
        let mut base = 0usize;
        let mut last = format.rtl;
        let paragraphs: Vec<Paragraph> = text
            .split('\n')
            .map(|paragraph| {
                let start = base;
                base += paragraph.len() + 1;
                let paragraph = paragraph.strip_suffix('\r').unwrap_or(paragraph);
                let rtl = paragraph_rtl(paragraph, &format, &mut last);
                // This paragraph's isolates, from its own start.
                let local: Vec<(u32, u32)> = isolates.iter()
                    .filter_map(|&(a, b)| {
                        let (a, b) = ((a as usize).max(start), (b as usize).min(start + paragraph.len()));
                        (a < b).then(|| ((a - start) as u32, (b - start) as u32))
                    })
                    .collect();
                // Advance the font runs once in text order; a run that
                // crosses a newline remains active on the next paragraph.
                active_fonts.retain(|&(_, end, _)| end as usize > start);
                let end = start + paragraph.len();
                while let Some(&run) = fonts.get(next_font).filter(|run| (run.0 as usize) < end) {
                    if run.1 as usize > start { active_fonts.push(run); }
                    next_font += 1;
                }
                let runs: Vec<(u32, u32, FontKey)> = active_fonts.iter()
                    .filter_map(|&(a, b, key)| {
                        let (a, b) = ((a as usize).max(start), (b as usize).min(start + paragraph.len()));
                        (a < b && paragraph.is_char_boundary(a - start) && paragraph.is_char_boundary(b - start))
                            .then(|| ((a - start) as u32, (b - start) as u32, key))
                    })
                    .collect();
                let shaped = self.shape(font, paragraph, &TextFormat { rtl, ..format }, &local, &runs);
                let mut xs = Vec::with_capacity(shaped.len() + 1);
                let mut x = 0.0;
                for &advance in &shaped.advances {
                    xs.push(x);
                    x += advance * size + tracking;
                }
                xs.push(x);
                Paragraph { shaped, base: start, len: paragraph.len(), xs, rtl }
            })
            .collect();
        let width = paragraphs.iter().map(Paragraph::width).fold(0.0, f32::max);
        let metrics = self.face(font).1.metrics;
        TextBlock { format, font: Some(font), paragraphs, width, metrics, viewport: None, lines: craft_flat::Lock::new(None), shaped_wrap: craft_flat::Lock::new(None) }
    }

    /// Lay out the requested unwrapped lines, keeping their document byte
    /// offsets and logical y positions. Adjacent requested lines share one
    /// shaping job, including their inline font runs.
    pub(crate) fn layout_viewport(&mut self, format: TextFormat, spans: &[TextSpan], viewport: &TextViewport, previous: Option<&TextBlock>) -> TextBlock {
        let Some(font) = self.select(&format) else { return TextBlock::empty(format) };
        let mut paragraphs = Vec::new();
        let mut width = previous.filter(|block| block.format == format && block.viewport.as_ref().is_some_and(|old| old.source == viewport.source))
            .map_or(0.0, |block| block.width);
        for rows in &viewport.rows {
            let start = viewport.source.line_start(rows.start);
            let end = viewport.source.line_start(rows.end) - usize::from(rows.end < viewport.source.lines());
            let rtl = if format.auto { viewport.source.prior_direction(rows.start).map(|dir| dir == crate::style::Dir::Rtl).unwrap_or(format.rtl) }
                else { format.rtl };
            let local: Vec<_> = spans.iter().take_while(|span| (span.start as usize) < end)
                .filter_map(|span| {
                    let lo = start.max(span.start as usize);
                    let hi = end.min(span.end as usize);
                    (lo < hi).then(|| TextSpan { start: (lo - start) as u32, end: (hi - start) as u32, style: span.style })
                }).collect();
            let piece = self.layout_rich(&viewport.source.rows(rows.clone()), TextFormat { rtl, ..format }, &[], &local);
            width = width.max(piece.width);
            paragraphs.extend(piece.paragraphs.into_iter().map(|mut paragraph| { paragraph.base += start; paragraph }));
        }
        crate::stages::count("editor.shaped_rows", paragraphs.len());
        TextBlock { format, font: Some(font), paragraphs, width, metrics: self.face(font).1.metrics, viewport: Some(viewport.clone()), lines: craft_flat::Lock::new(None), shaped_wrap: craft_flat::Lock::new(None) }
    }

    /// The ellipsis glyph and its advance at `size`, for truncation.
    pub(crate) fn ellipsis(&mut self, font: FontKey, size: f32) -> Option<(u32, f32)> {
        let shaped = self.shape(font, "…", &TextFormat::default(), &[], &[]);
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
    shaped: Arc<Shaped>,
    /// Where the paragraph's text starts in the block's text, in bytes, and
    /// how long it is.
    base: usize,
    len: usize,
    /// The pen position before each glyph, and the paragraph's width last.
    xs: Vec<f32>,
    /// It runs right to left (its base level).
    rtl: bool,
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
    /// Where a line that follows its element's shape sits (`shaped_lines`):
    /// `None` for a line of the content box's width on the next row.
    pub shape: Option<ShapedRow>,
}

/// A line's row and its span in the content box, when lines follow the
/// element's outline (`GEOMETRY.md` §6).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ShapedRow {
    /// Its row: its top is `row × line height` below the content's.
    pub row: u32,
    /// Its span's start from the content box's left edge, and its width.
    pub offset: f32,
    pub width: f32,
}

/// The rows an element's outline leaves its text (`GEOMETRY.md` §6): each
/// line band of the content box (`line_height` tall, from its top) that the
/// shape (`radius`, corners of exponent `corners`, on the `outer` box) leaves room in, with its span inside
/// the content box (`craft_flat::geometry::band_span`). `content` is the content
/// box relative to the outer box: left, top, width, height.
pub(crate) fn shaped_rows(radius: [f32; 4], corners: f32, outer: [f32; 2], content: [f32; 4], line_height: f32) -> Vec<ShapedRow> {
    let outline = if !radius.iter().any(|&r| r > 0.0) { craft_flat::declare::Outline::Rect }
        else if corners == 2.0 { craft_flat::declare::Outline::Rounded((radius).map(crate::math::len)) }
        else { craft_flat::declare::Outline::Superellipse((radius).map(crate::math::len), crate::math::factor(corners).units()) };
    let [left, top, width, height] = content;
    let mut rows = Vec::new();
    if !(line_height > 0.0) { return rows; }
    let count = libm::floorf((height / line_height) + 1e-4).max(0.0) as u32;
    for row in 0..count {
        let y0 = top + row as f32 * line_height;
        let Some([l, r]) = craft_flat::geometry::band_span(outline, crate::math::len(outer[0]), crate::math::len(outer[1]), crate::math::len(y0), crate::math::len((y0 + line_height).min(outer[1]))).map(|s| s.map(craft_flat::declare::Lu::from_units)) else { continue };
        let (start, end) = (l.max(crate::math::lu(left)), r.min(crate::math::lu(left + width)));
        if end > start {
            rows.push(ShapedRow { row, offset: crate::math::px(start - crate::math::lu(left)), width: crate::math::px(end - start) });
        }
    }
    rows
}

/// A paragraph broken on the rows its element's outline leaves
/// (`craft_flat::declare::shaped_lines`): row `i` of the kernel is `rows[i]`, and
/// rows past them take the content box's width.
struct ShapedParagraph<'a> {
    paragraph: &'a Paragraph,
    rows: &'a [ShapedRow],
    width: f32,
    slack: f32,
}

impl shaped_lines::BreakSource for ShapedParagraph<'_> {
    fn glyphs(&self) -> u32 { self.paragraph.shaped.len() as u32 }

    fn break_count(&self) -> usize { self.paragraph.shaped.breaks.len() }

    fn break_at(&self, index: usize) -> (u32, u32) {
        let b = self.paragraph.shaped.breaks[index];
        (b.end, b.next)
    }

    fn fits(&self, start: u32, end: u32, row: usize) -> bool {
        let width = self.rows.get(row).map_or(self.width, |r| r.width);
        self.paragraph.visible_width(start, end) <= width + self.slack
    }

    /// Past the shape's rows, every row takes the content box's width.
    fn widest(&self) -> usize { self.rows.len() }
}

/// One placed glyph's source (`TextBlock::placed`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Placed {
    pub line: u32,
    pub byte: u32,
    pub advance: f32,
    pub font: FontKey,
}

/// How lines that do not fit are cut ([`TextBlock::place`]).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Cut {
    /// The ellipsis glyph and its advance; `None`: never cut.
    pub ellipsis: Option<(u32, f32)>,
    /// Cut the last line even when it fits: text was cut after it.
    pub last: bool,
    /// Keep the line's start and end around the ellipsis.
    pub middle: bool,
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
    viewport: Option<TextViewport>,
    /// Locked, not borrowed: a layout on several threads measures it
    /// (`graph::scene::UiMeasure`).
    lines: craft_flat::Lock<Option<(u32, Arc<[Line]>)>>,
    /// The wrap width balanced or pretty lines chose, by box width and mode.
    shaped_wrap: craft_flat::Lock<Option<(u32, TextWrap, f32)>>,
}

/// The lines available in an unwrapped text block. `rows` are sorted,
/// disjoint, nonempty ranges into the document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TextViewport {
    pub source: crate::rx::editor_viewport::RowSource,
    pub rows: Vec<core::ops::Range<usize>>,
}

impl TextViewport {
    fn row(&self, mut paragraph: usize) -> usize {
        for rows in &self.rows {
            if paragraph < rows.len() { return rows.start + paragraph; }
            paragraph -= rows.len();
        }
        self.source.lines()
    }

    fn paragraph(&self, row: usize) -> Option<usize> {
        let mut index = 0;
        for rows in &self.rows {
            if row < rows.start { break; }
            if rows.contains(&row) { return Some(index + row - rows.start); }
            index += rows.len();
        }
        None
    }
}

/// How wrapping text chooses its lines (CSS `text-wrap`).
#[open_enum]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextWrap {
    /// As many words on each line as fit.
    Greedy,
    /// Lines of about equal width: the narrowest wrap that keeps the line
    /// count (`text-wrap: balance`, for headings).
    Balance,
    /// No short last line: words move down from the line before while the
    /// line count holds (`text-wrap: pretty`, for paragraphs).
    Pretty,
}

/// A glyph placed by `TextBlock::place`: id and baseline position.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlacedGlyph {
    /// The glyph's id in its font.
    pub id: u32,
    /// Its baseline origin's x, in pixels.
    pub x: f32,
    /// Its baseline's y, in pixels.
    pub y: f32,
}

/// Placed glyphs as planes: ids, baseline x and baseline y in separate
/// arrays, which placement fills and the canvas encoder copies in bulk.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GlyphPlanes {
    /// Each glyph's id in its font.
    pub ids: Vec<u32>,
    /// Each glyph's baseline origin x, in pixels.
    pub x: Vec<f32>,
    /// Each glyph's baseline y, in pixels.
    pub y: Vec<f32>,
}

impl GlyphPlanes {
    /// Empty, with room for `capacity` glyphs.
    pub fn with_capacity(capacity: usize) -> Self {
        Self { ids: Vec::with_capacity(capacity), x: Vec::with_capacity(capacity), y: Vec::with_capacity(capacity) }
    }

    /// How many glyphs it holds.
    pub fn len(&self) -> usize {
        self.ids.len()
    }

    /// Whether it holds no glyphs.
    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    /// The glyph at `index`; panics past the end.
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
    /// Where paragraph `paragraph`'s lines sit across their box, given
    /// `align` for the element's direction (0 left, 0.5 centered, 1 right):
    /// under `auto`, a paragraph that runs the other way from the element
    /// aligns to its own start, so start and end trade sides.
    pub(crate) fn paragraph_align(&self, paragraph: u32, align: f32) -> f32 {
        match self.paragraphs.get(paragraph as usize) {
            Some(p) if self.format.auto && p.rtl != self.format.rtl => 1.0 - align,
            _ => align,
        }
    }

    /// Where `line` starts across a box `width` wide with `align` (as
    /// `place` puts it, without a cut).
    fn line_left(&self, line: &Line, width: f32, align: f32) -> f32 {
        let (x, width) = match line.shape { Some(shaped) => (shaped.offset, shaped.width), None => (0.0, width) };
        x + (width - line.width) * self.paragraph_align(line.paragraph, align)
    }

    fn empty(format: TextFormat) -> Self {
        Self { format, font: None, paragraphs: Vec::new(), width: 0.0, metrics: VMetrics::default(), viewport: None, lines: craft_flat::Lock::new(None), shaped_wrap: craft_flat::Lock::new(None) }
    }

    /// The lines for `wrap` (no wrapping when `None`), greedy at the break
    /// opportunities; a word wider than the line overflows it, whole.
    pub(crate) fn lines(&self, wrap: Option<f32>) -> Arc<[Line]> {
        let key = wrap.map_or(u32::MAX, f32::to_bits);
        if let Some((cached, lines)) = self.lines.with(|l| l.clone())
            && cached == key
        {
            return lines;
        }
        let lines: Arc<[Line]> = self.break_lines(wrap).into();
        self.lines.set(Some((key, lines.clone())));
        lines
    }

    /// [`measure`](Self::measure) without the block's kept lines: for a
    /// measure on any thread, which keeps its own answers (a block is
    /// shared by elements, and threads would take turns at its cache).
    pub(crate) fn measure_apart(&self, wrap: Option<f32>) -> (f32, f32) {
        if let Some(viewport) = &self.viewport { return (self.width, viewport.source.lines() as f32 * self.format.line_height); }
        if self.paragraphs.is_empty() {
            return (0.0, self.format.line_height);
        }
        let lines = self.break_lines(wrap);
        let width = lines.iter().map(|line| line.width).fold(0.0, f32::max);
        (width, lines.len() as f32 * self.format.line_height)
    }

    /// The lines for `wrap`, broken again.
    fn break_lines(&self, wrap: Option<f32>) -> Vec<Line> {
        let mut lines = Vec::new();
        for (index, paragraph) in self.paragraphs.iter().enumerate() {
            let count = paragraph.shaped.len() as u32;
            let paragraph_index = index as u32;
            let Some(wrap) = wrap.filter(|&wrap| paragraph.width() > wrap + 0.01) else {
                lines.push(Line { paragraph: paragraph_index, start: 0, end: count, width: paragraph.width(), shape: None });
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
                    lines.push(Line { paragraph: paragraph_index, start, end: count, width: paragraph.visible_width(start, count), shape: None });
                    break;
                }
                let (end, next) = match fit {
                    Some(fit) if fit.end > start => (fit.end, fit.next),
                    _ => {
                        // No break fits: the word stays whole and overflows
                        // the line (CSS's `overflow-wrap: normal`).
                        match breaks.peek() {
                            Some(&&word) if word.end > start => (word.end, word.next),
                            _ => (count, count),
                        }
                    }
                };
                lines.push(Line { paragraph: paragraph_index, start, end, width: paragraph.visible_width(start, end), shape: None });
                start = next;
            }
        }
        if lines.is_empty() {
            lines.push(Line { paragraph: 0, start: 0, end: 0, width: 0.0, shape: None });
        }
        lines
    }

    /// The least width a line needs, wider than `wrap`, for `lines(wrap)`
    /// to break otherwise: a line taking the first break that did not fit,
    /// or its paragraph's rest (`None`: no wider wrap breaks otherwise).
    /// Greedy breaking at `wrap` stands up to the first of these, so a
    /// text's sizes over every width come one breaking each.
    pub(crate) fn next_break(&self, wrap: f32) -> Option<f32> {
        let limit = wrap + 0.01;
        let mut least: Option<f32> = None;
        let mut note = |w: f32| if w > limit { least = Some(least.map_or(w, |l: f32| l.min(w))) };
        for paragraph in self.paragraphs.iter() {
            let count = paragraph.shaped.len() as u32;
            if paragraph.width() <= limit { continue; }
            note(paragraph.width());
            let mut start = 0u32;
            let mut breaks = paragraph.shaped.breaks.iter().peekable();
            while start < count {
                let mut fit: Option<Break> = None;
                while let Some(&&candidate) = breaks.peek() {
                    if candidate.next <= start {
                        breaks.next();
                        continue;
                    }
                    let width = paragraph.visible_width(start, candidate.end);
                    if width <= limit {
                        fit = Some(candidate);
                        breaks.next();
                    } else {
                        note(width);
                        break;
                    }
                }
                let rest = paragraph.visible_width(start, count);
                if rest <= limit { break; }
                note(rest);
                let next = match fit {
                    Some(fit) if fit.end > start => fit.next,
                    _ => match breaks.peek() {
                        Some(&&word) if word.end > start => word.next,
                        _ => count,
                    },
                };
                start = next;
            }
        }
        least
    }

    /// The lines when they follow the element's outline (`GEOMETRY.md` §6):
    /// `rows` are the rows its shape leaves room on, in order, each with its
    /// span in the content box (`craft_flat::declare::band_span`); lines break
    /// greedily on them through the verified kernel
    /// (`craft_flat::declare::shaped_lines`), and lines past them take `width`, the
    /// content box's. A row too narrow for the next word is left empty when
    /// a later row holds it, so words split only where no row would. As
    /// `lines_within`, a device pixel of slack keeps the breaks of a snapped
    /// box.
    pub(crate) fn shaped_lines(&self, rows: &[ShapedRow], width: f32, scale: f32) -> Arc<[Line]> {
        let slack = 0.01 + 1.0 / scale.max(1.0e-3);
        let mut lines = Vec::new();
        let mut taken = 0usize;
        let row_at = |kernel_row: usize| -> ShapedRow {
            rows.get(kernel_row).copied().unwrap_or_else(|| {
                // Past the shape: the content box's width, below its last row.
                let last = rows.last().map_or(0, |r| r.row + 1);
                ShapedRow { row: last + (kernel_row - rows.len()) as u32, offset: 0.0, width }
            })
        };
        for (index, paragraph) in self.paragraphs.iter().enumerate() {
            let source = ShapedParagraph { paragraph, rows: rows.get(taken..).unwrap_or(&[]), width, slack };
            let spans = shaped_lines::break_lines(&source, 0);
            if spans.is_empty() {
                lines.push(Line { paragraph: index as u32, start: 0, end: 0, width: 0.0, shape: Some(row_at(taken)) });
                taken += 1;
                continue;
            }
            let rows_used = spans.last().map_or(1, |span| span.row + 1);
            for span in spans {
                let width = paragraph.visible_width(span.start, span.end);
                lines.push(Line { paragraph: index as u32, start: span.start, end: span.end, width, shape: Some(row_at(taken + span.row)) });
            }
            taken += rows_used;
        }
        if lines.is_empty() {
            lines.push(Line { paragraph: 0, start: 0, end: 0, width: 0.0, shape: Some(row_at(0)) });
        }
        lines.into()
    }

    /// `shaped_lines` with the block centred down the shape
    /// (`Containment::FollowShapeCenter`): of the starting rows whose lines
    /// all stay on the shape's rows, the one with the most even room above
    /// and below them; the first row when no start keeps them all inside.
    /// Starting later never moves a line up, so the search stops at the
    /// first start that runs past the shape.
    pub(crate) fn centred_shaped_lines(&self, rows: &[ShapedRow], width: f32, scale: f32) -> Arc<[Line]> {
        let (Some(first), Some(last)) = (rows.first().map(|r| r.row), rows.last().map(|r| r.row)) else {
            return self.shaped_lines(rows, width, scale);
        };
        let mut best: Option<(u32, Arc<[Line]>)> = None;
        for k in 0..rows.len() {
            let lines = self.shaped_lines(&rows[k..], width, scale);
            let (Some(top), Some(bottom)) = (lines.first().and_then(|l| l.shape), lines.last().and_then(|l| l.shape)) else { break };
            if bottom.row > last { break; }
            let imbalance = (top.row - first).abs_diff(last - bottom.row);
            if best.as_ref().is_none_or(|(least, _)| imbalance < *least) { best = Some((imbalance, lines)); }
        }
        best.map_or_else(|| self.shaped_lines(rows, width, scale), |(_, lines)| lines)
    }

    /// The lines in a box `width` wide after its edges were snapped to
    /// `scale` device pixels. Snapping moves each edge by under half a
    /// device pixel, so the box can be up to one device pixel narrower than
    /// the width layout wrapped at: wrapping at `width` plus that pixel
    /// keeps the lines layout measured, so rounding cannot add a break.
    /// Painting, carets and hit testing all use it, so they agree.
    pub(crate) fn lines_within(&self, width: f32, scale: f32) -> Arc<[Line]> {
        self.lines(Some(width + 1.0 / scale.max(1.0e-3)))
    }

    /// The lines for a box `width` wide, chosen by `wrap`. Balanced and
    /// pretty lines keep the greedy line count, so the box's height is the
    /// same; only where lines break moves.
    pub(crate) fn wrapped_lines(&self, width: f32, scale: f32, wrap: TextWrap) -> Arc<[Line]> {
        let greedy = self.lines_within(width, scale);
        if wrap == TextWrap::Greedy || greedy.len() < 2 {
            return greedy;
        }
        let key = width.to_bits();
        if let Some((k, mode, chosen)) = self.shaped_wrap.get()
            && k == key
            && mode == wrap
        {
            return self.lines_within(chosen, scale);
        }
        let count = greedy.len();
        let last_ok = |lines: &[Line], w: f32| lines.last().is_some_and(|l| l.width >= w / 3.0);
        if wrap == TextWrap::Pretty && last_ok(&greedy, width) {
            self.shaped_wrap.set(Some((key, wrap, width)));
            return greedy;
        }
        // The narrowest wrap with the same line count (lines never break
        // inside a word to balance).
        let (mut lo, mut hi) = (self.min_content_width().min(width), width);
        for _ in 0..20 {
            let mid = (lo + hi) / 2.0;
            if self.lines_within(mid, scale).len() <= count { hi = mid } else { lo = mid }
        }
        let mut chosen = hi;
        if wrap == TextWrap::Pretty {
            // The widest wrap from there whose last line is not short.
            let (mut lo, mut hi) = (chosen, width);
            for _ in 0..20 {
                let mid = (lo + hi) / 2.0;
                let lines = self.lines_within(mid, scale);
                if lines.len() == count && last_ok(&lines, mid) { lo = mid } else { hi = mid }
            }
            chosen = lo;
        }
        self.shaped_wrap.set(Some((key, wrap, chosen)));
        self.lines_within(chosen, scale)
    }

    /// For a middle ellipsis: how many glyphs of `line` to keep from its
    /// start and from its end so that they and an ellipsis of `advance` fit
    /// in `width`, taken alternately so both sides keep about as much.
    /// `None` for text with right-to-left runs (they cut at the end).
    pub(crate) fn middle_cut(&self, line: &Line, width: f32, advance: f32) -> Option<(u32, u32)> {
        let paragraph = self.paragraphs.get(line.paragraph as usize)?;
        if !paragraph.shaped.levels.is_empty() {
            return None;
        }
        let (mut head, mut tail) = (line.start, line.end);
        let (mut a, mut b) = (line.start, line.end);
        let fits = |a: u32, b: u32| paragraph.visible_width(line.start, a) + advance + paragraph.visible_width(b, line.end) <= width + 0.01;
        loop {
            let grew = if a - line.start <= line.end - b { a < b && fits(a + 1, b) && { a += 1; true } } else { b > a && fits(a, b - 1) && { b -= 1; true } };
            if !grew {
                // The other side may still have room.
                if a < b && fits(a + 1, b) { a += 1 } else if b > a && fits(a, b - 1) { b -= 1 } else { break }
            }
            head = a;
            tail = b;
        }
        Some((head, tail))
    }

    fn wrapped(&self, wrap: Option<(f32, f32)>) -> Arc<[Line]> {
        match wrap {
            Some((width, scale)) => self.lines_within(width, scale),
            None => self.lines(None),
        }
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
                    // An empty break before leading spaces is skipped by
                    // break_lines. Those spaces stay with the first word.
                    start = candidate.next.min(count);
                }
            }
            if count > start {
                widest = widest.max(paragraph.visible_width(start, count));
            }
        }
        widest
    }

    /// The size of the text with lines wrapped at `wrap`.
    pub(crate) fn measure(&self, wrap: Option<f32>) -> (f32, f32) {
        if let Some(viewport) = &self.viewport { return (self.width, viewport.source.lines() as f32 * self.format.line_height); }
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
    pub(crate) fn placed_fonts(&self, lines: &[Line], width: f32, cut: Cut) -> Option<Vec<FontKey>> {
        let (ellipsis, cut_last) = (cut.ellipsis, cut.last);
        let primary = self.font?;
        if self.paragraphs.iter().all(|p| p.shaped.fonts.is_empty()) {
            return None;
        }
        let mut out = Vec::new();
        let last = lines.len().saturating_sub(1);
        for (index, line) in lines.iter().enumerate() {
            let Some(paragraph) = self.paragraphs.get(line.paragraph as usize) else { continue };
            let mut end = line.end;
            let mut trailing = false;
            let font = |g: u32| paragraph.shaped.fonts.get(g as usize).copied().unwrap_or(primary);
            if let Some((_, advance)) = ellipsis
                && cut.middle
                && line.width > width + 0.01
                && let Some((head, tail)) = self.middle_cut(line, width, advance)
            {
                out.extend((line.start..head).map(font));
                out.push(primary);
                out.extend((tail..line.end).map(font));
                continue;
            }
            if let Some((_, advance)) = ellipsis
                && (line.width > width + 0.01 || (cut_last && index == last))
            {
                while end > line.start && paragraph.visible_width(line.start, end) + advance > width + 0.01 {
                    end -= 1;
                }
                trailing = true;
            }
            for g in line.start..end {
                out.push(font(g));
            }
            if trailing {
                out.push(primary);
            }
        }
        Some(out)
    }

    /// Each glyph `place` puts, in its order: the line it is on (counting
    /// the lines placed), the byte of the text it starts at (`u32::MAX` for
    /// an ellipsis), its advance, and its font. For rich text, whose runs
    /// take their color, slant and decoration by the bytes they cover.
    pub(crate) fn placed(&self, lines: &[Line], width: f32, cut: Cut) -> Vec<Placed> {
        let (ellipsis, cut_last) = (cut.ellipsis, cut.last);
        let primary = self.font.unwrap_or_default();
        let mut out = Vec::new();
        let last = lines.len().saturating_sub(1);
        let mut row = 0u32;
        for (index, line) in lines.iter().enumerate() {
            let Some(paragraph) = self.paragraphs.get(line.paragraph as usize) else { continue };
            let width = line.shape.map_or(width, |shaped| shaped.width);
            let shaped = &paragraph.shaped;
            let here = row;
            row += 1;
            let at = |g: u32| Placed {
                line: here,
                byte: (paragraph.base + shaped.clusters[g as usize] as usize) as u32,
                advance: paragraph.xs[g as usize + 1] - paragraph.xs[g as usize],
                font: shaped.fonts.get(g as usize).copied().unwrap_or(primary),
            };
            let dots = |advance: f32| Placed { line: here, byte: u32::MAX, advance, font: primary };
            if let Some((_, advance)) = ellipsis
                && cut.middle
                && line.width > width + 0.01
                && let Some((head, tail)) = self.middle_cut(line, width, advance)
            {
                out.extend((line.start..head).map(at));
                out.push(dots(advance));
                out.extend((tail..line.end).map(at));
                continue;
            }
            let mut end = line.end;
            let mut trailing = None;
            if let Some((_, advance)) = ellipsis
                && (line.width > width + 0.01 || (cut_last && index == last))
            {
                while end > line.start && paragraph.visible_width(line.start, end) + advance > width + 0.01 {
                    end -= 1;
                }
                trailing = Some(advance);
            }
            out.extend((line.start..end).map(at));
            if let Some(advance) = trailing {
                out.push(dots(advance));
            }
        }
        out
    }

    /// Where a caret before byte `byte` of the text sits, with lines wrapped
    /// at `wrap`: `(x, top of its line)` from the block's top left.
    /// Where a caret before `byte` sits, with lines as [`lines_within`]
    /// gives them (`wrap`: the box width and pixel scale; `None` for no
    /// wrapping).
    ///
    /// `aligned`: the box's width and its alignment (as `place` takes it),
    /// for lines placed across it; `None`, each line from the left edge.
    /// An empty line's caret is at its start: the right edge of one that
    /// runs right to left.
    ///
    /// [`lines_within`]: TextBlock::lines_within
    pub(crate) fn caret(&self, byte: usize, wrap: Option<(f32, f32)>, aligned: Option<(f32, f32)>) -> (f32, f32) {
        let lines = self.wrapped(wrap);
        let mut answer = (0.0, 0.0);
        let indices = if let Some(viewport) = &self.viewport {
            let row = viewport.source.row_at(byte);
            answer.1 = row as f32 * self.format.line_height;
            let Some(index) = viewport.paragraph(row) else { return answer };
            index..index + 1
        } else { 0..lines.len() };
        for index in indices {
            let line = &lines[index];
            let Some(paragraph) = self.paragraphs.get(line.paragraph as usize) else { continue };
            if byte < paragraph.base {
                break;
            }
            let left = aligned.map_or(0.0, |(width, align)| self.line_left(line, width, align));
            let top = self.viewport.as_ref().map_or(index, |view| view.row(index)) as f32 * self.format.line_height;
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
                    return (left + if paragraph.rtl(g as usize) { x + advance(g) } else { x }, top);
                }
                None if local <= paragraph.len => {
                    // After the line's last logical glyph.
                    let x = match line.end.checked_sub(1).filter(|&g| g >= line.start) {
                        Some(g) if paragraph.rtl(g as usize) => xs[(g - line.start) as usize],
                        Some(g) => xs[(g - line.start) as usize] + advance(g),
                        // An empty line: its start, the right in a
                        // right-to-left paragraph.
                        None if paragraph.rtl => line.width,
                        None => 0.0,
                    };
                    answer = (left + x, top);
                }
                None => {}
            }
        }
        answer
    }

    /// The boxes a selection of bytes `from..to` covers, `(x, y, width,
    /// height)` from the block's top left, with lines and `aligned` as
    /// [`TextBlock::caret`] has them: on each line, the glyphs selected,
    /// side by side where they are drawn, so a right-to-left line's
    /// selection covers its right part and a line of mixed directions may
    /// take several boxes. A selected line break is a narrow box at its
    /// line's end (the left of a right-to-left paragraph's), so a selection
    /// across an empty line shows on it.
    pub(crate) fn selection(&self, from: usize, to: usize, wrap: Option<(f32, f32)>, aligned: Option<(f32, f32)>) -> Vec<(f32, f32, f32, f32)> {
        /// A selected line break's width.
        const BREAK: f32 = 4.0;
        let mut out = Vec::new();
        if from >= to { return out; }
        let lines = self.wrapped(wrap);
        let height = self.format.line_height;
        for (index, line) in lines.iter().enumerate() {
            let Some(paragraph) = self.paragraphs.get(line.paragraph as usize) else { continue };
            if paragraph.base > to || paragraph.base + paragraph.len + 1 < from { continue; }
            let left = aligned.map_or(0.0, |(width, align)| self.line_left(line, width, align));
            let xs = paragraph.visual_xs(line.start, line.end);
            let mut spans: Vec<(f32, f32)> = Vec::new();
            for g in line.start..line.end {
                let byte = paragraph.base + paragraph.shaped.clusters[g as usize] as usize;
                if byte < from || byte >= to { continue; }
                let x = left + xs[(g - line.start) as usize];
                spans.push((x, x + paragraph.xs[g as usize + 1] - paragraph.xs[g as usize]));
            }
            // The break ending the paragraph, on its last line.
            let last = lines.get(index + 1).is_none_or(|next| next.paragraph != line.paragraph);
            let at = paragraph.base + paragraph.len;
            let row = self.viewport.as_ref().map_or(index, |view| view.row(index));
            let has_next = self.viewport.as_ref().map_or((line.paragraph as usize) + 1 < self.paragraphs.len(), |view| row + 1 < view.source.lines());
            if last && has_next && at >= from && at < to {
                let x = if paragraph.rtl { left - BREAK } else { left + line.width };
                spans.push((x, x + BREAK));
            }
            spans.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut merged: Vec<(f32, f32)> = Vec::new();
            for (a, b) in spans {
                match merged.last_mut() {
                    Some(m) if a <= m.1 + 0.5 => m.1 = m.1.max(b),
                    _ => merged.push((a, b)),
                }
            }
            let top = row as f32 * height;
            out.extend(merged.into_iter().map(|(a, b)| (a, top, b - a, height)));
        }
        out
    }

    /// The byte nearest to `(x, y)` in the block (from its top left), with
    /// lines wrapped at `wrap`: where a click there puts the caret.
    /// The byte nearest `(x, y)`, with lines as [`TextBlock::caret`] has them.
    /// `aligned` as [`TextBlock::caret`] takes it.
    pub(crate) fn byte_at(&self, x: f32, y: f32, wrap: Option<(f32, f32)>, aligned: Option<(f32, f32)>) -> usize {
        let lines = self.wrapped(wrap);
        let row = crate::math::floor(y / self.format.line_height.max(1.0)).max(0.0) as usize;
        let index = if let Some(viewport) = &self.viewport {
            let row = row.min(viewport.source.lines() - 1);
            let Some(index) = viewport.paragraph(row) else { return viewport.source.line_start(row) };
            index
        } else { row.min(lines.len() - 1) };
        let line = lines[index];
        let Some(paragraph) = self.paragraphs.get(line.paragraph as usize) else { return 0 };
        let x = x - aligned.map_or(0.0, |(width, align)| self.line_left(&line, width, align));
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
    /// by `align` (0 left, 0.5 center, 1 right). With an ellipsis, a line
    /// too wide is cut to fit and ends with it, and so does the last line
    /// when `cut_last` (text was cut after it: a clamp).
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
        cut: Cut,
        out: &mut GlyphPlanes,
        mut spans: Option<&mut Vec<(f32, f32, f32)>>,
    ) {
        let (ellipsis, cut_last) = (cut.ellipsis, cut.last);
        let size = self.format.size;
        let baseline = self.baseline();
        let last = lines.len().saturating_sub(1);
        for (index, line) in lines.iter().enumerate() {
            let Some(paragraph) = self.paragraphs.get(line.paragraph as usize) else { continue };
            // A line that follows the shape: on its row, in its span. `row`
            // places it; `index` is still its place among the lines, so the
            // cut lands on the last line shown, not on the row of that number.
            let (x, width, row) = match line.shape {
                Some(shaped) => (x + shaped.offset, shaped.width, shaped.row as usize),
                None => (x, width, self.viewport.as_ref().map_or(index, |view| view.row(index))),
            };
            // A middle cut: the line's start, the ellipsis, the line's end.
            if let Some((glyph, advance)) = ellipsis
                && cut.middle
                && line.width > width + 0.01
                && let Some((head, tail)) = self.middle_cut(line, width, advance)
            {
                let shaped = &paragraph.shaped;
                let front = paragraph.visible_width(line.start, head);
                let back = paragraph.visible_width(tail, line.end);
                let line_width = front + advance + back;
                let left = x + (width - line_width) * self.paragraph_align(line.paragraph, align);
                let base = y + row as f32 * self.format.line_height + baseline;
                let origin = paragraph.xs[line.start as usize];
                let tail_origin = if tail < line.end { paragraph.xs[tail as usize] } else { 0.0 };
                let put = |out: &mut GlyphPlanes, g: u32, at: f32| {
                    let gi = g as usize;
                    let (gdx, gdy) = if shaped.dx.is_empty() { (0.0, 0.0) } else { (shaped.dx[gi], shaped.dy[gi]) };
                    out.push(PlacedGlyph { id: shaped.ids[gi], x: left + at + gdx * size, y: base - gdy * size });
                };
                // In the order `placed_fonts` lists them: start, ellipsis, end.
                for g in line.start..head { put(out, g, paragraph.xs[g as usize] - origin); }
                out.push(PlacedGlyph { id: glyph, x: left + front, y: base });
                for g in tail..line.end { put(out, g, front + advance + paragraph.xs[g as usize] - tail_origin); }
                if let Some(spans) = spans.as_deref_mut() { spans.push((left, base, line_width)); }
                continue;
            }
            let mut end = line.end;
            let mut line_width = line.width;
            let mut trailing = None;
            if let Some((glyph, advance)) = ellipsis
                && (line.width > width + 0.01 || (cut_last && index == last))
            {
                while end > line.start && paragraph.visible_width(line.start, end) + advance > width + 0.01 {
                    end -= 1;
                }
                let start_x = paragraph.visible_width(line.start, end);
                trailing = Some((glyph, start_x));
                line_width = start_x + advance;
            }
            let left = x + (width - line_width) * self.paragraph_align(line.paragraph, align);
            let top = y + row as f32 * self.format.line_height;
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

    #[cfg(feature = "font-inter")]
    #[test]
    fn text_viewport_shapes_only_requested_rows_and_preserves_document_geometry() {
        let text = "let a = 42;\n\nשלום\nlet b = a + 1;\n\nlast";
        let starts: Arc<[usize]> = core::iter::once(0).chain(text.match_indices('\n').map(|(at, _)| at + 1)).collect();
        let mut system = TextSystem::new();
        let format = TextFormat { auto: true, ..TextFormat::default() };
        let full = system.layout(text, format);
        let source = crate::rx::editor_viewport::RowSource::Text(crate::rx::editor_storage::Document::open(
            text.into(), crate::rx::editor_storage::Storage::Pieces,
        ));
        let viewport = TextViewport { source, rows: alloc::vec![1..3, 4..6] };
        let window = system.layout_viewport(format, &[], &viewport, None);
        assert_eq!(window.paragraphs.len(), 4);
        assert_eq!(window.measure(None).1, full.measure(None).1);
        for row in [1, 2, 4, 5] {
            assert_eq!(window.caret(starts[row], None, None), full.caret(starts[row], None, None));
            let y = row as f32 * format.line_height;
            assert_eq!(window.byte_at(9.0, y, None, None), full.byte_at(9.0, y, None, None));
        }
        assert_eq!(window.caret(starts[3], None, None).1, 3.0 * format.line_height);
    }

    #[test]
    fn span_lookup_keeps_first_match_through_overlaps_gaps_and_reordered_glyphs() {
        let span = |start, end, weight| TextSpan { start, end, style: SpanStyle { weight: Some(weight), ..SpanStyle::default() } };
        for spans in [
            [span(2, 5, 500), span(7, 11, 600), span(11, 13, 700)],
            [span(2, 10, 500), span(4, 7, 600), span(8, 13, 700)],
        ] {
            let mut lookup = SpanLookup::new(&spans);
            for byte in (0..16).chain([u32::MAX]).chain((0..16).rev()) {
                let expected = spans.iter().find(|span| span.start <= byte && byte < span.end)
                    .map_or_else(SpanStyle::default, |span| span.style);
                assert_eq!(lookup.at(byte), expected, "byte {byte} in {spans:?}");
            }
        }
    }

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
        block.place(&lines, 0.0, 0.0, 1000.0, 0.0, Cut::default(), &mut planes, None);
        let paragraph = &block.paragraphs[0];
        let x_of = |byte: u32| {
            let g = paragraph.shaped.clusters.iter().position(|&c| c == byte).unwrap();
            planes.x[g]
        };
        let (a, alef, bet, gimel, c) = (x_of(0), x_of(3), x_of(5), x_of(7), x_of(10));
        assert!(a < gimel && gimel < bet && bet < alef && alef < c, "a {a} gimel {gimel} bet {bet} alef {alef} c {c}");
        // The caret before alef sits at its right edge; a press there finds it.
        let (caret, _) = block.caret(3, None, None);
        assert!(caret > alef, "{caret} vs {alef}");
        assert_eq!(block.byte_at(caret, 1.0, None, None) == 3 || block.byte_at(caret, 1.0, None, None) == 9, true);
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
        let fonts = block.placed_fonts(&lines, 1000.0, Cut::default()).unwrap();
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
            assert_eq!(block.caret(2, Some((snapped, scale)), None).1, 0.0, "the caret stays on the first line");
        }
    }

    /// Text that follows a shape (`GEOMETRY.md` §6): each line fits its
    /// row's span in a circle (or is one glyph), the rows are in order, and
    /// every placed glyph's advance lies inside the circle.
    #[test]
    fn lines_follow_a_circle() {
        let mut system = TextSystem::new();
        let text = "Text that follows a shape takes each line's width from the band of the shape it sits in, so a round badge reads as a round block of words.";
        let block = system.layout(text, format());
        let (d, pad) = (240.0f32, 8.0f32);
        let lh = block.format.line_height;
        let rows = super::shaped_rows([d / 2.0; 4], 2.0, [d, d], [pad, pad, d - 2.0 * pad, d - 2.0 * pad], lh);
        assert!(rows.len() >= 3 && rows[0].width < rows[rows.len() / 2].width, "{rows:?}");
        let lines = block.shaped_lines(&rows, d - 2.0 * pad, 1.0);
        let mut last_row = None;
        for (i, line) in lines.iter().enumerate() {
            let shape = line.shape.expect("shaped");
            assert!(last_row.is_none_or(|r| shape.row > r), "rows in order");
            last_row = Some(shape.row);
            if let Some(row) = rows.get(i) {
                assert_eq!(shape, *row, "line {i} on the shape's row {i}");
                assert!(line.width <= row.width + 1.01 || line.end - line.start == 1, "line {i}: {} in {}", line.width, row.width);
            }
        }
        // Placed glyphs sit inside the circle (on rows the shape gives).
        let mut planes = GlyphPlanes::default();
        let on_shape = &lines[..lines.len().min(rows.len())];
        block.place(on_shape, pad, pad, d - 2.0 * pad, 0.0, Cut::default(), &mut planes, None);
        let r = d / 2.0;
        for g in 0..planes.len() {
            let glyph = planes.get(g);
            // The pen position on the baseline, and the band's top.
            let row = ((glyph.y - pad) / lh).floor();
            for y in [pad + row * lh, pad + (row + 1.0) * lh] {
                let (dx, dy) = (glyph.x - r, y.min(d) - r);
                assert!(dx * dx + dy * dy <= r * r * 1.0001 + 1.0, "glyph {g} at ({}, {}) outside the circle", glyph.x, y);
            }
        }
    }

    /// Without a shape, lines follow the box: `shaped_lines` on full-width
    /// rows breaks as `lines_within` does.
    #[test]
    fn shaped_lines_on_full_rows_match_greedy_lines() {
        let mut system = TextSystem::new();
        let block = system.layout("hello world again and again, wrapping greedily", format());
        let width = 120.0;
        let rows: Vec<_> = (0..20).map(|row| super::ShapedRow { row, offset: 0.0, width }).collect();
        let shaped = block.shaped_lines(&rows, width, 1.0);
        let greedy = block.lines_within(width, 1.0);
        assert_eq!(shaped.len(), greedy.len());
        for (a, b) in shaped.iter().zip(greedy.iter()) {
            assert_eq!((a.start, a.end), (b.start, b.end));
        }
    }

    /// A row too narrow for the next word is left empty when a later row
    /// holds it (`GEOMETRY.md` §6): the top of a round sticker does not split
    /// its first word, and every line ends at a break or the text's end. A
    /// word no row holds still splits, on its first row.
    #[test]
    fn shaped_lines_skip_rows_too_narrow_for_a_word() {
        let mut system = TextSystem::new();
        let words = "Summer sale everything half price";
        let block = system.layout(words, format());
        let word = system.layout("Summer", format()).width;
        let full = 200.0;
        // A round top: a sliver, then wider rows.
        let widths = [word * 0.6, word * 1.4, full * 0.8, full];
        let rows: Vec<_> = widths.iter().enumerate().map(|(row, &width)| super::ShapedRow { row: row as u32, offset: 0.0, width }).collect();
        let lines = block.shaped_lines(&rows, full, 1.0);
        let first = &lines[0];
        assert_eq!(first.shape.map(|s| s.row), Some(1), "the sliver row is skipped: {lines:?}");
        assert_eq!(&words[first.start as usize..first.end as usize].trim(), &"Summer");
        let ends: Vec<u32> = lines.iter().map(|l| l.end).collect();
        for end in ends {
            let at = end as usize;
            assert!(at == words.len() || words.as_bytes()[at] == b' ' || words.as_bytes()[at - 1] == b' ', "a line ends inside a word at {at}: {lines:?}");
        }
        // Rows only go down.
        assert!(lines.windows(2).all(|w| w[0].shape.unwrap().row < w[1].shape.unwrap().row));
        // A word wider than every row splits on its first row.
        let long = system.layout("Supercalifragilistic", format());
        let narrow: Vec<_> = (0..3).map(|row| super::ShapedRow { row, offset: 0.0, width: 30.0 }).collect();
        let split = long.shaped_lines(&narrow, 30.0, 1.0);
        assert_eq!(split[0].shape.map(|s| s.row), Some(0), "{split:?}");
    }

    /// A cut lands on the last line shown even when the shape's rows skip
    /// (`place`): its ellipsis sits on that line's row, after its glyphs.
    #[test]
    fn a_shaped_cut_ends_the_last_line_on_its_row() {
        let mut system = TextSystem::new();
        let block = system.layout("Summer sale everything half price this weekend", format());
        // Rows 1, 2 and 4: row 0 and row 3 leave no room.
        let rows: Vec<_> = [1u32, 2, 4].iter().map(|&row| super::ShapedRow { row, offset: 0.0, width: 160.0 }).collect();
        let lines = block.shaped_lines(&rows, 160.0, 1.0);
        assert!(lines.len() >= 3, "{lines:?}");
        let shown = &lines[..3];
        let mark = 9999;
        let cut = Cut { ellipsis: Some((mark, 8.0)), last: true, middle: false };
        let mut planes = super::GlyphPlanes::default();
        block.place(shown, 0.0, 0.0, 160.0, 0.0, cut, &mut planes, None);
        let at = planes.ids.iter().position(|&id| id == mark).expect("an ellipsis");
        let last_row = shown[2].shape.unwrap().row as f32;
        assert_eq!(planes.y[at], last_row * block.format.line_height + block.baseline(), "on the last line's row");
        assert_eq!(planes.ids.iter().filter(|&&id| id == mark).count(), 1, "one ellipsis");
    }

    #[test]
    fn minimum_width_keeps_leading_spaces_with_the_first_word() {
        let mut system = TextSystem::new();
        for text in [" README.md", "  folder name", "   ", "left   right", "a\n leading"] {
            let block = system.layout(text, format());
            assert_eq!(block.min_content_width(), block.measure(Some(0.0)).0, "{text:?}");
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
    fn a_word_wider_than_the_line_overflows_it_whole() {
        let mut system = TextSystem::new();
        let block = system.layout("abcdefghijklmnop", format());
        let lines = block.lines(Some(30.0));
        assert_eq!(lines.len(), 1);
        assert!(lines[0].width > 30.0);
        // Its own line: the words around it wrap away from it.
        let block = system.layout("ab abcdefghijklmnop cd", format());
        let lines = block.lines(Some(30.0));
        assert_eq!(lines.len(), 3);
        assert!(lines[0].width <= 30.01 && lines[2].width <= 30.01 && lines[1].width > 30.0);
    }

    #[test]
    fn outlines_are_in_ems() {
        let mut system = TextSystem::new();
        let font = system.select(&TextFormat::default()).unwrap();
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
