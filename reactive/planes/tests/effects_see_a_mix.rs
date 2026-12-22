//! Effects delivered during a hold with the new input and the old answer
//! (DESIGN.md, Holds: "an effect over held work waits and applies once at
//! commit").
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
fn an_effect_made_during_the_hold() {
    let s = Server::default();
    let mut cx: Cx = Cx::new();
    let cx = &mut cx;
    let x = cx.input(1u32);
    let t = s.clone();
    let r = cx.resource(move |cx| cx[x], move |q| t.fetch(q));
    cx.flush();
    s.answer(cx, 1, 10);
    cx[x] = 2;
    cx.flush();
    let (seen, l) = log();
    cx.effect(move |cx| (cx[x], cx[r]), move |_, v| l.borrow_mut().push(v));
    cx.flush();
    s.answer(cx, 2, 20);
    assert_eq!(*seen.borrow(), [(2, 20)]);
}
#[test]
fn an_effect_over_a_plain_async_cell() {
    let s = Server::default();
    let mut cx: Cx = Cx::new();
    let cx = &mut cx;
    let x = cx.input(1u32);
    let t = s.clone();
    let c = cx.derive(move |cx| t.fetch(cx[x]));
    let (seen, l) = log();
    cx.effect(move |cx| (cx[x], cx[c]), move |_, v| l.borrow_mut().push(v));
    cx.flush();
    s.answer(cx, 1, 10);
    cx[x] = 2;
    cx.flush();
    s.answer(cx, 2, 20);
    assert_eq!(*seen.borrow(), [(1, 10), (2, 20)]);
}
/// A first answer that landed in a hold, then was asked anew: the stale
/// answer (never committed) was read by rules as the latest.
#[test]
fn a_stale_first_answer() {
    let s = Server::default();
    let mut cx: Cx = Cx::new();
    let cx = &mut cx;
    let x = cx.input(1u32);
    let (t, u) = (s.clone(), s.clone());
    let a = cx.resource(move |cx| cx[x], move |q| t.fetch(q));
    let b = cx.resource(|_| 100u32, move |q| u.fetch(q));
    cx.effect(move |cx| (cx.latest(a.cell()).copied(), cx.latest(b.cell()).copied()), |_, _| {});
    let (seen, l) = log();
    cx.effect(move |cx| (cx[x], cx[a]), move |_, v| l.borrow_mut().push(v));
    cx.flush();
    s.answer(cx, 1, 10);
    cx[x] = 2;
    cx.flush();
    s.answer(cx, 2, 20);
    s.answer(cx, 100, 1);
    assert!(seen.borrow().iter().all(|v| v.1 == v.0 * 10), "{:?}", seen.borrow());
}
