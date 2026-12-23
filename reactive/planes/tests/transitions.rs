//! Holds use rule IDs from Solid 2.0's transition documentation.
//! A tick is a transaction. "Outside rules" is a read with `&mut Cx`. A
//! resource read outside rules shows its committed answer (`shown`: `None`
//! before the first); an effect over one with no answer waits.

use craft_planes::{root, Cx, Resource};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

/// Requests answered by hand; each keeps its waker.
#[derive(Clone, Default)]
struct Server { replies: Rc<RefCell<BTreeMap<u32, String>>>, wakers: Rc<RefCell<BTreeMap<u32, Waker>>>, started: Rc<RefCell<Vec<u32>>>, dropped: Rc<Cell<u32>> }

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
impl Drop for Reply { fn drop(&mut self) { self.server.dropped.set(self.server.dropped.get() + 1); } }

impl Server {
    fn fetch(&self, request: u32) -> Reply { self.started.borrow_mut().push(request); Reply { server: self.clone(), request } }
    fn started(&self) -> Vec<u32> { self.started.borrow().clone() }
    fn answer(&self, cx: &mut Cx, request: u32, text: &str) {
        self.replies.borrow_mut().insert(request, text.into());
        if let Some(w) = self.wakers.borrow_mut().remove(&request) { w.wake() }
        cx.poll_ready();
    }
}

/// A resource's committed answer, read outside rules.
fn shown(cx: &Cx, r: Resource<String>) -> Option<String> { cx.try_read(|cx| cx[r].clone()) }

/// F-9, D-23, D-6: before its first answer an async value is loading. An
/// effect that reads it is withheld until the answer arrives.
#[test]
fn f9_a_first_load_is_loading_not_pending() {
    let server = Server::default();
    let runs = Rc::new(RefCell::new(Vec::new()));
    root(|cx| {
        let s = server.clone();
        let name = cx.resource(|_| 1u32, move |id| s.fetch(id));
        let r = runs.clone();
        cx.effect(move |cx| cx[name].clone(), move |_, v| r.borrow_mut().push(v));
        cx.flush();
        assert_eq!(shown(cx, name), None);
        assert!(runs.borrow().is_empty(), "withheld until ready");
        server.answer(cx, 1, "ada");
        assert_eq!(shown(cx, name).as_deref(), Some("ada"));
        assert_eq!(*runs.borrow(), ["ada"], "runs once, with the answer");
    });
}

/// F-9, F-2, S-25: a new question makes the value pending; outside rules it
/// stays at the committed answer, and so does what derives from the write
/// that asked, until the answer commits.
#[test]
fn f2_a_new_question_holds_its_change() {
    let server = Server::default();
    root(|cx| {
        let user = cx.input(1u32);
        let s = server.clone();
        let name = cx.resource(move |cx| cx[user], move |id| s.fetch(id));
        let label = cx.derive(move |cx| format!("user {}", cx[user]));
        server.answer(cx, 1, "ada");
        assert_eq!(cx[label], "user 1");
        cx.transaction(|cx| cx[user] = 2);
        assert!(cx.is_pending(name));
        assert_eq!(shown(cx, name).as_deref(), Some("ada"), "committed answer");
        assert_eq!(cx[label], "user 1", "held with the write");
        assert!(cx.is_pending(label));
        server.answer(cx, 2, "grace");
        assert_eq!((shown(cx, name).as_deref(), cx[label].as_str()), (Some("grace"), "user 2"));
        assert!(!cx.is_pending(name) && !cx.is_pending(label));
    });
}

