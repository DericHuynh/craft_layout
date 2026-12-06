//! The root of the view layer: the reactive root, its tasks and clock, the
//! host's versioned values (preferences, theme, region), layout outputs
//! written to cells, and mounting a window.

#[allow(unused_imports)]
use super::*;

// ---------------------------------------------------------------------------
// The root

crate::local::window_local! {
    pub(super) static ROOT: RefCell<Option<Box<Ctx>>> = RefCell::new(None);
}

// Whether the root is running, and the handler calls made meanwhile (a
// focus moved by a handler or an effect calls the focus handlers of the
// elements it leaves and enters): they run when it is done, in order.
crate::local::ui_local! {
    pub(super) static BUSY: core::cell::Cell<bool> = core::cell::Cell::new(false);
}

crate::local::window_local! {
    pub(super) static QUEUED: RefCell<Vec<Box<dyn FnOnce(&mut Ctx)>>> = RefCell::new(Vec::new());
}

/// Runs `f` with the root, if there is one and it is not already running;
/// then the handler calls queued while it ran.
pub(super) fn with_root<R>(f: impl FnOnce(&mut Ctx) -> R) -> Option<R> {
    let mut root = ROOT.with(|root| root.borrow_mut().take())?;
    BUSY.with(|b| b.set(true));
    let out = f(&mut root);
    loop {
        let jobs = QUEUED.with(|q| core::mem::take(&mut *q.borrow_mut()));
        if jobs.is_empty() { break; }
        for job in jobs { job(&mut root); }
    }
    BUSY.with(|b| b.set(false));
    ROOT.with(|slot| *slot.borrow_mut() = Some(root));
    Some(out)
}

// Handlers to call once, after the settle that mounted their component
// (`Ui::on_settled`), in the order asked.
crate::local::window_local! {
    pub(super) static SETTLED: RefCell<Vec<craft_reactive::HandlerId<()>>> = RefCell::new(Vec::new());
}

/// Calls the `on_settled` handlers queued so far, now that a settle has
/// nothing left to do. Whether any ran (they may have more work for it).
pub(crate) fn run_settled() -> bool {
    let due = SETTLED.with(|s| core::mem::take(&mut *s.borrow_mut()));
    if due.is_empty() { return false; }
    with_root(|cx| cx.transaction(|cx| for id in due { cx.call(id, &()); }));
    true
}

// A task was started or woken since the root's tasks were last polled.
crate::local::window_local! {
    pub(super) static DUE: core::cell::Cell<bool> = core::cell::Cell::new(false);
}

/// Wakes the root's tasks: marks them due for the next settle pass. The
/// flag is shared, not the UI thread's own: a future completed on another
/// thread (a worker's channel, a blocking service run elsewhere) wakes it
/// from there, and the UI sees it on its next pass. That is the way back
/// to the UI thread: the result lands in the task's `done`, on the UI.
pub(super) struct Due(core::sync::atomic::AtomicBool);
impl alloc::task::Wake for Due {
    fn wake(self: alloc::sync::Arc<Self>) { self.wake_by_ref(); }
    fn wake_by_ref(self: &alloc::sync::Arc<Self>) {
        self.0.store(true, core::sync::atomic::Ordering::Release);
        // An idle host waits for input: tell it there is work.
        let f = HOST_WAKER.load(core::sync::atomic::Ordering::Acquire);
        if !f.is_null() {
            // SAFETY: only `set_task_waker` stores here, and it stores a `fn()`.
            let f: fn() = unsafe { core::mem::transmute::<*mut (), fn()>(f) };
            f();
        }
    }
}

/// The host's way to be woken when a task becomes ready (from any thread):
/// a `fn` that, say, sends an event to its event loop.
pub(super) static HOST_WAKER: core::sync::atomic::AtomicPtr<()> = core::sync::atomic::AtomicPtr::new(core::ptr::null_mut());

/// Tell the host `wake` when a task is woken (on any thread), so a host
/// that sleeps while idle (`app::Wakeup::Idle`) polls it.
pub fn set_task_waker(wake: fn()) {
    HOST_WAKER.store(wake as *mut (), core::sync::atomic::Ordering::Release);
}

