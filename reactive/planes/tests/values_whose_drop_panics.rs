//! A rule's old value panics as it is dropped, the new one in its place:
//! the rule runs again and finds nothing changed, but its readers had not
//! been told.
#![cfg(feature = "std")]

use craft_planes::*;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

static ARMED: AtomicBool = AtomicBool::new(false);

#[derive(PartialEq, Clone, Debug)]
struct Bomb(u32);
impl Drop for Bomb {
    fn drop(&mut self) { if !std::thread::panicking() && ARMED.swap(false, Relaxed) { panic!("dropped") } }
}

#[test]
fn readers_hear_of_the_value_kept() {
    // One after another: they share the fuse.
    alone();
    beside_others();
}

fn alone() {
    root(|cx| {
        let n = cx.input(1u32);
        let bomb = cx.derive(move |cx| Bomb(cx[n]));
        let reads = cx.derive(move |cx| cx[bomb].0 * 10);
        let told = std::rc::Rc::new(std::cell::Cell::new(0));
        let t = told.clone();
        cx.effect(move |cx| cx[bomb].0, move |_, v| t.set(v));
        cx.flush();
        assert_eq!((cx[reads], told.get()), (10, 1));
        cx.set(n, 2);
        ARMED.store(true, Relaxed);
        assert!(catch_unwind(AssertUnwindSafe(|| cx[bomb].0)).is_err());
        assert_eq!((cx[bomb].0, cx[reads]), (2, 20));
        cx.flush();
        assert_eq!(told.get(), 2);
    });
}

fn beside_others() {
    craft_planes::__always_on_threads();
    root_shared(|cx| {
        let pool = Pool::new(4);
        let n = cx.input(1u32);
        let bombs: Vec<_> = (0..500).map(|i| cx.derive(move |cx| Bomb(cx[n] + i))).collect();
        let reads: Vec<_> = bombs.iter().map(|&b| cx.derive(move |cx| cx[b].0 * 10)).collect();
        for r in &reads { let r = *r; cx.effect(move |cx| cx[r], |_, _| {}); }
        cx.settle_in(&pool);
        for round in 2..60 {
            cx.set(n, round);
            ARMED.store(true, Relaxed);
            let _ = catch_unwind(AssertUnwindSafe(|| cx.settle_in(&pool)));
            ARMED.store(false, Relaxed);
            for (i, &r) in reads.iter().enumerate() { assert_eq!(cx[r], (round + i as u32) * 10, "round {round}, {i}"); }
        }
    });
}
