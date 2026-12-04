//! craft_ui on craft_reactive (`REACTIVE.md`, R2–R3): the new component API,
//! mounted into the same element graph as the old one while the migration
//! runs.
//!
//! A component is a function of its scope's context that returns a view:
//!
//! ```ignore
//! fn counter<'b>(cx: &mut Ui<'b>) -> View<'b> {
//!     let count = cx.input(0);
//!     div().child(text(|cx| format!("{}", cx[count])))
//!         .child(button("+").on_click(|cx| cx[count] += 1))
//!         .into()
//! }
//! ```
//!
//! What a component makes lives in its scope ([`craft_reactive::Scoped`]):
//! a `show` branch or a list row is a child scope, freed when it goes.
//! Handlers and effects get [`Ctx`], which may write; they re-enter their
//! scope with [`enter`] to start work it owns.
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
mod root;
pub(crate) mod env;
mod element;
mod context;
mod regions;
mod lists;
mod shared;
mod mount;
pub use root::*;
pub use element::*;
pub use context::*;
pub use regions::*;
pub use lists::*;
pub use shared::Shared;
pub(crate) use shared::pull as pull_shared;
use mount::*;

pub mod components;
/// The text field on the new API.
pub mod text_input;
pub mod virtual_list;
pub mod switch;
pub use switch::switch;

/// What an app on the new API uses: the old prelude without its runtime and
/// view builders, and this module's in their place.
pub mod prelude {
    pub use crate::app::{Harness, Target, animation_time, settle};
    pub use crate::a11y::{Role, Semantic, State};
    pub use crate::condition::{choose_pref, set_pref};
    pub use crate::keymap::{Action, KitAction, Shortcut};
    pub use crate::name::{AreaKey, ContainerKey, GroupKey, Id, IdKey, Message, NotificationKey, Part, PeerKey, PrefKey, StateKey};
    pub use crate::strings::{KitMessage, Strings};
    pub use crate::graph::Placement;
    pub use crate::events::{ClickEvent, Key, KeyEvent, Modifiers, MouseButton, PointerEvent, WheelEvent};
    pub use crate::paint::{Bounds, Canvas};
    pub use crate::style::palette::tw;
    pub use crate::style::{AreaError, AreaRect, GapRule, GridAreas, Inherit, LayoutDefaults, LayoutEdit, Lookup, Shrink, Terminal, Dir, layout_defaults, set_layout_defaults, ReadingOrder, RuleExtent, Color, Fill, FontWeight, Length, Rgba, StyleRefinement, Styled, StyledExt, TextAlign, conic_gradient, linear_gradient, px, radial_gradient, relative, rgb};
    pub use crate::style::{Align, Aligns, ContainerStyle, GridStyle, Grows, Insets, ItemOps, Margins, Orders, SequenceStyle, Spans};
    pub use craft_layout::{Axis, GridTemplate, LastLine, Lu, Track};
    pub use crate::motion::Motion;
    pub use crate::theme::{ColorToken, Theme, ThemeEdit, colors, set_theme, theme, toggle_dark};
    pub use crate::view::arrange::{AnyItem, Grid, GridItem, Overlay, OverlayItem, Sequence, SequenceItem};
    pub use super::switch::{SwitchItem, switch};
    pub use crate::view::FluentBuilder;
    pub use super::{Ctx, Derived, Element, EntryRow, HostCell, Input, IntoView, Keyed, Row, Sub, lens, Ui, View, column, div, each, errored, grid, repeat, id_scope, keyed, label, msg, msg_part, msg_text, out_of_flow, presence, Presence, portal, row, show, text, text_spans, view, when, with_theme, with_design, look, provide, provide_with, context, with_layout, with_theme_edits, with_strings, with_strings_as, with_region, with_icons, with_icons_as};
    pub use crate::view::span;
}
pub use virtual_list::{Align, KeyedVirtualList, ListHandle, virtual_list, virtual_list_by};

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
use core::ptr::NonNull;
use craft_reactive::{Child, Cx, Scope, Scoped};
/// The cell handles components keep and pass around.
pub use craft_reactive::{Derived, Field, FieldAt, FieldOf, HandlerId, Input, Keyed, Lens, Model, Place, PlaceMut, Scratch, lens, model};
/// Which key is chosen, read per key ([`Ui::selector`]).
pub type Selector<'b, K> = craft_reactive::Selector<'b, 'static, K>;

/// The context handlers and effects get: reads, writes, and re-entry.
pub type Ctx = Cx<'static, 'static>;

/// A component's context: its scope, `'b` its lifetime.
#[repr(transparent)]
pub struct Ui<'b>(Scoped<'b, 'b, 'static, 'static>);

