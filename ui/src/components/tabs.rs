//! A tab bar's variants ([`TabVariant`]).

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::open_enum;













/// How a tab bar looks.
#[open_enum]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TabVariant {
    /// A line under the selected tab.
    #[default]
    Underline,
    /// Rounded pills; the selected one filled.
    Pill,
    /// A track holding the tabs; the selected one raised.
    Segmented,
    /// Outlined tabs.
    Outline,
}