/// S-4, S-3: a write that asks no new question shows at once, even in the
/// same tick as one that does, and its effects run.
#[test]
fn s4_an_unrelated_write_shows_at_once() {
    let server = Server::default();
    let seen = Rc::new(RefCell::new(Vec::new()));
    root(|cx| {
        let user = cx.input(1u32);
        let theme = cx.input("light");
        let s = server.clone();
        let name = cx.resource(move |cx| cx[user], move |id| s.fetch(id));
        let (s1, s2) = (seen.clone(), seen.clone());
        cx.effect(move |cx| cx[theme], move |_, t| s1.borrow_mut().push(format!("theme {t}")));
        cx.effect(move |cx| cx[name].clone(), move |_, n| s2.borrow_mut().push(format!("name {n}")));
        cx.flush();
        server.answer(cx, 1, "ada");
        cx.transaction(|cx| { cx[user] = 2; cx[theme] = "dark"; });
        assert_eq!(seen.borrow().last().unwrap(), "theme dark", "ran in the same tick");
        server.answer(cx, 2, "grace");
        assert_eq!(*seen.borrow(), ["theme light", "name ada", "theme dark", "name grace"]);
    });
}

/// D-25, D-29: an effect over held work waits for the hold and runs once,
/// with the committed answer; it never sees a mix.
#[test]
fn d25_a_held_effect_runs_once_at_commit() {
    let server = Server::default();
    let seen = Rc::new(RefCell::new(Vec::new()));
    root(|cx| {
        let user = cx.input(1u32);
        let s = server.clone();
        let name = cx.resource(move |cx| cx[user], move |id| s.fetch(id));
        let r = seen.clone();
        cx.effect(move |cx| format!("{} {}", cx[user], cx[name]), move |_, v| r.borrow_mut().push(v));
        cx.flush();
        server.answer(cx, 1, "ada");
        cx.transaction(|cx| cx[user] = 2);
        cx.transaction(|cx| cx[user] = 3); // a newer question in the same hold (D-8)
        assert_eq!(*seen.borrow(), ["1 ada"]);
        server.answer(cx, 2, "stale");
        assert_eq!(seen.borrow().len(), 1, "a superseded answer reveals nothing");
        server.answer(cx, 3, "linus");
        assert_eq!(*seen.borrow(), ["1 ada", "3 linus"]);
    });
}

/// S-11, D-9, D-33: holds read together by one derivation merge and reveal
/// as one; a landed answer waits in the hold (`latest` shows it). Holds on
/// disjoint graphs reveal independently.
#[test]
fn s11_holds_read_together_reveal_together() {
    for shared in [true, false] {
        let server = Server::default();
        root(|cx| {
            let x = cx.input(1u32);
            let y = cx.input(1u32);
            let (s, t) = (server.clone(), server.clone());
            let a = cx.resource(move |cx| cx[x], move |v| s.fetch(v));
            let b = cx.resource(move |cx| cx[y], move |v| t.fetch(100 + v));
            if shared {
                cx.effect(move |cx| (cx[a].clone(), cx[b].clone()), |_, _| {});
            } else {
                cx.effect(move |cx| cx[a].clone(), |_, _| {});
                cx.effect(move |cx| cx[b].clone(), |_, _| {});
            }
            cx.flush();
            server.answer(cx, 1, "a1");
            server.answer(cx, 101, "b1");
            cx.transaction(|cx| { cx[x] = 2; cx[y] = 2; });
            server.answer(cx, 2, "a2");
            if shared {
                assert_eq!(shown(cx, a).as_deref(), Some("a1"), "waits for b");
                assert_eq!(cx.latest(a.cell()).map(|s| s.as_str()), Some("a2"));
                assert!(cx.is_pending(a));
            } else {
                assert_eq!(shown(cx, a).as_deref(), Some("a2"), "independent");
                assert!(!cx.is_pending(a));
            }
            server.answer(cx, 102, "b2");
            assert_eq!((shown(cx, a).as_deref(), shown(cx, b).as_deref()), (Some("a2"), Some("b2")));
        });
    }
}

