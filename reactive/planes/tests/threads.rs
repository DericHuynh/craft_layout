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
#[cfg(debug_assertions)]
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

/// A rule reading an input written to the value it has does not run again;
/// one written to another value does.
#[test]
fn a_copy_input_written_its_own_value_reruns_nothing() {
    let runs = std::rc::Rc::new(std::cell::Cell::new(0));
    craft_planes::root(|cx| {
        let a = cx.input(5u32);
        let r = runs.clone();
        let d = cx.derive(move |cx| { r.set(r.get() + 1); cx[a] * 2 });
        assert_eq!(cx[d], 10);
        cx[a] = 5;
        assert_eq!(cx[d], 10);
        assert_eq!(runs.get(), 1, "the same value");
        cx[a] = 6;
        assert_eq!(cx[d], 12);
        assert_eq!(runs.get(), 2);
        // In place, there and back.
        cx[a] += 1;
        cx[a] -= 1;
        assert_eq!(cx[d], 12);
        assert_eq!(runs.get(), 2, "back where it was");
    });
}
