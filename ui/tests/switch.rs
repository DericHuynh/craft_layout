//! `switch` (`LAYOUT.md` §2.4): one place whose arrangement or content
//! follows a key. Shared children are re-placed, never remounted; a case's
//! own children show only in it; cases stay mounted, hidden, unless
//! `unmount_hidden`.
#![allow(deprecated)] // English written in place (`Text::fixed`): a test or example.

use craft_ui::prelude::*;
use craft_ui::rx;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids {
    Title,
    Chart,
    Summary,
    Compact,
    Count,
    Bump,
}
impl Names<kind::Id> for Ids {}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Width {
    Wide,
    Narrow,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Page {
    Home,
    Counter,
    About,
}


fn boxed<'b>(id: Ids) -> Element<'b> {
    column().id(id).h(px(20.0))
}

#[test]
fn layout_cases_rearrange_the_shared_children() {
    let width = HostCell::new(Width::Wide);
    let w = width.clone();
    let app = Harness::rx(400.0, 400.0, move |_| {
        switch(move |cx| w.get(cx))
            .case(Width::Wide, grid().grid_cols(2).gap(px(10.0)).item(boxed(Ids::Summary), |it| it.col_span(2)))
            .case(Width::Narrow, column().gap(px(4.0)).child(boxed(Ids::Compact)))
            .w(px(210.0))
            .child(boxed(Ids::Title))
            .item(boxed(Ids::Chart), |it| it.on::<Grid>(|g| g.col_span(2)).on::<Sequence>(|s| s.self_end()))
            .into()
    });
    // Wide: the summary spans both columns, the title takes the first
    // cell of the next row, the chart both cells of the one after.
    assert_eq!(app.bounds(Ids::Summary).width, 210.0);
    assert_eq!((app.bounds(Ids::Title).y, app.bounds(Ids::Title).width), (30.0, 100.0));
    assert_eq!((app.bounds(Ids::Chart).y, app.bounds(Ids::Chart).width), (60.0, 210.0), "its grid item: both columns");
    assert!(!app.exists(Ids::Compact), "the narrow case's own child is not there");
    width.set(Width::Narrow);
    assert!(!app.exists(Ids::Summary), "the wide case's own child is hidden");
    assert_eq!(app.bounds(Ids::Compact).y, 0.0);
    assert_eq!((app.bounds(Ids::Title).y, app.bounds(Ids::Title).width), (24.0, 210.0), "stretched across the column");
    let chart = app.bounds(Ids::Chart);
    assert_eq!((chart.y, chart.width, chart.x), (48.0, 0.0, 210.0), "its sequence item: at the end, content-sized");
    width.set(Width::Wide);
    assert_eq!(app.bounds(Ids::Summary).width, 210.0, "shown again");
    assert_eq!(app.bounds(Ids::Chart).width, 210.0);
}

#[test]
fn shared_children_and_kept_cases_are_never_remounted() {
    let width = HostCell::new(Width::Wide);
    let w = width.clone();
    // How many times each mounts: a component runs once per mount.
    let mounts = std::rc::Rc::new([core::cell::Cell::new(0u32), core::cell::Cell::new(0u32)]);
    let (m0, m1) = (mounts.clone(), mounts.clone());
    let app = Harness::rx(400.0, 400.0, move |_| {
        switch(move |cx| w.get(cx))
            .content_case(Width::Wide, move |_| { m1[1].set(m1[1].get() + 1); row().child(boxed(Ids::Summary)).into() })
            .case(Width::Narrow, column())
            .child(column().child(view(move |_| { m0[0].set(m0[0].get() + 1); boxed(Ids::Title).into() })))
            .into()
    });
    for next in [Width::Narrow, Width::Wide, Width::Narrow, Width::Wide] {
        width.set(next);
        assert_eq!(app.exists(Ids::Summary), next == Width::Wide);
    }
    assert_eq!([mounts[0].get(), mounts[1].get()], [1, 1], "the shared child and the case's own child mounted once each");
}

/// A counter with its own state, in the scope it is built in.
fn counter<'b>(cx: &mut Ui<'b>) -> View<'b> {
    let count = cx.input(0);
    row()
        .child(text(move |cx| format!("count {}", cx[count])).id(Ids::Count))
        .child(rx::button().id(Ids::Bump).w(px(20.0)).h(px(20.0)).on_click(move |cx| cx[count] += 1))
        .into()
}

