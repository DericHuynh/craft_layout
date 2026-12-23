//! Layout as a family of the graph (`reactive/FAMILIES.md` §3.10, U2–U3),
//! pulled on demand.
//!
//! What the layout says about an element (its bounds, how far it scrolls,
//! which of its style conditions hold, where bytes of its text are) is a
//! rule: reading it brings the layout up to date first, if the tree
//! changed since it last ran (`ensure_layout`), then measures. No phase
//! copies layout results into cells: a rule reads the layout as it is now,
//! never as of a pass or a frame before.
//!
//! What tells those rules the layout moved is the root's round hook
//! (`round`, `Cx::on_round`): before each round of a flush it lays out what
//! the round before changed, writes the tree's revision when anything
//! moved (the rules reading bounds, ranges and layout facts run again in
//! that flush), tells the rules of local style conditions of the elements
//! whose state changed (per element), writes scroll offsets back, and
//! hands windowed lists the heights of their rows. So a rule reading
//! layout, and what it writes, settle in the flush that changed the tree.
//!
//! Feedback through layout (a container query whose result resizes its
//! container, a size following its own bounds) runs round after round in
//! the same flush until it settles; one that never settles stops at the
//! flush's round limit and goes on in the next frame
//! (`Cx::defer_past_round_limit`), so it cannot hang one.
//!
//! The host's own reads (`ElementRef::bounds`, the harness) read the
//! element graph as the last layout left it: writes from outside a flush
//! do not lay out once per read.

#[allow(unused_imports)]
use super::*;
use crate::paint::Bounds;
use craft_planes::Handle;

/// What an output asks of the layout.
#[derive(Clone)]
pub(super) enum Track {
    /// Its bounds in the window, or (`true`) in the content of the scroll
    /// container it is in (where it is in what scrolls, which scrolling
    /// does not change).
    Bounds(bool),
    /// How far it can scroll on each axis.
    Range,
    /// Which of its style conditions hold, a bit each.
    Conditions(Rc<[crate::condition::Condition]>, crate::condition::ConditionReads),
}

impl Track {
    pub(super) fn conditions(tests: Rc<[crate::condition::Condition]>) -> Self {
        let reads = crate::condition::ConditionReads::of(&tests);
        Self::Conditions(tests, reads)
    }

    /// A local rule reads the element's state or the host window.
    /// Neither requires a geometry pass.
    fn local(&self) -> bool {
        matches!(self, Self::Conditions(_, reads) if !reads.graph)
    }
}

/// An output's value.
#[derive(Clone, PartialEq, Debug)]
pub(super) enum Out {
    Bounds(Bounds),
    Range((f32, f32)),
    Conditions(u64),
}

/// Where bytes of a text are, relative to the element holding it
/// ([`Ui::caret_places_cell`](super::Ui::caret_places_cell)): per byte asked about, the caret's place
/// before it, `(x, y, line height)`. The caret is a derived attribute of
/// the text (`reactive/FAMILIES.md` §3.10).
#[derive(Clone, PartialEq, Debug, Default)]
pub struct CaretPlaces { at: Vec<(usize, (f32, f32, f32))> }

impl CaretPlaces {
    /// Where the caret before `byte` is, if `byte` was asked about.
    pub fn at(&self, byte: usize) -> Option<(f32, f32, f32)> {
        self.at.iter().find(|(b, _)| *b == byte).map(|&(_, place)| place)
    }
}

/// The root's layout family.
#[derive(Clone, Copy)]
struct Layout {
    /// By slot, a member per element whose state word some output read
    /// (its own local conditions, a group's or a peer's): touched when the
    /// word changes.
    states: Keyed<'static, u32, ()>,
    /// Moves on when more states changed than the graph lists.
    all_states: Input<'static, u64>,
    /// The outputs asked for, by key: the element and what it asks.
    tracked: Keyed<'static, u32, (El, Track)>,
    /// By slot, a member per element some output's geometry depends on
    /// (its own, its ancestors'): no values, the store's columns hold
    /// them; the round hook touches the slots the stages changed
    /// (`Touched`), so an output runs again when what it read moved
    /// (`ui/docs/design/OWNERSHIP.md` §4, the split).
    slots: Keyed<'static, u32, ()>,
    /// By slot, a member per element whose subtree's geometry an output
    /// depends on (a scroll range reads its content's reach).
    subtree: Keyed<'static, u32, ()>,
    /// By slot, a member per element whose list of children some output
    /// read (a peer is an earlier sibling): touched when a child comes,
    /// goes or moves.
    kids: Keyed<'static, u32, ()>,
    /// Moves on when more changed than the store listed.
    all_geometry: Input<'static, u64>,
    /// Moves on when a preference changed.
    prefs: Input<'static, u64>,
}

