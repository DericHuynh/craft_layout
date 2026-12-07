//! Text measurement matching Taffy's fixture measurer
//! (`taffy/tests/common/src/lib.rs`, `AhemTextMeasureData`): every glyph is a
//! 10 px square, and line breaks are only allowed at zero-width spaces.

use craft_layout::Lu;

const ZWS: char = '\u{200B}';
const GLYPH: Lu = Lu::px(10);

#[derive(Debug, Clone)]
pub struct AhemText {
    /// Each unbreakable run: its glyph count, and whether a space glyph
    /// separates it from the run before when the two share a line.
    pub(crate) runs: Vec<(usize, bool)>,
    /// A glyph's side (the font size).
    pub(crate) glyph: Lu,
    /// A line's height.
    pub(crate) line: Lu,
}

impl AhemText {
    /// Taffy's convention: 10 px glyphs and lines, breaks only at zero-width
    /// spaces, spaces as glyphs.
    pub fn new(text: &str) -> Self {
        Self { runs: text.split(ZWS).map(|run| (run.chars().count(), false)).collect(), glyph: GLYPH, line: GLYPH }
    }

    /// Text as web-platform-tests lay it out in Ahem: `glyph` px glyphs,
    /// `line` px lines, white space collapsed, breaks at spaces (a space
    /// glyph between two words on a line, none at a line's end) and at
    /// zero-width spaces, or nowhere when `nowrap`.
    pub fn styled(text: &str, glyph: Lu, line: Lu, nowrap: bool) -> Self {
        let words: Vec<&str> = text.split_whitespace().collect();
        let runs = if nowrap {
            let glyphs = words.iter().map(|w| w.chars().filter(|&c| c != ZWS).count()).sum::<usize>() + words.len().saturating_sub(1);
            vec![(glyphs, false)]
        } else {
            words.iter().flat_map(|word| word.split(ZWS).enumerate().map(|(i, run)| (run.chars().count(), i == 0))).enumerate()
                .map(|(i, (count, spaced))| (count, spaced && i > 0)).collect()
        };
        Self { runs, glyph, line }
    }

    fn width(&self, glyphs: usize) -> Lu {
        Lu::px(glyphs as i32) * self.glyph
    }

    /// Width without wrapping, as the max-content contribution.
    pub fn max_content_width(&self) -> Lu {
        self.width(self.runs.iter().map(|&(count, spaced)| count + usize::from(spaced)).sum())
    }

    /// Width of the longest unbreakable run, as the min-content contribution.
    pub fn min_content_width(&self) -> Lu {
        self.width(self.runs.iter().map(|&(count, _)| count).max().unwrap_or(0))
    }

    /// The used inline size and block size when wrapping at `available` width.
    pub fn wrap(&self, available: Lu) -> (Lu, Lu) {
        let inline = available.min(self.max_content_width()).max(self.min_content_width());
        let per_line = (inline.units().max(0) / self.glyph.units().max(1)) as usize;
        let mut lines = 1;
        let mut current = 0;
        for &(run, spaced) in &self.runs {
            let joined = current + usize::from(spaced && current > 0) + run;
            if joined > per_line && current > 0 {
                lines += 1;
                current = run;
            } else {
                current = joined;
            }
        }
        (inline, Lu::px(lines as i32) * self.line)
    }
}