crate::local::window_local! {
    pub(super) static WOKEN: RefCell<alloc::sync::Arc<Due>> = RefCell::new(fresh_woken());
}

/// Whether the root's tasks are due (`app::settle` keeps going).
pub(crate) fn due() -> bool { DUE.with(|due| due.get()) || WOKEN.with(|w| w.borrow().0.load(core::sync::atomic::Ordering::Acquire)) }

fn fresh_woken() -> alloc::sync::Arc<Due> { alloc::sync::Arc::new(Due(core::sync::atomic::AtomicBool::new(false))) }

/// Polls the root's tasks if one was started or woken, and delivers what
/// is ready; whether any landed (`app::settle` repeats while work lands).
pub(crate) fn poll() -> bool {
    let started = DUE.with(|due| due.replace(false));
    let woken = WOKEN.with(|w| w.borrow().0.swap(false, core::sync::atomic::Ordering::AcqRel));
    if !started && !woken { return false; }
    let waker = core::task::Waker::from(WOKEN.with(|w| w.borrow().clone()));
    let mut context = core::task::Context::from_waker(&waker);
    with_root(|cx| cx.poll_delivered(&mut context) > 0).unwrap_or(false)
}

// The root's animation clock: a cell of the root, written each settle pass.
crate::local::window_local! {
    pub(super) static CLOCK: core::cell::Cell<Option<NonNull<Input<'static, f64>>>> = core::cell::Cell::new(None);
}

pub(super) fn clock<'b>() -> &'b Input<'static, f64> {
    let clock = CLOCK.with(|c| c.get()).expect("the root is running");
    // SAFETY: made with the root, which outlives every scope and so every
    // `'b` that asks; never freed before the root.
    unsafe { clock.as_ref() }
}

/// The animation clock in milliseconds, tracked: a rule or paint reading
/// it runs again each frame.
pub fn time(cx: &Ctx) -> f64 { cx[clock()] }

/// Whether something animates: a rule reads the animation clock (an
/// easing transition, a spinner, a canvas that reads `time`). Nothing
/// reading it, the window needs no frames.
pub(crate) fn animating() -> bool {
    if CLOCK.with(|c| c.get()).is_none() { return false; }
    with_root(|cx| cx.is_observed(clock())).unwrap_or(false)
}


/// Whether preference `key` is on (`env::Pref`), tracked: a style or rule
/// reading it follows the choice.
pub fn pref(cx: &Ctx, key: impl crate::name::Names<crate::name::kind::Pref>) -> bool {
    super::env::track(cx, super::env::Env::Prefs);
    crate::condition::pref(key)
}

/// Whether the window's theme is dark, tracked: a rule reading it follows
/// theme changes (`Switch::new(Binding::split(|cx| dark(cx), |_, on| env::set(env::Theme, if on { Theme::dark() } else { Theme::light() }.into())))`).
pub fn dark(cx: &Ctx) -> bool {
    super::env::track(cx, super::env::Env::Theme);
    crate::theme::theme().dark
}



/// A value the host (a test, a platform callback) sets from outside the
/// app, read by its rules: `cell.get(cx)` is tracked, and rules reading it
/// run again on the next settle pass after `cell.set(..)`.
pub struct HostCell<T>(Rc<RefCell<T>>);

impl<T> Clone for HostCell<T> {
    fn clone(&self) -> Self { HostCell(self.0.clone()) }
}

impl<T: Clone> HostCell<T> {
    pub fn new(value: T) -> Self { HostCell(Rc::new(RefCell::new(value))) }
    /// Sets the value; rules reading it run again on the next settle pass.
    pub fn set(&self, value: T) {
        *self.0.borrow_mut() = value;
        super::env::changed(super::env::Env::Host);
    }
    /// The value now, outside rules (the host's own read).
    pub fn peek(&self) -> T { self.0.borrow().clone() }
    /// Change the value in place, as [`set`](Self::set) does.
    pub fn update(&self, f: impl FnOnce(&mut T)) {
        let mut value = self.peek();
        f(&mut value);
        self.set(value);
    }
    /// The value, tracked.
    pub fn get(&self, cx: &Ctx) -> T {
        super::env::track(cx, super::env::Env::Host);
        self.0.borrow().clone()
    }
}



