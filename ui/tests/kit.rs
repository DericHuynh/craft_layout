//! GPUI-Kit's component tests, ported: the same names and the same
//! behavior, driven through craft_ui's headless window. Scenarios that
//! only exist in GPUI (its element ids, its prepaint slots) are covered by
//! the behavior they protect.

use craft_ui::a11y::Role;
use craft_ui::components::*;
use craft_ui::prelude::*;
// GPUI-Kit's constructors, as the port is written.
use craft_ui::view::{div, h_flex, v_flex};
use std::cell::Cell;

/// The ids this file names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[allow(dead_code)]
enum Ids {
    Check,
    A,
    B,
    C,
    Wifi,
    S,
    R,
    Volume,
    All,
    Tabs,
    T,
    After,
    Acc,
    More,
    P,
    Open,
    Beneath,
    D,
    Name,
    Save,
    First,
    Second,
    Delete,
    Actions,
    ActionsTrigger,
    Canvas,
    Fruit,
    Field,
    Ok,
    Docs,
    Size,
    Parent,
    FirstContent,
    SecondContent,
    MoreContent,
    Media,
    Area,
    Disk,
    Sync,
    Missing,
}

impl craft_ui::name::IdKey for Ids {}

/// The notifications the tests name.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Toast {
    Sync,
    Missing,
    Disk,
}

impl craft_ui::name::NotificationKey for Toast {}


/// The focused node's name, as assistive technology sees it.
fn focused(app: &Harness) -> Option<String> {
    app.accessibility().into_iter().find(|node| node.focused).map(|node| node.name)
}

fn node(app: &Harness, role: Role) -> craft_ui::a11y::A11yNode {
    app.accessibility().into_iter().find(|node| node.role == role).unwrap_or_else(|| panic!("no {role:?} in {:#?}", app.accessibility()))
}

// ---------------------------------------------------------------- checkbox

/// The focus outlines drawn: border-only quads in the ring color.
fn focus_rings(app: &Harness) -> usize {
    let ring = craft_ui::theme::Theme::light().color(craft_ui::theme::ColorToken::Ring);
    app.paint().ops.iter().filter(|op| matches!(op, craft_ui::paint::PaintOp::Quad { background: None, border_color, .. } if border_color[0] == ring)).count()
}

mod checkbox {
    use super::*;

    /// A checkbox toggling a signal, inside a clickable parent.
    fn harness<'a>(cx: Cx<'a>, disabled: bool) -> (&'a Signal<bool>, &'a Cell<u32>, &'a Cell<u32>, Harness) {
        let checked = cx.signal(false);
        let toggles = cx.alloc(Cell::new(0));
        let parent = cx.alloc(Cell::new(0));
        let view = div()
            .id(Ids::Parent)
            .p_4()
            .on_click(move |_| parent.set(parent.get() + 1))
            .child(Checkbox::new().id(Ids::Check).label("Accept terms").disabled(disabled).checked(controlled(checked, move |on| {
                toggles.set(toggles.get() + 1);
                checked.set(on);
            })))
            .into_view();
        (checked, toggles, parent, Harness::mount(cx, 300.0, 200.0, view))
    }

    #[test]
    fn an_explicit_accessibility_label_replaces_the_visible_one() {
        let app = Harness::new(300.0, 100.0, |_| v_flex().child(Checkbox::new().id(Ids::A).label("Wi-Fi")).child(Checkbox::new().id(Ids::B).label("Wi-Fi").accessibility_label("Toggle Wi-Fi")).into_view());
        let names: Vec<String> = app.accessibility().into_iter().filter(|node| node.role == Role::Checkbox).map(|node| node.name).collect();
        assert_eq!(names, ["Wi-Fi", "Toggle Wi-Fi"]);
    }

    #[test]
    fn facade_pointer_activation_fires_once_without_moving_focus() {
        let (_root, ()) = root(|cx| {
            let (checked, toggles, parent, mut app) = harness(cx, false);
            app.click("Accept terms");
            assert_eq!((toggles.get(), checked.get()), (1, true));
            assert_eq!(parent.get(), 1, "the click reaches the parent too");
            assert_eq!(node(&app, Role::Checkbox).checked, Some(true), "assistive technology hears the new state");
        });
    }

    #[test]
    fn facade_supports_tab_enter_and_space() {
        let (_root, ()) = root(|cx| {
            let (checked, toggles, _, mut app) = harness(cx, false);
            app.press(Key::Tab);
            assert_eq!(focused(&app).as_deref(), Some("Accept terms"));
            app.press(Key::Enter);
            app.press(Key::Space);
            assert_eq!((toggles.get(), checked.get()), (2, false));
        });
    }

    #[test]
    fn facade_disabled_is_inert_and_pointer_activation_bubbles() {
        let (_root, ()) = root(|cx| {
            let (_, toggles, parent, mut app) = harness(cx, true);
            app.click("Accept terms");
            assert_eq!(toggles.get(), 0, "disabled: no toggle");
            assert_eq!(parent.get(), 1, "the click bubbles to the parent");
            app.press(Key::Tab);
            assert_eq!(focused(&app), None, "disabled: no focus");
        });
    }

    #[test]
    fn facade_prepaints_label_and_custom_content_through_the_base_slot() {
        let app = Harness::new(300.0, 100.0, |_| Checkbox::new().id(Ids::C).label("Remember me").into_view());
        let label = app.bounds("Remember me");
        let control = app.bounds(Ids::C);
        assert!(label.x > control.x && label.width > 0.0, "the label follows the box");
    }

    #[test]
    fn the_check_mark_asks_the_icon_resolver_for_its_path() {
        let app = Harness::new(200.0, 100.0, |_| Checkbox::new().id(Ids::C).checked(true).into_view());
        let ops = format!("{:?}", app.paint().ops);
        assert!(ops.contains(IconName::Check.path()), "the checked box draws the check icon");
    }
}

// ------------------------------------------------------------------ switch

mod switch {
    use super::*;

    fn harness<'a>(cx: Cx<'a>, disabled: bool) -> (&'a Cell<u32>, &'a Cell<u32>, Harness) {
        let on = cx.signal(false);
        let toggles = cx.alloc(Cell::new(0));
        let parent = cx.alloc(Cell::new(0));
        let view = div()
            .p_4()
            .on_click(move |_| parent.set(parent.get() + 1))
            .child(Switch::new().id(Ids::Wifi).label("Wi-Fi").disabled(disabled).checked(controlled(on, move |value| {
                toggles.set(toggles.get() + 1);
                on.set(value);
            })))
            .into_view();
        (toggles, parent, Harness::mount(cx, 300.0, 200.0, view))
    }

    #[test]
    fn an_explicit_accessibility_label_replaces_the_visible_one() {
        let app = Harness::new(300.0, 100.0, |_| Switch::new().id(Ids::Wifi).label("Wi-Fi").accessibility_label("Toggle Wi-Fi").into_view());
        assert_eq!(node(&app, Role::Switch).name, "Toggle Wi-Fi");
    }

    #[test]
    fn canonical_pointer_activation_fires_once_and_focuses() {
        let (_root, ()) = root(|cx| {
            let (toggles, _, mut app) = harness(cx, false);
            app.click("Wi-Fi");
            assert_eq!(toggles.get(), 1);
            assert_eq!(focused(&app).as_deref(), Some("Wi-Fi"));
        });
    }

    #[test]
    fn canonical_switch_supports_tab_enter_and_space() {
        let (_root, ()) = root(|cx| {
            let (toggles, _, mut app) = harness(cx, false);
            app.press(Key::Tab);
            app.press(Key::Enter);
            app.press(Key::Space);
            assert_eq!(toggles.get(), 2);
            assert_eq!(node(&app, Role::Switch).checked, Some(false));
        });
    }

    #[test]
    fn canonical_disabled_switch_is_inert_and_blocks_parent() {
        let (_root, ()) = root(|cx| {
            let (toggles, parent, mut app) = harness(cx, true);
            app.click("Wi-Fi");
            assert_eq!((toggles.get(), parent.get()), (0, 0));
            assert_eq!(focused(&app), None);
        });
    }

    #[test]
    fn disabled_switch_takes_no_focus_and_draws_no_ring() {
        let (_root, ()) = root(|cx| {
            let (_, _, mut app) = harness(cx, true);
            app.press(Key::Tab);
            assert_eq!(focused(&app), None);
            assert_eq!(focus_rings(&app), 0);
        });
    }

    #[test]
    fn focus_ring_hugs_the_track_when_the_switch_is_focused() {
        let (_root, ()) = root(|cx| {
            let (_, _, mut app) = harness(cx, false);
            app.press(Key::Tab);
            assert_eq!(focus_rings(&app), 1, "keyboard focus shows a ring");
        });
    }

    #[test]
    fn long_labels_preserve_track_size_in_narrow_containers() {
        let app = Harness::new(160.0, 100.0, |_| div().w(px(120.0)).child(Switch::new().id(Ids::S).label("A very long label that has to wrap somewhere")).into_view());
        let track = app.accessibility().into_iter().find(|node| node.role == Role::Switch).unwrap();
        assert!(track.bounds.width <= 120.0);
        let ops = format!("{:?}", app.paint().ops);
        assert!(ops.contains("width: 36.0"), "the 36px track keeps its width: {ops}");
    }

    #[test]
    fn label_prepaints_with_the_base_switch_content() {
        let app = Harness::new(300.0, 100.0, |_| Switch::new().id(Ids::S).label("Airplane mode").into_view());
        assert!(app.bounds("Airplane mode").x > app.bounds(Ids::S).x);
    }
}