/// D-9, RFC 05: a question that depends on another in flight waits for it,
/// never asking with a stale key, then joins its hold: both reveal together.
#[test]
fn d9_a_dependent_question_waits_and_joins() {
    let server = Server::default();
    root(|cx| {
        let user = cx.input(1u32);
        let (s, t) = (server.clone(), server.clone());
        let name = cx.resource(move |cx| cx[user], move |id| s.fetch(id));
        let posts = cx.resource(move |cx| cx[name].len() as u32, move |len| t.fetch(1000 + len));
        cx.flush();
        assert_eq!(server.started(), [1], "posts waits for name");
        server.answer(cx, 1, "ada");
        assert_eq!(server.started(), [1, 1003]);
        assert_eq!(shown(cx, name), None, "the first load reveals with posts");
        server.answer(cx, 1003, "ada's posts");
        assert_eq!((shown(cx, name).as_deref(), shown(cx, posts).as_deref()), (Some("ada"), Some("ada's posts")));
        cx.transaction(|cx| cx[user] = 2);
        assert_eq!(server.started(), [1, 1003, 2]);
        server.answer(cx, 2, "grace");
        assert_eq!(server.started(), [1, 1003, 2, 1005]);
        assert_eq!(shown(cx, name).as_deref(), Some("ada"), "held with posts");
        server.answer(cx, 1005, "grace's posts");
        assert_eq!((shown(cx, name).as_deref(), shown(cx, posts).as_deref()), (Some("grace"), Some("grace's posts")));
    });
}

/// F-9, RFC 05 `refresh`: asking the same question again is quiet: nothing
/// pending or held, effects keep running, the fresh answer shows on landing.
#[test]
fn f9_a_reload_is_quiet() {
    let server = Server::default();
    let seen = Rc::new(RefCell::new(Vec::new()));
    root(|cx| {
        let s = server.clone();
        let feed = cx.resource(|_| 7u32, move |id| s.fetch(id));
        let r = seen.clone();
        cx.effect(move |cx| cx[feed].clone(), move |_, v| r.borrow_mut().push(v));
        cx.flush();
        server.answer(cx, 7, "old");
        cx.reload(feed);
        cx.flush();
        assert!(!cx.is_pending(feed));
        assert_eq!(shown(cx, feed).as_deref(), Some("old"));
        server.answer(cx, 7, "new");
        assert_eq!(shown(cx, feed).as_deref(), Some("new"));
        assert_eq!(*seen.borrow(), ["old", "new"]);
        assert_eq!(server.started(), [7, 7]);
    });
}

/// RFC 05: a superseded fetch is cancelled, and its answer never commits.
#[test]
fn rfc05_a_superseded_fetch_is_cancelled() {
    let server = Server::default();
    root(|cx| {
        let user = cx.input(1u32);
        let s = server.clone();
        let name = cx.resource(move |cx| cx[user], move |id| s.fetch(id));
        cx.flush();
        server.answer(cx, 1, "ada");
        cx.transaction(|cx| cx[user] = 2);
        cx.transaction(|cx| cx[user] = 3);
        assert_eq!(server.dropped.get(), 2, "1 finished, 2 cancelled");
        server.answer(cx, 2, "stale");
        assert_eq!(shown(cx, name).as_deref(), Some("ada"));
        server.answer(cx, 3, "linus");
        assert_eq!(shown(cx, name).as_deref(), Some("linus"));
        cx.transaction(|cx| cx[user] = 3);
        assert_eq!(server.started(), [1, 2, 3]);
    });
}

/// F-4, F-5, S-7: a loading boundary shows its fallback while its content
/// loads; a new question keeps the content (pending, at its committed
/// value) instead of bringing the fallback back.
#[test]
fn f5_a_loading_boundary_falls_back_once() {
    let server = Server::default();
    let seen = Rc::new(RefCell::new(Vec::new()));
    root(|cx| {
        let user = cx.input(1u32);
        let s = server.clone();
        let name = cx.resource(move |cx| cx[user], move |id| s.fetch(id));
        let view = cx.loading(move |cx| cx[name].clone(), |_| "spinner".into());
        let r = seen.clone();
        cx.effect(move |cx| cx[view].clone(), move |_, v| r.borrow_mut().push(v));
        cx.flush();
        assert_eq!(*seen.borrow(), ["spinner"]);
        server.answer(cx, 1, "ada");
        cx.transaction(|cx| cx[user] = 2);
        assert_eq!(cx[view], "ada");
        assert!(cx.is_pending(view), "an updating indicator, not a fallback");
        server.answer(cx, 2, "grace");
        assert_eq!(*seen.borrow(), ["spinner", "ada", "grace"]);
    });
}

