//! What the graph keeps for an element that its app made: its text, and
//! its handler tables, which the graph owns outright. A handler table's
//! closures hold only engine handler ids (`crate::rx::HandlerId`): a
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

/// An element's text: owned, shared by a document, or a literal.
#[derive(Clone)]
pub(crate) enum ElementText {
    Owned(String),
    Shared(alloc::sync::Arc<str>),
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
            ElementText::Shared(text) => text,
            ElementText::Static(text) => text,
        }
    }

    pub(crate) fn into_owned(self) -> String {
        match self { Self::Owned(text) => text, other => String::from(other.as_str()) }
    }
}

impl Default for ElementText {
    fn default() -> Self {
        ElementText::literal("")
    }
}

impl PartialEq for ElementText {
    fn eq(&self, other: &Self) -> bool {
        matches!((self, other), (Self::Shared(a), Self::Shared(b)) if alloc::sync::Arc::ptr_eq(a, b)) || self.as_str() == other.as_str()
    }
}

impl core::fmt::Debug for ElementText {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        core::fmt::Debug::fmt(self.as_str(), f)
    }
}

/// What the graph receives, independently of how the string is stored.
pub(crate) enum TextContent {
    /// Source characters are kept and are part of the byte offsets.
    Verbatim(ElementText),
    /// U+2068 and U+2069 encode isolation ranges in translated text.
    Marked(ElementText),
}

impl TextContent {
    pub(crate) fn resolve(self) -> (ElementText, Vec<(u32, u32)>) {
        match self {
            Self::Marked(words) if words.as_str().contains(['\u{2068}', '\u{2069}']) => {
                let (words, isolates) = crate::strings::strip_isolates(words.as_str());
                (ElementText::Owned(words), isolates)
            }
            Self::Verbatim(words) | Self::Marked(words) => (words, Vec::new()),
        }
    }
}
