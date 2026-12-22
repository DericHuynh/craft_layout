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

/// An effect's apply reads a held cell from outside, then a cell made over
/// it for the first time; the hold ends in the same flush, another stays.
#[test]
fn read_in_an_apply_before_the_commit() {
    let s = Server::default();
    let mut cx: Cx = Cx::new();
    let cx = &mut cx;
    let (x, y, t0) = (cx.input(1u32), cx.input(101u32), cx.input(0u32));
    let (t, u) = (s.clone(), s.clone());
    let a = cx.resource(move |cx| cx[x], move |q| t.fetch(q));
    let b = cx.resource(move |cx| cx[y], move |q| u.fetch(q));
    let d = cx.derive(move |cx| cx[a] + 1);
    let p = cx.derive(move |cx| cx[d] + 1);
    let on = cx.input(false);
    cx.effect(move |cx| cx[t0], move |cx, _| { if cx[on] { let _ = (cx[d], cx[p]); } });
    cx.effect(move |cx| cx[b], |_, _| {});
    cx.flush();
    s.answer(cx, 1, 10);
    s.answer(cx, 101, 1010);
    assert_eq!(cx[d], 11);
    cx[on] = true;
    cx.transaction(|cx| { cx[x] = 2; cx[y] = 102; });
    cx[t0] = 1;
    s.answer(cx, 2, 20);
    cx.flush();
    assert_eq!(cx[a], 20);
    assert_eq!(cx[p], 22);
}
