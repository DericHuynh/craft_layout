//! Thousands of effects that fail in one flush: each runs once, the flush
//! panics with the first's payload, all run again at the next, and it takes
//! time in proportion to their number (16,000 took seconds: each failure
//! went over the whole round again).
#![cfg(feature = "std")]
mod steady;
use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// The time of a flush in which `n` effects fail, the best of three.
fn failing(n: u32) -> Duration {
    (0..3).map(|_| {
        craft_planes::root(|cx| {
            let (ran, told) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
            let bad = cx.input(false);
            for i in 0..n {
                let (ran, told) = (ran.clone(), told.clone());
                cx.effect(move |cx| { ran.set(ran.get() + 1); if cx[bad] { std::panic::panic_any(i) } i }, move |_, _| told.set(told.get() + 1));
            }
            cx.flush();
            assert_eq!((ran.replace(0), told.replace(0)), (n, n));
            cx[bad] = true;
            let t = Instant::now();
            let first = catch_unwind(AssertUnwindSafe(|| cx.flush())).unwrap_err();
            let took = t.elapsed();
            assert_eq!(first.downcast_ref::<u32>(), Some(&0));
            assert_eq!((ran.replace(0), told.get()), (n, 0));
            // All of them wait for the next flush, each once.
            cx[bad] = false;
            cx.flush();
            assert_eq!(ran.get(), n);
            took
        })
    }).min().unwrap()
}

#[test]
fn many_effects_failing_take_linear_time() {
    std::panic::set_hook(Box::new(|_| {}));
    steady::grows_less(80, || failing(1_000), || failing(16_000));
}