// ------------------------------------------------------------------- radio

mod radio {
    use super::*;

    #[test]
    fn an_explicit_accessibility_label_replaces_the_visible_one() {
        let app = Harness::new(300.0, 100.0, |_| Radio::new().id(Ids::R).label("Small").accessibility_label("Small size").into_view());
        assert_eq!(node(&app, Role::Radio).name, "Small size");
    }

    #[test]
    fn a_group_chooses_one_and_moves_with_the_arrows() {
        let (_root, ()) = root(|cx| {
            let size = cx.signal(Some(0usize));
            let view = RadioGroup::vertical().id(Ids::Size).option(0, "Small").option(1, "Medium").option(2, "Large").value(size).into_view();
            let mut app = Harness::mount(cx, 300.0, 200.0, view);
            app.click("Large");
            assert_eq!(size.get(), Some(2));
            let checked: Vec<bool> = app.accessibility().into_iter().filter(|node| node.role == Role::Radio).map(|node| node.checked == Some(true)).collect();
            assert_eq!(checked, [false, false, true], "exactly the chosen radio is checked");
            app.press(Key::Down);
            assert_eq!(size.get(), Some(0), "Down wraps to the first");
            app.press(Key::Up);
            assert_eq!(size.get(), Some(2), "Up wraps to the last");
            assert_eq!(node(&app, Role::RadioGroup).role, Role::RadioGroup);
        });
    }

    #[test]
    fn a_disabled_group_does_not_change() {
        let (_root, ()) = root(|cx| {
            let size = cx.signal(Some(0usize));
            let view = RadioGroup::horizontal().id(Ids::Size).option(0, "S").option(1, "M").value(size).disabled(true).into_view();
            let mut app = Harness::mount(cx, 300.0, 200.0, view);
            app.click("M");
            assert_eq!(size.get(), Some(0));
        });
    }
}

// ---------------------------------------------------- progress and slider

mod slider {
    use super::*;

    /// The thumb sits centered on the value, on the track's middle: its
    /// `left: share; margin-left: -8px` is the CSS idiom, and the engine now
    /// moves absolute boxes by their margins.
    #[test]
    fn the_thumb_is_centered_on_the_value() {
        let (_root, ()) = root(|cx| {
            let volume = cx.signal(40.0f32);
            let view = div().w(px(200.0)).p_4().child(Slider::new(volume).id(Ids::Volume).max(100.0)).into_view();
            let app = Harness::mount(cx, 300.0, 100.0, view);
            let slider = app.bounds(Ids::Volume);
            // The thumb: the quad with a 2px border all round.
            let thumb = app.paint().ops.iter().find_map(|op| match op {
                craft_ui::paint::PaintOp::Quad { bounds, border, .. } if *border == [2.0; 4] => Some(*bounds),
                _ => None,
            });
            let thumb = thumb.expect("a thumb");
            assert_eq!(thumb.x + thumb.width / 2.0, slider.x + slider.width * 0.4, "centered on the fill's end: {thumb:?} in {slider:?}");
            assert_eq!(thumb.y + thumb.height / 2.0, slider.y + slider.height / 2.0, "on the track's middle");
        });
    }

    #[test]
    fn pointer_updates_the_migrated_state() {
        let (_root, ()) = root(|cx| {
            let volume = cx.signal(0.0f32);
            let view = div().w(px(200.0)).p_4().child(Slider::new(volume).id(Ids::Volume).max(100.0).step(10.0)).into_view();
            let mut app = Harness::mount(cx, 300.0, 100.0, view);
            let track = app.bounds(Ids::Volume);
            app.click((track.x + track.width * 0.72, track.y + track.height / 2.0));
            assert_eq!(volume.get(), 70.0, "a press sets the value under the pointer, on the step grid");
            app.drag((track.x + track.width * 0.3, track.y + track.height / 2.0), (track.x + track.width * 2.0, track.y + 4.0));
            assert_eq!(volume.get(), 100.0, "dragging past the end stops at the maximum");
            app.press(Key::Tab);
            app.press(Key::Left);
            assert_eq!(volume.get(), 90.0, "Left steps down");
            app.press(Key::Home);
            assert_eq!(volume.get(), 0.0);
        });
    }

    #[test]
    fn disabled_slider_is_inert() {
        let (_root, ()) = root(|cx| {
            let volume = cx.signal(50.0f32);
            let view = div().w(px(200.0)).child(Slider::new(volume).id(Ids::Volume).disabled(true)).into_view();
            let mut app = Harness::mount(cx, 300.0, 100.0, view);
            let track = app.bounds(Ids::Volume);
            app.click((track.x + 2.0, track.y + track.height / 2.0));
            app.press(Key::Tab);
            app.press(Key::End);
            assert_eq!(volume.get(), 50.0);
        });
    }

    #[test]
    fn progress_fills_its_share_and_follows_its_value() {
        let (_root, ()) = root(|cx| {
            let done = cx.signal(25.0f32);
            let view = div().w(px(200.0)).child(Progress::new().value(done)).into_view();
            let app = Harness::mount(cx, 300.0, 100.0, view);
            let fill = |app: &Harness| format!("{:?}", app.paint().ops).matches("width: 50.0").count();
            assert!(fill(&app) > 0, "a quarter of 200px");
            done.set(150.0);
            assert!(format!("{:?}", app.paint().ops).contains("width: 200.0"), "clamped to full");
            assert_eq!(node(&app, Role::ProgressBar).role, Role::ProgressBar);
        });
    }
}

mod alert {
    use super::*;

    #[test]
    fn alerts_are_announced_with_their_title_and_message() {
        let app = Harness::new(400.0, 200.0, |_| v_flex().child(Alert::warning("Your trial ends in 3 days.").title("Heads up")).into_view());
        assert!(app.exists("Heads up") && app.exists("Your trial ends in 3 days."));
        assert_eq!(node(&app, Role::Alert).role, Role::Alert);
        assert!(format!("{:?}", app.paint().ops).contains(IconName::TriangleAlert.path()));
    }
}

fn nodes(app: &Harness, role: Role) -> Vec<craft_ui::a11y::A11yNode> {
    app.accessibility().into_iter().filter(|node| node.role == role).collect()
}

mod checkbox_base {
    use super::*;

    // gpui-base: checkbox.rs
    #[test]
    fn indeterminate_activation_becomes_checked() {
        let (_root, ()) = root(|cx| {
            let reported = cx.signal(None::<bool>);
            let view = Checkbox::new().id(Ids::All).label("Select all").indeterminate(true).checked(controlled(false, move |on| reported.set(Some(on)))).into_view();
            let mut app = Harness::mount(cx, 300.0, 100.0, view);
            assert_eq!(node(&app, Role::Checkbox).checked, Some(false), "mixed is not reported as checked");
            assert!(format!("{:?}", app.paint().ops).contains(IconName::Minus.path()));
            app.click("Select all");
            assert_eq!(reported.get(), Some(true));
        });
    }

    #[test]
    fn accessibility_exposes_role_label_and_all_toggle_states() {
        let app = Harness::new(300.0, 200.0, |_| {
            v_flex().child(Checkbox::new().id(Ids::A).label("Off")).child(Checkbox::new().id(Ids::B).label("On").checked(true)).child(Checkbox::new().id(Ids::C).label("Disabled").disabled(true)).into_view()
        });
        let boxes = nodes(&app, Role::Checkbox);
        let summary: Vec<(&str, Option<bool>, bool)> = boxes.iter().map(|node| (node.name.as_str(), node.checked, node.disabled)).collect();
        assert_eq!(summary, [("Off", Some(false), false), ("On", Some(true), false), ("Disabled", Some(false), true)]);
    }

    #[test]
    fn controlled_state_and_styling_are_application_owned() {
        let (_root, ()) = root(|cx| {
            // No handler: a click asks, and nothing answers, so it stays.
            let view = Checkbox::new().id(Ids::C).label("Controlled").checked(true).into_view();
            let mut app = Harness::mount(cx, 300.0, 100.0, view);
            app.click("Controlled");
            assert_eq!(node(&app, Role::Checkbox).checked, Some(true));
        });
    }
}

mod progress_base {
    use super::*;

    // gpui-base: progress.rs
    #[test]
    fn clamps_and_projects_numeric_accessibility() {
        let app = Harness::new(300.0, 100.0, |_| v_flex().w(px(200.0)).child(Progress::new().value(140.0)).child(Progress::new().value(-5.0)).child(Progress::new().value(42.0)).into_view());
        let values: Vec<_> = nodes(&app, Role::ProgressBar).into_iter().map(|node| node.value).collect();
        assert_eq!(values, [Some([100.0, 0.0, 100.0]), Some([0.0, 0.0, 100.0]), Some([42.0, 0.0, 100.0])]);
    }

    #[test]
    fn indeterminate_progress_omits_numeric_value() {
        let app = Harness::new(300.0, 100.0, |_| Progress::new().indeterminate().into_view());
        assert_eq!(node(&app, Role::ProgressBar).value, None);
    }

