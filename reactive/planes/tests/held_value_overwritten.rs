//! While a hold is open, a read outside rules of a cell under it gives a
//! `&T` to its last value, the cell left stale. Another read outside rules
//! (`&Cx` too) that runs a new cell's rule refreshes the first one, whose
//! value is overwritten under that `&T`: a use after free.
use craft_planes::{Async, Cx};
use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

#[derive(Clone, Default)]
struct Gate(Rc<RefCell<(bool, Vec<Waker>)>>);
impl Future for Gate {
    type Output = ();
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        let mut g = self.0.borrow_mut();
        if g.0 { Poll::Ready(()) } else { g.1.push(cx.waker().clone()); Poll::Pending }
    }
}

#[test]
fn a_borrowed_held_value_does_not_change() {
    let mut cx: Cx = Cx::new();
    let gate = Gate::default();
    gate.0.borrow_mut().0 = true;
    let q = cx.input(1u64);
    let g = gate.clone();
    let answer: Async<u64> = cx.derive(move |cx| { let v = cx[q]; let g = g.clone(); async move { g.await; v } });
    let shown = cx.derive(move |cx| format!("question {}", cx[q]));
    let first_read_later = cx.derive(move |cx| cx[shown].len());
    assert_eq!((cx[answer], cx[shown].as_str()), (1, "question 1"));
    // A new question, its answer in flight: `shown` is held.
    gate.0.borrow_mut().0 = false;
    cx[q] = 200;
    assert_eq!(cx.latest(answer), Some(&1));
    let held: &String = &cx[shown];
    assert_eq!(held, "question 1");
    let _ = cx[first_read_later];
    assert_eq!(held, "question 1", "a `&String` whose value changed under it");
}

/// What was computed over the held value follows once the answer lands.
#[test]
fn what_read_it_follows() {
    let mut cx: Cx = Cx::new();
    let gate = Gate::default();
    gate.0.borrow_mut().0 = true;
    let q = cx.input(1u64);
    let g = gate.clone();
    let answer: Async<u64> = cx.derive(move |cx| { let v = cx[q]; let g = g.clone(); async move { g.await; v } });
    let shown = cx.derive(move |cx| format!("question {}", cx[q]));
    let size = cx.derive(move |cx| cx[shown].len());
    assert_eq!((cx[answer], cx[shown].as_str()), (1, "question 1"));
    gate.0.borrow_mut().0 = false;
    cx[q] = 200;
    let _ = cx.latest(answer);
    assert_eq!((cx[shown].as_str(), cx[size]), ("question 1", 10));
    let wakers = { let mut g = gate.0.borrow_mut(); g.0 = true; std::mem::take(&mut g.1) };
    for w in wakers { w.wake(); }
    cx.poll_ready();
    assert_eq!((cx[answer], cx[shown].as_str(), cx[size]), (200, "question 200", 12));
}
