//! `settle` times a few rules before it wakes its threads: whatever it
//! then does, every cell is what a read would give. And `settle_for`
//! computes what its cells need, no more.
#![cfg(feature = "std")]
use craft_planes::{Cx, Derived, Pool, Shared, root_shared};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Duration;

/// `layers` of `width` cells, each reading three of the layer before; every
/// `heavy`th takes a while.
fn layered(width: usize, layers: usize, heavy: usize, ran: &Arc<AtomicU64>) -> (Cx<Shared>, craft_planes::Input<u64>, Vec<Derived<u64>>) {
    let mut cx = Cx::<Shared>::new();
    let x = cx.input(1u64);
    let mut all: Vec<Derived<u64>> = Vec::new();
    for l in 0..layers {
        for i in 0..width {
            let from: Vec<_> = if l == 0 { vec![] } else { (0..3).map(|r| all[(l - 1) * width + (i + r * 5) % width]).collect() };
            let (ran, slow) = (ran.clone(), heavy != 0 && i % heavy == 0);
            all.push(cx.derive(move |cx| {
                ran.fetch_add(1, Relaxed);
                if slow { std::thread::sleep(Duration::from_micros(20)); }
                if from.is_empty() { cx[x].wrapping_mul(i as u64 + 3) } else { from.iter().fold(i as u64, |a, f| a.wrapping_mul(31).wrapping_add(cx[*f])) }
            }));
        }
    }
    (cx, x, all)
}

#[test]
fn every_shape_settles_to_what_reads_give() {
    let pool = Pool::new(3);
    for (width, layers, heavy) in [(1, 600, 0), (4, 200, 0), (100, 8, 0), (900, 1, 0), (700, 3, 0), (20, 20, 1), (300, 2, 10), (3000, 2, 0), (1, 300, 1)] {
        let ran = Arc::new(AtomicU64::new(0));
        let (mut cx, x, all) = layered(width, layers, heavy, &ran);
        let (mut plain, y, same) = layered(width, layers, 0, &Arc::default());
        for v in 1..6u64 {
            cx[x] = v * v;
            plain[y] = v * v;
            ran.store(0, Relaxed);
            cx.settle_in(&pool);
            let settled = ran.load(Relaxed);
            // Each once (but for those first run, which may stop to wait).
            if v > 1 { assert_eq!(settled, all.len() as u64, "{width} by {layers}"); }
            for (a, b) in all.iter().zip(&same) { assert_eq!(cx[*a], plain[*b], "{width} by {layers}"); }
            assert_eq!(ran.load(Relaxed), settled, "a read ran a rule after the settle");
        }
    }
}

#[test]
fn settle_for_leaves_the_rest() {
    root_shared(|cx| {
        let pool = Pool::new(3);
        let x = cx.input(1u64);
        let (used, unused) = (Arc::new(AtomicU64::new(0)), Arc::new(AtomicU64::new(0)));
        let mut make = |ran: &Arc<AtomicU64>| {
            let parts: Vec<_> = (0..2000).map(|i| { let ran = ran.clone(); cx.derive(move |cx| { ran.fetch_add(1, Relaxed); cx[x] * i }) }).collect();
            let of = parts.clone();
            (cx.derive(move |cx| of.iter().map(|p| cx[*p]).sum::<u64>()), parts)
        };
        let ((total, _), (other, _)) = (make(&used), make(&unused));
        for v in 1..5 {
            cx[x] = v;
            used.store(0, Relaxed);
            cx.settle_for(&pool, [total]);
            assert_eq!((used.load(Relaxed), unused.load(Relaxed)), (2000, 0));
            assert_eq!(cx[total], v * 1_999_000);
            assert_eq!((used.load(Relaxed), unused.load(Relaxed)), (2000, 0));
        }
        assert_eq!(cx[other], 4 * 1_999_000);
    });
}

/// A rule that panics as it is looked at: nothing else is lost.
#[test]
fn a_panic_while_looking() {
    for bad in [0, 3, 500, 999] {
        root_shared(|cx| {
            let pool = Pool::new(2);
            let x = cx.input(0u64);
            let all: Vec<_> = (0..1000).map(|i| cx.derive(move |cx| { assert!(i != bad || cx[x] != 1, "asked"); cx[x] + i })).collect();
            cx.settle_in(&pool);
            cx[x] = 1;
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| cx.settle_in(&pool))).is_err());
            for (i, d) in all.iter().enumerate() { if i as u64 != bad { assert_eq!(cx[*d], 1 + i as u64); } }
            cx[x] = 2;
            cx.settle_in(&pool);
            for (i, d) in all.iter().enumerate() { assert_eq!(cx[*d], 2 + i as u64); }
        });
    }
}
