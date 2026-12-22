//! `a`'s answer 2 lands, held; `b` asks about it. Then `a` answers 1 again
//! at once: equal to the committed answer, so nobody is told, though rules
//! read the landed 2. `b` shows the answer about 2 for ever.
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
fn a_dependent_question_follows() {
    let s = Server::default();
    let mut cx: Cx = Cx::new();
    let cx = &mut cx;
    let x = cx.input(1u32);
    let (t, u) = (s.clone(), s.clone());
    let a = cx.resource(move |cx| cx[x], move |q| t.fetch(q));
    let b = cx.resource(move |cx| cx[a] * 100, move |q| u.fetch(q));
    cx.flush();
    s.answer(cx, 1, 1);
    s.answer(cx, 100, 100);
    assert_eq!((cx[a], cx[b]), (1, 100));
    cx[x] = 2;
    cx.flush();
    s.answer(cx, 2, 2);
    s.cache.borrow_mut().insert(1, 1);
    cx[x] = 1;
    cx.flush();
    for q in [200, 100] { s.answer(cx, q, q) }
    assert_eq!((cx[a], cx[b]), (1, 100), "b is about a");
}
