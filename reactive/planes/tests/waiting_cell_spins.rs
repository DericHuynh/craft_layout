//! An async cell whose future stops on a cell with no answer is run again
//! at once, over and over, until `poll_ready`'s budget is gone, then the
//! host is notified to call it again: each run fetches again. And a cell
//! asked again by a read meanwhile has its new fetch thrown away.
#![cfg(feature = "std")]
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
fn a_waiting_future_runs_again_only_when_its_answer_lands() {
    let s = Server::default();
    let mut cx: Cx = Cx::new();
    let cx = &mut cx;
    let runs = Count::default();
    let t = s.clone();
    let slow = cx.derive(move |_| t.fetch(99));
    let (t, r) = (s.clone(), runs.clone());
    let c = cx.derive(move |_| { r.set(r.get() + 1); let f = t.fetch(1); async move { let v = f.await; v + slow.get() } });
    cx.effect(move |cx| cx[c], |_, _| {});
    cx.flush();
    s.cache.borrow_mut().insert(1, 7);
    s.answer(cx, 1, 7);
    assert_eq!((runs.get(), cx.has_ready_tasks()), (1, false), "ran again with no answer landed");
    s.answer(cx, 99, 1);
    assert_eq!(cx[c], 8);
    assert_eq!(runs.get(), 2);
}
#[test]
fn a_waiting_rule_runs_again_only_when_its_answer_lands() {
    let s = Server::default();
    let mut cx: Cx = Cx::new();
    let cx = &mut cx;
    let runs = Count::default();
    let t = s.clone();
    let slow = cx.derive(move |_| t.fetch(99));
    let which = cx.input(false);
    let (t, r) = (s.clone(), runs.clone());
    let c = cx.derive(move |cx| { r.set(r.get() + 1); let q = if cx[which] { cx[slow] } else { 1 }; t.fetch(q) });
    let _ = cx.latest(c);
    cx[which] = true;
    cx.flush();
    s.answer(cx, 1, 7);
    assert!(runs.get() <= 3, "ran {} times", runs.get());
}
#[test]
fn a_cell_read_meanwhile_keeps_its_new_fetch() {
    let s = Server::default();
    let mut cx: Cx = Cx::new();
    let cx = &mut cx;
    let x = cx.input(1u32);
    let (t, u) = (s.clone(), s.clone());
    let slow = cx.derive(move |_| t.fetch(99));
    let c = cx.derive(move |cx| { let q = cx[x]; let f = u.fetch(q); async move { let v = f.await; if q == 1 { v + slow.get() } else { v } } });
    let _ = cx.latest(c);
    s.cache.borrow_mut().insert(1, 1);
    s.answer(cx, 1, 1);
    cx[x] = 2;
    let _ = cx.latest(c);
    let _ = cx.latest(slow);
    s.answer(cx, 99, 1);
    assert_eq!(s.started.borrow().iter().filter(|q| **q == 2).count(), 1, "question 2 asked once: {:?}", s.started.borrow());
}
