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
    /// A number for it no other element has had: its slot and generation.
    pub(crate) fn id(self) -> u64 { (u64::from(self.generation) << 32) | u64::from(self.index) }
}

/// An element's record beside its links (which are the space's: its
/// parent, children in order, depth and generation, shared with the
/// scene: `ui/docs/design/OWNERSHIP.md`, O2).
#[derive(Clone)]
struct Slot {
    /// The space's generation of its slot, copied: a handle's check reads
    /// the store's record alone.
    generation: u32,
    /// Its parameters; `None` for a free slot.
    params: Option<Arc<LayoutParams>>,
    /// Hidden: it or an ancestor is disabled (it has no rectangle then).
    hidden: bool,
}

pub(crate) struct Elements {
    /// The tree's links, generations and free slots, shared with the
    /// scene (`Scene::shared`). A removed subtree stays linked below its
    /// detached root until `release_retired`.
    space: alloc::sync::Arc<craft_space::Space>,
    slots: Vec<Slot>,
    /// Each element's graph data, by slot.
    nodes: craft_space::Paged<Option<Node>>,
    /// Each element's last solved rectangle from its parent's corner (the
    /// root's in window coordinates), as the scene lays it out: a base in a
    /// column and its run's shift (`craft_scene::Rects`), shared with the
    /// scene, which writes them (a subtree that moves keeps its own), and
    /// reports each change with what it was.
    rects: alloc::rc::Rc<craft_scene::Rects>,
    /// Window corners lately read (`corner`), by slot modulo its size,
    /// each with its slot and the epoch it was read in: siblings read
    /// their parent's once. A few kilobytes, whatever the tree's size.
    corners: core::cell::RefCell<Vec<(u32, u32, Lu, Lu)>>,
    /// Bumped by each change of a rectangle or a link: the corners read
    /// before are stale.
    epoch: core::cell::Cell<u32>,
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
    /// What each run's members reach, as of its stamp (`runs_reach`).
    run_reach: core::cell::RefCell<Vec<RunReach>>,
    /// The scene over this store's space (`scene::Live`), once a pass has
    /// built it: edits are made through to it here, and a pass borrows it
    /// (`scene::with_live`), as laying out measures texts in the store.
    pub(super) scene: Option<alloc::boxed::Box<super::scene::Live>>,
    /// The slots whose geometry may have moved, for the rules that read
    /// it (`Touched`).
    pub(crate) touched: Touched,
    /// Whether a pass has the scene: an edit then cannot reach it, and the
    /// next pass builds it again (`scene_stale`).
    pub(super) scene_lent: bool,
    pub(super) scene_stale: bool,
}

/// What a run's members reach from their parent's corner, less the run's
/// shift: the farthest right and bottom, and the members whose own
/// children overflow them (a reach looks into those).
/// What the stages changed that a rule reading geometry depends on: the
/// slots whose rectangle, style, scroll offset or place moved, and the
/// parents of runs of children a shift moved together (`ui/docs/design/OWNERSHIP.md`
/// §4, the split: the columns are the owner's, the edges the graph's).
/// Listed only while some rule reads geometry (`watched`); past `LISTED`
/// slots, `all`.
#[derive(Default)]
pub(crate) struct Touched {
    pub(crate) watched: bool,
    pub(crate) slots: Vec<u32>,
    pub(crate) shifted: Vec<u32>,
    /// Parents whose children came, went or moved (what peers read).
    pub(crate) kids: Vec<u32>,
    pub(crate) all: bool,
}

impl Touched {
    /// Slots listed past this many: every reader runs again instead.
    const LISTED: usize = 1 << 14;

    #[inline]
    pub(crate) fn note(&mut self, s: u32) {
        if !self.watched || self.all { return; }
        if self.slots.len() < Self::LISTED { self.slots.push(s) } else { self.all = true; self.slots = Vec::new(); }
    }

