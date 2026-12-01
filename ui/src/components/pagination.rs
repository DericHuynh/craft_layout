//! Page navigation, after GPUI-Kit's `Pagination` and gpui-base's
//! `PaginationState`: previous and next buttons, the first and last pages,
//! a window around the current page, and ellipses for the pages between.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::common::identified_component;
use super::button::Button;
use crate::name::{IdSpec, Part};
use crate::model::{Bound, IntoModel, Model};
use super::common::{Disableable, styled_component};
use super::icon::IconName;
use crate::a11y::Role;
use crate::style::{StyleRefinement, Styled};
use crate::view::{FluentBuilder, InteractiveElement, IntoProp, IntoView, ParentElement, Prop, Text, View, constant, dynamic, scoped};
use alloc::vec::Vec;
use core::ops::Range;

/// What a pagination shows in a slot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PaginationItem {
    Page(usize),
    /// The pages it stands for.
    Ellipsis(Range<usize>),
}

/// How many hidden pages an ellipsis lists at most.
pub const MAX_ELLIPSIS_MENU_PAGES: usize = 100;

/// The pages an ellipsis offers: all of `hidden`, or, when there are too
/// many, those nearest the current page.
pub fn ellipsis_menu_pages(hidden: Range<usize>, current_page: usize) -> Range<usize> {
    if hidden.len() <= MAX_ELLIPSIS_MENU_PAGES {
        hidden
    } else if hidden.start > current_page {
        hidden.start..hidden.start + MAX_ELLIPSIS_MENU_PAGES
    } else {
        hidden.end - MAX_ELLIPSIS_MENU_PAGES..hidden.end
    }
}

/// The pages and the rules for moving between them, apart from any view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PaginationState {
    current_page: usize,
    total_pages: usize,
    visible_pages: usize,
    disabled: bool,
}

impl PaginationState {
    /// Page `current_page` of `total_pages`, both clamped: there is at
    /// least one page.
    pub fn new(current_page: usize, total_pages: usize) -> Self {
        let total_pages = total_pages.max(1);
        Self { current_page: current_page.clamp(1, total_pages), total_pages, visible_pages: 5, disabled: false }
    }

    /// How many slots the page numbers take, at least 5.
    pub fn visible_pages(mut self, visible_pages: usize) -> Self {
        self.visible_pages = visible_pages.max(5);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn current_page(&self) -> usize {
        self.current_page
    }

    pub fn total_pages(&self) -> usize {
        self.total_pages
    }

    pub fn is_disabled(&self) -> bool {
        self.disabled
    }

    pub fn previous_page(&self) -> Option<usize> {
        (!self.disabled && self.current_page > 1).then(|| self.current_page - 1)
    }

    pub fn next_page(&self) -> Option<usize> {
        (!self.disabled && self.current_page < self.total_pages).then(|| self.current_page + 1)
    }

    /// `page`, if moving there is allowed: enabled, in range, and not the
    /// current page.
    pub fn request_page(&self, page: usize) -> Option<usize> {
        (!self.disabled && page != self.current_page && (1..=self.total_pages).contains(&page)).then_some(page)
    }

    pub fn items(&self) -> Vec<PaginationItem> {
        calculate_items(self.current_page, self.total_pages, self.visible_pages)
    }
}

fn calculate_items(current: usize, total: usize, max_visible: usize) -> Vec<PaginationItem> {
    if total <= 1 {
        return Vec::new();
    }
    let max_visible = max_visible.max(5);
    if total <= max_visible {
        return (1..=total).map(PaginationItem::Page).collect();
    }
    let mut pages = alloc::vec![PaginationItem::Page(1)];
    let side_pages = (max_visible - 3) / 2;
    let start = if current <= side_pages + 1 {
        2
    } else if current > total - side_pages - 1 {
        total - side_pages - 1
    } else {
        current - side_pages
    };
    if start > 2 {
        pages.push(PaginationItem::Ellipsis(2..start));
    }
    let end = if current >= total - side_pages {
        total - 1
    } else if current <= side_pages + 1 {
        side_pages + 2
    } else {
        current + side_pages
    };
    pages.extend((start..=end).map(PaginationItem::Page));
    if end < total - 1 {
        pages.push(PaginationItem::Ellipsis(end + 1..total));
    }
    pages.push(PaginationItem::Page(total));
    pages
}

/// A pagination control over a page number (from 1) held in a model.
pub struct Pagination<'a> {
    id: Option<IdSpec>,
    page: Model<'a, usize>,
    total_pages: Prop<'a, usize>,
    visible_pages: usize,
    compact: bool,
    disabled: Prop<'a, bool>,
    /// `None`: "Pagination" in the active strings.
    accessibility_label: Option<Text<'a>>,
    style: StyleRefinement,
}

