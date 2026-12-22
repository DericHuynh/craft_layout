//! Persistence, keyboard and pointer paths for the workspace components.
use craft_ui::a11y::Role;
use craft_ui::prelude::*;
use craft_ui::rx::components::{Button, Dock, DockAxis, DockLayout, ImagePreview, PreviewImage};
use craft_ui::strings::KitMessage;

fn tabs() -> DockLayout {
    let mut layout = DockLayout::new(1);
    assert!(layout.open(2, 1));
    assert!(layout.open(3, 2));
    assert!(layout.select(1));
    layout
}

#[test]
fn nested_layout_round_trip_and_reparenting() {
    let mut layout = tabs();
    assert!(layout.split(3, DockAxis::Vertical));
    assert!(layout.split(1, DockAxis::Horizontal));
    assert_eq!(layout.active_tabs(), [2, 1, 3]);
    assert!(layout.open(4, 1));
    assert!(layout.select(1));
    let words = layout.save();
    assert_eq!(DockLayout::restore(&words), Some(layout.clone()));
    assert!(layout.move_to(2, 1));
    assert_eq!(layout.tabs(1), Some(&[1, 2, 4][..]));
    assert_eq!(layout.active_tabs(), [2, 3]);
    assert!(layout.close(2));
    assert_eq!(layout.active_tabs(), [4, 3]);
    assert!(layout.close(4));
    assert!(layout.close(3));
    assert_eq!(layout, DockLayout::new(1));
    assert!(!layout.close(1));
    assert!(!layout.split(1, DockAxis::Horizontal));
    assert!(!layout.open(1, 1));
    assert!(!layout.move_to(1, 200));
    assert_eq!(layout, DockLayout::new(1));
}

#[test]
fn persisted_layout_validation_precedes_mount() {
    let mut layout = tabs();
    layout.split(3, DockAxis::Vertical);
    let mut words = layout.save();
    for n in 0..words.len() {
        assert!(DockLayout::restore(&words[..n]).is_none());
    }
    words.push(9);
    assert!(DockLayout::restore(&words).is_none());
    assert!(
        DockLayout::restore(&[1, 0, 2, 3, 3, 3]).is_none(),
        "duplicate panel"
    );
    assert!(
        DockLayout::restore(&[1, 0, 1, 3, 7]).is_none(),
        "invalid selection"
    );
    assert!(
        DockLayout::restore(&[9, 0, 1, 7, 7]).is_none(),
        "unknown version"
    );
    let bad = [
        1,
        1,
        2,
        f32::NAN.to_bits(),
        3f32.to_bits(),
        0,
        1,
        7,
        7,
        0,
        1,
        8,
        8,
    ];
    assert!(DockLayout::restore(&bad).is_none(), "nonfinite width");
    let mut deep = vec![1];
    for _ in 0..4096 {
        deep.extend([1, 0]);
    }
    assert!(DockLayout::restore(&deep).is_none());
}

fn workspace() -> Harness {
    Harness::rx(720.0, 520.0, |cx| {
        let mut start = tabs();
        start.split(3, DockAxis::Vertical);
        let current = cx.input(start);
        Dock::new(
            current,
            Text::untranslated("Workspace"),
            Text::untranslated("Split"),
            Text::untranslated("Move"),
        )
        .vertical()
        .panel(1, Text::untranslated("One"), |_| {
            label(Text::untranslated("First panel")).into()
        })
        .panel(2, Text::untranslated("Two"), |_| {
            label(Text::untranslated("Second panel")).into()
        })
        .panel(3, Text::untranslated("Three"), |_| {
            label(Text::untranslated("Third panel")).into()
        })
        .into()
    })
}

#[test]
fn dock_tabs_resize_move_and_close_with_keyboard() {
    let mut app = workspace();
    assert!(app.exists(Role::Region.labeled("Workspace")));
    app.focus(Role::Tab.labeled("One")).press(Key::Right);
    assert!(app.is_focused(Role::Tab.labeled("Two")));
    let resize = Role::Separator.named(KitMessage::ResizeHandle);
    let y = app.bounds(resize).y;
    app.focus(resize).press(Key::Down);
    assert!(app.bounds(resize).y > y);
    app.focus(Role::Button.labeled("Move")).press(Key::Enter);
    assert!(app.bounds("Two").y > app.bounds("One").y);
    assert!(
        app.accessibility()
            .iter()
            .any(|n| n.role == Role::Group && n.name == "Two" && n.focused)
    );
    app.focus(Role::Button.named(KitMessage::Close))
        .press(Key::Enter);
    assert!(!app.exists(Role::Tab.labeled("One")));
    assert!(!app.exists(resize));
    app.focus(Role::Button.labeled("Split")).press(Key::Space);
    assert!(app.exists(resize));
}

#[test]
fn drag_the_grip_into_the_target_pane() {
    let mut app = workspace();
    let to = app.bounds("Third panel").center();
    app.drag(Role::Button.labeled("Move"), to);
    assert!(app.bounds("One").y > app.bounds("Two").y);
}

