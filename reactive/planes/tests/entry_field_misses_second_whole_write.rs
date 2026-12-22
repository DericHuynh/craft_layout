//! A reader of an entry's field hears of the first write of the whole
//! entry, then of none after it: the field's slot reads its collection's
//! hook, and loses that edge when it first runs.
use craft_planes::{Model, root};

#[derive(PartialEq, Clone, Debug, Model)]
pub struct Row { pub a: u32, pub b: u32 }

#[test]
fn a_field_reader_hears_of_every_whole_write() {
    root(|cx| {
        let rows = cx.keyed::<u32, Row>();
        cx.insert(rows, 1, Row { a: 1, b: 1 });
        let row = cx.cells_of(rows, &1);
        let a = cx.derive(move |cx| cx[row.a]);
        assert_eq!(cx[a], 1);
        for n in 2..6 {
            cx.insert(rows, 1, Row { a: n, b: 0 });
            assert_eq!(cx[row.a], n);
            assert_eq!(cx[a], n, "whole write {}", n - 1);
        }
    });
}

#[test]
fn an_effect_on_a_field_hears_of_every_whole_write() {
    let seen = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let told = seen.clone();
    root(|cx| {
        let rows = cx.keyed::<u32, Row>();
        cx.insert(rows, 1, Row { a: 1, b: 1 });
        let row = cx.cells_of(rows, &1);
        cx.effect(move |cx| cx[row.a], move |_, a| told.borrow_mut().push(a));
        cx.flush();
        for n in 2..6 { cx.transaction(|cx| cx.get_mut(rows, &1).unwrap().a = n); }
    });
    assert_eq!(*seen.borrow(), [1, 2, 3, 4, 5]);
}

/// Cells asked for after the collection's other entries have some, and
/// this one was written: its hook was raised with nothing reading it, and
/// is never raised again.
#[test]
fn cells_asked_for_after_a_write_hear_of_the_next() {
    root(|cx| {
        let rows = cx.keyed::<u32, Row>();
        cx.insert(rows, 1, Row { a: 1, b: 1 });
        cx.insert(rows, 2, Row { a: 1, b: 1 });
        let _ = cx.cells_of(rows, &2);
        cx.insert(rows, 1, Row { a: 2, b: 1 });
        let row = cx.cells_of(rows, &1);
        let a = cx.derive(move |cx| cx[row.a]);
        assert_eq!(cx[a], 2);
        cx.insert(rows, 1, Row { a: 3, b: 1 });
        assert_eq!(cx[a], 3);
    });
}