/// D-41, F-12: an error is an answer: it waits in its hold like a value;
/// the error boundary shows it when the hold commits; its reset asks again,
/// quietly.
#[test]
fn d41_an_error_is_an_answer() {
    let server = Server::default();
    root(|cx| {
        let x = cx.input(1u32);
        let (s, t) = (server.clone(), server.clone());
        let data = cx.resource(move |cx| cx[x], move |v| s.fetch(v));
        let other = cx.resource(move |cx| cx[x], move |v| t.fetch(100 + v));
        let view = cx.catch(move |cx| match cx[data].as_str() {
            "error" => Err("failed"),
            d => Ok(format!("{d} {}", cx[other])),
        }, |_, e| format!("{e}, retry?"));
        cx.effect(move |cx| cx[view].clone(), |_, _| {});
        cx.flush();
        server.answer(cx, 1, "ok");
        server.answer(cx, 101, "ok");
        assert_eq!(cx[view], "ok ok");
        cx.transaction(|cx| cx[x] = 2);
        server.answer(cx, 2, "error");
        assert_eq!(cx[view], "ok ok", "the error waits for its hold");
        server.answer(cx, 102, "ok2");
        assert_eq!(cx[view], "failed, retry?");
        cx.reset(view);
        cx.flush();
        assert!(!cx.is_pending(view), "a reset asks again quietly");
        server.answer(cx, 2, "fine");
        assert_eq!(cx[view], "fine ok2");
    });
}

/// D-22: `latest` shows the newest answer: committed, or landed in an
/// open hold.
#[test]
fn d22_latest_shows_the_newest_answer() {
    let server = Server::default();
    root(|cx| {
        let x = cx.input(1u32);
        let (s, t) = (server.clone(), server.clone());
        let a = cx.resource(move |cx| cx[x], move |v| s.fetch(v));
        let b = cx.resource(move |cx| cx[x], move |v| t.fetch(100 + v));
        cx.effect(move |cx| (cx[a].clone(), cx[b].clone()), |_, _| {});
        cx.flush();
        assert_eq!(cx.latest(a.cell()), None);
        server.answer(cx, 1, "a1");
        assert_eq!((shown(cx, a).as_deref(), cx.latest(a.cell()).map(|s| s.as_str())), (None, Some("a1")), "landed, not committed");
        server.answer(cx, 101, "b1");
        assert_eq!((shown(cx, a).as_deref(), cx.latest(a.cell()).map(|s| s.as_str())), (Some("a1"), Some("a1")));
    });
}

/// D-23: read together outside rules, `is_pending` and the value never
/// pair "pending" with the fresh value.
#[test]
fn d23_pending_never_pairs_with_the_fresh_value() {
    let server = Server::default();
    root(|cx| {
        let x = cx.input(1u32);
        let s = server.clone();
        let a = cx.resource(move |cx| cx[x], move |v| s.fetch(v));
        let doubled = cx.derive(move |cx| cx[x] * 2);
        server.answer(cx, 1, "a1");
        assert_eq!(cx[doubled], 2);
        cx.transaction(|cx| cx[x] = 2);
        assert_eq!((cx.is_pending(doubled), cx[doubled]), (true, 2));
        assert_eq!((cx.is_pending(a), shown(cx, a).as_deref()), (true, Some("a1")));
        server.answer(cx, 2, "a2");
        assert_eq!((cx.is_pending(doubled), cx[doubled]), (false, 4));
    });
}

