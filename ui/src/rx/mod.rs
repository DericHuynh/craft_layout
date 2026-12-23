//! craft_ui on craft_planes (`docs/history/REACTIVE.md`, R2–R3): the new component API,
//! mounted into the same element graph as the old one while the migration
//! runs.
//!
//! A component is a function of its scope's context that returns a view:
//!
//! ```
//! use craft_ui::prelude::*;
//! #[messages] enum Msg { #[text("+")] Add }
//! #[view]
//! fn counter(cx: &mut Ui) {
//!     let count = cx.input(0);
//!     div().child(text(move |cx| Text::data(cx[count].to_string())))
//!         .child(craft_ui::rx::button().child(Msg::Add).on(Click, move |cx, _| cx[count] += 1))
//! }
//! let _ = Harness::rx(200.0, 100.0, counter);
//! ```
//!
//! What a component makes lives in its scope ([`Scope`](crate::rx::Scope)):
//! a `show` branch or a list row is a child scope, freed when it goes.
//! Handlers and effects get [`Ctx`](crate::rx::Ctx), which may write; they re-enter their
//! scope with [`enter`](crate::rx::enter) to start work it owns.
//!
//! # Memory
//!
//! The graph keeps pointers to handlers in a scope, as with the old
//! runtime (`reactive::attach`). Each scope removes its elements in its
//! cleanup, before its memory goes; and the root is pinned while the old
//! runtime's `Hold` is (an event dispatch), so a handler that disposes a
//! scope frees it only once the dispatch has finished with the graph's
//! pointers.

