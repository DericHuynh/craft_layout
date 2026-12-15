//! Lists of rows, both ways: `each` over items a closure computes (a copy
//! per row) and `each_of` over a collection (the entry per row, written in
//! place). The same app (open tasks as rows, each with its own click
//! count, a "Done" that edits the task where it is kept, and an "Add")
//! passes the same checks (`check`) both ways.

use craft_ui::rx::components::Button;
use craft_ui::prelude::*;
use craft_ui::rx::{Row, View};
use craft_ui::rx::Model;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Add, Row(u32), Done(u32), Bump(u32), Range(u32), More }
impl Names<kind::Id> for Ids {}

#[derive(Clone, PartialEq, Debug)]
struct Task { id: u32, title: String, done: bool }

fn task(id: u32, title: &str) -> Task { Task { id, title: title.into(), done: false } }
fn starting() -> Vec<Task> { vec![task(1, "Write"), task(2, "Test"), task(3, "Ship")] }

/// A task row given how to read its title and how to mark it done.
fn task_row<'c>(cx: &mut Ui<'c>, id: u32, title: impl Fn(&Ctx<'c>) -> String + 'c, done: impl Fn(&mut Ui<'c>) + 'c) -> View<'c> {
    let clicks = cx.input(0u32);
    row()
        .id(Ids::Row(id))
        .child(text(move |cx| Text::data(format!("{} {}", title(cx), cx[clicks]))))
        .child(Button::new(Text::untranslated("+")).id(Ids::Bump(id)).on_click(move |cx| cx[clicks] += 1))
        .child(Button::new(Text::untranslated("Done")).id(Ids::Done(id)).on_click(move |cx| done(cx)))
        .into()
}

/// The checks every design passes.
fn check(mut app: Harness) {
    assert!(app.exists(Ids::Row(1)) && app.exists(Ids::Row(2)) && app.exists(Ids::Row(3)));
    app.click(Ids::Bump(3)).click(Ids::Bump(3));
    app.click(Ids::Done(2));
    assert!(!app.exists(Ids::Row(2)), "a done task leaves the open rows");
    assert!(app.texts().iter().any(|t| t == "Ship 2"), "the row after it kept its state: {:?}", app.texts());
    app.click(Ids::Add);
    assert!(app.texts().iter().any(|t| t == "New 0"), "an added task gets a row: {:?}", app.texts());
}

/// `each`: items from a closure (a filter over a borrow collects).
#[test]
fn each_with_a_closure() {
    check(Harness::rx(400.0, 400.0, |cx| {
        let tasks = cx.input(starting());
        column()
            .child(Button::new(Text::untranslated("Add")).id(Ids::Add).on_click(move |cx| { let id = cx[tasks].len() as u32 + 1; cx[tasks].push(task(id, "New")) }))
            .child(for_each(move |cx| cx[tasks].iter().filter(|t| !t.done).cloned().collect::<Vec<_>>()).key(|t| t.id).row(move |Row { cx, item, .. }| {
                    let id = cx[item].id;
                    task_row(cx, id, move |cx| cx[item].title.clone(), move |cx| if let Some(t) = cx[tasks].iter_mut().find(|t| t.id == id) { t.done = true })
                }))
            .into()
    }));
}

/// `each_of`: a collection; a row's item is the entry itself.
#[test]
fn each_of_a_filtered_collection() {
    check(Harness::rx(400.0, 400.0, |cx| {
        let tasks = cx.keyed::<u32, Task>();
        for t in starting() { cx.insert(tasks, t.id, t); }
        // The open tasks, following the collection per key.
        let open = cx.filter(tasks, |_, t| !t.done);
        column()
            .child(Button::new(Text::untranslated("Add")).id(Ids::Add).on_click(move |cx| { let id = cx.len(tasks) as u32 + 1; cx.insert(tasks, id, task(id, "New")); }))
            .child(for_each_in(open).row(|EntryRow { cx, item, .. }| {
                let id = *item.key();
                // Through the filter, the row writes its task.
                task_row(cx, id, move |cx| cx[item].title.clone(), move |cx| cx[item].done = true)
            }))
            .into()
    }));
}

