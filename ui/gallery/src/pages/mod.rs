//! One module per page.

pub mod controls;
pub mod dashboard;
pub mod data;
pub mod lists;
pub mod overlays;
pub mod tasks;

pub use tasks::Task;

/// How much room rows take: set in the sidebar, read from context by the
/// pages that lay out rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Density {
    Comfortable,
    Compact,
}
