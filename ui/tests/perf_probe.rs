//! Performance probe for callgrind (`ui/PERFORMANCE.md`, *Measuring*).
//! `CG_SCEN` picks the app and the operation, `CG_N` how many operations
//! after mounting (0: mount only); list scenarios take `CG_ROWS` rows.
//! Instructions per operation = (run at N − run at 0) / N. `list` and
//! `list_tok` at N = 0 compare mounting rows whose gap is a length with
//! rows whose gap is a spacing token:
//!
//! ```text
//! CG_SCEN=hover CG_N=40 valgrind --tool=callgrind --callgrind-out-file=/dev/null \
//!     target/release/deps/perf_probe-* --ignored --exact cg
//! ```
use craft_ui::events::{Modifiers, MouseButton};
use craft_ui::prelude::Key;
use craft_ui::rx::button;
use craft_ui::rx::components::Button;
use craft_ui::prelude::*;
use craft_ui::rx::Row;
use craft_ui::style::rgb;
use craft_ui::web::WebApp;

/// `token`: each row's gap is a spacing token (`SpaceToken::Sm`, 8px)
/// resolved against the theme, rather than `gap_2`'s 8px.
fn list<'b>(cx: &mut Ui<'b>, n: usize, token: bool) -> View<'b> {
    column()
        .child(row().h_10().px_2().items_center().child(
            button().w_24().h_8().rounded_md().bg(rgb(0x18181b)).text_color(rgb(0xffffff)).child(label(Text::untranslated("Bump"))).on(Click, move |_, _| {}),
        ))
        .child(column().children((0..n).map(|i| {
            let own = cx.input(0);
            let line = if token { row().gap(Axes::BOTH, craft_ui::theme::SpaceToken::Sm) } else { row().gap_2() };
            line.items_center().px_3().py_1().border_b_1().border_color(Sides::ALL, rgb(0xe5e5e5))
                .child(column().child(label(Text::data(&format!("Item {i}")))).flex_1())
                .child(text(move |cx| Text::data(format!("{}", cx[own]))))
                .child(column().px_2().rounded_md().bg(rgb(0xf4f4f5)).child(label(Text::untranslated("tag"))))
                .h_8()
        }).collect::<Vec<_>>()))
        .into()
}

fn buttons<'b>(rows: usize) -> View<'b> {
    let mut col = column();
    for r in 0..rows {
        let mut line = row();
        for c in 0..10 { line = line.child(Button::new(Text::data(&format!("b{r}-{c}")))); }
        col = col.child(line);
    }
    col.into()
}

#[derive(Clone, PartialEq, Debug)]
struct Task { title: String, rank: u32, done: bool }

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Go { Edit, Add, Write }
impl Names<kind::Id> for Go {}