/// What an output's measure read (`note`, while `recording`): the members
/// its rule then reads, so it runs again when any of them is touched.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) enum Read {
    /// An element's state word.
    State(u32),
    /// An element's window geometry: its own slot and its ancestors'.
    Chain(u32),
    /// An element's subtree's geometry.
    Subtree(u32),
    /// The children lists an element's peers are found in: its parent's
    /// and each ancestor's parent's.
    Peers(u32),
    /// The preferences.
    Prefs,
}

crate::local::window_local! {
    static LAYOUT: core::cell::Cell<Option<Layout>> = core::cell::Cell::new(None);
    /// The next output's key.
    static NEXT: core::cell::Cell<u32> = core::cell::Cell::new(1);
    /// Outputs that read geometry (not only local conditions): while there
    /// are any, each flush round lays out first.
    static GEOMETRY_READERS: core::cell::Cell<usize> = core::cell::Cell::new(0);
    /// The keys of output cells made before their element (`Ui::bounds_cell`),
    /// by the cell's address, until it is mounted.
    static KEYS: RefCell<alloc::collections::BTreeMap<u64, u32>> = RefCell::new(alloc::collections::BTreeMap::new());
    /// Scroll offsets written back: the element, the cell's handler and
    /// the offset last written.
    static SCROLLS: RefCell<Vec<(El, crate::rx::HandlerId<(f32, f32)>, Option<(f32, f32)>)>> = RefCell::new(Vec::new());
    /// The layout's revision (states and geometry, scrolls, preferences) the
    /// tree's cell last said.
    static SEEN: core::cell::Cell<((u64, u64), u64, u64)> = core::cell::Cell::new(((0, 0), 0, 0));
    /// Laying out now: a rule pulled while it does reads what is there.
    static LAYING: core::cell::Cell<bool> = core::cell::Cell::new(false);
    /// Styles or words wait to deliver this round (the round hook asks):
    /// a layout now would lay out without them, and again with them.
    static WAITING: core::cell::Cell<bool> = core::cell::Cell::new(false);
    /// Views being mounted (`mounting`): what they add changes the tree
    /// again, so the round hook waits for them.
    static MOUNTING: core::cell::Cell<u32> = core::cell::Cell::new(0);
    /// Something the hook did since `sync_layout` last asked.
    static MOVED: core::cell::Cell<bool> = core::cell::Cell::new(false);
    /// What a measure being recorded read (`recording`).
    static READS: RefCell<Option<Vec<Read>>> = RefCell::new(None);
    /// The preferences' revision the round hook last saw.
    static PREFS_SEEN: core::cell::Cell<u64> = core::cell::Cell::new(0);
    /// The children of each parent whose `slots` member some output read:
    /// a run's shift under the parent moves them without a write each.
    static CHAIN_KIDS: RefCell<alloc::collections::BTreeMap<u32, alloc::collections::BTreeSet<u32>>> = RefCell::new(alloc::collections::BTreeMap::new());
    /// Outputs reading a subtree's geometry (`subtree`).
    static SUBTREE_READERS: core::cell::Cell<usize> = core::cell::Cell::new(0);
    /// Rows windowed regions measure, by region (`measurer`): each row's
    /// element and the height last told, and the region's handler.
    static MEASURES: RefCell<alloc::collections::BTreeMap<u32, Measures>> = RefCell::new(alloc::collections::BTreeMap::new());
}

/// A windowed region's rows, measured once a pass (`sync_layout`): the
/// heights that changed go to its handler in one batch, not a cell per row.
struct Measures {
    handler: crate::rx::HandlerId<Vec<(u64, f32)>>,
    /// Each row's element, the height last told, and how many rounds to
    /// wait before measuring it.
    rows: alloc::collections::BTreeMap<u64, (El, Option<f32>, u8)>,
}