/// A row edits its own entry with `cx[item]`.
#[test]
fn a_row_writes_its_entry() {
    let mut app = Harness::rx(400.0, 400.0, |cx| {
        let tasks = cx.keyed::<u32, Task>();
        for t in starting() { cx.insert(tasks, t.id, t); }
        column()
            .child(for_each_in(tasks).row(|EntryRow { cx, item, .. }| {
                let id = *item.key();
                task_row(cx, id, move |cx| cx[item].title.clone(), move |cx| cx[item].title.push('!'))
            }))
            .into()
    });
    app.click(Ids::Done(2));
    assert!(app.texts().iter().any(|t| t == "Test! 0"), "{:?}", app.texts());
}

/// `each` over a range.
#[test]
fn each_takes_a_range() {
    let mut app = Harness::rx(300.0, 300.0, move |cx| {
        let n = cx.input(2u32);
        column()
            .child(Button::new(Text::untranslated("More")).id(Ids::More).on_click(move |cx| cx[n] += 1))
            .child(for_each(move |cx| 0..cx[n]).key(|i| *i).row(|Row { cx, item, .. }| label(Text::data(format!("row {}", cx[item]))).id(Ids::Range(cx[item])).into()))
            .into()
    });
    app.click(Ids::More);
    assert_eq!(app.text(Ids::Range(2)), "row 2");
}

#[derive(Clone, PartialEq, Debug)]
struct Ranked { title: String, rank: i32, done: bool }

/// The rows' titles, top to bottom.
fn shown(app: &Harness, ids: &[u32]) -> Vec<String> {
    let mut rows: Vec<(f32, String)> = ids.iter().filter(|&&id| app.exists(Ids::Row(id))).map(|&id| (app.bounds(Ids::Row(id)).y, app.text(Ids::Row(id)).split(' ').next().unwrap_or_default().to_string())).collect();
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    rows.into_iter().map(|(_, t)| t).collect()
}

/// `select` keeps open entries, ordered by rank. A rank change
/// moves its row; a title edit does not re-sort, and re-runs only its row.
#[test]
fn select_filters_and_orders() {
    // Counts its rules' runs: the audit's extra run would count.
    craft_ui::app::__counts_rule_runs();
    use std::cell::Cell;
    use std::rc::Rc;
    let runs = Rc::new(Cell::new(0u32));
    let r = runs.clone();
    let mut app = Harness::rx(400.0, 400.0, move |cx| {
        let tasks = cx.keyed::<u32, Ranked>();
        for (id, title, rank) in [(1, "a", 30), (2, "b", 10), (3, "c", 20)] { cx.insert(tasks, id, Ranked { title: title.into(), rank, done: false }); }
        let open = cx.select(tasks, |_, t| (!t.done).then_some(t.rank));
        column()
            .child(for_each_in(open).row(move |EntryRow { cx: _, item, .. }| {
                let id = *item.key();
                let r = r.clone();
                row()
                    .id(Ids::Row(id))
                    .child(text(move |cx| Text::data({ r.set(r.get() + 1); cx[item].title.clone() })))
                    .child(Button::new(Text::untranslated("up")).id(Ids::Bump(id)).on_click(move |cx| cx[item].rank -= 100))
                    .child(Button::new(Text::untranslated("edit")).id(Ids::Done(id)).on_click(move |cx| cx[item].title.push('!')))
                    .child(Button::new(Text::untranslated("x")).id(Ids::Range(id)).on_click(move |cx| cx[item].done = true))
                    .into()
            }))
            .into()
    });
    let ids = [1, 2, 3];
    assert_eq!(shown(&app, &ids), ["b", "c", "a"], "by rank");
    app.click(Ids::Bump(1));
    assert_eq!(shown(&app, &ids), ["a", "b", "c"], "a rank change moves its row");
    let before = runs.get();
    app.click(Ids::Done(3));
    assert_eq!(shown(&app, &ids), ["a", "b", "c!"], "a title edit keeps the order");
    assert_eq!(runs.get() - before, 1, "and re-runs only its row's text");
    app.click(Ids::Range(2));
    assert_eq!(shown(&app, &ids), ["a", "c!"], "a done entry leaves");
}

