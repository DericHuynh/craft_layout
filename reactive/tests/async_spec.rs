//! Solid 2.0's async semantics, rule by rule.
//!
//! Rule ids are from Solid's `packages/signals/docs/RULES-FUNDAMENTALS.md`
//! (F-n), `RULES-DERIVED.md` (D-n), `SCENARIOS.md` (S-n) and the 2.0 RFCs
//! (`documentation/solid-2.0/05-async-data.md`, RFC 05). Each test states the
//! rule it checks. Two deliberate deviations are pinned at the end:
//! writes are visible within their own tick (no microtask batching, F-10),
//! and a plain read of a held input shows the written value (in-place
//! mutation leaves no old copy); everything derived from it is held.
//!
//! "Outside rules" means a read with `&mut Cx` or in `apply`, like Solid's
//! untracked reads in event handlers. A tick is a transaction.

use craft_reactive::Chain;
use craft_reactive::root;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

fn waker() -> Context<'static> { Context::from_waker(Waker::noop()) }

/// Requests answered by hand.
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
    fn started(&self) -> Vec<u32> { self.started.borrow().clone() }
    /// Answers a request and lets the context deliver it.
    fn answer(&self, cx: &mut craft_reactive::Cx<'_, '_>, request: u32, text: &str) {
        self.replies.borrow_mut().insert(request, text.into());
        cx.poll(&mut waker());
    }
}

/// F-9, D-23, D-6: before its first answer an async value is loading, not
/// pending. Reads outside rules see "not ready" (`None`), `is_pending` is
/// false (no verdict), and an effect that reads it is withheld until the
/// answer arrives.
#[test]
fn f9_a_first_load_is_loading_not_pending() {
    let server = Server::default();
    let runs = RefCell::new(Vec::new());
    root(|cx| {
        let s = server.clone();
        let name = cx.resource(|_| 1u32, move |id| s.fetch(id));
        let runs = &runs;
        cx.effect(|cx| cx[name].clone(), move |_, v| runs.borrow_mut().push(v));
        assert_eq!(cx[name], None);
        assert!(!cx.is_pending(name));
        assert!(runs.borrow().is_empty(), "withheld until ready");
        server.answer(cx, 1, "ada");
        assert_eq!(cx[name].as_deref(), Some("ada"));
        assert_eq!(*runs.borrow(), [Some("ada".to_string())], "runs once, with the answer");
    });
}

/// F-9, F-2, S-25: a new question makes the value pending; outside rules it
/// stays at the committed answer, and so does everything derived from the
/// write that asked, until the answer commits.
#[test]
fn f2_a_new_question_holds_its_change() {
    let server = Server::default();
    root(|cx| {
        let user = cx.input(1u32);
        let s = server.clone();
        let name = cx.resource(|cx| cx[user], move |id| s.fetch(id));
        let label = cx.derive(|cx| format!("user {}", cx[user]));
        server.answer(cx, 1, "ada");
        cx.transaction(|cx| cx[user] = 2);
        assert!(cx.is_pending(name));
        assert_eq!(cx[name].as_deref(), Some("ada"), "committed answer");
        // The label reads only the input, but the input's write is held.
        assert_eq!(cx[label], "user 1", "held with the write");
        assert!(cx.is_pending(label));
        assert_eq!(cx.latest(label), "user 2", "latest shows the in-flight value");
        server.answer(cx, 2, "grace");
        assert_eq!((cx[name].as_deref(), cx[label].as_str()), (Some("grace"), "user 2"));
        assert!(!cx.is_pending(name) && !cx.is_pending(label));
    });
}