fn preview() -> Harness {
    Harness::rx(660.0, 540.0, |cx| {
        let id = craft_ui::image::add(2, 1, vec![0, 0, 255, 255, 0, 255, 255, 255]);
        cx.on_cleanup(move |_| craft_ui::image::remove(id));
        let open = cx.input(false);
        column()
            .child(Button::new(Text::untranslated("Open")).on_click(move |cx| cx[open] = true))
            .child(
                ImagePreview::new(
                    open,
                    Text::untranslated("Gallery"),
                    Text::untranslated("Zoom in"),
                    Text::untranslated("Zoom out"),
                    Text::untranslated("Unavailable"),
                )
                .image(Text::untranslated("Sky"), id)
                .image_with(Text::untranslated("Ocean"), |_| PreviewImage::Loading)
                .image_with(Text::untranslated("Lake"), |_| PreviewImage::Failed),
            )
            .into()
    })
}

#[test]
fn preview_zoom_loading_failure_and_focus_return() {
    let mut app = preview();
    app.click("Open").advance(300.0);
    assert!(app.exists(Role::Dialog.labeled("Gallery")));
    let sky = Role::Image.labeled("Sky");
    let image = app.bounds(sky);
    assert!(image.height > 0.0);
    assert!((image.width - 2.0 * image.height).abs() < 1.0);
    app.press(Key::Char('+'));
    assert!(app.bounds(sky).width > image.width);
    app.press(Key::Right);
    assert!(app.exists(Role::ProgressBar.named(KitMessage::Loading)));
    assert!(
        app.accessibility()
            .iter()
            .any(|n| n.role == Role::Button && n.name == "Zoom in" && n.disabled)
    );
    app.press(Key::End);
    assert!(app.exists("Unavailable"));
    app.press(Key::Home);
    assert_eq!(app.bounds(sky).width, image.width);
    app.click(Role::Button.labeled("Zoom in"));
    assert!(app.bounds(sky).width > image.width);
    app.click(Role::Button.named(KitMessage::Next));
    assert!(app.exists(Role::ProgressBar.named(KitMessage::Loading)));
    app.press(Key::Escape).advance(300.0);
    assert!(app.is_focused(Role::Button.labeled("Open")));
}

#[test]
fn panel_and_preview_controls_pass_the_audit() {
    let app = workspace();
    assert!(app.audit().is_empty(), "{:?}", app.audit());
    let mut app = preview();
    app.click("Open").advance(300.0);
    assert!(app.audit().is_empty(), "{:?}", app.audit());
}

#[test]
fn magnified_image_can_be_panned_from_keyboard() {
    let mut app = preview();
    app.click("Open").advance(300.0);
    let sky = Role::Image.labeled("Sky");
    for _ in 0..4 {
        app.press(Key::Char('+'));
    }
    let start = app.bounds(sky);
    let shift = Modifiers {
        shift: true,
        ..Default::default()
    };
    app.press_with(Key::Right, shift);
    app.press_with(Key::Down, shift);
    let moved = app.bounds(sky);
    assert!(
        moved.x < start.x && moved.y < start.y,
        "{start:?} {moved:?}"
    );
}

#[test]
fn asynchronous_picture_enters_the_open_dialog() {
    let mut app = Harness::rx(400.0, 520.0, |cx| {
        let picture = craft_ui::image::add(1, 1, vec![0, 0, 255, 255]);
        cx.on_cleanup(move |_| craft_ui::image::remove(picture));
        let state = cx.input(PreviewImage::Loading);
        cx.task(craft_ui::tasks::sleep(500.0), move |cx, ()| {
            cx[state] = PreviewImage::Ready(picture)
        });
        ImagePreview::new(
            Binding::own(true),
            Text::untranslated("Gallery"),
            Text::untranslated("Zoom in"),
            Text::untranslated("Zoom out"),
            Text::untranslated("Unavailable"),
        )
        .image_with(Text::untranslated("Lake"), move |cx| cx[state])
        .into()
    });
    assert!(app.exists(Role::ProgressBar.named(KitMessage::Loading)));
    app.advance(600.0);
    assert!(app.exists(Role::Image.labeled("Lake")));
    assert!(!app.exists(Role::ProgressBar.named(KitMessage::Loading)));
}

