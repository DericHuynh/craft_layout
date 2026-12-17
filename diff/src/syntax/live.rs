//! The structural diff kept through edits, in a craft_planes context.
//!
//! [`LiveSyntax`] holds two craft_syntax documents and a [`LiveDiff`] of
//! their lines. An edit ([`LiveSyntax::edit`]) is a byte splice of one
//! side:
//!
//! 1. the document takes it and parses again, reusing every subtree the
//!    edit left alone (their node ids stay);
//! 2. the lines it touched are spliced into the line diff, which diffs
//!    again only between the nearest anchors that stand;
//! 3. the hunks are read from the line diff's changed sets, and the
//!    [`Matcher`] diffs again only the groups whose roots are new: a group
//!    the edit did not reach has the same root ids, so its cached local
//!    diff stands; moves across groups are found again from what the
//!    groups left.
//!
//! The answers are `Members` sets, so a row asking about its own token or
//! line reruns only when that answer flips:
//! - `changed[side]` and `moved[side]`: tokens by node id (`NodeId.0`);
//! - `changed_lines[side]`: lines (the line diff's keys) holding a token
//!   that truly changed.
//!
//! Each is a [`LineSet`] changed by the difference from its last version,
//! so a version shares all but the changed paths with the one before.
//! The result equals the diff from scratch of the two texts
//! (`tests/structural_incremental.rs`).

use super::structure::{line_starts, Matcher, SideText, Structure, Work};
use crate::engine::Side;
use crate::live::LiveDiff;
use crate::set::LineSet;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::ops::Range;
use craft_planes::{Brand, Cx, Dynamic, Input, Local, Members, Outlives, Under};
use craft_syntax::{Document, Language};

/// The sets kept: changed and moved tokens, changed lines, per side.
const SETS: usize = 6;

/// Two documents, their line diff and their structural diff, kept through
/// edits (see the module docs).
pub struct LiveSyntax<B: Brand = Dynamic> {
    /// The line diff, its documents and its sets.
    pub lines: LiveDiff<B>,
    docs: [Document; 2],
    starts: [Vec<usize>; 2],
    matcher: Matcher,
    structure: Structure,
    inputs: [Input<LineSet, B>; SETS],
    sets: [LineSet; SETS],
    keys: [Vec<u64>; SETS],
    /// Tokens (node ids) that truly changed, per side.
    pub changed: [Members<u64, LineSet, B>; 2],
    /// Tokens (node ids) that moved, per side.
    pub moved: [Members<u64, LineSet, B>; 2],
    /// Lines (keys) holding a token that truly changed, per side.
    pub changed_lines: [Members<u64, LineSet, B>; 2],
}

impl<B: Brand + Under<B>> LiveSyntax<B> where u64: Outlives<B>, String: Outlives<B>, LineSet: Outlives<B> {
    /// Parses and diffs two texts, and puts the answers in `cx` (of any
    /// brand: a UI's context, whose rows read the answers).
    pub fn new(cx: &mut Cx<Local, B>, lang: Arc<Language>, before: &str, after: &str) -> Self {
        let lines = LiveDiff::new(cx, before.as_bytes(), after.as_bytes());
        let docs = [Document::parse(lang.clone(), String::from(before)), Document::parse(lang, String::from(after))];
        let starts = [line_starts(before.as_bytes()), line_starts(after.as_bytes())];
        let inputs: [Input<LineSet, B>; SETS] = core::array::from_fn(|_| cx.input(LineSet::new()));
        let member = |cx: &mut Cx<Local, B>, i: usize| cx.members_of(inputs[i]);
        let changed = [member(cx, 0), member(cx, 1)];
        let moved = [member(cx, 2), member(cx, 3)];
        let changed_lines = [member(cx, 4), member(cx, 5)];
        let mut live = LiveSyntax { lines, docs, starts, matcher: Matcher::new(), structure: Structure::default(), inputs, sets: Default::default(), keys: Default::default(), changed, moved, changed_lines };
        cx.transaction(|cx| live.update(cx));
        live
    }