/// The kit's components on the new API.
/// Implements [`Control`](components::Control) (and [`Disable`](components::Disable),
/// [`Labeled`](components::Labeled), [`Described`](components::Described),
/// [`Changes`](components::Changes)) for components, by where each keeps
/// its id (and its disabled rule, label, description, value).
macro_rules! controls {
    (@key ([$($g:tt)*] $ty:ty), id, $($f:tt).+) => {
        impl<$($g)*> $crate::rx::components::Control for $ty {
            #[inline]
            fn id_slot(&mut self) -> &mut Option<$crate::name::NameId> { &mut self.$($f).+ }
        }
    };
    (@key ([$($g:tt)*] $ty:ty), disabled, $($f:tt).+) => {
        impl<$($g)*> $crate::rx::components::Disable<'b> for $ty {
            #[inline]
            fn disabled_slot(&mut self) -> &mut Option<$crate::rx::components::Prop<'b, bool>> { &mut self.$($f).+ }
        }
    };
    (@key ([$($g:tt)*] $ty:ty), label, $($f:tt).+) => {
        impl<$($g)*> $crate::rx::components::Labeled for $ty {
            #[inline]
            fn label_slot(&mut self) -> &mut Option<$crate::rx::Text> { &mut self.$($f).+ }
        }
    };
    (@key ([$($g:tt)*] $ty:ty), size, $($f:tt).+) => {
        impl<$($g)*> $crate::rx::components::Sizes for $ty {
            #[inline]
            fn size_slot(&mut self) -> &mut Option<$crate::components::Size> { &mut self.$($f).+ }
        }
    };
    (@key ([$($g:tt)*] $ty:ty), description, $($f:tt).+) => {
        impl<$($g)*> $crate::rx::components::Described for $ty {
            #[inline]
            fn description_slot(&mut self) -> &mut Option<$crate::rx::Text> { &mut self.$($f).+ }
        }
    };
    // Only callbacks, bindings and disabled rules need to name the scope.
    // Keep both impl headers together while walking the component's slots.
    (@one $scoped:tt $plain:tt => reports($event:ty): $($f:tt).+ $(; $($rest:tt)*)?) => {
        controls!(@reports $scoped, $event, $($f).+);
        $(controls!(@one $scoped $plain => $($rest)*);)?
    };
    (@reports ([$($g:tt)*] $ty:ty), $event:ty, $($f:tt).+) => {
        impl<$($g)*> $crate::rx::components::ReportsChanges<'b> for $ty {
            type Change = $event;
            fn change_slot(&mut self) -> &mut Option<alloc::boxed::Box<dyn Fn(&mut $crate::rx::Ui<'b>, &$event) + 'b>> {
                &mut self.$($f).+
            }
        }
    };
    (@one $scoped:tt $plain:tt => value($vt:ty): $($f:tt).+ $(; $($rest:tt)*)?) => {
        controls!(@value $scoped, $vt, $($f).+);
        $(controls!(@one $scoped $plain => $($rest)*);)?
    };
    (@value ([$($g:tt)*] $ty:ty), $vt:ty, $($f:tt).+) => {
        impl<$($g)*> $crate::rx::components::Changes<'b> for $ty {
            type Value = $vt;
            #[inline]
            fn value_slot(&mut self) -> &mut $crate::rx::components::Binding<'b, $vt> { &mut self.$($f).+ }
        }
    };
    (@one $scoped:tt $plain:tt => disabled: $($f:tt).+ $(; $($rest:tt)*)?) => {
        controls!(@key $scoped, disabled, $($f).+);
        $(controls!(@one $scoped $plain => $($rest)*);)?
    };
    (@one $scoped:tt $plain:tt => $key:ident: $($f:tt).+ $(; $($rest:tt)*)?) => {
        controls!(@key $plain, $key, $($f).+);
        $(controls!(@one $scoped $plain => $($rest)*);)?
    };
    (@component owned $ty:ident => $($slots:tt)*) => {
        controls!(@one () ([] $ty) => $($slots)*);
    };
    (@component $([$($g:tt)*])? $ty:ident $(<$($arg:ident),+>)? => $($slots:tt)*) => {
        controls!(@one (['b $(, $($g)*)?] $ty<'b $($(, $arg)+)?>)
                       ([$($($g)*)?] $ty<'_ $($(, $arg)+)?>) => $($slots)*);
    };
    ($({ $($component:tt)* })*) => {
        $(controls!(@component $($component)*);)*
    };
}

mod root;
#[doc(hidden)]
#[cfg(all(feature = "auto-reload", debug_assertions, target_os = "linux"))]
pub mod automatic;
pub mod access;
pub use access::access;
pub(crate) mod env;
mod capabilities;
pub use capabilities::*;

macro_rules! capabilities {
    ($([$($gen:tt)*])? $ty:ident $(<$($arg:ident),+>)?, $($field:tt).+ => $($cap:ident),*) => {
        capabilities!(@target ['b $(, $($gen)*)?] $ty<'b $($(, $arg)+)?>, $($field).+ => $($cap),*);
    };
    (@target [$($gen:tt)*] $ty:ty, $($field:tt).+ => $($cap:ident),*) => {
        impl<$($gen)*> crate::rx::CapabilityTarget<'b> for $ty {
            fn capabilities_mut(&mut self) -> &mut crate::rx::Capabilities<'b> { &mut self.$($field).+ }
        }
        capabilities!(@each [$($gen)*] $ty, $($cap),*);
    };
    (@each $gen:tt $ty:ty, $($cap:ident),*) => { $(capabilities!(@impl $gen $ty, $cap);)* };
    (@impl [$($gen:tt)*] $ty:ty, Scrollable) => {
        impl<$($gen)*> crate::rx::Scrollable<'b> for $ty {
            fn scroll_handle(mut self, handle: crate::rx::ScrollHandle<'b>) -> Self {
                crate::rx::CapabilityTarget::capabilities_mut(&mut self).set_scroll_handle(handle);
                self
            }
        }
    };
    (@impl [$($gen:tt)*] $ty:ty, $cap:ident) => {
        impl<$($gen)*> crate::rx::$cap<'b> for $ty {}
    };
}
// Lifetime-independent metadata can be applied again each time an
// overlay opens, without retaining a handle from the previous mount.
macro_rules! accessible {
    (owned $ty:ident, $($field:tt).+) => {
        accessible!(@impl [] $ty, '_, $($field).+);
    };
    ($([$($gen:tt)*])? $ty:ident $(<$($arg:ident),+>)?, $($field:tt).+) => {
        accessible!(@impl ['b $(, $($gen)*)?] $ty<'b $($(, $arg)+)?>, 'b, $($field).+);
    };
    (@impl [$($gen:tt)*] $ty:ty, $scope:lifetime, $($field:tt).+) => {
        impl<$($gen)*> crate::rx::Accessible<$scope> for $ty {
            fn accessibility_label(mut self, text: impl Into<crate::rx::Text>) -> Self {
                self.$($field).+.edit().label = Some(text.into());
                self
            }
            fn accessibility_description(mut self, text: impl Into<crate::rx::Text>) -> Self {
                self.$($field).+.edit().description = Some(text.into());
                self
            }
        }
    };
}
mod element;
pub(crate) mod words;
mod on;
mod place;
pub use place::At;
mod bound;
pub use bound::{Outer, Place, PlaceMut};
pub use on::{AppEvent, Click, Dismiss, Drag, DragCancel, Dropped, Submit, Focus, FocusWithin, Hover, KeyDown, Listen, MouseDown, MouseMove, MouseUp, On, Typed, Wheel, listen};
pub use words::{ItemText, Span, Text, span};
mod actions;
mod context;
pub(crate) mod regions;
mod for_each;
pub use for_each::{ForEach, ForEachIn, VirtualIn, for_each, for_each_in};
mod lists;
mod shared;
mod mount;
mod template;
pub mod holes;
pub use template::{Item, Template};
pub(crate) use template::{InRow, Row as TemplateRow};
mod bind;
pub(crate) mod layout;
pub use layout::CaretPlaces;
pub(crate) use layout::{new_frame, sync_layout};
pub use root::*;
pub use element::*;
pub use actions::{ActionBuilder, Authorized, NamedAction, action};
pub(crate) use actions::{enabled, enabled_now, authorized_handler};
pub use context::*;
pub use regions::*;
pub use craft_macros::view;

/// Identity projection used by the generated conditional trait bounds.
/// It deliberately never appears in a state field's actual type.
#[doc(hidden)]
pub trait __ViewField<'scope> {
    type Value: ?Sized;
}
impl<T: ?Sized> __ViewField<'_> for T {
    type Value = T;
}
pub use lists::*;
pub use shared::Shared;
pub(crate) use shared::pull as pull_shared;
use mount::*;

pub mod components;
/// The collection core the list-like components share: outline and selection.
pub mod collection;
/// The text field on the new API.
pub(crate) mod text_input;
pub(crate) mod editor_storage;
pub(crate) mod editor_viewport;
pub(crate) mod virtual_list;
pub(crate) mod switch;
pub use switch::{Switch, SwitchItem, switch};

pub use virtual_list::{Align, KeyedVirtualList, ListHandle, Tops, top};
mod async_items;
mod work;
pub use work::{Live, ResourcePolicy, Mutation, TaskHandle, ActionHandle, staged, try_staged};
pub use craft_planes::{Cancellation, Stream};
pub use async_items::{AsyncItems, Page};
pub mod drag;
pub use drag::DragPreview;

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::graph::{self, Command, El};
use crate::graph::ElementText;
use crate::style::{NodeKind, Style, StyleRefinement, Styled};
use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use core::cell::RefCell;
use alloc::rc::Rc;
use craft_planes::{Cx, Fresh, Local};
/// `Model` is the trait and its derive: `#[derive(Model)]` on a struct.
pub use craft_planes::{Lens, Model, lens};

/// The field handles returned by `cx.model(value)` or `cx.cells_of(table, &key)`.
/// Use this name when passing a model between views. For a nested model,
/// the optional third argument is the type of the root model.
pub type ModelHandle<'b, T, Root = T> = <T as Model>::Cells<Root, Brand<'b>>;
/// A short spelling of [`ModelHandle`]. Inside a `#[view]` signature,
/// `Bind<T>` also accepts a nested model, borrowing it for the view.
pub type Bind<'b, T, Root = T> = ModelHandle<'b, T, Root>;

impl<'b> Ui<'b> {
    /// Create a model and keep its handles in the current scope. Capturing
    /// this reference in many handlers copies one pointer, even for a large
    /// model. For a small model, use `cx.model(value)` directly.
    pub fn model_ref<T: Model>(&mut self, value: T) -> &'b ModelHandle<'b, T> {
        let handles = self.model(value);
        self.alloc(handles)
    }
}

/// The brand of scope `'b`'s handles: they work in `'b` and the scopes
/// inside it, and cannot outlive it (a compile error, not a stale read).
pub type Brand<'b> = SubBrand<'b, 'b>;
/// The same under a parent of lifetime `'p`. Its closures run within what
/// was provided where they were made (`Made`).
pub(crate) type SubBrand<'b, 'p> = Fresh<'static, 'b, 'p, Made>;
/// The context of scope `'b`: what its rules read through, and its
/// handlers and effects write through. A window's cells stay in it; what
/// windows share is a [`Shared`] store.
///
/// ```compile_fail
/// use craft_ui::prelude::*;
/// let _ = Harness::rx(9.0, 9.0, |cx| {
///     let _of_any_window: Input<'static, u32> = cx.at_root(|cx| cx.input(0));
///     text(|_| Text::data("")).into()
/// });
/// ```
pub type Ctx<'b> = Cx<Local, Brand<'b>>;
/// The cell handles components keep and pass around: ids (`Copy`), of
/// the scope that made them. The scope lifetime is covariant: an ordinary
/// struct of handles and references can be passed to shorter-lived views.
pub type Input<'b, T> = craft_planes::Input<T, Brand<'b>, ()>;
/// A cell computed from other cells, kept until what it reads changes.
pub type Derived<'b, T> = craft_planes::Derived<T, Brand<'b>, ()>;
/// A collection: a cell per key, which you write.
pub type Keyed<'b, K, V> = craft_planes::Keyed<K, V, Brand<'b>, ()>;
/// A collection a rule writes (`project`, a chain's `collect`).
pub type Projection<'b, K, V> = craft_planes::Projection<K, V, Brand<'b>, ()>;
/// A cell's family by key.
pub type Family<'b, K, V> = craft_planes::Family<K, V, Brand<'b>, ()>;
/// A derived cell that may be written.
pub type Writable<'b, T> = craft_planes::Writable<T, Brand<'b>, ()>;
/// A chain over a collection's entries.
pub type Chain<'b, K, V, S = craft_planes::Same> = craft_planes::Chain<K, V, S, Brand<'b>, Local>;
/// A value that shows its source, or what an action wrote to it while the action runs ([`Ui::optimistic`]).
pub type Optimistic<'b, T> = craft_planes::Optimistic<T, Brand<'b>, ()>;
/// Which key is chosen, read per key ([`Ui::which`]).
pub type Which<'b, K> = craft_planes::Which<K, Brand<'b>, ()>;
/// A scope (`this`): to re-enter it from its handlers and effects.
pub type Scope<'b> = craft_planes::Scope<Brand<'b>>;
/// Where a component is, for [`enter`]: its scope, or the root. Only the
/// component gives it ([`Ui::this`]), so what is made in it holds nothing
/// that ends before it does; and it runs with the values provided there,
/// which this keeps too (`None`: none).
#[derive(Clone, Copy)]
pub struct Owner<'b> { scope: Option<Scope<'b>>, contexts: Option<&'b Contexts> }

crate::local::window_local! {
    /// The last owner given: asked for again there (by a handler, each time
    /// it runs), it is given again, and its values are kept once.
    static OWNER: core::cell::Cell<Option<Owner<'static>>> = core::cell::Cell::new(None);
}

impl Owner<'_> {
    /// `f` with the values provided where it is.
    fn within<R>(self, f: impl FnOnce() -> R) -> R {
        match self.contexts {
            Some(contexts) => with_captured(contexts, f),
            None => with_none(f),
        }
    }
}
/// A child scope (`show`'s branch, a list's row): to end it.
pub type Child<'b> = craft_planes::Child<Brand<'b>>;
/// A handler's id: kept by the element graph and called from the root
/// (stale once its scope ends: then it does nothing).
pub type HandlerId<E> = craft_planes::Handler<E, Brand<'static>>;

/// A handle of scope `'b` as the root's, to keep where no lifetime can
/// follow it (a window-local list, a context value).
///
/// # Safety
///
/// It is read only while its scope lives: the keeper drops it in the
/// scope's cleanup, or reads it only from below the scope.
pub(crate) unsafe fn erase<H: Copy, S: Copy>(h: H) -> S {
    const { assert!(core::mem::size_of::<H>() == core::mem::size_of::<S>()) };
    // SAFETY: `H` and `S` are one handle type, its brand's lifetimes
    // apart (a brand is a marker; the handle is an id).
    unsafe { core::mem::transmute_copy(&h) }
}

/// A handler kept past its scope's brand (`HandlerId`), called again from
/// a context of scope `'b`.
pub(crate) fn local<'b, E>(h: HandlerId<E>) -> craft_planes::Handler<E, Brand<'b>> {
    // SAFETY: a handler is an id; a stale one does nothing when called.
    unsafe { erase(h) }
}

/// A handle of an enclosing scope, taken as one of scope `'b` (`within`):
/// what reading it in `'b` allows already, as a type.
pub trait In<'b, H> {
    /// This handle, as one of scope `'b`.
    fn within(self) -> H;
}

