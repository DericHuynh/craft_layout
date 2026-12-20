//! Concrete syntax trees, in an arena of node records.
//!
//! A node is a slot of the arena; its [`NodeId`] is the slot and the
//! slot's generation, so an id names one node for as long as it lives and
//! never another (a freed slot's next node has a new generation). A node
//! never changes after it is made: a reparse that reuses a subtree keeps
//! its nodes and their ids, and makes new nodes only where the text
//! changed. That is what lets families keyed by node id (query matches,
//! highlight spans, diff rows) run again only for new nodes.
//!
//! Positions are relative: a node holds its padding (whitespace before
//! it) and size, and its offset in its parent. A reused subtree keeps
//! every record but its root's offset; absolute positions are summed on
//! the way down (or up, through parents: O(depth)).

use crate::language::Language;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::fmt::Write;
use core::ops::Range;

/// A node's identity: its slot and the slot's generation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeId(pub u64);

impl NodeId {
    pub(crate) fn new(slot: u32, generation: u32) -> NodeId { NodeId(((generation as u64) << 32) | slot as u64) }
    /// The arena slot.
    pub fn slot(self) -> u32 { self.0 as u32 }
    /// The slot's generation.
    pub fn generation(self) -> u32 { (self.0 >> 32) as u32 }
}

pub(crate) const NONE: u32 = u32::MAX;

/// An error node, or an unknown token.
pub(crate) const F_ERROR: u16 = 1;
/// A token the parser put in where one was missing (no bytes).
pub(crate) const F_MISSING: u16 = 2;
/// An extra: a comment, or an error node outside the grammar's shape.
pub(crate) const F_EXTRA: u16 = 4;
/// Made while the parse had several versions: not reused (another
/// version's choices may have shaped it).
pub(crate) const F_FRAGILE: u16 = 8;
/// An error or missing token in the subtree.
pub(crate) const F_HAS_ERROR: u16 = 16;
/// Ends inside a token the parser split: not reused.
pub(crate) const F_SPLIT: u16 = 32;
/// Free (its slot on the free list).
pub(crate) const F_DEAD: u16 = 64;
/// Reached by the walk after a parse (cleared after).
pub(crate) const F_MARK: u16 = 128;
/// A run: a hidden node over consecutive items of a repeat, made so a
/// long list is a balanced tree a reparse reuses in large pieces. Runs
/// never show: the public API walks through them to their children.
pub(crate) const F_RUN: u16 = 512;
/// A run's height (items are 0, a run over items 1, …) is kept in the
/// flags' top bits.
const HEIGHT_SHIFT: u16 = 11;
/// The greatest height a run records.
pub(crate) const MAX_HEIGHT: u32 = 31;

/// A node record.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Rec {
    /// What it shows as (its symbol, or an alias).
    pub kind: u16,
    /// Its grammar symbol (what the parser shifts it as when reused).
    pub sym: u16,
    /// The parse state below it: where it may be reused.
    pub state: u16,
    pub flags: u16,
    /// Whitespace before its first token.
    pub padding: u32,
    /// Its bytes after the padding.
    pub size: u32,
    /// How many bytes past its end its parse looked at.
    pub la: u32,
    /// Its children: `kids[kids..kids + nkids]`.
    pub kids: u32,
    pub nkids: u32,
    pub parent: u32,
    /// Its padding's start, from its parent's padding's start.
    pub offset: u32,
    pub generation: u32,
    /// How many children it shows: its children, with each run among
    /// them counted as the children it holds.
    pub count: u32,
}

impl Rec {
    #[inline]
    pub fn total(&self) -> u32 { self.padding + self.size }
    /// A run (hidden; see [`F_RUN`]).
    #[inline]
    pub fn is_run(&self) -> bool { self.flags & F_RUN != 0 }
    /// A run's height (0 for any other node).
    #[inline]
    pub fn height(&self) -> u32 { if self.is_run() { (self.flags >> HEIGHT_SHIFT) as u32 } else { 0 } }
    /// How many children this node stands for in its parent's list: a
    /// run its count, any other node one.
    #[inline]
    pub fn shown(&self) -> u32 { if self.is_run() { self.count } else { 1 } }
}

/// Node records, children lists and a free list.
#[derive(Clone, Default)]
pub(crate) struct Arena {
    pub recs: Vec<Rec>,
    pub kids: Vec<u32>,
    pub fields: Vec<u16>,
    pub free: Vec<u32>,
    /// Slots made since `born` was last cleared (a parse's new nodes).
    pub born: Vec<u32>,
    /// Children entries no live node points at.
    pub kid_garbage: usize,
}

