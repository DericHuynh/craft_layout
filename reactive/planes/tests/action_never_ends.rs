//! An action waiting for a resource it reloaded never ends, its optimistic
//! write shown for ever, when the resource is disposed, its fetch panics,
//! or it answers a newer question at once in a flush. And each action
//! cancelled while it waits leaves its record behind.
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
fn the_resource_is_disposed() {
    let s = Server::default();
    let mut cx: Cx = Cx::new();
    let cx = &mut cx;
    let saved = cx.input(1u32);
    let shown = cx.optimistic(move |cx| cx[saved]);
    let t = s.clone();
    let (scope, r) = cx.scope(|cx| cx.resource(|_| 1u32, move |q| t.fetch(q)));
    s.answer(cx, 1, 5);
    cx.action(|cx| { cx.set_optimistic(shown, 9); cx.reload(r); async {} }, |_, _| {});
    cx.dispose(scope);
    cx.flush();
    cx.poll_ready();
    assert_eq!(cx[shown], 1);
}
#[test]
fn its_fetch_panics() {
    let s = Server::default();
    let mut cx: Cx = Cx::new();
    let cx = &mut cx;
    let t = s.clone();
    let r = cx.resource(|_| 50u32, move |q| { let f = t.fetch(q); async move { let v = f.await; assert!(v != 13); v } });
    let shown = cx.optimistic(move |cx| cx[r]);
    cx.flush();
    s.answer(cx, 50, 1);
    cx.action(|cx| { cx.set_optimistic(shown, 11); cx.reload(r); async {} }, |_, _| {});
    assert!(panics(|| s.answer(cx, 50, 13)));
    cx.flush();
    cx.poll_ready();
    assert_eq!(cx[shown], 1);
}
#[test]
fn a_newer_question_answers_at_once() {
    let s = Server::default();
    let mut cx: Cx = Cx::new();
    let cx = &mut cx;
    let user = cx.input(1u32);
    let t = s.clone();
    let r = cx.resource(move |cx| cx[user], move |q| t.fetch(q));
    let shown = cx.optimistic(move |cx| cx[r]);
    cx.flush();
    s.answer(cx, 1, 10);
    s.cache.borrow_mut().insert(2, 20);
    cx.action(|cx| { cx.set_optimistic(shown, 11); cx.reload(r); async {} }, |_, _| {});
    cx.transaction(|cx| cx[user] = 2);
    cx.poll_ready();
    cx.flush();
    assert_eq!((cx[r], cx[shown]), (20, 20));
}

struct Counting;
thread_local!(static LIVE: Cell<isize> = const { Cell::new(0) });
fn grew(by: isize) { let _ = LIVE.try_with(|l| l.set(l.get() + by)); }
unsafe impl std::alloc::GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: std::alloc::Layout) -> *mut u8 { grew(l.size() as isize); unsafe { std::alloc::System.alloc(l) } }
    unsafe fn dealloc(&self, p: *mut u8, l: std::alloc::Layout) { grew(-(l.size() as isize)); unsafe { std::alloc::System.dealloc(p, l) } }
}
#[global_allocator]
static ALLOC: Counting = Counting;

#[test]
fn cancelled_actions_leave_nothing() {
    let s = Server::default();
    let mut cx: Cx = Cx::new();
    let cx = &mut cx;
    let t = s.clone();
    let r = cx.resource(|_| 1u32, move |q| t.fetch(q));
    cx.flush();
    s.answer(cx, 1, 1);
    let mut before = 0;
    for i in 0..4100 {
        if i == 100 { before = LIVE.get(); }
        let a = cx.action(|cx| { cx.reload(r); async {} }, |_, _| {});
        cx.cancel_action(a);
        s.wakers.borrow_mut().clear();
        s.started.borrow_mut().clear();
    }
    assert!(LIVE.get() - before < 1024, "{} bytes left by 4,000 cancelled actions", LIVE.get() - before);
}