/// D-8: a write to a held input joins its hold: one reveal, with the last
/// question's answer.
#[test]
fn d8_a_write_to_a_held_input_joins_the_hold() {
    let server = Server::default();
    let seen = Rc::new(RefCell::new(Vec::new()));
    root(|cx| {
        let q = cx.input(1u32);
        let s = server.clone();
        let r = cx.resource(move |cx| cx[q], move |v| s.fetch(v));
        let sn = seen.clone();
        cx.effect(move |cx| (cx[q], cx[r].clone()), move |_, v| sn.borrow_mut().push(v));
        cx.flush();
        server.answer(cx, 1, "one");
        cx.transaction(|cx| cx[q] = 2);
        cx.transaction(|cx| cx[q] = 4);
        server.answer(cx, 4, "four");
        assert_eq!(*seen.borrow(), [(1, "one".to_string()), (4, "four".to_string())]);
    });
}

/// Collections downstream of a hold show their last contents outside
/// rules until it commits.
#[test]
fn collections_hold() {
    let server = Server::default();
    root(|cx| {
        let limit = cx.input(10u32);
        let s = server.clone();
        let rate = cx.resource(move |cx| cx[limit], move |l| s.fetch(l));
        let items = cx.keyed::<u32, u32>();
        for k in 0..4 { cx.insert(items, k, k); }
        let scaled = items.incremental_iter().filter_map(move |cx: &Cx, _, &v: &u32| {
            let r = cx[rate].len() as u32;
            (v * r < cx[limit]).then_some(v * r)
        }).collect(cx);
        let top = cx.project(move |cx: &Cx, out: &mut craft_planes::Draft<'_, u32, u32>| {
            let r = cx[rate].len() as u32;
            out.reconcile((0..4u32).filter(|k| k * r >= 2).map(|k| (k, k * r)));
        });
        cx.effect(move |cx| (cx.len(scaled), cx.len(top)), |_, _| {});
        cx.flush();
        server.answer(cx, 10, "x");
        macro_rules! snapshot { ($cx:expr) => { (
            $cx.iter(scaled).map(|(&k, &v)| (k, v)).collect::<Vec<_>>(),
            $cx.len(scaled),
            $cx.iter(top).map(|(&k, &v)| (k, v)).collect::<Vec<_>>(),
            $cx.get(top, &1).copied(),
        ) } }
        let before = snapshot!(cx);
        assert_eq!(before, (vec![(0, 0), (1, 1), (2, 2), (3, 3)], 4, vec![(2, 2), (3, 3)], None));
        cx.transaction(|cx| cx[limit] = 5);
        server.answer(cx, 5, "xx");
        assert_eq!(snapshot!(cx), (vec![(0, 0), (1, 2), (2, 4)], 3, vec![(2, 4), (3, 6), (1, 2)], Some(2)));
    });
}

/// A writable derive written during a hold shows the write: a direct write
/// is final.
#[test]
fn a_direct_write_during_a_hold_is_seen() {
    let server = Server::default();
    root(|cx| {
        let user = cx.input(1u32);
        let s = server.clone();
        let name = cx.resource(move |cx| cx[user], move |id| s.fetch(id));
        let field = cx.writable(move |cx| cx.latest(name.cell()).cloned().unwrap_or_default());
        cx.effect(move |cx| cx[field].clone(), |_, _| {});
        cx.flush();
        server.answer(cx, 1, "ada");
        assert_eq!(cx[field], "ada");
        cx.transaction(|cx| cx[user] = 2);
        assert_eq!(cx[field], "ada");
        cx[field] = "typed".into();
        assert_eq!(cx[field], "typed");
        server.answer(cx, 2, "grace");
        assert_eq!(cx[field], "grace");
    });
}