// Actions run from handlers here (a menu item's), run on the next settle
// pass: the root is busy while a handler runs.
crate::local::window_local! {
    pub(super) static ACTIONS: RefCell<Vec<crate::name::NameId>> = RefCell::new(Vec::new());
}

/// Runs `action` (`keymap::Action`) as its shortcut would: the first
/// handler for it on the focused element or an ancestor. From a handler,
/// once the handler has returned.
pub fn run_action(action: impl crate::keymap::Action) {
    let name = crate::name::intern(&action);
    ACTIONS.with(|a| a.borrow_mut().push(name));
}

/// Queues an action by name (`run_action`).
pub(crate) fn queue_action(name: crate::name::NameId) { ACTIONS.with(|a| a.borrow_mut().push(name)); }

/// Moves the root's clock to the animation time (`app::settle`).
pub(crate) fn tick() {
    super::env::apply();
    let actions = ACTIONS.with(|a| core::mem::take(&mut *a.borrow_mut()));
    for action in actions { crate::events::run_actions(&[action]); }
    let Some(clock) = CLOCK.with(|c| c.get()) else { return };
    let now = crate::app::animation_time();
    // SAFETY: as in `clock`.
    // In a transaction: effects that read the clock deliver at its end.
    with_root(|cx| cx.transaction(|cx| cx.set(unsafe { clock.as_ref() }, now)));
}

// Layout outputs as cells: elements whose bounds or scroll offset go to
// cells after each layout. Each entry is the element, the engine handler
// that writes the cell (a stale one does nothing), and what was last
// written.
crate::local::ui_local! {
    // The frame (`app::settle` call) now: each output is written at most
    // once a frame, so a size that follows its own bounds grows a frame at
    // a time instead of looping in one.
}

crate::local::window_local! {
    pub(super) static FRAME: core::cell::Cell<u64> = core::cell::Cell::new(1);
}

crate::local::window_local! {
    pub(super) static TRACKED: RefCell<Vec<(El, Output, u64)>> = RefCell::new(Vec::new());
}

/// A new frame (`app::settle`).
pub(crate) fn new_frame() { FRAME.with(|f| f.set(f.get() + 1)); }

#[derive(Clone)]
pub(super) enum Output {
    /// Its bounds in the window, or (`true`) in the content of the scroll
    /// container it is in: where it is in what scrolls, which scrolling
    /// does not change.
    Bounds(craft_reactive::HandlerId<crate::paint::Bounds>, Option<crate::paint::Bounds>, bool),
    Scroll(craft_reactive::HandlerId<(f32, f32)>, Option<(f32, f32)>),
    /// How far it can scroll on each axis.
    ScrollRange(craft_reactive::HandlerId<(f32, f32)>, Option<(f32, f32)>),
    /// Which of its style conditions hold, a bit each.
    Conditions(craft_reactive::HandlerId<u64>, Rc<[crate::condition::Condition]>, Option<u64>),
    /// Where some bytes of its laid-out text are ([`Element::caret_places`]):
    /// the bytes asked about, and the text's revision and bytes last
    /// written.
    Places(craft_reactive::HandlerId<Rc<CaretPlaces>>, &'static craft_reactive::Derived<'static, Vec<usize>>, Option<(u64, Vec<usize>)>),
    /// New places to deliver (`sync_bounds`' calls only).
    PlacesNow(craft_reactive::HandlerId<Rc<CaretPlaces>>, Rc<CaretPlaces>),
}

/// Where bytes of a text are, relative to the element holding it
/// ([`Element::caret_places`]): per byte asked about, the caret's place
/// before it, `(x, y, line height)`. A layout output: the caret is a
/// derived attribute of the text (`reactive/FAMILIES.md` §3.10).
#[derive(Clone, PartialEq, Debug, Default)]
pub struct CaretPlaces { at: Vec<(usize, (f32, f32, f32))> }