    #[test]
    fn progress_projects_its_accessible_name() {
        let app = Harness::new(300.0, 100.0, |_| Progress::new().value(10.0).accessibility_label("Uploading").into_view());
        assert_eq!(node(&app, Role::ProgressBar).name, "Uploading");
    }

    // gpui-base: slider.rs
    #[test]
    fn a_disabled_thumb_marks_its_node_disabled() {
        let (_root, ()) = root(|cx| {
            let value = cx.signal(30.0f32);
            let app = Harness::mount(cx, 300.0, 100.0, Slider::new(value).id(Ids::S).disabled(true).into_view());
            let slider = node(&app, Role::Slider);
            assert!(slider.disabled && !slider.focusable);
            assert_eq!(slider.value, Some([30.0, 0.0, 100.0]));
        });
    }

    #[test]
    fn accessibility_steps_land_on_the_step_grid() {
        let (_root, ()) = root(|cx| {
            let value = cx.signal(13.0f32);
            let mut app = Harness::mount(cx, 300.0, 100.0, Slider::new(value).id(Ids::S).min(3.0).max(53.0).step(5.0).into_view());
            app.press(Key::Tab);
            app.press(Key::Right);
            assert_eq!(value.get(), 18.0, "13 + 5, on the grid from 3");
            app.press(Key::End);
            app.press(Key::Right);
            assert_eq!(value.get(), 53.0, "stays at the maximum");
        });
    }
}

mod tabs {
    use super::*;

    fn bar<'a>(cx: Cx<'a>) -> (&'a Signal<usize>, &'a Cell<u32>, Harness) {
        let selected = cx.signal(0usize);
        let tab_clicks = cx.alloc(Cell::new(0));
        let bar = TabBar::new().id(Ids::Tabs)
            .selected(selected)
            .child(Tab::new(0).label("Account").on_click(move |_| tab_clicks.set(tab_clicks.get() + 1)))
            .child(Tab::new(1).label("Password").on_click(move |_| tab_clicks.set(tab_clicks.get() + 1)))
            .child(Tab::new(2).label("Billing").disabled(true).on_click(move |_| tab_clicks.set(tab_clicks.get() + 1)))
            .child(Tab::new(3).label("Team"));
        (selected, tab_clicks, Harness::mount(cx, 600.0, 100.0, bar.into_view()))
    }

    // gpui-component: tab/tab.rs
    #[test]
    fn a11y_label_defaults_to_visible_label() {
        let app = Harness::new(400.0, 100.0, |_| TabBar::new().id(Ids::T).child(Tab::new(0).label("General")).into_view());
        assert_eq!(node(&app, Role::Tab).name, "General");
    }

    #[test]
    fn explicit_a11y_label_overrides_visible_label() {
        let app = Harness::new(400.0, 100.0, |_| TabBar::new().id(Ids::T).child(Tab::new(0).icon(IconName::Settings).accessibility_label("Settings")).into_view());
        assert_eq!(node(&app, Role::Tab).name, "Settings");
    }

    // gpui-component: tab/tab_bar.rs. GPUI-Kit's bar callback replaced the
    // tabs' own; here the bar's value is a model, and a tab still hears its
    // click after the bar selects it.
    #[test]
    fn choosing_a_tab_selects_its_value_and_the_tab_hears_its_click() {
        let (_root, ()) = root(|cx| {
            let (selected, tab_clicks, mut app) = bar(cx);
            app.click("Password");
            assert_eq!((selected.get(), tab_clicks.get()), (1, 1));
            let chosen: Vec<_> = nodes(&app, Role::Tab).into_iter().map(|tab| tab.selected).collect();
            assert_eq!(chosen, [Some(false), Some(true), Some(false), Some(false)]);
        });
    }

    #[test]
    fn a_bar_without_a_model_keeps_its_own_selection() {
        let mut app = Harness::new(600.0, 100.0, |_| TabBar::new().child(Tab::new("a").label("A")).child(Tab::new("b").label("B")).into_view());
        app.click("B");
        let chosen: Vec<_> = nodes(&app, Role::Tab).into_iter().map(|tab| tab.selected).collect();
        assert_eq!(chosen, [Some(false), Some(true)]);
    }

    #[test]
    fn disabled_tab_suppresses_selection_and_its_click() {
        let (_root, ()) = root(|cx| {
            let (selected, tab_clicks, mut app) = bar(cx);
            app.click("Billing");
            assert_eq!((selected.get(), tab_clicks.get()), (0, 0));
            assert!(nodes(&app, Role::Tab)[2].disabled);
        });
    }

    #[test]
    fn prefix_content_and_suffix_keep_their_order() {
        let app = Harness::new(600.0, 100.0, |_| TabBar::new().id(Ids::T).prefix("Before").child(Tab::new(0).label("Tab")).suffix("After").into_view());
        let (before, tab, after) = (app.bounds("Before"), app.bounds("Tab"), app.bounds("After"));
        assert!(before.x < tab.x && tab.x < after.x);
    }

    // gpui-base: tabs.rs
    #[test]
    fn tabs_exposes_tab_list_role() {
        let app = Harness::new(400.0, 100.0, |_| TabBar::new().id(Ids::T).child(Tab::new(0).label("One")).into_view());
        assert_eq!(nodes(&app, Role::TabList).len(), 1);
    }

    #[test]
    fn arrows_move_the_one_tab_stop_and_skip_disabled_tabs() {
        let (_root, ()) = root(|cx| {
            let (selected, _, mut app) = bar(cx);
            let stops: Vec<bool> = nodes(&app, Role::Tab).into_iter().map(|tab| tab.focusable && !tab.skip_tab).collect();
            assert_eq!(stops, [true, false, false, false], "only the selected tab is a Tab stop");
            app.press(Key::Tab);
            assert_eq!(focused(&app).as_deref(), Some("Account"));
            app.press(Key::Right);
            app.press(Key::Right);
            assert_eq!((selected.get(), focused(&app).as_deref()), (3, Some("Team")), "Billing is skipped");
            app.press(Key::Right);
            assert_eq!(selected.get(), 0, "wraps");
            app.press(Key::End);
            assert_eq!(selected.get(), 3);
            app.press(Key::Home);
            assert_eq!(selected.get(), 0);
            app.press(Key::Tab);
            assert_ne!(focused(&app).as_deref(), Some("Password"), "Tab leaves the tab list");
        });
    }
}

mod radio_group {
    use super::*;

    #[test]
    fn a_group_has_one_tab_stop_and_arrows_move_focus() {
        let (_root, ()) = root(|cx| {
            let size = cx.signal(Some(1usize));
            let view = v_flex().child(RadioGroup::vertical().id(Ids::Size).option(0, "Small").option(1, "Medium").option(2, "Large").value(size)).child(Button::new().id(Ids::After).label("After")).into_view();
            let mut app = Harness::mount(cx, 300.0, 200.0, view);
            app.press(Key::Tab);
            assert_eq!(focused(&app).as_deref(), Some("Medium"), "Tab lands on the chosen radio");
            app.press(Key::Down);
            assert_eq!((size.get(), focused(&app).as_deref()), (Some(2), Some("Large")));
            app.press(Key::Tab);
            assert_eq!(focused(&app).as_deref(), Some("After"));
        });
    }

    // gpui-base: radio.rs
    #[test]
    fn checked_and_disabled_radios_are_inert() {
        let (_root, ()) = root(|cx| {
            let clicks = cx.alloc(Cell::new(0));
            let view = v_flex().child(Radio::new().id(Ids::A).label("Checked").checked(controlled(true, move |_| clicks.set(clicks.get() + 1)))).child(Radio::new().id(Ids::B).label("Disabled").disabled(true).checked(controlled(false, move |_| clicks.set(clicks.get() + 1)))).into_view();
            let mut app = Harness::mount(cx, 300.0, 200.0, view);
            app.click("Checked");
            app.click("Disabled");
            assert_eq!(clicks.get(), 0);
        });
    }

    #[test]
    fn pointer_and_keyboard_activation_fire_once() {
        let (_root, ()) = root(|cx| {
            let clicks = cx.alloc(Cell::new(0));
            let view = Radio::new().id(Ids::A).label("Pick").checked(controlled(false, move |_| clicks.set(clicks.get() + 1))).into_view();
            let mut app = Harness::mount(cx, 300.0, 100.0, view);
            app.click("Pick");
            app.press(Key::Enter);
            app.press(Key::Space);
            assert_eq!(clicks.get(), 3);
        });
    }
}

mod accordion {
    use super::*;

    #[derive(Clone, Copy, PartialEq, Debug)]
    enum Section {
        First,
        Second,
        Third,
    }

