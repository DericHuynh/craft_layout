//! Development hot reload. In Linux debug builds, enable `auto-reload`
//! and retain the watcher returned by `hot::automatic!()` for data-only
//! edits. This mode works without a native patch server.
//!
//! Native development hot patches. Enable `hot-reload` and run the app
//! under `dx serve --hot-patch`. Ordinary builds have no devserver or
//! jump table. Only patch compatible function bodies. Restart when changing
//! signatures, captures, stored types, or the layout of suspended futures.
//!
//! Dispatch and invalidation are separate. A patch wakes the existing host.
//! At the next outer flush each context invalidates its cached computations
//! through the normal dirty queue. Inputs and equality cutoffs survive.

/// Run a typed callback before erasing it behind a trait object. Framework
/// adapters can use this at the point where the concrete callback is known.
#[inline(always)]
pub fn call<T, F: FnOnce() -> T>(f: F) -> T {
    #[cfg(all(feature = "hot-reload", debug_assertions, not(target_family = "wasm")))]
    return native::invoke(f);
    #[cfg(not(all(feature = "hot-reload", debug_assertions, not(target_family = "wasm"))))]
    f()
}

#[cfg(all(feature = "auto-reload", debug_assertions, target_os = "linux"))]
mod automatic;
#[cfg(all(feature = "auto-reload", debug_assertions, target_os = "linux"))]
pub use automatic::{AutoWatcher, Edit, StaticNode};
#[cfg(all(feature = "auto-reload", debug_assertions, target_os = "linux"))]
pub(crate) use automatic::Bindings;
#[cfg(all(feature = "hot-reload", debug_assertions, target_os = "linux"))]
mod rules;
#[cfg(all(feature = "hot-reload", debug_assertions, not(target_family = "wasm")))]
mod sites;
#[cfg(all(feature = "hot-reload", debug_assertions, target_os = "linux"))]
pub use rules::{Function, Report, Rule, Watcher};
#[cfg(all(feature = "hot-reload", debug_assertions, not(target_family = "wasm")))]
mod source;
#[cfg(all(
    debug_assertions,
    any(
        all(feature = "hot-reload", not(target_family = "wasm")),
        all(feature = "auto-reload", target_os = "linux"),
    )
))]
#[doc(hidden)]
pub use craft_macros::__craft_source_files;
#[cfg(all(feature = "hot-reload", debug_assertions, not(target_family = "wasm")))]
pub(crate) use sites::Sites;
#[cfg(all(feature = "hot-reload", debug_assertions, not(target_family = "wasm")))]
#[doc(hidden)]
pub use sites::watch as __watch;

/// Install once in the editable binary before mounting any graphs. Compare
/// source snapshots compiled into each patch, even if a newer edit is already
/// on disk. In normal builds the invocation expands to nothing.
#[cfg(all(feature = "hot-reload", debug_assertions, not(target_family = "wasm")))]
#[macro_export]
macro_rules! __craft_watch_sources {
    () => {{
        fn read() -> &'static [(&'static str, &'static str)] {
            $crate::hot::call(|| $crate::hot::__craft_source_files!())
        }
        $crate::hot::__watch(env!("CARGO_MANIFEST_DIR"), read);
    }};
}

#[cfg(not(all(feature = "hot-reload", debug_assertions, not(target_family = "wasm"))))]
#[macro_export]
#[doc(hidden)]
macro_rules! __craft_watch_sources {
    () => {};
}

#[doc(inline)]
pub use crate::__craft_watch_sources as watch_sources;

/// Start watching the editable crate's sources. Keep the returned watcher
/// alive for the duration of the development session.
#[cfg(all(feature = "auto-reload", debug_assertions, target_os = "linux"))]
#[macro_export]
macro_rules! __craft_automatic {
    () => {
        $crate::hot::AutoWatcher::start(
            env!("CARGO_MANIFEST_DIR"),
            $crate::hot::__craft_source_files!(),
        )
    };
}

#[cfg(all(feature = "auto-reload", debug_assertions, target_os = "linux"))]
#[doc(inline)]
pub use crate::__craft_automatic as automatic;

#[cfg(all(
    debug_assertions,
    any(
        all(feature = "hot-reload", not(target_family = "wasm")),
        all(feature = "auto-reload", target_os = "linux"),
    )
))]
pub(crate) use hosts::listen;
#[cfg(all(feature = "auto-reload", debug_assertions, target_os = "linux"))]
use hosts::wake;
#[cfg(all(feature = "hot-reload", debug_assertions, not(target_family = "wasm")))]
pub use native::{Boundary, poll, render_version, request_reload, version};

