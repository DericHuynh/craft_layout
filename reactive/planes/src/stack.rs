//! Room for long chains read for the first time. A rule reads a cell that
//! has not run by running it, inside its own run: a chain of cells none of
//! which has run (a list's tail first, each key of a recursive family the
//! next one's) is as many nested calls. Where the thread's stack is nearly
//! spent, the run goes on in a new piece of stack, freed when it returns.
//!
//! Later updates do not nest (`Cx::check_in` is a loop, and each cell's
//! sources are up to date before it runs).

/// Left for a rule and what it calls before the next cell it reads.
#[cfg(all(feature = "std", not(target_family = "wasm")))]
const LEFT: usize = 128 << 10;
/// A new piece of stack. (Memory is used as the stack reaches it.)
#[cfg(all(feature = "std", not(target_family = "wasm")))]
const PIECE: usize = 4 << 20;

/// Runs `f`, on more stack if little is left. Unwinding passes through.
#[inline(always)]
pub(crate) fn deep<R>(f: impl FnOnce() -> R) -> R {
    #[cfg(all(feature = "std", not(target_family = "wasm")))]
    { stacker::maybe_grow(LEFT, PIECE, f) }
    #[cfg(not(all(feature = "std", not(target_family = "wasm"))))]
    { f() }
}