    fn accordion<'a>(cx: Cx<'a>, multiple: bool) -> (&'a Signal<Vec<Section>>, Harness) {
        let open = cx.signal(vec![Section::First]);
        let view = Accordion::new().id(Ids::Acc)
            .multiple(multiple)
            .open(open)
            .w(px(240.0))
            .item(Section::First, |item| item.title("First").content(|_| div().id(Ids::FirstContent).h(px(40.0)).into_view()))
            .item(Section::Second, |item| item.title("Second").content(|_| div().id(Ids::SecondContent).h(px(60.0)).into_view()))
            .item(Section::Third, |item| item.title("Third").disabled(true).content(|_| "third".into_view()))
            .into_view();
        (open, Harness::mount(cx, 400.0, 400.0, view))
    }

    // gpui-component: accordion.rs
    #[test]
    fn expanded_panel_keeps_content_between_its_header_and_the_next_item() {
        let (_root, ()) = root(|cx| {
            let (_, app) = accordion(cx, false);
            let (first, content, second) = (app.bounds("First"), app.bounds(Ids::FirstContent), app.bounds("Second"));
            assert!(first.y < content.y);
            assert!(content.y + content.height <= second.y);
        });
    }

    #[test]
    fn settled_closed_panel_unmounts_its_content() {
        let (_root, ()) = root(|cx| {
            let (open, mut app) = accordion(cx, true);
            assert!(!app.exists(Ids::SecondContent));
            open.update(|open| open.push(Section::Second));
            assert_eq!(app.bounds(Ids::SecondContent).height, 60.0, "the model opens it");
            open.update(|open| open.retain(|section| *section != Section::Second));
            app.advance(500.0);
            assert!(!app.exists(Ids::SecondContent), "closed content is unmounted");
        });
    }

    // gpui-base: accordion.rs
    #[test]
    fn trigger_projects_expanded_accessibility_state() {
        let (_root, ()) = root(|cx| {
            let (_, mut app) = accordion(cx, false);
            let expanded = |app: &Harness| nodes(app, Role::Button).into_iter().map(|node| node.expanded).collect::<Vec<_>>();
            assert_eq!(expanded(&app), [Some(true), Some(false), Some(false)]);
            app.click("Second");
            assert_eq!(expanded(&app), [Some(false), Some(true), Some(false)], "one open at a time");
        });
    }

    #[test]
    fn pointer_requests_next_controlled_state_and_respects_disabled() {
        let (_root, ()) = root(|cx| {
            let (_, mut app) = accordion(cx, true);
            app.click("Second");
            app.click("Third");
            assert!(app.exists(Ids::FirstContent) && app.exists(Ids::SecondContent), "multiple stay open");
            assert!(!app.exists("third"), "disabled does not open");
            app.press(Key::Tab);
            app.press(Key::Enter);
            assert!(!app.exists(Ids::FirstContent), "Enter closes the focused section");
        });
    }

    // gpui-component: collapsible.rs / gpui-base: collapsible.rs
    #[test]
    fn content_is_only_rendered_while_open() {
        let (_root, ()) = root(|cx| {
            let open = cx.signal(false);
            let view = Collapsible::new().open(open).trigger(Button::new().id(Ids::More).label("More").on_click(move |_| open.update(|open| *open = !*open))).content(|_| div().id(Ids::MoreContent).h(px(30.0)).into_view()).into_view();
            let mut app = Harness::mount(cx, 300.0, 200.0, view);
            assert!(!app.exists(Ids::MoreContent));
            app.click("More");
            let (trigger, content) = (app.bounds("More"), app.bounds(Ids::MoreContent));
            assert!(content.y >= trigger.y + trigger.height - 8.0, "content sits below the trigger");
            app.click("More");
            assert!(!app.exists(Ids::MoreContent));
        });
    }
}

mod navigation {
    use super::*;

    // gpui-base: pagination.rs
    #[test]
    fn exposes_a_named_navigation_landmark() {
        let app = Harness::new(600.0, 100.0, |_| Pagination::new().id(Ids::P).total_pages(5).accessibility_label("Search results pages").into_view());
        assert_eq!(node(&app, Role::Navigation).name, "Search results pages");
    }

    #[test]
    fn pages_previous_and_next_request_changes() {
        let (_root, ()) = root(|cx| {
            let page = cx.signal(1usize);
            let view = Pagination::new().id(Ids::P).page(page).total_pages(20).into_view();
            let mut app = Harness::mount(cx, 700.0, 100.0, view);
            assert!(nodes(&app, Role::Button).iter().any(|b| b.name == "Previous" && b.disabled), "no previous page from page 1");
            app.click("3");
            assert_eq!(page.get(), 3);
            app.click("Next");
            assert_eq!(page.get(), 4);
            app.click(Id::new(Ids::P).child(Part::Ellipsis(6, 20)));
            assert_eq!(page.get(), 6, "an ellipsis jumps to the nearest hidden page");
            app.click("20");
            app.click("Next");
            assert_eq!(page.get(), 20, "no page after the last");
        });
    }

    /// Enter on a page number or an ellipsis rebuilds the buttons; the
    /// keyboard's focus follows to the new current page instead of being
    /// lost with the button it was on.
    #[test]
    fn keyboard_focus_follows_the_page_it_chose() {
        let (_root, ()) = root(|cx| {
            let page = cx.signal(1usize);
            let view = Pagination::new().id(Ids::P).page(page).total_pages(24).into_view();
            let mut app = Harness::mount(cx, 700.0, 100.0, view);
            while focused(&app).as_deref() != Some("2") {
                app.press(Key::Tab);
            }
            app.press(Key::Enter);
            assert_eq!(page.get(), 2);
            assert_eq!(focused(&app).as_deref(), Some("2"), "focus stays on page 2");
            // Tab to the ellipsis after the visible pages, then choose it.
            while !focused(&app).is_some_and(|name| name.starts_with("Ellipsis") || name.starts_with("Page")) {
                app.press(Key::Tab);
            }
            app.press(Key::Enter);
            let now = page.get();
            assert!(now > 2, "the ellipsis jumped ahead");
            assert_eq!(focused(&app), Some(now.to_string()), "focus moves to the page it jumped to");
        });
    }

    #[test]
    fn breadcrumb_steps_are_links_but_the_last() {
        let (_root, ()) = root(|cx| {
            let went = cx.signal("");
            let view = Breadcrumb::new().child(BreadcrumbItem::new("Home").on_click(move |_| went.set("home"))).child(BreadcrumbItem::new("Library").on_click(move |_| went.set("library"))).child(BreadcrumbItem::new("Data").on_click(move |_| went.set("data"))).into_view();
            let mut app = Harness::mount(cx, 500.0, 100.0, view);
            let links: Vec<String> = nodes(&app, Role::Link).into_iter().map(|link| link.name).collect();
            assert_eq!(links, ["Home", "Library"]);
            app.click("Data");
            assert_eq!(went.get(), "");
            app.click("Library");
            assert_eq!(went.get(), "library");
            assert!(app.bounds("Home").x < app.bounds("Library").x);
        });
    }
}

mod display {
    use super::*;

    #[test]
    fn description_items_fill_their_span_of_the_row() {
        let app = Harness::new(600.0, 300.0, |_| {
            DescriptionList::new().columns(3).bordered(false).w(px(600.0)).item("Name", "Ada", 1).item("Email", "ada@example.com", 2).item("Address", "1 Analytical Way", 3).into_view()
        });
        let (name, email, address) = (app.bounds("Name"), app.bounds("Email"), app.bounds("Address"));
        assert_eq!(name.y, email.y, "the first two share a row");
        assert!(address.y > name.y, "a full-width item starts a new row");
        assert!((email.x - name.x - 200.0).abs() < 1.0, "a one-column item takes a third");
    }

    // gpui-component: empty.rs
    #[test]
    fn test_empty_builder() {
        let app = Harness::new(400.0, 300.0, |_| Empty::new().title("Replaced title").description("Replaced description").icon(IconName::Inbox).title("Title").description("Description").child(Button::new().id(Ids::B).label("Action")).into_view());
        assert!(app.exists("Title") && app.exists("Description") && app.exists("Action"));
        assert!(!app.exists("Replaced title") && !app.exists("Replaced description"), "a later setter replaces an earlier one");
        assert!(app.bounds("Title").y < app.bounds("Description").y && app.bounds("Description").y < app.bounds("Action").y);
    }

    #[test]
    fn media_keeps_intrinsic_width_and_slot_alignment() {
        let app = Harness::new(400.0, 300.0, |_| Empty::new().media(div().id(Ids::Media).size_10()).title("Nothing here").into_view());
        let (media, title) = (app.bounds(Ids::Media), app.bounds("Nothing here"));
        assert_eq!(media.width, 40.0);
        assert!(((media.x + media.width / 2.0) - (title.x + title.width / 2.0)).abs() < 1.0, "centered on the title");
    }

    #[test]
    fn group_box_titles_a_group() {
        let app = Harness::new(400.0, 300.0, |_| GroupBox::new().title("Notifications").outline().child("Email").into_view());
        assert!(app.bounds("Notifications").y < app.bounds("Email").y);
        assert_eq!(nodes(&app, Role::Group).len(), 1);
    }
}

mod dialog {
    use super::*;
    use std::cell::RefCell;

    /// A button that opens a dialog, and a button beside it.
    /// A page with a dialog, with motion reduced so entrances settle on
    /// their first frame, as GPUI-Kit's dialog tests set up their window.
    fn page<'a>(cx: Cx<'a>, dialog: impl FnOnce(&'a Signal<bool>) -> View<'a>) -> (&'a Signal<bool>, &'a Cell<u32>, Harness) {
        craft_ui::motion::set_reduced_motion(true);
        flush();
        let open = cx.signal(false);
        let beneath = cx.alloc(Cell::new(0));
        let view = v_flex()
            .p_4()
            .gap_2()
            .child(Button::new().id(Ids::Open).label("Open").on_click(move |_| open.set(true)))
            .child(Button::new().id(Ids::Beneath).label("Beneath").on_click(move |_| beneath.set(beneath.get() + 1)))
            .child(dialog(open))
            .into_view();
        (open, beneath, Harness::mount(cx, 800.0, 600.0, view))
    }

