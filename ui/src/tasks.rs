//! The UI clock and its timers: a backend drives the clock (the headless
//! harness advances it virtually, so async examples and tests are
//! deterministic), and [`sleep`] completes when it passes a deadline. The
//! tasks that await it are craft_reactive's (`rx::Ui::task`).

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use core::cell::{Cell, RefCell};
use core::future::Future;
use core::pin::Pin;
use core::task::{Context, Poll, Waker};

#[derive(Default)]
struct Clock {
    timers: RefCell<Vec<(f64, Waker)>>,
    now: Cell<f64>,
}

ui_local! {
    static CLOCK: Clock = Clock::default();
}

/// The UI clock in milliseconds.
pub fn now() -> f64 {
    CLOCK.with(|clock| clock.now.get())
}

/// The earliest pending timer deadline.
pub(crate) fn next_timer() -> Option<f64> {
    CLOCK.with(|clock| clock.timers.borrow().iter().map(|(deadline, _)| *deadline).reduce(f64::min))
}

/// Move the clock to `time` and wake the timers that are due.
pub(crate) fn advance_time(time: f64) {
    let due: Vec<Waker> = CLOCK.with(|clock| {
        clock.now.set(clock.now.get().max(time));
        let now = clock.now.get();
        let mut timers = clock.timers.borrow_mut();
        let (due, rest): (Vec<_>, Vec<_>) = timers.drain(..).partition(|(deadline, _)| *deadline <= now);
        *timers = rest;
        due.into_iter().map(|(_, waker)| waker).collect()
    });
    for waker in due {
        waker.wake();
    }
}

/// A future that completes `ms` milliseconds of UI time from now.
pub fn sleep(ms: f64) -> impl Future<Output = ()> {
    Sleep { deadline: now() + ms }
}

struct Sleep {
    deadline: f64,
}

impl Future for Sleep {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        CLOCK.with(|clock| {
            if clock.now.get() >= self.deadline {
                Poll::Ready(())
            } else {
                clock.timers.borrow_mut().push((self.deadline, cx.waker().clone()));
                Poll::Pending
            }
        })
    }
}

/// One window's UI clock and timers (`window::Window`).
pub(crate) struct Saved { timers: Vec<(f64, Waker)>, now: f64 }

pub(crate) fn save() -> Saved {
    CLOCK.with(|c| Saved { timers: core::mem::take(&mut *c.timers.borrow_mut()), now: c.now.replace(0.0) })
}

pub(crate) fn restore(s: Saved) {
    CLOCK.with(|c| { *c.timers.borrow_mut() = s.timers; c.now.set(s.now); });
}
