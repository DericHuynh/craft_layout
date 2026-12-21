//! Child scopes (`src/scope.rs`): what a scope makes lives until it is
//! disposed, its children end first, and its memory is freed only when the
//! outermost transaction ends.

use craft_reactive::Chain;
use craft_reactive::{root, Child};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

/// Counts drops, to see values freed.
#[derive(PartialEq)]
struct Tracked(u32, Rc<Cell<u32>>);
impl Drop for Tracked { fn drop(&mut self) { self.1.set(self.1.get() + 1) } }

#[test]
fn disposing_a_scope_stops_its_effects_runs_its_cleanups_and_frees_it() {
    let freed = Rc::new(Cell::new(0));
    let log = RefCell::new(Vec::<String>::new());
    root(|cx| {
        let log = &log;
        let n = cx.input(0);
        let (child, ()) = cx.scope(|cx| {
            let value = cx.input(Tracked(1, freed.clone()));
            let doubled = cx.derive(move |cx| cx[n] * 2 + cx[value].0 as i32);
            cx.effect(move |cx| cx[doubled], move |_, d| log.borrow_mut().push(format!("outer {d}")));
            cx.on_cleanup(|_| log.borrow_mut().push("outer cleanup".into()));
            cx.scope(|cx| {
                cx.on_cleanup(|_| log.borrow_mut().push("inner cleanup".into()));
                cx.effect(move |cx| cx[n], move |_, v| log.borrow_mut().push(format!("inner {v}")));
            });
        });
        cx.transaction(|cx| cx[n] = 1);
        assert!(cx.is_live(child));
        cx.dispose_scope(child);
        assert!(!cx.is_live(child));
        assert_eq!(freed.get(), 1, "freed when the disposing transaction ended");
        cx.transaction(|cx| cx[n] = 2);
        cx.dispose_scope(child);
    });
    assert_eq!(*log.borrow(), ["outer 1", "inner 0", "outer 3", "inner 1", "inner cleanup", "outer cleanup"],
        "children end first; nothing runs after");
    assert_eq!(freed.get(), 1, "freed once");
}

#[test]
fn a_handler_may_dispose_its_own_scope_and_keep_using_its_handles() {
    root(|cx| {
        let me = cx.input(None::<Child>);
        let quit = cx.input(false);
        let seen = cx.input(0);
        let (child, ()) = cx.scope(|cx| {
            let mine = cx.input(String::from("still here"));
            cx.effect(move |cx| cx[quit], move |cx, quit| if quit {
                if let Some(me) = cx[me] { cx.dispose_scope(me); }
                // The scope has ended, but this transaction has not: its
                // cells are still there.
                let len = cx[mine].len();
                cx[seen] = len;
            });
        });
        cx[me] = Some(child);
        cx.transaction(|cx| cx[quit] = true);
        assert!(!cx.is_live(child));
        assert_eq!(cx[seen], 10);
    });
}

#[test]
fn showing_and_hiding_a_branch_reuses_its_nodes() {
    let made = Rc::new(Cell::new(0));
    let freed = Rc::new(Cell::new(0));
    root(|cx| {
        let shown = cx.input(true);
        let count = cx.input(0);
        let (_, ()) = cx.scope(|cx| {
            let this = cx.this();
            let branch: &Cell<Option<Child>> = cx.alloc(Cell::new(None));
            let (made, freed) = (made.clone(), freed.clone());
            cx.effect(move |cx| cx[shown], move |cx, shown| {
                if let Some(old) = branch.take() { cx.dispose_scope(old); }
                if shown {
                    made.set(made.get() + 1);
                    let freed = freed.clone();
                    let (child, ()) = cx.scope_in(this, |cx| {
                        let state = cx.input(Tracked(0, freed));
                        let label = cx.derive(move |cx| cx[count] + cx[state].0 as i32);
                        cx.effect(move |cx| cx[label], |_, _| {});
                    });
                    branch.set(Some(child));
                }
            });
        });
        let before = cx.__node_count();
        for i in 0..if cfg!(miri) { 50 } else { 2000 } {
            cx.transaction(|cx| cx[shown] = i % 2 == 0);
            cx.transaction(|cx| cx[count] += 1);
        }
        assert!(cx.__node_count() <= before + 8, "freed ids are reused: {} nodes from {before}", cx.__node_count());
    });
    assert_eq!(made.get(), freed.get(), "every branch's state was freed");
}

