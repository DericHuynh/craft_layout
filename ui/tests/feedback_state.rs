//! The developer-feedback workbook's "State, identity and async" rows
//! (sheet rows 17 to 29), each its row's "Suggested test" run headlessly;
//! rows 22 and 24 are in `developer_feedback.rs`. `FEEDBACK.md` lists
//! every row.
#![allow(deprecated)] // English written in place (`Text::fixed`): a test or example.

use craft_ui::rx::components::{Button, DropdownMenu};
use craft_ui::prelude::*;
use craft_ui::rx::components::TextInput;
use craft_ui::rx::{self, button};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
enum Ids { Mute, Indicator, Row(u32), Remove(u32), Archive(u32), Panel, Open, Close, Field(u32), Count(u32), Badge(u32), Save, Status, Run, Result, Menu, Item, Field0 }
impl Names<kind::Id> for Ids {}

/// Sheet row 17, "Handle a simple local edit in ordinary Rust": mute is a
/// cell written in the click handler; the indicator reads it. No message
/// or event type.
#[test]
fn row17_mute_and_its_indicator_without_an_event_type() {
    let mut app = Harness::rx(300.0, 200.0, |cx| {
        let muted = cx.input(false);
        row().gap_2()
            .child(Button::new(Text::fixed("Mute")).id(Ids::Mute).selected(move |cx| cx[muted]).on_click(move |cx| cx[muted] = !cx[muted]))
            .child(text(move |cx| Text::data(String::from(if cx[muted] { "Muted" } else { "Sound on" }))).id(Ids::Indicator))
            .into()
    });
    assert_eq!(app.text(Ids::Indicator), "Sound on");
    app.click(Ids::Mute);
    assert_eq!(app.text(Ids::Indicator), "Muted");
    app.click(Ids::Mute);
    assert_eq!(app.text(Ids::Indicator), "Sound on");
}

/// A row component: what it shows, and what its button does, both given.
fn task_row<'b>(id: u32, title: &str, action: &'static str, act: impl Fn(&mut Ui<'b>) + 'b, key: Ids) -> View<'b> {
    rx::row().id(Ids::Row(id)).gap_2().child(label(Text::data(title))).child(Button::new(Text::data(action)).id(key).on_click(act)).into()
}

/// Sheet row 18, "Scale explicit messages across components": a row's
/// action runs from its button to the model in one handler you can read
/// end to end, and the row is a function reused by two lists with
/// different actions.
#[test]
fn row18_a_row_action_traced_end_to_end_and_the_row_reused() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let l = log.clone();
    let mut app = Harness::rx(500.0, 400.0, move |cx| {
        let open = cx.input(vec![(1u32, String::from("Write report")), (2, String::from("Call Ada")), (3, String::from("Book room"))]);
        let done = cx.input(Vec::<(u32, String)>::new());
        let l = l.clone();
        cx.effect(move |cx| (cx[open].len(), cx[done].len()), move |_, n| l.borrow_mut().push(n));
        column()
            .child(for_each(move |cx| cx[open].clone()).key(|t: &(u32, String)| t.0).row(move |row| {
                let (id, title) = row.cx.ctx()[row.item].clone();
                task_row(id, &title, "Done", move |cx| {
                    let cx = cx.ctx();
                    let i = cx[open].iter().position(|t| t.0 == id).expect("the row's task");
                    let task = cx[open].remove(i);
                    cx[done].push(task);
                }, Ids::Remove(id))
            }))
            .child(for_each(move |cx| cx[done].clone()).key(|t: &(u32, String)| t.0).row(move |row| {
                let (id, title) = row.cx.ctx()[row.item].clone();
                task_row(id, &title, "Reopen", move |cx| {
                    let cx = cx.ctx();
                    let i = cx[done].iter().position(|t| t.0 == id).expect("the row's task");
                    let task = cx[done].remove(i);
                    cx[open].push(task);
                }, Ids::Archive(id))
            }))
            .into()
    });
    app.click(Ids::Remove(2));
    assert!(app.exists(Ids::Archive(2)) && !app.exists(Ids::Remove(2)), "the row moved to the done list");
    assert_eq!(log.borrow().last(), Some(&(2, 1)));
    app.click(Ids::Archive(2));
    assert!(app.exists(Ids::Remove(2)), "the same row component, another action");
    assert_eq!(log.borrow().last(), Some(&(3, 0)));
}

