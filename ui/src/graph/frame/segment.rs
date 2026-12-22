//! Segments: what each element paints, cached between frames, and the
//! diff of an old segment against a new one into damage.
//!
//! Invariants:
//! - An operation paints no pixel outside its footprint; `drawn` is the
//!   union of the footprints.
//! - Inside an operation's opaque interior it paints that color whatever
//!   lies below; outside its `flat` rectangles it may have antialiased
//!   pixels, and only there must a damage rectangle not cut it.
//! - A local segment is built at its sub-pixel remainder and lands
//!   `origin` whole device pixels away: moved by whole pixels, its
//!   operations are the same and its rectangles move by an integer add
//!   (`Segment::translate`).
//! - `diff_damage` damages every pixel whose stack the change alters; a
//!   solid fill replaced by one of the same color damages only what lies
//!   outside both interiors.

use super::*;

/// An element's own paint operations and where they can paint, in device
/// pixels of its content space. Only an element that paints keeps its
/// operations (`SegmentBody`); every element keeps its bounds and the
/// rectangle it draws in. Reads see an empty body when it has none.
///
/// Local segments (`docs/history/FRAMEWORK.md` §6.4, §9.1): the operations and glyphs
/// of most elements are built with the element at its sub-pixel remainder
/// and land `origin` whole device pixels away (a `Shift`); its rectangles
/// are in content space, moved by `origin` exactly. So an element moved by
/// whole device pixels has the same operations, and its rectangles move by
/// an integer add (`translate`).
///
/// A segment not built (a culled element's, waiting: `Graph::cull_distance`)
/// keeps only its bounds; the rest (`SegmentHead`) is boxed, made when the
/// segment is first written, and reads see an empty head until then.
#[derive(Clone, Debug, Default)]
pub(crate) struct Segment {
    /// The element's bounds.
    pub bounds: IRect,
    pub(super) head: Option<Box<SegmentHead>>,
}

impl PartialEq for Segment {
    fn eq(&self, other: &Segment) -> bool { self.bounds == other.bounds && **self == **other }
}

impl core::ops::Deref for Segment {
    type Target = SegmentHead;

    #[inline]
    fn deref(&self) -> &SegmentHead {
        match &self.head {
            Some(head) => head,
            None => &EMPTY_HEAD,
        }
    }
}

impl core::ops::DerefMut for Segment {
    #[inline]
    fn deref_mut(&mut self) -> &mut SegmentHead {
        self.head.get_or_insert_with(Default::default)
    }
}

// A segment's head before it is built: nothing drawn, nothing kept.
pub(super) static EMPTY_HEAD: SegmentHead = SegmentHead {
    origin: (0, 0),
    local: [0; 5],
    drawn: IRect { x0: 0, y0: 0, x1: 0, y1: 0 },
    shown_opacity: 0.0,
    body: None,
};

/// What a built segment keeps beside its bounds.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SegmentHead {
    /// Where its operations land, in device pixels of its content space.
    pub origin: (i32, i32),
    /// For a local segment: its remainders, size and scale (`f32` bits),
    /// what besides its inputs its operations read (`local()`; all zero
    /// for none: a scale is never 0).
    pub(super) local: [u32; 5],
    /// The union of the footprints.
    pub drawn: IRect,
    /// The opacity it shows at, its ancestors' included (0 when it or an
    /// ancestor is hidden, or it was never painted): at 0 it and its
    /// subtree change no pixel.
    pub shown_opacity: f32,
    pub(super) body: Option<Box<SegmentBody>>,
}

impl SegmentHead {
    /// For a local segment, its key: remainders, size and scale.
    #[inline]
    pub(crate) fn local(&self) -> Option<[u32; 5]> {
        (self.local[4] != 0).then_some(self.local)
    }

    pub(crate) fn set_local(&mut self, local: Option<[u32; 5]>) {
        debug_assert!(local.is_none_or(|key| key[4] != 0), "a scale is never 0");
        self.local = local.unwrap_or_default();
    }

    /// Whether it keeps a body: it paints something.
    pub(crate) fn has_body(&self) -> bool {
        self.body.is_some()
    }
}