    pub(crate) fn note_shift(&mut self, parent: u32) {
        if !self.watched || self.all { return; }
        if self.shifted.len() < Self::LISTED { self.shifted.push(parent) } else { self.all = true; self.shifted = Vec::new(); }
    }

    pub(crate) fn note_kids(&mut self, parent: u32) {
        if !self.watched || self.all { return; }
        if self.kids.len() < Self::LISTED { self.kids.push(parent) } else { self.all = true; self.kids = Vec::new(); }
    }

    /// What was listed since the last take; the lists emptied.
    pub(crate) fn take(&mut self) -> (Vec<u32>, Vec<u32>, Vec<u32>, bool) {
        let all = core::mem::replace(&mut self.all, false);
        (core::mem::take(&mut self.slots), core::mem::take(&mut self.shifted), core::mem::take(&mut self.kids), all)
    }
}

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

/// Window corners kept (`Elements::corners`).
const CORNERS: usize = 1024;

/// Siblings moved alike are a run from this many on.
pub(crate) const RUN_FROM: usize = 16;

impl Elements {
    /// A tree of one element, the root, with `params` and `node`.
    pub(crate) fn new(params: LayoutParams, node: Node) -> Self {
        let space = alloc::sync::Arc::new(craft_space::Space::new());
        let root = space.make();
        debug_assert_eq!(root, 0, "the root is the first slot");
        let rects = alloc::rc::Rc::new(craft_scene::Rects::new());
        rects.track();
        let mut tree = Elements { space, rects, corners: core::cell::RefCell::new(alloc::vec![(u32::MAX, 0, Lu::ZERO, Lu::ZERO); CORNERS]), epoch: core::cell::Cell::new(1), slots: Vec::new(), nodes: craft_space::Paged::new(), retired: Vec::new(), moved: Vec::new(), changes: Vec::new(), taken: 0, carried: Vec::new(), runs: Vec::new(), run_reach: Default::default(), scene: None, scene_lent: false, scene_stale: false, touched: Touched::default() };
        let hidden = params.node.disabled;
        tree.slots.push(Slot { generation: 0, params: Some(super::scene::shared(params)), hidden });
        tree.nodes.push(Some(node));
        tree
    }

    /// The root element.
    pub(crate) fn root(&self) -> El {
        El { index: 0, generation: self.slots[0].generation }
    }

    /// The space of its links, shared with the scene.
    pub(crate) fn space(&self) -> &alloc::sync::Arc<craft_space::Space> { &self.space }

    /// Its rectangles, shared with the scene.
    pub(crate) fn rects(&self) -> &alloc::rc::Rc<craft_scene::Rects> { &self.rects }

    #[inline]
    fn slot(&self, el: El) -> Option<&Slot> {
        self.slots.get(el.index as usize).filter(|slot| slot.generation == el.generation && slot.params.is_some())
    }

    #[inline]
    fn el(&self, index: Option<u32>) -> Option<El> {
        let index = index?;
        Some(El { index, generation: self.slots[index as usize].generation })
    }

    /// Whether `el` is in the tree.
    pub(crate) fn contains(&self, el: El) -> bool {
        self.slot(el).is_some()
    }

    #[inline]
    pub(crate) fn parent(&self, el: El) -> Option<El> {
        self.slot(el)?;
        self.el(self.space.parent(el.index))
    }

    #[inline]
    pub(crate) fn first_child(&self, el: El) -> Option<El> {
        self.slot(el)?;
        self.el(self.space.first_child(el.index))
    }

    #[inline]
    pub(crate) fn last_child(&self, el: El) -> Option<El> {
        self.slot(el)?;
        self.el(self.space.last_child(el.index))
    }

    #[inline]
    pub(crate) fn next_sibling(&self, el: El) -> Option<El> {
        self.slot(el)?;
        self.el(self.space.next_sibling(el.index))
    }

