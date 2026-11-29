//! A titled group of content, after GPUI-Kit's `GroupBox`.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::common::styled_component;
use crate::a11y::Role;
use crate::style::{StyleRefinement, Styled, StyledExt};
use crate::theme::colors;
use crate::view::{FluentBuilder, InteractiveElement, IntoText, IntoView, ParentElement, TextSource, View, text, v_flex};
use alloc::vec::Vec;

/// How a group box sets off its content.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GroupBoxVariant {
    /// No frame.
    #[default]
    Normal,
    /// A filled panel.
    Fill,
    /// A bordered panel.
    Outline,
}

impl GroupBoxVariant {
    /// The variant named `name`, ignoring case; `Normal` for any other.
    pub fn from_str(name: &str) -> Self {
        if name.eq_ignore_ascii_case("fill") {
            GroupBoxVariant::Fill
        } else if name.eq_ignore_ascii_case("outline") {
            GroupBoxVariant::Outline
        } else {
            GroupBoxVariant::Normal
        }
    }
}

/// A title over grouped content.
pub struct GroupBox<'a> {
    title: Option<TextSource<'a>>,
    variant: GroupBoxVariant,
    children: Vec<View<'a>>,
    style: StyleRefinement,
}

styled_component!(GroupBox<'_>);

impl<'a> GroupBox<'a> {
    pub fn new() -> Self {
        Self { title: None, variant: GroupBoxVariant::Normal, children: Vec::new(), style: StyleRefinement::default() }
    }

    pub fn title(mut self, title: impl IntoText<'a>) -> Self {
        self.title = Some(title.into_text());
        self
    }

    pub fn with_variant(mut self, variant: GroupBoxVariant) -> Self {
        self.variant = variant;
        self
    }

    pub fn fill(self) -> Self {
        self.with_variant(GroupBoxVariant::Fill)
    }

    pub fn outline(self) -> Self {
        self.with_variant(GroupBoxVariant::Outline)
    }
}

impl Default for GroupBox<'_> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a> ParentElement<'a> for GroupBox<'a> {
    fn children_mut(&mut self) -> &mut Vec<View<'a>> {
        &mut self.children
    }
}

impl<'a> IntoView<'a> for GroupBox<'a> {
    fn into_view(self) -> View<'a> {
        let body = v_flex().gap_3().children(self.children);
        let body = match self.variant {
            GroupBoxVariant::Normal => body,
            GroupBoxVariant::Fill => body.p_4().rounded_lg().bg(colors().group_box),
            GroupBoxVariant::Outline => body.p_4().rounded_lg().border_1().border_color(colors().border),
        };
        v_flex()
            .role(Role::Group)
            .gap_2()
            .when_some(self.title, |group, title| group.child(text(title).text_sm().font_medium().text_color(colors().muted_foreground)))
            .child(body)
            .refine_style(&self.style)
            .into_view()
    }
}

#[cfg(test)]
mod tests {
    // gpui-component: group_box.rs
    #[test]
    fn test_group_variant_from_str() {
        use super::GroupBoxVariant;
        assert_eq!(GroupBoxVariant::from_str("normal"), GroupBoxVariant::Normal);
        assert_eq!(GroupBoxVariant::from_str("fill"), GroupBoxVariant::Fill);
        assert_eq!(GroupBoxVariant::from_str("outline"), GroupBoxVariant::Outline);
        assert_eq!(GroupBoxVariant::from_str("other"), GroupBoxVariant::Normal);
        assert_eq!(GroupBoxVariant::from_str("FILL"), GroupBoxVariant::Fill);
        assert_eq!(GroupBoxVariant::from_str("OutLine"), GroupBoxVariant::Outline);
    }
}
