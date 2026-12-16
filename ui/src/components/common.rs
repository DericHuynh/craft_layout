//! Sizes the components share ([`Size`]).

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::open_enum;


/// A component size.
#[open_enum]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Size {
    /// Extra small: 20 pixels high.
    XSmall,
    /// Small: 24 pixels high.
    Small,
    /// Medium: 32 pixels high.
    #[default]
    Medium,
    /// Large: 40 pixels high.
    Large,
}

impl Size {
    /// The control height in pixels.
    pub fn height(self) -> f32 {
        match self {
            Size::XSmall => 20.0,
            Size::Small => 24.0,
            Size::Medium => 32.0,
            Size::Large => 40.0,
        }
    }

    /// The horizontal padding in pixels.
    pub fn padding_x(self) -> f32 {
        match self {
            Size::XSmall => 6.0,
            Size::Small => 10.0,
            Size::Medium => 14.0,
            Size::Large => 20.0,
        }
    }

    /// Text size and leading in pixels.
    pub fn text(self) -> (f32, f32) {
        match self {
            Size::XSmall => (12.0, 16.0),
            Size::Small | Size::Medium => (14.0, 20.0),
            Size::Large => (16.0, 24.0),
        }
    }

    /// A checkbox's box, a radio's circle and a slider's thumb, in pixels
    /// (a switch's thumb too; its track is two wide).
    pub fn indicator(self) -> f32 {
        match self {
            Size::XSmall => 12.0,
            Size::Small => 14.0,
            Size::Medium => 16.0,
            Size::Large => 20.0,
        }
    }

    /// The icon size in pixels.
    pub fn icon(self) -> f32 {
        match self {
            Size::XSmall => 12.0,
            Size::Small => 14.0,
            Size::Medium => 16.0,
            Size::Large => 18.0,
        }
    }
}
