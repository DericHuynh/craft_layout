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

/// An input of a snapshot ends while its transaction runs: a conflict, as
/// any other change, and nothing is written.
#[test]
fn a_snapshot_of_an_input_that_ended_conflicts() {
    let s = Server::default();
    let mut cx: Cx = Cx::new();
    let cx = &mut cx;
    let kept = cx.input(1u32);
    let (scope, y) = cx.scope(|cx| cx.input(5u32));
    let reply = s.fetch(1);
    let receipt = cx.unified().snapshot(y).and(kept).transaction(async move |tx| {
        let v = reply.await;
        tx.set(kept, v);
    });
    cx.dispose(scope);
    cx.flush();
    s.answer(cx, 1, 9);
    assert_eq!(receipt.take(), Some(Err(unified::SnapshotError::Conflict)));
    assert_eq!(cx[kept], 1);
}
