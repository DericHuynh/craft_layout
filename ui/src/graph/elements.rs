//! The element tree: craft_ui's own store of elements, their links, layout
//! parameters, rectangles and graph data (`Node`). The scene lays it out
//! (`scene::pass`) and its rectangles come back (`publish`).
//!
//! An element is an [`El`]: a slot and the generation that slot had when the
//! element was made, so a handle to a removed element finds nothing even
//! after its slot is reused. Parameters are the scene's (`scene::shared`):
//! elements built alike share one, with the scene's resolved style. Edits are written through to the scene as they
//! are made (`scene::linked`, `unlinked`, `restyled`, `content`).

use alloc::vec::Vec;
use alloc::sync::Arc;
use craft_layout::{BatchLayoutStats, ChildrenLayout, LayoutParams, Lu, XyRect};

use super::Node;

/// An element of the tree: its slot and the slot's generation when it was
/// made.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct El {
    index: u32,
    generation: u32,
}

impl El {
    /// Its slot: dense, reused once freed (with another generation).
    pub(crate) fn slot_index(self) -> usize { self.index as usize }
}

/// No link.
const NONE: u32 = u32::MAX;

#[derive(Clone)]
struct Slot {
    generation: u32,
    parent: u32,
    first: u32,
    last: u32,
    next: u32,
    prev: u32,
    /// Its parameters; `None` for a free slot.
    params: Option<Arc<LayoutParams>>,
    /// Hidden: it or an ancestor is disabled (it has no rectangle then).
    hidden: bool,
    /// A rectangle was written since it was made.
    published: bool,
}

impl Slot {
    fn link(link: u32) -> Option<u32> {
        (link != NONE).then_some(link)
    }
}

pub(crate) struct Elements {
    slots: Vec<Slot>,
    /// Each element's graph data, by slot.
    nodes: Vec<Option<Node>>,
    /// Each element's last solved rectangle from its parent's corner (the
    /// root's in window coordinates), by slot, as the scene lays it out: a
    /// subtree that moves keeps its own.
    rects: Vec<XyRect>,
    /// Each element's window rectangle as last read (`layout`), with the
    /// epoch it was read in; valid while that is `epoch`.
    absolute: core::cell::RefCell<(Vec<(u32, XyRect)>, Vec<u32>)>,
    /// Bumped by each change of a rectangle or a link: the window
    /// rectangles read before are stale.
    epoch: core::cell::Cell<u32>,
    free: Vec<u32>,
    /// Slots freed since the last layout pass: reused once the scene, whose
    /// elements are numbered by slot, has laid their removal out
    /// (`release_retired`).
    retired: Vec<u32>,
    /// The elements whose rectangle changed since `take_moved`.
    moved: Vec<El>,
    /// How many times each slot changed since `moved` was taken, as of
    /// the take it counts from (`taken`).
    changes: Vec<(u32, u8)>,
    taken: u32,
    /// Elements among `moved` whose subtree moved with them by whole device
    /// pixels, and by how many: their descendants' rectangles moved too but
    /// are not in `moved`, since what paint keeps of them is in their
    /// parents' frames (`frame::offset_px`), which moved with them.
    carried: Vec<(El, (i32, i32))>,
    /// Runs of siblings that moved together by the same whole device
    /// pixels, keeping their sizes, and nothing else since `take_moved`:
    /// `(first, count, by)`. They are not in `moved` or `carried`: paint
    /// moves a run at once (`frame::Run`).
    runs: Vec<(El, Option<u32>, (i32, i32))>,
    /// Shifts shared by runs of a long list's rows (as the scene shifts
    /// them, `SceneStats::take_shifted`): a row's rectangle is its entry in
    /// `rects` plus its run's shift, so that moving every row after one
    /// costs a few runs, not the rows.
    shifts: craft_planes::runs::SlotRuns<Off>,
    /// What each run's members reach, as of its stamp (`runs_reach`).
    run_reach: core::cell::RefCell<Vec<RunReach>>,
}

/// What a run's members reach from their parent's corner, less the run's
/// shift: the farthest right and bottom, and the members whose own
/// children overflow them (a reach looks into those).
#[derive(Default)]
struct RunReach {
    stamp: u32,
    far: Option<(Lu, Lu)>,
    over: Vec<u32>,
}

/// A shift in layout units, as runs keep it.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub(crate) struct Off(pub(crate) Lu, pub(crate) Lu);
impl core::ops::Add for Off { type Output = Off; fn add(self, o: Off) -> Off { Off(self.0 + o.0, self.1 + o.1) } }
impl core::ops::Sub for Off { type Output = Off; fn sub(self, o: Off) -> Off { Off(self.0 - o.0, self.1 - o.1) } }

