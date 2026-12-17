//! Theme extensions: values an app or library adds to the theme, keyed by
//! their type. A theme that never set one still answers for it, derived from
//! its own tokens ([`ThemeExtension::derive`]), so a component's colors
//! follow any theme without each theme knowing the component.
//!
//! ```
//! use craft_ui::theme::{ColorToken, Theme, ThemeExtension};
//! use craft_ui::style::Rgba;
//!
//! #[derive(Clone, Debug, PartialEq)]
//! struct DiffColors { added: Rgba, removed: Rgba }
//! impl ThemeExtension for DiffColors {
//!     fn derive(theme: &Theme) -> Self {
//!         DiffColors { added: theme.color(ColorToken::Success).with_alpha(0.18), removed: theme.color(ColorToken::Danger).with_alpha(0.18) }
//!     }
//! }
//!
//! let dark = Theme::dark();
//! assert_eq!(dark.extension::<DiffColors>(), DiffColors::derive(&dark));
//! let loud = DiffColors { added: Rgba::BLACK, removed: Rgba::WHITE };
//! assert_eq!(dark.with_extension(loud.clone()).extension::<DiffColors>(), loud);
//! ```

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use alloc::rc::Rc;
use core::any::{Any, TypeId};
use core::fmt;

/// A value a [`Theme`](super::Theme) carries for an app or library, one per
/// type: set with [`Theme::with_extension`](super::Theme::with_extension),
/// read with [`Theme::extension`](super::Theme::extension).
pub trait ThemeExtension: Clone + PartialEq + fmt::Debug + 'static {
    /// The value under `theme` when the theme does not set one: built from
    /// its tokens (`theme.color(..)`), so it fits every theme.
    fn derive(theme: &super::Theme) -> Self;
}

/// An extension's value, of any type.
trait AnyExtension: fmt::Debug {
    fn as_any(&self) -> &dyn Any;
    fn same(&self, other: &dyn AnyExtension) -> bool;
}

impl<T: ThemeExtension> AnyExtension for T {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn same(&self, other: &dyn AnyExtension) -> bool {
        other.as_any().downcast_ref::<T>() == Some(self)
    }
}

/// The extensions a theme sets, by type. Shared on clone.
#[derive(Clone, Default)]
pub(crate) struct Extensions(Vec<(TypeId, Rc<dyn AnyExtension>)>);

impl Extensions {
    pub(crate) fn get<T: ThemeExtension>(&self) -> Option<&T> {
        self.0.iter().find(|(id, _)| *id == TypeId::of::<T>()).and_then(|(_, value)| value.as_any().downcast_ref())
    }

    pub(crate) fn insert<T: ThemeExtension>(&mut self, value: T) {
        let value: Rc<dyn AnyExtension> = Rc::new(value);
        match self.0.iter_mut().find(|(id, _)| *id == TypeId::of::<T>()) {
            Some(slot) => slot.1 = value,
            None => self.0.push((TypeId::of::<T>(), value)),
        }
    }
}

impl PartialEq for Extensions {
    fn eq(&self, other: &Self) -> bool {
        self.0.len() == other.0.len()
            && self.0.iter().all(|(id, value)| other.0.iter().any(|(other_id, other_value)| id == other_id && value.same(&**other_value)))
    }
}

impl fmt::Debug for Extensions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.0.iter().map(|(_, value)| value)).finish()
    }
}

impl super::Theme {
    /// This theme's value for the extension `T`: the one set with
    /// [`with_extension`](Self::with_extension), else
    /// [`T::derive`](ThemeExtension::derive) of this theme.
    pub fn extension<T: ThemeExtension>(&self) -> T {
        self.extensions.get::<T>().cloned().unwrap_or_else(|| T::derive(self))
    }

    /// This theme, carrying `value` for the extension `T` (replacing one
    /// set before).
    pub fn with_extension<T: ThemeExtension>(mut self, value: T) -> Self {
        self.extensions.insert(value);
        self
    }

    /// Whether this theme sets the extension `T`, rather than deriving it.
    pub fn has_extension<T: ThemeExtension>(&self) -> bool {
        self.extensions.get::<T>().is_some()
    }
}