macro_rules! within {
    ($($name:ident<$($t:ident),*>),*) => {$(
        impl<'s: 'b, 'b, $($t),*> In<'b, craft_planes::$name<$($t,)* Brand<'b>>> for craft_planes::$name<$($t,)* Brand<'s>> {
            #[inline(always)]
            fn within(self) -> craft_planes::$name<$($t,)* Brand<'b>> { self.within() }
        }
    )*};
}
within!(Input<T>, Derived<T>, Keyed<K, V>, Optimistic<T>, Writable<T>, Family<K, V>, Projection<K, V>);

/// A component's context: its scope's, `'b` its lifetime.
#[repr(transparent)]
pub struct Ui<'b>(Ctx<'b>);

/// A child scope's context while it builds, under a parent of lifetime
/// `'p`; it is a [`Ui`] for the components it calls.
#[repr(transparent)]
pub struct Sub<'b, 'p>(Cx<Local, SubBrand<'b, 'p>>);

/// A component's context is its scope's: its creators (`input`, `derive`,
/// `keyed`, `family`, the collection chains' consumers, ...), reads,
/// writes and operations (`insert`, `reload`). What any of them keeps to
/// run later (a rule, a handler, a task, a cleanup) runs with the values
/// provided where it was made ([`env`](crate::env)); `Ui`'s own methods
/// give theirs a `Ui`.
impl<'b> core::ops::Deref for Ui<'b> {
    type Target = Ctx<'b>;
    fn deref(&self) -> &Ctx<'b> { &self.0 }
}

