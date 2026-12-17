//! Queries in tree-sitter's pattern language, the part highlighting and
//! code navigation use:
//!
//! - node patterns `(kind child…)`, `(_)` (any named node), `_` (any
//!   node), `"literal"` (an anonymous node), `field: pattern`;
//! - alternations `[a b c]`;
//! - quantifiers `?`, `*` and `+` after a pattern;
//! - captures `@name` after a pattern;
//! - predicates `#eq?`, `#not-eq?`, `#match?`, `#not-match?` and
//!   `#any-of?`, anywhere in a pattern (`#match?` takes the small regular
//!   expression language of [`Regex`]);
//! - groups: `((pattern) (#predicate…))`, sibling sequences at the top
//!   level `((comment) (function_item))` and among children, with a
//!   quantifier `(array ((number) ",")*)`;
//! - anchors `.`: before the first child pattern (the first named
//!   child), between two (adjacent named siblings) and after the last
//!   (the last named child);
//! - directives `#set!` (a pattern's properties, as injection queries use
//!   them) and `#offset!` (a capture's range moved, in bytes, along a
//!   line).
//!
//! Child patterns match children in order, others between them allowed
//! unless an anchor says otherwise (anonymous nodes are always allowed).
//! Each way a pattern fits at a node is a match (a pattern with one child
//! pattern matches once per child that fits); a repeated pattern takes
//! every child it can, and an optional one is left out only when it
//! cannot be in. A top-level sibling sequence matches under any node.

use crate::language::Language;
use crate::tree::{Node, NodeId, Tree};
use alloc::boxed::Box;
use alloc::string::{String, ToString};
use alloc::sync::Arc;
use alloc::vec::Vec;
use alloc::{format, vec};
use core::ops::Range;

/// What went wrong compiling a query: the byte offset and a message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueryError {
    pub offset: usize,
    pub message: String,
}

impl core::fmt::Display for QueryError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result { write!(f, "query error at {}: {}", self.offset, self.message) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Quant { One, Optional, Star, Plus }

/// One pattern in a pattern tree.
#[derive(Clone, Debug)]
struct Pat {
    /// The kinds it matches; empty with `any`.
    kinds: Vec<u16>,
    /// `_`: any node; `(_)`: any named node (with `named`).
    any: bool,
    named: bool,
    /// The field it must be under (0: any).
    field: u16,
    kids: Vec<Pat>,
    /// An alternation's options (then `kinds`, `kids` are unused).
    options: Vec<Pat>,
    quant: Quant,
    captures: Vec<u16>,
    /// A sibling sequence: `kids` in order, with no node of its own.
    group: bool,
    /// Matches the first named child after the previous pattern's (`.`
    /// before it).
    anchor: bool,
    /// Its last child pattern matches the last named child (`.` after
    /// it).
    end_anchor: bool,
}

impl Pat {
    fn new() -> Pat {
        Pat { kinds: Vec::new(), any: false, named: false, field: 0, kids: Vec::new(), options: Vec::new(), quant: Quant::One, captures: Vec::new(), group: false, anchor: false, end_anchor: false }
    }
}

#[derive(Clone, Debug)]
enum Arg { Capture(u16), Text(String) }

#[derive(Clone, Debug)]
enum Pred {
    Eq(u16, Arg, bool),
    Match(u16, Regex, bool),
    AnyOf(u16, Vec<String>),
}

#[derive(Clone, Debug)]
struct Pattern {
    root: Pat,
    preds: Vec<Pred>,
    /// `#set!` key and value pairs.
    props: Vec<(String, Option<String>)>,
    /// `#offset!`: a capture's start and end moved by bytes.
    offsets: Vec<(u16, i32, i32)>,
}

/// A pattern's directives, gathered while compiling it.
#[derive(Default)]
struct Directives {
    preds: Vec<Pred>,
    props: Vec<(String, Option<String>)>,
    offsets: Vec<(u16, i32, i32)>,
}

/// A compiled query.
#[derive(Clone)]
pub struct Query {
    lang: Arc<Language>,
    patterns: Vec<Pattern>,
    captures: Vec<String>,
    /// Patterns by the kind of node they start at; patterns that start at
    /// any kind.
    by_kind: Vec<Vec<u32>>,
    any_kind: Vec<u32>,
    /// The deepest pattern, in levels below its root.
    depth: usize,
}

/// A node a pattern captured.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Capture {
    /// The capture's number (see [`Query::capture_names`]).
    pub index: u16,
    pub node: NodeId,
    pub range: Range<usize>,
    /// How deep it is under the node the search started at
    /// ([`Query::matches_at`]'s node, or [`Query::matches_under`]'s).
    pub depth: u16,
}

