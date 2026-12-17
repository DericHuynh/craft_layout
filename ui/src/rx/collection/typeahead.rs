//! Typing to find an item: React Aria's `useTypeSelect`
//! (react-aria/src/selection/useTypeSelect.ts), rule for rule.
//!
//! Letters typed within a second of each other make one search; a pause
//! of a second starts a new one. The search runs from the item focused
//! when it started, on past it, then from the top. Typing the same letter
//! again moves on to the next item starting with it, as a native select
//! does, rather than searching for the letter twice. A Space in the
//! middle of a search is part of it (`"san f"`), not a selection; a Space
//! with no search going is not typeahead's at all.
//!
//! The clock is the caller's (the UI clock, `tasks::now`, in a
//! component): nothing here waits or wakes.

use super::delegate::Delegate;
use alloc::string::String;

/// How long a pause ends a search, in milliseconds (React Aria's
/// `TYPEAHEAD_DEBOUNCE_WAIT_MS`).
pub const WAIT_MS: f64 = 1000.0;

/// A search being typed: its text, the item focused when it started, and
/// when it ends unless another letter comes.
#[derive(Clone, Debug, PartialEq)]
pub struct Typeahead<K> {
    search: String,
    start: Option<K>,
    until: f64,
}

impl<K> Default for Typeahead<K> {
    fn default() -> Self { Typeahead { search: String::new(), start: None, until: 0.0 } }
}

impl<K: Clone> Typeahead<K> {
    /// No search going.
    pub fn new() -> Self { Self::default() }

    /// The search at time `now` (milliseconds): empty once a pause ended it.
    pub fn search(&self, now: f64) -> &str { if now < self.until { &self.search } else { "" } }

    /// Whether a search is going at time `now`: a Space then continues it.
    pub fn is_active(&self, now: f64) -> bool { !self.search(now).is_empty() }

    /// `c` typed at time `now`, with `focused` the item focused: the item
    /// the search now finds, if any, and whether the key was typeahead's
    /// (found an item, or was a Space continuing a search). A Space with
    /// no search going is neither: it is the caller's, to select with.
    pub fn type_char(&mut self, c: char, now: f64, focused: Option<&K>, delegate: &(impl Delegate<K> + ?Sized)) -> (Option<K>, bool) {
        if now >= self.until {
            self.search.clear();
            self.start = None;
        }
        let space = c == ' ';
        if space && self.search.is_empty() { return (None, false); }
        // The same letter again cycles through the items starting with
        // it, from the one focused now.
        let mut one = [0u8; 4];
        if self.search.is_empty() || self.search == *c.encode_utf8(&mut one) {
            self.search.clear();
            self.search.push(c);
            self.start = focused.cloned();
        } else {
            self.search.push(c);
        }
        self.until = now + WAIT_MS;
        // On from where the search started, then from the top.
        let found = delegate.for_search(&self.search, self.start.as_ref()).or_else(|| delegate.for_search(&self.search, None));
        let handled = found.is_some() || space;
        (found, handled)
    }
}
