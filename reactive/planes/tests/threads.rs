//! Threading modes: a shared context moves to another thread and keeps
//! working; a handle used with another context is caught (debug builds).

use craft_planes::{Cx, Shared};

#[test]
fn a_shared_context_moves_between_threads() {
    let mut cx = Cx::<Shared>::new();
    let x = cx.input(2u64);
    let doubled = cx.derive(move |cx| cx[x] * 2);
    let seen = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
    let s = seen.clone();
    cx.effect(move |cx| cx[doubled], move |_, v| s.store(v, std::sync::atomic::Ordering::Relaxed));
    cx.flush();
    assert_eq!(seen.load(std::sync::atomic::Ordering::Relaxed), 4);
    // The whole context, with its rules and effect, to another thread.
    let (cx, handles) = std::thread::spawn(move || {
        cx[x] = 5;
        cx.flush();
        (cx, (x, doubled))
    }).join().unwrap();
    assert_eq!(seen.load(std::sync::atomic::Ordering::Relaxed), 10);
    assert_eq!(cx[handles.1], 10);
    // Handles are plain ids: they go to threads too.
    let (h, _) = handles;
    std::thread::spawn(move || { let _ = h; }).join().unwrap();
}

#[test]
#[should_panic(expected = "a handle used with a context other than its own")]
fn a_handle_of_another_context_is_caught() {
    let mut a = Cx::<craft_planes::Local>::new();
    let mut b = Cx::<craft_planes::Local>::new();
    let x = a.input(1u64);
    let _ = b.input(1u64);
    let _ = b[x];
}

/// What may go to threads, and be shared between them.
#[test]
fn shared_contexts_are_send_and_sync() {
    fn send_sync<T: Send + Sync>() {}
    fn send<T: Send>() {}
    send_sync::<craft_planes::SharedCx>();
    send::<Cx<Shared>>();
    send_sync::<craft_planes::Input<u64>>();
    send_sync::<craft_planes::Derived<String>>();
}

#[test]
fn threads_write_one_shared_context() {
    let cx = craft_planes::SharedCx::new();
    let (x, total) = cx.write(|cx| {
        let x = cx.input(0u64);
        let total = cx.derive(move |cx| cx[x]);
        (x, total)
    });
    let delivered = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
    let d = delivered.clone();
    cx.write(|cx| cx.effect(move |cx| cx[total], move |_, _| { d.fetch_add(1, std::sync::atomic::Ordering::Relaxed); }));
    let workers: Vec<_> = (0..4).map(|_| {
        let cx = cx.clone();
        std::thread::spawn(move || for _ in 0..1000 { cx.write(|cx| cx[x] += 1); })
    }).collect();
    for w in workers { w.join().unwrap(); }
    assert_eq!(cx.read(|cx| cx[total]), 4000);
    // One delivery at creation, one per write (each changed the value).
    assert_eq!(delivered.load(std::sync::atomic::Ordering::Relaxed), 4001);
}

craft_planes::brand!(Once);
craft_planes::brand!(Twice);

/// A named brand: handles are bare ids, and its context is the only one.
#[test]
fn a_named_brand_costs_nothing_and_names_one_context() {
    use craft_planes::{Input, Local};
    assert_eq!(std::mem::size_of::<Input<u64, Once>>(), 8);
    assert_eq!(std::mem::size_of::<Input<u64>>(), 16);
    let mut cx = Cx::<Local, Once>::new();
    let x: Input<u64, Once> = cx.input(3);
    let d = cx.derive(move |cx| cx[x] * 2);
    cx[x] = 4;
    assert_eq!(cx[d], 8);
}

#[test]
#[should_panic(expected = "names one context")]
fn a_named_brand_cannot_name_a_second_context() {
    let _first = Cx::<craft_planes::Local, Twice>::new();
    let _second = Cx::<craft_planes::Local, Twice>::new();
}

/// Other threads send edits to a context that stays on its thread (its
/// effect holds an `Rc`): applied in order at its next flush.
#[test]
fn other_threads_write_a_local_context_through_a_writer() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    craft_planes::root(|cx| {
        let count = cx.input(0u64);
        let seen = std::rc::Rc::new(std::cell::Cell::new(0u64));
        let s = seen.clone();
        cx.effect(move |cx| cx[count], move |_, v| s.set(v));
        let wakes = std::sync::Arc::new(AtomicUsize::new(0));
        let w = wakes.clone();
        cx.on_sent(move || { w.fetch_add(1, Ordering::Relaxed); });
        let writer = cx.writer();
        let threads: Vec<_> = (0..4).map(|_| {
            let writer = writer.clone();
            std::thread::spawn(move || for _ in 0..1000 { writer.send(move |cx| cx[count] += 1); })
        }).collect();
        for t in threads { t.join().unwrap(); }
        assert_eq!(wakes.load(Ordering::Relaxed), 4000);
        assert_eq!(cx.receive(), 4000);
        assert_eq!(cx[count], 4000);
        assert_eq!(seen.get(), 4000, "the effect ran after the edits");
        // A write through the writer, picked up by the next flush.
        writer.write(count, 7);
        cx.flush();
        assert_eq!(seen.get(), 7);
    });
}

