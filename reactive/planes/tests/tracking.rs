//! `untrack` and `track`: blocks of reads, symmetric. A rule's body is a
//! track block; an untrack block's reads are no dependencies; a track block
//! inside it makes them dependencies again, at any depth.

use std::cell::Cell;
use std::rc::Rc;

/// Counts a rule's runs.
fn counter() -> (Rc<Cell<u32>>, Rc<Cell<u32>>) { let c = Rc::new(Cell::new(0)); (c.clone(), c) }

#[test]
fn an_untracked_read_is_no_dependency_and_fresh() {
    let (runs, r) = counter();
    craft_planes::root(|cx| {
        let (a, b) = (cx.input(1u64), cx.input(10u64));
        let b2 = cx.derive(move |cx| cx[b] * 2);
        let d = cx.derive(move |cx| { r.set(r.get() + 1); cx[a] + cx.untrack(|cx| cx[b2]) });
        assert_eq!(cx[d], 21);
        cx[b] = 20;
        assert_eq!((cx[d], runs.get()), (21, 1), "b is no dependency");
        cx[a] = 2;
        assert_eq!((cx[d], runs.get()), (42, 2), "a is, and b2 was read fresh");
    });
}

#[test]
fn an_untrack_block_may_return_a_reference() {
    craft_planes::root(|cx| {
        let words = cx.input(vec!["a".to_string(), "bb".to_string()]);
        let i = cx.input(1usize);
        let d = cx.derive(move |cx| { let w: &Vec<String> = cx.untrack(|cx| &cx[words]); w[cx[i]].len() });
        assert_eq!(cx[d], 2);
        cx[words].push("ccc".into());
        cx[i] = 2;
        assert_eq!(cx[d], 3);
    });
}

/// Track inside untrack tracks again; untrack inside that does not; and so
/// on, at any depth.
#[test]
fn blocks_nest_both_ways() {
    let (runs, r) = counter();
    craft_planes::root(|cx| {
        let (a, b, c, d) = (cx.input(1u64), cx.input(2u64), cx.input(3u64), cx.input(4u64));
        let x = cx.derive(move |cx| {
            r.set(r.get() + 1);
            cx.untrack(|cx| {
                let u = cx[a];                                        // untracked
                let t = cx.track(|cx| cx[b] + cx.untrack(|cx| cx[c]) + cx.track(|cx| cx.untrack(|cx| cx.track(|cx| cx[d]))));
                u + t
            })
        });
        assert_eq!(cx[x], 10);
        cx[a] = 100;
        cx[c] = 300;
        assert_eq!((cx[x], runs.get()), (10, 1), "a and c are no dependencies");
        cx[b] = 20;
        assert_eq!((cx[x], runs.get()), (424, 2), "b is");
        cx[d] = 40;
        assert_eq!((cx[x], runs.get()), (460, 3), "d is, four blocks deep");
    });
}

/// A cell read tracked before a block, or after it, stays a dependency even
/// if the block reads it too.
#[test]
fn a_cell_read_both_ways_is_a_dependency() {
    let (runs, r) = counter();
    craft_planes::root(|cx| {
        let a = cx.input(1u64);
        let before = cx.derive({ let r = r.clone(); move |cx| { r.set(r.get() + 1); let t = cx[a]; t + cx.untrack(|cx| cx[a]) } });
        let after = cx.derive(move |cx| { r.set(r.get() + 1); let u = cx.untrack(|cx| cx[a]); u + cx[a] });
        assert_eq!((cx[before], cx[after]), (2, 2));
        cx[a] = 5;
        assert_eq!((cx[before], cx[after], runs.get()), (10, 10, 4));
    });
}

/// An untrack block's first read refreshes a dirty cell: that cell's run is
/// its own frame, tracking its own reads, a missing key's whole-collection
/// read included (a frame told by where its reads start would share the
/// block's, the block's rule having read nothing before it).
#[test]
fn a_cell_refreshed_in_an_untrack_block_tracks_its_own_reads() {
    craft_planes::root(|cx| {
        let c = cx.keyed::<u32, u64>();
        let a = cx.input(1u64);
        let inner = cx.derive(move |cx| (cx[a], cx.get(c, &7).copied()));
        let outer = cx.derive(move |cx| cx.untrack(|cx| cx[inner].0) + 1);
        assert_eq!(cx[outer], 2);
        // Only the whole-collection read can make inner run again here.
        cx.insert(c, 7, 70);
        assert_eq!(cx[inner], (1, Some(70)), "inner depends on the key's arrival");
        assert_eq!(cx[outer], 2, "outer does not depend on inner");
    });
}

