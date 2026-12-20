//! Highlighting from a highlight query, as tree-sitter's highlighter
//! reads one: each node takes the capture of the first pattern (in query
//! order) that captures it, and an inner node's capture covers its range
//! inside an outer one's.
//!
//! The work is split into chunks of the tree ([`Highlighter::chunks`]):
//! subtrees small enough to match whole, and the large nodes above them,
//! which only match patterns that start at themselves. A chunk's captures
//! ([`Highlighter::chunk_captures`]) depend on nothing but its subtree, so
//! they are positioned from the chunk's start and stay right while the
//! chunk's node lives: [`crate::reactive`] keeps them per node id, and
//! [`Highlighter::spans_parallel`] computes them on several threads.
//! [`paint`] turns the captures of all chunks into spans.

use crate::language::Language;
use crate::query::{Query, QueryError};
use crate::tree::{Node, NodeId, Tree};
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::ops::Range;

/// What a capture colors as: the kinds craft_ui's code highlighting
/// draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Class {
    Comment,
    String,
    Number,
    Keyword,
    Type,
    Function,
}

/// The class of a capture name (tree-sitter's names: `comment`,
/// `string.special.key`, `function.method`, …); none for names drawn
/// plain (`property`, `punctuation.bracket`, `variable`).
pub fn class_of(capture: &str) -> Option<Class> {
    let head = capture.split('.').next().unwrap_or("");
    Some(match head {
        "comment" => Class::Comment,
        "string" | "char" | "escape" => Class::String,
        "number" | "float" => Class::Number,
        "keyword" | "boolean" => Class::Keyword,
        "constant" if capture == "constant.builtin" => Class::Keyword,
        "constant" if capture == "constant.numeric" => Class::Number,
        "type" | "constructor" => Class::Type,
        "function" => Class::Function,
        _ => return None,
    })
}

/// A run of text and the capture that colors it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub range: Range<usize>,
    /// The capture's number in the highlighter's query.
    pub capture: u16,
}

/// A captured node, placed from the start of the chunk it was found in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Captured {
    pub node: NodeId,
    pub start: u32,
    pub end: u32,
    /// How deep under the chunk's node.
    pub depth: u16,
    pub pattern: u32,
    pub capture: u16,
}

/// A piece of the tree highlighted as one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chunk {
    pub node: NodeId,
    /// Matched whole (every node under it), or only at its node (a large
    /// node whose children are chunks of their own).
    pub whole: bool,
    /// Where its node starts, and how deep it is, in the tree now.
    pub start: usize,
    pub depth: u16,
}

/// Nodes larger than this are split into chunks for their children.
pub const CHUNK_BYTES: usize = 2048;

/// Reusable lexer boundaries for choosing where a viewport parse ends.
/// Invalidate the affected boundaries before querying a changed source.
#[derive(Default)]
pub struct HighlightPrefix {
    checkpoints: Vec<Checkpoint>,
}

struct Checkpoint {
    offset: usize,
    read: usize,
}

impl HighlightPrefix {
    /// Discards checkpoints that inspected an edited byte or looked past EOF.
    pub fn invalidate(&mut self, from: usize) -> bool {
        let keep = self.checkpoints.partition_point(|point| point.read <= from);
        let discarded = keep < self.checkpoints.len();
        self.checkpoints.truncate(keep);
        discarded
    }

    /// Extends a source prefix through the token intersecting `end`. In
    /// particular, a viewport boundary inside a raw string or block
    /// comment does not turn the token into a parse error at artificial EOF.
    pub fn end(&mut self, lang: &Language, text: &str, end: usize) -> usize {
        self.end_available(lang, text, end.min(text.len()), true).unwrap()
    }

