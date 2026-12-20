//! Tasks, resources, boundaries (`loading`, `catch`, `reset`), actions and
//! optimistic cells, ported from craft_reactive's `actions.rs` and
//! `async_spec.rs`. Futures here are woken (`poll_ready` polls the woken
//! ones), so the hand-answered server keeps each request's waker.

use craft_planes::root;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::future::{Future, ready};
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

/// Requests answered by hand, numbered as they start.
#[derive(Clone, Default)]
struct Server { replies: Rc<RefCell<BTreeMap<u32, String>>>, wakers: Rc<RefCell<BTreeMap<u32, Waker>>>, started: Rc<Cell<u32>>, dropped: Rc<Cell<u32>> }

struct Reply { server: Server, request: u32 }
impl Future for Reply {
    type Output = String;
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<String> {
        match self.server.replies.borrow_mut().remove(&self.request) {
            Some(v) => Poll::Ready(v),
            None => { self.server.wakers.borrow_mut().insert(self.request, cx.waker().clone()); Poll::Pending }
        }
    }
}
impl Drop for Reply { fn drop(&mut self) { self.server.dropped.set(self.server.dropped.get() + 1) } }

impl Server {
    fn next(&self) -> Reply { self.started.set(self.started.get() + 1); Reply { server: self.clone(), request: self.started.get() } }
    fn answer(&self, cx: &mut craft_planes::Cx, request: u32, text: &str) {
        self.replies.borrow_mut().insert(request, text.into());
        if let Some(w) = self.wakers.borrow_mut().remove(&request) { w.wake() }
        cx.poll_ready();
    }
}

// ------------------------------------------------------------ actions

/// An action's optimistic write holds until the reload it started lands,
/// then goes as the answer shows: never back to the old value.
#[test]
fn an_action_holds_its_optimistic_write_until_its_reload_lands() {
    let server = Server::default();
    let seen = Rc::new(RefCell::new(Vec::new()));
    root(|cx| {
        let s = server.clone();
        let name = cx.resource(|_| (), move |()| s.next());
        let shown = cx.optimistic(move |cx| Some(cx[name].clone()));
        let log = seen.clone();
        cx.effect(move |cx| cx[shown].clone(), move |_, v| log.borrow_mut().push(v));
        cx.flush();
        server.answer(cx, 1, "ada");
        let s = server.clone();
        cx.action(|cx| { cx.set_optimistic(shown, Some("grace".into())); s.next() }, move |cx, _| cx.reload(name));
        assert_eq!(cx[shown].as_deref(), Some("grace"), "shown at once");
        server.answer(cx, 2, "saved");
        assert_eq!(cx[shown].as_deref(), Some("grace"), "held while the reload is in flight");
        assert!(!cx.is_pending(name), "a reload is quiet: pending only by `affects`");
        server.answer(cx, 3, "grace from the server");
        assert_eq!(cx[shown].as_deref(), Some("grace from the server"));
        assert!(!cx.is_pending(name));
    });
    let seen: Vec<Option<String>> = seen.borrow().clone();
    assert_eq!(seen, [Some("ada".into()), Some("grace".into()), Some("grace from the server".into())], "never back to the old value");
}

/// `affects`: what an action declares it changes is pending, with what
/// reads it, until the action ends (Solid 2.0's `affects` + `refresh`); a
/// probe runs again as the verdict flips. Outside an action it panics.
#[test]
fn affects_marks_pending_until_the_action_ends() {
    let server = Server::default();
    let probes = Rc::new(Cell::new(0u32));
    root(|cx| {
        let s = server.clone();
        let name = cx.resource(|_| (), move |()| s.next());
        let label = cx.derive(move |cx| format!("{}!", cx[name]));
        let p = probes.clone();
        let saving = cx.derive(move |cx| { p.set(p.get() + 1); cx.is_pending(label) });
        server.answer(cx, 1, "ada");
        assert!(!cx[saving]);
        let s = server.clone();
        cx.action(|cx| { cx.affects(name); s.next() }, move |cx, _| cx.reload(name));
        assert!(cx.is_pending(name), "declared: pending");
        assert!(cx.is_pending(label), "what reads it");
        assert!(cx[saving], "a probe");
        server.answer(cx, 2, "saved");
        assert!(cx[saving], "still: the reload it started is in flight");
        server.answer(cx, 3, "grace");
        assert!(!cx.is_pending(name) && !cx[saving], "the action ended");
        assert_eq!(cx[label], "grace!");
        assert!(probes.get() >= 3, "the probe ran as the verdict flipped");
    });
}

#[test]
#[should_panic(expected = "`affects` outside an action")]
fn affects_outside_an_action_panics() {
    root(|cx| {
        let x = cx.input(1u32);
        cx.affects(x);
    });
}

/// With nothing reloaded, the action ends when its future does: its write
/// is undone in the transaction where `done` writes the source.
#[test]
fn an_action_without_a_reload_ends_with_its_future() {
    root(|cx| {
        let saved = cx.input(vec!["milk"]);
        let shown = cx.optimistic(move |cx| cx[saved].clone());
        let runs = Rc::new(Cell::new(0));
        let r = runs.clone();
        cx.effect(move |cx| cx[shown].clone(), move |_, _| r.set(r.get() + 1));
        cx.flush();
        cx.action(|cx| {
            let mut next = cx[shown].clone();
            next.push("eggs");
            cx.set_optimistic(shown, next);
            ready(())
        }, move |cx, ()| cx[saved].push("eggs"));
        assert_eq!(cx[shown], ["milk", "eggs"]);
        cx.poll_ready();
        assert_eq!(cx[shown], ["milk", "eggs"]);
        assert_eq!(runs.get(), 2, "the first value, then the optimistic one: the source agrees after");
    });
}

