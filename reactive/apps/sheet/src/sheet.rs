//! The engine: a collection of formulas, a family of their values.

use crate::formula::{Fault, Formula, Ref, Value};
use craft_planes::{Cx, Effect, Family, Input, Keyed, Shared};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

/// A cell and what to put there; `None` clears it.
pub type Edit = (Ref, Option<Arc<Formula>>);

pub struct Sheet {
    cx: Cx<Shared>,
    cells: Keyed<Ref, Arc<Formula>>,
    values: Family<Ref, Value>,
    /// The cells on a cycle. The graph panics when a rule reads itself, so
    /// cycles are found in the formulas (`relink`) before any value is read.
    circular: Input<BTreeSet<Ref>>,
    watched: BTreeMap<Ref, Effect>,
    changes: Arc<Mutex<Vec<(Ref, Value)>>>,
    evaluated: Arc<AtomicU64>,
    undo: Vec<Vec<Edit>>,
    redo: Vec<Vec<Edit>>,
}

/// A cell's value, as a rule or the host reads it.
fn read(cx: &Cx<Shared>, cells: Keyed<Ref, Arc<Formula>>, values: Family<Ref, Value>, at: Ref) -> Value {
    match cx.get(cells, &at).map(|f| &**f) {
        None => Value::Empty,
        // Constants need no member of their own.
        Some(Formula::Constant(v)) => v.clone(),
        Some(_) => cx.at(values, &at).clone(),
    }
}

impl Default for Sheet {
    fn default() -> Self {
        Self::new()
    }
}

impl Sheet {
    pub fn new() -> Sheet {
        let mut cx = Cx::<Shared>::new();
        let cells = cx.keyed::<Ref, Arc<Formula>>();
        let circular = cx.input(BTreeSet::new());
        let on_cycle = cx.members_of(circular);
        let evaluated = Arc::new(AtomicU64::new(0));
        let count = evaluated.clone();
        let values = cx.recursive_family(move |cx, values, at: &Ref| {
            count.fetch_add(1, Relaxed);
            let Some(formula) = cx.get(cells, at) else { return Value::Empty };
            if on_cycle.is(cx, at) {
                return Value::Error(Fault::Cycle);
            }
            formula.eval(&|r| read(cx, cells, values, r))
        });
        Sheet { cx, cells, values, circular, watched: BTreeMap::new(), changes: Arc::default(), evaluated, undo: Vec::new(), redo: Vec::new() }
    }

    pub fn value(&self, at: Ref) -> Value {
        read(&self.cx, self.cells, self.values, at)
    }

    pub fn formula(&self, at: Ref) -> Option<&Formula> {
        self.cx.get(self.cells, &at).map(|f| &**f)
    }

    /// The cells holding something, by row then column.
    pub fn cells(&self) -> Vec<(Ref, &Formula)> {
        let mut all: Vec<_> = self.cx.iter(self.cells).map(|(r, f)| (*r, &**f)).collect();
        all.sort_unstable_by_key(|c| c.0);
        all
    }

    /// One past the last row and column in use.
    pub fn extent(&self) -> (u32, u32) {
        self.cx.iter(self.cells).fold((0, 0), |(rows, cols), (r, _)| (rows.max(r.row + 1), cols.max(r.col + 1)))
    }

    /// Puts `text` in a cell, as a user types it.
    pub fn set(&mut self, at: Ref, text: &str) {
        self.edit(vec![(at, Formula::parse(text).map(Arc::new))]);
    }

    /// Makes several edits as one: watchers see only the end, and one undo
    /// takes them all back.
    pub fn edit(&mut self, edits: Vec<Edit>) {
        let back = self.apply(edits);
        if !back.is_empty() {
            self.undo.push(back);
            self.redo.clear();
        }
    }

    /// Replaces the whole sheet. Not undoable.
    pub fn load(&mut self, cells: Vec<Edit>) {
        let mut edits: Vec<Edit> = self.cx.keys(self.cells).map(|r| (*r, None)).collect();
        edits.extend(cells);
        self.apply(edits);
        (self.undo, self.redo) = Default::default();
    }

    pub fn undo(&mut self) -> bool {
        let Some(edits) = self.undo.pop() else { return false };
        let back = self.apply(edits);
        self.redo.push(back);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(edits) = self.redo.pop() else { return false };
        let back = self.apply(edits);
        self.undo.push(back);
        true
    }

    /// Applies `edits`; the edits that take them back.
    fn apply(&mut self, edits: Vec<Edit>) -> Vec<Edit> {
        let (cells, values, circular) = (self.cells, self.values, self.circular);
        self.cx.transaction(|cx| {
            let mut before = BTreeMap::new();
            for (at, formula) in edits {
                let old = cx.get(cells, &at).cloned();
                if old == formula {
                    continue;
                }
                before.entry(at).or_insert(old);
                match formula {
                    Some(f) => cx.insert(cells, at, f),
                    None => drop(cx.remove(cells, &at)),
                }
            }
            // A cell edited twice may end as it began: nothing to undo.
            before.retain(|at, old| cx.get(cells, at) != old.as_ref());
            let (cycles, order) = relink(cx, cells, &cx[circular], before.keys().copied());
            cx.set(circular, cycles);
            // A member's first run recurses into the members it reads, so a
            // long chain made at once overflows the stack. Sources first,
            // each run finds what it reads already made. (Later updates
            // walk an explicit stack and need no order.) Before the
            // transaction ends: its effects read values too.
            for at in order {
                cx.at(values, &at);
            }
            before.into_iter().collect()
        })
    }

