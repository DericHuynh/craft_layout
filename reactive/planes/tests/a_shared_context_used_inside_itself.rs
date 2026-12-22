#![cfg(feature = "std")]
//! A `SharedCx` used inside its own `read` or `write`: a read in a read
//! reads on; what would need the context twice at once panics, and says
//! so. It waited for itself for ever. Other threads wait as they did.
use craft_planes::SharedCx;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, mpsc};
use std::time::Duration;

/// Runs `f`, which may hang, on a thread of its own.
fn ends(f: impl FnOnce() + Send + 'static) {
    let (tx, rx) = mpsc::channel::<()>();
    let t = std::thread::spawn(move || { let _done = tx; f() });
    if let Err(mpsc::RecvTimeoutError::Timeout) = rx.recv_timeout(Duration::from_secs(if cfg!(miri) { 600 } else { 20 })) { panic!("it waits for itself") }
    if let Err(p) = t.join() { std::panic::resume_unwind(p) }
}

/// What `f` panics with.
fn said<R>(f: impl FnOnce() -> R) -> String {
    let p = catch_unwind(AssertUnwindSafe(f)).err().expect("it panics");
    p.downcast::<String>().map(|s| *s).unwrap_or_else(|p| p.downcast::<&str>().unwrap().to_string())
}

#[test]
fn a_read_in_a_read_reads() {
    ends(|| {
        let cx = SharedCx::new();
        let (a, b) = cx.write(|cx| (cx.input(1u64), cx.input(String::from("b"))));
        let r = cx.read(|outer| {
            let first = &outer[b];
            let inner = cx.read(|inner| { let v = inner[a]; cx.read(|third| third[a] + v) });
            // The outer borrow lives through the inner reads.
            (first.clone(), inner, outer[a])
        });
        assert_eq!(r, (String::from("b"), 2, 1));
        cx.write(|cx| cx[a] = 5);
        assert_eq!(cx.read(|cx| cx[a]), 5);
    });
}

/// A rule that reads its context through the lock, as it is read: tracked,
/// as through the `cx` it is given.
#[test]
fn a_rule_reads_through_the_lock_in_a_read() {
    ends(|| {
        let cx = SharedCx::new();
        let again = cx.clone();
        let (a, d) = cx.write(|cx| { let a = cx.input(1u64); (a, cx.derive(move |_| again.read(|cx| cx[a] * 2))) });
        assert_eq!(cx.read(|cx| cx[d]), 2);
        cx.write(|cx| cx[a] = 4);
        assert_eq!(cx.read(|cx| cx[d]), 8);
    });
}

#[test]
fn what_cannot_work_says_so() {
    ends(|| {
        let cx = SharedCx::new();
        let a = cx.write(|cx| cx.input(1u64));
        for s in [
            said(|| cx.write(|_| cx.write(|cx| cx[a] = 9))),
            said(|| cx.write(|_| cx.read(|cx| cx[a]))),
            said(|| cx.read(|_| cx.write(|cx| cx[a] = 9))),
            said(|| cx.read(|_| cx.read(|_| cx.write(|cx| cx[a] = 9)))),
        ] { assert!(s.contains("inside its own") && s.contains("`cx`"), "{s}"); }
        // Caught inside: the outer use goes on, and is still in it.
        cx.write(|outer| {
            assert!(said(|| cx.read(|cx| cx[a])).contains("inside its own"));
            assert!(said(|| cx.write(|_| ())).contains("inside its own"));
            outer[a] = 2;
        });
        cx.read(|outer| { assert!(said(|| cx.write(|_| ())).contains("inside its own")); assert_eq!(cx.read(|cx| cx[a]), 2); assert_eq!(outer[a], 2); });
        // An effect that writes through the lock: its write delivers it.
        let again = cx.clone();
        assert!(said(|| cx.write(|cx| cx.effect(move |cx| cx[a], move |_, v| again.write(|cx| cx[a] = v + 1)))).contains("inside its own"));
        // A panic leaves the lock usable, on any thread.
        assert_eq!(cx.read(|cx| cx[a]), 2);
        let there = cx.clone();
        std::thread::spawn(move || there.read(|cx| cx[a])).join().unwrap();
    });
}