/// Each sending thread's edits arrive in the order it sent them.
#[test]
fn a_writer_keeps_each_threads_order() {
    craft_planes::root(|cx| {
        let log = cx.input(Vec::<(u32, u32)>::new());
        let writer = cx.writer();
        let threads: Vec<_> = (0..4u32).map(|t| {
            let writer = writer.clone();
            std::thread::spawn(move || for i in 0..2000u32 { writer.send(move |cx| cx[log].push((t, i))); })
        }).collect();
        for t in threads { t.join().unwrap(); }
        assert_eq!(cx.receive(), 8000);
        let mut next = [0u32; 4];
        for &(t, i) in &cx[log] { assert_eq!(i, next[t as usize], "thread {t}"); next[t as usize] += 1; }
        assert_eq!(next, [2000; 4]);
    });
}

/// What `f` panicked with (a `&str`).
fn panic_of<R>(f: impl FnOnce() -> R) -> &'static str {
    *std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).err().expect("it panics").downcast::<&str>().unwrap()
}

/// Edits that panic: those sent after them are applied all the same, what
/// they reach is delivered, and the first panic goes on.
#[test]
fn a_panicking_edit_stops_no_other() {
    let held = std::sync::Arc::new(());
    craft_planes::root(|cx| {
        let x = cx.input(0u64);
        let seen = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let s = seen.clone();
        cx.effect(move |cx| cx[x], move |_, v| s.borrow_mut().push(v));
        cx.flush();
        let writer = cx.writer();
        let send = || {
            writer.send(move |cx| cx[x] += 1);
            writer.send(|_| panic!("the first"));
            for _ in 0..3 { let h = held.clone(); writer.send(move |cx| { let _h = &h; cx[x] += 1; }); }
            // Midway: in transactions, a scope, an `untrack`.
            writer.send(move |cx| cx.transaction(|cx| cx.transaction(|cx| { cx[x] += 1; cx.scope(|cx| { cx.untrack(|cx| assert_eq!(cx[x], 0, "the second")); }); })));
            writer.send(move |cx| cx[x] += 1);
        };
        send();
        assert_eq!(panic_of(|| cx.receive()), "the first");
        assert_eq!(std::sync::Arc::strong_count(&held), 1);
        assert_eq!((cx[x], &seen.borrow()[..]), (6, &[0, 6][..]));
        // A flush takes them the same way: its rounds go on.
        send();
        assert_eq!(panic_of(|| cx.flush()), "the first");
        assert_eq!((cx[x], &seen.borrow()[..]), (12, &[0, 6, 12][..]));
        // Nothing is left over, and the inbox works on.
        cx.flush();
        assert_eq!(cx.receive(), 0);
        // With nothing sent it is no flush.
        cx[x] = 13;
        assert_eq!(cx.receive(), 0);
        assert_eq!(seen.borrow().len(), 3);
        writer.write(x, 5);
        assert_eq!(cx.receive(), 1);
        assert_eq!(&seen.borrow()[..], &[0, 6, 12, 5][..]);
        assert_eq!(cx.this().is_none(), true);
    });
}

/// The edit's panic comes before that of an effect the edits reach, and of
/// an edit they send.
#[test]
fn the_first_of_the_edits_and_effects_panics_goes_on() {
    craft_planes::root(|cx| {
        let x = cx.input(0u64);
        let y = cx.input(0u64);
        cx.effect(move |cx| cx[x], |_, v| if v % 2 == 1 { panic!("an effect") });
        let writer = cx.writer();
        for flush in [true, false] {
            let again = writer.clone();
            writer.send(move |_| again.send(move |cx| { cx[y] += 1; panic!("sent by an edit") }));
            writer.send(|_| panic!("an edit"));
            writer.send(move |cx| cx[x] += 1);
            assert_eq!(panic_of(|| if flush { cx.flush() } else { cx[x] += 1; cx.receive(); }), "an edit");
            // Sent in the flush: for the next. In `receive`: its flush's.
            if flush { assert_eq!(cx[y], 0); assert_eq!(panic_of(|| cx.flush()), "sent by an edit"); }
            assert_eq!(cx[y], if flush { 1 } else { 2 });
            cx.flush();
        }
        // An effect's alone, as ever.
        writer.write(x, 7);
        assert_eq!(panic_of(|| cx.receive()), "an effect");
        // In a transaction, and in an effect: the panic goes on from there,
        // what is written is delivered by the flush around.
        writer.send(|_| panic!("an edit"));
        writer.write(y, 40);
        assert_eq!(panic_of(|| cx.transaction(|cx| { cx.receive(); })), "an edit");
        assert_eq!(cx[y], 40);
        let (go, w) = (cx.input(0u64), writer.clone());
        cx.effect(move |cx| cx[go], move |cx, v| if v == 1 { w.send(|_| panic!("in an effect")); w.write(y, 41); cx.receive(); });
        let seen = std::rc::Rc::new(std::cell::Cell::new(0));
        let s = seen.clone();
        cx.effect(move |cx| cx[y], move |_, v| s.set(v));
        cx.flush();
        assert_eq!(panic_of(|| cx.transaction(|cx| cx[go] = 1)), "in an effect");
        assert_eq!(seen.get(), 41);
    });
}

