//! The order a collection's entries came in, which `iter` goes by.
//!
//! An entry's place in it is its own from its insertion to its removal: a
//! write leaves it, and a key that comes back comes last. A slot tells
//! nothing of it: a new key takes one a removed key left, and a key read
//! while missing has one before it is inserted.
//!
//! While each entry came at the last slot there was, the slots' order is this
//! one and nothing is kept. The first that does not links them all, from then
//! on for good: a collection that empties would have to link them over again
//! at its next entries, at a cost of all its slots.
//!
//! Reads never write here (a missing key's slot has no entry), so a loop
//! over a collection holds the links while it makes such slots.

use super::*;

/// The slots before and after an entry's (each plus one; 0: the ends').
#[derive(Clone, Copy, Default)]
struct Link { before: u32, after: u32 }

/// The links, a ring: the ends' first, then slot `s`'s at `s + 1`. None while
/// the slots' order is the entries'.
pub(crate) struct Arrivals(Col<Link>);

impl Arrivals {
    pub(crate) const fn new() -> Self { Arrivals(Col::new()) }

    /// Whether the slots' order is the entries'.
    #[inline(always)]
    pub(crate) fn by_slot(&self) -> bool { self.0.len() == 0 }

    /// Slot `s`, one of `slots` and not yet among the entries' (`marks`),
    /// gets an entry.
    #[inline(always)]
    pub(crate) fn add(&mut self, s: u32, slots: usize, marks: &Marks) {
        if s as usize + 1 < self.0.len() || self.reach(s, slots, marks) { self.last(s) }
    }

    /// Links for `slots`, the entries' made if there were none. Whether slot
    /// `s` needs one: not where its entry comes last by slot.
    #[inline(never)]
    fn reach(&mut self, s: u32, slots: usize, marks: &Marks) -> bool {
        let unlinked = self.by_slot();
        if unlinked && s as usize + 1 == slots { return false; }
        self.0.0.resize(slots + 1, Link::default());
        if unlinked { for (w, b) in marks.blocks.iter().enumerate() { visit_bits(w as u32, b[PRESENT], |s| self.last(s)); } }
        true
    }

    /// Slot `s` comes after all others.
    #[inline(always)]
    fn last(&mut self, s: u32) {
        let before = self.0[0].before;
        self.0[s as usize + 1] = Link { before, after: 0 };
        self.0[before as usize].after = s + 1;
        self.0[0].before = s + 1;
    }

    /// Slot `s`'s entry goes.
    #[inline(always)]
    pub(crate) fn remove(&mut self, s: u32) {
        if self.by_slot() { return; }
        let Link { before, after } = self.0[s as usize + 1];
        self.0[before as usize].after = after;
        self.0[after as usize].before = before;
    }

    /// The entries' slots in order, `None` where that is the slots' own.
    #[inline(always)]
    pub(crate) fn linked(&self) -> Option<Linked<'_>> { (!self.by_slot()).then(|| Linked { links: &self.0, next: self.0[0].after }) }

    /// Puts `new`, entries by their slots, in order. A walk back from the last
    /// to come: it costs what came since the first of them.
    pub(crate) fn sort<T>(&self, new: &mut [(u32, T)]) {
        if new.len() < 2 { return; }
        if self.by_slot() { return new.sort_unstable_by_key(|e| e.0); }
        let mut wanted = Plane::default();
        for e in &*new { wanted.insert(e.0); }
        let mut places = BTreeMap::new();
        let (mut at, mut back) = (self.0[0].before, 0u32);
        while at != 0 && places.len() < new.len() {
            if wanted.contains(at - 1) { places.insert(at - 1, back); }
            (at, back) = (self.0[at as usize].before, back + 1);
        }
        new.sort_by_key(|e| core::cmp::Reverse(places.get(&e.0).copied()));
    }

    /// What is wrong with the links for the entries at `present`.
    #[cfg(feature = "oracle")]
    pub(crate) fn check(&self, present: &Plane) -> Result<(), alloc::string::String> {
        if self.by_slot() { return Ok(()); }
        let mut slots: Vec<u32> = Vec::new();
        for (w, &word) in present.words.iter().enumerate() { visit_bits(w as u32, word, |s| slots.push(s)); }
        let (mut at, mut seen) = (0, Vec::new());
        loop {
            let after = self.0[at as usize].after;
            if self.0[after as usize].before != at { return Err(alloc::format!("order: the links of {at} and {after} disagree")); }
            if after == 0 { break; }
            if seen.len() == slots.len() { return Err(alloc::format!("order: more than the {} entries", slots.len())); }
            seen.push(after - 1);
            at = after;
        }
        seen.sort_unstable();
        if seen == slots { Ok(()) } else { Err(alloc::format!("order: slots {seen:?} for the entries at {slots:?}")) }
    }
}

/// Entries' slots, by their links.
pub(crate) struct Linked<'a> { links: &'a Col<Link>, next: u32 }
impl Iterator for Linked<'_> {
    type Item = u32;
    #[inline(always)]
    fn next(&mut self) -> Option<u32> {
        let s = self.next.checked_sub(1)?;
        self.next = self.links[self.next as usize].after;
        Some(s)
    }
    fn size_hint(&self) -> (usize, Option<usize>) { ((self.next != 0) as usize, Some(self.links.len() - 1)) }
}

/// Entries in order: by slot, or by their links.
pub(crate) enum InOrder<S, L> { Slots(S), Linked(L) }
impl<S: Iterator, L: Iterator<Item = S::Item>> Iterator for InOrder<S, L> {
    type Item = S::Item;
    #[inline(always)]
    fn next(&mut self) -> Option<S::Item> { match self { InOrder::Slots(i) => i.next(), InOrder::Linked(i) => i.next() } }
    fn size_hint(&self) -> (usize, Option<usize>) { match self { InOrder::Slots(i) => i.size_hint(), InOrder::Linked(i) => i.size_hint() } }
    /// Which it is, asked once for the whole pass.
    #[inline(always)]
    fn fold<A, G: FnMut(A, S::Item) -> A>(self, init: A, g: G) -> A { match self { InOrder::Slots(i) => i.fold(init, g), InOrder::Linked(i) => i.fold(init, g) } }
}
