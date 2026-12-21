//! Chains in reusable code: functions that return a consumer's cell or a
//! chain, user extension traits, and a component building several
//! consumers from one chain passed in. Each stays incremental.

use craft_reactive::{root, Build, Chain, Derived, Input, KeyOrder, Keyed};
use std::cell::Cell;

#[derive(Clone, PartialEq, Debug)]
struct Task { hours: u32, done: bool }

fn task(hours: u32, done: bool) -> Task { Task { hours, done } }

/// A function returning a consumer's cell, for a root or a scope alike,
/// reading a signal from outside the chain.
fn open_hours<'h, 's, 'env, C: Build<'h, 's, 'env>>(cx: &mut C, tasks: &'h Keyed<'s, u32, Task>, at_least: &'h Input<'s, u32>, runs: &'h Cell<u32>) -> &'h Derived<'s, u32> where 's: 'h, 'env: 's {
    tasks.incremental().filter(move |cx, _, t| { runs.set(runs.get() + 1); !t.done && t.hours >= cx[at_least] }).map(|_, _, t| t.hours).sum(cx)
}

/// A function returning a chain, for callers to finish.
fn open<'h, 's, 'env>(tasks: &'h Keyed<'s, u32, Task>) -> impl Chain<'h, 's, 'env, Key = u32, Value = Task, Item = Task, Order = KeyOrder> + Clone where 's: 'h, 'env: 's {
    tasks.incremental().filter(|_, _, t| !t.done)
}

/// A user's own adapter on any chain of tasks, as itertools extends
/// `Iterator`.
trait TaskChain<'h, 's, 'env>: Chain<'h, 's, 'env, Item = Task> {
    fn hours(self) -> impl Chain<'h, 's, 'env, Key = Self::Key, Value = Self::Value, Item = u32, Order = Self::Order> { self.map(|_, _, t| t.hours) }
}
impl<'h, 's, 'env, C: Chain<'h, 's, 'env, Item = Task>> TaskChain<'h, 's, 'env> for C {}

/// A component: given any chain of tasks, it builds a count, a total and
/// a top three from it, each its own incremental consumer.
fn summary<'h, 's, 'env, C: Build<'h, 's, 'env>, T: Chain<'h, 's, 'env, Key = u32, Item = Task, Order = KeyOrder> + Clone + 'h>(cx: &mut C, rows: &T) -> (&'h Derived<'s, usize>, &'h Derived<'s, u32>, &'h Derived<'s, Vec<(u32, u32)>>) where 's: 'h, 'env: 's, T::Value: 's {
    let count = rows.clone().count(cx);
    let total = rows.clone().hours().sum(cx);
    let top = rows.clone().hours().sort_by_key(|_, _, &h| std::cmp::Reverse(h)).take(3).collect(cx);
    (count, total, top)
}

fn tasks<'s>(cx: &mut craft_reactive::Cx<'s, '_>) -> &'s Keyed<'s, u32, Task> {
    let tasks = cx.keyed::<u32, Task>();
    for (id, hours, done) in [(1, 3, false), (2, 8, true), (3, 5, false), (4, 1, false), (5, 13, false)] { cx.insert(tasks, id, task(hours, done)); }
    tasks
}

#[test]
fn a_function_returning_a_sum_in_a_root_and_a_scope() {
    let runs = Cell::new(0);
    root(|cx| {
        let tasks = tasks(cx);
        let at_least = cx.input(2u32);
        let runs = &runs;
        let total = open_hours(cx, tasks, at_least, runs);
        assert_eq!(cx[total], 3 + 5 + 13);
        let before = runs.get();
        cx.get_mut(tasks, &4).unwrap().hours = 4;
        assert_eq!(cx[total], 3 + 5 + 13 + 4);
        assert_eq!(runs.get() - before, 1, "one entry re-ran");
        cx[at_least] = 5;
        assert_eq!(cx[total], 5 + 13);
        let (child, scoped) = cx.scope(|cx| { let t = open_hours(cx, tasks, at_least, runs); cx[t] });
        assert_eq!(scoped, 5 + 13);
        cx.dispose_scope(child);
    });
}

#[test]
fn a_function_returning_a_chain_finished_by_callers() {
    root(|cx| {
        let tasks = tasks(cx);
        let count = open(tasks).count(cx);
        let hours = open(tasks).hours().sum(cx);
        let longest = open(tasks).hours().max(cx);
        let shortest_two = open(tasks).sort_by_key(|_, _, t| t.hours).take(2).collect(cx);
        assert_eq!((cx[count], cx[hours], cx[longest]), (4, 22, Some((5, 13))));
        assert_eq!(cx[shortest_two].iter().map(|(k, _)| *k).collect::<Vec<_>>(), [4, 1]);
        cx.get_mut(tasks, &5).unwrap().done = true;
        assert_eq!((cx[count], cx[hours], cx[longest]), (3, 9, Some((3, 5))));
        cx.insert(tasks, 6, task(0, false));
        assert_eq!(cx[shortest_two].iter().map(|(k, _)| *k).collect::<Vec<_>>(), [6, 4]);
    });
}

#[test]
fn a_component_builds_several_consumers_from_one_chain() {
    let runs = Cell::new(0);
    root(|cx| {
        let tasks = tasks(cx);
        let runs = &runs;
        // Passed by reference; the component clones what it consumes.
        let rows = tasks.incremental().filter(move |_, _, t| { runs.set(runs.get() + 1); !t.done });
        let (count, total, top) = summary(cx, &rows);
        assert_eq!((cx[count], cx[total]), (4, 22));
        assert_eq!(cx[top], [(5, 13), (3, 5), (1, 3)]);
        let before = runs.get();
        cx.get_mut(tasks, &1).unwrap().hours = 20;
        assert_eq!((cx[count], cx[total]), (4, 39));
        assert_eq!(cx[top], [(1, 20), (5, 13), (3, 5)]);
        assert_eq!(runs.get() - before, 3, "the changed entry, once in each of three consumers");
        // In a scope, the same component; its consumers go with it.
        let (child, (c, t)) = cx.scope(|cx| { let (c, t, _) = summary(cx, &tasks.incremental().filter(|_, _, t| t.done)); (cx[c], cx[t]) });
        assert_eq!((c, t), (1, 8));
        cx.dispose_scope(child);
    });
}
