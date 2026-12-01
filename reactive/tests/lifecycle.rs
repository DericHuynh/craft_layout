//! Disposing effects, collecting family members, apps that live across
//! events, and tasks, with streams and resources composed from them.

use craft_reactive::{root, App, Cx, Input, Task};
use std::cell::{Cell, RefCell};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

#[test]
fn a_disposed_effect_never_runs_again() {
    let runs = Cell::new(0);
    root(|cx| {
        let runs = &runs;
        let n = cx.input(0);
        let effect = cx.effect(|cx| cx[n], |_, _| runs.set(runs.get() + 1));
        cx.transaction(|cx| cx[n] += 1);
        cx.dispose(effect);
        cx.transaction(|cx| cx[n] += 1);
        cx.dispose(effect);
        // An effect that disposes itself on its second run.
        let me = Rc::new(Cell::new(None));
        let seen = me.clone();
        let once = cx.effect(|cx| cx[n], move |cx, _| {
            runs.set(runs.get() + 10);
            if let Some(me) = seen.get() { cx.dispose(me) }
        });
        me.set(Some(once));
        cx.transaction(|cx| cx[n] += 1);
        cx.transaction(|cx| cx[n] += 1);
    });
    assert_eq!(runs.get(), 2 + 20, "twice, then the self-disposing effect twice");
}

/// Counts drops, to see members freed.
#[derive(PartialEq)]
struct Tracked(u32, Rc<Cell<u32>>);
impl Drop for Tracked { fn drop(&mut self) { self.1.set(self.1.get() + 1) } }

#[test]
fn family_members_nobody_reads_are_collected() {
    let freed = Rc::new(Cell::new(0));
    let runs = Cell::new(0);
    root(|cx| {
        let selected = cx.input(1u32);
        let f = freed.clone();
        let runs = &runs;
        let rows = cx.family(move |_, k: &u32| { runs.set(runs.get() + 1); Tracked(*k * 10, f.clone()) });
        let shown = cx.derive(|cx| cx.at(rows, &cx[selected]).0);
        assert_eq!(cx[shown], 10);
        cx.transaction(|cx| cx[selected] = 2);
        assert_eq!(cx[shown], 20);
        cx.transaction(|_| {});
        assert_eq!(freed.get(), 1, "key 1 lost its reader and was collected");
        cx.transaction(|cx| cx[selected] = 1);
        assert_eq!(cx[shown], 10, "recreated on demand");
        cx.transaction(|_| {});
        assert_eq!(freed.get(), 2, "key 2 collected");
        assert_eq!(runs.get(), 3);
        // Read only from setup code: collected after the transaction.
        let _ = cx.at(rows, &7).0;
        cx.transaction(|_| {});
        assert_eq!(freed.get(), 3);
    });
    assert_eq!(freed.get(), 4, "the live member is freed with the root");
}

#[test]
fn collection_reuses_nodes_in_a_long_churn() {
    root(|cx| {
        let key = cx.input(0u32);
        let squares = cx.family(|_, k: &u32| (*k as u64) * (*k as u64));
        let shown = cx.derive(|cx| *cx.at(squares, &cx[key]));
        let before = cx.__node_count();
        for i in 0..if cfg!(miri) { 300 } else { 5000 } {
            cx.transaction(|cx| cx[key] = i);
            assert_eq!(cx[shown], (i as u64) * (i as u64));
        }
        assert!(cx.__node_count() <= before + 2, "freed ids are reused: {} nodes", cx.__node_count());
    });
}

#[test]
fn an_app_handles_events_across_transactions() {
    #[derive(Clone, Copy)]
    enum Event { Add(i32), Reset }
    let log = RefCell::new(Vec::new());
    let mut app = App::new(|cx| {
        let total = cx.input(0);
        let doubled = cx.derive(|cx| cx[total] * 2);
        cx.effect(|cx| cx[doubled], |_, v| log.borrow_mut().push(v));
        Box::new(|cx: &mut Cx<'_, '_>, event| match event {
            Event::Add(n) => cx[total] += n,
            Event::Reset => cx.set(total, 0),
        })
    });
    app.send(Event::Add(2));
    app.send(Event::Add(3));
    app.send(Event::Reset);
    app.send(Event::Reset);
    drop(app);
    assert_eq!(*log.borrow(), vec![0, 4, 10, 0]);
}

