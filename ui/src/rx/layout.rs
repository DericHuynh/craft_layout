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
    Conditions(Rc<[crate::condition::Condition]>),
}

/// An output's value.
#[derive(Clone, PartialEq, Debug)]
pub(super) enum Out {
    Bounds(Bounds),
    Range((f32, f32)),
    Conditions(u64),
}

/// Where bytes of a text are, relative to the element holding it
/// ([`Element::caret_places`]): per byte asked about, the caret's place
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
    /// Moves on when anything laid out moved (bounds, offsets, structure):
    /// what caret places read (`places_cell`).
    tree: Input<'static, u64>,
    /// Per geometry output, by key, moves on when what it measures changed
    /// (`round` measures them when the layout moved): an output reads its
    /// own member, not the whole layout.
    geom: Keyed<'static, u32, u64>,
    /// Per element, moves on when its state word changed: what its local
    /// conditions read.
    states: Keyed<'static, El, u64>,
    /// Moves on when more states changed than the graph lists.
    all_states: Input<'static, u64>,
    /// The outputs asked for, by key: the element and what it asks.
    tracked: Keyed<'static, u32, (El, Track)>,
    /// By slot, a member per element some output's geometry depends on
    /// (its own, its ancestors'): no values, the store's columns hold
    /// them; the round hook touches the slots the stages changed
    /// (`Touched`), so an output runs again when what it read moved
    /// (`ui/OWNERSHIP.md` §4, the split).
    slots: Keyed<'static, u32, ()>,
    /// By slot, a member per element whose subtree's geometry an output
    /// depends on (a scroll range reads its content's reach).
    subtree: Keyed<'static, u32, ()>,
    /// Moves on when more changed than the store listed.
    all_geometry: Input<'static, u64>,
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
    /// Something the hook did since `sync_layout` last asked.
    static MOVED: core::cell::Cell<bool> = core::cell::Cell::new(false);
    /// How many local outputs read each element's state stamp.
    static STATE_READERS: RefCell<alloc::collections::BTreeMap<El, u32>> = RefCell::new(alloc::collections::BTreeMap::new());
    /// The geometry outputs, by key: the element, what it asks, and what
    /// it measured last (by its rule or by `round`).
    static READERS: RefCell<alloc::collections::BTreeMap<u32, (El, Track, Option<Out>)>> = RefCell::new(alloc::collections::BTreeMap::new());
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
    rows: alloc::collections::BTreeMap<u64, (El, Option<f32>)>,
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
    MEASURES.with(|m| if let Some(m) = m.borrow_mut().get_mut(&key) { m.rows.insert(row, (el, None)); });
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
            let changed: Vec<(u64, f32)> = region.rows.iter_mut().filter_map(|(&row, (el, last))| {
                let h = g.bounds(*el)?.height;
                (*last != Some(h)).then(|| { *last = Some(h); (row, h) })
            }).collect();
            (!changed.is_empty()).then_some((region.handler, changed))
        }).collect()).unwrap_or_default()
    })
}

/// Makes the layout family with the root.
pub(super) fn install(root: &mut Ctx<'static>) {
    let tree: Input<'static, u64> = root.input(0);
    let states: Keyed<'static, El, u64> = root.keyed();
    let all_states: Input<'static, u64> = root.input(0);
    let tracked: Keyed<'static, u32, (El, Track)> = root.keyed();
    let geom: Keyed<'static, u32, u64> = root.keyed();
    let slots: Keyed<'static, u32, ()> = root.keyed_dense(|&s| s);
    let subtree: Keyed<'static, u32, ()> = root.keyed_dense(|&s| s);
    let all_geometry: Input<'static, u64> = root.input(0);
    LAYOUT.with(|l| l.set(Some(Layout { tree, geom, states, all_states, tracked, slots, subtree, all_geometry })));
    SEEN.with(|s| s.set(((0, 0), 0, 0)));
    root.on_round(round);
}

/// Forgets the family: its root is ending.
pub(super) fn uninstall() {
    LAYOUT.with(|l| l.set(None));
    KEYS.with(|k| k.borrow_mut().clear());
    SCROLLS.with(|s| s.borrow_mut().clear());
    MEASURES.with(|m| m.borrow_mut().clear());
    STATE_READERS.with(|r| r.borrow_mut().clear());
    READERS.with(|r| r.borrow_mut().clear());
    CHAIN_KIDS.with(|k| k.borrow_mut().clear());
    SUBTREE_READERS.with(|n| n.set(0));
}

fn layout() -> Layout { LAYOUT.with(|l| l.get()).expect("the root is running") }

/// Brings the layout up to date, if the tree changed since it last ran:
/// what a rule reading layout does first. Not while laying out, nor while
/// the element graph is busy (a read inside its borrow reads what is there).
pub(crate) fn ensure_layout() {
    if LAYING.with(|l| l.get()) { return; }
    // The layout's stratum: it owns the tree, and reads it.
    super::context::layout_stratum(|| {
        if graph::with(|g| g.needs_layout()) != Some(true) { return; }
        LAYING.with(|l| l.set(true));
        crate::pipeline::lay_out();
        LAYING.with(|l| l.set(false));
    });
}

