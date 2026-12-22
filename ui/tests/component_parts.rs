//! Composition and styles are tested on mounted controls, with the ordinary
//! pointer, focus and selection paths still responsible for behavior.
use craft_ui::components::IconName;
use craft_ui::prelude::*;
use craft_ui::rx::components::{
    Button, Dock, DockAxis, DockLayout, Header, Resizable, ResizablePanel, ResizeHandle, Sidebar,
    SidebarItem, SidebarPart, SidebarTrigger, StatusBar, TabBar, TextInput, Toggle,
};

#[name(Id)]
enum Ids {
    Save,
    Field,
    Header,
    Item,
    Preview,
}

fn decorate<'b, T: Decorated<'b>>(control: T, tail: &'static str) -> T {
    control
        .leading(IconName::Inbox)
        .trailing(label(Text::untranslated(tail)))
}

#[test]
fn a_generic_slot_helper_composes_across_control_families() {
    let mut app = Harness::rx(700., 600., |cx| {
        let saved = cx.input(false);
        let press = Button::new(Text::untranslated("Save"))
            .id(Ids::Save)
            .on_click(move |cx| cx[saved] = true);
        column()
            .child(decorate(
                Header::new().title(Text::untranslated("Mail")),
                "Settings",
            ))
            .child(decorate(
                TextInput::new(String::new()).id(Ids::Field),
                "Search",
            ))
            .child(decorate(press, "Ctrl+S"))
            .child(decorate(Toggle::new(false), "Sticky"))
            .child(decorate(
                TabBar::new(0usize).tab(0, Text::untranslated("Home")),
                "Manage",
            ))
            .child(decorate(StatusBar::new(), "Online"))
            .child(show(move |cx| cx[saved]).then(|_| label(Text::untranslated("Saved")).into()))
            .into()
    });
    for name in ["Settings", "Search", "Ctrl+S", "Sticky", "Manage", "Online"] {
        assert!(app.exists(name), "missing slot {name}");
    }
    app.click(Ids::Save);
    assert!(app.exists("Saved"));
    app.focus(Ids::Field);
    assert!(app.is_focused(Ids::Field));
}

#[test]
fn sidebar_parts_compose_with_selection_and_a_live_theme() {
    let mut app = Harness::rx(840., 480., |cx| {
        let rail = cx.input(false);
        let choice = cx.input(0usize);
        let nav = Sidebar::new()
            .label(Text::untranslated("Navigation"))
            .rail(rail)
            .style_header(|s| s.h(px(42.)))
            .header(div().id(Ids::Header))
            .part(SidebarPart::Item, |s| s.radius(Corners::ALL, px(7.)))
            .style_item(|s| s.when_selected(|s| s.opacity(0.75)))
            .selection(choice)
            .child(decorate(
                SidebarItem::new(Text::untranslated("Inbox"))
                    .id(Ids::Item)
                    .value(1),
                "15",
            ));
        row()
            .size_full()
            .child(nav)
            .child(SidebarTrigger::new(rail))
            .into()
    });
    let panel = Role::Navigation.labeled("Navigation");
    let theme = Theme::dark()
        .component::<Sidebar>(|s| s.width(280.).rail_width(64.))
        .component::<Sidebar>(|s| s.item_height(48.).item_radius(10.));
    env::set(env::Theme, theme.into());
    assert_eq!(app.bounds(panel).width, 280.);
    assert_eq!(app.bounds(Ids::Header).height, 42.);
    assert_eq!(app.bounds(Ids::Item).height, 48.);
    assert_eq!(app.computed_style(Ids::Item).radius, [7.; 4]);
    app.click(Ids::Item);
    assert_eq!(app.in_state(Ids::Item, State::Selected), Some(true));
    assert_eq!(app.computed_style(Ids::Item).opacity, 0.75);
    assert!(app.exists("15"));
    app.click(Role::Button.named(KitMessage::ToggleSidebar));
    assert_eq!(app.bounds(panel).width, 64.);
    assert!(!app.exists("15"));
    env::set(env::Theme, Theme::light().into());
    assert_eq!(app.bounds(panel).width, 56.);
}

#[test]
fn styled_components_transition_on_hover_and_follow_reduced_motion() {
    let mut app = Harness::rx(400., 180., |_| {
        Button::new(Text::untranslated("Preview"))
            .id(Ids::Preview)
            .hover(|s| s.opacity(0.25))
            .focus_visible(|s| s.outline(2., colors().ring))
            .transition(Motion::Normal)
            .into()
    });
    let opacity = |h: &Harness| h.computed_style(Ids::Preview).opacity;
    assert_eq!(opacity(&app), 1.);
    app.hover(Ids::Preview).advance(Motion::Normal.ms() / 3.);
    let mid = opacity(&app);
    assert!(mid > 0.25 && mid < 1., "midpoint {mid}");
    env::set(env::ReducedMotion, true);
    app.advance(0.);
    assert_eq!(opacity(&app), 0.25);
    env::set(env::ReducedMotion, false);
}

#[test]
fn custom_hit_strip_responds_on_either_side_and_restores_default() {
    let mut app = Harness::rx(900., 500., |_| {
        row()
            .size_full()
            .child(
                Sidebar::new()
                    .label(Text::untranslated("Navigation"))
                    .resizable(256.)
                    .style_grip(|s| s.bg(colors().muted)),
            )
            .child(column().flex_1())
            .into()
    });
    let panel = Role::Navigation.labeled("Navigation");
    let grip = Role::Separator.named(KitMessage::ResizeHandle);
    let theme = Theme::light().component::<ResizeHandle>(|s| s.hit_width(36.).touch_target(44.));
    env::set(env::Theme, theme.into());
    let (x, y) = app.bounds(grip).center();
    app.drag_by((x + 15., y - 100.), (12., 0.));
    assert_eq!(app.bounds(panel).width, 268.);
    let (x, y) = app.bounds(grip).center();
    app.drag_by((x - 15., y - 100.), (-12., 0.));
    assert_eq!(app.bounds(panel).width, 256.);
    env::set(env::Theme, Theme::light().into());
    let (x, y) = app.bounds(grip).center();
    app.drag_by((x + 15., y - 100.), (12., 0.));
    assert_eq!(app.bounds(panel).width, 256.);
}

