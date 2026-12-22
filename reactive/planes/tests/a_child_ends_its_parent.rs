//! A cleanup of a scope ends the scope's parent, which owns the binding
//! family the child bound to: the family is emptied while the child's
//! binding is still to be retired. A panic (index out of bounds); in a flush
//! the binding's compute is dropped twice, from safe code.
use craft_planes::{Scope, root};
use std::cell::Cell;
use std::rc::Rc;

fn ended(in_flush: bool) {
    let held = Rc::new(());
    root(|cx| {
        let x = cx.input(0u32);
        let go = cx.input(false);
        let parent: Rc<Cell<Option<Scope>>> = Rc::default();
        let (p, f) = cx.scope(|cx| cx.bindings::<u32, ()>(|_, _, _| ()));
        parent.set(Some(p));
        let c = cx.scope_in(p, |cx| {
            let h = held.clone();
            cx.bind(f, (), move |cx| { let _ = &h; cx[x] });
            let parent = parent.clone();
            cx.on_cleanup(move |cx| cx.dispose(parent.get().unwrap()));
        }).0;
        cx.flush();
        if in_flush {
            cx.effect(move |cx| cx[go], move |cx, go| if go { cx.dispose(c) });
            cx.flush();
            cx[go] = true;
            cx.flush();
        } else { cx.dispose(c); }
        assert!(!cx.is_live(p) && !cx.is_live(c));
        assert_eq!(Rc::strong_count(&held), 1);
    });
    assert_eq!(Rc::strong_count(&held), 1);
}
#[test]
fn a_child_ended_ends_its_parent() { ended(false) }
/// The binding's compute was dropped twice.
#[test]
fn in_a_flush() { ended(true) }
