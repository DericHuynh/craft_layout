//! Projections shared by inputs, indexed fields, nested scopes and lenses.
use super::{Binding, Ctx};
use crate::rx::{Place, PlaceMut};

/// Read a place in a reactive property. The returned function captures the
/// handle, so a property subscribes when read and has no separate mirror.
pub trait ReadBinding<'b>: Place<'b> + Sized + 'b {
    /// Convert the current value to a reactive property.
    fn read(self) -> impl Fn(&Ctx<'b>) -> Self::Value + 'b
    where
        Self::Value: Clone,
    {
        move |cx| self.get_in(cx).clone()
    }

    /// Compute a property from a reference, without copying the source.
    fn project<U>(self, f: impl Fn(&Self::Value) -> U + 'b) -> impl Fn(&Ctx<'b>) -> U + 'b {
        move |cx| f(self.get_in(cx))
    }

    /// A short-circuit OR. While the first place is true this does not
    /// subscribe to the second.
    fn or(self, other: impl Place<'b, Value = bool> + 'b) -> impl Fn(&Ctx<'b>) -> bool + 'b
    where
        Self: Place<'b, Value = bool>,
    {
        move |cx| *self.get_in(cx) || *other.get_in(cx)
    }

    /// A short-circuit AND. The second place is read only when needed.
    fn and(self, other: impl Place<'b, Value = bool> + 'b) -> impl Fn(&Ctx<'b>) -> bool + 'b
    where
        Self: Place<'b, Value = bool>,
    {
        move |cx| *self.get_in(cx) && *other.get_in(cx)
    }
}
impl<'b, P: Place<'b> + 'b> ReadBinding<'b> for P {}

/// Adapt a writable handle to another control value. The component
/// resolves this as a normal split binding, including refusal and observer
/// semantics. The source's own writes do not fire change callbacks.
pub trait WriteBinding<'b>: PlaceMut<'b> + Copy + 'b {
    /// Convert a control's displayed value in both directions.
    fn map_both<U: 'static>(
        self,
        get: impl Fn(Self::Value) -> U + 'b,
        set: impl Fn(U) -> Self::Value + 'b,
    ) -> Binding<'b, U>
    where
        Self::Value: Clone,
    {
        Binding::split(
            move |cx| get(self.get_in(cx).clone()),
            move |cx, value| *self.get_mut_in(cx) = set(value),
        )
    }

    /// Edit an opposite boolean, for example an Enabled switch over a
    /// `disabled` flag.
    fn inverted(self) -> Binding<'b, bool>
    where
        Self: PlaceMut<'b, Value = bool>,
    {
        self.map_both(|v| !v, |v| !v)
    }

    /// Give a control that accepts an optional selection a required value.
    /// Clearing is refused, preserving the current selection.
    fn optional(self) -> Binding<'b, Option<Self::Value>>
    where
        Self::Value: Clone,
    {
        Binding::split(
            move |cx| Some(self.get_in(cx).clone()),
            move |cx, value| {
                if let Some(value) = value {
                    *self.get_mut_in(cx) = value
                }
            },
        )
    }
}
impl<'b, P: PlaceMut<'b> + Copy + 'b> WriteBinding<'b> for P {}
