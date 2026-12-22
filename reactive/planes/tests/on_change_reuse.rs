//! A watcher of a cell disposed watches nothing: not the next cell there.
use craft_planes::root;
use std::{cell::Cell, rc::Rc};

#[test]
fn a_watcher_does_not_move_to_the_next_cell_in_the_place() {
    root(|cx| {
        let (scope, a) = cx.scope(|cx| cx.input(1u64));
        let told = Rc::new(Cell::new(0));
        let n = told.clone();
        cx.on_change(a, move |_| n.set(n.get() + 1));
        cx.flush();
        // Written, then gone with its scope, before the effects run; a new
        // cell (of another row, say) takes the place.
        let b = cx.transaction(|cx| { cx[a] = 2; cx.dispose(scope); cx.input(10u64) });
        assert_eq!(told.get(), 0, "`b` is new, `a` gone");
        cx[b] = 11;
        cx.flush();
        assert_eq!(told.get(), 0, "`b` is not the cell watched");
    });
}

#[test]
fn a_cell_written_then_disposed_stops_its_watcher_quietly() {
    root(|cx| {
        let (scope, (a, d)) = cx.scope(|cx| { let a = cx.input(1u64); (a, cx.derive(move |cx| cx[a] + 1)) });
        cx.on_change(a, |_| ());
        cx.on_change(d, |_| ());
        cx.flush();
        cx.transaction(|cx| { cx[a] = 2; cx.dispose(scope); });
        cx.flush();
    });
}
