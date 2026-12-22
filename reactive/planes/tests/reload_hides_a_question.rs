//! A quiet `reload` still in flight makes the NEXT question quiet too: it
//! is not pending, its writes are not held, and effects see the new input
//! with the old answer. A reload whose fetch panicked stays marked, and
//! hides an unrelated resource's hold.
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
fn a_question_after_a_reload_is_held() {
    let s = Server::default();
    let mut cx: Cx = Cx::new();
    let cx = &mut cx;
    let user = cx.input(1u32);
    let t = s.clone();
    let r = cx.resource(move |cx| cx[user], move |q| t.fetch(q));
    let (seen, l) = log();
    cx.effect(move |cx| (cx[user], cx[r]), move |_, v| l.borrow_mut().push(v));
    cx.flush();
    s.answer(cx, 1, 10);
    cx.reload(r);
    cx.flush();
    cx.transaction(|cx| cx[user] = 2);
    assert!(cx.is_pending(r), "a new question");
    s.answer(cx, 2, 20);
    assert_eq!(*seen.borrow(), [(1, 10), (2, 20)]);
}
#[test]
fn a_reload_after_a_question_keeps_its_hold() {
    let s = Server::default();
    let mut cx: Cx = Cx::new();
    let cx = &mut cx;
    let user = cx.input(1u32);
    let t = s.clone();
    let r = cx.resource(move |cx| cx[user], move |q| t.fetch(q));
    let (seen, l) = log();
    cx.effect(move |cx| (cx[user], cx[r]), move |_, v| l.borrow_mut().push(v));
    cx.flush();
    s.answer(cx, 1, 10);
    cx.transaction(|cx| cx[user] = 2);
    cx.reload(r);
    cx.flush();
    assert!(cx.is_pending(r), "still the new question");
    s.answer(cx, 2, 20);
    assert_eq!(*seen.borrow(), [(1, 10), (2, 20)]);
}
#[test]
fn a_reload_that_panicked_hides_no_other_hold() {
    let s = Server::default();
    let mut cx: Cx = Cx::new();
    let cx = &mut cx;
    let t = s.clone();
    let bad = cx.resource(|_| 50u32, move |q| { let f = t.fetch(q); async move { let v = f.await; assert!(v != 13); v } });
    let x = cx.input(1u32);
    let t = s.clone();
    let r = cx.resource(move |cx| cx[x], move |q| t.fetch(q));
    let (seen, l) = log();
    cx.effect(move |cx| (cx[x], cx[r]), move |_, v| l.borrow_mut().push(v));
    cx.flush();
    s.answer(cx, 50, 1);
    s.answer(cx, 1, 10);
    cx.reload(bad);
    assert!(panics(|| s.answer(cx, 50, 13)));
    cx[x] = 2;
    cx.flush();
    s.answer(cx, 2, 20);
    assert_eq!(*seen.borrow(), [(1, 10), (2, 20)]);
}