/// S-4, S-3: a write that asks no new question shows at once, even in the
/// same tick as one that does, and its effects run immediately.
#[test]
fn s4_an_unrelated_write_shows_at_once() {
    let server = Server::default();
    let seen = RefCell::new(Vec::new());
    root(|cx| {
        let user = cx.input(1u32);
        let theme = cx.input("light");
        let s = server.clone();
        let name = cx.resource(|cx| cx[user], move |id| s.fetch(id));
        let seen = &seen;
        cx.effect(|cx| cx[theme], move |_, t| seen.borrow_mut().push(format!("theme {t}")));
        cx.effect(|cx| cx[name].clone(), move |_, n| seen.borrow_mut().push(format!("name {n:?}")));
        server.answer(cx, 1, "ada");
        cx.transaction(|cx| { cx[user] = 2; cx[theme] = "dark"; });
        assert_eq!(seen.borrow().last().unwrap(), "theme dark", "ran in the same tick");
        assert_eq!(cx[theme], "dark");
        server.answer(cx, 2, "grace");
        assert_eq!(*seen.borrow(), ["theme light", "name Some(\"ada\")", "theme dark", "name Some(\"grace\")"]);
    });
}

/// D-25, D-29: an effect that depends on held work is held: its callback
/// waits for the hold to end and runs once, with the committed answer. It
/// never sees a mix.
#[test]
fn d25_a_held_effect_runs_once_at_commit() {
    let server = Server::default();
    let seen = RefCell::new(Vec::new());
    root(|cx| {
        let user = cx.input(1u32);
        let s = server.clone();
        let name = cx.resource(|cx| cx[user], move |id| s.fetch(id));
        let seen = &seen;
        cx.effect(|cx| format!("{} {:?}", cx[user], cx[name]), move |_, v| seen.borrow_mut().push(v));
        server.answer(cx, 1, "ada");
        cx.transaction(|cx| cx[user] = 2);
        cx.transaction(|cx| cx[user] = 3); // a newer question in the same hold (D-8)
        assert_eq!(*seen.borrow(), ["1 Some(\"ada\")"]);
        server.answer(cx, 2, "stale");
        assert_eq!(seen.borrow().len(), 1, "a superseded answer reveals nothing");
        server.answer(cx, 3, "linus");
        assert_eq!(*seen.borrow(), ["1 Some(\"ada\")", "3 Some(\"linus\")"]);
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
            let a = cx.resource(|cx| cx[x], move |v| s.fetch(v));
            let b = cx.resource(|cx| cx[y], move |v| t.fetch(100 + v));
            if shared {
                cx.effect(|cx| (cx[a].clone(), cx[b].clone()), |_, _| {});
            } else {
                cx.effect(|cx| cx[a].clone(), |_, _| {});
                cx.effect(|cx| cx[b].clone(), |_, _| {});
            }
            server.answer(cx, 1, "a1");
            server.answer(cx, 101, "b1");
            cx.transaction(|cx| { cx[x] = 2; cx[y] = 2; });
            server.answer(cx, 2, "a2");
            if shared {
                assert_eq!(cx[a].as_deref(), Some("a1"), "waits for b");
                assert_eq!(cx.latest(a).as_deref(), Some("a2"));
                assert!(cx.is_pending(a));
            } else {
                assert_eq!(cx[a].as_deref(), Some("a2"), "independent");
                assert!(!cx.is_pending(a));
            }
            server.answer(cx, 102, "b2");
            assert_eq!((cx[a].as_deref(), cx[b].as_deref()), (Some("a2"), Some("b2")));
        });
    }
}