fn moved_by(rect: XyRect, by: Off) -> XyRect {
    XyRect::new([rect.x[0] + by.0, rect.x[1] + by.0], [rect.y[0] + by.1, rect.y[1] + by.1])
}

/// Siblings moved alike are a run from this many on.
pub(crate) const RUN_FROM: usize = 16;

impl Elements {
    /// A tree of one element, the root, with `params` and `node`.
    pub(crate) fn new(params: LayoutParams, node: Node) -> Self {
        let mut tree = Elements { slots: Vec::new(), nodes: Vec::new(), rects: Vec::new(), absolute: Default::default(), epoch: core::cell::Cell::new(1), free: Vec::new(), retired: Vec::new(), moved: Vec::new(), changes: Vec::new(), taken: 0, carried: Vec::new(), runs: Vec::new(), shifts: Default::default(), run_reach: Default::default() };
        let hidden = params.node.disabled;
        tree.slots.push(Slot { generation: 0, parent: NONE, first: NONE, last: NONE, next: NONE, prev: NONE, params: Some(super::scene::shared(params)), hidden, published: false });
        tree.nodes.push(Some(node));
        tree.rects.push(XyRect::default());
        tree
    }

    /// The root element.
    pub(crate) fn root(&self) -> El {
        El { index: 0, generation: self.slots[0].generation }
    }

    fn slot(&self, el: El) -> Option<&Slot> {
        self.slots.get(el.index as usize).filter(|slot| slot.generation == el.generation && slot.params.is_some())
    }

    fn el(&self, index: u32) -> Option<El> {
        let slot = self.slots.get(Slot::link(index)? as usize)?;
        Some(El { index, generation: slot.generation })
    }

    /// Whether `el` is in the tree.
    pub(crate) fn contains(&self, el: El) -> bool {
        self.slot(el).is_some()
    }

    pub(crate) fn parent(&self, el: El) -> Option<El> {
        self.el(self.slot(el)?.parent)
    }

    pub(crate) fn first_child(&self, el: El) -> Option<El> {
        self.el(self.slot(el)?.first)
    }

    pub(crate) fn last_child(&self, el: El) -> Option<El> {
        self.el(self.slot(el)?.last)
    }

    pub(crate) fn next_sibling(&self, el: El) -> Option<El> {
        self.el(self.slot(el)?.next)
    }

    pub(crate) fn prev_sibling(&self, el: El) -> Option<El> {
        self.el(self.slot(el)?.prev)
    }

