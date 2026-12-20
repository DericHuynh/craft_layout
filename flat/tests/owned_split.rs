//! `Owned`: a split on threads that stay. Each run of a call runs once,
//! on the same thread call after call, and a run's panic is the call's.

use craft_flat::{Owned, Split};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

#[test]
fn each_run_once_on_the_same_thread_every_call() {
    let split = Owned::new(4);
    let mut first: Option<Vec<std::thread::ThreadId>> = None;
    for call in 0..200 {
        let runs = 16;
        let counts: Vec<AtomicUsize> = (0..runs).map(|_| AtomicUsize::new(0)).collect();
        let on: Vec<Mutex<Option<std::thread::ThreadId>>> = (0..runs).map(|_| Mutex::new(None)).collect();
        split.run(runs, &|k| {
            counts[k].fetch_add(1, Ordering::Relaxed);
            *on[k].lock().unwrap() = Some(std::thread::current().id());
        });
        assert!(counts.iter().all(|c| c.load(Ordering::Relaxed) == 1), "call {call}: every run once");
        let threads: Vec<_> = on.iter().map(|t| t.lock().unwrap().unwrap()).collect();
        assert_eq!(threads[0], std::thread::current().id(), "run 0 on the calling thread");
        match &first {
            None => first = Some(threads),
            Some(first) => assert_eq!(first, &threads, "call {call}: each run on its thread"),
        }
    }
}

#[test]
fn a_call_from_a_run_runs_there_and_a_panic_is_the_calls() {
    let split = Owned::new(3);
    let inner = AtomicUsize::new(0);
    split.run(6, &|_| split.run(4, &|_| { inner.fetch_add(1, Ordering::Relaxed); }));
    assert_eq!(inner.load(Ordering::Relaxed), 24);
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| split.run(6, &|k| if k == 4 { panic!("run 4") })));
    assert!(caught.is_err(), "a worker's panic reaches the caller");
    let after = AtomicUsize::new(0);
    split.run(6, &|_| { after.fetch_add(1, Ordering::Relaxed); });
    assert_eq!(after.load(Ordering::Relaxed), 6, "usable after a panic");
}
