//! Diagnostics: failures that have no boundary to go to. With `std` they go
//! to stderr; without it they are kept for [`take_warnings`].

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;

crate::local::app_local! {
    static WARNINGS: RefCell<Vec<String>> = RefCell::new(Vec::new());
}

pub(crate) fn warn(message: String) {
    #[cfg(feature = "std")]
    std::eprintln!("craft_ui: {message}");
    WARNINGS.with(|warnings| warnings.borrow_mut().push(message));
}

/// `message`, after where the app's code that caused it is: the caller of
/// a `#[track_caller]` builder.
#[track_caller]
pub(crate) fn warn_here(message: String) {
    let at = core::panic::Location::caller();
    warn(alloc::format!("{}:{}:{}: {message}", at.file(), at.line(), at.column()));
}

/// The diagnostics recorded so far, removing them.
pub fn take_warnings() -> Vec<String> {
    WARNINGS.with(|warnings| core::mem::take(&mut *warnings.borrow_mut()))
}