    fn simple<'a>(open: &'a Signal<bool>) -> View<'a> {
        Dialog::new(open).id(Ids::D)
            .title("Edit profile")
            .description("Make changes to your profile.")
            .content(|cx| {
                let name = cx.signal(String::new());
                v_flex().gap_2().child(TextInput::new(name).id(Ids::Name).placeholder("Name")).into_view()
            })
            .footer(move |_| Button::new().id(Ids::Save).label("Save").on_click(move |_| open.set(false)).into_view())
            .into_view()
    }

    // gpui-base: dialog.rs
    #[test]
    fn a_dialog_takes_an_accessible_name() {
        let (_root, ()) = root(|cx| {
            let (open, _, app) = page(cx, simple);
            assert!(nodes(&app, Role::Dialog).is_empty());
            open.set(true);
            assert_eq!(node(&app, Role::Dialog).name, "Edit profile");
        });
    }

    #[test]
    fn close_trigger_supplies_accessible_button() {
        let (_root, ()) = root(|cx| {
            let (open, _, mut app) = page(cx, simple);
            open.set(true);
            assert!(nodes(&app, Role::Button).iter().any(|b| b.name == "Close"));
            app.click(Id::new(Ids::D).child(Part::Close));
            assert!(!open.get());
        });
    }

    #[test]
    fn close_trigger_activates_once_and_respects_cancel_veto() {
        let (_root, ()) = root(|cx| {
            let requests = cx.alloc(RefCell::new(Vec::new()));
            let allow = cx.alloc(Cell::new(false));
            let (open, _, mut app) = page(cx, move |open| {
                Dialog::new(open).id(Ids::D)
                    .title("Unsaved changes")
                    .on_close_request(move |reason| {
                        requests.borrow_mut().push(reason);
                        allow.get()
                    })
                    .into_view()
            });
            open.set(true);
            app.click(Id::new(Ids::D).child(Part::Close));
            assert!(open.get(), "vetoed");
            allow.set(true);
            app.click(Id::new(Ids::D).child(Part::Close));
            assert!(!open.get());
            assert_eq!(*requests.borrow(), [CloseReason::CloseButton, CloseReason::CloseButton], "once per activation");
        });
    }

    #[test]
    fn trigger_opens_shared_handle_and_reports_reason() {
        let (_root, ()) = root(|cx| {
            let reasons = cx.alloc(RefCell::new(Vec::new()));
            let (open, _, mut app) = page(cx, move |open| Dialog::new(open).id(Ids::D).title("T").on_close_request(move |reason| {
                reasons.borrow_mut().push(reason);
                true
            }).into_view());
            app.click("Open");
            assert!(open.get());
            app.press(Key::Escape);
            app.click("Open");
            app.click((4.0, 590.0));
            assert_eq!(*reasons.borrow(), [CloseReason::Escape, CloseReason::Backdrop]);
            assert!(!open.get());
        });
    }

    #[test]
    fn the_backdrop_fills_the_host() {
        let (_root, ()) = root(|cx| {
            let (open, beneath, mut app) = page(cx, simple);
            open.set(true);
            let target = app.bounds("Beneath");
            app.click((target.x + 4.0, target.y + 4.0));
            assert_eq!(beneath.get(), 0, "the backdrop covers what is beneath");
            assert!(!open.get(), "and a press on it closes the dialog");
        });
    }

    #[test]
    fn pressing_the_popup_does_not_dismiss() {
        let (_root, ()) = root(|cx| {
            let (open, _, mut app) = page(cx, simple);
            open.set(true);
            app.click("Make changes to your profile.");
            assert!(open.get());
        });
    }

    #[test]
    fn the_popup_is_centered_by_default() {
        let (_root, ()) = root(|cx| {
            let (open, _, app) = page(cx, |open| Dialog::new(open).id(Ids::D).title("Centered").width(400.0).centered().into_view());
            open.set(true);
            let panel = app.bounds(Ids::D);
            assert!((panel.x + panel.width / 2.0 - 400.0).abs() < 1.0, "{panel:?}");
            assert!((panel.y + panel.height / 2.0 - 300.0).abs() < 1.0, "{panel:?}");
        });
    }

    // gpui-component: dialog/dialog.rs
    #[test]
    fn a_dialog_larger_than_the_window_stays_inside_it() {
        let (_root, ()) = root(|cx| {
            let (open, _, app) = page(cx, |open| Dialog::new(open).id(Ids::D).title("Wide").width(1400.0).into_view());
            open.set(true);
            let panel = app.bounds(Ids::D);
            assert!(panel.x >= 0.0 && panel.x + panel.width <= 800.0, "{panel:?}");
        });
    }

    #[test]
    fn closing_the_top_dialog_leaves_the_one_below_mounted() {
        let (_root, ()) = root(|cx| {
            let second = cx.signal(false);
            let (open, _, mut app) = page(cx, move |open| {
                v_flex()
                    .child(Dialog::new(open).id(Ids::First).title("First").content(move |_| Button::new().id(Ids::More).label("More").on_click(move |_| second.set(true)).into_view()))
                    .child(Dialog::new(second).id(Ids::Second).title("Second"))
                    .into_view()
            });
            open.set(true);
            app.click("More");
            assert_eq!(nodes(&app, Role::Dialog).len(), 2);
            app.press(Key::Escape);
            assert!(open.get() && !second.get(), "Escape closes the top one");
            assert_eq!(focused(&app).as_deref(), Some("More"), "focus returns to what opened it");
        });
    }

    #[test]
    fn closing_dialog_does_not_block_input_beneath_it() {
        let (_root, ()) = root(|cx| {
            let (open, beneath, mut app) = page(cx, simple);
            open.set(true);
            app.press(Key::Escape);
            app.click("Beneath");
            assert_eq!(beneath.get(), 1);
        });
    }

    #[test]
    fn focus_moves_in_cycles_inside_and_returns_to_the_trigger() {
        let (_root, ()) = root(|cx| {
            let (open, _, mut app) = page(cx, simple);
            app.press(Key::Tab);
            assert_eq!(focused(&app).as_deref(), Some("Open"));
            app.press(Key::Enter);
            assert!(open.get());
            assert_eq!(focused(&app).as_deref(), Some("Name"), "focus moves to the first field");
            let mut seen = Vec::new();
            for _ in 0..4 {
                app.press(Key::Tab);
                seen.push(focused(&app).unwrap_or_default());
            }
            assert_eq!(seen, ["Save", "Close", "Name", "Save"], "Tab cycles inside the dialog");
            app.press(Key::Escape);
            assert_eq!(focused(&app).as_deref(), Some("Open"), "focus returns to the trigger");
        });
    }

    // gpui-base: alert_dialog.rs
    #[test]
    fn backdrop_is_not_closable_by_default() {
        let (_root, ()) = root(|cx| {
            let confirmed = cx.alloc(Cell::new(false));
            let (open, _, mut app) = page(cx, move |open| {
                AlertDialog::new(open).id(Ids::Delete)
                    .title("Delete project?")
                    .description("This can't be undone.")
                    .ok_text("Delete")
                    .danger()
                    .on_ok(move || {
                        confirmed.set(true);
                        true
                    })
                    .into_view()
            });
            open.set(true);
            assert_eq!(node(&app, Role::AlertDialog).name, "Delete project?");
            app.click((4.0, 590.0));
            assert!(open.get(), "the backdrop does not close it");
            assert_eq!(focused(&app).as_deref(), Some("Cancel"), "the safe choice has focus");
            // Unlike GPUI-Kit's, Escape cancels it (WAI-ARIA's alert dialog
            // pattern), never confirming.
            app.press(Key::Escape);
            assert!(!open.get() && !confirmed.get(), "Escape cancels");
            open.set(true);
            app.click("Delete");
            assert!(confirmed.get() && !open.get());
        });
    }

    // gpui-component: dialog/alert_dialog.rs
    #[test]
    fn the_direct_builders_match_button_props() {
        let (_root, ()) = root(|cx| {
            let (open, _, mut app) = page(cx, |open| AlertDialog::new(open).id(Ids::A).title("Sure?").ok_text("Yes").cancel_text(None).into_view());
            open.set(true);
            assert!(app.exists("Yes") && !app.exists("Cancel"));
            app.click("Yes");
            assert!(!open.get());
        });
    }

    #[test]
    fn escape_cancels_an_alert_but_its_backdrop_does_not() {
        let (_root, ()) = root(|cx| {
            let cancelled = cx.alloc(Cell::new(0));
            let (open, _, mut app) = page(cx, move |open| AlertDialog::new(open).id(Ids::A).title("Delete?").on_cancel(move || cancelled.set(cancelled.get() + 1)).into_view());
            open.set(true);
            app.click((5.0, 5.0));
            assert!(open.get(), "a press on the backdrop leaves the question open");
            app.press(Key::Escape);
            assert!(!open.get(), "Escape closes it");
            assert_eq!(cancelled.get(), 1, "as Cancel would: on_cancel ran");
        });
        let (_root, ()) = root(|cx| {
            let (open, _, mut app) = page(cx, |open| AlertDialog::new(open).id(Ids::A).title("Delete?").keyboard(false).into_view());
            open.set(true);
            app.press(Key::Escape);
            assert!(open.get(), "keyboard(false): Escape does nothing");
        });
    }

    // gpui-base: sheet.rs
    #[test]
    fn overlay_close_requests_then_notifies() {
        let (_root, ()) = root(|cx| {
            let reasons = cx.alloc(RefCell::new(Vec::new()));
            let (open, _, mut app) = page(cx, move |open| Sheet::new(open).id(Ids::S).title("Filters").on_close_request(move |reason| {
                reasons.borrow_mut().push(reason);
                true
            }).into_view());
            open.set(true);
            let panel = app.bounds(Ids::S);
            assert_eq!((panel.x + panel.width, panel.height), (800.0, 600.0), "against the right edge, full height");
            app.click((10.0, 10.0));
            assert_eq!(*reasons.borrow(), [CloseReason::Backdrop]);
            assert!(!open.get());
        });
    }

    #[test]
    fn non_closable_overlay_does_not_request_close() {
        let (_root, ()) = root(|cx| {
            let requests = cx.alloc(Cell::new(0));
            let (open, _, mut app) = page(cx, move |open| Sheet::new(open).id(Ids::S).edge(Edge::Left).overlay_closable(false).on_close_request(move |_| {
                requests.set(requests.get() + 1);
                true
            }).into_view());
            open.set(true);
            app.click((790.0, 10.0));
            assert_eq!(requests.get(), 0);
            assert!(open.get());
        });
    }

    #[test]
    fn escape_uses_the_same_close_order_and_registers_focus_trap() {
        let (_root, ()) = root(|cx| {
            let (open, _, mut app) = page(cx, |open| Sheet::new(open).id(Ids::S).title("Filters").content(|_| Checkbox::new().id(Ids::C).label("Only open").into_view()).into_view());
            app.click("Open");
            assert_eq!(focused(&app).as_deref(), Some("Only open"));
            app.press(Key::Tab);
            app.press(Key::Tab);
            assert_eq!(focused(&app).as_deref(), Some("Only open"), "Tab stays in the sheet");
            app.press(Key::Escape);
            assert!(!open.get());
            assert_eq!(focused(&app).as_deref(), Some("Open"));
        });
    }
}