    pub fn doc(&self, side: Side) -> &Document { &self.docs[side as usize] }
    /// The structural diff as it stands.
    pub fn structure(&self) -> &Structure { &self.structure }
    /// Where each line of a side starts.
    pub fn starts(&self, side: Side) -> &[usize] { &self.starts[side as usize] }
    /// What the last structural diff cost.
    pub fn work(&self) -> Work { self.matcher.work() }

    /// Replaces bytes `range` of `side` by `with` (on char boundaries),
    /// and updates both diffs and the sets in one transaction.
    pub fn edit(&mut self, cx: &mut Cx<Local, B>, side: Side, range: Range<usize>, with: &str) {
        let s = side as usize;
        let text = self.docs[s].text();
        let starts = &self.starts[s];
        let n = starts.len();
        let line_of = |b: usize| starts.partition_point(|&x| x <= b).saturating_sub(1);
        // The whole lines the edit touches: from the line holding its start
        // to the line holding its end, that line's newline included.
        let (l0, l1) = if n == 0 { (0, 0) } else { (line_of(range.start), (line_of(range.end) + 1).min(n)) };
        let lo = starts.get(l0).copied().unwrap_or(text.len());
        let hi = starts.get(l1).copied().unwrap_or(text.len());
        let new_hi = hi + with.len() - range.len();
        self.docs[s].edit(range, with);
        let region: Vec<u8> = self.docs[s].text().as_bytes()[lo..new_hi].to_vec();
        let inserted = crate::split_lines(&region);
        let mut fresh: Vec<usize> = Vec::with_capacity(n + inserted.len());
        fresh.extend_from_slice(&self.starts[s][..l0]);
        fresh.extend(line_starts(&region).into_iter().map(|x| x + lo));
        fresh.extend(self.starts[s][l1..].iter().map(|&x| x + new_hi - hi));
        self.starts[s] = fresh;
        cx.transaction(|cx| {
            self.lines.splice(cx, side, l0, l1 - l0, &inserted);
            self.docs[s].reparse();
            self.update(cx);
        });
    }

    /// The structural diff again (the matcher reusing what stands), and
    /// the sets by their differences.
    fn update(&mut self, cx: &mut Cx<Local, B>) {
        let sides: [SideText<'_>; 2] = core::array::from_fn(|s| SideText { text: self.docs[s].text(), tree: self.docs[s].tree(), starts: &self.starts[s] });
        let hunks = self.lines.engine().hunks();
        self.structure = self.matcher.diff(sides, &hunks);
        let engine = self.lines.engine();
        let mut keys: [Vec<u64>; SETS] = Default::default();
        for s in 0..2 {
            let side = if s == 0 { Side::Before } else { Side::After };
            let starts = &self.starts[s];
            let line_of = |b: usize| starts.partition_point(|&x| x <= b).saturating_sub(1);
            for m in &self.structure.marks[s] {
                if m.moved { keys[2 + s].push(m.id.0); continue; }
                keys[s].push(m.id.0);
                for r in m.changed() {
                    for l in line_of(r.start)..=line_of(r.end - 1) {
                        let Some(k) = engine.order(side).key_at(l) else { continue };
                        if engine.changed(side).contains(&k) { keys[4 + s].push(k); }
                    }
                }
            }
        }
        for i in 0..SETS {
            keys[i].sort_unstable();
            keys[i].dedup();
            if keys[i] == self.keys[i] { continue; }
            // The difference, by a merge of the two sorted lists.
            let (old, new) = (&self.keys[i], &keys[i]);
            let (mut a, mut b) = (0, 0);
            while a < old.len() || b < new.len() {
                match (old.get(a), new.get(b)) {
                    (Some(x), Some(y)) if x == y => { a += 1; b += 1; }
                    (Some(x), Some(y)) if x < y => { self.sets[i].remove(x); a += 1; }
                    (Some(x), None) => { self.sets[i].remove(x); a += 1; }
                    (_, Some(y)) => { self.sets[i].insert(*y); b += 1; }
                    (None, None) => unreachable!(),
                }
            }
            cx.set(self.inputs[i], self.sets[i].clone());
        }
        self.keys = keys;
    }
}
