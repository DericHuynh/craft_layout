//! Tasks and actions without `std` (craft_ui's wasm build): a task's
//! future woken and polled by `poll_ready`, an action's optimistic write
//! undone when it ends, and the boundaries (`loading`, `catch`), which
//! with no async cell to stop on show their content. No async cells here:
//! they stop a rule by unwinding, which needs `std`.

use craft_planes::root;
use std::cell::{Cell, RefCell};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

/// A future answered by hand.
#[derive(Clone, Default)]
struct Gate { open: Rc<Cell<Option<u32>>>, waker: Rc<RefCell<Option<Waker>>> }

impl Gate {
    fn wait(&self) -> Wait { Wait(self.clone()) }
    fn answer(&self, cx: &mut craft_planes::Cx, v: u32) {
        self.open.set(Some(v));
        if let Some(w) = self.waker.borrow_mut().take() { w.wake() }
        cx.poll_ready();
    }
}

struct Wait(Gate);
impl Future for Wait {
    type Output = u32;
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<u32> {
        match self.0.open.get() {
            Some(v) => Poll::Ready(v),
            None => { *self.0.waker.borrow_mut() = Some(cx.waker().clone()); Poll::Pending }
        }
    }
}

#[test]
fn a_task_delivers_when_woken() {
    let gate = Gate::default();
    root(|cx| {
        let n = cx.input(0u32);
        cx.task(gate.wait(), move |cx, v| cx.set(n, v));
        assert_eq!(cx[n], 0, "not yet");
        gate.answer(cx, 7);
        assert_eq!(cx[n], 7);
    });
}

#[test]
fn a_cancelled_task_does_not_deliver() {
    let gate = Gate::default();
    root(|cx| {
        let n = cx.input(0u32);
        let t = cx.task(gate.wait(), move |cx, v| cx.set(n, v));
        cx.cancel(t);
        gate.answer(cx, 7);
        assert_eq!(cx[n], 0);
    });
}

#[test]
fn an_optimistic_write_shows_until_its_action_ends() {
    let gate = Gate::default();
    root(|cx| {
        let saved = cx.input(1u32);
        let shown = cx.optimistic(move |cx| cx[saved]);
        let g = gate.clone();
        cx.action(|cx| { cx.set_optimistic(shown, 2); g.wait() }, move |cx, v| cx.set(saved, v));
        assert_eq!(cx[shown], 2, "shown while the action runs");
        gate.answer(cx, 3);
        assert_eq!(cx[shown], 3, "the answer, the write undone");
    });
}

#[test]
fn boundaries_show_their_content() {
    root(|cx| {
        let x = cx.input(4u32);
        let l = cx.loading(move |cx| cx[x] * 2, |_| 0);
        let c = cx.catch(move |cx| if cx[x] > 3 { Err("big") } else { Ok(cx[x]) }, |_, _| 99);
        assert_eq!((cx[l], cx[c]), (8, 99));
        cx.set(x, 1);
        assert_eq!((cx[l], cx[c]), (2, 1));
    });
}
