//! `reset(h)` bumps the reload counter of a DISPOSED resource, whose input
//! slot now holds a user's `u64`: the user's value is changed (or the reset
//! panics reading the dead cell).
#![allow(dead_code)]
use craft_planes::*;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

/// Questions answered by hand; those in `cache` answer at once.
#[derive(Clone, Default)]
struct Server { replies: Rc<RefCell<BTreeMap<u32, u32>>>, wakers: Rc<RefCell<BTreeMap<u32, Vec<Waker>>>>, started: Rc<RefCell<Vec<u32>>>, cache: Rc<RefCell<BTreeMap<u32, u32>>> }
struct Reply { s: Server, q: u32 }
impl Future for Reply {
    type Output = u32;
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<u32> {
        if let Some(v) = self.s.cache.borrow().get(&self.q) { return Poll::Ready(*v) }
        match self.s.replies.borrow_mut().remove(&self.q) {
            Some(v) => Poll::Ready(v),
            None => { self.s.wakers.borrow_mut().entry(self.q).or_default().push(cx.waker().clone()); Poll::Pending }
        }
    }
}
impl Server {
    fn fetch(&self, q: u32) -> Reply { self.started.borrow_mut().push(q); Reply { s: self.clone(), q } }
    fn answer(&self, cx: &mut Cx, q: u32, v: u32) {
        self.replies.borrow_mut().insert(q, v);
        for w in self.wakers.borrow_mut().remove(&q).into_iter().flatten() { w.wake() }
        cx.poll_ready();
    }
}
#[allow(dead_code)]
fn log<T>() -> (Rc<RefCell<Vec<T>>>, Rc<RefCell<Vec<T>>>) { let a = Rc::new(RefCell::new(Vec::new())); (a.clone(), a) }
#[allow(dead_code)]
fn panics(f: impl FnOnce()) -> bool { std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).is_err() }
#[allow(dead_code)]
type Count = Rc<Cell<u32>>;

#[test]
fn reset_does_not_write_a_users_input() {
    let s = Server::default();
    let mut cx: Cx = Cx::new();
    let cx = &mut cx;
    s.cache.borrow_mut().insert(1, 5);
    let t = s.clone();
    let (scope, _) = cx.scope(|cx| { cx.resource(|_| 1u32, move |q| t.fetch(q)); });
    cx.dispose(scope);
    cx.flush();
    let x = cx.input(100u64);
    let view = cx.derive(move |cx| cx[x]);
    assert_eq!(cx[view], 100);
    let panicked = panics(|| cx.reset(view));
    assert_eq!((cx[x], panicked), (100, false), "`view` reads no resource");
}
