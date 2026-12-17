//! Sizes the components share ([`Size`]).

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::open_enum;


/// A component size. What each measures is the theme's
/// ([`ControlScale`](crate::theme::ControlScale)); by default:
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
    /// What a control of this size measures in the theme that applies here
    /// ([`Theme::control`](crate::theme::Theme::control)): read when the
    /// control is built, so a theme with another
    /// [`ControlScale`](crate::theme::ControlScale) rescales every control.
    pub fn metrics(self) -> crate::theme::ControlMetrics {
        crate::theme::theme().control(self)
    }

    /// The control height in pixels.
    pub fn height(self) -> f32 {
        self.metrics().height
    }

    /// The horizontal padding in pixels.
    pub fn padding_x(self) -> f32 {
        self.metrics().padding_x
    }

    /// The space between an icon and a label in a control, in pixels.
    pub fn gap(self) -> f32 {
        self.metrics().gap
    }

    /// The corner radius in pixels.
    pub fn radius(self) -> f32 {
        self.metrics().radius
    }

    /// Text size and leading in pixels.
    pub fn text(self) -> (f32, f32) {
        let metrics = self.metrics();
        (metrics.text_size, metrics.line_height)
    }

    /// A checkbox's box, a radio's circle and a slider's thumb, in pixels
    /// (a switch's thumb too; its track is two wide).
    pub fn indicator(self) -> f32 {
        self.metrics().indicator
    }

    /// The icon size in pixels.
    pub fn icon(self) -> f32 {
        self.metrics().icon
    }
}
