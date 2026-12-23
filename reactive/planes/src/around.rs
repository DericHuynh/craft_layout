//! What a context's closures run within, where its host gives them
//! something: the part of [`Fresh`](crate::Fresh)'s type that says what.

use crate::{Cx, Fresh, Mode};

/// What is around a closure where it is made (a UI: the values provided
/// there), and around each of its runs after, whoever asks for one. `()`,
/// the default: nothing kept, nothing done.
#[doc(hidden)]
pub trait Around: Sized + 'static {
    /// What is around now.
    fn here() -> Self;
    /// `f`, a run of an effect's apply, a handler, a task or a cleanup,
    /// within it.
    fn run<R>(&self, f: impl FnOnce() -> R) -> R;
    /// `f`, a run of a rule (or its part for some entries), within it.
    fn rule<'r, 's, 'p, M: Mode, R>(&self, cx: &Cx<M, Fresh<'r, 's, 'p, Self>>, f: impl FnOnce() -> R) -> R;
    /// `f`, run in a scope outside the one running (`enter_outer`), within
    /// nothing: what is around here may go before that scope does.
    fn outside<R>(f: impl FnOnce() -> R) -> R;
}

impl Around for () {
    #[inline(always)]
    fn here() {}
    #[inline(always)]
    fn run<R>(&self, f: impl FnOnce() -> R) -> R { f() }
    #[inline(always)]
    fn rule<'r, 's, 'p, M: Mode, R>(&self, _: &Cx<M, Fresh<'r, 's, 'p, ()>>, f: impl FnOnce() -> R) -> R { f() }
    #[inline(always)]
    fn outside<R>(f: impl FnOnce() -> R) -> R { f() }
}