impl CaretPlaces {
    /// Where the caret before `byte` is, if `byte` was asked about.
    pub fn at(&self, byte: usize) -> Option<(f32, f32, f32)> {
        self.at.iter().find(|(b, _)| *b == byte).map(|&(_, place)| place)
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

/// The revision of `el`'s laid-out text: its first text child's words and
/// laid-out size, hashed (FNV-1a), so a change to either changes it. Not
/// where it is: scrolling moves the text and changes no revision (a rule
/// that follows the caret must not undo a scroll the user made).
fn text_revision(g: &crate::graph::Graph, el: El) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    let mut mix = |bytes: &[u8]| for &b in bytes { hash = (hash ^ b as u64).wrapping_mul(0x100_0000_01b3); };
    if let Some(text) = g.first_text_child(el) {
        if let Some(data) = g.data(text) { mix(data.text().as_bytes()); }
        if let Some(b) = g.bounds(text) { for v in [b.width, b.height] { mix(&v.to_bits().to_le_bytes()); } }
        // Where the text sits in its element: the places are relative to it.
        if let (Some(b), Some(own)) = (g.bounds(text), g.bounds(el)) { for v in [b.x - own.x, b.y - own.y] { mix(&v.to_bits().to_le_bytes()); } }
    }
    hash
}

/// Tracks `el`'s output for `cx`'s scope, until the scope goes.
pub(super) fn track<'b>(cx: &mut Ui<'b>, el: El, output: Output) {
    TRACKED.with(|t| t.borrow_mut().push((el, output, 0)));
    cx.on_cleanup(move |_| TRACKED.with(|t| t.borrow_mut().retain(|(e, _, _)| *e != el)));
}

crate::local::window_local! {
    /// What conditions were last checked against (`sync_bounds`).
    static CONDITION_EPOCH: core::cell::Cell<Option<(u64, u64, u64)>> = core::cell::Cell::new(None);
}

