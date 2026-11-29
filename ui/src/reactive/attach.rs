//! What the graph keeps that lives in a scope: an element's handlers, its
//! dismiss callback and its borrowed text, held as pointers with their
//! lifetimes erased (the graph has no lifetime to give them).
//!
//! # The invariant
//!
//! An attachment is made only from a [`Scope`](super::Scope), from memory
//! in that scope's arena or borrowed for longer than it (`Scope::text`,
//! `Scope::attach`), and is given only to an element that scope mounts. An
//! element is removed before the memory of the scope that mounted it is
//! freed: removal is registered as the scope's cleanup by whatever mounted
//! the element (`view::region`, `mount_scoped_region`, `for_each`, `portal`,
//! the harness), and a disposed scope's memory waits as a husk until no
//! `Hold` is live (`free_husks`). So:
//!
//! - an attachment read from an element still in the graph is valid, and
//! - one copied out of the graph stays valid while a [`Hold`] made before
//!   the copy lives, even if what runs meanwhile removes the element or
//!   disposes its scope.
//!
//! Readers take the pointer out of the graph under a `Hold` and read it
//! through [`Attached::get`], whose result borrows the hold.

use super::Hold;
use alloc::borrow::Cow;
use alloc::string::String;
use core::ptr::NonNull;

/// A value in a scope, attached to an element (see the module docs).
pub(crate) struct Attached<T: ?Sized>(NonNull<T>);

impl<T: ?Sized> Clone for Attached<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: ?Sized> Copy for Attached<T> {}

impl<T: ?Sized> Attached<T> {
    /// Attach `value`, which lives in the scope mounting the element.
    pub(super) fn new(value: NonNull<T>) -> Self {
        Attached(value)
    }

    /// The value, while `_hold` lives. The attachment was read from an
    /// element in the graph after the hold was made.
    pub(crate) fn get<'h>(self, _hold: &'h Hold) -> &'h T {
        // SAFETY: the module invariant: the element held it when it was
        // read, and the hold keeps the scope's memory until it is dropped.
        unsafe { self.0.as_ref() }
    }
}

/// An element's text. A literal, or a string borrowed from the scope that
/// mounted the element, is kept as a pointer with its lifetime erased (see
/// the module docs); the text leaves the graph only as a `&str` borrowed
/// from the graph.
pub(crate) enum ElementText {
    Owned(String),
    Borrowed(NonNull<str>),
}

impl ElementText {
    /// Text for the program's life.
    pub(crate) fn literal(text: &'static str) -> Self {
        ElementText::Borrowed(NonNull::from(text))
    }

    /// Text that borrows for `'a`, from a scope that lives no longer
    /// (`Scope::text`).
    pub(super) fn erase(text: Cow<'_, str>) -> Self {
        match text {
            Cow::Owned(text) => ElementText::Owned(text),
            Cow::Borrowed(text) => ElementText::Borrowed(NonNull::from(text)),
        }
    }

    pub(crate) fn as_str(&self) -> &str {
        match self {
            ElementText::Owned(text) => text,
            // SAFETY: the module invariant: the text outlives the element
            // holding it, and this borrows the element's data.
            ElementText::Borrowed(text) => unsafe { text.as_ref() },
        }
    }
}

/// Text from a closure, for an element's text binding: what it produces
/// borrows for `'a`.
pub(crate) struct DynamicText<'a>(alloc::boxed::Box<dyn Fn() -> ElementText + 'a>);

impl<'a> DynamicText<'a> {
    pub(crate) fn new<S: Into<Cow<'a, str>>>(f: impl Fn() -> S + 'a) -> Self {
        // Erased here, not when read, so that the type stays covariant in
        // 'a (a closure returning `Cow<'a, str>` would not be).
        DynamicText(alloc::boxed::Box::new(move || ElementText::erase(f().into())))
    }

    /// The text now, for an element `scope` mounts (within `'a`).
    pub(crate) fn get(&self, _scope: super::Scope<'_, 'a>) -> ElementText {
        (self.0)()
    }

    /// Read the text now, in place.
    pub(crate) fn with<R>(&self, f: impl FnOnce(&str) -> R) -> R {
        f((self.0)().as_str())
    }

    /// The same closure, borrowed.
    pub(crate) fn borrow(&self) -> DynamicText<'_> {
        DynamicText(alloc::boxed::Box::new(move || (self.0)()))
    }
}

impl Default for ElementText {
    fn default() -> Self {
        ElementText::literal("")
    }
}

impl PartialEq for ElementText {
    fn eq(&self, other: &Self) -> bool {
        self.as_str() == other.as_str()
    }
}

impl core::fmt::Debug for ElementText {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        core::fmt::Debug::fmt(self.as_str(), f)
    }
}
