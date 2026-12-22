//! A missing key read in a rule takes a slot, freed when its last reader
//! leaves it. Read in an `untrack` block it gets no reader, so none ever
//! leaves: the slot (and the member of a `which` or `members`) is kept for
//! every key ever asked of.
use craft_planes::{Cx, root};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

struct Counting;
thread_local!(static LIVE: Cell<isize> = const { Cell::new(0) });
fn grew(by: isize) { let _ = LIVE.try_with(|l| l.set(l.get() + by)); }
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 { grew(l.size() as isize); unsafe { System.alloc(l) } }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) { grew(-(l.size() as isize)); unsafe { System.dealloc(p, l) } }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 { grew(n as isize - l.size() as isize); unsafe { System.realloc(p, l, n) } }
}
#[global_allocator]
static ALLOC: Counting = Counting;

/// The bytes `rounds` of `step` leave behind, after as many to warm up.
fn growth(cx: &mut Cx, rounds: u64, mut step: impl FnMut(&mut Cx, u64)) -> isize {
    for i in 0..rounds { step(cx, i); }
    let before = LIVE.get();
    for i in rounds..2 * rounds { step(cx, i); }
    LIVE.get() - before
}

#[test]
fn a_collection() {
    root(|cx| {
        let c = cx.keyed::<u64, u64>();
        let n = cx.input(0u64);
        let found = cx.derive(move |cx| { let k = cx[n]; cx.untrack(|cx| cx.get(c, &k).is_some()) });
        let grew = growth(cx, 10_000, |cx, i| { cx[n] = i; assert!(!cx[found]); });
        assert!(grew < 8192, "{grew} bytes for 10000 keys");
    });
}

#[test]
fn a_choice() {
    root(|cx| {
        let n = cx.input(0u64);
        let chosen = cx.which(move |cx| cx[n]);
        let next = cx.derive(move |cx| { let k = cx[n]; cx.untrack(|cx| chosen.is(cx, &(k + 1))) });
        let grew = growth(cx, 10_000, |cx, i| { cx[n] = i; assert!(!cx[next]); });
        assert!(grew < 8192, "{grew} bytes for 10000 keys");
    });
}

#[test]
fn a_set() {
    root(|cx| {
        let n = cx.input(0u64);
        let chosen = cx.members(move |cx| Some(cx[n]));
        let next = cx.derive(move |cx| { let k = cx[n]; cx.untrack(|cx| chosen.is(cx, &(k + 1))) });
        let grew = growth(cx, 10_000, |cx, i| { cx[n] = i; assert!(!cx[next]); });
        assert!(grew < 8192, "{grew} bytes for 10000 keys");
    });
}

/// A `track` block inside still depends on the key.
#[test]
fn tracked_again_inside() {
    root(|cx| {
        let c = cx.keyed::<u64, u64>();
        let chosen = cx.input(0u64);
        let which = cx.which(move |cx| cx[chosen]);
        let found = cx.derive(move |cx| cx.untrack(|cx| cx.track(|cx| (cx.get(c, &7).copied(), which.is(cx, &7)))));
        assert_eq!(cx[found], (None, false));
        cx.insert(c, 7, 1);
        assert_eq!(cx[found], (Some(1), false));
        cx[chosen] = 7;
        assert_eq!(cx[found], (Some(1), true));
    });
}