    /// As [`Self::end`], with a source prefix that may omit its tail.
    /// Returns `None` when lexing inspects past the available bytes.
    pub fn end_available(&mut self, lang: &Language, text: &str, end: usize, complete: bool) -> Option<usize> {
        assert!(end <= text.len());
        if complete && end == text.len() { return Some(end); }
        let keep = self.checkpoints.partition_point(|point| point.offset <= end);
        let (mut at, mut read) = self.checkpoints[..keep].last().map_or((0, 0), |point| (point.offset, point.read));
        let mut tokens = 0;
        while at < end {
            let token = lang.lexer.lex(text.as_bytes(), at);
            if !complete && token.peek as usize > text.len() { return None; }
            if token.start as usize >= end { return Some(end); }
            at = token.end as usize;
            read = read.max(token.peek as usize);
            tokens += 1;
            if (tokens == 16 || at >= end) && self.checkpoints.last().is_none_or(|point| point.offset < at) {
                self.checkpoints.push(Checkpoint { offset: at, read });
                tokens = 0;
            }
        }
        Some(at)
    }
}

/// A highlight query, compiled, with the class of each capture.
pub struct Highlighter {
    query: Query,
    classes: Vec<Option<Class>>,
}

impl Highlighter {
    /// Compiles highlight query `source` for `lang`.
    pub fn new(lang: Arc<Language>, source: &str) -> Result<Highlighter, QueryError> {
        let query = Query::new(lang, source)?;
        let classes = query.capture_names().iter().map(|n| class_of(n)).collect();
        Ok(Highlighter { query, classes })
    }

    /// The query.
    pub fn query(&self) -> &Query { &self.query }
    /// A capture's name.
    pub fn capture_name(&self, capture: u16) -> &str { &self.query.capture_names()[capture as usize] }
    /// A capture's class.
    pub fn class(&self, capture: u16) -> Option<Class> { self.classes[capture as usize] }