/// An entry removed from the collection while its row shows: the row
/// goes, and nothing reads the missing entry.
#[test]
fn removing_an_entry_drops_its_row() {
    let mut app = Harness::rx(400.0, 400.0, |cx| {
        let tasks = cx.keyed::<u32, Task>();
        for t in starting() { cx.insert(tasks, t.id, t); }
        let open = cx.filter(tasks, |_, t| !t.done);
        column()
            .child(for_each_in(open).row(move |EntryRow { cx, item, .. }| {
                let id = *item.key();
                task_row(cx, id, move |cx| cx[item].title.clone(), move |cx| { cx.remove(tasks, &id); })
            }))
            .into()
    });
    app.click(Ids::Done(2));
    assert!(!app.exists(Ids::Row(2)) && app.exists(Ids::Row(3)));
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Shuffled { Row(u32) }
impl Names<kind::Id> for Shuffled {}

/// A region keeps its rows in the items' order through random reorders,
/// inserts and removals (it moves only the rows out of order: the check
/// is that the result is still exactly the items' order).
#[test]
fn rows_follow_random_reorders_inserts_and_removals() {
    let order = craft_ui::rx::HostCell::new((0..12u32).collect::<Vec<_>>());
    let o = order.clone();
    let mut app = craft_ui::app::Harness::rx(300.0, 2000.0, move |_| {
        column().child(for_each(move |cx| o.get(cx)).key(|id: &u32| *id).row(|Row { cx, item, .. }| {
            let id = cx[item];
            row().id(Shuffled::Row(id)).h(px(10.0)).into()
        })).into()
    });
    let mut seed = 0x2545_f491_u64;
    let mut rand = move |n: u64| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed % n };
    let mut next = 12u32;
    let mut items: Vec<u32> = (0..12).collect();
    for step in 0..300 {
        match rand(4) {
            // Move one item somewhere else.
            0 if items.len() > 1 => { let from = rand(items.len() as u64) as usize; let it = items.remove(from); let to = rand(items.len() as u64 + 1) as usize; items.insert(to, it); }
            // Insert a new item anywhere.
            1 => { let to = rand(items.len() as u64 + 1) as usize; items.insert(to, next); next += 1; }
            // Remove one.
            2 if items.len() > 2 => { let at = rand(items.len() as u64) as usize; items.remove(at); }
            // Shuffle a few at once.
            _ => for _ in 0..3 { let (a, b) = (rand(items.len() as u64) as usize, rand(items.len() as u64) as usize); items.swap(a, b); },
        }
        order.set(items.clone());
        app.frame();
        let ys: Vec<f32> = items.iter().map(|&id| app.bounds(Shuffled::Row(id)).y).collect();
        assert!(ys.windows(2).all(|w| w[0] < w[1]), "step {step}: rows out of the items' order: {items:?} at {ys:?}");
    }
}

