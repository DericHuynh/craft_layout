//! The grammars that ship: JSON and Rust, each with its highlight query.

pub mod json;
pub mod rust;

/// A compiled language, built once per process with `std` (each call
/// otherwise).
macro_rules! cached {
    ($grammar:path) => {{
        #[cfg(feature = "std")]
        {
            static LANG: std::sync::OnceLock<alloc::sync::Arc<$crate::Language>> = std::sync::OnceLock::new();
            LANG.get_or_init(|| alloc::sync::Arc::new($grammar().build().expect("the grammar compiles"))).clone()
        }
        #[cfg(not(feature = "std"))]
        {
            alloc::sync::Arc::new($grammar().build().expect("the grammar compiles"))
        }
    }};
}
pub(crate) use cached;
