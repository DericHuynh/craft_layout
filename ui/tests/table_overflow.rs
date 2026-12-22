//! A table whose columns are together wider than it scrolls sideways to all
//! of them, its heading, rows and footer as one; one whose columns fit has
//! nothing to scroll.
use craft_ui::a11y::{A11yNode, Role};
use craft_ui::app::Harness;
use craft_ui::events::{Key, MouseButton};
use craft_ui::prelude::*;
use craft_ui::rx::View;
use craft_ui::rx::collection::FocusMode;
use craft_ui::rx::components::{Button, ColumnLayout, Table, TableRows};
use craft_ui::rx::drag::DragAndDrop;
use craft_ui::web::WebApp;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Table }
impl Names<kind::Id> for Ids {}

const NAMES: [&str; 4] = ["one", "two", "three", "four"];

/// How a test's table differs from the plain one.
#[derive(Clone, Copy, Default)]
struct Look { rows: u32, width: f32, rtl: bool, footer: bool, checks: bool, border: bool, flex: bool }

/// Four columns of `width` in a table 300 by 200 (or the window's width).
fn table(look: Look) -> WebApp {
    let mut app = WebApp::rx(300.0, 300.0, move |cx| {
        let rows = cx.keyed::<u32, u32>();
        for i in 0..look.rows { cx.insert(rows, i, i); }
        let mut table = Table::new(rows).label(Text::untranslated("Stock")).id(Ids::Table)
            .focus_mode(FocusMode::Cell).rtl(look.rtl).h(px(200.0));
        if look.checks { table = table.checked(cx.input(Vec::<u32>::new())); }
        if look.border { table = table.border_1(); }
        if look.footer {
            let last = look.rows - 1;
            table = table.body(TableRows::new(move |_| (0..last).collect())).footer(TableRows::new(move |_| vec![last]));
        }
        for (at, name) in NAMES.into_iter().enumerate() {
            table = table.column(move |c| {
                let c = c.text(Text::untranslated(name), move |_, row| Text::data(format!("{name} {row}"))).width(px(look.width));
                if look.flex && at == 0 { c.flex(1.0) } else { c }
            });
        }
        table.into()
    });
    app.check_frames();
    app.frame(0.0);
    app
}

fn shown(view: impl for<'b> FnOnce(&mut Ui<'b>) -> View<'b>) -> WebApp {
    let mut app = WebApp::rx(300.0, 300.0, view);
    app.check_frames();
    app.frame(0.0);
    app
}

/// A plain table of one row.
fn stock<'b>(cx: &mut Ui<'b>, width: f32) -> Table<'b, u32, u32> {
    let rows = cx.keyed::<u32, u32>();
    cx.insert(rows, 0, 0);
    NAMES.into_iter().fold(Table::new(rows).h(px(200.0)), |table, name| {
        table.column(move |c| c.text(Text::untranslated(name), move |_, row| Text::data(format!("{name} {row}"))).key(name).width(px(width)))
    })
}

/// `view` in a scope laid out in `dir`.
fn laid_out<'b>(dir: Dir, view: impl FnOnce(&mut Ui<'b>) -> View<'b> + 'b) -> View<'b> {
    craft_ui::env::provide(craft_ui::env::Layout, LayoutDefaults { dir, dir_auto: false, ..layout_defaults() }, view)
}

fn wheel(app: &mut WebApp, dx: f32, dy: f32) {
    app.wheel(150.0, 100.0, dx, dy, Modifiers::default());
    app.frame(16.0);
}

/// The left and right edges of column `name`'s heading and of its cell in
/// `row`, which are the same: they move together.
fn edges(app: &mut WebApp, name: &str, row: u32) -> (f32, f32) {
    let heading = app.harness().bounds(Role::ColumnHeader.labeled(name));
    let cell = app.harness().bounds(Role::Cell.labeled(&format!("{name} {row}")));
    assert_eq!((heading.x, heading.right()), (cell.x, cell.right()), "{name}'s heading is over its cells");
    (heading.x, heading.right())
}

fn active(app: &mut WebApp) -> A11yNode {
    app.harness().accessibility().into_iter().find(|n| n.is_active_descendant).expect("a cell has focus")
}

