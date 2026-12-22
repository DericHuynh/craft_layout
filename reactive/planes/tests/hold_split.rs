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

/// What joined two holds ends: the answer that landed shows, though the
/// other fetch never ends.
#[test]
fn what_joined_two_holds_is_disposed() {
    let s = Server::default();
    let mut cx: Cx = Cx::new();
    let cx = &mut cx;
    let (x, y) = (cx.input(1u32), cx.input(101u32));
    let (t, u) = (s.clone(), s.clone());
    let a = cx.resource(move |cx| cx[x], move |q| t.fetch(q));
    let b = cx.resource(move |cx| cx[y], move |q| u.fetch(q));
    let (seen, l) = log();
    cx.effect(move |cx| cx[a], move |_, v| l.borrow_mut().push(v));
    let (scope, _) = cx.scope(|cx| cx.effect(move |cx| (cx[a], cx[b]), |_, _| {}));
    cx.flush();
    s.answer(cx, 1, 10);
    s.answer(cx, 101, 1010);
    cx.transaction(|cx| { cx[x] = 2; cx[y] = 102; });
    s.answer(cx, 2, 20);
    assert_eq!(*seen.borrow(), [10]);
    cx.dispose(scope);
    cx.flush();
    cx.poll_ready();
    cx.flush();
    assert_eq!(cx[a], 20);
    assert_eq!(*seen.borrow(), [10, 20]);
}
/// The rule that joined them reads one of them no more.
#[test]
fn what_joined_two_holds_reads_one_no_more() {
    let s = Server::default();
    let mut cx: Cx = Cx::new();
    let cx = &mut cx;
    let (x, y, both) = (cx.input(1u32), cx.input(101u32), cx.input(true));
    let (t, u) = (s.clone(), s.clone());
    let a = cx.resource(move |cx| cx[x], move |q| t.fetch(q));
    let b = cx.resource(move |cx| cx[y], move |q| u.fetch(q));
    let (seen, l) = log();
    cx.effect(move |cx| cx[a], move |_, v| l.borrow_mut().push(v));
    let d = cx.derive(move |cx| if cx[both] { cx[a] + cx[b] } else { 0 });
    cx.flush();
    s.answer(cx, 1, 10);
    s.answer(cx, 101, 1010);
    cx[d];
    cx.transaction(|cx| { cx[x] = 2; cx[y] = 102; });
    s.answer(cx, 2, 20);
    assert_eq!(*seen.borrow(), [10]);
    let e = cx.derive(move |cx| cx[d]);
    cx[both] = false;
    cx.flush();
    cx[e]; cx[d];
    cx.poll_ready();
    cx.flush();
    assert_eq!(*seen.borrow(), [10, 20]);
}
/// A resource asks something else before its answer came: the input it no
/// longer reads is held no more.
#[test]
fn an_input_no_longer_asked_about() {
    let s = Server::default();
    let mut cx: Cx = Cx::new();
    let cx = &mut cx;
    let (x, on) = (cx.input(1u32), cx.input(true));
    let t = s.clone();
    let a = cx.resource(move |cx| if cx[on] { cx[x] } else { 1000 }, move |q| t.fetch(q));
    let (seen, l) = log();
    cx.effect(move |cx| cx[x], move |_, v| l.borrow_mut().push(v));
    cx.flush();
    s.answer(cx, 1, 10);
    cx[x] = 2;
    cx.flush();
    assert_eq!(*seen.borrow(), [1]);
    cx[on] = false;
    cx.flush();
    cx.poll_ready();
    cx[x] = 3;
    cx.flush();
    cx.poll_ready();
    let _ = a;
    assert_eq!(*seen.borrow(), [1, 2, 3]);
}