impl core::ops::Deref for SegmentHead {
    type Target = SegmentBody;

    #[inline]
    fn deref(&self) -> &SegmentBody {
        match &self.body {
            Some(body) => body,
            None => &EMPTY_BODY,
        }
    }
}

// The body of a segment that paints nothing: empty vectors allocate
// nothing, so one constant serves every thread.
pub(super) static EMPTY_BODY: SegmentBody = SegmentBody {
    ops: Vec::new(),
    glyphs: GlyphPlanes { ids: Vec::new(), x: Vec::new(), y: Vec::new() },
    footprints: Vec::new(),
    opaque: Vec::new(),
    flat: Vec::new(),
    clip: None,
    transformed_glyphs: false,
};

/// What a segment that paints keeps beside its bounds.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SegmentBody {
    pub ops: Vec<PaintOp>,
    /// The planes of this segment's glyph runs; runs index into them.
    pub glyphs: GlyphPlanes,
    /// Each operation's footprint: it paints no pixel outside. A glyph
    /// run's is the union of its glyphs' (see `unit_footprint`).
    pub footprints: Vec<IRect>,
    /// Each operation's opaque interior (empty when none) and its color:
    /// there it paints that color whatever lies below.
    pub opaque: Vec<(IRect, u32)>,
    /// Where each operation has no antialiased pixels, as the union of two
    /// rectangles (a rounded shape's: all but its corners): a damage
    /// rectangle may cut it there (see `widen_damage`).
    pub flat: Vec<[IRect; 2]>,
    /// The clip the element applies to its children.
    pub clip: Option<(Bounds, [f32; 4])>,
    /// A nested transform can turn glyph ink away from its original position.
    /// In that case damage uses the mapped run bounds for each glyph.
    pub(super) transformed_glyphs: bool,
}

/// The elements waiting to be built (`Graph::stale`), soonest due first:
/// each is due once the scroll travel reaches the travel when it was
/// checked plus its distance then.
#[derive(Default)]
pub(crate) struct Stale {
    /// Recheck queued segments once when the viewport or layer space changes.
    pub(super) recheck_all: bool,
    pub(super) heap: alloc::collections::BinaryHeap<core::cmp::Reverse<(i64, El)>>,
    // Only the earliest outstanding wakeup for a slot and generation
    // counts. A size change can bring a still-culled box much closer.
    deadlines: hashbrown::HashMap<El, i64>,
    /// Its length after the last compaction.
    pub(super) kept: usize,
}

impl Stale {
    pub(crate) fn invalidate_distances(&mut self) { self.recheck_all = !self.heap.is_empty(); }

    /// `el`, `distance` device pixels away at travel `at`.
    pub(crate) fn push(&mut self, el: El, distance: i64, at: i64) {
        let due = at.saturating_add(distance);
        if self.deadlines.get(&el).is_some_and(|&scheduled| scheduled <= due) { return; }
        self.deadlines.insert(el, due);
        self.heap.push(core::cmp::Reverse((due, el)));
    }

    /// One waiting element that travel `travel` may have brought near,
    /// taken; `None` when none is due.
    pub(super) fn due(&mut self, travel: i64) -> Option<El> {
        while let Some(&core::cmp::Reverse((due, el))) = self.heap.peek() {
            if due > travel { break; }
            self.heap.pop();
            if self.deadlines.get(&el) == Some(&due) {
                self.deadlines.remove(&el);
                return Some(el);
            }
        }
        None
    }

    /// Drops the entries of elements no longer waiting (`live` false),
    /// once the entries have doubled since the last time: in all, a
    /// constant per entry.
    pub(super) fn compact(&mut self, live: impl Fn(El) -> bool) {
        if self.heap.len() <= 2 * self.kept.max(64) { return; }
        self.deadlines.retain(|&el, _| live(el));
        self.heap.retain(|core::cmp::Reverse((due, el))| self.deadlines.get(el) == Some(due));
        self.kept = self.heap.len();
    }

    pub(crate) fn is_empty(&self) -> bool { self.heap.is_empty() }
}