/// A missing key read untracked does not make the rule a reader of the
/// whole collection; read in a track block inside, it does.
#[test]
fn whole_collection_reads_follow_the_blocks() {
    let (untracked_runs, r1) = counter();
    let (tracked_runs, r2) = counter();
    craft_planes::root(|cx| {
        let c = cx.keyed::<u32, u64>();
        let u = cx.derive(move |cx| { r1.set(r1.get() + 1); cx.untrack(|cx| cx.get(c, &7).copied()) });
        let t = cx.derive(move |cx| { r2.set(r2.get() + 1); cx.untrack(|cx| cx.track(|cx| cx.get(c, &7).copied())) });
        assert_eq!((cx[u], cx[t]), (None, None));
        cx.insert(c, 7, 70);
        assert_eq!(cx[t], Some(70));
        assert_eq!(cx[u], None, "untracked: not run again");
        assert_eq!((untracked_runs.get(), tracked_runs.get()), (1, 2));
    });
}

/// A panic inside an untrack block leaves the graph sound: the next runs
/// track as they should.
#[test]
fn a_panic_inside_a_block_leaves_the_graph_sound() {
    craft_planes::root(|cx| {
        let (a, boom) = (cx.input(1u64), cx.input(true));
        let bad = cx.derive(move |cx| cx.untrack(|cx| { assert!(!cx[boom], "boom"); cx[a] }));
        let good = cx.derive(move |cx| cx[a] + 1);
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| cx[bad]));
        assert!(r.is_err());
        assert_eq!(cx[good], 2);
        cx[a] = 5;
        assert_eq!(cx[good], 6, "tracking works after the panic");
        cx[boom] = false;
        assert_eq!(cx.untrack(|cx| cx[a]), 5, "untrack at the top level runs the block");
        assert_eq!(cx.track(|cx| cx[a]), 5, "so does track");
    });
}

/// Rules with untrack blocks run on `settle`'s threads: the same
/// dependencies.
#[test]
fn blocks_on_settles_threads() {
    craft_planes::root_shared(|cx| {
        let (a, b) = (cx.input(1u64), cx.input(100u64));
        let cells: Vec<_> = (0..2000u64).map(|i| cx.derive(move |cx| cx[a] * i + cx.untrack(|cx| cx[b] + cx.track(|cx| cx[a])))).collect();
        cx.__settle_with(4, 0);
        for (i, &c) in cells.iter().enumerate() { assert_eq!(cx[c], i as u64 + 101); }
        cx[b] = 200;
        cx.__settle_with(4, 0);
        for (i, &c) in cells.iter().enumerate() { assert_eq!(cx[c], i as u64 + 101, "b is no dependency"); }
        cx[a] = 2;
        cx.__settle_with(4, 0);
        for (i, &c) in cells.iter().enumerate() { assert_eq!(cx[c], 2 * i as u64 + 202, "a is, also inside the block"); }
    });
}

/// An untracked read of an async cell with no answer stops the rule (it
/// needs the value), it does not panic; the effect applies once answered.
#[test]
fn an_untracked_read_of_an_unanswered_async_cell_stops() {
    let gate: Rc<Cell<Option<std::task::Waker>>> = Rc::new(Cell::new(None));
    let open = Rc::new(Cell::new(false));
    let seen = Rc::new(Cell::new(0u64));
    craft_planes::root(|cx| {
        let (g, o) = (gate.clone(), open.clone());
        let a = cx.derive(move |_| { let (g, o) = (g.clone(), o.clone()); async move { Gate(g, o).await; 7u64 } });
        let s = seen.clone();
        cx.effect(move |cx| cx.untrack(|cx| cx[a]) + 1, move |_, v| s.set(v));
        cx.flush();
        assert_eq!(seen.get(), 0, "waits");
        open.set(true);
        gate.take().unwrap().wake();
        cx.poll_ready();
        assert_eq!(seen.get(), 8);
    });
}

/// Futures: `untrack(|| …)` reads are no sources of the cell; `track`
/// inside makes them sources again.
#[test]
fn blocks_in_futures() {
    craft_planes::root(|cx| {
        let (a, b) = (cx.input(1u64), cx.input(10u64));
        let x = cx.derive(move |_| async move {
            craft_planes::untrack(|| a.get() + craft_planes::track(|| b.get()))
        });
        assert_eq!(cx[x], 11);
        cx[a] = 2;
        assert_eq!(cx[x], 11, "a is no source");
        cx[b] = 20;
        assert_eq!(cx[x], 22, "b is, and a was read fresh");
    });
}

/// A future waiting until a flag is set, waking through a shared slot.
struct Gate(Rc<Cell<Option<std::task::Waker>>>, Rc<Cell<bool>>);

