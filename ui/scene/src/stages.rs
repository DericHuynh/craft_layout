//! Wall time per named stage, for finding which stages of a frame run on
//! one thread (`craft_ui::debug::set_stages`). Off, a span costs one
//! thread-local read.

#[cfg(feature = "parallel")]
mod imp {
    use std::cell::{Cell, RefCell};
    use std::time::Instant;
    use std::vec::Vec;

    std::thread_local! {
        static ON: Cell<bool> = const { Cell::new(false) };
        static TOTALS: RefCell<Vec<(&'static str, f64, u64)>> = const { RefCell::new(Vec::new()) };
    }

    /// Times its scope under `name` while stages are on.
    pub struct Span(Option<(&'static str, Instant)>);

    #[inline]
    pub fn span(name: &'static str) -> Span {
        Span(if ON.with(Cell::get) { Some((name, Instant::now())) } else { None })
    }

    impl Drop for Span {
        fn drop(&mut self) {
            if let Some((name, at)) = self.0.take() {
                add(name, at.elapsed().as_secs_f64() * 1e3);
            }
        }
    }

    /// Adds `ms` (or a count) to `name`'s total, while stages are on.
    pub fn add(name: &'static str, ms: f64) {
        if !ON.with(Cell::get) { return; }
        TOTALS.with(|t| {
            let mut t = t.borrow_mut();
            match t.iter_mut().find(|e| e.0 == name) {
                Some(e) => { e.1 += ms; e.2 += 1; }
                None => t.push((name, ms, 1)),
            }
        });
    }

    /// Turns stage timing on or off for this thread.
    pub fn set_stages(on: bool) { ON.with(|o| o.set(on)); craft_flat::engine::timing::ON.store(on, core::sync::atomic::Ordering::Relaxed); }

    /// This thread's totals since the last take: name, ms, spans.
    pub fn take_stages() -> Vec<(&'static str, f64, u64)> {
        let mut v = TOTALS.with(|t| core::mem::take(&mut *t.borrow_mut()));
        // Levels craft_flat split over threads since the last take.
        let split = craft_flat::engine::SPLIT_LEVELS.swap(0, core::sync::atomic::Ordering::Relaxed);
        if split > 0 { v.push(("flat.split_levels", split as f64, 1)); }
        let missed = craft_flat::engine::SPLIT_MISSES.swap(0, core::sync::atomic::Ordering::Relaxed);
        if missed > 0 { v.push(("flat.split_misses", missed as f64, 1)); }
        for (k, name) in craft_flat::engine::timing::NAMES.iter().enumerate() {
            let ns = craft_flat::engine::timing::NS[k].swap(0, core::sync::atomic::Ordering::Relaxed);
            if ns > 0 { v.push((name, ns as f64 / 1e6, 1)); }
        }
        v
    }
}

#[cfg(feature = "parallel")]
pub use imp::{Span, add, set_stages, span, take_stages};

#[cfg(not(feature = "parallel"))]
mod imp {
    pub struct Span;
    #[inline]
    pub fn span(_: &'static str) -> Span { Span }
}
#[cfg(not(feature = "parallel"))]
pub use imp::{Span, span};
