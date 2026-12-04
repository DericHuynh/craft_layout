//! The developer-feedback workbook's "Layout and large collections" rows
//! (sheet rows 30 to 40), each its row's "Suggested test" run headlessly;
//! rows 30, 31, 32, 39 and 40 are in `developer_feedback.rs`.
//! `FEEDBACK.md` lists every row.
#![allow(deprecated)] // English written in place (`Text::fixed`): a test or example.

use craft_ui::a11y::Role;
use craft_ui::rx::components::{Button, DropdownMenu};
use craft_ui::prelude::*;
use std::cell::Cell;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
enum Ids { Menu, List, Row(u32), Cell(u32), Sort, Draft, Pane(u8), Target, Label, Popup, Status }
impl Names<kind::Id> for Ids {}

/// Sheet row 36, "Keep overlays usable at window and display edges": a
/// menu opened at the window's bottom-right corner, its long submenu flipped
/// to the left and fitted to the window, and its final item activated.
#[test]
fn row36_a_long_submenu_at_the_bottom_right_corner_stays_usable() {
    craft_ui::motion::set_reduced_motion(true);
    let chosen = Rc::new(Cell::new(None::<u32>));
    let c = chosen.clone();
    let mut app = Harness::rx(600.0, 400.0, move |_| {
        let c = c.clone();
        column().size_full().justify_end().items_end()
            .child(DropdownMenu::new().id(Ids::Menu).trigger(Button::new(craft_ui::rx::Text::fixed("File")))
                .menu(move |m| m.item(craft_ui::rx::Text::fixed("New"), |_| {}).item(craft_ui::rx::Text::fixed("Open"), |_| {}).submenu(craft_ui::rx::Text::fixed("Recent"), move |sub| {
                    (0..40u32).fold(sub, |sub, i| { let c = c.clone(); sub.item(craft_ui::rx::Text::data(&format!("Document {i}")), move |_| c.set(Some(i))) })
                })))
            .into()
    });
    app.click("File");
    let menu = app.bounds(Role::Menu.labeled(""));
    assert!(menu.bottom() <= 400.0 && menu.right() <= 600.0, "the menu fits the corner: {menu:?}");
    app.press(Key::End);
    let recent = app.accessibility().into_iter().find(|n| n.focused).expect("a focused item");
    assert_eq!((recent.name.as_str(), recent.expanded), ("Recent", Some(false)), "the submenu's item, collapsed");
    app.press(Key::Right);
    let menus: Vec<_> = app.accessibility().into_iter().filter(|n| n.role == Role::Menu).collect();
    assert_eq!(menus.len(), 2, "the submenu opened");
    let sub = menus[1].bounds;
    assert!(sub.y >= 0.0 && sub.bottom() <= 400.0 && sub.x >= 0.0 && sub.right() <= 600.0, "the long submenu fits the window: {sub:?}");
    assert!(sub.right() <= recent.bounds.x, "it opened to the parent's left, not over its items: {sub:?} beside {:?}", recent.bounds);
    let focused = app.accessibility().into_iter().find(|n| n.focused).map(|n| n.name);
    assert_eq!(focused.as_deref(), Some("Document 0"), "Right moved focus into the submenu");
    app.press(Key::End);
    let last = app.accessibility().into_iter().find(|n| n.focused).expect("a focused item");
    assert_eq!(last.name, "Document 39");
    assert!(last.bounds.y >= sub.y && last.bounds.bottom() <= sub.bottom() + 0.5, "the final item scrolled into view: {:?}", last.bounds);
    app.press(Key::Enter);
    assert_eq!(chosen.get(), Some(39), "the final item ran");
    assert!(app.accessibility().iter().all(|n| n.role != Role::Menu), "choosing closed every menu");
}

