//! Injections and locals, as tree-sitter's highlighter reads them, and
//! highlighting in layers: a language's own captures, references colored
//! as their definitions, and other languages' text (a fence's code in
//! Markdown, Markdown in Rust doc comments) highlighted by theirs.
//!
//! An injection query captures `@injection.content`, and names the
//! language with `@injection.language` (the captured text) or
//! `(#set! injection.language "name")`. `(#set! injection.combined)`
//! parses all of a pattern's contents as one text (joined by line
//! breaks); `#offset!` trims a content capture.
//!
//! A locals query captures `@local.scope`, `@local.definition` and
//! `@local.reference`: a reference resolves to the latest definition of
//! the same text before it in its scope or the scopes around it.

use crate::doc::Document;
use crate::highlight::{class_of, Class, Highlighter};
use crate::language::Language;
use crate::query::{Query, QueryError};
use crate::tree::Tree;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::ops::Range;

/// How deep injections nest (Markdown in Rust, Rust in that Markdown, …).
pub const MAX_LAYERS: usize = 4;

/// Text of another language inside a tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Injection {
    /// The language's name, as the query gives it.
    pub language: String,
    /// Its text: one range, or several parsed as one (combined).
    pub ranges: Vec<Range<usize>>,
}

/// The injections an injection `query` finds in `tree`, in text order.
pub fn injections(query: &Query, tree: &Tree, text: &str) -> Vec<Injection> {
    let content = query.capture_index("injection.content");
    let language = query.capture_index("injection.language");
    let mut out: Vec<Injection> = Vec::new();
    // Combined injections, by pattern and language: their index in `out`.
    let mut combined: Vec<(u32, String, usize)> = Vec::new();
    query.visit_under(tree.root(), text, &mut |pattern, caps| {
        let Some(content) = content else { return };
        let name = match language.and_then(|l| caps.iter().find(|c| c.index == l)) {
            Some(c) => String::from(text[c.range.clone()].trim()),
            None => match query.property(pattern, "injection.language") {
                Some(Some(name)) => String::from(name),
                _ => return,
            },
        };
        if name.is_empty() { return; }
        let together = query.property(pattern, "injection.combined").is_some();
        for c in caps.iter().filter(|c| c.index == content) {
            let range = query.range_of(pattern, c);
            if together {
                if let Some(&(_, _, i)) = combined.iter().find(|(p, n, _)| *p == pattern && *n == name) {
                    out[i].ranges.push(range);
                    continue;
                }
                combined.push((pattern, name.clone(), out.len()));
            }
            out.push(Injection { language: name.clone(), ranges: alloc::vec![range] });
        }
    });
    for inj in &mut out { inj.ranges.sort_by_key(|r| r.start); }
    out.sort_by_key(|i| i.ranges[0].start);
    out
}

/// A compiled locals query.
pub struct Locals {
    query: Query,
    scope: Option<u16>,
    definition: Option<u16>,
    reference: Option<u16>,
}

/// A reference and the definition it resolves to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resolved {
    pub reference: Range<usize>,
    pub definition: Range<usize>,
}

impl Locals {
    /// Compiles locals query `source` for `lang`.
    pub fn new(lang: Arc<Language>, source: &str) -> Result<Locals, QueryError> {
        let query = Query::new(lang, source)?;
        let scope = query.capture_index("local.scope");
        let definition = query.capture_index("local.definition");
        let reference = query.capture_index("local.reference");
        Ok(Locals { query, scope, definition, reference })
    }

    /// The query.
    pub fn query(&self) -> &Query { &self.query }

    /// Every reference in `tree` that resolves to a definition, in text
    /// order.
    pub fn resolve(&self, tree: &Tree, text: &str) -> Vec<Resolved> {
        // What the query captures: (start, end, what) with what 0 for a
        // scope, 1 a definition, 2 a reference.
        let mut found: Vec<(usize, usize, u8)> = Vec::new();
        self.query.visit_under(tree.root(), text, &mut |_, caps| {
            for c in caps {
                let what = if Some(c.index) == self.scope { 0 } else if Some(c.index) == self.definition { 1 } else if Some(c.index) == self.reference { 2 } else { continue };
                found.push((c.range.start, c.range.end, what));
            }
        });
        // Outer first, scopes before what they hold; a node that is a
        // definition is not also a reference.
        found.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)).then(a.2.cmp(&b.2)));
        found.dedup_by(|b, a| a.0 == b.0 && a.1 == b.1 && (a.2 == b.2 || (a.2 == 1 && b.2 == 2)));
        // The open scopes (end, their definitions), the document's first.
        let mut scopes: Vec<(usize, Vec<Range<usize>>)> = alloc::vec![(usize::MAX, Vec::new())];
        let mut out = Vec::new();
        for (start, end, what) in found {
            while scopes.len() > 1 && scopes.last().is_some_and(|s| s.0 <= start) { scopes.pop(); }
            match what {
                0 => scopes.push((end, Vec::new())),
                1 => scopes.last_mut().expect("the document's scope").1.push(start..end),
                _ => {
                    let name = &text[start..end];
                    let def = scopes.iter().rev().find_map(|(_, defs)| defs.iter().rev().find(|d| &text[(*d).clone()] == name));
                    if let Some(d) = def { out.push(Resolved { reference: start..end, definition: d.clone() }); }
                }
            }
        }
        out
    }
}