/// What a segment's content reads from the element's ancestors.
#[derive(Clone, Debug)]
pub(crate) struct Inherited {
    pub opacity: f32,
    pub text: ResolvedText,
    /// Every ancestor shows.
    pub visible: bool,
    /// The `visible` setting it inherits: hidden by an ancestor's
    /// `invisible()` (`Style::visible`).
    pub hidden: bool,
}

impl Inherited {
    pub(crate) fn root() -> Self {
        Self { opacity: 1.0, text: ResolvedText::default(), visible: true, hidden: false }
    }

    /// What `data`'s children inherit.
    pub(super) fn child(&self, data: &Node) -> Self {
        Self {
            // An effect layer's opacity is the compositor's.
            opacity: if data.effect_root { self.opacity } else { self.opacity * data.style.opacity },
            text: if *data.sets_text { data.style.text.inherit(&self.text) } else { self.text },
            visible: self.visible && Graph::visible(data),
            hidden: !data.style.visible.unwrap_or(!self.hidden),
        }
    }
}

/// What each element passes to its children while a frame paints: inherited
/// values, place and layer (`Graph::context_memo`).
/// An index by slot into the entries set (an element's generation
/// checked): a frame's lookups are a table read, not a hash. The index is
/// four bytes a slot, kept between memos (a memo's dropping empties what
/// it set and gives it back), so a new memo writes no table the size of
/// the tree.
pub(crate) struct ContextMemo {
    pub(super) chain: Vec<El>,
    pub(super) index: Vec<u32>,
    pub(super) entries: Vec<(El, (Inherited, Place, Option<usize>))>,
}

crate::local::ui_local! {
    static MEMO_INDEX: core::cell::Cell<Vec<u32>> = core::cell::Cell::new(Vec::new());
}

impl ContextMemo {
    /// A memo with the kept index, if no other memo holds it.
    pub(crate) fn new() -> Self {
        ContextMemo { chain: Vec::new(), index: MEMO_INDEX.with(|i| i.take()), entries: Vec::new() }
    }

    #[inline]
    pub(crate) fn get(&self, el: &El) -> Option<&(Inherited, Place, Option<usize>)> {
        let at = *self.index.get(el.slot_index())?;
        match self.entries.get(at.wrapping_sub(1) as usize) {
            Some((e, entry)) if e == el => Some(entry),
            _ => None,
        }
    }

    pub(crate) fn insert(&mut self, el: El, entry: (Inherited, Place, Option<usize>)) {
        let i = el.slot_index();
        if self.index.len() <= i { self.index.resize(i + 1, 0); }
        match self.index[i] {
            0 => { self.entries.push((el, entry)); self.index[i] = self.entries.len() as u32; }
            at => self.entries[at as usize - 1] = (el, entry),
        }
    }

    pub(crate) fn clear(&mut self) {
        for (el, _) in self.entries.drain(..) { self.index[el.slot_index()] = 0; }
    }
}

impl Default for ContextMemo {
    fn default() -> Self { ContextMemo::new() }
}

impl Drop for ContextMemo {
    fn drop(&mut self) {
        self.clear();
        let index = core::mem::take(&mut self.index);
        if index.capacity() == 0 { return; }
        let give = |i: &core::cell::Cell<Vec<u32>>| { let kept = i.take(); i.set(if kept.capacity() >= index.capacity() { kept } else { index }); };
        // (At a thread's end the kept index may be gone first.)
        #[cfg(feature = "std")]
        let _ = MEMO_INDEX.try_with(give);
        #[cfg(not(feature = "std"))]
        MEMO_INDEX.with(give);
    }
}

/// One drawing step as the canvas performs it: a whole operation, or one
/// glyph of a run. Damage and the proof's model reason about units.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Unit {
    pub op: u32,
    /// The glyph, or `WHOLE`.
    pub glyph: u32,
}

pub(crate) const WHOLE: u32 = u32::MAX;

