//! Text measurement matching Taffy's fixture measurer
//! (`taffy/tests/common/src/lib.rs`, `AhemTextMeasureData`): every glyph is a
//! 10 px square, and line breaks are only allowed at zero-width spaces.

use craft_layout::Lu;

const ZWS: char = '\u{200B}';
const GLYPH: Lu = Lu::px(10);

#[derive(Debug, Clone)]
pub struct AhemText {
    /// Byte length of each unbreakable run.
    runs: Vec<usize>,
}

impl AhemText {
    pub fn new(text: &str) -> Self {
        Self { runs: text.split(ZWS).map(str::len).collect() }
    }

    fn min_line(&self) -> usize {
        self.runs.iter().copied().max().unwrap_or(0)
    }

    fn max_line(&self) -> usize {
        self.runs.iter().sum()
    }

    /// Width without wrapping, as the max-content contribution.
    pub fn max_content_width(&self) -> Lu {
        Lu::px(self.max_line() as i32) * GLYPH
    }

    /// Width of the longest unbreakable run, as the min-content contribution.
    pub fn min_content_width(&self) -> Lu {
        Lu::px(self.min_line() as i32) * GLYPH
    }

    /// The used inline size and block size when wrapping at `available` width.
    pub fn wrap(&self, available: Lu) -> (Lu, Lu) {
        let inline = available.min(self.max_content_width()).max(self.min_content_width());
        let per_line = (inline.units().max(0) / GLYPH.units()) as usize;
        let mut lines = 1;
        let mut current = 0;
        for &run in &self.runs {
            if current + run > per_line {
                if current > 0 {
                    lines += 1;
                }
                current = run;
            } else {
                current += run;
            }
        }
        (inline, Lu::px(lines as i32) * GLYPH)
    }
}