impl Arena {
    #[inline]
    pub fn rec(&self, s: u32) -> &Rec { &self.recs[s as usize] }

    fn alloc(&mut self, r: Rec) -> u32 {
        let s = match self.free.pop() {
            Some(s) => {
                let generation = self.recs[s as usize].generation;
                self.recs[s as usize] = Rec { generation, ..r };
                s
            }
            None => {
                self.recs.push(r);
                (self.recs.len() - 1) as u32
            }
        };
        self.born.push(s);
        s
    }

    /// A leaf.
    pub fn leaf(&mut self, kind: u16, state: u16, flags: u16, padding: u32, size: u32, la: u32) -> u32 {
        self.alloc(Rec { kind, sym: kind, state, flags, padding, size, la, kids: 0, nkids: 0, parent: NONE, offset: 0, generation: 0, count: 0 })
    }

    /// A node over `kids` (with their fields), its dependency reaching
    /// `dep_end - end` bytes past its end, where `end` is the absolute end
    /// of its last child.
    pub fn node(&mut self, kind: u16, sym: u16, state: u16, flags: u16, kids: &[(u32, u16)], la: u32) -> u32 {
        let at = self.kids.len() as u32;
        let mut total = 0u32;
        let mut count = 0u32;
        let mut f = flags;
        for &(k, field) in kids {
            let r = &self.recs[k as usize];
            total += r.total();
            count = count.saturating_add(r.shown());
            if r.flags & (F_ERROR | F_MISSING | F_HAS_ERROR) != 0 { f |= F_HAS_ERROR; }
            // Made, in part, while the parse had several versions: not
            // reused.
            f |= r.flags & F_FRAGILE;
            self.kids.push(k);
            self.fields.push(field);
        }
        let padding = kids.first().map_or(0, |&(k, _)| self.recs[k as usize].padding);
        if let Some(&(last, _)) = kids.last() && self.recs[last as usize].flags & F_SPLIT != 0 { f |= F_SPLIT; }
        self.alloc(Rec { kind, sym, state, flags: f, padding, size: total - padding, la, kids: at, nkids: kids.len() as u32, parent: NONE, offset: 0, generation: 0, count })
    }

    /// A run of height `height` over `kids` (items, or runs of lower
    /// height), of repeat symbol `sym`, its first item begun in `state`.
    pub fn run(&mut self, sym: u16, state: u16, fragile: bool, kids: &[(u32, u16)], la: u32, height: u32) -> u32 {
        let flags = F_RUN | ((height.min(MAX_HEIGHT) as u16) << HEIGHT_SHIFT) | if fragile { F_FRAGILE } else { 0 };
        self.node(sym, sym, state, flags, kids, la)
    }

    /// The same node shown as another kind (an alias): a new node with the
    /// same children.
    pub fn renamed(&mut self, s: u32, kind: u16) -> u32 {
        let r = self.recs[s as usize];
        let (at, n) = (r.kids as usize, r.nkids as usize);
        let new_at = self.kids.len() as u32;
        self.kids.extend_from_within(at..at + n);
        self.fields.extend_from_within(at..at + n);
        self.alloc(Rec { kind, kids: new_at, parent: NONE, offset: 0, ..r })
    }

    #[inline]
    pub fn kids_of(&self, s: u32) -> &[u32] {
        let r = &self.recs[s as usize];
        &self.kids[r.kids as usize..(r.kids + r.nkids) as usize]
    }
    #[inline]
    pub fn fields_of(&self, s: u32) -> &[u16] {
        let r = &self.recs[s as usize];
        &self.fields[r.kids as usize..(r.kids + r.nkids) as usize]
    }

    pub fn id(&self, s: u32) -> NodeId { NodeId::new(s, self.recs[s as usize].generation) }

    /// The slot of `id` if it is alive.
    pub fn live(&self, id: NodeId) -> Option<u32> {
        let r = self.recs.get(id.slot() as usize)?;
        (r.generation == id.generation() && r.flags & F_DEAD == 0).then_some(id.slot())
    }

    /// Frees a slot: a new generation, on the free list.
    pub fn free_slot(&mut self, s: u32) {
        let r = &mut self.recs[s as usize];
        debug_assert!(r.flags & F_DEAD == 0);
        self.kid_garbage += r.nkids as usize;
        r.flags = F_DEAD;
        r.generation = r.generation.wrapping_add(1);
        r.nkids = 0;
        self.free.push(s);
    }