    /// Whether a node is a chunk matched whole (not split into chunks for
    /// its children): small, or a leaf. A node's answer never changes.
    pub fn is_whole(n: Node<'_>) -> bool { n.end() - n.start() <= CHUNK_BYTES || n.child_count() == 0 }

    /// The tree's chunks, in document order (a large node before its
    /// children's).
    pub fn chunks(&self, tree: &Tree) -> Vec<Chunk> {
        self.collect_chunks(tree, None)
    }

    /// Chunks that can contribute highlights in `range`, including the
    /// outer nodes whose captures can cover a child inside the range.
    pub fn chunks_in(&self, tree: &Tree, range: Range<usize>) -> Vec<Chunk> {
        self.collect_chunks(tree, Some(range))
    }

    fn collect_chunks(&self, tree: &Tree, range: Option<Range<usize>>) -> Vec<Chunk> {
        let mut out = Vec::new();
        let mut stack = alloc::vec![(tree.root(), 0u16)];
        while let Some((n, depth)) = stack.pop() {
            if range.as_ref().is_some_and(|range| n.start() >= range.end || n.end() <= range.start) { continue; }
            let whole = Highlighter::is_whole(n);
            out.push(Chunk { node: n.id(), whole, start: n.start(), depth });
            if !whole {
                let at = stack.len();
                let children = range.as_ref().map_or_else(|| n.children(), |range| n.children_from(range.start));
                stack.extend(children.map(|(c, _)| (c, depth + 1)).take_while(|(c, _)| range.as_ref().is_none_or(|range| c.start() < range.end)));
                stack[at..].reverse();
            }
        }
        out
    }

    /// The captures of a chunk, placed from its node's start: of every
    /// match under it (`whole`), or of matches starting at it.
    pub fn chunk_captures(&self, node: Node<'_>, whole: bool, text: &str) -> Vec<Captured> {
        let base = node.start();
        let mut out = Vec::new();
        let mut keep = |pattern: u32, caps: &[crate::query::Capture]| {
            for c in caps {
                if c.range.is_empty() { continue; }
                out.push(Captured {
                    node: c.node,
                    start: (c.range.start - base) as u32,
                    end: (c.range.end - base) as u32,
                    depth: c.depth,
                    pattern,
                    capture: c.index,
                });
            }
        };
        if whole { self.query.visit_under(node, text, &mut keep) } else { self.query.visit_at(node, text, &mut keep) }
        out
    }

    /// The spans of a tree, on this thread.
    pub fn spans(&self, tree: &Tree, text: &str) -> Vec<Span> {
        let chunks = self.chunks(tree);
        let found: Vec<Vec<Captured>> = chunks.iter().map(|c| self.captures_of(tree, c, text)).collect();
        paint(chunks.iter().zip(found.iter().map(|v| &v[..])))
    }

    /// The spans of a tree, the chunks matched over `pool`'s threads.
    #[cfg(feature = "std")]
    pub fn spans_parallel(&self, tree: &Tree, text: &str, pool: &craft_planes::Pool) -> Vec<Span> {
        let chunks = self.chunks(tree);
        let found = pool.map(&chunks, 8, |c| self.captures_of(tree, c, text));
        paint(chunks.iter().zip(found.iter().map(|v| &v[..])))
    }

    fn captures_of(&self, tree: &Tree, c: &Chunk, text: &str) -> Vec<Captured> {
        let node = tree.node(c.node).expect("a chunk of this tree");
        self.chunk_captures(node, c.whole, text)
    }

    /// The tree's runs by class, for an editor: what has no class is left
    /// out, and runs of one class next to each other are joined.
    pub fn classes(&self, tree: &Tree, text: &str) -> Vec<(Range<usize>, Class)> {
        to_classes(self, &self.spans(tree, text))
    }
}

/// Spans by class, joined where they touch.
pub fn to_classes(h: &Highlighter, spans: &[Span]) -> Vec<(Range<usize>, Class)> {
    let mut out: Vec<(Range<usize>, Class)> = Vec::new();
    for s in spans {
        let Some(c) = h.class(s.capture) else { continue };
        if let Some(last) = out.last_mut() && last.1 == c && last.0.end == s.range.start {
            last.0.end = s.range.end;
            continue;
        }
        out.push((s.range.clone(), c));
    }
    out
}

/// Spans from chunks' captures: each node takes its first pattern's
/// capture, inner nodes paint over outer ones, and touching spans of one
/// capture join.
pub fn paint<'a>(chunks: impl Iterator<Item = (&'a Chunk, &'a [Captured])>) -> Vec<Span> {
    // (start, end, depth, pattern, capture, node)
    let mut items: Vec<(usize, usize, u32, u32, u16, NodeId)> = Vec::new();
    for (chunk, caps) in chunks {
        for c in caps {
            items.push((chunk.start + c.start as usize, chunk.start + c.end as usize, chunk.depth as u32 + c.depth as u32, c.pattern, c.capture, c.node));
        }
    }
    // Outer first: by start, then longer, then shallower; of one node's
    // captures (the same range and depth: two nodes never share both), the
    // first pattern's.
    items.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)).then(a.2.cmp(&b.2)).then(a.3.cmp(&b.3)));
    items.dedup_by_key(|x| (x.0, x.1, x.2));
    let mut out: Vec<Span> = Vec::new();
    let emit = |out: &mut Vec<Span>, r: Range<usize>, capture: u16| {
        if r.start >= r.end { return; }
        if let Some(last) = out.last_mut() && last.capture == capture && last.range.end == r.start {
            last.range.end = r.end;
            return;
        }
        out.push(Span { range: r, capture });
    };
    let mut stack: Vec<(usize, u16)> = Vec::new();
    let mut pos = 0;
    for &(start, end, _, _, capture, _) in &items {
        while let Some(&(e, c)) = stack.last() {
            if e > start { break; }
            emit(&mut out, pos..e, c);
            pos = pos.max(e);
            stack.pop();
        }
        if let Some(&(_, c)) = stack.last() { emit(&mut out, pos..start, c); }
        pos = pos.max(start);
        stack.push((end, capture));
    }
    while let Some((e, c)) = stack.pop() {
        emit(&mut out, pos..e, c);
        pos = pos.max(e);
    }
    out
}
