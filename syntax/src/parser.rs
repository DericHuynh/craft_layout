//! The parser: LR over the tables, forking where a cell holds several
//! actions (GLR), recovering from errors, and taking whole subtrees where
//! a source of reusable nodes offers them.
//!
//! - **Versions.** Each version of the parse is a stack top in one arena of
//!   entries (stacks share their bottoms). All versions advance token by
//!   token together: each reduces until it can shift the lookahead, then
//!   all shift it, and versions whose stacks have become the same merge
//!   (fewest errors win, then the greater dynamic precedence, then the
//!   older version).
//! - **Hidden rules** make no node: their entry holds a list of children
//!   that the parent takes in. A repeat (a hidden left-recursive helper)
//!   is one list that grows in place.
//! - **Extras** (comments, error nodes) are pushed without a state change;
//!   a reduction takes those between its children and leaves those after
//!   its last child on the stack.
//! - **Errors.** When every version fails, the best one recovers: a
//!   missing token put in where the lookahead then fits; else entries
//!   popped into an error node until it fits; else the lookahead skipped
//!   into an error node. At the end of input missing tokens are put in
//!   while they bring the stack toward acceptance.
//! - **Reuse.** With one version, after reducing for the lookahead, a node
//!   the reuse source offers at this position and state is pushed whole.
//!   A node made with one version throughout, from the same state, over
//!   the same tokens and lookahead, is what parsing those tokens again
//!   would make (LR is deterministic), so the tree is the one a fresh
//!   parse makes: incremental reparses and parallel stitching both rest on
//!   this.

use crate::grammar::{Sym, END, ERROR};
use crate::language::Language;
use crate::lexer::Token;
use crate::table::{Action, Actions};
use crate::tree::*;
use alloc::vec;
use alloc::vec::Vec;

/// Where tokens come from: lexed on demand, or read from tokens lexed
/// before (in parallel).
pub(crate) trait Source {
    /// The token lexing finds from `at`.
    fn token(&mut self, at: u32) -> Token;
}

/// Tokens lexed on demand.
pub(crate) struct Lazy<'a> {
    pub lang: &'a Language,
    pub src: &'a [u8],
}

impl Source for Lazy<'_> {
    #[inline]
    fn token(&mut self, at: u32) -> Token { self.lang.lexer.lex(self.src, at as usize) }
}

/// Tokens lexed before.
pub(crate) struct Array<'a> {
    pub lang: &'a Language,
    pub src: &'a [u8],
    pub tokens: &'a [Token],
    pub i: usize,
}

impl Source for Array<'_> {
    #[inline]
    fn token(&mut self, at: u32) -> Token {
        let t = self.tokens;
        for j in [self.i, self.i + 1] {
            if let Some(x) = t.get(j) && x.from == at { self.i = j; return *x; }
        }
        let j = t.partition_point(|x| x.from < at);
        if let Some(x) = t.get(j) && x.from == at { self.i = j; return *x; }
        self.lang.lexer.lex(self.src, at as usize)
    }
}

/// Nodes a parse may take whole.
pub(crate) trait Reuse {
    /// A node to push at `at` in `state` (after reducing for `la`, the
    /// token there), or none.
    fn take(&mut self, arena: &Arena, at: u32, state: u16, la: &Token) -> Option<u32>;
    /// A leaf to use for token `tok`, shifted in `state` with `flags`: one
    /// the same in every field, or none.
    fn leaf(&mut self, _arena: &Arena, _tok: &Token, _state: u16, _flags: u16) -> Option<u32> { None }
}

/// No reuse.
pub(crate) struct NoReuse;
impl Reuse for NoReuse {
    fn take(&mut self, _: &Arena, _: u32, _: u16, _: &Token) -> Option<u32> { None }
}

/// The item of an entry: a node, a hidden rule's children, or nothing
/// (the bottom).
const LIST: u32 = 1 << 31;

#[derive(Clone, Copy, Debug)]
struct Entry {
    state: u16,
    extra: bool,
    item: u32,
    prev: u32,
    /// Where its bytes end.
    end: u32,
}

#[derive(Clone, Copy, Debug)]
struct Version {
    top: u32,
    cost: u32,
    dynamic: i32,
}

impl Version {
    /// Better: fewer errors, then the greater dynamic precedence.
    fn better(&self, o: &Version) -> bool { (self.cost, -self.dynamic) < (o.cost, -o.dynamic) }
}

/// How a parse ended.
pub(crate) enum Outcome {
    /// The root.
    Done(u32),
    /// A speculative parse finished its region (a reduction reached below
    /// its bottom): the nodes it made, each with where its padding starts.
    Complete(Vec<(u32, u32)>),
    /// A speculative parse met an error or kept several versions.
    Abort,
}

