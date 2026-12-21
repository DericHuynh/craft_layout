//! Mapping collections back to values with standard iterators, as an app
//! would write it.

use craft_reactive::Chain;
use craft_reactive::root;

#[derive(Clone, PartialEq, Debug)]
struct Task { title: String, done: bool, tags: Vec<&'static str> }

fn task(title: &str, done: bool, tags: &[&'static str]) -> Task { Task { title: title.into(), done, tags: tags.to_vec() } }

#[test]
fn a_filter_keeps_the_values() {
    root(|cx| {
        let tasks = cx.keyed::<u32, Task>();
        cx.insert(tasks, 1, task("write", false, &["work"]));
        cx.insert(tasks, 2, task("ship", true, &["work"]));
        cx.insert(tasks, 3, task("rest", false, &["home"]));
        // A filter's values are the source's: read them straight off it.
        let open = tasks.incremental().filter_map(|_, _, t| (!t.done).then(|| t.clone())).collect(cx);
        let titles = cx.derive(|cx| cx.iter(open).map(|(_, t)| t.title.clone()).collect::<Vec<_>>());
        assert_eq!(cx[titles], ["write", "rest"]);
        cx.get_mut(tasks, &2).unwrap().done = false;
        assert_eq!(cx[titles], ["write", "ship", "rest"]);
    });
}

#[test]
fn group_with_many_entries_per_item() {
    root(|cx| {
        let tasks = cx.keyed::<u32, Task>();
        cx.insert(tasks, 1, task("write", false, &["work", "urgent"]));
        cx.insert(tasks, 2, task("rest", false, &["home"]));
        // One task under several tags: build the groups, then emit them.
        let by_tag = cx.project(|cx, out| {
            let mut groups = std::collections::BTreeMap::<&'static str, Vec<u32>>::new();
            for (&id, t) in cx.iter(tasks) { for &tag in &t.tags { groups.entry(tag).or_default().push(id); } }
            out.reconcile(groups);
        });
        let urgent = cx.derive(|cx| cx.get(by_tag, &"urgent").into_iter().flatten().filter_map(|id| cx.get(tasks, id)).map(|t| t.title.clone()).collect::<Vec<_>>());
        let sizes = cx.derive(|cx| cx.iter(by_tag).map(|(&tag, ids)| (tag, ids.len())).collect::<Vec<_>>());
        assert_eq!(cx[urgent], ["write"]);
        assert_eq!(cx[sizes], [("home", 1), ("urgent", 1), ("work", 1)]);
        cx.get_mut(tasks, &2).unwrap().tags.push("urgent");
        assert_eq!(cx[urgent], ["write", "rest"]);
    });
}

#[test]
fn map_to_derived_values_and_sum_them() {
    root(|cx| {
        let lines = cx.keyed::<u32, (u32, i64)>(); // quantity, unit price
        cx.insert(lines, 1, (2, 150));
        cx.insert(lines, 2, (1, 999));
        let totals = lines.incremental().filter_map(|_, _, &(qty, price)| Some(qty as i64 * price)).collect(cx);
        let grand = totals.incremental().sum(cx);
        let biggest = cx.derive(|cx| cx.iter(totals).max_by_key(|&(_, t)| *t).map(|(&id, _)| id));
        assert_eq!((cx[grand], cx[biggest]), (1299, Some(2)));
        cx.insert(lines, 1, (10, 150));
        assert_eq!((cx[grand], cx[biggest]), (2499, Some(1)));
    });
}