/// A child scope's context while it builds, under a parent of lifetime
/// `'p`; it is a [`Ui`] for the components it calls.
#[repr(transparent)]
pub struct Sub<'b, 'p>(Scoped<'b, 'p, 'static, 'static>);

impl<'b, 'p> core::ops::Deref for Sub<'b, 'p> {
    type Target = Ui<'b>;
    fn deref(&self) -> &Ui<'b> {
        // SAFETY: both are `repr(transparent)` over a `Scoped` that differs
        // only in `'p`, which bounds nothing but `'b`'s closures.
        unsafe { &*(self as *const Self as *const Ui<'b>) }
    }
}

impl<'b, 'p> core::ops::DerefMut for Sub<'b, 'p> {
    fn deref_mut(&mut self) -> &mut Ui<'b> {
        // SAFETY: as in `deref`.
        unsafe { &mut *(self as *mut Self as *mut Ui<'b>) }
    }
}

fn ui<'a, 'b, 'p>(scoped: &'a mut Scoped<'b, 'p, 'static, 'static>) -> &'a mut Ui<'b> {
    // SAFETY: as in `Sub::deref`.
    unsafe { &mut *(scoped as *mut _ as *mut Ui<'b>) }
}

impl<'b> Ui<'b> {
    /// A cell this component owns.
    pub fn input<T: 'b>(&mut self, value: T) -> &'b Input<'static, T> { self.0.input(value) }
    /// A cell of a [`model!`] struct this component owns: each field a
    /// handle of its own (`cx[app.title]` tracks the title alone; bind a
    /// component to `app.title`), and `cx[app]` the whole value.
    pub fn model<T: craft_reactive::Model + 'b>(&mut self, value: T) -> &'b T::Cells<'b, Input<'static, T>> { self.0.model(value) }
    /// Entry `key` of a collection of [`model!`] structs, as the model's
    /// cells owned by this component: a list row's handles to its record's
    /// fields (`cx[note.title]` tracks that note's title alone; bind a
    /// field to `note.body`).
    pub fn entry<K: Ord + Clone + 'static, V: craft_reactive::Model + 'static>(&mut self, keyed: &'b craft_reactive::Keyed<'static, K, V>, key: K) -> &'b V::Cells<'b, craft_reactive::Entry<'b, 'static, K, V>> { self.0.entry(keyed, key) }
    /// A value computed from cells.
    pub fn derive<T: PartialEq + 'b>(&mut self, f: impl Fn(&Ctx) -> T + 'b) -> &'b Derived<'static, T> { self.0.derive(rule(f)) }
    /// The key `source` chooses, read per key (Solid's `createSelector`):
    /// each row asks `selected.is(cx, &id)`, and a new choice runs the old
    /// and the new row's rules, not every row's.
    pub fn selector<K: PartialEq + Clone + core::hash::Hash + 'static>(&mut self, source: impl Fn(&Ctx) -> K + 'b) -> Selector<'b, K> { self.0.selector(rule(source)) }
    /// Runs `apply` with each new value `compute` gives.
    /// `apply` runs in this scope: it may start tasks and make cells here.
    pub fn effect<T: PartialEq + Clone + 'static>(&mut self, compute: impl Fn(&Ctx) -> T + 'b, mut apply: impl FnMut(&mut Ui<'b>, T) + 'b) {
        const { assert!(core::mem::size_of::<T>() != 0, "an effect's compute must return the values its apply depends on (it returned a zero-sized value, which never changes)") };
        let this = self.0.this();
        let contexts = captured();
        self.0.effect(rule(compute), move |cx, value| { with_contexts(contexts.clone(), || { enter(cx, this, |cx| apply(cx, value)); }); });
    }
    /// An effect of the view layer's own (an element's text, style or
    /// state): its compute runs, and its apply sends, under the context it
    /// was built in.
    fn rule_effect<T: PartialEq + Clone + 'static>(&mut self, compute: impl Fn(&Ctx) -> T + 'b, mut apply: impl FnMut(&mut Ctx, T) + 'b) {
        const { assert!(core::mem::size_of::<T>() != 0, "an effect's compute must return the values its apply depends on (it returned a zero-sized value, which never changes)") };
        let contexts = captured();
        self.0.effect(rule(compute), move |cx, value| with_contexts(contexts.clone(), || apply(cx, value)));
    }
    /// A value its closures share (a ViewModel, a callback).
    pub fn alloc<X: 'b>(&mut self, value: X) -> &'b X { self.0.alloc(value) }
    /// Runs `f` when this component goes.
    pub fn on_cleanup(&mut self, f: impl FnOnce(&mut Ctx) + 'b) { self.0.on_cleanup(f) }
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
    pub fn handler<E: 'static>(&mut self, f: impl Fn(&mut Ui<'b>, &E) + 'b) -> craft_reactive::HandlerId<E> {
        let contexts = captured();
        self.0.handler(move |cx, e| with_contexts(contexts.clone(), || f(ui(cx), e)))
    }
    /// Server state that follows `key`: `fetch(key)` runs whenever the key
    /// changes (or on [`Resource::reload`]), each fetch a task in its own
    /// scope, so a newer one cancels the one in flight. The last value
    /// stays shown while the next loads (`pending`). Errors are the
    /// app's: fetch a `Result`.
    pub fn resource<K: PartialEq + Clone + 'static, T: 'static, F: core::future::Future<Output = T> + 'b>(&mut self, key: impl Fn(&Ctx) -> K + 'b, fetch: impl Fn(K) -> F + 'b) -> &'b Resource<'b, T> {
        let value = self.input(None);
        let pending = self.input(true);
        let reloads = self.input(0u64);
        let this = self.this();
        let running: &'b core::cell::Cell<Option<Child<'static>>> = self.alloc(core::cell::Cell::new(None));
        let joined: &'b core::cell::Cell<Option<craft_reactive::Joined>> = self.alloc(core::cell::Cell::new(None));
        self.effect(move |cx| (key(cx), cx[reloads]), move |cx, (k, _)| {
            cx[pending] = true;
            let ctx = cx.ctx();
            if let Some(old) = running.take() { ctx.dispose_scope(old); }
            let future = fetch(k);
            let (child, ()) = ctx.scope_in(this, move |scoped| {
                ui(scoped).task(future, move |cx, v| {
                    cx[value] = Some(v);
                    cx[pending] = false;
                    // An action that reloaded it may end now.
                    if let Some(j) = joined.take() { cx.ctx().leave_action(j); }
                });
            });
            running.set(Some(child));
        });
        // Gone with its fetch in flight: the action that waits on it ends.
        self.on_cleanup(move |cx| if let Some(j) = joined.take() { cx.leave_action(j); });
        self.alloc(Resource { value, pending, reloads, joined })
    }
    /// Runs `f` once, after the settle that mounted this component: its
    /// elements are laid out, so it may read their bounds or focus one
    /// (Solid 2.0's `onSettled`). Not if the component goes first. Undo
    /// what it starts with [`on_cleanup`](Self::on_cleanup).
    pub fn on_settled(&mut self, f: impl FnOnce(&mut Ui<'b>) + 'b) {
        let once = core::cell::Cell::new(Some(f));
        let id = self.handler(move |cx, _: &()| if let Some(f) = once.take() { f(cx) });
        SETTLED.with(|s| s.borrow_mut().push(id));
    }
    /// A value that shows `source`, or what an action wrote to it while the
    /// action runs (Solid 2.0's `createOptimistic`): a list showing an item
    /// the user just added before the server has it. Write it with
    /// [`set_optimistic`](Self::set_optimistic) inside [`action`](Self::action).
    pub fn optimistic<T: PartialEq + Clone + 'static>(&mut self, source: impl Fn(&Ctx) -> T + 'b) -> &'b craft_reactive::Optimistic<'static, T> { self.0.optimistic(rule(source)) }
    /// Shows `value` in `cell` until the running action ends (outside
    /// actions, until this transaction ends).
    pub fn set_optimistic<T: PartialEq + 'static>(&mut self, cell: &craft_reactive::Optimistic<'static, T>, value: T) { self.0.set_optimistic(cell, value) }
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
    /// }, move |cx, _| todos.reload(cx.ctx())))
    /// ```
    pub fn action<T: 'static, F: core::future::Future<Output = T> + 'b>(&mut self, start: impl FnOnce(&mut Ui<'b>) -> F, done: impl FnOnce(&mut Ui<'b>, T) + 'b) {
        let this = self.0.this();
        let contexts = captured();
        self.0.action(move |scoped| start(ui(scoped)), move |cx, output| { with_contexts(contexts, || { enter(cx, this, |cx| done(cx, output)); }); });
        DUE.with(|due| due.set(true));
    }
    /// A loading boundary over a value (Solid 2.0's `Loading`): `fallback`
    /// while something `content` reads has no first answer yet, then
    /// `content`, kept (pending) through later reloads.
    pub fn loading<T: PartialEq + 'b>(&mut self, content: impl Fn(&Ctx) -> T + 'b, fallback: impl Fn(&Ctx) -> T + 'b) -> &'b Derived<'static, T> { self.0.loading(rule(content), rule(fallback)) }
    /// An error boundary over a value (Solid's `Errored`, with errors as
    /// values): `content`'s value, or `fallback`'s for its error. Rules pass
    /// an error up with `?`. For views, [`errored`].
    pub fn catch<T: PartialEq + 'b, E: 'b>(&mut self, content: impl Fn(&Ctx) -> Result<T, E> + 'b, fallback: impl Fn(&Ctx, &E) -> T + 'b) -> &'b Derived<'static, T> {
        self.0.catch(rule(content), move |cx, e| fallback(cx, e))
    }
    /// A future this component owns: cancelled when it goes.
    pub fn task<T: 'static>(&mut self, future: impl core::future::Future<Output = T> + 'b, done: impl FnOnce(&mut Ui<'b>, T) + 'b) {
        let this = self.0.this();
        let contexts = captured();
        self.0.task(future, move |cx, value| { with_contexts(contexts, || { enter(cx, this, |cx| done(cx, value)); }); });
        // Polled first on the next settle pass.
        DUE.with(|due| due.set(true));
    }
    /// A slot for an element ([`Element::node_ref`]): `Some` while it is
    /// mounted. Read it in handlers to focus it, or for its bounds.
    pub fn node_ref(&mut self) -> &'b Input<'static, Option<crate::view::ElementRef>> { self.input(None) }
    /// A cell for an element's laid-out bounds ([`Element::bounds`]): what
    /// the last layout gave, updated after each layout that moves it. Read
    /// it in a rule to follow layout (a container query, a caret).
    pub fn bounds_cell(&mut self) -> &'b Input<'static, crate::paint::Bounds> { self.input(crate::paint::Bounds::default()) }
    /// This component's scope, to re-enter from its handlers ([`enter`]).
    pub fn this(&self) -> Scope<'b> { self.0.this() }
    /// Reads outside a rule.
    pub fn cx(&self) -> &Ctx { &self.0 }
    /// Reads and writes, for code written against [`Ctx`] (a ViewModel's
    /// methods called from setup).
    pub fn ctx(&mut self) -> &mut Ctx { self.0.root() }

    /// A value easing to `target` over `duration_ms` whenever it changes,
    /// as CSS transitions do. A rule like any other: it reads the root's
    /// animation clock only while it moves (`animate::at`, verified: it
    /// starts where it was, never overshoots, lands exactly).
    pub fn animated(&mut self, target: impl Fn(&Ctx) -> f32 + 'b, duration_ms: f64) -> &'b Derived<'static, f32> {
        self.animated_with(target, move || duration_ms)
    }
    /// As [`animated`](Self::animated), its duration read when the target
    /// changes (a motion token: the theme's, zero under reduced motion).
    pub fn animated_with(&mut self, target: impl Fn(&Ctx) -> f32 + 'b, duration_ms: impl Fn() -> f64 + 'b) -> &'b Derived<'static, f32> {
        self.animated_from(None, target, move |_| duration_ms())
    }
    /// As [`animated_with`](Self::animated_with), starting from `start`
    /// (an entrance: from 0), its duration chosen by where it is going (an
    /// entrance and an exit on their own tokens).
    pub fn animated_from(&mut self, start: Option<f32>, target: impl Fn(&Ctx) -> f32 + 'b, duration_ms: impl Fn(f32) -> f64 + 'b) -> &'b Derived<'static, f32> {
        use crate::animate::{Tween, at};
        let clock = clock();
        let state: &'b core::cell::Cell<Option<Tween>> = self.alloc(core::cell::Cell::new(None));
        self.derive(move |cx| {
            let to = target(cx);
            // The time now: a timer landing mid-advance has moved it, though
            // the animation clock is only set when the advance ends.
            let now = crate::tasks::now().max(*cx.untracked(clock));
            let tween = match state.get() {
                None => match start {
                    Some(from) if from != to => Tween { from, to, start: now, duration: duration_ms(to) },
                    _ => Tween { from: to, to, start: now, duration: 0.0 },
                },
                Some(t) if t.to != to => Tween { from: at(t, now).0, to, start: now, duration: duration_ms(to) },
                Some(t) => t,
            };
            state.set(Some(tween));
            // While moving, follow the clock; once landed, stop reading it.
            let now = if at(tween, now).1 { now } else { cx[clock] };
            at(tween, now).0
        })
    }
}

impl<'a, 'b, H: craft_reactive::Place<'static> + ?Sized> core::ops::Index<&'a H> for Ui<'b> {
    type Output = H::Value;
    fn index(&self, handle: &'a H) -> &H::Value { &self.0[handle] }
}

impl<'a, 'b, H: craft_reactive::PlaceMut<'static> + ?Sized> core::ops::IndexMut<&'a H> for Ui<'b> {
    fn index_mut(&mut self, handle: &'a H) -> &mut H::Value { &mut self.0[handle] }
}

/// Runs `f` in `scope` again, from one of its handlers or effects, so what
/// it starts is the scope's. Nothing if the scope has gone.
pub fn enter<'b, R>(cx: &mut Ctx, scope: Scope<'b>, f: impl FnOnce(&mut Ui<'b>) -> R) -> Option<R> {
    cx.enter(scope, |scoped| f(ui(scoped)))
}
