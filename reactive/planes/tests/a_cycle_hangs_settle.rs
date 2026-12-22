//! Cells whose data makes a loop, settled: the rule a thread runs reads, by
//! others it pulls, the cell it is running, takes it for another thread's and
//! waits for ever. Two threads that meet on a loop wait for each other the same
//! way. A read of the loop panics and names it (README, "A rule reads itself").
#![cfg(feature = "std")]
use craft_planes::{Cx, Shared};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc;
use std::time::Duration;

fn in_time(f: impl FnOnce() + Send + 'static) {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || { let r = catch_unwind(AssertUnwindSafe(f)); let _ = tx.send(r.is_ok()); });
    assert!(rx.recv_timeout(Duration::from_secs(20)).expect("settle ends"));
}

/// `loops` loops of three cells, each closed and opened again by an input.
fn closes_a_loop(threads: usize, loops: usize, slow: bool) {
    let mut cx = Cx::<Shared>::new();
    let closed = cx.input(false);
    let x = cx.input(1u64);
    let pause = move || if slow { std::thread::sleep(Duration::from_micros(300)) };
    let cells: Vec<_> = (0..loops).map(|_| {
        let first = cx.input(None);
        // c reads a, when closed; a reads b, b reads c. (All three have
        // something else to run for: threads start them together.)
        let c = cx.derive(move |cx| { pause(); let v = cx[x]; if cx[closed] { v + cx[cx.untracked(first).unwrap()] } else { v } });
        let b = cx.derive(move |cx| { pause(); cx[x] + cx[c] });
        let a = cx.derive(move |cx| { pause(); cx[x] + cx[b] });
        cx.set(first, Some(a));
        [a, b, c]
    }).collect();
    let others: Vec<_> = (0..200u64).map(|i| cx.derive(move |cx| cx[x] + i)).collect();
    for v in 1..6u64 {
        cx.transaction(|cx| { cx[closed] = false; cx[x] = v; });
        cx.__settle_with(threads, 0);
        for c in &cells { assert_eq!(c.map(|c| cx[c]), [3 * v, 2 * v, v]); }
        cx.transaction(|cx| { cx[closed] = true; cx[x] = v + 100; });
        // It may panic, as a read does.
        let _ = catch_unwind(AssertUnwindSafe(|| cx.__settle_with(threads, 0)));
        for (i, &o) in others.iter().enumerate() { assert_eq!(cx[o], v + 100 + i as u64); }
        for c in &cells { for &c in c { assert!(catch_unwind(AssertUnwindSafe(|| cx[c])).is_err(), "a loop"); } }
    }
}

#[test]
fn on_this_thread() { in_time(|| closes_a_loop(1, 3, false)); }

#[test]
fn on_a_pool() { in_time(|| for _ in 0..20 { closes_a_loop(3, 3, false) }); }

#[test]
fn on_a_pool_slowly() { in_time(|| closes_a_loop(4, 30, true)); }
