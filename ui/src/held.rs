//! What the graph keeps for an element that its app made: its text, and
//! its handler tables, which the graph owns outright. A handler table's
//! closures hold only engine handler ids (`craft_reactive::HandlerId`): a
//! stale one does nothing, so a table may outlive the scope that made it.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use alloc::rc::Rc;
use alloc::string::String;

/// Something the graph holds for an element: shared, so a dispatch can keep
/// it while what it runs removes the element.
pub(crate) enum Held<T: ?Sized> {
    Owned(Rc<T>),
}

impl<T: ?Sized> Clone for Held<T> {
    fn clone(&self) -> Self {
        match self {
            Held::Owned(rc) => Held::Owned(rc.clone()),
        }
    }
}

impl<T: ?Sized> Held<T> {
    pub(crate) fn get(&self) -> &T {
        match self {
            Held::Owned(rc) => rc,
        }
    }
}

/// An element's text: owned, or a literal.
pub(crate) enum ElementText {
    Owned(String),
    Static(&'static str),
}

impl ElementText {
    /// Text for the program's life.
    pub(crate) fn literal(text: &'static str) -> Self {
        ElementText::Static(text)
    }

    pub(crate) fn as_str(&self) -> &str {
        match self {
            ElementText::Owned(text) => text,
            ElementText::Static(text) => text,
        }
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
