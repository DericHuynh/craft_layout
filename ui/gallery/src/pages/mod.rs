//! One module per page.

pub mod controls;
pub mod dashboard;
pub mod data;
pub mod design;
pub mod files;
pub mod grid;
pub mod lists;
pub mod notebook;
pub mod overlays;
pub mod patterns;
pub mod pickers;
pub mod reactive;
pub mod rich;
pub mod secure;
pub mod series;
pub mod tasks;
pub mod tiles;
pub mod workspace;

pub use tasks::Task;

/// How much room rows take: an app preference, chosen in the sidebar
/// (`choose_pref`); rows style themselves with `when_pref(Density::Compact, …)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Density {
    Comfortable,
    Compact,
}

impl craft_ui::name::Names<craft_ui::name::kind::Pref> for Density {}