/// Pending flows through `filter_map` to its collection and folds.
#[test]
fn holds_flow_through_filter_map_and_folds() {
    let server = Server::default();
    root(|cx| {
        let q = cx.input(1u32);
        let s = server.clone();
        let rate = cx.resource(move |cx| cx[q], move |v| s.fetch(v));
        let items = cx.keyed::<u32, u32>();
        for k in 0..3 { cx.insert(items, k, k); }
        let scaled = items.incremental_iter().filter_map(move |cx: &Cx, _, &v: &u32| Some(v * cx[rate].len() as u32)).collect(cx);
        let total = scaled.incremental_iter().sum(cx);
        cx.flush();
        server.answer(cx, 1, "x");
        assert_eq!(cx[total], 3);
        cx.transaction(|cx| cx[q] = 2);
        assert!(cx.is_pending(total));
        assert_eq!(cx[total], 3, "held");
        server.answer(cx, 2, "xx");
        assert_eq!((cx.is_pending(total), cx[total]), (false, 6));
    });
}

/// By design, unlike Solid: an input read outside rules is always its
/// latest write, held or not (an event handler reads to write: a held
/// value would lose updates, two clicks in one hold counting once). The
/// held view is what derives from it.
#[test]
fn a_held_input_reads_as_written_so_no_update_is_lost() {
    let server = Server::default();
    root(|cx| {
        let user = cx.input(1u32);
        let s = server.clone();
        let _name = cx.resource(move |cx| cx[user], move |id| s.fetch(id));
        let copy = cx.derive(move |cx| cx[user]);
        server.answer(cx, 1, "ada");
        assert_eq!(cx[copy], 1);
        cx.transaction(|cx| cx[user] = 2);
        assert_eq!((cx[user], cx[copy]), (2, 1), "the input as written; what derives from it held");
        assert!(cx.is_pending(user));
        // Two handlers during the hold, each reading to write.
        cx.transaction(|cx| { let n = cx[user]; cx[user] = n + 1 });
        cx.transaction(|cx| { let n = cx[user]; cx[user] = n + 1 });
        assert_eq!(cx[user], 4, "both counted");
        assert_eq!(cx[copy], 1, "still held");
        server.answer(cx, 4, "grace");
        assert_eq!(cx[copy], 4);
    });
}

/// D-23, RFC 05: `is_pending` is a probe: an effect showing a spinner runs
/// again when the verdict changes and is not itself held. Probes rerun
/// on any change. A derive keeps only changes to the verdict.
#[test]
fn d23_is_pending_does_not_hold_its_reader() {
    let server = Server::default();
    let seen = Rc::new(RefCell::new(Vec::new()));
    root(|cx| {
        let q = cx.input(1u32);
        let s = server.clone();
        let r = cx.resource(move |cx| cx[q], move |v| s.fetch(v));
        let sn = seen.clone();
        let spinning = cx.derive(move |cx| cx.is_pending(r));
        cx.effect(move |cx| cx[spinning], move |_, p| sn.borrow_mut().push(p));
        cx.flush();
        server.answer(cx, 1, "one");
        cx.transaction(|cx| cx[q] = 2);
        server.answer(cx, 2, "two");
        assert_eq!(*seen.borrow(), [true, false, true, false]);
    });
}

/// Deviation from F-10. Writes are visible within
/// their own tick; holds start at its end, so a reader evaluated inside
/// the tick keeps what it computed there, one first read after it is held.
#[test]
fn deviation_writes_are_visible_within_their_tick() {
    let server = Server::default();
    root(|cx| {
        let user = cx.input(1u32);
        let s = server.clone();
        let _name = cx.resource(move |cx| cx[user], move |id| s.fetch(id));
        let label = cx.derive(move |cx| cx[user] * 10);
        let other = cx.derive(move |cx| cx[user] * 100);
        server.answer(cx, 1, "ada");
        let _ = (cx[label], cx[other]);
        let inside = cx.transaction(|cx| { cx[user] = 2; cx[label] });
        assert_eq!(inside, 20, "Solid: 10 until the flush");
        assert_eq!(cx[label], 20, "read in the tick");
        assert_eq!(cx[other], 100, "first read after the tick: held");
    });
}