/// A region's measurer: `on` hears, once a pass, the rows whose heights
/// the layout changed (`(row, height)`). Its key, to add and drop rows.
pub(super) fn measurer<'b>(cx: &mut Ui<'b>, on: impl Fn(&mut Ui<'b>, &Vec<(u64, f32)>) + 'b) -> u32 {
    let key = new_key();
    let id = cx.handler(on);
    // SAFETY: dropped in the scope's cleanup; a stale handler does nothing.
    let handler: crate::rx::HandlerId<Vec<(u64, f32)>> = unsafe { crate::rx::erase(id) };
    MEASURES.with(|m| m.borrow_mut().insert(key, Measures { handler, rows: alloc::collections::BTreeMap::new() }));
    cx.on_cleanup(move |_| MEASURES.with(|m| { m.borrow_mut().remove(&key); }));
    key
}

/// Measures `row` of region `key` by `el`'s height from the next pass on.
pub(super) fn measure_row(key: u32, row: u64, el: El) {
    MEASURES.with(|m| if let Some(m) = m.borrow_mut().get_mut(&key) { m.rows.insert(row, (el, None, 0)); });
}

/// Measures `row` again, now another key's (`Cx::rekey_row`): from the
/// round after next, when its values have reached the layout (the next
/// round's layout still has the old key's).
pub(super) fn remeasure_row(key: u32, row: u64, el: El) {
    MEASURES.with(|m| if let Some(m) = m.borrow_mut().get_mut(&key) { m.rows.insert(row, (el, None, 2)); });
}

/// No longer measures `row` of region `key`.
pub(super) fn unmeasure_row(key: u32, row: u64) {
    MEASURES.with(|m| if let Some(m) = m.borrow_mut().get_mut(&key) { m.rows.remove(&row); });
}

/// The rows whose heights changed, per region's handler.
fn measured() -> Vec<(crate::rx::HandlerId<Vec<(u64, f32)>>, Vec<(u64, f32)>)> {
    MEASURES.with(|m| {
        let mut m = m.borrow_mut();
        if m.is_empty() { return Vec::new(); }
        graph::with(|g| m.values_mut().filter_map(|region| {
            let changed: Vec<(u64, f32)> = region.rows.iter_mut().filter_map(|(&row, (el, last, wait))| {
                if *wait > 0 { *wait -= 1; return None; }
                let h = g.bounds(*el)?.height;
                (*last != Some(h)).then(|| { *last = Some(h); (row, h) })
            }).collect();
            (!changed.is_empty()).then_some((region.handler, changed))
        }).collect()).unwrap_or_default()
    })
}

/// Makes the layout family with the root.
pub(super) fn install(root: &mut Ctx<'static>) {
    let states: Keyed<'static, u32, ()> = root.keyed_dense(|&s| s);
    let all_states: Input<'static, u64> = root.input(0);
    let tracked: Keyed<'static, u32, (El, Track)> = root.keyed();
    let slots: Keyed<'static, u32, ()> = root.keyed_dense(|&s| s);
    let subtree: Keyed<'static, u32, ()> = root.keyed_dense(|&s| s);
    let kids: Keyed<'static, u32, ()> = root.keyed_dense(|&s| s);
    let all_geometry: Input<'static, u64> = root.input(0);
    let prefs: Input<'static, u64> = root.input(0);
    LAYOUT.with(|l| l.set(Some(Layout { states, all_states, tracked, slots, subtree, kids, all_geometry, prefs })));
    PREFS_SEEN.with(|p| p.set(crate::condition::pref_epoch()));
    SEEN.with(|s| s.set(((0, 0), 0, 0)));
    root.on_round(round);
}

/// Forgets the family: its root is ending.
pub(super) fn uninstall() {
    LAYOUT.with(|l| l.set(None));
    KEYS.with(|k| k.borrow_mut().clear());
    SCROLLS.with(|s| s.borrow_mut().clear());
    MEASURES.with(|m| m.borrow_mut().clear());
    READS.with(|r| r.borrow_mut().take());
    CHAIN_KIDS.with(|k| k.borrow_mut().clear());
    SUBTREE_READERS.with(|n| n.set(0));
    GEOMETRY_READERS.with(|n| n.set(0));
}

fn layout() -> Layout { LAYOUT.with(|l| l.get()).expect("the root is running") }

/// Brings the layout up to date, if the tree changed since it last ran:
/// what a rule reading layout does first. Not while laying out, nor while
/// the element graph is busy (a read inside its borrow reads what is there).
pub(crate) fn ensure_layout() {
    if LAYING.with(|l| l.get()) || WAITING.with(|w| w.get()) { return; }
    // The layout's stratum: it owns the tree, and reads it.
    super::context::layout_stratum(|| {
        if graph::with(|g| g.needs_layout()) != Some(true) { return; }
        LAYING.with(|l| l.set(true));
        crate::pipeline::lay_out();
        LAYING.with(|l| l.set(false));
    });
}