/// A one-shot channel: the test completes the future by hand.
struct Oneshot<T> { value: Rc<RefCell<Option<T>>>, dropped: Rc<Cell<u32>> }
impl<T> Future for Oneshot<T> {
    type Output = T;
    fn poll(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<T> {
        match self.value.borrow_mut().take() { Some(v) => Poll::Ready(v), None => Poll::Pending }
    }
}
impl<T> Drop for Oneshot<T> { fn drop(&mut self) { self.dropped.set(self.dropped.get() + 1) } }

fn waker() -> Context<'static> { Context::from_waker(Waker::noop()) }

#[test]
fn a_task_delivers_in_its_own_transaction_and_cancel_drops() {
    let slot = Rc::new(RefCell::new(None));
    let dropped = Rc::new(Cell::new(0));
    root(|cx| {
        let loaded = cx.input(Vec::<u32>::new());
        let task = cx.task(Oneshot { value: slot.clone(), dropped: dropped.clone() }, |cx, list| cx[loaded] = list);
        assert!(cx.poll(&mut waker()));
        assert!(cx[loaded].is_empty());
        *slot.borrow_mut() = Some(vec![1, 2]);
        assert!(!cx.poll(&mut waker()), "finished");
        assert_eq!(cx[loaded], vec![1, 2]);
        assert_eq!(dropped.get(), 1);
        cx.cancel(task);
        let pending = cx.task(Oneshot { value: Rc::new(RefCell::new(None)), dropped: dropped.clone() }, |_, ()| unreachable!());
        cx.cancel(pending);
        assert_eq!(dropped.get(), 2, "cancelling drops the future");
    });
}

/// A stream is a task whose `done` starts the next one.
fn pull<'s>(cx: &mut Cx<'s, '_>, queue: Rc<RefCell<Vec<i32>>>, sum: &'s Input<'s, i32>) {
    let next = queue.borrow_mut().pop();
    let dropped = Rc::new(Cell::new(0));
    cx.task(Oneshot { value: Rc::new(RefCell::new(next)), dropped }, move |cx, n| {
        cx[sum] += n;
        if !queue.borrow().is_empty() { pull(cx, queue, sum); }
    });
}

#[test]
fn a_stream_is_a_task_that_starts_the_next() {
    let queue = Rc::new(RefCell::new(vec![3, 2, 1]));
    root(|cx| {
        let sum = cx.input(0);
        pull(cx, queue.clone(), sum);
        for _ in 0..5 { cx.poll(&mut waker()); }
        assert_eq!(cx[sum], 6);
    });
}

/// A resource is an effect that restarts a task when what it read changes.
#[test]
fn a_resource_is_an_effect_that_restarts_a_task() {
    let slots: Rc<RefCell<Vec<Rc<RefCell<Option<String>>>>>> = Rc::new(RefCell::new(Vec::new()));
    let dropped = Rc::new(Cell::new(0));
    root(|cx| {
        let user = cx.input(1u32);
        let name = cx.input(None::<String>);
        let running: Rc<Cell<Option<Task>>> = Rc::new(Cell::new(None));
        let (s, d) = (slots.clone(), dropped.clone());
        cx.effect(|cx| cx[user], move |cx, _id| {
            if let Some(old) = running.take() { cx.cancel(old); }
            let slot = Rc::new(RefCell::new(None));
            s.borrow_mut().push(slot.clone());
            running.set(Some(cx.task(Oneshot { value: slot, dropped: d.clone() }, move |cx, n| cx[name] = Some(n))));
        });
        let greeting = cx.derive(|cx| cx[name].as_ref().map(|n| format!("Hi {n}")));
        assert_eq!(cx[greeting], None);
        cx.transaction(|cx| cx[user] = 2);
        assert_eq!(dropped.get(), 1, "the first fetch was cancelled");
        *slots.borrow()[1].borrow_mut() = Some("two".into());
        cx.poll(&mut waker());
        assert_eq!(cx[greeting].as_deref(), Some("Hi two"));
    });
}

/// Found by fuzzing: a family member whose creation panicked (a cycle
/// elsewhere) kept a "being created" placeholder, so every later read of
/// it reported a cycle, even after the cycle was gone.
#[test]
fn a_member_whose_creation_panicked_is_created_again() {
    root(|cx| {
        let links = cx.keyed::<u32, Option<u32>>();
        cx.insert(links, 0, Some(1));
        cx.insert(links, 1, Some(0));
        let depth = cx.recursive_family(move |cx, this, &k: &u32| match cx.get(links, &k).copied().flatten() {
            Some(j) => cx.at(this, &j) + 1,
            None => 0u32,
        });
        assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| *cx.at(depth, &0))).is_err(), "0 -> 1 -> 0 is a cycle");
        cx.insert(links, 1, None);
        assert_eq!(*cx.at(depth, &0), 1, "the cycle is gone");
        assert_eq!(*cx.at(depth, &1), 0);
    });
}

/// Found by fuzzing: disposed effects kept their nodes and compute until
/// the root ended. Slots are reused now, and a stale handle disposes
/// nothing.
#[test]
fn disposed_effects_are_freed_and_stale_handles_are_inert() {
    let hits = std::cell::Cell::new(0);
    root(|cx| {
        let n = cx.input(0);
        let first = cx.effect(|cx| cx[n], |_, _| {});
        let base = cx.__node_count();
        cx.dispose(first);
        let hits = &hits;
        let second = cx.effect(|cx| cx[n], move |_, _| hits.set(hits.get() + 1));
        assert_eq!(cx.__node_count(), base, "the freed nodes are reused");
        cx.dispose(first); // stale: must not stop `second`
        cx.transaction(|cx| cx[n] = 1);
        assert_eq!(hits.get(), 2, "`second` still runs");
        cx.dispose(second);
        cx.transaction(|cx| cx[n] = 2);
        assert_eq!(hits.get(), 2);
    });
}
