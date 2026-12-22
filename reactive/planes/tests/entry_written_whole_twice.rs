//! A field of a collection's entry (`cells_of`) read by a rule: the first
//! time the entry is written whole its reader runs again, the second time
//! it does not, and shows the old value for good. A field's slot subscribed
//! to its entry's hook once, when made; run, it records no read, so it
//! leaves the hook.
use craft_planes::{Model, root};

#[derive(Clone, PartialEq, Debug, Model)]
struct Note { title: String, size: u64 }
fn note(size: u64) -> Note { Note { title: size.to_string(), size } }

#[test]
fn a_field_follows_every_write() {
    root(|cx| {
        let c = cx.keyed::<u32, Note>();
        cx.insert(c, 0, note(1));
        let cells = cx.cells_of(c, &0);
        let size = cx.derive(move |cx| cx[cells.size]);
        assert_eq!(cx[size], 1);
        cx.insert(c, 0, note(2));
        assert_eq!(cx[size], 2);
        cx.insert(c, 0, note(3));
        assert_eq!(cx[size], 3);
    });
}

/// The hook has a slot for every entry up to the last asked for: one is
/// written before its cells are made.
#[test]
fn an_entry_written_before_its_cells_are_made() {
    root(|cx| {
        let c = cx.keyed::<u32, Note>();
        cx.insert(c, 0, note(1));
        cx.insert(c, 1, note(1));
        let _ = cx.cells_of(c, &1);
        cx.insert(c, 0, note(2));
        let cells = cx.cells_of(c, &0);
        let size = cx.derive(move |cx| cx[cells.size]);
        assert_eq!(cx[size], 2);
        cx.insert(c, 0, note(3));
        assert_eq!(cx[size], 3);
    });
}

#[test]
fn readers_that_look_at_different_times() {
    root(|cx| {
        let c = cx.keyed::<u32, Note>();
        cx.insert(c, 0, note(1));
        let cells = cx.cells_of(c, &0);
        let (a, b) = (cx.derive(move |cx| cx[cells.title].clone()), cx.derive(move |cx| cx[cells.size]));
        for i in 2..20 {
            cx.insert(c, 0, note(i));
            if i % 2 == 0 { assert_eq!(cx[a], i.to_string()); }
            if i % 3 == 0 { assert_eq!(cx[b], i); }
            if i % 5 == 0 { cx[cells.size] = 100 + i; assert_eq!(cx[b], 100 + i); }
        }
    });
}