/// A pattern's match at a node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Match {
    /// The pattern's number, in the order the query lists them.
    pub pattern: u32,
    pub captures: Vec<Capture>,
}

impl core::fmt::Debug for Query {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "Query({} patterns for {})", self.patterns.len(), self.lang.name())
    }
}

impl Query {
    /// Compiles `source` for `lang`. Kinds, fields and literals must be
    /// the language's.
    pub fn new(lang: Arc<Language>, source: &str) -> Result<Query, QueryError> {
        let mut p = Parse { src: source.as_bytes(), at: 0, lang: &lang, captures: Vec::new() };
        let mut patterns = Vec::new();
        loop {
            p.skip();
            if p.at >= p.src.len() { break; }
            let mut d = Directives::default();
            let root = p.top(&mut d)?;
            patterns.push(Pattern { root, preds: d.preds, props: d.props, offsets: d.offsets });
        }
        let mut by_kind = vec![Vec::new(); lang.kind_count()];
        let mut any_kind = Vec::new();
        let mut depth = 0;
        for (i, pat) in patterns.iter().enumerate() {
            let mut roots = Vec::new();
            roots_of(&pat.root, &mut roots);
            if roots.is_empty() { any_kind.push(i as u32) }
            for k in roots { if !by_kind[k as usize].contains(&(i as u32)) { by_kind[k as usize].push(i as u32) } }
            depth = depth.max(depth_of(&pat.root));
        }
        let captures = p.captures;
        Ok(Query { lang, patterns, captures, by_kind, any_kind, depth })
    }

    /// The capture names, by number.
    pub fn capture_names(&self) -> &[String] { &self.captures }
    /// A capture's number.
    pub fn capture_index(&self, name: &str) -> Option<u16> { self.captures.iter().position(|c| c == name).map(|i| i as u16) }
    /// How many patterns.
    pub fn pattern_count(&self) -> usize { self.patterns.len() }
    /// How many levels below the node a pattern starts at its captures can
    /// be.
    pub fn depth(&self) -> usize { self.depth }
    /// The language it was compiled for.
    pub fn language(&self) -> &Arc<Language> { &self.lang }
    /// A pattern's properties, from its `#set!` directives: key and value.
    pub fn properties(&self, pattern: u32) -> &[(String, Option<String>)] { &self.patterns[pattern as usize].props }
    /// A pattern's property `key`: `Some(None)` when set without a value.
    pub fn property(&self, pattern: u32, key: &str) -> Option<Option<&str>> {
        self.properties(pattern).iter().find(|(k, _)| k == key).map(|(_, v)| v.as_deref())
    }
    /// A capture's range in a match, moved as the pattern's `#offset!`
    /// says (start and end in bytes; never past each other).
    pub fn range_of(&self, pattern: u32, capture: &Capture) -> Range<usize> {
        let r = capture.range.clone();
        match self.patterns[pattern as usize].offsets.iter().find(|o| o.0 == capture.index) {
            Some(&(_, a, b)) => {
                let start = (r.start as i64 + a as i64).max(0) as usize;
                let end = ((r.end as i64 + b as i64).max(0) as usize).max(start);
                start..end
            }
            None => r,
        }
    }

    /// The matches of patterns that start at `node`, in pattern order.
    pub fn matches_at(&self, node: Node<'_>, text: &str, out: &mut Vec<Match>) {
        self.visit_at(node, text, &mut |p, caps| out.push(Match { pattern: p, captures: caps.to_vec() }));
    }

    /// The matches at `node` and every node under it, parents first.
    pub fn matches_under(&self, node: Node<'_>, text: &str, out: &mut Vec<Match>) {
        self.visit_under(node, text, &mut |p, caps| out.push(Match { pattern: p, captures: caps.to_vec() }));
    }

    /// [`Query::matches_at`] without making the matches: `f` is handed
    /// each one's pattern and captures.
    pub fn visit_at(&self, node: Node<'_>, text: &str, f: &mut dyn FnMut(u32, &[Capture])) {
        self.visit_at_depth(node, 0, text, &mut Vec::new(), &mut Vec::new(), f)
    }

    /// [`Query::matches_under`] without making the matches.
    pub fn visit_under(&self, node: Node<'_>, text: &str, f: &mut dyn FnMut(u32, &[Capture])) {
        // One buffer each for every node's matching.
        let mut seen = Vec::new();
        let mut caps = Vec::new();
        let mut stack = vec![(node, 0u16)];
        while let Some((n, d)) = stack.pop() {
            let k = n.kind_id() as usize;
            if !self.any_kind.is_empty() || self.by_kind.get(k).is_some_and(|l| !l.is_empty()) {
                self.visit_at_depth(n, d, text, &mut seen, &mut caps, f);
            }
            let at = stack.len();
            stack.extend(n.children().map(|(c, _)| (c, d + 1)));
            stack[at..].reverse();
        }
    }