/// As Solid's: a cell never evaluated before a hold has no last value of
/// its own: its first read during the hold shows the committed answers
/// (the same state as everything else held), then the new ones at commit.
/// (A first load of an async cell, no answer yet, is the boundary's
/// fallback: `loading`.)
#[test]
fn a_cell_first_read_during_a_hold_shows_the_committed_state() {
    let server = Server::default();
    root(|cx| {
        let x = cx.input(1u32);
        let (s, t) = (server.clone(), server.clone());
        let a = cx.resource(move |cx| cx[x], move |v| s.fetch(v));
        let b = cx.resource(move |cx| cx[x], move |v| t.fetch(100 + v));
        let both = cx.derive(move |cx| format!("{} {}", cx[a], cx[b]));
        let view = cx.loading(move |cx| cx[both].clone(), |_| "loading".into());
        // On screen together: their holds merge.
        cx.effect(move |cx| (cx[a].clone(), cx[b].clone()), |_, _| {});
        cx.flush();
        server.answer(cx, 1, "a1");
        server.answer(cx, 101, "b1");
        cx.transaction(|cx| cx[x] = 2);
        server.answer(cx, 2, "a2");
        assert_eq!(cx[view], "a1 b1", "committed, not (a2, b1)");
        assert_eq!((shown(cx, a).as_deref(), shown(cx, b).as_deref()), (Some("a1"), Some("b1")), "the async values themselves are held");
        server.answer(cx, 102, "b2");
        assert_eq!(cx[view], "a2 b2");
    });
}

/// D-22, F-6: a rule reading a held input through `unheld` renders ahead
/// (a selection highlight); plain readers of the same input hold with the
/// question it asked.
#[test]
fn d22_unheld_renders_ahead_of_the_hold() {
    let server = Server::default();
    let seen = Rc::new(RefCell::new(Vec::new()));
    root(|cx| {
        let selected = cx.input(1u32);
        let s = server.clone();
        let body = cx.resource(move |cx| cx[selected], move |v| s.fetch(v));
        let highlight = cx.derive(move |cx| cx.unheld(|cx| cx[selected]));
        let (s1, s2) = (seen.clone(), seen.clone());
        cx.effect(move |cx| cx[highlight], move |_, v| s1.borrow_mut().push(format!("highlight {v}")));
        cx.effect(move |cx| (cx[selected], cx[body].clone()), move |_, (v, b)| s2.borrow_mut().push(format!("detail {v} {b}")));
        cx.flush();
        server.answer(cx, 1, "one");
        cx.transaction(|cx| cx[selected] = 2);
        assert_eq!(seen.borrow().last().unwrap(), "highlight 2", "ahead of the body");
        server.answer(cx, 2, "two");
        assert_eq!(*seen.borrow(), ["highlight 1", "detail 1 one", "highlight 2", "detail 2 two"]);
    });
}

/// An async cell disposed while its answer is held (its hold waits on
/// another cell in flight): when the hold commits, the dead cell is left
/// alone, and a new cell in its slot starts with no value. (Found by the
/// Verus model of the present marks: the commit marked the dead slot
/// present with no answer, and a cell reusing it read uninitialized
/// memory.)
#[test]
fn a_cell_disposed_while_held_is_not_committed() {
    let server = Server::default();
    root(|cx| {
        let x = cx.input(1u32);
        let t = server.clone();
        let b = cx.derive(move |cx| { let v = cx[x]; let t = t.clone(); async move { t.fetch(100 + v).await } });
        let (scope, _) = cx.scope(|cx| {
            let s = server.clone();
            let a = cx.derive(move |cx| { let v = cx[x]; let s = s.clone(); async move { s.fetch(v).await } });
            // Read together: their holds merge.
            cx.effect(move |cx| (cx[a].clone(), cx[b].clone()), |_, _| {});
        });
        cx.flush();
        server.answer(cx, 1, "a1");
        server.answer(cx, 101, "b1");
        cx.transaction(|cx| cx[x] = 2);
        cx.flush();
        // `a`'s answer lands, held: `b` is in flight.
        server.answer(cx, 2, "a2");
        cx.dispose(scope);
        cx.flush();
        server.answer(cx, 102, "b2");
        // A new async cell of the same type, in the freed slot.
        let s = server.clone();
        let c = cx.derive(move |cx| { let v = cx[x]; let s = s.clone(); async move { s.fetch(200 + v).await } });
        assert_eq!(cx.latest(c), None, "no value yet");
        server.answer(cx, 202, "c2");
        assert_eq!(cx.latest(c).map(|s| s.as_str()), Some("c2"));
    });
}