/// The rounds of a flush in which the layout waits for what is pending to
/// deliver first (`round`).
const SETTLING_ROUNDS: u32 = 32;

/// `f`, mounting views: the round hook does not lay out meanwhile.
pub(super) fn mounting<R>(f: impl FnOnce() -> R) -> R {
    struct Done;
    impl Drop for Done { fn drop(&mut self) { MOUNTING.with(|m| m.set(m.get() - 1)); } }
    MOUNTING.with(|m| m.set(m.get() + 1));
    let _done = Done;
    f()
}

/// The root's round hook: before each round of a flush, the layout is
/// brought up to date and what reads it told what moved.
fn round(cx: &mut Ctx<'static>) {
    let Some(l) = LAYOUT.with(|l| l.get()) else { return };
    // Laid out for what reads it: with no reader, the frame's layout
    // phase lays out once, after the flush.
    let read = GEOMETRY_READERS.with(|n| n.get()) > 0 || MEASURES.with(|m| !m.borrow().is_empty()) || SCROLLS.with(|s| !s.borrow().is_empty());
    // Not while elements just made wait for their first styles or words:
    // laid out without them, what they size would lay out twice in the
    // flush, moving its neighbours away and back. They deliver this
    // round; the next round's hook lays out with them, and what read the
    // layout meanwhile reads it again. A rule pulling the layout this
    // round waits as well. (Those families are fenced: `bind::install`,
    // `template`.)
    //
    // And not while anything else waits to deliver this round: what it
    // writes may change the tree again, so the layout waits for the flush
    // to have nothing left but it (once per flush instead of once per
    // round; a rule reading layout meanwhile reads it as last laid out and
    // is told when it moves, as above). Past `SETTLING_ROUNDS` the flush is
    // feeding back through the layout (a container query resizing its
    // container): each round lays out, a turn of the loop a round, so one
    // that never settles stops at the round limit where it did the frame
    // before.
    // Nor while views are being mounted: each binding a mount makes
    // delivers in a flush of its own, and the tree grows after it. The
    // flush around the mount, or the frame's layout phase, lays out once
    // when it is built.
    WAITING.with(|w| w.set(cx.fresh_fenced() || (cx.round_pending() && cx.round_number() < SETTLING_ROUNDS) || MOUNTING.with(|m| m.get()) > 0));
    if read && !WAITING.with(|w| w.get()) { crate::stages::count("layout.rounds", 1); ensure_layout(); }
    let mut moved = false;
    // The local conditions of the elements whose state changed.
    match graph::with(|g| g.take_state_changes()) {
        Some(Some(els)) => if !els.is_empty() {
            cx.touch(l.states, els.iter().map(|el| el.slot_index() as u32));
            moved = true;
        },
        Some(None) => { cx[l.all_states] += 1; moved = true; }
        None => {}
    }
    // Scroll offsets the layout clamped or input moved, to their cells.
    let scrolls: Vec<(crate::rx::HandlerId<(f32, f32)>, (f32, f32))> = SCROLLS.with(|s| s.borrow_mut().iter_mut().filter_map(|(el, id, last)| {
        let now = graph::with(|g| g.data(*el).and_then(|d| d.scroll()).map(|s| s.offset)).flatten().unwrap_or_default();
        (*last != Some(now)).then(|| { *last = Some(now); (*id, now) })
    }).collect());
    for (id, at) in &scrolls { cx.call(*id, at); }
    // Windowed lists' rows, measured.
    let heights = measured();
    for (id, rows) in &heights { cx.call(*id, rows); }
    // Anything laid out moved: what reads bounds, ranges and layout facts
    // runs again.
    // (Other elements' states and preferences too: what a condition that
    // is not local reads.)
    let now = graph::with(|g| (g.condition_epoch(), g.scroll_epoch ^ g.passes << 32, crate::condition::pref_epoch())).unwrap_or_default();
    if SEEN.with(|s| s.replace(now)) != now { moved = true; }
    let prefs = crate::condition::pref_epoch();
    if PREFS_SEEN.with(|p| p.replace(prefs)) != prefs { cx[l.prefs] += 1; }
    // What the stages changed: the outputs that read those slots.
    if let Some((slots, shifted, kids, all)) = graph::with(|g| g.touched().take()) {
        if all { cx[l.all_geometry] += 1; moved = true; }
        else if !slots.is_empty() || !shifted.is_empty() {
            touch_geometry(cx, &l, slots, shifted);
            moved = true;
        }
        if !all && !kids.is_empty() { cx.touch(l.kids, kids); }
    }
    if moved | !scrolls.is_empty() | !heights.is_empty() { MOVED.with(|m| m.set(true)); }
}

