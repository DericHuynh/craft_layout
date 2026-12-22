use craft_planes::*;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

/// Questions answered by hand.
#[derive(Clone, Default)]
struct Server { replies: Rc<RefCell<BTreeMap<u32, u32>>>, wakers: Rc<RefCell<BTreeMap<u32, Vec<Waker>>>> }
struct Reply { s: Server, q: u32 }
impl Future for Reply {
    type Output = u32;
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<u32> {
        match self.s.replies.borrow_mut().remove(&self.q) {
            Some(v) => Poll::Ready(v),
            None => { self.s.wakers.borrow_mut().entry(self.q).or_default().push(cx.waker().clone()); Poll::Pending }
        }
    }
}
impl Server {
    fn fetch(&self, q: u32) -> Reply { Reply { s: self.clone(), q } }
    fn answer(&self, cx: &mut Cx, q: u32, v: u32) {
        self.replies.borrow_mut().insert(q, v);
        for w in self.wakers.borrow_mut().remove(&q).into_iter().flatten() { w.wake() }
        cx.poll_ready();
    }
}
#[allow(dead_code)]
fn log<T>() -> (Rc<RefCell<Vec<T>>>, Rc<RefCell<Vec<T>>>) { let a = Rc::new(RefCell::new(Vec::new())); (a.clone(), a) }

struct Loud(Reply, bool);
impl Future for Loud { type Output = u32; fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<u32> { let r = Pin::new(&mut self.0).poll(cx); if r.is_ready() { self.1 = true } r } }
impl Drop for Loud { fn drop(&mut self) { if self.1 && self.0.q == 2 { self.1 = false; panic!("drop") } } }
/// A future whose destructor panics once it has answered ends its hold.
#[test]
fn a_future_whose_drop_panics_ends_its_hold() {
    let s = Server::default();
    let mut cx: Cx = Cx::new();
    let cx = &mut cx;
    let x = cx.input(1u32);
    let t = s.clone();
    let a = cx.resource(move |cx| cx[x], move |q| Loud(t.fetch(q), false));
    let (seen, l) = log();
    cx.effect(move |cx| cx[x], move |_, v| l.borrow_mut().push(v));
    cx.flush();
    s.answer(cx, 1, 10);
    cx[x] = 2;
    cx.flush();
    assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| s.answer(cx, 2, 20))).is_err());
    cx.flush();
    cx.poll_ready();
    assert!(!cx.is_pending(a));
    assert_eq!(*seen.borrow(), [1, 2]);
}

/// One whose destructor panics as a new question cancels it, as the effect's
/// sources are looked at: the effect runs, and asks the new question.
#[test]
fn a_future_whose_drop_panics_as_it_is_cancelled() {
    struct Bad(Reply);
    impl Future for Bad { type Output = u32; fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<u32> { Pin::new(&mut self.0).poll(cx) } }
    impl Drop for Bad { fn drop(&mut self) { if self.0.q == 2 { panic!("drop") } } }
    let s = Server::default();
    let mut cx: Cx = Cx::new();
    let cx = &mut cx;
    let x = cx.input(1u32);
    let t = s.clone();
    let a = cx.resource(move |cx| cx[x], move |q| Bad(t.fetch(q)));
    let (seen, l) = log();
    cx.effect(move |cx| (cx[x], cx[a]), move |_, v| l.borrow_mut().push(v));
    cx.flush();
    s.answer(cx, 1, 10);
    cx[x] = 2;
    cx.flush();
    cx[x] = 3;
    cx.flush();
    s.answer(cx, 3, 30);
    assert_eq!(*seen.borrow(), [(1, 10), (3, 30)]);
    assert!(!cx.is_pending(a));
}