#[test]
fn columns_past_the_edge_scroll_into_view_with_the_rows() {
    let mut app = table(Look { rows: 500, width: 150.0, ..Look::default() });
    assert_eq!(edges(&mut app, "one", 0), (0.0, 150.0));
    assert_eq!(edges(&mut app, "four", 0), (450.0, 600.0));
    wheel(&mut app, 100.0, 0.0);
    assert_eq!(edges(&mut app, "one", 0), (-100.0, 50.0));
    wheel(&mut app, 1000.0, 0.0);
    assert_eq!(edges(&mut app, "four", 0), (150.0, 300.0), "to the end and no further");
    assert_eq!(app.harness().bounds(Ids::Table).width, 300.0, "the table keeps its size");
    // Down as before: under the heading, the rows near the view mounted.
    let heading = app.harness().bounds(Role::ColumnHeader.labeled("four"));
    wheel(&mut app, 0.0, 4000.0);
    assert_eq!(app.harness().bounds(Role::ColumnHeader.labeled("four")), heading);
    assert_eq!(edges(&mut app, "four", 101), (150.0, 300.0));
    let rows = app.harness().accessibility().iter().filter(|n| n.role == Role::Row).count();
    assert!(rows < 30, "{rows} rows are mounted");
    wheel(&mut app, -1000.0, 0.0);
    assert_eq!(edges(&mut app, "one", 101), (0.0, 150.0));
}

#[test]
fn row_groups_and_the_footer_scroll_too() {
    let mut app = table(Look { rows: 4, width: 150.0, footer: true, ..Look::default() });
    wheel(&mut app, 1000.0, 0.0);
    for row in 0..4 { assert_eq!(edges(&mut app, "four", row), (150.0, 300.0)); }
}

#[test]
fn right_to_left_starts_at_the_right_and_scrolls_left() {
    // From the scope's layout, and as a parent's style says.
    let page = |env: bool| {
        shown(move |cx| if env { laid_out(Dir::Rtl, |cx| stock(cx, 150.0).into()) } else { div().dir(Dir::Rtl).child(stock(cx, 150.0).rtl(true)).into() })
    };
    for env in [true, false] {
        let mut app = page(env);
        assert_eq!(edges(&mut app, "one", 0), (150.0, 300.0));
        assert_eq!(edges(&mut app, "four", 0), (-300.0, -150.0));
        wheel(&mut app, -1000.0, 0.0);
        assert_eq!(edges(&mut app, "four", 0), (0.0, 150.0));
    }
}

#[test]
fn a_cell_reached_from_the_keyboard_is_brought_into_view() {
    for (checks, border, rtl) in [(false, false, false), (true, false, false), (false, true, false), (false, false, true), (true, true, true)] {
        let mut app = table(Look { rows: 40, width: 130.0, checks, border, rtl, ..Look::default() });
        let edge = if border { 1.0 } else { 0.0 };
        app.harness().press(Key::Tab);
        let (on, back) = if rtl { (Key::Left, Key::Right) } else { (Key::Right, Key::Left) };
        let mut steps = vec![None, Some(on), Some(on), Some(on), Some(Key::Down), Some(back), Some(back), Some(back)];
        for (i, key) in steps.drain(..).enumerate() {
            if let Some(key) = key { app.harness().press(key); }
            app.frame(16.0 * i as f64);
            let cell = active(&mut app);
            assert_eq!(cell.role, Role::Cell);
            assert!(cell.bounds.x >= edge && cell.bounds.right() <= 300.0 - edge, "step {i} ({checks}, {border}, {rtl}): {} at {:?}", cell.name, cell.bounds);
        }
        // Back at the first cell, all the way back: its checkbox shows.
        let first = active(&mut app);
        let lead = if checks { 40.0 } else { 0.0 };
        assert_eq!(if rtl { 300.0 - first.bounds.right() } else { first.bounds.x }, edge + lead);
    }
}

#[test]
fn a_table_that_comes_to_fit_scrolls_back() {
    let mut app = table(Look { rows: 3, width: 150.0, ..Look::default() });
    wheel(&mut app, 1000.0, 0.0);
    assert_eq!(edges(&mut app, "one", 0).0, -300.0);
    app.resize(700.0, 300.0);
    app.frame(32.0);
    assert_eq!(edges(&mut app, "one", 0), (0.0, 150.0));
}

#[test]
fn columns_that_fit_have_nothing_to_scroll() {
    let mut app = table(Look { rows: 3, width: 60.0, flex: true, ..Look::default() });
    let before = app.harness().svg();
    assert_eq!(edges(&mut app, "one", 0), (0.0, 120.0), "a flex column takes what is left");
    wheel(&mut app, 1000.0, 0.0);
    wheel(&mut app, -1000.0, 0.0);
    assert_eq!(edges(&mut app, "four", 0), (240.0, 300.0));
    assert_eq!(app.harness().svg(), before);
    assert!(app.harness().accessibility().iter().all(|n| n.role != Role::ScrollRegion || n.name.is_empty()));
}