/// D-9, RFC 05: a question that depends on another in flight waits for it,
/// never asking with a stale key, then joins its hold: both reveal together,
/// on the first load and on later changes.
#[test]
fn d9_a_dependent_question_waits_and_joins() {
    let server = Server::default();
    root(|cx| {
        let user = cx.input(1u32);
        let (s, t) = (server.clone(), server.clone());
        let name = cx.resource(|cx| cx[user], move |id| s.fetch(id));
        let posts = cx.resource(move |cx| cx[name].as_ref().map(|n| n.len() as u32), move |len| t.fetch(1000 + len.unwrap_or(0)));
        assert_eq!(server.started(), [1], "posts waits for name");
        server.answer(cx, 1, "ada");
        assert_eq!(server.started(), [1, 1003]);
        assert_eq!(cx[name], None, "the first load reveals with posts");
        server.answer(cx, 1003, "ada's posts");
        assert_eq!((cx[name].as_deref(), cx[posts].as_deref()), (Some("ada"), Some("ada's posts")));
        cx.transaction(|cx| cx[user] = 2);
        assert_eq!(server.started(), [1, 1003, 2]);
        server.answer(cx, 2, "grace");
        assert_eq!(server.started(), [1, 1003, 2, 1005]);
        assert_eq!(cx[name].as_deref(), Some("ada"), "held with posts");
        server.answer(cx, 1005, "grace's posts");
        assert_eq!((cx[name].as_deref(), cx[posts].as_deref()), (Some("grace"), Some("grace's posts")));
    });
}

/// F-9, RFC 05 `refresh`: asking the same question again is quiet: nothing
/// is pending or held, effects keep running, and the fresh answer reveals
/// when it lands.
#[test]
fn f9_a_reload_is_quiet() {
    let server = Server::default();
    let seen = RefCell::new(Vec::new());
    root(|cx| {
        let s = server.clone();
        let feed = cx.resource(|_| 7u32, move |id| s.fetch(id));
        let seen = &seen;
        cx.effect(|cx| cx[feed].clone(), move |_, v| seen.borrow_mut().push(v));
        server.answer(cx, 7, "old");
        cx.reload(feed);
        cx.transaction(|_| {});
        assert!(!cx.is_pending(feed));
        assert_eq!(cx[feed].as_deref(), Some("old"));
        server.answer(cx, 7, "new");
        assert_eq!(cx[feed].as_deref(), Some("new"));
        assert_eq!(*seen.borrow(), [Some("old".to_string()), Some("new".to_string())]);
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
        let name = cx.resource(|cx| cx[user], move |id| s.fetch(id));
        server.answer(cx, 1, "ada");
        cx.transaction(|cx| cx[user] = 2);
        cx.transaction(|cx| cx[user] = 3);
        assert_eq!(server.dropped.get(), 2, "1 finished, 2 cancelled");
        server.answer(cx, 2, "stale");
        assert_eq!(cx[name].as_deref(), Some("ada"));
        server.answer(cx, 3, "linus");
        assert_eq!(cx[name].as_deref(), Some("linus"));
        // The same question again after a change back: a new fetch.
        cx.transaction(|cx| cx[user] = 3);
        assert_eq!(server.started(), [1, 2, 3]);
    });
}

/// F-4, F-5, S-7: a loading boundary shows its fallback while its content is
/// loading, and is not loading itself, so effects below it run. Once it has
/// shown content it is disarmed: a new question keeps the content (pending,
/// at its committed value) instead of bringing the fallback back.
#[test]
fn f5_a_loading_boundary_falls_back_once() {
    let server = Server::default();
    let shown = RefCell::new(Vec::new());
    root(|cx| {
        let user = cx.input(1u32);
        let s = server.clone();
        let name = cx.resource(|cx| cx[user], move |id| s.fetch(id));
        let view = cx.loading(|cx| cx[name].clone().unwrap_or_default(), |_| "spinner".into());
        let shown = &shown;
        cx.effect(|cx| cx[view].clone(), move |_, v| shown.borrow_mut().push(v));
        assert_eq!(*shown.borrow(), ["spinner"]);
        server.answer(cx, 1, "ada");
        cx.transaction(|cx| cx[user] = 2);
        assert_eq!(cx[view], "ada");
        assert!(cx.is_pending(view), "an updating indicator, not a fallback");
        server.answer(cx, 2, "grace");
        assert_eq!(*shown.borrow(), ["spinner", "ada", "grace"]);
    });
}