    /// The first leaf under `s` (`s` itself if a leaf).
    pub fn first_leaf(&self, mut s: u32) -> u32 {
        loop {
            let r = &self.recs[s as usize];
            if r.nkids == 0 { return s; }
            s = self.kids[r.kids as usize];
        }
    }

    /// Sets each child's parent and offset under the nodes made since
    /// `born` was cleared that `root` reaches, marking them; returns them
    /// with their absolute padding starts, in document order.
    pub fn link(&mut self, root: u32) -> Vec<(u32, u32)> {
        let mut reached = Vec::new();
        let mut stack = alloc::vec![(root, 0u32)];
        self.recs[root as usize].parent = NONE;
        self.recs[root as usize].offset = 0;
        while let Some((s, at)) = stack.pop() {
            let r = self.recs[s as usize];
            if r.flags & F_MARK != 0 { continue; }
            self.recs[s as usize].flags |= F_MARK;
            reached.push((s, at));
            if !self.is_born(s) { continue; }
            let mut off = 0u32;
            let start = stack.len();
            for i in 0..r.nkids {
                let k = self.kids[(r.kids + i) as usize];
                let kr = &mut self.recs[k as usize];
                kr.parent = s;
                kr.offset = off;
                off += kr.total();
                stack.push((k, at + kr.offset));
            }
            stack[start..].reverse();
        }
        reached
    }

    /// Whether `s` was made since `born` was cleared (`born_flag` marks
    /// them while a parse is linked).
    #[inline]
    fn is_born(&self, s: u32) -> bool { self.recs[s as usize].flags & F_BORN != 0 }

    pub fn set_born_flags(&mut self, on: bool) {
        for i in 0..self.born.len() {
            let s = self.born[i] as usize;
            if on { self.recs[s].flags |= F_BORN } else { self.recs[s].flags &= !F_BORN }
        }
    }

    /// Copies the children lists of live nodes into fresh vectors,
    /// dropping garbage.
    pub fn compact_kids(&mut self) {
        let live = self.kids.len() - self.kid_garbage;
        let mut kids = Vec::with_capacity(live);
        let mut fields = Vec::with_capacity(live);
        for r in &mut self.recs {
            if r.flags & F_DEAD != 0 { continue; }
            let (at, n) = (r.kids as usize, r.nkids as usize);
            let new_at = kids.len() as u32;
            kids.extend_from_slice(&self.kids[at..at + n]);
            fields.extend_from_slice(&self.fields[at..at + n]);
            r.kids = new_at;
        }
        self.kids = kids;
        self.fields = fields;
        self.kid_garbage = 0;
    }

    /// Sets the parent and offset of every node under `root` (not of
    /// `root`): a subtree linked apart, on the thread that made it.
    pub fn prelink(&mut self, root: u32) {
        let mut stack = alloc::vec![root];
        while let Some(s) = stack.pop() {
            let r = self.recs[s as usize];
            let mut off = 0u32;
            for i in 0..r.nkids {
                let k = self.kids[(r.kids + i) as usize];
                let kr = &mut self.recs[k as usize];
                kr.parent = s;
                kr.offset = off;
                off += kr.total();
                if kr.nkids > 0 { stack.push(k); }
            }
        }
    }

    /// Frees every node `roots` do not reach.
    pub fn retain_reached(&mut self, roots: &[u32]) {
        let mut stack: Vec<u32> = roots.to_vec();
        while let Some(s) = stack.pop() {
            let r = &mut self.recs[s as usize];
            if r.flags & F_MARK != 0 { continue; }
            r.flags |= F_MARK;
            let (at, n) = (r.kids as usize, r.nkids as usize);
            stack.extend_from_slice(&self.kids[at..at + n]);
        }
        for s in 0..self.recs.len() as u32 {
            let f = self.recs[s as usize].flags;
            if f & F_MARK != 0 { self.recs[s as usize].flags &= !F_MARK } else if f & F_DEAD == 0 { self.free_slot(s) }
        }
    }

    /// Frees `root` and every node under it.
    pub fn free_tree(&mut self, root: u32) {
        let mut stack = alloc::vec![root];
        while let Some(s) = stack.pop() {
            if self.recs[s as usize].flags & F_DEAD != 0 { continue; }
            stack.extend_from_slice(self.kids_of(s));
            self.free_slot(s);
        }
    }

    /// How many live nodes.
    pub fn live_count(&self) -> usize { self.recs.len() - self.free.len() }
}