/// Every labelled graph on four resources, every order of completion.
/// Construct edges as real shared readers. Traverse them independently
/// after each wake, checking both the visible and the held answers.
#[test]
fn holds_publish_exactly_the_finished_connected_components() {
    const EDGES: [(usize, usize); 6] = [(0, 1), (0, 2), (0, 3), (1, 2), (1, 3), (2, 3)];
    for mask in 0..64 {
        let mut adjacent = [0u8; 4];
        for (k, (a, b)) in EDGES.into_iter().enumerate() {
            if mask & (1 << k) != 0 {
                adjacent[a] |= 1 << b;
                adjacent[b] |= 1 << a;
            }
        }
        let mut component = [0u8; 4];
        for (i, visited) in component.iter_mut().enumerate() {
            let mut stack = vec![i];
            while let Some(j) = stack.pop() {
                if *visited & (1 << j) == 0 {
                    *visited |= 1 << j;
                    stack.extend((0..4).filter(|&k| adjacent[j] & (1 << k) != 0));
                }
            }
        }
        let server = Server::default();
        root(|cx| {
            let versions: [_; 4] = std::array::from_fn(|_| cx.input(0u32));
            let resources: [Resource<String>; 4] = std::array::from_fn(|i| {
                let s = server.clone();
                cx.resource(move |cx| 4 * cx[versions[i]] + i as u32, move |key| s.fetch(key))
            });
            cx.flush();
            for i in 0..4 { server.answer(cx, i, "0"); }
            let observations = Rc::new(RefCell::new(Vec::new()));
            for (k, (a, b)) in EDGES.into_iter().enumerate() {
                if mask & (1 << k) == 0 { continue; }
                let (left, right) = (resources[a], resources[b]);
                let seen = observations.clone();
                cx.effect(move |cx| (cx[left].clone(), cx[right].clone()), move |_, pair| {
                    assert_eq!(pair.0, pair.1, "torn edge {a}-{b} in {mask:06b}");
                    seen.borrow_mut().push((a, b, pair.0));
                });
            }
            cx.flush();
            for round in 1..=24u32 {
                observations.borrow_mut().clear();
                cx.transaction(|cx| { for version in versions { cx[version] = round; } });
                let mut remaining = vec![0, 1, 2, 3];
                let mut rank = (round - 1) as usize;
                let mut pending = 0b1111u8;
                let (old, new) = ((round - 1).to_string(), round.to_string());
                while !remaining.is_empty() {
                    let idx = rank % remaining.len();
                    rank /= remaining.len();
                    let next = remaining.remove(idx);
                    pending &= !(1 << next);
                    server.answer(cx, 4 * round + next as u32, &new);
                    for (i, resource) in resources.into_iter().enumerate() {
                        let ready = component[i] & pending == 0;
                        let expected = if ready { &new } else { &old };
                        assert_eq!(shown(cx, resource).as_ref(), Some(expected),
                            "edges {mask:06b}, order {round}, pending {pending:04b}, resource {i}");
                        if pending & (1 << i) == 0 {
                            assert_eq!(cx.latest(resource.cell()), Some(&new));
                        }
                    }
                    for (k, (a, b)) in EDGES.into_iter().enumerate() {
                        let expected = mask & (1 << k) != 0 && component[a] & pending == 0;
                        let deliveries = observations.borrow().iter()
                            .filter(|(i, j, v)| (*i, *j) == (a, b) && v == &new).count();
                        assert_eq!(deliveries, usize::from(expected), "delivery {a}-{b}, edges {mask:06b}, round {round}, pending {pending:04b}, seen {:?}", observations.borrow());
                    }
                }
            }
        });
    }
}
