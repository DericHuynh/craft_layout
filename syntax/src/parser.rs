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
//!   that the parent takes in. A repeat (a hidden helper `A → A A | x`) is
//!   one list that grows in place.
//! - **Runs.** A long repeat's list is kept as a balanced tree: its items
//!   are grouped into hidden *runs* of [`RUN_WIDTH`] items, runs of that
//!   many runs into higher runs, and so on (a counter in base
//!   `RUN_WIDTH`). A run is a node of the repeat's symbol, so a reparse
//!   takes a run of the old tree whole where an `A` is on top: an edit in
//!   a list of n items reparses O(log n) runs, not n items (see
//!   [`Parser::join`] for why that is exact).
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
    /// The text.
    fn text(&self) -> &[u8];
}

/// Tokens lexed on demand.
pub(crate) struct Lazy<'a> {
    pub lang: &'a Language,
    pub src: &'a [u8],
}

impl Source for Lazy<'_> {
    #[inline]
    fn token(&mut self, at: u32) -> Token { self.lang.lexer.lex(self.src, at as usize) }
    fn text(&self) -> &[u8] { self.src }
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
    fn text(&self) -> &[u8] { self.src }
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
    /// Per list: its pieces, when it is a repeat's list that has been
    /// joined (`A → A A`); empty, the whole list is one item.
    pieces: Vec<Vec<Piece>>,
    free_lists: Vec<u32>,
    versions: Vec<Version>,
    /// Several versions this step: what is made is fragile, and lists are
    /// copied, not moved.
    multi: bool,
    /// Set while a token that may be split is tried, whole and then by its
    /// first part: reductions must leave the stacks and lists as they
    /// were, for the retry, or for recovery when both fail.
    keep_entries: bool,
    /// Whether a line break is in the lookahead's padding.
    la_newline: bool,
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

/// Items (or runs) a run groups: a list of fewer makes no run.
pub(crate) const RUN_WIDTH: usize = 16;

/// A piece of a repeat's list: an item (its nodes, with the extras after
/// it) or a run, from `at` in the list to the next piece.
#[derive(Clone, Copy, Debug)]
struct Piece {
    at: u32,
    /// 0 for an item, a run's height otherwise.
    height: u32,
    /// Its item ended (its `A` was reduced) while the parse had several
    /// versions or was recovering: a run over it is not reused.
    fragile: bool,
}

/// The most versions kept at once.
const MAX_VERSIONS: usize = 10;
/// The deepest pop an error recovery tries.
const MAX_POP: usize = 8;