/// The list scenarios: `rows_each` (a computed `each` over a range),
/// `rows_of` (`each_of` over a selection, sorted by rank), `rows_shared`
/// (the same over a `Shared` store's view). Operations: `edit` moves one row
/// near the front of the order, `front` moves the last row to second (every
/// row between shifts), `add` appends one, `write` (shared) edits one.
fn list_scenario(scen: &str, n: usize, rows: u32) {
    let scen = scen.to_string();
    let store: craft_ui::rx::Shared<u32, Task> = craft_ui::rx::Shared::new();
    if scen.starts_with("rows_shared") { for id in 0..rows { store.insert(id, Task { title: format!("Task {id}"), rank: id, done: false }); } }
    let shared = store.clone();
    let kind = scen.clone();
    let mut app = WebApp::rx(800.0, 600.0, move |cx| {
        let count = cx.input(rows);
        let tasks = if kind.starts_with("rows_shared") { cx.shared(&shared) } else {
            let t = cx.keyed::<u32, Task>();
            for id in 0..rows { cx.insert(t, id, Task { title: format!("Task {id}"), rank: id, done: false }); }
            t
        };
        let sorted = cx.select(tasks, |_, t| (!t.done).then_some(t.rank));
        let next = cx.input(0u32);
        let controls = row()
            .child(button().id(Go::Edit).w_8().h_8().on(Click, move |cx, _| { let k = cx[next]; cx[next] += 1; if let Some(t) = cx.get_mut(tasks, &(k * 7 % rows)) { t.rank = 0; } }))
            .child(button().id(Go::Write).w_8().h_8().on(Click, move |cx, _| { let k = cx[next]; cx[next] += 1; if let Some(t) = cx.get_mut(tasks, &(rows - 1 - k)) { t.rank = 0; } }))
            .child(button().id(Go::Add).w_8().h_8().on(Click, move |cx, _| { cx[count] += 1; let id = cx[count]; cx.insert(tasks, id, Task { title: format!("Task {id}"), rank: id, done: false }); }));
        let list = if kind.starts_with("rows_each") {
            column().child(for_each(move |cx| 0..cx[count]).key(|i| *i).row(|Row { cx, item, .. }| label(Text::data(format!("Row {}", cx[item]))).into()))
        } else {
            column().child(for_each_in(sorted).row(|EntryRow { cx: _, item, .. }| text(move |cx| Text::data(cx[item].title.clone())).into()))
        };
        column().child(controls).child(list).into()
    });
    let mut now = 0.0;
    let _ = app.frame(now);
    let m = Modifiers::default();
    for i in 0..n {
        now += 16.0;
        let at = match scen.split(':').nth(1).unwrap_or("edit") { "front" => (52.0, 20.0), "add" => (84.0, 20.0), "write" => (0.0, 0.0), _ => (20.0, 20.0) };
        if scen.ends_with(":write") {
            store.update(&((i as u32 * 7) % rows), |t| t.rank = 0);
        } else {
            app.pointer_down(at.0, at.1, MouseButton::Left, m);
            app.pointer_up(at.0, at.1, MouseButton::Left, m);
        }
        let _ = app.frame(now);
    }
}

#[test]
#[ignore = "a callgrind workload: run under valgrind with --ignored"]
fn cg() {
    let scen = std::env::var("CG_SCEN").unwrap();
    let n: usize = std::env::var("CG_N").unwrap().parse().unwrap();
    if scen.starts_with("rows_") {
        let rows: u32 = std::env::var("CG_ROWS").ok().and_then(|r| r.parse().ok()).unwrap_or(1000);
        return list_scenario(&scen, n, rows);
    }
    let mut now = 0.0;
    let token = scen.starts_with("list_tok");
    let mut app = if scen.starts_with("list") { WebApp::rx(1024.0, 768.0, move |cx| list(cx, 10000, token)) } else { WebApp::rx(1200.0, 900.0, |_| buttons(200)) };
    let _ = app.frame(now);
    let m = Modifiers::default();
    for i in 0..n {
        now += 16.0;
        match scen.as_str() {
            "list_click_full" => {
                app.pointer_move(50.0, 20.0, m);
                app.pointer_down(50.0, 20.0, MouseButton::Left, m);
                app.pointer_up(50.0, 20.0, MouseButton::Left, m);
                app.repaint_all();
            }
            "list_repaint" => app.repaint_all(),
            "list_click" => {
                app.pointer_down(50.0, 20.0, MouseButton::Left, m);
                app.pointer_up(50.0, 20.0, MouseButton::Left, m);
            }
            // Along the first row: each move enters another button.
            "hover" => app.pointer_move((i % 10) as f32 * 60.0 + 20.0 + (i / 10 % 2) as f32 * 3.0, 12.0, m),
            "click" => {
                let (x, y) = ((i % 10) as f32 * 60.0 + 20.0, (i / 10 % 40) as f32 * 30.0 + 12.0);
                app.pointer_move(x, y, m);
                app.pointer_down(x, y, MouseButton::Left, m);
                app.pointer_up(x, y, MouseButton::Left, m);
            }
            "tab" => app.key_down(Key::Tab, m),
            _ => panic!("{scen}"),
        }
        let _ = app.frame(now);
    }
}
