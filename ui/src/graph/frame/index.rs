//! Child indexes: a parent with a long child list keeps runs of its
//! children with the device rows their extents span, so a damage
//! rectangle finds the children meeting it without listing them all.
//!
//! Invariants:
//! - `children_meeting` returns, in paint order, every child whose extent
//!   may meet the rows, as a scan of all the children would.
//! - The index stays in step with inserts, removals and shifts
//!   (`Graph::index_insert`, `Graph::index_remove`, `Run::shift`).

use super::*;

/// A parent's children in paint order with their extents' vertical spans,
/// for finding the few that meet a band without visiting them all: in
/// runs of about `RUN` children, each with the span all of its children's
/// may reach. Kept as children come (`index_insert`), go (`index_remove`)
/// and change extent (`index_note`), so that a long list's index is not
/// built again for a row added or moved; rebuilt after the children's
/// order changes (`Graph::drop_index`).
pub(crate) struct ChildIndex {
    pub(super) runs: core::cell::RefCell<Vec<Rc<Run>>>,
    /// Which index its runs are of (`Run::owner`).
    pub(super) id: u64,
    /// In the order of the children's links, so kept as they change:
    /// else (z-indexed children) dropped at any change.
    pub(super) linked: bool,
}

/// A run of a `ChildIndex`'s children. Its children's offsets (`Node::at`)
/// are their own plus `shift`, which moves them all at once.
pub(crate) struct Run {
    pub(crate) shift: core::cell::Cell<(i32, i32)>,
    pub(super) owner: u64,
    pub(super) rows: core::cell::RefCell<Rows>,
}

/// A run's children and their extents' spans, less the run's shift; and
/// bounds on those (not tight once a child's extent shrinks, until the run
/// is next read through).
#[derive(Default)]
pub(super) struct Rows {
    pub(super) children: Vec<El>,
    pub(super) tops: Vec<i32>,
    pub(super) bottoms: Vec<i32>,
    /// Whether each moves with a shift of its run alone (`plain`).
    pub(super) plain: Vec<bool>,
    /// How many are not.
    pub(super) odd: u32,
    pub(super) top_min: i32,
    pub(super) bottom_max: i32,
}

impl Rows {
    pub(super) fn span(data: &Node) -> (i32, i32) {
        let extent = moved_rect(data.extent.get(), data.own_at());
        if damage::is_empty(&extent) { (i32::MAX, i32::MIN) } else { (extent.y0, extent.y1) }
    }

    /// Whether what paint keeps of a child moves with its offset alone, as
    /// `slide` moves a row: no clip, effect, rotation or z-order of its
    /// own, and its segment local (or waiting).
    pub(super) fn plain(data: &Node) -> bool {
        !clips(data) && !data.effect_root && !rotates(data) && data.z_children == 0 && (data.segment.local().is_some() || data.stale)
    }

    pub(super) fn set_plain(&mut self, k: usize, plain: bool) {
        if self.plain[k] != plain {
            self.plain[k] = plain;
            if plain { self.odd -= 1 } else { self.odd += 1 }
        }
    }

    pub(super) fn widen(&mut self, (top, bottom): (i32, i32)) {
        self.top_min = self.top_min.min(top);
        self.bottom_max = self.bottom_max.max(bottom);
    }
}

crate::local::window_local! {
    // Child indexes made so far: each one's `id`.
    static INDEXES: core::cell::Cell<u64> = core::cell::Cell::new(0);
}

/// Children are indexed from this many on; fewer are just visited.
pub(super) const INDEX_FROM: usize = 64;

/// Children in a run, about (a run splits at twice as many).
pub(super) const RUN: usize = 64;

