//! The frame pipeline: what happens between an input (or a host change)
//! and a frame, in a fixed order of phases. Each phase may make work for
//! the ones after it; the loop runs again until a pass makes none.
//!
//! 1. **Focus**: focus that must move does (back to what opened a closed
//!    overlay; into a modal that opened). Focus handlers run here, before
//!    layout: they need no geometry.
//! 2. **Reactive**: the host's changes land (`rx::env`), queued actions
//!    run, the clock advances, and ready tasks deliver their results.
//! 3. **Layout**: when the tree changed, or requests wait for it.
//! 4. **Post-layout**: requests that read or are limited by the new
//!    geometry, in the order asked (`graph::AfterLayout`): scrolls the app
//!    wrote, then the reveal of what took focus.
//! 5. **Outputs**: the tree's revision moves on, so the layout family
//!    (`rx::layout`: bounds, scroll ranges, container conditions, caret
//!    places) takes in what the pass changed, and scroll offsets come back
//!    to their cells; a rule reading an output that changed may change the
//!    tree, and another pass runs.
//!
//! Painting happens after the pipeline settles, when the host asks for a
//! frame.

use crate::graph;

/// The most passes one settle runs: a feedback loop through layout outputs
/// is cut off here (each output is written at most once a frame).
const MAX_PASSES: usize = 64;

/// Run the pipeline until nothing is left to do: inputs delivered, rules
/// run, tasks polled, the layout and its outputs up to date.
pub fn settle() {
    // A new frame: each layout output may be written once again.
    crate::rx::new_frame();
    let mut polls_left = 64;
    for _ in 0..MAX_PASSES {
        focus();
        let ran = { let _s = crate::stages::span("reactive"); reactive(&mut polls_left) };
        { let _s = crate::stages::span("layout"); layout(); }
        let ran = ran | { let _s = crate::stages::span("outputs"); outputs() };
        // Effects that keep writing what they read: the rest waits for the
        // next frame (each frame runs them a bounded number of times).
        if crate::rx::take_deferred() || polls_left == 0 { return; }
        if !ran && !crate::rx::due() && graph::installed() && !graph::with(|graph| graph.needs_layout()).unwrap_or(false) {
            // Settled: components that asked are told once (`Ui::on_settled`),
            // and what they do is settled in turn.
            crate::events::settle_finished_presses();
            if crate::rx::run_settled() { continue; }
            if crate::rx::drag::recover_hidden_keyboard_target() { continue; }
            audit();
            return;
        }
    }
}

/// Phase 1.
fn focus() {
    // An element that mounted asking for focus takes it.
    if let Some(el) = graph::with(|graph| graph.focus.auto_focus.take().filter(|&el| graph.data(el).is_some())).flatten() {
        crate::events::focus_with(Some(el), true);
    }
    // The focused control turned disabled loses focus, as a disabled
    // control does in the DOM (React Aria's `onBlur`); a busy one (a
    // pending button) keeps it, and so does an item of a composite (a
    // menu's, a list's), which the arrows still move on from.
    let off = graph::with(|graph| graph.focus.focused.is_some_and(|el| graph.data(el).is_some_and(|d| d.state & graph::BUSY == 0
        && d.extra().and_then(|x| x.semantics.as_deref()).is_some_and(|s| s.disabled && s.role.is_some_and(|r| r.operated_by_keyboard()))))).unwrap_or(false);
    if off { crate::events::focus_with(None, false); }
    // Focus that was inside an overlay which closed goes back to what
    // opened it.
    if let Some(restore) = graph::with(|graph| graph.focus.focus_return.take()).flatten() {
        restore.apply();
    }
    // A modal that opened takes focus: its first focusable element (a Tab
    // stop, unless it has none), else itself.
    if let Some((modal, visible, initial)) = graph::with(|graph| graph.focus.modal_focus.take()).flatten() {
        let target = graph::with(|graph| {
            if graph.focus.focused.is_some_and(|f| graph.focus_exposed(f) && graph.scope_contains(modal, f)) { None }
            else if graph.focus_exposed(modal) { Some(graph.initial_focus(modal, initial).unwrap_or(modal)) } else { None }
        }).flatten();
        if let Some(target) = target { crate::events::focus_with(Some(target), visible); }
    }
}

/// Phase 2. Whether tasks delivered.
fn reactive(polls_left: &mut usize) -> bool {
    // Shared data changed by another window (or from outside) lands first.
    let pulled = crate::rx::pull_shared();
    // A new window theme: static styles that read tokens resolve again.
    crate::graph::with(|graph| graph.restyle_themed());
    crate::rx::tick();
    #[cfg(all(feature = "hot-reload", debug_assertions, not(target_family = "wasm")))]
    graph::with(|graph| graph.refresh_code());
    let delivered = crate::rx::poll(polls_left) | pulled;
    // And a subtree theme a rule changed in this pass.
    crate::graph::with(|graph| graph.restyle_themed());
    delivered
}

/// Lays out now, if the tree changed: what a rule reading layout pulls
/// (`rx::layout::ensure_layout`).
pub(crate) fn lay_out() { let _s = crate::stages::span("lay_out"); layout() }

/// Phases 3 and 4 (`Graph::solve` runs the post-layout requests after the
/// layout they wait for).
fn layout() {
    if graph::installed() {
        // The scene lays out: each pass's edits go to it outside the
        // store's borrow (measuring reads the store), and its rectangles
        // come back.
        if graph::with(|graph| graph.needs_layout()) == Some(true) {
            for _ in 0..graph::LAYOUT_PASSES {
                let Some(Some(window)) = graph::with(|graph| graph.pass_begin()) else { break };
                let rects = graph::scene::pass(window);
                let _s = crate::stages::span("layout.pass_scene");
                graph::with(|graph| graph.pass_scene(rects));
            }
            let _s = crate::stages::span("layout.solve_end");
            graph::with(|graph| graph.solve_end());
        }
    }
}

/// Phase 5. Whether an output changed.
fn outputs() -> bool {
    crate::rx::sync_layout()
}

#[cfg(feature = "std")]
std::thread_local! {
    /// This thread's test counts how often rules run: the audit's own run of
    /// each rule would count (`__counts_rule_runs`).
    static SKIP: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
}

/// For a test that counts how often its rules run (a counter in a rule):
/// the audit (`CRAFT_AUDIT`) runs every rule once more, so it is off on
/// this thread.
#[doc(hidden)]
pub fn __counts_rule_runs() {
    #[cfg(feature = "std")]
    SKIP.with(|s| s.set(true));
}

/// With `CRAFT_AUDIT` set, a settled frame checks rule 1: every rule's value
/// equals its recomputation (`reactive/FAMILIES.md` §3.9).
fn audit() {
    #[cfg(feature = "std")]
    {
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if !*ON.get_or_init(|| std::env::var_os("CRAFT_AUDIT").is_some()) || SKIP.with(|s| s.get()) { return; }
        let mismatches = crate::rx::__audit();
        assert!(mismatches.is_empty(), "rules whose values differ from their recomputation (an untracked read, or not deterministic): {mismatches:#?}");
    }
}
