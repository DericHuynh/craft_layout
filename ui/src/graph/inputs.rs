//! Paint inputs: an element's data the frame reads to paint it. Each is
//! `Watched`: read through `Deref`, written only through `set`, which
//! returns a `#[must_use]` `Change` naming its classes. `Graph::note`
//! consumes changes, turning them into frame flags with the verified
//! `invalidation::flags_for`. Only this module makes a `Change`, so every
//! write of a paint input reaches the frame with what it needs.

use core::ops::Deref;

/// A change to paint inputs, by class (`crate::invalidation::class`).
#[must_use = "a paint input changed: hand the change to `Graph::note`"]
pub(crate) struct Change(u32);

impl Change {
    /// Consume the change (`Graph::note`).
    pub(crate) fn classes(self) -> u32 {
        let classes = self.0;
        core::mem::forget(self);
        classes
    }

    /// Both changes.
    pub(crate) fn and(self, other: Change) -> Change {
        Change(self.classes() | other.classes())
    }
}

/// A change must be consumed: dropping one (`let _ = input.set(..)`) loses
/// a write the frame needs. `unused_must_use` is denied in `graph`, so a
/// discarded result does not compile; this catches the rest in debug
/// builds.
impl Drop for Change {
    fn drop(&mut self) {
        debug_assert!(false, "a paint-input change was dropped without `Graph::note`");
    }
}

/// A paint input of class `CLASS`.
#[derive(Default)]
pub(crate) struct Watched<T, const CLASS: u32>(T);

impl<T, const CLASS: u32> Watched<T, CLASS> {
    /// The input of a new element (its creation is noted as such).
    pub(crate) const fn new(value: T) -> Self {
        Self(value)
    }

    /// Replace the input.
    pub(crate) fn set(&mut self, value: T) -> Change {
        self.0 = value;
        Change(CLASS)
    }

    /// Replace the input, naming the classes that changed (for an input
    /// that spans several, such as a style, diffed field by field).
    pub(crate) fn set_as(&mut self, value: T, classes: u32) -> Change {
        self.0 = value;
        Change(classes)
    }

    /// Change the input in place, naming the classes that changed.
    pub(crate) fn update_as(&mut self, classes: u32, f: impl FnOnce(&mut T)) -> Change {
        f(&mut self.0);
        Change(classes)
    }
}

impl<T, const CLASS: u32> Deref for Watched<T, CLASS> {
    type Target = T;

    #[inline(always)]
    fn deref(&self) -> &T {
        &self.0
    }
}
