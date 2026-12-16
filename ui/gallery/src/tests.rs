//! craft_ui's component tests, run in the page: each is the `#[test]`
//! function itself (copied by `build.rs`), run under [`trace::record`] so
//! the gallery can replay it a step at a time: what it did, where, the
//! frame after, and what it checked.

use alloc::string::String;
use craft_ui::trace;

include!(concat!(env!("OUT_DIR"), "/tests.rs"));

/// One of craft_ui's tests.
pub struct Test {
    /// Its file in `ui/tests/`, without `.rs`.
    pub file: &'static str,
    /// The modules it is in, within the file (`switch`), joined by `::`.
    pub module: &'static str,
    /// Its function's name.
    pub name: &'static str,
    /// Its line in the file.
    pub line: usize,
    /// Its code.
    pub source: &'static str,
    run: fn(),
}

impl Test {
    /// Where it is: `file::module::name`.
    pub fn path(&self) -> String {
        if self.module.is_empty() { alloc::format!("{}::{}", self.file, self.name) } else { alloc::format!("{}::{}::{}", self.file, self.module, self.name) }
    }

    /// Runs it, recording its steps, as on a thread of its own: the app's
    /// settings (theme, locale, reduced motion) at their defaults for it,
    /// and back after (`window::apart`).
    pub fn run(&self) -> trace::Test {
        let test = craft_ui::window::apart(|| trace::record(self.run).1);
        let suite = core::iter::once(self.file).chain(self.module.split("::").filter(|m| !m.is_empty()));
        test.named(self.name).in_suite(suite).at(alloc::format!("ui/tests/{}.rs", self.file), self.line as u32)
    }

    /// Whether `pattern` names it: its path, with `*` for any run of
    /// characters (`kit::switch::*`, `rx_components::*switch*`).
    pub fn matches(&self, pattern: &str) -> bool { glob(pattern, &self.path()) }
}

/// Every test.
pub fn all() -> &'static [Test] { ALL }

/// The tests `patterns` name, in file order.
pub fn named(patterns: &[&str]) -> impl Iterator<Item = &'static Test> {
    let patterns: alloc::vec::Vec<&str> = patterns.to_vec();
    ALL.iter().filter(move |t| patterns.iter().any(|p| t.matches(p)))
}

/// A check a test made (its `assert!`s): recorded, not a stop, while
/// recording; a stop as `std`'s `assert!` is otherwise.
pub(crate) fn held(said: &str, ok: bool, found: impl FnOnce() -> String) {
    if !trace::recording() && !ok { panic!("{said}: {}", found()) }
    trace::check(said, (!ok).then(found));
}

fn glob(pattern: &str, text: &str) -> bool {
    match pattern.split_once('*') {
        None => pattern == text,
        Some((head, tail)) => {
            let Some(rest) = text.strip_prefix(head) else { return false };
            (0..=rest.len()).filter(|&i| rest.is_char_boundary(i)).any(|i| glob(tail, &rest[i..]))
        }
    }
}

/// What the tests use of `std`, for a page built without it.
pub(crate) mod shim {
    pub use alloc::{collections, rc};
    pub use core::{cell, cmp, fmt, iter, mem, ops};

    /// No variables in a page: `FREEZE` and the like are unset.
    pub mod env {
        /// Unset.
        pub fn var(_: &str) -> Result<alloc::string::String, ()> { Err(()) }
    }

    /// The test files' own data, built in (`FILES`); nothing is written.
    pub mod fs {
        use alloc::string::String;
        /// The built-in file whose name ends `path`.
        pub fn read_to_string(path: &str) -> Result<String, ()> {
            super::super::FILES.iter().find(|(name, _)| path.ends_with(name)).map(|(_, text)| String::from(*text)).ok_or(())
        }
        /// Nothing: a page writes no files.
        pub fn write(_: &str, _: impl AsRef<[u8]>) -> Result<(), ()> { Ok(()) }
    }
}