/// Wakes the outputs that read `slots` (or a child of a parent in
/// `shifted`), and those reading the subtree of any ancestor of them.
fn touch_geometry(cx: &mut Ctx<'static>, l: &Layout, mut slots: Vec<u32>, shifted: Vec<u32>) {
    if !shifted.is_empty() {
        CHAIN_KIDS.with(|k| {
            let k = k.borrow();
            for p in &shifted { if let Some(kids) = k.get(p) { slots.extend(kids.iter().copied()); } }
        });
    }
    let up: Vec<u32> = if SUBTREE_READERS.with(|n| n.get()) > 0 {
        let mut up = alloc::collections::BTreeSet::new();
        graph::with(|g| for &s in slots.iter().chain(&shifted) {
            let mut at = g.el_at(s);
            while let Some(el) = at { if !up.insert(el.slot_index() as u32) { break; } at = g.parent(el); }
        });
        up.into_iter().collect()
    } else { Vec::new() };
    cx.touch(l.slots, slots);
    if !up.is_empty() { cx.touch(l.subtree, up); }
}

/// Reads the members `el`'s window geometry depends on: its own slot and
/// its ancestors' (their rectangles, scroll offsets and transforms place
/// it), each child and parent pair kept for a run's shift.
fn read_chain<M: craft_planes::Mode, B: craft_planes::Brand>(cx: &craft_planes::Cx<M, B>, l: &Layout, el: El) where Brand<'static>: craft_planes::Under<B> {
    let _ = cx[l.all_geometry];
    let chain: Vec<u32> = super::context::layout_stratum(|| graph::with(|g| core::iter::successors(Some(el), |&e| g.parent(e)).map(|e| e.slot_index() as u32).collect()).unwrap_or_default());
    for &s in &chain { let _ = cx.get(l.slots, &s); }
    CHAIN_KIDS.with(|k| {
        let mut k = k.borrow_mut();
        for pair in chain.windows(2) { k.entry(pair[1]).or_default().insert(pair[0]); }
    });
}

/// Notes that the measure being recorded read `read` (`recording`).
pub(crate) fn note(read: Read) {
    READS.with(|r| if let Some(reads) = r.borrow_mut().as_mut() { reads.push(read) });
}

/// `f`'s result, and what it read (`note`).
fn recording<R>(f: impl FnOnce() -> R) -> (R, Vec<Read>) {
    struct Outer(Option<Vec<Read>>);
    impl Drop for Outer {
        fn drop(&mut self) { READS.with(|r| *r.borrow_mut() = self.0.take()); }
    }
    let _outer = Outer(READS.with(|r| r.replace(Some(Vec::new()))));
    let out = f();
    (out, READS.with(|r| r.take()).unwrap_or_default())
}

/// Reads the members of what a measure read.
fn read_all<M: craft_planes::Mode, B: craft_planes::Brand>(cx: &craft_planes::Cx<M, B>, l: &Layout, mut reads: Vec<Read>) where Brand<'static>: craft_planes::Under<B> {
    reads.sort_unstable();
    reads.dedup();
    for read in reads {
        match read {
            Read::State(s) => { let _ = cx.get(l.states, &s); let _ = cx[l.all_states]; }
            Read::Chain(s) => if let Some(el) = super::context::layout_stratum(|| graph::with(|g| g.el_at(s)).flatten()) { read_chain(cx, l, el) },
            Read::Subtree(s) => { let _ = cx.get(l.subtree, &s); let _ = cx[l.all_geometry]; }
            Read::Peers(s) => {
                let _ = cx[l.all_geometry];
                let parents: Vec<u32> = super::context::layout_stratum(|| graph::with(|g| {
                    let el = g.el_at(s)?;
                    Some(core::iter::successors(g.parent(el), |&p| g.parent(p)).map(|p| p.slot_index() as u32).collect())
                }).flatten().unwrap_or_default());
                for p in parents { let _ = cx.get(l.kids, &p); }
            }
            Read::Prefs => { let _ = cx[l.prefs]; }
        }
    }
}