/// A scope's own code can still reach `scope_in` after the scope ended,
/// within the transaction that ended it: the new scope ends at once.
#[test]
fn a_scope_made_under_an_ended_parent_ends_at_once() {
    let freed = Rc::new(Cell::new(0));
    root(|cx| {
        let me = cx.input(None::<Child>);
        let go = cx.input(false);
        let alive = cx.input(None);
        let (parent, ()) = cx.scope(|cx| {
            let this = cx.this();
            let freed = freed.clone();
            cx.effect(move |cx| cx[go], move |cx, go| if go {
                if let Some(me) = cx[me] { cx.dispose_scope(me); }
                let freed = freed.clone();
                let (child, ()) = cx.scope_in(this, |cx| { cx.input(Tracked(0, freed)); });
                cx[alive] = Some(cx.is_live(child));
            });
        });
        cx[me] = Some(parent);
        cx.transaction(|cx| cx[go] = true);
        assert_eq!(cx[alive], Some(false));
    });
    assert_eq!(freed.get(), 1, "its state was freed");
}

#[test]
fn a_keyed_list_keeps_one_scope_per_row() {
    let rows_made = Rc::new(Cell::new(0));
    let rows_freed = Rc::new(Cell::new(0));
    root(|cx| {
        let keys = cx.input(vec![1u32, 2, 3]);
        let edits = cx.input(0u32);
        let (_, ()) = cx.scope(|cx| {
            let this = cx.this();
            let rows: &RefCell<BTreeMap<u32, Child>> = cx.alloc(RefCell::new(BTreeMap::new()));
            let (made, freed) = (rows_made.clone(), rows_freed.clone());
            cx.effect(move |cx| cx[keys].clone(), move |cx, keys| {
                let gone: Vec<u32> = rows.borrow().keys().filter(|k| !keys.contains(k)).copied().collect();
                for key in gone { let child = rows.borrow_mut().remove(&key).unwrap(); cx.dispose_scope(child); }
                for key in keys {
                    if rows.borrow().contains_key(&key) { continue; }
                    made.set(made.get() + 1);
                    let freed = freed.clone();
                    let (child, ()) = cx.scope_in(this, move |cx| {
                        // Row-local state, kept while the row is.
                        let local = cx.input(Tracked(key, freed));
                        let text = cx.derive(move |cx| format!("{} {}", cx[local].0, cx[edits]));
                        cx.effect(move |cx| cx[text].clone(), |_, _| {});
                    });
                    rows.borrow_mut().insert(key, child);
                }
            });
        });
        cx.transaction(|cx| cx[keys] = vec![3, 1, 4]);
        assert_eq!((rows_made.get(), rows_freed.get()), (4, 1), "2 went, 4 came, 1 and 3 kept their rows");
        cx.transaction(|cx| cx[edits] += 1);
        cx.transaction(|cx| cx[keys] = vec![]);
        assert_eq!(rows_freed.get(), 4);
    });
}

/// A handler re-enters its scope to start work the scope owns: the work
/// stops with the scope.
#[test]
fn a_handler_re_enters_its_scope() {
    let freed = Rc::new(Cell::new(0));
    root(|cx| {
        let click = cx.input(0);
        let seen = cx.input(0);
        let (child, ()) = cx.scope(|cx| {
            let this = cx.this();
            let freed = freed.clone();
            cx.effect(move |cx| cx[click], move |cx, n| if n > 0 {
                let freed = freed.clone();
                // Made in the scope, from an effect: freed with it.
                let made = cx.enter(this, |cx| { let v = cx.input(Tracked(n, freed)); cx[v].0 });
                cx[seen] = made.unwrap_or(0);
            });
        });
        cx.transaction(|cx| cx[click] = 1);
        cx.transaction(|cx| cx[click] = 2);
        assert_eq!(cx[seen], 2);
        cx.dispose_scope(child);
        assert_eq!(freed.get(), 2, "both values went with the scope");
    });
}