mod menu {
    use super::*;
    use std::cell::RefCell;

    fn dropdown<'a>(cx: Cx<'a>) -> (&'a RefCell<Vec<&'static str>>, &'a Signal<bool>, Harness) {
        let log = cx.alloc(RefCell::new(Vec::new()));
        let wrap = cx.signal(false);
        let view = v_flex()
            .p_4()
            .child(
                DropdownMenu::new().id(Ids::Actions)
                    .trigger(Button::new().id(Ids::ActionsTrigger).label("Actions").outline())
                    .menu(move |menu| {
                        menu.label("Edit")
                            .item(MenuItem::new("Rename").icon(IconName::Pencil).shortcut(craft_ui::shortcut!("f2")).on_click(move |_| log.borrow_mut().push("rename")))
                            .item(MenuItem::new("Duplicate").disabled(true).on_click(move |_| log.borrow_mut().push("duplicate")))
                            .separator()
                            .menu_with_check("Word wrap", wrap, move |_| wrap.update(|on| *on = !*on))
                            .item(MenuItem::new("⌫").accessibility_label("Delete").on_click(move |_| log.borrow_mut().push("delete")))
                    }),
            )
            .into_view();
        (log, wrap, Harness::mount(cx, 600.0, 400.0, view))
    }

    // gpui-component: menu/context_menu.rs, dropdown_menu.rs
    #[test]
    fn menu_takes_focus_before_its_first_frame() {
        let (_root, ()) = root(|cx| {
            let (_, _, mut app) = dropdown(cx);
            app.click("Actions");
            assert_eq!(focused(&app).as_deref(), Some("Rename"), "the first enabled item has focus as the menu opens");
            assert_eq!(nodes(&app, Role::Menu).len(), 1);
        });
    }

    #[test]
    fn shortcut_hint_is_painted_on_the_frame_the_menu_opens() {
        let (_root, ()) = root(|cx| {
            let (_, _, mut app) = dropdown(cx);
            app.click("Actions");
            assert!(app.exists("F2"));
        });
    }

    #[test]
    fn item_click_fires_once_from_rows_without_an_id() {
        let (_root, ()) = root(|cx| {
            let (log, _, mut app) = dropdown(cx);
            app.click("Actions");
            app.click("Rename");
            assert_eq!(*log.borrow(), ["rename"]);
            assert!(nodes(&app, Role::Menu).is_empty(), "choosing closes the menu");
        });
    }

    #[test]
    fn action_bubbles_from_trigger_and_focus_restores_on_dismiss() {
        let (_root, ()) = root(|cx| {
            let (_, _, mut app) = dropdown(cx);
            app.press(Key::Tab);
            app.press(Key::Enter);
            assert_eq!(focused(&app).as_deref(), Some("Rename"));
            app.press(Key::Escape);
            assert!(nodes(&app, Role::Menu).is_empty());
            assert_eq!(focused(&app).as_deref(), Some("Actions"), "focus goes back to the trigger");
        });
    }

    #[test]
    fn arrows_skip_disabled_items_and_enter_chooses() {
        let (_root, ()) = root(|cx| {
            let (log, wrap, mut app) = dropdown(cx);
            app.press(Key::Tab);
            app.press(Key::Down);
            assert_eq!(focused(&app).as_deref(), Some("Rename"), "Down on the trigger opens the menu");
            app.press(Key::Down);
            assert_eq!(focused(&app).as_deref(), Some("Word wrap"), "Duplicate is disabled");
            app.press(Key::Enter);
            assert!(wrap.get());
            app.press(Key::Enter);
            app.press(Key::End);
            assert_eq!(focused(&app).as_deref(), Some("Delete"));
            app.press(Key::Down);
            assert_eq!(focused(&app).as_deref(), Some("Rename"), "wraps");
            app.press(Key::Space);
            assert_eq!(*log.borrow(), ["rename"]);
            assert_eq!(focused(&app).as_deref(), Some("Actions"));
        });
    }

    #[test]
    fn checked_items_report_their_state() {
        let (_root, ()) = root(|cx| {
            let (_, wrap, mut app) = dropdown(cx);
            wrap.set(true);
            app.click("Actions");
            let items: Vec<_> = nodes(&app, Role::MenuItem).into_iter().map(|item| (item.name, item.checked, item.disabled)).collect();
            assert_eq!(
                items,
                [("Rename".to_string(), None, false), ("Duplicate".to_string(), None, true), ("Word wrap".to_string(), Some(true), false), ("Delete".to_string(), None, false)]
            );
        });
    }

    #[test]
    fn tab_closes_the_menu() {
        let (_root, ()) = root(|cx| {
            let (_, _, mut app) = dropdown(cx);
            app.click("Actions");
            app.press(Key::Tab);
            assert!(nodes(&app, Role::Menu).is_empty());
        });
    }

    // gpui-component: menu/menu_item.rs, popup_menu.rs
    #[test]
    fn aria_label_sets_accessible_name() {
        let (_root, ()) = root(|cx| {
            let (_, _, mut app) = dropdown(cx);
            app.click("Actions");
            assert!(nodes(&app, Role::MenuItem).iter().any(|item| item.name == "Delete"));
        });
    }

    #[test]
    fn popup_menu_item_a11y_label_uses_visible_label() {
        let (_root, ()) = root(|cx| {
            let (_, _, mut app) = dropdown(cx);
            app.click("Actions");
            assert_eq!(nodes(&app, Role::MenuItem)[0].name, "Rename");
        });
    }

    #[test]
    fn context_menu_opens_at_the_pointer() {
        let (_root, ()) = root(|cx| {
            let log = cx.alloc(RefCell::new(Vec::new()));
            let view = ContextMenu::new().id(Ids::Canvas).menu(move |menu| menu.menu("Paste", move |_| log.borrow_mut().push("paste"))).child(div().id(Ids::Area).size(px(300.0)).bg(colors().muted)).into_view();
            let mut app = Harness::mount(cx, 600.0, 400.0, view);
            app.right_click((120.0, 80.0));
            let menu = app.bounds(Id::new(Ids::Canvas).child(Part::Content));
            assert_eq!((menu.x, menu.y), (120.0, 80.0));
            assert_eq!(focused(&app).as_deref(), Some("Paste"));
            app.click((500.0, 350.0));
            assert!(!app.exists(Id::new(Ids::Canvas).child(Part::Content)), "a press outside closes it");
            app.right_click((40.0, 40.0));
            app.press(Key::Enter);
            assert_eq!(*log.borrow(), ["paste"]);
        });
    }
}

mod select {
    use super::*;

    const FRUIT: [&str; 5] = ["Apple", "Banana", "Cherry", "Durian", "Elderberry"];