#[test]
fn a_flex_column_keeps_its_least_width() {
    let mut app = table(Look { rows: 3, width: 150.0, flex: true, ..Look::default() });
    assert_eq!(edges(&mut app, "one", 0), (0.0, 150.0));
    wheel(&mut app, 1000.0, 0.0);
    assert_eq!(edges(&mut app, "four", 0), (150.0, 300.0));
}

#[test]
fn what_is_said_of_no_rows_stays_in_view() {
    let words = Text::untranslated("Nothing here");
    for rtl in [false, true] {
        let mut app = WebApp::rx(300.0, 300.0, move |cx| {
            let rows = cx.keyed::<u32, u32>();
            NAMES.into_iter().fold(Table::new(rows).rtl(rtl).h(px(200.0)).empty(Text::untranslated("Nothing here")).loading(|_| false), |table, name| {
                table.column(move |c| c.text(Text::untranslated(name), |_, _| Text::data("")).width(px(150.0)))
            }).into()
        });
        app.check_frames();
        app.frame(0.0);
        let at = app.harness().bounds(words.words().as_str());
        assert!((at.center().0 - 150.0).abs() < 1.0, "{at:?}");
        let before = app.harness().bounds(Role::ColumnHeader.labeled("two")).x;
        wheel(&mut app, if rtl { -200.0 } else { 200.0 }, 0.0);
        assert_eq!(app.harness().bounds(Role::ColumnHeader.labeled("two")).x, if rtl { before + 200.0 } else { before - 200.0 });
        assert_eq!(app.harness().bounds(words.words().as_str()), at, "rtl {rtl}");
    }
}

/// A press on what an edge cuts moves nothing under the pointer: a button
/// there would be let go of beside the pointer, and not be clicked.
#[test]
fn a_press_on_a_cut_cell_scrolls_nothing() {
    let clicks = std::rc::Rc::new(std::cell::Cell::new(0));
    let count = clicks.clone();
    let mut app = WebApp::rx(300.0, 200.0, move |cx| {
        let rows = cx.keyed::<u32, u32>();
        cx.insert(rows, 0, 0);
        let count = count.clone();
        Table::new(rows).focus_mode(FocusMode::Cell)
            .column(|c| c.text(Text::untranslated("one"), |_, _| Text::data("one 0")).width(px(200.0)))
            .column(move |c| c.view(Text::untranslated("two"), move |_, _| {
                let count = count.clone();
                Button::new(Text::untranslated("Go")).on_click(move |_| count.set(count.get() + 1)).into()
            }).width(px(250.0)))
            .into()
    });
    app.check_frames();
    app.frame(0.0);
    let at = app.harness().bounds("@Go");
    let (x, y) = at.center();
    app.pointer_down(x, y, MouseButton::Left, Modifiers::default());
    app.frame(16.0);
    app.frame(32.0);
    assert_eq!(app.harness().bounds("@Go"), at);
    app.pointer_up(x, y, MouseButton::Left, Modifiers::default());
    app.frame(48.0);
    assert_eq!(clicks.get(), 1);
    // Nor does the click on a cell's text, on either side of the button.
    let cell = app.harness().bounds(Role::Cell.labeled("one 0"));
    wheel(&mut app, 30.0, 0.0);
    for x in [20.0, 290.0] {
        app.pointer_down(x, y, MouseButton::Left, Modifiers::default());
        app.pointer_up(x, y, MouseButton::Left, Modifiers::default());
        app.frame(64.0);
        assert_eq!(app.harness().bounds(Role::Cell.labeled("one 0")).x, cell.x - 30.0, "pressed at {x}");
        assert!(active(&mut app).role == Role::Cell);
    }
}

/// The start is where it was scrolled to: a table made wider, its range
/// smaller, stays there.
#[test]
fn right_to_left_keeps_its_place_as_the_table_is_resized() {
    for layout in [false, true] {
        let mut app = shown(move |_| laid_out(Dir::Rtl, move |cx| {
            let table = stock(cx, 200.0);
            if layout { table.column_layout(ColumnLayout::new(NAMES)).into() } else { table.into() }
        }));
        for width in [400.0, 350.0, 900.0, 799.0, 300.0] {
            app.resize(width, 300.0);
            app.frame(16.0);
            assert_eq!(edges(&mut app, "one", 0).1, width, "layout {layout}");
        }
        wheel(&mut app, -120.0, 0.0);
        for width in [400.0, 350.0] {
            app.resize(width, 300.0);
            app.frame(32.0);
            assert_eq!(edges(&mut app, "one", 0).1, width + 120.0, "layout {layout}");
        }
    }
}

