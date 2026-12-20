//! The accessibility tree assistive technology sees through the web host.

use craft_ui::a11y::Role;
use craft_ui::components::IconName;
use craft_ui::rx::components::{Button, Link, Popover};
use craft_ui::prelude::*;
use craft_ui::rx;
use craft_ui::web::WebApp;

/// The ids this file names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[allow(dead_code)]
enum Ids {
    Docs,
    Prev,
    Del,
    Menu,
    Open,
    After,
    Save,
    Close,
    Elsewhere,
    ValueSlider,
}

impl Names<kind::Id> for Ids {}


#[test]
fn the_tree_names_roles_and_follows_focus() {
    let mut web = WebApp::rx(400.0, 300.0, |cx| {
        let count = cx.input(0);
        let (help, extra_help) = (cx.node_ref(), cx.node_ref());
        let single = cx.input([50.0]);
        let pair = cx.input([50.0, 70.0]);
        let booking_name = cx.node_ref();
        let booking_details = cx.node_ref();
        let booking = cx.input(None::<craft_ui::intl::Date>);
        column()
            .child(column().role(Role::Heading(1)).child(Text::untranslated("Settings")))
            .child(show(move |cx| cx[count] == 0).then_element(move |_| column().role(Role::Text).node_ref(help).child(Text::untranslated("Plain words"))))
            .child(show(move |cx| cx[count] == 0).then_element(move |_| column().role(Role::Text).node_ref(extra_help).child(Text::untranslated("More help"))))
            .child(rx::button().id(Ids::Save).w_16().h_8().aria_description(Text::untranslated("Save changes"))
                .aria_described_by_ref(help).aria_also_described_by_ref(extra_help).aria_details_ref(booking_details)
                .on(Click, move |cx, _| cx[count] += 1).child(Text::untranslated("Save")))
            .child(rx::button().id(Ids::Close).size_8().aria_label(Text::untranslated("Close")).child(Text::untranslated("×")))
            .child(rx::div().role(Role::Image).size_6().aria_label(Text::untranslated("vibrant red")).aria_labelled_by_ref_with_own(help))
            .child(show(move |cx| cx[count] == 0).then_element(move |_| column().role(Role::Text).node_ref(booking_name)
                .child(Text::untranslated("Booking schedule"))))
            .child(show(move |cx| cx[count] == 0).then_element(move |_| column().role(Role::Group).node_ref(booking_details)
                .aria_label(Text::untranslated("Booking guidelines"))
                .child(rx::div().role(Role::Heading(2)).child(Text::untranslated("Allow 24 hours")))))
            .child(rx::components::Calendar::new(booking).label(Text::untranslated("Appointment date"))
                .description(Text::untranslated("Pick an appointment")).labelled_by_ref(booking_name)
                .described_by_ref(help).details_ref(booking_details))
            .child(rx::components::RangeSlider::new(single, [Text::untranslated("Visible minimum")])
                .label(Text::untranslated("Visible range")).label_thumbs_by_group().visible_thumb_labels())
            .child(rx::components::RangeSlider::new(pair, [Text::untranslated("Low"), Text::untranslated("High")])
                .label(Text::untranslated("Explicit range")).label_thumbs_by_group())
            .child(column().id(Ids::Docs).child(Link::new(Text::untranslated("Docs")).href(craft_ui::url::Url::from_static("https://example.com"))))
            .child(text(move |cx| Text::data(format!("saved {}", cx[count]))))
            // A region away from the origin, a button in it: the mirror
            // nests the button's element in the region's.
            .child(column().role(Role::Region).aria_label(Text::untranslated("Panel")).p_4().child(rx::button().w_16().h_8().child(Text::untranslated("Inner"))))
            .into()
    });
    web.frame(0.0);
    let tree = web.harness().accessibility();
    let find = |role: Role, name: &str| tree.iter().find(|n| n.role == role && n.name == name).unwrap_or_else(|| panic!("no {role:?} {name:?} in {tree:#?}")).clone();
    find(Role::Heading(1), "Settings");
    let help = find(Role::Text, "Plain words");
    let extra_help = find(Role::Text, "More help");
    let save = find(Role::Button, "Save");
    assert_eq!(save.described_by, Some(help.id));
    assert_eq!(save.also_described_by, Some(extra_help.id));
    assert_eq!(save.description, "Plain words More help");
    let swatch = find(Role::Image, "vibrant red Plain words");
    assert_eq!(swatch.labelled_by, Some(help.id));
    assert_eq!(swatch.own_label.as_deref(), Some("vibrant red"));
    let booking_name = find(Role::Text, "Booking schedule");
    let booking_details = find(Role::Group, "Booking guidelines");
    let calendar = find(Role::Application, "Appointment date Booking schedule");
    assert_eq!(calendar.own_label.as_deref(), Some("Appointment date"));
    assert_eq!(calendar.labelled_by, Some(booking_name.id));
    assert_eq!(calendar.described_by, Some(help.id));
    assert_eq!(calendar.description, "Plain words");
    assert_eq!(calendar.details, Some(booking_details.id));
    assert_eq!(save.details, Some(booking_details.id));
    let caption = find(Role::Text, "Visible minimum");
    let visible_group = find(Role::Group, "Visible range");
    let visible_thumb = find(Role::Slider, "Visible minimum Visible range");
    assert_eq!(visible_thumb.labelled_by, Some(caption.id));
    assert_eq!(visible_thumb.also_labelled_by, Some(visible_group.id));
    assert_eq!(visible_thumb.own_label, None);
    let explicit_group = find(Role::Group, "Explicit range");
    let explicit_thumb = find(Role::Slider, "Low Explicit range");
    assert_eq!(explicit_thumb.labelled_by, Some(explicit_group.id));
    assert_eq!(explicit_thumb.own_label.as_deref(), Some("Low"));
    find(Role::Button, "Close");
    let docs = find(Role::Link, "Docs");
    assert_eq!(docs.href.as_deref(), Some("https://example.com"));
    assert!(save.focusable && !save.focused && save.bounds.width > 0.0);
    assert!(!tree.iter().any(|n| n.role == Role::Text && n.name == "Save"), "a button's text is its name, not a separate node");
    let json = web.accessibility_json();
    assert!(json.contains("\"role\":\"heading\",\"level\":1") && json.contains("\"name\":\"Close\""), "{json}");
    // The JS mirror builds the DOM a screen reader reads from it.
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("a11y-tree.json");
    let update = craft_ui::a11y::Retained::new().update(tree.clone());
    #[cfg(feature = "accesskit")]
    {
        let native = craft_ui::a11y::to_accesskit(&update, 1.0, true);
        let native_save = &native.nodes.iter().find(|(id, _)| id.0 == save.id).unwrap().1;
        assert_eq!(native_save.described_by().iter().map(|id| id.0).collect::<Vec<_>>(), vec![help.id, extra_help.id]);
        assert_eq!(native_save.details().first().map(|id| id.0), Some(booking_details.id));
        let image = &native.nodes.iter().find(|(id, _)| id.0 == swatch.id).unwrap().1;
        assert_eq!(image.label(), Some("vibrant red Plain words"));
        assert_eq!(image.labelled_by().first().map(|id| id.0), Some(help.id));
        let calendar = &native.nodes.iter().find(|(id, _)| id.0 == calendar.id).unwrap().1;
        assert_eq!(calendar.details().first().map(|id| id.0), Some(booking_details.id));
        assert_eq!(calendar.described_by().first().map(|id| id.0), Some(help.id));
        let native_thumb = &native.nodes.iter().find(|(id, _)| id.0 == visible_thumb.id).unwrap().1;
        assert_eq!(native_thumb.label().unwrap(), "Visible minimum Visible range");
        assert_eq!(native_thumb.labelled_by().iter().map(|id| id.0).collect::<Vec<_>>(), vec![caption.id, visible_group.id]);
    }
    std::fs::write(&path, format!("{{\"tree\":{json},\"update\":{}}}", update.to_json())).unwrap();
    let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/a11y_dom.mjs");
    match std::process::Command::new("node").arg(&script).arg(&path).output() {
        Ok(out) => assert!(out.status.success(), "{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)),
        Err(error) => eprintln!("skipping the JS mirror check: no node ({error})"),
    }

    // Assistive technology activates and focuses through the tree.
    web.a11y_action(save.id, 0);
    assert!(web.harness().accessibility().iter().any(|n| n.role == Role::Text && n.name == "saved 1"));
    let save_without_help = web.harness().accessibility().into_iter().find(|n| n.id == save.id).unwrap();
    assert_eq!(save_without_help.described_by, None);
    assert_eq!(save_without_help.also_described_by, None);
    assert_eq!(save_without_help.details, None);
    assert_eq!(save_without_help.description, "Save changes");
    let swatch_without_help = web.harness().accessibility().into_iter().find(|n| n.id == swatch.id).unwrap();
    assert_eq!(swatch_without_help.name, "vibrant red");
    assert_eq!(swatch_without_help.labelled_by, None);
    assert_eq!(swatch_without_help.own_label, None);
    let calendar_without_sources = web.harness().accessibility().into_iter().find(|n| n.id == calendar.id).unwrap();
    assert_eq!(calendar_without_sources.name, "Appointment date");
    assert_eq!(calendar_without_sources.description, "Pick an appointment");
    assert_eq!(calendar_without_sources.labelled_by, None);
    assert_eq!(calendar_without_sources.described_by, None);
    assert_eq!(calendar_without_sources.details, None);
    web.a11y_action(save.id, 1);
    assert!(web.harness().accessibility().iter().any(|n| n.id == save.id && n.focused));
}

#[test]
fn slider_value_text_and_thumb_position_follow_the_same_normalized_value() {
    use craft_ui::render::PaintOp;
    let host = HostCell::new(50.0);
    let from_host = host.clone();
    let mut app = Harness::rx(400.0, 180.0, move |cx| {
        let value = cx.input(from_host.peek());
        cx.effect(move |cx| from_host.get(cx), move |cx, price| cx[value] = price);
        rx::components::Slider::new(value).range(10.0, 200.0).step(10.0).w(px(240.0))
            .id(Ids::ValueSlider).label(Text::untranslated("Price"))
            .format_value(|value| Text::data(format!("${value:.2}"))).into()
    });
    let check = |app: &Harness, value: f32| {
        let slider = app.accessibility().into_iter().find(|n| n.role == Role::Slider).unwrap();
        assert_eq!(slider.value, Some([value, 10.0, 200.0]));
        assert_eq!(slider.value_text, Some(format!("${value:.2}")));
        let track = app.bounds(Ids::ValueSlider);
        let thumb = app.paint_of(Ids::ValueSlider).ops.into_iter().find_map(|op| match op {
            PaintOp::Quad { border, background: Some(_), bounds, .. } if border == [2.0; 4] => Some(bounds),
            _ => None,
        }).expect("the slider draws a bordered thumb");
        let expected = track.x + track.width * (value - 10.0) / 190.0;
        assert!((thumb.center().0 - expected).abs() <= 1.0, "thumb {thumb:?}, expected center {expected}");
    };
    check(&app, 50.0);
    for (requested, shown) in [(100.0, 100.0), (500.0, 200.0), (0.0, 10.0), (7.0, 10.0)] {
        host.set(requested);
        app.advance(0.0);
        check(&app, shown);
    }
    let track = app.bounds(Ids::ValueSlider);
    app.click((track.x + track.width * 0.13, track.center().1));
    check(&app, 30.0);
}

#[test]
fn a_linked_number_field_uses_the_slider_caption_and_keeps_other_fields_independent() {
    let mut app = Harness::rx(400.0, 240.0, |cx| {
        let volume = cx.input(25.0);
        let independent = cx.input(5.0);
        let caption = cx.node_ref();
        column()
            .child(div().role(Role::Text).node_ref(caption).child(Text::untranslated("Volume")))
            .child(rx::components::Slider::new(volume).labelled_by_ref(caption).value_input())
            .child(rx::components::NumberInput::new(independent).fraction_digits(0).label(Text::untranslated("Example")))
            .into()
    });
    let nodes = app.accessibility();
    let caption = nodes.iter().find(|n| n.role == Role::Text && n.name == "Volume").unwrap().id;
    for role in [Role::Slider, Role::TextInput] {
        let named = nodes.iter().find(|n| n.role == role && n.name == "Volume").unwrap();
        assert_eq!(named.labelled_by, Some(caption));
    }
    let example = nodes.iter().find(|n| n.role == Role::TextInput && n.name == "Example").unwrap();
    assert_eq!(example.labelled_by, None);

    let read = |app: &Harness| app.accessibility().into_iter().find(|n| n.role == Role::Slider).unwrap().value;
    app.click(Role::TextInput.labeled("Example")).press(Key::End).press(Key::Backspace).type_text("9");
    assert_eq!(read(&app), Some([25.0, 0.0, 100.0]));
    app.click(Role::TextInput.labeled("Volume")).press(Key::End).press(Key::Backspace).press(Key::Backspace).type_text("40");
    assert_eq!(read(&app), Some([40.0, 0.0, 100.0]));
    assert_eq!(app.text(Role::TextInput.labeled("Example")), "9");
}

#[test]
fn a_linked_number_field_inherits_disabled_state_from_the_slider_or_thumb() {
    let (slider_disabled, thumb_disabled) = (HostCell::new(false), HostCell::new(true));
    let (slider, thumb) = (slider_disabled.clone(), thumb_disabled.clone());
    let mut app = Harness::rx(400.0, 240.0, move |cx| {
        let value = cx.input(25.0);
        rx::components::Slider::new(value).label(Text::untranslated("Volume")).value_input()
            .disabled(move |cx| slider.get(cx)).thumb_disabled(move |cx| thumb.get(cx)).into()
    });
    for (slider, thumb) in [(false, true), (true, true), (true, false), (false, false), (false, true)] {
        slider_disabled.set(slider);
        thumb_disabled.set(thumb);
        app.advance(0.0);
        let nodes = app.accessibility();
        for role in [Role::Slider, Role::TextInput] {
            assert_eq!(nodes.iter().find(|n| n.role == role).unwrap().disabled, slider || thumb);
        }
    }
}

#[test]
fn a_slider_press_writes_the_visible_step_to_an_unsnapped_binding() {
    let commits = std::rc::Rc::new(std::cell::Cell::new(0));
    let report = commits.clone();
    let mut app = Harness::rx(300.0, 120.0, move |cx| {
        let value = cx.input(40.0);
        column().child(rx::components::Slider::new(value).step(25.0)
            .label(Text::untranslated("Volume")).id(Ids::ValueSlider)
            .on_change_end(move |_, _| report.set(report.get() + 1)))
            .child(rx::text(move |cx| Text::data(format!("Value {}", cx[value]))))
            .into()
    });
    let slider_value = |app: &Harness| app.accessibility().into_iter().find(|node| node.role == Role::Slider).unwrap().value;
    assert_eq!(slider_value(&app), Some([50.0, 0.0, 100.0]));
    assert!(app.exists("Value 40"));

    app.click(Ids::ValueSlider);
    assert!(app.exists("Value 50"));
    assert_eq!(slider_value(&app), Some([50.0, 0.0, 100.0]));
    assert_eq!(commits.get(), 0);

    app.press(Key::Right);
    assert!(app.exists("Value 75"));
    assert_eq!(slider_value(&app), Some([75.0, 0.0, 100.0]));
    assert_eq!(commits.get(), 1);
}

#[test]
fn a_clean_percentage_field_keeps_the_slider_full_precision() {
    let requested = HostCell::new(0.125);
    let from_host = requested.clone();
    let commits = std::rc::Rc::new(std::cell::Cell::new(0));
    let report = commits.clone();
    let mut app = Harness::rx(400.0, 240.0, move |cx| {
        let value = cx.input(from_host.peek());
        cx.effect(move |cx| from_host.get(cx), move |cx, next| cx[value] = next);
        rx::components::Slider::new(value).range(0.0, 1.0).step(0.0).label(Text::untranslated("Opacity"))
            .percentage_value_input().on_change_end(move |_, _| report.set(report.get() + 1)).into()
    });
    let field = Role::TextInput.labeled("Opacity");
    let slider_value = |app: &Harness| app.accessibility().iter().find(|n| n.role == Role::Slider).unwrap().value;
    assert_eq!(app.text(field), "12%");
    app.click(field).press(Key::Enter);
    assert_eq!(slider_value(&app), Some([0.125, 0.0, 1.0]));
    assert_eq!(commits.get(), 0);
    requested.set(0.375);
    app.advance(0.0);
    assert_eq!(app.text(field), "38%");
    app.press(Key::Tab);
    assert_eq!(slider_value(&app), Some([0.375, 0.0, 1.0]));
    assert_eq!(commits.get(), 0);
}

#[test]
fn hidden_elements_are_not_exposed() {
    let shown = HostCell::new(true);
    let s = shown.clone();
    let app = Harness::rx(200.0, 100.0, move |_| column().child(show(move |cx| s.get(cx)).then(|_| column().child(Text::untranslated("Secret")).into())).into());
    assert!(app.accessibility().iter().any(|n| n.name == "Secret"));
    shown.set(false);
    settle();
    assert!(!app.accessibility().iter().any(|n| n.name == "Secret"));
}

#[test]
fn icon_only_buttons_have_names() {
    let mut web = WebApp::rx(300.0, 200.0, |_| {
        column()
            .child(Button::new(Text::untranslated("")).id(Ids::Prev).icon(IconName::ChevronLeft))
            .child(Button::new(Text::untranslated("")).id(Ids::Del).icon(IconName::Close).tooltip(Text::untranslated("Remove item")))
            .into()
    });
    web.frame(0.0);
    let tree = web.harness().accessibility();
    let names: Vec<&str> = tree.iter().filter(|n| n.role == Role::Button).map(|n| n.name.as_str()).collect();
    assert!(names.contains(&"Chevron left"), "{names:?}");
    assert!(names.contains(&"Remove item"), "{names:?}");
}

/// A popover menu works from the keyboard alone: Tab reaches its trigger,
/// Enter opens it, Tab walks its items before leaving it, Enter chooses,
/// and focus returns to the trigger when it closes (as with Escape).
#[test]
fn a_popover_menu_works_from_the_keyboard() {
    let mut app = Harness::rx(400.0, 300.0, |cx| {
        let chosen = cx.input("nothing");
        let open = cx.input(false);
        row().items_center()
            .child(
                Popover::new().id(Ids::Menu).open(open).trigger(Button::new(Text::untranslated("Actions")).id(Ids::Open)).content(move |_| {
                    column()
                        .children(["Rename", "Delete"].into_iter().map(move |label| {
                            rx::button().child(Text::data(label)).on(Click, move |cx, _| {
                                cx[chosen] = label;
                                cx[open] = false;
                            })
                        }))
                        .into()
                }),
            )
            .child(Button::new(Text::untranslated("After")).id(Ids::After))
            .child(text(move |cx| Text::data(String::from(cx[chosen]))).id(Ids::Docs))
            .into()
    });
        let focused = |app: &Harness| app.accessibility().into_iter().find(|node| node.focused).map(|node| node.name);
        app.press(Key::Tab);
        assert_eq!(focused(&app).as_deref(), Some("Actions"));
        app.press(Key::Enter);
        assert!(app.exists("Rename"), "Enter opens the menu");
        // Screen readers read the open menu where it belongs: under its
        // trigger, before what follows it on the page.
        let names: Vec<String> = app.accessibility().into_iter().filter(|node| node.focusable).map(|node| node.name).collect();
        assert_eq!(names, ["Actions", "Rename", "Delete", "After"], "the reading order");
        app.press(Key::Tab);
        assert_eq!(focused(&app).as_deref(), Some("Rename"), "Tab goes into the open menu");
        app.press(Key::Tab);
        assert_eq!(focused(&app).as_deref(), Some("Delete"));
        app.press(Key::Enter);
        assert_eq!(app.text(Ids::Docs), "Delete", "Enter chooses the item");
        assert!(!app.exists("Rename"), "choosing closes the menu");
        assert_eq!(focused(&app).as_deref(), Some("Actions"), "focus returns to the trigger");
        app.press(Key::Space);
        assert!(app.exists("Rename"), "Space opens it too");
        app.press(Key::Tab);
        app.press(Key::Escape);
        assert!(!app.exists("Rename"), "Escape closes it");
        assert_eq!(focused(&app).as_deref(), Some("Actions"), "and focus returns");
        app.press(Key::Tab);
        assert_eq!(focused(&app).as_deref(), Some("After"), "with the menu closed, Tab moves on");
}

/// With the pointer: a press outside closes the menu, a press on its
/// trigger while it is open closes it without the same press reopening it,
/// and the next click opens it again.
#[test]
fn a_popover_menu_closes_on_outside_and_trigger_presses() {
    let mut app = Harness::rx(400.0, 300.0, |_| {
        // The menu opens below its trigger; the other box is clear of it.
        row().items_center()
            .justify_between()
            .child(Popover::new().id(Ids::Menu).trigger(Button::new(Text::untranslated("Actions")).id(Ids::Open)).content(|_| column().child(Text::untranslated("Rename")).into()))
            .child(column().id(Ids::Elsewhere).size_16())
            .into()
    });
    app.click(Ids::Open);
    assert!(app.exists("Rename"));
    app.click(Ids::Elsewhere);
    assert!(!app.exists("Rename"), "an outside press closes it");
    app.click(Ids::Open);
    assert!(app.exists("Rename"));
    app.click(Ids::Open);
    assert!(!app.exists("Rename"), "a press on the trigger closes it, and does not reopen it");
    app.click(Ids::Open);
    assert!(app.exists("Rename"), "the next click opens it");
}

/// The ids of the retained-update test.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Retain {
    Count,
    List,
    Toggle,
}

