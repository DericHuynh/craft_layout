//! Loading indicators, after GPUI-Kit's `spinner`, `skeleton` and `shimmer`.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::common::styled_component;
use crate::app::animation_time;
use crate::style::{Color, Fill, Length, StyleRefinement, Styled, px};
use crate::theme::{colors, theme};
use crate::view::{InteractiveElement, IntoView, View, canvas, div};

/// A rotating arc, as GPUI-Kit's `Spinner`. It turns with the animation
/// clock.
pub struct Spinner {
    color: Option<Color>,
    size: Length,
    style: StyleRefinement,
}

styled_component!(Spinner);

impl Spinner {
    pub fn new() -> Self {
        Self { color: None, size: px(16.0), style: StyleRefinement::default() }
    }

    pub fn color(mut self, color: impl Into<Color>) -> Self {
        self.color = Some(color.into());
        self
    }

    /// The spinner's width and height.
    pub fn size(mut self, size: Length) -> Self {
        self.size = size;
        self
    }
}

impl Default for Spinner {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a> IntoView<'a> for Spinner {
    fn into_view(self) -> View<'a> {
        let color = self.color;
        canvas(move |canvas, bounds| {
            let theme = theme();
            let color = color.unwrap_or(colors().muted_foreground).resolve(&theme);
            let r = (bounds.width.min(bounds.height) / 2.0 - 1.5).max(1.0);
            let (cx, cy) = (bounds.width / 2.0, bounds.height / 2.0);
            let start = (animation_time() / 1000.0 * core::f64::consts::TAU) as f32;
            let end = start + 1.5 * core::f32::consts::PI;
            canvas.circle(cx, cy, r).stroke(color.with_alpha(0.2), 2.0);
            canvas
                .move_to(cx + r * crate::math::cos(start), cy + r * crate::math::sin(start))
                .arc_to(r, r, true, true, cx + r * crate::math::cos(end), cy + r * crate::math::sin(end))
                .stroke(color, 2.0);
        })
        .w(self.size)
        .h(self.size)
        .flex_shrink_0()
        .refine_style(&self.style)
        .into_view()
    }
}

/// A placeholder block that pulses, as GPUI-Kit's `Skeleton`.
pub struct Skeleton {
    style: StyleRefinement,
}

styled_component!(Skeleton);

impl Skeleton {
    pub fn new() -> Self {
        Self { style: StyleRefinement::default() }
    }
}

impl Default for Skeleton {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a> IntoView<'a> for Skeleton {
    fn into_view(self) -> View<'a> {
        div()
            .h_4()
            .rounded_md()
            .bg(colors().skeleton)
            .reactive(|s| {
                let phase = crate::math::cos64(animation_time() / 2000.0 * core::f64::consts::TAU) as f32;
                s.opacity(0.75 + 0.25 * phase)
            })
            .refine_style(&self.style)
            .into_view()
    }
}

/// A block with a light band sweeping across it, as GPUI-Kit's `Shimmer`.
pub struct Shimmer {
    style: StyleRefinement,
}

styled_component!(Shimmer);

impl Shimmer {
    pub fn new() -> Self {
        Self { style: StyleRefinement::default() }
    }
}

impl Default for Shimmer {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a> IntoView<'a> for Shimmer {
    fn into_view(self) -> View<'a> {
        div()
            .h_4()
            .rounded_md()
            .reactive(|s| {
                let phase = (crate::math::fract64(animation_time() / 1500.0) as f32 * 1.4 - 0.2).clamp(0.05, 0.95);
                let base = colors().skeleton;
                let light = colors().background;
                s.bg(Fill::Linear(90.0, vec![(0.0, base), (phase, light), (1.0, base)]))
            })
            .refine_style(&self.style)
            .into_view()
    }
}