/// Sheet row 33, "Support editable, sortable, virtual data grids": a
/// 20,000-row price table sorted by price, a price edited so the row sorts
/// far away, then the sort flipped by a remote update; the row being
/// edited keeps its record, its focus and its local state throughout,
/// and only rows near the viewport are mounted.
#[test]
fn row33_sorting_a_large_table_while_a_cell_is_edited_keeps_the_row() {
    use craft_ui::rx::components::TextInput;
    let descending = HostCell::new(false);
    let d = descending.clone();
    let prices = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let mirror = prices.clone();
    let mut app = Harness::rx(500.0, 400.0, move |cx| {
        let table = cx.input((0..20_000u32).map(|i| (i, format!("{}", 100 + i))).collect::<Vec<_>>());
        cx.effect(move |cx| cx[table].iter().take(10).map(|r| r.1.clone()).collect::<Vec<_>>(), move |_, v| *mirror.borrow_mut() = v);
        let d = d.clone();
        let order = move |cx: &Ctx| {
            let mut ids: Vec<(f64, u32)> = cx[table].iter().map(|(id, p)| (p.parse::<f64>().unwrap_or(0.0), *id)).collect();
            ids.sort_by(|a, b| a.partial_cmp(b).unwrap());
            if d.get(cx) { ids.reverse(); }
            ids.into_iter().map(|(_, id)| id).collect()
        };
        let list = craft_ui::rx::virtual_list_by(cx, order, 28.0, move |row| {
            let id = row.cx.ctx()[row.item];
            // The cell's text, written back into its record.
            let start = row.cx.ctx()[table][id as usize].1.clone();
            let draft = row.cx.input(start);
            row.cx.effect(move |cx| cx[draft].clone(), move |cx, v| { let cx = cx.ctx(); if cx[table][id as usize].1 != v { cx[table][id as usize].1 = v; } });
            let touched = row.cx.input(0u32);
            craft_ui::rx::row().id(Ids::Row(id)).h(px(28.0)).gap_2()
                .child(label(craft_ui::rx::Text::data(&format!("Item {id}"))))
                .child(TextInput::new(draft).id(Ids::Cell(id)))
                .child(Button::new(craft_ui::rx::Text::fixed("·")).id(Ids::Sort).label_with(move |cx| format!("{}", cx[touched])).on_click(move |cx| cx.ctx()[touched] += 1))
                .into()
        }).id(Ids::List).h(px(400.0));
        column().child(list).into()
    });
    assert!(app.element_count() < 400, "only the rows near the viewport mount: {}", app.element_count());
    app.click(Ids::Cell(3));
    app.press(Key::End);
    app.type_text("99");
    assert_eq!(prices.borrow()[3], "10399", "the edit went into record 3");
    assert!(app.exists(Ids::Row(3)), "sorted far down, the row being edited stays mounted");
    app.type_text("1");
    assert_eq!(prices.borrow()[3], "103991", "and keeps focus");
    descending.set(true);
    app.frame();
    let first = app.bounds(Ids::Row(3));
    assert!(first.y < 60.0, "the remote sort put it first: {first:?}");
    app.type_text("0");
    assert_eq!(prices.borrow()[3], "1039910", "focus stayed in the record's cell through both sorts");
    assert_eq!(prices.borrow()[4], "104", "no other record changed");
}

/// Sheet row 34, "Keep the reading position as content changes above it":
/// a visible message stays where the reader sees it while older history is
/// prepended and an image above it resolves to its real height.
#[test]
fn row34_the_reading_position_holds_through_prepends_and_images_above() {
    let first = HostCell::new(1_000u32);
    let tall = HostCell::new(None::<u32>);
    let (f, t) = (first.clone(), tall.clone());
    let mut app = Harness::rx(400.0, 400.0, move |cx| {
        let (f, t) = (f.clone(), t.clone());
        let list = craft_ui::rx::virtual_list_by(cx, move |cx| (f.get(cx)..1_100).collect(), 40.0, move |row| {
            let id = row.cx.ctx()[row.item];
            let t = t.clone();
            column().id(Ids::Row(id)).style_with(move |cx, s| s.h(px(if t.get(cx) == Some(id) { 300.0 } else { 40.0 })))
                .child(label(craft_ui::rx::Text::data(&format!("Message {id}")))).into()
        }).anchor_end().id(Ids::List).h(px(400.0));
        let handle = list.handle();
        column().child(list).child(Button::new(craft_ui::rx::Text::fixed("Bottom")).id(Ids::Status).on_click(move |cx| handle.scroll_to_end(cx.ctx()))).into()
    });
    app.click(Ids::Status);
    let anchor = Ids::Row(1_095);
    // Scrolled up a little from the newest: reading, not following.
    app.scroll(Ids::List, -80.0);
    let y = app.bounds(anchor).y;
    first.set(950);
    app.frame();
    assert!((app.bounds(anchor).y - y).abs() < 0.5, "prepending history above leaves it in place: {} vs {y}", app.bounds(anchor).y);
    tall.set(Some(1_093));
    app.frame();
    app.frame();
    assert!((app.bounds(anchor).y - y).abs() < 0.5, "an image resolving above leaves it in place: {} vs {y}", app.bounds(anchor).y);
}