impl Names<kind::Id> for Retain {}

#[test]
fn retained_updates_send_only_what_changed() {
    use craft_ui::a11y::Retained;
    let mut web = WebApp::rx(400.0, 300.0, |cx| {
        let count = cx.input(0);
        let shown = cx.input(false);
        column()
            .child(rx::button().id(Retain::Count).w_16().h_8().on(Click, move |cx, _| cx[count] += 1).child(Text::untranslated("Add")))
            .child(rx::button().id(Retain::Toggle).w_16().h_8().on(Click, move |cx, _| cx[shown] = !cx[shown]).child(Text::untranslated("Toggle")))
            .child(text(move |cx| Text::data(format!("count {}", cx[count]))))
            .child(show(move |cx| cx[shown]).then(|_| column().role(Role::Region).aria_label(Text::untranslated("More")).child(Text::untranslated("Shown")).into()))
            .child(column().id(Retain::List).h(px(100.0)).overflow_y_scroll().children((0..20).map(|i| rx::button().h(px(20.0)).child(Text::data(format!("row {i}"))))))
            .into()
    });
    web.frame(0.0);
    let mut retained = Retained::new();
    // Each step: the update, the whole tree after it, and the update a new
    // mirror would get, for the JS check below.
    let mut steps = Vec::new();
    let mut step = |web: &mut WebApp, retained: &mut Retained| {
        let tree = web.harness().accessibility();
        let update = retained.update(tree.clone());
        let fresh = Retained::new().update(tree.clone());
        steps.push(format!("{{\"update\":{},\"tree\":{},\"fresh\":{}}}", update.to_json(), craft_ui::a11y::to_json(&tree), fresh.to_json()));
        (tree, update)
    };
    let (tree, first) = step(&mut web, &mut retained);
    assert_eq!(first.nodes.len(), tree.len(), "the first update carries the whole tree");
    assert!(first.root.as_ref().is_some_and(|root| !root.is_empty()));
    let (_, again) = step(&mut web, &mut retained);
    assert!(again.is_empty(), "nothing changed: {again:?}");

    // A click changes one text: only it is sent.
    let add = tree.iter().find(|n| n.name == "Add").unwrap().id;
    web.a11y_action(add, 0);
    web.frame(16.0);
    let (_, click) = step(&mut web, &mut retained);
    let names: Vec<_> = click.nodes.iter().map(|n| n.node.name.as_str()).collect();
    assert_eq!(names, ["count 1"], "{click:?}");

    // A scroll moves twenty rows on the canvas; the update is the scroll
    // container's offset alone.
    let list = tree.iter().find(|n| n.scroll.is_some()).unwrap().clone();
    web.wheel(list.bounds.x + 10.0, list.bounds.y + 10.0, 0.0, 30.0, Modifiers::default());
    web.frame(32.0);
    let (_, scroll) = step(&mut web, &mut retained);
    assert_eq!(scroll.nodes.len(), 1, "{scroll:?}");
    assert_eq!(scroll.nodes[0].node.id, list.id);
    assert!(scroll.nodes[0].node.scroll.is_some_and(|(_, y)| y > 0.0));

    // A region appears: it, its text and the new top-level order; then it
    // goes and is removed.
    let toggle = tree.iter().find(|n| n.name == "Toggle").unwrap().id;
    web.a11y_action(toggle, 0);
    web.frame(48.0);
    let (_, shown) = step(&mut web, &mut retained);
    assert!(shown.root.is_some() && shown.nodes.iter().any(|n| n.node.name == "More"), "{shown:?}");
    let region = shown.nodes.iter().find(|n| n.node.name == "More").unwrap().node.id;
    web.a11y_action(toggle, 0);
    web.frame(64.0);
    let (_, hidden) = step(&mut web, &mut retained);
    assert!(hidden.removed.contains(&region), "{hidden:?}");

    // Focus moves: the two nodes whose focus changed.
    web.a11y_action(add, 1);
    web.frame(80.0);
    let (_, focus) = step(&mut web, &mut retained);
    assert_eq!(focus.focus, Some(add));

    // The JS mirror applies the updates in turn and ends where a fresh
    // mirror of each tree would be.
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("a11y-updates.json");
    std::fs::write(&path, format!("[{}]", steps.join(","))).unwrap();
    let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/a11y_update.mjs");
    match std::process::Command::new("node").arg(&script).arg(&path).output() {
        Ok(out) => assert!(out.status.success(), "{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)),
        Err(error) => eprintln!("skipping the JS mirror check: no node ({error})"),
    }
}

/// Retained relations must name the exact mounted node, including when a
/// popup is reopened and receives a new id. The editable combobox itself
/// has focus and owns the highlighted option (not a surrounding wrapper).
#[test]
fn popup_relationships_survive_retained_updates() {
    use craft_ui::a11y::{Autocomplete, Retained};
    use craft_ui::rx::components::{Combobox, DropdownMenu};
    let mut web = WebApp::rx(420.0, 360.0, |cx| {
        let choice = cx.input(None::<String>);
        column()
            .child(DropdownMenu::new().trigger(Button::new(Text::untranslated("File")))
                .menu(|m| m.item(Text::untranslated("Rename"), |_| {})))
            .child(Combobox::new(choice).items(["Apple".to_string(), "Apricot".to_string()]).accessibility_label(Text::untranslated("Fruit")))
            .into()
    });
    let mut retained = Retained::new();
    let mut steps = Vec::new();
    let mut step = |web: &mut WebApp| {
        let tree = web.harness().accessibility();
        let update = retained.update(tree.clone());
        steps.push(format!("{{\"update\":{},\"tree\":{},\"fresh\":{}}}", update.to_json(), craft_ui::a11y::to_json(&tree), Retained::new().update(tree.clone()).to_json()));
        for n in &tree {
            for target in [n.controls, n.labelled_by, n.active_descendant].into_iter().flatten() {
                assert!(target != n.id && tree.iter().any(|t| t.id == target));
            }
        }
        (tree, update)
    };
    let node = |tree: &[craft_ui::a11y::A11yNode], role: Role| tree.iter().find(|n| n.role == role).unwrap().clone();
    web.frame(0.0);
    let (tree, _) = step(&mut web);
    let combo = node(&tree, Role::Combobox);
    assert!(combo.focusable && combo.autocomplete == Some(Autocomplete::List));
    let file = tree.iter().find(|n| n.name == "File" && n.role == Role::Button).unwrap().id;
    web.a11y_action(file, 0);
    web.frame(16.0);
    let (tree, _) = step(&mut web);
    let menu = node(&tree, Role::Menu);
    assert_eq!(menu.labelled_by, Some(file));
    assert_eq!(menu.name, "File");
    assert_eq!(tree.iter().find(|n| n.id == file).unwrap().controls, Some(menu.id));
    web.key_down(Key::Escape, Modifiers::default());
    web.frame(320.0);
    let (tree, _) = step(&mut web);
    assert_eq!(tree.iter().find(|n| n.id == file).unwrap().controls, None);
    web.a11y_action(combo.id, 1);
    web.key_down(Key::Down, Modifiers::default());
    web.frame(336.0);
    let (tree, _) = step(&mut web);
    let list = node(&tree, Role::Listbox);
    let field = node(&tree, Role::Combobox);
    assert!(field.focused);
    assert_eq!(field.controls, Some(list.id));
    let toggle = tree.iter().find(|n| n.name == "Show options").unwrap();
    assert_eq!(toggle.controls, Some(list.id));
    let active = field.active_descendant.expect("the field owns virtual focus");
    assert_eq!(tree.iter().find(|n| n.id == active).unwrap().name, "Apple");
    web.key_down(Key::Down, Modifiers::default());
    web.frame(352.0);
    let (tree, _) = step(&mut web);
    assert_ne!(node(&tree, Role::Combobox).active_descendant, Some(active));
    web.key_down(Key::Escape, Modifiers::default());
    web.frame(368.0);
    let (tree, update) = step(&mut web);
    assert_eq!(node(&tree, Role::Combobox).controls, None);
    assert_eq!(node(&tree, Role::Combobox).active_descendant, None);
    assert!(update.removed.contains(&list.id));
    web.key_down(Key::Down, Modifiers::default());
    web.frame(384.0);
    let (tree, _) = step(&mut web);
    let reopened = node(&tree, Role::Listbox);
    assert_ne!(reopened.id, list.id);
    assert_eq!(node(&tree, Role::Combobox).controls, Some(reopened.id));
    assert!(step(&mut web).1.is_empty());

    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("a11y-popup-updates.json");
    std::fs::write(&path, format!("[{}]", steps.join(","))).unwrap();
    let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/a11y_update.mjs");
    match std::process::Command::new("node").arg(&script).arg(&path).output() {
        Ok(out) => assert!(out.status.success(), "{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)),
        Err(error) => eprintln!("skipping the JS mirror check: no node ({error})"),
    }
}