/// Made by the parse being linked (cleared after).
pub(crate) const F_BORN: u16 = 256;

/// A parsed text's tree.
#[derive(Clone)]
pub struct Tree {
    pub(crate) lang: Arc<Language>,
    pub(crate) arena: Arena,
    pub(crate) root: u32,
}

/// A node, with its position: a view into a tree.
#[derive(Clone, Copy)]
pub struct Node<'t> {
    pub(crate) tree: &'t Tree,
    pub(crate) slot: u32,
    /// Where its padding starts.
    pub(crate) at: u32,
}

impl Tree {
    /// The root node.
    pub fn root(&self) -> Node<'_> { Node { tree: self, slot: self.root, at: 0 } }
    /// The grammar.
    pub fn language(&self) -> &Arc<Language> { &self.lang }
    /// A live node by id, with its position (found through its parents).
    /// Runs are not nodes of the tree as it shows: none for their ids.
    pub fn node(&self, id: NodeId) -> Option<Node<'_>> {
        let s = self.arena.live(id)?;
        if self.arena.rec(s).is_run() { return None; }
        let mut at = 0u32;
        let mut x = s;
        while x != self.root {
            let r = self.arena.rec(x);
            if r.parent == NONE { return None; }
            at += r.offset;
            x = r.parent;
        }
        Some(Node { tree: self, slot: s, at })
    }
    /// How many nodes the tree's arena holds.
    pub fn node_count(&self) -> usize { self.arena.live_count() }

    /// The tree as an S-expression: every node, named or not, with its
    /// byte range (what the parse oracles compare).
    pub fn to_sexp(&self) -> String {
        let mut out = String::new();
        self.root().write_sexp(&mut out, true);
        out
    }

    /// Named nodes only, tree-sitter's form: `(object (pair key: (string) ...))`.
    pub fn to_named_sexp(&self) -> String {
        let mut out = String::new();
        self.root().write_sexp(&mut out, false);
        out
    }

    /// Whether any node is an error or a missing token.
    pub fn has_error(&self) -> bool {
        let r = self.arena.rec(self.root);
        r.flags & (F_ERROR | F_MISSING | F_HAS_ERROR) != 0
    }

    /// How the tree is kept, for tests and tuning: the root's children in
    /// the arena (runs counted as one), the deepest nesting of runs, and
    /// how many runs.
    #[doc(hidden)]
    pub fn shape(&self) -> (usize, usize, usize) {
        let a = &self.arena;
        let (mut deepest, mut runs) = (0, 0);
        let mut stack = alloc::vec![(self.root, 0usize)];
        while let Some((s, d)) = stack.pop() {
            let r = a.rec(s);
            let d = if r.is_run() { runs += 1; d + 1 } else { 0 };
            deepest = deepest.max(d);
            for &k in a.kids_of(s) { stack.push((k, d)); }
        }
        (a.kids_of(self.root).len(), deepest, runs)
    }

    /// The leaves in order (what a token-level diff compares).
    pub fn leaves(&self) -> Leaves<'_> {
        Leaves { tree: self, stack: alloc::vec![(self.root, 0)] }
    }
}

/// The leaves of a tree, in order.
pub struct Leaves<'t> {
    tree: &'t Tree,
    stack: Vec<(u32, u32)>,
}

impl<'t> Iterator for Leaves<'t> {
    type Item = Node<'t>;
    fn next(&mut self) -> Option<Node<'t>> {
        while let Some((s, at)) = self.stack.pop() {
            let a = &self.tree.arena;
            let r = a.rec(s);
            if r.nkids == 0 { return Some(Node { tree: self.tree, slot: s, at }); }
            let kids = a.kids_of(s);
            let mut offs: Vec<u32> = Vec::with_capacity(kids.len());
            let mut o = at;
            for &k in kids { offs.push(o); o += a.rec(k).total(); }
            for (i, &k) in kids.iter().enumerate().rev() { self.stack.push((k, offs[i])); }
        }
        None
    }
}