/// An edit that reads an async cell with no answer stops: no other does.
#[test]
fn an_edit_that_stops_stops_no_other() {
    craft_planes::root(|cx| {
        let x = cx.input(1u64);
        let y = cx.input(0u64);
        let a = cx.derive(move |cx| { let v = cx[x]; async move { if v == 1 { std::future::pending::<()>().await } v } });
        let over = cx.derive(move |cx| cx[a] + 1);
        let writer = cx.writer();
        for flush in [false, true] {
            writer.send(move |cx| cx[y] = cx[over]);
            writer.send(move |cx| cx[y] += 10);
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| if flush { cx.flush() } else { cx.receive(); }));
            assert!(r.is_err());
            assert_eq!(cx[y], if flush { 20 } else { 10 });
        }
        // It answers those who read it later.
        cx.set(x, 2);
        cx.flush();
        assert_eq!(cx.try_read(|cx| cx[over]), Some(3));
    });
}

/// Panics when dropped, but in an unwinding.
struct Bomb(std::sync::Arc<std::sync::atomic::AtomicU32>);
impl Drop for Bomb {
    fn drop(&mut self) {
        self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if !std::thread::panicking() { panic!("a drop") }
    }
}

/// What an edit holds may panic as it is dropped: run, or left as the
/// context ends. The others are dropped all the same.
#[test]
fn an_edit_whose_drop_panics() {
    let dropped = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
    let held = std::sync::Arc::new(());
    let value = held.clone();
    assert_eq!(panic_of(|| craft_planes::root(|cx| {
        let x = cx.input(0u64);
        let kept = cx.input(value);
        let writer = cx.writer();
        let send = || for _ in 0..3 { let (b, h) = (Bomb(dropped.clone()), held.clone()); writer.send(move |cx| { let _b = (&b, &h); cx[x] += 1; }); };
        send();
        assert_eq!(panic_of(|| cx.receive()), "a drop");
        assert_eq!((cx[x], dropped.load(std::sync::atomic::Ordering::Relaxed)), (3, 3));
        let _ = &cx[kept];
        send();
    })), "a drop");
    assert_eq!(dropped.load(std::sync::atomic::Ordering::Relaxed), 6);
    assert_eq!(std::sync::Arc::strong_count(&held), 1, "the context let go of all it had");
}

/// Threads send as the edits are taken, some of which panic: each is
/// applied once.
#[test]
fn edits_sent_as_others_panic() {
    craft_planes::root(|cx| {
        let n = if cfg!(miri) { 50 } else { 2000u64 };
        let count = cx.input(0u64);
        let writer = cx.writer();
        let threads: Vec<_> = (0..4).map(|_| {
            let writer = writer.clone();
            std::thread::spawn(move || for i in 0..n { writer.send(move |cx| { cx[count] += 1; if i % 7 == 0 { std::panic::resume_unwind(Box::new(())) } }); })
        }).collect();
        while threads.iter().any(|t| !t.is_finished()) { let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| cx.receive())); }
        for t in threads { t.join().unwrap(); }
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| cx.receive()));
        cx.flush();
        assert_eq!(cx[count], 4 * n);
    });
}

/// `Pool::map`: the same values, in order, on one thread and on four, and
/// from inside a rule settling on the pool.
#[test]
fn pool_maps_in_order() {
    craft_planes::__always_on_threads();
    use craft_planes::Pool;
    let items: Vec<u64> = (0..10_000).collect();
    let f = |x: &u64| x.wrapping_mul(2654435761) % 1000;
    let one: Vec<u64> = items.iter().map(f).collect();
    for threads in [1, 2, 4] {
        assert_eq!(Pool::of(threads).map(&items, 64, f), one);
        assert_eq!(Pool::of(threads).map(&items, 100_000, f), one);
    }
    assert!(Pool::of(4).map(&[] as &[u64], 1, f).is_empty());
    // From a rule on the pool's threads (a nested scope).
    let mut cx = craft_planes::Cx::<craft_planes::Shared>::new();
    let x = cx.input(3u64);
    let ds: Vec<_> = (0..512u64).map(|i| cx.derive(move |cx| {
        let v: Vec<u64> = (0..200).map(|j| j + i + cx[x]).collect();
        Pool::of(4).map(&v, 16, |a| a * 2).iter().sum::<u64>()
    })).collect();
    cx.settle_on(4);
    for (i, d) in ds.iter().enumerate() {
        let want: u64 = (0..200u64).map(|j| (j + i as u64 + 3) * 2).sum();
        assert_eq!(cx[*d], want);
    }
}