/// Writes each tracked element's bounds and scroll offset to its cell
/// after a layout (`app::settle`); whether any changed, so settle runs
/// again.
pub(crate) fn sync_bounds() -> bool {
    let mut calls: Vec<Output> = Vec::new();
    let frame = FRAME.with(|f| f.get());
    // Conditions read state bits, the layout and preferences: when none
    // changed since the last pass, those already checked hold as they did.
    // A condition on its own element's state alone (a hover or focus
    // style) changes only when that element's state does.
    let epoch = graph::with(|g| g.condition_epoch()).map(|(s, g)| (s, g, crate::condition::pref_epoch()));
    let before = CONDITION_EPOCH.with(|e| e.replace(epoch));
    let all_stale = before.zip(epoch).is_none_or(|(b, e)| (b.1, b.2) != (e.1, e.2));
    let state_stale = before.zip(epoch).is_none_or(|(b, e)| b.0 != e.0);
    let changes = graph::with(|g| g.take_state_changes()).flatten();
    let unchanged = |el: &El| changes.as_ref().is_some_and(|list| !list.contains(el));
    let mut deferred = false;
    // A condition written already this frame while conditions are stale
    // checks again next frame (a container query feeding back into its
    // container: `FRAMEWORK.md` §13.3).
    let mut conditions_wait = false;
    // The bytes each places output asks about, read first, outside any
    // rule and before the outputs are borrowed (reading may run rules).
    let queries: Vec<&'static craft_reactive::Derived<'static, Vec<usize>>> = TRACKED.with(|t| t.borrow().iter().filter_map(|(_, output, _)| match output { Output::Places(_, bytes, _) => Some(*bytes), _ => None }).collect());
    let mut asked = if queries.is_empty() { Vec::new() } else { with_root(|cx| queries.iter().map(|bytes| cx[*bytes].clone()).collect::<Vec<_>>()).unwrap_or_default() }.into_iter();
    TRACKED.with(|t| {
        for (el, output, written) in t.borrow_mut().iter_mut() {
            // Written already this frame: what changed since waits for the
            // next one.
            if *written == frame {
                let changed = match output {
                    Output::Bounds(_, last, _) => *last != graph::with(|g| g.bounds(*el)).flatten(),
                    Output::Scroll(_, last) => *last != graph::with(|g| g.data(*el).and_then(|d| d.scroll()).map(|s| s.offset)).flatten(),
                    Output::ScrollRange(_, last) => *last != graph::with(|g| g.scroll_max(*el)),
                    Output::Places(_, _, last) => {
                        let wanted = asked.next().unwrap_or_default();
                        last.as_ref().is_none_or(|(rev, b)| Some(*rev) != graph::with(|g| text_revision(g, *el)) || *b != wanted)
                    }
                    Output::PlacesNow(..) => false,
                    Output::Conditions(..) => {
                        conditions_wait |= all_stale || state_stale;
                        false
                    }
                };
                deferred |= changed;
                continue;
            }
            let before = calls.len();
            match output {
                Output::Bounds(id, last, in_content) => {
                    let now = graph::with(|g| {
                        let mut b = g.bounds(*el)?;
                        if *in_content {
                            // The nearest scroll container: its bounds and
                            // offset as laid out, read with the element's.
                            let mut at = g.parent(*el);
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
                    }).flatten().unwrap_or_default();
                    if *last != Some(now) { *last = Some(now); calls.push(Output::Bounds(*id, Some(now), *in_content)); }
                }
                Output::Conditions(_, tests, Some(_)) if !all_stale && (!state_stale || (unchanged(el) && tests.iter().all(|c| c.own_only()))) => {}
                Output::Conditions(id, tests, last) => {
                    let own = graph::with(|g| g.state_word(*el)).unwrap_or(0);
                    let now = tests.iter().enumerate().fold(0u64, |bits, (i, c)| if c.holds(*el, own) { bits | 1 << i } else { bits });
                    if *last != Some(now) { *last = Some(now); calls.push(Output::Conditions(*id, Rc::from([]), Some(now))); }
                }
                Output::Scroll(id, last) => {
                    let now = graph::with(|g| g.data(*el).and_then(|d| d.scroll()).map(|s| s.offset)).flatten().unwrap_or_default();
                    if *last != Some(now) { *last = Some(now); calls.push(Output::Scroll(*id, Some(now))); }
                }
                Output::ScrollRange(id, last) => {
                    let now = graph::with(|g| g.scroll_max(*el)).unwrap_or_default();
                    if *last != Some(now) { *last = Some(now); calls.push(Output::ScrollRange(*id, Some(now))); }
                }
                Output::Places(id, _, last) => {
                    let wanted = asked.next().unwrap_or_default();
                    let revision = graph::with(|g| text_revision(g, *el)).unwrap_or_default();
                    if last.as_ref() != Some(&(revision, wanted.clone())) {
                        let places = graph::with(|g| caret_places(g, *el, &wanted)).unwrap_or_default();
                        *last = Some((revision, wanted));
                        calls.push(Output::PlacesNow(*id, Rc::new(places)));
                    }
                }
                Output::PlacesNow(..) => {}
            }
            if calls.len() > before { *written = frame; }
        }
    });
    let _ = deferred;
    if conditions_wait {
        // Keep what they were last checked against: next frame they are
        // stale still, and check again.
        CONDITION_EPOCH.with(|e| e.set(before));
    }
    if calls.is_empty() { return false; }
    with_root(|cx| cx.transaction(|cx| for call in calls {
        match call {
            Output::Bounds(id, Some(v), _) => { cx.call(id, &v); }
            Output::Scroll(id, Some(v)) => { cx.call(id, &v); }
            Output::ScrollRange(id, Some(v)) => { cx.call(id, &v); }
            Output::Conditions(id, _, Some(v)) => { cx.call(id, &v); }
            Output::PlacesNow(id, places) => { cx.call(id, &places); }
            _ => {}
        }
    }));
    true
}

/// Mounts `app` inside the element `at` (an id the old API gave it).
pub fn mount(at: impl Into<crate::name::Id>, app: impl for<'b> FnOnce(&mut Ui<'b>) -> View<'b>) {
    let id = at.into();
    let parent = graph::with(|graph| graph.find_id(id)).flatten().expect("mount: no element with that id");
    mount_under(parent, app);
}