/// D-41, F-12: an error is an answer: it waits in its hold like a value,
/// and an error boundary shows it only when the hold commits. Its reset asks
/// again, quietly.
#[test]
fn d41_an_error_is_an_answer() {
    let server = Server::default();
    root(|cx| {
        let x = cx.input(1u32);
        let (s, t) = (server.clone(), server.clone());
        let data = cx.resource(|cx| cx[x], move |v| s.fetch(v));
        let other = cx.resource(|cx| cx[x], move |v| t.fetch(100 + v));
        let view = cx.catch(|cx| match cx[data].as_deref() {
            Some("error") => Err("failed"),
            d => Ok(format!("{d:?} {:?}", cx[other])),
        }, |_, e| format!("{e}, retry?"));
        cx.effect(|cx| cx[view].clone(), |_, _| {}); // on screen
        server.answer(cx, 1, "ok");
        server.answer(cx, 101, "ok");
        cx.transaction(|cx| cx[x] = 2);
        server.answer(cx, 2, "error");
        assert_eq!(cx[view], "Some(\"ok\") Some(\"ok\")", "the error waits for its hold");
        server.answer(cx, 102, "ok2");
        assert_eq!(cx[view], "failed, retry?");
        cx.reset(view);
        cx.transaction(|_| {});
        assert!(!cx.is_pending(view), "a reset asks again quietly");
        server.answer(cx, 2, "fine");
        assert_eq!(cx[view], "Some(\"fine\") Some(\"ok2\")");
    });
}

/// D-22: `latest` shows the newest answer: the committed one, or one landed
/// in an open hold; "not ready" (`None`) before any.
#[test]
fn d22_latest_shows_the_newest_answer() {
    let server = Server::default();
    root(|cx| {
        let x = cx.input(1u32);
        let (s, t) = (server.clone(), server.clone());
        let a = cx.resource(|cx| cx[x], move |v| s.fetch(v));
        let b = cx.resource(|cx| cx[x], move |v| t.fetch(100 + v));
        cx.effect(|cx| (cx[a].clone(), cx[b].clone()), |_, _| {});
        assert_eq!(*cx.latest(a), None);
        server.answer(cx, 1, "a1");
        assert_eq!((cx[a].as_deref(), cx.latest(a).as_deref()), (None, Some("a1")), "landed, not committed");
        server.answer(cx, 101, "b1");
        assert_eq!((cx[a].as_deref(), cx.latest(a).as_deref()), (Some("a1"), Some("a1")));
    });
}

/// D-23: read together outside rules, `is_pending` and the value never pair
/// "pending" with the fresh value.
#[test]
fn d23_pending_never_pairs_with_the_fresh_value() {
    let server = Server::default();
    root(|cx| {
        let x = cx.input(1u32);
        let s = server.clone();
        let a = cx.resource(|cx| cx[x], move |v| s.fetch(v));
        let doubled = cx.derive(|cx| cx[x] * 2);
        server.answer(cx, 1, "a1");
        cx.transaction(|cx| cx[x] = 2);
        assert_eq!((cx.is_pending(doubled), cx[doubled]), (true, 2));
        assert_eq!((cx.is_pending(a), cx[a].as_deref()), (true, Some("a1")));
        server.answer(cx, 2, "a2");
        assert_eq!((cx.is_pending(doubled), cx[doubled]), (false, 4));
    });
}

/// D-8: a write to a held input joins its hold: one reveal, with the last
/// question's answer.
#[test]
fn d8_a_write_to_a_held_input_joins_the_hold() {
    let server = Server::default();
    let seen = RefCell::new(Vec::new());
    root(|cx| {
        let q = cx.input(1u32);
        let s = server.clone();
        let r = cx.resource(|cx| cx[q], move |v| s.fetch(v));
        let seen = &seen;
        cx.effect(|cx| (cx[q], cx[r].clone()), move |_, v| seen.borrow_mut().push(v));
        server.answer(cx, 1, "one");
        cx.transaction(|cx| cx[q] = 2);
        cx.transaction(|cx| cx[q] = 4);
        server.answer(cx, 4, "four");
        assert_eq!(*seen.borrow(), [(1, Some("one".to_string())), (4, Some("four".to_string()))]);
    });
}

