//! A document's tree driving craft_planes cells.
//!
//! A node never changes while it lives, and a reparse keeps the ids of the
//! subtrees it reuses, so anything computed from a node's subtree can be a
//! family member keyed by its id: it runs once per node, and an edit runs
//! again only the members of the nodes the edit made. [`Syntax`] keeps:
//!
//! - **Highlight captures** per chunk ([`crate::highlight::Chunk`]) in a
//!   family keyed by the chunk node's id, and the painted spans in a cell
//!   that reads the members of the current chunks. Typing in one function
//!   matches again that function's chunk and the large nodes above it
//!   (whose own matches are a few patterns at one node), nothing else.
//! - **Changed nodes** as [`Members`]: `changed().is(cx, &id)` is whether
//!   the last reparse made the node, and a rule asking runs again only when
//!   that answer moves.
//!
//! Members of chunks gone are dropped by key (`Cx::forget`) at the next
//! edit, once the spans no longer read them.

use crate::doc::{Changes, Document};
use crate::highlight::{paint, Captured, Highlighter, Span};
use crate::language::Language;
use crate::query::QueryError;
use crate::tree::NodeId;
use alloc::collections::BTreeSet;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::{Cell, Ref, RefCell};
use core::ops::Range;
use craft_planes::{Cx, Derived, Family, Input, Members};
use alloc::sync::Arc;

/// The nodes a reparse made: a set shared, so the members' copy of it is a
/// count (craft_planes' `MemberSet` for `Rc`).
pub type Made = Rc<BTreeSet<NodeId>>;

/// A document with its highlight spans and changed nodes as cells.
pub struct Syntax {
    doc: Rc<RefCell<Document>>,
    highlighter: Rc<Highlighter>,
    /// Bumped by each reparse (and a new family): the spans read it.
    version: Input<u64>,
    family: Rc<Cell<Family<NodeId, Vec<Captured>>>>,
    spans: Derived<Rc<Vec<Span>>>,
    added: Input<Made>,
    changed: Members<NodeId, Made>,
    /// Chunk ids the family has members for (live or not).
    keys: Rc<RefCell<BTreeSet<NodeId>>>,
    /// Chunks matched since [`Syntax::take_matched`] last ran.
    matched: Rc<RefCell<Vec<NodeId>>>,
}

/// The family of chunk captures over `doc`.
fn captures_family(cx: &mut Cx, doc: &Rc<RefCell<Document>>, h: &Rc<Highlighter>, keys: &Rc<RefCell<BTreeSet<NodeId>>>, matched: &Rc<RefCell<Vec<NodeId>>>) -> Family<NodeId, Vec<Captured>> {
    let (doc, h, keys, matched) = (doc.clone(), h.clone(), keys.clone(), matched.clone());
    cx.family(move |_cx, id: &NodeId| {
        // The subtree under a live id is as it was when the member ran
        // first: the document is read without a dependency.
        let doc = doc.borrow();
        keys.borrow_mut().insert(*id);
        matched.borrow_mut().push(*id);
        match doc.tree().node(*id) {
            Some(n) => h.chunk_captures(n, Highlighter::is_whole(n), doc.text()),
            None => Vec::new(),
        }
    })
}

impl Syntax {
    /// Parses `text` and sets up the cells, highlighting with query
    /// `highlights`.
    pub fn new(cx: &mut Cx, lang: Arc<Language>, highlights: &str, text: String) -> Result<Syntax, QueryError> {
        let highlighter = Rc::new(Highlighter::new(lang.clone(), highlights)?);
        Ok(Syntax::with_highlighter(cx, lang, highlighter, text))
    }

    /// [`Syntax::new`] with a highlighter compiled already (shared by
    /// several documents of a language).
    pub fn with_highlighter(cx: &mut Cx, lang: Arc<Language>, highlighter: Rc<Highlighter>, text: String) -> Syntax {
        let doc = Rc::new(RefCell::new(Document::parse(lang, text)));
        let keys = Rc::new(RefCell::new(BTreeSet::new()));
        let matched = Rc::new(RefCell::new(Vec::new()));
        let family = Rc::new(Cell::new(captures_family(cx, &doc, &highlighter, &keys, &matched)));
        let version = cx.input(0u64);
        let spans = {
            let (doc, h, family) = (doc.clone(), highlighter.clone(), family.clone());
            cx.derive(move |cx| {
                let _ = cx[version];
                let doc = doc.borrow();
                let chunks = h.chunks(doc.tree());
                let fam = family.get();
                let found: Vec<&Vec<Captured>> = chunks.iter().map(|c| cx.at(fam, &c.node)).collect();
                Rc::new(paint(chunks.iter().zip(found.iter().map(|v| &v[..]))))
            })
        };
        let added = cx.input(Made::default());
        let changed = cx.members_of(added);
        Syntax { doc, highlighter, version, family, spans, added, changed, keys, matched }
    }

    /// The document (borrowed: no edit while it is held).
    pub fn document(&self) -> Ref<'_, Document> { self.doc.borrow() }
    /// The highlighter.
    pub fn highlighter(&self) -> &Highlighter { &self.highlighter }
    /// The highlight spans: a cell.
    pub fn spans(&self) -> Derived<Rc<Vec<Span>>> { self.spans }
    /// The nodes the last reparse made, asked per node.
    pub fn changed(&self) -> Members<NodeId, Made> { self.changed }
    /// Bumped by every reparse.
    pub fn version(&self) -> Input<u64> { self.version }

    /// Replaces `range` with `with` and reparses.
    pub fn edit(&self, cx: &mut Cx, range: Range<usize>, with: &str) -> Changes {
        self.edits(cx, &[(range, with)])
    }

    /// Several edits, in order (each on the text the previous left), then
    /// one reparse.
    pub fn edits(&self, cx: &mut Cx, edits: &[(Range<usize>, &str)]) -> Changes {
        let changes = {
            let mut doc = self.doc.borrow_mut();
            for (r, w) in edits { doc.edit(r.clone(), w); }
            doc.reparse()
        };
        // Members of chunks gone: dropped, once nothing reads them (the
        // spans read the chunks of their last run until they run again;
        // those are tried at the next edit).
        {
            let doc = self.doc.borrow();
            let live: BTreeSet<NodeId> = self.highlighter.chunks(doc.tree()).iter().map(|c| c.node).collect();
            let fam = self.family.get();
            self.keys.borrow_mut().retain(|id| live.contains(id) || !cx.forget(fam, id));
        }
        cx.transaction(|cx| {
            cx[self.version] += 1;
            cx[self.added] = Rc::new(changes.added.iter().copied().collect());
        });
        changes
    }

    /// How many chunks have captures kept (live ones, and those of the
    /// last edit's tree still read until the spans run again).
    pub fn kept(&self) -> usize { self.keys.borrow().len() }

    /// The chunks whose captures were computed since the last call (for
    /// tests and tuning).
    pub fn take_matched(&self) -> Vec<NodeId> { core::mem::take(&mut *self.matched.borrow_mut()) }
}