impl<'l> Parser<'l> {
    pub fn new(lang: &'l Language) -> Parser<'l> {
        Parser { lang, entries: Vec::new(), lists: Vec::new(), lists_fragile: Vec::new(), pieces: Vec::new(), free_lists: Vec::new(), versions: Vec::new(), multi: false, keep_entries: false, la_newline: false, speculative: false, recovering: false, kids: Vec::new(), popped: Vec::new(), recoveries: 0, reused: 0 }
    }

    /// Parses from `at` in `state` (0 and the text's start for a whole
    /// parse; a guessed state for speculation, which ends where a
    /// reduction reaches below the start).
    pub fn run(&mut self, arena: &mut Arena, src: &mut dyn Source, reuse: &mut dyn Reuse, state: u16, at: u32, speculative: bool) -> Outcome {
        self.entries.clear();
        self.lists.clear();
        self.lists_fragile.clear();
        self.pieces.clear();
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
            self.la_newline = self.lang.lines && src.text()[la.from as usize..la.start as usize].contains(&b'\n');
            // A token that may be read again keeps the entries the first
            // reading would free.
            self.keep_entries = self.lang.splits[la.kind as usize].is_some() || self.may_reread(&la);
            let (mut ready, mut accepted, mut failed, mut below) = self.process(arena, &la);
            if ready.is_empty() && accepted.is_empty() && below.is_empty()
                && let Some((a, b, len, _)) = self.lang.splits[la.kind as usize]
            {
                // Read the token as two, if its first part fits.
                self.multi = self.versions.len() > 1;
                let first = Token { kind: a, from: la.from, start: la.start, end: la.start + len, peek: la.peek };
                let (r2, a2, f2, b2) = self.process(arena, &first);
                if !r2.is_empty() || !a2.is_empty() || !b2.is_empty() {
                    pending = Some(if b == ERROR { self.lang.lexer.lex(src.text(), first.end as usize) } else { Token { kind: b, from: first.end, start: first.end, end: la.end, peek: la.peek } });
                    la = first;
                    split = true;
                    (ready, accepted, failed, below) = (r2, a2, f2, b2);
                }
            }
            if self.keep_entries && ready.is_empty() && accepted.is_empty() && below.is_empty() && !self.lang.lexer.on_demand.is_empty() {
                // A token only the parser's state tells: scanned here.
                let tops: Vec<u16> = self.versions.iter().map(|v| self.entries[v.top as usize].state).collect();
                let wanted: Vec<u16> = self.lang.lexer.on_demand()
                    .filter(|&(sym, _)| tops.iter().any(|&s| !matches!(self.lang.tables.actions(s, sym), Actions::None)))
                    .map(|(_, i)| i).collect();
                for i in wanted {
                    let Some(tok) = self.lang.lexer.scan_as(src.text(), &la, i) else { continue };
                    self.multi = self.versions.len() > 1;
                    let (r2, a2, f2, b2) = self.process(arena, &tok);
                    if !r2.is_empty() || !a2.is_empty() || !b2.is_empty() {
                        la = tok;
                        (ready, accepted, failed, below) = (r2, a2, f2, b2);
                        break;
                    }
                }
            }
            // A second reading of the token, in versions of its own: the
            // token (a split one's last part), and those ready to shift it.
            let mut alt: Option<(Token, bool, Vec<(Version, Action)>)> = None;
            // A token the parser may split that fits whole, and in its parts
            // as well (`f<A<B>>(c)` is a call, or a shift between two
            // comparisons): the second reading takes every part at once.
            if self.keep_entries && !split && !ready.is_empty() && self.lang.splits[la.kind as usize].is_some_and(|s| s.3) {
                let base = self.versions.clone();
                let newline = self.la_newline;
                let mut rest = la;
                self.multi = true;
                while let Some((a, b, len, _)) = self.lang.splits[rest.kind as usize] {
                    let first = Token { kind: a, from: rest.from, start: rest.start, end: rest.start + len, peek: la.peek };
                    let (r, _, _, below) = self.process(arena, &first);
                    if self.speculative && !below.is_empty() { return Outcome::Abort; }
                    let Some((v, _)) = r.first() else { break };
                    let state = self.entries[v.top as usize].state;
                    let leaf = self.make_leaf(arena, &first, state, true);
                    self.versions.clear();
                    for (v, a) in r {
                        let Action::Shift(state) = a else { continue };
                        let top = self.push(Entry { state, extra: false, item: leaf, prev: v.top, end: first.end });
                        self.versions.push(Version { top, ..v });
                    }
                    self.la_newline = false;
                    rest = Token { kind: b, from: first.end, start: first.end, end: la.end, peek: la.peek };
                }
                if rest.start > la.start {
                    let (r, _, _, below) = self.process(arena, &rest);
                    if self.speculative && !below.is_empty() { return Outcome::Abort; }
                    if !r.is_empty() { alt = Some((rest, true, r)); }
                }
                self.la_newline = newline;
                self.versions = base;
            }
            // A keyword read as the word token: where nothing takes the
            // keyword, or (a contextual keyword) as a second reading.
            if self.keep_entries && let Some(word) = self.lang.word && self.lang.keywords.get(la.kind as usize).is_some_and(|&k| k != 0) {
                let w = Token { kind: word, ..la };
                if ready.is_empty() && accepted.is_empty() && below.is_empty() {
                    self.multi = self.versions.len() > 1;
                    let (r2, a2, f2, b2) = self.process(arena, &w);
                    if !r2.is_empty() || !a2.is_empty() || !b2.is_empty() {
                        la = w;
                        (ready, accepted, failed, below) = (r2, a2, f2, b2);
                    }
                } else if accepted.is_empty() && below.is_empty() {
                    // The versions to read the word: all, for a contextual
                    // keyword; else those the keyword fails (`=> void` in a
                    // type while an arrow function's body takes `void`).
                    let base = self.versions.clone();
                    let mut words = Vec::new();
                    if self.lang.keywords[la.kind as usize] == 2 {
                        words = base.clone();
                    } else if base.len() > 1 {
                        for &v in &base {
                            self.versions = alloc::vec![v];
                            let (r, a, _, b) = self.process(arena, &la);
                            if r.is_empty() && a.is_empty() && b.is_empty() { words.push(v); }
                        }
                    }
                    if !words.is_empty() {
                        self.versions = words;
                        self.multi = true;
                        let (r2, a2, _, b2) = self.process(arena, &w);
                        if !r2.is_empty() && a2.is_empty() && b2.is_empty() { alt = Some((w, split, r2)); }
                    }
                    self.versions = base;
                    self.multi = true;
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
            let mut alt_ready = match &mut alt { Some((_, _, r)) => core::mem::take(r), None => Vec::new() };
            self.versions = ready.iter().chain(&alt_ready).map(|(v, _)| *v).collect();
            if !skipped.is_empty() {
                // Tokens skipped before this one: an error node, as an
                // extra, after what the reductions made.
                self.flush_skipped(arena, &mut skipped, skipped_end);
                for (i, (v, _)) in ready.iter_mut().chain(alt_ready.iter_mut()).enumerate() { *v = self.versions[i]; }
            }
            if !alt_ready.is_empty() { self.multi = true; }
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
            let shifted = ready.iter().chain(&alt_ready).any(|(_, a)| matches!(a, Action::Shift(_)));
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
            if let Some((w, split, _)) = alt {
                // The other reading's leaf, for the versions that took it.
                let state = alt_ready.iter().find(|(_, a)| matches!(a, Action::Shift(_))).map_or(0, |(v, _)| self.entries[v.top as usize].state);
                let leaf = self.make_leaf(arena, &w, state, split);
                for (v, a) in alt_ready {
                    let (state, extra) = match a {
                        Action::Shift(s) => (s, false),
                        _ => (self.entries[v.top as usize].state, true),
                    };
                    if extra { arena.recs[leaf as usize].flags |= F_EXTRA; }
                    let top = self.push(Entry { state, extra, item: leaf, prev: v.top, end: w.end });
                    next.push(Version { top, ..v });
                }
            }
            self.versions = next;
            self.merge();
            // A comment does not end a recovery: what comes before the skipped
            // tokens may still be waiting for its reduction.
            if shifted { self.recovering = false; }
            at = la.end;
            la = match pending.take() { Some(p) => p, None => { split = false; src.token(at) } };
        }
    }

    /// Whether the token at `la` may get a second reading: an on-demand
    /// token, or a keyword's word, that some version's state takes.
    fn may_reread(&self, la: &Token) -> bool {
        let takes = |sym: Sym| self.versions.iter().any(|v| !matches!(self.lang.tables.actions(self.entries[v.top as usize].state, sym), Actions::None));
        if let Some(w) = self.lang.word && self.lang.keywords.get(la.kind as usize).is_some_and(|&k| k != 0) && takes(w) { return true; }
        self.lang.lexer.on_demand().any(|(sym, _)| takes(sym))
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
                    None => match self.lang.actions_here(self.entries[v.top as usize].state, la.kind, self.la_newline) {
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
            // The automatic semicolon only before a line break, a closer,
            // or the end.
            Action::Reduce(p) if self.lang.asi.is_some_and(|a| self.lang.prods[p as usize].lhs == a)
                && !self.la_newline && la.kind != END && !self.lang.asi_closers[la.kind as usize] => Step::Fail(v),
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
        if prod.merge { return self.join(arena, v, p, la); }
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
            // No longer a repeat's list (or a new item of one).
            self.pieces[li].clear();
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
                if !self.multi && !self.keep_entries { self.free_list(li); }
            } else {
                let mut k = en.item;
                let r = arena.rec(k);
                if r.flags & F_FRAGILE != 0 { fragile = true; }
                // A run is never shown, so never renamed.
                if !en.extra && !r.is_run() {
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
            let li = self.new_list();
            self.lists[li as usize].extend_from_slice(&self.kids);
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

    /// An empty list.
    fn new_list(&mut self) -> u32 {
        match self.free_lists.pop() {
            Some(li) => li,
            None => {
                self.lists.push(Vec::new());
                self.lists_fragile.push(false);
                self.pieces.push(Vec::new());
                (self.lists.len() - 1) as u32
            }
        }
    }

    /// Frees a list (emptied) for reuse.
    fn free_list(&mut self, li: usize) {
        self.lists[li].clear();
        self.pieces[li].clear();
        self.lists_fragile[li] = false;
        self.free_lists.push(li as u32);
    }

    /// The pieces of an `A`'s item on the stack: a list (its pieces, or
    /// one item) or a run pushed whole.
    fn pieces_of(&self, arena: &Arena, item: u32) -> (Vec<(u32, u16)>, Vec<Piece>) {
        if item & LIST != 0 {
            let li = (item & !LIST) as usize;
            let list = self.lists[li].clone();
            let pieces = if !self.pieces[li].is_empty() {
                self.pieces[li].clone()
            } else if list.is_empty() {
                Vec::new()
            } else {
                vec![Piece { at: 0, height: 0, fragile: self.lists_fragile[li] }]
            };
            (list, pieces)
        } else {
            let r = arena.rec(item);
            (vec![(item, 0)], vec![Piece { at: 0, height: r.height(), fragile: r.flags & F_FRAGILE != 0 }])
        }
    }

    /// Reduces a repeat's `A → A A` on version `v`: the right `A` (an
    /// item's list, or a run of an old tree pushed whole) joins the left
    /// one's list as a piece, and full groups of pieces become runs.
    ///
    /// **The counter.** The pieces of a list have heights that never
    /// increase along it, and there are fewer than [`RUN_WIDTH`] of each
    /// height but the last (which may hold `RUN_WIDTH`, waiting). Before a
    /// piece joins, the waiting group becomes a run one higher (and so on
    /// up, as a counter carries). A piece higher than the last first takes
    /// the lower pieces before it into a run of its own height. A fresh
    /// parse so makes runs of exactly `RUN_WIDTH` items, `RUN_WIDTH` runs,
    /// …; a reparse joins the old tree's runs with new items and stays
    /// balanced (a height is only made by a full group).
    ///
    /// **Why a run is reused exactly.** Every item of a repeat after the
    /// first is parsed from the state `S` an `A` on top leaves (all
    /// transitions into a state are on one symbol, so its top is an `A`),
    /// and after each item `A A → A` brings the stack back to `S`: an item
    /// never looks below the `A`. So the items of a run, parsed again from
    /// `S` over the same tokens and lookahead, end in the same places and
    /// leave `S` with an `A` on top, as pushing the run does (its goto
    /// from `S` is the `A A` state, as after an item). A run is made with
    /// the state its first item began in, and reach to the first token
    /// after it (which ended its last item), and is reused only where
    /// those hold: the rule for any node (see `doc.rs`).
    ///
    /// **Extras** between the two join the left's last item (a run never
    /// starts with one, so runs start where a reparse can take them).
    fn join(&mut self, arena: &mut Arena, v: Version, p: u32, _la: &Token) -> Option<Result<Version, Version>> {
        let lang = self.lang;
        let prod = &lang.prods[p as usize];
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
        while count < 2 {
            if e == 0 { return None; }
            let en = self.entries[e as usize];
            self.popped.push(e);
            if !en.extra { count += 1; }
            e = en.prev;
        }
        let below = e;
        let goto = lang.tables.goto(self.entries[below as usize].state, prod.lhs);
        if goto == u16::MAX { return Some(Err(v)); }
        let left = self.entries[*self.popped.last().unwrap() as usize];
        let right = self.entries[self.popped[trailing] as usize];
        // Where the right `A` starts: the end of what is below it.
        let right_start = self.entries[self.popped[trailing + 1] as usize].end;
        let moving = !self.multi && !self.keep_entries;
        let now_fragile = self.multi || self.recovering;

        // The left list: taken over in place with one version, else copied.
        let (li, mut list, mut pieces) = if moving && left.item & LIST != 0 {
            let li = (left.item & !LIST) as usize;
            let list = core::mem::take(&mut self.lists[li]);
            let mut pieces = core::mem::take(&mut self.pieces[li]);
            if pieces.is_empty() && !list.is_empty() { pieces.push(Piece { at: 0, height: 0, fragile: self.lists_fragile[li] }); }
            (li, list, pieces)
        } else {
            let li = self.new_list() as usize;
            let (list, pieces) = self.pieces_of(arena, left.item);
            (li, list, pieces)
        };
        let mut fragile = self.lists_fragile[li] || now_fragile || left.item & LIST != 0 && self.lists_fragile[(left.item & !LIST) as usize];
        // The extras between: the end of the left's last item.
        for i in (trailing + 1..self.popped.len() - 1).rev() {
            let x = self.entries[self.popped[i] as usize];
            if pieces.last().is_none_or(|p| p.height != 0) { pieces.push(Piece { at: list.len() as u32, height: 0, fragile: now_fragile }); }
            if now_fragile { pieces.last_mut().unwrap().fragile = true; }
            list.push((x.item, 0));
        }
        // The right piece.
        let (right_kids, right_height, right_fragile) = if right.item & LIST != 0 {
            let ri = (right.item & !LIST) as usize;
            let (k, ps) = self.pieces_of(arena, right.item);
            let h = ps.iter().map(|p| p.height).max().unwrap_or(0);
            let f = self.lists_fragile[ri] || now_fragile;
            if moving { self.free_list(ri); }
            // A joined list on the right (not made by this parser's
            // reductions, which join left first): its pieces as runs.
            if ps.len() > 1 { (k, h, f) } else { (k, 0, f) }
        } else {
            let r = arena.rec(right.item);
            (vec![(right.item, 0)], r.height(), r.flags & F_FRAGILE != 0 || now_fragile)
        };
        fragile |= right_fragile;
        // The runs made now end where the right begins; their last item
        // ended on the right's first token.
        let first = right_kids.first().map(|&(k, _)| arena.rec(arena.first_leaf(k)));
        let next_peek = first.map_or(right_start, |r| right_start + r.padding + r.size + r.la);
        self.seal(arena, prod.lhs, &mut list, &mut pieces, right_start, next_peek);
        if pieces.last().is_some_and(|p| p.height < right_height) {
            // Lower pieces before a higher one: one run of its height.
            let g = pieces.iter().rposition(|p| p.height >= right_height).map_or(0, |i| i + 1);
            self.make_run(arena, prod.lhs, &mut list, &mut pieces, g, right_height, right_start, next_peek);
            self.seal(arena, prod.lhs, &mut list, &mut pieces, right_start, next_peek);
        }
        pieces.push(Piece { at: list.len() as u32, height: right_height, fragile: right_fragile });
        list.extend_from_slice(&right_kids);
        self.lists[li] = list;
        self.pieces[li] = pieces;
        self.lists_fragile[li] = fragile;
        let item = li as u32 | LIST;
        if moving && self.versions.len() <= 1 && v.top as usize == self.entries.len() - 1 && self.contiguous(v.top, below) {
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

    /// Makes the waiting group (the last `RUN_WIDTH` pieces of one height)
    /// a run one higher, and so on up.
    fn seal(&mut self, arena: &mut Arena, sym: Sym, list: &mut Vec<(u32, u16)>, pieces: &mut Vec<Piece>, end: u32, next_peek: u32) {
        while let Some(last) = pieces.last() {
            let h = last.height;
            let g = pieces.iter().rposition(|p| p.height != h).map_or(0, |i| i + 1);
            if pieces.len() - g < RUN_WIDTH { break; }
            self.make_run(arena, sym, list, pieces, g, h + 1, end, next_peek);
        }
    }

    /// Replaces the pieces from `g` on (they end at `end`) by one run of
    /// `height`.
    #[allow(clippy::too_many_arguments)]
    fn make_run(&mut self, arena: &mut Arena, sym: Sym, list: &mut Vec<(u32, u16)>, pieces: &mut Vec<Piece>, g: usize, height: u32, end: u32, next_peek: u32) {
        let at = pieces[g].at as usize;
        let fragile = pieces[g..].iter().any(|p| p.fragile);
        let kids = &list[at..];
        // How far past its end the parse of it looked.
        let mut dep = next_peek;
        let mut kid_end = end;
        for &(k, _) in kids.iter().rev() {
            let r = arena.rec(k);
            dep = dep.max(kid_end + r.la);
            kid_end -= r.total();
        }
        let state = arena.rec(kids[0].0).state;
        let run = arena.run(sym, state, fragile, kids, dep.saturating_sub(end), height);
        list.truncate(at);
        list.push((run, 0));
        pieces.truncate(g);
        pieces.push(Piece { at: at as u32, height, fragile });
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
            match self.lang.actions_here(s, tok, self.la_newline).first()? {
                Action::Shift(x) => return Some(x),
                Action::ShiftExtra => return Some(s),
                Action::Accept => return Some(u16::MAX),
                Action::Reduce(p) => {
                    let prod = &self.lang.prods[p as usize];
                    // As `apply` would: no automatic semicolon on one line.
                    if self.lang.asi == Some(prod.lhs) && !self.la_newline && tok != END && !self.lang.asi_closers[tok as usize] { return None; }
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
