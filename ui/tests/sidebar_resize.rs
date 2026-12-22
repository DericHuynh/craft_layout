//! Exercise the real layout, hit testing, focus order and live width binding.
use craft_ui::a11y::Role;
use craft_ui::components::IconName;
use craft_ui::prelude::*;
use craft_ui::rx::components::*;
use craft_ui::strings::KitMessage;

fn sidebar(right: bool) -> Harness {
    Harness::rx(900.0, 500.0, move |cx| {
        let rail = cx.input(false);
        let width = cx.input(256.0f32);
        let mut nav = Sidebar::new()
            .label(Text::untranslated("Navigation"))
            .resizable(width)
            .overlay_below(640.0)
            .rail(rail)
            .group(
                SidebarGroup::untitled().child(
                    SidebarItem::new(Text::untranslated("Folders"))
                        .icon(IconName::Folder)
                        .children([SidebarItem::new(Text::untranslated("Notes"))]),
                ),
            );
        let body = column()
            .flex_1()
            .child(SidebarTrigger::new(rail))
            .child(Button::new(Text::untranslated("Reset")).on_click(move |cx| cx[width] = 268.0));
        let frame = row().size_full();
        if right {
            nav = nav.right();
            frame.child(body).child(nav).into()
        } else {
            frame.child(nav).child(body).into()
        }
    })
}

#[test]
fn both_edges_follow_the_pointer_and_respect_limits_and_external_writes() {
    for right in [false, true] {
        let mut app = sidebar(right);
        let handle = Role::Separator.named(KitMessage::ResizeHandle);
        let width = |h: &Harness| h.bounds(Role::Navigation.labeled("Navigation")).width;
        let (x, y) = app.bounds(handle).center();
        let edge = if right { 900.0 - 256.0 } else { 256.0 };
        assert!((x - edge).abs() <= 1.0, "right={right} {x} vs {edge}");
        app.drag_by(Target::Point(x - 7.0, y - 70.0), (20.0, 0.0));
        assert_eq!(width(&app), if right { 240.0 } else { 276.0 });
        app.focus(handle).press(Key::End);
        assert_eq!(width(&app), 300.0);
        app.press(if right { Key::Right } else { Key::Left });
        assert_eq!(width(&app), 292.0);
        let value = app
            .accessibility()
            .into_iter()
            .find(|n| n.role == Role::Separator)
            .unwrap();
        assert_eq!(value.value, Some([292.0, 240.0, 300.0]));
        app.click("Reset");
        assert_eq!(width(&app), 268.0);
        app.resize(390.0, 500.0);
        assert!(!app.exists(handle));
        app.resize(900.0, 500.0);
        assert_eq!(width(&app), 268.0);
    }
}

#[test]
fn collapsed_parent_reveals_children_without_losing_the_preferred_width() {
    let mut app = sidebar(false);
    app.focus(Role::Separator.named(KitMessage::ResizeHandle))
        .press(Key::End);
    app.click(Role::Button.named(KitMessage::ToggleSidebar));
    assert!(!app.exists(Role::Separator.named(KitMessage::ResizeHandle)));
    assert_eq!(
        app.bounds(Role::Navigation.labeled("Navigation")).width,
        56.0
    );
    app.focus(Role::Button.labeled("Folders")).press(Key::Enter);
    assert!(app.exists("Notes"));
    assert_eq!(
        app.bounds(Role::Navigation.labeled("Navigation")).width,
        300.0
    );
}

#[derive(Clone, PartialEq, Model)]
struct Navigation {
    rail: bool,
    width: f32,
}

