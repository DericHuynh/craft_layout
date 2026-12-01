//! Labeled values in columns, after GPUI-Kit's `DescriptionList`.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::common::styled_component;
use crate::style::{StyleRefinement, Styled, relative};
use crate::theme::colors;
use crate::view::{FluentBuilder, IntoText, IntoView, ParentElement, TextSource, View, text};
use alloc::vec::Vec;

/// A label and its value, taking `span` columns (one by default); or a
/// separator, which takes a row.
pub struct DescriptionItem<'a> {
    label: Option<TextSource<'a>>,
    value: Option<View<'a>>,
    /// `None` for a separator.
    span: Option<usize>,
}

impl<'a> DescriptionItem<'a> {
    pub fn new(label: impl IntoText<'a>) -> Self {
        Self { label: Some(label.into_text()), value: None, span: Some(1) }
    }

    /// A line across the list.
    pub fn separator() -> Self {
        Self { label: None, value: None, span: None }
    }

    pub fn value(mut self, value: impl IntoView<'a>) -> Self {
        self.value = Some(value.into_view());
        self
    }

    pub fn span(mut self, span: usize) -> Self {
        if self.span.is_some() {
            self.span = Some(span.max(1));
        }
        self
    }
}

crate::open_enum! {
/// How a description list places a label beside or above its value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DescriptionLayout in description_layout_views {
    #[default]
    Horizontal,
    Vertical,
}
}

/// Items in rows of `columns` columns.
pub struct DescriptionList<'a> {
    items: Vec<DescriptionItem<'a>>,
    columns: usize,
    layout: DescriptionLayout,
    bordered: bool,
    label_width: f32,
    style: StyleRefinement,
}

styled_component!(DescriptionList<'_>);

impl<'a> DescriptionList<'a> {
    pub fn new() -> Self {
        Self { items: Vec::new(), columns: 3, layout: DescriptionLayout::Horizontal, bordered: true, label_width: 96.0, style: StyleRefinement::default() }
    }

    pub fn columns(mut self, columns: usize) -> Self {
        self.columns = columns.max(1);
        self
    }

    pub fn vertical(mut self) -> Self {
        self.layout = DescriptionLayout::Vertical;
        self
    }

    pub fn bordered(mut self, bordered: bool) -> Self {
        self.bordered = bordered;
        self
    }

    pub fn label_width(mut self, width: f32) -> Self {
        self.label_width = width;
        self
    }

    pub fn child(mut self, item: DescriptionItem<'a>) -> Self {
        self.items.push(item);
        self
    }

    /// A label and its value.
    pub fn item(self, label: impl IntoText<'a>, value: impl IntoView<'a>, span: usize) -> Self {
        self.child(DescriptionItem::new(label).value(value).span(span))
    }

    /// Items grouped into rows: a row takes items until the next would
    /// pass `columns`.
    pub(crate) fn group_item_rows(items: Vec<DescriptionItem<'a>>, columns: usize) -> Vec<Vec<DescriptionItem<'a>>> {
        let mut rows: Vec<Vec<DescriptionItem<'a>>> = Vec::new();
        let mut current_span = 0;
        for item in items {
            let span = item.span.unwrap_or(columns);
            if rows.is_empty() {
                rows.push(Vec::new());
            }
            if current_span + span > columns {
                rows.push(Vec::new());
                current_span = 0;
            }
            rows.last_mut().expect("a row").push(item);
            current_span += span;
        }
        while rows.last().is_some_and(Vec::is_empty) {
            rows.pop();
        }
        rows
    }
}

impl Default for DescriptionList<'_> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a> IntoView<'a> for DescriptionList<'a> {
    fn into_view(self) -> View<'a> {
        let DescriptionList { items, columns, layout, bordered, label_width, style } = self;
        let rows = Self::group_item_rows(items, columns);
        let row_count = rows.len();
        let rows = rows.into_iter().enumerate().map(move |(row_index, row)| {
            let cells = row.into_iter().map(move |item| {
                let Some(label) = item.label else {
                    return (true, column().w_full().h_px().bg(colors().border));
                };
                let span = item.span.unwrap_or(columns).min(columns);
                let label = column().text_color(colors().muted_foreground).child(text(label));
                let value = column().min_w_0().when_some(item.value, |value, view| value.child(view));
                let cell = match layout {
                    DescriptionLayout::Horizontal => crate::view::row().items_start().gap_3().item(label.w(crate::style::px(label_width)), |it| it.flex_shrink_0()).item(value, |it| it.flex_1()),
                    DescriptionLayout::Vertical => column().gap_1().child(label).item(value, |it| it.flex_1()),
                };
                (false, column().w(relative(span as f32 / columns as f32)).px_3().py_2().child(cell))
            });
            let row = crate::view::row().items_start().when(bordered && row_index + 1 < row_count, |row| row.border_b_1().border_color(colors().border));
            // A divider keeps a little room above and below.
            cells.fold(row, |row, (divider, cell)| row.item(cell, |it| it.when(divider, |it| it.my_1())))
        });
        column()
            .text_sm()
            .when(bordered, |list| list.rounded_lg().border_1().border_color(colors().border))
            .children(rows)
            .refine_style(&style)
            .into_view()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // gpui-component: description_list.rs
    #[test]
    fn test_group_item_rows() {
        let items = alloc::vec![
            DescriptionItem::new("test1"),
            DescriptionItem::new("test2").span(2),
            DescriptionItem::new("test3"),
            DescriptionItem::new("test4"),
            DescriptionItem::new("test5"),
            DescriptionItem::new("test6").span(3),
            DescriptionItem::new("test7"),
        ];
        let rows = DescriptionList::group_item_rows(items, 3);
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0].len(), 2);
        assert_eq!(rows[1].len(), 3);
        assert_eq!(rows[2].len(), 1);
        assert_eq!(rows[3].len(), 1);
    }
}