impl std::future::Future for Gate {
    type Output = ();
    fn poll(self: std::pin::Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> std::task::Poll<()> {
        if self.1.get() { std::task::Poll::Ready(()) } else { self.0.set(Some(cx.waker().clone())); std::task::Poll::Pending }
    }
}

#[test]
fn tracked_and_untracked_by_handle() {
    let (runs, r) = counter();
    craft_planes::root(|cx| {
        let (a, b) = (cx.input(1u64), cx.input(10u64));
        let d = cx.derive(move |cx| { r.set(r.get() + 1); *cx.tracked(a) + *cx.untracked(b) + cx.untrack(|cx| *cx.tracked(a)) });
        assert_eq!(cx[d], 12);
        cx[b] = 20;
        assert_eq!((cx[d], runs.get()), (12, 1));
        cx[a] = 2;
        assert_eq!((cx[d], runs.get()), (24, 2));
    });
}

/// `depend_on`: a trigger reruns a rule that never reads its value; inside
/// an untrack block it is cut.
#[test]
fn depend_on_a_trigger() {
    let (runs, r) = counter();
    let (cut_runs, r2) = counter();
    craft_planes::root(|cx| {
        let (reload, id) = (cx.input(0u32), cx.input(5u64));
        let fetch = cx.derive(move |cx| { r.set(r.get() + 1); cx.depend_on(reload); cx[id] * 2 });
        let cut = cx.derive(move |cx| { r2.set(r2.get() + 1); cx.untrack(|cx| cx.depend_on(reload)); cx[id] });
        assert_eq!((cx[fetch], cx[cut]), (10, 5));
        cx[reload] += 1;
        assert_eq!((cx[fetch], cx[cut]), (10, 5));
        assert_eq!((runs.get(), cut_runs.get()), (2, 1));
        cx.depend_on(reload); // outside a rule: nothing
    });
}

/// `depend_on` a whole collection: any insert, removal or change reruns the
/// rule, no entry walked.
#[test]
fn depend_on_a_collection() {
    let (runs, r) = counter();
    craft_planes::root(|cx| {
        let c = cx.keyed::<u32, u64>();
        cx.insert(c, 1, 10);
        let d = cx.derive(move |cx| { r.set(r.get() + 1); cx.depend_on(c); 0u8 });
        let _ = cx[d];
        cx.insert(c, 2, 20);
        let _ = cx[d];
        if let Some(v) = cx.get_mut(c, &1) { *v += 1; }
        let _ = cx[d];
        cx.remove(c, &2);
        let _ = cx[d];
        assert_eq!(runs.get(), 4);
    });
}

/// `depend_on` an async cell with no answer: no stop; the rule runs now and
/// again when it answers.
#[test]
fn depend_on_an_unanswered_async_cell() {
    let gate: Rc<Cell<Option<std::task::Waker>>> = Rc::new(Cell::new(None));
    let open = Rc::new(Cell::new(false));
    let (runs, r) = counter();
    craft_planes::root(|cx| {
        let (g, o) = (gate.clone(), open.clone());
        let a = cx.derive(move |_| { let (g, o) = (g.clone(), o.clone()); async move { Gate(g, o).await; 7u64 } });
        let d = cx.derive(move |cx| { r.set(r.get() + 1); cx.depend_on(a); cx.latest(a).copied().unwrap_or(0) });
        assert_eq!(cx[d], 0, "runs now, no stop");
        open.set(true);
        gate.take().unwrap().wake();
        cx.poll_ready();
        assert_eq!(cx[d], 7, "and again on the answer");
        assert_eq!(runs.get(), 2);
    });
}

/// `h.depend_on()` in a future: the cell runs again when `h` changes.
#[test]
fn depend_on_in_a_future() {
    let (runs, r) = counter();
    craft_planes::root(|cx| {
        let trigger = cx.input(0u32);
        let x = cx.derive(move |_| { r.set(r.get() + 1); async move { trigger.depend_on(); 1u8 } });
        let _ = cx[x];
        cx[trigger] = 1;
        let _ = cx[x];
        assert_eq!(runs.get(), 2);
    });
}

/// `depend_on` a family, a group: the rule runs again when a member's
/// value changes (seen as members are brought up to date), or when a
/// member is made by another read; not when members recompute to the same
/// values, nor for unrelated cells.
#[test]
fn depend_on_a_family() {
    let (runs, r) = counter();
    craft_planes::root(|cx| {
        let (scale, other) = (cx.input(1u64), cx.input(0u64));
        let fam = cx.family(move |cx, &k: &u64| (cx[scale] * k) / 10);
        let _ = (*cx.at(fam, &10), *cx.at(fam, &20));
        let d = cx.derive(move |cx| { r.set(r.get() + 1); cx.depend_on(fam); cx[other] * 0 });
        let _ = cx[d];
        assert_eq!(runs.get(), 1);
        cx[scale] = 2;
        let _ = cx[d];
        assert_eq!(runs.get(), 2, "members 10 and 20 changed");
        cx[scale] = 3;
        cx[scale] = 2;
        let _ = cx[d];
        assert_eq!(runs.get(), 2, "the same values: no run");
        let _ = cx.at(fam, &30);
        let _ = cx[d];
        assert_eq!(runs.get(), 3, "a member made by another read");
        cx[scale] = 2;
        let _ = cx[d];
        assert_eq!(runs.get(), 3, "the same values again");
    });
}

/// A rule that depends on a family and makes members in its own run does
/// not run itself again.
#[test]
fn members_made_in_a_watchers_own_run() {
    let (runs, r) = counter();
    craft_planes::root(|cx| {
        let n = cx.input(3u64);
        let fam = cx.family(move |_, &k: &u64| k * 2);
        let d = cx.derive(move |cx| { r.set(r.get() + 1); cx.depend_on(fam); (0..cx[n]).map(|k| *cx.at(fam, &k)).sum::<u64>() });
        assert_eq!(cx[d], 6);
        assert_eq!(cx[d], 6);
        assert_eq!(runs.get(), 1);
        cx[n] = 4;
        assert_eq!(cx[d], 12);
        assert_eq!(runs.get(), 2);
    });
}

/// A collection read whole (`iter`) stops being a dependency when the rule
/// no longer iterates it.
#[test]
fn a_whole_read_is_dropped_when_no_longer_made() {
    let (runs, r) = counter();
    craft_planes::root(|cx| {
        let c = cx.keyed::<u32, u64>();
        let on = cx.input(true);
        let d = cx.derive(move |cx| { r.set(r.get() + 1); if cx[on] { cx.iter(c).count() } else { 0 } });
        assert_eq!(cx[d], 0);
        cx.insert(c, 1, 1);
        assert_eq!(cx[d], 1);
        cx[on] = false;
        assert_eq!(cx[d], 0);
        let before = runs.get();
        cx.insert(c, 2, 2);
        assert_eq!(cx[d], 0);
        assert_eq!(runs.get(), before, "no longer a reader of the collection");
    });
}

/// Rules on `settle`'s threads read families whole: the first read makes
/// the proxy (the rule runs alone), later ones are ordinary reads.
#[test]
fn whole_reads_on_settles_threads() {
    craft_planes::root_shared(|cx| {
        let scale = cx.input(1u64);
        let fam = cx.family(move |cx, &k: &u64| cx[scale] * k);
        let c = cx.keyed::<u32, u64>();
        cx.insert(c, 1, 10);
        for k in 0..4 { let _ = cx.at(fam, &k); }
        let cells: Vec<_> = (0..500u64).map(|i| cx.derive(move |cx| { cx.depend_on(fam); i + cx.iter(c).map(|(_, v)| *v).sum::<u64>() + cx[scale] * 0 })).collect();
        cx.__settle_with(4, 0);
        for (i, &d) in cells.iter().enumerate() { assert_eq!(cx[d], i as u64 + 10); }
        cx.insert(c, 2, 5);
        cx.__settle_with(4, 0);
        for (i, &d) in cells.iter().enumerate() { assert_eq!(cx[d], i as u64 + 15); }
        cx[scale] = 2;
        cx.__settle_with(4, 0);
        for (i, &d) in cells.iter().enumerate() { assert_eq!(cx[d], i as u64 + 15); }
    });
}

/// A family read whole, disposed with its scope: its readers run again
/// (it emptied), and stop reading it without a panic.
#[test]
fn a_family_read_whole_is_disposed() {
    let (runs, r) = counter();
    craft_planes::root(|cx| {
        let (scale, on) = (cx.input(1u64), cx.input(true));
        let (s, fam) = cx.scope(|cx| cx.family(move |cx, &k: &u64| cx[scale] * k));
        let _ = (*cx.at(fam, &1), *cx.at(fam, &2));
        let d = cx.derive(move |cx| { r.set(r.get() + 1); if cx[on] { cx.depend_on(fam); 1u8 } else { 0 } });
        assert_eq!(cx[d], 1);
        cx[on] = false;
        cx.dispose(s);
        assert_eq!(cx[d], 0);
        let before = runs.get();
        cx[scale] = 5;
        assert_eq!(cx[d], 0);
        assert_eq!(runs.get(), before);
    });
}