    fn select<'a>(cx: Cx<'a>, initial: Option<&'static str>, configure: impl FnOnce(Select<'a, &'static str>) -> Select<'a, &'static str>) -> (&'a Signal<Option<&'static str>>, Harness) {
        let value = cx.signal(initial);
        let view = v_flex().p_4().gap_2().child(configure(Select::new(value).id(Ids::Fruit).items(FRUIT.to_vec()).placeholder("Pick a fruit"))).child(Button::new().id(Ids::After).label("After")).into_view();
        (value, Harness::mount(cx, 500.0, 500.0, view))
    }

    fn open(app: &Harness) -> bool {
        node(app, Role::Combobox).expanded == Some(true)
    }

    // gpui-base: select.rs
    #[test]
    fn arrows_open_and_transfer_focus_to_content() {
        let (_root, ()) = root(|cx| {
            let (_, mut app) = select(cx, Some("Cherry"), |s| s);
            app.press(Key::Tab);
            app.press(Key::Down);
            assert!(open(&app));
            assert_eq!(focused(&app).as_deref(), Some("Cherry"), "the chosen item has focus");
            app.press(Key::Down);
            assert_eq!(focused(&app).as_deref(), Some("Durian"));
            app.press(Key::Home);
            assert_eq!(focused(&app).as_deref(), Some("Apple"));
        });
    }

    #[test]
    fn confirm_opens_a_closed_select() {
        let (_root, ()) = root(|cx| {
            let (_, mut app) = select(cx, None, |s| s);
            app.press(Key::Tab);
            app.press(Key::Enter);
            assert!(open(&app));
            assert_eq!(focused(&app).as_deref(), Some("Apple"), "nothing chosen: the first item");
        });
    }

    #[test]
    fn space_opens_and_confirms_a_non_searchable_select() {
        let (_root, ()) = root(|cx| {
            let (value, mut app) = select(cx, None, |s| s);
            app.press(Key::Tab);
            app.press(Key::Space);
            app.press(Key::Down);
            app.press(Key::Space);
            assert_eq!(value.get(), Some("Banana"));
            assert!(!open(&app));
        });
    }

    #[test]
    fn space_in_a_select_search_input_remains_text() {
        let (_root, ()) = root(|cx| {
            let (value, mut app) = select(cx, None, |s| s.searchable(true));
            app.click(Ids::Fruit);
            app.type_text("elder ");
            assert!(open(&app), "typing a space does not choose");
            assert_eq!(value.get(), None);
            let shown: Vec<String> = nodes(&app, Role::Option).into_iter().map(|o| o.name).collect();
            assert!(shown.is_empty(), "'elder ' (with the space) matches nothing: {shown:?}");
            app.press(Key::Backspace);
            let shown: Vec<String> = nodes(&app, Role::Option).into_iter().map(|o| o.name).collect();
            assert_eq!(shown, ["Elderberry"]);
            app.press(Key::Enter);
            assert_eq!(value.get(), Some("Elderberry"), "Enter in the search field takes the first match");
        });
    }

    #[test]
    fn escape_closes_and_restores_trigger_focus() {
        let (_root, ()) = root(|cx| {
            let (value, mut app) = select(cx, Some("Banana"), |s| s);
            app.press(Key::Tab);
            app.press(Key::Enter);
            app.press(Key::Down);
            app.press(Key::Escape);
            assert!(!open(&app));
            assert_eq!(value.get(), Some("Banana"), "Escape chooses nothing");
            assert_eq!(node(&app, Role::Combobox).focused, true);
        });
    }

    #[test]
    fn disabled_select_is_not_keyboard_interactive() {
        let (_root, ()) = root(|cx| {
            let (_, mut app) = select(cx, None, |s| s.disabled(true));
            app.press(Key::Tab);
            assert_eq!(focused(&app).as_deref(), Some("After"), "Tab passes over it");
            app.click(Ids::Fruit);
            assert!(!open(&app));
            assert!(node(&app, Role::Combobox).disabled);
        });
    }

    #[test]
    fn projects_application_owned_accessible_state() {
        let (_root, ()) = root(|cx| {
            let (value, app) = select(cx, None, |s| s);
            let combo = node(&app, Role::Combobox);
            assert_eq!((combo.name.as_str(), combo.value_text.as_deref(), combo.expanded), ("Pick a fruit", Some(""), Some(false)));
            value.set(Some("Cherry"));
            assert_eq!(node(&app, Role::Combobox).value_text.as_deref(), Some("Cherry"));
        });
    }

    #[test]
    fn confirm_is_consumed_when_opening_and_accepting() {
        let (_root, ()) = root(|cx| {
            let submits = cx.alloc(Cell::new(0));
            let value = cx.signal(None::<&'static str>);
            let view = div().on_key_down(move |event| if event.key == Key::Enter { submits.set(submits.get() + 1) }).child(Select::new(value).id(Ids::Fruit).items(FRUIT.to_vec())).into_view();
            let mut app = Harness::mount(cx, 400.0, 400.0, view);
            app.press(Key::Tab);
            app.press(Key::Enter);
            app.press(Key::Enter);
            assert_eq!(value.get(), Some("Apple"));
            assert_eq!(submits.get(), 0, "neither Enter reaches the form");
        });
    }

    // gpui-component: select.rs
    #[test]
    fn an_explicit_accessibility_label_does_not_replace_the_placeholder() {
        let (_root, ()) = root(|cx| {
            let (_, app) = select(cx, None, |s| s.accessibility_label("Favorite fruit"));
            assert_eq!(node(&app, Role::Combobox).name, "Favorite fruit");
            assert!(app.exists("Pick a fruit"));
        });
    }

    #[test]
    fn test_select_initial_selection_seeds_cursor() {
        let (_root, ()) = root(|cx| {
            let (_, mut app) = select(cx, Some("Durian"), |s| s);
            app.click(Ids::Fruit);
            assert_eq!(focused(&app).as_deref(), Some("Durian"));
            let selected: Vec<_> = nodes(&app, Role::Option).into_iter().filter(|o| o.selected == Some(true)).map(|o| o.name).collect();
            assert_eq!(selected, ["Durian"]);
        });
    }

    #[test]
    fn test_select_set_selected_value_clears_search_query() {
        let (_root, ()) = root(|cx| {
            let (value, mut app) = select(cx, None, |s| s.searchable(true));
            app.click(Ids::Fruit);
            app.type_text("an");
            app.click("Banana");
            assert_eq!(value.get(), Some("Banana"));
            app.click(Ids::Fruit);
            assert_eq!(nodes(&app, Role::Option).len(), 5, "the search starts empty again");
        });
    }

    #[test]
    fn test_select_accessibility_value_tracks_placeholder_and_selection() {
        let (_root, ()) = root(|cx| {
            let (value, mut app) = select(cx, None, |s| s);
            assert!(app.exists("Pick a fruit"));
            app.click(Ids::Fruit);
            app.click("Cherry");
            assert!(!app.exists("Pick a fruit") && app.exists("Cherry"));
            assert_eq!(node(&app, Role::Combobox).value_text.as_deref(), Some("Cherry"));
            value.set(None);
            assert!(app.exists("Pick a fruit"));
        });
    }

    #[test]
    fn replacing_items_reconciles_the_cursor_and_selection() {
        let (_root, ()) = root(|cx| {
            let items = cx.signal(FRUIT.to_vec());
            let value = cx.signal(Some("Cherry"));
            let view = Select::new(value).id(Ids::Fruit).items(items).into_view();
            let mut app = Harness::mount(cx, 400.0, 400.0, view);
            items.set(vec!["Apple", "Cherry"]);
            app.advance(0.0);
            assert_eq!(value.get(), Some("Cherry"), "still listed: still chosen");
            items.set(vec!["Apple", "Banana"]);
            app.advance(0.0);
            assert_eq!(value.get(), None, "gone from the list: cleared");
            app.click(Ids::Fruit);
            assert_eq!(nodes(&app, Role::Option).len(), 2);
        });
    }

    #[test]
    fn disabled_items_cannot_be_confirmed() {
        let (_root, ()) = root(|cx| {
            let (value, mut app) = select(cx, None, |s| s.disabled_items(|item| *item == "Banana"));
            app.click(Ids::Fruit);
            app.click("Banana");
            assert_eq!(value.get(), None);
            app.press(Key::Down);
            assert_eq!(focused(&app).as_deref(), Some("Cherry"), "Down from Apple passes Banana");
        });
    }
}

mod notification {
    use super::*;

