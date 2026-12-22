//! Typed behavior shared by controls that navigate collections.
//!
//! A sidebar requires a destination, a list can be empty, and a multi-select
//! picker has several values. The control determines the shape of its binding.
//! The key always identifies one entry.

use super::{
    Changes, Choice, Combobox, Ctx, GridList, IntoBinding, Listbox, Select, SelectionControl,
    Table, Tree,
};
use alloc::string::String;

/// A collection with an identity independent of its rendered labels.
pub trait Collection {
    /// The stable identity of an entry.
    type Key: PartialEq + Clone + 'static;
}

/// A control's selected value. Lists also provide [SelectionControl] for
/// multiple selections, disabled keys and changes in selection behavior.
pub trait Selectable<'b>: Collection + Sized {
    /// A required destination, optional key or collection of keys.
    type Selection: PartialEq + Clone + 'static;

    /// Replace the control's backing selection.
    fn selection(self, value: impl IntoBinding<'b, Self::Selection>) -> Self;
}

/// A control with a query. Sidebars and tables consume an external query,
/// listboxes, grid lists and comboboxes also provide their own input.
pub trait Searchable<'b>: Collection + Sized {
    /// Connect the query to a value, a model field, or a computed binding.
    fn search(self, query: impl IntoBinding<'b, String>) -> Self;
}

/// A focusable collection with keyboard navigation and a scroll viewport.
/// Adding search to a helper just requires an extra [Searchable] bound.
pub trait Navigable<'b>:
    Selectable<'b> + crate::rx::Focusable<'b> + crate::rx::Scrollable<'b>
{
}
impl<'b, C> Navigable<'b> for C where
    C: Selectable<'b> + crate::rx::Focusable<'b> + crate::rx::Scrollable<'b>
{
}

// Use the same selection policy as the collection core's single-select
// model, including subscriptions to user edits.
macro_rules! collection {
    ($ty:ident $(, $v:ident)?) => {
        impl<K: Ord + Clone + 'static $(, $v: 'static)?> Collection for $ty<'_, K $(, $v)?> {
            type Key = K;
        }

        impl<'b, K: Ord + Clone + 'static $(, $v: 'static)?> Selectable<'b> for $ty<'b, K $(, $v)?> {
            type Selection = Option<K>;
            fn selection(self, value: impl IntoBinding<'b, Option<K>>) -> Self {
                SelectionControl::selection(self, value)
            }
        }
    };
}

collection!(Listbox);
collection!(GridList);
collection!(Tree);
collection!(Table, V);

macro_rules! choices {
    ($ty:ident) => {
        impl<K: Clone + PartialEq + 'static, V: Choice<Item = K>> Collection for $ty<'_, K, V> {
            type Key = K;
        }

        impl<'b, K: Clone + PartialEq + 'static, V: Choice<Item = K>> Selectable<'b>
            for $ty<'b, K, V>
        {
            type Selection = V;
            fn selection(self, value: impl IntoBinding<'b, V>) -> Self {
                Changes::with_value(self, value)
            }
        }
    };
}

choices!(Select);
choices!(Combobox);

impl<'b, K: PartialEq + Clone + 'static, V: Choice<Item = K>> Searchable<'b>
    for Combobox<'b, K, V>
{
    fn search(self, query: impl IntoBinding<'b, String>) -> Self {
        self.text(query)
    }
}

impl<'b, K: Ord + Clone + 'static> Searchable<'b> for Listbox<'b, K> {
    fn search(self, query: impl IntoBinding<'b, String>) -> Self {
        self.search(query)
    }
}

impl<'b, K: Ord + Clone + 'static> Searchable<'b> for GridList<'b, K> {
    fn search(self, query: impl IntoBinding<'b, String>) -> Self {
        self.search(query)
    }
}

impl<'b, K: Ord + Clone + 'static, V: 'static> Searchable<'b> for Table<'b, K, V> {
    fn search(self, query: impl IntoBinding<'b, String>) -> Self {
        self.search(query)
    }
}

/// Normalize once per query. In a derived query, the region participates
/// in equality so an active filter re-runs when label translations change.
#[derive(Default, PartialEq)]
pub(super) struct Search {
    folded: String,
    region: Option<crate::intl::Language>,
}

impl Search {
    pub(super) fn new(cx: &Ctx<'_>, raw: &str) -> Self {
        let raw = raw.trim();
        if raw.is_empty() {
            return Self::default();
        }
        Self {
            folded: crate::intl::fold(raw),
            region: Some(crate::env::get(cx, crate::env::Region)),
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.folded.is_empty()
    }

    pub(super) fn matches(&self, text: &str) -> bool {
        if self.is_empty() {
            return true;
        }
        // Most UI labels are short. Compare them directly without building a
        // lowercase copy. Longer queries use the substring search in str.
        if text.is_ascii() && self.folded.len() <= 64 {
            return text
                .as_bytes()
                .windows(self.folded.len())
                .any(|part| part.eq_ignore_ascii_case(self.folded.as_bytes()));
        }
        crate::intl::fold(text).contains(&self.folded)
    }

    pub(super) fn matches_label(&self, label: &crate::rx::Text) -> bool {
        self.matches(label.refreshed().as_ref().unwrap_or(label))
    }
}
