//! A diff laid out as rows: what a view draws, headless.
//!
//! [`layout`] cuts a diff into *regions*: the changed lines with
//! `context` unchanged lines around them, and any lines the caller forces
//! into view (OSC 1717 forces every line git's patch changes, so each has a
//! row). Each region is a list of [`Row`]s, stacked as a unified diff
//! shows them (deletions before additions); [`side_by_side`] pairs them
//! into two columns. A changed line paired with its new version carries
//! the byte ranges that changed (`intraline.rs`).
//!
//! A finer diff than lines can say instead what changed in each changed
//! line ([`LineSpans`]; the structural diff, `syntax/`, does): then every
//! changed line it answers for carries its spans, paired or not, and a line
//! with none (only reindented, say) shows as changed with nothing marked.
//! The rows themselves, and so the lines shown, are the same either way.

use crate::atoms::Atoms;
use crate::intern::display;
use crate::lines::LineDiff;
use crate::Side;
use alloc::vec::Vec;
use core::ops::Range;

/// What a row shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowKind { Same, Deleted, Added }

/// A row: its kind, its before and after line (places from 0), whether the
/// line moved, whether it is paired with its other version (a deletion
/// with the addition it became), and the byte ranges of its display text
/// that changed (`None`: the whole line changed; or unchanged).
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub kind: RowKind,
    pub old: Option<u32>,
    pub new: Option<u32>,
    pub moved: bool,
    pub paired: bool,
    pub spans: Option<Vec<Range<usize>>>,
}

/// What a finer diff says about one changed line: the byte ranges of its
/// display text that truly changed (empty: none did), and whether all it
/// holds that is not unchanged moved.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Finer {
    pub spans: Vec<Range<usize>>,
    pub moved: bool,
}

/// A finer diff than lines, asked about changed lines (places from 0):
/// `None` where it has no answer (the atoms decide).
pub trait LineSpans {
    fn line(&self, side: Side, line: usize) -> Option<Finer>;
}

/// A shown region: its rows, how many unchanged lines were hidden before
/// it, and how many lines of each side come before it.
#[derive(Clone, Debug, PartialEq)]
pub struct Region {
    pub rows: Vec<Row>,
    pub skipped: usize,
    pub before: [usize; 2],
}