/// What the layout says for one output.
fn measure(el: El, track: &Track) -> Out {
    match track {
        Track::Bounds(in_content) => Out::Bounds(graph::with(|g| {
            let mut b = g.bounds(el)?;
            if *in_content {
                // The nearest scroll container: its bounds and offset as
                // laid out, read with the element's.
                let mut at = g.parent(el);
                while let Some(p) = at {
                    if let Some(scroll) = g.data(p).and_then(|d| d.scroll()) {
                        let pb = g.bounds(p)?;
                        b.x = b.x - pb.x + scroll.offset.0;
                        b.y = b.y - pb.y + scroll.offset.1;
                        break;
                    }
                    at = g.parent(p);
                }
            }
            Some(b)
        }).flatten().unwrap_or_default()),
        Track::Range => Out::Range(graph::with(|g| g.scroll_max(el)).unwrap_or_default()),
        Track::Conditions(tests, reads) => {
            let own = if reads.state { graph::with(|g| g.state_word(el)).unwrap_or(0) } else { 0 };
            Out::Conditions(tests.iter().enumerate().fold(0u64, |bits, (i, c)| if c.holds(el, own) { bits | 1 << i } else { bits }))
        }
    }
}

/// The places of `bytes` of `el`'s text, relative to `el`.
fn caret_places(g: &crate::graph::Graph, el: El, bytes: &[usize]) -> CaretPlaces {
    let mut at = Vec::new();
    if let (Some(text), Some(own)) = (g.first_text_child(el), g.bounds(el)) {
        for &byte in bytes {
            if let Some(rect) = g.text_caret(text, byte) { at.push((byte, (rect.x - own.x, rect.y - own.y, rect.height))); }
        }
    }
    CaretPlaces { at }
}

/// A key for an output.
fn new_key() -> u32 { NEXT.with(|n| { let k = n.get(); n.set(k + 1); k }) }

/// A rule of output `key`, through `pick`, `fallback` while no element is
/// tracked under it: the layout as it is when read. A local condition
/// reads the element state or window. Other outputs bring the layout
/// up to date and reads the members of what it measures (its chain, its
/// subtree, what its condition's terms noted), touched by `round` from
/// what the store listed.
fn output_cell<'b, T: PartialEq + 'b>(cx: &mut Ui<'b>, key: u32, pick: fn(&Out) -> Option<T>, fallback: T) -> Derived<'b, T> where T: Clone {
    let l = layout();
    let Layout { states, all_states, tracked, .. } = l;
    cx.derive(move |cx| {
        let Some((el, track)) = cx.get(tracked, &key).cloned() else { return fallback.clone() };
        let slot = el.slot_index() as u32;
        if let Track::Conditions(_, reads) = &track {
            if reads.state {
                let _ = cx.get(states, &slot);
                let _ = cx[all_states];
            }
            if reads.window { super::env::track(cx, super::env::Env::Window); }
        }
        let out = if track.local() {
            super::context::layout_stratum(|| measure(el, &track))
        } else {
            ensure_layout();
            match track {
                Track::Bounds(_) => read_chain(cx, &l, el),
                Track::Range => { read_chain(cx, &l, el); let _ = cx.get(l.subtree, &slot); }
                Track::Conditions(..) => {}
            }
            let (out, reads) = recording(|| super::context::layout_stratum(|| measure(el, &track)));
            read_all(cx, &l, reads);
            out
        };
        pick(&out).unwrap_or_else(|| fallback.clone())
    })
}

impl<'b> Ui<'b> {
    /// Whether the window is narrower than `width` in logical pixels.
    /// Receives the initial width immediately. Only crossing the breakpoint
    /// wakes observers, and measuring a child is unnecessary.
    pub fn window_below(&mut self, width: impl Into<f64>) -> Derived<'b, bool> {
        let width = width.into() as f32;
        self.derive(move |cx| {
            super::env::track(cx, super::env::Env::Window);
            graph::window_size().x < width
        })
    }
}

/// A bounds cell, its element given when it is mounted (`Element::bounds`).
pub(super) fn bounds_cell<'b>(cx: &mut Ui<'b>) -> Derived<'b, Bounds> {
    let key = new_key();
    let cell = output_cell(cx, key, |out| match out { Out::Bounds(b) => Some(*b), _ => None }, Bounds::default());
    remember(cx, id_of(cell), key);
    cell
}

/// A scroll range cell, its element given when it is mounted
/// (`Element::scroll_range`).
pub(super) fn range_cell<'b>(cx: &mut Ui<'b>) -> Derived<'b, (f32, f32)> {
    let key = new_key();
    let cell = output_cell(cx, key, |out| match out { Out::Range(r) => Some(*r), _ => None }, (0.0, 0.0));
    remember(cx, id_of(cell), key);
    cell
}

