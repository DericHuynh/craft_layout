//! `switch` (`LAYOUT.md` §2.4): one place whose arrangement or content
//! follows a key. Shared children are re-placed, never remounted; a case's
//! own children show only in it; cases stay mounted, hidden, unless
//! `unmount_hidden`.

use craft_ui::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids {
    Title,
    Chart,
    Summary,
    Compact,
    Count,
    Bump,
}
impl IdKey for Ids {}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Width {
    Wide,
    Narrow,
}

craft_ui::cases!(mod width_cases for Width { Wide, Narrow });

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Page {
    Home,
    Counter,
    About,
}

craft_ui::cases!(mod page_cases for Page { Home, Counter, About });

fn boxed<'a>(id: Ids) -> Div<'a> {
    column().id(id).h(px(20.0))
}

#[test]
fn layout_cases_rearrange_the_shared_children() {
    let (_root, ()) = root(|cx| {
        let width = cx.signal(Width::Wide);
        let view = switch(
            move || width.get(),
            width_cases::Cases {
                Wide: grid().grid_cols(2).gap(px(10.0)).item(boxed(Ids::Summary), |it| it.col_span(2)),
                Narrow: column().gap(px(4.0)).child(boxed(Ids::Compact)),
            },
        )
        .w(px(210.0))
        .child(boxed(Ids::Title))
        .item(boxed(Ids::Chart), |it| it.on::<Grid>(|g| g.col_span(2)).on::<Sequence>(|s| s.self_end()))
        .into_view();
        let app = Harness::mount(cx, 400.0, 400.0, view);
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
    });
}

#[test]
fn shared_children_and_kept_cases_are_never_remounted() {
    let (_root, ()) = root(|cx| {
        let width = cx.signal(Width::Wide);
        // How many times each mounts: its ref runs once per mount.
        let mounts = cx.alloc([core::cell::Cell::new(0u32), core::cell::Cell::new(0u32)]);
        let view = switch(move || width.get(), width_cases::Cases { Wide: row().child(boxed(Ids::Summary).with_ref(move |_| mounts[1].set(mounts[1].get() + 1))), Narrow: column() })
            .child(boxed(Ids::Title).with_ref(move |_| mounts[0].set(mounts[0].get() + 1)))
            .into_view();
        let app = Harness::mount(cx, 400.0, 400.0, view);
        for next in [Width::Narrow, Width::Wide, Width::Narrow, Width::Wide] {
            width.set(next);
            assert_eq!(app.exists(Ids::Summary), next == Width::Wide);
        }
        assert_eq!([mounts[0].get(), mounts[1].get()], [1, 1], "the shared child and the case's own child mounted once each");
    });
}

/// A counter with its own state, in the scope it is built in.
fn counter<'b>(cx: Scope<'b, '_>) -> View<'b> {
    let count = cx.signal(0);
    row()
        .child(text(move || format!("count {}", count.get())).id(Ids::Count))
        .child(button().id(Ids::Bump).w(px(20.0)).h(px(20.0)).on_click(move |_| count.set(count.get() + 1)))
        .into_view()
}

/// The gallery's router: content cases, each kept with its state.
#[test]
fn content_cases_keep_their_state() {
    let (_root, ()) = root(|cx| {
        let page = cx.signal(Page::Home);
        let view = switch(move || page.get(), page_cases::Cases { Home: content(|_| text("home").into_view()), Counter: content(counter), About: content(|_| text("about").into_view()) }).into_view();
        let mut app = Harness::mount(cx, 400.0, 400.0, view);
        assert!(app.exists("home") && !app.exists("about"));
        page.set(Page::Counter);
        app.click(Ids::Bump).click(Ids::Bump);
        assert!(app.exists("count 2"));
        page.set(Page::About);
        assert!(app.exists("about") && !app.exists("count 2") && !app.exists("home"));
        page.set(Page::Counter);
        assert!(app.exists("count 2"), "the counter kept its state while hidden");
    });
}

#[test]
fn unmount_hidden_builds_a_case_again() {
    let (_root, ()) = root(|cx| {
        let page = cx.signal(Page::Counter);
        let view = switch(move || page.get(), page_cases::Cases { Home: content(|_| text("home").into_view()), Counter: content(counter), About: content(|_| View::empty()) })
            .unmount_hidden()
            .into_view();
        let mut app = Harness::mount(cx, 400.0, 400.0, view);
        app.click(Ids::Bump);
        assert!(app.exists("count 1"));
        page.set(Page::Home);
        assert!(app.exists("home") && !app.exists("count 1"), "gone while hidden");
        page.set(Page::Counter);
        assert!(app.exists("count 0"), "built again");
    });
}

#[test]
fn a_bool_switches_between_two_branches() {
    let (_root, ()) = root(|cx| {
        let wide = cx.signal(true);
        let view = switch(move || wide.get(), Branches { yes: row().gap(px(10.0)), no: column().gap(px(10.0)) })
            .child(boxed(Ids::Title).w(px(30.0)))
            .child(boxed(Ids::Chart).w(px(30.0)))
            .into_view();
        let app = Harness::mount(cx, 400.0, 400.0, view);
        assert_eq!((app.bounds(Ids::Chart).x, app.bounds(Ids::Chart).y), (40.0, 0.0), "a row");
        wide.set(false);
        assert_eq!((app.bounds(Ids::Chart).x, app.bounds(Ids::Chart).y), (0.0, 30.0), "a column");
    });
}

#[test]
fn the_builder_places_in_written_order_and_falls_back_to_its_default() {
    let (_root, ()) = root(|cx| {
        let columns = cx.signal(3u16);
        let view = switch_on(move || columns.get())
            .child(boxed(Ids::Title))
            .case(2, grid().grid_cols(2))
            .item(boxed(Ids::Summary), |it| it.col_span(2))
            .end_case()
            .case_or_default(1, column())
            .child(boxed(Ids::Compact))
            .end_case()
            .item(boxed(Ids::Chart), |it| it.on::<Grid>(|g| g.col_span(2)))
            .into_view();
        let app = Harness::mount(cx, 400.0, 400.0, view);
        // 3 names no case: the default (a column), its child after the title.
        assert_eq!(app.bounds(Ids::Compact).y, 20.0);
        assert_eq!(app.bounds(Ids::Chart).y, 40.0);
        assert!(!app.exists(Ids::Summary));
        columns.set(2);
        assert!(!app.exists(Ids::Compact));
        assert_eq!(app.bounds(Ids::Title).width, 200.0, "a grid cell");
        assert_eq!((app.bounds(Ids::Summary).y, app.bounds(Ids::Summary).width), (20.0, 400.0), "after the title, both columns");
        assert_eq!((app.bounds(Ids::Chart).y, app.bounds(Ids::Chart).width), (40.0, 400.0));
    });
}

#[test]
fn cases_from_code() {
    let (_root, ()) = root(|cx| {
        let n = cx.signal(2usize);
        let view = switch_on(move || n.get())
            .case_or_default(0, content(|_| text("none").into_view()))
            .cases(|s| {
                for i in 1..4usize {
                    s.case(i, move |_| text(format!("page {i}")).into_view());
                }
            })
            .into_view();
        let app = Harness::mount(cx, 400.0, 400.0, view);
        assert!(app.exists("page 2"));
        n.set(9);
        assert!(app.exists("none"));
    });
}
