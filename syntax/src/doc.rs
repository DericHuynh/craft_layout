//! A document: text, its tree, and the edits since the tree was made.
//!
//! [`Document::edit`] changes the text and notes the edit; any number of
//! edits may come before [`Document::reparse`], which parses again taking
//! every subtree the edits left alone (see `parser.rs` for why that tree
//! is exactly a fresh parse's) and returns what changed: the byte ranges
//! of new tokens, the nodes made and gone, and the root's children as
//! splices by place.

use crate::language::Language;
use crate::lexer::Token;
use crate::parser::{Lazy, Outcome, Parser, Reuse};
use crate::tree::*;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;
use core::ops::Range;

/// An edit not yet parsed: bytes `old` of the last parsed text are now
/// bytes `new` of the text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub old: Range<usize>,
    pub new: Range<usize>,
}

/// A change to a list by place, as a windowed list replays it: the item
/// at a place went out, or an item came in at one (each place as the list
/// is just then).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Splice<K> {
    Out(usize),
    In(usize, K),
}

/// What a reparse changed.
#[derive(Clone, Debug, Default)]
pub struct Changes {
    /// Bytes of the new text covered by tokens not reused, merged.
    pub ranges: Vec<Range<usize>>,
    /// Nodes made by the reparse (now in the tree).
    pub added: Vec<NodeId>,
    /// Nodes of the old tree gone.
    pub removed: Vec<NodeId>,
    /// The root's children, by place.
    pub top: Vec<Splice<NodeId>>,
    /// Subtrees taken whole.
    pub reused: usize,
    /// Error recoveries the parse made.
    pub recoveries: usize,
}

/// Text and its tree.
pub struct Document {
    text: String,
    tree: Tree,
    edits: Vec<Edit>,
}

impl Document {
    /// Parses `text`.
    pub fn parse(lang: Arc<Language>, text: impl Into<String>) -> Document {
        let text = text.into();
        let tree = parse_fresh(&lang, &text);
        Document { text, tree, edits: Vec::new() }
    }

    /// A document over a tree made elsewhere (a parallel parse).
    pub fn from_tree(text: String, tree: Tree) -> Document { Document { text, tree, edits: Vec::new() } }

    pub fn text(&self) -> &str { &self.text }
    pub fn tree(&self) -> &Tree { &self.tree }
    pub fn language(&self) -> &Arc<Language> { &self.tree.lang }
    /// The edits not yet parsed.
    pub fn pending(&self) -> &[Edit] { &self.edits }

    /// Replaces `range` of the text with `with` (byte offsets on char
    /// boundaries). The tree is stale until [`Document::reparse`].
    pub fn edit(&mut self, range: Range<usize>, with: &str) {
        let (s, e, n) = (range.start, range.end, with.len());
        self.text.replace_range(range, with);
        note_edit(&mut self.edits, s, e, n);
    }

    /// Parses again after edits, reusing what they left alone.
    pub fn reparse(&mut self) -> Changes {
        let edits = core::mem::take(&mut self.edits);
        let lang = self.tree.lang.clone();
        let old_root = self.tree.root;
        let arena = &mut self.tree.arena;
        arena.born.clear();
        let mut parser = Parser::new(&lang);
        let mut src = Lazy { lang: &lang, src: self.text.as_bytes() };
        let mut reuse = OldTree { edits: &edits, stack: vec![(old_root, 0, 0)], root: old_root };
        let root = match parser.run(arena, &mut src, &mut reuse, 0, 0, false) {
            Outcome::Done(r) => r,
            _ => unreachable!("a whole parse ends with a root"),
        };
        let mut changes = Changes { reused: parser.reused, recoveries: parser.recoveries, ..Changes::default() };
        // The root's children by place, before the old root goes.
        changes.top = splices(arena, old_root, root);
        settle(arena, root, Some(old_root), &mut changes);
        self.tree.root = root;
        changes
    }
}

/// A whole parse, on this thread.
pub(crate) fn parse_fresh(lang: &Arc<Language>, text: &str) -> Tree {
    let mut arena = Arena::default();
    let mut parser = Parser::new(lang);
    let mut src = Lazy { lang, src: text.as_bytes() };
    let root = match parser.run(&mut arena, &mut src, &mut crate::parser::NoReuse, 0, 0, false) {
        Outcome::Done(r) => r,
        _ => unreachable!("a whole parse ends with a root"),
    };
    // No old tree and no changes to report: free what the parse dropped,
    // and link the rest.
    arena.retain_reached(&[root]);
    arena.prelink(root);
    arena.born.clear();
    Tree { lang: lang.clone(), arena, root }
}

