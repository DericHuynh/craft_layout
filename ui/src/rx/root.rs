//! The root of the view layer: the reactive root, its tasks and clock, the
//! host's versioned values (preferences, theme, region), and mounting a
//! window. Layout outputs are the layout family's (`layout`).

#[allow(unused_imports)]
use super::*;

// ---------------------------------------------------------------------------
// The root

crate::local::window_local! {
    pub(super) static ROOT: RefCell<Option<Box<Ctx<'static>>>> = RefCell::new(None);
}

// Whether the root is running, and the handler calls made meanwhile (a
// focus moved by a handler or an effect calls the focus handlers of the
// elements it leaves and enters): they run when it is done, in order.
crate::local::ui_local! {
    pub(super) static BUSY: core::cell::Cell<bool> = core::cell::Cell::new(false);
}

crate::local::window_local! {
    pub(super) static QUEUED: RefCell<Vec<Box<dyn FnOnce(&mut Ctx<'static>)>>> = RefCell::new(Vec::new());
}

/// Runs `f` with the root, if there is one and it is not already running;
/// then the handler calls queued while it ran.
pub(crate) fn with_root<R>(f: impl FnOnce(&mut Ctx<'static>) -> R) -> Option<R> {
    let mut root = ROOT.with(|root| root.borrow_mut().take())?;
    // Dropped before `root` when a panic unwinds.
    let _blame = crate::blame::Root;
    // Not running any more, also when a panic unwinds: the thread's next
    // window makes a root of its own.
    struct Done;
    impl Drop for Done { fn drop(&mut self) { BUSY.with(|b| b.set(false)); } }
    BUSY.with(|b| b.set(true));
    let done = Done;
    let out = f(&mut root);
    loop {
        let jobs = QUEUED.with(|q| core::mem::take(&mut *q.borrow_mut()));
        if jobs.is_empty() { break; }
        for job in jobs { job(&mut root); }
    }
    drop(done);
    ROOT.with(|slot| *slot.borrow_mut() = Some(root));
    Some(out)
}

// Handlers to call once, after the settle that mounted their component
// (`Ui::on_settled`), in the order asked.
crate::local::window_local! {
    pub(super) static SETTLED: RefCell<Vec<crate::rx::HandlerId<()>>> = RefCell::new(Vec::new());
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
/// Whether a flush stopped at its round limit since last asked (an effect
/// that keeps writing what it reads): the settle ends its frame there.
pub(crate) fn take_deferred() -> bool { with_root(|cx| cx.take_deferred()).unwrap_or(false) }

pub(crate) fn due() -> bool { DUE.with(|due| due.get()) || WOKEN.with(|w| w.borrow().0.load(core::sync::atomic::Ordering::Acquire)) }

fn fresh_woken() -> alloc::sync::Arc<Due> { alloc::sync::Arc::new(Due(core::sync::atomic::AtomicBool::new(false))) }

/// Polls the root's tasks if one was started or woken, and delivers what
/// is ready; whether any landed (`app::settle` repeats while work lands).
pub(crate) fn poll(budget: &mut usize) -> bool {
    let started = DUE.with(|due| due.replace(false));
    let woken = WOKEN.with(|w| w.borrow().0.swap(false, core::sync::atomic::Ordering::AcqRel));
    if !started && !woken { return false; }
    with_root(|cx| {
        let n = cx.poll_ready_budget(*budget);
        *budget = budget.saturating_sub(n);
        if cx.has_ready_tasks() {
            *budget = 0;
            DUE.with(|due| due.set(true));
        }
        n > 0
    }).unwrap_or(false)
}

// The root's animation clock: a cell of the root, written each settle pass.
crate::local::window_local! {
    pub(super) static CLOCK: core::cell::Cell<Option<Input<'static, f64>>> = core::cell::Cell::new(None);
}

pub(super) fn clock<'b>() -> Input<'b, f64> {
    // Made with the root, which outlives every scope and so every `'b`
    // that asks; never freed before the root.
    CLOCK.with(|c| c.get()).expect("the root is running").within()
}

/// The animation clock in milliseconds, tracked: a rule or paint reading
/// it runs again each frame.
pub fn time(cx: &Ctx<'_>) -> f64 { cx[clock()] }

// Endless loops' clock (`loop_time`): the time they hold at while the
// window is inactive, else `None` (they follow the animation clock).
crate::local::window_local! {
    pub(super) static HELD: core::cell::Cell<Option<Input<'static, Option<f64>>>> = core::cell::Cell::new(None);
    static ACTIVE: core::cell::Cell<bool> = core::cell::Cell::new(true);
}

/// The clock for an endless decorative loop (a skeleton's pulse, a
/// spinner), tracked: the animation clock while the window is active,
/// held still while it is hidden or not focused
/// ([`env::WindowActive`](crate::env::WindowActive)), when a loop reading
/// it needs no frames. A motion that ends (a transition) reads [`time`].
pub fn loop_time(cx: &Ctx<'_>) -> f64 {
    match HELD.with(|h| h.get()).map(|held| cx[held.within()]) {
        Some(Some(at)) => at,
        _ => time(cx),
    }
}

/// Whether the window is active (`env::WindowActive`).
pub(crate) fn window_active() -> bool { ACTIVE.with(|a| a.get()) }

/// The host says the window is shown and focused, or not: endless loops
/// hold still while it is not (`loop_time`), from the next settle.
pub(crate) fn set_window_active(active: bool) {
    if ACTIVE.with(|a| a.replace(active)) != active {
        DUE.with(|due| due.set(true));
        super::env::changed(super::env::Env::Settings);
    }
}

/// Whether something animates: a rule reads the animation clock (an
/// easing transition, a spinner, a canvas that reads `time`). Nothing
/// reading it, the window needs no frames.
pub(crate) fn animating() -> bool {
    if CLOCK.with(|c| c.get()).is_none() { return false; }
    with_root(|cx| cx.is_observed(clock())).unwrap_or(false)
}


/// Whether preference `key` is on (`env::Pref`), tracked: a style or rule
/// reading it follows the choice.
pub fn pref(cx: &Ctx<'_>, key: impl crate::name::Names<crate::name::kind::Pref>) -> bool {
    super::env::track(cx, super::env::Env::Prefs);
    crate::condition::pref(key)
}

/// Whether the window's theme is dark, tracked: a rule reading it follows
/// theme changes (`Switch::new(Binding::split(|cx| dark(cx), |_, on| env::set(env::Theme, if on { Theme::dark() } else { Theme::light() }.into())))`).
pub fn dark(cx: &Ctx<'_>) -> bool {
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
    /// A cell holding `value`.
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
    pub fn get(&self, cx: &Ctx<'_>) -> T {
        super::env::track(cx, super::env::Env::Host);
        self.0.borrow().clone()
    }
}



// Actions run from handlers here (a menu item's), run on the next settle
// pass: the root is busy while a handler runs.
struct QueuedAction {
    name: crate::name::NameId,
    from: Option<crate::graph::El>,
    target: super::actions::Target,
}

crate::local::window_local! {
    static ACTIONS: RefCell<Vec<QueuedAction>> = RefCell::new(Vec::new());
}

/// Runs `action` (`keymap::Action`) as its shortcut would: the first
/// handler for it on the focused element or an ancestor. From a handler,
/// once the handler has returned.
pub fn run_action(action: impl crate::keymap::Action) {
    let name = crate::name::intern(&action);
    queue_action(name);
}

/// Queues an action by name (`run_action`).
pub(crate) fn queue_action(name: crate::name::NameId) { queue_action_from(name, None); }

/// Queues an action by name, to run from `from` up rather than from the
/// focused element: what an overlay's control asks for (a toast's
/// button) reaches the handlers around where the overlay was mounted.
pub(crate) fn queue_action_from(name: crate::name::NameId, from: Option<crate::view::ElementRef>) {
    let action = QueuedAction { name, from: from.map(|r| r.0), target: super::actions::target(name) };
    ACTIONS.with(|a| a.borrow_mut().push(action));
}

/// Moves the root's clock to the animation time (`app::settle`).
pub(crate) fn tick() {
    super::env::apply();
    let actions = ACTIONS.with(|a| core::mem::take(&mut *a.borrow_mut()));
    for QueuedAction { name, from, target } in actions {
        if target == super::actions::target(name) {
            crate::events::run_actions_from(from, &[name]);
        }
    }
    let Some(clock) = CLOCK.with(|c| c.get()) else { return };
    let now = crate::app::animation_time();
    let held = HELD.with(|h| h.get());
    let active = window_active();
    // In a transaction: effects that read the clock deliver at its end.
    with_root(|cx| cx.transaction(|cx| {
        cx.set(clock, now);
        // Loops hold where they were as the window goes inactive, and
        // follow the clock again as it comes back.
        if let Some(held) = held && cx[held].is_none() != active { cx.set(held, (!active).then_some(now)); }
    }));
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
    with_root(|cx| cx.dispose(app));
}

pub(super) fn mount_under(parent: El, app: impl for<'b> FnOnce(&mut Ui<'b>) -> View<'b>) -> Option<Child<'static>> {
    ensure_root();
    // Under no values: one opened while another window is built is none of
    // its views, and may outlive them.
    let child = with_none(|| with_root(|cx| {
        cx.scope(|scoped| {
            let cx = sub(scoped);
            let view = app(cx);
            mount_view(cx, view, parent);
        }).0
    }));
    crate::app::settle();
    child
}


/// Makes the root the first time the new API mounts.
pub(super) fn ensure_root() {
    if ROOT.with(|root| root.borrow().is_none()) && !BUSY.with(|b| b.get()) {
        // SAFETY: the runtime never hands out a handle of the root itself,
        // only of scopes, and keeps one root per thread.
        // SAFETY: one root per window, and a window's handles stay in it
        // (`window_local!` swaps the root with the window).
        let mut root = Box::new(unsafe { craft_planes::__fresh_root() });
        let woken = WOKEN.with(|w| w.borrow().clone());
        root.on_wake(move || alloc::task::Wake::wake_by_ref(&woken));
        // A self-feeding effect runs a bounded number of rounds a settle,
        // the rest waiting for the next: it cannot hang a frame.
        root.defer_past_round_limit(true);
        let clock: Input<'static, f64> = root.input(crate::app::animation_time());
        CLOCK.with(|c| c.set(Some(clock)));
        let held: Input<'static, Option<f64>> = root.input((!window_active()).then(crate::app::animation_time));
        HELD.with(|h| h.set(Some(held)));
        super::env::install(&mut root);
        super::bind::install(&mut root);
        super::layout::install(&mut root);
        ROOT.with(|slot| *slot.borrow_mut() = Some(root));
    }
}

/// End the current window's root (its window is closing): its scopes'
/// cleanups run, with the graph already gone.
pub(crate) fn drop_root() {
    let root = ROOT.with(|r| r.borrow_mut().take());
    QUEUED.with(|q| q.borrow_mut().clear());
    super::bind::uninstall();
    super::layout::uninstall();
    drop(root);
    ACTIONS.with(|a| a.borrow_mut().clear());
    super::actions::clear();
}

/// The app's rules whose values differ from their recomputation
/// ([`craft_planes::Cx::__audit`]): each read something the graph does
/// not track, or is not deterministic.
#[doc(hidden)]
pub fn __audit() -> Vec<craft_planes::Mismatch> {
    #[cfg(feature = "audit")]
    { with_root(|cx| cx.__audit()).unwrap_or_default() }
    #[cfg(not(feature = "audit"))]
    { Vec::new() }
}

/// The app graph's census ([`craft_planes::Cx::__census`]): which code
/// made its derived cells, for measuring (`tests/census.rs`).
#[doc(hidden)]
pub fn __census() -> Option<craft_planes::Census> { with_root(|cx| cx.__census()) }