/// The root's round hook: before each round of a flush, the layout is
/// brought up to date and what reads it told what moved.
fn round(cx: &mut Ctx<'static>) {
    let Some(l) = LAYOUT.with(|l| l.get()) else { return };
    // Laid out for what reads it: with no reader, the frame's layout
    // phase lays out once, after the flush.
    let read = GEOMETRY_READERS.with(|n| n.get()) > 0 || MEASURES.with(|m| !m.borrow().is_empty()) || SCROLLS.with(|s| !s.borrow().is_empty());
    if read { ensure_layout(); }
    let mut moved = false;
    // The local conditions of the elements whose state changed.
    match graph::with(|g| g.take_state_changes()) {
        Some(Some(els)) => for el in els {
            if let Some(n) = cx.get_mut(l.states, &el) { *n += 1; moved = true; }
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
    if SEEN.with(|s| s.replace(now)) != now {
        cx[l.tree] += 1;
        moved = true;
        // Each geometry output whose measure changed: its member moves on.
        let changed: Vec<u32> = READERS.with(|r| super::context::layout_stratum(|| r.borrow_mut().iter_mut().filter_map(|(&key, (el, track, last))| {
            let now = measure(*el, track);
            (last.as_ref() != Some(&now)).then(|| { *last = Some(now); key })
        }).collect()));
        for key in changed { if let Some(n) = cx.get_mut(l.geom, &key) { *n += 1; } }
    }
    // What the stages changed: the outputs that read those slots.
    if let Some((slots, shifted, all)) = graph::with(|g| g.touched().take()) {
        if all { cx[l.all_geometry] += 1; moved = true; }
        else if !slots.is_empty() || !shifted.is_empty() {
            touch_geometry(cx, &l, slots, shifted);
            moved = true;
        }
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
        Track::Conditions(tests) => {
            let own = graph::with(|g| g.state_word(el)).unwrap_or(0);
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
/// reads its element's state stamp; any other output reads its own
/// geometry member (moved by `round` when its measure changed) and brings
/// the layout up to date before it measures.
fn output_cell<'b, T: PartialEq + 'b>(cx: &mut Ui<'b>, key: u32, pick: fn(&Out) -> Option<T>, fallback: T) -> Derived<'b, T> where T: Clone {
    let l = layout();
    let Layout { geom, states, all_states, tracked, .. } = l;
    cx.derive(move |cx| {
        let Some((el, track)) = cx.get(tracked, &key).cloned() else { return fallback.clone() };
        let is_local = local(&track);
        if is_local {
            let _ = cx.get(states, &el);
            let _ = cx[all_states];
        } else if by_slots(&track) {
            ensure_layout();
            read_chain(cx, &l, el);
            if matches!(track, Track::Range) { let _ = cx.get(l.subtree, &(el.slot_index() as u32)); }
        } else {
            let _ = cx.get(geom, &key);
            ensure_layout();
        }
        let out = super::context::layout_stratum(|| measure(el, &track));
        if !is_local { READERS.with(|r| if let Some(r) = r.borrow_mut().get_mut(&key) { r.2 = Some(out.clone()); }); }
        pick(&out).unwrap_or_else(|| fallback.clone())
    })
}

/// Whether `track`'s output reads members of the slots it depends on
/// (bounds and ranges), not the layout's whole measure (conditions that
/// are not local: they read other elements, any of them).
fn by_slots(track: &Track) -> bool { matches!(track, Track::Bounds(_) | Track::Range) }

/// Whether `track` follows its element's state word alone.
fn local(track: &Track) -> bool { matches!(track, Track::Conditions(tests) if tests.iter().all(|c| c.local())) }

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
    let Layout { tree, .. } = layout();
    cx.derive(move |cx| {
        let _ = cx[tree];
        let el = cx[node]?.0;
        let bytes = cx[bytes].clone();
        ensure_layout();
        Some(Rc::new(super::context::layout_stratum(|| graph::with(|g| caret_places(g, el, &bytes)).unwrap_or_default())))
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
pub(super) fn track<'b>(cx: &mut Ui<'b>, key: u32, el: El, track: Track) {
    let Layout { tracked, states, geom, .. } = layout();
    if local(&track) {
        // The element's state stamp, while a local output reads it.
        let first = STATE_READERS.with(|r| { let mut r = r.borrow_mut(); let n = r.entry(el).or_insert(0); *n += 1; *n == 1 });
        if first { cx.insert(states, el, 0); }
        cx.on_cleanup(move |cx| {
            let last = STATE_READERS.with(|r| { let mut r = r.borrow_mut(); let n = r.get_mut(&el).map(|n| { *n -= 1; *n }); if n == Some(0) { r.remove(&el); } n == Some(0) });
            if last { cx.remove(states, &el); }
        });
    }
    if !local(&track) {
        // A geometry reader: the round hook lays out for it, and the store
        // lists what moves (`Touched`).
        GEOMETRY_READERS.with(|n| n.set(n.get() + 1));
        graph::with(|g| g.touched().watched = true);
        let subtree = matches!(track, Track::Range);
        if subtree { SUBTREE_READERS.with(|n| n.set(n.get() + 1)); }
        if !by_slots(&track) {
            READERS.with(|r| r.borrow_mut().insert(key, (el, track.clone(), None)));
            cx.insert(geom, key, 0);
        }
        let slotted = by_slots(&track);
        cx.on_cleanup(move |cx| {
            let left = GEOMETRY_READERS.with(|n| { n.set(n.get() - 1); n.get() });
            if left == 0 { graph::with(|g| { g.touched().watched = false; g.touched().take(); }); }
            if subtree { SUBTREE_READERS.with(|n| n.set(n.get() - 1)); }
            if !slotted {
                READERS.with(|r| { r.borrow_mut().remove(&key); });
                cx.remove(geom, &key);
            }
        });
    }
    cx.insert(tracked, key, (el, track));
    cx.on_cleanup(move |cx| { cx.remove(tracked, &key); });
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
pub(super) fn track_scroll<'b>(cx: &mut Ui<'b>, el: El, id: crate::rx::HandlerId<(f32, f32)>) {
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
