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

/// A rule that once read `x` ahead of its hold (`unheld`), or asked
/// `is_pending`, reads it as any in a later run: it is held.
#[test]
fn a_rule_that_probed_once_is_held_later() {
    let s = Server::default();
    let mut cx: Cx = Cx::new();
    let cx = &mut cx;
    let (x, ahead) = (cx.input(1u32), cx.input(true));
    let t = s.clone();
    let a = cx.resource(move |cx| cx[x], move |q| t.fetch(q));
    let (seen, l) = log();
    cx.effect(move |cx| if cx[ahead] { (cx.unheld(|cx| cx[x]), 0) } else { (cx[x], cx[a]) }, move |_, v| l.borrow_mut().push(v));
    cx.flush();
    s.answer(cx, 1, 10);
    cx[ahead] = false;
    cx.flush();
    assert_eq!(*seen.borrow(), [(1, 0), (1, 10)]);
    cx[x] = 2;
    cx.flush();
    s.answer(cx, 2, 20);
    assert_eq!(*seen.borrow(), [(1, 0), (1, 10), (2, 20)]);
}
#[test]
fn a_rule_that_asked_pending_once_is_held_later() {
    let s = Server::default();
    let mut cx: Cx = Cx::new();
    let cx = &mut cx;
    let (x, y, ask) = (cx.input(1u32), cx.input(101u32), cx.input(true));
    let (t, u) = (s.clone(), s.clone());
    let a = cx.resource(move |cx| cx[x], move |q| t.fetch(q));
    let b = cx.resource(move |cx| cx[x] + 100, move |q| u.fetch(q));
    let _ = y;
    let (seen, l) = log();
    cx.effect(move |cx| if cx[ask] { (cx.is_pending(a) as u32, cx.is_pending(b) as u32) } else { (cx[a], cx[b]) }, move |_, v| l.borrow_mut().push(v));
    cx.flush();
    s.answer(cx, 1, 10);
    s.answer(cx, 101, 1010);
    cx[ask] = false;
    cx.flush();
    seen.borrow_mut().clear();
    cx[x] = 2;
    cx.flush();
    s.answer(cx, 2, 20);
    s.answer(cx, 102, 1020);
    assert_eq!(*seen.borrow(), [(20, 1020)]);
}
