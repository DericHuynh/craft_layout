//! Layout as a family of the graph (`reactive/FAMILIES.md` §3.10, U2–U3).
//!
//! What the layout says about an element (its bounds, how far it scrolls,
//! which of its style conditions hold, where bytes of its text are) is a
//! key of one projection, `outputs`, keyed by output: its rule reads the
//! outputs asked for (a collection the elements' mounts write and their
//! cleanups remove), the bytes a text field asks about, and the tree's
//! revision, brings the layout up to date if it is not, and writes what
//! each output is now. A cell reading an output reads its key: it runs
//! again when that output changes, not when another does. No phase copies
//! layout results into cells any more; a rule reading an output pulls the
//! layout.
//!
//! Feedback through layout is a delayed read (U3): the tree's revision is
//! written once a pass (`sync_layout`), so an output read in a pass is the
//! layout as of the last one, and each output changes at most once a
//! frame (a size that follows its own bounds grows a frame at a time
//! instead of looping in one), the frame being an input the rule reads.
//!
//! The rule reads the window: it is the layout's own rule, the stratum
//! that owns the tree (`context::layout_stratum`), and what it reads is
//! keyed by the tree's revision. Every other rule reads layout through it.
//!
//! A scroll offset is not here: the app writes it, so it is an input the
//! frame writes back when the layout clamps or a wheel moves it
//! (`sync_scroll`).

#[allow(unused_imports)]
use super::*;
use crate::paint::Bounds;
use craft_planes::{Draft, Handle};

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
    /// The tree's revision: written once a pass.
    tree: Input<'static, u64>,
    /// The frame (`app::settle` call).
    frame: Input<'static, u64>,
    /// The outputs asked for, by key: the element and what it asks.
    tracked: Keyed<'static, u32, (El, Track)>,
    /// Each output's value, and the frame it last changed in.
    outputs: Projection<'static, u32, (Out, u64)>,
}

