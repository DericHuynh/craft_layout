//! A rule that outlives a collection's scope and asks `changed_since` of it
//! runs again as it is emptied, and makes the ended collection a change log
//! that nothing owns: the log, and the collection's place it keeps in use,
//! stay for good, once per scope.
use craft_planes::{Cx, Keyed, Local};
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

// (A default context refuses the handle of an ended collection.)
craft_planes::brand!(Shown);

/// The bytes `rounds` of `step` leave behind, after as many to warm up.
fn growth(cx: &mut Cx<Local, Shown>, rounds: u64, mut step: impl FnMut(&mut Cx<Local, Shown>, u64)) -> isize {
    for i in 0..rounds { step(cx, i); }
    let before = LIVE.get();
    for i in rounds..2 * rounds { step(cx, i); }
    LIVE.get() - before
}

#[test]
fn a_rule_that_follows_the_collection_shown() {
    let cx = &mut Cx::<Local, Shown>::new();
    {
        let shown = cx.input(None::<Keyed<u64, u64, Shown>>);
        let seen = cx.derive(move |cx| cx[shown].map(|c| cx.changed_since(c, 0).0.is_none()));
        let grew = growth(cx, 500, |cx, i| {
            let (s, c) = cx.scope(|cx| { let c = cx.keyed::<u64, u64>(); cx.insert(c, i, i); c });
            cx[shown] = Some(c);
            assert_eq!(cx[seen], Some(true));
            cx.dispose(s);
            assert_eq!(cx[seen], Some(true));
        });
        assert!(grew < 8192, "{grew} bytes for 500 scopes");
    }
}
