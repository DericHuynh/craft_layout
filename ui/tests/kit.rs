//! GPUI-Kit's component tests, ported: the same names and the same
//! behavior, driven through craft_ui's headless window. Scenarios that
//! only exist in GPUI (its element ids, its prepaint slots) are covered by
//! the behavior they protect.
//!
//! On the new API (`craft_ui::rx`): a value the test reads back is shared
//! with the app as an `Rc<Cell<..>>` its handlers write, or shown under an
//! id; a value the test changes from outside is a [`HostCell`].

use craft_ui::a11y::Role;
use craft_ui::components::IconName;
use craft_ui::prelude::Key;
use craft_ui::rx::components::*;
use craft_ui::prelude::*;
use std::cell::Cell;
use std::rc::Rc;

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
    Value,
    Before,
    Bar,
    Third,
    Languages,
    Files,
    Reveal,
    Palette,
    Nav,
    Collapse,
    Search,
    Left,
    Right,
}

impl Names<kind::Id> for Ids {}

/// A counter the app's handlers bump and the test reads.
fn counter() -> Rc<Cell<u32>> { Rc::new(Cell::new(0)) }

fn bump(c: &Cell<u32>) { c.set(c.get() + 1); }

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
    app.paint().ops.iter().filter(|op| matches!(op, craft_ui::render::PaintOp::Quad { background: None, border_color, .. } if border_color[0] == ring)).count()
}

/// A checkbox or switch's state, its toggles and clicks on its parent.
struct Choice {
    checked: Rc<Cell<bool>>,
    toggles: Rc<Cell<u32>>,
    parent: Rc<Cell<u32>>,
    app: Harness,
}

mod checkbox {
    use super::*;

    /// A checkbox toggling a cell, inside a clickable parent.
    fn harness(disabled: bool) -> Choice {
        let (checked, toggles, parent) = (Rc::new(Cell::new(false)), counter(), counter());
        let (c, t, p) = (checked.clone(), toggles.clone(), parent.clone());
        let app = Harness::rx(300.0, 200.0, move |cx| {
            let on = cx.input(false);
            div()
                .id(Ids::Parent)
                .p_4()
                .on(Click, move |_, _| bump(&p))
                .child(Checkbox::new(Binding::split(move |cx| cx[on], move |cx, value| {
                    bump(&t);
                    c.set(value);
                    cx[on] = value;
                })).id(Ids::Check).label(Text::untranslated("Accept terms")).disabled(move |_| disabled))
                .into()
        });
        Choice { checked, toggles, parent, app }
    }

    /// A checkbox in a list's row, bound to its item through the list: the
    /// row's item follows the write a step later, and the write stands
    /// (it is not taken back as refused while the row catches up).
    #[test]
    fn a_rows_checkbox_bound_through_its_list_keeps_its_write() {
        let mut app = Harness::rx(300.0, 200.0, |cx| {
            let items = cx.input(vec![(1u32, false), (2, false)]);
            let done = cx.derive(move |cx| cx[items].iter().filter(|i| i.1).count());
            column()
                .child(for_each(move |cx| cx[items].clone()).key(|i: &(u32, bool)| i.0).row(move |row| {
                    let (id, item) = (row.cx[row.item].0, row.item);
                    let on = Binding::split(move |cx| cx[item].1, move |cx, v| if let Some(i) = cx[items].iter_mut().find(|i| i.0 == id) { i.1 = v });
                    Checkbox::new(on).label(Text::data(format!("Item {id}"))).into()
                }))
                .child(text(move |cx| Text::data(format!("{} done", cx[done]))).id(Ids::Value))
                .into()
        });
        app.click(Role::Checkbox.labeled("Item 2"));
        assert_eq!(app.text(Ids::Value), "1 done");
        assert_eq!(app.accessibility().into_iter().find(|n| n.role == Role::Checkbox && n.name == "Item 2").and_then(|n| n.checked), Some(true));
        app.click(Role::Checkbox.labeled("Item 2"));
        assert_eq!(app.text(Ids::Value), "0 done");
    }

    /// A label that follows cells: renaming the item renames its box,
    /// on screen and for assistive technology.
    #[test]
    fn a_label_with_a_rule_follows_its_cell() {
        let mut app = Harness::rx(300.0, 100.0, |cx| {
            let (on, title) = (cx.input(false), cx.input(String::from("Buy milk")));
            column()
                .child(Checkbox::new(on).id(Ids::Check).label_with(move |cx| Text::data(cx[title].clone())))
                .child(Button::new(Text::untranslated("Rename")).on_click(move |cx| cx[title] = "Buy oat milk".into()))
                .into()
        });
        assert_eq!(app.text(Ids::Check), "Buy milk");
        app.click("Rename");
        assert_eq!(app.text(Ids::Check), "Buy oat milk");
        app.click(Role::Checkbox.labeled("Buy oat milk"));
        assert_eq!(node(&app, Role::Checkbox).checked, Some(true));
    }

    #[test]
    fn an_explicit_accessibility_label_replaces_the_visible_one() {
        let app = Harness::rx(300.0, 100.0, |cx| {
            let (a, b) = (cx.input(false), cx.input(false));
            column().child(Checkbox::new(a).id(Ids::A).label(Text::untranslated("Wi-Fi"))).child(Checkbox::new(b).id(Ids::B).label(Text::untranslated("Wi-Fi")).accessibility_label(Text::untranslated("Toggle Wi-Fi"))).into()
        });
        let names: Vec<String> = app.accessibility().into_iter().filter(|node| node.role == Role::Checkbox).map(|node| node.name).collect();
        assert_eq!(names, ["Wi-Fi", "Toggle Wi-Fi"]);
    }

    #[test]
    fn facade_pointer_activation_fires_once_without_moving_focus() {
        let Choice { checked, toggles, parent, mut app } = harness(false);
        app.click("Accept terms");
        assert_eq!((toggles.get(), checked.get()), (1, true));
        assert_eq!(parent.get(), 1, "the click reaches the parent too");
        assert_eq!(node(&app, Role::Checkbox).checked, Some(true), "assistive technology hears the new state");
    }

    #[test]
    fn facade_supports_tab_and_space_but_not_enter() {
        let Choice { checked, toggles, mut app, .. } = harness(false);
        app.press(Key::Tab);
        assert_eq!(focused(&app).as_deref(), Some("Accept terms"));
        // Enter is the form's (a native checkbox's implicit submission),
        // not the box's.
        app.press(Key::Enter);
        app.press(Key::Space);
        assert_eq!((toggles.get(), checked.get()), (1, true));
    }

    #[test]
    fn facade_disabled_is_inert_and_pointer_activation_bubbles() {
        let Choice { toggles, parent, mut app, .. } = harness(true);
        app.click("Accept terms");
        assert_eq!(toggles.get(), 0, "disabled: no toggle");
        assert_eq!(parent.get(), 1, "the click bubbles to the parent");
        app.press(Key::Tab);
        assert_eq!(focused(&app), None, "disabled: no focus");
    }

    #[test]
    fn facade_prepaints_label_and_custom_content_through_the_base_slot() {
        let app = Harness::rx(300.0, 100.0, |cx| { let on = cx.input(false); Checkbox::new(on).id(Ids::C).label(Text::untranslated("Remember me")).into() });
        let label = app.bounds("Remember me");
        let control = app.bounds(Ids::C);
        assert!(label.x > control.x && label.width > 0.0, "the label follows the box");
    }

    #[test]
    fn the_check_mark_asks_the_icon_resolver_for_its_path() {
        let app = Harness::rx(200.0, 100.0, |cx| { let on = cx.input(true); Checkbox::new(on).id(Ids::C).into() });
        let ops = format!("{:?}", app.paint().ops);
        assert!(ops.contains(IconName::Check.path()), "the checked box draws the check icon");
    }
}

// ------------------------------------------------------------------ switch

mod switch {
    use super::*;

    fn harness(disabled: bool) -> Choice {
        let (checked, toggles, parent) = (Rc::new(Cell::new(false)), counter(), counter());
        let (c, t, p) = (checked.clone(), toggles.clone(), parent.clone());
        let app = Harness::rx(300.0, 200.0, move |cx| {
            let on = cx.input(false);
            // Counts its toggles: an effect over its cell.
            cx.effect(move |cx| cx[on], move |_, value| if value != c.get() { bump(&t); c.set(value); });
            div()
                .p_4()
                .on(Click, move |_, _| bump(&p))
                .child(Switch::new(on).id(Ids::Wifi).label(Text::untranslated("Wi-Fi")).disabled(move |_| disabled))
                .into()
        });
        Choice { checked, toggles, parent, app }
    }

    #[test]
    fn an_explicit_accessibility_label_replaces_the_visible_one() {
        let app = Harness::rx(300.0, 100.0, |cx| { let on = cx.input(false); Switch::new(on).id(Ids::Wifi).label(Text::untranslated("Wi-Fi")).accessibility_label(Text::untranslated("Toggle Wi-Fi")).into() });
        assert_eq!(node(&app, Role::Switch).name, "Toggle Wi-Fi");
    }

    #[test]
    fn canonical_pointer_activation_fires_once_and_focuses() {
        let Choice { toggles, mut app, .. } = harness(false);
        app.click("Wi-Fi");
        assert_eq!(toggles.get(), 1);
        assert_eq!(focused(&app).as_deref(), Some("Wi-Fi"));
    }

    #[test]
    fn canonical_switch_supports_tab_and_space_but_not_enter() {
        let Choice { toggles, mut app, .. } = harness(false);
        app.press(Key::Tab);
        // Enter is the form's, as on a native switch (a checkbox input).
        app.press(Key::Enter);
        app.press(Key::Space);
        assert_eq!(toggles.get(), 1);
        assert_eq!(node(&app, Role::Switch).checked, Some(true));
    }

    #[test]
    fn canonical_disabled_switch_is_inert_and_blocks_parent() {
        let Choice { toggles, parent, mut app, .. } = harness(true);
        app.click("Wi-Fi");
        assert_eq!((toggles.get(), parent.get()), (0, 0));
        assert_eq!(focused(&app), None);
    }

    #[test]
    fn disabled_switch_takes_no_focus_and_draws_no_ring() {
        let Choice { mut app, .. } = harness(true);
        app.press(Key::Tab);
        assert_eq!(focused(&app), None);
        assert_eq!(focus_rings(&app), 0);
    }

    #[test]
    fn focus_ring_hugs_the_track_when_the_switch_is_focused() {
        let Choice { mut app, .. } = harness(false);
        app.press(Key::Tab);
        assert_eq!(focus_rings(&app), 1, "keyboard focus shows a ring");
    }

    #[test]
    fn long_labels_preserve_track_size_in_narrow_containers() {
        let app = Harness::rx(160.0, 100.0, |cx| { let on = cx.input(false); div().w(px(120.0)).child(Switch::new(on).id(Ids::S).label(Text::untranslated("A very long label that has to wrap somewhere"))).into() });
        let track = app.accessibility().into_iter().find(|node| node.role == Role::Switch).unwrap();
        assert!(track.bounds.width <= 120.0);
        let ops = format!("{:?}", app.paint().ops);
        assert!(ops.contains("width: 36.0"), "the 36px track keeps its width: {ops}");
    }

    #[test]
    fn label_prepaints_with_the_base_switch_content() {
        let app = Harness::rx(300.0, 100.0, |cx| { let on = cx.input(false); Switch::new(on).id(Ids::S).label(Text::untranslated("Airplane mode")).into() });
        assert!(app.bounds("Airplane mode").x > app.bounds(Ids::S).x);
    }
}

// ------------------------------------------------------------------- radio

/// A cell the test reads back, shown under `Ids::Value` by `{:?}`.
fn shown(app: &Harness) -> String { app.text(Ids::Value) }

mod radio {
    use super::*;

    #[test]
    fn an_explicit_accessibility_label_replaces_the_visible_one() {
        let app = Harness::rx(300.0, 100.0, |_| Radio::new(|_| false).id(Ids::R).label(Text::untranslated("Small")).accessibility_label(Text::untranslated("Small size")).into());
        assert_eq!(node(&app, Role::Radio).name, "Small size");
    }

    fn group(disabled: bool, horizontal: bool) -> Harness {
        Harness::rx(300.0, 200.0, move |cx| {
            let size = cx.input(Some(0usize));
            let mut g = RadioGroup::new(size).id(Ids::Size).option(0, Text::untranslated("Small")).option(1, Text::untranslated("Medium")).option(2, Text::untranslated("Large")).disabled(move |_| disabled);
            if horizontal { g = g.horizontal(); }
            column().child(g).child(text(move |cx| Text::data(format!("{:?}", cx[size]))).id(Ids::Value)).into()
        })
    }

    #[test]
    fn a_group_chooses_one_and_moves_with_the_arrows() {
        let mut app = group(false, false);
        app.click("Large");
        assert_eq!(shown(&app), "Some(2)");
        let checked: Vec<bool> = app.accessibility().into_iter().filter(|node| node.role == Role::Radio).map(|node| node.checked == Some(true)).collect();
        assert_eq!(checked, [false, false, true], "exactly the chosen radio is checked");
        app.press(Key::Down);
        assert_eq!(shown(&app), "Some(0)", "Down wraps to the first");
        app.press(Key::Up);
        assert_eq!(shown(&app), "Some(2)", "Up wraps to the last");
        assert_eq!(node(&app, Role::RadioGroup).role, Role::RadioGroup);
    }

    #[test]
    fn a_disabled_group_does_not_change() {
        let mut app = group(true, true);
        app.click("Medium");
        assert_eq!(shown(&app), "Some(0)");
    }
}

// ---------------------------------------------------- progress and slider

/// A slider over a cell starting at `value`, shown under `Ids::Value`.
fn slider(value: f32, width: f32, build: impl for<'b> Fn(Slider<'b>) -> Slider<'b> + 'static) -> Harness {
    Harness::rx(300.0, 100.0, move |cx| {
        let v = cx.input(value);
        column().child(div().w(px(width)).p_4().child(build(Slider::new(v).id(Ids::Volume)))).child(text(move |cx| Text::data(format!("{}", cx[v]))).id(Ids::Value)).into()
    })
}

mod slider {
    use super::*;

    /// The thumb sits centered on the value, on the track's middle: its
    /// `left: share; margin-left: -8px` is the CSS idiom, and the engine now
    /// moves absolute boxes by their margins.
    #[test]
    fn the_thumb_is_centered_on_the_value() {
        let app = slider(40.0, 200.0, |s| s.max(100.0));
        let slider = app.bounds(Ids::Volume);
        // The thumb: the quad with a 2px border all round.
        let thumb = app.paint().ops.iter().find_map(|op| match op {
            craft_ui::render::PaintOp::Quad { bounds, border, .. } if *border == [2.0; 4] => Some(*bounds),
            _ => None,
        });
        let thumb = thumb.expect("a thumb");
        // The share is a layout factor, 16.16 fixed point: 0.4 is within
        // 2⁻¹⁷ of it, so the fill's end is within that of the track's width.
        let precision = slider.width / 131_072.0 + 1e-4;
        assert!((thumb.x + thumb.width / 2.0 - (slider.x + slider.width * 0.4)).abs() < precision, "centered on the fill's end: {thumb:?} in {slider:?}");
        assert_eq!(thumb.y + thumb.height / 2.0, slider.y + slider.height / 2.0, "on the track's middle");
    }

    #[test]
    fn pointer_updates_the_migrated_state() {
        let mut app = slider(0.0, 200.0, |s| s.max(100.0).step(10.0));
        let track = app.bounds(Ids::Volume);
        app.click((track.x + track.width * 0.72, track.y + track.height / 2.0));
        assert_eq!(shown(&app), "70", "a press sets the value under the pointer, on the step grid");
        app.drag((track.x + track.width * 0.3, track.y + track.height / 2.0), (track.x + track.width * 2.0, track.y + 4.0));
        assert_eq!(shown(&app), "100", "dragging past the end stops at the maximum");
        app.press(Key::Tab);
        app.press(Key::Left);
        assert_eq!(shown(&app), "90", "Left steps down");
        app.press(Key::Home);
        assert_eq!(shown(&app), "0");
    }

    #[test]
    fn disabled_slider_is_inert() {
        let mut app = slider(50.0, 200.0, |s| s.disabled(|_| true));
        let track = app.bounds(Ids::Volume);
        app.click((track.x + 2.0, track.y + track.height / 2.0));
        app.press(Key::Tab);
        app.press(Key::End);
        assert_eq!(shown(&app), "50");
    }

    #[test]
    fn progress_fills_its_share_and_follows_its_value() {
        let done = HostCell::new(25.0f32);
        let d = done.clone();
        let app = Harness::rx(300.0, 100.0, move |_| div().w(px(200.0)).child(Progress::new(move |cx| Some(d.get(cx)))).into());
        let fill = |app: &Harness| format!("{:?}", app.paint().ops).matches("width: 50.0").count();
        assert!(fill(&app) > 0, "a quarter of 200px");
        done.set(150.0);
        assert!(format!("{:?}", app.paint().ops).contains("width: 200.0"), "clamped to full");
        assert_eq!(node(&app, Role::ProgressBar).role, Role::ProgressBar);
    }
}

mod alert {
    use super::*;

    #[test]
    fn alerts_are_announced_with_their_title_and_message() {
        let app = Harness::rx(400.0, 200.0, |_| column().child(Alert::new(craft_ui::components::AlertVariant::Warning, Text::untranslated("Your trial ends in 3 days.")).title(Text::untranslated("Heads up"))).into());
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
        let reported = Rc::new(Cell::new(None::<bool>));
        let r = reported.clone();
        let mut app = Harness::rx(300.0, 100.0, move |_| Checkbox::new(Binding::split(|_| false, move |_, on| r.set(Some(on)))).id(Ids::All).label(Text::untranslated("Select all")).indeterminate(|_| true).into());
        assert_eq!(node(&app, Role::Checkbox).checked, Some(false), "mixed is not reported as checked");
        assert!(format!("{:?}", app.paint().ops).contains(IconName::Minus.path()));
        app.click("Select all");
        assert_eq!(reported.get(), Some(true));
    }

    #[test]
    fn accessibility_exposes_role_label_and_all_toggle_states() {
        let app = Harness::rx(300.0, 200.0, |_| {
            column()
                .child(Checkbox::new(Binding::split(|_| false, |_, _| {})).id(Ids::A).label(Text::untranslated("Off")))
                .child(Checkbox::new(Binding::split(|_| true, |_, _| {})).id(Ids::B).label(Text::untranslated("On")))
                .child(Checkbox::new(Binding::split(|_| false, |_, _| {})).id(Ids::C).label(Text::untranslated("Disabled")).disabled(|_| true))
                .into()
        });
        let boxes = nodes(&app, Role::Checkbox);
        let summary: Vec<(&str, Option<bool>, bool)> = boxes.iter().map(|node| (node.name.as_str(), node.checked, node.disabled)).collect();
        assert_eq!(summary, [("Off", Some(false), false), ("On", Some(true), false), ("Disabled", Some(false), true)]);
    }

    #[test]
    fn controlled_state_and_styling_are_application_owned() {
        // A setter that ignores the click: it stays.
        let mut app = Harness::rx(300.0, 100.0, |_| Checkbox::new(Binding::split(|_| true, |_, _| {})).id(Ids::C).label(Text::untranslated("Controlled")).into());
        app.click("Controlled");
        assert_eq!(node(&app, Role::Checkbox).checked, Some(true));
    }
}

mod progress_base {
    use super::*;

    // gpui-base: progress.rs
    #[test]
    fn clamps_and_projects_numeric_accessibility() {
        let app = Harness::rx(300.0, 100.0, |_| column().w(px(200.0)).child(Progress::new(|_| Some(140.0))).child(Progress::new(|_| Some(-5.0))).child(Progress::new(|_| Some(42.0))).into());
        let values: Vec<_> = nodes(&app, Role::ProgressBar).into_iter().map(|node| node.value).collect();
        assert_eq!(values, [Some([100.0, 0.0, 100.0]), Some([0.0, 0.0, 100.0]), Some([42.0, 0.0, 100.0])]);
    }

    #[test]
    fn indeterminate_progress_omits_numeric_value() {
        let app = Harness::rx(300.0, 100.0, |_| Progress::new(|_| None).into());
        assert_eq!(node(&app, Role::ProgressBar).value, None);
    }

    #[test]
    fn progress_projects_its_accessible_name() {
        let app = Harness::rx(300.0, 100.0, |_| Progress::new(|_| Some(10.0)).label(Text::untranslated("Uploading")).into());
        assert_eq!(node(&app, Role::ProgressBar).name, "Uploading");
    }

    // gpui-base: slider.rs
    #[test]
    fn a_disabled_thumb_marks_its_node_disabled() {
        let app = slider(30.0, 200.0, |s| s.disabled(|_| true));
        let slider = node(&app, Role::Slider);
        assert!(slider.disabled && !slider.focusable);
        assert_eq!(slider.value, Some([30.0, 0.0, 100.0]));
    }

    #[test]
    fn accessibility_steps_land_on_the_step_grid() {
        let mut app = slider(13.0, 200.0, |s| s.min(3.0).max(53.0).step(5.0));
        app.press(Key::Tab);
        app.press(Key::Right);
        assert_eq!(shown(&app), "18", "13 + 5, on the grid from 3");
        app.press(Key::End);
        app.press(Key::Right);
        assert_eq!(shown(&app), "53", "stays at the maximum");
    }
}

mod tabs {
    use super::*;

    /// A bar over a cell, its choices counted by an effect on the cell (a
    /// tab bar's choice is its cell: what follows a choice reads it). The
    /// chosen value shows under `Ids::Value`.
    fn bar() -> (Rc<Cell<u32>>, Harness) {
        let chosen = counter();
        let c = chosen.clone();
        let app = Harness::rx(600.0, 100.0, move |cx| {
            let selected = cx.input(0usize);
            let first = cx.alloc(Cell::new(true));
            cx.effect(move |cx| cx[selected], move |_, _| if !first.replace(false) { bump(&c) });
            column()
                .child(TabBar::new(selected).id(Ids::Tabs).tab(0, Text::untranslated("Account")).tab(1, Text::untranslated("Password")).disabled_tab(2, Text::untranslated("Billing")).tab(3, Text::untranslated("Team")))
                .child(text(move |cx| Text::data(format!("{}", cx[selected]))).id(Ids::Value))
                .into()
        });
        (chosen, app)
    }

    // gpui-component: tab/tab.rs
    #[test]
    fn a11y_label_defaults_to_visible_label() {
        let app = Harness::rx(400.0, 100.0, |cx| { let s = cx.input(0); TabBar::new(s).id(Ids::T).tab(0, Text::untranslated("General")).into() });
        assert_eq!(node(&app, Role::Tab).name, "General");
    }

    #[test]
    fn explicit_a11y_label_overrides_visible_label() {
        let app = Harness::rx(400.0, 100.0, |cx| { let s = cx.input(0); TabBar::new(s).id(Ids::T).icon_tab(0, IconName::Settings, Text::untranslated("Settings")).into() });
        assert_eq!(node(&app, Role::Tab).name, "Settings");
    }

    // gpui-component: tab/tab_bar.rs. GPUI-Kit's tabs had their own click
    // callbacks; here the bar's value is a cell, and what follows a choice
    // follows the cell.
    #[test]
    fn choosing_a_tab_selects_its_value_and_the_tab_hears_its_click() {
        let (chosen, mut app) = bar();
        app.click("Password");
        assert_eq!((shown(&app), chosen.get()), (String::from("1"), 1));
        let selected: Vec<_> = nodes(&app, Role::Tab).into_iter().map(|tab| tab.selected).collect();
        assert_eq!(selected, [Some(false), Some(true), Some(false), Some(false)]);
    }

    #[test]
    fn a_bar_without_a_model_keeps_its_own_selection() {
        let mut app = Harness::rx(600.0, 100.0, |cx| { let s = cx.input("a"); TabBar::new(s).tab("a", Text::untranslated("A")).tab("b", Text::untranslated("B")).into() });
        app.click("B");
        let selected: Vec<_> = nodes(&app, Role::Tab).into_iter().map(|tab| tab.selected).collect();
        assert_eq!(selected, [Some(false), Some(true)]);
    }

    #[test]
    fn disabled_tab_suppresses_selection_and_its_click() {
        let (chosen, mut app) = bar();
        app.click("Billing");
        assert_eq!((shown(&app), chosen.get()), (String::from("0"), 0));
        assert!(nodes(&app, Role::Tab)[2].disabled);
    }

    #[test]
    fn prefix_content_and_suffix_keep_their_order() {
        let app = Harness::rx(600.0, 100.0, |cx| { let s = cx.input(0); TabBar::new(s).id(Ids::T).prefix(Text::untranslated("Before")).tab(0, Text::untranslated("Tab")).suffix(Text::untranslated("After")).into() });
        let (before, tab, after) = (app.bounds("Before"), app.bounds("Tab"), app.bounds("After"));
        assert!(before.x < tab.x && tab.x < after.x);
    }

    // gpui-base: tabs.rs
    #[test]
    fn tabs_exposes_tab_list_role() {
        let app = Harness::rx(400.0, 100.0, |cx| { let s = cx.input(0); TabBar::new(s).id(Ids::T).tab(0, Text::untranslated("One")).into() });
        assert_eq!(nodes(&app, Role::TabList).len(), 1);
    }

    #[test]
    fn arrows_move_the_one_tab_stop_and_skip_disabled_tabs() {
        let (_, mut app) = bar();
        let stops: Vec<bool> = nodes(&app, Role::Tab).into_iter().map(|tab| tab.focusable && !tab.skip_tab).collect();
        assert_eq!(stops, [true, false, false, false], "only the selected tab is a Tab stop");
        app.press(Key::Tab);
        assert_eq!(focused(&app).as_deref(), Some("Account"));
        app.press(Key::Right);
        app.press(Key::Right);
        assert_eq!((shown(&app), focused(&app).as_deref()), (String::from("3"), Some("Team")), "Billing is skipped");
        app.press(Key::Right);
        assert_eq!(shown(&app), "0", "wraps");
        app.press(Key::End);
        assert_eq!(shown(&app), "3");
        app.press(Key::Home);
        assert_eq!(shown(&app), "0");
        app.press(Key::Tab);
        assert_ne!(focused(&app).as_deref(), Some("Password"), "Tab leaves the tab list");
    }
}

mod radio_group {
    use super::*;

    #[test]
    fn a_group_has_one_tab_stop_and_arrows_move_focus() {
        let mut app = Harness::rx(300.0, 200.0, |cx| {
            let size = cx.input(Some(1usize));
            column()
                .child(RadioGroup::new(size).vertical().id(Ids::Size).option(0, Text::untranslated("Small")).option(1, Text::untranslated("Medium")).option(2, Text::untranslated("Large")))
                .child(Button::new(Text::untranslated("After")).id(Ids::After))
                .child(text(move |cx| Text::data(format!("{:?}", cx[size]))).id(Ids::Value))
                .into()
        });
        app.press(Key::Tab);
        assert_eq!(focused(&app).as_deref(), Some("Medium"), "Tab lands on the chosen radio");
        app.press(Key::Down);
        assert_eq!((shown(&app), focused(&app).as_deref()), (String::from("Some(2)"), Some("Large")));
        app.press(Key::Tab);
        assert_eq!(focused(&app).as_deref(), Some("After"));
    }

    // gpui-base: radio.rs
    #[test]
    fn checked_and_disabled_radios_are_inert() {
        let clicks = counter();
        let (c1, c2) = (clicks.clone(), clicks.clone());
        let mut app = Harness::rx(300.0, 200.0, move |_| column()
            .child(Radio::new(|_| true).id(Ids::A).label(Text::untranslated("Checked")).on_click(move |_| bump(&c1)))
            .child(Radio::new(|_| false).id(Ids::B).label(Text::untranslated("Disabled")).disabled(|_| true).on_click(move |_| bump(&c2)))
            .into());
        app.click("Checked");
        app.click("Disabled");
        assert_eq!(clicks.get(), 0);
    }

