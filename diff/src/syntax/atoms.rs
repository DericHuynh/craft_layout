//! Atoms from syntax leaves: each line cut where its tokens are, each
//! token with the kinds of the nodes above it.

use crate::atoms::{Atom, Atoms};
use crate::Side;
use alloc::vec::Vec;
use core::ops::Range;
use craft_syntax::Tree;
use hashbrown::HashMap;

/// One side's tokens: bytes and node path (a range of `paths`).
struct SideAtoms {
    starts: Vec<usize>,
    tokens: Vec<(Range<usize>, Range<u32>)>,
    paths: Vec<u32>,
}

impl SideAtoms {
    fn new(text: &str, tree: &Tree) -> SideAtoms {
        let mut out = SideAtoms { starts: super::line_starts(text.as_bytes()), tokens: Vec::new(), paths: Vec::new() };
        let mut known: HashMap<Vec<u32>, Range<u32>> = HashMap::new();
        // Depth-first, with the path of kinds down to each node.
        let mut path: Vec<u32> = Vec::new();
        let mut stack = alloc::vec![(tree.root(), 0usize)];
        while let Some((n, depth)) = stack.pop() {
            path.truncate(depth);
            path.push(n.kind_id() as u32);
            if n.child_count() == 0 {
                if n.range().is_empty() { continue; }
                let p = known.entry(path.clone()).or_insert_with(|| {
                    let at = out.paths.len() as u32;
                    out.paths.extend_from_slice(&path);
                    at..out.paths.len() as u32
                }).clone();
                out.tokens.push((n.range(), p));
                continue;
            }
            let start = stack.len();
            for (c, _) in n.children() { stack.push((c, depth + 1)); }
            stack[start..].reverse();
        }
        out
    }
}

/// Atoms from two parsed texts: the tokens of a line (cut to the line),
/// each with its node path from the root, and what lies between them
/// (whitespace) as atoms with no path. Built once per pair of trees.
pub struct SyntaxAtoms { sides: [SideAtoms; 2] }

impl SyntaxAtoms {
    pub fn new(before: (&str, &Tree), after: (&str, &Tree)) -> SyntaxAtoms {
        SyntaxAtoms { sides: [SideAtoms::new(before.0, before.1), SideAtoms::new(after.0, after.1)] }
    }
}

impl Atoms for SyntaxAtoms {
    fn atoms<'s>(&'s self, side: Side, line: usize, text: &'s str, out: &mut Vec<Atom<'s>>) {
        let s = &self.sides[side as usize];
        let Some(&lo) = s.starts.get(line) else { return crate::Words.atoms(side, line, text, out) };
        let hi = lo + text.len();
        let mut at = 0;
        let first = s.tokens.partition_point(|t| t.0.end <= lo);
        let gap = |from: usize, to: usize, out: &mut Vec<Atom<'s>>| {
            if from < to && text.is_char_boundary(from) && text.is_char_boundary(to) { out.push(Atom { text: &text[from..to], range: from..to, path: &[] }); }
        };
        for (r, p) in &s.tokens[first..] {
            if r.start >= hi { break; }
            let (a, b) = (r.start.max(lo) - lo, r.end.min(hi) - lo);
            if !text.is_char_boundary(a) || !text.is_char_boundary(b) || a < at { continue; }
            gap(at, a, out);
            out.push(Atom { text: &text[a..b], range: a..b, path: &s.paths[p.start as usize..p.end as usize] });
            at = b;
        }
        gap(at, text.len(), out);
    }
}
