//! A thread that settles a context and ends takes nothing with it: the lists
//! it computed with stayed behind, a megabyte and more after a long chain.
#![cfg(feature = "std")]
use craft_planes::{Cx, Shared};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicIsize, Ordering};

static LIVE: AtomicIsize = AtomicIsize::new(0);
struct Counted;
// SAFETY: the system's, counted.
unsafe impl GlobalAlloc for Counted {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 { LIVE.fetch_add(l.size() as isize, Ordering::Relaxed); unsafe { System.alloc(l) } }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) { LIVE.fetch_sub(l.size() as isize, Ordering::Relaxed); unsafe { System.dealloc(p, l) } }
}
#[global_allocator]
static COUNTED: Counted = Counted;

/// A thread of its own settles rules that read many cells, and ends.
fn settle_on_a_thread() {
    std::thread::spawn(|| {
        let mut cx = Cx::<Shared>::new();
        let xs: Vec<_> = (0..500u64).map(|i| cx.input(i)).collect();
        let sums: Vec<_> = (0..64u64).map(|i| { let xs = xs.clone(); cx.derive(move |cx| i + xs.iter().map(|&x| cx[x]).sum::<u64>()) }).collect();
        cx.__settle_with(1, 1);
        assert_eq!(cx[sums[1]], 1 + 499 * 500 / 2);
    }).join().unwrap();
}

#[test]
fn nothing_stays_behind() {
    // (The first thread makes what the process keeps.)
    settle_on_a_thread();
    let before = LIVE.load(Ordering::Relaxed);
    for _ in 0..50 { settle_on_a_thread(); }
    let left = LIVE.load(Ordering::Relaxed) - before;
    assert!(left < 4096, "{left} bytes stayed behind 50 threads");
}
