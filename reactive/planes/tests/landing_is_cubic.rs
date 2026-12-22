//! A table of `n` rows, each with its resource and an effect: every answer
//! that lands wakes every waiting effect, and each computes the whole held
//! set: n^3 for the table (400 rows: 28 s to refresh, optimized). First
//! loads are n^2 unwinds. Six times the rows may cost 36 times (n^2), not
//! 216.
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

fn refresh(n: u32) -> f64 {
    let s = Server::default();
    let mut cx: Cx = Cx::new();
    let cx = &mut cx;
    let xs: Vec<_> = (0..n).map(|_| cx.input(0u32)).collect();
    let runs = Count::default();
    for (i, &x) in xs.iter().enumerate() {
        let (t, r) = (s.clone(), runs.clone());
        let c = cx.resource(move |cx| cx[x], move |q| t.fetch(i as u32 * 10 + q));
        cx.effect(move |cx| cx[c], move |_, _| r.set(r.get() + 1));
    }
    cx.flush();
    for i in 0..n { s.replies.borrow_mut().insert(i * 10, 1); for w in s.wakers.borrow_mut().remove(&(i * 10)).unwrap() { w.wake() } }
    cx.poll_ready();
    cx.transaction(|cx| for &x in &xs { cx[x] = 1 });
    let start = std::time::Instant::now();
    for i in 0..n { s.answer(cx, i * 10 + 1, 2) }
    assert_eq!(runs.get(), 2 * n);
    start.elapsed().as_secs_f64()
}
#[test]
fn a_table_refreshes_in_quadratic_time() {
    refresh(20);
    let (small, large) = (refresh(50), refresh(300));
    assert!(large / small < 90.0, "300 rows took {:.0} times what 50 took ({large:.2} s)", large / small);
}