/// A caret places cell: where `bytes` are in the text of the element in
/// `node`, as the layout puts them now. A rule of the caller's scope: the
/// bytes are a cell of that scope, so a scope that is ending takes its
/// cell with it (the record its bytes follow may be gone).
pub(super) fn places_cell<'b>(cx: &mut Ui<'b>, node: Input<'b, Option<crate::view::ElementRef>>, bytes: Derived<'b, Vec<usize>>) -> Derived<'b, Option<Rc<CaretPlaces>>> {
    let l = layout();
    // A geometry reader while its scope lasts: the store lists what moves.
    watch(cx, true);
    cx.derive(move |cx| {
        let el = cx[node]?.0;
        let bytes = cx[bytes].clone();
        ensure_layout();
        // Where its text is (its own window geometry) and how it is laid
        // out (its subtree: the text child, its words).
        read_chain(cx, &l, el);
        let _ = cx.get(l.subtree, &(el.slot_index() as u32));
        Some(Rc::new(super::context::layout_stratum(|| graph::with(|g| caret_places(g, el, &bytes)).unwrap_or_default())))
    })
}

/// Reactive window caret geometry for a document with several text runs.
pub(crate) fn document_caret<'b>(cx: &mut Ui<'b>) -> impl Fn(&Ctx<'b>, crate::view::ElementRef, usize) -> Option<(f32, f32, f32)> + use<'b> {
    let l = layout();
    watch(cx, true);
    move |cx, el, byte| {
        ensure_layout();
        read_chain(cx, &l, el.0);
        let _ = cx.get(l.subtree, &(el.0.slot_index() as u32));
        super::context::layout_stratum(|| graph::with(|g| {
            let text = g.first_text_child(el.0)?;
            let caret = g.text_caret(text, byte)?;
            Some((caret.x, caret.y, caret.height))
        }).flatten())
    }
}

/// A composition marks cell: for each of `marks` (bytes `from..to` of the
/// text of the element in `node`, a style, thick or not), the boxes its
/// range covers, `(x, y, width, height)` relative to that element, with
/// its style. A rule of the caller's scope, as [`places_cell`] is.
#[allow(clippy::type_complexity)]
pub(super) fn marks_cell<'b>(cx: &mut Ui<'b>, node: Input<'b, Option<crate::view::ElementRef>>, marks: Derived<'b, Vec<(usize, usize, crate::editing::UnderlineStyle, bool)>>) -> Derived<'b, Rc<[((f32, f32, f32, f32), crate::editing::UnderlineStyle, bool)]>> {
    let l = layout();
    watch(cx, true);
    cx.derive(move |cx| {
        let none: Rc<[((f32, f32, f32, f32), crate::editing::UnderlineStyle, bool)]> = Rc::from([]);
        let Some(el) = cx[node].map(|n| n.0) else { return none };
        let marks = cx[marks].clone();
        if marks.is_empty() { return none; }
        ensure_layout();
        read_chain(cx, &l, el);
        let _ = cx.get(l.subtree, &(el.slot_index() as u32));
        super::context::layout_stratum(|| graph::with(|g| {
            let (Some(text), Some(own)) = (g.first_text_child(el), g.bounds(el)) else { return none.clone() };
            marks.iter().flat_map(|&(from, to, style, thick)| g.text_selection(text, from, to).into_iter().map(move |b| ((b.x - own.x, b.y - own.y, b.width, b.height), style, thick))).collect()
        }).unwrap_or(none.clone()))
    })
}

/// A selection boxes cell: the boxes that the selection of bytes `range`
/// covers in the text of the element in `node`, `(x, y, width, height)`
/// relative to that element, as the layout puts them now (none for no
/// range). A rule of the caller's scope, as [`places_cell`] is.
pub(super) fn selection_cell<'b>(cx: &mut Ui<'b>, node: Input<'b, Option<crate::view::ElementRef>>, range: Derived<'b, Option<(usize, usize)>>) -> Derived<'b, Rc<[(f32, f32, f32, f32)]>> {
    let l = layout();
    watch(cx, true);
    cx.derive(move |cx| {
        let none: Rc<[(f32, f32, f32, f32)]> = Rc::from([]);
        let (Some(el), Some((from, to))) = (cx[node].map(|n| n.0), cx[range]) else { return none };
        ensure_layout();
        read_chain(cx, &l, el);
        let _ = cx.get(l.subtree, &(el.slot_index() as u32));
        super::context::layout_stratum(|| graph::with(|g| {
            let (Some(text), Some(own)) = (g.first_text_child(el), g.bounds(el)) else { return none.clone() };
            g.text_selection(text, from, to).into_iter().map(|b| (b.x - own.x, b.y - own.y, b.width, b.height)).collect()
        }).unwrap_or(none.clone()))
    })
}