    /// `el`'s children, in order.
    pub(crate) fn children(&self, el: El) -> impl Iterator<Item = El> + '_ {
        core::iter::successors(self.first_child(el), move |&child| self.next_sibling(child))
    }

    /// `el`'s layout parameters, as it was given them.
    pub(crate) fn params(&self, el: El) -> Option<&LayoutParams> {
        self.slot(el)?.params.as_deref()
    }

    /// `el`'s graph data.
    pub(crate) fn context(&self, el: El) -> Option<&Node> {
        self.slot(el)?;
        self.nodes.get(el.index as usize)?.as_ref()
    }

    pub(crate) fn context_mut(&mut self, el: El) -> Option<&mut Node> {
        self.slot(el)?;
        self.nodes.get_mut(el.index as usize)?.as_mut()
    }

    /// `el`'s last solved rectangle, in logical pixels; `None` before its
    /// first solve, and while it or an ancestor is disabled.
    pub(crate) fn layout(&self, el: El) -> Option<XyRect> {
        let slot = self.slot(el)?;
        (slot.published && !slot.hidden).then(|| self.window_rect(el.index))
    }

    /// Slot `i`'s window rectangle: its own from its parent's corner, plus
    /// that corner. Read once an epoch: a walk reads each ancestor's once.
    fn window_rect(&self, i: u32) -> XyRect {
        let epoch = self.epoch.get();
        let mut cells = self.absolute.borrow_mut();
        let (absolute, chain) = &mut *cells;
        if absolute.len() < self.rects.len() { absolute.resize(self.rects.len(), (0, XyRect::default())); }
        let at = |absolute: &[(u32, XyRect)], k: u32| -> Option<XyRect> {
            let (stamp, rect) = absolute[k as usize];
            (stamp == epoch).then_some(rect)
        };
        let place = |local: XyRect, corner: (Lu, Lu)| XyRect::new([local.x[0] + corner.0, local.x[1] + corner.0], [local.y[0] + corner.1, local.y[1] + corner.1]);
        if let Some(rect) = at(absolute, i) { return rect; }
        // Most reads are of children of a parent read already.
        let parent = Slot::link(self.slots[i as usize].parent);
        if let Some(rect) = match parent { None => Some(XyRect::default()), Some(p) => at(absolute, p) } {
            let rect = place(self.rect_of(i), if parent.is_some() { (rect.x[0], rect.y[0]) } else { (Lu::ZERO, Lu::ZERO) });
            absolute[i as usize] = (epoch, rect);
            return rect;
        }
        // Up to the nearest ancestor read this epoch (or past the root).
        chain.clear();
        let mut k = i;
        let mut corner = (Lu::ZERO, Lu::ZERO);
        loop {
            if let Some(rect) = at(absolute, k) { corner = (rect.x[0], rect.y[0]); break; }
            chain.push(k);
            match Slot::link(self.slots[k as usize].parent) {
                Some(parent) => k = parent,
                None => break,
            }
        }
        let mut rect = XyRect::default();
        for &k in chain.iter().rev() {
            rect = place(self.rect_of(k), corner);
            absolute[k as usize] = (epoch, rect);
            corner = (rect.x[0], rect.y[0]);
        }
        rect
    }

    /// `el`'s rectangle from its parent's corner, where `layout` has one.
    pub(crate) fn local_rect(&self, el: El) -> Option<XyRect> {
        let slot = self.slot(el)?;
        (slot.published && !slot.hidden).then(|| self.rect_of(el.index))
    }

    /// Slot `i`'s rectangle from its parent's corner: its entry plus its
    /// run's shift.
    fn rect_of(&self, i: u32) -> XyRect {
        let rect = self.rects[i as usize];
        if self.shifts.is_empty() { rect } else { moved_by(rect, self.shifts.shift_of(i)) }
    }

    /// Window rectangles read before are stale.
    fn moved_any(&self) {
        self.epoch.set(self.epoch.get().wrapping_add(1).max(1));
    }

    /// How many slots it has, live or free: at least its element count.
    pub(crate) fn slot_count(&self) -> usize { self.slots.len() }

    /// A view of `el`.
    pub(crate) fn view(&self, el: El) -> Option<ElView<'_>> {
        self.slot(el)?;
        Some(ElView { tree: self, el })
    }

    /// A new element under `parent`, before `before` (one of its children)
    /// or last; `None` when `parent` is not in the tree.
    pub(crate) fn add(&mut self, parent: El, before: Option<El>, params: LayoutParams, node: Node) -> Option<El> {
        let parent_hidden = self.slot(parent)?.hidden;
        let hidden = parent_hidden || params.node.disabled;
        let slot = Slot { generation: 0, parent: NONE, first: NONE, last: NONE, next: NONE, prev: NONE, params: Some(super::scene::shared(params)), hidden, published: false };
        let index = match self.free.pop() {
            Some(index) => {
                let generation = self.slots[index as usize].generation.wrapping_add(1);
                self.slots[index as usize] = Slot { generation, ..slot };
                self.nodes[index as usize] = Some(node);
                index
            }
            None => {
                self.slots.push(slot);
                self.nodes.push(Some(node));
                self.rects.push(XyRect::default());
                (self.slots.len() - 1) as u32
            }
        };
        let el = El { index, generation: self.slots[index as usize].generation };
        self.attach(el, parent, before.filter(|&b| self.parent(b) == Some(parent)));
        super::scene::linked(self, el);
        Some(el)
    }

    /// Moves `el` under `parent`, before `before` (one of its children) or
    /// last. `false` when either is not in the tree, `el` is the root, or
    /// `parent` is `el` or below it.
    pub(crate) fn move_to(&mut self, el: El, parent: El, before: Option<El>) -> bool {
        if !self.contains(el) || !self.contains(parent) || self.parent(el).is_none() || before == Some(el) {
            return false;
        }
        let mut at = Some(parent);
        while let Some(node) = at {
            if node == el { return false; }
            at = self.parent(node);
        }
        let before = before.filter(|&b| self.parent(b) == Some(parent));
        if self.parent(el) == Some(parent) && self.next_sibling(el) == before {
            return true;
        }
        self.detach(el);
        self.attach(el, parent, before);
        let hidden = self.slot(parent).is_some_and(|slot| slot.hidden);
        self.set_hidden(el, hidden);
        super::scene::linked(self, el);
        true
    }

    /// Removes `el` and its subtree. `false` when it is not in the tree or
    /// is the root.
    pub(crate) fn remove(&mut self, el: El) -> bool {
        if self.parent(el).is_none() { return false; }
        super::scene::unlinked(el);
        self.detach(el);
        let mut stack = alloc::vec![el.index];
        while let Some(index) = stack.pop() {
            if self.shifts.has(index) { self.shifts.fold(index, |_, _| {}); }
            let slot = &mut self.slots[index as usize];
            let mut child = slot.first;
            slot.params = None;
            self.nodes[index as usize] = None;
            self.retired.push(index);
            while child != NONE {
                stack.push(child);
                child = self.slots[child as usize].next;
            }
        }
        true
    }

    /// The slots freed before the last layout pass may be reused.
    pub(crate) fn release_retired(&mut self) {
        self.free.append(&mut self.retired);
    }

    /// The element in slot `index`, if one is.
    pub(crate) fn at(&self, index: u32) -> Option<El> {
        let slot = self.slots.get(index as usize)?;
        slot.params.is_some().then_some(El { index, generation: slot.generation })
    }

    /// Keeps `el`'s layout parameters as the scene resolved them
    /// (`Graph::take_resolved`).
    pub(crate) fn keep_params(&mut self, el: El, params: Arc<LayoutParams>) {
        let Some(old) = self.slot(el).and_then(|slot| slot.params.clone()) else { return };
        if Arc::ptr_eq(&old, &params) { return; }
        if *old == *params {
            // The same parameters: the scene's record, held once.
            self.slots[el.index as usize].params = Some(params);
            return;
        }
        let disabled = params.node.disabled;
        self.slots[el.index as usize].params = Some(params);
        self.touch(el.index);
        if old.node.disabled != disabled {
            let above = self.parent(el).and_then(|parent| self.slot(parent)).is_some_and(|slot| slot.hidden);
            self.set_hidden(el, above);
        }
    }

    /// Records that what the scene resolves `el` from changed (its style,
    /// its scroll axes, its anchor: `scene::Resolved`).
    pub(crate) fn own_changed(&mut self, el: El) {
        if self.contains(el) {
            super::scene::restyled(self, el);
        }
    }

    /// Records that `el`'s text or other content changed: it is measured
    /// again.
    pub(crate) fn content_changed(&mut self, el: El) {
        if self.contains(el) {
            super::scene::content(self, el);
        }
    }

    /// Takes the rectangles the scene's pass laid out (each from its
    /// parent's corner): the elements whose rectangle changed. A subtree
    /// keeps its rectangles when its root moves; where the root moved by
    /// whole device pixels, paint moves what it keeps of the subtree with
    /// it (`carried`), else its descendants are noted moved too.
    pub(crate) fn publish(&mut self, rects: Vec<(El, XyRect)>, shifted: Vec<(El, Off)>) -> BatchLayoutStats {
        let computed = rects.len();
        if computed > 0 || !shifted.is_empty() { self.moved_any(); }
        // Rows shifted together first: the rectangles that follow are as
        // the shifts leave them (a row the scene published again, in the
        // run a shift began in, is then as it was).
        for (first, by) in shifted {
            self.shift_from(first, by);
        }
        let mut below = Vec::new();
        // Each rectangle's carry, where it is one a run may take: by whole
        // device pixels, its size kept, its first change since taken.
        let mut alike: Vec<Option<(i32, i32)>> = Vec::with_capacity(rects.len());
        for &(el, rect) in &rects {
            let mut carry = None;
            if let Some(old) = self.output_rect(el) {
                let by = (rect.x[0] - old.x[0], rect.y[0] - old.y[0]);
                if by != (Lu::ZERO, Lu::ZERO) {
                    carry = super::frame::whole_px(by).filter(|_| {
                        rect.x[1] - rect.x[0] == old.x[1] - old.x[0] && rect.y[1] - rect.y[0] == old.y[1] - old.y[0] && self.changed(el) == 0
                    });
                }
            }
            alike.push(carry);
        }
        // Runs: consecutive siblings, in order, carried alike.
        let mut in_run = alloc::vec![false; rects.len()];
        let mut k = 0;
        while k < rects.len() {
            let Some(by) = alike[k] else { k += 1; continue };
            let mut end = k + 1;
            while end < rects.len() && alike[end] == Some(by) && self.next_sibling(rects[end - 1].0) == Some(rects[end].0) {
                end += 1;
            }
            if end - k >= RUN_FROM {
                self.runs.push((rects[k].0, Some((end - k) as u32), by));
                for flag in &mut in_run[k..end] { *flag = true; }
            }
            k = end;
        }
        for (k, (el, rect)) in rects.into_iter().enumerate() {
            if in_run[k] {
                // Written without noting it moved: counted as changed, so
                // that another change before it is taken is not a carry.
                let shift = self.shifts.shift_of(el.index);
                self.rects[el.index as usize] = moved_by(rect, Off::default() - shift);
                self.touch(el.index);
                self.count_change(el);
                continue;
            }
            if let Some(old) = self.output_rect(el) {
                let by = (rect.x[0] - old.x[0], rect.y[0] - old.y[0]);
                if by != (Lu::ZERO, Lu::ZERO) {
                    match super::frame::whole_px(by) {
                        Some(px) => self.carried.push((el, px)),
                        None => self.note_below(el, &mut below),
                    }
                }
            }
            self.write_rect(el, rect);
        }
        BatchLayoutStats { computed, ..BatchLayoutStats::default() }
    }

    /// Slot `i`'s base, or what its overflow reads (its children, its
    /// parameters), changed: its run's reach and its parent's are stale.
    fn touch(&mut self, i: u32) {
        if self.shifts.is_empty() { return; }
        self.shifts.touch(i);
        let p = self.slots[i as usize].parent;
        if p != NONE { self.shifts.touch(p); }
    }

    /// What `parent`'s children reach, where it keeps them in runs: the
    /// farthest right and bottom of those laid out, from its corner, and
    /// those whose own children overflow them. O(runs) once each run's
    /// reach is kept.
    pub(crate) fn runs_reach(&self, parent: El) -> Option<(Option<(Lu, Lu)>, Vec<El>)> {
        self.slot(parent)?;
        let runs = self.shifts.runs_of(parent.index)?;
        let mut cache = self.run_reach.borrow_mut();
        let (mut far, mut over): (Option<(Lu, Lu)>, Vec<El>) = (None, Vec::new());
        for (r, stamp, shift, members) in runs {
            let r = r as usize;
            if cache.len() <= r { cache.resize_with(r + 1, RunReach::default); }
            if cache[r].stamp != stamp || stamp == 0 {
                let mut reach = RunReach { stamp, far: None, over: Vec::new() };
                for &m in members {
                    let slot = &self.slots[m as usize];
                    if !slot.published || slot.hidden || slot.params.is_none() { continue; }
                    let rect = self.rects[m as usize];
                    reach.far = Some(reach.far.map_or((rect.x[1], rect.y[1]), |(x, y)| (x.max(rect.x[1]), y.max(rect.y[1]))));
                    let el = El { index: m, generation: slot.generation };
                    if self.overflowing(el) != [false; 2] { reach.over.push(m); }
                }
                cache[r] = reach;
            }
            let reach = &cache[r];
            if let Some((x, y)) = reach.far {
                let (x, y) = (x + shift.0, y + shift.1);
                far = Some(far.map_or((x, y), |(fx, fy)| (fx.max(x), fy.max(y))));
            }
            over.extend(reach.over.iter().map(|&m| El { index: m, generation: self.slots[m as usize].generation }));
        }
        Some((far, over))
    }

    /// Moves `first` and every sibling after it by `by` (the scene's
    /// shift): by runs where the parent keeps its rows in runs (built at
    /// the first such shift), handed to paint as one run to the end.
    fn shift_from(&mut self, first: El, by: Off) {
        let Some(parent) = self.parent(first) else { return };
        let p = parent.index;
        if !self.shifts.has(p) {
            let children: Vec<u32> = self.children(parent).map(|c| c.index).collect();
            let rects = &mut self.rects;
            self.shifts.build(p, &children, |c, s| rects[c as usize] = moved_by(rects[c as usize], s));
        }
        let rects = &mut self.rects;
        if !self.shifts.shift_from(first.index, by, |c, s| rects[c as usize] = moved_by(rects[c as usize], s)) {
            debug_assert!(false, "a parent's rows are in its runs once built");
            let children: Vec<u32> = self.children(parent).map(|c| c.index).collect();
            let rects = &mut self.rects;
            self.shifts.build(p, &children, |c, s| rects[c as usize] = moved_by(rects[c as usize], s));
            let rects = &mut self.rects;
            self.shifts.shift_from(first.index, by, |c, s| rects[c as usize] = moved_by(rects[c as usize], s));
        }
        let px = super::frame::whole_px((by.0, by.1));
        match px {
            Some(px) => self.runs.push((first, None, px)),
            None => {
                // Not by whole pixels: each row moved as any other.
                let mut below = Vec::new();
                let mut at = Some(first);
                while let Some(el) = at {
                    if self.slot(el).is_some_and(|slot| slot.published) {
                        self.note_moved(el);
                        self.note_below(el, &mut below);
                    }
                    at = self.next_sibling(el);
                }
            }
        }
    }

    /// Notes `el`'s descendants as moved for paint (`stack`: scratch).
    fn note_below(&mut self, el: El, stack: &mut Vec<u32>) {
        // By slot links: every slot reached is a live descendant.
        let Some(first) = self.slot(el).and_then(|slot| Slot::link(slot.first)) else { return };
        stack.clear();
        stack.push(first);
        while let Some(i) = stack.pop() {
            let slot = &self.slots[i as usize];
            if let Some(next) = Slot::link(slot.next) { stack.push(next); }
            if let Some(first) = Slot::link(slot.first) { stack.push(first); }
            if slot.published { let el = El { index: i, generation: slot.generation }; self.note_moved(el); }
        }
    }

    /// The elements whose rectangle changed, or appeared, since the last
    /// call, possibly repeated.
    pub(crate) fn take_moved(&mut self) -> Vec<El> {
        self.taken = self.taken.wrapping_add(1);
        core::mem::take(&mut self.moved)
    }

    fn note_moved(&mut self, el: El) {
        self.count_change(el);
        self.moved.push(el);
    }

    fn count_change(&mut self, el: El) {
        let i = el.index as usize;
        if self.changes.len() <= i { self.changes.resize(i + 1, (0, 0)); }
        let taken = self.taken;
        let c = &mut self.changes[i];
        *c = if c.0 == taken { (taken, c.1.saturating_add(1)) } else { (taken, 1) };
    }

    /// How many times `el` changed since `moved` was taken.
    fn changed(&self, el: El) -> u8 {
        self.changes.get(el.index as usize).map_or(0, |&(at, n)| if at == self.taken { n } else { 0 })
    }

    /// The runs of siblings moved alike since the last call (`runs`).
    pub(crate) fn take_runs(&mut self) -> Vec<(El, Option<u32>, (i32, i32))> {
        core::mem::take(&mut self.runs)
    }

    /// Whether `el`'s one change since `take_moved` is its carry (its
    /// rectangle moved once, by whole device pixels, and nothing above it
    /// moved it otherwise).
    pub(crate) fn carried_alone(&self, el: El) -> bool {
        self.changed(el) == 1
    }

    /// The elements among `take_moved`'s that carried their subtree
    /// (`carried`), taken.
    pub(crate) fn take_carried(&mut self) -> Vec<(El, (i32, i32))> {
        core::mem::take(&mut self.carried)
    }

    /// Links detached `el` under `parent`, before `before` or last.
    fn attach(&mut self, el: El, parent: El, before: Option<El>) {
        self.moved_any();
        let (i, p) = (el.index, parent.index);
        let next = before.map_or(NONE, |before| before.index);
        let prev = if next == NONE { self.slots[p as usize].last } else { self.slots[next as usize].prev };
        let slot = &mut self.slots[i as usize];
        slot.parent = p;
        slot.next = next;
        slot.prev = prev;
        if prev == NONE { self.slots[p as usize].first = i; } else { self.slots[prev as usize].next = i; }
        if next == NONE { self.slots[p as usize].last = i; } else { self.slots[next as usize].prev = i; }
        self.touch(p);
        if self.shifts.has(p) {
            // Into its new siblings' runs, its rectangle kept.
            if self.shifts.insert(p, i, Slot::link(prev)) {
                let shift = self.shifts.shift_of(i);
                self.rects[i as usize] = moved_by(self.rects[i as usize], Off::default() - shift);
            } else {
                let rects = &mut self.rects;
                self.shifts.fold(p, |c, s| rects[c as usize] = moved_by(rects[c as usize], s));
            }
        }
    }

    /// Unlinks `el` from its parent.
    fn detach(&mut self, el: El) {
        self.moved_any();
        if !self.shifts.is_empty() {
            let rects = &mut self.rects;
            self.shifts.remove(el.index, |c, s| rects[c as usize] = moved_by(rects[c as usize], s));
            let p = self.slots[el.index as usize].parent;
            if p != NONE { self.touch(p); }
        }
        let slot = &self.slots[el.index as usize];
        let (p, prev, next) = (slot.parent, slot.prev, slot.next);
        if prev == NONE { self.slots[p as usize].first = next; } else { self.slots[prev as usize].next = next; }
        if next == NONE { self.slots[p as usize].last = prev; } else { self.slots[next as usize].prev = prev; }
        let slot = &mut self.slots[el.index as usize];
        slot.parent = NONE;
        slot.prev = NONE;
        slot.next = NONE;
    }

    /// Marks `el`'s subtree hidden as its own parameters and `above` (an
    /// ancestor is disabled) say.
    fn set_hidden(&mut self, el: El, above: bool) {
        let mut stack = alloc::vec![(el.index, above)];
        while let Some((index, above)) = stack.pop() {
            let slot = &mut self.slots[index as usize];
            let Some(params) = &slot.params else { continue };
            let hidden = above || params.node.disabled;
            let was = slot.hidden;
            slot.hidden = hidden;
            if was != hidden { self.touch(index); }
            let slot = &self.slots[index as usize];
            let mut child = slot.first;
            while child != NONE {
                stack.push((child, hidden));
                child = self.slots[child as usize].next;
            }
        }
    }

    /// Where grid `el`'s tracks are after the last layout.
    pub(crate) fn grid_geometry(&self, el: El) -> Option<craft_layout::GridGeometry> {
        self.slot(el)?;
        super::scene::grid_geometry(el)
    }

    /// The cell grid child `el` was placed in, `[column, row]`.
    pub(crate) fn grid_cell(&self, el: El) -> Option<[u32; 2]> {
        self.slot(el)?;
        super::scene::grid_cell(el)
    }

    /// What the layout says about `el`: overflow and its wrap line.
    /// `facts`' `overflowing` alone.
    pub(crate) fn overflowing(&self, el: El) -> [bool; 2] {
        overflowing(self, el).unwrap_or_default()
    }

    pub(crate) fn facts(&self, el: El) -> Option<craft_layout::LayoutFacts> {
        facts(self, el)
    }

    /// Writes `el`'s rectangle, noting it moved if it did.
    fn write_rect(&mut self, el: El, rect: XyRect) {
        if self.slot(el).is_none() {
            return;
        }
        let i = el.index;
        let shift = self.shifts.shift_of(i);
        let now = moved_by(self.rects[i as usize], shift);
        let slot = &mut self.slots[i as usize];
        if !slot.published || !same_bits(&now, &rect) {
            slot.published = true;
            self.rects[i as usize] = moved_by(rect, Off::default() - shift);
            self.touch(i);
            self.note_moved(el);
        }
    }

    /// `el`'s last rectangle from its parent's corner, hidden or not.
    pub(crate) fn output_rect(&self, el: El) -> Option<XyRect> {
        let slot = self.slot(el)?;
        slot.published.then(|| self.rect_of(el.index))
    }
}

