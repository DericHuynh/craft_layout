//! Labels, after GPUI-Kit's `label`.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::common::styled_component;
use crate::style::{StyleRefinement, Styled};
use crate::theme::colors;
use crate::view::{IntoProp, IntoText, IntoView, ParentElement, Prop, View, constant, text};

/// A line of text with optional secondary text, as GPUI-Kit's `Label`.
pub struct Label<'a> {
    text: crate::view::TextSource<'a>,
    secondary: Option<crate::view::TextSource<'a>>,
    masked: Prop<'a, bool>,
    style: StyleRefinement,
}

styled_component!(Label<'_>);

impl<'a> Label<'a> {
    pub fn new(text: impl IntoText<'a>) -> Self {
        Self { text: text.into_text(), secondary: None, masked: constant(false), style: StyleRefinement::default() }
    }

    /// Muted text after the label.
    pub fn secondary(mut self, secondary: impl IntoText<'a>) -> Self {
        self.secondary = Some(secondary.into_text());
        self
    }

    /// Show bullets instead of the text, as for a secret.
    pub fn masked(mut self, masked: impl IntoProp<'a, bool>) -> Self {
        self.masked = masked.into_prop();
        self
    }
}

impl<'a> IntoView<'a> for Label<'a> {
    fn into_view(self) -> View<'a> {
        let content = self.text;
        let masked = self.masked;
        // Never masked: the text goes to the element as it is, uncopied.
        let shown = if masked.is_static() && !masked.get() {
            text(content)
        } else {
            text(move || content.with_text(|text| if masked.get() { "•".repeat(text.chars().count()) } else { text.to_string() }))
        };
        let mut row = row().items_center().gap_1().child(shown);
        if let Some(secondary) = self.secondary {
            row = row.child(text(secondary).text_color(colors().muted_foreground));
        }
        row.refine_style(&self.style).into_view()
    }
}