impl ChildIndex {
    /// The index of `children` (in paint order), taking each into its
    /// run: its offset is folded into its own.
    pub(super) fn build(children: &[ElView<'_>], linked: bool) -> ChildIndex {
        let mut runs = Vec::with_capacity(children.len() / RUN + 1);
        let id = INDEXES.with(|n| { let id = n.get() + 1; n.set(id); id });
        for chunk in children.chunks(RUN) {
            let run = Rc::new(Run { shift: core::cell::Cell::new((0, 0)), owner: id, rows: core::cell::RefCell::new(Rows { top_min: i32::MAX, bottom_max: i32::MIN, ..Rows::default() }) });
            {
                let mut rows = run.rows.borrow_mut();
                for child in chunk {
                    let Some(data) = child.context() else { continue };
                    let at = data.at();
                    data.set_run(Some(run.clone()));
                    data.at.set(at);
                    data.set_run_at(rows.children.len() as u32);
                    let span = Rows::span(data);
                    rows.children.push(child.id());
                    rows.tops.push(span.0);
                    rows.bottoms.push(span.1);
                    let plain = Rows::plain(data);
                    rows.plain.push(plain);
                    rows.odd += u32::from(!plain);
                    rows.widen(span);
                }
            }
            runs.push(run);
        }
        ChildIndex { runs: core::cell::RefCell::new(runs), id, linked }
    }

    /// The children whose extents may meet device rows `rows`, in order.
    pub(super) fn meeting<'a>(&self, tree: &'a Elements, rows: (i32, i32), out: &mut Vec<ElView<'a>>) {
        for run in self.runs.borrow().iter() {
            let dy = run.shift.get().1;
            let mut r = run.rows.borrow_mut();
            if r.children.is_empty() || r.bottom_max.saturating_add(dy) <= rows.0 || r.top_min.saturating_add(dy) >= rows.1 {
                continue;
            }
            // Read through: its bounds made tight again.
            let (mut top_min, mut bottom_max) = (i32::MAX, i32::MIN);
            let Rows { children, tops, bottoms, .. } = &*r;
            for k in 0..children.len() {
                let (top, bottom) = (tops[k], bottoms[k]);
                top_min = top_min.min(top);
                bottom_max = bottom_max.max(bottom);
                if bottom.saturating_add(dy) > rows.0 && top.saturating_add(dy) < rows.1 && let Some(view) = tree.view(children[k]) {
                    out.push(view);
                }
            }
            r.top_min = top_min;
            r.bottom_max = bottom_max;
        }
    }

    /// Where `el` is: its run and its place in it, if it is in this index.
    pub(super) fn find(&self, el: El, data: &Node) -> Option<(Rc<Run>, usize)> {
        let run = data.run()?;
        if run.owner != self.id {
            return None;
        }
        let at = data.run_at() as usize;
        let rows = run.rows.borrow();
        let k = if rows.children.get(at) == Some(&el) { at } else { rows.children.iter().position(|&c| c == el)? };
        drop(rows);
        Some((run, k))
    }
}

impl Graph<'_> {
    /// `el`'s parent's child index, if it keeps one.
    pub(super) fn index_of_parent(&self, el: El) -> Option<(El, Rc<ChildIndex>)> {
        let parent = self.parent(el)?;
        let data = self.data(parent)?;
        let index = data.child_index();
        Some((parent, index?))
    }

    /// `el`'s extent or offset changed: its parent's index follows.
    pub(crate) fn index_note(&self, el: El) {
        let Some((parent, index)) = self.index_of_parent(el) else { return };
        let Some(data) = self.data(el) else { return };
        let Some((run, k)) = index.find(el, data) else {
            self.drop_index(parent);
            return;
        };
        let span = Rows::span(data);
        let mut rows = run.rows.borrow_mut();
        rows.tops[k] = span.0;
        rows.bottoms[k] = span.1;
        rows.set_plain(k, Rows::plain(data));
        rows.widen(span);
    }

    /// `el` was just linked under its parent: its parent's index takes it
    /// after its previous sibling.
    pub(crate) fn index_insert(&self, el: El) {
        let Some((parent, index)) = self.index_of_parent(el) else { return };
        let Some(data) = self.data(el) else { return };
        if !index.linked {
            self.drop_index(parent);
            return;
        }
        let place = match self.tree.prev_sibling(el) {
            None => index.runs.borrow().first().map(|run| (run.clone(), 0)),
            Some(prev) => self.data(prev).and_then(|p| index.find(prev, p)).map(|(run, k)| (run, k + 1)),
        };
        let Some((run, k)) = place else {
            self.drop_index(parent);
            return;
        };
        let at = data.at();
        data.set_run(Some(run.clone()));
        data.set_at(at);
        let span = Rows::span(data);
        {
            let mut rows = run.rows.borrow_mut();
            rows.children.insert(k, el);
            rows.tops.insert(k, span.0);
            rows.bottoms.insert(k, span.1);
            let plain = Rows::plain(data);
            rows.plain.insert(k, plain);
            rows.odd += u32::from(!plain);
            rows.widen(span);
        }
        self.rehint(&run, k);
        if run.rows.borrow().children.len() >= 2 * RUN {
            self.split_run(&index, &run);
        }
    }

    /// `el` is about to go: its parent's index lets it go.
    pub(crate) fn index_remove(&self, el: El) {
        let Some((parent, index)) = self.index_of_parent(el) else { return };
        let Some(data) = self.data(el) else { return };
        if !index.linked {
            self.drop_index(parent);
            return;
        }
        let Some((run, k)) = index.find(el, data) else {
            self.drop_index(parent);
            return;
        };
        let at = data.at();
        data.set_run(None);
        data.at.set(at);
        let empty = {
            let mut rows = run.rows.borrow_mut();
            rows.children.remove(k);
            rows.tops.remove(k);
            rows.bottoms.remove(k);
            if !rows.plain.remove(k) { rows.odd -= 1; }
            rows.children.is_empty()
        };
        if empty {
            index.runs.borrow_mut().retain(|r| !Rc::ptr_eq(r, &run));
        } else {
            self.rehint(&run, k);
        }
    }

    /// The children of `run` from `from` on learn their places again.
    pub(super) fn rehint(&self, run: &Rc<Run>, from: usize) {
        let rows = run.rows.borrow();
        for (k, &child) in rows.children.iter().enumerate().skip(from) {
            if let Some(data) = self.data(child) {
                data.set_run_at(k as u32);
            }
        }
    }

    /// Halve `run`, grown to twice its length.
    pub(super) fn split_run(&self, index: &ChildIndex, run: &Rc<Run>) {
        let half = Rc::new(Run { shift: core::cell::Cell::new(run.shift.get()), owner: run.owner, rows: core::cell::RefCell::new(Rows::default()) });
        {
            let mut rows = run.rows.borrow_mut();
            let mid = rows.children.len() / 2;
            let mut back = half.rows.borrow_mut();
            back.children = rows.children.split_off(mid);
            back.tops = rows.tops.split_off(mid);
            back.bottoms = rows.bottoms.split_off(mid);
            back.plain = rows.plain.split_off(mid);
            back.odd = back.plain.iter().filter(|p| !**p).count() as u32;
            rows.odd -= back.odd;
            back.top_min = rows.top_min;
            back.bottom_max = rows.bottom_max;
            for (k, &child) in back.children.iter().enumerate() {
                if let Some(data) = self.data(child) {
                    data.set_run(Some(half.clone()));
                    data.set_run_at(k as u32);
                }
            }
        }
        let mut runs = index.runs.borrow_mut();
        if let Some(at) = runs.iter().position(|r| Rc::ptr_eq(r, run)) {
            runs.insert(at + 1, half);
        }
    }
}