impl Region {
    /// The lines of each side it shows.
    pub fn ranges(&self) -> [Range<usize>; 2] {
        let count = |f: fn(&Row) -> Option<u32>| self.rows.iter().filter(|r| f(r).is_some()).count();
        [self.before[0]..self.before[0] + count(|r| r.old), self.before[1]..self.before[1] + count(|r| r.new)]
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Step { Same(u32, u32), Del(u32), Add(u32) }

/// Cuts a diff into regions (see the module docs). `lines` are each side's
/// lines with their newlines; `force` the before and after lines that must
/// be shown.
pub fn layout(diff: &LineDiff, lines: [&[&[u8]]; 2], context: usize, force: [&[usize]; 2], atoms: &dyn Atoms) -> Vec<Region> {
    layout_with(diff, lines, context, force, atoms, None)
}

/// [`layout`], with a finer diff deciding each changed line's spans.
pub fn layout_with(diff: &LineDiff, lines: [&[&[u8]]; 2], context: usize, force: [&[usize]; 2], atoms: &dyn Atoms, finer: Option<&dyn LineSpans>) -> Vec<Region> {
    // The alignment: every line once, in order, deletions before additions.
    let mut steps = Vec::with_capacity(diff.lens[0].max(diff.lens[1]) + 8);
    let (mut i, mut j) = (0u32, 0u32);
    for &(pi, pj) in diff.pairs.iter().chain(core::iter::once(&(diff.lens[0] as u32, diff.lens[1] as u32))) {
        while i < pi { steps.push(Step::Del(i)); i += 1; }
        while j < pj { steps.push(Step::Add(j)); j += 1; }
        if (pi as usize) < diff.lens[0] { steps.push(Step::Same(pi, pj)); i += 1; j += 1; }
    }
    // Shown: changes, forced lines, and `context` steps around changes.
    let mut forced = [alloc::vec![false; diff.lens[0]], alloc::vec![false; diff.lens[1]]];
    for s in 0..2 { for &l in force[s] { if l < forced[s].len() { forced[s][l] = true; } } }
    let mut shown = alloc::vec![false; steps.len()];
    let mut last_change: Option<usize> = None;
    for (t, step) in steps.iter().enumerate() {
        let hit = match *step { Step::Same(o, n) => forced[0][o as usize] || forced[1][n as usize], _ => true };
        if !matches!(step, Step::Same(..)) {
            for s in shown[t.saturating_sub(context)..t].iter_mut() { *s = true; }
            last_change = Some(t);
        }
        if hit || last_change.is_some_and(|c| t - c <= context) { shown[t] = true; }
    }
    // Regions: runs of shown steps.
    let mut out = Vec::new();
    let mut seen = [0usize; 2];
    let mut skipped = 0;
    let mut t = 0;
    while t < steps.len() {
        if !shown[t] {
            skipped += 1;
            if let Step::Same(..) = steps[t] { seen[0] += 1; seen[1] += 1; }
            t += 1;
            continue;
        }
        let start = t;
        while t < steps.len() && shown[t] { t += 1; }
        let mut rows: Vec<Row> = steps[start..t].iter().map(|&s| match s {
            Step::Same(o, n) => Row { kind: RowKind::Same, old: Some(o), new: Some(n), moved: false, paired: false, spans: None },
            Step::Del(o) => Row { kind: RowKind::Deleted, old: Some(o), new: None, moved: diff.moved[0][o as usize], paired: false, spans: None },
            Step::Add(n) => Row { kind: RowKind::Added, old: None, new: Some(n), moved: diff.moved[1][n as usize], paired: false, spans: None },
        }).collect();
        paint(&mut rows, lines, atoms);
        if let Some(finer) = finer { refine(&mut rows, finer); }
        let region = Region { rows, skipped, before: seen };
        let [r0, r1] = region.ranges();
        seen = [r0.end, r1.end];
        out.push(region);
        skipped = 0;
    }
    out
}

/// Pairs each run of deletions with the additions after it, and marks the
/// changed spans of the pairs.
fn paint(rows: &mut [Row], lines: [&[&[u8]]; 2], atoms: &dyn Atoms) {
    let mut t = 0;
    while t < rows.len() {
        if rows[t].kind == RowKind::Same { t += 1; continue; }
        let start = t;
        while t < rows.len() && rows[t].kind == RowKind::Deleted { t += 1; }
        let mid = t;
        while t < rows.len() && rows[t].kind == RowKind::Added { t += 1; }
        let text = |s: usize, l: u32| core::str::from_utf8(display(lines[s][l as usize])).ok();
        let dels: Option<Vec<(usize, &str)>> = rows[start..mid].iter().map(|r| text(0, r.old.unwrap()).map(|x| (r.old.unwrap() as usize, x))).collect();
        let adds: Option<Vec<(usize, &str)>> = rows[mid..t].iter().map(|r| text(1, r.new.unwrap()).map(|x| (r.new.unwrap() as usize, x))).collect();
        // A line that is not UTF-8 is shown wholly changed.
        let (Some(dels), Some(adds)) = (dels, adds) else { continue };
        for (i, j, p) in crate::intraline::pair_lines(atoms, &dels, &adds) {
            rows[start + i].spans = Some(p.before);
            rows[mid + j].spans = Some(p.after);
            rows[start + i].paired = true;
            rows[mid + j].paired = true;
        }
    }
}

/// Gives each changed row the spans a finer diff has for its line.
fn refine(rows: &mut [Row], finer: &dyn LineSpans) {
    for row in rows {
        let answer = match row.kind {
            RowKind::Same => continue,
            RowKind::Deleted => finer.line(Side::Before, row.old.unwrap() as usize),
            RowKind::Added => finer.line(Side::After, row.new.unwrap() as usize),
        };
        if let Some(f) = answer {
            row.spans = Some(f.spans);
            row.moved |= f.moved;
        }
    }
}

/// A row of two columns: indexes into a region's rows (`None`: blank).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SideRow { pub left: Option<usize>, pub right: Option<usize> }

/// A region's rows in two columns: unchanged lines across from each other,
/// a deletion across from the addition it became, other changes side by
/// side in order.
pub fn side_by_side(rows: &[Row]) -> Vec<SideRow> {
    let mut out = Vec::new();
    let mut t = 0;
    while t < rows.len() {
        if rows[t].kind == RowKind::Same { out.push(SideRow { left: Some(t), right: Some(t) }); t += 1; continue; }
        let start = t;
        while t < rows.len() && rows[t].kind == RowKind::Deleted { t += 1; }
        let mid = t;
        while t < rows.len() && rows[t].kind == RowKind::Added { t += 1; }
        // Pairs are the paired rows, in order on both sides.
        let dels: Vec<usize> = (start..mid).collect();
        let adds: Vec<usize> = (mid..t).collect();
        let (mut i, mut j) = (0, 0);
        while i < dels.len() || j < adds.len() {
            let di = dels[i..].iter().position(|&r| rows[r].paired).map_or(dels.len(), |p| i + p);
            let aj = adds[j..].iter().position(|&r| rows[r].paired).map_or(adds.len(), |p| j + p);
            // Unpaired rows before the next pair, side by side.
            while i < di || j < aj {
                out.push(SideRow { left: (i < di).then(|| dels[i]), right: (j < aj).then(|| adds[j]) });
                if i < di { i += 1; }
                if j < aj { j += 1; }
            }
            if i < dels.len() && j < adds.len() {
                out.push(SideRow { left: Some(dels[i]), right: Some(adds[j]) });
                i += 1;
                j += 1;
            }
        }
    }
    out
}