impl Segment {
    /// Where its operations land, in logical pixels of its place: its
    /// origin, as `Scene::resolved` folds a `Shift` (so a renderer that
    /// takes the place's `Shift` exactly draws each operation within float
    /// rounding of `origin` plus its local coordinates, which its
    /// footprints, in whole device pixels with their margins, hold).
    #[inline]
    pub(crate) fn landing(&self, scale: f32) -> (f32, f32) {
        (self.origin.0 as f32 / scale, self.origin.1 as f32 / scale)
    }

    /// Moved `(dx, dy)` whole device pixels: its origin and its rectangles
    /// (empty ones stay as they are; its bounds always move).
    pub(crate) fn translate(&mut self, dx: i32, dy: i32) {
        if (dx, dy) == (0, 0) {
            return;
        }
        let moved = |r: &mut IRect| if !damage::is_empty(r) { *r = translated(*r, (dx, dy)); };
        self.bounds = translated(self.bounds, (dx, dy));
        // Not built: only its bounds (its origin lands nothing).
        let Some(head) = self.head.as_deref_mut() else { return };
        moved(&mut head.drawn);
        head.origin = (head.origin.0.saturating_add(dx), head.origin.1.saturating_add(dy));
        if let Some(body) = &mut head.body {
            body.footprints.iter_mut().for_each(moved);
            body.opaque.iter_mut().for_each(|(r, _)| moved(r));
            body.flat.iter_mut().for_each(|pair| pair.iter_mut().for_each(moved));
        }
    }

    #[cfg(feature = "std")]
    pub(crate) fn units(&self, out: &mut Vec<Unit>) {
        self.units_in(0..self.ops.len(), out);
    }

    fn units_in(&self, ops: core::ops::Range<usize>, out: &mut Vec<Unit>) {
        out.clear();
        let start = ops.start;
        for (index, op) in self.ops[ops].iter().enumerate() {
            let i = start + index;
            match *op {
                PaintOp::Glyphs { start, end, .. } => out.extend((start..end).map(|glyph| Unit { op: i as u32, glyph })),
                _ => out.push(Unit { op: i as u32, glyph: WHOLE }),
            }
        }
    }

    pub(crate) fn unit_footprint(&self, unit: Unit, text: &mut TextSystem, scale: f32) -> IRect {
        if unit.glyph == WHOLE || self.transformed_glyphs {
            return self.footprints[unit.op as usize];
        }
        let g = unit.glyph as usize;
        match self.ops[unit.op as usize] {
            PaintOp::Glyphs { font, size, skew, .. } => {
                let r = glyph_footprint(text.ink(font, self.glyphs.ids[g]), self.glyphs.x[g], self.glyphs.y[g], size, skew, scale);
                if damage::is_empty(&r) { r } else { IRect { x0: r.x0 + self.origin.0, y0: r.y0 + self.origin.1, x1: r.x1 + self.origin.0, y1: r.y1 + self.origin.1 } }
            }
            _ => IRect::default(),
        }
    }

    pub(crate) fn unit_opaque(&self, unit: Unit) -> (IRect, u32) {
        if unit.glyph == WHOLE { self.opaque[unit.op as usize] } else { (IRect::default(), 0) }
    }
}

/// A matching run lets the unit diff skip all its glyphs. The positions
/// use the same bitwise comparison as `same_unit`.
fn same_op(a: &Segment, i: usize, b: &Segment, j: usize) -> bool {
    match (&a.ops[i], &b.ops[j]) {
        (PaintOp::Glyphs { start: a0, end: a1, .. }, PaintOp::Glyphs { start: b0, end: b1, .. }) => {
            if a1 - a0 != b1 - b0 || a.origin != b.origin || run_style(&a.ops[i]) != run_style(&b.ops[j]) { return false; }
            let a_range = *a0 as usize..*a1 as usize;
            let b_range = *b0 as usize..*b1 as usize;
            let positions = |left: &[f32], right: &[f32]| left[a_range.clone()].iter().zip(&right[b_range.clone()])
                .all(|(x, y)| x.to_bits() == y.to_bits());
            a.glyphs.ids[a_range.clone()] == b.glyphs.ids[b_range.clone()]
                && positions(&a.glyphs.x, &b.glyphs.x) && positions(&a.glyphs.y, &b.glyphs.y)
        }
        (PaintOp::Glyphs { .. }, _) | (_, PaintOp::Glyphs { .. }) => false,
        _ => a.footprints[i] == b.footprints[j] && a.ops[i] == b.ops[j],
    }
}