/// Mounts `app` as the window's content (`Harness::rx`).
pub(crate) fn mount_window(app: impl for<'b> FnOnce(&mut Ui<'b>) -> View<'b>) -> Option<Child<'static>> {
    let (body, overlay) = graph::with(|graph| (graph.body, graph.overlay))?;
    // Before the overlay layer, which paints above it.
    with_insert(Some((body, overlay)), || mount_under(body, app))
}

/// The window's surface (the body): the theme's background, text color and
/// size, following the theme, as GPUI-Kit's `Root`.
pub(crate) fn window_surface(cx: &mut Ui<'_>) {
    use crate::style::{StyleRefinement, Styled as _};
    let mut surface = column().bg(crate::theme::colors().background).text_color(crate::theme::colors().foreground).text_sm();
    let refinement: StyleRefinement = surface.style_mut().clone();
    let Some(body) = graph::with(|graph| graph.body) else { return };
    cx.rule_effect(move |cx| super::env::track(cx, super::env::Env::Theme), move |_, _| {
        let theme = crate::theme::theme();
        let mut style = crate::style::Style::default();
        refinement.apply(&mut style, &theme);
        let background = match &style.bg {
            Some(crate::style::Background::Solid(color)) => *color,
            _ => crate::style::Rgba::WHITE,
        };
        graph::with(|graph| {
            graph.background = background;
            graph.set_style(body, style);
        });
    });
}

/// Ends an app [`mount_window`] mounted (the harness, when dropped).
pub(crate) fn unmount(app: Child<'static>) {
    // Its cleanups remove its elements and tracked outputs.
    with_root(|cx| cx.dispose_scope(app));
}

pub(super) fn mount_under(parent: El, app: impl for<'b> FnOnce(&mut Ui<'b>) -> View<'b>) -> Option<Child<'static>> {
    ensure_root();
    let child = with_root(|cx| {
        cx.scope(|scoped| {
            let cx = ui(scoped);
            let view = app(cx);
            mount_view(cx, view, parent);
        }).0
    });
    crate::app::settle();
    child
}


/// Makes the root the first time the new API mounts.
pub(super) fn ensure_root() {
    if ROOT.with(|root| root.borrow().is_none()) && !BUSY.with(|b| b.get()) {
        // SAFETY: the runtime never hands out a handle of the root itself,
        // only of scopes, and keeps one root per thread.
        let mut root = Box::new(unsafe { Ctx::new_unbranded() });
        let clock: &Input<'static, f64> = root.input(crate::app::animation_time());
        CLOCK.with(|c| c.set(Some(NonNull::from(clock))));
        super::env::install(&mut root);
        super::bind::install(&mut root);
        ROOT.with(|slot| *slot.borrow_mut() = Some(root));
    }
}

/// End the current window's root (its window is closing): its scopes'
/// cleanups run, with the graph already gone.
pub(crate) fn drop_root() {
    let root = ROOT.with(|r| r.borrow_mut().take());
    QUEUED.with(|q| q.borrow_mut().clear());
    super::bind::uninstall();
    drop(root);
}

/// The app's rules whose values differ from their recomputation
/// ([`craft_reactive::Cx::__audit`]): each read something the graph does
/// not track, or is not deterministic.
#[doc(hidden)]
pub fn __audit() -> Vec<craft_reactive::Mismatch> { with_root(|cx| cx.__audit()).unwrap_or_default() }

/// The app graph's census ([`craft_reactive::Cx::__census`]): which code
/// made its derived cells, for measuring (`tests/census.rs`).
#[doc(hidden)]
pub fn __census() -> Option<craft_reactive::Census> { with_root(|cx| cx.__census()) }
