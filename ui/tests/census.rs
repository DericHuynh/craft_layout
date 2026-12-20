//! FAMILIES.md step 0: how an app's reactive cells group by the code that
//! made them. Cells whose rules share a type run the same code: a list's
//! rows, a component's instances. Each group is a candidate column family.
//! `cargo test --release --test census -- --ignored --nocapture`

use craft_ui::prelude::*;
use craft_ui::rx::components::{Button, Checkbox, Switch};
use craft_ui::rx::EntryRow;
use craft_ui::rx::Model;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Row(u32), Bump(u32), Done(u32), Field(u32) }
impl Names<kind::Id> for Ids {}

#[derive(Model, Clone, PartialEq, Debug)]
struct Task { title: String, rank: i32, done: bool }

fn report(name: &str) {
    let census = craft_ui::rx::__census().expect("an app is mounted");
    let derived: usize = census.derived.iter().map(|g| g.1).sum();
    let in_groups = |at_least: usize| census.derived.iter().filter(|g| g.1 >= at_least).map(|g| g.1).sum::<usize>();
    println!("== {name}: {} inputs (cells and read entries), {} effects, {derived} derived in {} groups", census.inputs, census.effects, census.derived.len());
    println!("   derived in groups of 16 or more: {} ({:.0}%), of 64 or more: {} ({:.0}%)", in_groups(16), 100.0 * in_groups(16) as f64 / derived.max(1) as f64, in_groups(64), 100.0 * in_groups(64) as f64 / derived.max(1) as f64);
    for (site, n) in census.derived.iter().take(12) {
        // The rule's type, shortened to the code that wrote it.
        let short: String = site.split(['<', ',']).filter(|p| p.contains("{{closure}}")).map(|p| p.trim().trim_start_matches("&")).collect::<Vec<_>>().join(" | ");
        println!("   {n:>6}  {}", if short.is_empty() { site.chars().take(120).collect() } else { short.chars().take(160).collect::<String>() });
    }
}

/// A keyed list of rows, each a text and two buttons, filtered and ordered.
fn list(n: u32) -> Harness {
    Harness::measured(400.0, 30.0 * n as f32, move |cx| {
        let tasks = cx.keyed::<u32, Task>();
        for id in 0..n { cx.insert(tasks, id, Task { title: format!("task {id}"), rank: (id * 7 % 13) as i32, done: false }); }
        let open = cx.select(tasks, |_, t| (!t.done).then_some(t.rank));
        column()
            .child(for_each_in(open).row(move |EntryRow { cx, item, .. }| {
                let id = *item.key();
                let clicks = cx.input(0u32);
                row()
                    .id(Ids::Row(id))
                    .child(text(move |cx| Text::data(format!("{} {}", cx[item].title, cx[clicks]))))
                    .child(Button::new(Text::untranslated("+")).id(Ids::Bump(id)).on_click(move |cx| cx[clicks] += 1))
                    .child(Button::new(Text::untranslated("done")).id(Ids::Done(id)).on_click(move |cx| cx[item].done = true))
                    .into()
            }))
            .into()
    })
}

/// A settings form: n rows of a label, a checkbox and a switch.
fn form(n: u32) -> Harness {
    Harness::measured(400.0, 40.0 * n as f32, move |cx| {
        let mut col = column();
        for i in 0..n {
            let on = cx.input(i % 2 == 0);
            let wifi = cx.input(false);
            col = col.child(row().id(Ids::Field(i))
                .child(label(Text::data(&format!("setting {i}"))))
                .child(Checkbox::new(on).label(Text::untranslated("on")))
                .child(Switch::new(wifi).label(Text::untranslated("wifi"))));
        }
        col.into()
    })
}

#[test]
#[ignore = "a report for docs/history/STORAGE.md, not a check: run with --ignored --nocapture"]
fn census() {
    for n in [200, 400] {
        let app = list(n);
        report(&format!("list of {n} rows"));
        drop(app);
    }
    for n in [50, 100] {
        let app = form(n);
        report(&format!("form of {n} rows"));
        drop(app);
    }
}

/// docs/history/STORAGE.md §6: what the elements of each scene use, field by field, and
/// how many distinct values their parameters and styles take.
/// `cargo test --release --test census elements -- --ignored --nocapture`
#[test]
#[ignore = "a report for docs/history/STORAGE.md §6, not a check: run with --release --ignored --nocapture"]
fn elements() {
    let scene = |name: &str, app: Harness| {
        let mut app = app;
        let _ = app.frame();
        println!("== {name}: {}", craft_ui::__element_census().expect("an app is mounted"));
    };
    let n = 400;
    let column_of = |item: for<'x> fn(&mut Ui<'x>, usize) -> View<'x>| Harness::measured(800.0, 600.0, move |cx| {
        let mut list = column();
        for i in 0..n { list = list.child(item(cx, i)); }
        list.into()
    });
    scene("empty divs", column_of(|_, _| column().into()));
    scene("styled divs", column_of(|_, _| column().w(px(40.0)).h(px(20.0)).bg(rgb(0x336699)).into()));
    scene("text", column_of(|_, i| label(Text::data(&format!("row {i}"))).into()));
    scene("bound text", column_of(|cx, i| { let v = cx.input(i as u32); text(move |cx| Text::data(format!("{}", cx[v]))).into() }));
    scene("list of 400 rows", list(400));
    scene("form of 100 rows", form(100));
}