/// Collections hold per key, like cells: a held change shows neither new
/// values, nor removals, nor new keys outside rules.
#[test]
fn collections_hold_per_key() {
    let server = Server::default();
    root(|cx| {
        let limit = cx.input(10u32);
        let s = server.clone();
        let rate = cx.resource(|cx| cx[limit], move |l| s.fetch(l));
        let items = cx.keyed::<u32, u32>();
        for k in 0..4 { cx.insert(items, k, k); }
        let scaled = items.iter().filter_map(|cx, _, &v| {
            let r = cx[rate].as_deref().map_or(1, |r| r.len() as u32);
            (v * r < cx[limit]).then_some(v * r)
        }).collect(cx);
        let top = cx.project(|cx, out| {
            let r = cx[rate].as_deref().map_or(1, |r| r.len() as u32);
            out.reconcile((0..4u32).filter(|k| k * r >= 2).map(|k| (k, k * r)));
        });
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
        assert_eq!(snapshot!(cx), before);
        server.answer(cx, 5, "xx");
        assert_eq!(snapshot!(cx), (vec![(0, 0), (1, 2), (2, 4)], 3, vec![(1, 2), (2, 4), (3, 6)], Some(2)));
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
        let name = cx.resource(|cx| cx[user], move |id| s.fetch(id));
        let field = cx.writable(|cx| cx[name].clone().unwrap_or_default());
        server.answer(cx, 1, "ada");
        cx.transaction(|cx| cx[user] = 2);
        assert_eq!(cx[field], "ada");
        cx[field] = "typed".into();
        assert_eq!(cx[field], "typed");
        server.answer(cx, 2, "grace");
        assert_eq!(cx[field], "grace");
    });
}

/// Pending flows through `filter_map` to its iteration and folds.
#[test]
fn holds_flow_through_filter_map_and_folds() {
    let server = Server::default();
    root(|cx| {
        let q = cx.input(1u32);
        let s = server.clone();
        let rate = cx.resource(|cx| cx[q], move |v| s.fetch(v));
        let items = cx.keyed::<u32, u32>();
        for k in 0..3 { cx.insert(items, k, k); }
        let scaled = items.iter().filter_map(move |cx, _, &v| Some(v * cx[rate].as_deref().map_or(1, |r| r.len() as u32))).collect(cx);
        let total = scaled.iter().sum(cx);
        server.answer(cx, 1, "x");
        assert_eq!(cx[total], 3);
        cx.transaction(|cx| cx[q] = 2);
        assert!(cx.is_pending(total));
        assert_eq!(cx[total], 3, "held");
        server.answer(cx, 2, "xx");
        assert_eq!((cx.is_pending(total), cx[total]), (false, 6));
    });
}

/// Deviation from F-10: writes are visible within their own tick; Solid
/// shows them only after the flush. Holds start at the end of the tick, so
/// a reader evaluated inside the tick keeps what it computed there (Solid:
/// 10 throughout), while one first read after the tick is held.
#[test]
fn deviation_writes_are_visible_within_their_tick() {
    let server = Server::default();
    root(|cx| {
        let user = cx.input(1u32);
        let s = server.clone();
        let _name = cx.resource(|cx| cx[user], move |id| s.fetch(id));
        let label = cx.derive(|cx| cx[user] * 10);
        let other = cx.derive(|cx| cx[user] * 100);
        server.answer(cx, 1, "ada");
        let inside = cx.transaction(|cx| { cx[user] = 2; cx[label] });
        assert_eq!(inside, 20, "Solid: 10 until the flush");
        assert_eq!(cx[label], 20, "read in the tick: Solid holds 10");
        assert_eq!(cx[other], 100, "first read after the tick: held");
    });
}

