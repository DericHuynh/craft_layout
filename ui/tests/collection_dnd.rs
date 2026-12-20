//! Drag and drop and loading in collections (`docs/design/COLLECTIONS.md`
//! §8 Phase 6): the drop target model (`collection::dnd`) case by case,
//! the keyboard's order of targets through a flat list and a tree, a
//! reorder's result, the pages of a load (`collection::load`,
//! `Ui::async_items`) and their cancellation, and a listbox dragged by the
//! pointer and the keyboard, its rows running again only where a target
//! flips.

use craft_ui::events::{Key, Modifiers};
use craft_ui::input::{Host, Input};
use craft_ui::prelude::*;
use craft_ui::rx::collection::dnd::{self, DropKey, DropLabel};
use craft_ui::rx::collection::{DropPosition, DropTarget, Flow, Pages, Phase};
use craft_ui::rx::components::{ListSection, Listbox};
use craft_ui::rx::{self, Page};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// A tree's rows as they show, each its key and its depth.
struct Rows(Vec<(&'static str, usize)>);

impl Flow<&'static str> for Rows {
    fn first(&self) -> Option<&'static str> { self.0.first().map(|r| r.0) }
    fn last(&self) -> Option<&'static str> { self.0.last().map(|r| r.0) }
    fn next(&self, key: &&'static str) -> Option<&'static str> { let i = self.0.iter().position(|r| r.0 == *key)?; self.0.get(i + 1).map(|r| r.0) }
    fn prev(&self, key: &&'static str) -> Option<&'static str> { let i = self.0.iter().position(|r| r.0 == *key)?; self.0.get(i.checked_sub(1)?).map(|r| r.0) }
    fn depth(&self, key: &&'static str) -> usize { self.0.iter().find(|r| r.0 == *key).map_or(0, |r| r.1) }
    fn parent(&self, key: &&'static str) -> Option<&'static str> {
        let i = self.0.iter().position(|r| r.0 == *key)?;
        let d = self.0[i].1;
        self.0[..i].iter().rev().find(|r| r.1 + 1 == d).map(|r| r.0)
    }
}

fn walk<K: Clone + PartialEq>(flow: &dyn Flow<K>, forward: bool, valid: &dyn Fn(&DropTarget<K>) -> bool) -> Vec<DropTarget<K>> {
    let mut out = Vec::new();
    let mut at = None;
    while let Some(t) = dnd::next_valid(flow, at.as_ref(), forward, valid, false) {
        out.push(t.clone());
        at = Some(t);
    }
    out
}

use DropTarget as T;

/// React Aria's `DropTargetKeyboardNavigation`: the root, then each
/// item's "before" and "on", and "after" the last item; with nothing
/// selected as "on" targets, the places between alone; backward, the same
/// targets the other way.
#[test]
fn a_flat_lists_targets_in_keyboard_order() {
    let flow = dnd::Flat(&["a", "b", "c"][..]);
    let all = |_: &T<&str>| true;
    assert_eq!(walk(&flow, true, &all), [T::Root, T::before("a"), T::on("a"), T::before("b"), T::on("b"), T::before("c"), T::on("c"), T::after("c")]);
    let mut back = walk(&flow, false, &all);
    back.reverse();
    assert_eq!(back, walk(&flow, true, &all));
    let between = |t: &T<&str>| t.is_between();
    assert_eq!(walk(&flow, true, &between), [T::before("a"), T::before("b"), T::before("c"), T::after("c")]);
}

/// React Aria's tree keyboard navigation: into an open folder after "on"
/// it, "after" a folder's last child where the depth drops, and "after"
/// each ancestor that closes there.
#[test]
fn a_trees_targets_climb_out_of_folders() {
    let tree = Rows(vec![("A", 0), ("A1", 1), ("A1a", 2), ("A2", 1), ("B", 0)]);
    let all = |_: &T<&str>| true;
    let forward = walk(&tree, true, &all);
    assert_eq!(forward, [
        T::Root,
        T::before("A"), T::on("A"),
        T::before("A1"), T::on("A1"),
        T::before("A1a"), T::on("A1a"), T::after("A1a"),
        T::before("A2"), T::on("A2"), T::after("A2"),
        T::before("B"), T::on("B"), T::after("B"),
    ]);
    let mut back = walk(&tree, false, &all);
    back.reverse();
    assert_eq!(back, forward, "Shift goes back through the same targets");
}

/// Labels as React Aria's drop indicators read.
#[test]
fn targets_are_named_by_the_items_beside_them() {
    let flow = dnd::Flat(&["a", "b"][..]);
    assert_eq!(dnd::label(&flow, &T::Root), DropLabel::Root);
    assert_eq!(dnd::label(&flow, &T::before("a")), DropLabel::Before("a"));
    assert_eq!(dnd::label(&flow, &T::before("b")), DropLabel::Between("a", "b"));
    assert_eq!(dnd::label(&flow, &T::after("a")), DropLabel::Between("a", "b"));
    assert_eq!(dnd::label(&flow, &T::after("b")), DropLabel::After("b"));
    assert_eq!(dnd::label(&flow, &T::on("b")), DropLabel::On("b"));
}

/// The default target as a keyboard drag starts: before the first
/// selected when it is focused, else after the last selected; after the
/// focused one with none; on it when between is refused.
#[test]
fn a_keyboard_drag_starts_beside_what_it_carries() {
    let flow = dnd::Flat(&["a", "b", "c", "d"][..]);
    let all = |_: &T<&str>| true;
    assert_eq!(dnd::default_target(&flow, Some(&"b"), &["b", "c"], &all), Some(T::before("b")));
    assert_eq!(dnd::default_target(&flow, Some(&"c"), &["b", "c"], &all), Some(T::after("c")));
    assert_eq!(dnd::default_target(&flow, Some(&"a"), &[], &all), Some(T::after("a")));
    let on_only = |t: &T<&str>| t.position() == Some(DropPosition::On);
    assert_eq!(dnd::default_target(&flow, Some(&"a"), &[], &on_only), Some(T::on("a")));
}

/// The keys of a keyboard drag: arrows round past the ends, Home and End,
/// pages, Enter and Escape, Tab out.
#[test]
fn keys_move_the_target_drop_and_cancel() {
    let flow = dnd::Flat(&["a", "b", "c"][..]);
    let between = |t: &T<&str>| t.is_between();
    let key = |at: T<&'static str>, k: Key| dnd::drop_key(&flow, Some(&at), k, Modifiers::default(), craft_ui::a11y::Orientation::Vertical, false, &between);
    assert_eq!(key(T::before("a"), Key::Down), DropKey::Target(T::before("b")));
    assert_eq!(key(T::after("c"), Key::Down), DropKey::Target(T::before("a")), "round past the end");
    assert_eq!(key(T::before("a"), Key::Up), DropKey::Target(T::after("c")), "and back");
    assert_eq!(key(T::before("b"), Key::End), DropKey::Target(T::after("c")));
    assert_eq!(key(T::before("b"), Key::Home), DropKey::Target(T::before("a")));
    assert_eq!(key(T::before("b"), Key::Enter), DropKey::Drop);
    assert_eq!(key(T::before("b"), Key::Escape), DropKey::Cancel);
    assert_eq!(key(T::before("b"), Key::Tab), DropKey::Leave { forward: true });
    assert_eq!(key(T::before("b"), Key::Char('x')), DropKey::Ignore);
}

/// Under the pointer: on a row's middle, before or after it near its
/// edges, halves when "on" is refused, the ends past the rows, the root
/// with none.
#[test]
fn the_target_under_the_pointer() {
    let rows = [("a", 0.0, 20.0), ("b", 20.0, 20.0)];
    let all = |_: &T<&str>| true;
    assert_eq!(dnd::target_at(&rows, 10.0, &all), T::on("a"));
    assert_eq!(dnd::target_at(&rows, 2.0, &all), T::before("a"));
    assert_eq!(dnd::target_at(&rows, 18.0, &all), T::after("a"));
    assert_eq!(dnd::target_at(&rows, 21.0, &all), T::before("b"));
    assert_eq!(dnd::target_at(&rows, 50.0, &all), T::after("b"));
    assert_eq!(dnd::target_at(&rows, -5.0, &all), T::before("a"));
    let between = |t: &T<&str>| t.is_between();
    assert_eq!(dnd::target_at(&rows, 8.0, &between), T::before("a"));
    assert_eq!(dnd::target_at(&rows, 12.0, &between), T::after("a"));
    assert_eq!(dnd::target_at::<&str>(&[], 5.0, &all), T::Root);
}

/// A reorder takes the items out and puts them back together where the
/// target is, beside the nearest item not moving when the target is one
/// of them.
#[test]
fn a_reorder_moves_the_items_together() {
    let order = [1, 2, 3, 4, 5];
    assert_eq!(dnd::reorder(&order, &[1], &T::after(3)), [2, 3, 1, 4, 5]);
    assert_eq!(dnd::reorder(&order, &[4, 2], &T::before(1)), [2, 4, 1, 3, 5]);
    assert_eq!(dnd::reorder(&order, &[2, 3], &T::after(3)), [1, 2, 3, 4, 5], "beside itself it stays");
    assert_eq!(dnd::reorder(&order, &[5], &T::Root), [1, 2, 3, 4, 5]);
    assert_eq!(dnd::reorder(&order, &[1], &T::Root), [2, 3, 4, 5, 1]);
    assert_eq!(dnd::reorder(&order, &[3], &T::on(1)), order, "a drop on an item is no reorder");
}

/// What the modifiers ask of a drop, as each platform takes them.
#[test]
fn modifiers_choose_the_operation() {
    use craft_ui::rx::collection::{DropOperation as Op, Operations};
    let m = |alt, control, shift, platform| Modifiers { alt, control, shift, platform };
    assert_eq!(dnd::choose_operation(Operations::ALL, m(false, false, false, false), true, None), Op::Move);
    assert_eq!(dnd::choose_operation(Operations::ALL, m(true, false, false, false), true, None), Op::Copy);
    assert_eq!(dnd::choose_operation(Operations::ALL, m(false, true, false, false), false, None), Op::Copy);
    assert_eq!(dnd::choose_operation(Operations::of(&[Op::Copy]), m(false, false, false, false), true, None), Op::Copy);
    assert_eq!(dnd::choose_operation(Operations::of(&[Op::Copy]), m(false, false, false, false), true, Some(Op::Move)), Op::Cancel, "a target preferring what the source refuses takes nothing");
}

/// Pages in order: one load at a time, a cursor asked for once, an answer
/// for an older query refused.
#[test]
fn pages_land_in_order_and_a_new_query_refuses_the_old() {
    let mut pages: Pages<u32> = Pages::new();
    let first = pages.start();
    assert_eq!(pages.phase(), Phase::Loading);
    assert!(pages.more().is_none(), "nothing more while the first loads");
    assert!(pages.land(&first, Some(10)));
    assert!(pages.has_more());
    let second = pages.more().expect("the page after 10");
    assert!(pages.more().is_none(), "asked for once");
    assert_eq!(pages.phase(), Phase::LoadingMore);
    // The query changes while it loads.
    pages.cancel();
    let fresh = pages.start();
    assert!(!pages.land(&second, Some(20)), "the old query's page is refused");
    assert!(pages.land(&fresh, None));
    assert!(!pages.has_more());
    assert!(pages.more().is_none(), "the last page landed");
}

/// `Ui::async_items` on the harness's clock: the first page, the next on
/// asking, and a new query cancelling the load in flight, whose answer
/// never shows.
#[test]
fn async_items_load_by_the_clock_and_cancel() {
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    enum Ids { Next, Query }
    impl Names<kind::Id> for Ids {}
    let shown: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let seen = shown.clone();
    let mut app = Harness::rx(300.0, 200.0, move |cx| {
        let query = cx.input(String::from("a"));
        let items = cx.async_items(move |cx| cx[query].clone(), |q: String, cursor: Option<u32>| async move {
            let from = cursor.unwrap_or(0);
            // The second query answers sooner than the first.
            craft_ui::tasks::sleep(if q == "a" { 300.0 } else { 100.0 }).await;
            let items: Vec<String> = (from..from + 3).map(|i| format!("{q}{i}")).collect();
            if from >= 3 { Page::last(items) } else { Page::more(items, from + 3) }
        });
        let seen = seen.clone();
        rx::column()
            .child(rx::div().id(Ids::Next).size_8().on(rx::Click, move |cx, _| items.load_more(cx)))
            .child(rx::div().id(Ids::Query).size_8().on(rx::Click, move |cx, _| cx[query] = String::from("b")))
            .child(rx::text(move |cx| { *seen.borrow_mut() = items.get(cx).clone(); Text::data(format!("{} {}", items.is_loading(cx), items.loads(cx))) }))
            .into()
    });
    assert!(shown.borrow().is_empty());
    app.advance(300.0);
    assert_eq!(*shown.borrow(), ["a0", "a1", "a2"]);
    app.click(Ids::Next);
    app.click(Ids::Next);
    app.advance(300.0);
    assert_eq!(*shown.borrow(), ["a0", "a1", "a2", "a3", "a4", "a5"], "one page for one cursor");
    app.click(Ids::Next);
    app.advance(300.0);
    assert_eq!(shown.borrow().len(), 6, "no page after the last");
    // A new query while the old one's page would still load.
    app.click(Ids::Query);
    app.advance(100.0);
    assert_eq!(*shown.borrow(), ["b0", "b1", "b2"]);
    app.advance(500.0);
    assert_eq!(*shown.borrow(), ["b0", "b1", "b2"], "nothing of the old query lands");
    assert_eq!(app.texts().last().map(String::as_str), Some("false 3"));
}

const NAMES: [&str; 5] = ["Cat", "Dog", "Kangaroo", "Panda", "Snake"];

/// A listbox of animals its user reorders, the order shown under it; with
/// `on_items` drops on items count, and each row's content counts how
/// often its rule runs.
fn animals(runs: Rc<Vec<Cell<u32>>>, drops: Rc<Cell<u32>>) -> Harness {
    Harness::rx(300.0, 400.0, move |cx| {
        let order = cx.input(vec![0usize, 1, 2, 3, 4]);
        let picked = cx.input(craft_ui::rx::collection::Picked::<usize>::none());
        let runs = runs.clone();
        let drops = drops.clone();
        rx::column()
            .child(Listbox::labeled(|_, i: &usize| Text::data(NAMES[*i]))
                .sections(move |cx| vec![ListSection::new(cx[order].clone())])
                .selection(picked)
                .option(move |row| {
                    let states = row.states();
                    let runs = runs.clone();
                    let k = row.key;
                    rx::text(move |cx| { runs[k].set(runs[k].get() + 1); Text::data(format!("{}{}", NAMES[k], if states.is_drop_target(cx) { " *" } else { "" })) }).into()
                })
                .on_reorder(move |cx, e| { let next = e.apply(&cx[order]); cx[order] = next; })
                .on_item_drop(move |_, _| drops.set(drops.get() + 1)))
            .child(rx::text(move |cx| Text::data(cx[order].iter().map(|i| NAMES[*i]).collect::<Vec<_>>().join(", "))))
            .into()
    })
}

fn send(app: &mut Harness, line: &str) { app.send(Input::parse(line).unwrap()).unwrap(); }

fn focused(app: &Harness) -> String { app.accessibility().into_iter().find(|n| n.focused).map(|n| n.name).unwrap_or_default() }

fn order(app: &Harness) -> String { app.texts().last().cloned().unwrap_or_default() }

/// RA ListBox drag and drop: dragging an option by the pointer to
/// another's edge reorders; on its middle it drops on it.
#[test]
fn a_listbox_reorders_by_the_pointer() {
    let drops = Rc::new(Cell::new(0));
    let mut app = animals(Rc::new((0..5).map(|_| Cell::new(0)).collect()), drops.clone());
    send(&mut app, "drag:Cat -> Kangaroo @bottom");
    assert_eq!(order(&app), "Dog, Kangaroo, Cat, Panda, Snake");
    send(&mut app, "drag:Snake -> Dog @top");
    assert_eq!(order(&app), "Snake, Dog, Kangaroo, Cat, Panda");
    send(&mut app, "drag:Panda -> Dog");
    assert_eq!(drops.get(), 1, "on an item's middle it drops on it");
    assert_eq!(order(&app), "Snake, Dog, Kangaroo, Cat, Panda");
    assert!(!app.accessibility().iter().any(|n| n.role_description == "drop indicator"), "no indicator once it is over");
}

#[test]
fn a_rtl_grid_draws_its_insertion_marker_at_the_target_edge() {
    use craft_ui::rx::{components::GridList, drag::DragAndDrop};
    use craft_ui::style::{Dir, LayoutDefaults, layout_defaults};

    let inserted = Rc::new(RefCell::new(Vec::new()));
    let received = inserted.clone();
    let mut app = Harness::rx(480.0, 220.0, move |_| {
        let source = Listbox::new().items(["Cat"]).drag_and_drop(DragAndDrop::new().draggable(|_, _| true));
        let grid = GridList::new().items(vec!["Dog", "Kangaroo"]).grid_layout(2).rtl(true)
            .drag_and_drop(DragAndDrop::new().on_insert(move |_, event| received.borrow_mut().push(event.target.clone())));
        let content: rx::View<'_> = rx::column().gap_4().child(source).child(grid).into();
        let layout = LayoutDefaults { dir: Dir::Rtl, dir_auto: false, ..layout_defaults() };
        craft_ui::env::provide(craft_ui::env::Layout, layout, move |_| content)
    });
    let dog = app.bounds(Role::Row.labeled("Dog"));
    let kangaroo = app.bounds(Role::Row.labeled("Kangaroo"));
    assert!(kangaroo.center().0 < dog.center().0);
    let indicator = Role::Button.labeled("Insert between Dog and Kangaroo");
    for (drag, edge) in [
        ("drag-hold:@Cat -> @Kangaroo @right", kangaroo.right()),
        ("drag-hold:@Cat -> @Dog @left", dog.x),
    ] {
        send(&mut app, drag);
        let marker = app.bounds(indicator);
        assert!((marker.center().0 - edge).abs() <= 1.0, "{marker:?} at {edge}");
        assert_eq!(marker.width, 2.0);
        assert!(marker.height >= dog.height - 1.0);
        send(&mut app, "release");
        assert!(!app.exists(indicator));
    }
    assert_eq!(*inserted.borrow(), [DropTarget::before("Kangaroo"), DropTarget::after("Dog")]);
}

/// RA ListBox keyboard drag and drop: Enter starts (announced), the
/// target is an indicator that takes focus, named by the options beside
/// it; the arrows go through the targets; Enter drops (announced), focus
/// back on the item moved; Escape cancels.
#[test]
fn a_listbox_reorders_from_the_keyboard() {
    let mut app = animals(Rc::new((0..5).map(|_| Cell::new(0)).collect()), Rc::new(Cell::new(0)));
    app.click("Cat");
    send(&mut app, "key:Enter");
    assert!(app.announcements().iter().any(|a| a.starts_with("Started dragging.")));
    assert_eq!(focused(&app), "Insert before Cat");
    send(&mut app, "key:Down");
    assert_eq!(focused(&app), "Insert between Cat and Dog", "not on Cat: it is what is dragged");
    send(&mut app, "key:Down");
    assert_eq!(focused(&app), "Drop on Dog", "on is a target: its items take drops");
    send(&mut app, "key:Down");
    assert_eq!(focused(&app), "Insert between Dog and Kangaroo");
    send(&mut app, "key:Enter");
    assert_eq!(order(&app), "Dog, Cat, Kangaroo, Panda, Snake");
    assert!(app.announcements().iter().any(|a| a.starts_with("Drop complete.")));
    assert_eq!(focused(&app), "Cat");
    // Escape puts it back.
    send(&mut app, "key:Enter");
    assert_eq!(focused(&app), "Insert between Dog and Cat");
    send(&mut app, "key:Up");
    assert_eq!(focused(&app), "Drop on Dog");
    send(&mut app, "key:Escape");
    assert_eq!(order(&app), "Dog, Cat, Kangaroo, Panda, Snake");
    assert!(app.announcements().iter().any(|a| a.starts_with("Drop canceled.")));
    assert_eq!(focused(&app), "Cat");
}

/// A target moving over the rows runs again only the rows whose answer
/// flips: from on one option to on the next, two rows' rules run.
#[test]
fn dragging_over_rows_reruns_only_those_whose_indicator_flips() {
    let runs: Rc<Vec<Cell<u32>>> = Rc::new((0..5).map(|_| Cell::new(0)).collect());
    let mut app = animals(runs.clone(), Rc::new(Cell::new(0)));
    app.click("Cat");
    send(&mut app, "key:Enter");
    send(&mut app, "key:Down");
    send(&mut app, "key:Down");
    assert_eq!(focused(&app), "Drop on Dog");
    let counts = |runs: &Vec<Cell<u32>>| runs.iter().map(Cell::get).collect::<Vec<_>>();
    let before = counts(&runs);
    // From on Dog, between, then on Kangaroo.
    send(&mut app, "key:Down");
    send(&mut app, "key:Down");
    assert_eq!(focused(&app), "Drop on Kangaroo");
    let after = counts(&runs);
    let ran: Vec<usize> = (0..5).filter(|&i| after[i] != before[i]).collect();
    assert_eq!(ran, [1, 2], "Dog's row and Kangaroo's, no other");
    send(&mut app, "key:Escape");
}


/// Two listboxes keyed alike: each can drop into the other.
fn two_lists(log: Rc<RefCell<Vec<String>>>) -> Harness {
    Harness::rx(400.0, 400.0, move |cx| {
        let left = cx.input(vec![0usize, 1, 2]);
        let right = cx.input(vec![3usize, 4]);
        fn list<'b>(mine: rx::Input<'b, Vec<usize>>, log: Rc<RefCell<Vec<String>>>) -> Listbox<'b, usize> {
            let (l1, l2) = (log.clone(), log.clone());
            Listbox::labeled(|_, i: &usize| Text::data(NAMES[*i]))
                .sections(move |cx| vec![ListSection::new(cx[mine].clone())])
                .on_reorder(move |cx, e| { let next = e.apply(&cx[mine]); cx[mine] = next; })
                .on_insert(move |cx, e| {
                    l1.borrow_mut().push(format!("insert {:?} {:?}", e.items.texts, e.target));
                    let mut next: Vec<usize> = cx[mine].iter().copied().filter(|k| !e.items.keys.contains(k)).collect();
                    let at = e.target.key().and_then(|k| next.iter().position(|x| x == k)).map_or(next.len(), |i| if e.target.position() == Some(DropPosition::After) { i + 1 } else { i });
                    for (n, k) in e.items.keys.iter().enumerate() { next.insert(at + n, *k); }
                    cx[mine] = next;
                })
                .on_drag_end(move |cx, e| {
                    l2.borrow_mut().push(format!("end {:?} {}", e.operation, e.internal));
                    if !e.internal && e.operation == craft_ui::rx::collection::DropOperation::Move {
                        let next: Vec<usize> = cx[mine].iter().copied().filter(|k| !e.keys.contains(k)).collect();
                        cx[mine] = next;
                    }
                })
        }
        let a = list(left, log.clone());
        let b = list(right, log.clone());
        rx::column()
            .child(a)
            .child(b)
            .child(rx::text(move |cx| Text::data(format!("{} | {}",
                cx[left].iter().map(|i| NAMES[*i]).collect::<Vec<_>>().join(", "),
                cx[right].iter().map(|i| NAMES[*i]).collect::<Vec<_>>().join(", ")))))
            .into()
    })
}

/// RA ListBox "drag between two lists": the pointer drops an option
/// between the other list's; it inserts there, and the list it left
/// hears the drag ended in a move elsewhere.
#[test]
fn a_drag_between_two_lists_inserts_and_ends_in_a_move() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut app = two_lists(log.clone());
    send(&mut app, "drag:Cat -> Panda @bottom");
    assert_eq!(order(&app), "Dog, Kangaroo | Panda, Cat, Snake");
    assert!(log.borrow().iter().any(|l| l.starts_with("insert [\"Cat\"]")), "{:?}", log.borrow());
    assert!(log.borrow().iter().any(|l| l == "end Move false"), "{:?}", log.borrow());
}

#[test]
fn canceling_a_pointer_drag_finishes_without_dropping() {
    for touch in [false, true] {
        let log = Rc::new(RefCell::new(Vec::new()));
        let mut app = two_lists(log.clone());
        if touch {
            send(&mut app, "touch-hold:Cat");
            app.advance(craft_ui::events::LONG_PRESS_MS + 50.0);
            send(&mut app, "touch-move:Panda");
        } else {
            send(&mut app, "drag-hold:Cat -> Panda @bottom");
        }
        assert!(rx::drag::dragging());
        send(&mut app, "cancel");
        assert!(!rx::drag::dragging());
        assert_eq!(&*log.borrow(), &["end Cancel false"]);
        assert_eq!(order(&app), "Cat, Dog, Kangaroo | Panda, Snake");

        send(&mut app, "drag:Cat -> Panda @bottom");
        assert_eq!(order(&app), "Dog, Kangaroo | Panda, Cat, Snake");
    }
}

/// RA DropTarget keyboard navigation between collections: during a
/// keyboard drag Tab goes to the next collection's targets.
#[test]
fn tab_carries_a_keyboard_drag_to_the_next_list() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut app = two_lists(log.clone());
    app.click("Dog");
    send(&mut app, "key:Enter");
    assert_eq!(focused(&app), "Insert between Dog and Kangaroo", "after it: it is not the first it carries");
    send(&mut app, "key:Tab");
    assert!(focused(&app).contains("Panda"), "{}", focused(&app));
    send(&mut app, "key:Enter");
    assert!(order(&app).starts_with("Cat, Kangaroo |"), "{}", order(&app));
    assert!(order(&app).contains("Dog"));
    assert!(app.announcements().iter().any(|a| a.starts_with("Drop complete.")));
}

/// RA useDrop with files: files from the desktop dropped on an option
/// reach `on_item_drop` with their paths; on the collection's empty space
/// `on_root_drop`.
#[test]
fn files_dropped_reach_items_and_the_root() {
    let got: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let g = got.clone();
    let mut app = Harness::rx(300.0, 400.0, move |_| {
        let (g1, g2) = (g.clone(), g.clone());
        rx::column().child(rx::div().h(px(300.0)).child(Listbox::labeled(|_, i: &usize| Text::data(NAMES[*i]))
            .id(Ids::Subject).h(px(300.0))
            .sections(|_| vec![ListSection::new(vec![0usize, 1])])
            .drag_and_drop(rx::drag::DragAndDrop::new().accept_files()
                .on_item_drop(move |_, e| g1.borrow_mut().push(format!("{} {:?}", NAMES[e.key], e.items.files)))
                .on_root_drop(move |_, e| g2.borrow_mut().push(format!("root {:?}", e.items.files))))))
            .into()
    });
    send(&mut app, "drop-on:/a.txt|/b.txt -> Dog");
    assert_eq!(*got.borrow(), ["Dog [\"/a.txt\", \"/b.txt\"]"]);
    send(&mut app, "drop-on:/c.txt -> #Ids::Subject @bottom");
    assert_eq!(got.borrow().last().map(String::as_str), Some("root [\"/c.txt\"]"));
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Subject }
impl Names<kind::Id> for Ids {}

/// RA touch drag: a long press picks an option up, the finger moves it.
#[test]
fn a_long_press_drags_by_touch() {
    let mut app = animals(Rc::new((0..5).map(|_| Cell::new(0)).collect()), Rc::new(Cell::new(0)));
    send(&mut app, "long-press-drag:Dog -> Panda @bottom");
    assert_eq!(order(&app), "Cat, Kangaroo, Panda, Dog, Snake");
}

/// A tree whose items move into folders: the pointer on a folder's middle
/// moves into it (`on_move` with `On`); held over a closed folder it
/// opens; a lazy folder asks for its children and shows busy until they come.
#[test]
fn a_tree_moves_into_folders_and_loads_lazy_children() {
    use craft_ui::rx::components::{Tree, TreeItem};
    use std::collections::BTreeSet;
    let moves: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let m = moves.clone();
    let mut app = Harness::rx(300.0, 500.0, move |cx| {
        let selected = cx.input(None::<String>);
        let open = cx.input(BTreeSet::<String>::new());
        let more = cx.input(None::<Vec<String>>);
        let waiting = cx.input(false);
        let m = m.clone();
        let item = |s: &str| TreeItem::new(s.to_string(), Text::data(s.to_string()));
        rx::column().child(rx::div().h(px(400.0)).child(Tree::new(selected, move |cx| {
            let mut lazy = item("Remote").lazy();
            if let Some(kids) = &cx[more] { lazy = lazy.children(kids.iter().map(|k| item(k))); }
            vec![item("Docs").child(item("a.txt")), item("b.txt"), lazy]
        })
            .label(Text::untranslated("Files"))
            .expanded(open)
            .loading(move |cx, k| k == "Remote" && cx[waiting])
            .on_expand(move |cx, k| if k == "Remote" && cx[more].is_none() {
                cx[waiting] = true;
                cx.task(async move { craft_ui::tasks::sleep(200.0).await }, move |cx, _| { cx[more] = Some(vec![String::from("c.txt")]); cx[waiting] = false; });
            })
            .on_move(move |_, e| m.borrow_mut().push(format!("{:?} {:?}", e.keys, e.target)))))
            .into()
    });
    send(&mut app, "drag:b.txt -> Docs");
    assert_eq!(moves.borrow().last().map(String::as_str), Some("[\"b.txt\"] Item(\"Docs\", On)"));
    // Held over a closed folder, it opens.
    send(&mut app, "drag-hold:b.txt -> Docs");
    assert!(!app.texts().iter().any(|t| t == "a.txt"));
    app.advance(900.0);
    assert!(app.texts().iter().any(|t| t == "a.txt"), "the folder opened under the drag");
    send(&mut app, "release");
    // A lazy folder loads its children.
    app.click("Remote");
    send(&mut app, "key:Right");
    assert!(app.accessibility().iter().any(|n| n.name == "Remote" && n.busy), "busy while its children load");
    app.advance(250.0);
    assert!(app.texts().iter().any(|t| t == "c.txt"));
    assert!(!app.accessibility().iter().any(|n| n.name == "Remote" && n.busy));
}

/// RA Table drag and drop: rows reorder by the pointer.
#[test]
fn a_table_reorders_its_rows() {
    use craft_ui::rx::components::Table;
    let mut app = Harness::rx(400.0, 400.0, |cx| {
        // Keyed by place, each place's animal.
        let rows = cx.keyed::<usize, usize>();
        for k in 0..5 { cx.insert(rows, k, k); }
        let order = cx.input(vec![0usize, 1, 2, 3, 4]);
        rx::column()
            .child(Table::new(rows)
                .column(|c| c.text(Text::untranslated("Name"), |_, i: &usize| Text::data(NAMES[*i])))
                .on_reorder(move |cx, e| {
                    let places = e.apply(&[0, 1, 2, 3, 4]);
                    let next: Vec<usize> = places.iter().map(|p| cx[order][*p]).collect();
                    for (k, v) in next.iter().enumerate() { cx.insert(rows, k, *v); }
                    cx[order] = next;
                }))
            .child(rx::text(move |cx| Text::data(cx[order].iter().map(|i| NAMES[*i]).collect::<Vec<_>>().join(", "))))
            .into()
    });
    send(&mut app, "drag:Cat -> Panda @bottom");
    assert_eq!(order(&app), "Dog, Kangaroo, Panda, Cat, Snake");
}

/// RA ComboBox async filtering: the field's text is the query; the
/// options shown are the latest query's, busy while loading.
#[test]
fn a_combobox_loads_its_options_for_the_text() {
    use craft_ui::rx::components::Combobox;
    let mut app = Harness::rx(400.0, 400.0, |cx| {
        let text = cx.input(String::new());
        let chosen = cx.input(None::<String>);
        let items = cx.async_items(move |cx| cx[text].clone(), |q: String, _: Option<u32>| async move {
            craft_ui::tasks::sleep(100.0).await;
            Page::last(["Red", "Green", "Blue"].iter().filter(|s| s.to_lowercase().contains(&q.to_lowercase())).map(|s| s.to_string()).collect())
        });
        rx::column().child(Combobox::labeled(chosen, |_, s: &String| Text::data(s.clone())).id(Ids::Subject).text(text).load(items)
            .accessibility_label(Text::untranslated("Colour"))).into()
    });
    app.advance(150.0);
    app.click(Ids::Subject);
    app.type_text("e");
    app.advance(150.0);
    let names = |app: &Harness| app.accessibility().into_iter().filter(|n| n.role == craft_ui::a11y::Role::Option).map(|n| n.name).collect::<Vec<_>>();
    assert_eq!(names(&app), ["Red", "Green", "Blue"]);
    app.type_text("e");
    app.advance(150.0);
    assert_eq!(names(&app), ["Green"]);
}

/// RA ListBox async loading: while it loads, a loading row (an option the
/// arrows pass over) and `aria-busy`; focus taken while it was empty lands
/// on the first option when they come.
#[test]
fn a_loading_listbox_says_so_and_focus_lands_on_what_comes() {
    let mut app = Harness::rx(300.0, 300.0, |cx| {
        let items = cx.async_items(|_| (), |_: (), _: Option<u8>| async move {
            craft_ui::tasks::sleep(300.0).await;
            Page::last(vec![0usize, 1, 2])
        });
        rx::column().child(Listbox::labeled(|_, i: &usize| Text::data(NAMES[*i])).id(Ids::Subject).load(items)
            .label(Text::untranslated("Animals"))).into()
    });
    let all = app.accessibility();
    assert!(all.iter().any(|n| n.name == "Loading more…"), "a loading row");
    assert!(all.iter().any(|n| n.role == craft_ui::a11y::Role::Listbox && n.busy), "busy while it loads");
    send(&mut app, "key:Tab");
    app.advance(350.0);
    let all = app.accessibility();
    assert!(!all.iter().any(|n| n.name == "Loading more…"));
    assert!(!all.iter().any(|n| n.role == craft_ui::a11y::Role::Listbox && n.busy));
    let focused = all.iter().find(|n| n.focused).unwrap();
    let active = focused.active_descendant.and_then(|id| all.iter().find(|n| n.id == id)).unwrap_or(focused);
    assert_eq!(active.name, "Cat", "focus lands on the first that came");
}