    /// Reports the cell's value now and whenever it changes, to
    /// [`changes`](Self::changes).
    pub fn watch(&mut self, at: Ref) {
        if self.watched.contains_key(&at) {
            return;
        }
        let (cells, values, changes) = (self.cells, self.values, self.changes.clone());
        let effect = self.cx.effect(move |cx| read(cx, cells, values, at), move |_, v| changes.lock().unwrap().push((at, v)));
        self.watched.insert(at, effect);
        self.cx.flush();
    }

    pub fn unwatch(&mut self, at: Ref) -> bool {
        let Some(effect) = self.watched.remove(&at) else { return false };
        self.cx.dispose(effect);
        true
    }

    /// What the watched cells changed to since the last call.
    pub fn changes(&mut self) -> Vec<(Ref, Value)> {
        std::mem::take(&mut self.changes.lock().unwrap())
    }

    /// Brings every formula up to date on `threads` threads.
    pub fn settle(&mut self, threads: usize) {
        self.cx.settle_on(threads);
    }

    /// How many times a formula has been evaluated.
    pub fn evaluated(&self) -> u64 {
        self.evaluated.load(Relaxed)
    }

    /// The cells whose formulas name `at`.
    pub fn dependents(&self, at: Ref) -> Vec<Ref> {
        let names = |f: &Formula| {
            let mut found = false;
            f.each_ref(&mut |r| found |= r == at);
            found
        };
        self.cells().into_iter().filter(|(_, f)| names(f)).map(|(r, _)| r).collect()
    }
}

/// After `changed` cells were edited: the cells now on a cycle, and the
/// changed formulas ordered sources first.
///
/// An edit changes the edges out of the edited cells only, so a new cycle
/// goes through one of them, and an old one ends only if one was on it.
/// Tarjan's algorithm from those cells sees both, on its own stack.
fn relink(cx: &Cx<Shared>, cells: Keyed<Ref, Arc<Formula>>, old: &BTreeSet<Ref>, changed: impl Iterator<Item = Ref>) -> (BTreeSet<Ref>, Vec<Ref>) {
    let changed: BTreeSet<Ref> = changed.collect();
    let sources = |at: Ref| {
        let mut out = Vec::new();
        if let Some(f) = cx.get(cells, &at) {
            f.each_ref(&mut |r| {
                if matches!(cx.get(cells, &r).map(|f| &**f), Some(Formula::Expr(_))) {
                    out.push(r)
                }
            });
        }
        out
    };
    let is_expr = |at: &Ref| matches!(cx.get(cells, at).map(|f| &**f), Some(Formula::Expr(_)));
    let mut roots: Vec<Ref> = changed.iter().copied().filter(is_expr).collect();
    if changed.iter().any(|r| old.contains(r)) {
        roots.extend(old.iter().copied().filter(is_expr));
    }

    struct Node {
        index: usize,
        low: usize,
        open: bool,
    }
    let mut nodes: HashMap<Ref, Node> = HashMap::new();
    let mut open: Vec<Ref> = Vec::new();
    let mut cycles: BTreeSet<Ref> = old.iter().copied().filter(|r| !changed.contains(r)).collect();
    let mut order = Vec::new();
    for root in roots {
        if nodes.contains_key(&root) {
            continue;
        }
        let mut path: Vec<(Ref, Vec<Ref>, usize)> = Vec::new();
        let mut enter = Some(root);
        while enter.is_some() || !path.is_empty() {
            if let Some(at) = enter.take() {
                let index = nodes.len();
                nodes.insert(at, Node { index, low: index, open: true });
                open.push(at);
                path.push((at, sources(at), 0));
            }
            let (at, next, i) = path.last_mut().unwrap();
            let at = *at;
            if let Some(&to) = next.get(*i) {
                *i += 1;
                match nodes.get(&to) {
                    None => enter = Some(to),
                    Some(n) if n.open => {
                        let index = n.index;
                        let me = nodes.get_mut(&at).unwrap();
                        me.low = me.low.min(index);
                    }
                    Some(_) => {}
                }
                continue;
            }
            let own_source = next.contains(&at);
            path.pop();
            let (index, low) = (nodes[&at].index, nodes[&at].low);
            if let Some((parent, ..)) = path.last() {
                let parent = nodes.get_mut(parent).unwrap();
                parent.low = parent.low.min(low);
            }
            if low < index {
                continue;
            }
            // `at` and what is open above it reach each other.
            let from = open.iter().rposition(|r| *r == at).unwrap();
            let cycle = open.len() - from > 1 || own_source;
            for r in open.drain(from..) {
                nodes.get_mut(&r).unwrap().open = false;
                if cycle {
                    cycles.insert(r);
                } else {
                    cycles.remove(&r);
                }
                if changed.contains(&r) {
                    order.push(r);
                }
            }
        }
    }
    (cycles, order)
}