/// An output cell's identity (its slot), as `KEYS` knows it.
fn id_of<'b, T>(cell: Derived<'b, T>) -> u64 { <Derived<'b, T> as Handle<Brand<'b>>>::raw(cell) }

fn remember(cx: &mut Ui<'_>, at: u64, key: u32) {
    KEYS.with(|k| k.borrow_mut().insert(at, key));
    cx.on_cleanup(move |_| KEYS.with(|k| { k.borrow_mut().remove(&at); }));
}

/// The key of output cell `cell` (made by one of the `_cell` functions).
pub(super) fn key_of<T>(cell: Derived<'_, T>) -> u32 {
    KEYS.with(|k| k.borrow().get(&id_of(cell)).copied()).expect("an output cell made by `Ui::bounds_cell` or its kin")
}

/// Asks the layout for `track` of `el` as output `key`, until `cx`'s scope
/// ends.
pub(super) fn track(cx: &mut Ui<'_>, key: u32, el: El, track: Track) {
    let Layout { tracked, .. } = layout();
    if let Track::Conditions(_, reads) = &track && reads.has {
        graph::with(|graph| graph.watch_has(el));
    }
    // Only readers of the tree need the layout hook and the store's
    // list of movements. Ranges and layout-based conditions read subtrees.
    if !track.local() { watch(cx, !matches!(track, Track::Bounds(_))); }
    cx.insert(tracked, key, (el, track));
    cx.on_cleanup(move |cx| { cx.remove(tracked, &key); });
}

/// Counts a geometry reader (one that reads subtrees, if `subtree`) until
/// `cx`'s scope ends.
fn watch(cx: &mut Ui<'_>, subtree: bool) {
    GEOMETRY_READERS.with(|n| n.set(n.get() + 1));
    graph::with(|g| g.touched().watched = true);
    if subtree { SUBTREE_READERS.with(|n| n.set(n.get() + 1)); }
    cx.on_cleanup(move |_| {
        // Saturating: a root that ends after the window's family was
        // uninstalled counts down from zero.
        let left = GEOMETRY_READERS.with(|n| { n.set(n.get().saturating_sub(1)); n.get() });
        if left == 0 { graph::with(|g| { g.touched().watched = false; g.touched().take(); }); }
        if subtree { SUBTREE_READERS.with(|n| n.set(n.get().saturating_sub(1))); }
    });
}

/// A new output of `el` read through a cell made now (one no app code
/// holds before the mount: a canvas's size, style conditions).
pub(super) fn track_new<'b, T: PartialEq + Clone + 'b>(cx: &mut Ui<'b>, el: El, kind: Track, pick: fn(&Out) -> Option<T>, fallback: T) -> Derived<'b, T> {
    let key = new_key();
    track(cx, key, el, kind);
    output_cell(cx, key, pick, fallback)
}

/// Picks a bounds output.
pub(super) fn pick_bounds(out: &Out) -> Option<Bounds> { match out { Out::Bounds(b) => Some(*b), _ => None } }
/// Picks a conditions output.
pub(super) fn pick_conditions(out: &Out) -> Option<u64> { match out { Out::Conditions(c) => Some(*c), _ => None } }

/// Writes `el`'s scroll offset back to its cell after the layout clamps it
/// or input moves it, until `cx`'s scope ends.
pub(super) fn track_scroll(cx: &mut Ui<'_>, el: El, id: crate::rx::HandlerId<(f32, f32)>) {
    SCROLLS.with(|s| s.borrow_mut().push((el, id, None)));
    cx.on_cleanup(move |_| SCROLLS.with(|s| s.borrow_mut().retain(|(e, ..)| *e != el)));
}

/// A new frame (`app::settle`).
pub(crate) fn new_frame() {}

/// The pipeline's outputs phase, after its layout: a flush, whose round
/// hook tells the readers what that layout moved. Whether it did anything.
pub(crate) fn sync_layout() -> bool {
    MOVED.with(|m| m.set(false));
    if LAYOUT.with(|l| l.get()).is_none() { return false; }
    with_root(|cx| cx.flush());
    MOVED.with(|m| m.replace(false))
}