/// A failed mutation undoes its optimistic write: the source never changed.
#[test]
fn a_failed_action_rolls_back() {
    let server = Server::default();
    root(|cx| {
        let saved = cx.input(String::from("draft"));
        let shown = cx.optimistic(move |cx| cx[saved].clone());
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
        let shown = cx.optimistic(move |cx| cx[saved]);
        let s = server.clone();
        cx.action(|cx| { cx.set_optimistic(shown, 1); s.next() }, move |cx, _| cx[saved] = 1);
        let s = server.clone();
        cx.action(|cx| { cx.set_optimistic(shown, 2); s.next() }, move |cx, _| cx[saved] = 2);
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
        let shown = cx.optimistic(move |cx| cx[saved]);
        let s = server.clone();
        let action = cx.action(|cx| { cx.set_optimistic(shown, 5); s.next() }, move |cx, _| cx[saved] = 5);
        assert_eq!(cx[shown], 5);
        cx.cancel_action(action);
        assert_eq!(cx[shown], 0);
        assert_eq!(server.dropped.get(), 1, "its future dropped");
        server.answer(cx, 1, "ok");
        assert_eq!(cx[saved], 0, "`done` never ran");
        cx.cancel_action(action);
        assert_eq!(cx[shown], 0, "cancelling again does nothing");
    });
}

/// Outside actions an optimistic write is an error: nothing would end it.
#[test]
#[should_panic(expected = "`set_optimistic` outside an action")]
fn a_write_outside_an_action_panics() {
    root(|cx| {
        let saved = cx.input(1);
        let shown = cx.optimistic(move |cx| cx[saved]);
        cx.set_optimistic(shown, 9);
    });
}

/// Work a host starts in an action keeps it open until it leaves.
#[test]
fn joined_work_keeps_an_action_open() {
    let server = Server::default();
    root(|cx| {
        let saved = cx.input(0);
        let shown = cx.optimistic(move |cx| cx[saved]);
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

/// A scope's action stops with the scope.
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
        cx.dispose(child);
        server.answer(cx, 1, "ok");
        assert_eq!(cx[saved], 0, "the action stopped with its scope");
    });
}

// ------------------------------------------------------------ tasks

#[test]
fn a_task_delivers_and_a_cancelled_one_does_not() {
    let server = Server::default();
    root(|cx| {
        let out = cx.input(String::new());
        let t1 = cx.task(server.next(), move |cx, v| cx[out] = v);
        let t2 = cx.task(server.next(), move |cx, v| cx[out] = v);
        cx.cancel(t2);
        assert_eq!(server.dropped.get(), 1);
        server.answer(cx, 2, "never");
        server.answer(cx, 1, "one");
        assert_eq!(cx[out], "one");
        cx.cancel(t1);
        cx.cancel(t2);
        // A task ready at once delivers when made.
        cx.task(ready(String::from("now")), move |cx, v| cx[out] = v);
        assert_eq!(cx[out], "now");
    });
}

// ------------------------------------------------------------ resources and boundaries

/// A resource asks for its question at the end of each tick it changed in
/// (the older fetch dropped); the last answer stays, and what reads the
/// written input outside rules holds, while a new one is in flight;
/// `reload` asks again, quietly.
#[test]
fn a_resource_follows_its_question() {
    let server = Server::default();
    root(|cx| {
        let id = cx.input(1u32);
        let s = server.clone();
        let user = cx.resource(move |cx| cx[id], move |_| s.next());
        let view = cx.loading(move |cx| format!("user {}", cx[user]), |_| "loading".into());
        assert_eq!(cx[view], "loading");
        server.answer(cx, 1, "ada");
        assert_eq!(cx[view], "user ada");
        cx.transaction(|cx| cx[id] = 2);
        assert_eq!(cx[view], "user ada", "the last answer while the new one is in flight");
        assert!(cx.is_pending(user));
        cx.transaction(|cx| cx[id] = 3);
        assert_eq!(cx[view], "user ada");
        assert_eq!(server.dropped.get(), 2, "the first answered, the second dropped for the third");
        server.answer(cx, 3, "grace");
        assert_eq!(cx[view], "user grace");
        assert!(!cx.is_pending(user));
        cx.reload(user);
        assert!(!cx.is_pending(user), "a reload is quiet");
        server.answer(cx, 4, "grace again");
        assert_eq!(cx[view], "user grace again");
        assert_eq!(server.started.get(), 4);
    });
}

/// `catch` shows a fallback for an error; `reset` on it reloads what it
/// read.
#[test]
fn catch_and_reset() {
    let server = Server::default();
    root(|cx| {
        let s = server.clone();
        let data = cx.resource(|_| (), move |()| s.next());
        let parsed = cx.derive(move |cx| cx[data].parse::<i32>());
        let view = cx.catch(move |cx| Ok::<_, std::num::ParseIntError>((cx[parsed].clone()? * 2).to_string()), |_, e| format!("error: {e}"));
        let shown = cx.loading(move |cx| cx[view].clone(), |_| "loading".into());
        assert_eq!(cx[shown], "loading");
        server.answer(cx, 1, "x");
        assert_eq!(cx[shown], "error: invalid digit found in string");
        cx.reset(view);
        let _ = cx[shown];
        server.answer(cx, 2, "21");
        assert_eq!(cx[shown], "42");
    });
}