impl<'b> core::ops::DerefMut for Ui<'b> {
    fn deref_mut(&mut self) -> &mut Ctx<'b> { &mut self.0 }
}

impl<'b> core::ops::Deref for Sub<'b, '_> {
    type Target = Ui<'b>;
    fn deref(&self) -> &Ui<'b> { ui_ref(self.0.flat_ref()) }
}

impl<'b> core::ops::DerefMut for Sub<'b, '_> {
    fn deref_mut(&mut self) -> &mut Ui<'b> { ui(self.0.flat()) }
}

/// A scope's context as its `Ui`.
fn ui<'a, 'b>(cx: &'a mut Ctx<'b>) -> &'a mut Ui<'b> {
    // SAFETY: `Ui` is `repr(transparent)` over `Ctx`.
    unsafe { &mut *(cx as *mut Ctx<'b> as *mut Ui<'b>) }
}

fn ui_ref<'a, 'b>(cx: &'a Ctx<'b>) -> &'a Ui<'b> {
    // SAFETY: as `ui`.
    unsafe { &*(cx as *const Ctx<'b> as *const Ui<'b>) }
}

/// A context as one under an enclosing scope `'b` ([`Sub`]): what a
/// callback a component of `'b` keeps (`dyn for<'x> Fn(&mut Sub<'x, 'b>)`,
/// [`callback`]) runs with, so it reads `'b`'s handles in it.
pub trait Nested<'c> {
    /// This context, as one under the enclosing scope `'b`.
    fn nested<'b>(&mut self) -> &mut Sub<'c, 'b> where 'b: 'c;
}
impl<'c> Nested<'c> for Ctx<'c> {
    fn nested<'b>(&mut self) -> &mut Sub<'c, 'b> where 'b: 'c {
        // SAFETY: `Sub` is `repr(transparent)` over the context, and a
        // brand's last lifetime only bounds its scope's (`'b: 'c`).
        unsafe { &mut *(self as *mut Self as *mut Sub<'c, 'b>) }
    }
}

/// A context of scope `'c` read as one of an enclosing scope `'b`'s: for
/// a rule `'b` keeps (`dyn Fn(&Ctx<'b>) -> T`) run from inside it. To read
/// alone: the scope being built is still `'c`'s, and gives no name here.
///
/// ```compile_fail
/// use craft_ui::prelude::*;
/// use craft_ui::rx::{Row, outer, show};
/// let _ = Harness::rx(9.0, 9.0, |cx| {
///     let on = cx.input(true);
///     column().child(show(move |cx| cx[on]).then(move |Row { cx, .. }| {
///         let _ = outer(&***cx).this();
///         text(|_| Text::data("shown")).into()
///     })).into()
/// });
/// ```
pub fn outer<'a, 'b: 'c, 'c>(cx: &'a Ctx<'c>) -> &'a Ctx<'b> {
    // SAFETY: shared, the context only reads; `'b`'s handles hold in `'c`.
    unsafe { &*(cx as *const Ctx<'c> as *const Ctx<'b>) }
}

/// A callback of scope `'o`'s, run from any scope inside it (`Ui::under`):
/// gives the closure its signature.
/// A kept [`callback`] of scope `'o`'s.
pub type Callback<'a, 'o> = &'a dyn for<'x> Fn(&mut Sub<'x, 'o>);
/// A kept [`callback_with`] of scope `'o`'s.
pub type CallbackWith<'a, 'o, A> = &'a dyn for<'x> Fn(&mut Sub<'x, 'o>, A);
/// A callback of scope `'o`'s, to keep and run from any scope inside it ([`Callback`]).
pub fn callback<'o, F: for<'x> Fn(&mut Sub<'x, 'o>)>(f: F) -> F { f }
/// As [`callback`], with an argument.
pub fn callback_with<'o, A, F: for<'x> Fn(&mut Sub<'x, 'o>, A)>(f: F) -> F { f }

