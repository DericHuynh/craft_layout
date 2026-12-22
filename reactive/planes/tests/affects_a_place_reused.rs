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

struct Is(bool);
impl Future for Is { type Output = u32; fn poll(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<u32> { if self.0 { Poll::Ready(1) } else { Poll::Pending } } }

/// The member an action declared is forgotten; another key takes its slot.
#[test]
fn another_member_is_not_pending() {
    let mut cx: Cx = Cx::new();
    let cx = &mut cx;
    let x = cx.input(1u32);
    let f = cx.family(move |cx, k: &u32| cx[x] + k);
    assert_eq!(*cx.at(f, &1), 2);
    let one = cx.cell_of(f, &1).unwrap();
    cx.action(|cx| { cx.affects(one); Is(false) }, |_, _: u32| {});
    assert!(cx.is_pending(one));
    assert!(cx.forget(f, &1));
    assert_eq!(*cx.at(f, &2), 3);
    let two = cx.cell_of(f, &2).unwrap();
    assert!(!cx.is_pending(two));
}
/// The entry an action declared is removed; another key takes its place.
#[test]
fn another_entry_is_not_pending() {
    let mut cx: Cx = Cx::new();
    let cx = &mut cx;
    let rows = cx.keyed::<u32, u32>();
    cx.insert(rows, 1, 10);
    let one = cx.cell_of(rows, &1).unwrap();
    cx.action(|cx| { cx.affects(one); Is(false) }, |_, _: u32| {});
    cx.remove(rows, &1);
    cx.flush();
    cx.insert(rows, 2, 20);
    let two = cx.cell_of(rows, &2).unwrap();
    assert!(!cx.is_pending(two));
}
/// The collection an action declared ends; another takes its place.
#[test]
fn an_entry_of_another_collection_is_not_pending() {
    let mut cx: Cx = Cx::new();
    let cx = &mut cx;
    let (scope, one) = cx.scope(|cx| { let rows = cx.keyed::<u32, u32>(); cx.insert(rows, 1, 10); cx.cell_of(rows, &1).unwrap() });
    cx.action(|cx| { cx.affects(one); Is(false) }, |_, _: u32| {});
    cx.dispose(scope);
    cx.flush();
    let rows = cx.keyed::<u32, u32>();
    cx.insert(rows, 1, 10);
    let two = cx.cell_of(rows, &1).unwrap();
    assert!(!cx.is_pending(two));
}
