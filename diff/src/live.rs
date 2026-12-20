//! The diff in a craft_planes context: documents as keyed collections of
//! lines, and the diff's answers as `Members` sets.
//!
//! [`LiveDiff`] owns an [`Engine`] and mirrors it into `cx`:
//! - `before` and `after`: each a `Keyed<u64, String>` of the document's
//!   lines by key (a row reads its own line's text and reruns only when
//!   that line is replaced);
//! - `changed_before`, `changed_after` and `moved`: `Members` over
//!   [`LineSet`]s. A row asking `changed_after.is(cx, &key)` reruns only
//!   when the answer for its own key flips; an edit that changes one line's
//!   status reruns one row, not the file.
//!
//! An edit ([`LiveDiff::splice`]) goes to the engine, which diffs again
//! only around it, then in one transaction to the collections (the lines
//! out and in) and the three sets (each a new version sharing all but the
//! changed paths with the last; an unchanged set is an equal value and
//! marks nothing).

use crate::engine::{Edit, Engine, Side};
use crate::set::LineSet;
use alloc::string::String;
use craft_planes::{Brand, Cx, Dynamic, Input, Keyed, Local, Members, Outlives, Under};

/// A diff of two documents kept in a context (see the module docs).
pub struct LiveDiff<B: Brand = Dynamic> {
    engine: Engine,
    /// The documents' lines by key (display text, without the newline).
    pub before: Keyed<u64, String, B>,
    pub after: Keyed<u64, String, B>,
    sets: [Input<LineSet, B>; 3],
    /// Before lines matched to none.
    pub changed_before: Members<u64, LineSet, B>,
    /// After lines matched to none.
    pub changed_after: Members<u64, LineSet, B>,
    /// Changed lines (either side's keys) that moved.
    pub moved: Members<u64, LineSet, B>,
}

fn text(line: &[u8]) -> String { String::from_utf8_lossy(crate::intern::display(line)).into_owned() }

impl<B: Brand + Under<B>> LiveDiff<B> where u64: Outlives<B>, String: Outlives<B>, LineSet: Outlives<B> {
    /// Diffs two texts and puts them in `cx` (of any brand: a UI's
    /// context, whose rows read the answers).
    pub fn new(cx: &mut Cx<Local, B>, before: &[u8], after: &[u8]) -> Self {
        let engine = Engine::from_texts(before, after);
        let docs = [cx.keyed::<u64, String>(), cx.keyed::<u64, String>()];
        for (s, side) in [Side::Before, Side::After].into_iter().enumerate() {
            for (k, l) in engine.order(side).iter() { cx.insert(docs[s], k, text(engine.interner().bytes(l.id))); }
        }
        let sets = [cx.input(engine.changed(Side::Before).clone()), cx.input(engine.changed(Side::After).clone()), cx.input(engine.moved().clone())];
        let [b, a, m] = sets;
        LiveDiff {
            changed_before: cx.members_of(b),
            changed_after: cx.members_of(a),
            moved: cx.members_of(m),
            engine,
            before: docs[0],
            after: docs[1],
            sets,
        }
    }

    pub fn engine(&self) -> &Engine { &self.engine }

    /// A side's collection.
    pub fn doc(&self, side: Side) -> Keyed<u64, String, B> { if side == Side::Before { self.before } else { self.after } }

    /// Replaces lines `at..at + remove` of `side` by `insert` (each with
    /// its newline), in the engine and in `cx`.
    pub fn splice(&mut self, cx: &mut Cx<Local, B>, side: Side, at: usize, remove: usize, insert: &[&[u8]]) -> Edit {
        let edit = self.engine.splice(side, at, remove, insert);
        let doc = self.doc(side);
        let e = &self.engine;
        let sets = self.sets;
        cx.transaction(|cx| {
            for k in &edit.removed { cx.remove(doc, k); }
            for &k in &edit.inserted { cx.insert(doc, k, text(e.text(side, k).unwrap())); }
            cx.set(sets[0], e.changed(Side::Before).clone());
            cx.set(sets[1], e.changed(Side::After).clone());
            cx.set(sets[2], e.moved().clone());
        });
        edit
    }
}