styled_component!(Pagination<'_>);
identified_component!(Pagination<'_> => id);

impl<'a> Pagination<'a> {
    pub fn new() -> Self {
        Self {
            id: None,
            page: Model::local(1),
            total_pages: constant(1),
            visible_pages: 5,
            compact: false,
            disabled: constant(false),
            accessibility_label: None,
            style: StyleRefinement::default(),
        }
    }

    /// The current page (from 1): a signal it changes, a store field,
    /// `controlled(…)`, or read-only. Without one, it keeps its own.
    pub fn page(mut self, page: impl IntoModel<'a, usize>) -> Self {
        self.page = page.into_model();
        self
    }

    pub fn total_pages(mut self, pages: impl IntoProp<'a, usize>) -> Self {
        self.total_pages = pages.into_prop();
        self
    }

    pub fn visible_pages(mut self, pages: usize) -> Self {
        self.visible_pages = pages;
        self
    }

    /// Only the previous and next buttons.
    pub fn compact(mut self) -> Self {
        self.compact = true;
        self
    }

    /// The landmark's name, "Pagination" by default.
    pub fn accessibility_label(mut self, label: impl Into<Text<'a>>) -> Self {
        self.accessibility_label = Some(label.into());
        self
    }
}

impl<'a> Disableable<'a> for Pagination<'a> {
    fn disabled(mut self, disabled: impl IntoProp<'a, bool>) -> Self {
        self.disabled = disabled.into_prop();
        self
    }
}

struct Props<'c> {
    page: Bound<'c, usize>,
    /// Set by a request from one of the buttons: whether its focus showed a
    /// ring, so focus can follow to the new current page.
    refocus: core::cell::Cell<Option<bool>>,
    total_pages: Prop<'c, usize>,
    visible_pages: usize,
    disabled: Prop<'c, bool>,
}

impl Props<'_> {
    fn state(&self) -> PaginationState {
        PaginationState::new(self.page.get(), self.total_pages.get()).visible_pages(self.visible_pages).disabled(self.disabled.get())
    }

    fn request(&self, page: usize) {
        let state = crate::reactive::untrack(|| self.state());
        if let Some(page) = state.request_page(page) {
            self.refocus.set(crate::events::focus_visibility());
            self.page.set(page);
        }
    }
}

