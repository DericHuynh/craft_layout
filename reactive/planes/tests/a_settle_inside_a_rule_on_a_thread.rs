//! A rule run on a thread of `settle` that settles a context of its own: the
//! thread's state (its round, its reads, the blocks it has done) becomes the
//! inner settle's, and is gone after. The outer rule's reads look into no
//! round and are lost, and blocks of one graph are committed to the other. On
//! the same pool (`Pool::of`, `settle()`: the process's) the inner settle waits
//! for threads that wait for the rule: neither ends.
#![cfg(feature = "std")]
use craft_planes::{Cx, Pool, Shared};
use std::sync::mpsc;
use std::time::Duration;

fn nested(n: u64, same: bool) -> u64 {
    let mut cx = Cx::<Shared>::new();
    let v = cx.input(n);
    let cells: Vec<_> = (0..300u64).map(|i| cx.derive(move |cx| { if same { (0..500).for_each(|n| { std::hint::black_box(n); }); } cx[v] + i })).collect();
    if same { cx.settle_in(Pool::of(2)) } else { cx.settle_on(1) }
    cells.iter().map(|&c| cx[c]).sum()
}

fn outer(same: bool) {
    let pool = Pool::of(2);
    let mut cx = Cx::<Shared>::new();
    let (a, b) = (cx.input(1u64), cx.input(1u64));
    let cells: Vec<_> = (0..300u64).map(|i| cx.derive(move |cx| { let n = cx[a]; let sum = nested(n, same); assert_eq!(sum, n * 300 + 299 * 150); n * 100 + cx[b] + i })).collect();
    let over: Vec<_> = cells.iter().map(|&c| cx.derive(move |cx| cx[c] + 1)).collect();
    cx.settle_in(pool);
    for v in 2..5 {
        cx[a] = v;
        cx.settle_in(pool);
        for (i, &c) in over.iter().enumerate() { assert_eq!(cx[c], v * 100 + 2 + i as u64); }
        cx[b] = v;
        for (i, &c) in over.iter().enumerate() { assert_eq!(cx[c], v * 101 + 1 + i as u64); }
        cx[b] = 1;
    }
}

fn in_time(same: bool) {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || { let r = std::panic::catch_unwind(|| outer(same)); let _ = tx.send(r.is_ok()); });
    assert!(rx.recv_timeout(Duration::from_secs(60)).expect("the settle ends"));
}

#[test]
fn settled_on_the_rules_thread() { in_time(false); }

#[test]
fn settled_on_the_same_pool() { in_time(true); }
