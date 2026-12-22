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

#[derive(Clone, PartialEq, craft_planes::Model)]
struct Note { title: u64 }
craft_planes::brand!(Notes);

fn asks(ask: fn(&Cx<Local, Notes>, Keyed<u64, Note, Notes>) -> Option<u64>, cx: &mut Cx<Local, Notes>) -> isize {
    let shown = cx.input(None::<Keyed<u64, Note, Notes>>);
    let n = cx.input(0);
    let seen = cx.derive(move |cx| { let _ = cx[n]; cx[shown].map(|c| ask(cx, c)) });
    let mut step = |i: u64| {
        let (s, c) = cx.scope(|cx| { let c = cx.keyed::<u64, Note>(); cx.insert(c, 1, Note { title: i }); c });
        cx[shown] = Some(c);
        assert_eq!(cx[seen], Some(Some(i)));
        cx.dispose(s);
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| { cx[n] += 1; cx[seen] }));
    };
    for i in 0..500 { step(i); }
    let before = LIVE.get();
    for i in 500..1000 { step(i); }
    LIVE.get() - before
}

/// The same rule, asking for an entry of what was shown, or its cells.
#[test]
fn a_rule_that_asks_for_an_ended_entry() {
    std::panic::set_hook(Box::new(|_| ()));
    let cx = &mut Cx::<Local, Notes>::new();
    let grew = asks(|cx, c| cx.get(c, &1).map(|n| n.title), cx);
    assert!(grew < 8192, "{grew} bytes for 500 scopes");
    let grew = asks(|cx, c| { let _ = cx.cells_of(c, &1); cx.get(c, &1).map(|n| n.title) }, cx);
    // (It is refused, and the harness keeps the lines the panics print. The
    // cells it was given were 2,400 bytes each time.)
    assert!(grew < 200_000, "{grew} bytes for 500 scopes, asking for its cells");
}
