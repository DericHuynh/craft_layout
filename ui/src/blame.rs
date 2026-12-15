//! Panics that name the element: a rule, a template site's compute or an
//! event handler that panics prints which element it was for, as the
//! unwind passes, before the panic reaches the app.
//!
//! A guard on the stack while the app's code runs for an element; only
//! when a panic (not a stop: `craft_planes::panicking`) unwinds through it
//! does it look the element up and print it. Without `std` there is no
//! unwinding to see, and the guard is nothing.

use crate::graph::El;

/// What an element's code was running for, while it runs.
pub(crate) struct Within {
    #[cfg(feature = "std")]
    el: El,
    #[cfg(feature = "std")]
    what: &'static str,
}

impl Within {
    #[inline]
    pub(crate) fn new(el: El, what: &'static str) -> Self {
        #[cfg(not(feature = "std"))]
        let _ = (el, what);
        Within {
            #[cfg(feature = "std")]
            el,
            #[cfg(feature = "std")]
            what,
        }
    }
}

#[cfg(feature = "std")]
impl Drop for Within {
    #[inline]
    fn drop(&mut self) {
        if std::thread::panicking() { report(self.el, self.what) }
    }
}

#[cfg(feature = "std")]
#[cold]
fn report(el: El, what: &'static str) {
    if !craft_planes::panicking() { return }
    // The graph may be lent out where the panic began: then the element
    // is named by its handle alone.
    let named = crate::graph::peek(|graph| graph.describe(el)).unwrap_or_else(|| alloc::format!("{el:?}"));
    std::eprintln!("craft_ui: in the {what} of {named}");
}

#[cfg(feature = "std")]
std::thread_local! {
    /// The element whose handler is running (`Handling`), until a panic
    /// in it is reported.
    static HANDLING: core::cell::Cell<Option<El>> = const { core::cell::Cell::new(None) };
}

/// An element's handler is running. Its code runs in the app's root,
/// which a panic drops (and the element with it) before the unwind gets
/// back here: the root's guard (`Root`) names the element first.
pub(crate) struct Handling {
    #[cfg(feature = "std")]
    outer: Option<El>,
}

impl Handling {
    #[inline]
    pub(crate) fn new(el: El) -> Self {
        #[cfg(not(feature = "std"))]
        { let _ = el; Handling {} }
        #[cfg(feature = "std")]
        Handling { outer: HANDLING.with(|h| h.replace(Some(el))) }
    }
}

#[cfg(feature = "std")]
impl Drop for Handling {
    #[inline]
    fn drop(&mut self) {
        let el = HANDLING.with(|h| h.replace(self.outer));
        if std::thread::panicking() && let Some(el) = el { report(el, "handler") }
    }
}

/// The app's root is lent out: when a panic drops it, the handler running
/// is named first, while its element is there.
pub(crate) struct Root;

#[cfg(feature = "std")]
impl Drop for Root {
    #[inline]
    fn drop(&mut self) {
        if std::thread::panicking() && let Some(el) = HANDLING.with(|h| h.take()) { report(el, "handler") }
    }
}

/// A binding's or a template site's target: the element its value goes
/// to, and what the value is of.
pub(crate) trait Target {
    fn el(&self) -> El;
    const WHAT: &'static str = "rule";
}

impl Target for El {
    fn el(&self) -> El { *self }
}

impl Target for (El, u32) {
    fn el(&self) -> El { self.0 }
    const WHAT: &'static str = "state rule";
}

impl Target for (El, crate::a11y::State) {
    fn el(&self) -> El { self.0 }
    const WHAT: &'static str = "state rule";
}
