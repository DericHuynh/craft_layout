//! Badges, after GPUI-Kit's `badge`: a count or dot on a child.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::common::styled_component;
use super::icon::{Icon, IconName};
use crate::style::{Color, StyleRefinement, Styled, StyledExt};
use crate::theme::colors;
use crate::view::{IntoProp, IntoView, ParentElement, Prop, View, constant, div, dynamic, text};

/// A count, dot or icon on the top-right corner of a child.
pub struct Badge<'a> {
    count: Prop<'a, usize>,
    max: usize,
    dot: bool,
    icon: Option<IconName>,
    color: Option<Color>,
    child: Option<View<'a>>,
    style: StyleRefinement,
}

styled_component!(Badge<'_>);

impl<'a> Badge<'a> {
    pub fn new() -> Self {
        Self { count: constant(0), max: 99, dot: false, icon: None, color: None, child: None, style: StyleRefinement::default() }
    }

    /// The count; zero hides the badge.
    pub fn count(mut self, count: impl IntoProp<'a, usize>) -> Self {
        self.count = count.into_prop();
        self
    }

    /// Counts above `max` show as `max+`.
    pub fn max(mut self, max: usize) -> Self {
        self.max = max;
        self
    }

    /// A dot instead of a count.
    pub fn dot(mut self) -> Self {
        self.dot = true;
        self
    }

    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn color(mut self, color: impl Into<Color>) -> Self {
        self.color = Some(color.into());
        self
    }

    pub fn child(mut self, child: impl IntoView<'a>) -> Self {
        self.child = Some(child.into_view());
        self
    }
}

impl Default for Badge<'_> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a> IntoView<'a> for Badge<'a> {
    fn into_view(self) -> View<'a> {
        let color = self.color.unwrap_or(colors().danger);
        let count = self.count;
        let (max, dot, icon) = (self.max, self.dot, self.icon);
        let mark = dynamic(move || {
            let count = count.get();
            if dot {
                return Some(div().absolute().top_neg_0p5().right_neg_0p5().size_2().rounded_full().bg(color).into_view());
            }
            if let Some(icon) = icon {
                return Some(
                    div()
                        .absolute()
                        .top_neg_1p5()
                        .right_neg_1p5()
                        .size_4()
                        .rounded_full()
                        .bg(color)
                        .text_color(colors().danger_foreground)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(Icon::new(icon).size_3())
                        .into_view(),
                );
            }
            (count > 0).then(|| {
                let label = if count > max { format!("{max}+") } else { count.to_string() };
                div()
                    .absolute()
                    .top_neg_2()
                    .right_neg_2()
                    .h_4()
                    .min_w_4()
                    .px_1()
                    .rounded_full()
                    .bg(color)
                    .text_color(colors().danger_foreground)
                    .text_xs()
                    .line_height(crate::style::px(16.0))
                    .font_medium()
                    .child(text(label).text_center())
                    .into_view()
            })
        });
        let mut root = div().relative().self_start();
        if let Some(child) = self.child {
            root = root.child(child);
        }
        root.child(mark).refine_style(&self.style).into_view()
    }
}