    #[test]
    fn pointer_and_keyboard_activation_fire_once() {
        let clicks = counter();
        let c = clicks.clone();
        let mut app = Harness::rx(300.0, 100.0, move |_| Radio::new(|_| false).id(Ids::A).label(Text::untranslated("Pick")).on_click(move |_| bump(&c)).into());
        app.click("Pick");
        // Enter is the form's, as on a native radio; Space chooses.
        app.press(Key::Enter);
        app.press(Key::Space);
        assert_eq!(clicks.get(), 2);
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

    /// The accordion; `toggle` flips the Second section from outside.
    fn accordion(multiple: bool) -> (HostCell<u32>, Harness) {
        let toggle = HostCell::new(0u32);
        let t = toggle.clone();
        let app = Harness::rx(400.0, 400.0, move |cx| {
            let open = cx.input(vec![Section::First]);
            cx.effect(move |cx| t.get(cx), move |cx, n| if n > 0 {
                let now = &mut cx[open];
                if let Some(at) = now.iter().position(|s| *s == Section::Second) { now.remove(at); } else { now.push(Section::Second); }
            });
            Accordion::new(open)
                .multiple(multiple)
                .w(px(240.0))
                .section(Section::First, Text::untranslated("First"), |_| div().id(Ids::FirstContent).h(px(40.0)).into())
                .section(Section::Second, Text::untranslated("Second"), |_| div().id(Ids::SecondContent).h(px(60.0)).into())
                .disabled_section(Section::Third, Text::untranslated("Third"))
                .into()
        });
        (toggle, app)
    }

    // gpui-component: accordion.rs
    #[test]
    fn expanded_panel_keeps_content_between_its_header_and_the_next_item() {
        let (_, app) = accordion(false);
        let (first, content, second) = (app.bounds("First"), app.bounds(Ids::FirstContent), app.bounds("Second"));
        assert!(first.y < content.y);
        assert!(content.y + content.height <= second.y);
    }

    #[test]
    fn settled_closed_panel_unmounts_its_content() {
        let (toggle, mut app) = accordion(true);
        assert!(!app.exists(Ids::SecondContent));
        toggle.set(1);
        assert_eq!(app.bounds(Ids::SecondContent).height, 60.0, "the model opens it");
        toggle.set(2);
        app.advance(500.0);
        assert!(!app.exists(Ids::SecondContent), "closed content is unmounted");
    }

    // gpui-base: accordion.rs
    #[test]
    fn trigger_projects_expanded_accessibility_state() {
        let (_, mut app) = accordion(false);
        let expanded = |app: &Harness| nodes(app, Role::Button).into_iter().map(|node| node.expanded).collect::<Vec<_>>();
        assert_eq!(expanded(&app), [Some(true), Some(false), Some(false)]);
        app.click("Second");
        assert_eq!(expanded(&app), [Some(false), Some(true), Some(false)], "one open at a time");
    }

    #[test]
    fn pointer_requests_next_controlled_state_and_respects_disabled() {
        let (_, mut app) = accordion(true);
        app.click("Second");
        app.click("Third");
        assert!(app.exists(Ids::FirstContent) && app.exists(Ids::SecondContent), "multiple stay open");
        assert!(!app.exists("third"), "disabled does not open");
        app.press(Key::Tab);
        app.press(Key::Enter);
        assert!(!app.exists(Ids::FirstContent), "Enter closes the focused section");
    }

    // gpui-component: collapsible.rs / gpui-base: collapsible.rs
    #[test]
    fn content_is_only_rendered_while_open() {
        let mut app = Harness::rx(300.0, 200.0, |cx| {
            let open = cx.input(false);
            Collapsible::new(open).trigger(Button::new(Text::untranslated("More")).id(Ids::More).on_click(move |cx| cx[open] = !cx[open])).content(|_| div().id(Ids::MoreContent).h(px(30.0)).into()).into()
        });
        assert!(!app.exists(Ids::MoreContent));
        app.click("More");
        let (trigger, content) = (app.bounds("More"), app.bounds(Ids::MoreContent));
        assert!(content.y >= trigger.y + trigger.height - 8.0, "content sits below the trigger");
        app.click("More");
        assert!(!app.exists(Ids::MoreContent));
    }
}

mod navigation {
    use super::*;
    use craft_ui::name::{Id, Part};

    /// Pagination over a cell starting at page 1 of `total`, the page shown
    /// under `Ids::Value`.
    fn pages(total: usize) -> Harness {
        Harness::rx(700.0, 100.0, move |cx| {
            let page = cx.input(1usize);
            column().child(Pagination::new(page, total).id(Ids::P)).child(text(move |cx| Text::data(format!("{}", cx[page]))).id(Ids::Value)).into()
        })
    }

    // gpui-base: pagination.rs
    #[test]
    fn exposes_a_named_navigation_landmark() {
        let app = Harness::rx(600.0, 100.0, |cx| { let page = cx.input(1usize); Pagination::new(page, 5).id(Ids::P).label(Text::untranslated("Search results pages")).into() });
        assert_eq!(node(&app, Role::Navigation).name, "Search results pages");
    }

    #[test]
    fn pages_previous_and_next_request_changes() {
        let mut app = pages(20);
        assert!(nodes(&app, Role::Button).iter().any(|b| b.name == "Previous" && b.disabled), "no previous page from page 1");
        app.click("3");
        assert_eq!(shown(&app), "3");
        app.click("Next");
        assert_eq!(shown(&app), "4");
        app.click(Id::new(Ids::P).child(Part::Ellipsis(6, 20)));
        assert_eq!(shown(&app), "6", "an ellipsis jumps to the nearest hidden page");
        app.click("20");
        app.click("Next");
        assert_eq!(shown(&app), "20", "no page after the last");
    }

    /// Enter on a page number or an ellipsis rebuilds the buttons; the
    /// keyboard's focus follows to the new current page instead of being
    /// lost with the button it was on.
    #[test]
    fn keyboard_focus_follows_the_page_it_chose() {
        let mut app = pages(24);
        while focused(&app).as_deref() != Some("2") {
            app.press(Key::Tab);
        }
        app.press(Key::Enter);
        assert_eq!(shown(&app), "2");
        assert_eq!(focused(&app).as_deref(), Some("2"), "focus stays on page 2");
        // Tab to the ellipsis after the visible pages, then choose it.
        while !focused(&app).is_some_and(|name| name.starts_with("Ellipsis") || name.starts_with("Page")) {
            app.press(Key::Tab);
        }
        app.press(Key::Enter);
        let now: usize = shown(&app).parse().unwrap();
        assert!(now > 2, "the ellipsis jumped ahead");
        assert_eq!(focused(&app), Some(now.to_string()), "focus moves to the page it jumped to");
    }

    #[test]
    fn breadcrumb_steps_are_links_with_noninteractive_current_page() {
        let went = Rc::new(core::cell::RefCell::new(""));
        let (w1, w2) = (went.clone(), went.clone());
        let mut app = Harness::rx(500.0, 100.0, move |_| Breadcrumb::new().step(Text::untranslated("Home"), move |_| *w1.borrow_mut() = "home").step(Text::untranslated("Library"), move |_| *w2.borrow_mut() = "library").current(Text::untranslated("Data")).into());
        let links: Vec<String> = nodes(&app, Role::Link).into_iter().map(|link| link.name).collect();
        assert_eq!(links, ["Home", "Library", "Data"]);
        let current = nodes(&app, Role::Link).into_iter().find(|link| link.name == "Data").unwrap();
        assert!(current.current && !current.focusable);
        app.click("Data");
        assert_eq!(*went.borrow(), "");
        app.click("Library");
        assert_eq!(*went.borrow(), "library");
        assert!(app.bounds("Home").x < app.bounds("Library").x);
    }
}

mod display {
    use super::*;

    #[test]
    fn description_items_fill_their_span_of_the_row() {
        let app = Harness::rx(600.0, 300.0, |_| {
            DescriptionList::new().columns(3).bordered(false).w(px(600.0)).item(Text::untranslated("Name"), Text::untranslated("Ada"), 1).item(Text::untranslated("Email"), Text::untranslated("ada@example.com"), 2).item(Text::untranslated("Address"), Text::untranslated("1 Analytical Way"), 3).into()
        });
        let (name, email, address) = (app.bounds("Name"), app.bounds("Email"), app.bounds("Address"));
        assert_eq!(name.y, email.y, "the first two share a row");
        assert!(address.y > name.y, "a full-width item starts a new row");
        assert!((email.x - name.x - 200.0).abs() < 1.0, "a one-column item takes a third");
    }

    /// Where a row cannot hold its cells side by side (a phone), they wrap,
    /// each filling its line, and values keep their words whole.
    #[test]
    fn description_items_wrap_where_they_do_not_fit() {
        let app = Harness::rx(325.0, 300.0, |_| DescriptionList::new().columns(2).item(Text::untranslated("Name"), Text::untranslated("Ada Lovelace"), 1).item(Text::untranslated("Role"), Text::untranslated("Administrator"), 1).into());
        let (name, role, value) = (app.bounds("Name"), app.bounds("Role"), app.bounds("Ada Lovelace"));
        assert!(role.y > name.y, "Role wraps under Name: {name:?} {role:?}");
        assert_eq!(value.height, 20.0, "the value fits on one line once its cell fills the row: {value:?}");
    }

    // gpui-component: empty.rs
    #[test]
    fn test_empty_builder() {
        let app = Harness::rx(400.0, 300.0, |_| Empty::new().title(Text::untranslated("Replaced title")).description(Text::untranslated("Replaced description")).media(craft_ui::rx::icon(IconName::Inbox)).title(Text::untranslated("Title")).description(Text::untranslated("Description")).action(Button::new(Text::untranslated("Action")).id(Ids::B)).into());
        assert!(app.exists("Title") && app.exists("Description") && app.exists("Action"));
        assert!(!app.exists("Replaced title") && !app.exists("Replaced description"), "a later setter replaces an earlier one");
        assert!(app.bounds("Title").y < app.bounds("Description").y && app.bounds("Description").y < app.bounds("Action").y);
    }

    #[test]
    fn media_keeps_intrinsic_width_and_slot_alignment() {
        let app = Harness::rx(400.0, 300.0, |_| Empty::new().media(div().id(Ids::Media).size_10()).title(Text::untranslated("Nothing here")).into());
        let (media, title) = (app.bounds(Ids::Media), app.bounds("Nothing here"));
        assert_eq!(media.width, 40.0);
        assert!(((media.x + media.width / 2.0) - (title.x + title.width / 2.0)).abs() < 1.0, "centered on the title");
    }

    #[test]
    fn group_box_titles_a_group() {
        let app = Harness::rx(400.0, 300.0, |_| GroupBox::new().title(Text::untranslated("Notifications")).with_variant(craft_ui::components::GroupBoxVariant::Outline).child(Text::untranslated("Email")).into());
        assert!(app.bounds("Notifications").y < app.bounds("Email").y);
        assert_eq!(nodes(&app, Role::Group).len(), 1);
    }

    #[test]
    fn a_card_stacks_its_parts_and_is_named_by_its_title() {
        let app = Harness::rx(400.0, 400.0, |_| Card::new()
            .header(Text::untranslated("Header"))
            .title(Text::untranslated("Plan"))
            .description(Text::untranslated("Billed monthly"))
            .child(Text::untranslated("Body"))
            .footer(Text::untranslated("Footer"))
            .into());
        let ys: Vec<f32> = ["Header", "Plan", "Billed monthly", "Body", "Footer"].iter().map(|t| app.bounds(*t).y).collect();
        assert!(ys.windows(2).all(|w| w[0] < w[1]), "top to bottom: {ys:?}");
        let group = nodes(&app, Role::Group);
        assert_eq!(group.len(), 1);
        assert_eq!(group[0].name, "Plan");
    }

    #[test]
    fn an_aspect_ratio_box_is_as_tall_as_its_ratio_says() {
        for ratio in [16.0 / 9.0, 1.0, 3.0 / 4.0] {
            let app = Harness::rx(320.0, 600.0, move |_| div().w(px(320.0)).child(AspectRatio::new(ratio).child(div().id(Ids::Value))).into());
            let b = app.bounds(Ids::Value);
            assert_eq!(b.width, 320.0, "it covers the box");
            assert!((b.height - 320.0 / ratio).abs() < 0.5, "{ratio}: {b:?}");
        }
    }

    #[test]
    fn a_contained_child_keeps_its_size_in_the_middle() {
        let app = Harness::rx(320.0, 600.0, |_| div().w(px(320.0)).child(AspectRatio::square().contain().child(div().id(Ids::Value).size(Axes::BOTH, px(40.0)))).into());
        let b = app.bounds(Ids::Value);
        assert_eq!((b.x, b.y, b.width, b.height), (140.0, 140.0, 40.0, 40.0));
    }

    #[test]
    fn typography_sets_headings_as_headings_and_sizes_them_by_level() {
        let app = Harness::rx(600.0, 600.0, |_| div()
            .child(Typography::h1(Text::untranslated("One")))
            .child(Typography::h2(Text::untranslated("Two")))
            .child(Typography::h4(Text::untranslated("Four")))
            .child(Typography::paragraph(Text::untranslated("Body")))
            .child(Typography::small(Text::untranslated("Fine")))
            .into());
        let levels: Vec<_> = app.accessibility().into_iter().filter_map(|n| match n.role { Role::Heading(l) => Some((l, n.name)), _ => None }).collect();
        assert_eq!(levels, [(1, "One".to_string()), (2, "Two".to_string()), (4, "Four".to_string())]);
        let heights: Vec<f32> = ["One", "Two", "Four", "Body", "Fine"].iter().map(|t| app.bounds(*t).height).collect();
        assert!(heights.windows(2).all(|w| w[0] >= w[1]), "larger by level: {heights:?}");
    }

    #[test]
    fn truncated_typography_stays_on_one_line() {
        let long = "A sentence long enough to wrap several times in a narrow column of text";
        let app = Harness::rx(600.0, 600.0, move |_| div().w(px(120.0))
            .child(div().id(Ids::Value).child(Typography::paragraph(Text::untranslated(long)).truncate()))
            .child(div().id(Ids::B).child(Typography::paragraph(Text::untranslated(long))))
            .into());
        assert!(app.bounds(Ids::Value).height * 2.0 < app.bounds(Ids::B).height);
    }

    #[test]
    fn a_card_leaves_out_the_parts_it_is_not_given() {
        let app = Harness::rx(400.0, 400.0, |_| Card::new().child(div().id(Ids::Value).h(px(20.0))).into());
        let (card, body) = (nodes(&app, Role::Group)[0].bounds, app.bounds(Ids::Value));
        // Only the body: the card's padding all round it, and nothing else.
        assert!((body.y - card.y - 13.0).abs() < 0.5 && (card.y + card.height - body.y - body.height - 13.0).abs() < 0.5, "{card:?} {body:?}");
    }
}

mod dialog {
    use super::*;
    use craft_ui::components::{CloseReason, Edge};
    use craft_ui::name::{Id, Part};
    use craft_ui::rx::components::TextInput;
    use std::cell::RefCell;

    /// A page with an Open button, a button beside it and a dialog over a
    /// cell, with motion reduced so entrances settle on their first frame,
    /// as GPUI-Kit's dialog tests set up their window. The test opens and
    /// closes it (`set`) and reads it (`is_open`).
    struct Page {
        open: HostCell<(u32, bool)>,
        beneath: Rc<Cell<u32>>,
        app: Harness,
    }

    impl Page {
        fn set(&mut self, on: bool) {
            let (n, _) = self.open.peek();
            self.open.set((n + 1, on));
            self.app.frame();
        }
        fn is_open(&self) -> bool { self.app.text(Ids::Value) == "true" }
    }

    fn page(dialog: impl for<'b> FnOnce(&mut Ui<'b>, Input<'b, bool>) -> View<'b> + 'static) -> Page {
        env::set(env::ReducedMotion, true);
        let open = HostCell::new((0u32, false));
        let beneath = counter();
        let (host, b) = (open.clone(), beneath.clone());
        let app = Harness::rx(800.0, 600.0, move |cx| {
            let cell = cx.input(false);
            cx.effect(move |cx| host.get(cx), move |cx, (n, on)| if n > 0 { cx[cell] = on });
            column()
                .p_4()
                .gap_2()
                .child(Button::new(Text::untranslated("Open")).id(Ids::Open).on_click(move |cx| cx[cell] = true))
                .child(Button::new(Text::untranslated("Beneath")).id(Ids::Beneath).on_click(move |_| bump(&b)))
                .child(text(move |cx| Text::data(format!("{}", cx[cell]))).id(Ids::Value))
                .child(dialog(cx, cell))
                .into()
        });
        Page { open, beneath, app }
    }

    #[view]
    fn simple<'b>(_: &mut Ui<'b>, open: Input<'b, bool>) {
        Dialog::new(open).id(Ids::D)
            .title(Text::untranslated("Edit profile"))
            .description(Text::untranslated("Make changes to your profile."))
            .content(|cx| {
                let name = cx.input(String::new());
                column().gap_2().child(TextInput::new(name).id(Ids::Name).placeholder(Text::untranslated("Name"))).into()
            })
            .footer(move |_| Button::new(Text::untranslated("Save")).id(Ids::Save).on_click(move |cx| cx[open] = false).into())
    }

    // gpui-base: dialog.rs
    #[test]
    fn a_dialog_takes_an_accessible_name() {
        let mut p = page(simple);
        assert!(nodes(&p.app, Role::Dialog).is_empty());
        p.set(true);
        assert_eq!(node(&p.app, Role::Dialog).name, "Edit profile");
    }

    #[test]
    fn close_trigger_supplies_accessible_button() {
        let mut p = page(simple);
        p.set(true);
        assert!(nodes(&p.app, Role::Button).iter().any(|b| b.name == "Close"));
        p.app.click(Id::new(Ids::D).child(Part::Close));
        assert!(!p.is_open());
    }

    #[test]
    fn close_trigger_activates_once_and_respects_cancel_veto() {
        let requests = Rc::new(RefCell::new(Vec::new()));
        let allow = Rc::new(Cell::new(false));
        let (r, a) = (requests.clone(), allow.clone());
        let mut p = page(move |_, open| {
            Dialog::new(open).id(Ids::D)
                .title(Text::untranslated("Unsaved changes"))
                .on_close_request(move |_, reason| {
                    r.borrow_mut().push(reason);
                    a.get()
                })
                .into()
        });
        p.set(true);
        p.app.click(Id::new(Ids::D).child(Part::Close));
        assert!(p.is_open(), "vetoed");
        allow.set(true);
        p.app.click(Id::new(Ids::D).child(Part::Close));
        assert!(!p.is_open());
        assert_eq!(*requests.borrow(), [CloseReason::CloseButton, CloseReason::CloseButton], "once per activation");
    }

    #[test]
    fn trigger_opens_shared_handle_and_reports_reason() {
        let reasons = Rc::new(RefCell::new(Vec::new()));
        let r = reasons.clone();
        let mut p = page(move |_, open| Dialog::new(open).id(Ids::D).title(Text::untranslated("T")).on_close_request(move |_, reason| {
            r.borrow_mut().push(reason);
            true
        }).into());
        p.app.click("Open");
        assert!(p.is_open());
        p.app.press(Key::Escape);
        p.app.click("Open");
        p.app.click((4.0, 590.0));
        assert_eq!(*reasons.borrow(), [CloseReason::Escape, CloseReason::Backdrop]);
        assert!(!p.is_open());
    }

    #[test]
    fn the_backdrop_fills_the_host() {
        let mut p = page(simple);
        p.set(true);
        let target = p.app.bounds("Beneath");
        p.app.click((target.x + 4.0, target.y + 4.0));
        assert_eq!(p.beneath.get(), 0, "the backdrop covers what is beneath");
        assert!(!p.is_open(), "and a press on it closes the dialog");
    }

    #[test]
    fn pressing_the_popup_does_not_dismiss() {
        let mut p = page(simple);
        p.set(true);
        p.app.click("Make changes to your profile.");
        assert!(p.is_open());
    }

    #[test]
    fn the_popup_is_centered_by_default() {
        let mut p = page(|_, open| Dialog::new(open).id(Ids::D).title(Text::untranslated("Centered")).width(px(400.0)).centered().into());
        p.set(true);
        let panel = p.app.bounds(Ids::D);
        assert!((panel.x + panel.width / 2.0 - 400.0).abs() < 1.0, "{panel:?}");
        assert!((panel.y + panel.height / 2.0 - 300.0).abs() < 1.0, "{panel:?}");
    }

    // gpui-component: dialog/dialog.rs
    #[test]
    fn a_dialog_larger_than_the_window_stays_inside_it() {
        let mut p = page(|_, open| Dialog::new(open).id(Ids::D).title(Text::untranslated("Wide")).width(px(1400.0)).into());
        p.set(true);
        let panel = p.app.bounds(Ids::D);
        assert!(panel.x >= 0.0 && panel.x + panel.width <= 800.0, "{panel:?}");
    }

    #[test]
    fn closing_the_top_dialog_leaves_the_one_below_mounted() {
        let mut p = page(|cx, open| {
            let second = cx.input(false);
            column()
                .child(Dialog::new(open).id(Ids::First).title(Text::untranslated("First")).content(move |_| Button::new(Text::untranslated("More")).id(Ids::More).on_click(move |cx| cx[second] = true).into()))
                .child(Dialog::new(second).id(Ids::Second).title(Text::untranslated("Second")))
                .child(text(move |cx| Text::data(format!("{}", cx[second]))).id(Ids::SecondContent))
                .into()
        });
        p.set(true);
        p.app.click("More");
        let dialogs = |app: &Harness| nodes(app, Role::Dialog).into_iter().map(|n| n.name).collect::<Vec<_>>();
        assert_eq!(dialogs(&p.app), ["Second"], "a modal over another: only the top one is exposed, as aria-modal makes it");
        p.app.press(Key::Escape);
        assert!(p.is_open() && p.app.text(Ids::SecondContent) == "false", "Escape closes the top one");
        assert_eq!(dialogs(&p.app), ["First"], "and the one below is exposed again");
        assert_eq!(focused(&p.app).as_deref(), Some("More"), "focus returns to what opened it");
    }

    /// Enter in a field of a dialog runs its default action; Enter on a
    /// focused button clicks that button instead.
    #[test]
    fn enter_in_a_field_submits_and_on_a_button_clicks_it() {
        let log = Rc::new(std::cell::RefCell::new(Vec::new()));
        let (a, b) = (log.clone(), log.clone());
        let mut p = page(move |_, open| Dialog::new(open).id(Ids::D).title(Text::untranslated("Rename"))
            .on_submit(move |_| a.borrow_mut().push("submit"))
            .content(|cx| { let name = cx.input(String::new()); TextInput::new(name).id(Ids::Name).into() })
            .footer(move |_| { let b = b.clone(); Button::new(Text::untranslated("Cancel")).id(Ids::Save).on_click(move |_| b.borrow_mut().push("cancel")).into() })
            .into());
        p.set(true);
        p.app.click(Ids::Name);
        p.app.type_text("x");
        p.app.press(Key::Enter);
        p.app.press(Key::Tab);
        assert_eq!(focused(&p.app).as_deref(), Some("Cancel"));
        p.app.press(Key::Enter);
        assert_eq!(*log.borrow(), ["submit", "cancel"]);
    }

    /// While a modal dialog is open, what is behind it is out of the
    /// accessibility tree, and Tab stays inside the dialog.
    #[test]
    fn behind_a_modal_is_hidden_from_assistive_technology() {
        let mut p = page(simple);
        assert!(p.app.accessibility().iter().any(|n| n.name == "Beneath"));
        p.set(true);
        let names: Vec<_> = p.app.accessibility().into_iter().map(|n| n.name).collect();
        assert!(!names.iter().any(|n| n == "Beneath"), "{names:?}");
        for _ in 0..4 { p.app.press(Key::Tab); assert_ne!(focused(&p.app).as_deref(), Some("Beneath")); }
        p.set(false);
        assert!(p.app.accessibility().iter().any(|n| n.name == "Beneath"), "back once it closes");
    }

    #[test]
    fn closing_dialog_does_not_block_input_beneath_it() {
        let mut p = page(simple);
        p.set(true);
        p.app.press(Key::Escape);
        p.app.click("Beneath");
        assert_eq!(p.beneath.get(), 1);
    }

    #[test]
    fn focus_moves_in_cycles_inside_and_returns_to_the_trigger() {
        let mut p = page(simple);
        p.app.press(Key::Tab);
        assert_eq!(focused(&p.app).as_deref(), Some("Open"));
        p.app.press(Key::Enter);
        assert!(p.is_open());
        assert_eq!(focused(&p.app).as_deref(), Some("Name"), "focus moves to the first field");
        let mut seen = Vec::new();
        for _ in 0..4 {
            p.app.press(Key::Tab);
            seen.push(focused(&p.app).unwrap_or_default());
        }
        assert_eq!(seen, ["Save", "Close", "Name", "Save"], "Tab cycles inside the dialog");
        p.app.press(Key::Escape);
        assert_eq!(focused(&p.app).as_deref(), Some("Open"), "focus returns to the trigger");
    }

    // gpui-base: alert_dialog.rs
    #[test]
    fn backdrop_is_not_closable_by_default() {
        let confirmed = Rc::new(Cell::new(false));
        let c = confirmed.clone();
        let mut p = page(move |_, open| {
            AlertDialog::new(open).id(Ids::Delete)
                .title(Text::untranslated("Delete project?"))
                .description(Text::untranslated("This can't be undone."))
                .ok_text(Text::untranslated("Delete"))
                .danger()
                .on_ok(move |_| {
                    c.set(true);
                    true
                })
                .into()
        });
        p.set(true);
        assert_eq!(node(&p.app, Role::AlertDialog).name, "Delete project?");
        p.app.click((4.0, 590.0));
        assert!(p.is_open(), "the backdrop does not close it");
        assert_eq!(focused(&p.app).as_deref(), Some("Cancel"), "the safe choice has focus");
        // Unlike GPUI-Kit's, Escape cancels it (WAI-ARIA's alert dialog
        // pattern), never confirming.
        p.app.press(Key::Escape);
        assert!(!p.is_open() && !confirmed.get(), "Escape cancels");
        p.set(true);
        p.app.click("Delete");
        assert!(confirmed.get() && !p.is_open());
    }

    // gpui-component: dialog/alert_dialog.rs
    #[test]
    fn the_direct_builders_match_button_props() {
        let mut p = page(|_, open| AlertDialog::new(open).id(Ids::A).title(Text::untranslated("Sure?")).ok_text(Text::untranslated("Yes")).no_cancel().into());
        p.set(true);
        assert!(p.app.exists("Yes") && !p.app.exists("Cancel"));
        p.app.click("Yes");
        assert!(!p.is_open());
    }

    #[test]
    fn escape_cancels_an_alert_but_its_backdrop_does_not() {
        let cancelled = counter();
        let c = cancelled.clone();
        let mut p = page(move |_, open| AlertDialog::new(open).id(Ids::A).title(Text::untranslated("Delete?")).on_cancel(move |_| bump(&c)).into());
        p.set(true);
        p.app.click((5.0, 5.0));
        assert!(p.is_open(), "a press on the backdrop leaves the question open");
        p.app.press(Key::Escape);
        assert!(!p.is_open(), "Escape closes it");
        assert_eq!(cancelled.get(), 1, "as Cancel would: on_cancel ran");

        let mut p = page(|_, open| AlertDialog::new(open).id(Ids::A).title(Text::untranslated("Delete?")).keyboard(false).into());
        p.set(true);
        p.app.press(Key::Escape);
        assert!(p.is_open(), "keyboard(false): Escape does nothing");
    }

    // gpui-base: sheet.rs
    #[test]
    fn overlay_close_requests_then_notifies() {
        let reasons = Rc::new(RefCell::new(Vec::new()));
        let r = reasons.clone();
        let mut p = page(move |_, open| Sheet::new(open).id(Ids::S).title(Text::untranslated("Filters")).on_close_request(move |_, reason| {
            r.borrow_mut().push(reason);
            true
        }).into());
        p.set(true);
        let panel = p.app.bounds(Ids::S);
        assert_eq!((panel.x + panel.width, panel.height), (800.0, 600.0), "against the right edge, full height");
        p.app.click((10.0, 10.0));
        assert_eq!(*reasons.borrow(), [CloseReason::Backdrop]);
        assert!(!p.is_open());
    }

    #[test]
    fn non_closable_overlay_does_not_request_close() {
        let requests = counter();
        let r = requests.clone();
        let mut p = page(move |_, open| Sheet::new(open).id(Ids::S).edge(Edge::Left).backdrop_keeps_open().on_close_request(move |_, _| {
            bump(&r);
            true
        }).into());
        p.set(true);
        p.app.click((790.0, 10.0));
        assert_eq!(requests.get(), 0);
        assert!(p.is_open());
    }

    #[test]
    fn escape_uses_the_same_close_order_and_registers_focus_trap() {
        let mut p = page(|_, open| Sheet::new(open).id(Ids::S).title(Text::untranslated("Filters")).content(|cx| { let on = cx.input(false); Checkbox::new(on).id(Ids::C).label(Text::untranslated("Only open")).into() }).into());
        p.app.click("Open");
        assert_eq!(focused(&p.app).as_deref(), Some("Only open"));
        p.app.press(Key::Tab);
        p.app.press(Key::Tab);
        assert_eq!(focused(&p.app).as_deref(), Some("Only open"), "Tab stays in the sheet");
        p.app.press(Key::Escape);
        assert!(!p.is_open());
        assert_eq!(focused(&p.app).as_deref(), Some("Open"));
    }
}

mod menu {
    use super::*;
    use craft_ui::name::{Id, Part};
    use std::cell::RefCell;

    type Log = Rc<RefCell<Vec<&'static str>>>;

    /// The dropdown; `wrap_on` turns Word wrap on from outside, and its
    /// state shows under `Ids::Value`.
    fn dropdown() -> (Log, HostCell<bool>, Harness) {
        let log: Log = Rc::new(RefCell::new(Vec::new()));
        let wrap_on = HostCell::new(false);
        let (l, w) = (log.clone(), wrap_on.clone());
        let app = Harness::rx(600.0, 400.0, move |cx| {
            let wrap = cx.input(false);
            cx.effect(move |cx| w.get(cx), move |cx, on| if on { cx[wrap] = true });
            let (l1, l2, l3) = (l.clone(), l.clone(), l.clone());
            column()
                .p_4()
                .child(
                    DropdownMenu::new().id(Ids::Actions)
                        .trigger(Button::new(Text::untranslated("Actions")).id(Ids::ActionsTrigger).outline())
                        .menu(move |menu| {
                            menu.label(Text::untranslated("Edit"))
                                .entry(MenuItem::new(Text::untranslated("Rename")).icon(IconName::Pencil).shortcut(craft_ui::shortcut!("f2")).on_click(move |_| l1.borrow_mut().push("rename")))
                                .entry(MenuItem::new(Text::untranslated("Duplicate")).disabled(true).on_click(move |_| l2.borrow_mut().push("duplicate")))
                                .separator()
                                .check_item(Text::untranslated("Word wrap"), move |cx| cx[wrap], move |cx| cx[wrap] = !cx[wrap])
                                .entry(MenuItem::new(Text::untranslated("⌫")).accessibility_label(Text::untranslated("Delete")).on_click(move |_| l3.borrow_mut().push("delete")))
                        }),
                )
                .child(text(move |cx| Text::data(format!("{}", cx[wrap]))).id(Ids::Value))
                .into()
        });
        (log, wrap_on, app)
    }

