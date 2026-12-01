//! Separators, after GPUI-Kit's `separator`.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::common::styled_component;
use crate::style::{StyleRefinement, Styled};
use crate::view::{Text, IntoView, ParentElement, View, text};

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
            let line = if vertical { column().w_px().h_fill().border_l_1() } else { column().h_px().border_t_1() };
            let line = line.look(&crate::recipe::ambient_look::<crate::looks::Separator>(&crate::looks::SeparatorPart::Line));
            if dashed { line.border_dashed() } else { line }
        };
        match self.label {
            Some(label) if !self.vertical => row().items_center()
                .look(&crate::recipe::ambient_look::<crate::looks::Separator>(&crate::looks::SeparatorPart::Labeled))
                .item(line(false, self.dashed), |it| it.flex_1())
                .child(text(label).whitespace_no_wrap())
                .item(line(false, self.dashed), |it| it.flex_1())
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