    #[inline]
    pub(crate) fn prev_sibling(&self, el: El) -> Option<El> {
        self.slot(el)?;
        self.el(self.space.prev_sibling(el.index))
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
    #[inline]
    pub(crate) fn context(&self, el: El) -> Option<&Node> {
        self.slot(el)?;
        self.nodes.get(el.index as usize)?.as_ref()
    }

    #[inline]
    pub(crate) fn context_mut(&mut self, el: El) -> Option<&mut Node> {
        self.slot(el)?;
        self.nodes.get_mut(el.index as usize)?.as_mut()
    }

    /// `el`'s last solved rectangle, in logical pixels; `None` before its
    /// first solve, and while it or an ancestor is disabled.
    pub(crate) fn layout(&self, el: El) -> Option<XyRect> {
        let slot = self.slot(el)?;
        if slot.hidden { return None; }
        let rect = self.rects.get(el.index)?;
        // Its own from its parent's corner, plus that corner.
        Some(match self.space.parent(el.index) {
            Some(p) => { let (x, y) = self.corner(p); moved_by(rect, Off(x, y)) }
            None => rect,
        })
    }

    /// Slot `p`'s corner in window coordinates: its own from its parent's,
    /// plus its parent's, up to the nearest read this epoch.
    fn corner(&self, p: u32) -> (Lu, Lu) {
        let epoch = self.epoch.get();
        let mut cache = self.corners.borrow_mut();
        let hit = |cache: &[(u32, u32, Lu, Lu)], s: u32| { let (k, e, x, y) = cache[s as usize % CORNERS]; (k == s && e == epoch).then_some((x, y)) };
        if let Some(c) = hit(&cache, p) { return c; }
        // Up to the nearest ancestor read this epoch (or past the root).
        let mut chain: [u32; 32] = [0; 32];
        let mut n = 0;
        let mut at = Some(p);
        let mut corner = (Lu::ZERO, Lu::ZERO);
        while let Some(k) = at {
            if let Some(c) = hit(&cache, k) { corner = c; break; }
            if n == chain.len() {
                // Deeper than kept: the rest summed now.
                let mut far = (Lu::ZERO, Lu::ZERO);
                let mut up = Some(k);
                while let Some(u) = up { let r = self.rects.get(u).unwrap_or_default(); far = (far.0 + r.x[0], far.1 + r.y[0]); up = self.space.parent(u); }
                corner = far;
                break;
            }
            chain[n] = k;
            n += 1;
            at = self.space.parent(k);
        }
        for &k in chain[..n].iter().rev() {
            let r = self.rects.get(k).unwrap_or_default();
            corner = (corner.0 + r.x[0], corner.1 + r.y[0]);
            cache[k as usize % CORNERS] = (k, epoch, corner.0, corner.1);
        }
        corner
    }

    /// The corners read before are stale.
    fn moved_any(&self) {
        self.epoch.set(self.epoch.get().wrapping_add(1).max(1));
    }

    /// `el`'s rectangle from its parent's corner, where `layout` has one.
    pub(crate) fn local_rect(&self, el: El) -> Option<XyRect> {
        let slot = self.slot(el)?;
        if slot.hidden { None } else { self.rects.get(el.index) }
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
        let slot = Slot { generation: 0, params: Some(super::scene::shared(params)), hidden };
        // A freed slot first (its generation bumped by the space).
        let index = self.space.make();
        let slot = Slot { generation: self.space.generation(index), ..slot };
        if index as usize == self.slots.len() {
            self.slots.push(slot);
            self.nodes.push(Some(node));
        } else {
            self.slots[index as usize] = slot;
            self.nodes[index as usize] = Some(node);
        }
        let el = El { index, generation: self.space.generation(index) };
        self.attach(el, parent, before.filter(|&b| self.parent(b) == Some(parent)));
        self.touched.note(el.index);
        self.touched.note_kids(parent.index);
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
        if let Some(old) = self.parent(el) { self.touched.note_kids(old.index); }
        self.touched.note_kids(parent.index);
        self.detach(el);
        self.attach(el, parent, before);
        let hidden = self.slot(parent).is_some_and(|slot| slot.hidden);
        self.set_hidden(el, hidden);
        self.touched.note(el.index);
        super::scene::linked(self, el);
        true
    }

    /// Removes `el` and its subtree. `false` when it is not in the tree or
    /// is the root.
    pub(crate) fn remove(&mut self, el: El) -> bool {
        if self.parent(el).is_none() { return false; }
        if let Some(old) = self.parent(el) { self.touched.note_kids(old.index); }
        super::scene::unlinked(self, el);
        self.detach(el);
        let mut stack = alloc::vec![el.index];
        while let Some(index) = stack.pop() {
            self.slots[index as usize].params = None;
            self.nodes[index as usize] = None;
            self.retired.push(index);
            stack.extend(self.space.children(index));
        }
        true
    }

    /// The slots freed before the last layout pass may be reused: each
    /// unlinked and freed in the space, descendants first (each retired
    /// after its parent).
    pub(crate) fn release_retired(&mut self) {
        if !self.retired.is_empty() { self.moved_any(); }
        for s in self.retired.drain(..).rev() {
            self.space.detach(s);
            self.space.free(s);
        }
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
    /// parent's corner, with what it was): the elements whose rectangle
    /// changed. A subtree keeps its rectangles when its root moves; where
    /// the root moved by whole device pixels, paint moves what it keeps of
    /// the subtree with it (`carried`), else its descendants are noted
    /// moved too. `shifted`: the rows the scene moved together, by runs
    /// (their rectangles moved with their runs' shifts).
    pub(crate) fn publish(&mut self, rects: Vec<(El, Option<XyRect>, XyRect)>, shifted: Vec<(El, Off)>) -> BatchLayoutStats {
        let computed = rects.len();
        self.moved_any();
        // Rows shifted together first: the rectangles that follow are as
        // the shifts left them.
        for (first, by) in shifted {
            self.shift_from(first, by);
        }
        let mut below = Vec::new();
        // Each rectangle's carry, where it is one a run may take: by whole
        // device pixels, its size kept, its first change since taken.
        let mut alike: Vec<Option<(i32, i32)>> = Vec::with_capacity(rects.len());
        for &(el, old, rect) in &rects {
            let mut carry = None;
            if let Some(old) = old {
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
        for (k, (el, old, rect)) in rects.into_iter().enumerate() {
            if self.slot(el).is_none() { continue; }
            if in_run[k] {
                // Not noted moved: counted as changed, so that another
                // change before it is taken is not a carry.
                self.touch(el.index);
                self.count_change(el);
                continue;
            }
            match old {
                Some(old) if same_bits(&old, &rect) => continue,
                Some(old) => {
                    let by = (rect.x[0] - old.x[0], rect.y[0] - old.y[0]);
                    if by != (Lu::ZERO, Lu::ZERO) {
                        match super::frame::whole_px(by) {
                            Some(px) => self.carried.push((el, px)),
                            None => self.note_below(el, &mut below),
                        }
                    }
                }
                None => {}
            }
            self.touch(el.index);
            self.note_moved(el);
        }
        BatchLayoutStats { computed, ..BatchLayoutStats::default() }
    }

    /// Slot `i`'s base, or what its overflow reads (its children, its
    /// parameters), changed: its run's reach and its parent's are stale.
    fn touch(&mut self, i: u32) {
        self.rects.touch(i);
        if let Some(p) = self.space.parent(i) { self.rects.touch(p); }
    }

    /// What `parent`'s children reach, where it keeps them in runs: the
    /// farthest right and bottom of those laid out, from its corner, and
    /// those whose own children overflow them. O(runs) once each run's
    /// reach is kept.
    pub(crate) fn runs_reach(&self, parent: El) -> Option<(Option<(Lu, Lu)>, Vec<El>)> {
        self.slot(parent)?;
        let held = self.rects.runs();
        let runs = held.runs_of(parent.index)?;
        let mut cache = self.run_reach.borrow_mut();
        let (mut far, mut over): (Option<(Lu, Lu)>, Vec<El>) = (None, Vec::new());
        for (r, stamp, shift, members) in runs {
            let r = r as usize;
            if cache.len() <= r { cache.resize_with(r + 1, RunReach::default); }
            if cache[r].stamp != stamp || stamp == 0 {
                let mut reach = RunReach { stamp, far: None, over: Vec::new() };
                for &m in members {
                    let slot = &self.slots[m as usize];
                    if slot.hidden || slot.params.is_none() { continue; }
                    let Some(rect) = self.rects.base(m) else { continue };
                    reach.far = Some(reach.far.map_or((rect.x[1], rect.y[1]), |(x, y)| (x.max(rect.x[1]), y.max(rect.y[1]))));
                    let el = El { index: m, generation: self.slots[m as usize].generation };
                    if self.overflowing(el) != [false; 2] { reach.over.push(m); }
                }
                cache[r] = reach;
            }
            let reach = &cache[r];
            if let Some((x, y)) = reach.far {
                let (sx, sy) = shift.lu();
                let (x, y) = (x + sx, y + sy);
                far = Some(far.map_or((x, y), |(fx, fy)| (fx.max(x), fy.max(y))));
            }
            over.extend(reach.over.iter().map(|&m| El { index: m, generation: self.slots[m as usize].generation }));
        }
        Some((far, over))
    }

    /// `first` and every sibling after it moved by `by` (the scene's
    /// shift, by its runs): handed to paint as one run to the end where by
    /// whole device pixels, else each row noted moved.
    fn shift_from(&mut self, first: El, by: Off) {
        if self.slot(first).is_none() { return; }
        match super::frame::whole_px((by.0, by.1)) {
            Some(px) => self.runs.push((first, None, px)),
            None => {
                let mut below = Vec::new();
                let mut at = Some(first);
                while let Some(el) = at {
                    if self.rects.base(el.index).is_some() {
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
        let Some(first) = self.slot(el).and(self.space.first_child(el.index)) else { return };
        stack.clear();
        stack.push(first);
        while let Some(i) = stack.pop() {
            if let Some(next) = self.space.next_sibling(i) { stack.push(next); }
            if let Some(first) = self.space.first_child(i) { stack.push(first); }
            if self.rects.base(i).is_some() { let el = El { index: i, generation: self.slots[i as usize].generation }; self.note_moved(el); }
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
    /// (The scene puts it in its new siblings' runs as it lays out.)
    fn attach(&mut self, el: El, parent: El, before: Option<El>) {
        self.moved_any();
        let (i, p) = (el.index, parent.index);
        self.space.attach(i, p, before.map(|b| b.index));
        self.touch(p);
    }

    /// Unlinks `el` from its parent.
    fn detach(&mut self, el: El) {
        self.moved_any();
        if let Some(p) = self.space.parent(el.index) { self.touch(p); }
        self.space.detach(el.index);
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
            stack.extend(self.space.children(index).map(|c| (c, hidden)));
        }
    }

    /// Where grid `el`'s tracks are after the last layout.
    pub(crate) fn grid_geometry(&self, el: El) -> Option<craft_layout::GridGeometry> {
        self.slot(el)?;
        super::scene::grid_geometry(self, el)
    }

    /// The cell grid child `el` was placed in, `[column, row]`.
    pub(crate) fn grid_cell(&self, el: El) -> Option<[u32; 2]> {
        self.slot(el)?;
        super::scene::grid_cell(self, el)
    }

    /// What the layout says about `el`: overflow and its wrap line.
    /// `facts`' `overflowing` alone.
    pub(crate) fn overflowing(&self, el: El) -> [bool; 2] {
        overflowing(self, el).unwrap_or_default()
    }

    pub(crate) fn facts(&self, el: El) -> Option<craft_layout::LayoutFacts> {
        facts(self, el)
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
