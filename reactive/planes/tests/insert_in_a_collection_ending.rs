//! An effect ends the scope of a collection and something writes an entry
//! of it in the same flush (by a handle that outlives it, or a projection
//! run again): the value the entry had, still to be dropped, is written
//! over. Its destructor never runs. Nor do those of values put in at slots
//! past the marks it had as it ended.
use craft_planes::root;
use std::rc::Rc;

#[test]
fn a_value_written_over_is_dropped() {
    let held = Rc::new(());
    root(|cx| {
        let go = cx.input(false);
        let h = held.clone();
        let (s, c) = cx.scope(|cx| { let c = cx.keyed::<u32, Rc<()>>(); cx.insert(c, 7, held.clone()); c });
        cx.effect(move |cx| cx[go], move |cx, go| if go { cx.dispose(s); cx.insert(c, 7, h.clone()); });
        cx.flush();
        cx[go] = true;
        cx.flush();
    });
    assert_eq!(Rc::strong_count(&held), 1);
}

#[test]
fn a_projection_run_again_drops_what_it_had() {
    let held = Rc::new(());
    root(|cx| {
        let go = cx.input(0u32);
        let h = held.clone();
        let (s, p) = cx.scope(|cx| cx.project(move |cx, out| { out.insert(7u32, (cx[go], h.clone())); }));
        cx.effect(move |cx| cx[go], move |cx, go| if go == 1 { cx.dispose(s); });
        cx.effect(move |cx| { cx[go]; cx.get(p, &7).map(|v| v.0) }, |_, _| ());
        cx.flush();
        cx[go] = 1;
        cx.flush();
    });
    assert_eq!(Rc::strong_count(&held), 1);
}

#[test]
fn values_put_in_since_are_dropped() {
    let held = Rc::new(());
    root(|cx| {
        let go = cx.input(false);
        let h = held.clone();
        let (s, c) = cx.scope(|cx| cx.keyed::<u32, Rc<()>>());
        cx.effect(move |cx| cx[go], move |cx, go| if go { cx.dispose(s); for i in 0..100 { cx.insert(c, i, h.clone()); } });
        cx.flush();
        cx[go] = true;
        cx.flush();
    });
    assert_eq!(Rc::strong_count(&held), 1);
}
