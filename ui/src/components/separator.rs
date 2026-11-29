//! Separators, after GPUI-Kit's `separator`.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::common::styled_component;
use crate::style::{StyleRefinement, Styled};
use crate::theme::colors;
use crate::view::{Text, IntoView, ParentElement, View, div, h_flex, text};

/// A horizontal or vertical line with an optional label.
pub struct Separator<'a> {
    vertical: bool,
    label: Option<Text<'a>>,
    dashed: bool,
    style: StyleRefinement,
}

styled_component!(Separator<'_>);

impl<'a> Separator<'a> {
    pub fn horizontal() -> Self {
        Self { vertical: false, label: None, dashed: false, style: StyleRefinement::default() }
    }

    pub fn vertical() -> Self {
        Self { vertical: true, label: None, dashed: false, style: StyleRefinement::default() }
    }

    pub fn label(mut self, label: impl Into<Text<'a>>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn dashed(mut self) -> Self {
        self.dashed = true;
        self
    }
}

impl<'a> IntoView<'a> for Separator<'a> {
    fn into_view(self) -> View<'a> {
        let line = |vertical: bool, dashed: bool| {
            let line = if vertical { div().w_px().self_stretch().border_l_1() } else { div().h_px().flex_1().border_t_1() };
            let line = line.border_color(colors().border);
            if dashed { line.border_dashed() } else { line }
        };
        match self.label {
            Some(label) if !self.vertical => h_flex()
                .w_full()
                .gap_2()
                .text_xs()
                .text_color(colors().muted_foreground)
                .child(line(false, self.dashed))
                .child(text(label).whitespace_nowrap())
                .child(line(false, self.dashed))
                .refine_style(&self.style)
                .into_view(),
            _ => {
                let mut line = line(self.vertical, self.dashed);
                if !self.vertical {
                    line = line.w_full();
                }
                line.refine_style(&self.style).into_view()
            }
        }
    }
}
