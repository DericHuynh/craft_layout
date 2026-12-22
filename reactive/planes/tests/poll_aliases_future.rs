//! Under Miri: `cargo +nightly miri test --features std --test
//! poll_aliases_future` (Stacked and Tree Borrows both). A wake asks
//! `(*futs.at(s)).is_none()`: a `&` to the suspended future, which reads
//! all of it and so ends the `&mut` it holds into itself; the poll that
//! follows writes through that one: undefined behaviour in every async
//! cell whose future borrows its own locals across an `await`.
//! Passes without Miri.
use craft_planes::Cx;
use std::cell::RefCell;
use std::future::poll_fn;
use std::rc::Rc;
use std::task::{Poll, Waker};

#[test]
fn a_future_that_borrows_itself_is_polled_again() {
    let waker: Rc<RefCell<Option<Waker>>> = Default::default();
    let w = waker.clone();
    let mut cx: Cx = Cx::new();
    let cell = cx.derive(move |_| {
        let w = w.clone();
        async move {
            let mut first = true;
            poll_fn(|cx| {
                if std::mem::take(&mut first) { w.replace(Some(cx.waker().clone())); Poll::Pending } else { Poll::Ready(()) }
            }).await;
            7u32
        }
    });
    assert!(cx.latest(cell).is_none());
    waker.take().unwrap().wake();
    cx.poll_ready();
    assert_eq!(cx.latest(cell), Some(&7));
}
