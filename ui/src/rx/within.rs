//! Component state passed down to shorter-lived views.
use super::Ui;
pub use craft_macros::Within;

// Keep the family separate from the outlives bound on the conversion.
// Otherwise for<'c> Fn(..., S::Scoped<'c>) would require a 'static S.
#[doc(hidden)]
pub trait ScopeFamily {
    type Scoped<'c>;
}

/// Component state, narrowed to a child scope. Derive on a struct with
/// one lifetime. Fields like `Input<'b, T>` and nested state use their
/// `within()`; references and ordinary values move as-is. Mark other
/// covariant fields with `#[within(skip)]` to move them directly.
///
/// ```
/// use craft_ui::prelude::*;
/// #[derive(Clone, Copy, Within)]
/// struct Editor<'b> { title: Input<'b, String>, visible: Input<'b, bool> }
/// impl<'b> Editor<'b> {
///     fn sidebar(self, _cx: &mut Ui<'b>) -> View<'b> {
///         text_of(move |cx| &cx[self.title]).into()
///     }
///     fn content(self, _cx: &mut Ui<'b>) -> View<'b> {
///         show(move |cx| cx[self.visible])
///             .then_with(self, |cx, this| this.sidebar(cx)).into()
///     }
/// }
/// ```
///
/// A child cannot lend its cells to the parent:
/// ```compile_fail
/// use craft_ui::prelude::*;
/// #[derive(Within)]
/// struct Editor<'b>(Input<'b, bool>);
/// fn escape<'parent, 'child>(child: Editor<'child>) -> Editor<'parent> {
///     child.within()
/// }
/// ```
pub trait Within: ScopeFamily + Sized {
    /// Reuse the same cells in a shorter scope. No allocation or new subscriptions.
    fn within<'c>(self) -> Self::Scoped<'c> where Self: 'c;

    /// Pass this state to a builder in an existing scope, e.g.
    /// `self.scoped(cx, |cx, this| this.toolbar(cx))`.
    fn scoped<'c, R>(self, cx: &mut Ui<'c>, build: impl FnOnce(&mut Ui<'c>, Self::Scoped<'c>) -> R) -> R
    where Self: 'c {
        build(cx, self.within())
    }
}
