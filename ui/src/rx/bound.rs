//! Places a component reads and writes where the app keeps them (`Bound`):
//! a cell, a collection's entry, a part of either through a lens. Behind a
//! trait object, so any number of closures capture one `&'b dyn PlaceMut`.
//!
//! A place of scope `'b` is read from any scope within it (`'b: 'c`), as
//! the engine's handles are ([`craft_planes::Under`]).

use super::{Ctx, Derived, Input};
use craft_planes::{Entry, Field, Lens, Writable};
use core::ops::{Index, IndexMut};

/// A place of a `Value`, made in scope `'b`, read from scopes within it.
pub trait Place<'b> {
    /// The type of what it holds.
    type Value: ?Sized + 'static;
    /// Its value, read in `cx` (tracked, in a rule).
    fn get_in<'a, 'c>(&self, cx: &'a Ctx<'c>) -> &'a Self::Value where 'b: 'c;
}

/// A place that can be written.
pub trait PlaceMut<'b>: Place<'b> {
    /// A direct input, when available, for host APIs that require a cell.
    #[doc(hidden)]
    fn direct_input(&self) -> Option<Input<'b, Self::Value>> where Self::Value: Sized { None }

    /// Its value, to write in `cx` (its readers run again).
    fn get_mut_in<'a, 'c>(&self, cx: &'a mut Ctx<'c>) -> &'a mut Self::Value where 'b: 'c;
}

/// A place of an enclosing scope `'b`, as one of any scope `'c` within it:
/// to give a component built in an inner scope (a popover's content) a
/// place its owner keeps.
#[derive(Clone, Copy)]
pub struct Outer<'b, P: ?Sized>(pub &'b P);

impl<'b: 'c, 'c, P: Place<'b> + ?Sized> Place<'c> for Outer<'b, P> {
    type Value = P::Value;
    #[inline]
    fn get_in<'a, 'd>(&self, cx: &'a Ctx<'d>) -> &'a P::Value where 'c: 'd { self.0.get_in(cx) }
}
impl<'b: 'c, 'c, P: PlaceMut<'b> + ?Sized> PlaceMut<'c> for Outer<'b, P> {
    #[inline]
    fn get_mut_in<'a, 'd>(&self, cx: &'a mut Ctx<'d>) -> &'a mut P::Value where 'c: 'd { self.0.get_mut_in(cx) }
}

impl<'s: 'b, 'b, T: 'static> Place<'b> for Input<'s, T> {
    type Value = T;
    #[inline]
    fn get_in<'a, 'c>(&self, cx: &'a Ctx<'c>) -> &'a T where 'b: 'c { &cx[*self] }
}
impl<'s: 'b, 'b, T: 'static> PlaceMut<'b> for Input<'s, T> {
    fn direct_input(&self) -> Option<Input<'b, T>> { Some(self.within()) }

    #[inline]
    fn get_mut_in<'a, 'c>(&self, cx: &'a mut Ctx<'c>) -> &'a mut T where 'b: 'c { &mut cx[*self] }
}

impl<'s: 'b, 'b, T: 'static> Place<'b> for Derived<'s, T> {
    type Value = T;
    #[inline]
    fn get_in<'a, 'c>(&self, cx: &'a Ctx<'c>) -> &'a T where 'b: 'c { &cx[*self] }
}

impl<'s: 'b, 'b, T: 'static> Place<'b> for Writable<T, super::Brand<'s>> {
    type Value = T;
    #[inline]
    fn get_in<'a, 'c>(&self, cx: &'a Ctx<'c>) -> &'a T where 'b: 'c { &cx[*self] }
}
impl<'s: 'b, 'b, T: 'static> PlaceMut<'b> for Writable<T, super::Brand<'s>> {
    #[inline]
    fn get_mut_in<'a, 'c>(&self, cx: &'a mut Ctx<'c>) -> &'a mut T where 'b: 'c { &mut cx[*self] }
}

impl<'s: 'b, 'b, R: 'static, F: 'static> Place<'b> for Field<R, F, super::Brand<'s>> {
    type Value = F;
    #[inline]
    fn get_in<'a, 'c>(&self, cx: &'a Ctx<'c>) -> &'a F where 'b: 'c { &cx[*self] }
}
impl<'s: 'b, 'b, R: 'static, F: 'static> PlaceMut<'b> for Field<R, F, super::Brand<'s>> {
    #[inline]
    fn get_mut_in<'a, 'c>(&self, cx: &'a mut Ctx<'c>) -> &'a mut F where 'b: 'c { &mut cx[*self] }
}

impl<'s: 'b, 'b, K: Ord + Clone + 'static, V: 'static> Place<'b> for Entry<K, V, super::Brand<'s>> {
    type Value = V;
    #[inline]
    fn get_in<'a, 'c>(&self, cx: &'a Ctx<'c>) -> &'a V where 'b: 'c { &cx[self] }
}
impl<'s: 'b, 'b, K: Ord + Clone + 'static, V: 'static> PlaceMut<'b> for Entry<K, V, super::Brand<'s>> {
    #[inline]
    fn get_mut_in<'a, 'c>(&self, cx: &'a mut Ctx<'c>) -> &'a mut V where 'b: 'c { &mut cx[self] }
}

impl<'b, P: Place<'b> + ?Sized> Place<'b> for &P {
    type Value = P::Value;
    #[inline]
    fn get_in<'a, 'c>(&self, cx: &'a Ctx<'c>) -> &'a P::Value where 'b: 'c { (**self).get_in(cx) }
}
impl<'b, P: PlaceMut<'b> + ?Sized> PlaceMut<'b> for &P {
    #[inline]
    fn get_mut_in<'a, 'c>(&self, cx: &'a mut Ctx<'c>) -> &'a mut P::Value where 'b: 'c { (**self).get_mut_in(cx) }
}

impl<'b, H: Place<'b>, U: ?Sized + 'static, G: Fn(&H::Value) -> &U, P> Place<'b> for Lens<H, G, P> {
    type Value = U;
    #[inline]
    fn get_in<'a, 'c>(&self, cx: &'a Ctx<'c>) -> &'a U where 'b: 'c {
        let (place, get, _) = self.parts();
        get(place.get_in(cx))
    }
}
impl<'b, H: PlaceMut<'b>, U: ?Sized + 'static, G: Fn(&H::Value) -> &U, P: Fn(&mut H::Value) -> &mut U> PlaceMut<'b> for Lens<H, G, P> {
    #[inline]
    fn get_mut_in<'a, 'c>(&self, cx: &'a mut Ctx<'c>) -> &'a mut U where 'b: 'c {
        let (place, _, get_mut) = self.parts();
        get_mut(place.get_mut_in(cx))
    }
}

/// `cx[bound]`: a bound place read in a scope within its own.
impl<'b: 'c, 'c, 'x, T: ?Sized + 'static> Index<&'x dyn PlaceMut<'b, Value = T>> for craft_planes::Cx<craft_planes::Local, craft_planes::Fresh<'static, 'c, '_>> {
    type Output = T;
    #[inline]
    fn index(&self, place: &'x dyn PlaceMut<'b, Value = T>) -> &T { place.get_in(self.flat_ref()) }
}

/// `cx[bound] = v`.
impl<'b: 'c, 'c, 'x, T: ?Sized + 'static> IndexMut<&'x dyn PlaceMut<'b, Value = T>> for craft_planes::Cx<craft_planes::Local, craft_planes::Fresh<'static, 'c, '_>> {
    #[inline]
    fn index_mut(&mut self, place: &'x dyn PlaceMut<'b, Value = T>) -> &mut T { place.get_mut_in(self.flat()) }
}
