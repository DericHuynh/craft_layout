//! A hold is let go only inside `poll_ready`, after a wake. When its last
//! fetch ends another way (answers at once in a flush, is disposed, or
//! panics), the answers it held never commit and the effects it held never
//! run, not even when their input is written again.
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
fn the_last_fetch_answers_at_once() {
    let s = Server::default();
    let mut cx: Cx = Cx::new();
    let cx = &mut cx;
    let (x, y) = (cx.input(1u32), cx.input(101u32));
    let (t, u) = (s.clone(), s.clone());
    let a = cx.resource(move |cx| cx[x], move |q| t.fetch(q));
    let b = cx.resource(move |cx| cx[y], move |q| u.fetch(q));
    let (seen, l) = log();
    cx.effect(move |cx| (cx[a], cx[b]), move |_, v| l.borrow_mut().push(v));
    cx.flush();
    s.answer(cx, 1, 10);
    s.answer(cx, 101, 1010);
    cx.transaction(|cx| { cx[x] = 2; cx[y] = 102; });
    s.answer(cx, 2, 20);
    s.cache.borrow_mut().insert(103, 1030);
    cx.transaction(|cx| cx[y] = 103);
    cx.poll_ready();
    cx.flush();
    assert_eq!((cx.is_pending(a), cx[a], cx[b]), (false, 20, 1030));
    assert_eq!(*seen.borrow(), [(10, 1010), (20, 1030)]);
}
#[test]
fn the_last_fetch_is_disposed() {
    let s = Server::default();
    let mut cx: Cx = Cx::new();
    let cx = &mut cx;
    let x = cx.input(1u32);
    let (t, u) = (s.clone(), s.clone());
    let a = cx.resource(move |cx| cx[x], move |q| t.fetch(q));
    let (seen, l) = log();
    cx.effect(move |cx| cx[a], move |_, v| l.borrow_mut().push(v));
    let (scope, _) = cx.scope(|cx| { let b = cx.resource(move |cx| cx[x], move |q| u.fetch(100 + q)); cx.effect(move |cx| (cx[a], cx[b]), |_, _| {}); });
    cx.flush();
    s.answer(cx, 1, 10);
    s.answer(cx, 101, 10);
    cx.transaction(|cx| cx[x] = 2);
    s.answer(cx, 2, 20);
    cx.dispose(scope);
    cx.flush();
    cx.poll_ready();
    assert_eq!((cx[a], seen.borrow().clone()), (20, vec![10, 20]));
}
#[test]
fn an_effect_held_by_a_disposed_fetch_runs() {
    let s = Server::default();
    let mut cx: Cx = Cx::new();
    let cx = &mut cx;
    let x = cx.input(1u32);
    let t = s.clone();
    let (scope, _) = cx.scope(|cx| cx.resource(move |cx| cx[x], move |q| t.fetch(q)));
    let (seen, l) = log();
    cx.effect(move |cx| cx[x], move |_, v| l.borrow_mut().push(v));
    cx.flush();
    s.answer(cx, 1, 10);
    cx[x] = 2;
    cx.flush();
    cx.dispose(scope);
    cx.flush();
    assert_eq!(*seen.borrow(), [1, 2]);
    cx[x] = 3;
    cx.flush();
    assert_eq!(*seen.borrow(), [1, 2, 3]);
}
#[test]
fn an_effect_held_by_a_fetch_that_panicked_runs() {
    let s = Server::default();
    let mut cx: Cx = Cx::new();
    let cx = &mut cx;
    let x = cx.input(1u32);
    let t = s.clone();
    cx.resource(move |cx| cx[x], move |q| { let f = t.fetch(q); async move { let v = f.await; assert!(v != 13); v } });
    let (seen, l) = log();
    cx.effect(move |cx| cx[x], move |_, v| l.borrow_mut().push(v));
    cx.flush();
    s.answer(cx, 1, 10);
    cx[x] = 2;
    cx.flush();
    assert!(panics(|| s.answer(cx, 2, 13)));
    cx.flush();
    assert_eq!(*seen.borrow(), [1, 2]);
}
#[test]
fn an_effect_held_by_a_disposed_request_runs() {
    let mut cx: Cx = Cx::new();
    let cx = &mut cx;
    let x = cx.input(1u32);
    let key = cx.derive(move |cx| cx[x]);
    let (scope, v) = cx.scope(|cx| cx.input(Some(1u32)));
    let (seen, l) = log();
    cx.effect(move |cx| cx[x], move |_, v| l.borrow_mut().push(v));
    assert_eq!(cx[key], 1);
    cx.flush();
    cx.replace_request(v, key);
    cx[x] = 2;
    cx.flush();
    cx.dispose(scope);
    cx.flush();
    assert_eq!(*seen.borrow(), [1, 2]);
}

/// A request of the host's holds its key back with no async cell anywhere.
#[test]
fn a_request_holds_without_an_async_cell() {
    craft_planes::root(|cx| {
        let (id, answer) = (cx.input(1), cx.input(Some("one")));
        let key = cx.derive(move |cx| cx[id]);
        let told = std::rc::Rc::new(std::cell::RefCell::new(vec![]));
        let t = told.clone();
        cx.effect(move |cx| (cx[key], cx[answer]), move |_, v| t.borrow_mut().push(v));
        cx.flush();
        // The question changes, and the host asks for its answer.
        cx.transaction(|cx| { cx.replace_request(answer, key); cx[id] = 2; });
        assert_eq!(*told.borrow(), [(1, Some("one"))], "the question waits for its answer");
        cx.transaction(|cx| { cx[answer] = Some("two"); cx.request_phase(answer, craft_planes::host::RequestPhase::Ready); });
        assert_eq!(*told.borrow(), [(1, Some("one")), (2, Some("two"))]);
    });
}