/// A language's highlighting: its highlight query, and its injection and
/// locals queries if it has them.
pub struct HighlightConfig {
    pub highlighter: Highlighter,
    pub injections: Option<Query>,
    pub locals: Option<Locals>,
}

impl HighlightConfig {
    /// Compiles the queries for `lang` (an empty source: none).
    pub fn new(lang: Arc<Language>, highlights: &str, injections: &str, locals: &str) -> Result<HighlightConfig, QueryError> {
        let highlighter = Highlighter::new(lang.clone(), highlights)?;
        let injections = if injections.trim().is_empty() { None } else { Some(Query::new(lang.clone(), injections)?) };
        let locals = if locals.trim().is_empty() { None } else { Some(Locals::new(lang, locals)?) };
        Ok(HighlightConfig { highlighter, injections, locals })
    }

    /// The language.
    pub fn language(&self) -> &Arc<Language> { self.highlighter.query().language() }
}

/// A run of text and its capture's name (in the highlight query of the
/// layer that colors it).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedSpan<'c> {
    pub range: Range<usize>,
    pub name: &'c str,
}

impl NamedSpan<'_> {
    /// What it colors as.
    pub fn class(&self) -> Option<Class> { class_of(self.name) }
}

/// The spans of `tree` (of `text`) in layers: `config`'s highlighting,
/// references painted as their definitions, and each injection's text
/// highlighted by the language `resolve` gives for its name (painted over
/// the host's). Disjoint and in text order.
pub fn highlight<'c>(config: &'c HighlightConfig, tree: &Tree, text: &str, resolve: &dyn Fn(&str) -> Option<&'c HighlightConfig>) -> Vec<NamedSpan<'c>> {
    layer(config, tree, text, resolve, 1)
}

fn layer<'c>(config: &'c HighlightConfig, tree: &Tree, text: &str, resolve: &dyn Fn(&str) -> Option<&'c HighlightConfig>, depth: usize) -> Vec<NamedSpan<'c>> {
    let h = &config.highlighter;
    let mut spans: Vec<NamedSpan<'c>> = h.spans(tree, text).into_iter().map(|s| NamedSpan { range: s.range, name: h.capture_name(s.capture) }).collect();
    if let Some(locals) = &config.locals {
        // A reference takes its definition's capture.
        let mut refs: Vec<NamedSpan<'c>> = Vec::new();
        for r in locals.resolve(tree, text) {
            let i = spans.partition_point(|s| s.range.end <= r.definition.start);
            let Some(def) = spans.get(i) else { continue };
            if def.range != r.definition { continue; }
            refs.push(NamedSpan { range: r.reference, name: def.name });
        }
        spans = overlay(spans, refs);
    }
    if depth >= MAX_LAYERS { return spans; }
    let Some(q) = &config.injections else { return spans };
    for inj in injections(q, tree, text) {
        let Some(inner) = resolve(&inj.language) else { continue };
        // The pieces, joined by line breaks: (start in the joined text,
        // start in `text`, length).
        let mut joined = String::new();
        let mut pieces: Vec<(usize, usize, usize)> = Vec::new();
        for r in &inj.ranges {
            if r.start >= r.end || r.end > text.len() || !text.is_char_boundary(r.start) || !text.is_char_boundary(r.end) { continue; }
            if !joined.is_empty() { joined.push('\n'); }
            pieces.push((joined.len(), r.start, r.end - r.start));
            joined.push_str(&text[r.clone()]);
        }
        if pieces.is_empty() { continue; }
        let doc = Document::parse(inner.language().clone(), joined.as_str());
        let local = layer(inner, doc.tree(), &joined, resolve, depth + 1);
        // Back to `text`'s offsets, split where the pieces were joined.
        let mut top = Vec::with_capacity(local.len());
        let mut p = 0;
        for s in local {
            let mut at = s.range.start;
            while at < s.range.end {
                while p + 1 < pieces.len() && pieces[p + 1].0 <= at { p += 1; }
                let (j, t, len) = pieces[p];
                let end = s.range.end.min(j + len);
                if at >= j && end > at { top.push(NamedSpan { range: t + (at - j)..t + (end - j), name: s.name }); }
                at = if end > at { end } else { pieces.get(p + 1).map_or(s.range.end, |q| q.0) };
            }
        }
        spans = overlay(spans, top);
    }
    spans
}

/// `top`'s spans painted over `base`'s (both disjoint and in order).
fn overlay<'c>(base: Vec<NamedSpan<'c>>, top: Vec<NamedSpan<'c>>) -> Vec<NamedSpan<'c>> {
    if top.is_empty() { return base; }
    let mut out = Vec::with_capacity(base.len() + top.len());
    let mut t = 0;
    for b in base {
        let mut at = b.range.start;
        while at < b.range.end {
            while t < top.len() && top[t].range.end <= at { t += 1; }
            let Some(cover) = top.get(t) else { break };
            if cover.range.start >= b.range.end { break; }
            if cover.range.start > at { out.push(NamedSpan { range: at..cover.range.start, name: b.name }); }
            at = cover.range.end;
        }
        if at < b.range.end { out.push(NamedSpan { range: at..b.range.end, name: b.name }); }
    }
    out.extend(top);
    out.sort_by_key(|s| s.range.start);
    out
}