    // gpui-component: menu/context_menu.rs, dropdown_menu.rs
    #[test]
    fn menu_takes_focus_before_its_first_frame() {
        let (_, _, mut app) = dropdown();
        app.click("Actions");
        assert_eq!(focused(&app).as_deref(), Some("Rename"), "the first enabled item has focus as the menu opens");
        assert_eq!(nodes(&app, Role::Menu).len(), 1);
    }

    #[test]
    fn shortcut_hint_is_painted_on_the_frame_the_menu_opens() {
        let (_, _, mut app) = dropdown();
        app.click("Actions");
        assert!(app.exists("F2"));
    }

    #[test]
    fn item_click_fires_once_from_rows_without_an_id() {
        let (log, _, mut app) = dropdown();
        app.click("Actions");
        app.click("Rename");
        assert_eq!(*log.borrow(), ["rename"]);
        assert!(nodes(&app, Role::Menu).is_empty(), "choosing closes the menu");
    }

    #[test]
    fn action_bubbles_from_trigger_and_focus_restores_on_dismiss() {
        let (_, _, mut app) = dropdown();
        app.press(Key::Tab);
        app.press(Key::Enter);
        assert_eq!(focused(&app).as_deref(), Some("Rename"));
        app.press(Key::Escape);
        assert!(nodes(&app, Role::Menu).is_empty());
        assert_eq!(focused(&app).as_deref(), Some("Actions"), "focus goes back to the trigger");
    }

    #[test]
    fn arrows_skip_disabled_items_and_enter_chooses() {
        let (log, _, mut app) = dropdown();
        app.press(Key::Tab);
        app.press(Key::Down);
        assert_eq!(focused(&app).as_deref(), Some("Rename"), "Down on the trigger opens the menu");
        app.press(Key::Down);
        assert_eq!(focused(&app).as_deref(), Some("Word wrap"), "Duplicate is disabled");
        app.press(Key::Enter);
        assert_eq!(shown(&app), "true");
        app.press(Key::Enter);
        app.press(Key::End);
        assert_eq!(focused(&app).as_deref(), Some("Delete"));
        app.press(Key::Down);
        assert_eq!(focused(&app).as_deref(), Some("Rename"), "wraps");
        app.press(Key::Space);
        assert_eq!(*log.borrow(), ["rename"]);
        assert_eq!(focused(&app).as_deref(), Some("Actions"));
    }

    #[test]
    fn checked_items_report_their_state() {
        let (_, wrap, mut app) = dropdown();
        wrap.set(true);
        app.click("Actions");
        // A checked item is a `menuitemcheckbox` (React Aria's menu with a
        // selection), the others `menuitem`s.
        let items: Vec<_> = app.accessibility().into_iter().filter(|n| matches!(n.role, Role::MenuItem | Role::MenuItemCheckbox)).map(|item| (item.name, item.role, item.checked, item.disabled)).collect();
        assert_eq!(
            items,
            [(String::from("Rename"), Role::MenuItem, None, false), (String::from("Duplicate"), Role::MenuItem, None, true), (String::from("Word wrap"), Role::MenuItemCheckbox, Some(true), false), (String::from("Delete"), Role::MenuItem, None, false)]
        );
    }

    #[test]
    fn tab_closes_the_menu() {
        let (_, _, mut app) = dropdown();
        app.click("Actions");
        app.press(Key::Tab);
        assert!(nodes(&app, Role::Menu).is_empty());
    }

    // gpui-component: menu/menu_item.rs, popup_menu.rs
    #[test]
    fn aria_label_sets_accessible_name() {
        let (_, _, mut app) = dropdown();
        app.click("Actions");
        assert!(nodes(&app, Role::MenuItem).iter().any(|item| item.name == "Delete"));
    }

    #[test]
    fn popup_menu_item_a11y_label_uses_visible_label() {
        let (_, _, mut app) = dropdown();
        app.click("Actions");
        assert_eq!(nodes(&app, Role::MenuItem)[0].name, "Rename");
    }

    #[test]
    fn context_menu_opens_at_the_pointer() {
        let log: Log = Rc::new(RefCell::new(Vec::new()));
        let l = log.clone();
        let mut app = Harness::rx(600.0, 400.0, move |_| ContextMenu::new().id(Ids::Canvas).menu(move |menu| menu.item(Text::untranslated("Paste"), move |_| l.borrow_mut().push("paste"))).child(div().id(Ids::Area).size(Axes::BOTH, px(300.0)).bg(craft_ui::theme::colors().muted)).into());
        app.right_click((120.0, 80.0));
        let menu = app.bounds(Id::new(Ids::Canvas).child(Part::Content));
        assert_eq!((menu.x, menu.y), (120.0, 80.0));
        assert_eq!(focused(&app).as_deref(), Some("Paste"));
        app.click((500.0, 350.0));
        app.advance(craft_ui::motion::Motion::Fast.ms() + 1.0);
        assert!(!app.exists(Id::new(Ids::Canvas).child(Part::Content)), "a press outside closes it");
        app.right_click((40.0, 40.0));
        app.press(Key::Enter);
        assert_eq!(*log.borrow(), ["paste"]);
    }
}

mod select {
    use super::*;

    const FRUIT: [&str; 5] = ["Apple", "Banana", "Cherry", "Durian", "Elderberry"];

    /// A select over a cell starting at `initial`, then an After button;
    /// the value shows under `Ids::Value` (`{:?}`), and `outside` sets it.
    fn select(initial: Option<&'static str>, configure: impl for<'b> FnOnce(Select<'b, &'static str>) -> Select<'b, &'static str> + 'static) -> (HostCell<Option<Option<&'static str>>>, Harness) {
        let outside = HostCell::new(None);
        let o = outside.clone();
        let app = Harness::rx(500.0, 500.0, move |cx| {
            let value = cx.input(initial);
            cx.effect(move |cx| o.get(cx), move |cx, set| if let Some(v) = set { cx[value] = v });
            column().p_4().gap_2()
                .child(configure(Select::new(value).id(Ids::Fruit).items(FRUIT.to_vec()).placeholder(Text::untranslated("Pick a fruit"))))
                .child(Button::new(Text::untranslated("After")).id(Ids::After))
                .child(text(move |cx| Text::data(format!("{:?}", cx[value]))).id(Ids::Value))
                .into()
        });
        (outside, app)
    }

    fn open(app: &Harness) -> bool {
        node(app, Role::Combobox).expanded == Some(true)
    }

    // gpui-base: select.rs
    #[test]
    fn arrows_open_and_transfer_focus_to_content() {
        let (_, mut app) = select(Some("Cherry"), |s| s);
        app.press(Key::Tab);
        app.press(Key::Down);
        assert!(open(&app));
        assert_eq!(focused(&app).as_deref(), Some("Cherry"), "the chosen item has focus");
        app.press(Key::Down);
        assert_eq!(focused(&app).as_deref(), Some("Durian"));
        app.press(Key::Home);
        assert_eq!(focused(&app).as_deref(), Some("Apple"));
    }

    #[test]
    fn confirm_opens_a_closed_select() {
        let (_, mut app) = select(None, |s| s);
        app.press(Key::Tab);
        app.press(Key::Enter);
        assert!(open(&app));
        assert_eq!(focused(&app).as_deref(), Some("Apple"), "nothing chosen: the first item");
    }

    #[test]
    fn space_opens_and_confirms_a_non_searchable_select() {
        let (_, mut app) = select(None, |s| s);
        app.press(Key::Tab);
        app.press(Key::Space);
        app.press(Key::Down);
        app.press(Key::Space);
        assert_eq!(shown(&app), "Some(\"Banana\")");
        assert!(!open(&app));
    }

    #[test]
    fn space_in_a_select_search_input_remains_text() {
        let (_, mut app) = select(None, |s| s.searchable(true));
        app.click(Ids::Fruit);
        app.type_text("elder ");
        assert!(open(&app), "typing a space does not choose");
        assert_eq!(shown(&app), "None");
        let options: Vec<String> = nodes(&app, Role::Option).into_iter().map(|o| o.name).collect();
        assert!(options.is_empty(), "'elder ' (with the space) matches nothing: {options:?}");
        app.press(Key::Backspace);
        let options: Vec<String> = nodes(&app, Role::Option).into_iter().map(|o| o.name).collect();
        assert_eq!(options, ["Elderberry"]);
        app.press(Key::Enter);
        assert_eq!(shown(&app), "Some(\"Elderberry\")", "Enter in the search field takes the first match");
    }

    #[test]
    fn escape_closes_and_restores_trigger_focus() {
        let (_, mut app) = select(Some("Banana"), |s| s);
        app.press(Key::Tab);
        app.press(Key::Enter);
        app.press(Key::Down);
        app.press(Key::Escape);
        assert!(!open(&app));
        assert_eq!(shown(&app), "Some(\"Banana\")", "Escape chooses nothing");
        assert!(node(&app, Role::Combobox).focused);
    }

    #[test]
    fn disabled_select_is_not_keyboard_interactive() {
        let (_, mut app) = select(None, |s| s.disabled(|_| true));
        app.press(Key::Tab);
        assert_eq!(focused(&app).as_deref(), Some("After"), "Tab passes over it");
        app.click(Ids::Fruit);
        assert!(!open(&app));
        assert!(node(&app, Role::Combobox).disabled);
    }

    #[test]
    fn projects_application_owned_accessible_state() {
        let (outside, app) = select(None, |s| s);
        let combo = node(&app, Role::Combobox);
        assert_eq!((combo.name.as_str(), combo.value_text.as_deref(), combo.expanded), ("Pick a fruit", Some(""), Some(false)));
        outside.set(Some(Some("Cherry")));
        assert_eq!(node(&app, Role::Combobox).value_text.as_deref(), Some("Cherry"));
    }

    #[test]
    fn confirm_is_consumed_when_opening_and_accepting() {
        let submits = counter();
        let s = submits.clone();
        let mut app = Harness::rx(400.0, 400.0, move |cx| {
            let value = cx.input(None::<&'static str>);
            div().on(KeyDown, move |_, event| if event.key == Key::Enter { bump(&s) })
                .child(Select::new(value).id(Ids::Fruit).items(FRUIT.to_vec()))
                .child(text(move |cx| Text::data(format!("{:?}", cx[value]))).id(Ids::Value))
                .into()
        });
        app.press(Key::Tab);
        app.press(Key::Enter);
        app.press(Key::Enter);
        assert_eq!(shown(&app), "Some(\"Apple\")");
        assert_eq!(submits.get(), 0, "neither Enter reaches the form");
    }

    // gpui-component: select.rs
    #[test]
    fn an_explicit_accessibility_label_does_not_replace_the_placeholder() {
        let (_, app) = select(None, |s| s.accessibility_label(Text::untranslated("Favorite fruit")));
        assert_eq!(node(&app, Role::Combobox).name, "Favorite fruit");
        assert!(app.exists("Pick a fruit"));
    }

    #[test]
    fn test_select_initial_selection_seeds_cursor() {
        let (_, mut app) = select(Some("Durian"), |s| s);
        app.click(Ids::Fruit);
        assert_eq!(focused(&app).as_deref(), Some("Durian"));
        let selected: Vec<_> = nodes(&app, Role::Option).into_iter().filter(|o| o.selected == Some(true)).map(|o| o.name).collect();
        assert_eq!(selected, ["Durian"]);
    }

    #[test]
    fn test_select_set_selected_value_clears_search_query() {
        let (_, mut app) = select(None, |s| s.searchable(true));
        app.click(Ids::Fruit);
        app.type_text("an");
        app.click("Banana");
        assert_eq!(shown(&app), "Some(\"Banana\")");
        app.click(Ids::Fruit);
        assert_eq!(nodes(&app, Role::Option).len(), 5, "the search starts empty again");
    }

    #[test]
    fn test_select_accessibility_value_tracks_placeholder_and_selection() {
        let (outside, mut app) = select(None, |s| s);
        assert!(app.exists("Pick a fruit"));
        app.click(Ids::Fruit);
        app.click("Cherry");
        assert!(!app.exists("Pick a fruit") && app.exists("Cherry"));
        assert_eq!(node(&app, Role::Combobox).value_text.as_deref(), Some("Cherry"));
        outside.set(Some(None));
        app.frame();
        assert!(app.exists("Pick a fruit"));
    }

    #[test]
    fn replacing_items_reconciles_the_cursor_and_selection() {
        let items = HostCell::new(FRUIT.to_vec());
        let i = items.clone();
        let mut app = Harness::rx(400.0, 400.0, move |cx| {
            let value = cx.input(Some("Cherry"));
            column().child(Select::new(value).id(Ids::Fruit).items_with(move |cx| i.get(cx))).child(text(move |cx| Text::data(format!("{:?}", cx[value]))).id(Ids::Value)).into()
        });
        items.set(vec!["Apple", "Cherry"]);
        app.advance(0.0);
        assert_eq!(shown(&app), "Some(\"Cherry\")", "still listed: still chosen");
        items.set(vec!["Apple", "Banana"]);
        app.advance(0.0);
        assert_eq!(shown(&app), "None", "gone from the list: cleared");
        app.click(Ids::Fruit);
        assert_eq!(nodes(&app, Role::Option).len(), 2);
    }

    #[test]
    fn disabled_items_cannot_be_confirmed() {
        let (_, mut app) = select(None, |s| s.disabled_items(|item| *item == "Banana"));
        app.click(Ids::Fruit);
        app.click("Banana");
        assert_eq!(shown(&app), "None");
        app.press(Key::Down);
        assert_eq!(focused(&app).as_deref(), Some("Cherry"), "Down from Apple passes Banana");
    }
}

/// The notifications the tests name.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Toast {
    Sync,
    Missing,
    Disk,
}

impl Names<kind::Notification> for Toast {}

/// What a test does to the toasts from outside the app.
enum Op {
    Push(craft_ui::components::Notification),
    DismissNamed(Toast),
    Clear,
}

/// The toasts' handle from outside: ops queued, applied at the next
/// settle; their count shows under `Ids::Value`.
#[derive(Clone)]
struct Driver { ops: Rc<core::cell::RefCell<Vec<Op>>>, due: HostCell<u32> }

impl Driver {
    fn new() -> Self { Driver { ops: Rc::new(core::cell::RefCell::new(Vec::new())), due: HostCell::new(0) } }
    fn send(&self, op: Op) { self.ops.borrow_mut().push(op); self.due.update(|n| *n += 1); }
    /// In the app: applies the queued ops to `toasts`.
    fn attach<'b>(&self, cx: &mut Ui<'b>, toasts: &'b Toasts<'b>) {
        let (ops, due) = (self.ops.clone(), self.due.clone());
        cx.effect(move |cx| due.get(cx), move |cx, _| {
            for op in ops.borrow_mut().drain(..) {
                match op {
                    Op::Push(n) => { toasts.push(cx, n); }
                    Op::DismissNamed(key) => toasts.dismiss_named(cx, key),
                    Op::Clear => toasts.clear(cx),
                }
            }
        });
    }
}

fn count(app: &Harness) -> usize { app.text(Ids::Value).parse().unwrap() }

mod notification {
    use super::*;
    use craft_ui::components::{AlertVariant, Notification, ToastId};
    use craft_ui::name::{Id, Part};

    fn app() -> (Driver, Harness) {
        let driver = Driver::new();
        let d = driver.clone();
        let app = Harness::rx(800.0, 600.0, move |cx| {
            let toasts = Toasts::new(cx);
            d.attach(cx, toasts);
            column()
                .p_4()
                .child(Button::new(Text::untranslated("Save")).id(Ids::Save).on_click(move |cx| { toasts.push(cx, Notification::success(Text::untranslated("Your changes were saved.")).title(Text::untranslated("Saved"))); }))
                .child(text(move |cx| Text::data(format!("{}", toasts.len(cx)))).id(Ids::Value))
                .child(toaster(toasts))
                .into()
        });
        (driver, app)
    }

    // gpui-component: notification.rs
    #[test]
    fn test_notification_builder() {
        let n = Notification::warning(Text::untranslated("Disk almost full")).title(Text::untranslated("Storage")).id(Toast::Disk).autohide(None);
        assert_eq!(n.kind(), AlertVariant::Warning);
        assert_eq!(n, Notification::warning(Text::untranslated("Disk almost full")).autohide(None).id(Toast::Disk).title(Text::untranslated("Storage")), "setters commute");
        assert_ne!(n, Notification::warning(Text::untranslated("Disk almost full")).title(Text::untranslated("Storage")).id(Toast::Disk), "autohide is 5 s by default");
    }

    #[test]
    fn toast_exposes_alert_semantics() {
        let (_, mut app) = app();
        app.click("Save");
        let alert = node(&app, Role::AlertDialog);
        assert!(alert.bounds.x + alert.bounds.width <= 800.0 - 15.0 && alert.bounds.y + alert.bounds.height <= 600.0 - 15.0, "bottom right: {:?}", alert.bounds);
        assert!(app.exists("Saved") && app.exists("Your changes were saved."));
    }

    #[test]
    fn closing_toast_stays_mounted_until_its_transition_finishes() {
        let (_, mut app) = app();
        app.click("Save");
        app.advance(500.0);
        app.click(Id::new(Part::Toaster).child(ToastId::Auto(1)).child(Part::Close));
        assert_eq!(count(&app), 1, "still mounted while it leaves");
        app.advance(300.0);
        assert_eq!(count(&app), 0);
        assert!(nodes(&app, Role::AlertDialog).is_empty());
    }

    #[test]
    fn lifecycle_clock_runs_only_while_a_notification_is_mounted() {
        let (_, mut app) = app();
        app.click("Save");
        app.advance(4000.0);
        assert_eq!(count(&app), 1);
        app.advance(2000.0);
        assert_eq!(count(&app), 0, "closed itself after 5 s and its exit");
        app.advance(10_000.0);
        app.click("Save");
        app.advance(1000.0);
        assert_eq!(count(&app), 1, "a later one starts its own clock");
    }

    #[test]
    fn focus_pauses_autohide_and_present_phase_is_projected() {
        let (_, mut app) = app();
        app.click("Save");
        app.advance(500.0);
        let toast = node(&app, Role::AlertDialog).bounds;
        app.hover((toast.x + 10.0, toast.y + 10.0));
        app.advance(20_000.0);
        assert_eq!(count(&app), 1, "hovering pauses the timeout");
        app.hover((10.0, 500.0));
        app.advance(6000.0);
        assert_eq!(count(&app), 0);
    }

    #[test]
    fn close_with_id_and_element_id_removes_only_matching_key() {
        let (list, mut app) = app();
        list.send(Op::Push(Notification::info(Text::untranslated("Syncing 1 of 3")).id(Toast::Sync).autohide(None)));
        list.send(Op::Push(Notification::info(Text::untranslated("Other"))));
        list.send(Op::Push(Notification::info(Text::untranslated("Syncing 2 of 3")).id(Toast::Sync).autohide(None)));
        app.advance(0.0);
        assert!(!app.exists("Syncing 1 of 3") && app.exists("Syncing 2 of 3") && app.exists("Other"), "the same id replaces");
        list.send(Op::DismissNamed(Toast::Sync));
        app.advance(300.0);
        assert!(!app.exists("Syncing 2 of 3") && app.exists("Other"));
        app.advance(60_000.0);
        assert_eq!(count(&app), 0);
    }

    #[test]
    fn close_by_type_with_no_match_is_noop() {
        let (list, mut app) = app();
        list.send(Op::Push(Notification::info(Text::untranslated("Here")).autohide(None)));
        list.send(Op::DismissNamed(Toast::Missing));
        app.advance(1000.0);
        assert_eq!(count(&app), 1);
        list.send(Op::Clear);
        app.advance(300.0);
        assert_eq!(count(&app), 0);
    }
}

mod overlay_layout {
    use super::*;
    use craft_ui::components::{Notification, ToastId};
    use craft_ui::name::{Id, Part};
    use craft_ui::rx::components::TextInput;

    #[test]
    fn a_dialog_footer_follows_its_content() {
        let app = Harness::rx(800.0, 600.0, |cx| {
            let open = cx.input(true);
            let name = cx.input(String::from("Ada"));
            Dialog::new(open).id(Ids::D)
                .title(Text::untranslated("Edit"))
                .content(move |_| column().child(TextInput::new(name).id(Ids::Field)).into())
                .footer(|_| Button::new(Text::untranslated("OK")).id(Ids::Ok).into())
                .into()
        });
        let (field, ok) = (app.bounds(Ids::Field), app.bounds(Ids::Ok));
        assert!(ok.y >= field.y + field.height, "field {field:?}, footer {ok:?}");
    }

    #[test]
    fn notifications_show_above_a_modal() {
        let driver = Driver::new();
        let d = driver.clone();
        let mut app = Harness::rx(800.0, 600.0, move |cx| {
            let open = cx.input(true);
            let toasts = Toasts::new(cx);
            d.attach(cx, toasts);
            column().child(Sheet::new(open).id(Ids::S).title(Text::untranslated("Sheet"))).child(text(move |cx| Text::data(format!("{}", toasts.len(cx)))).id(Ids::Value)).child(toaster(toasts)).into()
        });
        driver.send(Op::Push(Notification::info(Text::untranslated("Hello")).autohide(None)));
        app.advance(500.0);
        let close = app.bounds(Id::new(Part::Toaster).child(ToastId::Auto(1)).child(Part::Close));
        app.click((close.x + close.width / 2.0, close.y + close.height / 2.0));
        app.advance(300.0);
        assert_eq!(count(&app), 0, "the toast took the click, not the sheet");
    }
}

mod link {
    use super::*;
    use craft_ui::platform::{Platform, take_open_requests};
    use std::cell::RefCell;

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
        craft_ui::env::set(craft_ui::env::Platform, Some(std::rc::Rc::new(Spy(log.clone()))));
        let clicks = log.clone();
        let mut app = Harness::rx(300.0, 100.0, move |_| Link::new(Text::untranslated("Docs")).href(craft_ui::url::Url::from_static("https://example.com/docs")).on_click(move |_| clicks.borrow_mut().push(String::from("click"))).into());
        app.click("Docs");
        assert_eq!(*log.borrow(), ["open https://example.com/docs", "click"], "opened once, before the activation callback");
        craft_ui::env::set(craft_ui::env::Platform, None);
    }

    #[test]
    fn enter_and_space_each_activate_once() {
        craft_ui::env::set(craft_ui::env::Platform, None);
        let mut app = Harness::rx(300.0, 100.0, |_| Link::new(Text::untranslated("Docs")).href(craft_ui::url::Url::from_static("https://example.com")).into());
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
        craft_ui::env::set(craft_ui::env::Platform, Some(std::rc::Rc::new(Spy(log.clone()))));
        let comment = ["https://example.com/ok", "javascript:alert(1)", "java\tscript:alert(1)", "file:///etc/passwd"];
        let mut app = Harness::rx(300.0, 200.0, move |_| {
            column()
                .children(comment.iter().map(|text| match craft_ui::url::Url::parse(*text) {
                    Ok(url) => View::from(Link::new(Text::data(*text)).href(url)),
                    // What the app shows instead: plain text.
                    Err(_) => label(Text::data(*text)).into(),
                }))
                .into()
        });
        for text in comment {
            app.click(text);
        }
        assert_eq!(*log.borrow(), ["open https://example.com/ok"], "only the allowed URL opened");
        craft_ui::env::set(craft_ui::env::Platform, None);
    }

    #[test]
    fn href_without_strategy_never_opens_externally() {
        craft_ui::env::set(craft_ui::env::Platform, None);
        let mut app = Harness::rx(300.0, 100.0, |_| Link::new(Text::untranslated("Docs")).href(craft_ui::url::Url::from_static("https://example.com")).into());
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
    impl Names<kind::Group> for Row {}

    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    enum Within {
        Action,
        Reveal,
        Other,
    }
    impl Names<kind::Id> for Within {}

    /// A row action hidden until hover shows while the keyboard is on it,
    /// and hides again when focus leaves the row.
    #[test]
    fn a_hidden_row_action_shows_while_focus_is_inside() {
        let mut app = Harness::rx(400.0, 200.0, |_| {
            column()
                .child(row().group(Row::Row).child(div().id(Within::Reveal).opacity(0.0).when(State::group(Row::Row, State::Hover), |s| s.opacity(1.0)).when(State::group(Row::Row, State::FocusWithin), |s| s.opacity(1.0)).child(Button::new(Text::untranslated("Delete")).id(Within::Action))))
                .child(Button::new(Text::untranslated("Elsewhere")).id(Within::Other))
                .into()
        });
        let opacity = |app: &Harness| app.inspect(Within::Reveal).lines().find(|line| line.contains("style display")).is_some_and(|line| line.ends_with("opacity 1"));
        assert!(!opacity(&app), "{}", app.inspect(Within::Reveal));
        app.press(Key::Tab);
        assert!(opacity(&app), "focus inside the row shows it: {}", app.inspect(Within::Reveal));
        app.press(Key::Tab);
        assert!(!opacity(&app), "focus leaving the row hides it again");
    }
}

// ---------------------------------------------------------------- toolbar

/// Three buttons in a toolbar (`build` configures it), a button before and
/// after it, focus on the first item.
fn toolbar(build: impl for<'b> FnOnce(Toolbar<'b>) -> Toolbar<'b> + 'static) -> Harness {
    let mut app = Harness::rx(500.0, 300.0, move |_| {
        column().p_4().gap_2()
            .child(Button::new(Text::untranslated("Before")).id(Ids::Before))
            .child(build(Toolbar::new().label(Text::untranslated("Formatting")).id(Ids::Bar)
                .child(Button::new(Text::untranslated("First")).id(Ids::First))
                .child(Button::new(Text::untranslated("Second")).id(Ids::Second))
                .child(Button::new(Text::untranslated("Third")).id(Ids::Third))))
            .child(Button::new(Text::untranslated("After")).id(Ids::After))
            .into()
    });
    app.click(Ids::First);
    app
}

mod toolbar {
    use super::*;

    // gpui-base: toolbar.rs
    #[test]
    fn arrow_keys_rove_focus_across_items() {
        let mut app = toolbar(|t| t);
        app.press(Key::Right);
        assert_eq!(focused(&app).as_deref(), Some("Second"));
        app.press(Key::Right);
        assert_eq!(focused(&app).as_deref(), Some("Third"));
        app.press(Key::Right);
        assert_eq!(focused(&app).as_deref(), Some("First"), "wrapped");
        app.press(Key::Left);
        assert_eq!(focused(&app).as_deref(), Some("Third"), "wrapped back");
    }

    #[test]
    fn a_vertical_toolbar_roves_with_up_and_down() {
        let mut app = toolbar(|t| t.vertical());
        app.press(Key::Right);
        assert_eq!(focused(&app).as_deref(), Some("First"), "Right is not a vertical key");
        app.press(Key::Down);
        assert_eq!(focused(&app).as_deref(), Some("Second"));
        app.press(Key::Down);
        app.press(Key::Down);
        assert_eq!(focused(&app).as_deref(), Some("First"), "wrapped");
        app.press(Key::Up);
        assert_eq!(focused(&app).as_deref(), Some("Third"), "wrapped back");
    }

    /// Stops outside the toolbar are never landed on, however many there
    /// are, and wrapping stays inside it.
    #[test]
    fn arrow_keys_wrap_inside_the_toolbar_among_many_page_stops() {
        let mut app = Harness::rx(800.0, 600.0, |_| {
            let mut page = column().gap_1();
            for _ in 0..60 { page = page.child(Button::new(Text::untranslated("page"))); }
            page = page.child(Toolbar::new().child(Button::new(Text::untranslated("First")).id(Ids::First)).child(Button::new(Text::untranslated("Second"))));
            for _ in 0..60 { page = page.child(Button::new(Text::untranslated("page"))); }
            page.into()
        });
        app.click(Ids::First);
        app.press(Key::Left);
        assert_eq!(focused(&app).as_deref(), Some("Second"), "Left from the first wraps to the last item");
        app.press(Key::Right);
        assert_eq!(focused(&app).as_deref(), Some("First"));
    }

    #[test]
    fn arrow_keys_wrap_across_more_than_a_hundred_items() {
        let mut app = Harness::rx(800.0, 600.0, |_| {
            let mut bar = Toolbar::new();
            for i in 0..120 { bar = bar.child(Button::new(Text::data(&format!("item {i}")))); }
            bar.into()
        });
        app.click("item 0");
        app.press(Key::Left);
        assert_eq!(focused(&app).as_deref(), Some("item 119"));
        app.press(Key::Right);
        assert_eq!(focused(&app).as_deref(), Some("item 0"));
    }

