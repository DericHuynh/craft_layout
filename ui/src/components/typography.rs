//! What a run of text is and the tone it takes ([`TextKind`],
//! [`TextTone`]), as [`Typography`](crate::rx::components::Typography)
//! sets them.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::open_enum;

/// What a run of text is: a heading of a level, body text, or one of the
/// kinds around them.
#[open_enum]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TextKind {
    /// The page's title.
    H1,
    /// A section's title.
    H2,
    /// A subsection's title.
    H3,
    /// The smallest heading.
    H4,
    /// Body text.
    #[default]
    Paragraph,
    /// The larger text that opens a page, under its title.
    Lead,
    /// A fine-print line: a caption, a hint.
    Small,
    /// Words quoted from elsewhere, set off by a rule.
    Blockquote,
    /// Code in a line of text: monospaced, on a muted chip.
    Code,
}

impl TextKind {
    /// A heading's level, 1 to 4; none for the other kinds.
    pub fn heading_level(self) -> Option<u8> {
        match self {
            TextKind::H1 => Some(1),
            TextKind::H2 => Some(2),
            TextKind::H3 => Some(3),
            TextKind::H4 => Some(4),
            _ => None,
        }
    }
}

/// The color of a run of text, by what it says.
#[open_enum]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TextTone {
    /// The foreground color around it.
    #[default]
    Default,
    /// Less important than the text around it.
    Muted,
    /// About something that went wrong or can't be undone.
    Danger,
    /// In the primary color, to stand out.
    Accent,
}
