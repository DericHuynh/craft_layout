//! An action that reloaded a resource stays open until it answers. When the
//! resource's scope ends first, no answer comes: the action never ends and
//! its optimistic write shows for good.
use craft_planes::root;
use std::cell::Cell;
use std::rc::Rc;

#[test]
fn an_action_ends_with_the_resource_it_waits_on() {
    root(|cx| {
        let n = cx.input(1u32);
        let shown = cx.optimistic(move |cx| cx[n]);
        let first = Rc::new(Cell::new(true));
        let (s, r) = cx.scope(|cx| cx.resource(|_| (), move |_| {
            let quick = first.replace(false);
            async move { if quick { 1u32 } else { std::future::pending().await } }
        }));
        assert_eq!(cx[r], 1);
        cx.action(move |cx| { cx.set_optimistic(shown, 9); async {} }, move |cx, _| cx.reload(r));
        cx.poll_ready();
        assert_eq!(cx[shown], 9);
        cx.dispose(s);
        cx.poll_ready();
        cx.flush();
        assert_eq!(cx[shown], 1, "the action stays open for good");
    });
}