/// The gallery's router: content cases, each kept with its state.
#[test]
fn content_cases_keep_their_state() {
    let page = HostCell::new(Page::Home);
    let p = page.clone();
    let mut app = Harness::rx(400.0, 400.0, move |_| {
        switch(move |cx| p.get(cx)).content_case(Page::Home, |_| label(craft_ui::rx::Text::fixed("home")).into()).content_case(Page::Counter, |cx| counter(cx)).content_case(Page::About, |_| label(craft_ui::rx::Text::fixed("about")).into()).into()
    });
    assert!(app.exists("home") && !app.exists("about"));
    page.set(Page::Counter);
    app.click(Ids::Bump).click(Ids::Bump);
    assert!(app.exists("count 2"));
    page.set(Page::About);
    assert!(app.exists("about") && !app.exists("count 2") && !app.exists("home"));
    page.set(Page::Counter);
    assert!(app.exists("count 2"), "the counter kept its state while hidden");
}

#[test]
fn unmount_hidden_builds_a_case_again() {
    let page = HostCell::new(Page::Counter);
    let p = page.clone();
    let mut app = Harness::rx(400.0, 400.0, move |_| {
        switch(move |cx| p.get(cx)).content_case(Page::Home, |_| label(craft_ui::rx::Text::fixed("home")).into()).content_case(Page::Counter, |cx| counter(cx)).content_case(Page::About, |_| View::empty())
            .unmount_hidden()
            .into()
    });
    app.click(Ids::Bump);
    assert!(app.exists("count 1"));
    page.set(Page::Home);
    assert!(app.exists("home") && !app.exists("count 1"), "gone while hidden");
    page.set(Page::Counter);
    assert!(app.exists("count 0"), "built again");
}

#[test]
fn a_bool_switches_between_two_branches() {
    let wide = HostCell::new(true);
    let w = wide.clone();
    let app = Harness::rx(400.0, 400.0, move |_| {
        switch(move |cx| w.get(cx))
            .case(true, row().gap(px(10.0)))
            .case(false, column().gap(px(10.0)))
            .child(boxed(Ids::Title).w(px(30.0)))
            .child(boxed(Ids::Chart).w(px(30.0)))
            .into()
    });
    assert_eq!((app.bounds(Ids::Chart).x, app.bounds(Ids::Chart).y), (40.0, 0.0), "a row");
    wide.set(false);
    assert_eq!((app.bounds(Ids::Chart).x, app.bounds(Ids::Chart).y), (0.0, 30.0), "a column");
}

#[test]
fn the_builder_places_in_written_order_and_falls_back_to_its_default() {
    let columns = HostCell::new(3u16);
    let c = columns.clone();
    let app = Harness::rx(400.0, 400.0, move |_| {
        switch(move |cx| c.get(cx))
            .child(boxed(Ids::Title))
            .case(2, grid().grid_cols(2).item(boxed(Ids::Summary), |it| it.col_span(2)))
            .case_or_default(1, column().child(boxed(Ids::Compact)))
            .item(boxed(Ids::Chart), |it| it.on::<Grid>(|g| g.col_span(2)))
            .into()
    });
    // 3 names no case: the default (a column), its child after the title.
    assert_eq!(app.bounds(Ids::Compact).y, 20.0);
    assert_eq!(app.bounds(Ids::Chart).y, 40.0);
    assert!(!app.exists(Ids::Summary));
    columns.set(2);
    assert!(!app.exists(Ids::Compact));
    assert_eq!(app.bounds(Ids::Title).width, 200.0, "a grid cell");
    assert_eq!((app.bounds(Ids::Summary).y, app.bounds(Ids::Summary).width), (20.0, 400.0), "after the title, both columns");
    assert_eq!((app.bounds(Ids::Chart).y, app.bounds(Ids::Chart).width), (40.0, 400.0));
}

#[test]
fn cases_from_code() {
    let n = HostCell::new(2usize);
    let n_in = n.clone();
    let app = Harness::rx(400.0, 400.0, move |_| {
        let mut s = switch(move |cx| n_in.get(cx)).content_or_default(0, |_| label(craft_ui::rx::Text::fixed("none")).into());
        for i in 1..4usize {
            s = s.content_case(i, move |_| label(craft_ui::rx::Text::data(&format!("page {i}"))).into());
        }
        s.into()
    });
    assert!(app.exists("page 2"));
    n.set(9);
    assert!(app.exists("none"));
}
