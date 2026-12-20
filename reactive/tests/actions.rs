//! Actions and optimistic cells, as Solid 2.0's `action` and
//! `createOptimistic` (`Cx::action`, `Cx::optimistic`).
//!
//! An action's optimistic writes show at once and stay until the action
//! ends: its future has finished and every resource reloaded in it has
//! landed. Then they are undone in the same round as the answers reveal, so
//! a reader goes straight from the optimistic value to the server's.

use craft_reactive::root;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::future::{Future, ready};
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

fn waker() -> Context<'static> { Context::from_waker(Waker::noop()) }

/// Requests answered by hand, numbered as they start.
#[derive(Clone, Default)]
struct Server { replies: Rc<RefCell<BTreeMap<u32, String>>>, started: Rc<Cell<u32>> }

struct Reply { server: Server, request: u32 }
impl Future for Reply {
    type Output = String;
    fn poll(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<String> {
        match self.server.replies.borrow_mut().remove(&self.request) { Some(v) => Poll::Ready(v), None => Poll::Pending }
    }
}

impl Server {
    fn next(&self) -> Reply { self.started.set(self.started.get() + 1); Reply { server: self.clone(), request: self.started.get() } }
    fn answer(&self, cx: &mut craft_reactive::Cx<'_, '_>, request: u32, text: &str) {
        self.replies.borrow_mut().insert(request, text.into());
        cx.poll(&mut waker());
    }
}

/// The counterexample that made `action` a primitive: without it, a
/// reload that clears an optimistic value shows the old value while the
/// reload is in flight. With it, the optimistic value holds until the
/// reload lands, and the resource reads as pending meanwhile.
#[test]
fn an_action_holds_its_optimistic_write_until_its_reload_lands() {
    let server = Server::default();
    let seen = Rc::new(RefCell::new(Vec::new()));
    root(|cx| {
        let s = server.clone();
        let name = cx.resource(|_| (), move |()| s.next());
        let shown = cx.optimistic(move |cx| cx[name].clone());
        let log = seen.clone();
        cx.effect(move |cx| cx[shown].clone(), move |_, v| log.borrow_mut().push(v));
        server.answer(cx, 1, "ada");
        let s = server.clone();
        cx.action(|cx| { cx.set_optimistic(shown, Some("grace".into())); s.next() }, move |cx, _| cx.reload(name));
        assert_eq!(cx[shown].as_deref(), Some("grace"), "shown at once");
        server.answer(cx, 2, "saved");
        assert_eq!(cx[shown].as_deref(), Some("grace"), "held while the reload is in flight");
        assert!(cx.is_pending(name), "the reloaded resource is pending in the action");
        server.answer(cx, 3, "grace from the server");
        assert_eq!(cx[shown].as_deref(), Some("grace from the server"));
        assert!(!cx.is_pending(name));
    });
    let seen: Vec<Option<String>> = seen.borrow().clone();
    assert_eq!(seen, [Some("ada".into()), Some("grace".into()), Some("grace from the server".into())], "never back to the old value");
}

/// With nothing reloaded, the action ends when its future does: its write
/// is undone in the transaction where `done` writes the source.
#[test]
fn an_action_without_a_reload_ends_with_its_future() {
    root(|cx| {
        let saved = cx.input(vec!["milk"]);
        let shown = cx.optimistic(|cx| cx[saved].clone());
        let runs = Rc::new(Cell::new(0));
        let r = runs.clone();
        cx.effect(move |cx| cx[shown].clone(), move |_, _| r.set(r.get() + 1));
        cx.action(|cx| {
            let mut next = cx[shown].clone();
            next.push("eggs");
            cx.set_optimistic(shown, next);
            ready(())
        }, |cx, ()| cx[saved].push("eggs"));
        assert_eq!(cx[shown], ["milk", "eggs"]);
        cx.poll(&mut waker());
        assert_eq!(cx[shown], ["milk", "eggs"]);
        assert_eq!(runs.get(), 2, "the optimistic value, then nothing new: the source agrees");
    });
}

/// A failed mutation undoes its optimistic write: the source never changed.
#[test]
fn a_failed_action_rolls_back() {
    let server = Server::default();
    root(|cx| {
        let saved = cx.input(String::from("draft"));
        let shown = cx.optimistic(|cx| cx[saved].clone());
        let s = server.clone();
        cx.action(|cx| { cx.set_optimistic(shown, "published".into()); s.next() }, move |cx, reply| if reply == "ok" { cx[saved] = "published".into() });
        assert_eq!(cx[shown], "published");
        server.answer(cx, 1, "error");
        assert_eq!(cx[shown], "draft", "rolled back");
    });
}

/// Two actions on one cell: the later write shows, and the earlier action's
/// end does not undo it; the later one's does.
#[test]
fn a_later_action_keeps_its_write_when_an_earlier_one_ends() {
    let server = Server::default();
    root(|cx| {
        let saved = cx.input(0);
        let shown = cx.optimistic(|cx| cx[saved]);
        let s = server.clone();
        cx.action(|cx| { cx.set_optimistic(shown, 1); s.next() }, |cx, _| cx[saved] = 1);
        let s = server.clone();
        cx.action(|cx| { cx.set_optimistic(shown, 2); s.next() }, |cx, _| cx[saved] = 2);
        assert_eq!(cx[shown], 2);
        server.answer(cx, 1, "ok");
        assert_eq!(cx[shown], 2, "the first action's end leaves the second's write");
        server.answer(cx, 2, "ok");
        assert_eq!(cx[shown], 2);
        assert_eq!(cx[saved], 2);
    });
}

/// A cancelled action does not run `done`, and its write is undone.
#[test]
fn a_cancelled_action_is_undone() {
    let server = Server::default();
    root(|cx| {
        let saved = cx.input(0);
        let shown = cx.optimistic(|cx| cx[saved]);
        let s = server.clone();
        let action = cx.action(|cx| { cx.set_optimistic(shown, 5); s.next() }, |cx, _| cx[saved] = 5);
        assert_eq!(cx[shown], 5);
        cx.cancel_action(action);
        assert_eq!(cx[shown], 0);
        server.answer(cx, 1, "ok");
        assert_eq!(cx[saved], 0, "`done` never ran");
        cx.cancel_action(action);
        assert_eq!(cx[shown], 0, "cancelling again does nothing");
    });
}

/// Outside actions, an optimistic write lasts until its transaction ends.
#[test]
fn a_write_outside_an_action_ends_with_its_transaction() {
    root(|cx| {
        let saved = cx.input(1);
        let shown = cx.optimistic(|cx| cx[saved]);
        cx.transaction(|cx| {
            cx.set_optimistic(shown, 9);
            assert_eq!(cx[shown], 9, "visible within the transaction");
        });
        assert_eq!(cx[shown], 1);
    });
}

/// Work a host starts in an action keeps it open until it leaves.
#[test]
fn joined_work_keeps_an_action_open() {
    let server = Server::default();
    root(|cx| {
        let saved = cx.input(0);
        let shown = cx.optimistic(|cx| cx[saved]);
        let joined = Rc::new(RefCell::new(None));
        let (j, s) = (joined.clone(), server.clone());
        cx.action(|cx| { cx.set_optimistic(shown, 3); s.next() }, move |cx, _| *j.borrow_mut() = cx.join_action());
        server.answer(cx, 1, "ok");
        assert_eq!(cx[shown], 3, "held by the joined work");
        cx[saved] = 3;
        let work = joined.borrow_mut().take().expect("joined inside `done`");
        cx.leave_action(work);
        assert_eq!(cx[shown], 3);
        cx[saved] = 4;
        assert_eq!(cx[shown], 4, "the overlay is gone");
        assert!(cx.join_action().is_none(), "outside actions there is nothing to join");
    });
}

/// A scope's action stops with the scope, and its write is undone; a
/// scope's optimistic cell drops its undos when the scope ends.
#[test]
fn a_scoped_action_ends_with_its_scope() {
    let server = Server::default();
    root(|cx| {
        let saved = cx.input(0);
        let s = server.clone();
        let (child, ()) = cx.scope(|cx| {
            let shown = cx.optimistic(move |cx| cx[saved]);
            let watched = cx.derive(move |cx| cx[shown]);
            cx.action(|cx| { cx.set_optimistic(shown, 7); s.next() }, move |cx, _| cx[saved] = 7);
            assert_eq!(cx[watched], 7);
        });
        cx.dispose_scope(child);
        server.answer(cx, 1, "ok");
        assert_eq!(cx[saved], 0, "the action stopped with its scope");
    });
}
