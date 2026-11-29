//! Diagnostics: failures that have no boundary to go to. With `std` they go
//! to stderr; without it they are kept for [`take_warnings`].

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;

crate::local::ui_local! {
    static WARNINGS: RefCell<Vec<String>> = RefCell::new(Vec::new());
}

pub(crate) fn warn(message: String) {
    #[cfg(feature = "std")]
    std::eprintln!("craft_ui: {message}");
    WARNINGS.with(|warnings| warnings.borrow_mut().push(message));
}

/// The diagnostics recorded so far, removing them.
pub fn take_warnings() -> Vec<String> {
    WARNINGS.with(|warnings| core::mem::take(&mut *warnings.borrow_mut()))
}