/// A glyph run's style: everything but its glyphs.
pub(super) fn run_style(op: &PaintOp) -> Option<(u32, u32, Rgba, u32, u32)> {
    match *op {
        PaintOp::Glyphs { font, size, color, skew, opacity, .. } => Some((font, size.to_bits(), color, skew.to_bits(), opacity.to_bits())),
        _ => None,
    }
}

/// Whether two units paint identically, in the same content space. A
/// glyph's footprint follows from its glyph, origin and run style.
pub(super) fn same_unit(a: &Segment, ua: Unit, b: &Segment, ub: Unit) -> bool {
    match (ua.glyph == WHOLE, ub.glyph == WHOLE) {
        (true, true) => a.footprints[ua.op as usize] == b.footprints[ub.op as usize] && a.ops[ua.op as usize] == b.ops[ub.op as usize],
        (false, false) => {
            let (ga, gb) = (ua.glyph as usize, ub.glyph as usize);
            run_style(&a.ops[ua.op as usize]) == run_style(&b.ops[ub.op as usize])
                && a.origin == b.origin
                && a.glyphs.ids[ga] == b.glyphs.ids[gb]
                && a.glyphs.x[ga].to_bits() == b.glyphs.x[gb].to_bits()
                && a.glyphs.y[ga].to_bits() == b.glyphs.y[gb].to_bits()
        }
        _ => false,
    }
}

/// Work space for comparing all changed segments of a frame. Each pair
/// overwrites the prior contents, retaining capacity until the frame ends.
#[derive(Default)]
pub(super) struct DamageScratch {
    old: Vec<Unit>,
    new: Vec<Unit>,
    front: Vec<bool>,
    back: Vec<bool>,
    sides_a: Vec<crate::plan::Side>,
    sides_b: Vec<crate::plan::Side>,
}

fn translated(r: IRect, (dx, dy): (i32, i32)) -> IRect {
    IRect { x0: r.x0.saturating_add(dx), y0: r.y0.saturating_add(dy), x1: r.x1.saturating_add(dx), y1: r.y1.saturating_add(dy) }
}

/// The damage of an element's segment changing from `old` to `new`. Moved
/// whole (the same size elsewhere), every unit moved: what it drew before
/// and what it draws now, without comparing unit by unit (each unit's
/// footprint is inside its segment's `drawn`, so this covers what the
/// comparison would). Otherwise the comparison ([`diff_damage`]).
pub(super) fn damage_change(old: &Segment, delta: (i32, i32), new: &Segment, place: &Place, text: &mut TextSystem, scale: f32, scratch: &mut DamageScratch, out: &mut Vec<IRect>) {
    let size = |r: &IRect| (r.x1 - r.x0, r.y1 - r.y0);
    // A move needs only the two rectangles. Avoid copying glyphs and
    // paint operations just to find their old position in the new frame.
    let bounds = translated(old.bounds, delta);
    let moved = (bounds.x0, bounds.y0) != (new.bounds.x0, new.bounds.y0) && size(&bounds) == size(&new.bounds);
    if moved {
        let drawn = if damage::is_empty(&old.drawn) { old.drawn } else { translated(old.drawn, delta) };
        out.push(place.device(drawn));
        out.push(place.device(new.drawn));
    } else {
        let mut shifted;
        let old = if delta == (0, 0) || old.ops.is_empty() { old } else {
            shifted = old.clone();
            shifted.translate(delta.0, delta.1);
            &shifted
        };
        // A clipped document can have many more glyphs than the viewport
        // can show. Replaying its visible area is cheaper than flattening
        // and comparing two document-sized sequences of damage units.
        if old.glyphs.len() + new.glyphs.len() > 32_768 && place.matrix.is_none() {
            let drawn = damage::union(&old.drawn, &new.drawn);
            let height = |rect: IRect| i64::from(rect.y1) - i64::from(rect.y0);
            if height(drawn) > 4 * height(place.clip) {
                out.push(place.device(drawn));
                return;
            }
        }
        diff_damage(old, new, place, text, scale, scratch, out);
    }
}