/// What one action did to a version.
enum Step {
    Continue(Version),
    Ready(Version, Action),
    Accept(Version),
    /// Reduced below the bottom (speculation).
    Below(Version),
    Fail(Version),
}

/// A parse's working state.
pub(crate) struct Parser<'l> {
    lang: &'l Language,
    entries: Vec<Entry>,
    lists: Vec<Vec<(u32, u16)>>,
    /// Per list: made or grown while the parse had several versions.
    lists_fragile: Vec<bool>,
    free_lists: Vec<u32>,
    versions: Vec<Version>,
    /// Several versions this step: what is made is fragile, and lists are
    /// copied, not moved.
    multi: bool,
    /// Set while a token that may be split is tried, whole and then by its
    /// first part: reductions must leave the stacks and lists as they
    /// were, for the retry, or for recovery when both fail.
    keep_entries: bool,
    /// The bottom is a guess (speculation): reductions below it end the
    /// parse.
    speculative: bool,
    /// An error recovery happened since the last token shifted: what is
    /// reduced now is fragile (whether and where it is reduced was the
    /// recovery's choice, which depends on the whole stack).
    recovering: bool,
    kids: Vec<(u32, u16)>,
    popped: Vec<u32>,
    /// How many recoveries and reuses happened (for tests and benches).
    pub recoveries: usize,
    pub reused: usize,
}

/// The most versions kept at once.
const MAX_VERSIONS: usize = 6;
/// The deepest pop an error recovery tries.
const MAX_POP: usize = 8;