/// Handlers are engine nodes: a host keeps a plain id and calls it; the
/// handler runs in its scope; once the scope ends the id does nothing.
#[test]
fn a_handler_runs_in_its_scope_and_a_stale_id_does_nothing() {
    let freed = Rc::new(Cell::new(0));
    root(|cx| {
        let total = cx.input(0);
        let made = freed.clone();
        let (child, click) = cx.scope(|cx| {
            cx.handler(move |cx, by: &i32| {
                cx[total] += *by;
                // What it makes belongs to its scope: freed with it.
                let _ = cx.input(Tracked(0, made.clone()));
            })
        });
        assert!(cx.call(click, &5));
        assert!(cx.call(click, &2));
        assert_eq!(cx[total], 7);
        assert!(cx.has_handler(click));
        assert_eq!(freed.get(), 0);
        cx.dispose_scope(child);
        assert_eq!(freed.get(), 2, "what the handler made went with the scope");
        assert!(!cx.has_handler(click));
        assert!(!cx.call(click, &100), "stale: does nothing");
        assert_eq!(cx[total], 7);
    });
}

/// A handler that ends its own scope keeps running on valid memory; the
/// scope's cells go once it returns, and the id is stale after.
#[test]
fn a_handler_may_dispose_its_own_scope() {
    let freed = Rc::new(Cell::new(0));
    root(|cx| {
        let slot: &craft_reactive::Input<'_, Option<Child<'_>>> = cx.input(None);
        let seen = cx.input(0u32);
        let (child, close) = cx.scope(|cx| {
            let mine = cx.input(Tracked(41, freed.clone()));
            cx.handler(move |cx, (): &()| {
                let me = cx[slot].expect("set");
                cx.root().dispose_scope(me);
                // Still valid: freed when the outermost transaction ends.
                cx[seen] = cx[mine].0 + 1;
            })
        });
        cx.transaction(|cx| cx[slot] = Some(child));
        assert!(cx.call(close, &()));
        assert_eq!(cx[seen], 42);
        assert_eq!(freed.get(), 1, "freed after it returned");
        assert!(!cx.call(close, &()));
    });
}