/// A child scope's build (`Cx::scope`, `scope_in`) as its `Ui`.
fn sub<'a, 'c>(cx: &'a mut Cx<Local, SubBrand<'c, '_>>) -> &'a mut Ui<'c> { ui(cx.flat()) }

impl<'b> Ui<'b> {
    /// `f` as a read of this scope's: gives a closure that reads cells
    /// (`|cx| cx[a] + cx[b]`) this scope's context type, for a rule kept
    /// in a local and used by several of the scope's elements.
    #[inline(always)]
    pub fn reader<T, F: Fn(&Ctx<'b>) -> T>(&self, f: F) -> F { f }
    /// [`reader`](Self::reader), for a read that takes arguments.
    #[inline(always)]
    pub fn reader_with<A, T, F: Fn(&Ctx<'b>, A) -> T>(&self, f: F) -> F { f }
    /// [`Ctx::alloc`] for the view layer's own values, a destructor or not:
    /// a closure the app gave, the state it works on. The scope drops them
    /// before its other values, the last made first, so a value such a
    /// closure holds may read those as it goes. Ours are read with a
    /// context, which a destructor has not; those that are not go by
    /// [`alloc_state`](Self::alloc_state), or are made before the app's code
    /// runs in the scope (a row's entry).
    pub(crate) fn alloc<X: 'b>(&mut self, value: X) -> &'b X {
        // SAFETY: as above.
        unsafe { self.0.__alloc_first(value) }
    }
    /// [`alloc`](Self::alloc) for state the app can read without a context
    /// (`for_each_in(selection)`), so in a destructor too: it goes after
    /// every closure the app gave.
    ///
    /// # Safety
    ///
    /// Its destructor reads nothing it borrows: it holds handles,
    /// references and `'static` values, no closure.
    pub(crate) unsafe fn alloc_state<X: 'b>(&mut self, value: X) -> &'b X {
        // SAFETY: the caller's.
        unsafe { self.0.__alloc_state(value) }
    }
    /// A computation. With std a future is tracked across polls as well
    /// as during construction. Use `latest` for an explicit first read.
    #[track_caller]
    pub fn derive<Mk, R: craft_planes::Value<Mk> + 'b>(&mut self, f: impl Fn(&Ctx<'b>) -> R + 'b) -> R::Cell<Brand<'b>>
    where R::Out: 'b { self.0.derive(f) }
    /// This component's place, for [`enter`]: to make things in it again
    /// from a handler or an effect.
    pub fn this(&mut self) -> Owner<'b> {
        let (scope, contexts) = (self.0.this(), captured());
        // Nothing is made in a scope that has ended (this is its cleanup).
        if contexts.is_empty() || scope.is_some_and(|s| !self.0.is_live(s)) { return Owner { scope, contexts: None }; }
        // SAFETY: read below only where it is of this scope, alive.
        let last: Option<Owner<'b>> = unsafe { erase(OWNER.with(|o| o.get())) };
        if let Some(last) = last && last.scope == scope && last.contexts.is_some_and(|c| Rc::ptr_eq(c, &contexts)) { return last; }
        let this = Owner { scope, contexts: Some(self.alloc(contexts)) };
        // SAFETY: as above.
        OWNER.with(|o| o.set(unsafe { erase(Some(this)) }));
        this
    }
    /// A derived cell whose rule edits its value in place
    /// ([`Ctx::derive_in_place`]).
    #[track_caller]
    pub fn derive_in_place<T: Clone + 'b>(&mut self, init: T, f: impl Fn(&Ctx<'b>, &mut T) -> bool + 'b) -> Derived<'b, T> {
        self.0.derive_in_place(init, f)
    }
    /// A derived cell that can also be written: the write stands until what
    /// `f` read changes ([`Ctx::writable`]).
    #[track_caller]
    pub fn writable<T: PartialEq + 'b>(&mut self, f: impl Fn(&Ctx<'b>) -> T + 'b) -> Writable<'b, T> { self.0.writable(f) }
    /// A derived cell per key, made when it is first read
    /// ([`Ctx::family`]).
    #[track_caller]
    pub fn family<K: Ord + Clone + 'b, V: PartialEq + 'b>(&mut self, f: impl Fn(&Ctx<'b>, &K) -> V + 'b) -> Family<'b, K, V> {
        self.0.family(f)
    }
    /// A family whose rule reads its other keys
    /// ([`Ctx::recursive_family`]).
    #[track_caller]
    pub fn recursive_family<K: Ord + Clone + 'b, V: PartialEq + 'b>(&mut self, f: impl Fn(&Ctx<'b>, Family<'b, K, V>, &K) -> V + 'b) -> Family<'b, K, V> {
        self.0.recursive_family(f)
    }
    /// A keyed collection a rule writes, each key read by itself
    /// ([`Ctx::project`]).
    #[track_caller]
    pub fn project<K: Ord + Clone + 'b, V: PartialEq + 'b>(&mut self, f: impl Fn(&Ctx<'b>, &mut craft_planes::Draft<'_, K, V, Local, Brand<'b>>) + 'b) -> Projection<'b, K, V> {
        self.0.project(f)
    }
    /// Runs `f` after `cell` changed, in this scope ([`Ctx::on_change`]).
    #[track_caller]
    pub fn on_change<H: craft_planes::Handle<Brand<'b>>>(&mut self, cell: H, mut f: impl FnMut(&mut Ui<'b>) + 'b) -> craft_planes::Effect<Brand<'b>> {
        self.0.on_change(cell, move |cx| f(ui(cx)))
    }
    /// The key `source` chooses, read per key (Solid's `createSelector`):
    /// each row asks `selected.is(cx, &id)`, and a new choice runs the old
    /// and the new row's rules, not every row's.
    pub fn which<K: Ord + Clone + 'static>(&mut self, source: impl Fn(&Ctx<'b>) -> K + 'b) -> Which<'b, K> { self.0.which(source) }
    /// The set `source` chooses, read per key ([`which`](Self::which) for
    /// a set: a selection): each row asks `selected.is(cx, &id)`, and a new
    /// set runs the rules of the rows whose answer changed, not every row's.
    pub fn members<K: Ord + Clone + 'static, S: craft_planes::MemberSet<K> + 'static>(&mut self, source: impl Fn(&Ctx<'b>) -> S + 'b) -> craft_planes::Members<K, S, Brand<'b>> { self.0.members(source) }
    /// Runs `apply` with each new value `compute` gives.
    /// `apply` runs in this scope: it may start tasks and make cells here.
    #[cfg_attr(all(feature = "hot-reload", debug_assertions, not(target_family = "wasm")), track_caller)]
    pub fn effect<T: PartialEq + Clone + 'static>(&mut self, compute: impl Fn(&Ctx<'b>) -> T + 'b, apply: impl FnMut(&mut Ui<'b>, T) + 'b) {
        const { assert!(core::mem::size_of::<T>() != 0, "an effect's compute must return the values its apply depends on (it returned a zero-sized value, which never changes)") };
        self.effect_value(compute, apply);
    }
    // Generic bindings can also be instantiated with a zero-sized value.
    // Such bindings skip synchronization before reaching this method.
    #[cfg_attr(all(feature = "hot-reload", debug_assertions, not(target_family = "wasm")), track_caller)]
    fn effect_value<T: PartialEq + Clone + 'static>(&mut self, compute: impl Fn(&Ctx<'b>) -> T + 'b, mut apply: impl FnMut(&mut Ui<'b>, T) + 'b) {
        self.0.effect(compute, move |cx, value| apply(ui(cx), value));
    }
    /// An effect of the view layer's own (an element's text, style or
    /// state).
    fn rule_effect<T: PartialEq + Clone + 'static>(&mut self, compute: impl Fn(&Ctx<'b>) -> T + 'b, apply: impl FnMut(&mut Ctx<'b>, T) + 'b) {
        const { assert!(core::mem::size_of::<T>() != 0, "an effect's compute must return the values its apply depends on (it returned a zero-sized value, which never changes)") };
        self.0.effect(compute, apply);
    }
    /// Sends app event `event` from the element whose handler is running
    /// to the nearest element listening for it (`.on(listen::<E>(), ..)`),
    /// up through its ancestors and, from a portal, through the element
    /// that opened it; on to every listener when `E::BUBBLES`.
    pub fn emit<E: AppEvent>(&mut self, event: E) { crate::events::emit(event) }
    /// Asked when the window is to close (`window::request_close`): return
    /// `false` to keep it open (a document with unsaved changes: open a
    /// dialog asking to save, and close it from there). Asked while this
    /// component lives.
    pub fn on_close_request(&mut self, f: impl Fn(&mut Ui<'b>) -> bool + 'b) {
        let id = self.handler(move |cx, q: &crate::window::CloseQuestion| if !f(cx) { q.0.set(false) });
        let token = crate::window::add(crate::window::Hook::Close(id));
        self.on_cleanup(move |_| crate::window::remove(token));
    }
    /// Takes the documents and links the system hands the running app
    /// (`window::open`): a file opened from the desktop, a deep link.
    pub fn on_open(&mut self, f: impl Fn(&mut Ui<'b>, &crate::window::OpenRequest) + 'b) {
        let id = self.handler(f);
        let token = crate::window::add(crate::window::Hook::Open(id));
        self.on_cleanup(move |_| crate::window::remove(token));
    }
    /// A handler this component owns, called by its id with an event; the
    /// id does nothing once the component has gone.
    pub fn handler<'t, 'q, E: 'static>(&mut self, f: impl Fn(&mut Ui<'b>, &E) + 'b) -> craft_planes::Handler<E, SubBrand<'t, 'q>> {
        self.0.handler(move |cx, e| f(ui(cx), e)).unscoped()
    }
    /// Server state that follows `key`: `fetch(key)` runs whenever the key
    /// changes (or on [`Resource::reload`]), each fetch a task in its own
    /// scope, so a newer one cancels the one in flight. The last value
    /// stays shown while the next loads (`pending`). Errors are the
    /// app's: fetch a `Result`.
    pub fn resource<K: PartialEq + Clone + 'static, T: 'static, F: core::future::Future<Output = T> + 'b>(&mut self, key: impl Fn(&Ctx<'b>) -> K + 'b, fetch: impl Fn(K) -> F + 'b) -> &'b Resource<'b, T> {
        self.resource_with_policy(key, ResourcePolicy::Together, move |k, _| fetch(k))
    }
    /// Runs `f` once, after the settle that mounted this component: its
    /// elements are laid out, so it may read their bounds or focus one
    /// (Solid 2.0's `onSettled`). Not if the component goes first. Undo
    /// what it starts with [`on_cleanup`](Ctx::on_cleanup).
    pub fn on_settled(&mut self, f: impl FnOnce(&mut Ui<'b>) + 'b) {
        let once = core::cell::Cell::new(Some(f));
        let id = self.handler(move |cx, _: &()| if let Some(f) = once.take() { f(cx) });
        after_settle(id);
    }
    /// A value that shows `source`, or what an action wrote to it while the
    /// action runs (Solid 2.0's `createOptimistic`): a list showing an item
    /// the user just added before the server has it. Write it with
    /// [`set_optimistic`](Ctx::set_optimistic) inside [`action`](Self::action).
    pub fn optimistic<T: PartialEq + Clone + 'static>(&mut self, source: impl Fn(&Ctx<'b>) -> T + 'b) -> Optimistic<'b, T> { self.0.optimistic(source) }
    /// A mutation (Solid 2.0's `action`): `start` runs now and returns the
    /// future that does the work; `done` runs with its output. Optimistic
    /// writes made in either show until the action ends: its future has
    /// finished, and every resource reloaded in it (`Resource::reload`) has
    /// landed. Then the answers show and the optimistic writes are undone in
    /// one step, so nothing flashes back to the old value. It stops when this
    /// component goes.
    ///
    /// ```ignore
    /// let shown = cx.optimistic(move |cx| cx[todos.value].clone().unwrap_or_default());
    /// Button::new("Add").on_click(move |cx| cx.action(|cx| {
    ///     let mut next = cx[shown].clone();
    ///     next.push(draft.clone());
    ///     cx.set_optimistic(shown, next);
    ///     api.add(draft)
    /// }, move |cx, _| todos.reload(cx)))
    /// ```
    pub fn action<T: 'static, F: core::future::Future<Output = T> + 'b>(&mut self, start: impl FnOnce(&mut Ui<'b>) -> F, done: impl FnOnce(&mut Ui<'b>, T) + 'b) {
        self.start_action(start, done);
    }
    /// A loading boundary over a value (Solid 2.0's `Loading`): `fallback`
    /// while something `content` reads has no first answer yet, then
    /// `content`, kept (pending) through later reloads.
    pub fn loading<T: PartialEq + 'b>(&mut self, content: impl Fn(&Ctx<'b>) -> T + 'b, fallback: impl Fn(&Ctx<'b>) -> T + 'b) -> Derived<'b, T> { self.0.loading(content, fallback) }
    /// An error boundary over a value (Solid's `Errored`, with errors as
    /// values): `content`'s value, or `fallback`'s for its error. Rules pass
    /// an error up with `?`. For views, [`show`] over a `Result`.
    pub fn catch<T: PartialEq + 'b, E: 'b>(&mut self, content: impl Fn(&Ctx<'b>) -> Result<T, E> + 'b, fallback: impl Fn(&Ctx<'b>, &E) -> T + 'b) -> Derived<'b, T> {
        self.0.catch(content, fallback)
    }
    /// A future owned by this component. Its first poll runs inline.
    /// Use [`Self::spawn_task`] to also keep a cancellation handle.
    pub fn task<T: 'static>(&mut self, future: impl core::future::Future<Output = T> + 'b, done: impl FnOnce(&mut Ui<'b>, T) + 'b) {
        self.spawn_task(future, done);
    }
    /// A slot for an element ([`Element::node_ref`]): `Some` while it is
    /// mounted. Read it in handlers to focus it, or for its bounds.
    pub fn node_ref(&mut self) -> Input<'b, Option<crate::view::ElementRef>> { self.input(None) }
    /// A cell for an element's laid-out bounds ([`Element::bounds`]): what
    /// the last layout gave, updated after each layout that moves it. Read
    /// it in a rule to follow layout (a container query, a caret).
    pub fn bounds_cell(&mut self) -> Derived<'b, crate::paint::Bounds> { layout::bounds_cell(self) }
    /// A cell of how far an element scrolls on each axis
    /// ([`Element::scroll_range`]): a layout output, as [`bounds_cell`](Self::bounds_cell).
    pub fn scroll_range_cell(&mut self) -> Derived<'b, (f32, f32)> { layout::range_cell(self) }
    /// A cell of where `bytes` of the text in the element `node` holds are
    /// (relative to that element), as the layout puts them now: a caret, a
    /// selection's ends. `None` while nothing is mounted there. It runs
    /// again after a layout that moved them, or when the bytes change, and
    /// brings layout up to date before it reads (`reactive/FAMILIES.md`
    /// §3.10, U2): a rule reads where its text is from this cell, never
    /// from the window.
    pub fn caret_places_cell(&mut self, node: Input<'b, Option<crate::view::ElementRef>>, bytes: Derived<'b, Vec<usize>>) -> Derived<'b, Option<Rc<CaretPlaces>>> { layout::places_cell(self, node, bytes) }

    /// A value easing to `target` over `duration_ms` whenever it changes,
    /// as CSS transitions do. A rule like any other: it reads the root's
    /// animation clock only while it moves (`animate::at`, verified: it
    /// starts where it was, never overshoots, lands exactly).
    pub fn animated(&mut self, target: impl Fn(&Ctx<'b>) -> f32 + 'b, duration_ms: f64) -> Derived<'b, f32> {
        self.animated_with(target, move || duration_ms)
    }
    /// As [`animated`](Self::animated), its duration read when the target
    /// changes. Switching to reduced motion settles any motion in progress.
    pub fn animated_with(&mut self, target: impl Fn(&Ctx<'b>) -> f32 + 'b, duration_ms: impl Fn() -> f64 + 'b) -> Derived<'b, f32> {
        self.animated_from(None, target, move |_| duration_ms())
    }
    /// As [`animated_with`](Self::animated_with), starting from `start`
    /// (an entrance: from 0), its duration chosen by where it is going (an
    /// entrance and an exit on their own tokens).
    pub fn animated_from(&mut self, start: Option<f32>, target: impl Fn(&Ctx<'b>) -> f32 + 'b, duration_ms: impl Fn(f32) -> f64 + 'b) -> Derived<'b, f32> {
        use crate::animate::{Tween, at};
        let clock = clock();
        // The motion under way, an input: a rule's value must not depend on
        // when it ran (`reactive/FAMILIES.md` §3.9), so the moment a change
        // starts is recorded by an effect, the world's side, not kept by
        // the rule.
        let tween: Input<'b, Option<Tween>> = self.input(None);
        let target = &*self.alloc(target);
        self.effect(move |cx| (target(cx).to_bits(), crate::env::get(cx, crate::env::ReducedMotion)), move |cx, (target_bits, reduced)| {
            let to = f32::from_bits(target_bits);
            // The time now: a timer landing mid-advance has moved it, though
            // the animation clock is only set when the advance ends.
            let now = crate::tasks::now().max(cx[clock]);
            let next = match cx[tween] {
                _ if reduced => Tween { from: to, to, start: now, duration: 0.0 },
                None => match start {
                    Some(from) if from != to => Tween { from, to, start: now, duration: duration_ms(to) },
                    _ => Tween { from: to, to, start: now, duration: 0.0 },
                },
                Some(t) if t.to != to => Tween { from: at(t, now).0, to, start: now, duration: duration_ms(to) },
                Some(t) => t,
            };
            cx[tween] = Some(next);
        });
        self.derive(move |cx| {
            let Some(t) = cx[tween] else { return start.unwrap_or_else(|| target(cx)) };
            // While moving, follow the clock; once landed, the value no
            // longer depends on it, so it stops reading it.
            let landed = at(t, cx.untrack(|cx| cx[clock])).1;
            if landed { t.to } else { at(t, cx[clock]).0 }
        })
    }
}

/// Calls handler `id` once, after the current settle has nothing left to
/// do (the queue [`Ui::on_settled`] uses): to look at what a write led to
/// once every rule and list it reaches has followed.
pub(crate) fn after_settle(id: HandlerId<()>) { SETTLED.with(|s| s.borrow_mut().push(id)); }

/// Runs `f` in the component `owner` is ([`Ui::this`]) again, from one of
/// its handlers or effects, so what it starts is the component's. `None`,
/// without running `f`, if the component has gone.
///
/// ```
/// use craft_ui::prelude::*;
/// # use craft_ui::rx::{components::Button, enter};
/// #[view]
/// fn saved<'b>(cx: &mut Ui<'b>, on: Input<'b, u32>) {
///     let this = cx.this();
///     let times = cx.input(0u32);
///     Button::new(Text::untranslated("Watch")).on_click(move |cx| {
///         enter(cx, this, |cx| cx.effect(move |cx| cx[on], move |cx, _| cx[times] += 1));
///     })
/// }
/// ```
///
/// What it makes borrows from nothing that ends sooner:
///
/// ```compile_fail
/// use craft_ui::prelude::*;
/// let _ = Harness::rx(9.0, 9.0, |cx| {
///     let (outer, on) = (cx.this(), cx.input(true));
///     column().child(show(move |cx| cx[on]).then(move |craft_ui::rx::Row { cx, .. }| {
///         let part: &String = cx.alloc_owned(String::from("the shown part's"));
///         craft_ui::rx::enter(cx, outer, |cx| cx.effect(move |cx| cx[on], move |_, _| drop(part.clone())));
///         text(|_| Text::data("shown")).into()
///     })).into()
/// });
/// ```
pub fn enter<'b, 'c, R>(cx: &mut Ctx<'c>, owner: Owner<'b>, f: impl FnOnce(&mut Ui<'b>) -> R) -> Option<R> where 'b: 'c {
    match owner.scope {
        Some(s) => cx.enter_outer(s, |cx| owner.within(|| f(ui(cx)))),
        // The root's: what `f` makes lives as long as the window.
        // SAFETY: an owner with no scope comes only from a component at the
        // root (`Ui::this`), so `'b` is the root's own.
        None => Some(unsafe { cx.__at_root(|root| owner.within(|| f(ui(&mut *(root as *mut Ctx<'static> as *mut Ctx<'b>))))) }),
    }
}

/// A child scope under `parent`, its build given
/// the engine's context (`Sub`'s).
fn scope_raw<'b, R>(cx: &mut Ctx<'b>, parent: Owner<'b>, build: impl for<'c> FnOnce(&mut Cx<Local, SubBrand<'c, 'b>>) -> R) -> (Child<'b>, R) {
    match parent.scope {
        Some(p) => cx.scope_in(p, build),
        None => cx.scope(build),
    }
}

/// The lifetime contract of the scope's handles.
/// The lifetime of data stored in a writable cell is not covariant.
///
/// ```compile_fail
/// use craft_ui::prelude::*;
/// fn shorten_value<'short>(cell: Input<'static, &'static str>) -> Input<'short, &'short str> {
///     cell
/// }
/// ```
///
/// A nested state value cannot outlive its own handles:
///
/// ```compile_fail
/// use craft_ui::prelude::*;
/// struct State<'b>(Input<'b, bool>);
/// fn widen<'child, 'parent>(state: State<'child>) -> State<'parent> { state }
/// ```
///
/// A scope's context must not be shortened, because it could then store
/// shorter-lived allocations in the parent:
///
/// ```compile_fail
/// use craft_ui::prelude::*;
/// fn shorten<'a, 'p: 'c, 'c>(cx: &'a mut Ui<'p>) -> &'a mut Ui<'c> { cx }
/// ```
///
/// A scope token cannot be narrowed like a cell. Re-entering the original
/// scope with a shorter type would permit storing the child's allocations:
///
/// ```compile_fail
/// use craft_ui::rx::Scope;
/// fn shorten<'p: 'c, 'c>(scope: Scope<'p>) -> Scope<'c> { scope }
/// ```
///
/// Two independently mounted windows cannot share scoped cell handles:
///
/// ```compile_fail
/// use craft_ui::prelude::*;
/// let _ = Harness::rx(100.0, 100.0, |outer| {
///     let cell = outer.input(1);
///     let _ = Harness::rx(100.0, 100.0, move |inner| {
///         label(Text::data(inner[cell].to_string())).into()
///     });
///     View::empty()
/// });
/// ```
#[cfg(doctest)]
pub struct ScopeLifetimeContract;
