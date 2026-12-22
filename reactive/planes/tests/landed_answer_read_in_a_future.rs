//! A future reads another async cell (`Async::get`, `with`) whose first
//! answer landed in the same `poll_ready` and is not committed: the read
//! passes the "has an answer" check, then reads the cell's own slot, which
//! holds none yet: uninitialized memory. (With an earlier answer there: the
//! old one, where a rule reads the landed one.) Under Miri the existing
//! `tests/async.rs` (`async_cells_read_async_cells`) reports it too.
#![cfg(feature = "std")]
use craft_planes::{Async, Cx};
use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

#[derive(Clone, Default)]
struct Gate(Rc<RefCell<(bool, Vec<Waker>)>>);
impl Gate {
    fn open(&self) { let w = { let mut g = self.0.borrow_mut(); g.0 = true; std::mem::take(&mut g.1) }; w.into_iter().for_each(Waker::wake); }
}
impl Future for Gate {
    type Output = ();
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        let mut g = self.0.borrow_mut();
        if g.0 { Poll::Ready(()) } else { g.1.push(cx.waker().clone()); Poll::Pending }
    }
}

#[test]
fn a_future_reads_the_landed_answer() {
    let mut cx: Cx = Cx::new();
    let gate = Gate::default();
    let q = cx.input(0x1234u64);
    let seen = Rc::new(RefCell::new(Vec::new()));
    let g = gate.clone();
    let a: Async<u64> = cx.derive(move |cx| { let (v, g) = (cx[q], g.clone()); async move { g.await; v } });
    let (g, s) = (gate.clone(), seen.clone());
    let b: Async<u64> = cx.derive(move |_| { let (g, s) = (g.clone(), s.clone()); async move { g.await; let v = a.get(); s.borrow_mut().push(v); v } });
    assert_eq!((cx.latest(a), cx.latest(b)), (None, None));
    gate.open();
    cx.poll_ready();
    assert_eq!(cx[b], 0x1234);
    // Never another value on the way.
    assert!(seen.borrow().iter().all(|&v| v == 0x1234), "read {:x?}", seen.borrow());
}
