//! Who owns a component's value, injected (`STYLING.md` §7): a component
//! with a value takes `impl IntoModel<'a, T>` and reads and writes it
//! through a [`Model`], whoever holds it.
//!
//! - a signal, `.checked(agreed)` with `agreed: &Signal<bool>`: the
//!   component writes it;
//! - a field of a store, `.checked(settings.field(|s| s.agreed, |s, v| s.agreed = v))`;
//! - controlled, `.checked(controlled(move || agreed.get(), move |v| log(v)))`:
//!   the component shows the value and asks `on_change` to change it;
//! - read-only, `.checked(move || agreed.get())` or `.checked(true)`;
//! - its own, `Model::local(false)`, when the app doesn't care.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::reactive::{Memo, ReadSignal, Scope, Signal, Store};
use crate::view::{IntoProp, Prop};
use alloc::boxed::Box;

/// A component's value: where it is read from, and how it is changed.
pub struct Model<'a, T> {
    kind: Kind<'a, T>,
}

enum Kind<'a, T> {
    /// A signal the component may use directly.
    Signal(&'a Signal<T>),
    /// Read here, changed through `write`.
    Bound(Prop<'a, T>, Box<dyn Fn(T) + 'a>),
    /// Shown, never changed by the component.
    ReadOnly(Prop<'a, T>),
    /// The component's own, starting at this value.
    Local(T),
}

impl<'a, T: 'a> Model<'a, T> {
    /// A value the component owns, starting at `initial`.
    pub fn local(initial: T) -> Self {
        Model { kind: Kind::Local(initial) }
    }

    /// A value the component shows and never changes.
    pub fn read_only(value: impl IntoProp<'a, T>) -> Self {
        Model { kind: Kind::ReadOnly(value.into_prop()) }
    }

    /// The model as the mounted component uses it: a local value becomes a
    /// signal in `cx`.
    pub(crate) fn mount<'c>(self, cx: Scope<'c, 'a>) -> Bound<'c, T>
    where
        T: Clone + PartialEq,
        'a: 'c,
    {
        match self.kind {
            Kind::Signal(signal) => Bound::Signal(signal),
            Kind::Bound(read, write) => Bound::Written(read, write),
            Kind::ReadOnly(read) => Bound::ReadOnly(read),
            Kind::Local(initial) => Bound::Signal(cx.signal(initial)),
        }
    }
}

impl<'a, T: Clone + PartialEq + 'a> Model<'a, T> {
    /// The model as a signal in `cx` (see [`Bound::as_signal`]): for
    /// components whose internals edit a signal.
    pub(crate) fn signal<'c>(self, cx: Scope<'c, 'a>) -> &'c Signal<T>
    where
        'a: 'c,
    {
        let bound: &'c Bound<'c, T> = cx.alloc(self.mount(cx));
        bound.as_signal(cx.reparent())
    }
}

/// A mounted component's value (see [`Model`]).
pub(crate) enum Bound<'c, T> {
    Signal(&'c Signal<T>),
    Written(Prop<'c, T>, Box<dyn Fn(T) + 'c>),
    ReadOnly(Prop<'c, T>),
}

impl<'c, T: Clone + PartialEq + 'c> Bound<'c, T> {
    /// The value, tracked.
    pub(crate) fn get(&self) -> T {
        match self {
            Bound::Signal(signal) => signal.get(),
            Bound::Written(read, _) | Bound::ReadOnly(read) => read.get(),
        }
    }

    /// The value, untracked.
    pub(crate) fn get_untracked(&self) -> T {
        crate::reactive::untrack(|| self.get())
    }

    /// Change the value (asking its owner to, when controlled; doing
    /// nothing when read-only).
    pub(crate) fn set(&self, value: T) {
        match self {
            Bound::Signal(signal) => signal.set(value),
            Bound::Written(_, write) => write(value),
            Bound::ReadOnly(_) => {}
        }
    }

    /// A signal holding the value, for components whose internals edit a
    /// signal (a text field): the model's own when it is one, else a
    /// mirror kept in step both ways.
    pub(crate) fn as_signal(&'c self, cx: Scope<'c, '_>) -> &'c Signal<T> {
        if let Bound::Signal(signal) = self {
            return signal;
        }
        let mirror = cx.signal(self.get_untracked());
        // The owner's value into the mirror, and the mirror's changes out.
        cx.effect(move || self.get(), move |value, _| {
            if crate::reactive::untrack(|| mirror.get()) != *value {
                mirror.set(value.clone());
            }
        });
        cx.effect(move || mirror.get(), move |value, _| {
            if self.get_untracked() != *value {
                self.set(value.clone());
            }
        });
        mirror
    }
}

/// Anything a component can take as its value.
pub trait IntoModel<'a, T> {
    fn into_model(self) -> Model<'a, T>;
}

impl<'a, T> IntoModel<'a, T> for Model<'a, T> {
    fn into_model(self) -> Model<'a, T> {
        self
    }
}

impl<'a, T> IntoModel<'a, T> for &'a Signal<T> {
    fn into_model(self) -> Model<'a, T> {
        Model { kind: Kind::Signal(self) }
    }
}

impl<'a, T: Clone + 'a, F: Fn() -> T + 'a> IntoModel<'a, T> for F {
    /// Read-only: the component shows it.
    fn into_model(self) -> Model<'a, T> {
        Model { kind: Kind::ReadOnly(self.into_prop()) }
    }
}

impl<'a, T: Clone + 'a> IntoModel<'a, T> for &'a Memo<T> {
    fn into_model(self) -> Model<'a, T> {
        Model { kind: Kind::ReadOnly(self.into_prop()) }
    }
}

impl<'a, T: Clone + 'a> IntoModel<'a, T> for &'a ReadSignal<T> {
    fn into_model(self) -> Model<'a, T> {
        Model { kind: Kind::ReadOnly(self.into_prop()) }
    }
}

impl<'a, T> IntoModel<'a, T> for Prop<'a, T> {
    fn into_model(self) -> Model<'a, T> {
        Model { kind: Kind::ReadOnly(self) }
    }
}

macro_rules! constant_models {
    ($($ty:ty),*) => {
        $(impl<'a> IntoModel<'a, $ty> for $ty {
            /// A constant: shown, never changed.
            fn into_model(self) -> Model<'a, $ty> {
                Model { kind: Kind::ReadOnly(Prop::Value(self)) }
            }
        })*
    };
}

constant_models!(bool, f32, f64, usize, u32, i32, String);

impl<'a, T> IntoModel<'a, Option<T>> for Option<T> {
    fn into_model(self) -> Model<'a, Option<T>> {
        Model { kind: Kind::ReadOnly(Prop::Value(self)) }
    }
}

/// A value its owner keeps: the component shows `value` and asks
/// `on_change` to change it.
pub fn controlled<'a, T: 'a>(value: impl IntoProp<'a, T>, on_change: impl Fn(T) + 'a) -> Model<'a, T> {
    Model { kind: Kind::Bound(value.into_prop(), Box::new(on_change)) }
}

impl<'a, S> Store<'a, S> {
    /// One field of the store as a component's value: `read` gets it,
    /// `write` changes it in place.
    pub fn field<F: 'a>(&'a self, read: impl Fn(&S) -> F + 'a, write: impl Fn(&mut S, F) + 'a) -> Model<'a, F>
    where
        S: 'a,
    {
        let write = alloc::rc::Rc::new(write);
        controlled(move || self.with(&read), move |value| {
            let write = write.clone();
            self.update(move |state| write(state, value));
        })
    }
}