/// Deviation from S-25: a plain read of the held input itself shows the
/// written value (Solid: the committed one). `cx[h].push(x)` mutates in
/// place, so no old copy exists. What derives from it is held.
#[test]
fn deviation_a_held_input_reads_as_written() {
    let server = Server::default();
    root(|cx| {
        let user = cx.input(1u32);
        let s = server.clone();
        let _name = cx.resource(|cx| cx[user], move |id| s.fetch(id));
        let copy = cx.derive(|cx| cx[user]);
        server.answer(cx, 1, "ada");
        cx.transaction(|cx| cx[user] = 2);
        assert_eq!((cx[user], cx[copy]), (2, 1));
        assert!(cx.is_pending(user));
    });
}

/// Deviation: a derived value never evaluated before a hold starts has no
/// committed value to show, so a first read during the hold shows the
/// transition's value (Solid evaluates it against the committed state).
/// Anything on screen is evaluated by its effect every tick, so this
/// affects only cells read for the first time mid-hold.
#[test]
fn deviation_a_cell_first_read_during_a_hold_shows_the_transition() {
    let server = Server::default();
    root(|cx| {
        let x = cx.input(1u32);
        let (s, t) = (server.clone(), server.clone());
        let a = cx.resource(|cx| cx[x], move |v| s.fetch(v));
        let b = cx.resource(|cx| cx[x], move |v| t.fetch(100 + v));
        let both = cx.derive(|cx| (cx[a].clone(), cx[b].clone()));
        server.answer(cx, 1, "a1");
        server.answer(cx, 101, "b1");
        cx.transaction(|cx| cx[x] = 2);
        server.answer(cx, 2, "a2");
        assert_eq!(cx[both], (Some("a2".into()), Some("b1".into())), "Solid: (a1, b1)");
        assert_eq!((cx[a].as_deref(), cx[b].as_deref()), (Some("a1"), Some("b1")), "the async values themselves are held");
    });
}

/// D-23, RFC 05: `is_pending` is a probe: an effect showing a spinner
/// re-runs when the verdict changes and is not itself held.
#[test]
fn d23_is_pending_does_not_hold_its_reader() {
    let server = Server::default();
    let shown = RefCell::new(Vec::new());
    root(|cx| {
        let q = cx.input(1u32);
        let s = server.clone();
        let r = cx.resource(|cx| cx[q], move |v| s.fetch(v));
        let shown = &shown;
        // Deviation: a probe re-runs on any change of the probed cell, not
        // only of its verdict; a derive in front keeps the verdict changes.
        let spinning = cx.derive(|cx| cx.is_pending(r));
        cx.effect(|cx| cx[spinning], move |_, p| shown.borrow_mut().push(p));
        server.answer(cx, 1, "one");
        cx.transaction(|cx| cx[q] = 2);
        server.answer(cx, 2, "two");
        assert_eq!(*shown.borrow(), [false, true, false]);
    });
}

/// D-22, F-6: `latest` escapes the hold: a rule reading through it renders
/// ahead (a selection highlight), while plain readers of the same input
/// hold with the question it asked.
#[test]
fn d22_latest_renders_ahead_of_the_hold() {
    let server = Server::default();
    let shown = RefCell::new(Vec::new());
    root(|cx| {
        let selected = cx.input(1u32);
        let s = server.clone();
        let body = cx.resource(|cx| cx[selected], move |v| s.fetch(v));
        let shown = &shown;
        let highlight = cx.derive(|cx| *cx.latest(selected));
        cx.effect(|cx| cx[highlight], move |_, v| shown.borrow_mut().push(format!("highlight {v}")));
        cx.effect(|cx| (cx[selected], cx[body].clone()), move |_, (v, b)| shown.borrow_mut().push(format!("detail {v} {b:?}")));
        server.answer(cx, 1, "one");
        cx.transaction(|cx| cx[selected] = 2);
        assert_eq!(shown.borrow().last().unwrap(), "highlight 2", "ahead of the body");
        server.answer(cx, 2, "two");
        assert_eq!(*shown.borrow(), ["highlight 1", "detail 1 Some(\"one\")", "highlight 2", "detail 2 Some(\"two\")"]);
    });
}