/// A rule that a `settle` runs, on this thread or the pool's, is inside the
/// `write` it is called in: it is told so too, where it waited for the
/// thread that waits for it. Of another context, it waits its turn.
#[test]
fn a_rule_of_a_settle_is_inside_its_write() {
    ends(|| {
        let (cx, other) = (SharedCx::new(), SharedCx::new());
        let y = other.write(|cx| cx.input(1u64));
        let n = if cfg!(miri) { 20 } else { 500u64 };
        let (x, own, others) = cx.write(|cx1| {
            let x = cx1.input(1u64);
            let own: Vec<_> = (0..n).map(|i| { let cx = cx.clone(); cx1.derive(move |_| cx.read(|cx| cx[x] + i)) }).collect();
            let others: Vec<_> = (0..n).map(|i| { let other = other.clone(); cx1.derive(move |cx| cx[x] + i + other.read(|cx| cx[y])) }).collect();
            (x, own, others)
        });
        for threads in [1, 3] {
            let s = said(|| cx.write(|cx| { cx[x] += 1; cx.__settle_with(threads, 0) }));
            assert!(s.contains("inside its own"), "{threads} threads: {s}");
            // Outside a `write` they are right.
            assert_eq!(cx.read(|cx| (cx[own[3]], cx[others[4]])), cx.read(|cx| (cx[x] + 3, cx[x] + 5)));
        }
        let pool = craft_planes::Pool::new(2);
        cx.write(|cx| { cx[x] += 1; cx.settle_for(&pool, others.iter().copied()) });
    });
}

/// Another thread waits for the outer read to end, not the one in it.
#[test]
fn another_thread_waits_for_the_outermost_read() {
    ends(|| {
        let cx = SharedCx::new();
        let a = cx.write(|cx| cx.input(1u64));
        let (wrote, w) = (Arc::new(AtomicBool::new(false)), cx.clone());
        let done = wrote.clone();
        let t = cx.read(|outer| {
            let first = &outer[a];
            let t = std::thread::spawn(move || { w.write(|cx| cx[a] = 2); done.store(true, SeqCst); });
            for _ in 0..20 { assert_eq!(cx.read(|cx| cx[a]), 1); std::thread::sleep(Duration::from_millis(1)); }
            let _ = catch_unwind(AssertUnwindSafe(|| cx.read(|_| std::panic::resume_unwind(Box::new(())))));
            std::thread::sleep(Duration::from_millis(20));
            assert!(!wrote.load(SeqCst));
            assert_eq!(*first, 1);
            t
        });
        t.join().unwrap();
        assert_eq!(cx.read(|cx| cx[a]), 2);
    });
}

/// Threads writing, reading in reads and panicking in both at once: every
/// write counts, and a read sees none halfway.
#[test]
fn threads_at_once() {
    ends(|| {
        let cx = SharedCx::new();
        let (a, b, sum) = cx.write(|cx| { let (a, b) = (cx.input(0u64), cx.input(0u64)); (a, b, cx.derive(move |cx| cx[a] + cx[b])) });
        let n = if cfg!(miri) { 20 } else { 2000u64 };
        let told = Arc::new(AtomicU64::new(0));
        let t = told.clone();
        cx.write(|cx| cx.effect(move |cx| cx[sum], move |_, v| t.store(v, SeqCst)));
        let threads: Vec<_> = (0..4).map(|_| {
            let cx = cx.clone();
            std::thread::spawn(move || for i in 0..n {
                cx.write(|cx| { cx[a] += 1; cx[b] += 1; });
                cx.read(|outer| cx.read(|inner| { assert_eq!(inner[a], outer[b]); assert_eq!(cx.read(|cx| cx[sum]), outer[a] * 2); }));
                if i % 16 == 0 {
                    let _ = catch_unwind(AssertUnwindSafe(|| cx.write(|cx| { cx[a] += 1; cx[b] += 1; std::panic::resume_unwind(Box::new(())) })));
                    let _ = catch_unwind(AssertUnwindSafe(|| cx.read(|_| cx.read(|_| std::panic::resume_unwind(Box::new(()))))));
                }
            })
        }).collect();
        for t in threads { t.join().unwrap(); }
        cx.write(|_| ());
        let each = n + n.div_ceil(16);
        assert_eq!(cx.read(|cx| (cx[a], cx[sum])), (4 * each, 8 * each));
        assert_eq!(told.load(SeqCst), 8 * each);
    });
}
