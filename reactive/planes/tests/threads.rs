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

/// An edit that panics: the edits after it are dropped unrun (nothing
/// leaks), and the inbox works on.
#[test]
fn a_panicking_edit_drops_the_rest() {
    let held = std::sync::Arc::new(());
    craft_planes::root(|cx| {
        let x = cx.input(0u64);
        let writer = cx.writer();
        writer.send(move |cx| cx[x] = 1);
        writer.send(|_| panic!("an edit"));
        for _ in 0..3 { let h = held.clone(); writer.send(move |cx| { let _h = &h; cx[x] = 9; }); }
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| cx.receive()));
        assert!(r.is_err());
        assert_eq!(std::sync::Arc::strong_count(&held), 1, "the rest were dropped");
        assert_eq!(cx[x], 1);
        writer.write(x, 5);
        cx.receive();
        assert_eq!(cx[x], 5);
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
