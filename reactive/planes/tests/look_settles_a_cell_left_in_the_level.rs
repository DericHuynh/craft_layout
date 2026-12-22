//! `settle` looks at a level first (`look`): it runs a few ready rules on the
//! calling thread. One that newly reads a cell of the level settles that cell
//! too, but only the rule itself leaves the level. The round then "settles" the
//! clean cell again, and takes one from the count of each of its readers,
//! which never counted it: a reader is checked before its other source has
//! run, passes for clean, and keeps an old value.
#![cfg(feature = "std")]
use craft_planes::{Cx, Pool, Shared};
use std::time::Duration;

#[test]
fn a_cell_settled_while_looking() {
    let pool = Pool::new(2);
    let mut cx = Cx::<Shared>::new();
    let (s, a) = (cx.input(0u64), cx.input(0u64));
    // Read by `x` below, made after it.
    let y_is = cx.input(None);
    // Ready first, slow (so the look ends with it and wants the threads);
    // reads `y` only once `s` is set.
    let x = cx.derive(move |cx| {
        if cx[s] == 0 { return 0 }
        std::thread::sleep(Duration::from_micros(200));
        cx[cx.untracked(y_is).unwrap()]
    });
    // Reads `a`, but its value stays.
    let y = cx.derive(move |cx| cx[a] / 1000 + 7);
    cx.set(y_is, Some(y));
    // A chain that changes, a few milliseconds long.
    let w0 = cx.derive(move |cx| { std::thread::sleep(Duration::from_millis(5)); cx[a] + 1 });
    let w = cx.derive(move |cx| cx[w0] + 1);
    let z = cx.derive(move |cx| cx[y] * 1000 + cx[w]);
    let more: Vec<_> = (0..600u64).map(|i| cx.derive(move |cx| cx[a] + i)).collect();
    cx.settle_in(&pool);
    assert_eq!((cx[x], cx[z]), (0, 7002));
    cx.transaction(|cx| { cx[s] = 1; cx[a] = 10; });
    cx.settle_in(&pool);
    assert_eq!(cx[x], 7);
    for (i, &m) in more.iter().enumerate() { assert_eq!(cx[m], 10 + i as u64); }
    assert_eq!(cx[w], 12);
    assert_eq!(cx[z], 7012, "y * 1000 + w");
}