    /// Controls left out of Tab's order are still reached by the arrows
    /// (the roving pattern's usual set-up keeps one item a Tab stop).
    #[test]
    fn arrow_keys_reach_items_that_are_not_tab_stops() {
        let mut app = Harness::rx(500.0, 300.0, |_| {
            Toolbar::new()
                .child(Button::new(Text::untranslated("First")).id(Ids::First))
                .child(div().role(Role::Button).aria_label(Text::untranslated("Quiet")).focusable().tab_stop(|_| false).size_4())
                .child(Button::new(Text::untranslated("Third")))
                .into()
        });
        app.click(Ids::First);
        app.press(Key::Right);
        assert_eq!(focused(&app).as_deref(), Some("Quiet"));
        app.press(Key::Right);
        assert_eq!(focused(&app).as_deref(), Some("Third"));
    }

    #[test]
    fn toolbar_with_a_single_item_keeps_focus_on_it() {
        let mut app = Harness::rx(500.0, 300.0, |_| Toolbar::new().child(Button::new(Text::untranslated("Only")).id(Ids::First)).into());
        app.click(Ids::First);
        for key in [Key::Right, Key::Left, Key::Right] { app.press(key); }
        assert_eq!(focused(&app).as_deref(), Some("Only"));
    }

    #[test]
    fn snapshot_reports_the_toolbar_role_label_and_focus() {
        let app = toolbar(|t| t);
        let bar = node(&app, Role::Toolbar);
        assert_eq!(bar.name, "Formatting");
        assert_eq!(focused(&app).as_deref(), Some("First"), "focus is on an item, inside the toolbar");
    }

    #[test]
    fn group_exposes_group_role_and_accessible_name() {
        let app = Harness::rx(500.0, 300.0, |_| {
            Toolbar::new().child(ToolbarGroup::new(Text::untranslated("History")).child(Button::new(Text::untranslated("Undo"))).child(Button::new(Text::untranslated("Redo")))).into()
        });
        let group = node(&app, Role::Group);
        assert_eq!(group.name, "History");
    }

    #[test]
    fn disabled_toolbar_ignores_arrow_keys() {
        let mut app = toolbar(|t| t.disabled(|_| true));
        app.press(Key::Right);
        assert_eq!(focused(&app).as_deref(), Some("First"));
    }

    #[test]
    fn clicking_blank_toolbar_space_keeps_focus_outside() {
        let mut app = toolbar(|t| t);
        app.click(Ids::Before);
        let bar = app.bounds(Ids::Bar);
        app.click((bar.x + bar.width - 2.0, bar.y + bar.height / 2.0));
        // As in a browser, a press on something that takes no focus blurs
        // (GPUI keeps it where it was); what matters is that the toolbar
        // and its items take none.
        assert!(!["First", "Second", "Third", "Formatting"].contains(&focused(&app).as_deref().unwrap_or("")), "blank toolbar space takes no focus: {:?}", focused(&app));
        app.click(Ids::Second);
        assert_eq!(focused(&app).as_deref(), Some("Second"), "an item takes focus when clicked");
    }

    /// Tab goes in and out through the items, as in ARIA's toolbar.
    #[test]
    fn tab_enters_and_leaves_through_the_items() {
        let mut app = toolbar(|t| t);
        app.click(Ids::Before);
        app.press(Key::Tab);
        assert_eq!(focused(&app).as_deref(), Some("First"));
        app.press(Key::Right);
        app.press(Key::Right);
        app.press(Key::Tab);
        assert_eq!(focused(&app).as_deref(), Some("After"));
    }

    /// A field in a toolbar keeps its arrows for its caret.
    #[test]
    fn a_field_keeps_its_arrow_keys() {
        let mut app = Harness::rx(500.0, 300.0, |cx| {
            let text = cx.input(String::from("abc"));
            Toolbar::new().child(Button::new(Text::untranslated("Bold")).id(Ids::First)).child(craft_ui::rx::components::TextInput::new(text).label(Text::untranslated("Find")).id(Ids::Field)).into()
        });
        app.click(Ids::Field);
        app.press(Key::Left);
        assert_eq!(focused(&app).as_deref(), Some("Find"), "the caret moved; focus stayed");
    }

    /// Toggles in a toolbar are a toggle group (several may be on).
    #[test]
    fn toggles_in_a_toolbar_are_a_toggle_group() {
        let mut app = Harness::rx(500.0, 300.0, |cx| {
            let (bold, italic) = (cx.input(false), cx.input(true));
            column()
                .child(Toolbar::new().label(Text::untranslated("Text style")).child(Toggle::new(bold).label(Text::untranslated("Bold")).id(Ids::A)).child(Toggle::new(italic).label(Text::untranslated("Italic")).id(Ids::B)))
                .child(text(move |cx| Text::data(format!("{} {}", cx[bold], cx[italic]))).id(Ids::Value))
                .into()
        });
        app.click(Ids::A);
        assert_eq!(app.text(Ids::Value), "true true");
        app.press(Key::Right);
        app.press(Key::Space);
        assert_eq!(app.text(Ids::Value), "true false");
    }
}

// ---------------------------------------------------------------- status bar

mod status_bar {
    use super::*;

    fn bar(build: impl for<'b> FnOnce(StatusBar<'b>) -> StatusBar<'b> + 'static) -> Harness {
        Harness::rx(600.0, 200.0, move |_| column().child(build(StatusBar::new().id(Ids::Bar))).into())
    }

    #[test]
    fn items_pin_to_each_end() {
        let app = bar(|b| b.left(label(Text::untranslated("Ln 1, Col 1")).id(Ids::A)).right(label(Text::untranslated("UTF-8")).id(Ids::B)));
        let (bar, left, right) = (app.bounds(Ids::Bar), app.bounds(Ids::A), app.bounds(Ids::B));
        assert!(left.x < bar.x + 20.0, "left at the start: {left:?}");
        assert!((right.right() - bar.right()).abs() < 20.0, "right at the end: {right:?} in {bar:?}");
    }

    #[test]
    fn the_center_follows_the_pinned_ends() {
        let app = bar(|b| b.left(label(Text::untranslated("L"))).right(label(Text::untranslated("R"))).child(label(Text::untranslated("middle")).id(Ids::C)));
        let (edges, mid) = (app.bounds(Ids::Bar), app.bounds(Ids::C));
        assert!(((mid.x + mid.width / 2.0) - (edges.x + edges.width / 2.0)).abs() < 12.0, "centered between both ends: {mid:?}");
        let app = bar(|b| b.left(label(Text::untranslated("L"))).child(label(Text::untranslated("middle")).id(Ids::C)));
        let (edges, mid) = (app.bounds(Ids::Bar), app.bounds(Ids::C));
        assert!((mid.right() - edges.right()).abs() < 20.0, "at the end with only a left: {mid:?}");
        let app = bar(|b| b.child(label(Text::untranslated("middle")).id(Ids::C)));
        let (edges, mid) = (app.bounds(Ids::Bar), app.bounds(Ids::C));
        assert!(mid.x < edges.x + 20.0, "at the start alone: {mid:?}");
    }
}

// ---------------------------------------------------------------- rating

fn rating(start: usize, build: impl for<'b> FnOnce(Rating<'b>) -> Rating<'b> + 'static) -> Harness {
    Harness::rx(400.0, 200.0, move |cx| {
        let value = cx.input(start);
        column().p_4()
            .child(build(Rating::new(value).label(Text::untranslated("Your rating")).id(Ids::Volume)))
            .child(text(move |cx| Text::data(cx[value].to_string())).id(Ids::Value))
            .into()
    })
}

mod rating {
    use super::*;

    /// The n-th star's center: stars are 24 px boxes from the start.
    fn star(app: &Harness, n: usize, _of: usize) -> (f32, f32) {
        let b = app.bounds(Ids::Volume);
        (b.x + 24.0 * (n as f32 - 0.5), b.y + b.height / 2.0)
    }

    #[test]
    fn a_click_sets_the_value_and_a_click_on_it_takes_one_off() {
        let mut app = rating(0, |r| r);
        app.click(star(&app, 4, 5));
        assert_eq!(shown(&app), "4");
        app.click(star(&app, 2, 5));
        assert_eq!(shown(&app), "2");
        app.click(star(&app, 2, 5));
        assert_eq!(shown(&app), "1", "the current value's star takes one off");
        app.click(star(&app, 1, 5));
        assert_eq!(shown(&app), "0", "down to none");
    }

    #[test]
    fn keys_step_it_within_its_range() {
        let mut app = rating(2, |r| r.max(4));
        app.press(Key::Tab);
        assert_eq!(focused(&app).as_deref(), Some("Your rating"));
        app.press(Key::Right);
        assert_eq!(shown(&app), "3");
        app.press(Key::End);
        assert_eq!(shown(&app), "4");
        app.press(Key::Right);
        assert_eq!(shown(&app), "4", "stops at the max");
        app.press(Key::Home);
        assert_eq!(shown(&app), "0");
        app.press(Key::Left);
        assert_eq!(shown(&app), "0", "stops at none");
    }

    #[test]
    fn it_reads_as_a_slider_with_its_value_in_words() {
        let app = rating(3, |r| r);
        let n = node(&app, Role::Slider);
        assert_eq!(n.name, "Your rating");
        assert_eq!(n.value_text.as_deref(), Some("3 of 5"));
        assert_eq!(n.value, Some([3.0, 0.0, 5.0]));
    }

    #[test]
    fn disabled_it_takes_no_clicks_keys_or_focus() {
        let mut app = rating(2, |r| r.disabled(|_| true));
        app.click(star(&app, 5, 5));
        assert_eq!(shown(&app), "2");
        assert_ne!(focused(&app).as_deref(), Some("Your rating"));
    }

    #[test]
    fn values_past_the_max_show_as_the_max() {
        let app = rating(9, |r| r.max(3));
        assert_eq!(node(&app, Role::Slider).value_text.as_deref(), Some("3 of 3"));
    }
}

// ---------------------------------------------------------------- stepper

fn stepper(build: impl for<'b> FnOnce(Stepper<'b>) -> Stepper<'b> + 'static) -> Harness {
    Harness::rx(700.0, 300.0, move |cx| {
        let current = cx.input(1usize);
        column().p_4()
            .child(build(Stepper::new(current).id(Ids::Tabs).steps([Step::new(Text::untranslated("Account")).description(Text::untranslated("Your details")), Step::new(Text::untranslated("Plan")), Step::new(Text::untranslated("Pay"))])))
            .child(text(move |cx| Text::data(cx[current].to_string())).id(Ids::Value))
            .into()
    })
}

mod stepper {
    use super::*;

    #[test]
    fn steps_before_the_current_one_are_done_and_the_current_one_selected() {
        let app = stepper(|s| s);
        let steps: Vec<_> = nodes(&app, Role::Button).into_iter().filter(|n| ["Account", "Plan", "Pay"].contains(&n.name.as_str())).collect();
        assert_eq!(steps.len(), 3);
        assert_eq!(steps.iter().find(|n| n.selected == Some(true)).map(|n| n.name.as_str()), Some("Plan"));
        assert!(app.texts().iter().any(|t| t == "3"), "a step to come shows its number: {:?}", app.texts());
        assert_eq!(app.texts().iter().filter(|t| *t == "1").count(), 1, "a done step shows a check, not its number (the one '1' is the readout): {:?}", app.texts());
    }

    #[test]
    fn clicking_a_step_moves_to_it_and_arrows_move_between_steps() {
        let mut app = stepper(|s| s);
        app.click("Pay");
        assert_eq!(shown(&app), "2");
        app.press(Key::Left);
        assert_eq!(focused(&app).as_deref(), Some("Plan"));
        app.press(Key::Enter);
        assert_eq!(shown(&app), "1");
    }

    #[test]
    fn a_disabled_step_cannot_be_chosen() {
        let mut app = Harness::rx(700.0, 300.0, |cx| {
            let current = cx.input(0usize);
            column()
                .child(Stepper::new(current).step(Step::new(Text::untranslated("One"))).step(Step::new(Text::untranslated("Two")).disabled()))
                .child(text(move |cx| Text::data(cx[current].to_string())).id(Ids::Value))
                .into()
        });
        app.click("Two");
        assert_eq!(shown(&app), "0");
    }

    /// Across, a step's text sits under its marker, so four steps fit a
    /// phone's card without scrolling.
    #[test]
    fn four_steps_fit_a_phone_width() {
        let app = Harness::rx(330.0, 300.0, |cx| {
            let current = cx.input(1usize);
            column().p_4()
                .child(Stepper::new(current).id(Ids::Tabs).steps([Step::new(Text::untranslated("Account")).description(Text::untranslated("Your details")), Step::new(Text::untranslated("Plan")), Step::new(Text::untranslated("Payment")), Step::new(Text::untranslated("Confirm"))]))
                .into()
        });
        let bar = app.bounds(Ids::Tabs);
        let last = app.bounds("Confirm");
        assert!(last.right() <= bar.right() + 0.5, "the last step shows: {last:?} in {bar:?}");
        let (account, plan) = (app.bounds("Account"), app.bounds("Plan"));
        assert!(plan.x > account.right(), "steps side by side: {account:?} {plan:?}");
    }

    /// Narrower still, it scrolls sideways under a finger to its last step.
    #[test]
    fn a_stepper_too_wide_scrolls_to_its_last_step_under_a_finger() {
        let mut web = craft_ui::web::WebApp::rx(240.0, 300.0, |cx| {
            let current = cx.input(1usize);
            column().p_4()
                .child(Stepper::new(current).id(Ids::Tabs).steps([Step::new(Text::untranslated("Account")).description(Text::untranslated("Your details")), Step::new(Text::untranslated("Plan")), Step::new(Text::untranslated("Payment")), Step::new(Text::untranslated("Confirm"))]))
                .into()
        });
        web.frame(0.0);
        let bar = web.harness().bounds(Ids::Tabs);
        assert!(web.harness().bounds("Confirm").right() > bar.right() + 1.0, "it does not fit: {bar:?}");
        let (x, y, mut t) = (bar.x + bar.width - 20.0, bar.y + 20.0, 0.0);
        web.touch(1, x, y, t);
        for step in 1..=10 { t += 16.0; web.touch(0, x - step as f32 * 30.0, y, t); }
        web.touch(2, x - 300.0, y, t + 300.0);
        web.frame(t + 400.0);
        let last = web.harness().bounds("Confirm");
        assert!(last.right() <= bar.right() + 0.5, "the last step scrolled into view: {last:?} in {bar:?}");
    }

    #[test]
    fn a_vertical_stepper_runs_down() {
        let app = stepper(|s| s.vertical());
        let (a, b) = (app.bounds("Account"), app.bounds("Plan"));
        assert!(b.y > a.bottom() - 1.0 && (a.x - b.x).abs() < 1.0, "Plan below Account: {a:?} {b:?}");
    }
}

// ---------------------------------------------------------------- otp

fn otp(build: impl for<'b> FnOnce(OtpInput<'b>) -> OtpInput<'b> + 'static) -> (Rc<Cell<u32>>, Harness) {
    let done = counter();
    let d = done.clone();
    let app = Harness::rx(500.0, 200.0, move |cx| {
        let code = cx.input(String::new());
        let d = d.clone();
        column().p_4()
            .child(build(OtpInput::new(code).length(4).label(Text::untranslated("Code")).id(Ids::Field).on_complete(move |_, _| bump(&d))))
            .child(text(move |cx| Text::data(cx[code].clone())).id(Ids::Value))
            .into()
    });
    (done, app)
}

mod otp_input {
    use super::*;

    #[test]
    fn arabic_digits_fill_the_code() {
        let (done, mut app) = otp(|o| o);
        app.click(Ids::Field);
        app.type_text("١٢۳۴");
        assert_eq!(shown(&app), "1234");
        assert_eq!(done.get(), 1);
    }

    // gpui-base: otp_input.rs
    #[test]
    fn keyboard_editing_backspaces_and_stops_at_length() {
        let (done, mut app) = otp(|o| o);
        app.click(Ids::Field);
        app.type_text("12");
        app.press(Key::Backspace);
        assert_eq!(shown(&app), "1");
        app.type_text("３");
        assert_eq!(shown(&app), "13", "a full-width digit reads as a digit");
        app.type_text("x-4");
        assert_eq!(shown(&app), "134", "what is not a digit is dropped");
        app.type_text("56");
        assert_eq!(shown(&app), "1345", "stops at its length");
        assert_eq!(done.get(), 1, "completed once");
    }

    /// Unlike the kit, a code the app sets is cleaned too: a code field
    /// showing letters or more boxes than it has is a bug, not a contract.
    #[test]
    fn programmatic_values_are_cleaned_like_typed_ones() {
        let code = HostCell::new(String::new());
        let c = code.clone();
        let app = Harness::rx(500.0, 200.0, move |cx| {
            let value = cx.input(String::new());
            cx.effect(move |cx| c.get(cx), move |cx, v| cx[value] = v);
            column().child(OtpInput::new(value).length(2)).child(text(move |cx| Text::data(cx[value].clone())).id(Ids::Value)).into()
        });
        code.set(String::from("token-98-over-length"));
        let mut app = app;
        app.advance(0.0);
        assert_eq!(shown(&app), "98");
    }

    /// Pasted, or offered by a phone's keyboard as one composition.
    #[test]
    fn a_pasted_or_composed_code_fills_every_box() {
        for composed in [false, true] {
            let mut web = craft_ui::web::WebApp::rx(500.0, 200.0, |cx| {
                let code = cx.input(String::new());
                column().p_4().child(OtpInput::new(code).length(4).label(Text::untranslated("Code")).id(Ids::Field)).child(text(move |cx| Text::data(cx[code].clone())).id(Ids::Value)).into()
            });
            web.frame(16.0);
            web.harness().click(Ids::Field);
            if composed { web.compose("4821"); web.commit("4821"); } else { web.paste("Your code: 4821"); }
            web.frame(32.0);
            assert_eq!(web.harness().text(Ids::Value), "4821");
            let texts = web.harness().texts();
            assert!(["4", "8", "2", "1"].iter().all(|d| texts.iter().any(|t| t == d)), "a digit per box: {texts:?}");
        }
    }

    #[test]
    fn masked_it_shows_dots() {
        let (_, mut app) = otp(|o| o.masked());
        app.click(Ids::Field);
        app.type_text("12");
        assert!(!app.texts().iter().any(|t| t == "1" || t == "2"), "{:?}", app.texts());
        assert_eq!(app.texts().iter().filter(|t| *t == "•").count(), 2);
    }

    #[test]
    fn it_is_one_named_text_field() {
        let (_, app) = otp(|o| o);
        let fields = nodes(&app, Role::TextInput);
        assert_eq!(fields.len(), 1);
        assert_eq!(fields[0].name, "Code");
    }
}

mod otp_ring {
    use super::*;

    /// The box the next digit goes in shows the ring while the field has
    /// focus, and none shows without it.
    #[test]
    fn the_next_box_is_marked_while_focused() {
        let ring = craft_ui::theme::Theme::light().color(craft_ui::theme::ColorToken::Ring);
        let marked = |app: &Harness| -> Vec<craft_ui::view::Bounds> { app.paint().ops.iter().filter_map(|op| match op {
            craft_ui::render::PaintOp::Quad { bounds, border_color, border, .. } if border_color[0] == ring && border[0] >= 2.0 => Some(*bounds),
            _ => None,
        }).collect() };
        let (_, mut app) = otp(|o| o);
        assert!(marked(&app).is_empty(), "no focus, no mark");
        app.click(Ids::Field);
        app.type_text("12");
        let boxes = marked(&app);
        assert_eq!(boxes.len(), 1, "one box marked: {boxes:?}");
    }
}

mod list {
    //! GPUI's `List` and `SearchableList`: its pure parts (moving through
    //! sections, searching) are unit tests in `rx::components::list`;
    //! these drive the component.
    use super::*;

    fn languages(confirmed: Rc<std::cell::RefCell<Vec<&'static str>>>, searchable: bool) -> Harness {
        Harness::rx(300.0, 400.0, move |cx| {
            let selected = cx.input(None::<&'static str>);
            let c = confirmed.clone();
            let mut list = List::new(selected)
                .sections(|_| vec![
                    ListSection::titled(Text::untranslated("Systems"), ["Rust", "Go", "Zig"]),
                    ListSection::titled(Text::untranslated("Scripting"), ["Ruby", "Python"]),
                ])
                .label(Text::untranslated("Languages"))
                .on_confirm(move |_, item| c.borrow_mut().push(item))
                .id(Ids::Languages);
            if searchable { list = list.searchable(); }
            column().child(list).child(text(move |cx| Text::data(cx[selected].unwrap_or("none")))).id(Ids::Value).into()
        })
    }

    fn selected(app: &Harness) -> String { app.texts().last().cloned().unwrap_or_default() }

    #[test]
    fn arrows_move_the_selection_across_sections_and_around() {
        let mut app = languages(Default::default(), false);
        app.press(Key::Tab);
        assert_eq!(focused(&app).as_deref(), Some("Languages"), "the list is one tab stop");
        app.press(Key::Down);
        assert_eq!(selected(&app), "Rust");
        app.press(Key::Down);
        app.press(Key::Down);
        app.press(Key::Down);
        assert_eq!(selected(&app), "Ruby", "into the next section");
        app.press(Key::End);
        assert_eq!(selected(&app), "Python");
        app.press(Key::Down);
        assert_eq!(selected(&app), "Rust", "around to the first");
        app.press(Key::Up);
        assert_eq!(selected(&app), "Python", "and back to the last");
    }

    #[test]
    fn enter_and_a_click_confirm() {
        let confirmed: Rc<std::cell::RefCell<Vec<&'static str>>> = Default::default();
        let mut app = languages(confirmed.clone(), false);
        app.click("Go");
        assert_eq!(selected(&app), "Go");
        app.press(Key::Down);
        app.press(Key::Enter);
        assert_eq!(*confirmed.borrow(), ["Go", "Zig"]);
    }

    #[test]
    fn a_search_keeps_matching_items_and_arrows_still_work() {
        let mut app = languages(Default::default(), true);
        app.press(Key::Tab);
        app.type_text("ru");
        assert!(app.exists("Rust") && app.exists("Ruby"));
        assert!(!app.exists("Go") && !app.exists("Python"));
        app.press(Key::Down);
        assert_eq!(selected(&app), "Rust", "from the search field");
        app.press(Key::Down);
        assert_eq!(selected(&app), "Ruby");
        app.type_text("xyz");
        assert!(app.exists("No matches"));
    }

    #[test]
    fn it_is_a_listbox_of_options_with_one_selected() {
        let mut app = languages(Default::default(), false);
        app.click("Zig");
        let options: Vec<_> = app.accessibility().into_iter().filter(|n| n.role == Role::Option).collect();
        assert_eq!(options.len(), 5);
        let chosen: Vec<_> = options.iter().filter(|n| n.selected == Some(true)).map(|n| n.name.clone()).collect();
        assert_eq!(chosen, ["Zig"]);
    }
}

mod tree {
    //! GPUI's `Tree` (gpui-base's `TreeState`): flattening and revealing
    //! are the `TreeOutline` tests in `tests/collection_tree.rs`; these
    //! drive the component.
    use super::*;
    use std::collections::BTreeSet;

