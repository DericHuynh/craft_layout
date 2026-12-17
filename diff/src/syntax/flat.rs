//! A changed region's syntax, flattened.
//!
//! The structural diff works on the subtrees that lie wholly inside a
//! changed region: the *roots* of the region are the largest nodes whose
//! bytes (padding excluded) fall inside it. [`roots`] finds them by
//! walking down the two edges of the range only. [`Flat::build`] copies
//! the roots' subtrees into arrays, every node with a content hash: its
//! kind and its children's hashes, a token's kind and text. Whitespace is
//! padding, outside every node, so reindenting or rewrapping a subtree
//! leaves its hash as it was. Comments are tokens (extras), so they count.
//!
//! A node id names an immutable subtree, so a list of root ids names its
//! flattened arrays exactly: that is the key the matcher caches by.

use crate::intern::mix;
use alloc::vec::Vec;
use core::ops::Range;
use craft_syntax::{Node, NodeId, Tree};

/// No node.
pub(crate) const NONE: u32 = u32::MAX;

/// Bracket pairs, by text: the delimiters that must match as pairs.
const PAIRS: [(&str, &str); 3] = [("(", ")"), ("[", "]"), ("{", "}")];

/// A token's part in a bracket pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Delim { No, Open(u8), Close(u8) }

fn delim(text: &str) -> Delim {
    for (i, (o, c)) in PAIRS.iter().enumerate() {
        if text == *o { return Delim::Open(i as u8); }
        if text == *c { return Delim::Close(i as u8); }
    }
    Delim::No
}

/// A node of a flattened region (a token is a node without children).
#[derive(Clone, Debug)]
pub(crate) struct FNode {
    pub id: NodeId,
    pub kind: u16,
    /// Its content: kind and children's hashes; a token's kind and text.
    pub hash: u64,
    /// 0 for a token.
    pub height: u32,
    /// Bytes of its tokens.
    pub weight: u32,
    /// Its tokens: `leaves[first_leaf..first_leaf + nleaves]`.
    pub first_leaf: u32,
    pub nleaves: u32,
    /// Node indices (`NONE`: a root has no parent here).
    pub parent: u32,
    pub first_child: u32,
    pub next_sibling: u32,
    /// Which root it is under.
    pub root: u32,
    /// Its bytes, from its root's first byte.
    pub rel: Range<u32>,
    pub leaf: bool,
    /// A named token (an identifier, a literal, a comment), not punctuation.
    pub named: bool,
    /// A comment or other extra.
    pub extra: bool,
    /// A token's part in a bracket pair.
    pub delim: Delim,
    /// A node whose first and last children (extras aside) are a bracket
    /// pair: those two tokens' node indices.
    pub pair: Option<(u32, u32)>,
}

/// The flattened subtrees of a region's roots, in document order (the
/// roots' ids name it: the matcher's cache key).
#[derive(Clone, Debug, Default)]
pub(crate) struct Flat {
    /// Every node under the roots, in preorder (a parent before its
    /// children, children in order).
    pub nodes: Vec<FNode>,
    /// The tokens (nodes without children, with bytes), in order: node
    /// indices.
    pub leaves: Vec<u32>,
    /// Each root's node index.
    pub root_nodes: Vec<u32>,
}

/// The hash of a token: its kind and text.
fn token_hash(kind: u16, text: &str) -> u64 {
    let mut h = mix(0x7_0000_0000 ^ kind as u64);
    let b = text.as_bytes();
    let mut i = 0;
    while i + 8 <= b.len() {
        h = mix(h ^ u64::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3], b[i + 4], b[i + 5], b[i + 6], b[i + 7]]));
        i += 8;
    }
    let mut last = [0u8; 8];
    last[..b.len() - i].copy_from_slice(&b[i..]);
    mix(h ^ u64::from_le_bytes(last) ^ ((b.len() as u64) << 56))
}

