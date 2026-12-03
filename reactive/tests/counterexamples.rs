//! Why each primitive exists: what goes wrong when another one stands in.
//!
//! Each test builds the case with the other primitives and asserts the
//! failure. The fixes are tested with their primitives: `tests/keyed.rs`
//! (`DESIGN_LOG.md`).

use craft_reactive::root;
use std::cell::Cell;
use std::collections::HashMap;

/// Input vs derive: a derive cannot stand in for an input. `doubled` must
/// follow `count`; nothing can write it (`compile_fail` doctest in the
/// crate). And an input cannot follow anything: without a rule it keeps its
/// first value.
#[test]
fn an_input_cannot_follow_another_cell() {
    root(|cx| {
        let count = cx.input(1);
        let copied = cx.input(cx[count] * 2);
        cx[count] = 5;
        assert_eq!(cx[copied], 2, "stale: an input has no rule");
        let doubled = cx.derive(|cx| cx[count] * 2);
        assert_eq!(cx[doubled], 10);
    });
}

/// Effect vs derive: a derive cannot carry side effects. It is lazy, so one
/// nobody reads never runs after creation, and the "save" is lost. An
/// effect applies once per transaction in which what it read changed.
#[test]
fn a_derive_with_side_effects_loses_them() {
    let saves = Cell::new(0);
    let delivered = Cell::new(0);
    root(|cx| {
        let doc = cx.input(String::from("a"));
        let _save = cx.derive(|cx| { saves.set(saves.get() + 1); cx[doc].len() });
        cx.effect(|cx| cx[doc].len(), |_, _| delivered.set(delivered.get() + 1));
        for text in ["ab", "abc", "abcd"] {
            cx.transaction(|cx| cx[doc] = text.into());
        }
    });
    assert_eq!(saves.get(), 1, "only the creation run: three edits were never saved");
    assert_eq!(delivered.get(), 4, "at creation and after each edit");
}

/// Keyed vs a cell holding a map: a `HashMap` input cannot track keys
/// individually. Toggling one task re-runs the reader of every other task.
/// Fixed by a collection: `a_reader_of_one_key_reruns_only_for_that_key`.
#[test]
fn a_map_in_one_cell_reruns_every_reader() {
    let runs = Cell::new(0);
    root(|cx| {
        let tasks = cx.input((0..100).map(|i| (i, false)).collect::<HashMap<u32, bool>>());
        let readers: Vec<_> = (0..100u32).map(|i| {
            let runs = &runs;
            cx.derive(move |cx| { runs.set(runs.get() + 1); cx[tasks][&i] })
        }).collect();
        runs.set(0);
        *cx[tasks].get_mut(&7).unwrap() = true;
        for r in &readers { let _ = cx[*r]; }
        assert_eq!(runs.get(), 100, "one toggle re-ran all 100 readers");
    });
}

/// Fold vs a derive over many entries: a derived count re-scans every entry
/// on each insert, O(n) per change where O(1) is possible. Fixed by a fold:
/// `a_fold_counts_without_rescanning` (1,000 visits).
#[test]
fn a_derived_count_rescans_everything() {
    const N: u32 = if cfg!(miri) { 100 } else { 1000 };
    let visited = Cell::new(0);
    root(|cx| {
        let messages = cx.input(Vec::<u32>::new());
        let unread = cx.derive(|cx| cx[messages].iter().filter(|&&m| { visited.set(visited.get() + 1); m % 2 == 0 }).count());
        for m in 0..N {
            cx[messages].push(m);
            let _ = cx[unread];
        }
    });
    assert_eq!(visited.get(), N * (N + 1) / 2, "quadratic in total: every insert rescans");
}

/// Action vs input + reload: an optimistic value kept in an input and
/// cleared in the transaction that reloads the server's copy shows the old
/// value while the reload is in flight (a reload is quiet, and the cleared
/// input is not held with it). An action holds the clear until the reload
/// lands (`tests/actions.rs`).
#[test]
fn an_optimistic_input_flashes_back_while_its_reload_is_in_flight() {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::task::{Context, Waker};
    let answer: Rc<RefCell<Option<&'static str>>> = Rc::new(RefCell::new(Some("ada")));
    root(|cx| {
        let a = answer.clone();
        let name = cx.resource(|_| (), move |()| {
            let a = a.clone();
            std::future::poll_fn(move |_| match a.borrow_mut().take() { Some(v) => std::task::Poll::Ready(v), None => std::task::Poll::Pending })
        });
        let overlay = cx.input(None::<&str>);
        let shown = cx.derive(move |cx| cx[overlay].or(cx[name]));
        cx.poll(&mut Context::from_waker(Waker::noop()));
        cx[overlay] = Some("grace");
        assert_eq!(cx[shown], Some("grace"));
        cx.transaction(|cx| { cx.reload(name); cx[overlay] = None; });
        assert_eq!(cx[shown], Some("ada"), "flashes back to the old value");
    });
}
