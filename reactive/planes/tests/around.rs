//! What a host puts around its contexts' closures (`Around`): each kept
//! closure runs within what was there where it was made.
use craft_planes::{__fresh_root, Around, Cx, Fresh, Mode, Stream};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeSet,
    future::Future,
    panic::{AssertUnwindSafe, catch_unwind},
    pin::Pin,
    task::{Context, Poll},
};

thread_local! {
    static NOW: Cell<u32> = const { Cell::new(0) };
    static SEEN: RefCell<Vec<(&'static str, u32)>> = const { RefCell::new(Vec::new()) };
}

/// The number where it was made.
struct At(u32);

impl Around for At {
    fn here() -> At { At(NOW.get()) }
    fn run<R>(&self, f: impl FnOnce() -> R) -> R {
        struct Back(u32);
        impl Drop for Back { fn drop(&mut self) { NOW.set(self.0) } }
        let _back = Back(NOW.replace(self.0));
        f()
    }
    fn rule<'r, 's, 'p, M: Mode, R>(&self, _: &Cx<M, Fresh<'r, 's, 'p, At>>, f: impl FnOnce() -> R) -> R { self.run(f) }
    fn outside<R>(f: impl FnOnce() -> R) -> R { At(0).run(f) }
}

/// `what` ran, and where.
fn ran(what: &'static str) { SEEN.with(|s| s.borrow_mut().push((what, NOW.get()))) }

/// Ready the second time it is asked.
struct Twice(bool);
impl Future for Twice {
    type Output = ();
    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        if std::mem::replace(&mut self.0, true) { return Poll::Ready(()); }
        cx.waker().wake_by_ref();
        Poll::Pending
    }
}
async fn waits(what: &'static str) { ran(what); Twice(false).await; ran(what); }

struct Three(u32);
impl Stream for Three {
    type Item = u32;
    fn poll_next(mut self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Option<u32>> {
        ran("a stream");
        self.0 += 1;
        Poll::Ready((self.0 < 3).then_some(self.0))
    }
}

#[test]
fn every_kept_closure_runs_within_where_it_was_made() {
    // SAFETY: no handle leaves it.
    let mut root = unsafe { __fresh_root::<At>() };
    let cx = &mut root;
    let n = cx.input(1u32);
    let list = cx.keyed::<u32, u32>();
    for i in 0..4 { cx.insert(list, i, i); }

    NOW.set(3);
    let in_place = cx.derive_in_place(0, move |cx, out| { ran("derive_in_place"); *out = cx[n]; true });
    let writable = cx.writable(move |cx| { ran("writable"); cx[n] });
    let family = cx.family(move |cx, _: &u32| { ran("family"); cx[n] });
    let recursive = cx.recursive_family(move |cx, _, _: &u32| { ran("recursive_family"); cx[n] });
    let optimistic = cx.optimistic(move |cx| { ran("optimistic"); cx[n] });
    let later = cx.derive(move |cx| { let v = cx[n]; async move { waits("an async cell").await; v } });
    let resource = cx.resource(move |cx| { ran("a resource's key"); cx[n] }, |_| { ran("a resource's fetch"); waits("a resource's future") });
    let which = cx.which(move |cx| { ran("which"); cx[n] });
    let project = cx.project(move |cx, out| { ran("project"); out.insert(0u32, cx[n]); });
    let map = list.incremental_iter().filter_map(|_, _, v| { ran("collect"); Some(*v) }).collect(cx);
    let cells = [
        cx.derive(move |cx| { ran("derive"); cx[n] }),
        cx.loading(move |cx| { ran("loading"); cx[later] }, |_| { ran("loading's fallback"); 0 }),
        cx.when_ready(move |cx| { ran("when_ready"); let _ = cx[n]; None }, |_| { ran("when_ready's fallback"); 0 }),
        cx.catch(move |cx| { ran("catch"); Err::<u32, u32>(cx[n]) }, |_, _| { ran("catch's fallback"); 0 }),
        list.incremental_iter().filter(|_, _, _| { ran("filter"); true }).map(|_, _, v| { ran("map"); *v }).sum(cx),
        list.incremental_iter().map(|_, _, v| *v).fold(cx, 0, |a, b| { ran("fold"); a + b }),
    ];
    let answer = cx.loading(move |cx| cx[resource], |_| ());
    cx.effect(move |cx| { ran("an effect's compute"); cx[n] }, |_, _| ran("an effect's apply"));
    cx.on_change(n, |_| ran("on_change"));
    cx.on_cleanup(|_| ran("on_cleanup"));
    cx.task(waits("a task's future"), |_, ()| ran("a task's end"));
    cx.action(|_| waits("an action's future"), |_, ()| ran("an action's end"));
    cx.subscribe(Three(0), |_, _| ran("a stream's item"), |_| ran("a stream's end"));
    cx.atomic(|mut tx| async move { waits("a mutation's future").await; tx.write(|_: &mut Cx<_, _>| ran("a staged write")); Ok::<(), ()>(()) }, |_, _| ran("a mutation's end"));
    let handler = cx.handler(|_, ()| ran("a handler"));
    let bound = cx.bindings(|_, _: &mut u32, _: &u32| ());
    cx.bind(bound, 0, move |cx| { ran("bind"); cx[n] });
    let shared = cx.share(bound, move |cx, _| { ran("share"); cx[n] });
    cx.bind_shared(shared, 0);
    let rows = cx.row_table();
    let site = cx.site(rows, true, move |cx, _, _: &u32| { ran("site"); cx[n] }, |_, _, _| ());
    let row = cx.add_row(rows, |_| ());
    cx.put_member(site, row, 0);

    // Read, run and changed from elsewhere.
    NOW.set(1);
    for round in 0..2 {
        cx[n] = round + 2;
        cx.insert(list, 9 + round, 9);
        for _ in 0..4 {
            cx.flush();
            cx.poll_ready();
            let () = cx[answer];
            for cell in cells { let _ = cx[cell]; }
            let _ = (cx[in_place], cx[writable], cx[optimistic], *cx.at(family, &0), *cx.at(recursive, &0));
            let _ = (which.is(cx, &1), cx.get(project, &0), cx.get(map, &0));
        }
        cx.call(handler, &());
    }
    drop(root);
    assert_eq!(NOW.get(), 1);
    let seen = SEEN.take();
    let elsewhere: BTreeSet<_> = seen.iter().filter(|s| s.1 != 3).collect();
    assert!(elsewhere.is_empty(), "{elsewhere:?}");
    let ran: BTreeSet<_> = seen.iter().map(|s| s.0).collect();
    assert_eq!(ran.len(), 40, "{ran:?}");
}

/// What a scope inside another makes there is within nothing of its own.
#[test]
fn an_outer_scope_is_entered_within_nothing() {
    // SAFETY: no handle leaves it.
    let mut root = unsafe { __fresh_root::<At>() };
    root.scope(|cx| {
        let outer = cx.this().unwrap();
        cx.scope(|cx| {
            NOW.set(3);
            let made = cx.enter_outer(outer, |cx| cx.derive(|_| NOW.get())).unwrap();
            assert_eq!((cx[made], NOW.get()), (0, 3));
        });
    });
}

/// A rule that unwinds leaves what is around it as it was.
#[test]
fn a_panic_puts_back_what_was_around() {
    // SAFETY: no handle leaves it.
    let mut root = unsafe { __fresh_root::<At>() };
    NOW.set(3);
    let stops = root.derive(|_| -> u32 { panic!("a rule's") });
    NOW.set(1);
    assert!(catch_unwind(AssertUnwindSafe(|| root[stops])).is_err());
    assert_eq!(NOW.get(), 1);
}