/// A freed slot is reused by a later handler; the old id stays stale and
/// does not run the new one; an id of another event type does nothing.
#[test]
fn a_reused_slot_does_not_answer_an_old_id() {
    root(|cx| {
        let log = cx.input(Vec::<&'static str>::new());
        let (first, old) = cx.scope(|cx| cx.handler(move |cx, (): &()| cx[log].push("old")));
        cx.dispose_scope(first);
        let (_second, new) = cx.scope(|cx| cx.handler(move |cx, (): &()| cx[log].push("new")));
        assert!(!cx.call(old, &()));
        assert!(cx.call(new, &()));
        assert_eq!(cx[log], ["new"]);
    });
}

/// A scope's collection goes with it: its entries' cells, the cells its
/// reads made (an absent key's too) and its values are freed, so rows that
/// each make a collection leave the graph flat.
#[test]
fn a_scopes_collection_is_freed_with_it() {
    let freed = Rc::new(Cell::new(0));
    let seen = RefCell::new(Vec::new());
    root(|cx| {
        let seen = &seen;
        let mut before = 0;
        for round in 0..1001 {
            if round == 1 { before = cx.__node_count(); }
            let freed = freed.clone();
            let (child, ()) = cx.scope(|cx| {
                let list = cx.keyed::<u32, Tracked>();
                for k in 0..4 { cx.insert(list, k, Tracked(k, freed.clone())); }
                cx.remove(list, &3);
                cx.effect(move |cx| (cx.get(list, &1).map(|t| t.0), cx.get(list, &9).is_some(), cx.len(list)), move |_, v| seen.borrow_mut().push(v));
                cx.insert(list, 9, Tracked(9, freed.clone()));
            });
            cx.dispose_scope(child);
        }
        assert!(cx.__node_count() <= before + 8, "the collections' cells are reused: {} nodes from {before}", cx.__node_count());
        assert_eq!(seen.borrow()[..2], [(Some(1), false, 3), (Some(1), true, 4)], "reads tracked the absent key and the length");
    });
    assert_eq!(freed.get(), 1001 * 5, "every value dropped, the removed one too");
}

/// A scope's family goes with it: its members' cells and its rule.
#[test]
fn a_scopes_family_is_freed_with_it() {
    let freed = Rc::new(Cell::new(0));
    let seen = RefCell::new(Vec::new());
    root(|cx| {
        let seen = &seen;
        let n = cx.input(1u32);
        let mut before = 0;
        for round in 0..1001 {
            if round == 1 { before = cx.__node_count(); }
            let held = Tracked(round, freed.clone());
            let (child, ()) = cx.scope(|cx| {
                let squares = cx.family(move |cx, k: &u32| { let _ = &held; k * k + cx[n] });
                cx.effect(move |cx| (0..3).map(|k| *cx.at(squares, &k)).sum::<u32>(), move |_, v| seen.borrow_mut().push(v));
            });
            if round == 0 {
                cx.transaction(|cx| cx[n] = 2);
                assert_eq!(*seen.borrow(), [8, 11], "members follow what their rule read");
            }
            cx.dispose_scope(child);
        }
        assert!(cx.__node_count() <= before + 8, "the members' cells are reused: {} nodes from {before}", cx.__node_count());
    });
    assert_eq!(freed.get(), 1001, "every rule dropped with its scope");
}

/// A scope's projection goes with it: entries, flags (an absent key's
/// adopted one too) and output, and the source it read stays whole.
#[test]
fn a_scopes_projection_is_freed_with_it() {
    let seen = RefCell::new(Vec::new());
    root(|cx| {
        let seen = &seen;
        let source = cx.keyed::<u32, u32>();
        cx.transaction(|cx| for k in 0..5 { cx.insert(source, k, k * 10); });
        let mut before = 0;
        for round in 0..1001u32 {
            if round == 1 { before = cx.__node_count(); }
            let (child, ()) = cx.scope(|cx| {
                let evens = source.incremental().filter_map(|_, _, v| (v % 20 == 0).then_some(v + 1)).collect(cx);
                cx.effect(move |cx| (cx.get(evens, &2).copied(), cx.get(evens, &6).copied(), cx.len(evens)), move |_, v| seen.borrow_mut().push(v));
            });
            if round == 0 {
                cx.transaction(|cx| { cx.insert(source, 6, 60); });
                assert_eq!(*seen.borrow(), [(Some(21), None, 3), (Some(21), Some(61), 4)], "the absent key arrived through its adopted flag");
            }
            cx.dispose_scope(child);
        }
        cx.transaction(|cx| { cx.remove(source, &6); });
        assert_eq!(cx.len(source), 5, "the source stays whole");
        assert!(cx.__node_count() <= before + 8, "the projections' cells are reused: {} nodes from {before}", cx.__node_count());
    });
}

/// A future answered by hand, counting its drops.
struct Reply { replies: Rc<RefCell<std::collections::BTreeMap<u32, u32>>>, request: u32, dropped: Rc<Cell<u32>> }
impl std::future::Future for Reply {
    type Output = u32;
    fn poll(self: std::pin::Pin<&mut Self>, _: &mut std::task::Context<'_>) -> std::task::Poll<u32> {
        match self.replies.borrow_mut().remove(&self.request) { Some(v) => std::task::Poll::Ready(v), None => std::task::Poll::Pending }
    }
}
impl Drop for Reply { fn drop(&mut self) { self.dropped.set(self.dropped.get() + 1); } }

/// A scope's resource goes with it: a fetch in flight is cancelled, and a
/// hold it was part of still commits without it.
#[test]
fn a_scopes_resource_is_cancelled_with_it() {
    let replies = Rc::new(RefCell::new(std::collections::BTreeMap::new()));
    let dropped = Rc::new(Cell::new(0));
    let mut waker = std::task::Context::from_waker(std::task::Waker::noop());
    root(|cx| {
        let x = cx.input(1u32);
        let (r, d) = (replies.clone(), dropped.clone());
        let outer = cx.resource(move |cx| cx[x], move |v| Reply { replies: r.clone(), request: v, dropped: d.clone() });
        let mut before = 0;
        for round in 0..201u32 {
            if round == 1 { before = cx.__node_count(); }
            let (r, d) = (replies.clone(), dropped.clone());
            let inner = Rc::new(Cell::new(None));
            let shown = inner.clone();
            let (child, ()) = cx.scope(|cx| {
                let res = cx.resource(move |cx| cx[x] + 1000, move |v| Reply { replies: r.clone(), request: v, dropped: d.clone() });
                cx.effect(move |cx| cx[res], move |_, v| shown.set(v));
            });
            if round == 0 {
                replies.borrow_mut().insert(1, 10);
                replies.borrow_mut().insert(1001, 20);
                cx.poll(&mut waker);
                assert_eq!((cx[outer], inner.get()), (Some(10), Some(20)));
                // Both ask again in one hold; the inner one's scope ends
                // with its fetch in flight.
                cx.transaction(|cx| cx[x] = 2);
                replies.borrow_mut().insert(2, 30);
                cx.poll(&mut waker);
                assert_eq!(cx[outer], Some(10), "held for the inner answer");
                let drops = dropped.get();
                cx.dispose_scope(child);
                assert_eq!(dropped.get(), drops + 1, "the inner fetch is cancelled");
                cx.poll(&mut waker);
                assert_eq!(cx[outer], Some(30), "the hold commits without it");
            } else {
                cx.dispose_scope(child);
            }
        }
        assert!(cx.__node_count() <= before + 8, "the resources' cells are reused: {} nodes from {before}", cx.__node_count());
    });
}

/// An update runs a scope's effects after the effect that owns the scope:
/// one that disposes the scope (a list dropping a row whose record was
/// removed) runs first, so the row's effects never read the removed
/// record, even when they sit in older, reused slots.
#[test]
fn an_owner_runs_before_the_scopes_it_may_dispose() {
    root(|cx| {
        let records = cx.keyed::<u32, i32>();
        cx.insert(records, 1, 10);
        let selected = cx.input(Some(1u32));
        // A slot freed before the owner's effect is made: the row's
        // effect takes it.
        let (scratch, ()) = cx.scope(|cx| { cx.effect(move |cx| cx[selected], |_, _| {}); });
        let (_, ()) = cx.scope(|cx| {
            let this = cx.this();
            let row: &Cell<Option<Child>> = cx.alloc(Cell::new(None));
            cx.effect(move |cx| cx[selected], move |cx, key| {
                if let Some(old) = row.take() { cx.dispose_scope(old); }
                if let Some(key) = key {
                    let (child, ()) = cx.scope_in(this, |cx| {
                        cx.effect(move |cx| *cx.get(records, &key).expect("the row's record"), |_, _| {});
                    });
                    row.set(Some(child));
                }
            });
        });
        // The row's slot is freed, then the scratch's, which the next row
        // takes (freed slots are reused last-freed first).
        cx.transaction(|cx| cx[selected] = None);
        cx.dispose_scope(scratch);
        cx.transaction(|cx| cx[selected] = Some(1));
        cx.transaction(|cx| { cx[selected] = None; cx.remove(records, &1); });
        cx.transaction(|cx| { cx.insert(records, 2, 20); cx[selected] = Some(2); });
        cx.transaction(|cx| { cx.remove(records, &2); cx[selected] = None; });
    });
}

/// A which wakes the rows of the old and the new choice alone.
#[test]
fn a_selector_runs_the_old_and_the_new_row_alone() {
    let runs: Vec<Cell<u32>> = (0..20).map(|_| Cell::new(0)).collect();
    root(|cx| {
        let runs = &runs;
        let chosen = cx.input(3u32);
        let selected = cx.which(move |cx| cx[chosen]);
        let rows: Vec<_> = (0..20u32).map(|id| cx.derive(move |cx| { runs[id as usize].set(runs[id as usize].get() + 1); selected.is(cx, &id) })).collect();
        macro_rules! shown { ($cx:expr) => { rows.iter().map(|r| $cx[*r]).collect::<Vec<_>>() } }
        assert_eq!(shown!(cx).iter().filter(|b| **b).count(), 1);
        let before: Vec<u32> = runs.iter().map(Cell::get).collect();
        cx.transaction(|cx| cx[chosen] = 7);
        assert!(shown!(cx)[7] && !shown!(cx)[3]);
        let ran: Vec<usize> = runs.iter().enumerate().filter(|(i, r)| r.get() != before[*i]).map(|(i, _)| i).collect();
        assert!(ran.contains(&3) && ran.contains(&7) && ran.len() <= 4, "only the old and new rows (and any sharing their bits): {ran:?}");
        cx.transaction(|cx| cx[chosen] = 7);
        let again: Vec<u32> = runs.iter().map(Cell::get).collect();
        let _ = shown!(cx);
        assert_eq!(runs.iter().map(Cell::get).collect::<Vec<_>>(), again, "an equal choice wakes nobody");
    });
}

/// A fold made in a scope, over a collection that outlives it: it counts
/// while the scope lives, and once the scope is disposed the collection
/// stops touching it (a write after does not reach freed memory; Miri
/// checks).
#[test]
fn a_scoped_fold_leaves_its_source_when_the_scope_ends() {
    root(|cx| {
        let items = cx.keyed::<u32, i64>();
        cx.transaction(|cx| { cx.insert(items, 1, 10); cx.insert(items, 2, 20); });
        let seen = Rc::new(Cell::new(0i64));
        let s = seen.clone();
        let (child, ()) = cx.scope(|cx| {
            let total = items.incremental().sum(cx);
            cx.effect(move |cx| cx[total], move |_, t| s.set(t));
        });
        assert_eq!(seen.get(), 30);
        cx.transaction(|cx| { cx.insert(items, 3, 5); });
        assert_eq!(seen.get(), 35);
        cx.dispose_scope(child);
        cx.transaction(|cx| { cx.insert(items, 4, 1); cx.remove(items, &1); });
        assert_eq!(seen.get(), 35, "the disposed fold no longer counts");
        assert_eq!(cx.len(items), 3);
    });
}

/// A projection and a recursive family made in a scope go with it.
#[test]
fn a_scoped_projection_and_recursive_family_go_with_their_scope() {
    root(|cx| {
        let n = cx.input(3u32);
        let log = Rc::new(RefCell::new(Vec::new()));
        let l = log.clone();
        let (child, ()) = cx.scope(|cx| {
            let squares = cx.project(move |cx, out| { let n = cx[n]; out.reconcile((0..n).map(|i| (i, i * i))); });
            // Depth in a chain where each key's parent is key - 1.
            let depth = cx.recursive_family(|cx, this, k: &u32| if *k == 0 { 0u32 } else { cx.at(this, &(k - 1)) + 1 });
            cx.effect(move |cx| (cx.len(squares), *cx.at(depth, &4)), move |_, v| l.borrow_mut().push(v));
        });
        cx.transaction(|cx| cx[n] = 5);
        assert_eq!(*log.borrow(), [(3, 4), (5, 4)]);
        cx.dispose_scope(child);
        cx.transaction(|cx| cx[n] = 1);
        assert_eq!(log.borrow().len(), 2, "gone with the scope");
    });
}

/// Writes reach the root through a scope (`DerefMut`), and a creator
/// called on a scope is the scope's own.
#[test]
fn a_scope_writes_through_to_the_root() {
    root(|cx| {
        let items = cx.keyed::<u32, u32>();
        let (child, ()) = cx.scope(|cx| {
            cx.insert(items, 1, 1);
            let mine = cx.keyed::<u32, u32>();
            cx.insert(mine, 7, 7);
            assert_eq!(cx.len(mine), 1);
        });
        assert_eq!(cx.len(items), 1);
        cx.dispose_scope(child);
        assert_eq!(cx.len(items), 1, "the root's collection stays");
    });
}
