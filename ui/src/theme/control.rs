//! The control size scale: what a control measures at each
//! [`Size`](crate::components::Size), held by the theme so that a theme
//! rescales every control at once (`Theme::with_controls`). A control reads
//! its metrics through `Size` (`Size::height`, `Size::text`, ...), which
//! asks the theme that applies where it is built.
//!
//! ```
//! use craft_ui::components::Size;
//! use craft_ui::theme::Theme;
//! let roomy = Theme::light().with_control(Size::Medium, |m| m.height = 36.0);
//! assert_eq!(roomy.control(Size::Medium).height, 36.0);
//! assert_eq!(roomy.control(Size::Small).height, 24.0, "the other sizes keep theirs");
//! ```

use crate::components::Size;

/// Every dimension a control of one size needs, in pixels. Each grows with
/// the size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ControlMetrics {
    /// The control's outer height: one for every control of the size, so a
    /// row of them lines up.
    pub height: f32,
    /// Horizontal padding inside the control.
    pub padding_x: f32,
    /// Space between an icon and a label inside the control.
    pub gap: f32,
    /// Corner radius.
    pub radius: f32,
    /// Font size of the control's text.
    pub text_size: f32,
    /// The line box its text sits in; with a 1px border on each side it
    /// fits inside `height`.
    pub line_height: f32,
    /// A checkbox's box, a radio's circle and a slider's or switch's thumb.
    pub indicator: f32,
    /// The size of an icon in the control.
    pub icon: f32,
}

/// A theme's [`ControlMetrics`], one per size.
#[derive(Clone, Debug, PartialEq)]
pub struct ControlScale {
    /// [`Size::XSmall`].
    pub x_small: ControlMetrics,
    /// [`Size::Small`].
    pub small: ControlMetrics,
    /// [`Size::Medium`], the default.
    pub medium: ControlMetrics,
    /// [`Size::Large`].
    pub large: ControlMetrics,
}

impl ControlScale {
    /// The metrics of `size`.
    pub fn metrics(&self, size: Size) -> ControlMetrics {
        match size {
            Size::XSmall => self.x_small,
            Size::Small => self.small,
            Size::Medium => self.medium,
            Size::Large => self.large,
        }
    }

    /// The metrics of `size`, to change.
    pub fn metrics_mut(&mut self, size: Size) -> &mut ControlMetrics {
        match size {
            Size::XSmall => &mut self.x_small,
            Size::Small => &mut self.small,
            Size::Medium => &mut self.medium,
            Size::Large => &mut self.large,
        }
    }

    /// Every corner radius set to `radius` (a theme with square corners).
    pub(crate) fn with_radius(mut self, radius: f32) -> Self {
        for metrics in [&mut self.x_small, &mut self.small, &mut self.medium, &mut self.large] {
            metrics.radius = radius;
        }
        self
    }
}

impl Default for ControlScale {
    /// The kit's scale, in pixels:
    ///
    /// | size   | height | pad x | gap | radius | text | line | indicator | icon |
    /// |--------|--------|-------|-----|--------|------|------|-----------|------|
    /// | XSmall | 20     | 6     | 3   | 4      | 12   | 16   | 12        | 12   |
    /// | Small  | 24     | 10    | 4   | 5      | 13   | 18   | 14        | 14   |
    /// | Medium | 32     | 14    | 6   | 6      | 14   | 20   | 16        | 16   |
    /// | Large  | 40     | 20    | 8   | 8      | 16   | 24   | 20        | 18   |
    fn default() -> Self {
        let metrics = |height, padding_x, gap, radius, text_size, line_height, indicator, icon| ControlMetrics { height, padding_x, gap, radius, text_size, line_height, indicator, icon };
        ControlScale {
            x_small: metrics(20.0, 6.0, 3.0, 4.0, 12.0, 16.0, 12.0, 12.0),
            small: metrics(24.0, 10.0, 4.0, 5.0, 13.0, 18.0, 14.0, 14.0),
            medium: metrics(32.0, 14.0, 6.0, 6.0, 14.0, 20.0, 16.0, 16.0),
            large: metrics(40.0, 20.0, 8.0, 8.0, 16.0, 24.0, 20.0, 18.0),
        }
    }
}

impl super::Theme {
    /// What a control of `size` measures in this theme.
    pub fn control(&self, size: Size) -> ControlMetrics {
        self.controls.metrics(size)
    }

    /// This theme with `controls` as its control scale: every control
    /// rescaled at once.
    pub fn with_controls(mut self, controls: ControlScale) -> Self {
        self.controls = controls;
        self
    }

    /// This theme with `size`'s metrics changed by `f`.
    pub fn with_control(mut self, size: Size, f: impl FnOnce(&mut ControlMetrics)) -> Self {
        f(self.controls.metrics_mut(size));
        self
    }
}
