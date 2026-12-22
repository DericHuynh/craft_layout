#![cfg(feature = "std")]
//! A writer kept past its context (a worker of a window closed) sends to
//! nobody: what it sends is dropped, not kept for ever.
use craft_planes::{Cx, Local};
use std::sync::{Arc, atomic::{AtomicUsize, Ordering::Relaxed}};

#[test]
fn edits_sent_to_a_context_gone_are_dropped() {
    let held = Arc::new(());
    let wakes = Arc::new(AtomicUsize::new(0));
    let mut cx = Cx::<Local>::new();
    let w = wakes.clone();
    cx.on_sent(move || { w.fetch_add(1, Relaxed); });
    let writer = cx.writer();
    let send = |writer: &craft_planes::Writer<_, _>| { let h = held.clone(); writer.send(move |_| drop(h)); };
    send(&writer);
    assert_eq!((Arc::strong_count(&held), wakes.load(Relaxed)), (2, 1));
    drop(cx);
    assert_eq!(Arc::strong_count(&held), 1, "what was queued goes with the context");
    for _ in 0..1000 { send(&writer); }
    assert_eq!(Arc::strong_count(&held), 1);
    assert_eq!(wakes.load(Relaxed), 1, "nobody to wake");
}

#[test]
fn a_context_ending_while_threads_send_keeps_nothing() {
    for _ in 0..if cfg!(miri) { 4 } else { 200 } {
        let held = Arc::new(());
        let mut cx = Cx::<Local>::new();
        let writer = cx.writer();
        let threads: Vec<_> = (0..3).map(|_| {
            let (writer, held) = (writer.clone(), held.clone());
            std::thread::spawn(move || { for _ in 0..if cfg!(miri) { 10 } else { 200 } { let h = held.clone(); writer.send(move |_| drop(h)); } drop(held); })
        }).collect();
        cx.receive();
        drop(cx);
        for t in threads { t.join().unwrap(); }
        assert_eq!(Arc::strong_count(&held), 1);
    }
}
