//! Items that load a page at a time ([`Ui::async_items`], React Aria's
//! `useAsyncList`): the first page for a query, then the next one after a
//! cursor when the list nears its end ([`AsyncItems::load_more`]). A new
//! query cancels the load in flight (its task is dropped, and an answer
//! for it would be refused: [`Pages`]); a cursor is asked for once.
//! Loads are tasks, so the harness's clock drives them (`wait:200`).

#[allow(unused_imports)]
use super::*;
use super::collection::{Pages, Ticket};
use core::cell::RefCell;

/// A page of items and the cursor of the page after it (`None`: the last).
#[derive(Clone, Debug, PartialEq)]
pub struct Page<T, C> {
    /// The page's items, in order.
    pub items: Vec<T>,
    /// Where the next page starts; `None` when this was the last.
    pub cursor: Option<C>,
}

impl<T, C> Page<T, C> {
    /// `items`, with more after them from `cursor`.
    pub fn more(items: Vec<T>, cursor: C) -> Self { Page { items, cursor: Some(cursor) } }
    /// `items`, the last page.
    pub fn last(items: Vec<T>) -> Self { Page { items, cursor: None } }
}

/// Items loading a page at a time (see the [module](self)).
pub struct AsyncItems<'b, T: 'static, C: 'static> {
    /// The items of the pages landed, in order.
    pub items: Input<'b, Vec<T>>,
    loading: Input<'b, bool>,
    more: Input<'b, bool>,
    started: Input<'b, u64>,
    reloads: Input<'b, u64>,
    pages: &'b RefCell<Pages<C>>,
    run: &'b dyn Fn(&mut Ui<'b>, Ticket<C>),
}

impl<'b, T: Clone + 'static, C: Clone + PartialEq + 'static> AsyncItems<'b, T, C> {
    /// The items landed (tracked).
    pub fn get<'a>(&self, cx: &'a Ctx<'b>) -> &'a Vec<T> { &cx[self.items] }
    /// Whether a page is loading (tracked).
    pub fn is_loading(&self, cx: &Ctx<'b>) -> bool { cx[self.loading] }
    /// Whether there is a page after those landed (tracked).
    pub fn has_more(&self, cx: &Ctx<'b>) -> bool { cx[self.more] }
    /// How many loads have started (tracked): a test's count.
    pub fn loads(&self, cx: &Ctx<'b>) -> u64 { cx[self.started] }
    /// Loads the next page, unless one is loading, the last has landed,
    /// or its cursor was asked for already.
    pub fn load_more(&self, cx: &mut Ui<'b>) {
        let ticket = self.pages.borrow_mut().more();
        if let Some(t) = ticket { (self.run)(cx, t); }
    }
    /// Loads the first page again for the same query, cancelling what is
    /// loading.
    pub fn reload(&self, cx: &mut Ui<'b>) { cx[self.reloads] += 1; }
}

impl<'b> Ui<'b> {
    /// Items that load a page at a time: `load(query, cursor)` gives a
    /// page for the query (from its first, `None`, or after a cursor).
    /// When `query` changes, the load in flight is cancelled and the first
    /// page loads; the items shown stay until it lands. See [`AsyncItems`].
    pub fn async_items<Q, T, C, F>(&mut self, query: impl Fn(&Ctx<'b>) -> Q + 'b, load: impl Fn(Q, Option<C>) -> F + 'b) -> &'b AsyncItems<'b, T, C>
    where Q: PartialEq + Clone + 'static, T: Clone + 'static, C: Clone + PartialEq + 'static, F: core::future::Future<Output = Page<T, C>> + 'b {
        self.async_items_cancellable(query, move |q, cursor, _| load(q, cursor))
    }

    /// The cancellation signal also reaches background or transport work
    /// that can outlive the dropped future.
    pub fn async_items_cancellable<Q,T,C,F>(&mut self, query: impl Fn(&Ctx<'b>) -> Q + 'b, load: impl Fn(Q,Option<C>,Cancellation) -> F + 'b) -> &'b AsyncItems<'b,T,C>
    where Q: PartialEq + Clone + 'static, T: Clone + 'static, C: Clone + PartialEq + 'static, F: core::future::Future<Output=Page<T,C>> + 'b {
        let items = self.input(Vec::<T>::new());
        let loading = self.input(false);
        let more = self.input(false);
        let started = self.input(0u64);
        let reloads = self.input(0u64);
        let pages: &'b RefCell<Pages<C>> = self.alloc(RefCell::new(Pages::new()));
        let asked: &'b RefCell<Option<Q>> = self.alloc(RefCell::new(None));
        let running = work::Latest::new(self);
        let load = self.alloc(load);
        let run = move |cx: &mut Ui<'b>, ticket: Ticket<C>| {
            let Some(q) = asked.borrow().clone() else { return };

            cx[loading] = true;
            cx[started] += 1;
            let cursor = ticket.cursor.clone();
            running.fetch(cx, move |cancel| load(q, cursor, cancel), move |cx, page: Page<T, C>| {
                    // A stale ticket (a newer query) shows nothing.
                    if !pages.borrow_mut().land(&ticket, page.cursor) { return; }
                    if ticket.is_more() { cx[items].extend(page.items); } else { cx[items] = page.items; }
                    cx[more] = pages.borrow().has_more();
                    cx[loading] = false;
            });
        };
        let run: &'b dyn Fn(&mut Ui<'b>, Ticket<C>) = self.alloc(run);
        self.effect(move |cx| (query(cx), cx[reloads]), move |cx, (q, _)| {
            pages.borrow_mut().cancel();
            *asked.borrow_mut() = Some(q);
            let ticket = pages.borrow_mut().start();
            run(cx, ticket);
        });
        self.on_cleanup(move |_| { pages.borrow_mut().cancel(); });
        self.alloc(AsyncItems { items, loading, more, started, reloads, pages, run })
    }
}
