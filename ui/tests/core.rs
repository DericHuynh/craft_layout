use craft_ui::prelude::*;
use std::cell::Cell;

#[derive(Clone, PartialEq, Debug)]
struct Todo {
    id: u32,
    title: String,
    done: bool,
}

#[test]
fn keyed_lists_keep_rows_and_follow_order() {
    let (_root, ()) = root(|cx| {
        let state = cx.store(vec![
            Todo { id: 1, title: "a".into(), done: false },
            Todo { id: 2, title: "b".into(), done: false },
            Todo { id: 3, title: "c".into(), done: false },
        ]);
        let renders = cx.alloc(Cell::new(0));
        let view = v_flex()
            .id("list")
            .child(for_each(
                move || state.get(),
                |todo| todo.id,
                move |_, todo, _index| {
                    renders.set(renders.get() + 1);
                    text(move || todo.with(|todo| format!("{}{}", todo.title, if todo.done { "!" } else { "" }))).into_view()
                },
            ))
            .into_view();
        let app = Harness::mount(cx, 300.0, 300.0, view);
        assert_eq!(app.text("list"), "a b c");
        state.update(|todos| {
            todos.reverse();
            todos[0].done = true;
            todos.remove(1);
            todos.push(Todo { id: 4, title: "d".into(), done: false });
        });
        settle();
        assert_eq!(app.text("list"), "c! a d");
        assert_eq!(renders.get(), 4, "rows are created once per key");
        let c = app.bounds("c!");
        let a = app.bounds("a");
        assert!(c.y < a.y, "rows follow the new order");
    });
}

#[test]
fn loading_holds_until_async_values_land() {
    let (_root, ()) = root(|cx| {
        let id = cx.signal(1u32);
        let user = cx.async_memo(move || {
            let id = id.get();
            async move {
                sleep(100.0).await;
                format!("user {id}")
            }
        });
        let view = v_flex()
            .child(loading(move |_| text(move || user.get()).id("name").into_view()).fallback(|_| text("loading...").id("spinner").into_view()))
            .child(text(move || if is_pending(|| user.get()) { "refreshing" } else { "idle" }).id("pending"))
            .into_view();
        let mut harness = Harness::mount(cx, 300.0, 200.0, view);
        assert!(harness.exists("loading..."));
        assert!(!harness.exists("user 1"));
        harness.advance(100.0);
        assert!(harness.exists("user 1"));
        assert!(!harness.exists("loading..."));
        id.set(2);
        harness.advance(10.0);
        assert!(harness.exists("user 1"), "a refetch keeps the content");
        assert_eq!(harness.text("pending"), "refreshing");
        harness.advance(100.0);
        assert!(harness.exists("user 2"));
        assert_eq!(harness.text("pending"), "idle");
    });
}

#[test]
fn errored_catches_and_resets() {
    let (_root, ()) = root(|cx| {
        let fail = cx.signal(true);
        let view = errored(move |_| text(move || if fail.get() { throw::<String>("boom") } else { "fine".to_string() }).into_view())
            .fallback(|_, error, reset| h_flex().child(text(format!("error: {error}"))).child(button().id("retry").child("retry").on_click(move |_| reset())).into_view())
            .into_view();
        let mut app = Harness::mount(cx, 300.0, 200.0, view);
        assert!(app.exists("error: boom"));
        fail.set(false);
        app.click("#retry");
        assert!(app.exists("fine"));
    });
}

#[test]
fn portals_anchor_to_their_trigger() {
    let app = Harness::new(400.0, 300.0, |cx| {
        let anchor = cx.node_ref();
        div()
            .p_8()
            .child(button().id("trigger").w(px(80.)).h(px(30.)).node_ref(anchor).child("open"))
            .child(portal(div().id("menu").w(px(120.)).h(px(60.)).bg(colors().popover).anchored(anchor, Placement::BottomStart, 4.0)))
            .into_view()
    });
    let trigger = app.bounds("#trigger");
    let menu = app.bounds("#menu");
    assert_eq!((menu.x, menu.y), (trigger.x, trigger.bottom() + 4.0));
}

#[test]
fn scroll_containers_scroll() {
    let mut app = Harness::new(300.0, 300.0, |_| v_flex().id("viewport").h(px(100.)).overflow_y_scroll().children((0..20).map(|i| text(format!("row {i}")).h(px(20.)))).into_view());
    let before = app.bounds("row 0");
    app.scroll("#viewport", 50.0);
    let after = app.bounds("row 0");
    assert_eq!(after.y, before.y - 50.0);
    app.scroll("#viewport", 10_000.0);
    assert_eq!(app.bounds("row 19").bottom(), app.bounds("#viewport").bottom());
}

#[test]
fn theme_switches_restyle() {
    let app = Harness::new(200.0, 100.0, |_| div().id("box").size_10().bg(colors().primary).into_view());
    let light = app.paint();
    toggle_dark();
    let dark = app.paint();
    assert_ne!(light, dark);
    set_theme(Theme::light());
}