fn split_dock<'b>() -> Dock<'b> {
    let mut layout = DockLayout::new(1);
    layout.open(2, 1);
    layout.split(2, DockAxis::Horizontal);
    Dock::new(
        layout,
        Text::untranslated("Docs"),
        Text::untranslated("Split"),
        Text::untranslated("Move"),
    )
    .panel(1, Text::untranslated("One"), |_| div().into())
    .panel(2, Text::untranslated("Two"), |_| div().into())
}

#[test]
fn resting_dock_and_split_rules_contrast_with_muted_panes_in_both_themes() {
    use craft_ui::{render::PaintOp, style::Background};

    let app = Harness::rx(800., 600., |_| {
        column()
            .size_full()
            .bg(colors().muted)
            .child(split_dock().h(px(300.)))
            .child(
                Resizable::horizontal()
                    .panel(div())
                    .panel(div())
                    .h(px(300.)),
            )
            .into()
    });
    for theme in [Theme::dark(), Theme::light()] {
        let pane = colors().muted.resolve(&theme);
        env::set(env::Theme, theme.into());
        let paint = app.paint();
        let rules = paint.ops.iter().filter_map(|op| match op {
            PaintOp::Quad {
                bounds,
                background: Some(Background::Solid(color)),
                opacity,
                ..
            } if bounds.width == 1. && bounds.height > 250. => {
                Some(color.with_alpha(*opacity).over(pane))
            }
            _ => None,
        });
        let mut count = 0;
        for rule in rules {
            assert!(rule.contrast_ratio(pane) >= 3., "{rule:?} on {pane:?}");
            count += 1;
        }
        assert_eq!(count, 2, "each split paints one full-height resting rule");
    }
}

#[test]
fn dock_and_split_accept_the_same_part_styles() {
    fn controls<T: SplitParts>(control: T) -> T {
        control
            .style_grip(|s| s.bg(colors().muted))
            .style_rule(|s| s.bg(colors().primary))
    }
    let app = Harness::rx(1000., 800., |_| {
        column()
            .child(controls(split_dock()).h(px(350.)))
            .child(
                controls(
                    Resizable::horizontal()
                        .panel(ResizablePanel::new(div()))
                        .panel(ResizablePanel::new(div())),
                )
                .h(px(350.)),
            )
            .into()
    });
    assert_eq!(
        app.accessibility()
            .iter()
            .filter(|node| node.role == Role::Separator && node.focusable)
            .count(),
        2
    );
}

#[test]
fn separator_guide_stays_centered_on_both_axes_and_in_rtl() {
    use craft_ui::render::PaintOp;
    for side_by_side in [true, false] {
        for rtl in [false, true] {
            let mut app = Harness::rx(800., 400., move |_| {
                let split = if side_by_side {
                    Resizable::horizontal()
                } else {
                    Resizable::vertical()
                };
                split
                    .panel(ResizablePanel::new(div()))
                    .panel(ResizablePanel::new(div()))
                    .dir(if rtl { Dir::Rtl } else { Dir::Ltr })
                    .into()
            });
            let handle = Role::Separator.named(KitMessage::ResizeHandle);
            let bounds = app.bounds(handle);
            let check = |app: &Harness, expected: f32| {
                let line = app
                    .paint()
                    .ops
                    .iter()
                    .find_map(|op| match op {
                        PaintOp::Quad { bounds, .. }
                            if (if side_by_side {
                                bounds.height > 300. && bounds.width == expected
                            } else {
                                bounds.width > 700. && bounds.height == expected
                            }) =>
                        {
                            Some(*bounds)
                        }
                        _ => None,
                    })
                    .expect("the full-length guide is painted");
                let (x, y) = line.center();
                let (cx, cy) = bounds.center();
                assert!(
                    (x - cx).abs() <= 0.5 && (y - cy).abs() <= 0.5,
                    "{line:?} over {bounds:?}"
                );
            };
            app.hover(handle);
            check(&app, 2.);
            app.focus(handle);
            check(&app, 3.);
        }
    }
}

#[test]
fn replacing_the_width_source_preserves_resize_observer_order() {
    use std::{cell::RefCell, rc::Rc};

    let calls = Rc::new(RefCell::new(Vec::new()));
    let first = calls.clone();
    let bound = calls.clone();
    let last = calls.clone();
    let mut app = Harness::rx(800., 500., move |cx| {
        let width = cx.input(266f32);
        row()
            .size_full()
            .child(
                Sidebar::new()
                    .resizable(256.)
                    .on_resize(move |_, w| first.borrow_mut().push((1, w)))
                    .resizable(width.observed(move |_, &w| bound.borrow_mut().push((2, w))))
                    .on_resize(move |_, w| last.borrow_mut().push((3, w))),
            )
            .child(Button::new(Text::untranslated("Reset")).on_click(move |cx| cx[width] = 256.))
            .into()
    });
    app.focus(Role::Separator.named(KitMessage::ResizeHandle))
        .press(Key::Right);
    app.click("Reset");
    assert_eq!(*calls.borrow(), [(1, 274.), (2, 274.), (3, 274.)]);
}