/// The bytes of one element's record in the tree (links, params id,
/// ticket), for the census.
pub(crate) const SLOT_BYTES: usize = core::mem::size_of::<Slot>();

/// A view of an element of a borrowed tree.
#[derive(Clone, Copy)]
pub(crate) struct ElView<'a> {
    tree: &'a Elements,
    el: El,
}

impl PartialEq for ElView<'_> {
    fn eq(&self, other: &Self) -> bool {
        core::ptr::eq(self.tree, other.tree) && self.el == other.el
    }
}

impl<'a> ElView<'a> {
    pub(crate) fn id(&self) -> El {
        self.el
    }
    pub(crate) fn params(&self) -> &'a LayoutParams {
        self.tree.params(self.el).unwrap_or(&LayoutParams::DEFAULT)
    }
    pub(crate) fn context(&self) -> Option<&'a Node> {
        self.tree.context(self.el)
    }
    pub(crate) fn layout(&self) -> Option<XyRect> {
        self.tree.layout(self.el)
    }
    fn view(&self, el: Option<El>) -> Option<ElView<'a>> {
        Some(ElView { tree: self.tree, el: el? })
    }
    pub(crate) fn parent(&self) -> Option<ElView<'a>> {
        self.view(self.tree.parent(self.el))
    }
    pub(crate) fn first_child(&self) -> Option<ElView<'a>> {
        self.view(self.tree.first_child(self.el))
    }
    pub(crate) fn last_child(&self) -> Option<ElView<'a>> {
        self.view(self.tree.last_child(self.el))
    }
    pub(crate) fn next_sibling(&self) -> Option<ElView<'a>> {
        self.view(self.tree.next_sibling(self.el))
    }
    pub(crate) fn prev_sibling(&self) -> Option<ElView<'a>> {
        self.view(self.tree.prev_sibling(self.el))
    }
    pub(crate) fn children(&self) -> impl Iterator<Item = ElView<'a>> + use<'a> {
        let tree = self.tree;
        tree.children(self.el).map(move |el| ElView { tree, el })
    }
    pub(crate) fn grid_geometry(&self) -> Option<craft_layout::GridGeometry> {
        self.tree.grid_geometry(self.el)
    }
    pub(crate) fn grid_cell(&self) -> Option<[u32; 2]> {
        self.tree.grid_cell(self.el)
    }
    pub(crate) fn facts(&self) -> Option<craft_layout::LayoutFacts> {
        self.tree.facts(self.el)
    }
}

