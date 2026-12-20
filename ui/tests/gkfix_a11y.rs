//! GPUI-Kit's accessibility-model tests (`a11y.rs`, and `elements/select.rs`'s
//! place in the set) that craft_ui once lacked, ported: the same names and
//! the same behavior, through craft_ui's headless window, its audit
//! (`Harness::audit`, where GPUI-Kit has debug assertions) and its AccessKit
//! tree (`a11y::to_accesskit`, what the desktop runner gives screen readers).
//! See `tests/gpuikit/core.ledger` and `elements_b.ledger`.

use craft_ui::a11y::audit::Rule;
use craft_ui::a11y::{A11yNode, Orientation, Retained, Role, State, to_accesskit};
use craft_ui::prelude::Key;
use craft_ui::prelude::*;
use craft_ui::rx::{self, components::*};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Everything, Field, Inert, Live, Fruit, Mute, Takes, Declines, Undecided }
impl Names<kind::Id> for Ids {}

fn t(s: &'static str) -> Text { Text::untranslated(s) }

/// A window holding one element.
macro_rules! one {
    ($element:expr) => { Harness::rx(400.0, 300.0, |_| rx::column().p_4().gap_2().child($element).into()) };
}

fn node(app: &Harness, role: Role) -> A11yNode {
    app.accessibility().into_iter().find(|node| node.role == role).unwrap_or_else(|| panic!("no {role:?} in {:#?}", app.accessibility()))
}

fn nodes(app: &Harness, role: Role) -> Vec<A11yNode> { app.accessibility().into_iter().filter(|node| node.role == role).collect() }

/// The AccessKit node for `id`, as the desktop runner first sends it, in
/// its `Debug` form (the tests name no AccessKit types).
fn accesskit(app: &Harness, id: u64) -> String {
    let update = Retained::new().update(app.accessibility());
    let kit = to_accesskit(&update, 1.0, true);
    let (_, node) = kit.nodes.iter().find(|(at, _)| at.0 == id).unwrap_or_else(|| panic!("no AccessKit node {id}"));
    format!("{node:?}")
}

fn findings(app: &Harness, rule: Rule) -> usize { app.audit().into_iter().filter(|f| f.rule == rule).count() }

/// Every state field, on one element, reaches the node and AccessKit's.
#[test]
fn every_state_field_reaches_the_node() {
    let app = one!(rx::div().id(Ids::Everything).size_8().role(Role::Slider).focusable()
        .aria_label(t("Volume"))
        .aria_description(t("Playback volume"))
        .indeterminate(|_| true)
        .selected(|_| true)
        .expanded(|_| false)
        .aria_value(|_| Some([70.0, 0.0, 100.0]))
        .aria_value_step(5.0)
        .aria_orientation(Orientation::Horizontal)
        .aria_level(2)
        .aria_set_position(3, 8));
    let n = node(&app, Role::Slider);
    assert_eq!((n.name.as_str(), n.description.as_str()), ("Volume", "Playback volume"));
    assert!(n.mixed, "indeterminate is mixed");
    assert_eq!((n.selected, n.expanded), (Some(true), Some(false)));
    assert_eq!(n.value, Some([70.0, 0.0, 100.0]));
    assert_eq!(n.value_step, Some(5.0));
    assert_eq!(n.orientation, Some(Orientation::Horizontal));
    assert_eq!(n.level, Some(2));
    assert_eq!((n.pos_in_set, n.size_of_set), (Some(3), Some(8)));

    let kit = accesskit(&app, n.id);
    for field in [
        "label: \"Volume\"",
        "description: \"Playback volume\"",
        "toggled: Mixed",
        "is_selected: true",
        "is_expanded: false",
        "numeric_value: 70.0",
        "min_numeric_value: 0.0",
        "max_numeric_value: 100.0",
        "numeric_value_step: 5.0",
        "orientation: Horizontal",
        "level: 2",
        "position_in_set: 3",
        "size_of_set: 8",
    ] {
        assert!(kit.contains(field), "{field} missing from {kit}");
    }

    let json = craft_ui::a11y::to_json(&app.accessibility());
    for field in ["\"checked\":\"mixed\"", "\"valueStep\":5", "\"orientation\":\"horizontal\"", "\"level\":2", "\"posInSet\":3,\"setSize\":8"] {
        assert!(json.contains(field), "{field} missing from the web mirror's {json}");
    }

    // The one state GPUI-Kit cannot put on this element: several lines.
    let app = one!(rx::div().id(Ids::Field).w_32().h_16().role(Role::TextInput).aria_label(t("Notes")).focusable().aria_multiline());
    let n = node(&app, Role::TextInput);
    assert!(n.multiline);
    assert!(accesskit(&app, n.id).contains("MultilineTextInput"), "AccessKit has a role for it");
    assert!(craft_ui::a11y::to_json(&app.accessibility()).contains("\"multiline\":true"));
}

/// The claim is declared on the item (`aria_active_descendant`, here a
/// combobox's highlighted option); the tree points at it from where focus
/// is (the field), and the item still announces everything else.
#[test]
fn an_active_descendant_is_declared_rather_than_read_back() {
    let mut app = Harness::rx(400.0, 400.0, |_| rx::view(|cx| {
        let fruit = cx.input(None::<&'static str>);
        rx::column().p_4().child(Combobox::new(fruit).id(Ids::Fruit).items(["Option 1", "Option 2", "Option 3"]).accessibility_label(t("Fruit")).w(px(220.0)))
    }).into());
    app.click(Ids::Fruit);
    let field = app.accessibility().into_iter().find(|n| n.focused).expect("the field has focus");
    assert_eq!(field.role, Role::Combobox);
    assert_eq!(field.active_descendant, None, "nothing claims it until an option is highlighted: {:#?}", app.accessibility());
    app.press(Key::Down);
    app.press(Key::Down);
    let option = nodes(&app, Role::Option).into_iter().find(|n| n.is_active_descendant).expect("the highlighted option claims it");
    assert_eq!(option.name, "Option 2");
    assert_eq!((option.pos_in_set, option.size_of_set), (Some(2), Some(3)));
    let field = app.accessibility().into_iter().find(|n| n.focused).expect("focus stays in the field");
    assert_eq!(field.active_descendant, Some(option.id), "the focused field points at the highlighted option");
    assert!(accesskit(&app, field.id).contains(&format!("active_descendant: #{}", option.id)));
    assert_eq!(nodes(&app, Role::Option).iter().filter(|n| n.is_active_descendant).count(), 1, "one claim at a time");

    // With focus outside, the composite itself points at its claimant.
    let app = one!(rx::div().role(Role::Listbox).aria_label(t("Rows"))
        .child(rx::div().role(Role::Option).child(t("One")))
        .child(rx::div().role(Role::Option).child(t("Two")).aria_active_descendant(|_| true)));
    let two = nodes(&app, Role::Option).into_iter().find(|n| n.name == "Two").expect("an option");
    assert!(two.is_active_descendant);
    assert_eq!(node(&app, Role::Listbox).active_descendant, Some(two.id));
    let quiet = one!(rx::div().role(Role::Listbox).aria_label(t("Rows")).child(rx::div().role(Role::Option).child(t("One")).aria_active_descendant(|_| false)));
    assert!(!node(&quiet, Role::Option).is_active_descendant, "`false` is not claiming it");
    assert_eq!(node(&quiet, Role::Listbox).active_descendant, None);
}

/// A List, Table or Tree keeps focus on itself and moves a highlight: the
/// highlighted row claims the active descendant, so the focused composite
/// points at it and a screen reader announces each move.
#[test]
fn list_table_and_tree_announce_their_highlight() {
    // The focused composite's active descendant, by name.
    fn pointed(app: &Harness, row: Role) -> Option<String> {
        let all = app.accessibility();
        let focused = all.iter().find(|n| n.focused).expect("the composite has focus");
        let at = focused.active_descendant?;
        let claimant = all.iter().find(|n| n.id == at).expect("it points at a node");
        assert_eq!(claimant.role, row);
        assert_eq!(all.iter().filter(|n| n.is_active_descendant).count(), 1, "one claim at a time");
        Some(if claimant.name.is_empty() { all.iter().filter(|n| n.parent == Some(claimant.id)).map(|n| n.name.clone()).collect::<Vec<_>>().join(" ") } else { claimant.name.clone() })
    }
    let mut list = Harness::rx(400.0, 400.0, |cx| rx::column().child(List::new(cx.input(None::<&'static str>)).items(["One", "Two", "Three"]).label(t("Rows")).id(Ids::Fruit)).into());
    list.press(Key::Tab);
    list.press(Key::Down);
    list.press(Key::Down);
    assert_eq!(pointed(&list, Role::Option).as_deref(), Some("Two"));

    let mut tree = Harness::rx(400.0, 400.0, |cx| rx::column().child(Tree::new(cx.input(None::<&'static str>), |_| vec![TreeItem::new("a", t("Alpha")), TreeItem::new("b", t("Beta"))]).id(Ids::Fruit)).into());
    tree.press(Key::Tab);
    tree.press(Key::Down);
    tree.press(Key::Down);
    assert_eq!(pointed(&tree, Role::TreeItem).as_deref(), Some("Beta"));

    let mut table = Harness::rx(600.0, 600.0, |cx| {
        let data = cx.keyed::<u32, String>();
        for (i, name) in ["alpha", "beta", "gamma"].into_iter().enumerate() { cx.insert(data, i as u32, String::from(name)); }
        rx::column().child(rx::div().h(px(400.0)).w(px(600.0)).child(Table::new(data).label(t("Repos")).id(Ids::Fruit)
            .column(|c| c.text(t("Name"), |_, s: &String| Text::data(s.clone())).width(px(200.0))))).into()
    });
    // Tab enters the first row of a table. Each arrow moves one row.
    table.press(Key::Tab);
    assert_eq!(pointed(&table, Role::Row).as_deref(), Some("alpha"));
    table.press(Key::Down);
    assert_eq!(pointed(&table, Role::Row).as_deref(), Some("beta"));
    table.press(Key::Down);
    assert_eq!(pointed(&table, Role::Row).as_deref(), Some("gamma"));
    table.press(Key::Up);
    assert_eq!(pointed(&table, Role::Row).as_deref(), Some("beta"));
}

/// A List's titled sections are groups named by their titles, and each
/// option is counted within its own section.
#[test]
fn list_sections_are_named_groups() {
    let app = Harness::rx(400.0, 400.0, |cx| rx::column().child(List::new(cx.input(None::<&'static str>)).label(t("Food"))
        .sections(|_| vec![ListSection::titled(t("Fruit"), ["Apple", "Pear"]), ListSection::titled(t("Bread"), ["Rye", "Spelt", "Wheat"])])).into());
    let all = app.accessibility();
    let groups: Vec<&A11yNode> = all.iter().filter(|n| n.role == Role::Group).collect();
    assert_eq!(groups.iter().map(|g| g.name.as_str()).collect::<Vec<_>>(), ["Fruit", "Bread"]);
    let spelt = all.iter().find(|n| n.role == Role::Option && n.name == "Spelt").expect("an option");
    assert_eq!(spelt.parent, Some(groups[1].id), "in its section's group");
    assert_eq!((spelt.pos_in_set, spelt.size_of_set), (Some(2), Some(3)), "counted within Bread");
}

/// AccessKit's `Click` comes from a click listener, not from a role: a
/// button nothing listens to offers nothing to activate.
#[test]
fn a_click_listener_is_what_offers_the_click_action() {
    let app = one!(rx::div().id(Ids::Inert).size_8().role(Role::Button).aria_label(t("Save")).not_focusable("this one is only here to have no click listener"));
    let inert = node(&app, Role::Button);
    assert!(!inert.clickable);
    assert!(!accesskit(&app, inert.id).contains("Click"), "{}", accesskit(&app, inert.id));

    let app = one!(rx::button().id(Ids::Live).size_8().aria_label(t("Save")).on(Click, |_, _| {}));
    let live = node(&app, Role::Button);
    assert!(live.clickable);
    assert!(accesskit(&app, live.id).contains("Click"));
}

/// Every role the name rule (`Rule::unnamed`) covers, one assertion per
/// reason, and the absences argued for.
#[test]
fn the_name_rule_covers_the_roles_that_are_nothing_without_one() {
    for role in [Role::Button, Role::Checkbox, Role::Switch, Role::Radio, Role::Link] {
        assert!(Rule::unnamed(role).is_some(), "{role:?} is a single control whose whole announcement is name + role + state");
    }
    for role in [Role::MenuItem, Role::Option, Role::Tab, Role::TreeItem] {
        assert!(Rule::unnamed(role).is_some(), "{role:?} is an item inside a composite: every item has to say which one it is");
    }
    for role in [Role::Slider, Role::SpinButton, Role::ProgressBar] {
        assert!(Rule::unnamed(role).is_some(), "{role:?} announces a number, and a number with no name measures nothing");
    }
    assert!(Rule::unnamed(Role::Separator).is_some(), "a splitter has no text of its own to borrow a name from");
    for role in [Role::Combobox, Role::TextInput] {
        assert!(Rule::unnamed(role).is_some(), "{role:?} takes or chooses a value, so its name is what says what for");
    }
    for role in [Role::Dialog, Role::AlertDialog] {
        assert!(Rule::unnamed(role).is_some(), "{role:?} takes over the screen; its name is what arriving announces");
    }
    assert!(Rule::unnamed(Role::Image).is_some(), "an image's name is its alternative text");

    // The absences: named by what they contain.
    for role in [Role::Region, Role::Group, Role::List] {
        assert_eq!(Rule::unnamed(role), None, "{role:?} is named by what it contains");
    }
    // Where craft_ui differs: ARIA requires a listbox's name ("Accessible
    // Name Required: True"), so the rule keeps it; a select's popup takes
    // its trigger's.
    assert_eq!(Rule::unnamed(Role::Listbox), Some(Rule::Label));

    // The audit asks it of the drawn tree: a progress bar, a dialog, an
    // image and a splitter without names are findings; a separator that is
    // only a line is not a control and needs none.
    let app = one!(rx::column()
        .child(rx::div().size_8().role(Role::ProgressBar).aria_value(|_| Some([1.0, 0.0, 2.0])))
        .child(rx::div().size_8().role(Role::Dialog))
        .child(rx::div().size_8().role(Role::Image))
        .child(rx::div().w_8().h_px().role(Role::Separator))
        .child(rx::div().w_2().h_8().role(Role::Separator).focusable().aria_value(|_| Some([50.0, 0.0, 100.0]))));
    assert_eq!(findings(&app, Rule::ProgressBarName), 1, "{:?}", app.audit());
    assert_eq!(findings(&app, Rule::DialogName), 1);
    assert_eq!(findings(&app, Rule::ImageAlt), 1);
    assert_eq!(findings(&app, Rule::Label), 1, "the splitter alone: {:?}", app.audit());
}

/// Every role the keyboard-focus rule covers, one assertion per reason, and
/// the groups it declines.
#[test]
fn the_focus_rule_covers_the_roles_a_keyboard_operates() {
    for role in [Role::Button, Role::Link] {
        assert!(role.operated_by_keyboard(), "{role:?} is activated by a keystroke on the control itself");
    }
    for role in [Role::Checkbox, Role::Switch, Role::Radio] {
        assert!(role.operated_by_keyboard(), "{role:?} holds a state the keyboard changes with Space");
    }
    for role in [Role::Slider, Role::SpinButton] {
        assert!(role.operated_by_keyboard(), "{role:?} moves its value with the arrow keys");
    }
    assert!(Role::Combobox.operated_by_keyboard(), "a combobox's popup takes its arrow keys from the control");
    assert!(Role::TextInput.operated_by_keyboard(), "a text field is typed into");
    for role in [Role::MenuItem, Role::Option, Role::Tab, Role::TreeItem] {
        assert!(!role.operated_by_keyboard(), "{role:?} is an arrow-key target inside a composite that owns the one tab stop");
    }
    for role in [Role::Region, Role::Group, Role::Navigation, Role::Dialog] {
        assert!(!role.operated_by_keyboard(), "{role:?} is a landmark or container: read, not operated");
    }
    // A separator is a control only when it takes focus (a splitter), so
    // an unfocusable one is a line, not a control missing its focus.
    assert!(!Role::Separator.operated_by_keyboard());
}

/// Taking focus and declining it with a reason are decisions; only
/// silence is a finding. A role nobody operates never has to answer.
#[test]
fn a_focus_decision_is_taken_declined_or_missing() {
    let app = one!(rx::column()
        .child(rx::div().id(Ids::Takes).size_8().role(Role::Button).aria_label(t("Takes")).focusable())
        .child(rx::div().id(Ids::Declines).size_8().role(Role::Button).aria_label(t("Declines")).not_focusable("it is disabled"))
        .child(rx::div().id(Ids::Undecided).size_8().role(Role::Button).aria_label(t("Undecided")))
        .child(rx::div().size_8().role(Role::Region)));
    let by = |name: &str| nodes(&app, Role::Button).into_iter().find(|n| n.name == name).expect("a button");
    let (takes, declines, undecided) = (by("Takes"), by("Declines"), by("Undecided"));
    assert!(takes.focusable && takes.focus_declined.is_none());
    assert!(!declines.focusable);
    assert_eq!(declines.focus_declined, Some("it is disabled"));
    assert!(!undecided.focusable && undecided.focus_declined.is_none());
    let found: Vec<_> = app.audit().into_iter().filter(|f| f.rule == Rule::KeyboardFocus).collect();
    assert_eq!(found.len(), 1, "the finding is against silence, not against \"no\": {found:?}");
    assert!(found[0].message.contains("Undecided"), "{}", found[0].message);

    // A disabled control declines focus by being disabled.
    let app = one!(rx::div().size_8().role(Role::Button).aria_label(t("Off")).state(State::Disabled, |_| true));
    assert_eq!(findings(&app, Rule::KeyboardFocus), 0, "{:?}", app.audit());
}

/// GPUI-Kit panics in debug on a button that says nothing about focus;
/// craft_ui's audit reports it.
#[test]
fn a_button_that_says_nothing_about_focus_is_a_bug() {
    let app = one!(rx::div().id(Ids::Mute).size_8().role(Role::Button).aria_label(t("Save")));
    let found: Vec<_> = app.audit().into_iter().filter(|f| f.rule == Rule::KeyboardFocus).collect();
    assert_eq!(found.len(), 1, "{:?}", app.audit());
    assert_eq!(found[0].rule.id(), "keyboard-focusable");
    assert!(found[0].message.contains("says nothing about it"), "{}", found[0].message);
}

/// A row says which one of how many it is: counted from its siblings when
/// the tree is built, as browsers count, unless it says otherwise.
#[test]
fn a_row_announces_its_place_in_the_set() {
    let mut app = Harness::rx(320.0, 600.0, |_| rx::view(|cx| {
        let value = cx.input(Some("Option 0"));
        rx::column().p_4().child(Select::new(value).id(Ids::Fruit).items(["Option 0", "Option 1", "Option 2"]).accessibility_label(t("Test select")))
    }).into());
    app.click(Ids::Fruit);
    let rows = nodes(&app, Role::Option);
    let places: Vec<_> = rows.iter().map(|n| (n.name.as_str(), n.selected, n.pos_in_set, n.size_of_set)).collect();
    assert_eq!(places, [
        ("Option 0", Some(true), Some(1), Some(3)),
        ("Option 1", Some(false), Some(2), Some(3)),
        ("Option 2", Some(false), Some(3), Some(3)),
    ], "counted from 1, out of the set's size");

    // A window of a longer set says where it is in the whole.
    let app = one!(rx::div().role(Role::List)
        .child(rx::div().role(Role::ListItem).child(t("Row 41")).aria_set_position(41, 1000))
        .child(rx::div().role(Role::ListItem).child(t("Row 42")).aria_set_position(42, 1000)));
    let rows: Vec<_> = nodes(&app, Role::ListItem).into_iter().map(|n| (n.pos_in_set, n.size_of_set)).collect();
    assert_eq!(rows, [(Some(41), Some(1000)), (Some(42), Some(1000))]);

    // Roles that make no set are not counted.
    let app = one!(rx::column().child(rx::button().aria_label(t("A")).size_8()).child(rx::button().aria_label(t("B")).size_8()));
    assert!(nodes(&app, Role::Button).iter().all(|n| n.pos_in_set.is_none()));
}

/// A kit `Progress` with no label is named "Progress" by the kit, so the
/// audit's progress-bar rule finds nothing; its label, given, names it.
#[test]
fn a_kit_progress_bar_is_never_unnamed() {
    let app = one!(Progress::new(|_| 40.0));
    assert_eq!(node(&app, Role::ProgressBar).name, "Progress");
    assert_eq!(findings(&app, Rule::ProgressBarName), 0, "{:?}", app.audit());
    let app = one!(Progress::new(|_| 40.0).label(t("Upload")));
    assert_eq!(node(&app, Role::ProgressBar).name, "Upload", "the label overrides the default");
}