impl<'t> Node<'t> {
    #[inline]
    fn rec(&self) -> &'t Rec { self.tree.arena.rec(self.slot) }
    /// Its id: the same for as long as the node lives.
    pub fn id(&self) -> NodeId { self.tree.arena.id(self.slot) }
    /// Its kind's number.
    pub fn kind_id(&self) -> u16 { self.rec().kind }
    /// Its kind's name.
    pub fn kind(&self) -> &'t str { self.tree.lang.kind_name(self.rec().kind) }
    /// A named node (a rule or named token), not a literal.
    pub fn is_named(&self) -> bool { self.tree.lang.is_named(self.rec().kind) }
    /// An error node or unknown token.
    pub fn is_error(&self) -> bool { self.rec().flags & F_ERROR != 0 }
    /// A token put in where one was missing.
    pub fn is_missing(&self) -> bool { self.rec().flags & F_MISSING != 0 }
    /// A comment or other extra.
    pub fn is_extra(&self) -> bool { self.rec().flags & F_EXTRA != 0 }
    /// An error or missing token in it.
    pub fn has_error(&self) -> bool { self.rec().flags & (F_ERROR | F_MISSING | F_HAS_ERROR) != 0 }
    /// Its bytes (padding excluded).
    pub fn range(&self) -> Range<usize> {
        let r = self.rec();
        let s = (self.at + r.padding) as usize;
        s..s + r.size as usize
    }
    pub fn start(&self) -> usize { (self.at + self.rec().padding) as usize }
    pub fn end(&self) -> usize { (self.at + self.rec().total()) as usize }
    /// How many children.
    pub fn child_count(&self) -> usize { self.rec().count as usize }
    /// Its children, with their fields.
    pub fn children(&self) -> Children<'t> {
        Children { tree: self.tree, flat: Flat::new(&self.tree.arena, self.slot), at: self.at }
    }
    /// Its children from the first that ends past byte `at` (its padding
    /// counted as its own), found by binary search over the children's
    /// offsets (and down through runs): for walking down to a byte range
    /// without visiting the children before it.
    pub fn children_from(&self, at: usize) -> Children<'t> {
        let (flat, start) = Flat::from_byte(&self.tree.arena, self.slot, self.at, at);
        Children { tree: self.tree, flat, at: start }
    }
    /// Its named children.
    pub fn named_children(&self) -> impl Iterator<Item = Node<'t>> { self.children().map(|(n, _)| n).filter(|n| n.is_named()) }
    /// Its first child under `field`.
    pub fn child_by_field(&self, field: &str) -> Option<Node<'t>> {
        let f = self.tree.lang.field_id(field)?;
        self.children().find(|(_, g)| *g == f).map(|(n, _)| n)
    }
    /// Its parent (none at the root): the nearest node above it that is
    /// not a run.
    pub fn parent(&self) -> Option<Node<'t>> {
        if self.slot == self.tree.root { return None; }
        let a = &self.tree.arena;
        let mut r = self.rec();
        let mut at = self.at;
        loop {
            if r.parent == NONE { return None; }
            at -= r.offset;
            let p = a.rec(r.parent);
            if !p.is_run() { return Some(Node { tree: self.tree, slot: r.parent, at }); }
            r = p;
        }
    }
    /// The kinds from the root down to it (a diff's node path).
    pub fn path(&self) -> Vec<u16> {
        let mut out = Vec::new();
        let mut n = Some(*self);
        while let Some(x) = n { out.push(x.kind_id()); n = x.parent(); }
        out.reverse();
        out
    }
    /// The text it covers, out of the document's text.
    pub fn text<'s>(&self, src: &'s str) -> &'s str { &src[self.range()] }

    fn write_sexp(&self, out: &mut String, all: bool) {
        let named = self.is_named();
        if self.is_missing() {
            let _ = write!(out, "(MISSING {})", self.kind());
            return;
        }
        if all {
            let r = self.range();
            if self.child_count() == 0 {
                let _ = write!(out, "({:?} {}..{})", self.kind(), r.start, r.end);
                return;
            }
            let _ = write!(out, "({} {}..{}", self.kind(), r.start, r.end);
        } else {
            if !named { return; }
            let _ = write!(out, "({}", self.kind());
        }
        for (c, f) in self.children() {
            if !all && !c.is_named() && !c.is_missing() { continue; }
            out.push(' ');
            if let Some(name) = self.tree.lang.field_name(f) { let _ = write!(out, "{name}: "); }
            c.write_sexp(out, all);
        }
        out.push(')');
    }
}

impl core::fmt::Debug for Node<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{} {:?}", self.kind(), self.range())
    }
}

/// A node's children with their field numbers.
pub struct Children<'t> {
    tree: &'t Tree,
    flat: Flat<'t>,
    /// Where the next child's padding starts.
    at: u32,
}

