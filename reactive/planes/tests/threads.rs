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
    std::thread::spawn(move || drop(h)).join().unwrap();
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