/// Queries compose: a filter keeps its source's order, a sort orders by
/// its key first and its source's order after; edits move entries in and
/// out and along.
#[test]
fn queries_compose_filter_and_sort_either_way() {
    #[derive(Clone, PartialEq, Debug)]
    struct Item { name: &'static str, size: u32, open: bool }
    let mut app = Harness::rx(400.0, 400.0, |cx| {
        let items = cx.keyed::<u32, Item>();
        for (id, name, size, open) in [(1, "a", 3, true), (2, "b", 1, false), (3, "c", 2, true), (4, "d", 1, true), (5, "e", 3, true)] {
            cx.insert(items, id, Item { name, size, open });
        }
        // Open by size (ties by id); and by size then filtered (same set).
        let open = cx.filter(items, |_, i| i.open);
        let open_by_size = cx.sort_by(open, |_, i| i.size);
        let by_size = cx.sort_by(items, |_, i| i.size);
        let by_size_open = cx.filter(by_size, |_, i| i.open);
        // Sorted twice: by name descending, then (primary) by size.
        let by_name = cx.sort_by(items, |_, i| core::cmp::Reverse(i.name));
        let by_size_then_name = cx.sort_by(by_name, |_, i| i.size);
        let names = cx.reader_with(move |cx, keys: Vec<u32>| keys.iter().map(|k| cx.get(items, k).unwrap().name).collect::<String>());
        column()
            .child(Button::new(Text::untranslated("More")).id(Ids::More).on_click(move |cx| { cx.insert(items, 2, Item { name: "b", size: 1, open: true }); cx.insert(items, 1, Item { name: "a", size: 0, open: true }); }))
            .children((
                row().id(Ids::Range(1)).child(text(move |cx| Text::data(names(cx, open_by_size.keys(cx))))),
                row().id(Ids::Range(2)).child(text(move |cx| Text::data(names(cx, by_size_open.keys(cx))))),
                row().id(Ids::Range(3)).child(text(move |cx| Text::data(names(cx, by_size_then_name.keys(cx))))),
            ))
            .into()
    });
    assert_eq!(app.text(Ids::Range(1)), "dcae");
    assert_eq!(app.text(Ids::Range(2)), "dcae");
    assert_eq!(app.text(Ids::Range(3)), "dbcea", "size first, then name descending");
    app.click(Ids::More);
    assert_eq!(app.text(Ids::Range(1)), "abdce", "b opened, a shrank to the front");
    assert_eq!(app.text(Ids::Range(3)), "adbce");
}

/// Counts, sums, distinct values, groups, pages, projections and joins
/// over a collection, each following the entries that change.
#[test]
fn collection_operations_follow_their_entries() {
    #[derive(Clone, PartialEq, Debug)]
    struct Issue { title: &'static str, status: u8, points: i32, who: u32 }
    let mut app = Harness::rx(600.0, 600.0, |cx| {
        let people = cx.keyed::<u32, &'static str>();
        cx.insert(people, 1, "Ada");
        cx.insert(people, 2, "Linus");
        let issues = cx.keyed::<u32, Issue>();
        for (id, title, status, points, who) in [(1, "a", 0, 3, 1), (2, "b", 1, 5, 2), (3, "c", 0, 2, 2), (4, "d", 2, 8, 1)] {
            cx.insert(issues, id, Issue { title, status, points, who });
        }
        let (todo, rest) = cx.partition(issues, |_, i| i.status == 0);
        let open = cx.count(todo);
        let others = cx.count(rest);
        let points = cx.sum(issues, |_, i| i.points);
        let todo_points = cx.sum(todo, |_, i| i.points);
        let statuses = cx.distinct(issues, |_, i| i.status);
        let board = cx.group_by(issues, |_, i| i.status);
        let by_points = cx.sort_by(issues, |_, i| -i.points);
        let page = cx.input(0usize);
        let shown = cx.window(by_points, move |cx| cx[page] * 2, 2);
        let names = cx.join(issues, people, |i| i.who);
        let titles = cx.reader_with(move |cx, keys: Vec<u32>| keys.iter().map(|k| cx.get(issues, k).unwrap().title).collect::<String>());
        column()
            .child(Button::new(Text::untranslated("Edit")).id(Ids::More).on_click(move |cx| {
                cx.insert(issues, 2, Issue { title: "b", status: 0, points: 1, who: 1 });
                cx.remove(issues, &4);
                cx[page] = 1;
            }))
            .children((
                row().id(Ids::Range(1)).child(text(move |cx| Text::data(format!("{} {} {} {}", cx[open], cx[others], cx[points], cx[todo_points])))),
                row().id(Ids::Range(2)).child(text(move |cx| Text::data(format!("{:?}", cx[statuses])))),
                row().id(Ids::Range(3)).child(text(move |cx| Text::data(board.groups(cx).iter().map(|g| format!("{g}:{}", titles(cx, board.keys_in(cx, g)))).collect::<Vec<_>>().join(" ")))),
                row().id(Ids::Range(4)).child(text(move |cx| Text::data(titles(cx, shown.keys(cx))))),
                row().id(Ids::Range(5)).child(text(move |cx| Text::data(cx.iter(names).map(|(_, n)| *n).collect::<Vec<_>>().join(",")))),
                column().id(Ids::Range(6)).child(for_each_in(board.group(0)).row(|EntryRow { cx: _, item, .. }| text(move |cx| Text::data(cx[item].title)).into())),
            ))
            .into()
    });
    assert_eq!(app.text(Ids::Range(1)), "2 2 18 5");
    assert_eq!(app.text(Ids::Range(2)), "[0, 1, 2]");
    assert_eq!(app.text(Ids::Range(3)), "0:ac 1:b 2:d");
    assert_eq!(app.text(Ids::Range(4)), "db", "the first page by points");
    assert_eq!(app.text(Ids::Range(5)), "Ada,Linus,Linus,Ada");
    assert_eq!(app.text(Ids::Range(6)), "a c", "a group shown as rows");
    app.click(Ids::More);
    assert_eq!(app.text(Ids::Range(1)), "3 0 6 6", "b joined todo, d went");
    assert_eq!(app.text(Ids::Range(2)), "[0]");
    assert_eq!(app.text(Ids::Range(3)), "0:abc");
    assert_eq!(app.text(Ids::Range(4)), "b", "the second page");
    assert_eq!(app.text(Ids::Range(5)), "Ada,Ada,Linus");
    assert_eq!(app.text(Ids::Range(6)), "a b c");
}

/// Words read from a cell by reference: shown as data, following writes
/// to that field, with no copy at the call.
#[test]
fn text_of_shows_words_borrowed_from_a_cell() {
    #[derive(Clone, PartialEq, Debug, Model)]
    pub struct Note { pub title: String, pub done: bool }
    let mut app = Harness::rx(300.0, 100.0, |cx| {
        let note = cx.model(Note { title: "Draft".into(), done: false });
        column()
            .child(text_of(move |cx| &cx[note.title]).id(Ids::Range(1)))
            .child(Button::new(Text::untranslated("Rename")).id(Ids::More).on_click(move |cx| cx[note.title].push_str(" 2")))
            .child(Button::new(Text::untranslated("Finish")).id(Ids::Add).on_click(move |cx| cx[note.done] = true))
            .into()
    });
    assert_eq!(app.text(Ids::Range(1)), "Draft");
    app.click(Ids::More);
    assert_eq!(app.text(Ids::Range(1)), "Draft 2");
    app.click(Ids::Add);
    assert_eq!(app.text(Ids::Range(1)), "Draft 2");
}

/// A query over a selection reads the selection's own ranks: a sort over a
/// filter runs its key for kept entries alone, and a sort choice or a
/// filter input that keeps an entry kept runs no `map` again.
#[test]
fn queries_over_a_selection_do_only_the_work_their_entries_need() {
    use std::{cell::Cell, rc::Rc};
    #[derive(Clone, PartialEq, Debug)]
    struct Item { size: i64, tag: u8 }
    let (by_runs, map_runs) = (Rc::new(Cell::new(0u32)), Rc::new(Cell::new(0u32)));
    let (b, m) = (by_runs.clone(), map_runs.clone());
    let mut app = Harness::rx(400.0, 400.0, move |cx| {
        let items = cx.keyed::<u32, Item>();
        // Tags 0..4: a quarter of the entries each.
        for i in 0..100u32 { cx.insert(items, i, Item { size: (i * 7 % 13) as i64, tag: (i % 4) as u8 }); }
        let below = cx.input(2u8);
        let desc = cx.input(false);
        let kept = cx.filter(items, move |cx, i| i.tag < cx[below]);
        let sorted = cx.sort_by(kept, move |cx, i| { b.set(b.get() + 1); if cx[desc] { -i.size } else { i.size } });
        let made = cx.map(sorted, move |_, i| { m.set(m.get() + 1); i.size * 10 });
        column()
            .child(Button::new(Text::untranslated("Flip")).id(Ids::More).on_click(move |cx| cx[desc] = !cx[desc]))
            .child(Button::new(Text::untranslated("Widen")).id(Ids::Add).on_click(move |cx| cx[below] = 3))
            .child(Button::new(Text::untranslated("One")).id(Ids::Range(9)).on_click(move |cx| { cx.insert(items, 3, Item { size: 1, tag: 0 }); cx.insert(items, 0, Item { size: 2, tag: 0 }); }))
            .child(row().id(Ids::Range(1)).child(text(move |cx| Text::data(format!("{} {}", sorted.keys(cx).len(), cx.iter(made).count())))))
            .into()
    });
    assert_eq!(app.text(Ids::Range(1)), "50 50");
    assert_eq!(by_runs.get(), 50, "the sort's key runs for the kept entries alone");
    assert_eq!(map_runs.get(), 50);
    let (by0, map0) = (by_runs.get(), map_runs.get());
    app.click(Ids::More);
    assert_eq!(by_runs.get() - by0, 50, "a sort choice runs the key for each kept entry");
    assert_eq!(map_runs.get() - map0, 0, "and no map: no entry came or went");
    let (by0, map0) = (by_runs.get(), map_runs.get());
    app.click(Ids::Add);
    assert_eq!(app.text(Ids::Range(1)), "75 75");
    // The filter's input changed: the filter runs for every entry; a
    // projection reading another refolds when that one changes, so the
    // sort's key and the map run for each kept entry (not every entry).
    assert_eq!(by_runs.get() - by0, 75, "a wider filter runs the key for the kept entries, not all");
    assert_eq!(map_runs.get() - map0, 75, "and the map");
    // An edit to two entries: their work alone.
    let (by0, map0) = (by_runs.get(), map_runs.get());
    app.click(Ids::Range(9));
    assert_eq!(by_runs.get() - by0, 2, "an edit runs the key for the entries edited");
    assert_eq!(map_runs.get() - map0, 2);
}

/// An order's changes by place (`Order::splices`), replayed on a copy of
/// its keys, give its keys: for a filter, a sort and a group, through
/// inserts, removals and edits that move entries, a few or many at once.
#[test]
fn splices_replayed_give_the_order() {
    use craft_ui::rx::{Order, Shown, Splice};
    use std::cell::{Cell, RefCell};
    #[derive(Clone, PartialEq, Debug)]
    struct It { rank: u32, kind: u8 }
    let checks = std::rc::Rc::new(Cell::new(0usize));
    let replays = std::rc::Rc::new(Cell::new(0usize));
    let (seen, replayed) = (checks.clone(), replays.clone());
    let mut app = Harness::rx(400.0, 400.0, move |cx| {
        let items = cx.keyed::<u32, It>();
        for k in 0..40u32 { cx.insert(items, k, It { rank: (k * 7) % 13, kind: (k % 3) as u8 }); }
        let open = cx.filter(items, |_, i| i.kind != 0);
        let sorted = cx.sort_by(open, |_, i| i.rank);
        let groups = cx.group_by(items, |_, i| i.kind);
        let orders: Vec<Box<dyn Order<'_, u32> + '_>> = vec![open.order().unwrap(), sorted.order().unwrap(), groups.group(1).order().unwrap()];
        for order in orders {
            let order: &dyn Order<'_, u32> = &**cx.alloc(order);
            let model: &RefCell<Vec<u32>> = cx.alloc(RefCell::new(Vec::new()));
            let since: &Cell<u64> = cx.alloc(Cell::new(0));
            let (seen, replayed) = (seen.clone(), replayed.clone());
            cx.effect(move |cx| order.stamp(cx), move |cx, _| {
                let (ops, now) = order.splices(cx, since.get());
                since.set(now);
                let mut m = model.borrow_mut();
                match ops {
                    Some(ops) => for op in ops { replayed.set(replayed.get() + 1); match op { Splice::Out(i) => { m.remove(i); } Splice::In(i, k) => m.insert(i, k) } },
                    None => *m = order.keys(cx),
                }
                assert_eq!(*m, order.keys(cx));
                assert_eq!(order.len(cx), m.len());
                for (i, k) in m.iter().enumerate() { assert_eq!(order.place(cx, k), Some(i)); }
                assert_eq!(order.keys_at(cx, 3, 9), m[3.min(m.len())..9.min(m.len())]);
                seen.set(seen.get() + 1);
            });
        }
        let step = cx.input(0u64);
        column().child(Button::new(Text::untranslated("Step")).id(Ids::More).on_click(move |cx| {
            cx[step] += 1;
            let mut seed = cx[step].wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
            let mut rand = |n: u64| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed % n };
            // Mostly a few changes; now and then many (built whole).
            let n = if rand(5) == 0 { 30 } else { 1 + rand(3) };
            for _ in 0..n {
                let k = rand(60) as u32;
                match rand(3) {
                    0 => { cx.remove(items, &k); }
                    _ => { cx.insert(items, k, It { rank: rand(13) as u32, kind: rand(3) as u8 }); }
                }
            }
        })).into()
    });
    for _ in 0..200 { app.click(Ids::More); }
    assert!(checks.get() > 300 && replays.get() > 300, "the orders were checked: {}, ops replayed: {}", checks.get(), replays.get());
}