    fn app<'a>(cx: Cx<'a>) -> (&'a Notifications<'a>, Harness) {
        let list = cx.notifications();
        let view = v_flex()
            .p_4()
            .child(Button::new().id(Ids::Save).label("Save").on_click(move |_| list.push(Notification::success("Your changes were saved.").title("Saved"))))
            .child(Toaster::new(list))
            .into_view();
        (list, Harness::mount(cx, 800.0, 600.0, view))
    }

    // gpui-component: notification.rs
    #[test]
    fn test_notification_builder() {
        let n = Notification::warning("Disk almost full").title("Storage").id(Toast::Disk).autohide(None);
        assert_eq!(n.kind(), AlertVariant::Warning);
        assert_eq!(n, Notification::warning("Disk almost full").autohide(None).id(Toast::Disk).title("Storage"), "setters commute");
        assert_ne!(n, Notification::warning("Disk almost full").title("Storage").id(Toast::Disk), "autohide is 5 s by default");
    }

    #[test]
    fn toast_exposes_alert_semantics() {
        let (_root, ()) = root(|cx| {
            let (_, mut app) = app(cx);
            app.click("Save");
            let alert = node(&app, Role::Alert);
            assert!(alert.bounds.x + alert.bounds.width <= 800.0 - 15.0 && alert.bounds.y + alert.bounds.height <= 600.0 - 15.0, "bottom right: {:?}", alert.bounds);
            assert!(app.exists("Saved") && app.exists("Your changes were saved."));
        });
    }

    #[test]
    fn closing_toast_stays_mounted_until_its_transition_finishes() {
        let (_root, ()) = root(|cx| {
            let (list, mut app) = app(cx);
            app.click("Save");
            app.advance(500.0);
            app.click(Id::new(Part::Toaster).child(ToastId::Auto(1)).child(Part::Close));
            assert_eq!(list.len(), 1, "still mounted while it leaves");
            app.advance(300.0);
            assert_eq!(list.len(), 0);
            assert!(nodes(&app, Role::Alert).is_empty());
        });
    }

    #[test]
    fn lifecycle_clock_runs_only_while_a_notification_is_mounted() {
        let (_root, ()) = root(|cx| {
            let (list, mut app) = app(cx);
            app.click("Save");
            app.advance(4000.0);
            assert_eq!(list.len(), 1);
            app.advance(2000.0);
            assert_eq!(list.len(), 0, "closed itself after 5 s and its exit");
            app.advance(10_000.0);
            app.click("Save");
            app.advance(1000.0);
            assert_eq!(list.len(), 1, "a later one starts its own clock");
        });
    }

    #[test]
    fn focus_pauses_autohide_and_present_phase_is_projected() {
        let (_root, ()) = root(|cx| {
            let (list, mut app) = app(cx);
            app.click("Save");
            app.advance(500.0);
            let toast = node(&app, Role::Alert).bounds;
            app.hover((toast.x + 10.0, toast.y + 10.0));
            app.advance(20_000.0);
            assert_eq!(list.len(), 1, "hovering pauses the timeout");
            app.hover((10.0, 500.0));
            app.advance(6000.0);
            assert_eq!(list.len(), 0);
        });
    }

    #[test]
    fn close_with_id_and_element_id_removes_only_matching_key() {
        let (_root, ()) = root(|cx| {
            let (list, mut app) = app(cx);
            list.push(Notification::info("Syncing 1 of 3").id(Toast::Sync).autohide(None));
            list.push(Notification::info("Other"));
            list.push(Notification::info("Syncing 2 of 3").id(Toast::Sync).autohide(None));
            app.advance(0.0);
            assert!(!app.exists("Syncing 1 of 3") && app.exists("Syncing 2 of 3") && app.exists("Other"), "the same id replaces");
            list.dismiss(&ToastId::named(Toast::Sync));
            app.advance(300.0);
            assert!(!app.exists("Syncing 2 of 3") && app.exists("Other"));
            app.advance(60_000.0);
            assert_eq!(list.len(), 0);
        });
    }

    #[test]
    fn close_by_type_with_no_match_is_noop() {
        let (_root, ()) = root(|cx| {
            let (list, mut app) = app(cx);
            list.push(Notification::info("Here").autohide(None));
            list.dismiss(&ToastId::named(Toast::Missing));
            app.advance(1000.0);
            assert_eq!(list.len(), 1);
            list.clear();
            app.advance(300.0);
            assert!(list.is_empty());
        });
    }
}

mod overlay_layout {
    use super::*;

    #[test]
    fn a_dialog_footer_follows_its_content() {
        let (_root, ()) = root(|cx| {
            let open = cx.signal(true);
            let name = cx.signal(String::from("Ada"));
            let view = Dialog::new(open).id(Ids::D)
                .title("Edit")
                .content(move |_| v_flex().child(TextInput::new(name).id(Ids::Field)).into_view())
                .footer(|_| Button::new().id(Ids::Ok).label("OK").into_view())
                .into_view();
            let app = Harness::mount(cx, 800.0, 600.0, view);
            let (field, ok) = (app.bounds(Ids::Field), app.bounds(Ids::Ok));
            assert!(ok.y >= field.y + field.height, "field {field:?}, footer {ok:?}");
        });
    }

    #[test]
    fn notifications_show_above_a_modal() {
        let (_root, ()) = root(|cx| {
            let open = cx.signal(true);
            let list = cx.notifications();
            let view = v_flex().child(Sheet::new(open).id(Ids::S).title("Sheet")).child(Toaster::new(list)).into_view();
            let mut app = Harness::mount(cx, 800.0, 600.0, view);
            list.push(Notification::info("Hello").autohide(None));
            app.advance(500.0);
            let close = app.bounds(Id::new(Part::Toaster).child(ToastId::Auto(1)).child(Part::Close));
            app.click((close.x + close.width / 2.0, close.y + close.height / 2.0));
            app.advance(300.0);
            assert!(list.is_empty(), "the toast took the click, not the sheet");
        });
    }
}

mod link {
    use super::*;
    use craft_ui::platform::{Platform, reset_platform, set_platform, take_open_requests};
    use std::cell::RefCell;
    use std::rc::Rc;

    struct Spy(Rc<RefCell<Vec<String>>>);

    impl Platform for Spy {
        fn open_url(&self, url: &craft_ui::url::Url<'_>) {
            self.0.borrow_mut().push(format!("open {url}"));
        }
    }

    // gpui-base: link.rs
    #[test]
    fn pointer_runs_injected_open_strategy_and_activation_once() {
        let log = Rc::new(RefCell::new(Vec::new()));
        set_platform(Spy(log.clone()));
        let clicks = log.clone();
        let mut app = Harness::new(300.0, 100.0, move |_| Link::new().id(Ids::Docs).href(craft_ui::url::Url::from_static("https://example.com/docs")).child("Docs").on_click(move |_| clicks.borrow_mut().push("click".into())).into_view());
        app.click("Docs");
        assert_eq!(*log.borrow(), ["open https://example.com/docs", "click"], "opened once, before the activation callback");
        reset_platform();
    }

    #[test]
    fn enter_and_space_each_activate_once() {
        reset_platform();
        let mut app = Harness::new(300.0, 100.0, |_| Link::new().id(Ids::Docs).href(craft_ui::url::Url::from_static("https://example.com")).child("Docs").into_view());
        app.press(Key::Tab);
        app.press(Key::Enter);
        assert_eq!(take_open_requests(), ["https://example.com"]);
        app.press(Key::Space);
        assert!(take_open_requests().is_empty(), "Space does not follow a link, as in browsers");
    }

    // Phase A gate: text from users becomes a link only through
    // `Url::parse`, so a `javascript:` href can't reach the platform.
    #[test]
    fn script_href_from_user_text_never_reaches_the_platform() {
        let log = Rc::new(RefCell::new(Vec::new()));
        set_platform(Spy(log.clone()));
        let comment = ["https://example.com/ok", "javascript:alert(1)", "java\tscript:alert(1)", "file:///etc/passwd"];
        let mut app = Harness::new(300.0, 200.0, move |_| {
            v_flex()
                .children(comment.iter().map(|text| match craft_ui::url::Url::parse(*text) {
                    Ok(url) => Link::new().href(url).child(*text).into_view(),
                    // What the app shows instead: plain text.
                    Err(_) => craft_ui::view::text(*text).into_view(),
                }))
                .into_view()
        });
        for text in comment {
            app.click(text);
        }
        assert_eq!(*log.borrow(), ["open https://example.com/ok"], "only the allowed URL opened");
        reset_platform();
    }

    #[test]
    fn href_without_strategy_never_opens_externally() {
        reset_platform();
        let mut app = Harness::new(300.0, 100.0, |_| Link::new().id(Ids::Docs).href(craft_ui::url::Url::from_static("https://example.com")).child("Docs").into_view());
        app.click("Docs");
        assert_eq!(take_open_requests(), ["https://example.com"], "without a host platform the request waits in the queue");
        assert!(take_open_requests().is_empty(), "and is handed out once");
    }
}

mod focus_within {
    use super::*;

    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    enum Row {
        Row,
    }
    impl GroupKey for Row {}

    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    enum Within {
        Action,
        Reveal,
        Other,
    }
    impl IdKey for Within {}

    /// A row action hidden until hover shows while the keyboard is on it,
    /// and hides again when focus leaves the row.
    #[test]
    fn a_hidden_row_action_shows_while_focus_is_inside() {
        let mut app = Harness::new(400.0, 200.0, |_| {
            v_flex()
                .child(h_flex().group(Row::Row).child(div().id(Within::Reveal).opacity(0.0).group_hover(Row::Row, |s| s.opacity(1.0)).group_focus_within(Row::Row, |s| s.opacity(1.0)).child(Button::new().id(Within::Action).label("Delete"))))
                .child(Button::new().id(Within::Other).label("Elsewhere"))
                .into_view()
        });
        let opacity = |app: &Harness| app.inspect(Within::Reveal).lines().find(|line| line.contains("style display")).is_some_and(|line| line.ends_with("opacity 1"));
        assert!(!opacity(&app), "{}", app.inspect(Within::Reveal));
        app.press(Key::Tab);
        assert!(opacity(&app), "focus inside the row shows it: {}", app.inspect(Within::Reveal));
        app.press(Key::Tab);
        assert!(!opacity(&app), "focus leaving the row hides it again");
    }
}