    /// The matches at `node`, `depth` below where the search started;
    /// `seen` holds a pattern's matches so far (a pattern that fits two
    /// ways alike reports one).
    fn visit_at_depth(&self, node: Node<'_>, depth: u16, text: &str, seen: &mut Vec<Vec<Capture>>, caps: &mut Vec<Capture>, f: &mut dyn FnMut(u32, &[Capture])) {
        let k = node.kind_id() as usize;
        let list = self.by_kind.get(k).map_or(&[][..], |v| &v[..]);
        let (mut i, mut j) = (0, 0);
        caps.clear();
        // Merge the two sorted lists, for pattern order.
        while i < list.len() || j < self.any_kind.len() {
            let p = if j >= self.any_kind.len() || (i < list.len() && list[i] < self.any_kind[j]) { i += 1; list[i - 1] } else { j += 1; self.any_kind[j - 1] };
            let pattern = &self.patterns[p as usize];
            let mut n = 0;
            match_one(&pattern.root, node, 0, depth, caps, &mut |caps| {
                if !self.holds(&pattern.preds, caps, text) || seen[..n].iter().any(|s| s == caps) { return; }
                if seen.len() == n { seen.push(Vec::new()); }
                seen[n].clear();
                seen[n].extend_from_slice(caps);
                n += 1;
                f(p, caps);
            });
        }
    }

    /// Every match in a tree.
    pub fn matches(&self, tree: &Tree, text: &str) -> Vec<Match> {
        let mut out = Vec::new();
        self.matches_under(tree.root(), text, &mut out);
        out
    }

    fn holds(&self, preds: &[Pred], caps: &[Capture], text: &str) -> bool {
        let texts = |c: u16| caps.iter().filter(move |x| x.index == c).map(|x| &text[x.range.clone()]);
        preds.iter().all(|p| match p {
            Pred::Eq(c, arg, want) => texts(*c).all(|t| {
                let same = match arg {
                    Arg::Text(s) => t == s,
                    Arg::Capture(d) => texts(*d).all(|u| u == t),
                };
                same == *want
            }),
            Pred::Match(c, re, want) => texts(*c).all(|t| re.is_match(t) == *want),
            Pred::AnyOf(c, list) => texts(*c).all(|t| list.iter().any(|s| s == t)),
        })
    }
}

fn roots_of(p: &Pat, out: &mut Vec<u16>) {
    if !p.options.is_empty() {
        let before = out.len();
        for o in &p.options {
            let mut r = Vec::new();
            roots_of(o, &mut r);
            // An option that takes any kind makes the whole any-kind.
            if r.is_empty() { out.truncate(before); return; }
            out.extend(r);
        }
    } else if !p.any {
        out.extend_from_slice(&p.kinds);
    }
}

fn depth_of(p: &Pat) -> usize {
    let below = p.kids.iter().map(|k| 1 + depth_of(k)).max().unwrap_or(0);
    p.options.iter().map(depth_of).max().unwrap_or(0).max(below)
}