crate::local::window_local! {
    static LAYOUT: core::cell::Cell<Option<Layout>> = core::cell::Cell::new(None);
    /// The next output's key.
    static NEXT: core::cell::Cell<u32> = core::cell::Cell::new(1);
    /// The keys of output cells made before their element (`Ui::bounds_cell`),
    /// by the cell's address, until it is mounted.
    static KEYS: RefCell<alloc::collections::BTreeMap<u64, u32>> = RefCell::new(alloc::collections::BTreeMap::new());
    /// Each output cell's writer, by key: `sync_layout` calls those whose
    /// output changed (a pushed change, not every cell checked a pass).
    static WRITERS: RefCell<alloc::collections::BTreeMap<u32, crate::rx::HandlerId<Out>>> = RefCell::new(alloc::collections::BTreeMap::new());
    /// `outputs`' change count `sync_layout` last saw.
    static SINCE: core::cell::Cell<u64> = core::cell::Cell::new(0);
    /// Scroll offsets the frame writes back: the element, the cell's
    /// handler, the offset last written and the frame it was.
    static SCROLLS: RefCell<Vec<(El, crate::rx::HandlerId<(f32, f32)>, Option<(f32, f32)>, u64)>> = RefCell::new(Vec::new());
    static FRAME: core::cell::Cell<u64> = core::cell::Cell::new(1);
    /// Which outputs the rule measures again, and when (`Pending`).
    static PENDING: RefCell<Pending> = RefCell::new(Pending::new());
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

/// What the layout rule measures again when it runs. An output whose value
/// follows its element's state word alone (`Condition::local`) is measured
/// when that word changed; the others (bounds, ranges, conditions reading
/// other elements, layout facts, containers or preferences) every time.
struct Pending {
    /// Every output: the first run, or more state changes than listed.
    all: bool,
    /// The local outputs by element.
    local: alloc::collections::BTreeMap<El, Vec<u32>>,
    /// The outputs measured each run.
    always: alloc::collections::BTreeSet<u32>,
    /// Outputs asked for since the last run.
    fresh: Vec<u32>,
    /// Elements whose state word changed since the last run.
    changed: Vec<El>,
    /// Outputs whose change waits for the next frame.
    deferred: alloc::collections::BTreeSet<u32>,
    /// Outputs no longer asked for.
    gone: Vec<u32>,
}

impl Pending {
    const fn new() -> Self {
        Pending { all: true, local: alloc::collections::BTreeMap::new(), always: alloc::collections::BTreeSet::new(), fresh: Vec::new(), changed: Vec::new(), deferred: alloc::collections::BTreeSet::new(), gone: Vec::new() }
    }

    /// The state changes the graph listed since it was last asked: their
    /// elements, or every output where there were more than it lists.
    fn take_state_changes(&mut self) {
        match graph::with(|g| g.take_state_changes()) {
            Some(Some(els)) => self.changed.extend(els),
            Some(None) => self.all = true,
            None => {}
        }
    }
}

/// Makes the layout family with the root.
pub(super) fn install(root: &mut Ctx<'static>) {
    let tree: Input<'static, u64> = root.input(0);
    let frame: Input<'static, u64> = root.input(1);
    let tracked: Keyed<'static, u32, (El, Track)> = root.keyed();
    let outputs = root.project(move |cx, out| lay_out(cx, out, tree, frame, tracked));
    LAYOUT.with(|l| l.set(Some(Layout { tree, frame, tracked, outputs })));
}

/// Forgets the family: its root is ending.
pub(super) fn uninstall() {
    LAYOUT.with(|l| l.set(None));
    PENDING.with(|p| *p.borrow_mut() = Pending::new());
    KEYS.with(|k| k.borrow_mut().clear());
    WRITERS.with(|w| w.borrow_mut().clear());
    SCROLLS.with(|s| s.borrow_mut().clear());
    MEASURES.with(|m| m.borrow_mut().clear());
}

fn layout() -> Layout { LAYOUT.with(|l| l.get()).expect("the root is running") }

/// The layout family's rule: every output asked for, as the layout says
/// now; an output that changed already this frame keeps its value until
/// the next.
fn lay_out(cx: &Ctx<'static>, out: &mut Draft<'_, u32, (Out, u64), Local, Brand<'static>>, tree: Input<'static, u64>, frame: Input<'static, u64>, tracked: Keyed<'static, u32, (El, Track)>) {
    let _ = cx[tree];
    let frame = cx[frame];
    // Outputs arriving or going run it again; what changes in the layout
    // and the states, the tree's revision says, and `PENDING` which.
    let _ = cx.len(tracked);
    // The state changes since the pass's end too (the layout's stratum
    // reads the window).
    super::context::layout_stratum(|| PENDING.with(|p| p.borrow_mut().take_state_changes()));
    let (keys, gone) = PENDING.with(|p| {
        let mut p = p.borrow_mut();
        let gone = core::mem::take(&mut p.gone);
        if core::mem::take(&mut p.all) {
            p.fresh.clear();
            p.changed.clear();
            p.deferred.clear();
            return (None, gone);
        }
        let mut keys: alloc::collections::BTreeSet<u32> = p.always.clone();
        keys.extend(p.fresh.drain(..));
        keys.extend(core::mem::take(&mut p.deferred));
        for el in core::mem::take(&mut p.changed) {
            if let Some(at) = p.local.get(&el) { keys.extend(at.iter().copied()); }
        }
        (Some(keys), gone)
    });
    // What is asked is the root's own: the elements' mounts write it. The
    // rule reads no cell of a narrower scope (one may be ending, its record
    // gone, before the effect ending it runs).
    let asked: Vec<(u32, El, Track)> = match &keys {
        None => cx.iter(tracked).map(|(&key, (el, track))| (key, *el, track.clone())).collect(),
        Some(keys) => keys.iter().filter_map(|key| cx.get(tracked, key).map(|(el, track)| (*key, *el, track.clone()))).collect(),
    };
    let now: Vec<(u32, Out)> = super::context::layout_stratum(|| {
        // What the last layout said: the frame's layout phase solves, and
        // the tree's revision (`sync_layout`) brings it in. Solving here,
        // inside a rule reading its own bounds, would lay out styles not
        // applied yet.
        asked.iter().map(|(key, el, track)| (*key, measure(*el, track))).collect()
    });
    let mut deferred = Vec::new();
    for (key, value) in now {
        match out.get(&key) {
            Some((old, _)) if *old == value => {}
            // Changed already this frame: the next one takes it.
            Some((_, at)) if *at == frame => deferred.push(key),
            Some(_) => out.insert(key, (value, frame)),
            // A first value is no change: the frame's one change is left.
            None => out.insert(key, (value, 0)),
        }
    }
    if !deferred.is_empty() { PENDING.with(|p| p.borrow_mut().deferred.extend(deferred)); }
    let gone: Vec<u32> = match keys {
        None => out.iter().map(|(&k, _)| k).filter(|k| cx.get(tracked, k).is_none()).collect(),
        Some(_) => gone.into_iter().filter(|k| out.get(k).is_some() && cx.get(tracked, k).is_none()).collect(),
    };
    for key in gone { out.remove(&key); }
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

/// A cell of output `key`, through `pick`, `fallback` before the layout
/// says. The output is pushed to it: `sync_layout` writes the cells of the
/// outputs that changed (a cell reading the family would be checked every
/// pass, each of them, for the few that changed).
fn output_cell<'b, T: PartialEq + 'b>(cx: &mut Ui<'b>, key: u32, pick: fn(&Out) -> Option<T>, fallback: T) -> Derived<'b, T> where T: Clone {
    // A key new now: the layout has said nothing of it yet.
    let cell = cx.input(fallback.clone());
    let id = cx.handler(move |cx, out: &Out| {
        let v = pick(out).unwrap_or_else(|| fallback.clone());
        if cx[cell] != v { cx[cell] = v }
    });
    // SAFETY: dropped in the scope's cleanup; a stale handler does nothing.
    let id: crate::rx::HandlerId<Out> = unsafe { crate::rx::erase(id) };
    WRITERS.with(|w| w.borrow_mut().insert(key, id));
    cx.on_cleanup(move |_| WRITERS.with(|w| { w.borrow_mut().remove(&key); }));
    cx.derive(move |cx| cx[cell].clone())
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
/// `node`, as of the last layout. A rule of the caller's scope, reading the
/// tree's revision and the frame as the family's rule does (and, as its
/// outputs, changing at most once a frame): the bytes are a cell of that
/// scope, so the root's rule never reads them, and a scope that is ending
/// takes its cell with it (the record its bytes follow may be gone).
pub(super) fn places_cell<'b>(cx: &mut Ui<'b>, node: Input<'b, Option<crate::view::ElementRef>>, bytes: Derived<'b, Vec<usize>>) -> Derived<'b, Option<Rc<CaretPlaces>>> {
    let Layout { tree, frame, .. } = layout();
    // What it last said, and the frame it changed in (0: its first value,
    // which is no change).
    let last: &'b core::cell::RefCell<Option<(Rc<CaretPlaces>, u64)>> = cx.alloc(core::cell::RefCell::new(None));
    cx.derive(move |cx| {
        let _ = cx[tree];
        let frame = cx[frame];
        let el = cx[node]?.0;
        let bytes = cx[bytes].clone();
        let now = super::context::layout_stratum(|| graph::with(|g| caret_places(g, el, &bytes)).unwrap_or_default());
        let mut last = last.borrow_mut();
        let at = match &*last {
            Some((old, _)) if **old == now => return Some(old.clone()),
            // Changed already this frame: the next one takes it.
            Some((old, at)) if *at == frame => return Some(old.clone()),
            Some(_) => frame,
            None => 0,
        };
        let now = Rc::new(now);
        *last = Some((now.clone(), at));
        Some(now)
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
    let tracked = layout().tracked;
    let local = matches!(&track, Track::Conditions(tests) if tests.iter().all(|c| c.local()));
    PENDING.with(|p| {
        let mut p = p.borrow_mut();
        if local { p.local.entry(el).or_default().push(key) } else { p.always.insert(key); }
        p.fresh.push(key);
    });
    cx.insert(tracked, key, (el, track));
    cx.on_cleanup(move |cx| {
        cx.remove(tracked, &key);
        PENDING.with(|p| {
            let mut p = p.borrow_mut();
            if local {
                if let Some(at) = p.local.get_mut(&el) { at.retain(|&k| k != key); if at.is_empty() { p.local.remove(&el); } }
            } else { p.always.remove(&key); }
            p.gone.push(key);
        });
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
pub(super) fn track_scroll<'b>(cx: &mut Ui<'b>, el: El, id: crate::rx::HandlerId<(f32, f32)>) {
    SCROLLS.with(|s| s.borrow_mut().push((el, id, None, 0)));
    cx.on_cleanup(move |_| SCROLLS.with(|s| s.borrow_mut().retain(|(e, ..)| *e != el)));
}

/// A new frame (`app::settle`).
pub(crate) fn new_frame() {
    let frame = FRAME.with(|f| { f.set(f.get() + 1); f.get() });
    if let Some(l) = LAYOUT.with(|l| l.get()) { with_root(|cx| cx[l.frame] = frame); }
}

/// The pass's end (`app::settle`): the tree's revision moves on, so the
/// layout family takes in what this pass changed, and scroll offsets come
/// back to their cells. Whether an output or an offset changed.
pub(crate) fn sync_layout() -> bool {
    // The state changes the graph kept for this pass: the outputs of their
    // elements are measured again with the tree's revision.
    PENDING.with(|p| p.borrow_mut().take_state_changes());
    let scrolled = sync_scroll();
    let Some(l) = LAYOUT.with(|l| l.get()) else { return scrolled };
    let heights = measured();
    if !heights.is_empty() { with_root(|cx| cx.transaction(|cx| for (id, rows) in &heights { cx.call(*id, rows); })); }
    let changed = !heights.is_empty() | with_root(|cx| {
        cx.transaction(|cx| cx[l.tree] += 1);
        let since = SINCE.with(|s| s.get());
        let (keys, now) = cx.changed_since(l.outputs, since);
        SINCE.with(|s| s.set(now));
        // The changed outputs to their cells (every cell's, when the
        // projection cannot say which).
        let calls: Vec<(crate::rx::HandlerId<Out>, Out)> = WRITERS.with(|w| {
            let w = w.borrow();
            match &keys {
                Some(keys) => keys.iter().filter_map(|k| Some((*w.get(k)?, cx.get(l.outputs, k)?.0.clone()))).collect(),
                None => w.iter().filter_map(|(k, id)| Some((*id, cx.get(l.outputs, k)?.0.clone()))).collect(),
            }
        });
        if !calls.is_empty() { cx.transaction(|cx| for (id, out) in &calls { cx.call(*id, out); }); }
        keys.map_or(cx.len(l.outputs) > 0, |keys| !keys.is_empty())
    }).unwrap_or(false);
    scrolled | changed
}

/// Scroll offsets the layout or input moved, written back once a frame.
fn sync_scroll() -> bool {
    let frame = FRAME.with(|f| f.get());
    let mut calls = Vec::new();
    SCROLLS.with(|s| for (el, id, last, written) in s.borrow_mut().iter_mut() {
        if *written == frame { continue; }
        let now = graph::with(|g| g.data(*el).and_then(|d| d.scroll()).map(|s| s.offset)).flatten().unwrap_or_default();
        if *last != Some(now) { *last = Some(now); *written = frame; calls.push((*id, now)); }
    });
    if calls.is_empty() { return false; }
    with_root(|cx| cx.transaction(|cx| for (id, at) in calls { cx.call(id, &at); }));
    true
}