impl<'t> Iterator for Children<'t> {
    type Item = (Node<'t>, u16);
    fn next(&mut self) -> Option<(Node<'t>, u16)> {
        let (k, f) = self.flat.next()?;
        let n = Node { tree: self.tree, slot: k, at: self.at };
        self.at += self.tree.arena.rec(k).total();
        Some((n, f))
    }
}

/// One level of a walk through a node's children: the node or run whose
/// children are walked, the next one's index, and the field its parent
/// gave the run (its children without a field of their own take it).
#[derive(Clone, Copy, Default)]
struct Frame {
    slot: u32,
    i: u32,
    field: u16,
}

/// Levels kept in place; deeper walks (runs nested past this) spill.
const FRAMES: usize = 8;

/// The children of a node as it shows them: its children in the arena,
/// with every run among them replaced by the run's children.
#[derive(Clone)]
pub(crate) struct Flat<'a> {
    arena: &'a Arena,
    frames: [Frame; FRAMES],
    depth: usize,
    spill: Vec<Frame>,
}

impl<'a> Flat<'a> {
    pub fn new(arena: &'a Arena, slot: u32) -> Flat<'a> {
        let mut f = Flat { arena, frames: [Frame::default(); FRAMES], depth: 0, spill: Vec::new() };
        f.push(Frame { slot, i: 0, field: 0 });
        f
    }

    fn push(&mut self, fr: Frame) {
        if self.depth < FRAMES { self.frames[self.depth] = fr } else { self.spill.push(fr) }
        self.depth += 1;
    }
    fn pop(&mut self) {
        self.depth -= 1;
        if self.depth >= FRAMES { self.spill.pop(); }
    }
    fn top(&mut self) -> &mut Frame {
        if self.depth > FRAMES { self.spill.last_mut().unwrap() } else { &mut self.frames[self.depth - 1] }
    }

    /// The walk of `slot`'s children from the first that ends past byte
    /// `at`, where `slot`'s padding starts at `start`; also where that
    /// child's padding starts.
    pub fn from_byte(arena: &'a Arena, slot: u32, start: u32, at: usize) -> (Flat<'a>, u32) {
        let mut f = Flat { arena, frames: [Frame::default(); FRAMES], depth: 0, spill: Vec::new() };
        let (mut s, mut base, mut field) = (slot, start, 0u16);
        loop {
            let kids = arena.kids_of(s);
            let fields = arena.fields_of(s);
            let i = kids.partition_point(|&k| {
                let r = arena.rec(k);
                (base + r.offset + r.total()) as usize <= at
            });
            f.push(Frame { slot: s, i: i as u32, field });
            let Some(&k) = kids.get(i) else {
                // None ends past `at`: the walk is over, at the end.
                return (f, base + arena.rec(s).total());
            };
            let r = arena.rec(k);
            let kid_at = base + r.offset;
            if !r.is_run() { return (f, kid_at); }
            // Into the run: its children follow it in the walk.
            f.top().i += 1;
            field = if fields[i] == 0 { field } else { fields[i] };
            s = k;
            base = kid_at;
        }
    }

    /// The walk of `slot`'s children from the `index`th it shows.
    pub fn from_index(arena: &'a Arena, slot: u32, index: u32) -> Flat<'a> {
        let mut f = Flat { arena, frames: [Frame::default(); FRAMES], depth: 0, spill: Vec::new() };
        let (mut s, mut left, mut field) = (slot, index, 0u16);
        loop {
            let kids = arena.kids_of(s);
            let fields = arena.fields_of(s);
            let mut i = 0;
            while i < kids.len() {
                let n = arena.rec(kids[i]).shown();
                if left < n { break; }
                left -= n;
                i += 1;
            }
            f.push(Frame { slot: s, i: i as u32, field });
            let Some(&k) = kids.get(i) else { return f };
            if !arena.rec(k).is_run() { return f; }
            f.top().i += 1;
            field = if fields[i] == 0 { field } else { fields[i] };
            s = k;
        }
    }
}

impl Iterator for Flat<'_> {
    /// A child and its field.
    type Item = (u32, u16);
    fn next(&mut self) -> Option<(u32, u16)> {
        loop {
            if self.depth == 0 { return None; }
            let arena = self.arena;
            let fr = *self.top();
            let kids = arena.kids_of(fr.slot);
            let Some(&k) = kids.get(fr.i as usize) else {
                self.pop();
                continue;
            };
            let own = arena.fields_of(fr.slot)[fr.i as usize];
            let field = if own == 0 { fr.field } else { own };
            self.top().i += 1;
            if arena.rec(k).is_run() {
                self.push(Frame { slot: k, i: 0, field });
                continue;
            }
            return Some((k, field));
        }
    }
}