/// Calls `k` for each way `p` (one occurrence, its quantifier aside)
/// matches `node` under `field`, with the captures so far in `caps`
/// (left as they were when it returns).
fn match_one(p: &Pat, node: Node<'_>, field: u16, depth: u16, caps: &mut Vec<Capture>, k: &mut dyn FnMut(&mut Vec<Capture>)) {
    if p.field != 0 && p.field != field { return; }
    if !p.options.is_empty() {
        for o in &p.options {
            let mark = caps.len();
            for &c in &p.captures { caps.push(Capture { index: c, node: node.id(), range: node.range(), depth }); }
            // An option's own field is the alternation's.
            match_one(o, node, field, depth, caps, k);
            caps.truncate(mark);
        }
        return;
    }
    let kind_ok = if p.any { !p.named || node.is_named() } else { p.kinds.contains(&node.kind_id()) };
    if !kind_ok || node.is_missing() { return; }
    let mark = caps.len();
    for &c in &p.captures { caps.push(Capture { index: c, node: node.id(), range: node.range(), depth }); }
    if p.kids.is_empty() {
        k(caps);
    } else if node.child_count() > 0 {
        // Most nodes have few children: those on the stack.
        let n = node.child_count();
        let mut it = node.children();
        let end_anchor = p.end_anchor;
        let mut done = |kids: &[(Node<'_>, u16)], caps: &mut Vec<Capture>, j: usize| {
            if !end_anchor || kids[j..].iter().all(|(c, _)| !c.is_named()) { k(caps) }
        };
        if n <= 16 {
            let first = it.next().expect("a child");
            let mut kids = [first; 16];
            for (i, c) in it.enumerate() { kids[i + 1] = c; }
            let kids = &kids[..n];
            match_seq(&p.kids, kids, 0, depth + 1, caps, &mut |caps, j| done(kids, caps, j));
        } else {
            let kids: Vec<(Node<'_>, u16)> = it.collect();
            match_seq(&p.kids, &kids, 0, depth + 1, caps, &mut |caps, j| done(&kids, caps, j));
        }
    }
    caps.truncate(mark);
}

/// The children an anchored pattern may match from `from`: up to the
/// first named one.
fn anchored_end(kids: &[(Node<'_>, u16)], from: usize) -> usize {
    match kids[from..].iter().position(|(c, _)| c.is_named()) { Some(i) => from + i + 1, None => kids.len() }
}

/// Calls `k` for each way `pats` match `kids[from..]` in order (others
/// between allowed, but for anchors), with where the matched children
/// end. A repeated pattern takes as many children as it can (backing off
/// only as far as the rest needs); an optional one is left out only when
/// it cannot be in.
fn match_seq(pats: &[Pat], kids: &[(Node<'_>, u16)], from: usize, depth: u16, caps: &mut Vec<Capture>, k: &mut dyn FnMut(&mut Vec<Capture>, usize)) {
    let Some(p) = pats.first() else { k(caps, from); return };
    let rest = &pats[1..];
    if p.group { return match_group(p, rest, kids, from, 0, depth, caps, k); }
    let to = if p.anchor { anchored_end(kids, from) } else { kids.len() };
    match p.quant {
        Quant::One => {
            for j in from..to {
                match_one(p, kids[j].0, kids[j].1, depth, caps, &mut |caps| match_seq(rest, kids, j + 1, depth, caps, k));
            }
        }
        Quant::Optional => {
            let mut found = false;
            for j in from..to {
                match_one(p, kids[j].0, kids[j].1, depth, caps, &mut |caps| match_seq(rest, kids, j + 1, depth, caps, &mut |caps, e| { found = true; k(caps, e) }));
            }
            if !found { match_seq(rest, kids, from, depth, caps, k); }
        }
        Quant::Star | Quant::Plus => {
            // The children it matches, with each one's captures (first
            // way), in one buffer: `taken` holds (child, end of its
            // captures in `found`).
            let mut taken: Vec<(usize, usize)> = Vec::new();
            let mut found: Vec<Capture> = Vec::new();
            for j in from..to {
                let mark = caps.len();
                let mut got = false;
                match_one(p, kids[j].0, kids[j].1, depth, caps, &mut |c| if !got { got = true; found.extend_from_slice(&c[mark..]) });
                if got { taken.push((j, found.len())); }
            }
            let least = if p.quant == Quant::Plus { 1 } else { 0 };
            // The most taken for which the rest matches.
            for n in (least..=taken.len()).rev() {
                let mark = caps.len();
                caps.extend_from_slice(&found[..if n == 0 { 0 } else { taken[n - 1].1 }]);
                let after = if n == 0 { from } else { taken[n - 1].0 + 1 };
                let mut ok = false;
                match_seq(rest, kids, after, depth, caps, &mut |caps, e| { ok = true; k(caps, e) });
                caps.truncate(mark);
                if ok { break; }
            }
        }
    }
}

/// Matches a sibling sequence `g` from `from`, `count` times so far, then
/// `rest`: as many times as it fits (each time over at least one child),
/// the fewest its quantifier allows only when more cannot be. A
/// quantified group takes its first way that leads to a match (the
/// earliest children), as a quantified pattern takes every child.
#[allow(clippy::too_many_arguments)]
fn match_group(g: &Pat, rest: &[Pat], kids: &[(Node<'_>, u16)], from: usize, count: usize, depth: u16, caps: &mut Vec<Capture>, k: &mut dyn FnMut(&mut Vec<Capture>, usize)) {
    let most = match g.quant { Quant::One | Quant::Optional => 1, _ => usize::MAX };
    let least = match g.quant { Quant::One | Quant::Plus => 1, _ => 0 };
    let mut found = false;
    if count < most {
        let end_anchor = g.end_anchor;
        let first_only = g.quant != Quant::One;
        match_seq(&g.kids, kids, from, depth, caps, &mut |caps, j| {
            if (first_only && found) || j == from || (end_anchor && kids[j..].iter().any(|(c, _)| c.is_named())) { return; }
            match_group(g, rest, kids, j, count + 1, depth, caps, &mut |caps, e| { found = true; k(caps, e) });
        });
    }
    if !found && count >= least { match_seq(rest, kids, from, depth, caps, k); }
}

/// The query text being compiled.
struct Parse<'a> {
    src: &'a [u8],
    at: usize,
    lang: &'a Language,
    captures: Vec<String>,
}

impl Parse<'_> {
    fn err<T>(&self, message: impl Into<String>) -> Result<T, QueryError> { Err(QueryError { offset: self.at, message: message.into() }) }

    /// Skips whitespace and `;` comments.
    fn skip(&mut self) {
        while self.at < self.src.len() {
            match self.src[self.at] {
                b' ' | b'\t' | b'\n' | b'\r' => self.at += 1,
                b';' => while self.at < self.src.len() && self.src[self.at] != b'\n' { self.at += 1 },
                _ => break,
            }
        }
    }

    fn peek(&mut self) -> Option<u8> { self.skip(); self.src.get(self.at).copied() }

    fn eat(&mut self, b: u8) -> Result<(), QueryError> {
        if self.peek() == Some(b) { self.at += 1; Ok(()) } else { self.err(format!("expected {:?}", b as char)) }
    }

    fn name(&mut self) -> Result<String, QueryError> {
        self.skip();
        let start = self.at;
        while self.at < self.src.len() && (self.src[self.at].is_ascii_alphanumeric() || matches!(self.src[self.at], b'_' | b'-' | b'.' | b'?' | b'!')) {
            self.at += 1;
        }
        if start == self.at { return self.err("expected a name"); }
        Ok(String::from_utf8_lossy(&self.src[start..self.at]).into_owned())
    }

    fn string(&mut self) -> Result<String, QueryError> {
        self.eat(b'"')?;
        let mut out = Vec::new();
        loop {
            let Some(&b) = self.src.get(self.at) else { return self.err("unterminated string") };
            self.at += 1;
            match b {
                b'"' => break,
                b'\\' => {
                    let Some(&e) = self.src.get(self.at) else { return self.err("unterminated string") };
                    self.at += 1;
                    out.push(match e { b'n' => b'\n', b't' => b'\t', b'r' => b'\r', b'0' => 0, other => other });
                }
                _ => out.push(b),
            }
        }
        Ok(String::from_utf8_lossy(&out).into_owned())
    }

    fn capture(&mut self, name: &str) -> u16 {
        match self.captures.iter().position(|c| c == name) {
            Some(i) => i as u16,
            None => { self.captures.push(name.to_string()); (self.captures.len() - 1) as u16 }
        }
    }

    /// A top-level pattern, or a group: `((pattern) predicates…)`, or a
    /// sibling sequence (under a node of any kind).
    fn top(&mut self, d: &mut Directives) -> Result<Pat, QueryError> {
        if self.at_group() {
            let mut g = self.group(d)?;
            if g.kids.len() == 1 && !g.kids[0].anchor && !g.end_anchor && g.quant == Quant::One {
                // One pattern: its captures after the group are its own.
                let mut pat = g.kids.pop().expect("one pattern");
                pat.captures.extend(g.captures);
                return Ok(pat);
            }
            if !g.captures.is_empty() { return self.err("a group cannot be captured"); }
            // Siblings under any node: the sequence is its only child.
            let mut root = Pat::new();
            root.any = true;
            root.kids.push(g);
            return Ok(root);
        }
        self.pattern(d)
    }

    /// Whether a group starts here: `(` then a pattern (not a name).
    fn at_group(&mut self) -> bool {
        self.peek() == Some(b'(') && matches!(self.peek2_after_paren(), Some(b'(' | b'[' | b'"' | b'.'))
    }

    /// A group `( … )` of sibling patterns, anchors and predicates, with
    /// its quantifier.
    fn group(&mut self, d: &mut Directives) -> Result<Pat, QueryError> {
        self.eat(b'(')?;
        let mut g = Pat::new();
        g.group = true;
        self.children(&mut g, d)?;
        if g.kids.is_empty() { return self.err("empty group"); }
        self.suffixes(&mut g)?;
        Ok(g)
    }

    /// Child patterns, anchors and predicates up to `)`, into `parent`.
    fn children(&mut self, parent: &mut Pat, d: &mut Directives) -> Result<(), QueryError> {
        let mut anchor = false;
        loop {
            match self.peek() {
                Some(b')') => {
                    self.at += 1;
                    if anchor {
                        if parent.kids.is_empty() { return self.err("an anchor needs a pattern"); }
                        parent.end_anchor = true;
                    }
                    return Ok(());
                }
                Some(b'.') => { self.at += 1; anchor = true; }
                Some(b'(') if self.peek2_after_paren() == Some(b'#') => self.predicate(d)?,
                None => return self.err("unclosed pattern"),
                _ => {
                    let mut kid = if self.at_group() { self.group(d)? } else { self.child(d)? };
                    if kid.group && !kid.captures.is_empty() { return self.err("a group cannot be captured"); }
                    if anchor {
                        // A group's anchor is its first pattern's.
                        if kid.group { kid.kids[0].anchor = true } else { kid.anchor = true }
                        anchor = false;
                    }
                    parent.kids.push(kid);
                }
            }
        }
    }

    /// The byte after a `(` at the cursor, past whitespace.
    fn peek2_after_paren(&mut self) -> Option<u8> {
        let save = self.at;
        self.at += 1;
        let b = self.peek();
        self.at = save;
        b
    }

    /// A pattern with its quantifier and captures.
    fn pattern(&mut self, d: &mut Directives) -> Result<Pat, QueryError> {
        let mut pat = match self.peek() {
            Some(b'(') => {
                self.at += 1;
                let mut pat = Pat::new();
                let name = self.name()?;
                if name == "_" {
                    pat.any = true;
                    pat.named = true;
                } else {
                    pat.kinds = self.lang.kind_ids(&name, true);
                    if pat.kinds.is_empty() { return self.err(format!("unknown node kind {name:?}")); }
                }
                self.children(&mut pat, d)?;
                pat
            }
            Some(b'[') => {
                self.at += 1;
                let mut pat = Pat::new();
                loop {
                    match self.peek() {
                        Some(b']') => { self.at += 1; break; }
                        None => return self.err("unclosed alternation"),
                        _ => { let o = self.pattern(d)?; pat.options.push(o); }
                    }
                }
                if pat.options.is_empty() { return self.err("empty alternation"); }
                pat
            }
            Some(b'"') => {
                let text = self.string()?;
                let mut pat = Pat::new();
                pat.kinds = self.lang.kind_ids(&text, false);
                if pat.kinds.is_empty() { return self.err(format!("unknown literal {text:?}")); }
                pat
            }
            Some(b'_') => {
                self.at += 1;
                let mut pat = Pat::new();
                pat.any = true;
                pat
            }
            _ => return self.err("expected a pattern"),
        };
        self.suffixes(&mut pat)?;
        Ok(pat)
    }

    /// A child pattern: perhaps under a field.
    fn child(&mut self, d: &mut Directives) -> Result<Pat, QueryError> {
        self.skip();
        // `field: pattern`
        let save = self.at;
        if self.peek().is_some_and(|b| b.is_ascii_alphabetic()) {
            let name = self.name()?;
            if self.peek() == Some(b':') {
                self.at += 1;
                let Some(f) = self.lang.field_id(&name) else { return self.err(format!("unknown field {name:?}")) };
                let mut pat = self.pattern(d)?;
                pat.field = f;
                return Ok(pat);
            }
            self.at = save;
            return self.err(format!("expected a pattern, found {name:?}"));
        }
        self.pattern(d)
    }

    /// A quantifier and captures after a pattern.
    fn suffixes(&mut self, pat: &mut Pat) -> Result<(), QueryError> {
        loop {
            match self.src.get(self.at).copied() {
                Some(b'?') => { self.at += 1; pat.quant = Quant::Optional; }
                Some(b'*') => { self.at += 1; pat.quant = Quant::Star; }
                Some(b'+') => { self.at += 1; pat.quant = Quant::Plus; }
                _ => {
                    if self.peek() == Some(b'@') {
                        self.at += 1;
                        let name = self.name()?;
                        let c = self.capture(&name);
                        pat.captures.push(c);
                    } else {
                        return Ok(());
                    }
                }
            }
        }
    }

    /// A predicate `(#name? args…)`, or a directive `(#name! args…)`.
    fn predicate(&mut self, d: &mut Directives) -> Result<(), QueryError> {
        self.eat(b'(')?;
        self.eat(b'#')?;
        let name = self.name()?;
        let mut args = Vec::new();
        loop {
            match self.peek() {
                Some(b')') => { self.at += 1; break; }
                Some(b'@') => { self.at += 1; let n = self.name()?; args.push(Arg::Capture(self.capture(&n))); }
                Some(b'"') => args.push(Arg::Text(self.string()?)),
                None => return self.err("unclosed predicate"),
                Some(b'-') => {
                    // A negative number.
                    self.at += 1;
                    let n = self.name()?;
                    args.push(Arg::Text(format!("-{n}")));
                }
                _ => args.push(Arg::Text(self.name()?)),
            }
        }
        if name == "set!" {
            let text = |a: Option<&Arg>| match a { Some(Arg::Text(t)) => Some(t.clone()), _ => None };
            let Some(key) = text(args.first()) else { return self.err("#set! takes a key") };
            if args.len() > 2 { return self.err("#set! takes a key and a value"); }
            d.props.push((key, text(args.get(1))));
            return Ok(());
        }
        let Some(Arg::Capture(c)) = args.first().cloned() else { return self.err("a predicate's first argument is a capture") };
        let text = |a: &Arg| match a { Arg::Text(t) => Some(t.clone()), _ => None };
        let pred = match (name.as_str(), args.len()) {
            ("eq?", 2) => Pred::Eq(c, args[1].clone(), true),
            ("not-eq?", 2) => Pred::Eq(c, args[1].clone(), false),
            ("match?" | "not-match?", 2) => {
                let Some(re) = text(&args[1]) else { return self.err("#match? takes a string") };
                let Ok(re) = Regex::new(&re) else { return self.err(format!("bad regular expression {re:?}")) };
                Pred::Match(c, re, name == "match?")
            }
            ("any-of?", n) if n >= 2 => {
                let mut list = Vec::new();
                for a in &args[1..] { let Some(t) = text(a) else { return self.err("#any-of? takes strings") }; list.push(t); }
                Pred::AnyOf(c, list)
            }
            ("offset!", 5) => {
                // Rows must stay: the moves are in bytes along the line.
                let num = |a: &Arg| match a { Arg::Text(t) => t.parse::<i32>().ok(), _ => None };
                let n: Vec<Option<i32>> = args[1..].iter().map(num).collect();
                let (Some(r0), Some(c0), Some(r1), Some(c1)) = (n[0], n[1], n[2], n[3]) else { return self.err("#offset! takes four numbers") };
                if r0 != 0 || r1 != 0 { return self.err("#offset! moves along a line only (rows 0)"); }
                d.offsets.push((c, c0, c1));
                return Ok(());
            }
            _ => return self.err(format!("unknown predicate #{name} with {} arguments", args.len())),
        };
        d.preds.push(pred);
        Ok(())
    }
}

// ------------------------------------------------------------- regexes

/// A small regular expression, matched by backtracking over bytes:
/// literals, `.`, classes `[a-z]` `[^…]`, `\d` `\w` `\s` (and capitals),
/// anchors `^` `$`, groups `( )`, alternation `|`, and `* + ?`. Enough for
/// highlight queries; `is_match` finds a match anywhere.
#[derive(Clone, Debug)]
pub struct Regex {
    alts: Vec<Vec<Node2>>,
}

#[derive(Clone, Debug)]
enum Atom {
    Byte(u8),
    Any,
    Class(Box<[bool; 256]>),
    Start,
    End,
    Group(Regex),
}

#[derive(Clone, Debug)]
struct Node2 {
    atom: Atom,
    min: usize,
    max: usize,
}

impl Regex {
    /// Compiles `pattern`; `Err` with the offset of a mistake.
    pub fn new(pattern: &str) -> Result<Regex, usize> {
        let b = pattern.as_bytes();
        let mut at = 0;
        let re = parse_alts(b, &mut at)?;
        if at != b.len() { return Err(at); }
        Ok(re)
    }

    /// Whether it matches somewhere in `text`.
    pub fn is_match(&self, text: &str) -> bool {
        let t = text.as_bytes();
        // Anchored at the start: only there.
        let anchored = self.alts.iter().all(|seq| seq.first().is_some_and(|n| matches!(n.atom, Atom::Start) && n.min == 1));
        if anchored { return self.at(t, 0, &mut |_| true); }
        (0..=t.len()).any(|i| self.at(t, i, &mut |_| true))
    }

    /// Whether it matches at `i`, with `k` accepting where it ends.
    fn at(&self, t: &[u8], i: usize, k: &mut dyn FnMut(usize) -> bool) -> bool {
        self.alts.iter().any(|seq| seq_at(seq, t, i, k))
    }
}

fn seq_at(seq: &[Node2], t: &[u8], i: usize, k: &mut dyn FnMut(usize) -> bool) -> bool {
    let Some(n) = seq.first() else { return k(i) };
    let rest = &seq[1..];
    // Greedy: as many as fit, then fewer.
    rep_at(n, 0, rest, t, i, k)
}

fn rep_at(n: &Node2, count: usize, rest: &[Node2], t: &[u8], i: usize, k: &mut dyn FnMut(usize) -> bool) -> bool {
    if count < n.max {
        let more = one_at(&n.atom, t, i, &mut |j| (j != i || count < n.min) && rep_at(n, count + 1, rest, t, j, k));
        if more { return true; }
    }
    count >= n.min && seq_at(rest, t, i, k)
}

fn one_at(a: &Atom, t: &[u8], i: usize, k: &mut dyn FnMut(usize) -> bool) -> bool {
    match a {
        Atom::Byte(b) => t.get(i) == Some(b) && k(i + 1),
        Atom::Any => i < t.len() && t[i] != b'\n' && k(i + 1),
        Atom::Class(set) => t.get(i).is_some_and(|&b| set[b as usize]) && k(i + 1),
        Atom::Start => i == 0 && k(i),
        Atom::End => i == t.len() && k(i),
        Atom::Group(re) => re.at(t, i, k),
    }
}

fn parse_alts(b: &[u8], at: &mut usize) -> Result<Regex, usize> {
    let mut alts = vec![Vec::new()];
    while *at < b.len() {
        let c = b[*at];
        match c {
            b')' => break,
            b'|' => { *at += 1; alts.push(Vec::new()); continue; }
            _ => {}
        }
        *at += 1;
        let atom = match c {
            b'.' => Atom::Any,
            b'^' => Atom::Start,
            b'$' => Atom::End,
            b'(' => {
                if b.get(*at) == Some(&b'?') && b.get(*at + 1) == Some(&b':') { *at += 2; }
                let inner = parse_alts(b, at)?;
                if b.get(*at) != Some(&b')') { return Err(*at); }
                *at += 1;
                Atom::Group(inner)
            }
            b'[' => {
                let mut set = Box::new([false; 256]);
                let negate = b.get(*at) == Some(&b'^');
                if negate { *at += 1; }
                let mut first = true;
                loop {
                    let Some(&c) = b.get(*at) else { return Err(*at) };
                    if c == b']' && !first { *at += 1; break; }
                    first = false;
                    *at += 1;
                    if c == b'\\' {
                        let Some(&e) = b.get(*at) else { return Err(*at) };
                        *at += 1;
                        if let Some(cls) = class_escape(e) { for i in 0..256 { set[i] |= cls[i]; } continue; }
                        set[escape(e) as usize] = true;
                        continue;
                    }
                    if b.get(*at) == Some(&b'-') && b.get(*at + 1).is_some_and(|&d| d != b']') {
                        let hi = b[*at + 1];
                        *at += 2;
                        for x in c..=hi { set[x as usize] = true; }
                    } else {
                        set[c as usize] = true;
                    }
                }
                if negate { for x in set.iter_mut() { *x = !*x; } }
                Atom::Class(set)
            }
            b'\\' => {
                let Some(&e) = b.get(*at) else { return Err(*at) };
                *at += 1;
                match class_escape(e) { Some(cls) => Atom::Class(cls), None => Atom::Byte(escape(e)) }
            }
            b'*' | b'+' | b'?' => return Err(*at - 1),
            other => Atom::Byte(other),
        };
        let (min, max) = match b.get(*at) {
            Some(b'*') => { *at += 1; (0, usize::MAX) }
            Some(b'+') => { *at += 1; (1, usize::MAX) }
            Some(b'?') => { *at += 1; (0, 1) }
            _ => (1, 1),
        };
        alts.last_mut().unwrap().push(Node2 { atom, min, max });
    }
    Ok(Regex { alts })
}

fn escape(e: u8) -> u8 { match e { b'n' => b'\n', b't' => b'\t', b'r' => b'\r', other => other } }

fn class_escape(e: u8) -> Option<Box<[bool; 256]>> {
    let test: fn(u8) -> bool = match e.to_ascii_lowercase() {
        b'd' => |b| b.is_ascii_digit(),
        b'w' => |b| b.is_ascii_alphanumeric() || b == b'_',
        b's' => |b| b.is_ascii_whitespace(),
        _ => return None,
    };
    let mut set = Box::new([false; 256]);
    for i in 0..256 { set[i] = test(i as u8) != e.is_ascii_uppercase(); }
    Some(set)
}

#[cfg(test)]
mod tests {
    use super::Regex;

    #[test]
    fn regexes() {
        let m = |re: &str, t: &str| Regex::new(re).unwrap().is_match(t);
        assert!(m("^[A-Z][A-Z0-9_]+$", "MAX_LEN"));
        assert!(!m("^[A-Z][A-Z0-9_]+$", "Max"));
        assert!(m("^[A-Z]", "Vec"));
        assert!(!m("^[A-Z]", "vec"));
        assert!(m("a(b|c)*d", "xxabcbd"));
        assert!(!m("a(b|c)+d", "ad"));
        assert!(m("^\\d+$", "123"));
        assert!(m("^(u|i)(8|16|32|64|128|size)$", "usize"));
        assert!(!m("^(u|i)(8|16|32|64|128|size)$", "usizes"));
        assert!(m("colou?r", "color"));
        assert!(m("[^a-z]", "abc1"));
        assert!(!m("^[^a-z]+$", "abc"));
        assert!(m("^$", ""));
        assert!(m("a.c", "abc"));
        assert!(Regex::new("*a").is_err());
        assert!(Regex::new("(a").is_err());
    }
}