/// Counts drops: a future's lifetime.
struct DropCount(Rc<Cell<u32>>);
impl Drop for DropCount { fn drop(&mut self) { self.0.set(self.0.get() + 1); } }

/// Sheet row 19, "Keep component-local state and task lifetime together":
/// a timeline closed while its next page loads cancels the load; the
/// response goes nowhere.
#[test]
fn row19_closing_a_timeline_cancels_its_page_load() {
    let delivered = Rc::new(Cell::new(0u32));
    let dropped = Rc::new(Cell::new(0u32));
    let shown = HostCell::new(true);
    let (d, x, s) = (delivered.clone(), dropped.clone(), shown.clone());
    let mut app = Harness::rx(400.0, 400.0, move |_| column()
        .child(show(move |cx| s.get(cx)).then(move |Row { cx, .. }| {
            let pages = cx.input(1u32);
            let (d, x) = (d.clone(), x.clone());
            let guard = DropCount(x);
            cx.task(async move { let _guard = guard; craft_ui::tasks::sleep(500.0).await; 2u32 }, move |cx, page| {
                d.set(d.get() + 1);
                cx.ctx()[pages] = page;
            });
            column().id(Ids::Panel).child(text(move |cx| Text::data(format!("{} pages", cx[pages])))).into()
        }))
        .into());
    app.advance(200.0);
    assert!(app.exists(Ids::Panel));
    shown.set(false);
    app.frame();
    assert_eq!(dropped.get(), 1, "closing the timeline dropped its load");
    app.advance(1000.0);
    assert_eq!(delivered.get(), 0, "the response went nowhere");
}

