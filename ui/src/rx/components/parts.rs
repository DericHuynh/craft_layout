//! Shared slots for controls and typed overrides of their internal parts.
//! Slots inherit the control's direction. The children keep their own
//! bindings, semantics and appearance.

use super::{Header, IntoView, StatusBar, TabBar, TextInput, View};
use crate::style::StyleRefinement;

/// A slot before the primary content, at the leading edge in either direction.
pub trait HasLeading<'b>: Sized {
    /// Place a view before the primary content.
    fn leading(self, content: impl IntoView<'b>) -> Self;
}

/// A slot after the primary content, at the trailing edge in either direction.
pub trait HasTrailing<'b>: Sized {
    /// Place a view after the primary content.
    fn trailing(self, content: impl IntoView<'b>) -> Self;
}

/// A control that accepts both slots. User components only need to
/// implement the two underlying traits to participate in generic helpers.
pub trait Decorated<'b>: HasLeading<'b> + HasTrailing<'b> {}
impl<'b, T: HasLeading<'b> + HasTrailing<'b>> Decorated<'b> for T {}

impl From<crate::components::IconName> for View<'_> {
    fn from(icon: crate::components::IconName) -> Self {
        crate::rx::icon(icon).into()
    }
}

// Existing builders remain the source of truth for the slot's behavior.
// Status bars append pinned views; single slots replace the previous view.
macro_rules! slots {
    ($ty:ty, $before:ident, $after:ident $(, $v:ident: $bound:path)?) => {
        impl<'b $(, $v: $bound + PartialEq + 'static)?> HasLeading<'b> for $ty {
            fn leading(self, content: impl IntoView<'b>) -> Self { self.$before(content) }
        }

        impl<'b $(, $v: $bound + PartialEq + 'static)?> HasTrailing<'b> for $ty {
            fn trailing(self, content: impl IntoView<'b>) -> Self { self.$after(content) }
        }
    };
}

slots!(Header<'b>, start, end);
slots!(TextInput<'b>, prefix, suffix);
slots!(TabBar<'b, V>, prefix, suffix, V: Clone);
slots!(StatusBar<'b>, left, right);

/// A component whose internals can be styled without substituting custom
/// controls for the accessible elements it owns.
pub trait HasParts: Sized {
    /// Its supported parts, e.g. [`super::SidebarPart`].
    type Part: Copy + PartialEq;
    /// The overrides this builder stores, allocated only on demand.
    fn parts_mut(&mut self) -> &mut PartStyles<Self::Part>;

    /// Apply a refinement to a named part. Subsequent calls compose in order.
    fn part(
        mut self,
        part: Self::Part,
        edit: impl FnOnce(StyleRefinement) -> StyleRefinement,
    ) -> Self {
        self.parts_mut().edit(part, edit);
        self
    }
}

/// Sparse storage for a component's optional style overrides.
pub struct PartStyles<P>(alloc::vec::Vec<(P, StyleRefinement)>);

impl<P> Default for PartStyles<P> {
    fn default() -> Self {
        Self(alloc::vec::Vec::new())
    }
}

impl<P: PartialEq> PartStyles<P> {
    /// The accumulated override, if any.
    pub fn get(&self, part: P) -> Option<&StyleRefinement> {
        self.0
            .iter()
            .find(|(p, _)| *p == part)
            .map(|(_, style)| style)
    }

    fn edit(&mut self, part: P, edit: impl FnOnce(StyleRefinement) -> StyleRefinement) {
        if let Some((_, current)) = self.0.iter_mut().find(|(p, _)| *p == part) {
            *current = edit(core::mem::take(current));
        } else {
            self.0.push((part, edit(StyleRefinement::default())));
        }
    }
}

impl<'b, K> HasLeading<'b> for super::SidebarItem<'b, K> {
    fn leading(self, content: impl IntoView<'b>) -> Self {
        super::SidebarItem::leading(self, content)
    }
}

impl<'b, K> HasTrailing<'b> for super::SidebarItem<'b, K> {
    fn trailing(self, content: impl IntoView<'b>) -> Self {
        self.suffix(content)
    }
}

/// The component's theme extension. Different key types and mount scopes
/// can share one style, so e.g. all sidebars respond to the same override.
pub trait ThemedComponent {
    /// The shared defaults read by this component.
    type Style: crate::theme::ThemeExtension;
}

impl crate::theme::Theme {
    /// Set this component's defaults in this theme. Edits accumulate and
    /// work in a subtree provided with [`crate::env::Theme`].
    ///
    /// ```
    /// use craft_ui::{prelude::*, rx::components::{Sidebar, ResizeHandle}};
    /// let theme = Theme::dark()
    ///     .component::<Sidebar>(|s| s.width(272.).item_height(44.))
    ///     .component::<ResizeHandle>(|s| s.hit_width(20.));
    /// ```
    pub fn component<C: ThemedComponent>(self, edit: impl FnOnce(C::Style) -> C::Style) -> Self {
        let style = edit(self.extension::<C::Style>());
        self.with_extension(style)
    }
}