// A host that enables both backends still receives just one notification.
#[cfg(all(
    debug_assertions,
    any(
        all(feature = "hot-reload", not(target_family = "wasm")),
        all(feature = "auto-reload", target_os = "linux"),
    )
))]
mod hosts {
    use alloc::sync::{Arc, Weak};
    use alloc::vec::Vec;
    use std::sync::Mutex;

    type Notify = dyn Fn() + Send + Sync;
    static LISTENERS: Mutex<Vec<Weak<Notify>>> = Mutex::new(Vec::new());

    pub(crate) fn listen(notify: &Arc<Notify>) {
        let mut listeners = LISTENERS.lock().unwrap();
        listeners.retain(|w| w.strong_count() != 0);
        listeners.push(Arc::downgrade(notify));
    }

    pub(super) fn wake() {
        let hosts: Vec<_> = LISTENERS
            .lock()
            .unwrap()
            .iter()
            .filter_map(Weak::upgrade)
            .collect();
        for notify in hosts {
            notify();
        }
    }
}

#[cfg(all(feature = "hot-reload", debug_assertions, not(target_family = "wasm")))]
mod native {
    pub(super) use super::hosts::wake;
    use alloc::rc::Rc;
    use alloc::sync::Arc;
    use alloc::vec::Vec;
    use core::cell::Cell;
    use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use dioxus_devtools::{
        DevserverMsg,
        subsecond::{self, HotFn, JumpTable},
    };
    use std::sync::{Mutex, Once};

    use super::sites::{self, FULL, REVISION};
    static MANUAL: AtomicU64 = AtomicU64::new(0);
    static REQUESTED: AtomicBool = AtomicBool::new(false);
    static WAITING: AtomicBool = AtomicBool::new(false);
    static PATCHES: Mutex<Vec<JumpTable>> = Mutex::new(Vec::new());

    fn patched() {
        sites::installed();
        wake();
    }

    /// Invalidate cached computations and rebuild reloadable scopes on
    /// the next flush, even if the code addresses are unchanged. This does
    /// not load a library or run user callbacks on the notifying thread.
    pub fn request_reload() {
        // Publish the boundary key at the same safe point as a real patch.
        // An effect's initial pull can run before its builder returns.
        REQUESTED.store(true, Ordering::Release);
        wake();
    }

    /// Last revision that may have changed rendering or structural code.
    /// A graph-only edit reaches the renderer through its normal bindings.
    pub fn render_version() -> u64 {
        version();
        FULL.load(Ordering::Acquire)
    }

    /// Process-wide patch generation, including changes local to the graph.
    pub fn version() -> u64 {
        static START: Once = Once::new();
        START.call_once(|| {
            subsecond::register_handler(Arc::new(patched));
            // Only the local development CLI is trusted to supply native code.
            if !dioxus_cli_config::devserver_raw_addr().is_some_and(|a| a.ip().is_loopback()) {
                return;
            }
            let build = dioxus_cli_config::build_id();
            dioxus_devtools::connect(move |msg| {
                let DevserverMsg::HotReload(msg) = msg else {
                    return;
                };
                if msg.for_pid != Some(std::process::id()) || msg.for_build_id != Some(build) {
                    return;
                }
                if let Some(table) = msg.jump_table {
                    PATCHES.lock().unwrap().push(table);
                    WAITING.store(true, Ordering::Release);
                    wake();
                }
            });
        });
        REVISION.load(Ordering::Acquire)
    }

    /// Install queued patches at a standalone host's frame boundary and
    /// return the resulting revision. A host with a Planes graph should
    /// let `Cx::flush` do this and read [`version`] for its other caches.
    /// Never poll from inside a rule, a transaction or a worker callback.
    pub fn poll() -> u64 {
        if REQUESTED.swap(false, Ordering::AcqRel) {
            MANUAL.fetch_add(1, Ordering::Release);
            sites::publish(None);
        }
        if WAITING.swap(false, Ordering::AcqRel) {
            let pending = core::mem::take(&mut *PATCHES.lock().unwrap());
            for table in pending {
                // SAFETY: Like dx's own devtools integration this trusts the
                // local compiler/CLI to emit ABI-compatible native patches.
                // The endpoint, build id and process id are checked above.
                if let Err(error) = unsafe { subsecond::apply_patch(table) } {
                    std::eprintln!("Craft hot patch failed ({error}). Restart the app.");
                }
            }
        }
        version()
    }