/// After a parse: links the new nodes (parents, offsets), frees what the
/// old tree no longer needs and what the parse made but dropped, and
/// fills `changes`.
pub(crate) fn settle(arena: &mut Arena, root: u32, old_root: Option<u32>, changes: &mut Changes) {
    arena.set_born_flags(true);
    let reached = arena.link(root);
    for &(s, at) in &reached {
        let r = *arena.rec(s);
        if r.flags & F_BORN == 0 { continue; }
        // Runs are hidden: not reported.
        if !r.is_run() { changes.added.push(arena.id(s)); }
        if r.nkids == 0 && r.size > 0 {
            let (a, b) = ((at + r.padding) as usize, (at + r.total()) as usize);
            match changes.ranges.last_mut() {
                Some(last) if last.end >= a => last.end = last.end.max(b),
                _ => changes.ranges.push(a..b),
            }
        }
    }
    if let Some(old) = old_root {
        let mut stack = vec![old];
        while let Some(s) = stack.pop() {
            let r = *arena.rec(s);
            if r.flags & (F_MARK | F_DEAD) != 0 { continue; }
            if !r.is_run() { changes.removed.push(arena.id(s)); }
            stack.extend_from_slice(arena.kids_of(s));
            arena.free_slot(s);
        }
    }
    for i in 0..arena.born.len() {
        let s = arena.born[i];
        let r = arena.rec(s);
        if r.flags & (F_MARK | F_DEAD) == 0 { arena.free_slot(s); }
    }
    for &(s, _) in &reached { arena.recs[s as usize].flags &= !F_MARK; }
    arena.set_born_flags(false);
    arena.born.clear();
    if arena.kid_garbage > 4096 && arena.kid_garbage > arena.kids.len() / 2 { arena.compact_kids(); }
}

/// The root's children (as the tree shows them), old against new, as
/// splices: the common start and end kept, the middle out and in. Runs
/// the two share are skipped whole (by their counts), so this costs the
/// runs and items an edit made, not the list's length.
fn splices(arena: &Arena, old: u32, new: u32) -> Vec<Splice<NodeId>> {
    let (n_old, n_new) = (arena.rec(old).count, arena.rec(new).count);
    let pre = common(arena, old, new, false);
    let post = common(arena, old, new, true).min(n_old - pre).min(n_new - pre);
    let mut out = Vec::new();
    for _ in pre..n_old - post { out.push(Splice::Out(pre as usize)); }
    let mut flat = Flat::from_index(arena, new, pre);
    for i in 0..n_new - post - pre {
        let Some((k, _)) = flat.next() else { break };
        out.push(Splice::In((pre + i) as usize, arena.id(k)));
    }
    out
}

/// How many children nodes `a` and `b` show alike, from their first (or,
/// `from_end`, their last): a walk of both through their runs, skipping
/// what they share.
fn common(arena: &Arena, a: u32, b: u32, from_end: bool) -> u32 {
    /// A walk's levels: (node or run, children done).
    type Walk = Vec<(u32, usize)>;
    let current = |w: &mut Walk| -> Option<u32> {
        loop {
            let &(s, i) = w.last()?;
            let kids = arena.kids_of(s);
            if i >= kids.len() { w.pop(); continue; }
            return Some(kids[if from_end { kids.len() - 1 - i } else { i }]);
        }
    };
    let step = |w: &mut Walk| { if let Some(top) = w.last_mut() { top.1 += 1; } };
    let (mut x, mut y): (Walk, Walk) = (vec![(a, 0)], vec![(b, 0)]);
    let mut n = 0;
    while let (Some(p), Some(q)) = (current(&mut x), current(&mut y)) {
        if p == q {
            n += arena.rec(p).shown();
            step(&mut x);
            step(&mut y);
            continue;
        }
        let (rp, rq) = (arena.rec(p), arena.rec(q));
        // Into the larger run, to meet the other side's pieces.
        if rp.is_run() && (!rq.is_run() || rp.count >= rq.count) {
            step(&mut x);
            x.push((p, 0));
        } else if rq.is_run() {
            step(&mut y);
            y.push((q, 0));
        } else {
            break;
        }
    }
    n
}

/// Notes an edit of the current text (`s..e` replaced by `n` bytes) in a
/// list of pending edits, merging it with those it overlaps or touches.
pub(crate) fn note_edit(edits: &mut Vec<Edit>, s: usize, e: usize, n: usize) {
    let grow = n as isize - (e - s) as isize;
    // Pending edits before, touching, after.
    let first = edits.partition_point(|x| x.new.end < s);
    let last = edits.partition_point(|x| x.new.start <= e);
    let delta_before: isize = edits[..first].iter().map(|x| x.new.len() as isize - x.old.len() as isize).sum();
    let merged = if first < last {
        let (f, l) = (&edits[first], &edits[last - 1]);
        let ns = s.min(f.new.start);
        let os = if s < f.new.start { (s as isize - delta_before) as usize } else { f.old.start };
        let ne_before = e.max(l.new.end);
        let oe = if e > l.new.end { l.old.end + (e - l.new.end) } else { l.old.end };
        Edit { old: os..oe, new: ns..(ne_before as isize + grow) as usize }
    } else {
        let os = (s as isize - delta_before) as usize;
        Edit { old: os..os + (e - s), new: s..s + n }
    };
    for x in &mut edits[last..] {
        x.new = (x.new.start as isize + grow) as usize..(x.new.end as isize + grow) as usize;
    }
    edits.splice(first..last, core::iter::once(merged));
}