/// Whether two rectangles are the same to the bit.
fn same_bits(a: &XyRect, b: &XyRect) -> bool {
    a.x == b.x && a.y == b.y
}

/// `el`'s layout facts, from the store's rectangles alone (as craft_layout
/// derives them, without its records).
/// Whether `el`'s children in flow reach past its padding, across and
/// down (`facts`' `overflowing`), without the rest of its facts.
pub(crate) fn overflowing(store: &Elements, el: El) -> Option<[bool; 2]> {
    // From `el`'s corner: its children's rectangles as stored.
    let rect = store.local_rect(el)?;
    let padding = store.params(el).map_or(LayoutParams::DEFAULT.rules.padding, |p| p.rules.padding);
    let inner = [[padding.x[0], rect.x[1] - rect.x[0] - padding.x[1]], [padding.y[0], rect.y[1] - rect.y[0] - padding.y[1]]];
    let mut out = [false; 2];
    for kid in store.children(el) {
        let Some(p) = store.params(kid) else { continue };
        if p.node.disabled || p.item.free_placement { continue; }
        let Some(k) = store.local_rect(kid) else { continue };
        for (axis, r) in [k.x, k.y].into_iter().enumerate() {
            out[axis] |= r[0] < inner[axis][0] || inner[axis][1] < r[1];
        }
        if out == [true; 2] { break; }
    }
    Some(out)
}