/// Changed units beyond which a segment's damage is its changed ops whole
/// (`diff_damage`).
pub(super) const WHOLE_OPS: usize = 24;

/// The damage between an element's old and new segments at `place`, onto
/// `out`. Units equal in both, before and after the first and last
/// difference, need none. Between them, when both sides have as many units,
/// the units pair up in order: equal pairs need none, and a pair of solid
/// fills of one color needs only what lies outside both opaque interiors.
/// Every other unit damages its footprint.
pub(super) fn diff_damage(old: &Segment, new: &Segment, place: &Place, text: &mut TextSystem, scale: f32, scratch: &mut DamageScratch, out: &mut Vec<IRect>) {
    use crate::plan::{Side, common_ends, cover_all, paired_middle};
    let (a, b) = (&mut scratch.old, &mut scratch.new);
    let (old_end, new_end) = (old.ops.len(), new.ops.len());
    let n = old_end.min(new_end);
    let front = (0..n).take_while(|&i| same_op(old, i, new, i)).count();
    let back = (0..n - front).take_while(|&i| same_op(old, old_end - 1 - i, new, new_end - 1 - i)).count();
    old.units_in(front..old_end - back, a);
    new.units_in(front..new_end - back, b);
    let eq = |i: usize, j: usize| same_unit(old, a[i], new, b[j]);
    // Equalities from the front and from the back, each up to its first
    // difference; `common_ends` (verified) takes the prefix and suffix.
    let n = a.len().min(b.len());
    let (front, back) = (&mut scratch.front, &mut scratch.back);
    front.clear();
    back.clear();
    for i in 0..n {
        let same = eq(i, i);
        front.push(same);
        if !same {
            break;
        }
    }
    for s in 0..n {
        let same = eq(a.len() - 1 - s, b.len() - 1 - s);
        back.push(same);
        if !same {
            break;
        }
    }
    let (prefix, suffix) = common_ends(front, back, a.len(), b.len());
    let (a_end, b_end) = (a.len() - suffix, b.len() - suffix);
    // Much of it changed (other words): each op the changed units are of,
    // whole, instead of a footprint a glyph. A run's footprint holds its
    // glyphs', so this covers every pixel the pairing would.
    if a_end - prefix + b_end - prefix > WHOLE_OPS {
        for (segment, units) in [(old, &a[prefix..a_end]), (new, &b[prefix..b_end])] {
            let mut last = u32::MAX;
            for unit in units {
                if unit.op == last { continue; }
                last = unit.op;
                let footprint = segment.footprints[unit.op as usize];
                if !damage::is_empty(&footprint) { out.push(place.device(footprint)); }
            }
        }
        return;
    }
    let mut side = |segment: &Segment, unit: Unit| {
        let (opaque, color) = segment.unit_opaque(unit);
        Side { footprint: place.device(segment.unit_footprint(unit, text, scale)), opaque: place.device_opaque(opaque), color }
    };
    let (sides_a, sides_b) = (&mut scratch.sides_a, &mut scratch.sides_b);
    sides_a.clear();
    sides_b.clear();
    sides_a.extend(a[prefix..a_end].iter().map(|&unit| side(old, unit)));
    sides_b.extend(b[prefix..b_end].iter().map(|&unit| side(new, unit)));
    if sides_a.len() == sides_b.len() {
        // The common prefix is known. Reuse its buffer for pair equality.
        let same = front;
        same.clear();
        same.extend((prefix..a_end).map(|k| eq(k, k)));
        paired_middle::<crate::memory::Heap>(sides_a, sides_b, same, out);
    } else {
        cover_all::<crate::memory::Heap>(sides_a, out);
        cover_all::<crate::memory::Heap>(sides_b, out);
    }
}
