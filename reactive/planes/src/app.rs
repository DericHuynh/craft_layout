//! `App`, a root that lives across events, and `lens`, a part of a place.

use super::*;

/// An app's event handler.
type OnEvent<E> = Box<dyn FnMut(&mut Cx, E)>;

/// A root that lives across events: the host's side of an application.
/// `setup` builds the graph and returns the event handler; the app owns
/// both. Each [`send`](App::send) runs the handler in a transaction.
pub struct App<E> {
    // Dropped before the context that owns what its handles name.
    handler: Option<OnEvent<E>>,
    cx: Cx,
}

impl<E> App<E> {
    /// Builds the graph and the event handler (in a transaction).
    pub fn new(setup: impl FnOnce(&mut Cx) -> OnEvent<E>) -> Self {
        let mut cx = Cx::new();
        let handler = cx.transaction(setup);
        App { handler: Some(handler), cx }
    }

    /// Handles an event in a transaction; effects deliver at its end.
    pub fn send(&mut self, event: E) {
        let mut handler = self.handler.take().expect("`send` is not re-entered");
        self.cx.transaction(|cx| handler(cx, event));
        self.handler = Some(handler);
    }

    /// Polls the woken futures ([`Cx::poll_ready`]); how many.
    #[cfg(feature = "std")]
    pub fn poll(&mut self) -> usize { self.cx.poll_ready() }

    /// The context, to read (a host showing state).
    pub fn cx(&self) -> &Cx { &self.cx }
}

impl<E> Drop for App<E> {
    fn drop(&mut self) {
        // The handler (and what it owns) goes before the context.
        self.handler = None;
    }
}

/// A part of a place as a place ([`lens`]): `cx[l]` reads the part,
/// `cx[l] = v` writes it. Reads track the whole place, as reading it
/// would; a write marks it as a write to the place.
pub struct Lens<H, G, P> { place: H, get: G, get_mut: P }
impl<H: Copy, G: Copy, P: Copy> Clone for Lens<H, G, P> { fn clone(&self) -> Self { *self } }
impl<H: Copy, G: Copy, P: Copy> Copy for Lens<H, G, P> {}

impl<H, G, P> Lens<H, G, P> {
    /// Its place, its getter and its mutable getter: for a layer that reads
    /// places its own way (a place behind a trait object).
    pub fn parts(&self) -> (&H, &G, &P) { (&self.place, &self.get, &self.get_mut) }
}

/// The part of `place` that `get` and `get_mut` reach: `lens(entry, |t|
/// &t.title, |t| &mut t.title)` reads and writes a title, and what binds
/// to a place binds to it.
pub fn lens<H, T: ?Sized, U: ?Sized, G: Fn(&T) -> &U, P: Fn(&mut T) -> &mut U>(place: H, get: G, get_mut: P) -> Lens<H, G, P> { Lens { place, get, get_mut } }

impl<M: Mode, B: Brand, H, T: ?Sized + 'static, U: ?Sized, G: Fn(&T) -> &U, P> Index<Lens<H, G, P>> for Cx<M, B> where Self: Index<H, Output = T> {
    type Output = U;
    fn index(&self, l: Lens<H, G, P>) -> &U { (l.get)(&self[l.place]) }
}

impl<M: Mode, B: Brand, H, T: ?Sized + 'static, U: ?Sized, G: Fn(&T) -> &U, P: Fn(&mut T) -> &mut U> IndexMut<Lens<H, G, P>> for Cx<M, B> where Self: IndexMut<H, Output = T> {
    fn index_mut(&mut self, l: Lens<H, G, P>) -> &mut U { (l.get_mut)(&mut self[l.place]) }
}