    fn item(key: &'static str) -> TreeItem<&'static str> { TreeItem::new(key, Text::untranslated(key)) }

    fn files(open: Rc<std::cell::RefCell<BTreeSet<&'static str>>>, confirmed: Rc<std::cell::RefCell<Vec<&'static str>>>) -> Harness {
        Harness::rx(300.0, 400.0, move |cx| {
            let selected = cx.input(None::<&'static str>);
            let expanded = cx.input(BTreeSet::new());
            let (o, c) = (open.clone(), confirmed.clone());
            cx.effect(move |cx| cx[expanded].clone(), move |_, now| *o.borrow_mut() = now);
            column()
                .child(Tree::new(selected, |_| vec![
                    item("src").child(item("lib.rs")).child(item("ui").child(item("view.rs"))),
                    item("locked").child(item("secret.rs")).disabled(true),
                    item("README"),
                ]).expanded(expanded).label(Text::untranslated("Files")).on_confirm(move |_, k| c.borrow_mut().push(k)).id(Ids::Files))
                .child(Button::new(Text::untranslated("Reveal")).id(Ids::Reveal).on_click(move |cx| cx[selected] = Some("view.rs")))
                .child(text(move |cx| Text::data(cx[selected].unwrap_or("none"))).id(Ids::Value))
                .into()
        })
    }

    fn shown_items(app: &Harness) -> Vec<String> {
        app.accessibility().into_iter().filter(|n| n.role == Role::TreeItem).map(|n| n.name).collect()
    }

    /// `entries_select_and_toggle_on_click_not_mouse_down` and
    /// `toggling_folder_rebuilds_visible_entries`.
    #[test]
    fn a_click_selects_and_opens_or_closes_a_folder() {
        let open: Rc<std::cell::RefCell<BTreeSet<&'static str>>> = Default::default();
        let mut app = files(open.clone(), Default::default());
        assert_eq!(shown_items(&app), ["src", "locked", "README"]);
        app.click("src");
        assert_eq!(shown(&app), "src");
        assert_eq!(shown_items(&app), ["src", "lib.rs", "ui", "locked", "README"]);
        assert!(open.borrow().contains("src"), "the app's set of open folders follows");
        app.click("src");
        assert_eq!(shown_items(&app), ["src", "locked", "README"]);
    }

    /// `right_click_neither_selects_nor_toggles` and
    /// `clicking_a_disabled_entry_does_nothing`.
    #[test]
    fn a_right_click_or_a_disabled_item_changes_nothing() {
        let mut app = files(Default::default(), Default::default());
        app.right_click("src");
        assert_eq!(shown(&app), "none");
        assert_eq!(shown_items(&app).len(), 3);
        app.click("locked");
        assert_eq!(shown(&app), "none");
        assert_eq!(shown_items(&app).len(), 3);
    }

    /// `selecting_hidden_item_expands_its_ancestors`.
    #[test]
    fn selecting_a_hidden_item_opens_its_folders() {
        let mut app = files(Default::default(), Default::default());
        app.click(Ids::Reveal);
        assert_eq!(shown_items(&app), ["src", "lib.rs", "ui", "view.rs", "locked", "README"]);
        let node = app.accessibility().into_iter().find(|n| n.name == "view.rs").unwrap();
        assert_eq!(node.selected, Some(true));
    }

    #[test]
    fn arrows_move_open_and_close_skipping_disabled_items() {
        let confirmed: Rc<std::cell::RefCell<Vec<&'static str>>> = Default::default();
        let mut app = files(Default::default(), confirmed.clone());
        app.press(Key::Tab);
        assert_eq!(focused(&app).as_deref(), Some("Files"));
        app.press(Key::Down);
        assert_eq!(shown(&app), "src");
        app.press(Key::Right);
        assert_eq!(shown_items(&app).len(), 5, "Right opens");
        app.press(Key::Right);
        assert_eq!(shown(&app), "lib.rs", "and then goes in");
        app.press(Key::Enter);
        assert_eq!(*confirmed.borrow(), ["lib.rs"]);
        app.press(Key::Left);
        assert_eq!(shown(&app), "src", "Left goes to the parent");
        app.press(Key::Left);
        assert_eq!(shown_items(&app).len(), 3, "and then closes it");
        app.press(Key::Down);
        assert_eq!(shown(&app), "README", "past the disabled folder");
        app.press(Key::Down);
        assert_eq!(shown(&app), "README", "the end stays, as React Aria's tree does (`.wrap()` goes round)");
        let folder = app.accessibility().into_iter().find(|n| n.name == "src").unwrap();
        assert_eq!(folder.expanded, Some(false));
        assert_eq!(node(&app, Role::Tree).name, "Files");
    }
}

mod combobox {
    //! GPUI's `Combobox`: a `Select` bound to a `Vec`. Its selection is a
    //! list of values, so GPUI's index-versus-value cases (a filtered row
    //! inheriting another's check) can't arise; they are covered by
    //! choosing while a search is on.
    use super::*;

    const FRAMEWORKS: [&str; 3] = ["React", "Vue", "Angular"];

    /// A combobox over a list starting at `initial`; the value shows under
    /// `Ids::Value` (`{:?}`), and `outside` sets it.
    fn combobox(initial: Vec<&'static str>, searchable: bool) -> (HostCell<Option<Vec<&'static str>>>, Harness) {
        let outside = HostCell::new(None);
        let o = outside.clone();
        let app = Harness::rx(500.0, 500.0, move |cx| {
            let value = cx.input(initial.clone());
            cx.effect(move |cx| o.get(cx), move |cx, set| if let Some(v) = set { cx[value] = v });
            column().p_4().gap_2()
                .child(Select::new(value).id(Ids::Fruit).items(FRAMEWORKS.to_vec()).searchable(searchable).clearable().placeholder(Text::untranslated("Select frameworks")))
                .child(Button::new(Text::untranslated("After")).id(Ids::After))
                .child(text(move |cx| Text::data(format!("{:?}", cx[value]))).id(Ids::Value))
                .into()
        });
        (outside, app)
    }

    fn open(app: &Harness) -> bool { node(app, Role::Combobox).expanded == Some(true) }

    /// `test_multi_combo_box_toggle`, `test_multi_combo_box_builder` and
    /// `test_combo_box_initial_selection_seeds_cursor`.
    #[test]
    fn choosing_adds_and_removes_and_the_list_stays_open() {
        let (_, mut app) = combobox(vec!["Vue"], false);
        app.click(Ids::Fruit);
        assert_eq!(focused(&app).as_deref(), Some("Vue"), "the chosen item has focus");
        app.click(Role::Option.labeled("React"));
        assert_eq!(shown(&app), r#"["Vue", "React"]"#);
        assert!(open(&app), "the list stays open");
        app.click(Role::Option.labeled("Vue"));
        assert_eq!(shown(&app), r#"["React"]"#);
        assert_eq!(node(&app, Role::Combobox).value_text.as_deref(), Some("React"));
    }

    /// The clear button takes no focus: Backspace or Delete on the trigger
    /// clear it, so the keyboard reaches what the button does.
    #[test]
    fn backspace_on_a_clearable_trigger_clears_it() {
        let (_, mut app) = combobox(vec!["Vue"], false);
        app.focus(Ids::Fruit);
        app.press(Key::Backspace);
        assert_eq!(shown(&app), "[]");
        assert!(!open(&app), "clearing does not open the list");
        let clear = app.accessibility().into_iter().find(|n| n.role == Role::Button && n.name == "Clear");
        assert!(clear.is_none(), "with nothing chosen the clear button is gone");
        assert!(app.audit().is_empty(), "{:?}", app.audit());
    }

    /// `test_combo_box_search_filters_items`,
    /// `test_multi_combo_box_search_selection_uses_value_identity` and
    /// `test_multi_combo_box_search_deselects_by_value`.
    #[test]
    fn a_search_narrows_the_items_and_choices_go_by_value() {
        let (_, mut app) = combobox(vec!["React"], true);
        app.click(Ids::Fruit);
        app.type_text("vue");
        let options: Vec<_> = app.accessibility().into_iter().filter(|n| n.role == Role::Option).collect();
        assert_eq!(options.len(), 1);
        assert_eq!(options[0].selected, Some(false), "the one row left is not React's");
        app.click(Role::Option.labeled("Vue"));
        assert_eq!(shown(&app), r#"["React", "Vue"]"#);
        app.click(Role::Option.labeled("Vue"));
        assert_eq!(shown(&app), r#"["React"]"#);
    }

    /// `test_combo_box_set_selected_values_uses_current_delegate` and
    /// `..._keeps_values_hidden_by_the_search`: values set from outside
    /// stay unless they are not among the items.
    #[test]
    fn values_set_from_outside_keep_those_among_the_items() {
        let (outside, mut app) = combobox(vec![], true);
        outside.set(Some(vec!["Vue", "Missing"]));
        assert_eq!(shown(&app), r#"["Vue"]"#);
        app.click(Ids::Fruit);
        app.type_text("Angular");
        outside.set(Some(vec!["React", "Vue", "Angular"]));
        assert_eq!(shown(&app), r#"["React", "Vue", "Angular"]"#, "values the search hides survive");
    }

    /// `test_multi_combo_box_clear`.
    #[test]
    fn the_clear_button_clears_and_the_trigger_shows_tags() {
        let (_, mut app) = combobox(vec!["React", "Vue"], false);
        assert!(app.exists("React") && app.exists("Vue"), "a tag for each");
        assert!(!app.exists("Select frameworks"));
        app.click(Role::Button.named(craft_ui::strings::KitMessage::Clear));
        assert_eq!(shown(&app), "[]");
        assert!(app.exists("Select frameworks"), "the placeholder again");
        assert!(!open(&app), "clearing does not open the list");
    }

    /// `escape_dismisses_then_closes_and_restores_trigger_focus` and
    /// `enter_confirms_without_dismissing_while_open`.
    #[test]
    fn enter_toggles_while_open_and_escape_returns_to_the_trigger() {
        let (_, mut app) = combobox(vec![], false);
        app.press(Key::Tab);
        app.press(Key::Enter);
        assert!(open(&app));
        app.press(Key::Enter);
        assert_eq!(shown(&app), r#"["React"]"#);
        assert!(open(&app), "Enter chooses without closing");
        app.press(Key::Escape);
        assert!(!open(&app));
        assert_eq!(focused(&app).as_deref(), Some("Select frameworks"));
    }

    /// The text combobox's field leaves Up and Down to its list: arrowing
    /// moves the highlight and the caret stays where it was (a single-line
    /// field alone would move it to its start or end).
    #[test]
    fn arrowing_the_list_leaves_the_caret_where_it_was() {
        let mut app = Harness::rx(500.0, 400.0, move |cx| {
            let value = cx.input(None::<&'static str>);
            let text = cx.input(String::new());
            column().p_4().gap_2()
                .child(Combobox::new(value).id(Ids::Fruit).items(FRAMEWORKS.to_vec()).text(text).accessibility_label(Text::untranslated("Framework")))
                .child(craft_ui::rx::text(move |cx| Text::data(cx[text].clone())).id(Ids::Value))
                .into()
        });
        app.click(Ids::Fruit);
        app.type_text("a");
        app.press(Key::Left);
        let highlighted = |app: &Harness| app.accessibility().into_iter().find(|n| n.role == Role::Option && n.selected == Some(true)).map(|n| n.name);
        let first = highlighted(&app);
        app.press(Key::Down);
        assert_ne!(highlighted(&app), first, "Down moves the list's highlight");
        app.press(Key::Up);
        app.type_text("x");
        assert_eq!(shown(&app), "xa", "the caret stayed before the letter while the list was arrowed");
    }
}

mod command {
    //! GPUI's `Command` (command/state.rs): a palette over groups of
    //! commands, searched by label and keywords.
    use super::*;
    use craft_ui::keymap::{self, Action};
    use std::cell::RefCell;

    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    enum Go { Calendar }
    impl Action for Go {}

    /// The palette of GPUI's `suggestion_entries`, opened by a button; the
    /// commands run log their names.
    fn palette(log: Rc<RefCell<Vec<&'static str>>>, all_disabled: bool) -> Harness {
        keymap::bind(craft_ui::shortcut!("ctrl-shift-c"), Go::Calendar);
        Harness::rx(700.0, 600.0, move |cx| {
            let open = cx.input(false);
            let dark = cx.input(true);
            let (l, l2, l3, l4) = (log.clone(), log.clone(), log.clone(), log.clone());
            let palette = if all_disabled {
                CommandPalette::new(open).commands([
                    Command::new(Text::untranslated("Calendar"), |_| {}).disabled(),
                    Command::new(Text::untranslated("Calculator"), |_| {}).disabled(),
                ])
            } else {
                CommandPalette::new(open)
                    .group(Text::untranslated("Suggestions"), [
                        Command::action(Text::untranslated("Calendar"), Go::Calendar),
                        Command::new(Text::untranslated("Search Emoji"), move |_| l.borrow_mut().push("emoji")).keywords([Text::untranslated("smiley")]),
                        Command::new(Text::untranslated("Calculator"), move |_| l2.borrow_mut().push("calculator")).disabled(),
                    ])
                    .group(Text::untranslated("Settings"), [
                        Command::new(Text::untranslated("Profile"), move |_| l3.borrow_mut().push("profile")),
                        Command::new(Text::untranslated("Billing"), move |_| l4.borrow_mut().push("billing")),
                        Command::new(Text::untranslated("Dark theme"), move |cx| cx[dark] = !cx[dark]).checked(move |cx| cx[dark]),
                    ])
            };
            let calendar = log.clone();
            column()
                .on(Go::Calendar, move |_, _| calendar.borrow_mut().push("calendar"))
                .child(Button::new(Text::untranslated("Commands")).id(Ids::Palette).on_click(move |cx| cx[open] = true))
                .child(palette)
                .into()
        })
    }

    fn options(app: &Harness) -> Vec<String> {
        app.accessibility().into_iter().filter(|n| n.role == Role::Option).map(|n| n.name).collect()
    }

    fn highlighted(app: &Harness) -> Option<String> {
        app.accessibility().into_iter().find(|n| n.role == Role::Option && n.selected == Some(true)).map(|n| n.name)
    }

    /// `query_hides_the_groups_that_have_no_match` and
    /// `a_query_that_matches_nothing_leaves_no_rows`.
    #[test]
    fn a_query_hides_groups_with_no_match() {
        let mut app = palette(Default::default(), false);
        app.click(Ids::Palette);
        assert_eq!(options(&app).len(), 6);
        assert!(app.exists("Suggestions") && app.exists("Settings"));
        app.type_text("Bil");
        assert_eq!(options(&app), ["Billing"]);
        assert_eq!(highlighted(&app).as_deref(), Some("Billing"), "the first match is highlighted");
        assert!(!app.exists("Suggestions"), "a group with no match goes, heading and all");
        app.type_text("xyz");
        assert!(options(&app).is_empty());
        assert!(app.exists("No matches"));
    }

    /// `keywords_match_when_the_label_does_not`.
    #[test]
    fn keywords_match_when_the_label_does_not() {
        let log: Rc<RefCell<Vec<&'static str>>> = Default::default();
        let mut app = palette(log.clone(), false);
        app.click(Ids::Palette);
        app.type_text("smiley");
        assert_eq!(options(&app), ["Search Emoji"]);
        app.press(Key::Enter);
        assert_eq!(*log.borrow(), ["emoji"]);
        assert!(!app.exists("Search Emoji"), "running a command closes the palette");
    }

    /// `moving_the_highlight_skips_disabled_items_and_wraps` and
    /// `confirming_a_disabled_item_does_nothing`.
    #[test]
    fn the_highlight_skips_disabled_commands_and_wraps() {
        let log: Rc<RefCell<Vec<&'static str>>> = Default::default();
        let mut app = palette(log.clone(), false);
        app.click(Ids::Palette);
        assert_eq!(highlighted(&app).as_deref(), Some("Calendar"));
        app.press(Key::Down);
        app.press(Key::Down);
        assert_eq!(highlighted(&app).as_deref(), Some("Profile"), "past the disabled Calculator");
        app.press(Key::Up);
        app.press(Key::Up);
        app.press(Key::Up);
        assert_eq!(highlighted(&app).as_deref(), Some("Dark theme"), "around the start");
        app.click(Role::Option.labeled("Calculator"));
        assert!(log.borrow().is_empty(), "a disabled command does not run");
        assert!(app.exists("Calculator"), "and the palette stays");
    }

    /// `initially_rendered_all_disabled_items_have_no_selected_index_and_ignore_enter`.
    #[test]
    fn with_every_command_disabled_nothing_is_highlighted() {
        let mut app = palette(Default::default(), true);
        app.click(Ids::Palette);
        assert_eq!(highlighted(&app), None);
        app.press(Key::Enter);
        assert!(app.exists("Calendar"), "Enter does nothing");
    }

    /// `a_checked_item_uses_an_xsmall_trailing_check_icon`: a checked
    /// command is checked for assistive technology; an action command
    /// runs its action and shows its shortcut.
    #[test]
    fn actions_run_from_where_the_palette_opened_and_show_their_shortcut() {
        let log: Rc<RefCell<Vec<&'static str>>> = Default::default();
        let mut app = palette(log.clone(), false);
        app.click(Ids::Palette);
        let dark = app.accessibility().into_iter().find(|n| n.name == "Dark theme").unwrap();
        assert_eq!(dark.checked, Some(true));
        assert!(app.texts().iter().any(|t| t.contains('⇧') || t.to_lowercase().contains("shift")), "the action's shortcut shows: {:?}", app.texts());
        app.press(Key::Enter);
        assert_eq!(*log.borrow(), ["calendar"]);
        assert_eq!(focused(&app).as_deref(), Some("Commands"), "focus is back on the opener");
    }

    #[test]
    fn escape_closes_and_the_palette_is_a_named_dialog() {
        let mut app = palette(Default::default(), false);
        app.click(Ids::Palette);
        assert_eq!(node(&app, Role::Dialog).name, "Commands");
        assert_eq!(focused(&app).as_deref(), Some("Type a command or search…"), "the search field has focus");
        app.press(Key::Escape);
        assert!(!app.exists("Calendar"));
    }
}

mod sidebar {
    //! GPUI's `Sidebar` (it has no tests): groups of items, an active one,
    //! items that open under an item, and a collapsed mode of icons.
    use super::*;

    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum Page { Inbox, Drafts, Sent, Archive }

    fn sidebar(clicks: Rc<std::cell::RefCell<Vec<&'static str>>>) -> Harness {
        Harness::rx(800.0, 600.0, move |cx| {
            let page = cx.input(Page::Inbox);
            let collapsed = cx.input(false);
            let item = |label: &'static str, icon: IconName, this: Page| {
                let c = clicks.clone();
                SidebarItem::new(Text::untranslated(label)).icon(icon).active(move |cx| cx[page] == this).on_click(move |cx| { cx[page] = this; c.borrow_mut().push(label) })
            };
            row()
                .child(Sidebar::new().label(Text::untranslated("Mail")).id(Ids::Nav).collapsed(move |cx| cx[collapsed])
                    .group(SidebarGroup::new(Text::untranslated("Mailboxes"))
                        .child(item("Inbox", IconName::Inbox, Page::Inbox).suffix(text(|_| Text::data("12"))))
                        .child(SidebarItem::new(Text::untranslated("Folders")).icon(IconName::Folder).children([
                            item("Drafts", IconName::File, Page::Drafts),
                            item("Sent", IconName::Send, Page::Sent),
                        ]))
                        .child(item("Archive", IconName::Trash, Page::Archive).disabled())))
                .child(Button::new(Text::untranslated("Collapse")).id(Ids::Collapse).on_click(move |cx| cx[collapsed] = !cx[collapsed]))
                .into()
        })
    }

    fn buttons(app: &Harness) -> Vec<String> {
        app.accessibility().into_iter().filter(|n| n.role == Role::Button && n.name != "Collapse").map(|n| n.name).collect()
    }

    #[test]
    fn it_is_a_named_navigation_with_the_active_item_selected() {
        let mut app = sidebar(Default::default());
        assert_eq!(node(&app, Role::Navigation).name, "Mail");
        assert!(app.exists("Mailboxes"));
        let inbox = app.accessibility().into_iter().find(|n| n.name == "Inbox").unwrap();
        assert_eq!(inbox.selected, Some(true));
        assert!(app.exists("12"), "the suffix shows");
        app.click("Folders");
        app.click("Sent");
        let sent = app.accessibility().into_iter().find(|n| n.name == "Sent").unwrap();
        assert_eq!(sent.selected, Some(true));
        let inbox = app.accessibility().into_iter().find(|n| n.name == "Inbox").unwrap();
        assert_eq!(inbox.selected, Some(false));
    }

    #[test]
    fn an_item_with_items_opens_and_closes_them() {
        let clicks: Rc<std::cell::RefCell<Vec<&'static str>>> = Default::default();
        let mut app = sidebar(clicks.clone());
        assert_eq!(buttons(&app), ["Inbox", "Folders", "Archive"]);
        let folders = || |app: &Harness| app.accessibility().into_iter().find(|n| n.name == "Folders").unwrap().expanded;
        assert_eq!(folders()(&app), Some(false));
        app.click("Folders");
        assert_eq!(buttons(&app), ["Inbox", "Folders", "Drafts", "Sent", "Archive"]);
        assert_eq!(folders()(&app), Some(true));
        app.click("Drafts");
        app.click("Archive");
        assert_eq!(*clicks.borrow(), ["Drafts"], "a disabled item does nothing");
        app.click("Folders");
        assert_eq!(buttons(&app), ["Inbox", "Folders", "Archive"]);
    }

    #[test]
    fn collapsed_it_narrows_to_icons_and_labels_become_tooltips() {
        let mut app = sidebar(Default::default());
        app.click("Folders");
        let wide = app.bounds(Ids::Nav).width;
        app.click(Ids::Collapse);
        let narrow = app.bounds(Ids::Nav).width;
        assert!(narrow < wide / 3.0, "{narrow} vs {wide}");
        assert!(!app.exists("Mailboxes") && !app.exists("12"), "headings and suffixes hide");
        assert_eq!(buttons(&app), ["Inbox", "Folders", "Archive"], "open items hide; the rest keep their names");
        assert!(!app.exists("Inbox"), "labels hide");
        app.hover(Role::Button.labeled("Inbox"));
        app.advance(2000.0);
        assert!(app.exists("Inbox"), "the label as a tooltip");
        app.hover(Ids::Collapse);
        app.click(Ids::Collapse);
        app.hover(Role::Button.labeled("Inbox"));
        app.advance(2000.0);
        assert_eq!(app.texts().iter().filter(|t| t.contains("Inbox")).count(), 1, "open, no tooltip repeats a shown label: {:?}", app.texts());
    }
}

mod title_bar {
    //! GPUI's `TitleBar`. Its one test checks its gradient background,
    //! which this one does not have (a flat `title_bar` color); these test
    //! what it does with the window, through `platform::window`.
    use super::*;
    use craft_ui::platform::{self, WindowControls, WindowOp};

    /// What a host was asked of the window, oldest first.
    type Ops = Rc<std::cell::RefCell<Vec<WindowOp>>>;

    /// A desktop host that draws the window's buttons in the app (as Linux
    /// and Windows do) whatever this is built for (the web draws none, macOS
    /// the system's), and keeps what is asked of the window.
    struct Desktop(Ops);
    impl platform::Platform for Desktop {
        fn open_url(&self, _: &craft_ui::url::Url<'_>) {}
        fn window_controls(&self) -> WindowControls { WindowControls::Drawn }
        fn window(&self, op: WindowOp) { self.0.borrow_mut().push(op) }
    }

    /// The bar on such a host, and what the host is asked.
    fn bar() -> (Harness, Ops) {
        let asked = Ops::default();
        craft_ui::env::set(craft_ui::env::Platform, Some(Rc::new(Desktop(asked.clone()))));
        (Harness::rx(600.0, 200.0, |_| {
            column().child(TitleBar::new().id(Ids::Bar)
                .child(text(|_| Text::untranslated("Untitled")))
                .child(Button::new(Text::untranslated("Search")).id(Ids::Search))).into()
        }), asked)
    }

    fn ops(asked: &Ops) -> Vec<WindowOp> { core::mem::take(&mut *asked.borrow_mut()) }

    #[test]
    fn its_buttons_minimize_maximize_and_close() {
        let (mut app, asked) = bar();
        ops(&asked);
        app.click(Role::Button.named(craft_ui::strings::KitMessage::Minimize));
        app.click(Role::Button.named(craft_ui::strings::KitMessage::Maximize));
        app.click(Role::Button.named(craft_ui::strings::KitMessage::CloseWindow));
        assert_eq!(ops(&asked), [WindowOp::Minimize, WindowOp::ToggleMaximize, WindowOp::Close], "and none moves the window");
        // Maximized, the host says: the middle button restores.
        craft_ui::env::set(craft_ui::env::Maximized, true);
        app.advance(0.0);
        assert!(app.exists(Role::Button.named(craft_ui::strings::KitMessage::Restore)));
        assert!(!app.exists(Role::Button.named(craft_ui::strings::KitMessage::Maximize)));
        craft_ui::env::set(craft_ui::env::Maximized, false);
    }

    #[test]
    fn a_press_moves_the_window_and_a_double_press_maximizes_it() {
        let (mut app, asked) = bar();
        let at = app.bounds(Ids::Bar);
        let empty = (at.x + at.width / 2.0, at.y + at.height / 2.0);
        ops(&asked);
        app.click(Target::Point(empty.0, empty.1));
        assert_eq!(ops(&asked), [WindowOp::Move]);
        app.click(Target::Point(empty.0, empty.1));
        assert_eq!(ops(&asked), [WindowOp::ToggleMaximize], "a second press soon after");
        app.click(Ids::Search);
        app.click("Untitled");
        assert_eq!(ops(&asked), [], "what it holds takes its own presses");
    }

    #[test]
    fn where_the_system_draws_the_buttons_it_leaves_room_for_them() {
        struct Mac;
        impl platform::Platform for Mac {
            fn open_url(&self, _: &craft_ui::url::Url<'_>) {}
            fn window_controls(&self) -> WindowControls { WindowControls::System { inset: 80.0 } }
        }
        craft_ui::env::set(craft_ui::env::Platform, Some(std::rc::Rc::new(Mac)));
        let app = Harness::rx(600.0, 200.0, |_| column().child(TitleBar::new().child(text(|_| Text::untranslated("Untitled")))).into());
        craft_ui::env::set(craft_ui::env::Platform, None);
        assert!(!app.exists(Role::Button.named(craft_ui::strings::KitMessage::CloseWindow)), "no buttons of its own");
        assert!(app.bounds("Untitled").x >= 80.0, "its content starts after the system's buttons");
    }
}

mod resizable {
    //! GPUI's `Resizable` (gpui-base resizable/): the sizing rules are unit
    //! tests in `rx::components::resizable`; these drag and press handles.
    use super::*;

    fn group(resized: Rc<std::cell::RefCell<Vec<Vec<f32>>>>, width: HostCell<f32>) -> Harness {
        Harness::rx(800.0, 300.0, move |_| {
            let (r, w) = (resized.clone(), width.clone());
            column().p_0().child(div().style_with(move |cx, s| s.w(px(w.get(cx)))).h(px(100.0))
                .child(Resizable::horizontal()
                    .panel(ResizablePanel::new(div().id(Ids::Left).size_full()).size(px(200.0)).range(100.0, 300.0).fixed())
                    .panel(ResizablePanel::new(div().id(Ids::Right).size_full()))
                    .on_resize(move |_, sizes| r.borrow_mut().push(sizes.to_vec()))))
                .into()
        })
    }

    fn widths(app: &Harness) -> (f32, f32) { (app.bounds(Ids::Left).width, app.bounds(Ids::Right).width) }

    /// `group_measures_panels_and_programmatic_resize_uses_drag_rules` and
    /// `dragging_the_handle_resizes_and_emits_once`.
    #[test]
    fn dragging_the_handle_resizes_the_panels_and_reports_once() {
        let resized: Rc<std::cell::RefCell<Vec<Vec<f32>>>> = Default::default();
        let mut app = group(resized.clone(), HostCell::new(401.0));
        assert_eq!(widths(&app), (200.0, 200.0), "the panels fill the group, less the handle's line");
        app.drag_by(Role::Separator.named(craft_ui::strings::KitMessage::ResizeHandle), (20.0, 0.0));
        assert_eq!(widths(&app), (220.0, 180.0));
        assert_eq!(*resized.borrow(), [vec![220.0, 180.0]], "once, at the drag's end");
        app.drag_by(Role::Separator.named(craft_ui::strings::KitMessage::ResizeHandle), (300.0, 0.0));
        assert_eq!(widths(&app), (300.0, 100.0), "the first panel's maximum");
    }

    /// A press on the handle let go where it began (a click) resizes
    /// nothing, so it reports nothing.
    #[test]
    fn a_click_on_the_handle_reports_no_resize() {
        let resized: Rc<std::cell::RefCell<Vec<Vec<f32>>>> = Default::default();
        let mut app = group(resized.clone(), HostCell::new(401.0));
        app.click(Role::Separator.named(craft_ui::strings::KitMessage::ResizeHandle));
        assert_eq!(widths(&app), (200.0, 200.0));
        assert!(resized.borrow().is_empty(), "reported {:?}", resized.borrow());
    }

    /// `fixed_panel_keeps_its_size_across_a_container_resize`.
    #[test]
    fn a_fixed_panel_keeps_its_size_when_the_group_widens() {
        let width = HostCell::new(401.0);
        let app = group(Default::default(), width.clone());
        width.set(601.0);
        assert_eq!(widths(&app), (200.0, 400.0));
    }

    #[test]
    fn a_handle_is_a_separator_the_keyboard_moves() {
        let resized: Rc<std::cell::RefCell<Vec<Vec<f32>>>> = Default::default();
        let mut app = group(resized.clone(), HostCell::new(401.0));
        app.press(Key::Tab);
        let handle = node(&app, Role::Separator);
        assert!(handle.focused);
        assert_eq!(handle.value.map(|v| v[0]), Some(200.0));
        app.press(Key::Left);
        assert_eq!(widths(&app), (168.0, 232.0), "a step of one control's height");
        app.press(Key::Home);
        assert_eq!(widths(&app), (100.0, 300.0), "as far as the range lets it");
        app.press(Key::End);
        assert_eq!(widths(&app), (300.0, 100.0));
        assert_eq!(resized.borrow().len(), 3);
    }
}

mod scrollbar {
    //! GPUI's `Scrollbar` (gpui-base scrollbar.rs): the thumb's geometry is
    //! unit tests in `rx::components::scroll_area`; these press the track
    //! and drag the thumb of a 100 by 100 area.
    use super::*;

    fn area(tall: f32, show: ScrollbarShow) -> Harness {
        Harness::rx(300.0, 300.0, move |cx| {
            let offset = cx.input((0.0f32, 0.0f32));
            column()
                .child(div().w(px(100.0)).h(px(100.0)).child(ScrollArea::new(div().w(px(100.0)).h(px(tall))).show(show).offset(offset)))
                .child(text(move |cx| Text::data(format!("{}", cx[offset].1))).id(Ids::Value))
                .into()
        })
    }

    fn offset(app: &Harness) -> f32 { shown(app).parse().unwrap() }

    /// `vertical_track_click_updates_vertical_offset`.
    #[test]
    fn a_press_on_the_track_pages_toward_it() {
        let mut app = area(500.0, ScrollbarShow::Always);
        app.click(Target::Point(95.0, 80.0));
        assert_eq!(offset(&app), 100.0, "a page down");
        app.click(Target::Point(95.0, 5.0));
        assert_eq!(offset(&app), 0.0, "and back up");
    }

    /// `thumb_drag_reaches_content_end_when_track_includes_padding`.
    #[test]
    fn dragging_the_thumb_scrolls_in_proportion_and_reaches_the_end() {
        let mut app = area(500.0, ScrollbarShow::Always);
        app.drag_by(Target::Point(95.0, 10.0), (0.0, 19.0));
        assert_eq!(offset(&app), 100.0, "19 of 76 pixels of travel: a quarter of 400");
        app.drag_by(Target::Point(95.0, 35.0), (0.0, 200.0));
        assert_eq!(offset(&app), 400.0, "as far as the content goes");
    }

    /// `no_overflow_has_no_interactive_track`.
    #[test]
    fn content_that_fits_has_no_scrollbar() {
        let mut app = area(80.0, ScrollbarShow::Always);
        app.click(Target::Point(95.0, 80.0));
        assert_eq!(offset(&app), 0.0);
    }

    /// `always_hover_drag_and_recent_scroll_request_visibility`: shown while
    /// scrolling, then gone.
    #[test]
    fn by_default_it_shows_while_scrolling_and_a_moment_after() {
        let mut app = area(500.0, ScrollbarShow::Scrolling);
        let thumbs = |app: &Harness| app.paint().ops.iter().filter(|op| matches!(op, craft_ui::render::PaintOp::Quad { background: Some(_), bounds, .. } if bounds.width <= 8.5 && bounds.height >= 19.0)).count();
        app.hover(Ids::Value);
        assert_eq!(thumbs(&app), 0, "at rest");
        app.scroll(Target::Point(50.0, 50.0), 40.0);
        assert_eq!(offset(&app), 40.0);
        assert_eq!(thumbs(&app), 1, "scrolling");
        app.hover(Ids::Value);
        app.advance(1500.0);
        assert_eq!(thumbs(&app), 0, "a moment after");
    }
}

mod settings {
    //! GPUI's `Settings` (setting/tests.rs), with its pages: General
    //! (language), Appearance (an untitled group, Colors, Fonts) and Editor.
    use super::*;

    fn item<'b>(label: &'static str, keyword: &'static str) -> SettingsItem<'b> {
        SettingsItem::new(Text::untranslated(label), div().w(px(40.0)).h(px(20.0))).keywords([Text::untranslated(keyword)])
    }

    /// On a phone the list of pages goes above the settings, full width,
    /// and each setting's control stays in view.
    #[test]
    fn on_a_narrow_screen_the_pages_go_above() {
        let app = Harness::rx(360.0, 600.0, |cx| {
            let on = cx.input(false);
            Settings::new()
                .page(SettingsPage::new(Text::untranslated("General")).group(SettingsGroup::new()
                    .item(SettingsItem::new(Text::untranslated("Notifications"), Switch::new(on).id(Ids::Value)))))
                .page(SettingsPage::new(Text::untranslated("Editor")))
                .into()
        });
        let (list, control) = (node(&app, Role::Navigation).bounds, app.bounds(Ids::Value));
        assert_eq!(list.width, 360.0, "the list is as wide as the screen");
        assert!(control.y >= list.y + list.height, "the settings are under it: {list:?} {control:?}");
        assert!(control.x + control.width <= 360.0, "the control is in view: {control:?}");
        let wide = Harness::rx(1000.0, 600.0, |_| Settings::new().page(SettingsPage::new(Text::untranslated("General"))).into());
        assert_eq!(node(&wide, Role::Navigation).bounds.width, 220.0, "wide, it is down the side");
    }

    fn settings(dismissed: Rc<Cell<u32>>, tall: bool) -> Harness {
        Harness::rx(1000.0, 700.0, move |cx| {
            let page = cx.input(1usize);
            let d = dismissed.clone();
            let filler = |n: usize| (0..n).map(|k| item(["Spacing", "Ligatures", "Cursor", "Gutter", "Wrap", "Tabs"][k % 6], "unrelated"));
            column().size_full()
                .on(KeyDown, move |_, event| if event.key == Key::Escape { d.set(d.get() + 1) })
                .child(Settings::new().selected(page).label(Text::untranslated("Preferences"))
                    .page(SettingsPage::new(Text::untranslated("General")).group(SettingsGroup::new().item(item("Language", "language"))))
                    .page(SettingsPage::new(Text::untranslated("Appearance")).groups([
                        SettingsGroup::new().item(item("Density", "unrelated")).items(filler(if tall { 6 } else { 0 })),
                        SettingsGroup::new().title(Text::untranslated("Colors")).item(item("Accent", "theme colors")).items(filler(if tall { 6 } else { 0 })),
                        SettingsGroup::new().title(Text::untranslated("Fonts")).items([item("Size", "unrelated"), item("Family", "theme font")]).items(filler(if tall { 6 } else { 0 })),
                    ]))
                    .page(SettingsPage::new(Text::untranslated("Editor")).group(SettingsGroup::new().item(item("Indent", "theme editor")))))
                .child(text(move |cx| Text::data(cx[page].to_string())).id(Ids::Value))
                .into()
        })
    }

    fn search(app: &mut Harness, query: &str) {
        app.click(Role::TextInput.named(craft_ui::strings::KitMessage::Search));
        app.press_with(Key::Char('a'), Modifiers { control: true, ..Modifiers::default() });
        app.press(Key::Backspace);
        if !query.is_empty() { app.type_text(query); }
    }

    /// `search_preserves_the_page_and_clicks_use_original_indices`.
    #[test]
    fn a_search_keeps_the_page_while_it_matches_and_moves_when_it_does_not() {
        let mut app = settings(Default::default(), false);
        search(&mut app, "theme");
        assert_eq!(shown(&app), "1");
        assert!(app.exists("Accent") && !app.exists("Indent"));
        search(&mut app, "font");
        assert_eq!(shown(&app), "1");
        assert!(app.exists("Family") && !app.exists("Accent"));
        search(&mut app, "theme");
        app.click(Role::Button.labeled("Editor"));
        assert_eq!(shown(&app), "2");
        search(&mut app, "");
        assert_eq!(shown(&app), "2", "clearing keeps the page");
        assert!(app.exists("Indent"));
        search(&mut app, "font");
        assert_eq!(shown(&app), "1", "the page went: the first that matches");
        search(&mut app, "no matching setting");
        assert_eq!(shown(&app), "1");
        assert!(app.exists("No matches") && !app.exists("Family"));
        search(&mut app, "");
        assert!(!app.exists("No matches"));
        assert!(!app.exists(Role::Button.labeled("General")) == false, "every page is listed again");
    }

    /// `escape_clears_the_search_and_passes_through_when_empty`.
    #[test]
    fn escape_clears_the_search_then_passes_on() {
        let dismissed = Rc::new(Cell::new(0));
        let mut app = settings(dismissed.clone(), false);
        search(&mut app, "font");
        assert!(!app.exists("Accent"));
        app.press(Key::Escape);
        assert!(app.exists("Accent"), "cleared");
        assert_eq!(dismissed.get(), 0, "the host does not see it");
        app.press(Key::Escape);
        assert_eq!(dismissed.get(), 1, "empty: it passes on");
    }

    /// `selecting_a_group_from_another_page_scrolls_to_it` and
    /// `scrolling_marks_the_group_at_the_top`.
    #[test]
    fn a_group_in_the_list_scrolls_to_it_and_the_top_group_is_marked() {
        let mut app = settings(Default::default(), true);
        let marked = |app: &Harness, name: &str| app.accessibility().into_iter().find(|n| n.name == name).and_then(|n| n.selected);
        assert_eq!(marked(&app, "Fonts"), Some(false));
        let before = app.bounds("Family").y;
        app.click(Role::Button.labeled("Fonts"));
        // The last group: scrolled as far as the content goes toward it.
        assert!(app.bounds("Family").y < before - 400.0, "scrolled to: {before} -> {:?}", app.bounds("Family"));
        assert_eq!(marked(&app, "Fonts"), Some(true));
        assert_eq!(marked(&app, "Colors"), Some(false));
        app.scroll(Target::Text("Size"), -2000.0);
        assert_eq!(marked(&app, "Fonts"), Some(false), "back at the top");
        // A group of another page: the list shows only the chosen page's.
        app.click(Role::Button.labeled("Editor"));
        assert!(!app.exists(Role::Button.labeled("Fonts")));
    }

    #[test]
    fn a_setting_shows_its_label_and_the_screen_is_named() {
        let app = settings(Default::default(), false);
        assert!(app.exists("Density"));
        assert_eq!(node(&app, Role::Navigation).name, "Preferences");
    }
}

mod calendar {
    //! GPUI's `Calendar` (gpui-base calendar.rs): grids, ranges and year
    //! pages are unit tests in `rx::components::calendar`; these click and
    //! press through it, opened on September 2026.
    use super::*;
    use craft_ui::intl::Date;

    fn day(y: i32, m: u8, d: u8) -> Date { Date::new(y, m, d).unwrap() }

    fn single(picks: Rc<std::cell::RefCell<Vec<Date>>>, disabled: bool) -> Harness {
        Harness::rx(400.0, 500.0, move |cx| {
            let value = cx.input(None::<Date>);
            let p = picks.clone();
            let mut calendar = Calendar::new(value).month(day(2026, 9, 1)).years(2000, 2041).on_select(move |_, v: &Option<Date>| p.borrow_mut().extend(*v));
            if disabled { calendar = calendar.disabled_dates(|d| d.day() == 15); }
            column().child(calendar).child(text(move |cx| Text::data(format!("{:?}", cx[value].map(|d| (d.year(), d.month(), d.day()))))).id(Ids::Value)).into()
        })
    }

    fn named(app: &Harness, name: &str) -> bool { app.exists(Role::Button.labeled(name)) }

    /// `calendar_items_expose_names_in_every_view`: a day is named by its
    /// whole date.
    #[test]
    fn days_are_named_by_their_date_and_a_click_picks_one() {
        let picks: Rc<std::cell::RefCell<Vec<Date>>> = Default::default();
        let mut app = single(picks.clone(), false);
        assert!(app.exists("September 2026"));
        assert!(named(&app, "Monday, September 7, 2026"));
        app.click(Role::Button.labeled("Monday, September 7, 2026"));
        assert_eq!(shown(&app), "Some((2026, 9, 7))");
        assert_eq!(*picks.borrow(), [day(2026, 9, 7)]);
        let nodes = app.accessibility();
        let picked = nodes.iter().find(|n| n.role == Role::Button && n.name == "Monday, September 7, 2026").unwrap();
        assert!(nodes.iter().any(|n| n.role == Role::GridCell && n.selected == Some(true) && Some(n.id) == picked.parent));
    }

    /// `disabled_date_is_rejected`.
    #[test]
    fn a_ruled_out_day_is_not_picked() {
        let picks: Rc<std::cell::RefCell<Vec<Date>>> = Default::default();
        let mut app = single(picks.clone(), true);
        app.click(Role::Button.labeled("Tuesday, September 15, 2026"));
        assert_eq!(shown(&app), "None");
        assert!(picks.borrow().is_empty());
    }

    /// `month_navigation_crosses_year` and `six_week_month_is_not_truncated`.
    #[test]
    fn the_arrows_cross_years_and_a_month_shows_all_its_weeks() {
        let mut app = single(Default::default(), false);
        for _ in 0..9 { app.click(Role::Button.named(craft_ui::strings::KitMessage::Previous)); }
        assert!(app.exists("December 2025"));
        app.click(Role::Button.named(craft_ui::strings::KitMessage::Next));
        assert!(app.exists("January 2026"));
        for _ in 0..7 { app.click(Role::Button.named(craft_ui::strings::KitMessage::Next)); }
        assert!(app.exists("August 2026"));
        assert!(named(&app, "Monday, August 31, 2026"), "its last week shows");
    }

    /// `day_month_and_year_views_have_complete_transitions` and
    /// `year_page_navigation_respects_both_bounds`.
    #[test]
    fn the_heading_opens_months_then_years_and_picks_come_back() {
        let mut app = single(Default::default(), false);
        app.click("September 2026");
        assert!(app.exists("Nov") && app.exists("2026"));
        app.click("Nov");
        assert!(app.exists("November 2026"));
        app.click("November 2026");
        app.click("2026");
        assert!(app.exists("2020 – 2039"));
        app.click(Role::Button.named(craft_ui::strings::KitMessage::Next));
        assert!(app.exists("2040 – 2041"), "the last page holds the last years");
        app.click(Role::Button.named(craft_ui::strings::KitMessage::Next));
        assert!(app.exists("2040 – 2041"), "no page past the years");
        app.click("2041");
        app.click("Mar");
        assert!(app.exists("March 2041"));
    }

    /// `range_selection_restarts_and_completes` and
    /// `activation_emits_only_for_complete_enabled_values`.
    #[test]
    fn a_range_takes_two_picks_and_reports_when_whole() {
        let wholes = Rc::new(Cell::new(0));
        let w = wholes.clone();
        let mut app = Harness::rx(400.0, 500.0, move |cx| {
            let value = cx.input(None::<DateRange>);
            let w = w.clone();
            column().child(Calendar::new(value).month(day(2025, 4, 1)).on_select(move |_, _| w.set(w.get() + 1))).into()
        });
        app.click(Role::Button.labeled("Friday, April 4, 2025"));
        assert_eq!(wholes.get(), 0, "a start alone is not whole");
        app.click(Role::Button.labeled("Tuesday, April 8, 2025"));
        assert_eq!(wholes.get(), 1);
        let nodes = app.accessibility();
        let selected: Vec<_> = nodes.iter().filter(|n| n.role == Role::Button && nodes.iter().any(|cell| {
            cell.role == Role::GridCell && Some(cell.id) == n.parent && cell.selected == Some(true)
        })).map(|n| n.name.as_str()).collect();
        assert_eq!(selected, ["Friday, April 4, 2025", "Saturday, April 5, 2025", "Sunday, April 6, 2025", "Monday, April 7, 2025", "Tuesday, April 8, 2025"]);
    }

    #[test]
    fn keys_move_the_cursor_and_pick() {
        let mut app = single(Default::default(), false);
        app.click(Role::Button.labeled("Monday, September 7, 2026"));
        app.press(Key::Right);
        assert_eq!(focused(&app).as_deref(), Some("Tuesday, September 8, 2026"));
        app.press(Key::Down);
        assert_eq!(focused(&app).as_deref(), Some("Tuesday, September 15, 2026"));
        app.press(Key::PageDown);
        assert!(app.exists("October 2026"));
        assert_eq!(focused(&app).as_deref(), Some("Thursday, October 15, 2026"));
        app.press(Key::Enter);
        assert_eq!(shown(&app), "Some((2026, 10, 15))");
    }
}

mod time_field {
    //! GPUI's `TimeField` (time/time_field.rs).
    use super::*;

    fn field(cycle: HourCycle, precision: TimePrecision) -> Harness {
        Harness::rx(400.0, 200.0, move |cx| {
            let value = cx.input(None::<Time>);
            column().p_4()
                .child(div().w(px(240.0)).child(TimeField::new(value).hour_cycle(cycle).precision(precision).label(Text::untranslated("Start")).id(Ids::Field)))
                .child(text(move |cx| Text::data(format!("{:?}", cx[value].map(|t| (t.hour, t.minute, t.second))))).id(Ids::Value))
                .into()
        })
    }

    /// `pressing_outside_the_segments_focuses_the_first_segment`.
    #[test]
    fn a_press_outside_the_parts_focuses_the_first_and_on_a_part_that_part() {
        let mut app = field(HourCycle::H24, TimePrecision::Minute);
        let at = app.bounds(Ids::Field);
        app.click(Target::Point(at.x + at.width - 10.0, at.y + at.height / 2.0));
        assert_eq!(focused(&app).as_deref(), Some("Hour"));
        app.click(Role::SpinButton.named(craft_ui::strings::KitMessage::Minute));
        assert_eq!(focused(&app).as_deref(), Some("Minute"));
    }

    #[test]
    fn arabic_digits_fill_time_and_date_segments() {
        use craft_ui::strings::KitMessage;
        let mut app = field(HourCycle::H24, TimePrecision::Minute);
        app.click(Role::SpinButton.named(KitMessage::Hour));
        app.type_text("١٤٣٠");
        assert_eq!(shown(&app), "Some((14, 30, 0))");

        let mut app = Harness::rx(400.0, 200.0, |cx| {
            let value = cx.input(None::<craft_ui::intl::Date>);
            column().child(DateField::new(value).label(Text::untranslated("Date")))
                .child(text(move |cx| Text::data(format!("{:?}", cx[value].map(|d| (d.year(), d.month(), d.day()))))).id(Ids::Value))
                .into()
        });
        for (part, digits) in [(KitMessage::DateMonth, "٠٣"), (KitMessage::DateDay, "١٧"), (KitMessage::DateYear, "۲۰۲۶")] {
            app.click(Role::SpinButton.named(part));
            app.type_text(digits);
        }
        assert_eq!(shown(&app), "Some((2026, 3, 17))");
    }

    #[test]
    fn digits_fill_a_part_and_move_on_arrows_step_around() {
        let mut app = field(HourCycle::H24, TimePrecision::Second);
        app.click(Role::SpinButton.named(craft_ui::strings::KitMessage::Hour));
        app.type_text("1430");
        assert_eq!(shown(&app), "Some((14, 30, 0))");
        assert_eq!(focused(&app).as_deref(), Some("Second"), "a full minute moves on");
        app.press(Key::Down);
        assert_eq!(shown(&app), "Some((14, 30, 59))", "around the bottom");
        app.press(Key::Left);
        app.press(Key::Up);
        assert_eq!(shown(&app), "Some((14, 31, 59))");
        app.type_text("7");
        assert_eq!(shown(&app), "Some((14, 7, 59))", "a fresh part replaces");
        app.press(Key::Backspace);
        assert_eq!(shown(&app), "None");
    }

    /// `test_time_field_builder`: twelve hours, seconds, AM and PM.
    #[test]
    fn a_twelve_hour_field_has_am_and_pm() {
        let mut app = field(HourCycle::H12, TimePrecision::Minute);
        app.click(Role::SpinButton.named(craft_ui::strings::KitMessage::Hour));
        app.type_text("3");
        app.type_text("15");
        app.press(Key::Right);
        app.type_text("p");
        assert_eq!(shown(&app), "Some((15, 15, 0))");
        assert!(app.exists("PM"));
        let hour = app.accessibility().into_iter().find(|n| n.role == Role::SpinButton && n.name == "Hour").unwrap();
        assert_eq!(hour.value, Some([3.0, 1.0, 12.0]));
    }
}

mod date_picker {
    //! GPUI's `DatePicker` (time/date_picker.rs).
    use super::*;
    use craft_ui::intl::Date;

    /// `date_display_is_stable`: the field shows the date the region's way
    /// and its calendar closes once a day is picked.
    #[test]
    fn its_calendar_opens_picks_and_closes() {
        let mut app = Harness::rx(500.0, 500.0, |cx| {
            let value = cx.input(None::<Date>);
            column().p_4().child(DatePicker::new(value).month(Date::new(2026, 9, 1).unwrap()).id(Ids::Field)).into()
        });
        assert!(app.exists("Pick a date"));
        app.click(Ids::Field);
        app.click(Role::Button.labeled("Monday, September 7, 2026"));
        assert!(app.exists("Sep 7, 2026"));
        assert!(!app.exists("September 2026"), "closed");
    }

    #[test]
    fn a_range_closes_once_whole() {
        let mut app = Harness::rx(500.0, 500.0, |cx| {
            let value = cx.input(None::<DateRange>);
            column().p_4().child(DatePicker::new(value).month(Date::new(2026, 9, 1).unwrap()).id(Ids::Field)).into()
        });
        app.click(Ids::Field);
        app.click(Role::Button.labeled("Monday, September 7, 2026"));
        assert!(app.exists("September 2026"), "a start keeps it open");
        app.click(Role::Button.labeled("Friday, September 11, 2026"));
        assert!(app.exists("Sep 7, 2026 – Sep 11, 2026"));
        assert!(!app.exists("September 2026"));
    }
}

mod color_picker {
    //! GPUI's `ColorPicker` (gpui-base and gpui-component color_picker.rs):
    //! hex parsing is unit tests in `rx::components::color_picker`.
    use super::*;
    use craft_ui::style::Rgba;

    fn picker(start: Option<Rgba>, changes: Rc<std::cell::RefCell<Vec<String>>>) -> Harness {
        Harness::rx(500.0, 600.0, move |cx| {
            let value = cx.input(start);
            let c = changes.clone();
            column().p_4()
                .child(ColorPicker::new(value).id(Ids::Field).on_change(move |_, color| c.borrow_mut().push(hex_code(color))))
                .child(text(move |cx| Text::data(cx[value].map(hex_code).unwrap_or_else(|| "none".into()))).id(Ids::Value))
                .into()
        })
    }

    fn swatch() -> craft_ui::app::RoleTarget<'static> { Role::Button.named(craft_ui::strings::KitMessage::PickColor) }
    fn open(app: &Harness) -> bool { app.exists(Role::Dialog.named(craft_ui::strings::KitMessage::PickColor)) }

    /// `default_value_reaches_the_hex_field_and_sliders`.
    #[test]
    fn its_color_reaches_the_hex_field_and_the_sliders() {
        let mut app = picker(Some(craft_ui::style::rgb(0xff0000)), Default::default());
        app.click(swatch());
        assert!(app.texts().iter().any(|t| t == "#FF0000"), "the hex field: {:?}", app.texts());
        let lightness = app.accessibility().into_iter().find(|n| n.role == Role::Slider && n.name == "Lightness").unwrap();
        assert_eq!(lightness.value.map(|v| v[0]), Some(50.0));
    }

    /// `preview_does_not_change_the_committed_value`.
    #[test]
    fn hovering_the_palette_previews_without_picking() {
        let mut app = picker(Some(craft_ui::style::rgb(0xff0000)), Default::default());
        app.click(swatch());
        app.hover(Role::Button.labeled("#3B82F6"));
        assert_eq!(shown(&app), "#FF0000", "the value stays");
        assert_eq!(node(&app, Role::Button).value_text.as_deref(), Some("#FF0000"));
        app.hover(Ids::Value);
        assert_eq!(shown(&app), "#FF0000");
    }

    /// `palette_selection_closes_but_a_slider_update_stays_open`.
    #[test]
    fn a_palette_pick_closes_and_a_slider_change_stays_open() {
        let changes: Rc<std::cell::RefCell<Vec<String>>> = Default::default();
        let mut app = picker(Some(craft_ui::style::rgb(0xff0000)), changes.clone());
        app.click(swatch());
        app.click(Role::Slider.labeled("Lightness"));
        app.press(Key::Home);
        assert!(open(&app), "a slider leaves it open");
        assert_eq!(shown(&app), "#000000");
        app.click(Role::Button.labeled("#3B82F6"));
        assert!(!open(&app), "a palette pick closes it");
        assert_eq!(shown(&app), "#3B82F6");
        assert_eq!(changes.borrow().last().map(String::as_str), Some("#3B82F6"));
        assert!(changes.borrow().len() >= 2);
    }

    /// `committing_hex_updates_the_value_and_closes` and
    /// `invalid_hex_leaves_preview_and_value_alone`.
    #[test]
    fn a_valid_hex_code_commits_and_closes_an_invalid_one_changes_nothing() {
        let mut app = picker(None, Default::default());
        app.click(swatch());
        app.click(Role::TextInput.named(craft_ui::strings::KitMessage::HexCode));
        app.type_text("#12");
        app.press(Key::Enter);
        assert_eq!(shown(&app), "none");
        assert!(open(&app));
        app.press_with(Key::Char('a'), Modifiers { control: true, ..Modifiers::default() });
        app.type_text("#ff0000");
        app.press(Key::Enter);
        assert_eq!(shown(&app), "#FF0000");
        assert!(!open(&app));
    }

    /// `open_and_active_panel_are_controlled` and `confirm_toggles_and_cancel_dismisses`.
    #[test]
    fn escape_closes_it_and_the_swatch_toggles() {
        let mut app = picker(None, Default::default());
        app.click(swatch());
        assert!(open(&app));
        app.press(Key::Escape);
        assert!(!open(&app));
        app.click(swatch());
        assert!(open(&app));
    }
}

mod carousel {
    //! GPUI's `Carousel` (carousel/): stepping and landing are unit tests
    //! in `rx::components::carousel`.
    use super::*;

    fn carousel(vertical: bool, looping: bool, changes: Rc<std::cell::RefCell<Vec<usize>>>, outer: Rc<Cell<u32>>) -> (HostCell<Option<usize>>, Harness) {
        let set = HostCell::new(None);
        let s = set.clone();
        let app = Harness::rx(500.0, 400.0, move |cx| {
            let index = cx.input(0usize);
            cx.effect(move |cx| s.get(cx), move |cx, to| if let Some(to) = to { cx[index] = to });
            let (c, o) = (changes.clone(), outer.clone());
            let mut carousel = Carousel::new(index).label(Text::untranslated("Photos")).on_change(move |_, i| c.borrow_mut().push(i));
            for name in ["One", "Two", "Three"] { carousel = carousel.slide(div().size_full().child(label(Text::untranslated(name)))); }
            if vertical { carousel = carousel.vertical(); }
            if looping { carousel = carousel.looping(); }
            column().on(KeyDown, move |_, _| o.set(o.get() + 1))
                .child(div().w(px(300.0)).h(px(200.0)).child(carousel))
                .child(text(move |cx| Text::data(cx[index].to_string())).id(Ids::Value))
                .into()
        });
        (set, app)
    }

    /// `horizontal_carousel_dispatches_contextual_navigation_keys` and
    /// `unhandled_navigation_keys_reach_ancestors`.
    #[test]
    fn arrows_along_its_axis_move_and_others_pass_on() {
        let outer = Rc::new(Cell::new(0));
        let (_, mut app) = carousel(false, false, Default::default(), outer.clone());
        app.press(Key::Tab);
        assert_eq!(focused(&app).as_deref(), Some("Photos"));
        app.press(Key::Right);
        assert_eq!(shown(&app), "1");
        app.press(Key::End);
        assert_eq!(shown(&app), "2");
        app.press(Key::Right);
        assert_eq!(shown(&app), "2", "it stops at the end");
        app.press(Key::Home);
        assert_eq!(shown(&app), "0");
        assert_eq!(outer.get(), 0);
        app.press(Key::Down);
        assert_eq!(outer.get(), 1, "the other axis's arrow passes on");
    }

    /// `vertical_carousel_dispatches_contextual_navigation_keys`.
    #[test]
    fn a_vertical_carousel_takes_up_and_down() {
        let (_, mut app) = carousel(true, false, Default::default(), Default::default());
        app.press(Key::Tab);
        app.press(Key::Down);
        assert_eq!(shown(&app), "1");
        app.press(Key::Up);
        assert_eq!(shown(&app), "0");
    }

    /// `user_navigation_emits_once_and_programmatic_changes_stay_silent`.
    #[test]
    fn the_user_s_moves_are_reported_the_app_s_are_not() {
        let changes: Rc<std::cell::RefCell<Vec<usize>>> = Default::default();
        let (set, mut app) = carousel(false, false, changes.clone(), Default::default());
        app.click(Role::Button.named(craft_ui::strings::KitMessage::Next));
        app.click(Role::Button.labeled("Slide 3 of 3"));
        set.set(Some(0));
        assert_eq!(shown(&app), "0");
        assert_eq!(*changes.borrow(), [1, 2]);
    }

    /// `looping_boundaries_emit_one_event_and_advance_motion_revision`.
    #[test]
    fn looping_goes_around_the_ends() {
        let changes: Rc<std::cell::RefCell<Vec<usize>>> = Default::default();
        let (_, mut app) = carousel(false, true, changes.clone(), Default::default());
        app.click(Role::Button.named(craft_ui::strings::KitMessage::Previous));
        assert_eq!(shown(&app), "2");
        app.click(Role::Button.named(craft_ui::strings::KitMessage::Next));
        assert_eq!(shown(&app), "0");
        assert_eq!(*changes.borrow(), [2, 0], "one report each");
    }

    /// `pointer_drag_locks_to_the_primary_axis` and
    /// `finishing_a_drag_keeps_the_offset_as_the_snap_animation_origin`.
    #[test]
    fn a_drag_past_a_fifth_of_a_slide_moves_to_the_next() {
        let (_, mut app) = carousel(false, false, Default::default(), Default::default());
        app.drag_by("One", (-30.0, 0.0));
        app.advance(1000.0);
        assert_eq!(shown(&app), "0", "a short drag snaps back");
        app.drag_by("One", (-120.0, 40.0));
        app.advance(1000.0);
        assert_eq!(shown(&app), "1");
        assert!(app.bounds("Two").x < 20.0, "the next slide shows: {:?}", app.bounds("Two"));
    }

    /// `non_looping_navigation_stops_at_both_boundaries`: the arrows say
    /// when they cannot go further.
    #[test]
    fn the_arrows_are_disabled_at_the_ends() {
        let (_, app) = carousel(false, false, Default::default(), Default::default());
        let previous = app.accessibility().into_iter().find(|n| n.name == "Previous").unwrap();
        assert!(previous.disabled);
        let slides: Vec<_> = app.accessibility().into_iter().filter(|n| n.role == Role::Group).map(|n| n.name).collect();
        assert_eq!(slides, ["Slide 1 of 3", "Slide 2 of 3", "Slide 3 of 3"]);
        // A slide fills the carousel, less the dots under it.
        let one = app.bounds("One");
        assert!(app.accessibility().into_iter().find(|n| n.name == "Slide 1 of 3").unwrap().bounds.height > 150.0, "{one:?}");
    }
}

mod table {
    //! GPUI's `Table` and `DataTable` (gpui-base table.rs, table/).
    use super::*;

    #[derive(Clone, PartialEq, Debug)]
    struct Person { id: u32, name: &'static str, age: u32 }

    const PEOPLE: [Person; 4] = [
        Person { id: 1, name: "Grace", age: 85 },
        Person { id: 2, name: "Ada", age: 36 },
        Person { id: 3, name: "Linus", age: 54 },
        Person { id: 4, name: "Barbara", age: 85 },
    ];

    fn people(activated: Rc<std::cell::RefCell<Vec<&'static str>>>) -> Harness {
        Harness::rx(600.0, 400.0, move |cx| {
            let selected = cx.input(None::<u32>);
            let people = cx.keyed::<u32, Person>();
            for p in PEOPLE { cx.insert(people, p.id, p); }
            let a = activated.clone();
            column().size_full()
                .child(div().h(px(300.0)).child(Table::new(people).label(Text::untranslated("People")).selected(selected)
                    .column(|c| c.text(Text::untranslated("Name"), |_, p: &Person| Text::data(p.name)).sort_by_key(|p: &Person| p.name).width(px(40.0)).width_range(px(80.0), px(1200.0)))
                    .column(|c| c.text(Text::untranslated("Age"), |_, p: &Person| Text::data(p.age.to_string())).sort_by_key(|p: &Person| p.age).align(Align::End).width(px(300.0)).width_range(px(20.0), px(120.0)))
                    .column(|c| c.view(Text::untranslated("Badge"), |_, p| text(move |cx| Text::data(if cx[p].age > 60 { "senior" } else { "" })).into()))
                    .on_activate(move |cx, id| a.borrow_mut().push(cx.get(people, id).map_or("", |p| p.name)))))
                .child(text(move |cx| Text::data(format!("{:?}", cx[selected]))).id(Ids::Value))
                .into()
        })
    }

    fn names(app: &Harness) -> Vec<String> {
        app.texts().into_iter().filter(|t| PEOPLE.iter().any(|p| p.name == t)).collect()
    }

    /// A table over a selection: an entry's edit re-runs that row's cells
    /// alone, and an entry leaving the selection leaves the table.
    #[test]
    fn a_table_follows_its_selection_entry_by_entry() {
        // Counts its rules' runs: the audit's extra run would count.
        craft_ui::app::__counts_rule_runs();
        let runs = Rc::new(core::cell::Cell::new(0));
        let counted = runs.clone();
        let mut app = Harness::rx(600.0, 400.0, move |cx| {
            let people = cx.keyed::<u32, Person>();
            for p in PEOPLE { cx.insert(people, p.id, p); }
            let young = cx.filter(people, |_, p| p.age < 80);
            column().size_full()
                .child(Button::new(Text::untranslated("Older")).on_click(move |cx| { let mut p = cx.get(people, &2).unwrap().clone(); p.age += 1; cx.insert(people, 2, p); }))
                .child(Button::new(Text::untranslated("Retire")).on_click(move |cx| { let mut p = cx.get(people, &3).unwrap().clone(); p.age = 90; cx.insert(people, 3, p); }))
                .child(div().h(px(300.0)).child(Table::new(young)
                    .column(|c| c.text(Text::untranslated("Name"), |_, p: &Person| Text::data(p.name)))
                    .column(|c| c.text(Text::untranslated("Age"), move |_, p: &Person| { counted.set(counted.get() + 1); Text::data(p.age.to_string()) }))))
                .into()
        });
        assert_eq!(names(&app), ["Ada", "Linus"]);
        let before = runs.get();
        app.click("Older");
        assert!(app.exists("37"));
        assert_eq!(runs.get() - before, 1, "one entry edited: its age cell alone ran");
        app.click("Retire");
        assert_eq!(names(&app), ["Ada"], "an entry the selection drops leaves the table");
    }

    /// `test_data_table_builder`, `stores_an_explicit_accessibility_label`
    /// and `table_projects_its_accessible_name`.
    #[test]
    fn it_is_a_named_table_of_rows_and_cells() {
        let app = people(Default::default());
        assert_eq!(node(&app, Role::Table).name, "People");
        let headers: Vec<_> = app.accessibility().into_iter().filter(|n| n.role == Role::ColumnHeader).map(|n| n.name).collect();
        assert_eq!(headers, ["Name", "Age", "Badge"]);
        assert_eq!(app.accessibility().into_iter().filter(|n| n.role == Role::Row).count(), 5, "a header row and four");
        assert_eq!(names(&app), ["Grace", "Ada", "Linus", "Barbara"]);
        assert!(app.exists("senior"), "a column of views");
    }

    #[test]
    fn a_heading_sorts_up_then_down_then_back() {
        let mut app = people(Default::default());
        app.click(Role::ColumnHeader.labeled("Name"));
        assert_eq!(names(&app), ["Ada", "Barbara", "Grace", "Linus"]);
        assert_eq!(app.accessibility().into_iter().find(|n| n.name == "Name").unwrap().value_text.as_deref(), Some("sorted ascending"));
        app.click(Role::ColumnHeader.labeled("Name"));
        assert_eq!(names(&app), ["Linus", "Grace", "Barbara", "Ada"]);
        app.click(Role::ColumnHeader.labeled("Name"));
        assert_eq!(names(&app), ["Grace", "Ada", "Linus", "Barbara"]);
        app.click(Role::ColumnHeader.labeled("Age"));
        assert_eq!(names(&app), ["Ada", "Linus", "Grace", "Barbara"], "a stable sort keeps equal rows in order");
    }

    #[test]
    fn a_click_selects_a_row_arrows_move_it_and_enter_activates() {
        let activated: Rc<std::cell::RefCell<Vec<&'static str>>> = Default::default();
        let mut app = people(activated.clone());
        app.click("Ada");
        assert_eq!(shown(&app), "Some(2)");
        app.press(Key::Down);
        assert_eq!(shown(&app), "Some(3)");
        // The click focused Ada's cell: End is the row's last cell, as React
        // Aria's grid has it; Ctrl+End the last row's.
        app.press(Key::End);
        assert_eq!(shown(&app), "Some(3)");
        app.press_with(Key::End, Modifiers { control: true, ..Modifiers::default() });
        assert_eq!(shown(&app), "Some(4)");
        app.press(Key::Enter);
        assert_eq!(*activated.borrow(), ["Barbara"]);
        let selected: Vec<_> = app.accessibility().into_iter().filter(|n| n.role == Role::Row && n.selected == Some(true)).count().to_string().chars().collect();
        assert_eq!(selected, ['1']);
    }

    /// `column_resize_bounds_preserve_initial_widths`.
    #[test]
    fn starting_widths_stay_and_a_drag_keeps_within_the_bounds() {
        let mut app = people(Default::default());
        let width = |app: &Harness, name: &str| app.accessibility().into_iter().find(|n| n.role == Role::ColumnHeader && n.name == name).unwrap().bounds.width;
        assert_eq!((width(&app, "Name"), width(&app, "Age")), (40.0, 300.0), "as given, outside their bounds");
        let grips: Vec<_> = app.accessibility().into_iter().filter(|n| n.role == Role::Slider).map(|n| n.bounds).collect();
        let (name_grip, age_grip) = (grips[0], grips[1]);
        app.drag_by(Target::Point(name_grip.x + 3.0, name_grip.y + 10.0), (100.0, 0.0));
        assert_eq!(width(&app, "Name"), 140.0);
        app.drag_by(Target::Point(age_grip.x + 100.0 + 3.0, age_grip.y + 10.0), (-500.0, 0.0));
        assert_eq!(width(&app, "Age"), 20.0, "its minimum");
    }

    #[test]
    fn table_column_drags_reach_but_do_not_exceed_each_advertised_maximum() {
        let columns = [("Name", 150.0), ("Type", 180.0), ("Level", 230.0)];
        for order in [[0usize, 1, 2], [2usize, 1, 0]] {
            let mut app = Harness::rx(820.0, 270.0, move |cx| {
                let stock = cx.keyed::<u32, u32>();
                cx.insert(stock, 1, 5);
                let mut table = Table::new(stock).label(Text::untranslated("Stock"));
                for (title, max) in columns {
                    table = table.column(move |c| c.text(Text::untranslated(title), |_, stock| Text::data(stock.to_string()))
                        .width(px(100.0)).width_range(px(75.0), px(max)));
                }
                div().h(px(200.0)).child(table).into()
            });
            let mut expected = [100.0; 3];
            for i in order {
                let (name, max) = columns[i];
                let grip = app.bounds(Role::Slider.labeled(name));
                app.drag_by((grip.x + 2.0, grip.y + grip.height / 2.0), (310.0, 0.0));
                expected[i] = max;
                let tree = app.accessibility();
                for (column, (name, bound)) in columns.iter().enumerate() {
                    let header = tree.iter().find(|n| n.role == Role::ColumnHeader && n.name == *name).unwrap();
                    let slider = tree.iter().find(|n| n.role == Role::Slider && n.name == *name).unwrap();
                    assert_eq!(header.bounds.width, expected[column]);
                    assert_eq!(slider.value, Some([expected[column], 75.0, *bound]));
                }
            }
        }
    }

    #[test]
    fn an_accessible_column_resizer_can_be_operated_with_the_keyboard() {
        let mut app = people(Default::default());
        let grip = app.accessibility().into_iter().find(|n| n.role == Role::Slider && n.name == "Name").unwrap();
        assert!(grip.focusable && grip.skip_tab, "F2 enters the resizer outside the ordinary Tab order");
        app.press(Key::Tab).press(Key::Right).press(Key::Up).press(Key::F(2));
        assert!(app.is_focused(Role::Slider.labeled("Name")));
        app.press(Key::Home).press(Key::Right);
        let width = |app: &Harness| app.accessibility().into_iter()
            .find(|n| n.role == Role::ColumnHeader && n.name == "Name").unwrap().bounds.width;
        assert_eq!(width(&app), 81.0);
        app.press(Key::End).press(Key::Right);
        assert_eq!(width(&app), 1200.0);
        app.press(Key::Escape);
        assert!(app.is_focused(Role::Table.labeled("People")));
        assert!(app.accessibility().into_iter().any(|n| n.role == Role::ColumnHeader && n.name == "Name" && n.is_active_descendant));
    }
}

mod chart {
    //! GPUI's charts (chart/, plot/): ticks, bands and labels are unit
    //! tests in `rx::components::chart`; these hover and read them.
    use super::*;

    const MONTHS: [(&str, f32); 4] = [("Jan", 12.0), ("Feb", 30.5), ("Mar", 22.0), ("Apr", 40.0)];

    /// A chart for scope `'b`, made from its context.
    type Make = for<'a, 'b> fn(&'a mut Ui<'b>) -> Chart<'b, (&'static str, f32)>;

    fn chart(make: Make) -> Harness {
        Harness::rx(500.0, 400.0, move |cx| column().child(div().w(px(400.0)).h(px(240.0)).child(make(cx).label(Text::untranslated("Sales")).id(Ids::Area))).into())
    }

    fn bars<'b>(_: &mut Ui<'b>) -> Chart<'b, (&'static str, f32)> { Chart::bar(|_| MONTHS.to_vec(), |_, r: &(&str, f32)| Text::data(r.0), |r| r.1) }

    /// A chart over a selection of a collection: its bars are the entries
    /// the selection keeps, following writes.
    #[test]
    fn a_chart_follows_a_selection_of_a_collection() {
        let mut app = Harness::rx(500.0, 400.0, |cx| {
            let months = cx.keyed::<u32, (&'static str, f32)>();
            for (i, m) in MONTHS.into_iter().enumerate() { cx.insert(months, i as u32, m); }
            let big = cx.filter(months, |_, m| m.1 > 20.0);
            column()
                .child(Button::new(Text::untranslated("Grow")).on_click(move |cx| { cx.insert(months, 0, ("Jan", 50.0)); }))
                .child(div().w(px(400.0)).h(px(240.0)).child(Chart::bar(rows(big), |_, r| Text::data(r.0), |r| r.1).label(Text::untranslated("Sales")).id(Ids::Area)))
                .into()
        });
        // The first band's row, as its tooltip reads it.
        let first = |app: &mut Harness, bands: f32| {
            let b = app.bounds(Ids::Area);
            app.hover(Target::Point(b.x + 44.0 + (400.0 - 44.0 - 8.0) / bands * 0.5, b.y + 100.0));
            let texts = app.texts();
            app.hover(Target::Point(b.x + 2.0, b.y + 300.0));
            texts
        };
        let shown = first(&mut app, 3.0);
        assert!(shown.iter().any(|t| t == "Feb"), "Jan is left out: {shown:?}");
        app.click("Grow");
        let shown = first(&mut app, 4.0);
        assert!(shown.iter().any(|t| t == "Jan"), "an entry the selection now keeps: {shown:?}");
    }

    /// `test_plot_hover_readers` and `the_tooltip_reads_the_painted_bar_frame`:
    /// the row under the pointer shows in a tooltip, and leaving hides it.
    #[test]
    fn hovering_a_bar_shows_its_row() {
        let mut app = chart(bars);
        let b = app.bounds(Ids::Area);
        // The plot starts 44 pixels in; four bands share the rest.
        let band = (400.0 - 44.0 - 8.0) / 4.0;
        app.hover(Target::Point(b.x + 44.0 + band * 1.5, b.y + 100.0));
        assert!(app.exists("Feb") && app.exists("30.5"), "{:?}", app.texts());
        app.hover(Target::Point(b.x + 44.0 + band * 3.5, b.y + 100.0));
        assert!(app.exists("Apr") && app.exists("40"));
        app.hover(Target::Point(b.x + 2.0, b.y + 300.0));
        assert!(!app.exists("Apr"), "gone when the pointer leaves");
    }

    /// `stores_an_explicit_accessibility_label`: a chart is an image named
    /// by the app, its rows read as its value.
    #[test]
    fn a_chart_is_a_named_image_whose_value_reads_its_rows() {
        let app = chart(bars);
        let image = node(&app, Role::Image);
        assert_eq!(image.name, "Sales");
        assert_eq!(image.value_text.as_deref(), Some("Jan 12, Feb 30.5, Mar 22, and Apr 40"));
    }

    /// `an_appear_key_replays_the_appear`: bars grow in over the motion,
    /// and under reduced motion are drawn whole at once.
    #[test]
    fn bars_grow_in_unless_motion_is_reduced() {
        let paths = |app: &Harness| format!("{:?}", app.paint().ops.iter().filter(|op| matches!(op, craft_ui::render::PaintOp::Path { .. })).collect::<Vec<_>>());
        let mut app = chart(bars);
        let first = paths(&app);
        app.advance(2000.0);
        let settled = paths(&app);
        assert_ne!(first, settled, "the first frame is part way in");
        craft_ui::env::set(craft_ui::env::ReducedMotion, true);
        let still = chart(bars);
        craft_ui::env::set(craft_ui::env::ReducedMotion, false);
        assert_eq!(paths(&still), settled, "reduced motion: whole at once");
    }

    /// `test_pie_chart_inner_radius_ratio_follows_the_ring` and the
    /// legend: a donut's hole is not a slice.
    #[test]
    fn a_donut_has_a_legend_and_a_hole() {
        let mut app = chart(|_| Chart::pie(|_| MONTHS.to_vec(), |_, r: &(&str, f32)| Text::data(r.0), |r| r.1).inner_radius(0.6));
        assert!(["Jan", "Feb", "Mar", "Apr"].iter().all(|m| app.exists(*m)), "a legend entry per slice");
        let b = app.bounds(Ids::Area);
        let pie = app.accessibility().into_iter().find(|n| n.role == Role::Image).unwrap().bounds;
        let _ = b;
        // The pie's center: no slice there.
        let center = (pie.x + pie.width / 2.0, pie.y + (pie.height - 24.0) / 2.0);
        app.hover(Target::Point(center.0, center.1));
        assert!(!app.exists("30.5"));
        // Just right of the center, out in the ring: the first slice clockwise
        // from the top is Jan (12 of 104.5, to about 41 degrees).
        app.hover(Target::Point(center.0 + 40.0, center.1 - 60.0));
        assert!(app.exists("12"), "{:?}", app.texts());
    }

    #[test]
    fn a_line_and_an_area_show_the_row_under_the_pointer() {
        for make in [(|_| Chart::line(|_| MONTHS.to_vec(), |_, r: &(&str, f32)| Text::data(r.0), |r| r.1)) as Make,
                     |_| Chart::area(|_| MONTHS.to_vec(), |_, r: &(&str, f32)| Text::data(r.0), |r| r.1)] {
            let mut app = chart(make);
            let b = app.bounds(Ids::Area);
            app.hover(Target::Point(b.x + 44.0 + 87.0 * 2.5, b.y + 100.0));
            assert!(app.exists("Mar") && app.exists("22"));
        }
    }
}

mod chart_more {
    //! GPUI's candlestick, radar and sankey charts.
    use super::*;

    #[test]
    fn a_candlestick_reads_each_day_and_paints_up_and_down_days() {
        const DAYS: [(&str, [f32; 4]); 3] = [("Mon", [100.0, 110.0, 95.0, 108.0]), ("Tue", [108.0, 112.0, 101.0, 102.0]), ("Wed", [102.0, 120.0, 100.0, 118.0])];
        let mut app = Harness::rx(500.0, 400.0, |_| column().child(div().w(px(400.0)).h(px(240.0)).child(
            Chart::candlestick(|_| DAYS.to_vec(), |_, d: &(&str, [f32; 4])| Text::data(d.0), |d| d.1).label(Text::untranslated("Prices")).id(Ids::Area))).into());
        assert_eq!(node(&app, Role::Image).value_text.as_deref(), Some("Mon 108, Tue 102, and Wed 118"), "each day's close");
        let b = app.bounds(Ids::Area);
        app.hover(Target::Point(b.x + 44.0 + 116.0 * 1.5, b.y + 100.0));
        assert!(app.exists("Tue") && app.exists("102"));
    }

    /// `test_radar_chart_builder` and `test_radar_chart_hovered_index`.
    #[test]
    fn a_radar_reads_the_spoke_nearest_the_pointer() {
        const SKILLS: [(&str, f32); 4] = [("Speed", 80.0), ("Power", 60.0), ("Range", 40.0), ("Armor", 90.0)];
        let mut app = Harness::rx(500.0, 400.0, |_| column().child(div().w(px(300.0)).h(px(300.0)).child(
            Chart::radar(|_| SKILLS.to_vec(), |_, s: &(&str, f32)| Text::data(s.0), |s| s.1).label(Text::untranslated("Skills")).id(Ids::Area))).into());
        let b = app.bounds(Ids::Area);
        let (cx, cy) = (b.x + 150.0, b.y + 150.0 - 0.0);
        // The first spoke points up, the second right.
        app.hover(Target::Point(cx + 3.0, cy - 60.0));
        assert!(app.exists("Speed") && app.exists("80"), "{:?}", app.texts());
        app.hover(Target::Point(cx + 60.0, cy + 3.0));
        assert!(app.exists("Power") && app.exists("60"));
    }

    #[test]
    fn a_sankey_reads_its_flows_and_a_node_under_the_pointer() {
        let mut app = Harness::rx(600.0, 400.0, |_| column().child(div().w(px(500.0)).h(px(240.0)).child(
            Sankey::new(|_| vec![("Visits", "Signups", 30.0f32), ("Visits", "Bounced", 70.0), ("Signups", "Paid", 12.0)], |_, n: &&str| Text::data(*n)).label(Text::untranslated("Funnel")).id(Ids::Area))).into());
        let image = node(&app, Role::Image);
        assert_eq!(image.name, "Funnel");
        assert_eq!(image.value_text.as_deref(), Some("Visits → Signups 30, Visits → Bounced 70, and Signups → Paid 12"));
        let b = app.bounds(Ids::Area);
        // The first node stands at the left of the plot, the whole height.
        app.hover(Target::Point(b.x + 72.0 + 6.0, b.y + 120.0));
        assert!(app.exists("Visits") && app.exists("100"), "{:?}", app.texts());
    }
}


mod markdown {
    //! The kit's `Markdown` (markdown/): the parser's own cases are unit
    //! tests in `craft_ui::markdown`.
    use super::*;

    const DOC: &str = "# Title\n\nSome **bold** text and [docs](https://example.com/docs).\n\n- one\n- two\n\n* [x] done\n* [ ] to do\n\n| Name | Size |\n|---|--:|\n| a | 1 |\n\n---\n\n```rust\nfn main() {}\n```";

    fn markdown(source: HostCell<String>, links: Rc<std::cell::RefCell<Vec<String>>>) -> Harness {
        Harness::rx(600.0, 800.0, move |cx| {
            let doc = cx.input(source.peek());
            let s = source.clone();
            cx.effect(move |cx| s.get(cx), move |cx, v| cx[doc] = v);
            let l = links.clone();
            column().child(Markdown::new(doc).label(Text::untranslated("Notes")).on_link(move |_, url| l.borrow_mut().push(String::from(url)))).into()
        })
    }

    /// Headings, lists, tables and rules are what they are to assistive
    /// technology; a task's box is its item's checked state.
    #[test]
    fn blocks_take_their_roles() {
        let app = markdown(HostCell::new(String::from(DOC)), Default::default());
        let heading = node(&app, Role::Heading(1));
        assert_eq!(heading.name, "Title");
        assert_eq!(nodes(&app, Role::List).len(), 2, "another bullet starts another list");
        let items = nodes(&app, Role::ListItem);
        assert_eq!(items.len(), 4);
        assert_eq!(items.iter().map(|i| i.checked).collect::<Vec<_>>(), [None, None, Some(true), Some(false)]);
        assert_eq!(nodes(&app, Role::ColumnHeader).len(), 2);
        assert_eq!(nodes(&app, Role::Cell).len(), 2);
        assert_eq!(nodes(&app, Role::Separator).len(), 1);
        assert_eq!(node(&app, Role::Region).name, "Notes");
        assert!(app.exists("fn main() {}"), "code shows as written");
        assert!(app.exists("rust"), "with its language");
    }

    /// A click on a link's words runs `on_link` with its address; a click
    /// elsewhere in the paragraph does not.
    #[test]
    fn a_click_on_a_link_runs_on_link() {
        let links: Rc<std::cell::RefCell<Vec<String>>> = Default::default();
        let mut app = markdown(HostCell::new(String::from("[docs](https://example.com/docs) and more words after it")), links.clone());
        let b = app.bounds("docs and more words after it");
        app.click((b.x + 4.0, b.y + b.height / 2.0));
        assert_eq!(*links.borrow(), ["https://example.com/docs"]);
        app.click((b.x + b.width - 4.0, b.y + b.height / 2.0));
        assert_eq!(links.borrow().len(), 1, "plain words are not the link");
    }

    /// Each link is in the tab order, named by its words, and Enter opens
    /// it; it sits over its words, so its focus ring circles them.
    #[test]
    fn links_are_reached_and_opened_by_keyboard() {
        let links: Rc<std::cell::RefCell<Vec<String>>> = Default::default();
        let mut app = markdown(HostCell::new(String::from("See [the docs](https://a.dev) or [the blog](https://b.dev).")), links.clone());
        let named: Vec<String> = nodes(&app, Role::Link).into_iter().map(|n| n.name).collect();
        assert_eq!(named, ["the docs", "the blog"]);
        app.press(Key::Tab);
        assert_eq!(focused(&app).as_deref(), Some("the docs"));
        app.press(Key::Tab);
        assert_eq!(focused(&app).as_deref(), Some("the blog"));
        app.press(Key::Enter);
        assert_eq!(*links.borrow(), ["https://b.dev"]);
        let link = nodes(&app, Role::Link)[1].bounds;
        let words = app.bounds("See the docs or the blog.");
        assert!(link.width > 10.0 && link.width < words.width / 2.0, "over its words: {link:?} in {words:?}");
        app.click((link.x + link.width / 2.0, link.y + link.height / 2.0));
        assert_eq!(links.borrow().len(), 2, "a click on it opens it too");
    }

    /// An image the app has is a picture at its own size, named by its
    /// words, between the words around it; a wide one is no wider than the
    /// document and keeps its shape; one it has not stays words.
    #[test]
    fn images_are_pictures_when_the_app_has_them() {
        let chart = craft_ui::image::add(200, 100, vec![0; 200 * 100 * 4]);
        let banner = craft_ui::image::add(1200, 300, vec![0; 1200 * 300 * 4]);
        let doc = "Before ![A chart](chart.png) after\n\n![A banner](banner.png)\n\nNo ![Logo](logo.png) here";
        let app = Harness::rx(600.0, 800.0, move |cx| {
            let source = cx.input(String::from(doc));
            column().p_4().child(Markdown::new(source).images(move |url| match url { "chart.png" => Some(chart), "banner.png" => Some(banner), _ => None })).into()
        });
        let pictures: Vec<_> = app.accessibility().into_iter().filter(|n| n.role == Role::Image).map(|n| (n.name.clone(), n.bounds)).collect();
        assert_eq!(pictures.iter().map(|p| p.0.as_str()).collect::<Vec<_>>(), ["A chart", "A banner"]);
        assert_eq!((pictures[0].1.width, pictures[0].1.height), (200.0, 100.0), "at its own size");
        let wide = pictures[1].1;
        assert!(wide.width <= 568.0 && wide.width > 500.0, "as wide as the document: {wide:?}");
        assert!((wide.height - wide.width / 4.0).abs() < 1.0, "keeping its shape: {wide:?}");
        assert!(app.exists("Before") && app.exists("after"), "the words around it");
        assert!(app.bounds("Before").y < pictures[0].1.y && pictures[0].1.y < app.bounds("after").y, "in their order");
        assert!(app.exists("No Logo here"), "an image it has not is its words");
    }

    /// A document streaming in rebuilds only the blocks that changed: the
    /// heading above is the same element, and a fence still open is code.
    #[test]
    fn a_streaming_document_keeps_its_finished_blocks() {
        let source = HostCell::new(String::from("# Title\n\nFirst"));
        let mut app = markdown(source.clone(), Default::default());
        let heading = node(&app, Role::Heading(1)).id;
        source.set(String::from("# Title\n\nFirst words\n\n```\nlet x"));
        app.advance(0.0);
        assert_eq!(node(&app, Role::Heading(1)).id, heading, "the heading was kept");
        assert!(app.exists("First words"));
        assert!(app.exists("let x"), "an open fence shows as code");
    }
}

mod code_editor {
    //! The kit's `Editor` (editor/tests): its editing cases, through the
    //! field; the highlighter's own cases are unit tests in
    //! `craft_ui::highlight`.
    use super::*;
    use craft_ui::highlight::Language;

    fn editor(start: &str, build: impl for<'b> Fn(CodeEditor<'b>) -> CodeEditor<'b> + 'static) -> Harness {
        let start = String::from(start);
        let mut app = Harness::rx(600.0, 400.0, move |cx| {
            let code = cx.input(start.clone());
            column().child(build(CodeEditor::new(code).rows(6))).child(text(move |cx| Text::data(cx[code].clone())).id(Ids::Value)).into()
        });
        app.press(Key::Tab);
        app
    }

    fn status(app: &Harness, text: &str) -> bool { app.exists(text) }
    fn shift() -> Modifiers { Modifiers { shift: true, ..Modifiers::default() } }
    fn ctrl() -> Modifiers { Modifiers { control: true, ..Modifiers::default() } }

    /// `test_empty_buffer_*`: one line, the caret at its start, and
    /// deleting or moving does nothing.
    #[test]
    fn an_empty_buffer_has_one_line_and_its_caret_at_the_start() {
        let mut app = editor("", |e| e);
        assert_eq!(focused(&app).as_deref(), Some("Code editor"));
        assert!(status(&app, "Ln 1, Col 1"));
        for key in [Key::Backspace, Key::Delete, Key::Left, Key::Right, Key::Up, Key::Down] { app.press(key); }
        assert_eq!(shown(&app), "");
        assert!(status(&app, "Ln 1, Col 1"));
        assert!(app.exists("Plain text"), "the status line names the language");
        app.type_text("a");
        assert_eq!(shown(&app), "a");
        assert!(status(&app, "Ln 1, Col 2"));
    }

    /// `test_insert_newline_splits_line`, `test_backspace_at_line_start_merges_lines`
    /// and `test_delete_at_line_end_merges_lines`.
    #[test]
    fn enter_splits_a_line_and_deleting_the_break_joins_them() {
        let mut app = editor("hello", |e| e);
        app.press_with(Key::Home, ctrl());
        app.press(Key::Right);
        app.press(Key::Right);
        app.press(Key::Enter);
        assert_eq!(shown(&app), "he\nllo");
        assert!(status(&app, "Ln 2, Col 1"));
        assert!(app.exists("1\n2"), "the gutter numbers both lines");
        app.press(Key::Backspace);
        assert_eq!(shown(&app), "hello");
        assert!(status(&app, "Ln 1, Col 3"));
        app.press(Key::Enter);
        app.press(Key::Left);
        app.press(Key::Delete);
        assert_eq!(shown(&app), "hello");
    }

    /// `test_consecutive_emoji_deletion`, `test_selection_with_zero_width_joiner`
    /// and `test_cursor_movement_over_emoji`: a family emoji, a flag and a
    /// skin tone are one character each to the caret and to Backspace.
    #[test]
    fn emoji_are_one_character_to_the_caret() {
        let family = "👨\u{200d}👩\u{200d}👧";
        let mut app = editor("", |e| e);
        app.type_text(&format!("a{family}👍🏽🇫🇷b"));
        app.press(Key::Left);
        app.press(Key::Left);
        assert!(status(&app, "Ln 1, Col 4") || status(&app, &format!("Ln 1, Col {}", 1 + format!("a{family}👍🏽").chars().count())), "past the flag");
        app.press(Key::Backspace);
        assert_eq!(shown(&app), format!("a{family}🇫🇷b"), "the toned thumb goes whole");
        app.press(Key::Backspace);
        assert_eq!(shown(&app), "a🇫🇷b", "the family goes whole");
    }

    /// `test_select_across_lines`, `test_selection_replacement` and
    /// `test_selection_collapse_on_typing`; the status line counts it.
    #[test]
    fn a_selection_is_counted_and_typing_replaces_it() {
        let mut app = editor("one\ntwo", |e| e);
        app.press_with(Key::Left, shift());
        app.press_with(Key::Left, shift());
        assert!(status(&app, "2 selected"));
        app.press_with(Key::Up, shift());
        assert!(status(&app, "2 lines, 6 characters selected"), "from line 1's col 2 to the end");
        app.type_text("X");
        assert_eq!(shown(&app), "oX");
        assert!(!app.exists("selected"));
    }

    /// `test_rapid_insertions` and undo after an emoji.
    #[test]
    fn undo_takes_back_what_was_typed() {
        let mut app = editor("", |e| e);
        app.type_text("fn main() {}");
        app.press(Key::Enter);
        app.type_text("🦀");
        assert_eq!(shown(&app), "fn main() {}\n🦀");
        app.press_with(Key::Char('z'), ctrl());
        assert!(!shown(&app).contains('🦀'), "undone: {:?}", shown(&app));
    }

    /// Read-only code is selected and copied, not changed.
    #[test]
    fn read_only_code_is_not_changed() {
        let mut app = editor("let x = 1;", |e| e.read_only().language(Language::Rust));
        app.type_text("zz");
        app.press(Key::Backspace);
        assert_eq!(shown(&app), "let x = 1;");
        assert!(app.exists("Rust"));
    }

    /// `test_very_long_line` and `test_line_wrapping_behavior`: code does
    /// not wrap; the field scrolls sideways to keep the caret in view.
    #[test]
    fn a_long_line_does_not_wrap_and_the_field_follows_the_caret() {
        let long = "x".repeat(300);
        let start = long.clone();
        let mut app = Harness::rx(600.0, 400.0, move |cx| {
            let code = cx.input(start.clone());
            column().child(CodeEditor::new(code).rows(6)).into()
        });
        app.press(Key::Tab);
        let field = node(&app, Role::TextInput).bounds;
        assert!(app.bounds(long.as_str()).width > field.width, "the line runs past the field: {:?} {field:?}", app.bounds(long.as_str()));
        app.press(Key::End);
        let line = app.bounds(long.as_str());
        assert!(line.x + line.width <= field.x + field.width + 1.0, "scrolled to its end: line {line:?}, field {field:?}");
        assert!(app.bounds(long.as_str()).height <= 24.0, "one line tall");
    }
}


// ---------------------------------------------------------------- toggle

mod toggle {
    //! A button that stays pressed while its cell holds.
    use super::*;

    fn harness(disabled: bool) -> (Harness, Rc<Cell<bool>>) {
        let seen = Rc::new(Cell::new(false));
        let s = seen.clone();
        let app = Harness::rx(300.0, 100.0, move |cx| {
            let on = cx.input(false);
            cx.effect(move |cx| cx[on], move |_, v| s.set(v));
            Toggle::new(on).icon(IconName::Bold).label(Text::untranslated("Bold")).id(Ids::Check).disabled(move |_| disabled).into()
        });
        (app, seen)
    }

    #[test]
    fn a_press_flips_it_and_it_reads_as_pressed() {
        let (mut app, on) = harness(false);
        assert_eq!(node(&app, Role::Button).checked, Some(false));
        app.click("Bold");
        assert!(on.get());
        assert_eq!(node(&app, Role::Button).checked, Some(true), "assistive technology hears it pressed");
        app.click("Bold");
        assert!(!on.get());
    }

    #[test]
    fn space_flips_it_from_the_keyboard() {
        let (mut app, on) = harness(false);
        app.focus(Ids::Check).press(Key::Space);
        assert!(on.get());
        app.press(Key::Enter);
        assert!(!on.get());
    }

    #[test]
    fn disabled_it_stays_as_it_is() {
        let (mut app, on) = harness(true);
        app.click("Bold");
        assert!(!on.get());
        assert!(node(&app, Role::Button).disabled);
    }
}

// ---------------------------------------------------------------- separator

mod separator {
    //! A line between content.
    use super::*;

    #[test]
    fn a_horizontal_line_spans_its_row_and_a_vertical_one_its_column() {
        let app = Harness::rx(300.0, 120.0, |_| {
            column().w(px(300.0))
                .child(Separator::horizontal().id(Ids::A))
                .child(row().h(px(40.0)).child(Separator::vertical().id(Ids::B)))
                .into()
        });
        let (h, v) = (app.bounds(Ids::A), app.bounds(Ids::B));
        assert_eq!((h.width, h.height), (300.0, 1.0), "full width, one pixel tall");
        assert_eq!((v.width, v.height), (1.0, 40.0), "one pixel wide, full height");
    }

    #[test]
    fn it_is_a_separator_to_assistive_technology_named_by_its_label() {
        let app = Harness::rx(300.0, 100.0, |_| {
            column().child(Separator::horizontal()).child(Separator::horizontal().label(Text::untranslated("or"))).into()
        });
        let names: Vec<String> = app.accessibility().into_iter().filter(|n| n.role == Role::Separator).map(|n| n.name).collect();
        assert_eq!(names, ["", "or"]);
        assert_eq!(app.accessibility().iter().filter(|n| n.name == "or").count(), 1, "its words are read once");
    }
}

// ---------------------------------------------------------------- number input

mod number_input {
    //! A field for a number: the region's display form at rest, a plain
    //! edit form while typing.
    use super::*;

    fn harness() -> (Harness, Rc<Cell<f64>>) {
        let seen = Rc::new(Cell::new(0.0));
        let s = seen.clone();
        let app = Harness::rx(300.0, 120.0, move |cx| {
            let amount = cx.input(12.5f64);
            cx.effect(move |cx| cx[amount], move |_, v| s.set(v));
            // A button after it, for Tab to leave the field.
            column().child(NumberInput::new(amount).fraction_digits(2).label(Text::untranslated("Amount")).id(Ids::A)).child(Button::new(Text::untranslated("Next"))).into()
        });
        (app, seen)
    }

    #[test]
    fn at_rest_it_shows_the_value_with_its_digits() {
        let (app, seen) = harness();
        assert_eq!(seen.get(), 12.5);
        assert_eq!(app.value("@Amount"), "12.50");
        assert_eq!(node(&app, Role::TextInput).name, "Amount", "named by its label");
    }

    #[test]
    fn what_is_typed_sets_the_value_and_leaving_formats_it() {
        let (mut app, seen) = harness();
        app.focus("@Amount").press_with(Key::Char('a'), Modifiers { control: true, ..Modifiers::default() });
        app.type_text("42");
        assert_eq!(seen.get(), 42.0, "the value follows as it reads as a number");
        app.press(Key::Tab);
        assert_eq!(app.value("@Amount"), "42.00");
    }

    #[test]
    fn what_does_not_read_as_a_number_leaves_the_value() {
        let (mut app, seen) = harness();
        app.focus("@Amount").press_with(Key::Char('a'), Modifiers { control: true, ..Modifiers::default() });
        app.type_text("4");
        app.type_text("x");
        assert_eq!(seen.get(), 4.0, "the last number it read");
        app.press(Key::Tab);
        assert_eq!(app.value("@Amount"), "4.00", "leaving shows the value, not the stray text");
    }
}

// ---------------------------------------------------------------- tag

mod tag {
    //! A short label in a variant's colors.
    use super::*;
    use craft_ui::script::Check;

    #[test]
    fn it_shows_its_text_in_its_variants_color() {
        let app = Harness::rx(300.0, 100.0, |_| {
            row().gap_2()
                .child(div().id(Ids::A).child(Tag::new(Text::untranslated("Beta")).danger()))
                .child(div().id(Ids::B).child(Tag::new(Text::untranslated("New")).success()))
                .into()
        });
        assert!(app.exists("Beta") && app.exists("New"));
        Check::painted("#Ids::A", ColorToken::Danger).holds(&app).unwrap();
        Check::unpainted("#Ids::A", ColorToken::Success).holds(&app).unwrap();
        Check::painted("#Ids::B", ColorToken::Success).holds(&app).unwrap();
    }

    #[test]
    fn it_is_as_wide_as_its_text_and_not_a_control() {
        let app = Harness::rx(300.0, 100.0, |_| row().child(div().id(Ids::A).child(Tag::new(Text::untranslated("Beta")))).into());
        let (tag, text) = (app.bounds(Ids::A), app.bounds("Beta"));
        assert!(tag.width > text.width && tag.width < text.width + 40.0, "hugs its text: {tag:?} around {text:?}");
        assert!(app.accessibility().iter().all(|n| !n.focusable), "nothing to tab to");
    }
}

// ---------------------------------------------------------------- skeleton

mod skeleton {
    //! A block that stands in for content while it loads.
    use super::*;
    use craft_ui::script::Check;

    #[test]
    fn it_fills_its_size_in_the_skeleton_color() {
        let app = Harness::rx(300.0, 100.0, |_| row().child(skeleton().id(Ids::A).w(px(120.0)).h(px(12.0))).into());
        let b = app.bounds(Ids::A);
        assert_eq!((b.width, b.height), (120.0, 12.0));
        Check::painted("#Ids::A", ColorToken::Skeleton).holds(&app).unwrap();
        assert!(app.accessibility().iter().all(|n| n.name.is_empty()), "nothing to read");
    }

    #[test]
    fn it_pulses_over_time() {
        let mut app = Harness::rx(300.0, 100.0, |_| row().child(skeleton().id(Ids::A).w(px(120.0))).into());
        let first = app.computed_style(Ids::A).opacity;
        app.advance(1000.0);
        let half = app.computed_style(Ids::A).opacity;
        assert!((first - half).abs() > 0.2, "half a beat later it is fainter or stronger: {first} then {half}");
        assert!((0.5..=1.0).contains(&first) && (0.5..=1.0).contains(&half), "never gone");
    }
}

// ---------------------------------------------------------------- header

mod header {
    //! A bar with navigation before a centered title and actions after.
    use super::*;

    fn harness() -> (Harness, Rc<Cell<u32>>) {
        let backs = Rc::new(Cell::new(0));
        let b = backs.clone();
        let app = Harness::rx(400.0, 120.0, move |_| {
            div().w(px(400.0)).id(Ids::A).child(Header::new()
                .start(Button::new(Text::untranslated("Back")).ghost().on_click(move |_| b.set(b.get() + 1)))
                .title(Text::untranslated("Inbox"))
                .end(Button::new(Text::untranslated("Edit")).ghost()))
                .into()
        });
        (app, backs)
    }

    #[test]
    fn start_title_and_end_read_in_order_and_the_title_is_a_heading() {
        let (app, _) = harness();
        let (back, title, edit) = (app.bounds("Back"), app.bounds("Inbox"), app.bounds("Edit"));
        assert!(back.x < title.x && title.x < edit.x, "start, title, end");
        let middle = title.x + title.width / 2.0;
        assert!((middle - 200.0).abs() < 1.0, "the title is centered: {middle}");
        assert!(app.accessibility().iter().any(|n| matches!(n.role, Role::Heading(_)) && n.name == "Inbox"));
    }

    #[test]
    fn its_buttons_work() {
        let (mut app, backs) = harness();
        app.click("Back");
        assert_eq!(backs.get(), 1);
    }
}

// ---------------------------------------------------------------- menu bar

mod menu_bar {
    //! A row of menus, as at the top of a desktop window.
    use super::*;

    fn harness() -> (Harness, Rc<std::cell::RefCell<Vec<&'static str>>>) {
        let chosen = Rc::new(std::cell::RefCell::new(Vec::new()));
        let c = chosen.clone();
        let app = Harness::rx(400.0, 300.0, move |_| {
            let item = move |label: &'static str| { let c = c.clone(); MenuItem::new(Text::untranslated(label)).on_click(move |_| c.borrow_mut().push(label)) };
            let item2 = item.clone();
            MenuBar::new().id(Ids::A)
                .menu(Text::untranslated("File"), move |m| m.entry(item("New")).entry(item("Open")))
                .menu(Text::untranslated("Edit"), move |m| m.entry(item2("Undo")).entry(item2("Redo")))
                .into()
        });
        (app, chosen)
    }

    #[test]
    fn a_title_opens_its_menu_and_an_item_runs() {
        let (mut app, chosen) = harness();
        assert!(!app.exists("Open"));
        app.click("File");
        assert!(app.exists("Open"));
        assert!(app.accessibility().iter().any(|n| n.role == Role::MenuBar), "a menubar to assistive technology");
        app.click("Open");
        assert_eq!(*chosen.borrow(), ["Open"]);
        assert!(!app.exists("New"), "choosing closes it");
    }

    #[test]
    fn the_arrows_move_between_menus_and_escape_closes() {
        let (mut app, chosen) = harness();
        app.click("File");
        app.press(Key::Right);
        assert!(app.exists("Redo") && !app.exists("New"), "the next menu opens in its place");
        app.press(Key::Left);
        assert!(app.exists("New") && !app.exists("Redo"));
        app.press(Key::Escape);
        assert!(!app.exists("New"));
        assert!(chosen.borrow().is_empty());
    }
}

// ---------------------------------------------------------------- alert dialog

mod alert_dialog {
    //! A question that needs an answer before anything else.
    use super::*;
    use craft_ui::script::Check;

    fn harness(danger: bool) -> (Harness, Rc<Cell<Option<bool>>>) {
        let answer = Rc::new(Cell::new(None));
        let (ok, no) = (answer.clone(), answer.clone());
        let app = Harness::rx(600.0, 400.0, move |cx| {
            let open = cx.input(true);
            let a = AlertDialog::new(open).id(Ids::A).title(Text::untranslated("Delete it?")).ok_text(Text::untranslated("Delete"))
                .on_ok(move |_| ok.set(Some(true))).on_cancel(move |_| no.set(Some(false)));
            if danger { a.danger().into() } else { a.into() }
        });
        (app, answer)
    }

    #[test]
    fn ok_and_cancel_answer_it() {
        let (mut app, answer) = harness(false);
        assert_eq!(node(&app, Role::AlertDialog).name, "Delete it?");
        app.click("Cancel");
        assert_eq!(answer.get(), Some(false));
        app.advance(500.0);
        assert!(!app.exists("Delete it?"));
        let (mut app, answer) = harness(false);
        app.click("Delete");
        assert_eq!(answer.get(), Some(true));
    }

    #[test]
    fn under_a_subtree_theme_its_colors_are_that_themes() {
        let app = Harness::rx(600.0, 400.0, |cx| {
            let open = cx.input(true);
            env::provide(env::Theme, Theme::dark().into(), move |_| AlertDialog::new(open).title(Text::untranslated("Delete it?")).ok_text(Text::untranslated("Delete")).danger())
        });
        assert_eq!(app.theme_at("@Delete").color(ColorToken::Danger), Theme::dark().color(ColorToken::Danger), "the dialog's theme, through its portal");
        Check::painted("@Delete", ColorToken::Danger).holds(&app).unwrap();
    }

    #[test]
    fn a_dangerous_one_draws_its_ok_in_the_danger_color() {
        let (app, _) = harness(true);
        Check::painted("@Delete", ColorToken::Danger).holds(&app).unwrap();
        Check::unpainted("@Cancel", ColorToken::Danger).holds(&app).unwrap();
        let (app, _) = harness(false);
        Check::unpainted("@Delete", ColorToken::Danger).holds(&app).unwrap();
    }
}

// ---------------------------------------------------------------- script checks of appearance

mod appearance_checks {
    //! The script checks of how a part looks and where it is: by color
    //! token, icon count and side of the window.
    use super::*;
    use craft_ui::components::Notification;
    use craft_ui::script::{Check, Side};

    fn toasts_at(position: ToastPosition) -> Harness {
        let mut app = Harness::rx(800.0, 600.0, move |cx| {
            let toasts = Toasts::new(cx);
            column().p_4()
                .child(Button::new(Text::untranslated("Save")).on_click(move |cx| { toasts.push(cx, Notification::success(Text::untranslated("Saved."))); }))
                .child(toaster_at(toasts, position))
                .into()
        });
        app.click("Save");
        app.advance(500.0);
        app
    }

    #[test]
    fn a_toast_is_targeted_by_its_id_and_placed_toward_its_corner() {
        let app = toasts_at(ToastPosition::TopLeft);
        let toast = "#Part::Toaster / ToastId::Auto(1)";
        assert!(app.exists(toast), "{:?}", app.accessibility().iter().filter_map(|n| n.key()).collect::<Vec<_>>());
        Check::near(toast, Side::Top).holds(&app).unwrap();
        Check::near(toast, Side::Left).holds(&app).unwrap();
        assert!(Check::near(toast, Side::Right).holds(&app).is_err());
        assert!(Check::near(toast, Side::Middle).holds(&app).is_err());
        let app = toasts_at(ToastPosition::BottomRight);
        Check::near(toast, Side::Bottom).holds(&app).unwrap();
        Check::near(toast, Side::Right).holds(&app).unwrap();
    }

    #[test]
    fn colors_and_icons_are_read_from_what_the_part_draws() {
        let app = toasts_at(ToastPosition::TopLeft);
        let toast = "#Part::Toaster / ToastId::Auto(1)";
        Check::painted(toast, ColorToken::Success).holds(&app).unwrap();
        let err = Check::painted(toast, ColorToken::Danger).holds(&app).unwrap_err();
        assert!(err.contains("success"), "a miss names the tokens it does draw: {err}");
        Check::unpainted(toast, ColorToken::Danger).holds(&app).unwrap();
        assert!(Check::icons(toast, 0).holds(&app).is_err(), "its kind's icon");
    }

    #[test]
    fn a_dialog_in_the_middle_reads_as_the_middle() {
        let app = Harness::rx(800.0, 600.0, |cx| {
            let open = cx.input(true);
            Dialog::new(open).title(Text::untranslated("Profile")).centered().into()
        });
        Check::near("@Profile", Side::Middle).holds(&app).unwrap();
        assert!(Check::near("@Profile", Side::Left).holds(&app).is_err(), "neither side");
    }
}

mod diff_view {
    //! The diff view (`DiffView`, on craft_diff): its rows, folds, roles
    //! and keys, and what an edit of the after text runs again.
    use super::*;
    use craft_ui::highlight::Language;

    /// `n` numbered lines of Rust, line `i` saying `i`.
    fn source(n: usize) -> String {
        (0..n).map(|i| format!("    let v{i} = {i};\n")).collect()
    }

    /// `text` with line `at` (from 0) replaced by `with`.
    fn replace_line(text: &str, at: usize, with: &str) -> String {
        text.lines().enumerate().map(|(i, l)| if i == at { format!("{with}\n") } else { format!("{l}\n") }).collect()
    }

    /// A diff of `before` and `after`, with buttons that write `edits` to
    /// the after text in turn, and the count of its rows' code runs.
    fn diff(before: String, after: String, edits: Vec<String>, build: impl for<'b> Fn(DiffView<'b>) -> DiffView<'b> + 'static) -> (Rc<Cell<usize>>, Harness) {
        let runs = Rc::new(Cell::new(0usize));
        let counted = runs.clone();
        let app = Harness::rx(900.0, 700.0, move |cx| {
            let (b, a) = (cx.input(before.clone()), cx.input(after.clone()));
            let next = cx.input(0usize);
            let edits = edits.clone();
            column()
                .child(Button::new(Text::untranslated("Edit")).id(Ids::D).on_click(move |cx| {
                    if let Some(e) = edits.get(cx[next]) { cx[a] = e.clone(); cx[next] += 1; }
                }))
                .child(build(DiffView::new(b, a).count_runs(counted.clone()).rows(30)))
                .into()
        });
        (runs, app)
    }

    /// The rows and their parts are a table: a row per line, the numbers
    /// row headers, a changed line's code an insertion or a deletion.
    #[test]
    fn rows_are_a_table_with_line_numbers_as_row_headers() {
        let before = source(40);
        let after = replace_line(&before, 20, "    let v20 = 2000;");
        let (_, app) = diff(before, after, vec![], |d| d);
        assert_eq!(node(&app, Role::Table).name, "Changes");
        assert!(nodes(&app, Role::RowHeader).iter().any(|n| n.name == "21"), "line 21 numbered: {:?}", nodes(&app, Role::RowHeader).iter().map(|n| n.name.clone()).collect::<Vec<_>>());
        assert!(app.texts().iter().any(|t| t.starts_with("+ ") && t.contains("let v20 = 2000;")), "{:?}", app.texts());
        assert_eq!(node(&app, Role::Insertion).description, "added");
        assert_eq!(node(&app, Role::Deletion).description, "deleted");
        // Three lines of context each way, the rest folded.
        assert!(app.exists("Show 17 unchanged lines"), "{:?}", app.texts());
        assert!(app.exists("Show 16 unchanged lines"));
        assert!(app.exists("Changes: 1"));
    }

    /// A fold opens to the lines it hid.
    #[test]
    fn a_fold_opens() {
        let before = source(40);
        let after = replace_line(&before, 20, "    let v20 = 2000;");
        let (_, mut app) = diff(before, after, vec![], |d| d);
        assert!(!app.texts().iter().any(|t| t.contains("let v2 = 2;")));
        app.click("Show 17 unchanged lines");
        assert!(!app.exists("Show 17 unchanged lines"));
        assert!(app.texts().iter().any(|t| t.contains("let v2 = 2;")), "{:?}", app.texts());
    }

    /// An edit of one line runs again its rows alone, not the shown file.
    #[test]
    fn an_edit_of_one_line_runs_only_its_rows_again() {
        let mut before = String::new();
        for i in 0..200 { before += &format!("fn f{i}() -> u32 {{ {i} }}\n"); }
        // Changes every ten lines: many rows shown.
        let mut after = before.clone();
        for i in (5..200).step_by(10) { after = replace_line(&after, i, &format!("fn f{i}() -> u32 {{ {i} + 1 }}")); }
        let edited = replace_line(&after, 25, "fn f25() -> u32 { 25 + 2 }");
        let again = replace_line(&edited, 25, "fn f25() -> u32 { 25 + 3 }");
        let (runs, mut app) = diff(before, after, vec![edited, again], |d| d.language(Language::Rust));
        let shown = nodes(&app, Role::Row).len();
        assert!(shown > 20, "{shown} rows shown");
        let lines = nodes(&app, Role::RowHeader).len() / 2;
        let first = runs.get();
        assert!(first >= lines && lines > 20, "every line's code ran once: {first} for {lines}");
        runs.set(0);
        app.click(Ids::D);
        assert!(app.texts().iter().any(|t| t.contains("25 + 2")), "{:?}", app.texts());
        assert!(runs.get() <= 3, "{} rows' code ran again for a one-line edit", runs.get());
        runs.set(0);
        app.click(Ids::D);
        assert!(app.texts().iter().any(|t| t.contains("25 + 3")));
        assert!(runs.get() <= 3, "{} rows' code ran again", runs.get());
    }

    /// Side by side, a changed line is across from what it became: one
    /// row fewer than unified.
    #[test]
    fn side_by_side_pairs_a_line_with_what_it_became() {
        let before = source(10);
        let after = replace_line(&before, 4, "    let v4 = 400;");
        let (_, unified) = diff(before.clone(), after.clone(), vec![], |d| d);
        let (_, app) = diff(before, after, vec![], |d| d.mode(Binding::Own(DiffMode::SideBySide)));
        assert_eq!(nodes(&app, Role::Row).len() + 1, nodes(&unified, Role::Row).len());
        assert!(app.exists("Before") && app.exists("After"));
        assert_eq!(nodes(&app, Role::Insertion).len(), 1);
        assert_eq!(nodes(&app, Role::Deletion).len(), 1);
    }

    /// The layout bound to the app's input: switching it builds the rows
    /// again in the other layout.
    #[test]
    fn switching_the_layout_builds_the_rows_again() {
        let before = source(10);
        let after = replace_line(&before, 4, "    let v4 = 400;");
        let mut app = Harness::rx(900.0, 700.0, move |cx| {
            let (b, a) = (cx.input(before.clone()), cx.input(after.clone()));
            let mode = cx.input(DiffMode::Unified);
            column()
                .child(Button::new(Text::untranslated("Wide")).id(Ids::D).on_click(move |cx| cx[mode] = DiffMode::SideBySide))
                .child(DiffView::new(b, a).mode(mode))
                .into()
        });
        let unified = nodes(&app, Role::Row).len();
        app.click(Ids::D);
        assert_eq!(nodes(&app, Role::Row).len() + 1, unified, "the changed line and what it became in one row");
        assert!(app.exists("Before"));
        // The header and two folds have no numbers.
        assert_eq!(nodes(&app, Role::RowHeader).len(), 2 * (nodes(&app, Role::Row).len() - 3), "every line row numbered on both sides");
    }

    /// `n` and F7 go to the next change, `p` and Shift+F7 back; the status
    /// line says which.
    #[test]
    fn keys_go_from_change_to_change() {
        let before = source(120);
        let mut after = replace_line(&before, 10, "    let v10 = 1;");
        after = replace_line(&after, 60, "    let v60 = 1;");
        after = replace_line(&after, 110, "    let v110 = 1;");
        let (_, mut app) = diff(before, after, vec![], |d| d.rows(8));
        assert!(app.exists("Changes: 3"));
        app.focus("@Changes");
        app.press(Key::Char('n'));
        assert!(app.exists("Change 1 of 3"));
        app.press(Key::F(7)).press(Key::F(7));
        assert!(app.exists("Change 3 of 3"));
        assert!(app.texts().iter().any(|t| t.contains("let v110 = 1;")), "the last change scrolled into view");
        app.press_with(Key::F(7), Modifiers { shift: true, ..Modifiers::default() });
        assert!(app.exists("Change 2 of 3"));
        app.press(Key::Char('p'));
        assert!(app.exists("Change 1 of 3"));
    }

    /// Live: the after text in an editor, the diff following what is typed.
    /// The caret is where the text laid out after the edit puts it.
    #[test]
    fn the_caret_follows_live_typing() {
        let before = String::from("{\n  \"a\": 1,\n  \"b\": 2\n}\n");
        let (_, mut app) = diff(before.clone(), before, vec![], |d| d.live(true).language(Language::Json).structural(true));
        app.click("@After");
        app.press_with(Key::Home, Modifiers { control: true, ..Modifiers::default() });
        app.press(Key::Down).press(Key::End).press(Key::Left);
        app.type_text("0");
        let typed = craft_ui::editing::ime_rect().expect("a caret");
        app.press(Key::Left).press(Key::Right);
        assert_eq!(craft_ui::editing::ime_rect().expect("a caret"), typed);
    }

    #[test]
    fn live_typing_diffs_again() {
        let before = String::from("{\n  \"a\": 1,\n  \"b\": 2\n}\n");
        let (_, mut app) = diff(before.clone(), before, vec![], |d| d.live(true).language(Language::Json).structural(true));
        assert!(app.exists("No changes"), "{:?}", app.texts());
        app.click("@After");
        app.press_with(Key::Home, Modifiers { control: true, ..Modifiers::default() });
        app.press(Key::Down).press(Key::End).press(Key::Left);
        app.type_text("0");
        assert!(app.exists("Changes: 1"), "{:?}", app.texts());
        assert!(app.texts().iter().any(|t| t.starts_with("+ ") && t.contains("\"a\": 10,")), "{:?}", app.texts());
        assert_eq!(node(&app, Role::Insertion).description, "added");
    }
}

mod landmarks {
    //! F6 between landmarks (`craft_ui::focus::landmark`).
    use super::*;
    use craft_ui::events::Modifiers;

    fn app() -> Harness {
        Harness::rx(400.0, 300.0, |_| column()
            .child(div().role(Role::Navigation).aria_label(Text::untranslated("Site")).child(Button::new(Text::untranslated("Home")).id(Ids::A)))
            .child(div().role(Role::Main).aria_label(Text::untranslated("Content"))
                .child(Button::new(Text::untranslated("Save")).id(Ids::Save))
                .child(div().role(Role::Region).aria_label(Text::untranslated("Details")).child(Button::new(Text::untranslated("More")).id(Ids::More))))
            .into())
    }

    #[test]
    fn f6_goes_round_the_landmarks_and_shift_f6_back() {
        let mut app = app();
        app.press(Key::F(6));
        assert!(app.is_focused("@Site"));
        app.press(Key::F(6));
        assert!(app.is_focused("@Content"));
        app.press(Key::F(6));
        assert!(app.is_focused("@Details"));
        app.press(Key::F(6));
        assert!(app.is_focused("@Site"), "it wraps");
        app.press_with(Key::F(6), Modifiers { shift: true, ..Modifiers::default() });
        assert!(app.is_focused("@Details"), "Shift+F6 wraps back");
    }

    #[test]
    fn f6_returns_to_the_element_last_focused_in_a_landmark() {
        let mut app = app();
        app.click(Ids::Save);
        app.press(Key::F(6));
        assert!(app.is_focused("@Details"));
        app.press_with(Key::F(6), Modifiers { shift: true, ..Modifiers::default() });
        assert!(app.is_focused(Ids::Save), "back to Save, not the landmark");
        app.press_with(Key::F(6), Modifiers { alt: true, ..Modifiers::default() });
        assert!(app.is_focused(Ids::Save), "Alt+F6: into main, where focus was");
    }
}

mod drop_zone {
    use super::*;
    use craft_ui::rx::collection::DropOperation;

    #[test]
    fn tab_to_the_named_target_and_paste_a_copy() {
        let received = counter();
        let count = received.clone();
        let mut web = craft_ui::web::WebApp::rx(420.0, 280.0, move |_| {
            column()
                .child(Button::new(Text::untranslated("Before")).id(Ids::Before))
                .child(DropZone::new(Text::untranslated("Drop notes here"))
                    .accessibility_label(Text::untranslated("Import notes"))
                    .on_drop(move |_, event| {
                        assert_eq!(event.operation, DropOperation::Copy);
                        assert!(!event.internal);
                        assert_eq!(event.items.texts, ["Café\n東京"]);
                        bump(&count);
                    }))
                .into()
        });
        web.frame(0.0);
        let app = web.harness();
        assert!(app.exists("Drop notes here"));
        app.click(Ids::Before).press(Key::Tab);
        assert!(app.is_focused(Role::Button.labeled("Import notes")));
        web.paste("");
        web.paste("Café\n東京");
        web.frame(16.0);
        assert_eq!(received.get(), 1);
    }

    #[test]
    fn disabled_by_skips_the_target_and_preserves_child_focus() {
        let mut app = Harness::rx(420.0, 280.0, |cx| {
            let blocked = cx.input(false);
            column()
                .child(Button::new(Text::untranslated("Toggle access")).id(Ids::Before)
                    .on_click(move |cx| cx[blocked] = !cx[blocked]))
                .child(DropZone::new(Text::untranslated("Drop notes here"))
                    .disabled_by(blocked)
                    .child(Button::new(Text::untranslated("Use sample")).id(Ids::After)))
                .into()
        });
        app.click(Ids::Before).press(Key::Tab);
        assert!(app.is_focused(Ids::After));
        app.click(Ids::Before).press(Key::Tab);
        assert!(app.is_focused(Role::Button.labeled("Drop notes here")));
        app.press(Key::Tab);
        assert!(app.is_focused(Ids::After));
    }
}

mod focus_group {
    //! A focus manager's moves (`craft_ui::focus::next` and the rest).
    use super::*;
    use craft_ui::focus::{self, Move};

    fn app() -> Harness {
        Harness::rx(400.0, 300.0, |_| column().focus_group()
            .child(Button::new(Text::untranslated("One")).id(Ids::First))
            .child(Button::new(Text::untranslated("Two")).id(Ids::Second).disabled(|_| true))
            .child(Button::new(Text::untranslated("Three")).id(Ids::Third))
            .into())
    }

    const PLAIN: Move<'static> = Move { wrap: false, tabbable: false, accept: None };

    #[test]
    fn next_and_previous_pass_what_takes_no_focus() {
        let mut app = app();
        app.click(Ids::First);
        assert!(focus::next(PLAIN));
        assert!(app.is_focused(Ids::Third), "past the disabled Two");
        assert!(!focus::next(PLAIN), "nothing after the last");
        assert!(focus::next(Move { wrap: true, ..PLAIN }));
        assert!(app.is_focused(Ids::First), "round to the first");
        assert!(focus::last(PLAIN));
        assert!(app.is_focused(Ids::Third));
        assert!(focus::previous(PLAIN));
        assert!(app.is_focused(Ids::First));
    }
}