pub(crate) fn facts(store: &Elements, el: El) -> Option<craft_layout::LayoutFacts> {
    use craft_layout::{Axis, LayoutFacts};
    let in_flow = |kid: El| store.params(kid).is_some_and(|p| !p.node.disabled && !p.item.free_placement);
    let rect_of = |kid: El| if store.params(kid).is_some_and(|p| p.node.disabled) { None } else { store.layout(kid) };
    let rect = store.layout(el)?;
    let params = store.params(el).copied().unwrap_or(LayoutParams::DEFAULT);
    let mut facts = LayoutFacts::default();
    let kids: Vec<XyRect> = store.children(el).filter(|&k| in_flow(k)).filter_map(rect_of).collect();
    for axis in 0..2 {
        let (range, pad) = if axis == 0 { (rect.x, params.rules.padding.x) } else { (rect.y, params.rules.padding.y) };
        let inner = [range[0] + pad[0], range[1] - pad[1]];
        facts.overflowing[axis] = kids.iter().any(|k| { let r = if axis == 0 { k.x } else { k.y }; r[0] < inner[0] || inner[1] < r[1] });
    }
    if let Some(parent) = store.parent(el)
        && let Some(pp) = store.params(parent)
        && let ChildrenLayout::Sequence { axis, lines: Some(_), .. } = pp.layout.arrangement
        && in_flow(el)
    {
        let x = matches!(axis, Axis::X);
        let flipped = if x { pp.layout.origin_flipped.x } else { pp.layout.origin_flipped.y };
        let items: Vec<(El, [Lu; 2])> = store.children(parent).filter(|&k| in_flow(k))
            .filter_map(|k| rect_of(k).map(|r| (k, if x { r.x } else { r.y })))
            .map(|(k, [a, b])| (k, if flipped { [-b, -a] } else { [a, b] }))
            .collect();
        let mut line = 0u32;
        let lines: Vec<u32> = items.iter().enumerate().map(|(i, (_, r))| {
            if i > 0 && r[0] < items[i - 1].1[1] { line += 1; }
            line
        }).collect();
        if let Some(at) = items.iter().position(|(k, _)| *k == el) {
            facts.line = Some(lines[at]);
            facts.first_in_line = at == 0 || lines[at - 1] != lines[at];
            facts.last_in_line = at + 1 == lines.len() || lines[at + 1] != lines[at];
        }
    }
    Some(facts)
}