/// Sheet row 20, "Preserve row identity while its fields change": a row
/// edited so that the sort moves it keeps its value, focus and local state.
#[test]
fn row20_a_row_edited_into_another_sort_position_keeps_its_identity() {
    let names = Rc::new(RefCell::new(Vec::new()));
    let mirror = names.clone();
    let mut app = Harness::rx(400.0, 400.0, move |cx| {
        let records: Vec<&Input<'static, String>> = ["Bea", "Cy", "Dee"].iter().map(|n| cx.input(String::from(*n))).collect();
        let records: &[&Input<'static, String>] = cx.alloc(records);
        cx.effect(move |cx| records.iter().map(|r| cx[*r].clone()).collect::<Vec<_>>(), move |_, now| *mirror.borrow_mut() = now);
        // Sorted by name: the order follows the edits.
        let order = move |cx: &Ctx| { let mut ids: Vec<u32> = (0..3).collect(); ids.sort_by(|a, b| cx[records[*a as usize]].cmp(&cx[records[*b as usize]])); ids };
        column().child(for_each(order).key(|id: &u32| *id).row(move |row| {
            let id = row.cx.ctx()[row.item];
            let opened = row.cx.input(0u32);
            rx::row().id(Ids::Row(id))
                .child(TextInput::new(records[id as usize]).id(Ids::Field(id)))
                .child(Button::new(Text::fixed("+")).id(Ids::Count(id)).label_with(move |cx| Text::data(format!("{}", cx[opened]))).on_click(move |cx| cx.ctx()[opened] += 1))
                .into()
        })).into()
    });
    app.click(Ids::Count(2)).click(Ids::Count(2));
    app.click(Ids::Field(2));
    app.press(Key::Home);
    app.type_text("A");
    assert!(app.bounds(Ids::Row(2)).y < app.bounds(Ids::Row(0)).y, "\"ADee\" sorted to the top");
    app.type_text("l");
    assert_eq!(names.borrow()[2], "AlDee", "focus stayed in the moved row's field");
    assert_eq!(app.text(Ids::Count(2)), "2", "its local state moved with it");
    assert_eq!(names.borrow()[0], "Bea");
}

/// Sheet row 21, "Avoid manual invalidation for sparse changes": one
/// badge of a hundred rows changes; one rule runs, layout does a few rows'
/// worth of work and one row repaints, with no invalidation by hand.
#[test]
fn row21_one_badge_change_costs_one_row() {
    let runs = Rc::new(Cell::new(0u32));
    let r = runs.clone();
    let counts: HostCell<Vec<u32>> = HostCell::new(vec![0; 100]);
    let c = counts.clone();
    let mut app = Harness::rx(400.0, 3000.0, move |cx| {
        let cells: Vec<&Input<'static, u32>> = (0..100).map(|_| cx.input(0u32)).collect();
        let cells: &[&Input<'static, u32>] = cx.alloc(cells);
        let c = c.clone();
        cx.effect(move |cx| c.get(cx), move |cx, now| for (i, n) in now.iter().enumerate() { if cx.ctx()[cells[i]] != *n { cx.ctx()[cells[i]] = *n; } });
        column().children((0..100u32).map(|i| {
            let r = r.clone();
            rx::row().h(px(28.0)).gap_2().child(label(Text::data(&format!("Row {i}"))))
                .child(text(move |cx| Text::data({ r.set(r.get() + 1); format!("{}", cx[cells[i as usize]]) })).id(Ids::Badge(i)))
        })).into()
    });
    app.frame();
    let _ = app.work();
    runs.set(0);
    let mut now = counts.peek();
    now[42] = 7;
    counts.set(now);
    app.frame();
    let work = app.work();
    assert_eq!(app.text(Ids::Badge(42)), "7");
    assert_eq!(runs.get(), 1, "one rule ran: the badge's");
    assert!(work.painted <= 3, "one row repainted (the badge and its row): {work:?}");
    assert!(work.layout <= 40, "layout looked at a few rows, not a hundred: {work:?}");
}

/// A value a worker thread hands back: completed there, awaited here.
struct Reply<T> { slot: Arc<Mutex<(Option<T>, Option<std::task::Waker>)>> }
impl<T> std::future::Future for Reply<T> {
    type Output = T;
    fn poll(self: std::pin::Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> std::task::Poll<T> {
        let mut slot = self.slot.lock().unwrap();
        match slot.0.take() { Some(v) => std::task::Poll::Ready(v), None => { slot.1 = Some(cx.waker().clone()); std::task::Poll::Pending } }
    }
}

/// Runs `work` on its own thread; its result comes back as a future.
fn on_worker<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Reply<T> {
    let slot: Arc<Mutex<(Option<T>, Option<std::task::Waker>)>> = Arc::new(Mutex::new((None, None)));
    let theirs = slot.clone();
    std::thread::spawn(move || {
        let v = work();
        let mut s = theirs.lock().unwrap();
        s.0 = Some(v);
        if let Some(w) = s.1.take() { w.wake(); }
    });
    Reply { slot }
}

/// Sheet row 23, "Keep signal access safe across suspension": an async
/// save in flight while the same field is edited. A task never holds a
/// borrow across its await (it reads cells only in its completion, with
/// `&mut`), so the edit is safe, and the save reports what it saved.
#[test]
fn row23_editing_a_field_while_its_save_is_in_flight_is_safe() {
    let mut app = Harness::rx(400.0, 200.0, |cx| {
        let value = cx.input(String::from("draft"));
        let status = cx.input(String::from("idle"));
        column()
            .child(TextInput::new(value).id(Ids::Field0))
            .child(Button::new(Text::fixed("Save")).id(Ids::Save).on_click(move |cx| {
                let snapshot = cx.ctx()[value].clone();
                cx.ctx()[status] = format!("saving {snapshot}");
                cx.task(async move { craft_ui::tasks::sleep(300.0).await; snapshot }, move |cx, saved| {
                    let now = cx.ctx()[value].clone();
                    cx.ctx()[status] = if saved == now { format!("saved {saved}") } else { format!("saved {saved}; {now} unsaved") };
                });
            }))
            .child(text(move |cx| Text::data(cx[status].clone())).id(Ids::Status))
            .into()
    });
    app.click(Ids::Save);
    assert_eq!(app.text(Ids::Status), "saving draft");
    app.click(Ids::Field0);
    app.press(Key::End);
    app.type_text("!");
    app.advance(400.0);
    assert_eq!(app.text(Ids::Status), "saved draft; draft! unsaved", "the edit during the save was safe and is not lost");
}

/// A calculation's result, provided to the whole tree: a host cell, so it
/// is `'static` and any rule that reads it follows it.
#[derive(Clone)]
struct Answer(HostCell<Option<u64>>);

/// Where the answer is shared: provided at the top of the tree.
struct Shared;
impl env::EnvKey for Shared { type Value = Option<Answer>; fn default() -> Option<Answer> { None } }

/// Sheet row 25, "Share results without threading plumbing through the
/// tree": a calculation started deep in one panel shows in a sibling panel;
/// the cell is provided once at the top, and nothing between passes it.
#[test]
fn row25_a_result_from_deep_in_the_tree_shows_in_a_sibling_panel() {
    fn keypad<'b>(depth: u32) -> View<'b> {
        if depth > 0 { return column().p(px(2.0)).child(keypad(depth - 1)).into(); }
        view(|cx| {
            let out = env::get(cx.ctx(), Shared).expect("provided at the top").0;
            Button::new(Text::fixed("Compute")).id(Ids::Run).on_click(move |cx| {
                let out = out.clone();
                cx.task(async { craft_ui::tasks::sleep(50.0).await; (1..=20u64).product::<u64>() }, move |_, v| out.set(Some(v)));
            }).into()
        })
    }
    let mut app = Harness::rx(600.0, 400.0, |_| env::provide(Shared, Some(Answer(HostCell::new(None))), |_| row()
        .child(column().child(keypad(6)))
        .child(view(|cx| { let out = env::get(cx.ctx(), Shared).expect("provided").0; text(move |cx| Text::data(out.get(cx).map_or(String::from("–"), |v| v.to_string()))).id(Ids::Result).into() }))
        .into()));
    app.click(Ids::Run);
    app.advance(100.0);
    assert_eq!(app.text(Ids::Result), "2432902008176640000");
}

/// Sheet row 26, "Make destruction and late events predictable": a search
/// panel removed while its worker runs; the worker's late completion is
/// dropped, not delivered to the dead panel.
#[test]
fn row26_a_late_completion_after_the_panel_is_removed_is_dropped() {
    let delivered = Rc::new(Cell::new(0u32));
    let shown = HostCell::new(true);
    let (d, s) = (delivered.clone(), shown.clone());
    let gate = Arc::new(Mutex::new(false));
    let g = gate.clone();
    let mut app = Harness::rx(400.0, 300.0, move |_| column().child(show(move |cx| s.get(cx)).then(move |Row { cx, .. }| {
        let hits = cx.input(0u32);
        let (d, g) = (d.clone(), g.clone());
        cx.task(on_worker(move || { while !*g.lock().unwrap() { std::thread::sleep(std::time::Duration::from_millis(2)); } 12u32 }), move |cx, n| { d.set(d.get() + 1); cx.ctx()[hits] = n; });
        column().id(Ids::Panel).child(text(move |cx| Text::data(format!("{} hits", cx[hits])))).into()
    })).into());
    shown.set(false);
    app.frame();
    *gate.lock().unwrap() = true;
    std::thread::sleep(std::time::Duration::from_millis(50));
    app.advance(16.0);
    assert_eq!(delivered.get(), 0, "the removed panel's completion was dropped");
    assert!(!app.exists(Ids::Panel));
}

/// Sheet row 27, "Offer a safe route back to the UI thread": a service
/// that blocks for a second runs on a worker; menus and input respond
/// meanwhile, and its result comes back to the UI through a task.
#[test]
fn row27_a_blocking_service_on_a_worker_leaves_the_ui_responsive() {
    let started = std::time::Instant::now();
    let mut app = Harness::rx(500.0, 400.0, |cx| {
        let result = cx.input(String::from("waiting"));
        let draft = cx.input(String::new());
        cx.task(on_worker(|| { std::thread::sleep(std::time::Duration::from_secs(1)); String::from("service answered") }), move |cx, v| cx.ctx()[result] = v);
        column()
            .child(DropdownMenu::new().trigger(Button::new(Text::fixed("Menu")).id(Ids::Menu)).menu(|m| m.item(Text::fixed("Open"), |_| {})).id(Ids::Item))
            .child(TextInput::new(draft).id(Ids::Field0))
            .child(text(move |cx| Text::data(format!("{}|{}", cx[result], cx[draft]))).id(Ids::Status))
            .into()
    });
    app.click(Ids::Menu);
    assert!(app.exists("Open"), "the menu opened while the service blocks");
    app.press(Key::Escape);
    app.click(Ids::Field0);
    app.type_text("typed");
    assert!(started.elapsed() < std::time::Duration::from_millis(900), "the UI did not wait for the service");
    assert_eq!(app.text(Ids::Status), "waiting|typed");
    while app.text(Ids::Status).starts_with("waiting") && started.elapsed() < std::time::Duration::from_secs(10) {
        std::thread::sleep(std::time::Duration::from_millis(20));
        app.advance(16.0);
    }
    assert_eq!(app.text(Ids::Status), "service answered|typed", "the result came back to the UI thread");
}

/// The domain: which codecs exist and what each can export. The UI and
/// the export both ask it; nothing is duplicated.
mod codecs {
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub enum Codec { H264, Av1, ProRes }
    pub const ALL: [Codec; 3] = [Codec::H264, Codec::Av1, Codec::ProRes];
    impl Codec {
        pub fn name(self) -> &'static str { match self { Codec::H264 => "H.264", Codec::Av1 => "AV1", Codec::ProRes => "ProRes" } }
        pub fn supports(self, container: &str) -> bool { match self { Codec::ProRes => container == "mov", _ => container == "mp4" || container == "mov" } }
    }
    pub fn validate(codec: Codec, container: &str) -> Result<(), String> {
        if codec.supports(container) { Ok(()) } else { Err(format!("{} cannot go in .{container}", codec.name())) }
    }
}

/// Sheet row 28, "Keep domain rules single-sourced": the export menu's
/// enabled codecs and the export's validation come from one rule set, so
/// adding a codec (here: listing it in `ALL`) changes both alike.
#[test]
fn row28_ui_availability_and_export_validation_agree() {
    use codecs::{ALL, Codec, validate};
    let container = "mp4";
    let app = Harness::rx(500.0, 300.0, move |_| column().children(ALL.iter().enumerate().map(move |(i, c)| {
        let c = *c;
        Button::new(Text::data(c.name())).id(Ids::Row(i as u32)).disabled(move |_| !c.supports(container))
    })).into());
    let shown: Vec<(Codec, bool)> = ALL.iter().map(|c| {
        let node = app.accessibility().into_iter().find(|n| n.name == c.name()).expect("a codec button");
        (*c, !node.disabled)
    }).collect();
    for (codec, enabled) in shown {
        assert_eq!(enabled, validate(codec, container).is_ok(), "{codec:?}: the menu and the export agree");
    }
}

/// The app's commands: plain functions over its state, callable from the
/// toolbar, from an extension, and from a test with no window.
mod commands {
    #[derive(Default, Debug, PartialEq)]
    pub struct Doc { pub text: String, pub words: usize }
    pub fn uppercase(doc: &mut Doc) { doc.text = doc.text.to_uppercase(); doc.words = doc.text.split_whitespace().count(); }
    /// An extension sees the commands as a table.
    pub const TABLE: [(&str, fn(&mut Doc)); 1] = [("uppercase", uppercase)];
}

/// Sheet row 29, "Let multiple contributors isolate domain logic": a
/// command the toolbar and an extension both call, tested without a window,
/// then from the toolbar.
#[test]
fn row29_a_command_runs_without_a_window_and_from_the_toolbar() {
    use commands::{Doc, TABLE, uppercase};
    let mut doc = Doc { text: String::from("hello world"), words: 2 };
    uppercase(&mut doc);
    assert_eq!(doc, Doc { text: String::from("HELLO WORLD"), words: 2 }, "the command, with no window");
    let mut ext = Doc { text: String::from("from a plugin"), words: 3 };
    (TABLE.iter().find(|(n, _)| *n == "uppercase").unwrap().1)(&mut ext);
    assert_eq!(ext.text, "FROM A PLUGIN", "the extension's way in");
    let mut app = Harness::rx(400.0, 200.0, |cx| {
        let doc = cx.input(Doc { text: String::from("toolbar text"), words: 2 });
        column()
            .child(Button::new(Text::fixed("Uppercase")).id(Ids::Run).on_click(move |cx| uppercase(&mut cx.ctx()[doc])))
            .child(text(move |cx| Text::data(cx[doc].text.clone())).id(Ids::Result))
            .into()
    });
    app.click(Ids::Run);
    assert_eq!(app.text(Ids::Result), "TOOLBAR TEXT", "and from the toolbar");
    let _ = (Ids::Open, Ids::Close, Ids::Indicator, button::<'static>);
}