impl Flat {
    /// Flattens the subtrees of `roots` (nodes of a tree over `text`, in
    /// document order).
    pub fn build(text: &str, roots: &[Node<'_>]) -> Flat {
        let mut f = Flat::default();
        // Preorder, with each node's last child noted to link siblings.
        let mut last_child: Vec<u32> = Vec::new();
        for (r, root) in roots.iter().enumerate() {
            let base = root.start();
            let mut stack: Vec<(Node<'_>, u32)> = alloc::vec![(*root, NONE)];
            f.root_nodes.push(f.nodes.len() as u32);
            while let Some((n, parent)) = stack.pop() {
                let range = n.range();
                let me = f.nodes.len() as u32;
                let leaf = n.child_count() == 0;
                let t = &text[range.clone()];
                f.nodes.push(FNode {
                    id: n.id(), kind: n.kind_id(), hash: if leaf { token_hash(n.kind_id(), t) } else { 0 },
                    height: 0, weight: if leaf { range.len() as u32 } else { 0 },
                    first_leaf: f.leaves.len() as u32, nleaves: if leaf { 1 } else { 0 },
                    parent, first_child: NONE, next_sibling: NONE, root: r as u32,
                    rel: (range.start - base) as u32..(range.end - base) as u32,
                    leaf, named: n.is_named(), extra: n.is_extra(), delim: if leaf { delim(t) } else { Delim::No }, pair: None,
                });
                last_child.push(NONE);
                if parent != NONE {
                    let prev = last_child[parent as usize];
                    if prev == NONE { f.nodes[parent as usize].first_child = me } else { f.nodes[prev as usize].next_sibling = me }
                    last_child[parent as usize] = me;
                }
                if leaf { f.leaves.push(me); continue; }
                let start = stack.len();
                for (c, _) in n.children() {
                    if !c.range().is_empty() { stack.push((c, me)); }
                }
                stack[start..].reverse();
            }
        }
        // Tokens counted, heights, weights and hashes, children first.
        for i in (0..f.nodes.len()).rev() {
            if f.nodes[i].leaf { continue; }
            let (mut h, mut height, mut weight, mut count) = (mix(0x3_0000_0000 ^ f.nodes[i].kind as u64), 0u32, 0u32, 0u32);
            let mut c = f.nodes[i].first_child;
            let (mut first, mut last) = (NONE, NONE);
            while c != NONE {
                let k = &f.nodes[c as usize];
                h = mix(h ^ k.hash);
                height = height.max(k.height + 1);
                weight += k.weight;
                count += k.nleaves;
                if !k.extra {
                    if first == NONE { first = c; }
                    last = c;
                }
                c = k.next_sibling;
            }
            let pair = (first != NONE && first != last).then(|| (first, last)).filter(|&(o, c)| {
                let (o, c) = (&f.nodes[o as usize], &f.nodes[c as usize]);
                matches!((o.delim, c.delim), (Delim::Open(x), Delim::Close(y)) if x == y)
            });
            let n = &mut f.nodes[i];
            n.hash = h | 1;
            n.height = height;
            n.weight = weight;
            n.nleaves = count;
            n.pair = pair;
        }
        f
    }

    /// The node of token `t`.
    #[inline]
    pub fn leaf(&self, t: u32) -> &FNode { &self.nodes[self.leaves[t as usize] as usize] }

    /// The children of node `n`.
    pub fn children(&self, n: u32) -> impl Iterator<Item = u32> + '_ {
        let mut c = self.nodes[n as usize].first_child;
        core::iter::from_fn(move || {
            if c == NONE { return None; }
            let x = c;
            c = self.nodes[c as usize].next_sibling;
            Some(x)
        })
    }
}

/// The largest nodes with bytes whose bytes lie inside `lo..hi`, in
/// document order. Walks down only the nodes that straddle an edge.
pub(crate) fn roots<'t>(tree: &'t Tree, lo: usize, hi: usize, out: &mut Vec<Node<'t>>) {
    enum Step<'t> { Emit(Node<'t>), Descend(Node<'t>) }
    let inside = |n: &Node<'_>| { let r = n.range(); !r.is_empty() && lo <= r.start && r.end <= hi };
    let root = tree.root();
    if inside(&root) { out.push(root); return; }
    let mut stack = alloc::vec![Step::Descend(root)];
    let mut items: Vec<Step<'t>> = Vec::new();
    while let Some(step) = stack.pop() {
        match step {
            Step::Emit(n) => out.push(n),
            Step::Descend(n) => {
                items.clear();
                for (c, _) in n.children_from(lo) {
                    let r = c.range();
                    if r.start >= hi { break; }
                    if r.is_empty() || r.end <= lo { continue; }
                    if inside(&c) { items.push(Step::Emit(c)) } else if c.child_count() > 0 { items.push(Step::Descend(c)) }
                }
                while let Some(s) = items.pop() { stack.push(s); }
            }
        }
    }
}

/// The token whose bytes hold byte `at`, if any.
pub(crate) fn token_at(tree: &Tree, at: usize) -> Option<Node<'_>> {
    let mut n = tree.root();
    loop {
        if n.child_count() == 0 { return n.range().contains(&at).then_some(n); }
        let c = n.children_from(at).map(|(c, _)| c).find(|c| !c.range().is_empty() && c.range().end > at)?;
        if c.range().start > at { return None; }
        n = c;
    }
}