impl<'l> Parser<'l> {
    pub fn new(lang: &'l Language) -> Parser<'l> {
        Parser { lang, entries: Vec::new(), lists: Vec::new(), lists_fragile: Vec::new(), free_lists: Vec::new(), versions: Vec::new(), multi: false, keep_entries: false, speculative: false, recovering: false, kids: Vec::new(), popped: Vec::new(), recoveries: 0, reused: 0 }
    }

    /// Parses from `at` in `state` (0 and the text's start for a whole
    /// parse; a guessed state for speculation, which ends where a
    /// reduction reaches below the start).
    pub fn run(&mut self, arena: &mut Arena, src: &mut dyn Source, reuse: &mut dyn Reuse, state: u16, at: u32, speculative: bool) -> Outcome {
        self.entries.clear();
        self.lists.clear();
        self.lists_fragile.clear();
        self.free_lists.clear();
        self.speculative = speculative;
        self.recovering = false;
        self.entries.push(Entry { state, extra: false, item: NONE, prev: NONE, end: at });
        self.versions = vec![Version { top: 0, cost: 0, dynamic: 0 }];
        let mut at = at;
        let mut la = src.token(at);
        // The rest of a split token, next.
        let mut pending: Option<Token> = None;
        let mut split = false;
        // Tokens skipped by error recovery, not yet in an error node.
        let mut skipped: Vec<u32> = Vec::new();
        let mut skipped_end = 0u32;
        let mut insertions = 0usize;
        loop {
            self.multi = self.versions.len() > 1;
            #[cfg(feature = "std")]
            if trace() { std::eprintln!("at {at} la {:?} {:?} versions {:?}", la.kind, self.lang.kind_name(la.kind), self.versions.iter().map(|v| self.states_of(v.top)).collect::<Vec<_>>()); }
            self.keep_entries = self.lang.splits[la.kind as usize].is_some();
            let (mut ready, mut accepted, mut failed, mut below) = self.process(arena, &la);
            if ready.is_empty() && accepted.is_empty() && below.is_empty()
                && let Some((a, b, len)) = self.lang.splits[la.kind as usize]
            {
                // Read the token as two, if its first part fits.
                self.multi = self.versions.len() > 1;
                let first = Token { kind: a, from: la.from, start: la.start, end: la.start + len, peek: la.peek };
                let (r2, a2, f2, b2) = self.process(arena, &first);
                if !r2.is_empty() || !a2.is_empty() || !b2.is_empty() {
                    pending = Some(Token { kind: b, from: first.end, start: first.end, end: la.end, peek: la.peek });
                    la = first;
                    split = true;
                    (ready, accepted, failed, below) = (r2, a2, f2, b2);
                }
            }
            self.keep_entries = false;
            if self.speculative {
                if !below.is_empty() || !accepted.is_empty() { return self.complete(arena, &ready, &accepted, &below); }
            } else if !accepted.is_empty() && ready.is_empty() {
                let best = best_of(&accepted);
                self.versions = vec![accepted[best]];
                self.flush_skipped(arena, &mut skipped, skipped_end);
                let v = self.versions[0];
                return Outcome::Done(self.finish(arena, v));
            }
            if ready.is_empty() {
                // Every version failed.
                if self.speculative { return Outcome::Abort; }
                self.recoveries += 1;
                self.recovering = true;
                let v = failed[best_of(&failed)];
                self.versions = vec![v];
                self.compact();
                self.flush_skipped(arena, &mut skipped, skipped_end);
                if la.kind == END {
                    if insertions < 16 && let Some(m) = self.missing_at_end() {
                        insertions += 1;
                        self.insert_missing(arena, m, &la);
                        continue;
                    }
                    if let Some(d) = self.pop_depth(END) {
                        self.pop_into_error(arena, d);
                        continue;
                    }
                    // Nothing fits the end: everything into an error node
                    // under a root of the start rule's kind.
                    return Outcome::Done(self.give_up(arena));
                }
                if let Some(m) = self.missing_before(la.kind) {
                    self.insert_missing(arena, m, &la);
                    continue;
                }
                if let Some(d) = self.pop_depth(la.kind) {
                    self.pop_into_error(arena, d);
                    continue;
                }
                // Skip the token (into an error node with those skipped
                // next to it).
                if skipped.is_empty() && let Some(e) = self.top_error(arena) { skipped.extend(e); }
                let leaf = self.make_leaf(arena, &la, 0, split);
                skipped.push(leaf);
                skipped_end = la.end;
                self.versions[0].cost += 1;
                at = la.end;
                la = match pending.take() { Some(p) => p, None => { split = false; src.token(at) } };
                continue;
            }
            // Some versions are ready to shift.
            self.versions = ready.iter().map(|(v, _)| *v).collect();
            if !skipped.is_empty() {
                // Tokens skipped before this one: an error node, as an
                // extra, after what the reductions made.
                self.flush_skipped(arena, &mut skipped, skipped_end);
                for (i, (v, _)) in ready.iter_mut().enumerate() { *v = self.versions[i]; }
            }
            if ready.len() == 1 && !self.multi && pending.is_none() && !split && la.kind != END
                && let (v, Action::Shift(_)) = ready[0]
            {
                let state = self.entries[v.top as usize].state;
                if let Some(node) = reuse.take(arena, at, state, &la) {
                    let r = *arena.rec(node);
                    let goto = self.lang.tables.goto(state, r.sym);
                    if goto != u16::MAX {
                        #[cfg(feature = "std")]
                        if trace() { std::eprintln!("  reuse {} {}..{} state {state}", self.lang.kind_name(r.kind), at, at + r.total()); }
                        self.reused += 1;
                        let end = at + r.total();
                        let top = self.push(Entry { state: goto, extra: false, item: node, prev: v.top, end });
                        self.versions = vec![Version { top, ..v }];
                        at = end;
                        la = src.token(at);
                        split = false;
                        continue;
                    }
                }
            }
            if ready.len() > 1 { self.multi = true; }
            let leaf_state = ready.iter().find(|(_, a)| matches!(a, Action::Shift(_))).map_or(0, |(v, _)| self.entries[v.top as usize].state);
            // With one version, the old tree's token here if it is this
            // one (the same bytes, reach, state and flags): tokens keep
            // their ids across reparses too.
            let old = if ready.len() == 1 && !self.multi && !split {
                let extra = !matches!(ready[0].1, Action::Shift(_));
                let mut flags = if la.kind == ERROR { F_ERROR } else { 0 };
                if extra { flags |= F_EXTRA; }
                reuse.leaf(arena, &la, leaf_state, flags)
            } else {
                None
            };
            let leaf = match old { Some(l) => l, None => self.make_leaf(arena, &la, leaf_state, split) };
            let mut next = Vec::with_capacity(ready.len());
            for (v, a) in ready {
                let (state, extra) = match a {
                    Action::Shift(s) => (s, false),
                    _ => (self.entries[v.top as usize].state, true),
                };
                if extra { arena.recs[leaf as usize].flags |= F_EXTRA; }
                let top = self.push(Entry { state, extra, item: leaf, prev: v.top, end: la.end });
                next.push(Version { top, ..v });
            }
            self.versions = next;
            self.merge();
            self.recovering = false;
            at = la.end;
            la = match pending.take() { Some(p) => p, None => { split = false; src.token(at) } };
        }
    }

    fn complete(&mut self, arena: &mut Arena, ready: &[(Version, Action)], accepted: &[Version], below: &[Version]) -> Outcome {
        // A speculation ends well with one version, never forked this
        // step, that reached below its bottom.
        if below.len() != 1 || !accepted.is_empty() || !ready.is_empty() || self.multi {
            return Outcome::Abort;
        }
        let v = below[0];
        // The stack as it was before the reduction that went below: the
        // version's own top (reductions that went below left it alone).
        let mut items = Vec::new();
        let mut e = v.top;
        while e != 0 {
            items.push(e);
            e = self.entries[e as usize].prev;
        }
        let mut at = self.entries[0].end;
        let mut out = Vec::new();
        for &e in items.iter().rev() {
            let en = self.entries[e as usize];
            if en.item & LIST != 0 {
                for &(k, _) in &self.lists[(en.item & !LIST) as usize] {
                    let r = arena.rec(k);
                    if r.nkids > 0 && r.flags & F_EXTRA == 0 { out.push((k, at)); }
                    at += r.total();
                }
            } else {
                let r = arena.rec(en.item);
                if r.nkids > 0 && r.flags & F_EXTRA == 0 { out.push((en.item, at)); }
                at += r.total();
            }
        }
        Outcome::Complete(out)
    }

    /// Reduces every version until it can shift `la`, accepts, fails or
    /// (speculating) reaches below its bottom. Forks where a cell holds
    /// several actions.
    #[allow(clippy::type_complexity)]
    fn process(&mut self, arena: &mut Arena, la: &Token) -> (Vec<(Version, Action)>, Vec<Version>, Vec<Version>, Vec<Version>) {
        let mut ready = Vec::new();
        let mut accepted = Vec::new();
        let mut failed = Vec::new();
        let mut below = Vec::new();
        let mut queue: Vec<(Version, Option<Action>)> = self.versions.iter().map(|v| (*v, None)).collect();
        let mut i = 0;
        while i < queue.len() {
            let (mut v, mut first) = queue[i];
            loop {
                let a = match first.take() {
                    Some(a) => a,
                    None => match self.lang.tables.actions(self.entries[v.top as usize].state, la.kind) {
                        Actions::None => { failed.push(v); break; }
                        Actions::One(a) => a,
                        Actions::Many(acts) => {
                            self.multi = true;
                            #[cfg(feature = "std")]
                            if forks() { std::eprintln!("fork state {} on {:?}", self.entries[v.top as usize].state, self.lang.kind_name(la.kind)); }
                            for &alt in &acts[1..] { queue.push((v, Some(alt))); }
                            acts[0]
                        }
                    },
                };
                match self.apply(arena, v, a, la) {
                    Step::Continue(w) => v = w,
                    Step::Ready(w, a) => { ready.push((w, a)); break; }
                    Step::Accept(w) => { accepted.push(w); break; }
                    Step::Below(w) => { below.push(w); break; }
                    Step::Fail(w) => { failed.push(w); break; }
                }
            }
            i += 1;
        }
        (ready, accepted, failed, below)
    }

    fn apply(&mut self, arena: &mut Arena, v: Version, a: Action, la: &Token) -> Step {
        match a {
            Action::Shift(_) | Action::ShiftExtra => Step::Ready(v, a),
            Action::Accept => Step::Accept(v),
            Action::Reduce(p) => match self.reduce(arena, v, p, la) {
                Some(Ok(w)) => Step::Continue(w),
                Some(Err(w)) => Step::Fail(w),
                None => Step::Below(v),
            },
        }
    }

    #[inline]
    fn push(&mut self, e: Entry) -> u32 {
        self.entries.push(e);
        (self.entries.len() - 1) as u32
    }

    /// Reduces production `p` on version `v` with lookahead `la`: the new
    /// version, `Err` if the goto is missing, or none if the reduction
    /// reaches below a speculation's bottom.
    fn reduce(&mut self, arena: &mut Arena, v: Version, p: u32, la: &Token) -> Option<Result<Version, Version>> {
        let lang = self.lang;
        let prod = &lang.prods[p as usize];
        let n = prod.len as usize;
        // Extras on top stay on top.
        let mut e = v.top;
        let mut trailing = 0usize;
        self.popped.clear();
        while self.entries[e as usize].extra {
            self.popped.push(e);
            trailing += 1;
            e = self.entries[e as usize].prev;
        }
        let end = self.entries[e as usize].end;
        let mut count = 0;
        while count < n {
            if e == 0 { return None; }
            let en = self.entries[e as usize];
            self.popped.push(e);
            if !en.extra { count += 1; }
            e = en.prev;
        }
        let below = e;
        let state = self.entries[below as usize].state;
        let goto = lang.tables.goto(state, prod.lhs);
        if goto == u16::MAX { return Some(Err(v)); }
        // The children, in order. A hidden rule whose first child is a
        // list it may take over (one version) grows that list in place: a
        // repeat's helper `A → A x` appends `x`.
        self.kids.clear();
        let steps = lang.prod_steps(prod);
        let visible = lang.visible[prod.lhs as usize];
        let bottom = self.popped.len().checked_sub(1).filter(|&b| b >= trailing);
        let grow = !visible && !self.multi && !self.keep_entries && bottom.is_some_and(|b| {
            let en = self.entries[self.popped[b] as usize];
            !en.extra && en.item & LIST != 0
        });
        let mut fragile = self.multi || self.recovering;
        let mut step = 0;
        let mut first_i = self.popped.len();
        let mut grown = None;
        if grow {
            let b = bottom.unwrap();
            let li = (self.entries[self.popped[b] as usize].item & !LIST) as usize;
            if self.lists_fragile[li] { fragile = true; }
            let f = steps[0].field;
            let mut list = core::mem::take(&mut self.lists[li]);
            if f != 0 { for x in &mut list { if x.1 == 0 { x.1 = f; } } }
            core::mem::swap(&mut list, &mut self.kids);
            grown = Some(li);
            step = 1;
            first_i = b;
        }
        for i in (trailing..first_i).rev() {
            let en = self.entries[self.popped[i] as usize];
            let (field, alias) = if en.extra { (0, 0) } else { let s = steps[step]; step += 1; (s.field, s.alias) };
            if en.item & LIST != 0 {
                let li = (en.item & !LIST) as usize;
                if self.lists_fragile[li] { fragile = true; }
                for j in 0..self.lists[li].len() {
                    let (k, f) = self.lists[li][j];
                    self.kids.push((k, if f == 0 { field } else { f }));
                }
                if !self.multi && !self.keep_entries { self.lists[li].clear(); self.free_lists.push(li as u32); }
            } else {
                let mut k = en.item;
                let r = arena.rec(k);
                if r.flags & F_FRAGILE != 0 { fragile = true; }
                if !en.extra {
                    let want = if alias != 0 { alias } else { r.sym };
                    if r.kind != want { k = arena.renamed(k, want); }
                }
                self.kids.push((k, field));
            }
        }
        let item = if visible {
            // How far past its end the parse of it looked: the lookahead's
            // reach, or a child's.
            let mut dep = la.peek;
            let mut kid_end = end;
            for &(k, _) in self.kids.iter().rev() {
                let r = arena.rec(k);
                dep = dep.max(kid_end + r.la);
                kid_end -= r.total();
            }
            let flags = if fragile { F_FRAGILE } else { 0 };
            arena.node(prod.lhs, prod.lhs, state, flags, &self.kids, dep.saturating_sub(end))
        } else if let Some(li) = grown {
            let kids = core::mem::take(&mut self.kids);
            self.lists[li] = kids;
            self.lists_fragile[li] = fragile;
            li as u32 | LIST
        } else {
            let li = match self.free_lists.pop() {
                Some(li) => li,
                None => { self.lists.push(Vec::new()); self.lists_fragile.push(false); (self.lists.len() - 1) as u32 }
            };
            let l = &mut self.lists[li as usize];
            l.clear();
            l.extend_from_slice(&self.kids);
            self.lists_fragile[li as usize] = fragile;
            li | LIST
        };
        // Pop: with one version and a contiguous stack, the entries above
        // `below` are garbage.
        if !self.multi && !self.keep_entries && self.versions.len() <= 1 && v.top as usize == self.entries.len() - 1 && self.contiguous(v.top, below) {
            let trailing_items: Vec<Entry> = self.popped[..trailing].iter().rev().map(|&t| self.entries[t as usize]).collect();
            self.entries.truncate(below as usize + 1);
            let mut top = self.push(Entry { state: goto, extra: false, item, prev: below, end });
            for t in trailing_items { top = self.push(Entry { state: goto, extra: true, item: t.item, prev: top, end: t.end }); }
            return Some(Ok(Version { top, cost: v.cost, dynamic: v.dynamic + prod.dynamic }));
        }
        let mut top = self.push(Entry { state: goto, extra: false, item, prev: below, end });
        for i in (0..trailing).rev() {
            let t = self.entries[self.popped[i] as usize];
            top = self.push(Entry { state: goto, extra: true, item: t.item, prev: top, end: t.end });
        }
        Some(Ok(Version { top, cost: v.cost, dynamic: v.dynamic + prod.dynamic }))
    }

    /// Whether the entries from `below` up to `top` are each the one before
    /// the next (so truncating to `below` frees exactly them).
    fn contiguous(&self, top: u32, below: u32) -> bool {
        let mut e = top;
        while e != below {
            let p = self.entries[e as usize].prev;
            if p + 1 != e { return false; }
            e = p;
        }
        true
    }

    fn make_leaf(&mut self, arena: &mut Arena, la: &Token, state: u16, split: bool) -> u32 {
        let mut flags = if self.multi { F_FRAGILE } else { 0 };
        if la.kind == ERROR { flags |= F_ERROR; }
        // A split token's parts: never a reused node's last token.
        if split { flags |= F_SPLIT; }
        arena.leaf(la.kind, state, flags, la.start - la.from, la.end - la.start, la.peek - la.end)
    }

    /// Merges versions whose stacks hold the same states.
    fn merge(&mut self) {
        let mut i = 0;
        while i < self.versions.len() {
            let mut j = i + 1;
            while j < self.versions.len() {
                if self.same_stack(self.versions[i].top, self.versions[j].top) {
                    if self.versions[j].better(&self.versions[i]) { self.versions[i] = self.versions[j]; }
                    self.versions.remove(j);
                } else {
                    j += 1;
                }
            }
            i += 1;
        }
        if self.versions.len() > MAX_VERSIONS {
            // Keep the best (stable: older first among equals).
            let mut idx: Vec<usize> = (0..self.versions.len()).collect();
            idx.sort_by_key(|&k| (self.versions[k].cost, -self.versions[k].dynamic, k));
            idx.truncate(MAX_VERSIONS);
            idx.sort_unstable();
            self.versions = idx.into_iter().map(|k| self.versions[k]).collect();
        }
        if self.versions.len() == 1 { self.compact(); }
    }

    fn same_stack(&self, a: u32, b: u32) -> bool {
        let (mut x, mut y) = (a, b);
        for _ in 0..256 {
            if x == y { return true; }
            if x == NONE || y == NONE { return false; }
            let (ex, ey) = (self.entries[x as usize], self.entries[y as usize]);
            if ex.state != ey.state || ex.extra != ey.extra { return false; }
            x = ex.prev;
            y = ey.prev;
        }
        false
    }

    /// With one version: copies its stack to the front of the entries, so
    /// pops truncate.
    fn compact(&mut self) {
        let v = self.versions[0];
        if v.top as usize == self.entries.len() - 1 && self.contiguous(v.top, 0) { return; }
        let mut chain = Vec::new();
        let mut e = v.top;
        while e != NONE { chain.push(e); e = self.entries[e as usize].prev; }
        let mut fresh = Vec::with_capacity(chain.len() + 64);
        for (i, &e) in chain.iter().rev().enumerate() {
            let mut en = self.entries[e as usize];
            en.prev = if i == 0 { NONE } else { (i - 1) as u32 };
            fresh.push(en);
        }
        self.entries = fresh;
        self.versions[0].top = (self.entries.len() - 1) as u32;
    }

    #[cfg(feature = "std")]
    fn states_of(&self, top: u32) -> Vec<u16> {
        let mut out = Vec::new();
        let mut e = top;
        while e != NONE { let en = self.entries[e as usize]; if !en.extra { out.push(en.state); } e = en.prev; }
        out.reverse();
        out
    }

    /// The states of version 0's stack, bottom first (extras left out).
    fn states(&self) -> Vec<u16> {
        let mut out = Vec::new();
        let mut e = self.versions[0].top;
        while e != NONE {
            let en = self.entries[e as usize];
            if !en.extra { out.push(en.state); }
            e = en.prev;
        }
        out.reverse();
        out
    }

    /// Runs the first action of each cell for `tok` over `states`: the
    /// state shifted to, `Some(u16::MAX)` on acceptance, none on failure.
    fn simulate(&self, states: &mut Vec<u16>, tok: Sym) -> Option<u16> {
        let t = &self.lang.tables;
        for _ in 0..1000 {
            let s = *states.last()?;
            match t.actions(s, tok).first()? {
                Action::Shift(x) => return Some(x),
                Action::ShiftExtra => return Some(s),
                Action::Accept => return Some(u16::MAX),
                Action::Reduce(p) => {
                    let prod = &self.lang.prods[p as usize];
                    let n = prod.len as usize;
                    if n >= states.len() { return None; }
                    states.truncate(states.len() - n);
                    let g = t.goto(*states.last()?, prod.lhs);
                    if g == u16::MAX { return None; }
                    states.push(g);
                }
            }
        }
        None
    }

    /// A token that, put in here, lets `next` be shifted after it: of
    /// those, the one leaving the shallowest stack after `next` (closing
    /// what is open rather than opening more), then the first.
    fn missing_before(&self, next: Sym) -> Option<Sym> {
        let states = self.states();
        let mut st = Vec::with_capacity(states.len() + 4);
        let mut best: Option<(usize, Sym)> = None;
        for m in 2..self.lang.terminals as Sym {
            if self.lang.extra[m as usize] || !self.top_may_take(&states, m) { continue; }
            st.clear();
            st.extend_from_slice(&states);
            let Some(s) = self.simulate(&mut st, m) else { continue };
            if s == u16::MAX { continue; }
            st.push(s);
            match self.simulate(&mut st, next) {
                Some(x) if x != u16::MAX || next == END => {
                    let depth = st.len();
                    if best.is_none_or(|(d, _)| depth < d) { best = Some((depth, m)); }
                }
                _ => {}
            }
        }
        best.map(|(_, m)| m)
    }

    /// Whether `m` has an action in the top state, or a reduction there
    /// could lead to one (any action at all: the simulation decides).
    fn top_may_take(&self, states: &[u16], m: Sym) -> bool {
        states.last().is_some_and(|&s| self.lang.tables.has_action(s, m))
    }

    /// At the end of input: a token to put in that brings the stack
    /// toward acceptance (one that accepts at once, else the one leaving
    /// the shallowest stack).
    fn missing_at_end(&self) -> Option<Sym> {
        let states = self.states();
        let mut best: Option<(usize, Sym)> = None;
        let mut st = Vec::with_capacity(states.len() + 4);
        for m in 2..self.lang.terminals as Sym {
            if self.lang.extra[m as usize] || !self.top_may_take(&states, m) { continue; }
            st.clear();
            st.extend_from_slice(&states);
            let Some(s) = self.simulate(&mut st, m) else { continue };
            if s == u16::MAX { continue; }
            st.push(s);
            let depth = st.len();
            let mut after = st.clone();
            if self.simulate(&mut after, END) == Some(u16::MAX) { return Some(m); }
            if depth < states.len() + 1 && best.is_none_or(|(d, _)| depth < d) { best = Some((depth, m)); }
        }
        best.map(|(_, m)| m)
    }

    /// The fewest non-extra entries to pop for `tok` to fit.
    fn pop_depth(&self, tok: Sym) -> Option<usize> {
        let states = self.states();
        let max = (states.len() - 1).min(if tok == END { usize::MAX } else { MAX_POP });
        let mut st = Vec::with_capacity(states.len());
        for d in 1..=max {
            st.clear();
            st.extend_from_slice(&states[..states.len() - d]);
            if let Some(x) = self.simulate(&mut st, tok) && (tok != END || x == u16::MAX) { return Some(d); }
        }
        None
    }

    /// Puts in a missing token `m` before `la` (reducing for it first).
    fn insert_missing(&mut self, arena: &mut Arena, m: Sym, la: &Token) {
        let tok = Token { kind: m, from: la.from, start: la.from, end: la.from, peek: la.peek };
        // What the reductions for it make is fragile: whether they happen
        // was the recovery's choice, which depends on the whole stack.
        self.multi = true;
        let (ready, _, _, _) = self.process(arena, &tok);
        self.multi = false;
        let Some(&(v, a)) = ready.first() else { return };
        let state = match a { Action::Shift(s) => s, _ => self.entries[v.top as usize].state };
        let leaf = arena.leaf(m, self.entries[v.top as usize].state, F_MISSING, 0, 0, la.peek - la.from);
        let top = self.push(Entry { state, extra: false, item: leaf, prev: v.top, end: la.from });
        self.versions = vec![Version { top, cost: v.cost + 1, dynamic: v.dynamic }];
        self.compact();
    }

    /// Pops `d` non-extra entries of version 0 into an error node, pushed
    /// as an extra.
    fn pop_into_error(&mut self, arena: &mut Arena, d: usize) {
        let v = self.versions[0];
        let mut e = v.top;
        let mut popped = Vec::new();
        let mut count = 0;
        while count < d || self.entries[e as usize].extra {
            if e == 0 { break; }
            let en = self.entries[e as usize];
            popped.push(e);
            if !en.extra { count += 1; }
            e = en.prev;
            if count == d && !self.entries[e as usize].extra { break; }
        }
        let below = e;
        self.kids.clear();
        let mut end = self.entries[below as usize].end;
        for &p in popped.iter().rev() {
            let en = self.entries[p as usize];
            end = en.end;
            self.push_item_kids(en.item);
        }
        let kids = core::mem::take(&mut self.kids);
        let node = arena.node(ERROR, ERROR, self.entries[below as usize].state, F_ERROR | F_EXTRA, &kids, 0);
        self.kids = kids;
        let state = self.entries[below as usize].state;
        let top = self.push(Entry { state, extra: true, item: node, prev: below, end });
        self.versions = vec![Version { top, cost: v.cost + d as u32, dynamic: v.dynamic }];
        self.compact();
    }

    fn push_item_kids(&mut self, item: u32) {
        if item & LIST != 0 {
            let li = (item & !LIST) as usize;
            for j in 0..self.lists[li].len() { let x = self.lists[li][j]; self.kids.push(x); }
        } else if item != NONE {
            self.kids.push((item, 0));
        }
    }

    /// Skipped tokens into an error node pushed as an extra on every
    /// version (they end at `end`).
    fn flush_skipped(&mut self, arena: &mut Arena, skipped: &mut Vec<u32>, end: u32) {
        if skipped.is_empty() { return; }
        let kids: Vec<(u32, u16)> = skipped.iter().map(|&k| (k, 0)).collect();
        skipped.clear();
        for i in 0..self.versions.len() {
            let v = self.versions[i];
            let state = self.entries[v.top as usize].state;
            let node = arena.node(ERROR, ERROR, state, F_ERROR | F_EXTRA, &kids, 0);
            let t = self.push(Entry { state, extra: true, item: node, prev: v.top, end });
            self.versions[i].top = t;
        }
    }

    /// With one version whose top is an error node made by this parse's
    /// recovery: pops it and gives its children (so consecutive errors
    /// make one node).
    fn top_error(&mut self, arena: &Arena) -> Option<Vec<u32>> {
        let v = self.versions[0];
        let en = self.entries[v.top as usize];
        if !en.extra || en.item & LIST != 0 || en.item == NONE { return None; }
        let r = arena.rec(en.item);
        if r.kind != ERROR || r.nkids == 0 { return None; }
        let kids = arena.kids_of(en.item).to_vec();
        self.versions[0].top = en.prev;
        Some(kids)
    }

    /// The tree of an accepted version: its start rule's node, with the
    /// extras around it taken in.
    fn finish(&mut self, arena: &mut Arena, v: Version) -> u32 {
        let mut items = Vec::new();
        let mut e = v.top;
        while e != 0 && e != NONE { items.push(e); e = self.entries[e as usize].prev; }
        items.reverse();
        let mut main = None;
        for &e in &items {
            let en = self.entries[e as usize];
            if !en.extra { main = Some(en.item); }
        }
        if items.len() == 1 && let Some(m) = main && m & LIST == 0 { return m; }
        self.kids.clear();
        let mut kind = (self.lang.terminals + 1) as u16;
        for &e in &items {
            let en = self.entries[e as usize];
            if !en.extra && en.item & LIST == 0 {
                kind = arena.rec(en.item).kind;
                let kids: Vec<(u32, u16)> = arena.kids_of(en.item).iter().copied().zip(arena.fields_of(en.item).iter().copied()).collect();
                self.kids.extend(kids);
            } else {
                self.push_item_kids(en.item);
            }
        }
        let kids = core::mem::take(&mut self.kids);
        // A root made here is never reused: what it depends on is the
        // whole text.
        let root = arena.node(kind, kind, 0, 0, &kids, u32::MAX / 4);
        self.kids = kids;
        root
    }

    /// Everything on version 0's stack into an error node under a root of
    /// the start rule's kind.
    fn give_up(&mut self, arena: &mut Arena) -> u32 {
        let mut items = Vec::new();
        let mut e = self.versions[0].top;
        while e != 0 && e != NONE { items.push(e); e = self.entries[e as usize].prev; }
        self.kids.clear();
        for &e in items.iter().rev() { let it = self.entries[e as usize].item; self.push_item_kids(it); }
        let kids = core::mem::take(&mut self.kids);
        let err = arena.node(ERROR, ERROR, 0, F_ERROR | F_EXTRA, &kids, 0);
        let kind = (self.lang.terminals + 1) as u16;
        arena.node(kind, kind, 0, 0, &[(err, 0)], u32::MAX / 4)
    }
}

/// Whether to report forks (`SYNTAX_FORKS` set): for tuning a grammar.
#[cfg(feature = "std")]
fn forks() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("SYNTAX_FORKS").is_some())
}

/// Whether to trace parses (`SYNTAX_TRACE` set): for debugging.
#[cfg(feature = "std")]
fn trace() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("SYNTAX_TRACE").is_some())
}

fn best_of(vs: &[Version]) -> usize {
    let mut b = 0;
    for i in 1..vs.len() { if vs[i].better(&vs[b]) { b = i; } }
    b
}
