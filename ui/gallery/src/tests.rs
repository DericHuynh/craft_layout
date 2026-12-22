//! The tests the page runs: craft_ui's component tests (`ui/tests/`) and
//! the stories' own (`tests/cases/`), each the `#[test]` function itself
//! (copied by `build.rs`), run under [`trace::record`] so the gallery can
//! show it a step at a time: what it did, where, the frame after, and what
//! it checked.

use alloc::string::String;
use alloc::vec::Vec;
use craft_ui::trace;

include!(concat!(env!("OUT_DIR"), "/tests.rs"));

/// One test.
pub struct Test {
    /// Its directory in the repository (`ui/tests`, `ui/gallery/tests`).
    pub dir: &'static str,
    /// Its file there, without `.rs` (`kit`, `cases/inputs`).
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

    /// Its name as a sentence: `a_switch_toggles` reads "A switch toggles".
    pub fn title(&self) -> String { sentence(self.name) }

    /// A story's test (`tests/cases/`), not one of craft_ui's.
    pub fn is_case(&self) -> bool { self.file.starts_with("cases/") }

    /// It, as the app offers it ([`trace::offer`]): its file and modules
    /// its suites.
    pub fn offered(&self) -> trace::Offered {
        let suite = core::iter::once(self.file).chain(self.module.split("::").filter(|m| !m.is_empty())).map(String::from).collect();
        trace::Offered { suite, name: String::from(self.name), file: Some((alloc::format!("{}/{}.rs", self.dir, self.file), self.line as u32)), test: self.run }
    }

    /// Runs it, recording its steps, as on a thread of its own: the app's
    /// settings (theme, locale, reduced motion) at their defaults for it,
    /// and back after (`window::apart`).
    pub fn run(&self) -> trace::Test { self.offered().run() }

    /// Whether `pattern` names it: its path, with `*` for any run of
    /// characters (`kit::switch::*`, `rx_components::*switch*`).
    pub fn matches(&self, pattern: &str) -> bool { glob(pattern, &self.path()) }
}

/// `snake_case` as a sentence: spaces, the first letter capital.
pub fn sentence(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for (i, c) in name.trim_start_matches("n_").chars().enumerate() {
        out.push(match c { '_' => ' ', c if i == 0 => c.to_ascii_uppercase(), c => c });
    }
    out
}

/// Every test, as the app offers them to the script protocol.
pub fn offered() -> Vec<trace::Offered> { ALL.iter().map(Test::offered).collect() }

/// Every test.
pub fn all() -> &'static [Test] { ALL }

/// The tests `patterns` name, in file order.
pub fn named(patterns: &[&str]) -> impl Iterator<Item = &'static Test> {
    let patterns: alloc::vec::Vec<&str> = patterns.to_vec();
    ALL.iter().filter(move |t| patterns.iter().any(|p| t.matches(p)))
}

/// A check a test made (its `assert!`s): recorded, not a stop, while
/// recording; a stop as `std`'s `assert!` is otherwise.
#[cfg(feature = "component-tests")]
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
#[cfg(feature = "component-tests")]
pub(crate) mod shim {
    pub use alloc::{collections, rc};
    pub use core::cell;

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
