//! `cells_of` held its entry's slot for good: a list whose rows read their
//! fields through cells (what `cells_of` is for) grows with every key it
//! ever had. One entry at a time, 100,000 of them in turn: the keys, the
//! value slots, a block of field slots each and their edges stay.
use craft_planes::{Model, root};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};

struct Count;
static LIVE: AtomicIsize = AtomicIsize::new(0);
unsafe impl GlobalAlloc for Count {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 { LIVE.fetch_add(l.size() as isize, Relaxed); unsafe { System.alloc(l) } }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) { LIVE.fetch_sub(l.size() as isize, Relaxed); unsafe { System.dealloc(p, l) } }
}
#[global_allocator]
static A: Count = Count;

#[derive(PartialEq, Clone, Model)]
pub struct Note { pub title: u32, pub done: bool, pub at: u64 }

#[test]
fn a_list_of_one_note_at_a_time_stays_small() {
    root(|cx| {
        let notes = cx.keyed::<u32, Note>();
        let turn = |cx: &mut craft_planes::Cx, k: u32| {
            cx.insert(notes, k, Note { title: k, done: false, at: 0 });
            let note = cx.cells_of(notes, &k);
            assert_eq!(cx[note.title], k);
            cx.remove(notes, &k);
        };
        for k in 0..1_000 { turn(cx, k); }
        let before = LIVE.load(Relaxed);
        for k in 1_000..101_000 { turn(cx, k); }
        let grew = LIVE.load(Relaxed) - before;
        assert!(grew < 200_000, "{grew} bytes kept, {} a note gone", grew / 100_000);
    });
}

/// A rule still reads the entry that went: the slot waits for it.
#[test]
fn a_reader_keeps_the_entry_it_reads() {
    root(|cx| {
        let notes = cx.keyed::<u32, Note>();
        let note = |k: u32| Note { title: k, done: false, at: 0 };
        cx.insert(notes, 1, note(1));
        let one = cx.cells_of(notes, &1);
        let title = cx.derive(move |cx| if cx.get(notes, &1).is_some() { cx[one.title] } else { 0 });
        let seen = cx.derive(move |cx| { cx.is_observed(one.title); cx[one.title] });
        assert_eq!((cx[title], cx[seen]), (1, 1));
        cx.remove(notes, &1);
        for k in 2..200 { cx.insert(notes, k, note(k)); cx.cells_of(notes, &k); cx.remove(notes, &k); }
        assert_eq!(cx[title], 0);
        // `seen` has not run since, and reads it still: back, it is the same.
        cx.insert(notes, 1, note(11));
        assert_eq!((cx[title], cx[seen], cx[one.title]), (11, 11, 11));
        cx[one.title] = 12;
        assert_eq!((cx[title], cx[seen]), (12, 12));
    });
}

/// Another entry has the place: the old one's cells are refused.
#[test]
#[should_panic(expected = "a handle used after its scope was disposed")]
fn the_cells_of_an_entry_that_went_are_refused() {
    root(|cx| {
        let notes = cx.keyed::<u32, Note>();
        cx.insert(notes, 1, Note { title: 1, done: false, at: 0 });
        let one = cx.cells_of(notes, &1);
        cx.remove(notes, &1);
        cx.insert(notes, 2, Note { title: 2, done: false, at: 0 });
        cx[one.title] = 9;
    });
}
