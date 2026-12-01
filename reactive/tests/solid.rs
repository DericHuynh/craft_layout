//! What came from Solid 2.0 beyond split effects and projections: writable
//! derives and effect cleanups. Async semantics: `tests/async_spec.rs`.

use craft_reactive::{root, App, Cx};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

fn waker() -> Context<'static> { Context::from_waker(Waker::noop()) }

/// Futures completed by hand, by request number.
#[derive(Clone, Default)]
struct Server { replies: Rc<RefCell<BTreeMap<u32, String>>>, started: Rc<RefCell<Vec<u32>>>, dropped: Rc<Cell<u32>> }

struct Reply { server: Server, request: u32 }
impl Future for Reply {
    type Output = String;
    fn poll(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<String> {
        match self.server.replies.borrow_mut().remove(&self.request) { Some(v) => Poll::Ready(v), None => Poll::Pending }
    }
}
impl Drop for Reply { fn drop(&mut self) { self.server.dropped.set(self.server.dropped.get() + 1); } }

impl Server {
    fn fetch(&self, request: u32) -> Reply { self.started.borrow_mut().push(request); Reply { server: self.clone(), request } }
    fn reply(&self, request: u32, text: &str) { self.replies.borrow_mut().insert(request, text.into()); }
}

#[test]
fn a_writable_derive_holds_a_write_until_its_source_changes() {
    let runs = Cell::new(0);
    root(|cx| {
        let name = cx.input(String::from("Ada"));
        let other = cx.input(0);
        let draft = cx.writable(|cx| { let _ = cx[other]; cx[name].clone() });
        let runs = &runs;
        let shown = cx.derive(move |cx| { runs.set(runs.get() + 1); cx[draft].len() });
        assert_eq!(cx[shown], 3);
        cx[draft] = "Edited".into();
        assert_eq!((cx[draft].as_str(), cx[shown]), ("Edited", 6), "readers see the write");
        // A source change re-runs the rule; its result replaces the write.
        cx[name] = "Grace".into();
        assert_eq!(cx[draft], "Grace");
        // A source change before the write is taken in first: the write holds.
        cx[name] = "Linus".into();
        cx[draft] = "Mine".into();
        assert_eq!(cx[draft], "Mine");
        // A source that changes but gives the same result also resets.
        cx[other] += 1;
        assert_eq!(cx[draft], "Linus");
        // `set` skips an equal value: readers do not re-run.
        assert_eq!(cx[shown], 5);
        runs.set(0);
        cx.set(draft, "Linus".into());
        assert_eq!(cx[shown], 5);
        assert_eq!(runs.get(), 0);
    });
}

#[test]
fn cleanups_run_before_the_next_apply_on_dispose_and_at_the_end() {
    let log = RefCell::new(Vec::new());
    root(|cx| {
        let log = &log;
        let id = cx.input(1);
        let effect = cx.effect(|cx| cx[id], move |cx, id| {
            log.borrow_mut().push(format!("open {id}"));
            cx.on_cleanup(move |_| log.borrow_mut().push(format!("close {id} a")));
            cx.on_cleanup(move |_| log.borrow_mut().push(format!("close {id} b")));
        });
        cx.effect(|cx| cx[id] * 10, move |cx, v| cx.on_cleanup(move |_| log.borrow_mut().push(format!("end {v}"))));
        cx.on_cleanup(move |_| log.borrow_mut().push("root".into()));
        cx[id] = 2;
        cx.transaction(|_| {});
        cx.dispose(effect);
        cx[id] = 3;
        cx.transaction(|_| {});
    });
    assert_eq!(*log.borrow(), [
        "open 1", "close 1 b", "close 1 a", "open 2", // newest first
        "end 10",                                     // before the next apply
        "close 2 b", "close 2 a",                     // dispose
        "end 20", "end 30", "root",                   // the root ends
    ]);
}

/// An effect that owns an inner effect disposes it on cleanup: no owner
/// tree, just a cleanup.
#[test]
fn a_cleanup_disposes_an_inner_effect() {
    let seen = RefCell::new(Vec::new());
    root(|cx| {
        let seen = &seen;
        let mode = cx.input(0);
        let tick = cx.input(0);
        cx.effect(|cx| cx[mode], move |cx, mode| {
            let inner = cx.effect(move |cx| cx[tick], move |_, t| seen.borrow_mut().push((mode, t)));
            cx.on_cleanup(move |cx| cx.dispose(inner));
        });
        cx[tick] = 1;
        cx.transaction(|_| {});
        cx[mode] = 1;
        cx.transaction(|_| {});
        cx[tick] = 2;
        cx.transaction(|_| {});
    });
    assert_eq!(*seen.borrow(), [(0, 0), (0, 1), (1, 1), (1, 2)]);
}

#[test]
fn an_app_runs_cleanups_when_dropped() {
    let closed = Rc::new(Cell::new(false));
    let flag = closed.clone();
    let app = App::<()>::new(move |cx| {
        cx.on_cleanup(move |_| flag.set(true));
        Box::new(|_: &mut Cx<'_, '_>, ()| {})
    });
    assert!(!closed.get());
    drop(app);
    assert!(closed.get());
}

/// Cancelling a finished task does not cancel the task that reuses its slot.
#[test]
fn a_stale_task_handle_cancels_nothing() {
    let server = Server::default();
    root(|cx| {
        let out = cx.input(String::new());
        let first = cx.task(server.fetch(1), move |cx, v| cx[out] = v);
        server.reply(1, "one");
        cx.poll(&mut waker());
        let _second = cx.task(server.fetch(2), move |cx, v| cx[out] = v);
        cx.cancel(first);
        server.reply(2, "two");
        cx.poll(&mut waker());
        assert_eq!(cx[out], "two");
    });
}
