//! A family's member (or a map's) that probed an async cell, its scope
//! ended before the answer: the answer looks for the member's marks, which
//! went with the family. Out-of-bounds access (`get_unchecked`): aborts in
//! a debug build, writes past the vector in a release one.
use craft_planes::root;
use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

#[derive(Clone, Default)]
struct Gate(Rc<RefCell<(Option<u32>, Option<Waker>)>>);
impl Gate {
    fn open(&self, v: u32) {
        let w = { let mut g = self.0.borrow_mut(); g.0 = Some(v); g.1.take() };
        if let Some(w) = w { w.wake() }
    }
}
impl Future for Gate {
    type Output = u32;
    fn poll(self: Pin<&mut Self>, c: &mut Context<'_>) -> Poll<u32> {
        let mut g = self.0.borrow_mut();
        match g.0.take() { Some(v) => Poll::Ready(v), None => { g.1 = Some(c.waker().clone()); Poll::Pending } }
    }
}

#[test]
fn a_probing_member_ends_before_the_answer() {
    root(|cx| {
        let gate = Gate::default();
        let g = gate.clone();
        let a = cx.derive(move |_| g.clone());
        let _ = cx.latest(a);
        let (s, _) = cx.scope(|cx| {
            let fam = cx.family(move |cx, _: &u32| cx.is_pending(a));
            assert!(cx.at(fam, &1));
        });
        cx.dispose(s);
        gate.open(3);
        cx.poll_ready();
        assert_eq!(cx[a], 3);
    });
}

#[test]
fn a_waiting_member_ends_before_the_answer() {
    root(|cx| {
        let gate = Gate::default();
        let g = gate.clone();
        let a = cx.derive(move |_| g.clone());
        let b = cx.derive(move |cx| cx[a] + 1);
        let c = cx.keyed::<u32, u32>();
        cx.insert(c, 1, 1);
        let (s, _) = cx.scope(|cx| {
            // Asks a cell never computed, which stops: the member waits.
            let map = cx.map(c, move |cx, _, v| (*v, cx.is_pending(b)));
            assert_eq!(cx.map_get(map, &1), Some(&(1, true)));
        });
        cx.dispose(s);
        gate.open(3);
        cx.poll_ready();
        assert_eq!(cx[b], 4);
    });
}