/// `el`'s children in paint order whose extents may meet device rows
/// `rows` (in the children's space), into `out`.
pub(super) fn children_meeting<'a>(tree: &'a Elements, el: ElView<'a>, data: &Node, rows: (i32, i32), out: &mut Vec<ElView<'a>>) {
    out.clear();
    // A kept index: only the children in the window, without listing them
    // all first.
    if let Some(index) = data.child_index() {
        index.meeting(tree, rows, out);
        return;
    }
    let linked = data.z_children == 0;
    if !linked {
        // Rare: reorder by z-index with the handle sort paint order uses,
        // rather than instantiate another sort for views.
        let mut ordered = Vec::new();
        Graph::paint_order(tree, el.id(), data, &mut ordered);
        out.extend(ordered.iter().filter_map(|&child| tree.view(child)));
    } else {
        out.extend(el.children());
    }
    if out.len() < INDEX_FROM {
        return;
    }
    let index = Rc::new(ChildIndex::build(out, linked));
    data.set_child_index(Some(index.clone()));
    out.clear();
    index.meeting(tree, rows, out);
}

#[test]
fn shifted_runs_match_the_verified_flat_window() {
    use crate::{app::Harness, memory::RustVec, prelude::*, prune};
    let mut app = Harness::rx(200., 3000., |_| {
        column().children((0..(2 * RUN + 7)).map(|i| {
            column().h(px(8. + (i % 5) as f32)).bg(rgb(0x227799))
        })).into()
    });
    app.frame();
    crate::graph::with(|graph| {
        let tree = graph.elements();
        let parent = tree.first_child(tree.root()).unwrap();
        let children: Vec<_> = tree.view(parent).unwrap().children().collect();
        assert_eq!(children.len(), 2 * RUN + 7);
        let index = ChildIndex::build(&children, true);
        for shift in [0, -110, 67] {
            index.runs.borrow()[1].shift.set((0, shift));
            let (tops, bottoms): (Vec<_>, Vec<_>) = children.iter().map(|child| {
                let node = child.context().unwrap();
                let extent = moved_rect(node.extent.get(), node.at());
                (extent.y0, extent.y1)
            }).unzip();
            let (maxima, minima) = prune::build::<RustVec>(&tops, &bottoms);
            for lo in (-20..1500).step_by(7) {
                let hi = lo + 19;
                let (a, b) = prune::window(&tops, &bottoms, &maxima, &minima, lo, hi);
                let expected: Vec<_> = (a..b).filter(|&i| tops[i] < hi && bottoms[i] > lo)
                    .map(|i| children[i].id()).collect();
                let mut actual = Vec::new();
                index.meeting(tree, (lo, hi), &mut actual);
                assert_eq!(actual.iter().map(|c| c.id()).collect::<Vec<_>>(), expected);
            }
        }
    }).unwrap();
}
