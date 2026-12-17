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

/// A pending timer: its sleep's number, deadline and waker.
type Timer = (u64, f64, Waker);

#[derive(Default)]
struct Clock {
    timers: RefCell<Vec<Timer>>,
    now: Cell<f64>,
}

crate::local::ui_local! {
    // The next sleep's number, unique on the thread (across windows), so a
    // sleep dropped while another window is entered removes nothing of
    // that window's.
    static NEXT_SLEEP: Cell<u64> = Cell::new(1);
}

crate::local::window_local! {
    static CLOCK: Clock = Clock::default();
}

/// The UI clock in milliseconds.
pub fn now() -> f64 {
    CLOCK.with(|clock| clock.now.get())
}

/// The earliest pending timer deadline.
pub(crate) fn next_timer() -> Option<f64> {
    CLOCK.with(|clock| clock.timers.borrow().iter().map(|(_, deadline, _)| *deadline).reduce(f64::min))
}

/// Move the clock to `time` and wake the timers that are due.
pub(crate) fn advance_time(time: f64) {
    let due: Vec<Waker> = CLOCK.with(|clock| {
        clock.now.set(clock.now.get().max(time));
        let now = clock.now.get();
        let mut timers = clock.timers.borrow_mut();
        let (due, rest): (Vec<_>, Vec<_>) = timers.drain(..).partition(|(_, deadline, _)| *deadline <= now);
        *timers = rest;
        due.into_iter().map(|(_, _, waker)| waker).collect()
    });
    for waker in due {
        waker.wake();
    }
}

/// A future that completes `ms` milliseconds of UI time from now. Dropped
/// before then (its task cancelled, a spinner stopped), it takes its timer
/// with it: the clock is not woken for it.
pub fn sleep(ms: f64) -> impl Future<Output = ()> {
    Sleep { deadline: now() + ms, timer: None }
}

struct Sleep {
    deadline: f64,
    /// Its timer's number once it waits on one.
    timer: Option<u64>,
}

impl Future for Sleep {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        let deadline = self.deadline;
        if CLOCK.with(|clock| clock.now.get() >= deadline) {
            self.forget();
            return Poll::Ready(());
        }
        let id = *self.timer.get_or_insert_with(|| NEXT_SLEEP.with(|next| next.replace(next.get() + 1)));
        CLOCK.with(|clock| {
            let mut timers = clock.timers.borrow_mut();
            // Polled again: one timer, with the latest waker.
            match timers.iter_mut().find(|(at, ..)| *at == id) {
                Some(timer) => timer.2 = cx.waker().clone(),
                None => timers.push((id, deadline, cx.waker().clone())),
            }
        });
        Poll::Pending
    }
}

impl Sleep {
    /// Remove its timer, if it has one still pending.
    fn forget(&mut self) {
        let Some(id) = self.timer.take() else { return };
        CLOCK.try_with(|clock| {
            if let Ok(mut timers) = clock.timers.try_borrow_mut() {
                timers.retain(|(at, ..)| *at != id);
            }
        });
    }
}

impl Drop for Sleep {
    fn drop(&mut self) { self.forget(); }
}

impl crate::local::Exchange for Clock {
    fn exchange(&self, other: Self) -> Self {
        Clock { timers: RefCell::new(self.timers.replace(other.timers.into_inner())), now: Cell::new(self.now.replace(other.now.into_inner())) }
    }
}
