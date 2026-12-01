//! Badges, after GPUI-Kit's `badge`: a count or dot on a child.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::common::styled_component;
use super::icon::{Icon, IconName};
use crate::style::{Color, StyleRefinement, Styled};
use crate::theme::colors;
use crate::view::{IntoProp, IntoView, ParentElement, Prop, View, constant, dynamic, text};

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
        let mark = crate::view::scoped(move |cx| {
            let look = move |mark| cx.look::<crate::looks::Badge>(&crate::looks::BadgeOptions { mark, color });
            dynamic(move || {
                let count = count.get();
                if dot {
                    return Some(column().look(&look(crate::looks::BadgeMark::Dot)).into_view());
                }
                if let Some(icon) = icon {
                    return Some(column().look(&look(crate::looks::BadgeMark::Icon)).child(Icon::new(icon).size_3()).into_view());
                }
                (count > 0).then(|| {
                    let label = if count > max { format!("{max}+") } else { count.to_string() };
                    column().look(&look(crate::looks::BadgeMark::Count)).child(text(label).text_center()).into_view()
                })
            })
            .into_view()
        });
        // As big as what it marks; the mark sits over its top-right corner,
        // further out the bigger it is.
        let mut root = column().w_fit().h_fit();
        if let Some(child) = self.child {
            root = root.child(child);
        }
        let offset = if dot { -2.0 } else if icon.is_some() { -6.0 } else { -8.0 };
        root.overlay(mark, |at| at.top(crate::style::px(offset)).right(crate::style::px(offset))).refine_style(&self.style).into_view()
    }
}