#[test]
fn resizing_and_tab_focus_retain_mounted_content() {
    use std::cell::Cell;
    use std::rc::Rc;
    let mounts = Rc::new(Cell::new(0));
    let track = Rc::clone(&mounts);
    let mut app = Harness::rx(720.0, 520.0, move |cx| {
        let mut start = tabs();
        start.split(3, DockAxis::Horizontal);
        let current = cx.input(start);
        Dock::new(
            current,
            Text::untranslated("Workspace"),
            Text::untranslated("Split"),
            Text::untranslated("Move"),
        )
        .panel(1, Text::untranslated("One"), move |_| {
            track.set(track.get() + 1);
            label(Text::untranslated("First panel")).into()
        })
        .panel(2, Text::untranslated("Two"), |_| {
            label(Text::untranslated("Second panel")).into()
        })
        .panel(3, Text::untranslated("Three"), |_| {
            label(Text::untranslated("Third panel")).into()
        })
        .into()
    });
    app.focus(Role::Tab.labeled("One")).press(Key::Right);
    app.focus(Role::Separator.named(KitMessage::ResizeHandle))
        .press(Key::Right);
    app.resize(800.0, 600.0);
    app.focus(Role::Tab.labeled("Two")).press(Key::Left);
    assert_eq!(mounts.get(), 1);
}

#[test]
fn short_viewport_keeps_the_controls_visible() {
    let mut app = preview();
    app.click("Open").advance(400.0);
    for (w, h) in [(640.0, 300.0), (320.0, 400.0), (390.0, 820.0)] {
        app.resize(w, h);
        assert!(app.audit().is_empty(), "{w}x{h}: {:?}", app.audit());
        let button = app.bounds(Role::Button.labeled("Zoom in"));
        assert!(
            button.bottom() <= h && button.right() <= w,
            "{w}x{h}: {button:?}"
        );
    }
}

#[test]
fn narrow_dialog_closes_from_its_control_row() {
    let mut app = preview();
    app.resize(316.0, 600.0).click("Open").advance(300.0);
    assert!(app.audit().is_empty(), "{:?}", app.audit());
    app.focus(Role::Button.named(KitMessage::Close))
        .press(Key::Enter);
    assert!(app.is_focused(Role::Button.labeled("Open")));
}

#[test]
fn dock_separator_has_a_roomy_grip_and_moves_in_single_pixels() {
    use craft_ui::events::Modifiers;
    let mut app = workspace();
    let resize = Role::Separator.named(KitMessage::ResizeHandle);
    let (x, y) = app.bounds(resize).center();
    app.drag_by(Target::Point(x, y + 10.0), (0.0, -34.0));
    assert_eq!(app.bounds(resize).center().1, y - 34.0);
    app.focus(resize).press_with(Key::Down, Modifiers { shift: true, ..Default::default() });
    assert_eq!(app.bounds(resize).center().1, y - 33.0);
    for name in ["Move", "Split"] {
        let b = app.bounds(Role::Button.labeled(name));
        assert!(b.width >= 32.0 && b.height >= 32.0, "{name} {b:?}");
    }
}

#[test]
fn tab_preview_lifts_once_cancels_and_still_allows_a_later_drop() {
    use craft_ui::render::PaintOp;
    let mut app = workspace();
    let from = app.bounds(Role::Button.labeled("Move")).center();
    let to = app.bounds("Third panel").center();
    let shadows = |h: &Harness| h.paint().ops.iter().filter(|op|
        matches!(op, PaintOp::Quad { shadows, .. } if !shadows.is_empty())
    ).count();
    let before = shadows(&app);
    let at_rest = app.texts().iter().filter(|s| *s == "One").count();
    app.pointer_down(from).pointer_move((from.0 + 1.0, from.1), true);
    assert_eq!(shadows(&app), before);
    app.pointer_move(to, true);
    assert_eq!(shadows(&app), before + 1);
    assert_eq!(app.texts().iter().filter(|s| *s == "One").count(), at_rest + 1);
    app.press(Key::Escape);
    assert_eq!(shadows(&app), before);
    app.pointer_up(to);
    assert_eq!(app.bounds("One").y, app.bounds("Two").y);
    app.pointer_down(from).pointer_move(to, true).pointer_up(to);
    assert!(app.bounds("One").y > app.bounds("Two").y);
    assert_eq!(shadows(&app), before);
}

#[test]
fn dock_preview_receives_the_active_panel_id() {
    let mut app = Harness::rx(720.0, 520.0, |cx| {
        let mut layout = tabs();
        layout.split(3, DockAxis::Vertical);
        Dock::new(cx.input(layout), Text::untranslated("Workspace"),
            Text::untranslated("Split"), Text::untranslated("Move"))
            .panel(1, Text::untranslated("First"), |_| label(Text::untranslated("Pane")).into())
            .panel(2, Text::untranslated("Second"), |_| label(Text::untranslated("Other")).into())
            .panel(3, Text::untranslated("Third"), |_| label(Text::untranslated("Destination")).into())
            .drag_preview(|_, ids| label(Text::data(format!("Panel #{}", ids[0]))).into())
            .into()
    });
    app.click("Second");
    let from = app.bounds(Role::Button.labeled("Move")).center();
    let to = app.bounds("Destination").center();
    app.pointer_down(from).pointer_move(to, true);
    assert!(app.texts().iter().any(|s| s == "Panel #2"));
    app.pointer_up(to);
    assert!(!app.texts().iter().any(|s| s == "Panel #2"));
}