/// Sheet row 35, "Expose list visibility and scroll-to-item operations":
/// jump to a search result far outside the mounted rows, read which rows
/// show, then return to the newest message.
#[test]
fn row35_jump_to_a_result_then_back_to_the_newest() {
    let mut app = Harness::rx(400.0, 400.0, |cx| {
        let list = craft_ui::rx::virtual_list_by(cx, |_| (0..10_000u32).collect(), 32.0, |row| {
            let id = row.cx.ctx()[row.item];
            column().id(Ids::Row(id)).h(px(32.0)).child(label(craft_ui::rx::Text::data(&format!("Message {id}")))).into()
        }).id(Ids::List).h(px(320.0));
        let handle = list.handle();
        column()
            .child(list)
            .child(Button::new(craft_ui::rx::Text::fixed("Find")).id(Ids::Target).on_click(move |cx| { handle.scroll_to(cx.ctx(), &4_321, craft_ui::rx::Align::Start); }))
            .child(Button::new(craft_ui::rx::Text::fixed("Newest")).id(Ids::Label).on_click(move |cx| handle.scroll_to_end(cx.ctx())))
            .child(text(move |cx| { let v = handle.visible(cx); format!("{}..{} end {}", v.start, v.end, handle.at_end(cx)) }).id(Ids::Status))
            .into()
    });
    assert_eq!(app.text(Ids::Status), "0..10 end false");
    app.click(Ids::Target);
    assert!(app.exists(Ids::Row(4_321)), "the result mounted");
    assert!((app.bounds(Ids::Row(4_321)).y - app.bounds(Ids::List).y).abs() < 0.5, "at the top of the list");
    assert_eq!(app.text(Ids::Status), "4321..4331 end false", "visibility follows");
    app.click(Ids::Label);
    assert!(app.exists(Ids::Row(9_999)), "the newest message shows");
    assert!((app.bounds(Ids::Row(9_999)).bottom() - app.bounds(Ids::List).bottom()).abs() < 0.5);
    assert_eq!(app.text(Ids::Status), "9990..10000 end true");
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Pane { Window }
impl Names<kind::Id> for Pane {}
impl Names<kind::Container> for Pane {}

/// Sheet row 37, "Adapt to compact and wide windows in the same app": a
/// two-pane conversation narrowed to one pane and widened again; the draft
/// field is the same element throughout, so it keeps its text and focus.
#[test]
fn row37_narrowing_to_one_pane_keeps_the_draft() {
    use craft_ui::condition::ContainerQueries;
    use craft_ui::rx::components::TextInput;
    let mut app = Harness::rx(900.0, 500.0, |cx| {
        let draft = cx.input(String::new());
        craft_ui::rx::row().container(Pane::Window).size_full()
            .child(column().id(Ids::Pane(0)).w(px(260.0)).child(craft_ui::rx::Text::fixed("Rooms")).when_container(Pane::Window.width_below(700.0), |s| s.hidden()))
            .item(column().id(Ids::Pane(1)).child(craft_ui::rx::Text::fixed("Conversation")).child(TextInput::new(draft).id(Ids::Draft)), |it| it.flex_1())
            .into()
    });
    app.click(Ids::Draft);
    app.type_text("hel");
    assert!(app.bounds(Ids::Pane(0)).width > 0.0, "wide: two panes");
    app.resize(500.0, 500.0);
    app.frame();
    assert!(!app.exists(Ids::Pane(0)) || app.bounds(Ids::Pane(0)).width == 0.0, "narrow: one pane");
    assert!((app.bounds(Ids::Pane(1)).width - 500.0).abs() < 0.5, "the conversation takes the window");
    app.type_text("lo");
    app.resize(900.0, 500.0);
    app.frame();
    app.type_text("!");
    let field = app.accessibility().into_iter().find(|n| n.focused).expect("the draft keeps focus");
    assert_eq!(field.role, Role::TextInput);
    assert_eq!(app.texts().iter().filter(|t| t.as_str() == "hello!").count(), 1, "the draft kept its text through both resizes: {:?}", app.texts());
}

/// Sheet row 38, "Compose screen-space and world-space interfaces": a
/// label anchored to a 3D target's projection follows it as the camera
/// turns; a screen-space menu opened over it takes the clicks where they
/// overlap, and paints above it.
#[test]
fn row38_a_world_anchored_label_under_a_screen_space_menu() {
    craft_ui::motion::set_reduced_motion(true);
    let angle = HostCell::new(0.0f32);
    let clicked = Rc::new(Cell::new(None::<&'static str>));
    let (a, c1, c2) = (angle.clone(), clicked.clone(), clicked.clone());
    // The target at (1, 0, 4) in world space, seen by a camera turning
    // about the y axis, projected onto a 600×400 view.
    let project = |angle: f32| {
        let (x, z) = (1.0 * angle.cos() + 4.0 * angle.sin(), -1.0 * angle.sin() + 4.0 * angle.cos());
        (300.0 + 300.0 * x / z, 200.0)
    };
    let mut app = Harness::rx(600.0, 400.0, move |cx| {
        let point = cx.input(project(0.0));
        let a = a.clone();
        cx.effect(move |cx| a.get(cx), move |cx, angle| cx.ctx()[point] = project(angle));
        let (c1, c2) = (c1.clone(), c2.clone());
        column().size_full().items_end()
            .child(DropdownMenu::new().trigger(Button::new(craft_ui::rx::Text::fixed("View")).id(Ids::Popup)).menu(move |m| (0..12).fold(m, |m, i| m.item(craft_ui::rx::Text::data(&format!("Layer {i}")), move |_| {})).item(craft_ui::rx::Text::fixed("Reset camera"), move |_| c1.set(Some("menu")))))
            .child(craft_ui::rx::portal(craft_ui::rx::button().id(Ids::Label).px(px(8.0)).py(px(4.0)).bg(rgb(0x111827)).text_color(rgb(0xffffff)).child(craft_ui::rx::Text::fixed("Tower"))
                .on_click(move |_| c2.set(Some("label")))
                .anchored_at(point, craft_ui::Placement::Top)))
            .into()
    });
    let at0 = app.bounds(Ids::Label);
    assert!((at0.x + at0.width / 2.0 - project(0.0).0).abs() < 1.0 && (at0.bottom() - 200.0).abs() < 1.0, "the label sits on the target: {at0:?}");
    angle.set(0.3);
    app.frame();
    let at1 = app.bounds(Ids::Label);
    assert!((at1.x + at1.width / 2.0 - project(0.3).0).abs() < 1.0, "it follows the camera: {at1:?}");
    app.click(Ids::Popup);
    let over = app.bounds(Role::Menu.labeled(""));
    let (x, y) = (at1.x + at1.width / 2.0, at1.y + at1.height / 2.0);
    assert!(over.x <= x && x <= over.right() && over.y <= y && y <= over.bottom(), "the menu covers the label: {over:?} over {at1:?}");
    app.click((x, y));
    assert_ne!(clicked.get(), Some("label"), "the click went to the menu above, not the label under it");
}