#[test]
fn a_model_can_observe_resize_and_dismissal_without_echoing_app_writes() {
    use std::cell::RefCell;
    use std::rc::Rc;
    let widths = Rc::new(RefCell::new(Vec::new()));
    let reports = widths.clone();
    let mut app = Harness::rx(900.0, 500.0, move |cx| {
        let nav = cx.model(Navigation {
            rail: false,
            width: 256.0,
        });
        row()
            .size_full()
            .child(
                Sidebar::new()
                    .label(Text::untranslated("Navigation"))
                    .rail(nav.rail)
                    .overlay_below(640.0)
                    .resizable(
                        nav.width
                            .observed(move |_, &w| reports.borrow_mut().push(w)),
                    )
                    .group(
                        SidebarGroup::untitled()
                            .child(SidebarItem::new(Text::untranslated("Inbox"))),
                    ),
            )
            .child(
                column()
                    .flex_1()
                    .child(SidebarTrigger::new(nav.rail))
                    .child(
                        Button::new(Text::untranslated("Reset"))
                            .on_click(move |cx| cx[nav.width] = 256.0),
                    ),
            )
            .into()
    });
    let grip = Role::Separator.named(KitMessage::ResizeHandle);
    let panel = Role::Navigation.labeled("Navigation");
    app.focus(grip).press(Key::Right);
    assert_eq!(app.bounds(panel).width, 264.0);
    app.click("Reset");
    assert_eq!(app.bounds(panel).width, 256.0);
    assert_eq!(*widths.borrow(), [264.0]);
    app.resize(400.0, 500.0);
    app.focus(Role::Button.labeled("Inbox")).press(Key::Escape);
    assert_eq!(app.bounds(panel).width, 56.0);
    app.click(Role::Button.named(KitMessage::ToggleSidebar));
    assert_eq!(app.bounds(panel).width, 256.0);
    app.click((360.0, 200.0));
    assert_eq!(app.bounds(panel).width, 56.0);
}

#[test]
fn a_painted_resize_then_a_pointer_press_can_collapse_a_trailing_sidebar() {
    let mut app = Harness::rx(900.0, 500.0, |cx| {
        let rail = cx.input(false);
        row()
            .size_full()
            .child(column().flex_1())
            .child(
                Sidebar::new()
                    .right()
                    .label(Text::untranslated("Navigation"))
                    .rail(rail)
                    .resizable(256.0)
                    .header(SidebarTrigger::new(rail)),
            )
            .into()
    });
    let toggle = Role::Button.named(KitMessage::ToggleSidebar);
    let panel = Role::Navigation.labeled("Navigation");
    app.frame();
    app.drag_by(
        Role::Separator.named(KitMessage::ResizeHandle),
        (-14.0, 0.0),
    );
    assert_eq!(app.bounds(panel).width, 270.0);
    app.frame();
    let at = app.bounds(toggle).center();
    app.pointer_down(at).pointer_up(at);
    assert_eq!(app.bounds(panel).width, 56.0);
    app.click(toggle);
    assert_eq!(app.bounds(panel).width, 270.0);
}

#[test]
fn escape_discards_live_resize_and_clears_the_dragged_grip() {
    use craft_ui::a11y::State;
    use craft_ui::render::PaintOp;
    let grip = Role::Separator.named(KitMessage::ResizeHandle);
    for right in [false, true] {
        let mut app = sidebar(right);
        let start = app.bounds(grip).center();
        let to = (start.0 + if right { -24.0 } else { 24.0 }, start.1);
        let lifted = |app: &Harness| app.paint_of(grip).ops.iter().any(|op|
            matches!(op, PaintOp::Quad { shadows, .. } if !shadows.is_empty()));
        assert!(!lifted(&app));
        app.pointer_down(start).pointer_move(to, true);
        assert_eq!(app.in_state(grip, State::Dragging), Some(true));
        assert!(lifted(&app));
        assert_eq!(app.bounds(grip).center(), to);
        app.press(Key::Escape);
        assert!(!lifted(&app));
        assert_eq!(app.in_state(grip, State::Dragging), Some(false));
        app.pointer_up(to);
        assert_eq!(app.bounds(grip).center(), start);
        app.pointer_down(start).pointer_move(to, true).pointer_up(to);
        assert_eq!(app.bounds(grip).center(), to);
        assert!(!lifted(&app));
    }
}