    // Always pass a zero-sized function item to HotFn. Subsecond 0.7
    // interprets a pointer-sized closure as a function pointer. Pass its
    // captures as an argument instead, even for a single borrowed cell.
    fn run<T, F: FnOnce() -> T>(f: F) -> T {
        f()
    }

    pub(super) fn invoke<T, F: FnOnce() -> T>(f: F) -> T {
        HotFn::current(run::<T, F>).call((f,))
    }

    fn address<T, F: FnOnce() -> T>() -> u64 {
        HotFn::current(run::<T, F>).ptr_address().0
    }

    /// A replayable child builder's identity. The parent owns this handle,
    /// so ending the child never ends the subscription that can rebuild it.
    /// The comparison keeps no references to a jump table or user data.
    #[derive(Clone, Default)]
    pub struct Boundary(Rc<Cell<State>>);

    #[derive(Clone, Copy, Default)]
    struct State {
        site: Option<fn() -> u64>,
        address: u64,
        generation: u64,
        checked: u64,
    }

    impl Boundary {
        /// Read this key in a reactive region. Only a changed builder or a
        /// manual reload should replace its local state.
        pub fn key(&self) -> (u64, u64) {
            let mut state = self.0.get();
            // Relinking moves unchanged builders too. A localized rule
            // edit must not remount them on a later, ordinary key change.
            let revision = render_version();
            if revision != state.checked
                && let Some(site) = state.site
            {
                state.checked = revision;
                let current = site();
                if state.address != current {
                    state.generation += 1;
                    state.address = current;
                }
                self.0.set(state);
            }
            (state.generation, MANUAL.load(Ordering::Acquire))
        }

        /// Run the typed builder, retaining just a probe for its next patch.
        pub fn build<T, F: FnOnce() -> T>(&self, f: F) -> T {
            self.0.set(State {
                site: Some(address::<T, F>),
                checked: render_version(),
                address: address::<T, F>(),
                ..self.0.get()
            });
            invoke(f)
        }
    }
}

#[cfg(all(feature = "hot-reload", debug_assertions, not(target_family = "wasm")))]
impl<M: crate::Mode, B: crate::Brand> crate::Cx<M, B> {
    pub(super) fn reload_at_boundary(&mut self) {
        let g = self.g.get_mut();
        // A nested transaction can flush while a scope builder is still
        // on the stack. It must finish mounting before we can replace it.
        if g.depth != 0
            || g.sc.flushing != 0
            || g.sc.building != crate::scope::ROOT
            || !crate::outside(g.running)
        {
            return;
        }
        let version = poll();
        #[cfg(target_os = "linux")]
        let rules = g.code_sites.rules.advance();
        #[cfg(not(target_os = "linux"))]
        let rules = alloc::vec::Vec::<crate::Id>::new();
        let roots = if g.code_version == version {
            if rules.is_empty() {
                return;
            }
            Some(rules)
        } else {
            g.code_sites.affected(g.code_version).map(|mut slots| {
                slots.extend(rules);
                slots
            })
        };
        g.code_version = version;
        if let Some(roots) = roots {
            // Start at edited computations. Dependencies downstream use
            // ordinary CHECK propagation, including lazy and equality stops.
            for slot in roots {
                Self::reload_slot(g, crate::fam_of(slot), crate::slot_of(slot));
            }
        } else {
            // Unknown code, manual reload or a structural change. Keep the
            // conservative path for all synchronous computations.
            for f in 0..g.fams.len() as u32 {
                let family = &g.fams[f as usize];
                // SAFETY: flush has exclusive access and owns the live columns.
                if family.kind == crate::Kind::Retired || !unsafe { (*family.ops).reloadable() } {
                    continue;
                }
                for s in 0..family.readers.len() as u32 {
                    Self::reload_slot(g, f, s);
                }
            }
        }
        self.propagate();
    }
}

#[cfg(all(
    debug_assertions,
    any(
        all(feature = "hot-reload", not(target_family = "wasm")),
        all(feature = "auto-reload", target_os = "linux"),
    )
))]
impl<M: crate::Mode, B: crate::Brand> crate::Cx<M, B> {
    fn reload_slot(g: &mut crate::Graph<M, B>, f: u32, s: u32) {
        let fam = &g.fams[f as usize];
        if fam.marks.get(crate::PRESENT, s)
            && !fam.marks.get(crate::DEAD, s)
            && Self::raise(g, f, s, true)
            && g.fams[f as usize].readers[s as usize] != crate::NONE
        {
            g.work.push(crate::id(f, s));
        }
    }
}
