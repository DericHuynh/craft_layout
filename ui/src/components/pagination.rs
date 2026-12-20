//! Which pages a pagination shows ([`PaginationState`]): previous and
//! next, the first and last pages, a window around the current page, and
//! ellipses for the pages between.

#[allow(unused_imports)]
use crate::alloc_prelude::*;









use alloc::vec::Vec;
use core::ops::Range;

/// What a pagination shows in a slot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PaginationItem {
    /// A page number, from 1.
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

    /// Whether moving between pages is turned off.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// The current page, from 1.
    pub fn current_page(&self) -> usize {
        self.current_page
    }

    /// How many pages there are, at least 1.
    pub fn total_pages(&self) -> usize {
        self.total_pages
    }

    /// Whether moving between pages is turned off.
    pub fn is_disabled(&self) -> bool {
        self.disabled
    }

    /// The page before the current one, if moving there is allowed.
    pub fn previous_page(&self) -> Option<usize> {
        (!self.disabled && self.current_page > 1).then(|| self.current_page - 1)
    }

    /// The page after the current one, if moving there is allowed.
    pub fn next_page(&self) -> Option<usize> {
        (!self.disabled && self.current_page < self.total_pages).then(|| self.current_page + 1)
    }

    /// `page`, if moving there is allowed: enabled, in range, and not the
    /// current page.
    pub fn request_page(&self, page: usize) -> Option<usize> {
        (!self.disabled && page != self.current_page && (1..=self.total_pages).contains(&page)).then_some(page)
    }

    /// What each slot shows, in order: page numbers and ellipses.
    pub fn items(&self) -> Vec<PaginationItem> {
        calculate_items(self.current_page, self.total_pages, self.visible_pages)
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
