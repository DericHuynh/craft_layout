//! Rules that read geometry, many of them (`ui/docs/design/OWNERSHIP.md` §4, the
//! split: the columns are the store's, the edges the graph's). Every row
//! of a list reads its own bounds; edits that move some rows, all of them,
//! or none must leave each reader's value what the layout says, and the
//! timing test reports what a frame costs with that many readers.

use craft_ui::prelude::*;
use craft_ui::rx::{self, components::Button, div, for_each, text};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { List, Count, Grow, Insert, Bump, Wide, Row(u32), Seen(u32) }
impl Names<kind::Id> for Ids {}

const VIEW: f32 = 400.0;

/// `n` rows, each reading its bounds in the list's content into a text;
/// buttons that change a far text (nothing moves), grow one row (the rows
/// below it move), insert a row on top (every row moves) and widen the
/// list (every row resizes).
fn app(n: u32) -> Harness {
    Harness::rx(600.0, 800.0, move |_| rx::column().child(rx::view(move |cx| {
        let rows = cx.input((0..n).collect::<Vec<u32>>());
        let count = cx.input(0u32);
        let tall = cx.input(20.0f32);
        let wide = cx.input(300.0f32);
        let offset = cx.input((0.0f32, 0.0f32));
        div()
            .child(div().id(Ids::Count).child(text(move |cx| Text::data(format!("{}", cx[count])))))
            .child(Button::new(Text::untranslated("bump")).id(Ids::Bump).on_click(move |cx| cx[count] += 1))
            .child(Button::new(Text::untranslated("grow")).id(Ids::Grow).on_click(move |cx| cx[tall] += 5.0))
            .child(Button::new(Text::untranslated("insert")).id(Ids::Insert).on_click(move |cx| { let first = cx[rows][0]; cx[rows].insert(0, first + 100_000); }))
            .child(Button::new(Text::untranslated("wide")).id(Ids::Wide).on_click(move |cx| cx[wide] += 10.0))
            .child(div().id(Ids::List).h(px(VIEW)).style_with(move |cx, s| s.w(px(cx[wide]))).scroll_offset(offset)
                .child(for_each(move |cx| cx[rows].clone()).key(|i| *i).row(move |row| {
                    let i = row.cx[row.item];
                    let at = row.cx.bounds_cell();
                    let h = if i == n / 2 { Some(tall) } else { None };
                    let mut el = div().id(Ids::Row(i)).bounds_in_content(at)
                        .child(div().id(Ids::Seen(i)).child(text(move |cx| { let b = cx[at]; Text::data(format!("{} {} {}", b.y, b.width, b.height)) })));
                    el = match h { Some(h) => el.style_with(move |cx, s| s.h(px(cx[h]))), None => el.h(px(20.0)) };
                    el.into()
                })))
    })).into())
}

/// Each row's text says its bounds in the list's content (scrolled by
/// `scrolled`), as laid out.
fn check(app: &mut Harness, rows: impl Iterator<Item = u32>, scrolled: f32) {
    let list = app.bounds(Ids::List);
    for i in rows {
        let b = app.bounds(Ids::Row(i));
        let want = format!("{} {} {}", b.y - list.y + scrolled, b.width, b.height);
        assert_eq!(app.text(Ids::Seen(i)), want, "row {i}'s reader");
    }
}

#[test]
fn every_reader_follows_what_moved_it() {
    let n = 40;
    let mut app = app(n);
    check(&mut app, 0..n, 0.0);
    app.click(Ids::Bump);
    check(&mut app, 0..n, 0.0);
    app.click(Ids::Grow);
    check(&mut app, 0..n, 0.0);
    app.click(Ids::Insert);
    check(&mut app, 0..n, 0.0);
    app.click(Ids::Wide);
    check(&mut app, 0..n, 0.0);
    app.scroll(Ids::List, 100.0);
    check(&mut app, 0..n, 100.0);
}

/// What a frame costs with `GEOMETRY_N` readers (default 2,000), per edit.
#[test]
#[ignore = "a timing: run with --release --ignored --nocapture"]
fn timing() {
    let n: u32 = std::env::var("GEOMETRY_N").ok().and_then(|v| v.parse().ok()).unwrap_or(2000);
    let mut app = app(n);
    let mut time = |app: &mut Harness, id: Ids, reps: u32| {
        let t = std::time::Instant::now();
        for _ in 0..reps { app.click(id); }
        t.elapsed().as_secs_f64() * 1e3 / reps as f64
    };
    for _ in 0..2 { time(&mut app, Ids::Bump, 5); }
    let bump = time(&mut app, Ids::Bump, 20);
    let grow = time(&mut app, Ids::Grow, 10);
    let insert = time(&mut app, Ids::Insert, 10);
    let wide = time(&mut app, Ids::Wide, 10);
    println!("geometry readers n={n}\tbump {bump:.3}\tgrow {grow:.3}\tinsert {insert:.3}\twide {wide:.3}");
}
