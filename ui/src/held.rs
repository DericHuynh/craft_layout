//! What the graph keeps for an element that its app made: its text, and
//! its handler tables, which the graph owns outright. A handler table's
//! closures hold only engine handler ids (`crate::rx::HandlerId`): a
//! stale one does nothing, so a table may outlive the scope that made it.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use alloc::rc::Rc;
use alloc::string::String;
use core::cell::OnceCell;
use crate::rx::editor_viewport::IndexedDocument;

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
    Document(Rc<DocumentWords>),
    Static(&'static str),
}

/// A contiguous read belongs to the view that asks for it. Undo roots
/// keep their tree storage even when the active text has been flattened.
pub(crate) struct DocumentWords {
    root: IndexedDocument,
    full: OnceCell<String>,
}

impl ElementText {
    pub(crate) fn document(root: IndexedDocument) -> Self {
        Self::Document(Rc::new(DocumentWords { root, full: OnceCell::new() }))
    }

    /// Text for the program's life.
    pub(crate) fn literal(text: &'static str) -> Self {
        ElementText::Static(text)
    }

    pub(crate) fn as_str(&self) -> &str {
        match self {
            ElementText::Owned(text) => text,
            ElementText::Document(doc) => doc.full.get_or_init(|| doc.root.to_text()),
            ElementText::Static(text) => text,
        }
    }

    pub(crate) fn len(&self) -> usize {
        match self { Self::Document(doc) => doc.root.len(), other => other.as_str().len() }
    }

    pub(crate) fn into_owned(self) -> String {
        match self {
            Self::Owned(text) => text,
            Self::Document(doc) => match Rc::try_unwrap(doc) {
                Ok(own) => own.full.into_inner().unwrap_or_else(|| own.root.to_text()),
                Err(shared) => shared.root.to_text(),
            },
            Self::Static(text) => text.into(),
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
        match (self, other) {
            (Self::Document(a), Self::Document(b)) => a.root == b.root,
            (Self::Document(_), _) | (_, Self::Document(_)) => false,
            _ => self.as_str() == other.as_str(),
        }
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
