// Shared by `dioxus_compare` and `dioxus_memory` (`include!`d): Dioxus'
// signals outside a component, as an app's scope holds them.

use dioxus_core::{Element, ReactiveContext, RuntimeGuard, ScopeId, VNode, VirtualDom, spawn};
#[allow(unused_imports)]
use dioxus_signals::{Memo, ReadableExt, Signal, WritableExt};
use futures_util::StreamExt;

fn app() -> Element { VNode::empty() }

/// A VirtualDom whose app scope owns what is made in `in_app`.
struct Dx { dom: VirtualDom }

impl Dx {
    fn new() -> Dx {
        let mut dom = VirtualDom::new(app);
        dom.rebuild_in_place();
        Dx { dom }
    }
    /// Runs `f` in the app scope (signals, memos and tasks made there).
    fn in_app<R>(&self, f: impl FnOnce() -> R) -> R { self.dom.in_scope(ScopeId::APP, f) }
    /// Runs the queued tasks: memos recomputing, effects running.
    fn process(&mut self) { self.dom.process_events(); }
    #[allow(dead_code)]
    fn guard(&self) -> RuntimeGuard { RuntimeGuard::new(self.dom.runtime()) }
}

/// An effect as `use_effect` makes one: a reactive context, and a task
/// running `f` in it at first and whenever it is woken.
fn effect(mut f: impl FnMut() + 'static) {
    let (rc, mut changed) = ReactiveContext::new();
    spawn(async move {
        loop {
            rc.reset_and_run_in(&mut f);
            if changed.next().await.is_none() { break; }
        }
    });
}