/// The old tree as a reuse source: walked in order alongside the parse.
struct OldTree<'e> {
    edits: &'e [Edit],
    /// The path to the node at hand: (slot, old start of its padding,
    /// index among its parent's children).
    stack: Vec<(u32, u32, u32)>,
    root: u32,
}

impl OldTree<'_> {
    /// `at` (new text) in the old text, unless the edits made it.
    fn to_old(&self, at: usize) -> Option<usize> {
        let mut delta = 0isize;
        for e in self.edits {
            if at < e.new.start { break; }
            if at < e.new.end { return None; }
            delta += e.new.len() as isize - e.old.len() as isize;
        }
        Some((at as isize - delta) as usize)
    }

    /// Whether no edit touched old bytes `lo..hi`.
    fn clean(&self, lo: usize, hi: usize) -> bool {
        for e in self.edits {
            if e.old.start >= hi { break; }
            if e.old.is_empty() {
                if lo < e.old.start && e.old.start < hi { return false; }
            } else if e.old.start < hi && e.old.end > lo {
                return false;
            }
        }
        true
    }

    /// Moves to the next node in order (the next sibling, or an
    /// ancestor's): false at the end.
    fn next(&mut self, arena: &Arena) -> bool {
        while let Some((s, start, i)) = self.stack.pop() {
            let Some(&(p, _, _)) = self.stack.last() else { return false };
            let kids = arena.kids_of(p);
            if (i as usize + 1) < kids.len() {
                let total = arena.rec(s).total();
                self.stack.push((kids[i as usize + 1], start + total, i + 1));
                return true;
            }
        }
        false
    }

    fn valid(&self, arena: &Arena, s: u32, start: u32, state: u16, la: &Token) -> bool {
        let r = arena.rec(s);
        if r.nkids == 0 || r.size == 0 || r.state != state { return false; }
        if r.flags & (F_ERROR | F_MISSING | F_HAS_ERROR | F_FRAGILE | F_SPLIT | F_EXTRA) != 0 { return false; }
        if s == self.root { return false; }
        // An aliased node is renamed where a parent takes it, but not in an
        // error node: shown as it was, it might be wrong there.
        if r.kind != r.sym { return false; }
        let hi = start as usize + r.total() as usize + r.la as usize;
        if !self.clean(start as usize, hi) { return false; }
        let leaf = arena.rec(arena.first_leaf(s));
        // (By symbol: an aliased token shows as another kind.)
        leaf.sym == la.kind && leaf.padding == la.start - la.from && leaf.size == la.end - la.start
    }
}

impl Reuse for OldTree<'_> {
    fn take(&mut self, arena: &Arena, at: u32, state: u16, la: &Token) -> Option<u32> {
        let o = self.to_old(at as usize)? as u32;
        loop {
            let &(s, start, _) = self.stack.last()?;
            let r = arena.rec(s);
            let end = start + r.total();
            if end <= o {
                if !self.next(arena) { return None; }
                continue;
            }
            if start > o { return None; }
            if start < o {
                // Straddles: go down to the first child ending past `o`.
                if r.nkids == 0 {
                    if !self.next(arena) { return None; }
                    continue;
                }
                self.stack.push((arena.kids_of(s)[0], start, 0));
                continue;
            }
            // Starts at `o`: this node, else its first descendants.
            let mut x = s;
            loop {
                if self.valid(arena, x, start, state, la) { return Some(x); }
                let rx = arena.rec(x);
                if rx.nkids == 0 { return None; }
                x = arena.kids_of(x)[0];
            }
        }
    }

    fn leaf(&mut self, arena: &Arena, tok: &Token, state: u16, flags: u16) -> Option<u32> {
        let o = self.to_old(tok.from as usize)? as u32;
        loop {
            let &(s, start, _) = self.stack.last()?;
            let r = arena.rec(s);
            if start + r.total() <= o || (start < o && r.nkids == 0) {
                if !self.next(arena) { return None; }
                continue;
            }
            if start > o { return None; }
            if r.nkids > 0 {
                // Down to the first child, which starts at or before `o`.
                self.stack.push((arena.kids_of(s)[0], start, 0));
                continue;
            }
            // A leaf at `o`: the same token, lexed over unedited bytes.
            let same = r.kind == tok.kind && r.state == state && r.flags == flags && s != self.root
                && r.padding == tok.start - tok.from && r.size == tok.end - tok.start && r.la == tok.peek - tok.end;
            if !same || !self.clean(o as usize, (o + r.total() + r.la) as usize) { return None; }
            return Some(s);
        }
    }
}