/// What padding and a border take counts: columns that would fit without
/// them are scrolled to.
#[test]
fn columns_cut_by_the_padding_alone_are_scrolled_to() {
    for rtl in [false, true] {
        let mut app = shown(move |_| laid_out(if rtl { Dir::Rtl } else { Dir::Ltr }, |cx| stock(cx, 72.0).p_4().border_1().into()));
        let sides = |(left, right): (f32, f32)| if rtl { (300.0 - right, 300.0 - left) } else { (left, right) };
        assert_eq!(sides(edges(&mut app, "one", 0)), (17.0, 89.0), "rtl {rtl}");
        assert_eq!(sides(edges(&mut app, "four", 0)), (233.0, 305.0), "rtl {rtl}");
        wheel(&mut app, if rtl { -1000.0 } else { 1000.0 }, 0.0);
        assert_eq!(sides(edges(&mut app, "four", 0)), (211.0, 283.0), "rtl {rtl}");
    }
}

/// Sized by its content, a table is as wide as its cells' words, not as
/// its columns' least widths alone, as one that does not scroll.
#[test]
fn a_table_sized_by_its_content_keeps_its_width() {
    let app = Harness::rx(600.0, 300.0, |cx| {
        let rows = cx.keyed::<u32, u32>();
        cx.insert(rows, 0, 0);
        let table = Table::new(rows).id(Ids::Table).h_auto()
            .column(|c| c.text(Text::untranslated("one"), |_, _| Text::data("A cell of many words")).width(px(40.0)).flex(1.0));
        row().items_start().child(div().child(table)).into()
    });
    let words = app.text_inks().into_iter().find(|(text, _)| text.starts_with("A cell")).expect("the cell shows").1;
    assert!(words.width > 100.0, "cut: {words:?}");
    // With the cell's padding.
    let width = app.bounds(Ids::Table).width;
    assert!((width - words.width - 24.0).abs() < 0.1, "{width} for {words:?}");
}

#[test]
fn a_cell_that_fits_is_brought_into_view_whole() {
    // Over two columns.
    let mut app = shown(|cx| {
        let rows = cx.keyed::<u32, u32>();
        cx.insert(rows, 0, 0);
        NAMES.into_iter().fold(Table::new(rows).focus_mode(FocusMode::Cell), |table, name| {
            table.column(move |c| c.text(Text::untranslated(name), move |_, _| Text::data(name)).width(px(130.0))
                .span_columns(move |_| if name == "two" { 2 } else { 1 }))
        }).into()
    });
    app.harness().press(Key::Tab);
    for (key, name, at) in [(Key::Right, "two", (40.0, 300.0)), (Key::Right, "four", (170.0, 300.0)), (Key::Left, "two", (0.0, 260.0))] {
        app.harness().press(key);
        app.frame(16.0);
        let cell = active(&mut app);
        assert_eq!((cell.name.as_str(), (cell.bounds.x, cell.bounds.right())), (name, at), "{key:?}");
    }
    // The first, with no room for its checkbox beside it.
    let mut app = table(Look { rows: 1, width: 280.0, checks: true, ..Look::default() });
    app.harness().press(Key::Tab).press(Key::Right).press(Key::Left);
    app.frame(16.0);
    let cell = active(&mut app).bounds;
    assert_eq!((cell.x, cell.right()), (0.0, 280.0));
}

#[test]
fn the_ring_of_a_drop_stays_around_the_table() {
    let mut app = shown(|cx| {
        let (from, to) = (cx.keyed::<u32, u32>(), cx.keyed::<u32, u32>());
        cx.insert(from, 0, 0);
        let source = Table::new(from).h(px(90.0)).drag_and_drop(DragAndDrop::new().draggable(|_, _| true))
            .column(|c| c.text(Text::untranslated("Name"), |_, _| Text::data("Cat")));
        let target = NAMES.into_iter().fold(Table::new(to).h(px(200.0)).on_root_drop(|_, _| {}).id(Ids::Table), |table, name| {
            table.column(move |c| c.text(Text::untranslated(name), |_, _| Text::data("")).width(px(150.0)))
        });
        column().child(source).child(target).into()
    });
    app.wheel(150.0, 110.0, 120.0, 0.0, Modifiers::default());
    app.frame(16.0);
    assert_eq!(app.harness().bounds(Role::ColumnHeader.labeled("one")).x, -120.0);
    let (x, y) = app.harness().bounds("Cat").center();
    app.pointer_down(x, y, MouseButton::Left, Modifiers::default());
    for (at, y) in [(32.0, y + 20.0), (48.0, 200.0), (64.0, 201.0)] {
        app.pointer_move_held(150.0, y, true, Modifiers::default());
        app.frame(at);
    }
    let around = app.harness().bounds(Ids::Table);
    let name = String::from(craft_ui::strings::KitMessage::DropOnCollection.english());
    assert_eq!(app.harness().bounds(Role::Button.labeled(&name)), around);
}