impl<'a> IntoView<'a> for Pagination<'a> {
    fn into_view(self) -> View<'a> {
        let Pagination { id, page, total_pages, visible_pages, compact, disabled, accessibility_label, style } = self;
        scoped(move |cx| {
            let props = cx.alloc(Props { page: page.mount(cx), refocus: core::cell::Cell::new(None), total_pages, visible_pages, disabled });
            // The page buttons are rebuilt when the page changes: when the
            // button that had focus went with them (a page, an ellipsis),
            // focus moves to the new current page's button.
            let current_ref = cx.node_ref();
            cx.effect(move || current_ref.get(), move |current, _| {
                let Some(visible) = props.refocus.take() else { return };
                if let Some(current) = current
                    && crate::events::focus_visibility().is_none()
                {
                    crate::events::focus_with(Some(current.0), visible);
                }
            });
            let nav = move |previous: bool| {
                let target = move || if previous { props.state().previous_page() } else { props.state().next_page() };
                let (part, label, icon) = if previous { (Part::Previous, crate::strings::KitMessage::Previous, IconName::ChevronLeft) } else { (Part::Next, crate::strings::KitMessage::Next, IconName::ChevronRight) };
                let button = Button::new().part(part).ghost().compact().icon(icon).disabled(move || target().is_none()).on_click(move |_| {
                    if let Some(page) = crate::reactive::untrack(target) {
                        props.request(page);
                    }
                });
                if compact { button.tooltip(crate::view::msg(label)) } else { button.label(crate::view::msg(label)) }
            };
            row().items_center()
                .id_spec(id)
                .role(Role::Navigation)
                .aria_label(accessibility_label.map_or_else(|| crate::view::msg(crate::strings::KitMessage::Pagination), crate::view::TextSource::fixed))
                .items_center()
                .gap_1()
                .child(nav(true))
                .when(!compact, |row| {
                    row.child(dynamic(move || {
                        let state = props.state();
                        let current = state.current_page();
                        crate::view::row().items_center().gap_1().children(state.items().into_iter().map(move |item| match item {
                            PaginationItem::Page(page) => {
                                let button = Button::new().part(Part::Page(page as u32)).compact().label(page.to_string()).disabled(state.is_disabled()).on_click(move |_| props.request(page));
                                (if page == current { button.outline().node_ref(current_ref) } else { button.ghost() }).into_view()
                            }
                            PaginationItem::Ellipsis(hidden) => {
                                // Jumps to the hidden page nearest the current one.
                                let jump = if hidden.start > current { hidden.start } else { hidden.end - 1 };
                                Button::new().part(Part::Ellipsis(hidden.start as u32, hidden.end as u32)).ghost().compact().icon(IconName::Ellipsis).tooltip(crate::view::msg(crate::strings::KitMessage::Page(jump))).disabled(state.is_disabled()).on_click(move |_| props.request(jump)).into_view()
                            }
                        }))
                    }))
                })
                .child(nav(false))
                .refine_style(&style)
                .into_view()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // gpui-component: pagination.rs
    #[test]
    fn test_ellipsis_menu_pages() {
        // Short gaps list every hidden page.
        assert_eq!(ellipsis_menu_pages(2..8, 1), 2..8);
        assert_eq!(ellipsis_menu_pages(2..8, 9), 2..8);
        // Long gaps keep the pages next to the current page.
        assert_eq!(ellipsis_menu_pages(4..10_000, 1), 4..104);
        assert_eq!(ellipsis_menu_pages(2..9_997, 10_000), 9_897..9_997);
        assert_eq!(ellipsis_menu_pages(5_003..10_000, 5_000), 5_003..5_103);
        assert_eq!(ellipsis_menu_pages(2..4_998, 5_000), 4_898..4_998);
    }

    // gpui-base: pagination.rs
    #[test]
    fn clamps_controlled_values_and_navigation_boundaries() {
        let first = PaginationState::new(0, 0);
        assert_eq!(first.current_page(), 1);
        assert_eq!(first.total_pages(), 1);
        assert_eq!(first.previous_page(), None);
        assert_eq!(first.next_page(), None);
        let last = PaginationState::new(20, 10);
        assert_eq!(last.current_page(), 10);
        assert_eq!(last.previous_page(), Some(9));
        assert_eq!(last.next_page(), None);
        assert_eq!(last.disabled(true).previous_page(), None);
    }

    #[test]
    fn creates_pages_and_navigable_ellipsis_ranges() {
        use PaginationItem::*;
        assert_eq!(PaginationState::new(5, 10).visible_pages(7).items(), alloc::vec![Page(1), Ellipsis(2..3), Page(3), Page(4), Page(5), Page(6), Page(7), Ellipsis(8..10), Page(10)]);
    }

    #[test]
    fn validates_every_page_change_request() {
        let state = PaginationState::new(3, 5);
        assert_eq!(state.request_page(3), None);
        assert_eq!(state.request_page(0), None);
        assert_eq!(state.request_page(6), None);
        assert_eq!(state.request_page(4), Some(4));
        assert_eq!(state.disabled(true).request_page(2), None);
    }
}
